//! A cola do navegador (só no alvo wasm32): abre o combate de `mesa/jogador/?id=<uuid>` e o entrega à tela
//! (`centelha_grid_view::web::player`).

use centelha_grid_view::combat::is_uuid;
use centelha_grid_view::web::player as screen;
use centelha_mesa_rede::browser::{
    BrowserSession, BrowserStorage, META_ANON, META_URL, after, meta, now_ms,
};
use centelha_supabase::FetchTransport;
use wasm_bindgen::prelude::*;
use wasm_bindgen_futures::spawn_local;
use web_sys::UrlSearchParams;

use crate::open::{Closed, NOT_STARTED, open};

/// De quanto em quanto tempo se pergunta de novo pelo combate que ainda não começou, em milissegundos.
const ASK_AGAIN_MS: u32 = 30_000;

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
        Ok(seat) => screen::open(seat),
        Err(Closed::NotStarted) => {
            screen::show_notice(NOT_STARTED);
            after(ASK_AGAIN_MS, move || spawn_local(start(session)));
        }
        Err(Closed::Mismatch) => screen::show_notice(
            "O combate não abriu: o que o servidor mandou não bate com o que ele guardou. Recarregue a página.",
        ),
        Err(Closed::Why(text)) => screen::show_notice(&text),
    }
}
