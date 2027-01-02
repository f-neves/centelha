//! Os mapas prontos da mesa (tarefa 145, F6c), conferidos no motor: cada um abre, nenhuma fresta deixa passar de uma sala para
//! fora com as portas fechadas, cada porta aberta liga os dois lados dela, o mapa dos jogadores não denuncia a porta secreta, e
//! cabem dez peças. Os arquivos nascem de `tools/grid/mapas-prontos.mjs`.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "arquivo de teste: a falha do teste é o aviso"
)]

use std::borrow::Cow;

use centelha_grid::Point;
use centelha_grid::board::objects::Objects;
use centelha_grid::board::wire;
use centelha_grid::door::{DoorAction, DoorActor, Doors};
use centelha_grid::map::{DoorState, Map, OpeningKind, RegionKind};
use centelha_grid::path::Wall;
use centelha_grid::path::check_path;
use serde_json::{Value, json};

/// O raio de quem procura fresta (um ponto) e o de uma pessoa, em cm.
const PROBE: i32 = 0;
const PERSON: i32 = 25;
/// A altura de quem anda, em cm: é dela que saem o degrau e a descida.
const HEIGHT: i32 = 170;
/// O passo da sonda. Um ponto que anda de 5 em 5 cm acha todo vão reto com 5 cm livres ou mais; o mais estreito não, e nele não
/// passa peça nenhuma que se use.
const STEP: i32 = 5;
/// O lado do quadrado em que a sonda guarda os muros de perto, em cm.
const BLOCK: i32 = 200;
/// O raio de uma criatura Grande, em cm: `radius_of(Size::Large)`, a metade da largura mediana do bestiário.
const LARGE: i32 = 40;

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

/// O mapa com os objetos dele de pé, no lugar: cada lado de um objeto barra como um muro.
fn furnished(map: &Map) -> Cow<'_, Map> {
    Objects::default().furnish(map)
}

/// O que barra o caminho com todas as portas no estado dado; a janela não se atravessa.
fn barriers(map: &Map, doors: DoorState) -> Vec<Wall> {
    let states: Vec<(usize, DoorState)> = map
        .openings()
        .iter()
        .filter(|o| o.kind() == OpeningKind::Door)
        .map(|o| (o.wall(), doors))
        .collect();
    furnished(map).path_walls_with(&states)
}

fn at(x: i32, y: i32) -> Point {
    Point::new(x, y).unwrap()
}

/// O passo da sonda no mapa: o que não tem porta nem janela não tem sala fechada, e a grade de 10 cm basta.
fn step_of(map: &Map) -> i32 {
    if map.openings().is_empty() {
        2 * STEP
    } else {
        STEP
    }
}

/// Até onde um corpo de raio `r` chega a partir de `from`, andando na grade de [`step_of`], sem olhar a altura do chão.
fn reach(map: &Map, walls: &[Wall], r: i32, from: (i32, i32)) -> Vec<(i32, i32)> {
    walk(map, walls, r, from, |_| true)
}

/// Por onde se entra no mapa. Na masmorra o canto é rocha.
fn entrance(id: &str) -> Spot {
    match id {
        "cripta" | "celas-da-prisao" => (50, 900),
        "templo-subterraneo" => (50, 1200),
        "esgoto" => (100, 750),
        "caverna" => (100, 1230),
        "arena" => (100, 1400),
        "mina-abandonada" => (100, 1150),
        "passo-da-montanha" => (100, 900),
        "desfiladeiro" => (100, 950),
        "patio-do-castelo" => (100, 2500),
        "praia-com-rochedos" => (100, 1250),
        "labirinto" => (50, 50),
        "lago-gelado" => (100, 1250),
        _ => (100, 100),
    }
}

/// Até onde uma pessoa chega andando, com todas as portas abertas: os muros, o degrau e a descida.
fn on_foot(map: &Map, from: (i32, i32)) -> Vec<(i32, i32)> {
    on_foot_of(map, PERSON, from, false)
}

/// O mesmo, para um corpo de raio `r`. Com `back`, de onde se chega andando a `from`.
fn on_foot_of(map: &Map, r: i32, from: Spot, back: bool) -> Vec<Spot> {
    let (walls, ground) = (barriers(map, DoorState::Open), map.ground());
    walk(map, &walls, r, from, |leg| {
        let turned = [leg[1], leg[0]];
        ground
            .check_climb(HEIGHT, if back { &turned } else { leg })
            .is_ok()
    })
}

/// Os muros que podem barrar um corpo de raio `r` em cada quadrado de [`BLOCK`] do mapa.
fn blocks(map: &Map, walls: &[Wall], r: i32) -> Vec<Vec<Wall>> {
    let across = map.width() / BLOCK + 1;
    let mut out = vec![Vec::new(); usize::try_from(across * (map.height() / BLOCK + 1)).unwrap()];
    for w in walls {
        let room = r + w.thickness() + 2 * STEP + 1;
        let range = |a: i32, b: i32, last: i32| {
            (a.min(b) - room).max(0) / BLOCK..=(a.max(b) + room).min(last) / BLOCK
        };
        for y in range(w.a().y(), w.b().y(), map.height()) {
            for x in range(w.a().x(), w.b().x(), map.width()) {
                out[usize::try_from(y * across + x).unwrap()].push(*w);
            }
        }
    }
    out
}

