//! Os caminhos da tela nos mapas prontos, para corpos de todo tamanho, conferidos pelo motor.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "arquivo de teste: a falha do teste é o aviso"
)]

use std::collections::VecDeque;

use centelha_grid::Point;
use centelha_grid::board::{Board as Engine, Intent, Role, apply, validate};
use centelha_grid::clock::Mode;
use centelha_grid::ground::Support;
use centelha_grid::map::Map;
use centelha_grid::path::{Wall, check_path};

use crate::board::{Board, Outcome, Route};
use crate::menu::{Does, Under};
use crate::mesa::{
    NewPiece, Table, body, close_tick_intent, floor_intent, place_intent, reposition_intent,
};
use crate::scene::Scene;

type Spot = (i32, i32);

fn p(at: Spot) -> Point {
    Point::new(at.0, at.1).unwrap()
}

/// Os mapas prontos, com as portas abertas.
fn ready() -> Vec<(String, Map)> {
    let dir = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../centelha-web/art/grid/mapas"
    );
    let files = std::fs::read_dir(dir).unwrap().map(|f| f.unwrap().path());
    let mut files: Vec<_> = files.collect();
    files.sort();
    let open = |f: &std::path::PathBuf| {
        let text = std::fs::read_to_string(f).unwrap();
        // a secreta nasce fechada
        let mut map: serde_json::Value = serde_json::from_str(&text).unwrap();
        for wall in map["muros"].as_array_mut().unwrap() {
            if wall["estado"] == "fechada" && wall["secreta"] == false {
                wall["estado"] = "aberta".into();
            }
        }
        let id = f.file_stem().unwrap().to_string_lossy().into_owned();
        (id, Map::from_json(&map.to_string()).unwrap())
    };
    files.iter().map(open).collect()
}

fn map_of(id: &str) -> Map {
    ready().into_iter().find(|m| m.0 == id).unwrap().1
}

/// Quem está no mapa: o lugar, o raio, o lado e, no enxame, o raio do indivíduo.
type Who = (Spot, i32, u32, Option<i32>);

/// O combate do motor com as peças `who`, e a cena e o tabuleiro da tela. `None` se alguma não cabe onde foi posta.
fn table(map: &Map, who: &[Who]) -> Option<(Engine, Scene, Board)> {
    let mut engine = Engine::new(map, Mode::Pgr);
    for (piece, &(at, radius, side, swarm)) in (1..).zip(who) {
        let new = NewPiece {
            at: p(at),
            side,
            owner: centelha_grid::board::Owner::Master,
            hidden: false,
        };
        let mut body = body(&new).unwrap();
        (body.radius, body.swarm) = (radius, swarm);
        let place = Intent::Place { piece, body };
        for e in validate(&engine, map, Role::Master, &place).ok()? {
            apply(&mut engine, map, &e).unwrap();
        }
    }
    let (mut scene, _) = crate::combat::scene_of(&engine, (map, None), &|_| String::new(), &[]);
    crate::things::furnish(&mut scene, &engine, map, &[]);
    let tiles = Board::new(&scene);
    Some((engine, scene, tiles))
}

/// O que barra o caminho, com as portas e os objetos de agora.
fn barriers(map: &Map, engine: &Engine) -> Vec<Wall> {
    let doors = engine.doors().all().iter().map(|d| (d.wall, d.state));
    let map = engine.objects().furnish(map);
    map.path_walls_with(&doors.collect::<Vec<_>>())
}

/// O que o motor cobra da peça 1 pelo caminho, se o aceita.
fn charged(engine: &Engine, map: &Map, route: &[Point]) -> Option<u64> {
    let go = Intent::Move {
        piece: 1,
        route: route.to_vec(),
        expect: route[0],
    };
    let events = validate(engine, map, Role::Master, &go).ok()?;
    events.into_iter().find_map(|e| match e.kind {
        centelha_grid::board::EventKind::Moved { path, cost, .. } => {
            assert_eq!(path, route, "andou inteiro");
            Some(cost)
        }
        _ => None,
    })
}

fn offered(r: &Route) -> bool {
    matches!(r.outcome, Outcome::Ok | Outcome::Over) && r.points.len() > 1
}

fn dice(mut seed: i64) -> impl FnMut(i32) -> i32 {
    move |n| {
        seed = seed * 48_271 % 2_147_483_647;
        (seed % i64::from(n)) as i32
    }
}

