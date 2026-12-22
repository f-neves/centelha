//! A cola do navegador (só no alvo wasm32): liga a parte pura da rede (`rede`) ao `fetch`, ao WebSocket, aos relógios
//! e à tela de `mesa/combate/` (`centelha_grid_view::web::mesa`). Nada aqui decide regra: quem decide é a `rede`
//! (o que mandar, o que ler, quando tentar de novo) e o motor (o que vale no combate).
//!
//! A rota `mesa/combate/?id=<uuid>` abre o combate de verdade: o estado e o mapa pelo banco, os gestos pela função
//! `mesa-intencao`, e os eventos de outras telas pelo canal do combate, com o pulso de 30 s se o canal não abre.
//! Com `&fixture=passo-NN` abre o combate de teste, com o servidor de mentira, como na tarefa 135.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use centelha_grid::clock::Mode;
use centelha_grid_view::mesa::{Batch, Fed, Table, is_uuid};
use centelha_grid_view::web::mesa as screen;
use centelha_supabase::{FetchTransport, SessionStorage};
use wasm_bindgen::JsCast;
use wasm_bindgen::prelude::*;
use wasm_bindgen_futures::spawn_local;
use web_sys::{CloseEvent, Event, MessageEvent, UrlSearchParams, WebSocket, Window};

use crate::net::channel::{
    Frame, HEARTBEAT_MS, Input, JOIN_GRACE_MS, JOIN_TIMEOUT_MS, Link, Output, heartbeat_frame,
    join_frame, read_frame, token_frame,
};
use crate::net::live::{RealTransport, Remote};
use crate::net::sync::{Catcher, Outcome, Sink};

/// Monta `mesa/combate/`: o módulo da página a chama com o caminho base do site, depois de carregar o pacote.
/// Com `?fixture=`, abre o combate de teste com o servidor de mentira; sem ele, o combate de verdade.
#[wasm_bindgen]
pub async fn mesa_combate_montar(base: String) {
    let fixture = web_sys::window()
        .and_then(|w| w.location().search().ok())
        .and_then(|q| UrlSearchParams::new_with_str(&q).ok())
        .and_then(|q| q.get("fixture"))
        .unwrap_or_default();
    if fixture.is_empty() {
        start_real().await;
    } else {
        screen::start(&base).await;
    }
}

// ------------------------------------------------------------ a sessão e o endereço

/// O `localStorage` do navegador como armazenamento da sessão (a mesma chave e o mesmo texto do site).
#[derive(Debug, Clone, Copy, Default)]
struct BrowserStorage;

impl BrowserStorage {
    fn local() -> Option<web_sys::Storage> {
        web_sys::window()?.local_storage().ok().flatten()
    }
}

impl SessionStorage for BrowserStorage {
    fn get(&self, key: &str) -> Option<String> {
        Self::local()?.get_item(key).ok().flatten()
    }

    fn set(&self, key: &str, value: &str) {
        if let Some(s) = Self::local() {
            let _ = s.set_item(key, value);
        }
    }

    fn remove(&self, key: &str) {
        if let Some(s) = Self::local() {
            let _ = s.remove_item(key);
        }
    }
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "Date.now() é um inteiro em milissegundos, bem dentro do i64"
)]
fn now_ms() -> i64 {
    js_sys::Date::now() as i64
}

/// O conteúdo de um `<meta name="...">` do `<head>` (o gerador grava o endereço do projeto e a chave publicável).
fn meta(name: &str) -> Option<String> {
    web_sys::window()?
        .document()?
        .query_selector(&format!("meta[name=\"{name}\"]"))
        .ok()
        .flatten()
        .and_then(|e| e.get_attribute("content"))
}

/// Os nomes dos `<meta>` (os mesmos que o gerador grava para todas as páginas).
const META_URL: &str = "centelha-supabase-url";
const META_ANON: &str = "centelha-supabase-anon";

type Real = Remote<FetchTransport, BrowserStorage>;

// ------------------------------------------------------------ abrir o combate de verdade

