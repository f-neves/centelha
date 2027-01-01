//! A cara do lugar: as tintas do chão de cada mapa pronto, pelo nome do mapa. O nome é o que o jogador também recebe, e a
//! tabela fala do mapa inteiro, nunca de um canto dele: uma cor que só a tela soubesse contaria o que há ali (ADR 0018). O mapa
//! de outro nome se pinta como sempre.

/// O chão do lugar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Place {
    Grass,
    Woods,
    Mud,
    Sand,
    Earth,
    Cobbles,
    Slabs,
    /// O chão pisado e o gelo; o terreno difícil é a neve funda.
    Snow,
}

/// Do que é feito o nível acima de 1 m.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum High {
    /// Do mesmo que o chão.
    Same,
    Planks,
    Stone,
    Tiles,
}

/// O que são os muros curtos e grossos.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Grown {
    /// Muros, como em todo lugar.
    None,
    /// Os altos são troncos.
    Trunks,
    /// Os altos são troncos, e os baixos, pedras.
    Rocks,
    /// Todos são pedras.
    Stones,
}

/// Uma tinta, em vermelho, verde e azul.
type Tint = [f32; 3];

/// O que o programa do chão recebe (`u_soil`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Soil {
    pub ground: Tint,
    /// O terreno difícil.
    pub hard: Tint,
    /// O nível acima de 1 m.
    pub high: Tint,
    /// O terreno difícil fundo: água.
    pub water: Tint,
    pub joint: Joint,
    pub grown: Grown,
}

/// O desenho das juntas do chão.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Joint {
    None,
    Cobbles,
    Slabs,
}

/// Quanto o grão clareia e escurece a tinta.
pub const GRAIN: f32 = 0.08;
/// Quanto a junta escurece.
pub const JOINT: f32 = 0.14;

/// Os mapas prontos, pelo `nome` do arquivo.
const MAPS: &[(&str, Place, High, Grown)] = &[
    (
        "Clareira na floresta",
        Place::Woods,
        High::Same,
        Grown::Rocks,
    ),
    ("Floresta fechada", Place::Woods, High::Same, Grown::Rocks),
    (
        "Planície com colinas",
        Place::Grass,
        High::Same,
        Grown::Rocks,
    ),
    ("Pântano", Place::Mud, High::Same, Grown::Rocks),
    ("Vau do rio", Place::Grass, High::Planks, Grown::Rocks),
    ("Praça do mercado", Place::Cobbles, High::Stone, Grown::None),
    ("Beco e telhados", Place::Cobbles, High::Tiles, Grown::None),
    ("Portão da muralha", Place::Earth, High::Stone, Grown::None),
    ("Cais do porto", Place::Cobbles, High::Planks, Grown::None),
    ("Cemitério", Place::Grass, High::Stone, Grown::Trunks),
    ("Cripta", Place::Slabs, High::Stone, Grown::None),
    ("Celas da prisão", Place::Slabs, High::Stone, Grown::None),
    ("Templo subterrâneo", Place::Slabs, High::Stone, Grown::None),
    ("Esgoto", Place::Slabs, High::Stone, Grown::None),
    ("Caverna", Place::Earth, High::Same, Grown::Stones),
    (
        "Acampamento na estrada",
        Place::Grass,
        High::Same,
        Grown::Trunks,
    ),
    (
        "Fazenda com celeiro",
        Place::Grass,
        High::Planks,
        Grown::Trunks,
    ),
    ("Pátio do castelo", Place::Cobbles, High::Stone, Grown::None),
    ("Desfiladeiro", Place::Earth, High::Same, Grown::Stones),
    (
        "Praia com rochedos",
        Place::Sand,
        High::Stone,
        Grown::Stones,
    ),
    (
        "Convés de um navio",
        Place::Cobbles,
        High::Planks,
        Grown::None,
    ),
    ("Arena", Place::Sand, High::Stone, Grown::None),
    ("Mina abandonada", Place::Earth, High::Same, Grown::None),
    ("Ruínas na mata", Place::Woods, High::Stone, Grown::Trunks),
    ("Passo da montanha", Place::Earth, High::Same, Grown::Stones),
    ("Torre em ruínas", Place::Grass, High::Stone, Grown::Trunks),
    ("Salão do trono", Place::Slabs, High::Stone, Grown::None),
    ("Biblioteca", Place::Slabs, High::Planks, Grown::None),
    ("Aldeia", Place::Grass, High::Same, Grown::Trunks),
    ("Oásis no deserto", Place::Sand, High::Same, Grown::Rocks),
    ("Lago gelado", Place::Snow, High::Same, Grown::Rocks),
    ("Labirinto", Place::Slabs, High::Stone, Grown::None),
    ("Sala com porta", Place::Slabs, High::Stone, Grown::None),
    (
        "Corredor com duas salas",
        Place::Slabs,
        High::Stone,
        Grown::None,
    ),
    ("Salão com galeria", Place::Slabs, High::Planks, Grown::None),
    (
        "Terreno aberto com cobertura",
        Place::Grass,
        High::Same,
        Grown::Rocks,
    ),
    (
        "Ponte sobre o fosso",
        Place::Earth,
        High::Planks,
        Grown::None,
    ),
    ("Taverna", Place::Slabs, High::Planks, Grown::None),
];

