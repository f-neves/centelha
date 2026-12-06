//! O site do Centelha.
//!
//! As páginas do livro saem prontas em HTML no build (feature `ssr`, binário
//! `centelha-site`), com o texto inteiro: ler e buscar não dependem de
//! WebAssembly. As partes interativas são ilhas do Leptos (`#[island]`), que
//! hidratam no navegador (feature `hydrate`, biblioteca `cdylib`). As duas
//! features nunca se combinam (ADR 0003).

pub mod art_filter;
pub mod back_to_top;
pub mod bookmarks;
pub mod cards;
pub mod effect_tabs;
pub mod equipment_filter;
pub mod feat_tree;
pub mod markers;
pub mod roller;
pub mod search;
pub mod search_match;
pub mod shapes;
// A ficha só entra no WebAssembly dela (feature `sheet`); o gerador a desenha.
#[cfg(any(feature = "ssr", feature = "sheet"))]
pub mod sheet_editor;
pub mod shell;
pub mod sort;
pub mod spark;
pub mod tables;
pub mod technique_filter;
#[cfg(any(feature = "ssr", feature = "sheet"))]
pub mod technique_pill;
pub mod theme;
pub mod toc;

#[cfg(feature = "ssr")]
pub mod site;

/// Ponto de entrada do navegador: o script de carga das ilhas chama esta
/// função depois de iniciar o WebAssembly e, em seguida, hidrata cada ilha.
#[cfg(feature = "hydrate")]
#[wasm_bindgen::prelude::wasm_bindgen]
pub fn hydrate() {
    leptos::mount::hydrate_islands();
}
