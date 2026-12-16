//! A ilha do Grid local (tarefa G003): liga o desenho do `centelha-grid-view` no canvas da página `grid/`.
//!
//! A ilha mora no pacote próprio da página (feature `grid`, `centelha_grid`): o pacote comum, que todas as
//! páginas baixam, não leva o WebGL2. O gerador escreve a casca (o canvas, os rótulos, a barra e os dados).

use leptos::prelude::*;

/// Liga o desenho. Não desenha nada no gerador.
#[island]
pub fn GridScreen() -> impl IntoView {
    Effect::new(move |_| start());
}

#[cfg(feature = "grid")]
fn start() {
    centelha_grid_view::web::start();
}

#[cfg(not(feature = "grid"))]
fn start() {}
