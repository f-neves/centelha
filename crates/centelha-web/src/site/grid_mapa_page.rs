//! A página `grid-mapa-sonda/` (tarefa G004, só no ramo da sonda S4): o editor de mapas para as medidas no
//! navegador. Fora do menu e da busca, com `noindex`, e nenhuma página leva a ela.
//!
//! Os `id` repetem os de `centelha_grid_mapa::ids` (o gerador não depende do crate da sonda).

use leptos::prelude::*;

use crate::grid_mapa_screen::GridMapaScreen;

/// O caminho da página, sem o caminho base.
pub const PATH: &str = "grid-mapa-sonda";

pub const TITLE: &str = "Grid: editor de mapas (sonda)";

pub const DESCRIPTION: &str = "Sonda do editor de mapas do Grid: imagem, regiões, muros, portas, pincel, importação UVTT e compilação.";

/// `grid-mapa-sonda/`.
#[component]
pub fn GridMapaPage() -> impl IntoView {
    view! {
        <h1>{TITLE}</h1>
        <p class="grid-aviso" role="note">
            <strong>"Sonda."</strong>
            " Tudo roda só neste navegador. O rascunho fica guardado neste navegador a cada 5 segundos."
        </p>
        <div role="group" aria-label="Arquivos">
            <label>"Imagem " <input type="file" id="ms-imagem" accept="image/*"/></label>
            " "
            <label>"UVTT " <input type="file" id="ms-uvtt" accept=".dd2vtt,.uvtt,.df2vtt,.json"/></label>
            " "
            <label>"Quadrado (cm) " <input type="number" id="ms-quadrado" value="150" min="50" max="500" size="4"/></label>
            " "
            <label>"Abrir mapa.json " <input type="file" id="ms-abrir" accept=".json"/></label>
        </div>
        <div role="group" aria-label="Ferramentas">
            <button type="button" class="btn" id="ms-f-escala" aria-pressed="false">"Escala"</button>
            <label>" distância (m) " <input type="text" id="ms-distancia" value="1,5" size="4"/></label>
            " "
            <button type="button" class="btn" id="ms-f-poligono" aria-pressed="true">"Polígono"</button>
            <button type="button" class="btn" id="ms-f-pincel" aria-pressed="false">"Pincel"</button>
            <label>" tipo "
                <select id="ms-tipo">
                    <option value="piso">"Piso"</option>
                    <option value="dificil">"Terreno difícil"</option>
                </select>
            </label>
            <label>" altura (cm) " <input type="number" id="ms-altura" value="" size="4"/></label>
            " "
            <button type="button" class="btn" id="ms-f-muro" aria-pressed="false">"Muro"</button>
            <button type="button" class="btn" id="ms-f-porta" aria-pressed="false">"Porta"</button>
            <button type="button" class="btn" id="ms-f-janela" aria-pressed="false">"Janela"</button>
            <button type="button" class="btn" id="ms-f-secreta" aria-pressed="false">"Porta secreta"</button>
            <button type="button" class="btn" id="ms-f-mover" aria-pressed="false">"Mover a vista"</button>
        </div>
        <div role="group" aria-label="Ações">
            <button type="button" class="btn" id="ms-desfazer">"Desfazer"</button>
            <button type="button" class="btn" id="ms-refazer">"Refazer"</button>
            <button type="button" class="btn" id="ms-compilar">"Compilar"</button>
            <button type="button" class="btn" id="ms-gravar">"Gravar mapa.json"</button>
            <button type="button" class="btn" id="ms-gravar-compilado">"Gravar o compilado"</button>
            <button type="button" class="btn" id="ms-gravar-imagem">"Gravar a imagem (WebP)"</button>
            <button type="button" class="btn" id="ms-medir">"Medir"</button>
        </div>
        <p class="grid-passo" id="ms-estado" role="status"></p>
        <div class="grid-palco">
            <canvas id="ms-tela" class="grid-tela" aria-label="O mapa em edição"></canvas>
        </div>
        <p class="muted">"Polígono: clique ponto a ponto e feche no primeiro ponto, com clique duplo ou Enter. Muro: clique os pontos e termine com clique duplo ou Enter. Porta, janela e porta secreta: clique sobre um muro numa ponta do vão e depois na outra. O encaixe prende no vértice, na aresta e nos ângulos de 45 graus. Botão direito ou Shift arrasta a vista; a roda aproxima. Ctrl+Z desfaz, Ctrl+Y refaz, Esc cancela."</p>
        <details>
            <summary>"Os números da medida"</summary>
            <pre id="ms-saida" style="white-space: pre-wrap; max-height: 30rem; overflow: auto"></pre>
        </details>
        <GridMapaScreen/>
    }
}