/// O sorteio de um mapa pronto sai do `id` dele: mapa novo não muda os casos dos outros.
fn dice_of(id: &str, salt: i64) -> impl FnMut(i32) -> i32 {
    let seed = id
        .bytes()
        .fold(salt, |h, b| (h * 257 + i64::from(b)) % 2_147_483_646);
    dice(seed + 1)
}

/// Todo caminho que a tela oferece, o motor aceita com o mesmo corpo e cobra o que a tela disse: de 15 a 100 cm de raio, com
/// peças de tamanhos misturados no mapa, e o enxame.
#[test]
fn what_the_screen_offers_the_engine_takes() {
    let (mut told, mut swarms) = (0, 0);
    for (id, map) in ready() {
        let mut die = dice_of(&id, 178);
        let mut spot = || (die(map.width()), die(map.height()));
        let spots: Vec<(Spot, Spot)> = (0..30).map(|_| (spot(), spot())).collect();
        let others: Vec<Who> = (0..40)
            .map(|k| (spot(), [15, 23, 40, 60, 100][k % 5], 1, None))
            .collect();
        // as que cabem, uma a uma
        let mut stand: Vec<Who> = Vec::new();
        for o in others {
            stand.push(o);
            if stand.len() > 8 || table(&map, &stand).is_none() {
                stand.pop();
            }
        }
        for (k, &(from, to)) in spots.iter().enumerate() {
            let radius = [15, 23, 25, 40, 60, 100][k % 6];
            let swarm = (k % 10 == 9).then_some(15);
            let mut who = vec![(from, radius, 0, swarm)];
            who.extend(&stand);
            let Some((engine, scene, tiles)) = table(&map, &who) else {
                continue;
            };
            let r = tiles.route(&scene, 0, p(to)).unwrap();
            if !offered(&r) {
                continue;
            }
            let walls = barriers(&map, &engine);
            if swarm.is_none() {
                assert!(check_path(radius, &r.points, &walls, &[], &[]).is_ok());
                told += 1;
            } else {
                swarms += 1;
            }
            let paid = charged(&engine, &map, &r.points);
            assert_eq!(
                paid, r.cost,
                "{id}, raio {radius}, enxame {swarm:?}: {:?}",
                r.points
            );
        }
    }
    assert!(told > 150 && swarms > 15, "{told} {swarms}");
}

/// Até onde um corpo de raio `r` chega andando de `step` em `step` cm, pelos muros e pelo chão do motor.
fn probe(map: &Map, walls: &[Wall], r: i32, from: Spot, step: i32) -> Vec<Spot> {
    const BLOCK: i32 = 100;
    let (w, h) = (map.width() / step + 1, map.height() / step + 1);
    let across = map.width() / BLOCK + 1;
    let mut near = vec![Vec::new(); (across * (map.height() / BLOCK + 1)) as usize];
    for wall in walls {
        let room = r + wall.thickness() + 2 * step;
        let range = |a: i32, b: i32, last: i32| {
            (a.min(b) - room).max(0) / BLOCK..=(a.max(b) + room).min(last) / BLOCK
        };
        for j in range(wall.a().y(), wall.b().y(), map.height()) {
            for i in range(wall.a().x(), wall.b().x(), map.width()) {
                near[(j * across + i) as usize].push(*wall);
            }
        }
    }
    let ground = map.ground();
    let mut seen = vec![false; (w * h) as usize];
    let mut todo = VecDeque::from([from]);
    let mut out = Vec::new();
    while let Some(q) = todo.pop_front() {
        out.push(q);
        for (dx, dy) in [(step, 0), (-step, 0), (0, step), (0, -step)] {
            let n = (q.0 + dx, q.1 + dy);
            if n.0 < 0 || n.1 < 0 || n.0 > map.width() || n.1 > map.height() {
                continue;
            }
            let k = (n.1 / step * w + n.0 / step) as usize;
            let leg = [p(q), p(n)];
            let walls = &near[(q.1 / BLOCK * across + q.0 / BLOCK) as usize];
            if !seen[k]
                && check_path(r, &leg, walls, &[], &[]).is_ok()
                && ground.check_climb(170, &leg).is_ok()
            {
                seen[k] = true;
                todo.push_back(n);
            }
        }
    }
    out
}

