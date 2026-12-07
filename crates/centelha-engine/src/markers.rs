//! A lista da página `marcadores/` (`src/pages/marcadores.astro` do site atual): do que o leitor marcou
//! (a lista de textos `tipo:id` de `centelha:marcadores`), as Técnicas e as Artes que a página escreve.
//!
//! A página escreve primeiro as Técnicas e depois as Artes, cada grupo na **ordem em que foram marcadas**
//! (a da lista guardada, e não a do catálogo); um id que o catálogo não tem fica fora, em silêncio; sem nada
//! marcado, a frase [`NOTHING_MARKED`]; com marcas mas nenhuma que o catálogo reconheça, a frase
//! [`NOTHING_AVAILABLE`]. O desenho de cada item (o nome com link, o nível ou a categoria, o botão ★) é da
//! página; os dados vêm do bloco de `centelha_data::markers`.

use centelha_data::{MarkerArt, MarkerTechnique};

/// O que a página diz sem nada marcado.
pub const NOTHING_MARKED: &str = "Nada marcado ainda. Clique no ☆ ao lado de uma Técnica ou Arte.";
/// O que a página diz quando nenhum id marcado está no catálogo.
pub const NOTHING_AVAILABLE: &str = "Nenhum marcador disponível nos módulos ativos.";

/// O que a página escreve.
#[derive(Debug, Clone, PartialEq)]
pub enum MarkerList<'a> {
    /// A lista guardada está vazia.
    NothingMarked,
    /// Há marcas, mas nenhuma está no catálogo.
    NothingAvailable,
    /// As Técnicas e as Artes marcadas, na ordem da lista guardada.
    Items {
        techniques: Vec<&'a MarkerTechnique>,
        arts: Vec<&'a MarkerArt>,
    },
}

/// A lista da página para os ids marcados (`tecnica:<id>` e `arte:<id>`; os outros tipos são ignorados).
pub fn marker_list<'a>(
    ids: &[String],
    techniques: &'a [MarkerTechnique],
    arts: &'a [MarkerArt],
) -> MarkerList<'a> {
    if ids.is_empty() {
        return MarkerList::NothingMarked;
    }
    // como o `Object.fromEntries` da fonte: com o id repetido no catálogo, vale o último
    let technique = |id: &str| techniques.iter().rev().find(|t| t.id() == id);
    let art = |id: &str| arts.iter().rev().find(|a| a.id() == id);
    let found_techniques: Vec<&MarkerTechnique> = ids
        .iter()
        .filter_map(|i| i.strip_prefix("tecnica:"))
        .filter_map(technique)
        .collect();
    let found_arts: Vec<&MarkerArt> = ids
        .iter()
        .filter_map(|i| i.strip_prefix("arte:"))
        .filter_map(art)
        .collect();
    if found_techniques.is_empty() && found_arts.is_empty() {
        MarkerList::NothingAvailable
    } else {
        MarkerList::Items {
            techniques: found_techniques,
            arts: found_arts,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn technique(id: &str, name: &str) -> MarkerTechnique {
        serde_json::from_str(&format!(r#"["{id}","{name}","vento",1]"#)).unwrap()
    }

    #[test]
    fn the_last_catalog_entry_wins_like_the_page_index() {
        // `Object.fromEntries(tecnicas.map(t => [t.id, t]))` fica com a última de um id repetido
        let techniques = [technique("a", "primeira"), technique("a", "última")];
        let ids = vec!["tecnica:a".to_owned()];
        let MarkerList::Items {
            techniques: found, ..
        } = marker_list(&ids, &techniques, &[])
        else {
            panic!("devia achar");
        };
        assert_eq!(found[0].name(), "última");
    }

    #[test]
    fn follows_the_order_of_the_stored_list_and_drops_the_unknown() {
        let techniques = [technique("a", "A"), technique("b", "B")];
        let ids: Vec<String> = ["tecnica:b", "tecnica:x", "tecnica:a", "outro:b"]
            .iter()
            .map(|s| (*s).to_owned())
            .collect();
        let MarkerList::Items {
            techniques: found,
            arts,
        } = marker_list(&ids, &techniques, &[])
        else {
            panic!("devia achar");
        };
        assert_eq!(found.iter().map(|t| t.id()).collect::<Vec<_>>(), ["b", "a"]);
        assert_eq!(arts.len(), 0);
        assert_eq!(
            marker_list(&[], &techniques, &[]),
            MarkerList::NothingMarked
        );
        assert_eq!(
            marker_list(&["tecnica:x".to_owned()], &techniques, &[]),
            MarkerList::NothingAvailable
        );
    }
}
