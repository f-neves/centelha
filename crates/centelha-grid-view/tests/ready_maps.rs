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

use centelha_grid::Point;
use centelha_grid::board::wire;
use centelha_grid::door::{DoorAction, DoorActor, Doors};
use centelha_grid::map::{DoorState, Map, OpeningKind};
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

/// Até onde um corpo de raio `r` chega a partir de `from`, andando na grade de [`STEP`], sem olhar a altura do chão.
fn reach(map: &Map, walls: &[Wall], r: i32, from: (i32, i32)) -> Vec<(i32, i32)> {
    walk(map, walls, r, from, |_| true)
}

/// Até onde uma pessoa chega andando, com todas as portas abertas: os muros, o degrau e a descida.
fn on_foot(map: &Map, from: (i32, i32)) -> Vec<(i32, i32)> {
    let (walls, ground) = (barriers(map, DoorState::Open), map.ground());
    walk(map, &walls, PERSON, from, |leg| {
        ground.check_climb(HEIGHT, leg).is_ok()
    })
}

fn walk(
    map: &Map,
    walls: &[Wall],
    r: i32,
    from: (i32, i32),
    climbs: impl Fn(&[Point]) -> bool,
) -> Vec<(i32, i32)> {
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
            let leg = [at(p.0, p.1), at(q.0, q.1)];
            if climbs(&leg) && check_path(r, &leg, walls, &[], &[]).is_ok() {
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
            "ponte-sobre-o-fosso",
            "sala-com-porta",
            "salao-com-galeria",
            "taverna",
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
    map.path_walls_with(&states)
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

/// Cada porta serve para alguma coisa: aberta sozinha, liga um lugar fechado ao lado de fora.
#[test]
fn every_door_alone_joins_its_two_sides() {
    for (id, m) in ready() {
        for wall in doors_of(&m) {
            let walls = only_open(&m, wall);
            assert!(
                closed_places(&id)
                    .iter()
                    .any(|&(inside, outside)| reach(&m, &walls, PERSON, inside).contains(&outside)),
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

/// Nos outros mapas não há segredo, e a versão dos jogadores é a do Mestre.
#[test]
fn the_other_maps_hold_no_secret() {
    for (id, m) in ready() {
        let secrets = m.openings().iter().filter(|o| o.secret()).count();
        let want = usize::from(id == "corredor-com-duas-salas");
        assert_eq!(secrets, want, "{id}");
    }
}

#[test]
fn ten_people_fit_and_reach_each_other() {
    for (id, m) in ready() {
        let walls = barriers(&m, DoorState::Open);
        let mut free: Vec<(i32, i32)> = Vec::new();
        for p in reach(&m, &walls, PERSON, (100, 100)) {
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
