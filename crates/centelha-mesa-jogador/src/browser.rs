//! A cola do navegador (só no alvo wasm32): abre o combate de `mesa/jogador/?id=<uuid>`, entrega-o à tela
//! (`centelha_grid_view::web::player`) e o mantém em dia pelo canal, com o pulso de 30 s por baixo.

use std::cell::{Cell, OnceCell, RefCell};
use std::rc::Rc;

use centelha_grid_view::combat::is_uuid;
use centelha_grid_view::petition::Gesture;
use centelha_grid_view::web::player as screen;
use centelha_mesa_rede::browser::{
    BrowserSession, BrowserStorage, Host, META_ANON, META_URL, Told, Wire, after, meta, now_ms,
};
use centelha_mesa_rede::channel::{Check, Input};
use centelha_mesa_rede::session::{NO_CONNECTION, TOO_LATE};
use centelha_supabase::FetchTransport;
use serde_json::Value;
use wasm_bindgen::prelude::*;
use wasm_bindgen_futures::spawn_local;
use web_sys::UrlSearchParams;

use crate::follow::{Follower, Outcome};
use crate::open::{Closed, NOT_STARTED, open};
use crate::petition::petition;
use crate::play::{Played, play};
use crate::sheet::sheet;

/// De quanto em quanto tempo se pergunta de novo pelo combate que ainda não começou, em milissegundos.
const ASK_AGAIN_MS: u32 = 30_000;
/// O aviso de quando o que o servidor manda não casa, nem abrindo de novo.
/// Quanto se espera a mudança de um gesto que valeu, antes de perguntar por ela, em milissegundos.
const CHANGE_MS: u32 = 3_000;
/// Quanto a tela espera por um gesto, com a renovação da sessão e as repetições dentro, em milissegundos.
const GIVE_UP_MS: u32 = 15_000;
/// Quanto uma conferência corre antes de a tela dizer que não está em dia, em milissegundos.
const SLOW_MS: u32 = 40_000;
/// Quanto a tela espera depois de um aviso de pedidos demais, em milissegundos.
const COOL_MS: u32 = 1_000;
/// A página que não lê mais o que a mesa manda, ao pedir uma ficha.
const OLD: &str = "esta página é mais antiga que a mesa, recarregue-a";
const BROKEN: &str =
    "A tela não conseguiu acompanhar o combate: recarregue a página para abrir de novo.";

/// Monta `mesa/jogador/`: o módulo da página a chama depois de carregar o pacote.
#[wasm_bindgen]
pub fn mesa_jogador_montar() {
    let id = web_sys::window()
        .and_then(|w| w.location().search().ok())
        .and_then(|q| UrlSearchParams::new_with_str(&q).ok())
        .and_then(|q| q.get("id"))
        .unwrap_or_default();
    if !is_uuid(&id) {
        screen::show_notice("Combate não informado.");
        return;
    }
    let session = meta(META_URL).zip(meta(META_ANON)).and_then(|(url, anon)| {
        BrowserSession::new(&url, &anon, &id, FetchTransport, BrowserStorage, now_ms)
    });
    match session {
        Some(s) => spawn_local(start(s)),
        None => screen::show_notice(
            "Este site não está ligado ao servidor da mesa: o combate não abre.",
        ),
    }
}

async fn start(session: BrowserSession) {
    match open(&session).await {
        Ok(keeper) => {
            let host = Rc::new(Player {
                follower: Follower::new(session, keeper),
                channel: Cell::new(None),
                trouble: RefCell::new(None),
                expecting: Cell::new(None),
                plays: Cell::new(0),
                pending: Cell::new(None),
                checks: Cell::new(0),
                told: OnceCell::new(),
            });
            if let Some(draw) = host.follower.take() {
                let (player, asker) = (Rc::clone(&host), Rc::clone(&host));
                let reader = Rc::clone(&host);
                screen::open(
                    draw.seat,
                    Rc::new(move |id, intent| Rc::clone(&player).play(id, intent)),
                    Rc::new(move |gesture| Box::pin(Rc::clone(&asker).petition(gesture))),
                    Rc::new(move |piece| Box::pin(Rc::clone(&reader).sheet(piece))),
                );
                screen::closed(host.follower.closed());
            }
            Rc::new(Wire::new(host)).dispatch(Input::Start);
        }
        Err(Closed::NotStarted) => {
            screen::show_notice(NOT_STARTED);
            after(ASK_AGAIN_MS, move || spawn_local(start(session)));
        }
        Err(Closed::Mismatch) => screen::show_notice(
            "O combate não abriu: o que o servidor mandou não bate com o que ele guardou. Recarregue a página.",
        ),
        Err(Closed::Old) => screen::old_page(true),
        Err(Closed::Why(text)) => screen::show_notice(&text),
    }
}

/// A página do jogador, para o canal.
struct Player {
    follower: Follower<FetchTransport, BrowserStorage>,
    /// O aviso do canal e o da última conferência que não deu certo: o segundo vem antes.
    channel: Cell<Option<&'static str>>,
    trouble: RefCell<Option<String>>,
    /// O gesto que valeu e cuja mudança ainda não chegou à tela, e quantos já saíram.
    expecting: Cell<Option<u32>>,
    plays: Cell<u32>,
    /// O gesto cuja resposta a tela ainda espera.
    pending: Cell<Option<u32>>,
    /// Quantas conferências acabaram.
    checks: Cell<u32>,
    /// O canal, que quer saber como cada uma acabou.
    told: OnceCell<Told>,
}

impl Player {
    fn show(&self) {
        if let Some(draw) = self.follower.take() {
            screen::show(draw);
            if self.expecting.take().is_some() {
                screen::settle(None);
            }
        }
        screen::closed(self.follower.closed());
    }

