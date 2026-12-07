//! Os blocos de dados da página `marcadores/`: o que a lista precisa de cada Técnica e de cada Arte
//! (`centelha_data::markers`), um `<script type="application/json">` por bloco, como os da ficha e os do
//! editor do bestiário. A tela (do Frontend) lê cada bloco pelo `id` daqui.

use std::path::Path;

use centelha_data::{MarkerBlocks, load_marker_blocks};

use super::SiteError;

/// O `id` do `<script>` das Técnicas.
pub const TECHNIQUES_ID: &str = "marcadores-tecnicas";
/// O `id` do `<script>` das Artes.
pub const ARTS_ID: &str = "marcadores-artes";

fn blocks(b: MarkerBlocks) -> Vec<(&'static str, String)> {
    // pronto para ir dentro de um `<script>`: `</` vira `<\/`, que o JSON lê igual
    [(TECHNIQUES_ID, b.techniques), (ARTS_ID, b.arts)]
        .into_iter()
        .map(|(id, text)| (id, text.replace("</", r"<\/")))
        .collect()
}

/// Os dois blocos de dados da página, lidos de `content/data/`.
pub fn load_data(content_dir: &Path) -> Result<Vec<(&'static str, String)>, SiteError> {
    Ok(blocks(load_marker_blocks(content_dir)?))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_blocks_are_ready_for_a_script_tag_and_read_back() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../content");
        let data = load_data(&dir).unwrap();
        assert_eq!(
            data.iter().map(|(id, _)| *id).collect::<Vec<_>>(),
            [TECHNIQUES_ID, ARTS_ID]
        );
        for (_, text) in &data {
            assert!(!text.contains("</"));
        }
        assert!(
            centelha_data::parse_marker_techniques(&data[0].1)
                .unwrap()
                .len()
                > 400
        );
        assert_eq!(
            centelha_data::parse_marker_arts(&data[1].1).unwrap().len(),
            24
        );
    }
}
