//! A cola do navegador (só no alvo wasm32): liga a rede do Mestre (`net`) e o canal comum (`centelha-mesa-rede`) à tela
//! de `mesa/combate/` (`centelha_grid_view::web::mesa`). Nada aqui decide regra: quem decide é a rede (o que mandar, o
//! que ler, quando tentar de novo) e o motor (o que vale no combate).
//!
//! A rota `mesa/combate/?id=<uuid>` abre o combate de verdade: o estado e o mapa pelo banco, os gestos pela função
//! `mesa-intencao`, e os eventos de outras telas pelo canal do combate, com o pulso de 30 s se o canal não abre.
//! O pacote de prova abre também os combates de teste, com o servidor de mentira.

use std::cell::{Cell, OnceCell};
use std::rc::Rc;

use centelha_grid::clock::Mode;
use centelha_grid_view::mesa::{Batch, Fed, Table, is_uuid};
use centelha_grid_view::unread::Unread;
use centelha_grid_view::web::mesa as screen;
use centelha_mesa_rede::browser::{
    BrowserSession, BrowserStorage, Host, META_ANON, META_URL, Told, Wire, meta, now_ms,
};
use centelha_mesa_rede::channel::{Check, Input, master_topic};
use centelha_mesa_rede::session::NO_CONNECTION;
use centelha_supabase::FetchTransport;
use serde_json::Value;
use wasm_bindgen::prelude::*;
use wasm_bindgen_futures::spawn_local;
use web_sys::UrlSearchParams;

use crate::net::live::{RealTransport, Remote};
use crate::net::sync::{Catcher, Outcome, Sink};

/// Monta `mesa/combate/`: o módulo da página a chama com o caminho base do site, depois de carregar o pacote.
#[wasm_bindgen]
pub async fn mesa_combate_montar(base: String) {
    // o pacote de prova abre também os combates de teste; o comentário fica aqui dentro porque o de cima vai para a cola
    #[cfg(feature = "prova")]
    if screen::proof::opened(&base).await {
        return;
    }
    let _ = base;
    start_real().await;
}

// ------------------------------------------------------------ a sessão e o endereço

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
        Ok(Some(t)) => t,
        Ok(None) => {
            screen::apart();
            return;
        }
        Err(Unread::Old) => {
            screen::old_page();
            return;
        }
        Err(Unread::Why(why)) => {
            screen::show_notice(&format!("O combate não abriu: {why}."));
            return;
        }
    };
    let host = Rc::new(Master {
        remote: Rc::new(remote),
        catcher: Catcher::new(),
        offline: Cell::new(false),
        told: OnceCell::new(),
    });
    let unsure = {
        let host = Rc::clone(&host);
        Rc::new(move || Rc::clone(&host).catch_up())
    };
    // a resposta que chega com um buraco de número (algo que o canal não avisou) pede a conferência na hora
    let gap = {
        let host = Rc::clone(&host);
        Rc::new(move || Rc::clone(&host).catch_up())
    };
    screen::open_real(
        table,
        Rc::new(RealTransport::new(Rc::clone(&host.remote), unsure)),
        gap,
    );
    screen::closed(host.remote.closed());
    Rc::new(Wire::new(host)).dispatch(Input::Start);
}

/// O combate pelo banco: o estado de agora, o mapa e todos os eventos, refeitos pelo `replay` do motor. O hash do
/// estado refeito tem de ser o que o banco guardou: se não é, nada.
async fn load(remote: &Real) -> Result<Option<Table>, Unread> {
    let opened = remote.open().await?;
    let mode = match opened.system.as_str() {
        "pgr" => Mode::Pgr,
        "simplificado" => Mode::Simplified,
        // um sistema que esta página ainda não tem
        _ => return Err(Unread::Old),
    };
    let map = remote.map_text(&opened.map).await?;
    let events = remote.events_since(0).await?;
    let table = Table::open(&map, mode, &format!("[{}]", events.events.join(",")))?;
    // um evento que entrou entre as duas leituras muda o último número: aí não há o que conferir
    let apart = table.seq() == opened.seq && table.hash_text() != opened.hash;
    Ok((!apart).then_some(table))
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

/// A página do Mestre, para o canal.
struct Master {
    remote: Rc<Real>,
    catcher: Catcher,
    /// A última conferência não chegou ao servidor (o registro diz uma vez só).
    offline: Cell<bool>,
    /// O canal, que quer saber como cada conferência acabou.
    told: OnceCell<Told>,
}

impl Host for Master {
    fn session(&self) -> &BrowserSession {
        self.remote.session()
    }

    /// Confere a tela com o servidor (os eventos depois do último que a tela conhece).
    fn catch_up(self: Rc<Self>) {
        spawn_local(async move {
            // a que se junta à que corre não sabe como ela acaba: quem conta é a primeira
            let joined = self.catcher.running();
            let out = self.catcher.run(&*self.remote, &ScreenSink).await;
            if joined {
                return;
            }
            screen::closed(self.remote.closed());
            screen::checked();
            let how = match &out {
                Outcome::Offline(why) if why == NO_CONNECTION => Check::Lost,
                _ => Check::Answered,
            };
            match out {
                Outcome::Offline(why) => {
                    if !self.offline.replace(true) {
                        screen::log_line(&format!("Sem conexão com a mesa: {why}."));
                    }
                }
                Outcome::Broken => screen::log_line(
                    "A tela perdeu eventos da mesa: recarregue a página para abrir de novo.",
                ),
                Outcome::Applied(_) | Outcome::Quiet => {
                    if self.offline.replace(false) {
                        screen::log_line("A conexão com a mesa voltou.");
                    }
                }
                // o aviso da página antiga já está na tela
                Outcome::Busy | Outcome::Old => {}
            }
            if let Some(told) = self.told.get() {
                told(how);
            }
        });
    }

    fn checking(&self) -> bool {
        self.catcher.running()
    }

    fn on_checked(&self, told: Told) {
        let _ = self.told.set(told);
    }

    /// O encerrar e o reabrir, e o número do último evento, pelo canal do Mestre: o canal avisa, e quem diz é o banco.
    fn heard(self: Rc<Self>, event: &str, payload: &Value) -> bool {
        let news = match event {
            "combate" => true,
            // o evento que a tela já tem (o gesto dela mesma) não pede nada
            "seq" => payload["s"].as_u64() > screen::known_seq(),
            _ => return false,
        };
        if news {
            self.catch_up();
        }
        true
    }

    fn extra_topic(&self) -> Option<String> {
        Some(master_topic(self.remote.session().combat()))
    }

    fn closed(&self) -> bool {
        self.remote.closed()
    }

    fn note(&self, text: Option<&'static str>) {
        screen::net_note(text);
    }

    fn log(&self, line: &str) {
        screen::log_line(line);
    }
}
