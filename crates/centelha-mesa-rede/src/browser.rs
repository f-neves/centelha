//! A cola do navegador (só no alvo wasm32) que as páginas do combate dividem: a sessão no `localStorage`, os relógios e
//! o socket do canal. Nada aqui decide regra: quem decide é o [`Link`] (quando entrar, tentar de novo, conferir) e a
//! página (o que fazer com cada aviso, por [`Host`]).

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use centelha_supabase::{FetchTransport, SessionStorage};
use wasm_bindgen::JsCast;
use wasm_bindgen::prelude::*;
use wasm_bindgen_futures::spawn_local;
use web_sys::{CloseEvent, Event, MessageEvent, WebSocket, Window};

use crate::channel::{
    BEAT_WAIT_MS, Check, Extra, Frame, HEARTBEAT_MS, Input, JOIN_GRACE_MS, JOIN_TIMEOUT_MS, Link,
    Output, PROBE_WAIT_MS, RETRY_MS, State, heartbeat_frame, join_frame, read_frame, token_frame,
    topic,
};
use crate::session::{SESSION_OVER, Session};

// ------------------------------------------------------------ a sessão e o endereço

/// O `localStorage` do navegador como armazenamento da sessão (a mesma chave e o mesmo texto do site).
#[derive(Debug, Clone, Copy, Default)]
pub struct BrowserStorage;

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
#[must_use]
pub fn now_ms() -> i64 {
    js_sys::Date::now() as i64
}

/// O conteúdo de um `<meta name="...">` do `<head>` (o gerador grava o endereço do projeto e a chave publicável).
#[must_use]
pub fn meta(name: &str) -> Option<String> {
    web_sys::window()?
        .document()?
        .query_selector(&format!("meta[name=\"{name}\"]"))
        .ok()
        .flatten()
        .and_then(|e| e.get_attribute("content"))
}

/// Os nomes dos `<meta>` (os mesmos que o gerador grava para todas as páginas).
pub const META_URL: &str = "centelha-supabase-url";
pub const META_ANON: &str = "centelha-supabase-anon";

/// A sessão no navegador: o `fetch` e o `localStorage`.
pub type BrowserSession = Session<FetchTransport, BrowserStorage>;

// ------------------------------------------------------------ os relógios

fn win() -> Option<Window> {
    web_sys::window()
}

/// Chama `f` daqui a `ms` milissegundos.
pub fn after(ms: u32, f: impl FnOnce() + 'static) {
    timeout(ms, &Closure::once_into_js(f));
}

// fora do genérico: uma cópia só, e não uma por quem chama
fn timeout(ms: u32, f: &JsValue) {
    if let Some(w) = win() {
        let _ = w.set_timeout_with_callback_and_timeout_and_arguments_0(
            f.unchecked_ref(),
            i32::try_from(ms).unwrap_or(i32::MAX),
        );
    }
}

/// Chama `f` de `ms` em `ms` milissegundos até o [`clear`] do número devolvido.
pub fn every(ms: u32, f: impl FnMut() + 'static) -> Option<i32> {
    interval(ms, Closure::new(f))
}

fn interval(ms: u32, f: Closure<dyn FnMut()>) -> Option<i32> {
    let id = win()?
        .set_interval_with_callback_and_timeout_and_arguments_0(
            f.as_ref().unchecked_ref(),
            i32::try_from(ms).unwrap_or(i32::MAX),
        )
        .ok();
    // o relógio parado larga a closure
    drop(f.into_js_value());
    id
}

/// Para o [`every`] de número `id`.
pub fn clear(id: i32) {
    if let Some(w) = win() {
        w.clear_interval_with_handle(id);
    }
}

// ------------------------------------------------------------ o canal