/// Aonde o corpo chega andando, a tela acha o caminho: o pequeno pelos vãos estreitos, e o grande por onde cabe.
#[test]
fn where_the_body_fits_the_screen_finds_the_way() {
    let mut found = 0;
    for (id, map) in ready() {
        let mut die = dice_of(&id, 26);
        for radius in [[15, 60], [23, 40]][die(2) as usize] {
            let walls = barriers(&map, &Engine::new(&map, Mode::Pgr));
            let start = (0..400)
                .map(|_| (die(map.width()) / 5 * 5, die(map.height()) / 5 * 5))
                .find(|&at| table(&map, &[(at, radius, 0, None)]).is_some());
            let Some(from) = start else { continue };
            let (_, scene, tiles) = table(&map, &[(from, radius, 0, None)]).unwrap();
            let far = probe(&map, &walls, radius, from, 5);
            for _ in 0..8 {
                let to = far[die(far.len() as i32) as usize];
                if to == from {
                    continue;
                }
                let r = tiles.route(&scene, 0, p(to)).unwrap();
                assert!(
                    offered(&r),
                    "{id}, raio {radius}, de {from:?} a {to:?}: {r:?}"
                );
                found += 1;
            }
        }
    }
    assert!(found > 330, "{found}");
}

/// O enxame que só raspa a ponta da mesa da biblioteca paga a subida dela, como no motor.
#[test]
fn the_swarm_pays_for_the_table_it_only_grazes() {
    let map = map_of("biblioteca");
    let who = [((908, 636), 100, 0, Some(15))];
    let (engine, scene, tiles) = table(&map, &who).unwrap();
    let way = [
        (908, 636),
        (1055, 855),
        (2055, 985),
        (2105, 1015),
        (2135, 985),
        (2175, 305),
        (2228, 253),
    ];
    let way = way.map(p);
    assert_eq!(tiles.price(&scene, 0, &way), charged(&engine, &map, &way));
    assert_eq!(tiles.price(&scene, 0, &way), Some(2_288_340));
    let r = tiles.route(&scene, 0, p((2228, 253))).unwrap();
    assert!(offered(&r), "{r:?}");
    assert_eq!(charged(&engine, &map, &r.points), r.cost);
}

/// A parede baixa em dois pedaços custa como uma só, e do chão mais alto do outro lado só se paga o que falta até o topo.
#[test]
fn the_low_wall_in_pieces_and_between_two_floors() {
    let wall = |a: i32, b: i32| {
        format!(
            r#"{{"de":[1000,{a}],"ate":[1000,{b}],"espessura":20,"tapa":true,"base":0,"topo":90}}"#
        )
    };
    let floor =
        r#"{"tipo":"piso","pontos":[[1000,0],[2000,0],[2000,1600],[1000,1600]],"altura":60}"#;
    let halves = Support::Biped.climb_halves() * 500;
    for (walls, floor) in [
        (wall(200, 1200), ""),
        (format!("{},{}", wall(200, 700), wall(700, 1200)), ""),
        (wall(200, 1200), floor),
    ] {
        let text = format!(
            r#"{{"version":4,"nome":"m","fonte":"Centelha","licenca":"x","largura":2000,"altura":1600,"regioes":[{floor}],"muros":[{walls}],"beiras":[]}}"#
        );
        let map = Map::from_json(&text).unwrap();
        let (engine, scene, tiles) = table(&map, &[((800, 700), 60, 0, Some(15))]).unwrap();
        let way = [p((800, 700)), p((1200, 700))];
        assert_eq!(tiles.price(&scene, 0, &way), Some(400_000 + 90 * halves));
        assert_eq!(charged(&engine, &map, &way), Some(400_000 + 90 * halves));
    }
}

/// No acampamento, a reta que passa por cima de um objeto: a tela e o motor a recusam, e o caminho oferecido dá a volta.
#[test]
fn the_way_goes_around_the_object_of_the_map() {
    let map = map_of("acampamento-na-estrada");
    let (from, to) = ((2898, 1445), (685, 1218));
    let (engine, scene, tiles) = table(&map, &[(from, 15, 0, None)]).unwrap();
    let through = [
        from,
        (2765, 1415),
        (2635, 1415),
        (2425, 1265),
        (2085, 1225),
        (1215, 1225),
        to,
    ];
    let through = through.map(p);
    assert_eq!(charged(&engine, &map, &through), None);
    assert_eq!(tiles.price(&scene, 0, &through), None);
    let r = tiles.route(&scene, 0, p(to)).unwrap();
    assert!(offered(&r), "{r:?}");
    assert_eq!(charged(&engine, &map, &r.points), r.cost);
}

