//! Os mapas prontos da mesa (tarefa 145, F6c), conferidos no motor: cada um abre, nenhuma fresta deixa passar de uma sala para
//! fora com as portas fechadas, as portas abertas ligam tudo, e cabem dez peças. Os arquivos nascem de
//! `tools/grid/mapas-prontos.mjs`.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "arquivo de teste: a falha do teste é o aviso"
)]

use centelha_grid::Point;
use centelha_grid::map::{DoorState, Map, OpeningKind};
use centelha_grid::path::Wall;
use centelha_grid::path::check_path;

/// O raio de quem procura fresta (um ponto) e o de uma pessoa, em cm.
const PROBE: i32 = 0;
const PERSON: i32 = 25;
/// O passo da sonda. Um ponto que anda de 5 em 5 cm acha todo vão reto com 5 cm livres ou mais; o mais estreito não, e nele não
/// passa peça nenhuma que se use.
const STEP: i32 = 5;

fn ready() -> Vec<(String, Map)> {
    let dir = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../centelha-web/art/grid/mapas"
    );
    let mut files: Vec<_> = std::fs::read_dir(dir)
        .unwrap()
        .map(|f| f.unwrap().path())
        .collect();
    files.sort();
    files
        .iter()
        .map(|p| {
            let map = Map::from_json(&std::fs::read_to_string(p).unwrap())
                .unwrap_or_else(|e| panic!("{}: {e}", p.display()));
            (p.file_stem().unwrap().to_string_lossy().into_owned(), map)
        })
        .collect()
}

/// O que barra o caminho com todas as portas no estado dado; a janela não se atravessa.
fn barriers(map: &Map, doors: DoorState) -> Vec<Wall> {
    let states: Vec<(usize, DoorState)> = map
        .openings()
        .iter()
        .filter(|o| o.kind() == OpeningKind::Door)
        .map(|o| (o.wall(), doors))
        .collect();
    map.path_walls_with(&states)
}

fn at(x: i32, y: i32) -> Point {
    Point::new(x, y).unwrap()
}

/// Até onde um corpo de raio `r` chega a partir de `from`, andando na grade de [`STEP`].
fn reach(map: &Map, walls: &[Wall], r: i32, from: (i32, i32)) -> Vec<(i32, i32)> {
    let (w, h) = (map.width() / STEP, map.height() / STEP);
    let index = |(x, y): (i32, i32)| usize::try_from(y / STEP * (w + 1) + x / STEP).unwrap();
    let mut seen = vec![false; usize::try_from((w + 1) * (h + 1)).unwrap()];
    let mut todo = vec![from];
    let mut out = Vec::new();
    seen[index(from)] = true;
    while let Some(p) = todo.pop() {
        out.push(p);
        for (dx, dy) in [(STEP, 0), (-STEP, 0), (0, STEP), (0, -STEP)] {
            let q = (p.0 + dx, p.1 + dy);
            if q.0 < 0 || q.1 < 0 || q.0 > map.width() || q.1 > map.height() || seen[index(q)] {
                continue;
            }
            if check_path(r, &[at(p.0, p.1), at(q.0, q.1)], walls, &[], &[]).is_ok() {
                seen[index(q)] = true;
                todo.push(q);
            }
        }
    }
    out
}

#[test]
fn every_ready_map_opens_and_says_what_it_is() {
    let maps = ready();
    let names: Vec<&str> = maps.iter().map(|(id, _)| id.as_str()).collect();
    assert_eq!(
        names,
        [
            "corredor-com-duas-salas",
            "sala-com-porta",
            "terreno-aberto"
        ]
    );
    for (id, m) in &maps {
        assert_eq!((m.version(), m.source()), (4, "Centelha"), "{id}");
        assert!(!m.name().is_empty() && !m.license().is_empty(), "{id}");
        // o limite do contrato: o muro é pelo menos tão grosso quanto a porta que ele encosta
        for o in m.openings() {
            let door = &m.walls()[o.wall()];
            for w in m.walls() {
                let touches = [w.a(), w.b()]
                    .iter()
                    .any(|p| *p == door.a() || *p == door.b());
                assert!(!touches || w.thickness() >= door.thickness(), "{id}");
            }
        }
    }
}

