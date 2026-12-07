//! Os blocos de dados da página do editor do bestiário (`bestiario/editor/`).
//!
//! O gerador escreve na página só o que o editor lê de cada catálogo (os dados enxutos de
//! `centelha_data::editor_data`), um `<script type="application/json">` por catálogo, como faz com
//! os da ficha (`sheet_page::load_data`). A tela, que é do Frontend, lê cada bloco pelo `id` daqui e
//! passa os textos ao `bestiary_editor::Editor::load`.

use std::path::Path;

use centelha_data::editor_data::{EditorBlocks, load_editor_blocks};

use super::SiteError;

/// O `id` do `<script>` de cada catálogo, na ordem de `Editor::load`.
pub const EDITOR_DATA_IDS: [&str; 9] = [
    "editor-regras",
    "editor-armas",
    "editor-armaduras",
    "editor-escudos",
    "editor-habilidades",
    "editor-tecnicas",
    "editor-artes",
    "editor-efeitos",
    "editor-elementos",
];

fn blocks(b: EditorBlocks) -> Vec<(&'static str, String)> {
    let texts = [
        b.rules,
        b.weapons,
        b.armors,
        b.shields,
        b.skills,
        b.techniques,
        b.arts,
        b.effects,
        b.element_vocab,
    ];
    EDITOR_DATA_IDS
        .into_iter()
        .zip(texts)
        // pronto para ir dentro de um `<script>`: `</` vira `<\/`, que o JSON lê igual
        .map(|(id, text)| (id, text.replace("</", r"<\/")))
        .collect()
}

/// Os nove blocos de dados da página do editor, lidos de `content/data/`.
pub fn load_data(content_dir: &Path) -> Result<Vec<(&'static str, String)>, SiteError> {
    Ok(blocks(load_editor_blocks(content_dir)?))
}
