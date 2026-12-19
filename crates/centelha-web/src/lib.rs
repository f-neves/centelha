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
// (`#[cfg(not(feature = "sheet"))]`), e as que `bestiario/` e
// `bestiario/editor/` não usam, fora dos deles (features `bestiary` e
// `bestiary-editor`, tarefa 059; `recompensa/`, feature `reward`, tarefa 067; e `grid/`, feature `grid`, tarefa G003): cada `#[island]` é uma exportação do pacote, e
// sem o corte todas entram em todos. O gerador (`ssr`) e o pacote comum
// (`hydrate`) seguem com todas, menos as próprias da ficha e do bestiário. A
// P2 confere que a página não pede ilha que o pacote dela não tem
// (`checkSheetIslands`, `checkBestiaryIslands`).
// O link da conta no menu e a guarda de rota: em todos os pacotes (a casca de toda página os leva).
pub mod account_link;
#[cfg(not(any(
    feature = "sheet",
    feature = "bestiary",
    feature = "bestiary-editor",
    feature = "reward",
    feature = "grid",
    feature = "grid-mapa-sonda"
)))]
pub mod art_filter;
// O visor da galeria do Armorium (ADR 0014): só no pacote comum.
#[cfg(not(any(
    feature = "sheet",
    feature = "bestiary",
    feature = "bestiary-editor",
    feature = "reward",
    feature = "grid",
    feature = "grid-mapa-sonda"
)))]
pub mod armorium_viewer;
#[cfg(not(any(
    feature = "sheet",
    feature = "bestiary",
    feature = "bestiary-editor",
    feature = "reward",
    feature = "grid",
    feature = "grid-mapa-sonda"
)))]
pub mod back_to_top;
// Cada pacote é um só dos três cortes (o `xtask` tem um teste que confere os três pares): a ficha (`sheet`), o bestiário (`bestiary`) ou o editor do
// bestiário (`bestiary-editor`). Combinar dois deixaria as ilhas cortadas de um e o motor do outro no
// mesmo WebAssembly, que nenhuma página carrega: a compilação recusa.
#[cfg(all(feature = "sheet", feature = "bestiary"))]
compile_error!("as features `sheet` e `bestiary` não se combinam: cada uma é um pacote próprio");
#[cfg(all(feature = "bestiary-editor", feature = "sheet"))]
compile_error!(
    "as features `bestiary-editor` e `sheet` não se combinam: cada uma é um pacote próprio"
);
#[cfg(all(feature = "bestiary-editor", feature = "bestiary"))]
compile_error!(
    "as features `bestiary-editor` e `bestiary` não se combinam: cada uma é um pacote próprio"
);
#[cfg(all(feature = "reward", feature = "sheet"))]
compile_error!("as features `reward` e `sheet` não se combinam: cada uma é um pacote próprio");
#[cfg(all(feature = "reward", feature = "bestiary"))]
compile_error!("as features `reward` e `bestiary` não se combinam: cada uma é um pacote próprio");
#[cfg(all(feature = "reward", feature = "bestiary-editor"))]
compile_error!(
    "as features `reward` e `bestiary-editor` não se combinam: cada uma é um pacote próprio"
);
#[cfg(all(feature = "grid", feature = "sheet"))]
compile_error!("as features `grid` e `sheet` não se combinam: cada uma é um pacote próprio");
#[cfg(all(feature = "grid", feature = "bestiary"))]
compile_error!("as features `grid` e `bestiary` não se combinam: cada uma é um pacote próprio");
#[cfg(all(feature = "grid", feature = "bestiary-editor"))]
compile_error!(
    "as features `grid` e `bestiary-editor` não se combinam: cada uma é um pacote próprio"
);
#[cfg(all(feature = "grid-mapa-sonda", feature = "grid"))]
compile_error!(
    "as features `grid-mapa-sonda` e `grid` não se combinam: cada uma é um pacote próprio"
);
#[cfg(all(feature = "grid", feature = "reward"))]
compile_error!("as features `grid` e `reward` não se combinam: cada uma é um pacote próprio");