/// O enxame que larga uma cadeira da taverna no milésimo em que toca a outra paga as duas subidas, como no motor.
#[test]
fn the_swarm_pays_for_each_chair_it_only_just_leaves() {
    let map = map_of("taverna");
    let who = [((805, 865), 40, 0, Some(15))];
    let (engine, scene, tiles) = table(&map, &who).unwrap();
    for (to, cost) in [((625, 1025), 600_832), ((625, 1024), 420_169)] {
        let way = [p((805, 865)), p(to)];
        assert_eq!(charged(&engine, &map, &way), Some(cost));
        assert_eq!(tiles.price(&scene, 0, &way), Some(cost));
    }
}

/// Na arena, o enxame sai do muro baixo na beira da arquibancada: o chão conta no ponto exato, e o muro é alto demais dali.
#[test]
fn the_floor_of_the_low_wall_is_read_at_the_exact_point() {
    let map = map_of("arena");
    let who = [((1800, 430), 40, 0, Some(15))];
    let (engine, scene, tiles) = table(&map, &who).unwrap();
    let way = [p((1800, 430)), p((1565, 205))];
    assert_eq!(charged(&engine, &map, &way), None);
    assert_eq!(tiles.price(&scene, 0, &way), None);
}

/// À beira da rampa da galeria, alta demais para subir de lado: a peça entra pelo pé da rampa, e sai por ele.
#[test]
fn the_edge_of_the_ramp_is_reached_from_its_foot() {
    let map = map_of("salao-com-galeria");
    for (from, to) in [((370, 60), (1650, 890)), ((1650, 890), (370, 60))] {
        let (engine, scene, tiles) = table(&map, &[(from, 40, 0, None)]).unwrap();
        let r = tiles.route(&scene, 0, p(to)).unwrap();
        assert!(offered(&r), "{r:?}");
        assert_eq!(charged(&engine, &map, &r.points), r.cost);
    }
}

/// A um ou dois centímetros da beira do paredão, com o centro da célula do outro lado dela: a peça chega e sai.
#[test]
fn the_spot_by_the_cliff_is_reached_though_its_cell_is_not() {
    let map = map_of("passo-da-montanha");
    for (radius, a, b) in [(15, (2470, 325), (320, 425)), (40, (315, 130), (3350, 420))] {
        for (from, to) in [(a, b), (b, a)] {
            let (engine, scene, tiles) = table(&map, &[(from, radius, 0, None)]).unwrap();
            let r = tiles.route(&scene, 0, p(to)).unwrap();
            assert!(offered(&r), "{from:?} {to:?}: {r:?}");
            assert_eq!(charged(&engine, &map, &r.points), r.cost);
        }
    }
}

/// O corredor da largura exata da peça, no canto do templo e no da cripta: ela entra de frente e passa.
#[test]
fn the_body_enters_the_exact_gap_square() {
    for (id, from, to) in [
        ("templo-subterraneo", (2370, 2250), (710, 100)),
        ("templo-subterraneo", (2715, 80), (2960, 305)),
        ("cripta", (2075, 1750), (40, 1120)),
        ("cripta", (2075, 1750), (1025, 40)),
    ] {
        let map = map_of(id);
        let (engine, scene, tiles) = table(&map, &[(from, 40, 0, None)]).unwrap();
        let r = tiles.route(&scene, 0, p(to)).unwrap();
        assert!(offered(&r), "{id}, de {from:?} a {to:?}: {r:?}");
        assert_eq!(charged(&engine, &map, &r.points), r.cost);
    }
}