/// A página, para o canal: a sessão dela e o que ela faz com o que o canal manda.
pub trait Host: 'static {
    fn session(&self) -> &BrowserSession;
    /// Confere a tela com o servidor.
    fn catch_up(self: Rc<Self>);
    /// Há uma conferência correndo.
    fn checking(&self) -> bool;
    /// Guarda quem quer saber como acaba cada conferência, também as que a página pede. A que só se junta a outra que corre
    /// não conta.
    fn on_checked(&self, told: Told);
    /// Um aviso do canal, com o que ele traz. Diz se a página cuidou dele: se não, o `lote` vira uma conferência.
    fn heard(self: Rc<Self>, _event: &str, _payload: &serde_json::Value) -> bool {
        false
    }
    /// O tópico do canal a mais, se a página tem um. Os avisos dele também vão ao [`Self::heard`].
    fn extra_topic(&self) -> Option<String> {
        None
    }
    /// O combate está encerrado, pelo que a página sabe.
    fn closed(&self) -> bool;
    /// O aviso discreto do canal: o texto, ou nada para tirá-lo.
    fn note(&self, text: Option<&'static str>);
    /// Uma linha no registro.
    fn log(&self, line: &str);
}

/// Quem ouve como acabou uma conferência.
pub type Told = Box<dyn Fn(Check)>;

/// O socket de uma entrada no canal.
struct Sock {
    epoch: u32,
    ws: WebSocket,
    phase: Cell<Phase>,
    /// O número do sinal de vida mandado e ainda sem resposta.
    beat: Cell<Option<u32>>,
    /// O token que o canal tem agora.
    token: RefCell<String>,
    heartbeat: Cell<Option<i32>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Phase {
    Joining,
    /// O servidor aceitou a entrada, e corre a janela em que ainda pode recusá-la.
    Accepted,
    Joined,
    Dead,
}

/// O canal do combate de uma página: a regra e o socket de agora.
pub struct Wire<H: Host> {
    host: Rc<H>,
    link: RefCell<Link>,
    extra: RefCell<Extra>,
    /// O número da última entrada no canal a mais.
    extra_ref: Cell<u32>,
    sock: RefCell<Option<Rc<Sock>>>,
    /// Qual entrada no canal é a de agora (as mensagens de uma entrada velha não valem).
    epoch: Cell<u32>,
    refs: Cell<u32>,
    pulse: Cell<Option<i32>>,
}

impl<H: Host> std::fmt::Debug for Wire<H> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Wire").finish_non_exhaustive()
    }
}

impl<H: Host> Wire<H> {
    /// O canal parado: começa com [`Input::Start`].
    #[must_use]
    pub fn new(host: Rc<H>) -> Self {
        Self {
            host,
            link: RefCell::new(Link::new(js_sys::Math::random)),
            extra: RefCell::default(),
            extra_ref: Cell::new(0),
            sock: RefCell::new(None),
            epoch: Cell::new(0),
            refs: Cell::new(0),
            pulse: Cell::new(None),
        }
    }

    fn next_ref(&self) -> u32 {
        let r = self.refs.get() + 1;
        self.refs.set(r);
        r
    }

    /// Entrega o que aconteceu à regra e faz o que ela manda.
    pub fn dispatch(self: &Rc<Self>, input: Input) {
        match input {
            Input::Start => {
                self.watch();
                let net = Rc::clone(self);
                self.host
                    .on_checked(Box::new(move |how| net.dispatch(Input::Checked(how))));
            }
            Input::Online => self.host.session().network_back(),
            _ => {}
        }
        let back = matches!(input, Input::Online | Input::Joined);
        // o canal a mais entra depois do outro, para nunca o atrasar
        let enters =
            input == Input::Joined || (input == Input::PulseDue && self.extra.borrow_mut().pulse());
        let closed = self.host.closed();
        let outs = {
            let mut link = self.link.borrow_mut();
            link.set_closed(closed);
            link.step(input)
        };
        for out in outs {
            self.run(out);
        }
        if enters {
            self.join_extra();
        }
        // a conferência pedida acima já está na fila: a que estava no ar, se havia, acaba depois de saber dela, e pergunta de novo
        if back {
            self.host.session().drop_reads();
        }
    }

