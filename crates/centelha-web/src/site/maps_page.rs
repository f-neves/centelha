//! A página `mesa/mapas/` (ADR 0023): os mapas que o Mestre desenhou nesta mesa. Ela tem a casca das páginas da mesa
//! ([`super::table_page::TablePageView`]) e o pacote próprio (`centelha-meus-mapas`), mas não está na barra de abas:
//! quem leva a ela é o link "Meus mapas" do Escudo, que só aparece quando o banco tem onde guardá-los. O endereço é `mesa/mapas?id=<mesa>`; com
//! `&desenho=<mapa>`, a lista dá lugar ao editor.

use leptos::prelude::*;

use super::table_page::TablePage;

/// A página. Fica fora de [`super::table_page::PAGES`], que são as abas.
pub const PAGE: TablePage = TablePage {
    tab: "mapas",
    path: "mesa/mapas",
    title: "Meus mapas",
    description: "Os mapas que o Mestre desenhou para a mesa.",
    name: "Mapas",
    icon: "⛰",
    hint: "Mapas e cenas, com pinos",
    master_only: true,
};

/// As ferramentas do editor: o `data-ferramenta`, o nome, a tecla e o que fazer com ela.
const TOOLS: [(&str, &str, &str, &str); 11] = [
    (
        "escolher",
        "Escolher",
        "E",
        "Clique numa parte, ou arraste um retângulo em volta de várias",
    ),
    (
        "sala",
        "Sala",
        "S",
        "Arraste de um canto ao outro: o piso e os quatro muros",
    ),
    (
        "muro",
        "Muro",
        "M",
        "Clique ponto a ponto. Esc ou duplo clique termina",
    ),
    ("porta", "Porta", "P", "Clique num muro"),
    ("janela", "Janela", "J", "Clique num muro"),
    (
        "piso",
        "Piso",
        "I",
        "Arraste um retângulo, ou clique ponto a ponto e feche no primeiro",
    ),
    (
        "terreno",
        "Terreno difícil",
        "T",
        "Arraste um retângulo, ou clique ponto a ponto e feche no primeiro",
    ),
    (
        "nivel",
        "Nível",
        "V",
        "Um piso com altura: arraste um retângulo, ou clique ponto a ponto e feche no primeiro",
    ),
    ("rampa", "Rampa", "R", "Arraste de baixo para o alto"),
    (
        "beira",
        "Beira",
        "B",
        "Barra a passagem e não tapa a visão. Clique ponto a ponto; Esc ou duplo clique termina",
    ),
    (
        "objeto",
        "Objeto",
        "O",
        "Mesa, caixote, barril e outros: escolha o tipo ao lado e clique no mapa. G gira antes de pôr",
    ),
];

/// Os botões do alto do editor: o `data-faz` e o nome.
const ACTS: [(&str, &str); 7] = [
    ("desfazer", "Desfazer"),
    ("refazer", "Refazer"),
    ("ver-tudo", "Ver tudo"),
    ("grupo", "Ver como o grupo"),
    ("salvar", "Salvar"),
    ("baixar", "Baixar"),
    ("combate", "Abrir combate"),
];

