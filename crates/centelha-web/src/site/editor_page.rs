//! A página do editor do bestiário, `bestiario/editor/` (tarefa 059): a casca da tela e os nove
//! blocos de dados (`editor_data`). A ilha `crate::bestiary_editor_screen` a liga.
//!
//! As peças são as da janela do site atual (`src/components/BestiaEditor.astro`, fonte fixada em
//! 0f0c6e3e): o campo da fonte, os valores calculados, a linha de estado, os botões e o "JSON para
//! exportar". No lugar do "Fechar", "← Voltar ao bestiário". Cada campo tem um rótulo de verdade
//! (`<label for>` ou `aria-labelledby` num texto à vista).
//!
//! A página fica fora da busca (`data-pagefind-ignore="all"` no `<main>`, sem `data-pagefind-body`)
//! e leva `noindex`; nenhum link do site leva a ela até a fase 3.

use leptos::prelude::*;

use super::nav;
use crate::bestiary_editor_screen::{BestiaryEditorScreen, ROOT_ID};

/// O caminho da página, sem o caminho base.
pub const PATH: &str = "bestiario/editor";

/// O título da página antes da ilha (que põe "Editar <nome>").
pub const TITLE: &str = "Editar criatura";

#[component]
#[expect(
    clippy::needless_pass_by_value,
    reason = "componente do Leptos: as props chegam por valor"
)]
pub fn EditorPage(base: String, data: Vec<(&'static str, String)>) -> impl IntoView {
    let back = nav::url(&base, "bestiario");
    let data = data
        .into_iter()
        .map(|(id, text)| view! { <script type="application/json" id=id inner_html=text></script> })
        .collect_view();
    view! {
        <div class="ed" id=ROOT_ID data-base=base>
            <h1 id="ed-titulo">{TITLE}</h1>
            <p class="ed-voltar"><a id="ed-voltar" href=back>"← Voltar ao bestiário"</a></p>
            <p>"Edite a fonte da criatura. Os valores de jogo são recalculados enquanto você escreve."</p>
            <div class="ed-colunas">
                <div class="ed-campo">
                    <label for="ed-fonte">"Fonte JSON"</label>
                    <textarea id="ed-fonte" spellcheck="false" autocomplete="off" aria-describedby="ed-validacao ed-problemas"></textarea>
                </div>
                <section class="ed-previa" aria-labelledby="ed-der-tit">
                    <h2 id="ed-der-tit">"Valores calculados"</h2>
                    <pre id="ed-der" tabindex="0" aria-labelledby="ed-der-tit"></pre>
                    <p id="ed-validacao" class="ed-validacao"></p>
                    <ul id="ed-problemas" class="ed-problemas" hidden></ul>
                    <button type="button" class="btn" id="ed-ir-erro" hidden>"Ir para o erro"</button>
                </section>
            </div>
            <p id="ed-status" class="ed-status" role="status"></p>
            <div class="ed-acoes">
                <button type="button" class="btn" id="ed-formatar">"Formatar"</button>
                <button type="button" class="btn" id="ed-salvar">"Salvar rascunho neste navegador"</button>
                <button type="button" class="btn" id="ed-apagar">"Apagar rascunho"</button>
                <button type="button" class="btn" id="ed-copiar">"Copiar JSON"</button>
                <label class="btn ed-importar">
                    "Importar JSON "
                    <input type="file" id="ed-arquivo" accept="application/json,.json"/>
                </label>
            </div>
            <details class="ed-exportar">
                <summary id="ed-json-tit">"JSON para exportar"</summary>
                <textarea id="ed-json" readonly aria-labelledby="ed-json-tit"></textarea>
            </details>
        </div>
        {data}
        <BestiaryEditorScreen/>
    }
}