async fn start_real() {
    let Some(win) = web_sys::window() else { return };
    let q = UrlSearchParams::new_with_str(&win.location().search().unwrap_or_default()).ok();
    let id = q.and_then(|q| q.get("id")).unwrap_or_default();
    if !is_uuid(&id) {
        screen::show_notice("Combate não informado.");
        return;
    }
    let (Some(url), Some(anon)) = (meta(META_URL), meta(META_ANON)) else {
        screen::show_notice("Este site não está ligado ao servidor da mesa: o combate não abre.");
        return;
    };
    let Some(remote) = Real::new(&url, &anon, &id, FetchTransport, BrowserStorage, now_ms) else {
        screen::show_notice("O endereço do servidor da mesa não vale: o combate não abre.");
        return;
    };
    let table = match load(&remote).await {
        Ok(t) => t,
        Err(why) => {
            screen::show_notice(&format!("O combate não abriu: {why}."));
            return;
        }
    };
    let net = Rc::new(Net {
        remote: Rc::new(remote),
        catcher: Catcher::new(),
        link: RefCell::new(Link::new()),
        sock: RefCell::new(None),
        epoch: Cell::new(0),
        refs: Cell::new(0),
        pulse: Cell::new(None),
        offline: Cell::new(false),
    });
    let unsure = {
        let net = Rc::clone(&net);
        Rc::new(move || net.catch_up())
    };
    // a resposta que chega com um buraco de número (algo que o canal não avisou) pede a conferência na hora
    let gap = {
        let net = Rc::clone(&net);
        Rc::new(move || net.catch_up())
    };
    screen::open_real(
        table,
        Rc::new(RealTransport::new(Rc::clone(&net.remote), unsure)),
        gap,
    );
    net.dispatch(Input::Start);
}

/// O combate pelo banco: o estado de agora, o mapa e todos os eventos, refeitos pelo `replay` do motor. O hash do
/// estado refeito tem de ser o que o banco guardou.
async fn load(remote: &Real) -> Result<Table, String> {
    let opened = remote.open().await?;
    let mode = match opened.system.as_str() {
        "pgr" => Mode::Pgr,
        "simplificado" => Mode::Simplified,
        other => return Err(format!("o sistema {other} não é conhecido por esta tela")),
    };
    let map = remote.map_text(&opened.map).await?;
    let events = remote.events_since(0).await?;
    let table = Table::open(&map, mode, &format!("[{}]", events.events.join(",")))?;
    // um evento que entrou entre as duas leituras muda o último número: aí não há o que conferir
    if table.seq() == opened.seq && table.hash_text() != opened.hash {
        return Err("o estado refeito pela tela não bate com o que o servidor guardou".to_owned());
    }
    Ok(table)
}

// ------------------------------------------------------------ a tela como destino dos eventos

struct ScreenSink;

impl Sink for ScreenSink {
    fn known(&self) -> Option<u64> {
        screen::known_seq()
    }

    fn feed(&self, batch: &Batch) -> Fed {
        screen::feed(batch)
    }
}

// ------------------------------------------------------------ o canal

/// O socket de uma entrada no canal.
struct Sock {
    epoch: u32,
    ws: WebSocket,
    phase: Cell<Phase>,
    /// O sinal de vida mandado e ainda sem resposta.
    beat_pending: Cell<bool>,
    /// O token que o canal tem agora.
    token: RefCell<String>,
    heartbeat: Cell<Option<i32>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Phase {
    Joining,
    Joined,
    Dead,
}

struct Net {
    remote: Rc<Real>,
    catcher: Catcher,
    link: RefCell<Link>,
    sock: RefCell<Option<Rc<Sock>>>,
    /// Qual entrada no canal é a de agora (as mensagens de uma entrada velha não valem).
    epoch: Cell<u32>,
    refs: Cell<u32>,
    pulse: Cell<Option<i32>>,
    /// A última conferência não chegou ao servidor (o registro diz uma vez só).
    offline: Cell<bool>,
}

fn win() -> Option<Window> {
    web_sys::window()
}

/// Chama `f` daqui a `ms` milissegundos.
fn after(ms: u32, f: impl FnOnce() + 'static) {
    if let Some(w) = win() {
        let cb = Closure::once_into_js(f);
        let _ = w.set_timeout_with_callback_and_timeout_and_arguments_0(
            cb.unchecked_ref(),
            i32::try_from(ms).unwrap_or(i32::MAX),
        );
    }
}

/// Chama `f` de `ms` em `ms` milissegundos até o `clear_interval` do número devolvido.
fn every(ms: u32, f: impl FnMut() + 'static) -> Option<i32> {
    let w = win()?;
    let cb = Closure::<dyn FnMut()>::new(f);
    let id = w
        .set_interval_with_callback_and_timeout_and_arguments_0(
            cb.as_ref().unchecked_ref(),
            i32::try_from(ms).unwrap_or(i32::MAX),
        )
        .ok();
    cb.forget();
    id
}

fn clear(id: i32) {
    if let Some(w) = win() {
        w.clear_interval_with_handle(id);
    }
}

impl Net {
    fn next_ref(&self) -> u32 {
        let r = self.refs.get() + 1;
        self.refs.set(r);
        r
    }

