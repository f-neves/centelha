//! O site do Centelha.
//!
//! As páginas do livro saem prontas em HTML no build (feature `ssr`, binário
//! `centelha-site`), com o texto inteiro: ler e buscar não dependem de
//! WebAssembly. As partes interativas são ilhas do Leptos (`#[island]`), que
//! hidratam no navegador (feature `hydrate`, biblioteca `cdylib`). As duas
//! features nunca se combinam (ADR 0003).

// Etapa 3 dos lints (ADR 0008): o grupo `pedantic` do clippy vale neste crate,
// com as quatro lints que a ADR deixa de fora. O grupo é ligado aqui porque o
// `[lints] workspace = true` do Cargo.toml não aceita acréscimo por crate.
#![deny(clippy::pedantic)]
#![allow(
    clippy::module_name_repetitions,
    clippy::missing_errors_doc,
    clippy::must_use_candidate,
    clippy::return_self_not_must_use
)]

// As ilhas que a página `ficha/` não usa ficam fora do WebAssembly dela
// (`#[cfg(not(feature = "sheet"))]`): cada `#[island]` é uma exportação do
// pacote, e sem o corte todas entram em todos. O gerador (`ssr`) e o pacote
// comum (`hydrate`) seguem com todas. A P2 confere que a ficha não pede ilha
// que o pacote dela não tem (`checkSheetIslands`).
#[cfg(not(feature = "sheet"))]
pub mod art_filter;
#[cfg(not(feature = "sheet"))]
pub mod back_to_top;
pub mod bookmarks;
pub mod cards;
#[cfg(any(feature = "ssr", feature = "sheet"))]
pub mod derived_calc;
#[cfg(not(feature = "sheet"))]
pub mod effect_tabs;
#[cfg(not(feature = "sheet"))]
pub mod equipment_filter;
#[cfg(not(feature = "sheet"))]
pub mod feat_tree;
#[cfg(not(feature = "sheet"))]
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
#[cfg(not(feature = "sheet"))]
pub mod tables;
#[cfg(not(feature = "sheet"))]
pub mod technique_filter;
#[cfg(any(feature = "ssr", feature = "sheet"))]
pub mod technique_pill;
pub mod theme;
pub mod toc;

#[cfg(feature = "ssr")]
pub mod site;
// O cliente do Supabase no navegador: só no pacote que o pedir (feature `supabase`).
#[cfg(feature = "supabase")]
pub mod supabase;

/// As variáveis de build com o endereço do projeto Supabase e a chave `anon`
/// (as mesmas do site atual). O gerador as lê e grava nas páginas; sem as
/// duas, as páginas saem sem o cliente e nada muda.
pub const SUPABASE_ENV_URL: &str = "PUBLIC_SUPABASE_URL";
pub const SUPABASE_ENV_ANON: &str = "PUBLIC_SUPABASE_ANON_KEY";
/// Os `<meta name>` do `<head>` que levam as duas ao navegador.
pub const SUPABASE_META_URL: &str = "centelha-supabase-url";
pub const SUPABASE_META_ANON: &str = "centelha-supabase-anon";

/// Ponto de entrada do navegador: o script de carga das ilhas chama esta
/// função depois de iniciar o WebAssembly e, em seguida, hidrata cada ilha.
#[cfg(feature = "hydrate")]
#[wasm_bindgen::prelude::wasm_bindgen]
pub fn hydrate() {
    leptos::mount::hydrate_islands();
}