    /// Ouve a rede que volta e a aba que reaparece, pelo resto da vida da página.
    fn watch(self: &Rc<Self>) {
        let Some(w) = win() else { return };
        let net = Rc::clone(self);
        let online = Closure::<dyn FnMut()>::new(move || net.dispatch(Input::Online));
        let _ = w.add_event_listener_with_callback("online", online.as_ref().unchecked_ref());
        online.forget();
        let net = Rc::clone(self);
        let offline = Closure::<dyn FnMut()>::new(move || net.dispatch(Input::Offline));
        let _ = w.add_event_listener_with_callback("offline", offline.as_ref().unchecked_ref());
        offline.forget();
        let Some(doc) = w.document() else { return };
        let (net, page) = (Rc::clone(self), doc.clone());
        let seen = Closure::<dyn FnMut()>::new(move || {
            if !page.hidden() {
                net.dispatch(Input::Seen);
            }
        });
        let _ =
            doc.add_event_listener_with_callback("visibilitychange", seen.as_ref().unchecked_ref());
        seen.forget();
    }

    fn run(self: &Rc<Self>, out: Output) {
        match out {
            Output::Connect => self.connect(),
            Output::RetryIn { ms, n } => {
                let net = Rc::clone(self);
                after(ms, move || net.dispatch(Input::RetryDue(n)));
            }
            Output::RecheckIn { ms, n } => {
                let net = Rc::clone(self);
                after(ms, move || {
                    let busy = net.host.checking();
                    net.dispatch(Input::RecheckDue { n, busy });
                });
            }
            Output::Probe => {
                let sock = self.sock.borrow().clone();
                if let Some(s) = sock.filter(|s| s.phase.get() == Phase::Joined) {
                    self.heartbeat(&s, PROBE_WAIT_MS);
                }
            }
            Output::StartPulse(ms) => {
                if self.pulse.get().is_none() {
                    let net = Rc::clone(self);
                    self.pulse
                        .set(every(ms, move || net.dispatch(Input::PulseDue)));
                }
            }
            Output::CatchUp => Rc::clone(&self.host).catch_up(),
            Output::Note(text) => self.host.note(text),
            Output::Log(line) => self.host.log(line),
        }
    }

    fn close_socket(&self) {
        // a entrada de agora passa a ser outra: o que o socket velho disser ainda não vale
        self.epoch.set(self.epoch.get() + 1);
        *self.extra.borrow_mut() = Extra::default();
        if let Some(s) = self.sock.borrow_mut().take() {
            s.phase.set(Phase::Dead);
            if let Some(id) = s.heartbeat.take() {
                clear(id);
            }
            // sem elas no socket, o navegador larga as closures, e elas largam o socket
            s.ws.set_onopen(None);
            s.ws.set_onmessage(None);
            s.ws.set_onclose(None);
            s.ws.set_onerror(None);
            let _ = s.ws.close();
        }
    }

    fn connect(self: &Rc<Self>) {
        self.close_socket();
        let epoch = self.epoch.get();
        // a renovação do token também passa pela rede, e pode não voltar
        let net = Rc::clone(self);
        after(JOIN_TIMEOUT_MS, move || {
            if net.epoch.get() == epoch && net.sock.borrow().is_none() {
                net.close_socket();
                net.dispatch(Input::Lost);
            }
        });
        let net = Rc::clone(self);
        spawn_local(async move {
            let token = net.host.session().token().await;
            if net.epoch.get() != epoch {
                return;
            }
            match token {
                Ok(token) => net.open_socket(epoch, token),
                Err(why) => {
                    net.close_socket();
                    net.dispatch(if why == SESSION_OVER {
                        Input::Refused(why)
                    } else {
                        Input::Lost
                    });
                }
            }
        });
    }