/// O chão do mapa de nome `name`. Nada, para o que não é um mapa pronto.
pub fn soil(name: &str) -> Option<Soil> {
    let (_, place, high, grown) = MAPS.iter().find(|(n, ..)| *n == name)?;
    Some(Soil {
        grown: *grown,
        ..Soil::new(*place, *high)
    })
}

impl Soil {
    fn new(place: Place, high: High) -> Self {
        const RIVER: Tint = [0.15, 0.27, 0.34];
        const SEWER: Tint = [0.16, 0.26, 0.20];
        const RUBBLE: Tint = [0.28, 0.21, 0.10];
        let (ground, hard, water, joint) = match place {
            Place::Grass => ([0.32, 0.39, 0.22], [0.19, 0.28, 0.08], RIVER, Joint::None),
            Place::Woods => ([0.35, 0.35, 0.22], [0.19, 0.26, 0.09], RIVER, Joint::None),
            Place::Mud => ([0.35, 0.35, 0.24], [0.28, 0.20, 0.09], SEWER, Joint::None),
            Place::Sand => ([0.42, 0.37, 0.26], [0.32, 0.25, 0.14], RIVER, Joint::None),
            Place::Earth => ([0.38, 0.33, 0.25], [0.27, 0.21, 0.13], RIVER, Joint::None),
            Place::Cobbles => ([0.38, 0.37, 0.34], RUBBLE, RIVER, Joint::Cobbles),
            Place::Slabs => ([0.35, 0.36, 0.37], RUBBLE, SEWER, Joint::Slabs),
            Place::Snow => ([0.34, 0.37, 0.38], [0.22, 0.23, 0.25], RIVER, Joint::None),
        };
        let high = match high {
            High::Same => ground,
            High::Planks => [0.42, 0.34, 0.22],
            High::Stone => [0.38, 0.38, 0.36],
            High::Tiles => [0.42, 0.30, 0.23],
        };
        Self {
            ground,
            hard,
            high,
            water,
            joint,
            grown: Grown::None,
        }
    }

    /// Os quatro `vec4` do programa. Sem lugar, tudo zero: o primeiro `w` é a junta mais 1.
    pub fn packed(soil: Option<&Self>) -> [f32; 16] {
        let Some(s) = soil else { return [0.0; 16] };
        let joint = match s.joint {
            Joint::None => 1.0,
            Joint::Cobbles => 2.0,
            Joint::Slabs => 3.0,
        };
        let [g, h, t, w] = [s.ground, s.hard, s.high, s.water];
        [
            g[0], g[1], g[2], joint, h[0], h[1], h[2], GRAIN, t[0], t[1], t[2], JOINT, w[0], w[1],
            w[2], 0.0,
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// As cores de um trecho do programa: cada `vec3(r, g, b)` de números.
    fn colors(body: &str) -> Vec<Tint> {
        body.split("vec3(")
            .skip(1)
            .filter_map(|s| {
                let inner = s.split(')').next()?;
                let n: Vec<f32> = inner
                    .split(',')
                    .map(|x| x.trim().parse().ok())
                    .collect::<Option<_>>()?;
                n.try_into().ok()
            })
            .collect()
    }

    fn program(name: &str) -> &'static str {
        let all = include_str!("web/shaders.rs");
        let from = all.find(&format!("const {name}: &str")).unwrap();
        let body = &all[from..];
        &body[..body.find("\n\";").unwrap()]
    }

    /// A cor em OKLab, que mede a diferença como o olho a vê.
    fn lab(c: Tint) -> Tint {
        let [r, g, b] = c.map(|v| {
            if v <= 0.040_45 {
                v / 12.92
            } else {
                ((v + 0.055) / 1.055).powf(2.4)
            }
        });
        let l = (0.412_221_46 * r + 0.536_332_55 * g + 0.051_445_995 * b).cbrt();
        let m = (0.211_903_5 * r + 0.680_699_5 * g + 0.107_396_96 * b).cbrt();
        let s = (0.088_302_46 * r + 0.281_718_85 * g + 0.629_978_7 * b).cbrt();
        [
            0.210_454_26 * l + 0.793_617_8 * m - 0.004_072_047 * s,
            1.977_998_5 * l - 2.428_592_2 * m + 0.450_593_7 * s,
            0.025_904_037 * l + 0.782_771_77 * m - 0.808_675_77 * s,
        ]
    }

    fn apart(a: Tint, b: Tint) -> f32 {
        let (a, b) = (lab(a), lab(b));
        (0..3).map(|i| (a[i] - b[i]).powi(2)).sum::<f32>().sqrt()
    }

    fn times(c: Tint, k: f32) -> Tint {
        c.map(|v| v * k)
    }

    /// A conta do terreno difícil no programa: a tinta dele por cima da do chão, fora e dentro da listra.
    fn striped(c: Tint, hard: Tint) -> [Tint; 2] {
        [0.55, 0.80].map(|k| [0, 1, 2].map(|i| c[i] + (hard[i] - c[i]) * k))
    }

    const TODAY: Tint = [0.36, 0.34, 0.28];

    fn mud(c: Tint) -> Tint {
        [c[0] * 0.78, c[1] * 0.62, c[2] * 0.42]
    }

    /// Todo mapa pronto tem o seu lugar na tabela, e a tabela não fala de outro.
    #[test]
    fn every_ready_map_has_its_place() {
        let dir = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../centelha-web/art/grid/mapas"
        );
        let mut names: Vec<String> = std::fs::read_dir(dir)
            .unwrap()
            .map(|f| std::fs::read_to_string(f.unwrap().path()).unwrap())
            .map(|t| centelha_grid::map::Map::from_json(&t).unwrap())
            .map(|m| m.name().to_owned())
            .collect();
        let mut told: Vec<String> = MAPS.iter().map(|m| m.0.to_owned()).collect();
        names.sort();
        told.sort();
        assert_eq!(names, told);
        assert_eq!(soil("Floresta fechada, cópia"), None);
        assert_eq!(Soil::packed(None), [0.0; 16]);
    }