    /// Manda o gesto da tela. O que ele muda chega pelo canal; se demora, a tela pergunta uma vez e segue.
    fn play(self: Rc<Self>, id: String, intent: String) {
        if let Some(why) = self.follower.held() {
            screen::settle(Some(why));
            return;
        }
        let n = self.plays.get() + 1;
        self.plays.set(n);
        // a mudança pode chegar pelo canal antes da resposta
        self.expecting.set(None);
        self.pending.set(Some(n));
        self.follower.gesture(false);
        let host = Rc::clone(&self);
        after(GIVE_UP_MS, move || {
            if host.pending.get() == Some(n) {
                host.pending.set(None);
                screen::settle(Some(
                    "Sem resposta da mesa: ela demorou a responder. A tela vai conferir.",
                ));
                host.catch_up();
            }
        });
        let before = self.follower.at();
        spawn_local(async move {
            let luck = js_sys::Math::random();
            let line = |t: &str| screen::refusal(t);
            let waiting = || self.pending.get() == Some(n);
            // o aviso da página antiga pode chegar entre um pedido e a repetição dele
            let wanted = || waiting() && !self.follower.old();
            let played = play(self.follower.session(), &id, &intent, luck, &wanted).await;
            // a tela já desistiu deste: se ele valeu, a mudança chega como as outras
            if !waiting() {
                return;
            }
            self.pending.set(None);
            self.follower.gesture(played == Played::Done);
            match played {
                Played::Dropped => screen::settle(self.follower.held()),
                Played::Done if self.follower.at() != before => screen::settle(None),
                Played::Done => {
                    self.expecting.set(Some(n));
                    after(CHANGE_MS, move || {
                        if self.expecting.get() == Some(n) {
                            self.expecting.set(None);
                            screen::settle(None);
                            self.catch_up();
                        }
                    });
                }
                Played::Refused(phrase) => screen::settle(Some(&line(&phrase))),
                Played::TooFast => {
                    screen::say("Devagar: espere um instante e tente de novo.");
                    after(COOL_MS, || {
                        screen::settle(Some("Devagar: espere um instante e tente de novo."));
                    });
                }
                Played::Closed => {
                    screen::settle(Some("O gesto não valeu: este combate foi encerrado."));
                    // o aviso do encerramento pode ter se perdido: quem diz é o banco
                    self.catch_up();
                }
                Played::Failed(why) => screen::settle(Some(&format!("O gesto não valeu: {why}."))),
                Played::Unsure(why) => {
                    screen::settle(Some(&format!(
                        "Sem resposta da mesa: {why}. A tela vai conferir."
                    )));
                    self.catch_up();
                }
            }
        });
    }

    /// Leva ao servidor um gesto de "Outra coisa…". O que o Confirmar declara chega pelo canal, como para todo o grupo.
    async fn petition(self: Rc<Self>, gesture: Gesture) -> Result<String, String> {
        // a página velha mostra números que já podem ser de outra peça
        if let Some(why) = self.follower.held().filter(|_| gesture != Gesture::Read) {
            return Err(why.trim_end_matches('.').to_owned());
        }
        petition(self.follower.session(), &gesture).await
    }

    /// Pede a ficha da peça.
    async fn sheet(self: Rc<Self>, piece: u32) -> Result<String, String> {
        // na página velha, o número já pode ser de outra peça
        if self.follower.old() {
            return Err(OLD.to_owned());
        }
        sheet(self.follower.session(), piece).await
    }

    fn tell(&self) {
        let trouble = self.trouble.borrow();
        screen::net_note(trouble.as_deref().or(self.channel.get()));
    }
}

impl Host for Player {
    fn session(&self) -> &BrowserSession {
        self.follower.session()
    }

    fn catch_up(self: Rc<Self>) {
        let (host, checks) = (Rc::clone(&self), self.checks.get());
        after(SLOW_MS, move || {
            if host.checks.get() == checks {
                *host.trouble.borrow_mut() =
                    Some(format!("O combate não está em dia: {TOO_LATE}."));
                host.tell();
            }
        });
        spawn_local(async move {
            let out = self.follower.catch_up(&|| self.show()).await;
            // a rede que cai depois não tira o aviso: só a tela em dia tira
            if matches!(out, Outcome::Old | Outcome::Fine) {
                screen::old_page(out == Outcome::Old);
            }
            if out == Outcome::Fine && self.follower.answers_gesture() {
                screen::in_step();
            }
            // a frase de abrir de novo traz outra antes da falha da rede
            let how = match &out {
                Outcome::Failed(why) if why.ends_with(NO_CONNECTION) => Check::Lost,
                _ => Check::Answered,
            };
            let trouble = match out {
                Outcome::Busy => return,
                Outcome::Fine | Outcome::Old => None,
                Outcome::Failed(why) => Some(format!("O combate não está em dia: {why}.")),
                Outcome::Broken => Some(BROKEN.to_owned()),
            };
            self.checks.set(self.checks.get().wrapping_add(1));
            *self.trouble.borrow_mut() = trouble;
            self.tell();
            if let Some(told) = self.told.get() {
                told(how);
            }
        });
    }

    fn checking(&self) -> bool {
        self.follower.checking()
    }

    fn on_checked(&self, told: Told) {
        let _ = self.told.set(told);
    }

    fn heard(self: Rc<Self>, event: &str, payload: &Value) -> bool {
        let missing = self.follower.hear(event, payload);
        self.show();
        if missing {
            self.catch_up();
        }
        true
    }

    fn closed(&self) -> bool {
        self.follower.closed()
    }

    fn note(&self, text: Option<&'static str>) {
        self.channel.set(text);
        self.tell();
    }

    /// O registro não existe nesta tela: o que importa está no aviso.
    fn log(&self, _: &str) {}
}