    fn open_socket(self: &Rc<Self>, epoch: u32, token: String) {
        let Ok(ws) = WebSocket::new(&self.host.session().endpoint().socket_url()) else {
            self.close_socket();
            self.dispatch(Input::Lost);
            return;
        };
        let sock = Rc::new(Sock {
            epoch,
            ws: ws.clone(),
            phase: Cell::new(Phase::Joining),
            beat: Cell::new(None),
            token: RefCell::new(token),
            heartbeat: Cell::new(None),
        });
        *self.sock.borrow_mut() = Some(Rc::clone(&sock));
        let join_ref = self.next_ref();
        // o prazo conta desde já: o socket que não abre também passa dele
        let (net, late) = (Rc::clone(self), Rc::clone(&sock));
        after(JOIN_TIMEOUT_MS, move || {
            if late.phase.get() == Phase::Joining {
                net.lost(&late);
            }
        });

        let on_open = {
            let (net, sock) = (Rc::clone(self), Rc::clone(&sock));
            Closure::<dyn FnMut(Event)>::new(move |_| {
                let frame = join_frame(&net.topic(), &sock.token.borrow(), join_ref);
                let _ = sock.ws.send_with_str(&frame);
                let (n2, s2) = (Rc::clone(&net), Rc::clone(&sock));
                let beat = every(HEARTBEAT_MS, move || n2.heartbeat(&s2, BEAT_WAIT_MS));
                sock.heartbeat.set(beat);
            })
        };
        ws.set_onopen(Some(on_open.into_js_value().unchecked_ref()));

        let on_message = {
            let (net, sock) = (Rc::clone(self), Rc::clone(&sock));
            Closure::<dyn FnMut(MessageEvent)>::new(move |e: MessageEvent| {
                if let Some(text) = e.data().as_string() {
                    net.frame(&sock, &text, join_ref);
                }
            })
        };
        ws.set_onmessage(Some(on_message.into_js_value().unchecked_ref()));

        let on_close = {
            let (net, sock) = (Rc::clone(self), Rc::clone(&sock));
            Closure::<dyn FnMut(CloseEvent)>::new(move |_| net.lost(&sock))
        };
        ws.set_onclose(Some(on_close.into_js_value().unchecked_ref()));

        let on_error = {
            let (net, sock) = (Rc::clone(self), Rc::clone(&sock));
            Closure::<dyn FnMut(Event)>::new(move |_| net.lost(&sock))
        };
        ws.set_onerror(Some(on_error.into_js_value().unchecked_ref()));
    }

    fn topic(&self) -> String {
        topic(self.host.session().combat())
    }

    /// Pede a entrada no canal a mais, pelo socket de agora.
    fn join_extra(&self) {
        let (Some(to), Some(sock)) = (self.host.extra_topic(), self.sock.borrow().clone()) else {
            return;
        };
        if sock.phase.get() == Phase::Joined && !self.extra.borrow().live() {
            let r = self.next_ref();
            self.extra_ref.set(r);
            let _ = sock
                .ws
                .send_with_str(&join_frame(&to, &sock.token.borrow(), r));
        }
    }

    /// Uma mensagem do canal a mais. Diz se era dele. Nada daqui mexe no outro canal nem na tela, além de pedir a conferência.
    fn extra_frame(self: &Rc<Self>, sock: &Rc<Sock>, text: &str) -> bool {
        let Some(to) = self.host.extra_topic() else {
            return false;
        };
        let refused = |why: &str| {
            if self.extra.borrow_mut().refused(why) {
                let (net, sock) = (Rc::clone(self), Rc::clone(sock));
                after(RETRY_MS, move || {
                    if net.alive(&sock) {
                        net.join_extra();
                    }
                });
            }
        };
        match read_frame(text, &to) {
            Frame::Reply { ok: true, r, .. } => {
                if r.as_deref() == Some(&*self.extra_ref.get().to_string()) {
                    self.extra.borrow_mut().joined();
                    // o que houve entre a conferência do outro canal e esta entrada
                    Rc::clone(&self.host).catch_up();
                }
            }
            Frame::Reply {
                ok: false, reason, ..
            } => refused(&reason),
            Frame::SystemError(why) => refused(&why),
            Frame::Closed => refused(""),
            Frame::Broadcast { event, payload } => {
                Rc::clone(&self.host).heard(&event, &payload);
            }
            Frame::Beat | Frame::Other => return false,
        }
        true
    }