/// O vão de uma parede, reto ou torto, em qualquer lugar da grade: quem cabe nele com 2 cm de cada lado passa direto, sem dar
/// a volta, e quem não cabe dá a volta.
#[test]
fn the_body_goes_through_the_gap_it_fits() {
    let mut die = dice(5);
    for k in 0..240 {
        let radius = [15, 23, 40, 60, 100][k % 5];
        let fits = k % 4 != 0;
        let gap = 2 * radius + if fits { 4 } else { -4 };
        let (y, slant) = (500 + die(10), die(120) - 60);
        let long = f64::from(1000 * 1000 + slant * slant).sqrt();
        // a parede de (1000, 100) a (1000 + slant, 1100), com o vão no meio dela
        let at = |d: f64| {
            let t = d / long;
            let on = |v: f64| v.round() as i32;
            [1000 + on(f64::from(slant) * t), y - 400 + on(1000.0 * t)]
        };
        let half = f64::from(gap) / 2.0;
        let (a, b, c, d) = (at(0.0), at(500.0 - half), at(500.0 + half), at(long));
        let text = format!(
            r#"{{"version":4,"nome":"m","fonte":"Centelha","licenca":"x","largura":2000,"altura":1600,"regioes":[],"muros":[{{"de":{a:?},"ate":{b:?},"espessura":0,"tapa":true}},{{"de":{c:?},"ate":{d:?},"espessura":0,"tapa":true}}],"beiras":[]}}"#
        );
        let map = Map::from_json(&text).unwrap();
        let mid = y + 100;
        let who = [((700, mid), radius, 0, None)];
        let (engine, scene, tiles) = table(&map, &who).unwrap();
        let r = tiles.route(&scene, 0, p((1300, mid))).unwrap();
        assert!(offered(&r), "{k} {radius} {text}");
        assert_eq!(charged(&engine, &map, &r.points), r.cost);
        assert_eq!(
            r.length < 640_000,
            fits,
            "{k} {radius}: {:?} {text}",
            r.points
        );
    }
}

/// No mesmo tabuleiro, depois da pequena que passa pelo vão, a grande dá a volta na parede, e a pequena volta a passar.
#[test]
fn each_body_has_its_own_way_on_the_same_board() {
    let text = r#"{"version":4,"nome":"m","fonte":"Centelha","licenca":"x","largura":2000,"altura":1600,"regioes":[],"muros":[{"de":[1000,200],"ate":[1000,670],"espessura":0,"tapa":true},{"de":[1000,730],"ate":[1000,1200],"espessura":0,"tapa":true}],"beiras":[]}"#;
    let map = Map::from_json(text).unwrap();
    let who = [((800, 700), 15, 0, None), ((400, 700), 100, 0, None)];
    let (_, scene, tiles) = table(&map, &who).unwrap();
    let go = |mover: usize| {
        let r = tiles.route(&scene, mover, p((1300, 700))).unwrap();
        assert!(offered(&r), "{r:?}");
        r.length
    };
    assert_eq!(go(0), 500_000);
    assert!(go(1) > 1_300_000);
    assert_eq!(go(0), 500_000);
}

/// A grande contorna a outra peça com o corpo inteiro; e o enxame não sobe no cais o muro que é baixo só de um dos lados.
#[test]
fn what_the_body_cannot_cross_it_goes_around() {
    let text = r#"{"version":4,"nome":"m","fonte":"Centelha","licenca":"x","largura":2000,"altura":1600,"regioes":[],"muros":[],"beiras":[]}"#;
    let map = Map::from_json(text).unwrap();
    let who = [((400, 700), 100, 0, None), ((900, 700), 60, 1, None)];
    let (engine, scene, tiles) = table(&map, &who).unwrap();
    let r = tiles.route(&scene, 0, p((1400, 700))).unwrap();
    assert!(offered(&r) && r.length > 1_000_000, "{r:?}");
    assert_eq!(charged(&engine, &map, &r.points), r.cost);
    let quay = map_of("cais-do-porto");
    let who = [((206, 1478), 100, 0, Some(15))];
    let (engine, scene, tiles) = table(&quay, &who).unwrap();
    let r = tiles.route(&scene, 0, p((3014, 717))).unwrap();
    assert!(offered(&r), "{r:?}");
    assert_eq!(charged(&engine, &quay, &r.points), r.cost);
}