// O motor do editor do bestiário: no WebAssembly dele (feature `bestiary-editor`) e no gerador (`ssr`,
// que o testa e escreve os dados da página).
#[cfg(any(feature = "ssr", feature = "bestiary-editor"))]
pub mod bestiary_editor;
// A tela do editor do bestiário (a página `bestiario/editor/`, tarefa 059): o gerador desenha a
// casca, e o WebAssembly do editor a liga.
#[cfg(any(feature = "ssr", feature = "bestiary-editor"))]
pub mod bestiary_editor_screen;
// A montagem do bestiário só entra no WebAssembly dele (feature `bestiary`).
#[cfg(any(feature = "ssr", feature = "bestiary"))]
pub mod bestiary_mount;
pub mod bookmarks;
pub mod cards;
#[cfg(any(feature = "ssr", feature = "sheet"))]
pub mod derived_calc;
#[cfg(not(any(
    feature = "sheet",
    feature = "bestiary",
    feature = "bestiary-editor",
    feature = "reward",
    feature = "grid",
    feature = "grid-mapa-sonda"
)))]
pub mod effect_tabs;
#[cfg(not(any(
    feature = "sheet",
    feature = "bestiary",
    feature = "bestiary-editor",
    feature = "reward",
    feature = "grid",
    feature = "grid-mapa-sonda"
)))]
pub mod equipment_filter;
#[cfg(not(any(
    feature = "sheet",
    feature = "bestiary",
    feature = "bestiary-editor",
    feature = "reward",
    feature = "grid",
    feature = "grid-mapa-sonda"
)))]
pub mod feat_tree;
#[cfg(not(any(
    feature = "sheet",
    feature = "bestiary",
    feature = "bestiary-editor",
    feature = "reward",
    feature = "grid",
    feature = "grid-mapa-sonda"
)))]
pub mod markers;
#[cfg(not(any(
    feature = "bestiary",
    feature = "bestiary-editor",
    feature = "reward",
    feature = "grid",
    feature = "grid-mapa-sonda"
)))]
pub mod roller;
// O Grid local (tarefa G003): a ilha que liga o desenho (`centelha-grid-view`) só entra no WebAssembly dele
// (feature `grid`, `centelha_grid`); o gerador escreve a casca da página.
#[cfg(any(feature = "ssr", feature = "grid"))]
pub mod grid_screen;
// A sonda S4 do editor de mapas (tarefa G004, só no ramo da sonda): a ilha liga o `centelha-grid-mapa` na página
// `grid-mapa-sonda/`, num pacote próprio (feature `grid-mapa-sonda`).
#[cfg(any(feature = "ssr", feature = "grid-mapa-sonda"))]
pub mod grid_mapa_screen;
// A calculadora de recompensa só entra no WebAssembly dela (feature `reward`, tarefa 067); o gerador
// escreve com ela o resultado dos valores iniciais.
#[cfg(any(feature = "ssr", feature = "reward"))]
pub mod reward_calc;
pub mod scroll_shadow;
pub mod search;
pub mod search_match;
#[cfg(not(any(
    feature = "bestiary",
    feature = "bestiary-editor",
    feature = "reward",
    feature = "grid",
    feature = "grid-mapa-sonda"
)))]
pub mod shapes;
// A ficha só entra no WebAssembly dela (feature `sheet`); o gerador a desenha.
#[cfg(any(feature = "ssr", feature = "sheet"))]
pub mod sheet_editor;
pub mod shell;
pub mod sort;
pub mod spark;
#[cfg(not(any(
    feature = "sheet",
    feature = "bestiary",
    feature = "bestiary-editor",
    feature = "reward",
    feature = "grid",
    feature = "grid-mapa-sonda"
)))]
pub mod tables;
#[cfg(not(any(
    feature = "sheet",
    feature = "bestiary",
    feature = "bestiary-editor",
    feature = "reward",
    feature = "grid",
    feature = "grid-mapa-sonda"
)))]
pub mod technique_filter;
#[cfg(any(feature = "ssr", feature = "sheet"))]
pub mod technique_pill;
pub mod theme;
// O "Nesta página": a página `grid/` não tem sumário, e a ilha fica fora do pacote dela.
#[cfg(not(any(
    feature = "bestiary",
    feature = "bestiary-editor",
    feature = "grid",
    feature = "grid-mapa-sonda"
)))]
pub mod toc;
// O zoom a mais do visor de imagem: o do bestiário e o do Armorium.
#[cfg(any(feature = "sheet", feature = "bestiary", feature = "bestiary-editor"))]
mod ui_dialog;
pub mod zoom;

#[cfg(feature = "ssr")]
pub mod site;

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
    scroll_shadow::start();
}