    /// Esta entrada ainda é a de agora e ainda não acabou?
    fn alive(&self, sock: &Sock) -> bool {
        sock.epoch == self.epoch.get() && sock.phase.get() != Phase::Dead
    }

    fn frame(self: &Rc<Self>, sock: &Rc<Sock>, text: &str, join_ref: u32) {
        if !self.alive(sock) {
            return;
        }
        if self.extra_frame(sock, text) {
            return;
        }
        match read_frame(text, &self.topic()) {
            Frame::Reply { ok: true, r, .. }
                if sock.phase.get() == Phase::Joining
                    && r.as_deref() == Some(&*join_ref.to_string()) =>
            {
                // o prazo da entrada acaba aqui
                sock.phase.set(Phase::Accepted);
                // a plataforma pode recusar logo depois do `ok` (a política, a partição): espera a janela
                let (net, sock) = (Rc::clone(self), Rc::clone(sock));
                after(JOIN_GRACE_MS, move || {
                    if net.alive(&sock) && sock.phase.get() == Phase::Accepted {
                        sock.phase.set(Phase::Joined);
                        net.dispatch(Input::Joined);
                    }
                });
            }
            Frame::Reply {
                ok: false, reason, ..
            } => self.refused(sock, reason),
            Frame::Reply { .. } | Frame::Other => {}
            Frame::Beat => {
                sock.beat.set(None);
                self.dispatch(Input::Beat);
            }
            Frame::Broadcast { event, payload } => {
                if !Rc::clone(&self.host).heard(&event, &payload) && event == "lote" {
                    self.dispatch(Input::Lote);
                }
            }
            Frame::SystemError(why) => self.refused(sock, why),
            Frame::Closed => self.lost(sock),
        }
    }

    /// O servidor recusou a entrada, ou derrubou a que estava de pé: a regra decide se tenta de novo.
    fn refused(self: &Rc<Self>, sock: &Rc<Sock>, why: String) {
        self.end(sock, Input::Refused(why));
    }

    /// A rede: o socket não abriu, passou do prazo ou caiu.
    fn lost(self: &Rc<Self>, sock: &Rc<Sock>) {
        self.end(sock, Input::Lost);
    }

    /// Esta entrada acabou, uma vez só, e a regra sabe por quê.
    fn end(self: &Rc<Self>, sock: &Rc<Sock>, why: Input) {
        if self.alive(sock) {
            self.close_socket();
            self.dispatch(why);
        }
    }

    /// O sinal de vida: sem resposta em `wait` milissegundos, a regra decide se o canal caiu; com o token renovado, o canal o recebe.
    fn heartbeat(self: &Rc<Self>, sock: &Rc<Sock>, wait: u32) {
        if !self.alive(sock) {
            return;
        }
        let n = self.next_ref();
        sock.beat.set(Some(n));
        let _ = sock.ws.send_with_str(&heartbeat_frame(n));
        let (net, late, sent) = (Rc::clone(self), Rc::clone(sock), now_ms());
        after(wait, move || {
            if late.beat.get() == Some(n) && net.alive(&late) {
                let waited = u32::try_from(now_ms() - sent).unwrap_or(u32::MAX);
                net.dispatch(Input::Mute { wait, waited });
                if net.link.borrow().state() != State::Live {
                    net.close_socket();
                }
            }
        });
        let (net, sock) = (Rc::clone(self), Rc::clone(sock));
        spawn_local(async move {
            if let Ok(token) = net.host.session().token().await
                && net.alive(&sock)
                && *sock.token.borrow() != token
            {
                let frame = token_frame(&net.topic(), &token, net.next_ref());
                if let Some(to) = net.host.extra_topic().filter(|_| net.extra.borrow().live()) {
                    let _ = sock
                        .ws
                        .send_with_str(&token_frame(&to, &token, net.next_ref()));
                }
                if sock.ws.send_with_str(&frame).is_ok() {
                    *sock.token.borrow_mut() = token;
                }
            }
        });
    }
}