/// Toda abertura termina, dos dois lados, no ponto em que um muro começa. É o que pega a fresta mais fina que a sonda.
#[test]
fn every_opening_meets_its_walls_at_the_same_point() {
    for (id, m) in ready() {
        let is_opening = |i: usize| m.openings().iter().any(|o| o.wall() == i);
        for o in m.openings() {
            let door = &m.walls()[o.wall()];
            for end in [door.a(), door.b()] {
                let met = m
                    .walls()
                    .iter()
                    .enumerate()
                    .any(|(i, w)| !is_opening(i) && (w.a() == end || w.b() == end));
                assert!(met, "{id}: a abertura solta em ({}, {})", end.x(), end.y());
            }
        }
    }
}

type Spot = (i32, i32);

/// Um ponto de dentro e um de fora de cada lugar fechado.
fn closed_places(id: &str) -> &'static [(Spot, Spot)] {
    match id {
        "sala-com-porta" => &[((700, 300), (200, 300))],
        "corredor-com-duas-salas" => &[((300, 200), (300, 550)), ((1000, 900), (300, 550))],
        _ => &[],
    }
}

#[test]
fn no_crack_lets_a_body_through_and_the_doors_do() {
    for (id, m) in ready() {
        let shut = barriers(&m, DoorState::Closed);
        let open = barriers(&m, DoorState::Open);
        for &(inside, outside) in closed_places(&id) {
            let through = reach(&m, &shut, PROBE, inside);
            assert!(through.len() > 100, "{id}: a sonda não andou");
            assert!(
                !through.contains(&outside),
                "{id}: há fresta de {inside:?} a {outside:?}"
            );
            assert!(
                reach(&m, &open, PERSON, inside).contains(&outside),
                "{id}: a porta aberta não liga {inside:?} a {outside:?}"
            );
        }
    }
}

#[test]
fn ten_people_fit_and_reach_each_other() {
    for (id, m) in ready() {
        let walls = barriers(&m, DoorState::Open);
        let mut free: Vec<(i32, i32)> = Vec::new();
        for p in reach(&m, &walls, PERSON, (200, 300)) {
            if p.0 >= PERSON
                && p.1 >= PERSON
                && free
                    .iter()
                    .all(|q| (q.0 - p.0).pow(2) + (q.1 - p.1).pow(2) >= (4 * PERSON).pow(2))
            {
                free.push(p);
            }
        }
        assert!(free.len() >= 10, "{id}: cabem {}", free.len());
    }
}

/// A sonda acha o vão entre dois muros comuns, onde quer que ele caia: 25 cm entre os eixos deixam 5 cm livres (a ponta do muro
/// é redonda, e cada lado come 10 cm). Sem isto, o teste das frestas poderia passar por não enxergar.
#[test]
fn the_probe_finds_a_gap_between_two_plain_walls() {
    let text = include_str!("../../centelha-web/art/grid/mapas/corredor-com-duas-salas.json");
    let whole = r#"{"de":[500,450],"ate":[1500,450],"espessura":20,"tapa":true}"#;
    assert_eq!(text.matches(whole).count(), 1);
    for from in 800..805 {
        let split = format!(
            r#"{{"de":[500,450],"ate":[{from},450],"espessura":20,"tapa":true}},{{"de":[{},450],"ate":[1500,450],"espessura":20,"tapa":true}}"#,
            from + 25
        );
        let map = Map::from_json(&text.replace(whole, &split)).unwrap();
        let shut = barriers(&map, DoorState::Closed);
        assert!(
            reach(&map, &shut, PROBE, (300, 200)).contains(&(300, 550)),
            "a sonda não viu o vão que começa em {from}"
        );
    }
}