/// As passagens apertadas dos mapas prontos: a pessoa passa por elas, e a criatura que não cabe não recebe caminho.
#[test]
fn the_tight_passages_of_the_ready_maps() {
    let go = |map: &Map, radius: i32, from: Spot, to: Spot| {
        let (engine, scene, tiles) = table(map, &[(from, radius, 0, None)])
            .unwrap_or_else(|| panic!("{radius} não cabe em {from:?}"));
        let r = tiles.route(&scene, 0, p(to)).unwrap();
        offered(&r).then(|| {
            assert_eq!(charged(&engine, map, &r.points), r.cost);
            r.length
        })
    };
    let cave = map_of("caverna");
    for radius in [15, 23, 25] {
        assert!(go(&cave, radius, (100, 1230), (1200, 2200)).is_some());
    }
    assert!(go(&cave, 40, (100, 1230), (1200, 2200)).is_none());
    // no pátio, a peça encostada no muro desce rente a ele: 1 cm para o lado já fechava o caminho
    let yard = map_of("patio-do-castelo");
    assert_eq!(go(&yard, 23, (2570, 550), (2569, 801)), Some(251_002));
    assert_eq!(go(&yard, 23, (2570, 560), (2570, 800)), Some(240_000));
    // o postigo do pátio, aberto, tem 1 m; a entrada pequena da gruta da praia, 75 cm no mais estreito
    let beach = map_of("praia-com-rochedos");
    for (map, from, to, wide) in [
        (&yard, (2850, 2000), (2850, 2250), 40),
        (&beach, (3130, 690), (3025, 480), 23),
    ] {
        for radius in [15, 23, 40, 60] {
            let long = go(map, radius, from, to);
            assert_eq!(
                long.is_some_and(|l| l < 300_000),
                radius <= wide,
                "{radius} {from:?}: {long:?}"
            );
        }
    }
    // as falhas da paliçada, de um lado ao outro: 1,6 m, menos a espessura
    let camp = map_of("acampamento-na-estrada");
    for (from, to) in [
        ((930, 980), (930, 740)),
        ((1940, 980), (1940, 740)),
        ((310, 410), (490, 410)),
        ((2650, 480), (2470, 480)),
    ] {
        for radius in [15, 23, 60] {
            let long = go(&camp, radius, from, to);
            assert!(
                long.is_some_and(|l| l < 300_000),
                "{radius} {from:?}: {long:?}"
            );
        }
        // a de 100 cm não cabe na falha, quando cabe no ponto de partida
        let stands = table(&camp, &[(from, 100, 0, None)]).is_some();
        assert!(!stands || go(&camp, 100, from, to).is_none_or(|l| l > 300_000));
    }
}

/// O enxame passa por cima do muro baixo e paga a subida; do alto, dá a volta; e não para em cima de nenhum.
#[test]
fn the_swarm_climbs_the_low_wall() {
    let world = |top: i32| {
        let text = format!(
            r#"{{"version":4,"nome":"m","fonte":"Centelha","licenca":"x","largura":2000,"altura":1600,"regioes":[],"muros":[{{"de":[1000,200],"ate":[1000,1200],"espessura":20,"tapa":true,"base":0,"topo":{top}}}],"beiras":[]}}"#
        );
        Map::from_json(&text).unwrap()
    };
    let go = |map: &Map, swarm: Option<i32>, to: Spot| {
        let (engine, scene, tiles) = table(map, &[((800, 700), 60, 0, swarm)]).unwrap();
        let r = tiles.route(&scene, 0, p(to)).unwrap();
        if offered(&r) {
            assert_eq!(charged(&engine, map, &r.points), r.cost);
        }
        r
    };
    let low = world(90);
    let over = go(&low, Some(15), (1200, 700));
    assert_eq!((over.length, over.points.len()), (400_000, 2));
    assert_eq!(
        over.cost,
        Some(400_000 + 90 * Support::Biped.climb_halves() * 500)
    );
    assert!(go(&low, None, (1200, 700)).length > 800_000);
    assert!(go(&world(110), Some(15), (1200, 700)).length > 800_000);
    assert!(matches!(
        go(&low, Some(15), (1000, 700)).outcome,
        Outcome::NoRoom(_)
    ));
}

/// A mesa na luta, com as peças nos lugares dados, uma de cada lado, e raio `radius`.
fn fight(map: &Map, radius: i32, who: &[(Spot, u32)]) -> Table {
    let mut t = Table::open(&map.to_json(), Mode::Pgr, "[]").unwrap();
    for (piece, &(at, side)) in (1..).zip(who) {
        let new = NewPiece {
            at: p(at),
            side,
            owner: centelha_grid::board::Owner::Master,
            hidden: false,
        };
        let mut i = place_intent(piece, &new).unwrap();
        if let Intent::Place { body, .. } = &mut i {
            body.radius = radius;
        }
        act(&mut t, &i);
    }
    let rolls = (1..).zip(who).map(|(id, _)| (id, 30, 6)).collect();
    act(&mut t, &Intent::Initiative { rolls });
    for _ in 0..3 {
        act(&mut t, &close_tick_intent());
    }
    t
}

fn act(t: &mut Table, i: &Intent) {
    let events = t.preview(i).unwrap();
    t.take(&events).unwrap();
}