fn walk(
    map: &Map,
    walls: &[Wall],
    r: i32,
    from: (i32, i32),
    climbs: impl Fn(&[Point]) -> bool,
) -> Vec<(i32, i32)> {
    let step = step_of(map);
    let (w, h) = (map.width() / step, map.height() / step);
    let index = |(x, y): (i32, i32)| usize::try_from(y / step * (w + 1) + x / step).unwrap();
    let near = blocks(map, walls, r);
    let across = map.width() / BLOCK + 1;
    let mut seen = vec![false; usize::try_from((w + 1) * (h + 1)).unwrap()];
    let mut todo = vec![from];
    let mut out = Vec::new();
    seen[index(from)] = true;
    while let Some(p) = todo.pop() {
        out.push(p);
        for (dx, dy) in [(step, 0), (-step, 0), (0, step), (0, -step)] {
            let q = (p.0 + dx, p.1 + dy);
            if q.0 < 0 || q.1 < 0 || q.0 > map.width() || q.1 > map.height() || seen[index(q)] {
                continue;
            }
            let leg = [at(p.0, p.1), at(q.0, q.1)];
            let walls = &near[usize::try_from(p.1 / BLOCK * across + p.0 / BLOCK).unwrap()];
            if check_path(r, &leg, walls, &[], &[]).is_ok() && climbs(&leg) {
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
            "acampamento-na-estrada",
            "aldeia",
            "arena",
            "beco-e-telhados",
            "biblioteca",
            "cais-do-porto",
            "caverna",
            "celas-da-prisao",
            "cemiterio",
            "clareira-na-floresta",
            "conves-de-um-navio",
            "corredor-com-duas-salas",
            "cripta",
            "desfiladeiro",
            "esgoto",
            "fazenda-com-celeiro",
            "floresta-fechada",
            "labirinto",
            "lago-gelado",
            "mina-abandonada",
            "oasis-no-deserto",
            "pantano",
            "passo-da-montanha",
            "patio-do-castelo",
            "planicie-com-colinas",
            "ponte-sobre-o-fosso",
            "portao-da-muralha",
            "praca-do-mercado",
            "praia-com-rochedos",
            "ruinas-na-mata",
            "sala-com-porta",
            "salao-com-galeria",
            "salao-do-trono",
            "taverna",
            "templo-subterraneo",
            "terreno-aberto",
            "torre-em-ruinas",
            "vau-do-rio"
        ]
    );
    for (id, m) in &maps {
        // os que têm objetos do motor
        let furnished = [
            "acampamento-na-estrada",
            "cais-do-porto",
            "conves-de-um-navio",
            "fazenda-com-celeiro",
            "praca-do-mercado",
            "taverna",
        ];
        let has_things = furnished.contains(&id.as_str());
        // a 7 é a do teto: quem tem e quem não tem, no `ready_ceilings`
        let version = match m.regions().iter().any(|r| r.ceiling().is_some()) {
            true => 7,
            false if has_things => 6,
            false => 4,
        };
        assert_eq!((m.version(), m.source()), (version, "Centelha"), "{id}");
        assert_eq!(m.objects().is_empty(), !has_things, "{id}");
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

/// O que barra com só a porta `wall` aberta.
fn only_open(map: &Map, wall: usize) -> Vec<Wall> {
    let states: Vec<(usize, DoorState)> = doors_of(map)
        .into_iter()
        .map(|w| {
            let open = w == wall;
            (
                w,
                if open {
                    DoorState::Open
                } else {
                    DoorState::Closed
                },
            )
        })
        .collect();
    furnished(map).path_walls_with(&states)
}

fn doors_of(map: &Map) -> Vec<usize> {
    map.openings()
        .iter()
        .filter(|o| o.kind() == OpeningKind::Door)
        .map(centelha_grid::map::Opening::wall)
        .collect()
}

type Spot = (i32, i32);

/// Um ponto de dentro e um de fora de cada lugar fechado.
fn closed_places(id: &str) -> &'static [(Spot, Spot)] {
    match id {
        "sala-com-porta" => &[((700, 300), (200, 300))],
        "corredor-com-duas-salas" => &[((300, 200), (300, 550)), ((1000, 900), (300, 550))],
        "taverna" => &[
            ((700, 800), (100, 100)),
            ((1200, 900), (100, 100)),
            ((1200, 900), (700, 800)),
        ],
        "ponte-sobre-o-fosso" => &[((1600, 700), (700, 700))],
        "salao-com-galeria" => &[((1000, 1100), (100, 100))],
        "praca-do-mercado" => &[
            ((500, 200), (1600, 1000)),
            ((1100, 200), (1600, 1000)),
            ((2100, 200), (1600, 1000)),
            ((2650, 200), (1600, 1000)),
            ((600, 2400), (1600, 1000)),
            ((1500, 2400), (1600, 1000)),
            ((2500, 2400), (1600, 1000)),
        ],
        "portao-da-muralha" => &[((1500, 1700), (1500, 600))],
        "cais-do-porto" => &[((2600, 650), (1500, 900))],
        "cemiterio" => &[((1400, 760), (1400, 1100))],
        "cripta" => &[
            ((700, 900), (50, 900)),
            ((1250, 900), (700, 900)),
            ((1800, 840), (1250, 900)),
            ((2000, 1050), (1800, 840)),
            ((1000, 200), (700, 900)),
            ((1000, 200), (1250, 900)),
            ((1000, 200), (1800, 840)),
            ((1000, 1600), (700, 900)),
            ((1000, 1600), (2000, 1050)),
        ],
        "celas-da-prisao" => &[
            ((250, 900), (50, 900)),
            ((1000, 200), (250, 900)),
            ((1000, 900), (250, 900)),
            ((2050, 780), (1000, 200)),
            ((2050, 780), (1000, 900)),
            ((600, 650), (1000, 900)),
            ((1000, 650), (1000, 900)),
            ((1400, 650), (1000, 900)),
            ((600, 1200), (1000, 900)),
            ((1000, 1200), (1000, 900)),
            ((1400, 1200), (1000, 900)),
            ((1400, 1200), (2050, 780)),
        ],
        "templo-subterraneo" => &[
            ((300, 1200), (50, 1200)),
            ((300, 650), (300, 1200)),
            ((300, 1750), (300, 1200)),
            ((650, 1200), (300, 1200)),
            ((650, 1200), (300, 650)),
            ((650, 1200), (300, 1750)),
        ],
        "esgoto" => &[
            ((550, 350), (100, 750)),
            ((2450, 450), (100, 750)),
            ((650, 1600), (100, 1300)),
        ],
        "fazenda-com-celeiro" => &[
            ((480, 450), (100, 100)),
            ((900, 450), (100, 100)),
            ((480, 450), (900, 450)),
            ((2100, 700), (100, 100)),
        ],
        "arena" => &[((1700, 1600), (100, 1400))],
        "salao-do-trono" => &[
            ((1300, 1100), (100, 100)),
            ((2800, 1500), (100, 100)),
            ((2800, 1500), (1300, 1100)),
        ],
        "biblioteca" => &[
            ((1000, 1200), (100, 1900)),
            ((2300, 850), (1000, 1200)),
            ((2300, 1450), (1000, 1200)),
            ((2300, 850), (2300, 1450)),
            ((2300, 1450), (100, 1900)),
        ],
        "aldeia" => &[
            ((800, 600), (2000, 1700)),
            ((2100, 600), (2000, 1700)),
            ((3000, 800), (2000, 1700)),
            ((3550, 700), (2000, 1700)),
            ((3000, 800), (3550, 700)),
            ((900, 2400), (2000, 1700)),
            ((3300, 2250), (2000, 1700)),
        ],
        "lago-gelado" => &[((2900, 550), (100, 1250))],
        "labirinto" => &[((1600, 1200), (50, 50))],
        "patio-do-castelo" => &[((1300, 150), (1300, 500)), ((1600, 1600), (1600, 2400))],
        _ => &[],
    }
}

/// O [`reach`], com o degrau e a descida no mapa em que é um piso alto que fecha o lugar: a muralha, o pátio e a arena.
fn reach_in(id: &str, map: &Map, walls: &[Wall], r: i32, from: Spot) -> Vec<Spot> {
    if !["portao-da-muralha", "patio-do-castelo", "arena"].contains(&id) {
        return reach(map, walls, r, from);
    }
    let ground = map.ground();
    walk(map, walls, r, from, |leg| {
        ground.check_climb(HEIGHT, leg).is_ok()
    })
}

/// As portas do muro do cemitério, que tem uma falha: abertas ou não, se entra. Cada uma com um ponto de cada lado dela.
const YARD_DOORS: [(Spot, Spot); 2] = [((1400, 1850), (1400, 2050)), ((400, 1100), (200, 1100))];

#[test]
fn the_graveyard_is_entered_by_the_gates_and_by_the_gap() {
    let map = map_of("cemiterio");
    let crosses = |doors, (a, b): (Spot, Spot)| {
        let leg = [at(a.0, a.1), at(b.0, b.1)];
        check_path(LARGE, &leg, &barriers(&map, doors), &[], &[]).is_ok()
    };
    for ends in YARD_DOORS {
        assert!(crosses(DoorState::Open, ends), "{ends:?}");
        assert!(!crosses(DoorState::Closed, ends), "{ends:?}");
    }
    let shut = barriers(&map, DoorState::Closed);
    assert!(reach(&map, &shut, PERSON, (100, 100)).contains(&(1400, 1100)));
    let text = map.to_json();
    let gap = r#"{"de":[2500,1190],"ate":[2500,1950]"#;
    assert!(text.contains(gap));
    let whole =
        Map::from_json(&text.replace(gap, r#"{"de":[2500,1020],"ate":[2500,1950]"#)).unwrap();
    let shut = barriers(&whole, DoorState::Closed);
    assert!(!reach(&whole, &shut, PROBE, (100, 100)).contains(&(1400, 1100)));
}

#[test]
fn no_crack_lets_a_body_through_and_the_doors_do() {
    for (id, m) in ready() {
        let shut = barriers(&m, DoorState::Closed);
        let open = barriers(&m, DoorState::Open);
        for &(inside, outside) in closed_places(&id) {
            let through = reach_in(&id, &m, &shut, PROBE, inside);
            assert!(through.len() > 100, "{id}: a sonda não andou");
            assert!(
                !through.contains(&outside),
                "{id}: há fresta de {inside:?} a {outside:?}"
            );
            assert!(
                reach_in(&id, &m, &open, PERSON, inside).contains(&outside),
                "{id}: a porta aberta não liga {inside:?} a {outside:?}"
            );
        }
    }
}

/// Nenhum muro baixo fica enterrado: o topo dele passa do chão em que está.
#[test]
fn no_low_wall_is_buried() {
    for (id, m) in ready() {
        let ground = m.ground();
        let v: Value = serde_json::from_str(&m.to_json()).unwrap();
        for w in v["muros"].as_array().unwrap() {
            let Some(top) = w["topo"].as_i64() else {
                continue;
            };
            let middle = |k: usize| {
                let n = |end: &str| i32::try_from(w[end][k].as_i64().unwrap()).unwrap();
                i32::midpoint(n("de"), n("ate"))
            };
            let (x, y) = (middle(0), middle(1));
            let floor = i64::from(ground.floor_at(at(x, y)));
            assert!(top > floor, "{id}: em ({x}, {y})");
        }
    }
}

/// Cada porta serve para alguma coisa: aberta sozinha, liga um lugar fechado ao lado de fora.
#[test]
fn every_door_alone_joins_its_two_sides() {
    for (id, m) in ready() {
        for wall in doors_of(&m) {
            let (a, b) = (m.walls()[wall].a(), m.walls()[wall].b());
            let middle = ((a.x() + b.x()) / 2, (a.y() + b.y()) / 2);
            // as do muro do cemitério e as da torre, que têm uma falha ao lado, têm prova própria
            if id == "cemiterio" && [(1400, 1950), (300, 1100)].contains(&middle)
                || id == "torre-em-ruinas"
            {
                continue;
            }
            let walls = only_open(&m, wall);
            assert!(
                closed_places(&id).iter().any(|&(inside, outside)| reach_in(
                    &id, &m, &walls, PERSON, inside
                )
                .contains(&outside)),
                "{id}: a porta {wall}, aberta sozinha, não liga nada"
            );
        }
    }
}

const CORRIDOR: &str =
    include_str!("../../centelha-web/art/grid/mapas/corredor-com-duas-salas.json");
/// Os três pedaços da parede com a porta secreta, e a mesma parede sem ela.
const CUT: &str = r#"{"de":[500,450],"ate":[1200,450],"espessura":20,"tapa":true},{"de":[1200,450],"ate":[1300,450],"espessura":20,"tipo":"porta","estado":"fechada","secreta":true,"quem_abre":"todos"},{"de":[1300,450],"ate":[1500,450],"espessura":20,"tapa":true}"#;
const WHOLE: &str = r#"{"de":[500,450],"ate":[1500,450],"espessura":20,"tapa":true}"#;

/// O mapa que vai aos jogadores é, letra por letra, o de uma parede que nunca teve porta ali: nem emenda no muro, nem número de
/// muro a mais. Revelada, ela é uma porta comum, e aberta liga a sala ao corredor.
#[test]
fn the_players_map_does_not_tell_of_the_secret_door() {
    let map = Map::from_json(CORRIDOR).unwrap();
    assert_eq!(CORRIDOR.matches(CUT).count(), 1);
    let plain = Map::from_json(&CORRIDOR.replace(CUT, WHOLE)).unwrap();
    let mut doors = Doors::new(&map);
    let (before, _) = doors.players_map(&map);
    assert_eq!(before.players_text(), plain.players_text());
    // com todas as portas que os jogadores conhecem abertas, a parede segue inteira
    let secret: Vec<usize> = map
        .openings()
        .iter()
        .filter(|o| o.secret())
        .map(centelha_grid::map::Opening::wall)
        .collect();
    let [secret] = secret[..] else {
        panic!("o corredor tem uma porta secreta só")
    };
    assert_eq!(doors_of(&before).len() + 1, doors_of(&map).len());

    assert!(
        doors
            .apply(&map, DoorActor::Master, DoorAction::Reveal, secret, &[])
            .is_ok()
    );
    let (after, _) = doors.players_map(&map);
    let (known, now) = (doors_of(&before).len(), doors_of(&after));
    assert_eq!(now.len(), known + 1);
    let shown = now
        .into_iter()
        .find(|w| after.walls()[*w].a() == at(1200, 450))
        .unwrap();
    assert!(
        reach(&after, &only_open(&after, shown), PERSON, (1250, 300)).contains(&(1250, 550)),
        "revelada e aberta, ela não liga a sala ao corredor"
    );
}

/// Também nas masmorras: o mapa dos jogadores é o da parede que nunca teve a porta.
#[test]
fn the_dungeons_do_not_tell_of_their_secret_doors() {
    for id in ["cripta", "celas-da-prisao", "salao-do-trono", "labirinto"] {
        let map = map_of(id);
        let mut plain: Value = serde_json::from_str(&map.to_json()).unwrap();
        let walls = plain["muros"].as_array_mut().unwrap();
        while let Some(i) = walls.iter().position(|w| w["secreta"] == json!(true)) {
            // os pedaços de cada lado viram um muro só
            let end = walls[i + 1]["ate"].clone();
            walls[i - 1]["ate"] = end;
            walls.drain(i..=i + 1);
        }
        let plain = Map::from_json(&plain.to_string()).unwrap();
        assert!(plain.openings().iter().all(|o| !o.secret()));
        let (known, _) = Doors::new(&map).players_map(&map);
        assert_eq!(known.players_text(), plain.players_text(), "{id}");
    }
}

/// Nos outros mapas não há segredo, e a versão dos jogadores é a do Mestre.
#[test]
fn the_other_maps_hold_no_secret() {
    for (id, m) in ready() {
        let secrets = m.openings().iter().filter(|o| o.secret()).count();
        let want = match id.as_str() {
            "corredor-com-duas-salas" | "celas-da-prisao" | "salao-do-trono" | "labirinto" => 1,
            "cripta" => 2,
            _ => 0,
        };
        assert_eq!(secrets, want, "{id}");
    }
}

#[test]
fn ten_people_fit_and_reach_each_other() {
    for (id, m) in ready() {
        let walls = barriers(&m, DoorState::Open);
        let mut free: Vec<(i32, i32)> = Vec::new();
        for p in reach(&m, &walls, PERSON, entrance(&id)) {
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
    let text = CORRIDOR;
    let whole = r#"{"de":[500,450],"ate":[1200,450],"espessura":20,"tapa":true}"#;
    assert_eq!(text.matches(whole).count(), 1);
    for from in 800..805 {
        let split = format!(
            r#"{{"de":[500,450],"ate":[{from},450],"espessura":20,"tapa":true}},{{"de":[{},450],"ate":[1200,450],"espessura":20,"tapa":true}}"#,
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

fn map_of(id: &str) -> Map {
    ready().into_iter().find(|(name, _)| name == id).unwrap().1
}

const MOAT: &str = include_str!("../../centelha-web/art/grid/mapas/ponte-sobre-o-fosso.json");
const WEST_RAMP: &str = r#"{"tipo":"piso","pontos":[[200,1100],[800,1100],[800,1300],[200,1300]],"rampa":{"de":[200,1200,0],"ate":[800,1200,-300]}},"#;
const EAST_RAMP: &str = r#"{"tipo":"piso","pontos":[[1200,100],[1800,100],[1800,300],[1200,300]],"rampa":{"de":[1200,200,-300],"ate":[1800,200,0]}},"#;

/// O texto sem os pedaços dados, cada um achado uma vez só.
fn without(text: &str, parts: &[&str]) -> Map {
    let mut text = text.to_owned();
    for part in parts {
        assert_eq!(text.matches(part).count(), 1, "{part}");
        text = text.replace(part, "");
    }
    Map::from_json(&text).unwrap()
}

/// O chão tem uma altura só em cada ponto, e a ponte corta o fosso em dois: por baixo dela não se passa. De cada metade se sai
/// pela rampa dela, e por nenhum outro lugar.
#[test]
fn each_half_of_the_moat_is_left_by_its_own_ramp_and_nowhere_else() {
    let (north, south, near, far) = ((1000, 300), (1000, 1200), (100, 700), (1900, 700));
    let moat = map_of("ponte-sobre-o-fosso");
    let heights = [north, south, (1000, 700), near, far];
    assert_eq!(
        heights.map(|(x, y)| moat.ground().floor_at(at(x, y))),
        [-300, -300, 0, 0, 0]
    );
    for (gone, from_north, from_south) in [
        (&[][..], true, true),
        (&[WEST_RAMP], true, false),
        (&[EAST_RAMP], false, true),
    ] {
        let map = without(MOAT, gone);
        for (bottom, leaves) in [(north, from_north), (south, from_south)] {
            let out = on_foot(&map, bottom);
            assert_eq!(out.contains(&near), leaves, "{bottom:?} sem {gone:?}");
            assert_eq!(out.contains(&far), leaves, "{bottom:?} sem {gone:?}");
        }
        // a ponte liga as margens, e só pela rampa se desce andando
        let over = on_foot(&map, near);
        assert!(over.contains(&far), "a ponte não liga as margens");
        assert_eq!(over.contains(&north), from_north, "sem {gone:?}");
        assert_eq!(over.contains(&south), from_south, "sem {gone:?}");
    }
}

const HALL: &str = include_str!("../../centelha-web/art/grid/mapas/salao-com-galeria.json");
const WEST_STAIRS: &str = r#"{"tipo":"piso","pontos":[[200,500],[350,500],[350,1000],[200,1000]],"rampa":{"de":[275,1000,0],"ate":[275,500,250]}},"#;
const EAST_STAIRS: &str = r#"{"tipo":"piso","pontos":[[1650,500],[1800,500],[1800,1000],[1650,1000]],"rampa":{"de":[1725,1000,0],"ate":[1725,500,250]}},"#;

/// À galeria se sobe por qualquer das duas escadas, e por nenhum outro lugar.
#[test]
fn the_gallery_is_reached_by_either_staircase_and_nowhere_else() {
    for (gone, climbs) in [
        (&[][..], true),
        (&[WEST_STAIRS], true),
        (&[EAST_STAIRS], true),
        (&[WEST_STAIRS, EAST_STAIRS], false),
    ] {
        let map = without(HALL, gone);
        assert_eq!(map.ground().floor_at(at(1000, 300)), 250);
        assert_eq!(
            on_foot(&map, (1000, 1100)).contains(&(1000, 300)),
            climbs,
            "{} escadas a menos",
            gone.len()
        );
    }
}

/// Pela falha do peitoril se desce saltando, e andando não; o peitoril barra os dois.
#[test]
fn the_gap_in_the_parapet_is_for_jumping() {
    let map = map_of("salao-com-galeria");
    let (walls, ground) = (barriers(&map, DoorState::Open), map.ground());
    let down = |x: i32| [at(x, 400), at(x, 650)];
    for x in [940, 1000, 1060] {
        assert!(
            check_path(PERSON, &down(x), &walls, &[], &[]).is_ok(),
            "{x}"
        );
        assert!(ground.check_climb(HEIGHT, &down(x)).is_err(), "{x}");
        let jump = ground.check_climb_jump(HEIGHT, &down(x)).unwrap();
        assert!(jump.is_some(), "{x}");
    }
    for x in [500, 850, 1150, 1500] {
        assert!(
            check_path(PERSON, &down(x), &walls, &[], &[]).is_err(),
            "{x}"
        );
    }
}

/// Ao palco da taverna se sobe andando, por qualquer lado livre.
#[test]
fn the_stage_is_a_single_step() {
    let map = map_of("taverna");
    let ground = map.ground();
    assert_eq!(ground.floor_at(at(350, 350)), 50);
    for from in [at(700, 350), at(350, 700)] {
        assert!(ground.check_climb(HEIGHT, &[from, at(350, 350)]).is_ok());
    }
}

/// O corpo de uma peça no formato da mesa.
const BODY: &str =
    include_str!("../../centelha-grid/tests/fixtures/mesa/cenario/02-por-a-peca-1.json");
const KEY: &str = "000102030405060708090a0b0c0d0e0f";

fn bytes_of(base64: &str) -> Vec<u8> {
    const LETTERS: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let (mut out, mut acc, mut bits) = (Vec::new(), 0_u32, 0);
    for c in base64.bytes().filter(|&c| c != b'=') {
        let six = LETTERS.iter().position(|&l| l == c).unwrap();
        acc = (acc << 6) | u32::try_from(six).unwrap();
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push(u8::try_from((acc >> bits) & 0xff).unwrap());
        }
    }
    out
}

/// O que o grupo vê, pelas chamadas do servidor: o combate abre no mapa, a peça de um jogador entra em `mine` e as do Mestre em
/// `others`. Devolve quais das outras estão na vista.
fn seen_from(id: &str, mine: Spot, others: &[Spot]) -> Vec<Spot> {
    let text = map_of(id).to_json();
    let read = |reply: &str| -> Value { serde_json::from_str(reply).unwrap() };
    let snapshot = |v: &Value| bytes_of(v["instantaneo"].as_str().unwrap_or_else(|| panic!("{v}")));
    let mut now = snapshot(&read(&wire::new_combat(&text, "pgr")));
    for (k, &(x, y)) in std::iter::once(&mine).chain(others).enumerate() {
        let mut body = read(BODY)["intencao"]["corpo"].take();
        body["pos"] = json!([x, y]);
        body["lado"] = json!(usize::from(k > 0));
        body["dono"] = if k == 0 { json!(7) } else { json!("mestre") };
        let place = json!({"v": 1, "tipo": "por", "peca": k + 1, "corpo": body});
        now = snapshot(&read(&wire::intent(
            &now,
            &text,
            "mestre",
            &place.to_string(),
        )));
    }
    let view = read(&wire::view(&now, &text, "jogadores", "chao", KEY));
    let pieces = view["vista"]["pecas"].as_array().unwrap();
    let spots: Vec<Value> = pieces.iter().map(|p| p["pos"].clone()).collect();
    assert!(spots.contains(&json!([mine.0, mine.1])));
    others
        .iter()
        .copied()
        .filter(|o| spots.contains(&json!([o.0, o.1])))
        .collect()
}

/// O peitoril esconde quem está atrás dele, dos dois lados, e quem está na falha aparece a quem olha de frente.
#[test]
fn the_parapet_hides_who_is_behind_it() {
    let hall = "salao-com-galeria";
    let (above, in_the_gap, outside) = ((600, 300), (1000, 350), (100, 100));
    assert_eq!(
        seen_from(hall, (600, 850), &[above, in_the_gap, outside]),
        []
    );
    assert_eq!(
        seen_from(hall, (1000, 850), &[above, in_the_gap]),
        [in_the_gap]
    );
    let (at_its_foot, far) = ((600, 600), (600, 1100));
    assert_eq!(seen_from(hall, above, &[at_its_foot, far, outside]), [far]);
}

/// Do salão da taverna não se vê o depósito nem a rua.
#[test]
fn the_storeroom_is_not_seen_from_the_hall() {
    let (on_stage, stored, street) = ((350, 350), (1200, 800), (1500, 1200));
    assert_eq!(
        seen_from("taverna", (700, 800), &[on_stage, stored, street]),
        [on_stage]
    );
}

/// Do fundo do fosso se vê quem está perto da beira, e não a casa da guarda, o fundo da margem nem a outra metade.
#[test]
fn the_bottom_of_the_moat_sees_little() {
    let (guard, edge, bank, half) = ((1600, 700), (700, 300), (300, 500), (1000, 1200));
    let others = [guard, edge, bank, half];
    assert_eq!(
        seen_from("ponte-sobre-o-fosso", (1000, 300), &others),
        [edge]
    );
}

/// De todo lugar aonde se chega andando se volta andando: nenhum buraco prende ninguém.
#[test]
fn nobody_is_trapped() {
    for (id, m) in ready() {
        let back: std::collections::HashSet<Spot> = on_foot_of(&m, PERSON, entrance(&id), true)
            .into_iter()
            .collect();
        let out = on_foot(&m, entrance(&id));
        // a partida num lugar tapado daria uma prova vazia
        assert!(out.len() > 100, "{id}: a sonda não anda");
        let stuck = out.into_iter().find(|p| !back.contains(p));
        assert_eq!(stuck, None, "{id}");
    }
}

/// Uma criatura Grande atravessa cada campo de um lado ao outro.
#[test]
fn a_large_creature_crosses() {
    for (id, from, to) in [
        ("clareira-na-floresta", (60, 700), (2940, 500)),
        ("floresta-fechada", (60, 1500), (2540, 820)),
        ("floresta-fechada", (780, 60), (1820, 2140)),
        ("planicie-com-colinas", (100, 100), (3900, 2900)),
        ("pantano", (100, 1180), (2900, 560)),
        ("taverna", (100, 100), (700, 700)),
        ("taverna", (100, 100), (1200, 800)),
        ("taverna", (100, 100), (350, 400)),
        ("vau-do-rio", (100, 1080), (3300, 1080)),
        ("praca-do-mercado", (100, 1300), (3100, 1300)),
        ("praca-do-mercado", (1600, 100), (1600, 1900)),
        ("beco-e-telhados", (100, 1000), (2340, 1000)),
        ("portao-da-muralha", (1500, 300), (1500, 2000)),
        ("cais-do-porto", (100, 1000), (1700, 1700)),
        ("cemiterio", (1400, 2100), (1400, 1100)),
        ("cripta", (50, 900), (1800, 840)),
        ("celas-da-prisao", (50, 900), (2050, 780)),
        ("templo-subterraneo", (50, 1200), (2700, 1500)),
        ("esgoto", (100, 750), (2900, 1300)),
        ("caverna", (100, 1230), (3100, 1430)),
        ("caverna", (100, 1230), (2500, 500)),
        ("acampamento-na-estrada", (60, 1180), (2940, 1120)),
        ("acampamento-na-estrada", (1440, 740), (1500, 1900)),
        ("fazenda-com-celeiro", (100, 100), (3300, 2500)),
        ("fazenda-com-celeiro", (100, 100), (2700, 900)),
        ("patio-do-castelo", (1600, 2500), (1600, 500)),
        ("patio-do-castelo", (1600, 2500), (300, 1900)),
        ("desfiladeiro", (100, 950), (3900, 850)),
        ("desfiladeiro", (100, 950), (2000, 200)),
        ("desfiladeiro", (100, 950), (2000, 1600)),
        ("praia-com-rochedos", (100, 1250), (3500, 1250)),
        ("praia-com-rochedos", (100, 1250), (2080, 1200)),
        ("praia-com-rochedos", (100, 1250), (2850, 300)),
        ("conves-de-um-navio", (100, 100), (500, 870)),
        ("conves-de-um-navio", (100, 100), (3000, 870)),
        ("conves-de-um-navio", (1600, 700), (1500, 1600)),
        ("arena", (100, 1400), (3300, 1400)),
        ("arena", (100, 1400), (1700, 150)),
        ("arena", (100, 1400), (1700, 2420)),
        ("mina-abandonada", (100, 1150), (3100, 1790)),
        ("mina-abandonada", (100, 1150), (2150, 790)),
        ("ruinas-na-mata", (60, 1380), (3100, 1240)),
        ("ruinas-na-mata", (1500, 60), (1440, 2540)),
        ("ruinas-na-mata", (60, 1380), (2060, 1300)),
        ("passo-da-montanha", (100, 900), (3500, 950)),
        ("passo-da-montanha", (100, 900), (2200, 500)),
        ("torre-em-ruinas", (100, 100), (1500, 900)),
        ("torre-em-ruinas", (100, 100), (900, 1150)),
        ("salao-do-trono", (100, 100), (2300, 1000)),
        ("salao-do-trono", (100, 100), (1400, 350)),
        ("salao-do-trono", (100, 100), (2800, 1500)),
        ("biblioteca", (100, 100), (1400, 350)),
        ("biblioteca", (100, 100), (2300, 850)),
        ("aldeia", (100, 1500), (3900, 2300)),
        ("aldeia", (2000, 100), (3200, 2250)),
        ("oasis-no-deserto", (60, 1700), (3540, 900)),
        ("oasis-no-deserto", (60, 1700), (700, 700)),
        ("lago-gelado", (60, 1250), (3500, 1330)),
        ("lago-gelado", (1700, 60), (1900, 2540)),
        ("labirinto", (50, 50), (3150, 2550)),
        ("labirinto", (50, 50), (1600, 1180)),
    ] {
        assert!(
            on_foot_of(&map_of(id), LARGE, from, false).contains(&to),
            "{id}: de {from:?} a {to:?}"
        );
    }
}

/// O custo do trecho reto, em cm andados; `None` se algum muro barra.
fn cost(map: &Map, leg: [Spot; 2]) -> Option<u64> {
    let hard: Vec<Vec<Point>> = map
        .regions()
        .iter()
        .filter(|r| r.kind() == RegionKind::Difficult)
        .map(|r| r.points().to_vec())
        .collect();
    let walls = barriers(map, DoorState::Open);
    let cost = check_path(PERSON, &leg.map(|(x, y)| at(x, y)), &walls, &[], &hard).ok()?;
    Some(cost / 1000)
}

/// Na clareira há espaço livre de verdade, e o regato custa o dobro onde quer que se passe.
#[test]
fn the_brook_is_slow_and_the_clearing_is_open() {
    let map = map_of("clareira-na-floresta");
    assert_eq!(cost(&map, [(1000, 1000), (2000, 1000)]), Some(1000));
    let over = cost(&map, [(1680, 1650), (1680, 1960)]).unwrap();
    assert!((440..520).contains(&over), "{over}");
}

/// O tronco caído esconde quem se deita atrás, e não quem está de pé; e as árvores tapam quem está no mato.
#[test]
fn the_trees_hide_and_the_clearing_shows() {
    let seen = seen_from(
        "clareira-na-floresta",
        (1500, 1450),
        &[
            (1500, 1000),
            (1000, 1000),
            (2000, 1000),
            (300, 2200),
            (2300, 400),
        ],
    );
    assert_eq!(seen, [(1500, 1000), (1000, 1000), (2000, 1000)]);
}

/// Na floresta fechada, do cruzamento das trilhas se vê quem anda nelas de perto, e não quem está no meio das árvores.
#[test]
fn the_thicket_is_seen_only_from_near() {
    let seen = seen_from(
        "floresta-fechada",
        (1350, 1080),
        &[(1120, 1130), (500, 1750), (2100, 1450), (1800, 450)],
    );
    assert_eq!(seen, [(1120, 1130)]);
}

/// Na vala se desce por qualquer lado, e só se sai pela rampa ou pelo degrau; cada um basta.
#[test]
fn the_ditch_is_left_by_the_ramp_or_the_step() {
    let text = map_of("floresta-fechada").to_json();
    let ramp = r#"{"tipo":"piso","pontos":[[880,560],[1060,560],[1060,740],[880,740]],"rampa":{"de":[880,650,-100],"ate":[1060,650,0]}},"#;
    let step =
        r#"{"tipo":"piso","pontos":[[320,560],[400,560],[400,740],[320,740]],"altura":-50},"#;
    let (bottom, out) = ((600, 650), (600, 850));
    for (gone, leaves) in [
        (&[][..], true),
        (&[ramp], true),
        (&[step], true),
        (&[ramp, step], false),
    ] {
        let map = without(&text, gone);
        assert_eq!(map.ground().floor_at(at(600, 650)), -100);
        assert!(on_foot(&map, out).contains(&bottom));
        assert_eq!(on_foot(&map, bottom).contains(&out), leaves, "{gone:?}");
    }
}

/// Os morros se sobem de qualquer lado, e de cima se vê por cima do que protege quem está embaixo.
#[test]
fn the_hills_are_climbed_from_every_side() {
    let map = map_of("planicie-com-colinas");
    let ground = map.ground();
    for (top, height, sides) in [
        (
            (1000, 900),
            120,
            [(300, 900), (1700, 900), (1000, 300), (1000, 1500)],
        ),
        (
            (3000, 2000),
            80,
            [(2300, 2000), (3700, 2000), (3000, 1500), (3000, 2700)],
        ),
    ] {
        assert_eq!(ground.floor_at(at(top.0, top.1)), height);
        for from in sides {
            let leg = [at(from.0, from.1), at(top.0, top.1)];
            assert!(ground.check_climb(HEIGHT, &leg).is_ok(), "{from:?}");
        }
    }
}

/// A passarela e as ilhas são secas, e a lama em volta custa o dobro; do pântano se sobe nelas por qualquer lado.
#[test]
fn the_planks_are_dry_and_the_mud_is_slow() {
    let map = map_of("pantano");
    for leg in [
        [(300, 1170), (1250, 1170)],
        [(1750, 1170), (2150, 1170)],
        [(2160, 1170), (2160, 760)],
        [(2160, 1250), (2160, 1480)],
        [(2380, 560), (2700, 560)],
    ] {
        let [(ax, ay), (bx, by)] = leg;
        let size = u64::from(i32::unsigned_abs(bx - ax) + i32::unsigned_abs(by - ay));
        assert_eq!(cost(&map, leg), Some(size), "{leg:?}");
        for (x, y) in leg {
            assert!([0, 30].contains(&map.ground().floor_at(at(x, y))));
        }
    }
    assert_eq!(cost(&map, [(400, 1400), (1000, 1400)]), Some(1200));
    let up = [at(900, 1300), at(900, 1170)];
    assert!(map.ground().check_climb(HEIGHT, &up).is_ok());
}

const FORD: &str = include_str!("../../centelha-web/art/grid/mapas/vau-do-rio.json");
const FORD_BRIDGE: &str =
    r#"{"tipo":"piso","pontos":[[1180,320],[2180,320],[2180,460],[1180,460]],"altura":0},"#;

/// O rio se atravessa pela ponte ou pela água; sem a ponte, o vau basta. De dentro da água se sai dos dois lados da ponte.
#[test]
fn the_river_is_crossed_by_the_bridge_or_the_ford() {
    let (west, east) = ((100, 1080), (3300, 1080));
    let (north, south) = ((1680, 150), (1680, 1400));
    let map = Map::from_json(FORD).unwrap();
    let ground = map.ground();
    assert_eq!(
        [north, south, (1680, 390), west, east].map(|(x, y)| ground.floor_at(at(x, y))),
        [-100, -100, 0, 0, 0]
    );
    assert_eq!(cost(&map, [(1100, 390), (2260, 390)]), Some(1160));
    // as rampas do vau sobem para fora, uma em cada margem
    for xs in [[1340, 1200, 1030], [2000, 2150, 2310]] {
        let [low, mid, high] = xs.map(|x| ground.floor_at(at(x, 1080)));
        assert!(
            low < -80 && (-60..-40).contains(&mid) && high > -10,
            "{xs:?}"
        );
    }
    for from in [north, south] {
        let out = on_foot(&map, from);
        assert!(out.contains(&west) && out.contains(&east), "{from:?}");
    }
    assert!(on_foot(&without(FORD, &[FORD_BRIDGE]), west).contains(&east));
}

/// A margem de 1 m não esconde quem está de pé: de dentro da água se veem as duas.
#[test]
fn both_banks_are_seen_from_the_water() {
    let others = [(1700, 1400), (300, 2100), (3300, 2050)];
    assert_eq!(seen_from("vau-do-rio", (1560, 1750), &others), others);
}

/// O pano da barraca esconde quem está atrás dele; o balcão, não. E a casa fechada não mostra quem está dentro.
#[test]
fn the_stalls_and_the_houses_hide() {
    let seen = seen_from(
        "praca-do-mercado",
        (760, 1000),
        &[(760, 650), (900, 1250), (500, 200), (1600, 1000)],
    );
    assert_eq!(seen, [(900, 1250), (1600, 1000)]);
    // a banca do sul tem o pano do outro lado
    let south = seen_from(
        "praca-do-mercado",
        (2140, 1560),
        &[(2140, 1950), (2400, 1560)],
    );
    assert_eq!(south, [(2400, 1560)]);
}

/// O tanque do chafariz é um degrau, e a água nele atrasa; em volta se anda sem custo.
#[test]
fn one_steps_into_the_fountain() {
    let map = map_of("praca-do-mercado");
    let ground = map.ground();
    assert_eq!(ground.floor_at(at(1480, 1250)), 50);
    assert!(
        ground
            .check_climb(HEIGHT, &[at(1350, 1250), at(1480, 1250)])
            .is_ok()
    );
    assert_eq!(cost(&map, [(1340, 1120), (1540, 1120)]), Some(300));
    assert_eq!(cost(&map, [(1350, 1050), (1850, 1050)]), Some(500));
}

const ALLEY: &str = include_str!("../../centelha-web/art/grid/mapas/beco-e-telhados.json");
const FOOTBRIDGE: &str =
    r#"{"tipo":"piso","pontos":[[1090,400],[1250,400],[1250,560],[1090,560]],"altura":300},"#;
const ROOF_STAIRS: &str = r#"{"tipo":"piso","pontos":[[290,680],[450,680],[450,1440],[290,1440]],"rampa":{"de":[370,1440,0],"ate":[370,680,300]}},"#;

/// Aos telhados se sobe só pela escada; ao segundo, só pelo passadiço, e dele se desce pelo puxado.
#[test]
fn the_roofs_are_reached_by_the_stairs_and_the_footbridge() {
    let (street, first, second) = ((100, 100), (800, 900), (1500, 900));
    let map = Map::from_json(ALLEY).unwrap();
    assert_eq!(
        [street, first, second, (1170, 480), (2050, 700)]
            .map(|(x, y)| map.ground().floor_at(at(x, y))),
        [0, 300, 300, 300, 150]
    );
    let up = on_foot(&map, street);
    assert!(up.contains(&first) && up.contains(&second));
    let gone = without(ALLEY, &[ROOF_STAIRS]);
    let up = on_foot(&gone, street);
    assert!(!up.contains(&first) && !up.contains(&second));
    let gone = without(ALLEY, &[FOOTBRIDGE]);
    let up = on_foot(&gone, street);
    assert!(up.contains(&first) && !up.contains(&second));
    assert!(on_foot(&gone, second).contains(&street), "pelo puxado");
}

/// O beco só tem a boca do sul. Da falha das platibandas se salta para dentro dele, e as platibandas barram o resto.
#[test]
fn the_alley_is_a_dead_end_and_one_jumps_into_it() {
    let map = Map::from_json(ALLEY).unwrap();
    let (walls, ground) = (barriers(&map, DoorState::Open), map.ground());
    let plug = ALLEY.replacen(
        r#""muros":["#,
        r#""muros":[{"de":[1090,1500],"ate":[1250,1500],"espessura":20,"tapa":true},"#,
        1,
    );
    let inside = (1170, 1000);
    assert!(on_foot(&map, inside).contains(&(100, 100)));
    assert!(!on_foot(&Map::from_json(&plug).unwrap(), inside).contains(&(100, 100)));
    for (from, into) in [((1040, 960), (1170, 960)), ((1300, 960), (1170, 960))] {
        let leg = [at(from.0, from.1), at(into.0, into.1)];
        assert!(check_path(PERSON, &leg, &walls, &[], &[]).is_ok());
        assert!(ground.check_climb(HEIGHT, &leg).is_err());
        assert!(ground.check_climb_jump(HEIGHT, &leg).unwrap().is_some());
    }
    let barred = [at(1040, 1300), at(1170, 1300)];
    assert!(check_path(PERSON, &barred, &walls, &[], &[]).is_err());
}

const GATE: &str = include_str!("../../centelha-web/art/grid/mapas/portao-da-muralha.json");
const WEST_WALL_STAIRS: &str = r#"{"tipo":"piso","pontos":[[180,1250],[880,1250],[880,1400],[180,1400]],"rampa":{"de":[180,1325,0],"ate":[880,1325,400]}},"#;
const EAST_WALL_STAIRS: &str = r#"{"tipo":"piso","pontos":[[2120,1400],[2270,1400],[2270,2060],[2120,2060]],"rampa":{"de":[2195,2060,0],"ate":[2195,1400,400]}},"#;

/// A muralha se cruza só pelas duas portas, e a cada lado dela em cima se sobe só pela escada daquele lado, por dentro.
#[test]
fn the_city_wall_is_crossed_by_its_doors_and_climbed_from_inside() {
    let (inside, outside, west, east) = ((1500, 1700), (1500, 600), (500, 1100), (2400, 1100));
    let map = Map::from_json(GATE).unwrap();
    assert_eq!(map.ground().floor_at(at(west.0, west.1)), 400);
    let shut = barriers(&map, DoorState::Closed);
    for (from, top) in [(inside, true), (outside, false)] {
        let out = reach_in("portao-da-muralha", &map, &shut, PERSON, from);
        assert_eq!(out.contains(&west), top);
        assert_eq!(out.contains(&east), top);
    }
    // cada porta sozinha já leva para fora: o portão no meio e a portinhola na ponta leste
    let doors = doors_of(&map);
    let ends: Vec<i32> = doors.iter().map(|&w| map.walls()[w].a().x()).collect();
    assert!(
        ends.len() == 2 && ends[0] < 1620 && ends[1] > 2880,
        "{ends:?}"
    );
    for door in doors {
        let walls = only_open(&map, door);
        let out = reach_in("portao-da-muralha", &map, &walls, PERSON, inside);
        assert!(out.contains(&outside), "{door}");
    }
    for (stairs, [w, e]) in [
        (WEST_WALL_STAIRS, [false, true]),
        (EAST_WALL_STAIRS, [true, false]),
    ] {
        let out = on_foot(&without(GATE, &[stairs]), inside);
        assert_eq!([out.contains(&west), out.contains(&east)], [w, e]);
    }
}

/// Do alto da muralha se vê o campo entre as ameias; o portão fechado esconde o pátio de quem está fora.
#[test]
fn the_wall_sees_the_field_and_the_gate_hides_the_yard() {
    let id = "portao-da-muralha";
    assert_eq!(
        seen_from(id, (1500, 600), &[(1500, 1700), (1400, 300)]),
        [(1400, 300)]
    );
    assert!(seen_from(id, (190, 1010), &[(500, 300)]).contains(&(500, 300)));
}

const DOCKS: &str = include_str!("../../centelha-web/art/grid/mapas/cais-do-porto.json");
const WATER_STAIRS: &str = r#"{"tipo":"piso","pontos":[[1330,1100],[1830,1100],[1830,1260],[1330,1260]],"rampa":{"de":[1330,1180,0],"ate":[1830,1180,-150]}},"#;

/// Da água só se sai pela escada, e ao barco só se entra pelo píer.
#[test]
fn the_water_is_left_by_the_stairs_and_the_boats_are_boarded_from_the_piers() {
    let (quay, boats) = ((100, 1000), [(1080, 1600), (2080, 1500)]);
    let map = Map::from_json(DOCKS).unwrap();
    for water in [(1500, 1700), (300, 1700), (2900, 1700)] {
        assert_eq!(map.ground().floor_at(at(water.0, water.1)), -150);
        assert!(on_foot(&map, quay).contains(&water));
        assert!(on_foot(&map, water).contains(&quay));
        let out = on_foot(&without(DOCKS, &[WATER_STAIRS]), water);
        assert!(out.len() > 1000 && !out.contains(&quay), "{water:?}");
        assert!(boats.iter().all(|b| !out.contains(b)), "{water:?}");
    }
    let out = on_foot(&map, quay);
    assert!(boats.iter().all(|b| out.contains(b)));
    assert_eq!(cost(&map, [(1400, 1600), (1800, 1600)]), Some(800));
}

/// A pilha de dois caixotes esconde quem está atrás; o mausoléu fechado, quem está dentro; e a lápide, ninguém de pé.
#[test]
fn the_stacks_and_the_mausoleum_hide() {
    assert_eq!(
        seen_from("cais-do-porto", (1180, 950), &[(1180, 400), (1500, 700)]),
        [(1500, 700)]
    );
    assert_eq!(seen_from("cemiterio", (1400, 1100), &[(1400, 760)]), []);
    let behind = [(760, 820)];
    assert_eq!(seen_from("cemiterio", (760, 1150), &behind), behind);
}

/// A passagem da cripta só se acha pelas portas secretas; sem elas, tudo o mais se alcança por dois caminhos.
#[test]
fn the_crypt_has_a_way_behind_the_walls() {
    let map = map_of("cripta");
    let secret: Vec<usize> = map
        .openings()
        .iter()
        .filter(|o| o.secret())
        .map(centelha_grid::map::Opening::wall)
        .collect();
    let with = |shut: &[usize]| {
        let states: Vec<(usize, DoorState)> = doors_of(&map)
            .into_iter()
            .map(|w| {
                (
                    w,
                    if shut.contains(&w) {
                        DoorState::Closed
                    } else {
                        DoorState::Open
                    },
                )
            })
            .collect();
        reach(&map, &map.path_walls_with(&states), PERSON, (50, 900))
    };
    let (passage, ossuary, tombs) = ((1000, 1600), (2000, 1050), (1250, 900));
    let out = with(&secret);
    assert!(!out.contains(&passage) && out.contains(&ossuary) && out.contains(&tombs));
    // com o portão da sala dos sarcófagos e a porta do túmulo fechados, ainda se entra nela pelo corredor do norte
    let mut shut = secret;
    for start in [at(800, 800), at(1700, 550)] {
        let door = doors_of(&map)
            .into_iter()
            .find(|&w| map.walls()[w].a() == start);
        shut.push(door.unwrap());
    }
    assert!(with(&shut).contains(&tombs));
}

const TEMPLE: &str = include_str!("../../centelha-web/art/grid/mapas/templo-subterraneo.json");
const ALTAR_STAIRS: [&str; 3] = [
    r#"{"tipo":"piso","pontos":[[1900,1000],[2100,1000],[2100,1400],[1900,1400]],"rampa":{"de":[1900,1200,0],"ate":[2100,1200,100]}},"#,
    r#"{"tipo":"piso","pontos":[[2400,400],[2600,400],[2600,600],[2400,600]],"rampa":{"de":[2500,400,0],"ate":[2500,600,100]}},"#,
    r#"{"tipo":"piso","pontos":[[2400,1800],[2600,1800],[2600,2000],[2400,2000]],"rampa":{"de":[2500,2000,0],"ate":[2500,1800,100]}},"#,
];

/// Ao altar se sobe por qualquer das três escadas, e só por elas. No poço não se entra andando, e dele não se sai.
#[test]
fn the_altar_has_three_stairs_and_the_pit_has_none() {
    let (nave, altar, pit) = ((650, 1200), (2700, 1200), (1300, 1200));
    for keep in 0..3 {
        let gone: Vec<&str> = (0..3)
            .filter(|&k| k != keep)
            .map(|k| ALTAR_STAIRS[k])
            .collect();
        assert!(on_foot(&without(TEMPLE, &gone), nave).contains(&altar));
    }
    let out = on_foot(&without(TEMPLE, &ALTAR_STAIRS), nave);
    assert!(out.len() > 1000 && !out.contains(&altar));
    let map = Map::from_json(TEMPLE).unwrap();
    assert_eq!(map.ground().floor_at(at(pit.0, pit.1)), -400);
    assert!(!on_foot(&map, nave).contains(&pit));
    assert!(!on_foot(&map, pit).contains(&nave));
}

const SEWER: &str = include_str!("../../centelha-web/art/grid/mapas/esgoto.json");
const SEWER_BRIDGE: &str =
    r#"{"tipo":"piso","pontos":[[1400,800],[1600,800],[1600,1200],[1400,1200]],"altura":0},"#;

/// O texto do mapa sem as rampas que começam nos pontos dados.
fn without_ramps(text: &str, starts: &[Spot]) -> Map {
    let mut v: Value = serde_json::from_str(text).unwrap();
    let regions = v["regioes"].as_array_mut().unwrap();
    let before = regions.len();
    regions.retain(|r| {
        !starts
            .iter()
            .any(|s| [&r["rampa"]["de"][0], &r["rampa"]["de"][1]] == [&json!(s.0), &json!(s.1)])
    });
    assert_eq!(regions.len() + starts.len(), before);
    Map::from_json(&v.to_string()).unwrap()
}

/// De cada trecho de canal se sai por qualquer rampa dele e por mais nada. Com a ponte ou pela água, se passa de um lado ao outro.
#[test]
fn every_channel_of_the_sewer_has_its_ramps() {
    let (north, south) = ((100, 750), (100, 1300));
    for (water, ramps) in [
        ((1200, 1000), &[(400, 850), (850, 1150)][..]),
        ((1800, 1000), &[(1950, 1150), (2500, 850)]),
        ((1550, 300), &[(1350, 250)]),
    ] {
        let map = Map::from_json(SEWER).unwrap();
        assert_eq!(map.ground().floor_at(at(water.0, water.1)), -100);
        for keep in ramps {
            let gone: Vec<Spot> = ramps.iter().copied().filter(|r| r != keep).collect();
            assert!(on_foot(&without_ramps(SEWER, &gone), water).contains(&north));
        }
        let out = on_foot(&without_ramps(SEWER, ramps), water);
        assert!(out.len() > 1000 && !out.contains(&north), "{water:?}");
        assert_eq!(cost(&map, [water, (water.0 + 50, water.1)]), Some(100));
    }
    assert!(on_foot(&without(SEWER, &[SEWER_BRIDGE]), north).contains(&south));
    let dry = [(400, 850), (850, 1150), (1950, 1150), (2500, 850)];
    assert!(on_foot(&without_ramps(SEWER, &dry), north).contains(&south));
}

/// O túnel liga os dois depósitos sem passar pela água.
#[test]
fn the_tunnel_joins_the_two_stores() {
    let map = Map::from_json(SEWER).unwrap();
    let shut = barriers(&map, DoorState::Closed);
    let out = reach(&map, &shut, LARGE, (650, 1600));
    assert!(out.contains(&(2000, 1500)) && !out.contains(&(100, 1300)));
}

/// Pela grade se vê e não se passa; a parede esconde.
#[test]
fn the_bars_let_one_see_through() {
    assert_eq!(
        seen_from(
            "celas-da-prisao",
            (1000, 900),
            &[(850, 750), (1150, 1050), (1000, 200), (2050, 780)]
        ),
        [(850, 750), (1150, 1050)]
    );
    assert_eq!(
        seen_from("esgoto", (700, 700), &[(700, 450), (700, 1600)]),
        [(700, 450)]
    );
}

/// À gruta do sul só se chega pela passagem apertada, em que uma criatura Grande não cabe; da entrada não se vê quem está lá. Ao
/// patamar se sobe só pela rampa.
#[test]
fn the_grotto_is_behind_a_tight_passage_and_the_shelf_above_a_ramp() {
    let (mouth, grotto, shelf) = ((100, 1230), (1200, 2200), (2500, 500));
    let map = map_of("caverna");
    assert!(on_foot(&map, mouth).contains(&grotto));
    assert!(!on_foot_of(&map, LARGE, mouth, false).contains(&grotto));
    assert!(seen_from("caverna", (700, 1200), &[grotto]).is_empty());
    assert_eq!(map.ground().floor_at(at(shelf.0, shelf.1)), 200);
    let text = map.to_json();
    let flat = on_foot(&without_ramps(&text, &[(2320, 1140)]), mouth);
    assert!(flat.contains(&grotto) && !flat.contains(&shelf));
}

/// O mapa `text` com mais estes muros, de ponta a ponta.
fn walled(text: &str, plugs: &[(Spot, Spot)]) -> Map {
    let mut v: Value = serde_json::from_str(text).unwrap();
    let walls = v["muros"].as_array_mut().unwrap();
    for (a, b) in plugs {
        walls.push(json!({"de": [a.0, a.1], "ate": [b.0, b.1], "espessura": 20, "tapa": true}));
    }
    Map::from_json(&v.to_string()).unwrap()
}

/// Cada uma das passagens `ways` basta para ir de `from` a `to`; sem nenhuma, não se vai.
fn each_way_is_enough(text: &str, ways: &[(Spot, Spot)], [from, to]: [Spot; 2]) {
    for open in ways {
        let shut: Vec<(Spot, Spot)> = ways.iter().copied().filter(|w| w != open).collect();
        let out = on_foot(&walled(text, &shut), from);
        assert!(out.contains(&to), "só com a passagem {open:?}");
    }
    let out = on_foot(&walled(text, ways), from);
    assert!(out.len() > 100 && !out.contains(&to));
}

/// No acampamento do norte se entra pelas quatro falhas da paliçada, e cada uma basta.
#[test]
fn the_palisade_has_four_gaps() {
    let gaps = [
        ((850, 860), (1010, 860)),
        ((1860, 860), (2020, 860)),
        ((430, 330), (430, 490)),
        ((2530, 400), (2530, 560)),
    ];
    let text = map_of("acampamento-na-estrada").to_json();
    each_way_is_enough(&text, &gaps, [(100, 100), (1440, 740)]);
}

/// A estrada é limpa de ponta a ponta das valas, e a vala custa o dobro. A barraca esconde quem está dentro, menos pela boca.
#[test]
fn the_tents_hide_and_the_road_is_clear() {
    let id = "acampamento-na-estrada";
    let map = map_of(id);
    assert_eq!(cost(&map, [(560, 1180), (960, 1180)]), Some(400));
    let over = cost(&map, [(600, 900), (600, 1060)]).unwrap();
    assert!((235..=260).contains(&over), "{over}");
    let (inside, corner) = ((700, 250), (600, 250));
    assert_eq!(seen_from(id, (700, 600), &[inside]), [inside]);
    for eye in [(900, 250), (500, 250)] {
        assert_eq!(seen_from(id, eye, &[inside, corner]), [], "{eye:?}");
    }
    // por cima da paliçada se vê
    assert_eq!(seen_from(id, (1600, 820), &[(1600, 1060)]), [(1600, 1060)]);
}

/// Ao mezanino se sobe pela escada ou pelos fardos, e por nenhum outro lugar; pela falha do peitoril se salta.
#[test]
fn the_hayloft_has_the_stairs_and_the_bales() {
    let text = map_of("fazenda-com-celeiro").to_json();
    let (floor, loft) = ((2100, 700), (2700, 900));
    let stairs = [(2180, 390)];
    // o primeiro degrau de fardos fica alto demais
    let first = r#"[2180,1140]],"altura":50}"#;
    assert_eq!(text.matches(first).count(), 1);
    let no_bales = text.replace(first, r#"[2180,1140]],"altura":120}"#);
    for (text, gone, climbs) in [
        (&text, &[][..], true),
        (&text, &stairs, true),
        (&no_bales, &[], true),
        (&no_bales, &stairs, false),
    ] {
        let map = without_ramps(text, gone);
        assert_eq!(map.ground().floor_at(at(loft.0, loft.1)), 250);
        assert_eq!(on_foot(&map, floor).contains(&loft), climbs);
    }
    let map = Map::from_json(&text).unwrap();
    let (walls, ground) = (barriers(&map, DoorState::Open), map.ground());
    let leg = [at(2620, 720), at(2530, 720)];
    assert!(check_path(PERSON, &leg, &walls, &[], &[]).is_ok());
    assert!(ground.check_climb(HEIGHT, &leg).is_err());
    assert!(ground.check_climb_jump(HEIGHT, &leg).unwrap().is_some());
    let barred = [at(2620, 560), at(2530, 560)];
    assert!(check_path(PERSON, &barred, &walls, &[], &[]).is_err());
}

/// A cerca barra e deixa ver; o celeiro esconde. A horta tem chão limpo entre os canteiros.
#[test]
fn the_fence_lets_one_see_and_the_barn_does_not() {
    let id = "fazenda-com-celeiro";
    let (yard, barn) = ((2700, 1600), (2100, 700));
    assert_eq!(seen_from(id, (2700, 1350), &[yard, barn]), [yard]);
    let map = map_of(id);
    assert_eq!(cost(&map, [(2700, 1350), (2700, 1600)]), None);
    assert_eq!(cost(&map, [(520, 1390), (1140, 1390)]), Some(620));
    assert_eq!(cost(&map, [(520, 1295), (1140, 1295)]), Some(1240));
}

/// Ao terraço se sobe pela escadaria ou pela escada da galeria; à torre, só pela escada dela, por dentro da muralha.
#[test]
fn the_terrace_has_two_stairs_and_the_tower_one() {
    let text = map_of("patio-do-castelo").to_json();
    let (yard, terrace, gallery, tower) = ((1600, 1600), (1600, 500), (3075, 1000), (300, 1900));
    let (grand, side, up) = ((1600, 1100), (3075, 1800), (90, 800));
    for (gone, high, keep) in [
        (&[][..], true, true),
        (&[grand], true, true),
        (&[side], true, true),
        (&[grand, side], false, true),
        (&[up], true, false),
    ] {
        let map = without_ramps(&text, gone);
        let heights = [terrace, gallery, tower].map(|(x, y)| map.ground().floor_at(at(x, y)));
        assert_eq!(heights, [200, 200, 400]);
        let out = on_foot(&map, yard);
        let reached = [terrace, gallery, tower].map(|p| out.contains(&p));
        assert_eq!(reached, [high, high, keep], "{gone:?}");
    }
}

/// A muralha se cruza pelo portão ou pelo postigo, e esconde o pátio; da torre se vê o campo entre as ameias.
#[test]
fn the_castle_wall_hides_the_yard() {
    let id = "patio-do-castelo";
    let (yard, field) = ((1600, 1600), (1600, 2400));
    assert_eq!(seen_from(id, field, &[yard, (1900, 2300)]), [(1900, 2300)]);
    assert_eq!(seen_from(id, (210, 2160), &[(210, 2500)]), [(210, 2500)]);
    let map = map_of(id);
    assert_eq!(doors_of(&map).len(), 3);
    for door in doors_of(&map) {
        let out = reach_in(id, &map, &only_open(&map, door), PERSON, yard);
        let hall = map.walls()[door].a().y() == 300;
        assert_eq!(out.contains(&field), !hall, "{door}");
    }
}

/// A cada paredão se sobe só pela rampa dele. Da passagem não se vê a rampa nem quem está atrás das pedras da beira, e de cima se vê
/// a passagem.
#[test]
fn each_cliff_of_the_gorge_has_its_own_hidden_ramp() {
    let id = "desfiladeiro";
    let text = map_of(id).to_json();
    let (road, north, south) = ((100, 950), (2000, 200), (2000, 1600));
    for (gone, want) in [
        (&[][..], [true, true]),
        (&[(760, 340)], [false, true]),
        (&[(3240, 1460)], [true, false]),
    ] {
        let map = without_ramps(&text, gone);
        assert_eq!(map.ground().floor_at(at(north.0, north.1)), 400);
        assert_eq!(map.ground().floor_at(at(south.0, south.1)), 400);
        let out = on_foot(&map, road);
        assert_eq!([out.contains(&north), out.contains(&south)], want);
    }
    for (eye, hidden) in [
        ((1000, 900), (1000, 340)),
        ((2960, 980), (3000, 1460)),
        ((1950, 700), (1950, 270)),
        ((1850, 1150), (1850, 1550)),
    ] {
        assert_eq!(seen_from(id, eye, &[hidden]), [], "{eye:?}");
    }
    assert_eq!(seen_from(id, (1800, 440), &[(1700, 800)]), [(1700, 800)]);
}

/// A ilha de rocha parte a passagem em duas, e cada lado basta para atravessar.
#[test]
fn the_gorge_is_crossed_on_either_side_of_the_isle() {
    let text = map_of("desfiladeiro").to_json();
    let sides = [((2030, 470), (2030, 900)), ((2030, 900), (2030, 1340))];
    each_way_is_enough(&text, &sides, [(100, 950), (3900, 850)]);
}

/// A gruta tem duas bocas, e cada uma basta. Pela estreita uma criatura Grande não passa, e da praia não se vê o fundo.
#[test]
fn the_sea_cave_has_two_mouths() {
    let id = "praia-com-rochedos";
    let text = map_of(id).to_json();
    let (beach, cave) = ((100, 1250), (2850, 300));
    let [wide, tight] = [((2210, 600), (2430, 600)), ((2980, 600), (3070, 600))];
    each_way_is_enough(&text, &[wide, tight], [beach, cave]);
    let only_tight = walled(&text, &[wide]);
    assert!(!on_foot_of(&only_tight, LARGE, beach, false).contains(&cave));
    assert_eq!(seen_from(id, (1700, 700), &[cave]), []);
}

/// À laje baixa se sobe por qualquer lado, e ao rochedo de 2 m só pela rampa. O mar custa o dobro, e a laje no meio dele, não.
#[test]
fn the_rocks_are_climbed_and_the_sea_is_slow() {
    let map = map_of("praia-com-rochedos");
    let (beach, slab, rock) = ((100, 1250), (900, 1120), (2080, 1200));
    let ground = map.ground();
    let spots = [slab, rock, (900, 1900), (900, 2300), (1550, 2040)];
    assert_eq!(
        spots.map(|(x, y)| ground.floor_at(at(x, y))),
        [100, 200, -40, -80, 0]
    );
    for from in [(500, 1120), (1300, 1120), (900, 850), (900, 1400)] {
        let leg = [at(from.0, from.1), at(slab.0, slab.1)];
        assert!(ground.check_climb(HEIGHT, &leg).is_ok(), "{from:?}");
    }
    let flat = on_foot(&without_ramps(&map.to_json(), &[(2080, 760)]), beach);
    assert!(flat.contains(&slab) && !flat.contains(&rock));
    assert!(flat.contains(&(1550, 2040)) && flat.contains(&(900, 2300)));
    assert_eq!(cost(&map, [(800, 1950), (1100, 1950)]), Some(600));
    assert_eq!(cost(&map, [(1450, 2040), (1650, 2040)]), Some(200));
}

/// Cada prancha basta para passar de um barco ao outro. A cada castelo se sobe por qualquer das duas escadas dele.
#[test]
fn the_ships_are_joined_by_two_planks_and_each_castle_has_two_stairs() {
    let text = map_of("conves-de-um-navio").to_json();
    let (deck, other, aft, fore) = ((1600, 700), (1500, 1600), (500, 870), (3000, 870));
    let planks = [((1250, 1210), (1400, 1210)), ((2050, 1210), (2200, 1210))];
    each_way_is_enough(&text, &planks, [deck, other]);
    for (castle, stairs, height) in [
        (aft, [(1250, 635), (1250, 1105)], 320),
        (fore, [(2250, 635), (2250, 1105)], 270),
    ] {
        for (gone, climbs) in [(&stairs[..1], true), (&stairs[1..], true), (&stairs, false)] {
            let map = without_ramps(&text, gone);
            assert_eq!(map.ground().floor_at(at(castle.0, castle.1)), height);
            let out = on_foot(&map, deck);
            assert_eq!(out.contains(&castle), climbs, "{gone:?}");
        }
    }
}

/// Da água só se sai pelo bote e pela escada de costado, e nadar custa o dobro. A amurada barra, e por cima dela se vê.
#[test]
fn the_sea_is_left_by_the_skiff() {
    let id = "conves-de-um-navio";
    let map = map_of(id);
    let (sea, deck) = ((100, 100), (1600, 700));
    assert_eq!(map.ground().floor_at(at(sea.0, sea.1)), -80);
    assert!(on_foot(&map, sea).contains(&deck) && on_foot(&map, deck).contains(&sea));
    let skiff = r#"[1480,400]],"altura":-30}"#;
    let text = map.to_json();
    assert_eq!(text.matches(skiff).count(), 1);
    let adrift = text.replace(skiff, r#"[1480,400]],"altura":-80}"#);
    let out = on_foot(&Map::from_json(&adrift).unwrap(), sea);
    assert!(out.len() > 1000 && !out.contains(&deck));
    assert_eq!(cost(&map, [(200, 200), (500, 200)]), Some(600));
    assert_eq!(cost(&map, [(1650, 1150), (1650, 1300)]), None);
    assert_eq!(seen_from(id, (1650, 1150), &[(1650, 1500)]), [(1650, 1500)]);
}

/// A cada metade da arquibancada se sobe por qualquer das duas escadas dela, e da areia não se sobe. Pela falha do parapeito se
/// salta para a areia.
#[test]
fn each_half_of_the_stands_has_two_stairs() {
    let id = "arena";
    let text = map_of(id).to_json();
    let (mouth, north, south, sand) = ((100, 1400), (1700, 500), (1700, 2300), (1700, 1600));
    let (up, down) = ([(200, 1250), (3200, 1250)], [(200, 1550), (3200, 1550)]);
    for (gone, want) in [
        (&up[..1], [true, true]),
        (&up[1..], [true, true]),
        (&up, [false, true]),
        (&down[..1], [true, true]),
        (&down[1..], [true, true]),
        (&down, [true, false]),
    ] {
        let out = on_foot(&without_ramps(&text, gone), mouth);
        assert_eq!([north, south].map(|p| out.contains(&p)), want, "{gone:?}");
        assert!(out.contains(&sand));
    }
    let map = map_of(id);
    let (walls, ground) = (barriers(&map, DoorState::Open), map.ground());
    for [x, from, to] in [[1700, 560, 650], [1700, 2240, 2150]] {
        let leg = [at(x, from), at(x, to)];
        assert!(check_path(PERSON, &leg, &walls, &[], &[]).is_ok());
        assert!(ground.check_climb(HEIGHT, &leg).is_err());
        assert!(ground.check_climb_jump(HEIGHT, &leg).unwrap().is_some());
    }
    assert!(check_path(PERSON, &[at(1400, 540), at(1400, 660)], &walls, &[], &[]).is_err());
}

/// Da arquibancada se vê a areia, e o portão fechado esconde quem espera no túnel.
#[test]
fn the_stands_see_the_sand_and_the_gate_hides_the_tunnel() {
    let id = "arena";
    let (sand, tunnel) = ((1700, 1600), (400, 1400));
    assert_eq!(seen_from(id, (1700, 540), &[sand]), [sand]);
    assert_eq!(seen_from(id, sand, &[(1700, 1700), tunnel]), [(1700, 1700)]);
}

/// De uma boca da mina à outra se vai por três galerias, e cada uma basta.
#[test]
fn the_mine_has_three_ways_through() {
    let galleries = [
        ((820, 700), (1000, 700)),
        ((1450, 1300), (1450, 1480)),
        ((640, 1700), (820, 1700)),
    ];
    let text = map_of("mina-abandonada").to_json();
    each_way_is_enough(&text, &galleries, [(100, 1150), (3100, 1790)]);
}

/// No poço se entra saltando pela falha da beira, e do fundo só se sai pela rampa da galeria baixa. Os trilhos custam o dobro.
#[test]
fn the_shaft_is_left_by_the_low_gallery() {
    let map = map_of("mina-abandonada");
    let (bottom, hall) = ((2150, 790), (600, 1150));
    assert_eq!(map.ground().floor_at(at(bottom.0, bottom.1)), -400);
    assert!(on_foot(&map, bottom).contains(&hall));
    let out = on_foot(&without_ramps(&map.to_json(), &[(2100, 1410)]), bottom);
    assert!(out.len() > 1000 && !out.contains(&hall));
    let (walls, ground) = (barriers(&map, DoorState::Open), map.ground());
    let leg = [at(1950, 790), at(2050, 790)];
    assert!(check_path(PERSON, &leg, &walls, &[], &[]).is_ok());
    assert!(ground.check_climb(HEIGHT, &leg).is_err());
    assert!(ground.check_climb_jump(HEIGHT, &leg).unwrap().is_some());
    assert!(check_path(PERSON, &[at(2150, 590), at(2150, 690)], &walls, &[], &[]).is_err());
    assert_eq!(cost(&map, [(100, 1150), (400, 1150)]), Some(600));
    assert!(
        seen_from(
            "mina-abandonada",
            hall,
            &[bottom, (1300, 390), (1900, 1680)]
        )
        .is_empty()
    );
}

/// Ao templo se entra por sete falhas das paredes, e cada uma basta. O altar se sobe a pé, e a parede alta esconde.
#[test]
fn the_shrine_is_open_on_seven_gaps() {
    let id = "ruinas-na-mata";
    let gaps = [
        ((950, 880), (950, 1120)),
        ((950, 1180), (950, 1420)),
        ((1500, 750), (1740, 750)),
        ((2250, 1130), (2250, 1390)),
        ((2250, 1560), (2250, 1800)),
        ((2060, 1850), (1740, 1850)),
        ((1560, 1850), (1280, 1850)),
    ];
    let map = map_of(id);
    each_way_is_enough(&map.to_json(), &gaps, [(100, 100), (1500, 1300)]);
    let steps = [(1950, 1300), (2060, 1300)].map(|(x, y)| map.ground().floor_at(at(x, y)));
    assert_eq!(steps, [50, 100]);
    let leg = [at(1700, 1300), at(2060, 1300)];
    assert!(map.ground().check_climb(HEIGHT, &leg).is_ok());
    assert_eq!(
        seen_from(id, (1100, 1750), &[(1100, 1960), (1400, 1750)]),
        [(1400, 1750)]
    );
}

/// Da trilha de baixo ou da de cima se atravessa o passo, e cada uma basta.
#[test]
fn the_mountain_pass_has_two_trails() {
    let text = map_of("passo-da-montanha").to_json();
    let trails = [((1350, 810), (1350, 1060)), ((1350, 290), (1350, 830))];
    each_way_is_enough(&text, &trails, [(100, 900), (3500, 950)]);
}

/// Quem cai volta pela rampa do leste, e só por ela. À laje de cima se sobe por qualquer das duas rampas, e da trilha não se vê
/// quem está longe da beira dela.
#[test]
fn the_fall_is_left_by_the_east_ramp() {
    let id = "passo-da-montanha";
    let text = map_of(id).to_json();
    let (bottom, trail, shelf) = ((1200, 1400), (100, 900), (1600, 500));
    let (west, east, back) = ((280, 595), (3320, 595), (3100, 1660));
    for (gone, leaves, climbs) in [
        (&[][..], true, true),
        (&[back], false, true),
        (&[west], true, true),
        (&[east], true, true),
        (&[west, east], true, false),
    ] {
        let map = without_ramps(&text, gone);
        let heights = [bottom, trail, shelf].map(|(x, y)| map.ground().floor_at(at(x, y)));
        assert_eq!(heights, [-400, 0, 250]);
        assert_eq!(on_foot(&map, bottom).contains(&trail), leaves, "{gone:?}");
        assert_eq!(on_foot(&map, trail).contains(&shelf), climbs, "{gone:?}");
    }
    let map = map_of(id);
    let (walls, ground) = (barriers(&map, DoorState::Open), map.ground());
    let fall = [at(1000, 1050), at(1000, 1250)];
    assert!(check_path(PERSON, &fall, &walls, &[], &[]).is_ok());
    assert!(ground.check_climb(HEIGHT, &fall).is_err());
    // a corda da passarela barra e deixa ver
    let roped = [at(2200, 1070), at(2200, 1250)];
    assert!(check_path(PERSON, &roped, &walls, &[], &[]).is_err());
    assert_eq!(
        seen_from(id, (1500, 1000), &[shelf, (1100, 1000)]),
        [(1100, 1000)]
    );
}

/// Ao andar da torre se sobe pela escada ou pelo entulho, e por nenhum outro lugar; da falha da beira se salta.
#[test]
fn the_broken_floor_has_the_stairs_and_the_rubble() {
    let text = map_of("torre-em-ruinas").to_json();
    let (wood, upper) = ((100, 100), (1500, 900));
    let (stairs, rubble) = ((880, 505), (2320, 910));
    for (gone, climbs) in [
        (&[stairs][..], true),
        (&[rubble], true),
        (&[stairs, rubble], false),
    ] {
        let map = without_ramps(&text, gone);
        assert_eq!(map.ground().floor_at(at(upper.0, upper.1)), 300);
        assert_eq!(on_foot(&map, wood).contains(&upper), climbs, "{gone:?}");
    }
    let map = Map::from_json(&text).unwrap();
    let (walls, ground) = (barriers(&map, DoorState::Open), map.ground());
    let leg = [at(1350, 930), at(1260, 930)];
    assert!(check_path(PERSON, &leg, &walls, &[], &[]).is_ok());
    assert!(ground.check_climb(HEIGHT, &leg).is_err());
    assert!(ground.check_climb_jump(HEIGHT, &leg).unwrap().is_some());
}

/// Na torre se entra pelo portão, pela porta ou pelo rombo: cada um basta, e sem eles só se entra por cima.
#[test]
fn the_tower_has_two_doors_and_a_breach() {
    let id = "torre-em-ruinas";
    let map = map_of(id);
    let (wood, inside) = ((100, 100), (900, 1150));
    let breach = ((690, 560), (860, 390));
    // sem a escada de dentro, pelo andar não se desce
    let text = without_ramps(&map.to_json(), &[(880, 505)]).to_json();
    let enters = |map: &Map, doors: &[Wall]| {
        let ground = map.ground();
        let out = walk(map, doors, PERSON, wood, |leg| {
            ground.check_climb(HEIGHT, leg).is_ok()
        });
        out.contains(&inside)
    };
    let open = Map::from_json(&text).unwrap();
    assert!(enters(&open, &barriers(&open, DoorState::Closed)));
    let whole = walled(&text, &[breach]);
    assert!(!enters(&whole, &barriers(&whole, DoorState::Closed)));
    let doors = doors_of(&whole);
    assert_eq!(doors.len(), 2);
    for door in doors {
        assert!(enters(&whole, &only_open(&whole, door)), "{door}");
    }
}

/// A cada galeria do salão do trono se sobe por qualquer das duas escadas dela. O estrado e a passagem de trás se sobem a pé, e
/// pela falha do parapeito se salta.
#[test]
fn each_gallery_of_the_throne_room_has_two_stairs() {
    let id = "salao-do-trono";
    let text = map_of(id).to_json();
    let (hall, galleries) = ((1300, 950), [(1400, 400), (1400, 1800)]);
    let (north, south) = ([(400, 355), (2400, 355)], [(400, 1845), (2400, 1845)]);
    for (gone, want) in [
        (&north[..1], [true, true]),
        (&north[1..], [true, true]),
        (&north, [false, true]),
        (&south[..1], [true, true]),
        (&south[1..], [true, true]),
        (&south, [true, false]),
    ] {
        let out = on_foot(&without_ramps(&text, gone), hall);
        assert_eq!(galleries.map(|p| out.contains(&p)), want, "{gone:?}");
    }
    let map = map_of(id);
    let (walls, ground) = (barriers(&map, DoorState::Open), map.ground());
    let heights = [(2150, 1100), (2300, 990), (2560, 990), (2640, 990)];
    assert_eq!(
        heights.map(|(x, y)| ground.floor_at(at(x, y))),
        [50, 100, 50, 0]
    );
    let behind = [at(2000, 990), at(2640, 990)];
    assert!(check_path(PERSON, &behind, &walls, &[], &[]).is_ok());
    let back = [at(2640, 990), at(2000, 990)];
    for leg in [behind, back] {
        assert!(ground.check_climb(HEIGHT, &leg).is_ok());
    }
    for (y, to) in [(400, 620), (1800, 1580)] {
        let leg = [at(1400, y), at(1400, to)];
        assert!(check_path(PERSON, &leg, &walls, &[], &[]).is_ok());
        assert!(ground.check_climb(HEIGHT, &leg).is_err());
        assert!(ground.check_climb_jump(HEIGHT, &leg).unwrap().is_some());
        let barred = [at(1000, y), at(1000, to)];
        assert!(check_path(PERSON, &barred, &walls, &[], &[]).is_err());
    }
}

/// À sala do conselho se vai pelas duas portas ao lado do estrado, pela de fora e, revelada, pela de trás do trono. A mesa do
/// banquete deixa ver, e a parede não.
#[test]
fn the_council_room_has_four_doors() {
    let id = "salao-do-trono";
    let map = map_of(id);
    let (hall, council) = ((1300, 950), (2800, 1500));
    let inner: Vec<usize> = doors_of(&map)
        .into_iter()
        .filter(|&w| map.walls()[w].a().x() == 2500)
        .collect();
    assert_eq!(inner.len(), 3);
    for door in inner {
        assert!(reach(&map, &only_open(&map, door), PERSON, hall).contains(&council));
    }
    let seen = seen_from(id, (700, 1100), &[(1980, 1100), council, (100, 1100)]);
    assert_eq!(seen, [(1980, 1100)]);
}

/// Ao mezanino da biblioteca se sobe por qualquer das duas escadas, e por nenhum outro lugar; pela falha se salta. A estante
/// esconde quem está atrás, e a mesa não.
#[test]
fn the_library_has_two_stairs_and_tall_shelves() {
    let id = "biblioteca";
    let text = map_of(id).to_json();
    let (hall, upper) = ((1000, 1200), (1400, 350));
    let stairs = [(305, 900), (1995, 900)];
    for (gone, climbs) in [(&stairs[..1], true), (&stairs[1..], true), (&stairs, false)] {
        let map = without_ramps(&text, gone);
        assert_eq!(map.ground().floor_at(at(upper.0, upper.1)), 250);
        assert_eq!(on_foot(&map, hall).contains(&upper), climbs, "{gone:?}");
    }
    let map = map_of(id);
    let (walls, ground) = (barriers(&map, DoorState::Open), map.ground());
    let leg = [at(1150, 400), at(1150, 550)];
    assert!(check_path(PERSON, &leg, &walls, &[], &[]).is_ok());
    assert!(ground.check_climb_jump(HEIGHT, &leg).unwrap().is_some());
    assert!(check_path(PERSON, &[at(800, 400), at(800, 550)], &walls, &[], &[]).is_err());
    assert_eq!(
        seen_from(id, (720, 680), &[(960, 680), (720, 1150)]),
        [(720, 1150)]
    );
    assert_eq!(seen_from(id, (1200, 1150), &[(1200, 900)]), [(1200, 900)]);
    // a sala dos mapas e o arquivo: cada um tem a sua porta para o salão, e outra liga os dois
    let (maps, files) = ((2300, 560), (2250, 1420));
    let ways = |from: (i32, i32), to: (i32, i32)| {
        let opens = |&door: &usize| reach(&map, &only_open(&map, door), PERSON, from).contains(&to);
        doors_of(&map).iter().filter(|d| opens(d)).count()
    };
    assert_eq!(
        [ways(hall, maps), ways(hall, files), ways(maps, files)],
        [1, 1, 1]
    );
}

/// Cada casa da aldeia tem duas portas ou mais, e cada uma basta. Do poço não se vê dentro das casas; do salão, pela janela, sim.
/// A cerca deixa ver e barra.
#[test]
fn every_house_of_the_village_has_two_doors() {
    let id = "aldeia";
    let map = map_of(id);
    let square = (2000, 1700);
    let homes = [
        (800, 600),
        (2100, 600),
        (3000, 800),
        (3550, 700),
        (900, 2400),
        (3300, 2250),
    ];
    let mut ways = [0; 6];
    for door in doors_of(&map) {
        let out = reach(&map, &only_open(&map, door), PERSON, square);
        for (n, home) in ways.iter_mut().zip(homes) {
            *n += usize::from(out.contains(&home));
        }
    }
    // a casa de dois cômodos tem uma porta para fora em cada um, e outra entre eles
    assert_eq!(ways, [2, 2, 1, 1, 2, 3]);
    assert_eq!(seen_from(id, (2000, 1550), &homes[..5]), []);
    let garden = (1800, 2085);
    assert_eq!(seen_from(id, (1800, 1750), &[garden]), [garden]);
    assert_eq!(cost(&map, [(2000, 1750), (2000, 2085)]), None);
    assert_eq!(cost(&map, [(1600, 2085), (2000, 2085)]), Some(400));
    assert_eq!(cost(&map, [(1600, 2000), (2000, 2000)]), Some(800));
    let hill = [at(3000, 1400), at(3350, 1400)];
    assert_eq!(map.ground().floor_at(hill[1]), 100);
    assert!(map.ground().check_climb(HEIGHT, &hill).is_ok());
}

/// As dunas se sobem de qualquer lado, em três degraus. A água custa o dobro, e dela se sai por qualquer lado.
#[test]
fn the_dunes_and_the_pool_are_walked_from_every_side() {
    let id = "oasis-no-deserto";
    let map = map_of(id);
    let ground = map.ground();
    for (top, height, sides) in [
        (
            (780, 600),
            150,
            [(100, 600), (1400, 600), (780, 60), (780, 1100)],
        ),
        (
            (2830, 2080),
            150,
            [(2150, 2080), (3560, 2080), (2830, 1500), (2830, 2560)],
        ),
        (
            (1800, 1400),
            -80,
            [(1150, 1400), (2480, 1400), (1800, 800), (1800, 1800)],
        ),
    ] {
        assert_eq!(ground.floor_at(at(top.0, top.1)), height);
        for from in sides {
            let (out, back) = (
                [at(from.0, from.1), at(top.0, top.1)],
                [at(top.0, top.1), at(from.0, from.1)],
            );
            assert_eq!(ground.floor_at(out[0]), 0, "{from:?}");
            for leg in [out, back] {
                assert!(ground.check_climb(HEIGHT, &leg).is_ok(), "{from:?}");
            }
        }
    }
    assert_eq!(cost(&map, [(1500, 1400), (2100, 1400)]), Some(1200));
    assert_eq!(cost(&map, [(1400, 1960), (2000, 1960)]), Some(600));
}

/// A tenda esconde quem está dentro, menos pela boca. Do alto da duna se vê longe.
#[test]
fn the_dune_sees_far_and_the_tents_hide() {
    let id = "oasis-no-deserto";
    let inside = (2710, 330);
    assert_eq!(seen_from(id, (2710, 620), &[inside]), [inside]);
    assert_eq!(seen_from(id, (2200, 330), &[inside]), []);
    assert_eq!(seen_from(id, (800, 500), &[(1700, 560)]), [(1700, 560)]);
}

/// O gelo é liso e limpo, a neve funda custa o dobro, e do buraco se sai por qualquer lado. As quatro trilhas chegam ao lago sem
/// passar por ela.
#[test]
fn the_ice_is_clear_and_the_drifts_are_slow() {
    let map = map_of("lago-gelado");
    let ground = map.ground();
    let heights = [
        (100, 1250),
        (800, 1250),
        (1820, 1120),
        (2700, 1660),
        (1150, 1620),
        (2480, 980),
    ];
    assert_eq!(
        heights.map(|(x, y)| ground.floor_at(at(x, y))),
        [50, 0, 50, 50, -80, -80]
    );
    for (from, to, size) in [
        ((60, 1250), (700, 1250), 640),
        ((3540, 1330), (2950, 1330), 590),
        ((1720, 60), (1720, 600), 540),
        ((1900, 2540), (1900, 2050), 490),
    ] {
        assert_eq!(cost(&map, [from, to]), Some(size), "{from:?}");
        assert!(
            ground
                .check_climb(HEIGHT, &[at(from.0, from.1), at(to.0, to.1)])
                .is_ok()
        );
    }
    assert_eq!(cost(&map, [(350, 1800), (550, 1800)]), Some(400));
    for hole in [(1150, 1620), (2480, 980)] {
        for (dx, dy) in [(300, 0), (-300, 0), (0, 250), (0, -250)] {
            let leg = [at(hole.0, hole.1), at(hole.0 + dx, hole.1 + dy)];
            assert!(ground.check_climb(HEIGHT, &leg).is_ok());
            assert_eq!(ground.floor_at(leg[1]), 0);
        }
    }
}

/// No meio do gelo se é visto de longe; dentro da cabana, não. Atrás da amurada do barco preso, quem está de pé aparece.
#[test]
fn the_ice_is_open_to_the_eye() {
    let id = "lago-gelado";
    let (middle, boat, hut) = ((1400, 1300), (1200, 1070), (2900, 550));
    assert_eq!(
        seen_from(id, (700, 1200), &[middle, boat, hut]),
        [middle, boat]
    );
}

/// No labirinto se entra pelos quatro lados, e cada entrada leva às outras e às duas portas da câmara. Não há beco sem saída.
#[test]
fn the_maze_has_four_mouths_and_no_dead_end() {
    let map = map_of("labirinto");
    let text = map.to_json();
    let mouths = [
        ((100, 700), (100, 1000)),
        ((3100, 1600), (3100, 1900)),
        ((1900, 100), (2200, 100)),
        ((1000, 2500), (1300, 2500)),
    ];
    each_way_is_enough(&text, &mouths, [(50, 50), (1600, 1180)]);
    // cada casa dos corredores tem duas saídas ou mais
    let shut = barriers(&map, DoorState::Closed);
    for (i, j) in (0..8).flat_map(|j| (0..10).map(move |i| (i, j))) {
        if (4..=5).contains(&i) && (3..=4).contains(&j) {
            continue;
        }
        let (x, y) = (250 + 300 * i, 250 + 300 * j);
        let ways = [(300, 0), (-300, 0), (0, 300), (0, -300)].into_iter();
        let free = ways.filter(|(dx, dy)| {
            let to = at((x + dx).clamp(50, 3150), (y + dy).clamp(50, 2550));
            check_path(PERSON, &[at(x, y), to], &shut, &[], &[]).is_ok()
        });
        assert!(free.count() >= 2, "a casa ({i}, {j})");
    }
    let doors = doors_of(&map);
    assert_eq!(doors.len(), 3);
    for door in doors {
        assert!(reach(&map, &only_open(&map, door), PERSON, (50, 50)).contains(&(1600, 1180)));
    }
    assert_eq!(
        seen_from("labirinto", (250, 850), &[(1600, 1180), (1750, 2350)]),
        []
    );
}
