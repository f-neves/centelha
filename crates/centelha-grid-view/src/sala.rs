//! A sala de teste (tarefa G008): a cena da página `grid/` sai do `mapa.json` do motor
//! (`crates/centelha-grid/maps/sala-de-teste/mapa.json`), lido e conferido pelo `Map`. A tela desenha só o que o
//! mapa traz: o piso, o terreno difícil, os muros (o que tapa a visão e o que não tapa) e as beiras. Não há imagem
//! do mapa; o chão fica na cor de base.
//!
//! As peças ficam numa disposição fixa que mostra as regras: a primeira (do jogador) encostada no muro que tapa,
//! com uma do mestre logo atrás dele; uma no terreno difícil; uma de cada lado do trecho de muro que não tapa; e
//! uma do mestre no canto noroeste, escondida de todas as do jogador. As do jogador ficam ao sul do muro comprido.
//! Os corpos (lado, FAH, alcance, a caída) são os mesmos da cena de carga (`scene::bodies`).
//!
//! A cena de carga (30 × 20 m, 200 trechos de muro) continua em [`scene::fixed`], para a medida (`?cena=carga`).

use core::f32::consts::PI;

use centelha_grid::GridError;
use centelha_grid::map::{Map, RegionKind};

use crate::scene::{self, Art, Region, Scene, Wall};

/// O texto do mapa da sala, embutido no pacote.
pub const MAP_JSON: &str = include_str!("../../centelha-grid/maps/sala-de-teste/mapa.json");

/// A altura de desenho do muro que tapa e do que não tapa (uma grade baixa), em metros.
const WALL_H: f32 = 2.0;
const LOW_WALL_H: f32 = 1.0;

/// As peças da sala: o centro em cm e para onde olham (radianos).
pub const PIECES: [((i32, i32), f32); 10] = [
    // 0, do jogador: encostada no lado sul do muro que tapa, olhando para o leste ao longo dele
    ((500, 790), 0.0),
    // 1, do mestre: logo atrás do mesmo muro, ao norte
    ((500, 560), PI / 2.0),
    // 2, do jogador: no meio do terreno difícil
    ((1080, 1120), PI),
    // 3, do mestre
    ((1550, 1000), PI),
    // 4, do jogador
    ((300, 1200), 0.0),
    // 5, do mestre, caída
    ((800, 1320), 1.5 * PI),
    // 6, do jogador: ao sul do trecho que não tapa
    ((1560, 860), 1.5 * PI),
    // 7, do mestre: ao norte do trecho que não tapa
    ((1560, 540), PI / 2.0),
    // 8, do jogador
    ((1250, 1350), 1.5 * PI),
    // 9, do mestre: no canto noroeste, que nenhuma peça do jogador vê (CB8: fica fora da régua)
    ((250, 150), 0.0),
];

/// A cena da sala com as ilustrações dadas (repetidas se faltarem), ou o erro do mapa em português.
pub fn scene(arts: &[Art]) -> Result<Scene, String> {
    from_json(MAP_JSON, arts)
}

/// A cena de um `mapa.json` qualquer: o erro do `Map` vira o texto da página, sem pânico.
pub fn from_json(text: &str, arts: &[Art]) -> Result<Scene, String> {
    let map = Map::from_json(text).map_err(|e| {
        // o erro do mapa sem o prefixo "mapa: " do `GridError`
        let why = match &e {
            GridError::Map(m) => m.to_string(),
            other => other.to_string(),
        };
        format!("O mapa não abriu: {why}")
    })?;
    Ok(from_map(&map, arts))
}

fn m(v: i32) -> f32 {
    v as f32 / 100.0
}

