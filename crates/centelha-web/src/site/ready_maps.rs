//! Os mapas prontos da mesa (tarefas 145 e 174), em grupos: a mesma lista no bloco dos combates (`mesa/`) e na página dos
//! mapas do Mestre (`mesa/mapas/`). Cada arquivo sai em `assets/grid/mapas/<id>.json`, byte a byte.

use leptos::prelude::*;

pub(super) struct ReadyMap {
    pub(super) id: &'static str,
    /// O nome do arquivo (`nome`), que o combate usa.
    name: &'static str,
    about: &'static str,
    pub(super) text: &'static str,
}

struct Group {
    label: &'static str,
    maps: &'static [ReadyMap],
}

/// Na ordem da lista. Nascem de `tools/grid/mapas-prontos.mjs`.
const GROUPS: &[Group] = &[
    Group {
        label: "Natureza",
        maps: &[
            ReadyMap {
                id: "clareira-na-floresta",
                name: "Clareira na floresta",
                about: "30 × 24 m, árvores em volta, um tronco caído e um regato",
                text: include_str!("../../art/grid/mapas/clareira-na-floresta.json"),
            },
            ReadyMap {
                id: "floresta-fechada",
                name: "Floresta fechada",
                about: "26 × 22 m, duas trilhas entre as árvores e uma vala de 1 m",
                text: include_str!("../../art/grid/mapas/floresta-fechada.json"),
            },
            ReadyMap {
                id: "planicie-com-colinas",
                name: "Planície com colinas",
                about: "40 × 30 m, dois morros baixos, capim alto e pedras",
                text: include_str!("../../art/grid/mapas/planicie-com-colinas.json"),
            },
            ReadyMap {
                id: "pantano",
                name: "Pântano",
                about: "30 × 24 m, lama, ilhas secas e uma passarela",
                text: include_str!("../../art/grid/mapas/pantano.json"),
            },
            ReadyMap {
                id: "vau-do-rio",
                name: "Vau do rio",
                about: "34 × 22 m, um rio de 1 m de fundo, com rampas, pedras e uma ponte",
                text: include_str!("../../art/grid/mapas/vau-do-rio.json"),
            },
        ],
    },
    Group {
        label: "Simples",
        maps: &[
            ReadyMap {
                id: "sala-com-porta",
                name: "Sala com porta",
                about: "14 × 10 m, uma porta e duas janelas",
                text: include_str!("../../art/grid/mapas/sala-com-porta.json"),
            },
            ReadyMap {
                id: "corredor-com-duas-salas",
                name: "Corredor com duas salas",
                about: "15 × 11 m, uma porta de cada lado",
                text: include_str!("../../art/grid/mapas/corredor-com-duas-salas.json"),
            },
            ReadyMap {
                id: "terreno-aberto",
                name: "Terreno aberto com cobertura",
                about: "20 × 15 m, muretas, troncos e uma elevação com rampa",
                text: include_str!("../../art/grid/mapas/terreno-aberto.json"),
            },
            ReadyMap {
                id: "taverna",
                name: "Taverna",
                about: "16 × 13 m, salão com palco, depósito e a rua em volta",
                text: include_str!("../../art/grid/mapas/taverna.json"),
            },
            ReadyMap {
                id: "ponte-sobre-o-fosso",
                name: "Ponte sobre o fosso",
                about: "20 × 14 m, um fosso de 3 m que a ponte corta em dois, uma rampa em cada metade e a casa da guarda",
                text: include_str!("../../art/grid/mapas/ponte-sobre-o-fosso.json"),
            },
            ReadyMap {
                id: "salao-com-galeria",
                name: "Salão com galeria",
                about: "20 × 14 m, um andar de cima com duas escadas",
                text: include_str!("../../art/grid/mapas/salao-com-galeria.json"),
            },
        ],
    },
];

/// Todos, de todos os grupos.
pub(super) fn all() -> impl Iterator<Item = &'static ReadyMap> {
    GROUPS.iter().flat_map(|g| g.maps)
}

/// As opções de um seletor, separadas por grupo.
pub(super) fn options() -> impl IntoView {
    GROUPS
        .iter()
        .map(|g| {
            let maps = g
                .maps
                .iter()
                .map(|m| view! { <option value=m.id>{format!("{}: {}", m.name, m.about)}</option> })
                .collect_view();
            view! { <optgroup label=g.label>{maps}</optgroup> }
        })
        .collect_view()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    /// A lista diz o nome que o arquivo tem: é o do arquivo que o combate usa.
    #[test]
    fn the_ready_maps_say_their_own_names() {
        for m in all() {
            let name = format!("\"nome\":\"{}\"", m.name);
            assert!(m.text.contains(&name), "{}", m.id);
        }
    }

    /// Todo arquivo da pasta está na lista, uma vez só.
    #[test]
    fn every_file_is_in_the_list_once() {
        let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/art/grid/mapas");
        let files: BTreeSet<String> = std::fs::read_dir(dir)
            .unwrap()
            .map(|e| e.unwrap().path())
            .map(|p| p.file_stem().unwrap().to_string_lossy().into_owned())
            .collect();
        let listed: BTreeSet<String> = all().map(|m| m.id.to_string()).collect();
        assert_eq!(listed, files);
        assert_eq!(all().count(), files.len());
    }

    #[test]
    fn the_options_come_in_groups() {
        let h = Owner::new().with(|| options().to_html());
        assert_eq!(h.matches("<optgroup").count(), GROUPS.len());
        assert_eq!(h.matches("<option ").count(), all().count());
        let at = |s: &str| h.find(s).unwrap_or_else(|| panic!("{s}"));
        assert!(at("label=\"Natureza\"") < at("value=\"pantano\""));
        assert!(at("value=\"pantano\"") < at("label=\"Simples\""));
        assert!(at("label=\"Simples\"") < at("value=\"sala-com-porta\""));
    }
}
