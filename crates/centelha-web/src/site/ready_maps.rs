//! Os mapas prontos da mesa (tarefas 145 e 174), em grupos: a mesma lista no bloco dos combates (`mesa/`) e na página dos
//! mapas do Mestre (`mesa/mapas/`). Cada arquivo sai em `assets/grid/mapas/<id>.json`, byte a byte, com a planta dele
//! ([`super::map_plan`]) ao lado, em `<id>.svg`.

use leptos::prelude::*;

pub(super) struct ReadyMap {
    pub(super) id: &'static str,
    /// O nome do arquivo (`nome`), que o combate usa.
    pub(super) name: &'static str,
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
            ReadyMap {
                id: "oasis-no-deserto",
                name: "Oásis no deserto",
                about: "36 × 26 m, a água no meio, palmeiras, duas dunas, tendas e uma ruína",
                text: include_str!("../../art/grid/mapas/oasis-no-deserto.json"),
            },
            ReadyMap {
                id: "lago-gelado",
                name: "Lago gelado",
                about: "36 × 26 m, o gelo aberto, dois buracos, uma ilha, a cabana e um barco preso",
                text: include_str!("../../art/grid/mapas/lago-gelado.json"),
            },
        ],
    },
    Group {
        label: "Cidade",
        maps: &[
            ReadyMap {
                id: "praca-do-mercado",
                name: "Praça do mercado",
                about: "32 × 26 m, um chafariz, barracas, casas e três ruas",
                text: include_str!("../../art/grid/mapas/praca-do-mercado.json"),
            },
            ReadyMap {
                id: "beco-e-telhados",
                name: "Beco e telhados",
                about: "24 × 20 m, um beco sem saída entre dois telhados a 3 m",
                text: include_str!("../../art/grid/mapas/beco-e-telhados.json"),
            },
            ReadyMap {
                id: "portao-da-muralha",
                name: "Portão da muralha",
                about: "30 × 22 m, a muralha de 4 m, duas torres e um portão",
                text: include_str!("../../art/grid/mapas/portao-da-muralha.json"),
            },
            ReadyMap {
                id: "cais-do-porto",
                name: "Cais do porto",
                about: "32 × 22 m, dois píeres, dois barcos e um armazém",
                text: include_str!("../../art/grid/mapas/cais-do-porto.json"),
            },
            ReadyMap {
                id: "cemiterio",
                name: "Cemitério",
                about: "28 × 22 m, túmulos, um mausoléu e um muro com falha",
                text: include_str!("../../art/grid/mapas/cemiterio.json"),
            },
            ReadyMap {
                id: "aldeia",
                name: "Aldeia",
                about: "40 × 30 m, cinco casas em volta do poço, hortas cercadas e um outeiro",
                text: include_str!("../../art/grid/mapas/aldeia.json"),
            },
            ReadyMap {
                id: "biblioteca",
                name: "Biblioteca",
                about: "28 × 20 m, fileiras de estantes, um mezanino com duas escadas e duas salas",
                text: include_str!("../../art/grid/mapas/biblioteca.json"),
            },
        ],
    },
    Group {
        label: "Masmorra",
        maps: &[
            ReadyMap {
                id: "cripta",
                name: "Cripta",
                about: "24 × 18 m, antecâmara, sala dos sarcófagos e uma passagem secreta",
                text: include_str!("../../art/grid/mapas/cripta.json"),
            },
            ReadyMap {
                id: "celas-da-prisao",
                name: "Celas da prisão",
                about: "26 × 18 m, seis celas de grade, a sala da guarda e uma porta secreta",
                text: include_str!("../../art/grid/mapas/celas-da-prisao.json"),
            },
            ReadyMap {
                id: "templo-subterraneo",
                name: "Templo subterrâneo",
                about: "30 × 24 m, uma nave de colunas, o altar e um poço de 4 m sem saída",
                text: include_str!("../../art/grid/mapas/templo-subterraneo.json"),
            },
            ReadyMap {
                id: "esgoto",
                name: "Esgoto",
                about: "30 × 20 m, canais 1 m abaixo, duas pontes, grades e um túnel",
                text: include_str!("../../art/grid/mapas/esgoto.json"),
            },
            ReadyMap {
                id: "caverna",
                name: "Caverna",
                about: "32 × 26 m, um patamar a 2 m e uma gruta atrás de uma passagem apertada",
                text: include_str!("../../art/grid/mapas/caverna.json"),
            },
            ReadyMap {
                id: "labirinto",
                name: "Labirinto",
                about: "32 × 26 m, corredores sem beco, quatro entradas, a câmara no meio e uma porta secreta",
                text: include_str!("../../art/grid/mapas/labirinto.json"),
            },
        ],
    },
    Group {
        label: "Estrada, costa e fortaleza",
        maps: &[
            ReadyMap {
                id: "acampamento-na-estrada",
                name: "Acampamento na estrada",
                about: "30 × 22 m, barracas atrás de uma paliçada baixa e carroças tombadas na estrada",
                text: include_str!("../../art/grid/mapas/acampamento-na-estrada.json"),
            },
            ReadyMap {
                id: "fazenda-com-celeiro",
                name: "Fazenda com celeiro",
                about: "34 × 26 m, um celeiro com mezanino, a casa, a horta, o poço e o curral",
                text: include_str!("../../art/grid/mapas/fazenda-com-celeiro.json"),
            },
            ReadyMap {
                id: "patio-do-castelo",
                name: "Pátio do castelo",
                about: "32 × 26 m, uma escadaria, a galeria a 2 m, uma torre a 4 m e o portão",
                text: include_str!("../../art/grid/mapas/patio-do-castelo.json"),
            },
            ReadyMap {
                id: "desfiladeiro",
                name: "Desfiladeiro",
                about: "40 × 18 m, uma passagem entre paredões de 4 m, com uma rampa escondida para cada um",
                text: include_str!("../../art/grid/mapas/desfiladeiro.json"),
            },
            ReadyMap {
                id: "praia-com-rochedos",
                name: "Praia com rochedos",
                about: "36 × 24 m, rochedos de várias alturas, mar raso e uma gruta de duas bocas",
                text: include_str!("../../art/grid/mapas/praia-com-rochedos.json"),
            },
            ReadyMap {
                id: "salao-do-trono",
                name: "Salão do trono",
                about: "32 × 22 m, o estrado, duas galerias a 2,5 m e uma passagem secreta atrás do trono",
                text: include_str!("../../art/grid/mapas/salao-do-trono.json"),
            },
        ],
    },
    Group {
        label: "Ruínas e lugares raros",
        maps: &[
            ReadyMap {
                id: "conves-de-um-navio",
                name: "Convés de um navio",
                about: "36 × 21 m, os castelos de popa e de proa, e duas pranchas para o barco ao lado",
                text: include_str!("../../art/grid/mapas/conves-de-um-navio.json"),
            },
            ReadyMap {
                id: "arena",
                name: "Arena",
                about: "34 × 28 m, a areia no fundo, a arquibancada em degraus e dois portões",
                text: include_str!("../../art/grid/mapas/arena.json"),
            },
            ReadyMap {
                id: "mina-abandonada",
                name: "Mina abandonada",
                about: "32 × 24 m, galerias em volta de um salão, trilhos e um poço de 4 m com saída",
                text: include_str!("../../art/grid/mapas/mina-abandonada.json"),
            },
            ReadyMap {
                id: "ruinas-na-mata",
                name: "Ruínas na mata",
                about: "32 × 26 m, paredes quebradas, um altar e árvores em volta",
                text: include_str!("../../art/grid/mapas/ruinas-na-mata.json"),
            },
            ReadyMap {
                id: "passo-da-montanha",
                name: "Passo da montanha",
                about: "36 × 20 m, uma trilha estreita à beira de uma queda de 4 m e outra por cima",
                text: include_str!("../../art/grid/mapas/passo-da-montanha.json"),
            },
            ReadyMap {
                id: "torre-em-ruinas",
                name: "Torre em ruínas",
                about: "26 × 20 m, meio andar a 3 m, a escada, o entulho e um rombo na parede",
                text: include_str!("../../art/grid/mapas/torre-em-ruinas.json"),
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
                about: "16 × 13 m, salão com palco, mesas e cadeiras que se viram, depósito e a rua em volta",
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

/// Troca a planta pela do mapa escolhido. Sem mapa (o "Em branco") e nos do Mestre (`meu:`), que não têm planta, ela some.
const PLAN_SCRIPT: &str = r"for (const plan of document.querySelectorAll('img[data-planta]')) {
  const select = document.getElementById(plan.dataset.planta);
  const show = () => {
    plan.hidden = !select.value || select.value.startsWith('meu:');
    if (plan.hidden) return;
    plan.alt = `Planta de ${select.selectedOptions[0].textContent}`;
    const src = `${plan.dataset.pasta}${select.value}.svg`;
    if (plan.getAttribute('src') !== src) plan.src = src;
  };
  select.addEventListener('change', show);
  addEventListener('pageshow', show);
  show();
}";

/// A planta pequena do mapa escolhido no seletor de `id` `select`. O script a preenche; sem ele, não há imagem.
pub(super) fn plan(base: &str, select: &'static str) -> impl IntoView + use<> {
    view! {
        <img class="mapa-planta" alt="" loading="lazy" hidden data-planta=select data-pasta=format!("{base}assets/grid/mapas/")/>
        <script type="module" inner_html=PLAN_SCRIPT></script>
    }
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
    fn the_plan_follows_its_select() {
        let h = Owner::new().with(|| plan("/centelha/", "combate-mapa").to_html());
        assert!(h.contains("data-planta=\"combate-mapa\""));
        assert!(h.contains("data-pasta=\"/centelha/assets/grid/mapas/\""));
        assert!(h.contains(PLAN_SCRIPT), "{h}");
    }

    #[test]
    fn the_options_come_in_groups() {
        let h = Owner::new().with(|| options().to_html());
        assert_eq!(h.matches("<optgroup").count(), GROUPS.len());
        assert_eq!(h.matches("<option ").count(), all().count());
        let at = |s: &str| h.find(s).unwrap_or_else(|| panic!("{s}"));
        assert!(at("label=\"Natureza\"") < at("value=\"pantano\""));
        assert!(at("value=\"pantano\"") < at("label=\"Cidade\""));
        assert!(at("label=\"Cidade\"") < at("value=\"cemiterio\""));
        assert!(at("value=\"cemiterio\"") < at("label=\"Masmorra\""));
        assert!(at("label=\"Masmorra\"") < at("value=\"caverna\""));
        let road = at("label=\"Estrada, costa e fortaleza\"");
        assert!(at("value=\"caverna\"") < road);
        assert!(road < at("value=\"desfiladeiro\""));
        let ruins = at("label=\"Ruínas e lugares raros\"");
        assert!(at("value=\"praia-com-rochedos\"") < ruins);
        assert!(ruins < at("value=\"conves-de-um-navio\""));
        assert!(at("value=\"torre-em-ruinas\"") < at("label=\"Simples\""));
        assert!(at("label=\"Simples\"") < at("value=\"sala-com-porta\""));
    }
}