/// A cena do mapa conferido.
pub fn from_map(map: &Map, arts: &[Art]) -> Scene {
    let (width, height) = (m(map.width()), m(map.height()));
    let regions = vec![Region::flat(0.0, 0.0, width, height, 0.0)];
    let difficult = map
        .regions()
        .iter()
        .filter(|r| r.kind() == RegionKind::Difficult)
        .map(|r| r.points().iter().map(|p| (p.x(), p.y())).collect())
        .collect();
    let walls = map
        .walls()
        .iter()
        .zip(map.hides())
        .map(|(w, &hides)| Wall {
            a: (m(w.a().x()), m(w.a().y())),
            b: (m(w.b().x()), m(w.b().y())),
            base: 0.0,
            height: if hides { WALL_H } else { LOW_WALL_H },
            thickness: m(w.thickness()),
            hides,
        })
        .collect();
    let ledges = map
        .edges()
        .iter()
        .map(|e| ((m(e.a().x()), m(e.a().y())), (m(e.b().x()), m(e.b().y()))))
        .collect::<Vec<_>>();
    // a beira sem altura: um friso baixo no chão, só para ver onde barra
    let sides = ledges
        .iter()
        .map(|&(a, b)| Wall {
            a,
            b,
            base: 0.0,
            height: 0.08,
            thickness: 0.04,
            hides: false,
        })
        .collect();
    let mut pieces = Vec::new();
    if !arts.is_empty() {
        for (i, &((x, y), facing)) in PIECES.iter().enumerate() {
            let layer = i % arts.len();
            pieces.push(scene::piece(
                &regions,
                m(x),
                m(y),
                facing,
                layer as u32,
                &arts[layer],
            ));
        }
    }
    scene::bodies(&mut pieces);
    let selected = (!pieces.is_empty()).then_some(0);
    Scene {
        width,
        height,
        regions,
        walls,
        ledges,
        difficult,
        sides,
        pieces,
        areas: Vec::new(),
        path: Vec::new(),
        selected,
        hovered: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::board::{Board, point};
    use crate::scene::{TOKEN_R_CM, dist_to_segment};
    use crate::tick::{Tool, hits};
    use crate::vision::Vision;
    use centelha_grid::area::fraction_inside;
    use centelha_grid::{Point, Shape};

    fn arts(n: usize) -> Vec<Art> {
        (0..n)
            .map(|i| Art {
                name: format!("c{i}"),
                width: 600,
                height: 400,
            })
            .collect()
    }

    fn p(x: i32, y: i32) -> Point {
        Point::new(x, y).expect("ponto")
    }

    /// Os muros que tapam saem de duas fontes, a cena (em metros, desenhada) e o `Map`: as duas têm de dar os
    /// mesmos muros do motor, ponta a ponta e na espessura.
    #[test]
    fn the_board_walls_that_hide_are_the_maps() {
        let map = Map::from_json(MAP_JSON).expect("mapa");
        let want: Vec<_> = map
            .walls()
            .iter()
            .zip(map.hides())
            .filter(|&(_, &h)| h)
            .map(|(w, _)| (w.a(), w.b(), w.thickness()))
            .collect();
        let s = from_map(&map, &arts(10));
        let b = Board::new(&s);
        let got: Vec<_> = b
            .scene_walls()
            .iter()
            .map(|w| (w.a(), w.b(), w.thickness()))
            .collect();
        assert_eq!(got, want);
    }

    #[test]
    fn the_room_is_what_the_map_brings() {
        let s = scene(&arts(10)).expect("a sala abre");
        assert_eq!((s.width, s.height), (20.0, 15.0));
        assert_eq!(s.walls.len(), 7);
        assert_eq!(s.walls.iter().filter(|w| !w.hides).count(), 1);
        assert_eq!(s.ledges.len(), 2);
        assert_eq!(s.difficult.len(), 2);
        assert_eq!(s.pieces.len(), PIECES.len());
        assert_eq!(s.selected, Some(0));
        // os muros que tapam são os da visão; o que não tapa só barra o caminho
        let b = Board::new(&s);
        assert_eq!(b.scene_walls().len(), 6);
    }

    #[test]
    fn the_pieces_stand_clear_of_walls_and_each_other() {
        let s = scene(&arts(10)).expect("sala");
        let r = TOKEN_R_CM as f32 / 100.0;
        for (i, q) in s.pieces.iter().enumerate() {
            let at = (q.pos.x, q.pos.z);
            for w in &s.walls {
                assert!(
                    dist_to_segment(at, w.a, w.b) > r + w.thickness * 0.5,
                    "peça {i} no muro"
                );
            }
            for &(a, b) in &s.ledges {
                assert!(dist_to_segment(at, a, b) > r, "peça {i} na beira");
            }
            for o in &s.pieces[i + 1..] {
                let (dx, dz) = (o.pos.x - at.0, o.pos.z - at.1);
                assert!(
                    dx * dx + dz * dz > (2.0 * r) * (2.0 * r),
                    "peça {i} encosta em outra"
                );
            }
        }
        // a peça 2 fica no terreno difícil
        let b = Board::new(&s);
        assert!(b.is_difficult(point(s.pieces[2].cm).expect("p")));
    }

    #[test]
    fn the_wall_cuts_the_area_and_the_low_wall_does_not() {
        let s = scene(&arts(10)).expect("sala");
        let b = Board::new(&s);
        let v = Vision::new(&s, &b);
        // a explosão ao lado da peça 0 alcança a base da 1, mas o muro está no meio
        let at = p(620, 800);
        let area = Tool::Burst.area(at, at).expect("área");
        let base1 = Shape::circle(point(s.pieces[1].cm).expect("p"), TOKEN_R_CM).expect("s");
        assert!(fraction_inside(base1, area) > 0, "sem muro, a 1 entraria");
        let h = hits(&s, area, None, v.sight());
        assert!(h.iter().all(|h| h.piece != 1), "o muro tapa: {h:?}");
        assert!(h.iter().any(|h| h.piece == 0));
        // o trecho que não tapa deixa a explosão passar: no centro da 7, ao norte, ela pega a 6, ao sul
        let at = point(s.pieces[7].cm).expect("p");
        let area = Tool::Burst.area(at, at).expect("área");
        let h = hits(&s, area, None, v.sight());
        assert!(h.iter().any(|h| h.piece == 6), "a grade não tapa: {h:?}");
        // e a visão: a 6 vê a 7 pela grade; a 0 não vê a 1; o jogador não vê a 9, e a régua não a conta
        assert!(v.sees(6, 7));
        assert!(!v.sees(0, 1));
        assert!(!v.side_sees(0, 9));
        let mut b = b;
        b.set_seen(0, v.seen_by(0));
        assert!(!b.blocker_ids(&s, 0).contains(&9));
    }

    #[test]
    fn the_fan_starts_in_front_of_the_caster_against_the_wall() {
        let s = scene(&arts(10)).expect("sala");
        let c = point(s.pieces[0].cm).expect("p");
        let area = Tool::Fan.area(c, p(c.x() + 300, c.y())).expect("leque");
        assert_eq!(area.origin(), p(c.x() + TOKEN_R_CM, c.y()));
    }

    #[test]
    fn a_broken_map_gives_the_error_in_portuguese() {
        let e = from_json("{\"version\": 1}", &arts(1)).expect_err("quebrado");
        assert_eq!(e, "O mapa não abriu: falta o campo nome");
        let e = from_json("{", &arts(1)).expect_err("quebrado");
        assert!(e.starts_with("O mapa não abriu: JSON malformado"), "{e}");
        let bad = MAP_JSON.replace("\"tapa\": false", "\"tapa\": 0");
        let e = from_json(&bad, &arts(1)).expect_err("quebrado");
        assert_eq!(e, "O mapa não abriu: tipo errado");
    }
}
