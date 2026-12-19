//! A ilha da sonda S4 (tarefa G004, só no ramo da sonda): liga o editor de mapas do `centelha-grid-mapa` na
//! página `grid-mapa-sonda/`. O pacote é próprio (feature `grid-mapa-sonda`); o gerador escreve a casca.

use leptos::prelude::*;

/// Liga o editor. Não desenha nada no gerador.
#[island]
pub fn GridMapaScreen() -> impl IntoView {
    Effect::new(move |_| start());
}

#[cfg(feature = "grid-mapa-sonda")]
fn start() {
    centelha_grid_mapa::web::start();
}

#[cfg(not(feature = "grid-mapa-sonda"))]
fn start() {}