/// A ordem da linha `text` do menu da peça `of`, com a peça `me` escolhida.
fn line(t: &Table, me: u32, of: u32, text: &str) -> Option<Intent> {
    let (scene, ids) = crate::mesa::scene_of(t, &[], &mut Default::default());
    let tiles = Board::new(&scene);
    let at = ids.iter().position(|&n| n == me).unwrap();
    let menu = t.menu((&tiles, &scene), Some((at, me)), Under::Piece(of));
    let line = menu.unwrap().lines.into_iter().find(|l| l.text == text)?;
    match line.does {
        Does::Ask(i) if line.refused.is_none() => Some(i),
        _ => None,
    }
}

fn spot_of(t: &Table, id: u32) -> Spot {
    let at = t.piece(id).unwrap().pos;
    (at.x(), at.y())
}

/// O clique no chão em `to` com a peça 1 escolhida: a ordem, ou por que não sai.
fn click(t: &Table, tiles: &Board, scene: &Scene, to: Spot) -> Result<Intent, String> {
    let route = tiles.route_on(scene, 0, &[], p(to), true).unwrap();
    let i = floor_intent(t, 1, &route.points, false).unwrap();
    match t.tell_walk(&i, &route) {
        (_, true) => Ok(i),
        (why, _) => Err(why),
    }
}

/// A partida de ensaio: o lobo encostado num tronco da Floresta fechada sai de lá, e a ordem de ir ao encontro dá a volta.
#[test]
fn the_wolf_leaves_the_trunk_and_goes_around_it() {
    let map = map_of("floresta-fechada");
    for radius in [20, 25, 40] {
        let mut t = fight(&map, radius, &[((470, 1015), 1), ((900, 1250), 0)]);
        // a ida em reta bate no tronco: o lobo encosta nele e fica
        let straight = Intent::Order {
            piece: 1,
            order: centelha_grid::tick::Order::GoTo {
                dest: p((900, 1250)),
                speed: 400,
                jump: false,
            },
        };
        let mut pressed = t.clone();
        act(&mut pressed, &straight);
        for _ in 0..8 {
            act(&mut pressed, &close_tick_intent());
        }
        let stuck = spot_of(&pressed, 1);
        act(&mut pressed, &close_tick_intent());
        assert_eq!(spot_of(&pressed, 1), stuck);
        assert!(stuck.0 < 700, "{stuck:?}");
        // dali, o clique no chão o leva
        let (scene, _) = crate::mesa::scene_of(&pressed, &[], &mut Default::default());
        let tiles = Board::new(&scene);
        let go = click(&pressed, &tiles, &scene, (1000, 1150)).unwrap();
        act(&mut pressed, &go);
        for _ in 0..8 {
            act(&mut pressed, &close_tick_intent());
        }
        assert_eq!(spot_of(&pressed, 1), (1000, 1150));
        // e do começo, o menu já diz que dá a volta, e ele chega à distância de combate
        assert_eq!(line(&t, 1, 2, "Ir ao encontro"), None);
        assert!(line(&t, 1, 2, "Seguir, dando a volta").is_some());
        let around = line(&t, 1, 2, "Ir ao encontro, dando a volta").unwrap();
        act(&mut t, &around);
        for _ in 0..8 {
            act(&mut t, &close_tick_intent());
        }
        let (x, y) = spot_of(&t, 1);
        let gap = f64::from(x - 900).hypot(f64::from(y - 1250)) - f64::from(2 * radius);
        assert!((0.0..=100.0).contains(&gap), "{radius}: {gap}");
        // junto dela, a ordem é a de sempre
        assert!(line(&t, 1, 2, "Ir ao encontro").is_some());
    }
}

