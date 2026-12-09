//! A página `marcadores/` (Meus Marcadores): a lista do que o leitor marcou com o ☆ neste aparelho.
//!
//! Port de `src/pages/marcadores.astro` do site atual. O gerador escreve o título, o aviso, o lugar da
//! lista e os dois blocos de dados enxutos (`marker_data`: por Técnica `[id, nome, caminho, nível]`, por
//! Arte `[id, nome, categoria]`); a ilha `Markers`, a mesma que liga os ☆ das outras páginas, escreve a
//! lista a partir de `centelha:marcadores` e a refaz a cada mudança. O site atual põe o `tecnicas.json` e
//! o `artes.json` inteiros no JavaScript da página; aqui vão só os dois blocos.
//!
//! Diferenças de propósito (tarefa 067): a frase da lista vazia já vem no HTML (quem nunca marcou nada,
//! o caso comum, vê a página igual antes e depois da ilha); o ★ de remover diz o que remove ("Remover <nome> dos
//! marcadores"), e depois de remover o foco vai para a lista, no lugar do botão que sumiu, e não se perde.

use centelha_engine::markers::NOTHING_MARKED;
use leptos::prelude::*;

use super::marker_data::{ARTS_ID, TECHNIQUES_ID};
use crate::markers::{LIST_ID, Markers};

/// O caminho da página.
pub const PATH: &str = "marcadores";
/// O título.
pub const TITLE: &str = "Meus Marcadores";
/// A descrição.
pub const DESCRIPTION: &str = "As Técnicas, Artes e regras que você favoritou neste aparelho.";

/// `marcadores/`.
#[component]
pub fn MarkersPage(base: String, data: Vec<(&'static str, String)>) -> impl IntoView {
    debug_assert!(data.iter().any(|(id, _)| *id == TECHNIQUES_ID));
    debug_assert!(data.iter().any(|(id, _)| *id == ARTS_ID));
    let data = data
        .into_iter()
        .map(|(id, text)| view! { <script type="application/json" id=id inner_html=text></script> })
        .collect_view();
    view! {
        <h1>{TITLE}</h1>
        <p class="muted">
            "Os favoritos ficam salvos " <strong>"apenas neste aparelho/navegador"</strong>
            " (não sincronizam entre dispositivos)."
        </p>
        <div id=LIST_ID data-base=base tabindex="-1"><p class="muted">{NOTHING_MARKED}</p></div>
        {data}
        <Markers/>
    }
}