    /// Nenhuma tinta, no ponto mais claro nem no mais escuro, chega mais perto do que o chão de hoje das cores que se leem por
    /// cima dele: os caminhos, os anéis, as áreas, as molduras e o chão nunca visto.
    #[test]
    fn no_place_hides_what_is_drawn_on_it() {
        let mut over: Vec<Tint> = ["LINE_FS", "RING_FS", "AREA_FS", "OUTLINE_FS"]
            .into_iter()
            .flat_map(|n| colors(program(n)))
            .filter(|c| lab(*c)[0] > 0.5)
            .collect();
        assert!(over.len() > 15, "{}", over.len());
        // o chão que o grupo nunca viu
        over.push([0.15, 0.145, 0.14]);
        assert!(program("FLOOR_FS").contains("vec3(0.15, 0.145, 0.14)"));
        let nearest =
            |floor: &[Tint], c: Tint| floor.iter().map(|f| apart(*f, c)).fold(f32::MAX, f32::min);
        let levels = |c: Tint| [times(c, 0.9), c, times(c, 1.3)];
        let today: Vec<Tint> = [vec![TODAY], striped(TODAY, mud(TODAY)).to_vec()]
            .concat()
            .into_iter()
            .flat_map(levels)
            .collect();
        for (name, place, high) in
            MAPS.iter()
                .map(|m| (m.0, m.1, m.2))
                .chain([("areia", Place::Sand, High::Same)])
        {
            let s = Soil::new(place, high);
            // a junta só escurece o chão limpo
            let dark = if s.joint == Joint::None {
                1.0
            } else {
                1.0 - JOINT
            };
            let mut floor = Vec::new();
            for c in [s.ground, s.high] {
                floor.push(times(c, (1.0 - GRAIN) * dark));
                for c in [
                    vec![c],
                    striped(c, s.hard).to_vec(),
                    striped(c, s.water).to_vec(),
                ]
                .concat()
                {
                    floor.extend([times(c, 1.0 - GRAIN), times(c, 1.0 + GRAIN)]);
                }
            }
            for c in &over {
                let (now, was) = (nearest(&floor, *c), nearest(&today, *c));
                assert!(
                    now >= was.min(0.25),
                    "{name}: {c:?}, {now:.3} e era {was:.3}"
                );
            }
        }
    }

    /// O terreno difícil se lê em todo lugar ao menos como hoje: pela tinta e pela listra.
    #[test]
    fn the_hard_ground_reads_in_every_place() {
        let gap = |c: Tint, hard: Tint| {
            let [out, line] = striped(c, hard);
            [apart(c, out), apart(out, line)]
        };
        let today = gap(TODAY, mud(TODAY));
        for (name, place, high, _) in MAPS {
            let s = Soil::new(*place, *high);
            for (c, hard) in [(s.ground, s.hard), (s.ground, s.water), (s.high, s.hard)] {
                let now = gap(c, hard);
                for i in 0..2 {
                    assert!(now[i] >= today[i] * 0.9, "{name}: {now:?} e era {today:?}");
                }
            }
        }
    }
}