/// O editor, escondido até o endereço pedir um mapa. O que muda nele é do pacote.
fn editor() -> impl IntoView {
    view! {
        <section class="bloco" id="mapa-editor" hidden>
            <div class="bloco-cab">
                <h2 id="mapa-nome">"Mapa"</h2>
                <a id="mapa-voltar" class="btn mini" href="#">"Voltar à lista"</a>
            </div>
            <p class="nota-mini mapa-dito"><span id="mapa-fala" role="status">"Abrindo o mapa…"</span>" "
                <a id="mapa-link" href="#" target="_blank" rel="noopener" hidden></a></p>
            <p id="mapa-conflito" class="bloco-acoes" hidden>
                <button type="button" class="btn mini" data-faz="outro">"Guardar como outro mapa"</button>
                <button type="button" class="btn mini" id="mapa-reabrir" data-faz="reabrir">"Abrir o que está guardado"</button>
            </p>
            <div id="mapa-trabalho" hidden>
                <div class="mapa-barra">
                    <div class="bloco-acoes" role="group" aria-label="Ferramentas">
                        {TOOLS
                            .iter()
                            .map(|(id, name, key, about)| view! {
                                <button type="button" class="btn mini" data-ferramenta=*id aria-pressed="false"
                                    title=format!("{about} ({key})")>{*name}</button>
                            })
                            .collect_view()}
                    </div>
                    <div class="bloco-acoes" role="group" aria-label="Mapa">
                        {ACTS
                            .iter()
                            .map(|(id, name)| view! { <button type="button" class="btn mini" data-faz=*id>{*name}</button> })
                            .collect_view()}
                    </div>
                </div>
                <div class="mapa-mesa">
                    <canvas id="mapa-tela" tabindex="0" role="application" aria-label="O desenho do mapa, visto de cima"
                        aria-describedby="mapa-ajuda"></canvas>
                    <div class="mapa-lado">
                        <div id="mapa-quadro" role="group" aria-label="O que está escolhido"></div>
                        <input type="file" id="mapa-imagem" accept="image/png,image/jpeg,image/webp,image/avif,image/gif"
                            aria-label="Imagem de fundo" hidden/>
                        <h3>"Conferência"</h3>
                        <div id="mapa-erros"></div>
                    </div>
                </div>
                <details id="mapa-ajuda" class="nota-mini">
                    <summary>"Como usar"</summary>
                    <p>"A roda aproxima, e o botão direito arrasta o mapa. Alt desliga o encaixe; Shift junta à escolha.
                        Com o foco no desenho: N passa à parte seguinte, as setas movem 10 cm (com Shift, 1 m), G gira,
                        Delete apaga, + e − aproximam e 0 mostra tudo. Ctrl ou Cmd com Z desfaz, com D copia e com S salva.
                        O mapa só se guarda quando você salva."</p>
                </details>
            </div>
        </section>
    }
}

/// O corpo: o formulário do mapa novo (escondido até a lista chegar), a lista e a fala dos botões. Os `id` são os de
/// `centelha_telas::mapas`.
pub(super) fn body(base: &str) -> impl IntoView + use<> {
    view! {
        <section class="bloco" id="mapas-bloco">
            <div class="bloco-cab"><h2>"Meus mapas " <small>"· só o Mestre vê"</small></h2></div>
            <form id="mapas-novo" class="cb-novo" autocomplete="off" hidden>
                <label for="mapas-nome">"Nome"</label>
                <input type="text" id="mapas-nome" maxlength="120" required/>
                <label for="mapas-origem">"Partir de"</label>
                <select id="mapas-origem">
                    <option value="">"Em branco: 20 × 15 m"</option>
                    {super::ready_maps::options()}
                </select>
                <button class="btn mini" type="submit">"Criar mapa"</button>
                <button id="mapas-abrir" class="btn mini" type="button">"Abrir arquivo…"</button>
                <input type="file" id="mapas-arquivo" accept=".json,application/json" aria-label="Arquivo do mapa" hidden/>
                {super::ready_maps::plan(base, "mapas-origem")}
            </form>
            <p class="nota-mini"><span id="mapas-fala" role="status"></span>" "<a id="mapas-link" href="#" hidden></a></p>
            <div id="mapas-lista"><p class="vazio">"Carregando os mapas…"</p></div>
            <div id="mapas-sobras" hidden>
                <h3>"Imagens de fundo sem uso"</h3>
                <p class="nota-mini">"Trocar ou tirar a imagem de um mapa não a apaga. Cada mesa guarda até 20 imagens e 40 MB."</p>
                <p><button id="mapas-sobras-ver" class="btn mini" type="button">"Procurar as sem uso"</button>" "
                    <span id="mapas-sobras-fala" class="nota-mini" role="status"></span></p>
                <div id="mapas-sobras-lista"></div>
            </div>
        </section>
        {editor()}
    }
}