    /// Entrega o que aconteceu à regra e faz o que ela manda.
    fn dispatch(self: &Rc<Self>, input: Input) {
        let outs = self.link.borrow_mut().step(input);
        for out in outs {
            self.run(out);
        }
    }

    fn run(self: &Rc<Self>, out: Output) {
        match out {
            Output::Connect => self.connect(),
            Output::RetryIn(ms) => {
                let net = Rc::clone(self);
                after(ms, move || net.dispatch(Input::RetryDue));
            }
            Output::StartPulse(ms) => {
                if self.pulse.get().is_none() {
                    let net = Rc::clone(self);
                    self.pulse
                        .set(every(ms, move || net.dispatch(Input::PulseDue)));
                }
            }
            Output::CatchUp => self.catch_up(),
            Output::Note(text) => screen::net_note(text),
            Output::Log(line) => screen::log_line(line),
        }
    }

    /// Confere a tela com o servidor (os eventos depois do último que a tela conhece).
    fn catch_up(self: &Rc<Self>) {
        let net = Rc::clone(self);
        spawn_local(async move {
            let out = net.catcher.run(&*net.remote, &ScreenSink).await;
            match out {
                Outcome::Offline(why) => {
                    if !net.offline.replace(true) {
                        screen::log_line(&format!("Sem conexão com a mesa: {why}."));
                    }
                }
                Outcome::Broken => screen::log_line(
                    "A tela perdeu eventos da mesa: recarregue a página para abrir de novo.",
                ),
                Outcome::Applied(_) | Outcome::Quiet => {
                    if net.offline.replace(false) {
                        screen::log_line("A conexão com a mesa voltou.");
                    }
                }
                Outcome::Busy => {}
            }
        });
    }

    fn close_socket(&self) {
        // a entrada de agora passa a ser outra: o que o socket velho disser ainda não vale
        self.epoch.set(self.epoch.get() + 1);
        if let Some(s) = self.sock.borrow_mut().take() {
            s.phase.set(Phase::Dead);
            if let Some(id) = s.heartbeat.take() {
                clear(id);
            }
            let _ = s.ws.close();
        }
    }

    fn connect(self: &Rc<Self>) {
        self.close_socket();
        let epoch = self.epoch.get();
        let net = Rc::clone(self);
        spawn_local(async move {
            let token = net.remote.token().await;
            if net.epoch.get() != epoch {
                return;
            }
            match token {
                Ok(token) => net.open_socket(epoch, token),
                Err(_) => net.dispatch(Input::Failed(String::new())),
            }
        });
    }

    fn open_socket(self: &Rc<Self>, epoch: u32, token: String) {
        let Ok(ws) = WebSocket::new(&self.remote.endpoint().socket_url()) else {
            self.dispatch(Input::Failed(String::new()));
            return;
        };
        let sock = Rc::new(Sock {
            epoch,
            ws: ws.clone(),
            phase: Cell::new(Phase::Joining),
            beat_pending: Cell::new(false),
            token: RefCell::new(token),
            heartbeat: Cell::new(None),
        });
        *self.sock.borrow_mut() = Some(Rc::clone(&sock));
        let join_ref = self.next_ref();

        let on_open = {
            let (net, sock) = (Rc::clone(self), Rc::clone(&sock));
            Closure::<dyn FnMut(Event)>::new(move |_| {
                let frame = join_frame(net.remote.combat(), &sock.token.borrow(), join_ref);
                let _ = sock.ws.send_with_str(&frame);
                let (n2, s2) = (Rc::clone(&net), Rc::clone(&sock));
                after(JOIN_TIMEOUT_MS, move || n2.join_failed(&s2, String::new()));
                let (n3, s3) = (Rc::clone(&net), Rc::clone(&sock));
                let beat = every(HEARTBEAT_MS, move || n3.heartbeat(&s3));
                sock.heartbeat.set(beat);
            })
        };
        ws.set_onopen(Some(on_open.as_ref().unchecked_ref()));
        on_open.forget();

        let on_message = {
            let (net, sock) = (Rc::clone(self), Rc::clone(&sock));
            Closure::<dyn FnMut(MessageEvent)>::new(move |e: MessageEvent| {
                if let Some(text) = e.data().as_string() {
                    net.frame(&sock, &text, join_ref);
                }
            })
        };
        ws.set_onmessage(Some(on_message.as_ref().unchecked_ref()));
        on_message.forget();

        let on_close = {
            let (net, sock) = (Rc::clone(self), Rc::clone(&sock));
            Closure::<dyn FnMut(CloseEvent)>::new(move |_| net.lost(&sock))
        };
        ws.set_onclose(Some(on_close.as_ref().unchecked_ref()));
        on_close.forget();

        let on_error = {
            let (net, sock) = (Rc::clone(self), Rc::clone(&sock));
            Closure::<dyn FnMut(Event)>::new(move |_| net.lost(&sock))
        };
        ws.set_onerror(Some(on_error.as_ref().unchecked_ref()));
        on_error.forget();
    }

