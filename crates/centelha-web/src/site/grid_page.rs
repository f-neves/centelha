//! A página `grid/` (tarefa G003): o Grid local que o autor acompanha, numa versão de teste. Fica fora do menu e
//! da busca, com `noindex`, e nenhuma página leva a ela.
//!
//! Tudo roda no navegador, sem servidor e sem conta: a cena fixa (o mapa de teste, os muros, as peças) e o
//! desenho em WebGL2 do `centelha-grid-view`. As ilustrações das peças são as do próprio bestiário
//! (`bestiario/<id>_criatura.webp`), inteiras; o mapa é uma imagem gerada para o teste (`tools/grid/mapa-teste.py`).

use std::path::Path;

use centelha_grid_view::ids;
use leptos::prelude::*;
use leptos::serde_json::{Value, json};

use super::bestiary::{CardTop, webp_size};
use super::{SiteError, io_error};
use crate::grid_screen::GridScreen;

/// O caminho da página, sem o caminho base.
pub const PATH: &str = "grid";

pub const TITLE: &str = "Grid: versão de teste";

pub const DESCRIPTION: &str = "Versão de teste do Grid, o tabuleiro meio 3D do Centelha: a cena de exemplo, desenhada no navegador.";

/// O mapa de teste, gravado em `dist/` byte a byte.
pub const MAP_FILE: &str = "assets/grid/mapa-teste.webp";
pub const MAP_BYTES: &[u8] = include_bytes!("../../art/grid/mapa-teste.webp");

/// Quantas ilustrações a página oferece (a cena maior tem 60 peças).
pub const ARTS: usize = 60;

/// O bloco de dados da página: o endereço do mapa e as primeiras [`ARTS`] ilustrações do bestiário, em ordem
/// de nome de arquivo, com o tamanho original e o nome da criatura.
pub fn data_json(content_dir: &Path, base: &str, cards: &[CardTop]) -> Result<String, SiteError> {
    let dir = content_dir.join("public").join("bestiario");
    let mut files: Vec<String> = std::fs::read_dir(&dir)
        .map_err(io_error(&dir))?
        .filter_map(Result::ok)
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|f| f.ends_with("_criatura.webp"))
        .collect();
    files.sort();
    let mut arts = Vec::with_capacity(ARTS);
    for file in files.into_iter().take(ARTS) {
        let path = dir.join(&file);
        let bytes = std::fs::read(&path).map_err(io_error(&path))?;
        let Some((w, h)) = webp_size(&bytes) else {
            continue;
        };
        let id = file.trim_end_matches("_criatura.webp");
        let name = cards
            .iter()
            .find(|c| c.id == id)
            .map_or_else(|| id.replace('-', " "), |c| c.name.clone());
        arts.push(
            json!({ "nome": name, "src": format!("{base}bestiario/{file}"), "w": w, "h": h }),
        );
    }
    let data = json!({ "mapa": format!("{base}{MAP_FILE}"), "artes": Value::Array(arts) });
    // Dentro de <script>, `</` fecharia a etiqueta.
    Ok(data.to_string().replace("</", "<\\/"))
}

/// `grid/`.
#[component]
pub fn GridPage(data: String) -> impl IntoView {
    view! {
        <p class="grid-aviso" role="note">
            <strong>"Versão de teste."</strong>
            " Esta página mostra o desenho do Grid enquanto ele é construído. Tudo roda só neste navegador: nada é salvo, e não há outros jogadores."
        </p>
        <h1>{TITLE}</h1>
        <p class="lead">"Uma cena de exemplo: um mapa de 30 × 20 metros com três níveis de chão, duas rampas, muros, peças com as ilustrações do bestiário, duas áreas e um caminho."</p>
        <div class="grid-palco" id=ids::STAGE>
            <canvas id=ids::CANVAS class="grid-tela" aria-label="O tabuleiro da cena de exemplo, desenhado em 3D"></canvas>
            <div class="grid-rotulos" aria-hidden="true">
                <span class="grid-rotulo" id=ids::LABELS[0] hidden></span>
                <span class="grid-rotulo" id=ids::LABELS[1] hidden></span>
            </div>
            <p class="grid-erro" id=ids::ERROR role="alert" hidden></p>
        </div>
        <div class="grid-barra">
            <p class="grid-qualidade" id=ids::QUALITY></p>
            <button type="button" class="btn" id=ids::MEASURE>"Medir"</button>
            <p class="grid-passo" id=ids::STEP role="status"></p>
        </div>
        <p class="muted">"Arraste para girar a câmera; com o botão direito (ou com Shift), arraste o mapa; a roda do mouse aproxima e afasta. Clique numa peça para escolhê-la; clique no chão para soltar."</p>
        <details class="grid-numeros">
            <summary>"Os números da medida"</summary>
            <p class="muted">"O botão Medir gira a câmera, pede 20 cliques e deixa a cena parada por um minuto; depois os números aparecem aqui, para copiar."</p>
            <textarea id=ids::NUMBERS readonly rows="14" aria-label="Os números da medida"></textarea>
        </details>
        <script type="application/json" id=ids::DATA inner_html=data></script>
        <GridScreen/>
    }
}