/// Com a reta livre, a ordem é a de sempre; com a outra peça fechada entre muros, também, porque não há volta a dar.
#[test]
fn the_free_line_keeps_the_order_of_always() {
    let world = |walls: &str| {
        let text = format!(
            r#"{{"version":4,"nome":"m","fonte":"Centelha","licenca":"x","largura":2000,"altura":1600,"regioes":[],"muros":[{walls}],"beiras":[]}}"#
        );
        Map::from_json(&text).unwrap()
    };
    let wall = |a: Spot, b: Spot| {
        format!(
            r#"{{"de":[{},{}],"ate":[{},{}],"espessura":10,"tapa":true}}"#,
            a.0, a.1, b.0, b.1
        )
    };
    let who = [((300, 800), 1), ((1500, 800), 0)];
    let always = |t: &Table| {
        let straight = crate::orders::aim(t.board(), 1, 2, crate::orders::Aim::Approach);
        line(t, 1, 2, "Ir ao encontro") == straight
    };
    assert!(always(&fight(&world(""), 25, &who)));
    let bar = wall((900, 400), (900, 1200));
    assert!(!always(&fight(&world(&bar), 25, &who)));
    let corners = [(1300, 600), (1700, 600), (1700, 1000), (1300, 1000)];
    let room: Vec<String> = (0..4)
        .map(|k| wall(corners[k], corners[(k + 1) % 4]))
        .collect();
    let shut = fight(&world(&room.join(",")), 25, &who);
    assert!(always(&shut));
    // e o clique lá dentro diz que não há caminho, em vez de mandar a peça contra o muro
    let (scene, _) = crate::mesa::scene_of(&shut, &[], &mut Default::default());
    let tiles = Board::new(&scene);
    let said = |to| click(&shut, &tiles, &scene, to).unwrap_err();
    assert_eq!(
        said((1400, 700)),
        "Não há caminho até aí: escolha outro lugar."
    );
    assert_eq!(
        said((1300, 800)),
        "A peça não cabe aí: escolha outro lugar."
    );
    // parede fina entre as duas, a menos de um braço: a ordem não para do lado de fora
    let near = fight(&world(&bar), 25, &[((300, 800), 1), ((940, 800), 0)]);
    let Some(Intent::Order { order, .. }) = line(&near, 1, 2, "Ir ao encontro, dando a volta")
    else {
        panic!("sem a volta")
    };
    let centelha_grid::tick::Order::GoAlong { path, .. } = order else {
        panic!("{order:?}")
    };
    assert!(path.last().unwrap().x() > 900, "{path:?}");
}

/// Na Floresta fechada, a peça em qualquer lugar onde o motor a deixa parar, encostada ou não, sai dali pela ordem da tela e,
/// Tick após Tick, chega a onde se clicou.
#[test]
fn from_anywhere_in_the_forest_the_order_arrives() {
    let map = map_of("floresta-fechada");
    let mut die = dice(162);
    let (mut came, mut pressed) = (0, 0);
    for radius in [15, 23, 40, 60] {
        let at = (0..200).map(|_| (die(map.width()), die(map.height())));
        let at = at.filter(|&at| table(&map, &[(at, radius, 0, None)]).is_some());
        let mut t = fight(&map, radius, &[({ at }.next().unwrap(), 1)]);
        let (mut scene, _) = crate::mesa::scene_of(&t, &[], &mut Default::default());
        let tiles = Board::new(&scene);
        let walls = barriers(&map, t.board());
        for k in 0..60 {
            let fits = |at: Spot| {
                Point::new(at.0, at.1)
                    .is_ok_and(|q| check_path(radius, &[q, q], &walls, &[], &[]).is_ok())
            };
            let mut from = (die(map.width()), die(map.height()));
            if !fits(from) {
                continue;
            }
            // três em cada quatro vão num rumo qualquer até encostar
            if k % 4 != 0 {
                let (dx, dy) =
                    [(1, 0), (0, 1), (-1, 0), (0, -1), (2, 1), (-1, 2), (1, -2)][die(7) as usize];
                while fits((from.0 + dx, from.1 + dy)) {
                    from = (from.0 + dx, from.1 + dy);
                }
                pressed += 1;
            }
            let put = reposition_intent(1, p(from));
            // dentro da rocha, o motor não põe
            if t.preview(&put).is_err() {
                continue;
            }
            act(&mut t, &put);
            scene.pieces[0].cm = from;
            let far = probe(&map, &walls, radius, from, 10);
            let to = far[die(far.len() as i32) as usize];
            if to == from || far.len() < 50 {
                continue;
            }
            let go = click(&t, &tiles, &scene, to)
                .unwrap_or_else(|why| panic!("raio {radius}, de {from:?} a {to:?}: {why}"));
            act(&mut t, &go);
            for _ in 0..80 {
                if spot_of(&t, 1) == to {
                    break;
                }
                act(&mut t, &close_tick_intent());
            }
            assert_eq!(spot_of(&t, 1), to, "raio {radius}, de {from:?}: {go:?}");
            came += 1;
        }
    }
    assert!(came > 100 && pressed > 80, "{came} {pressed}");
}