    /// Esta entrada ainda é a de agora e ainda não acabou?
    fn alive(&self, sock: &Sock) -> bool {
        sock.epoch == self.epoch.get() && sock.phase.get() != Phase::Dead
    }

    fn frame(self: &Rc<Self>, sock: &Rc<Sock>, text: &str, join_ref: u32) {
        if !self.alive(sock) {
            return;
        }
        match read_frame(text, self.remote.combat()) {
            Frame::Reply { ok: true, r, .. } if r.as_deref() == Some(&*join_ref.to_string()) => {
                // a plataforma pode recusar logo depois do `ok` (a política, a partição): espera a janela
                let (net, sock) = (Rc::clone(self), Rc::clone(sock));
                after(JOIN_GRACE_MS, move || {
                    if net.alive(&sock) && sock.phase.get() == Phase::Joining {
                        sock.phase.set(Phase::Joined);
                        net.dispatch(Input::Joined);
                    }
                });
            }
            Frame::Reply {
                ok: false, reason, ..
            } => self.join_failed(sock, reason),
            Frame::Reply { .. } | Frame::Other => {}
            Frame::Beat => sock.beat_pending.set(false),
            Frame::Broadcast { event } => {
                if event == "lote" {
                    self.dispatch(Input::Lote);
                }
            }
            Frame::SystemError(why) => {
                if sock.phase.get() == Phase::Joined {
                    self.lost(sock);
                } else {
                    self.join_failed(sock, why);
                }
            }
            Frame::Closed => self.lost(sock),
        }
    }

    /// A entrada não deu certo (a plataforma recusou, o tempo acabou): a regra decide se tenta de novo.
    fn join_failed(self: &Rc<Self>, sock: &Rc<Sock>, why: String) {
        if self.alive(sock) && sock.phase.get() == Phase::Joining {
            sock.phase.set(Phase::Dead);
            let _ = sock.ws.close();
            self.dispatch(Input::Failed(why));
        }
    }

    /// O canal caiu: com a entrada de pé, a regra reconecta; sem ela, é uma entrada que falhou.
    fn lost(self: &Rc<Self>, sock: &Rc<Sock>) {
        if !self.alive(sock) {
            return;
        }
        let was = sock.phase.get();
        sock.phase.set(Phase::Dead);
        if let Some(id) = sock.heartbeat.take() {
            clear(id);
        }
        let _ = sock.ws.close();
        self.dispatch(if was == Phase::Joined {
            Input::Lost
        } else {
            Input::Failed(String::new())
        });
    }

    /// O sinal de vida: sem resposta ao anterior, o canal caiu; com o token renovado, o canal o recebe.
    fn heartbeat(self: &Rc<Self>, sock: &Rc<Sock>) {
        if !self.alive(sock) {
            return;
        }
        if sock.beat_pending.replace(true) {
            self.lost(sock);
            return;
        }
        let _ = sock.ws.send_with_str(&heartbeat_frame(self.next_ref()));
        let (net, sock) = (Rc::clone(self), Rc::clone(sock));
        spawn_local(async move {
            if let Ok(token) = net.remote.token().await
                && net.alive(&sock)
                && *sock.token.borrow() != token
            {
                let frame = token_frame(net.remote.combat(), &token, net.next_ref());
                if sock.ws.send_with_str(&frame).is_ok() {
                    *sock.token.borrow_mut() = token;
                }
            }
        });
    }
}
