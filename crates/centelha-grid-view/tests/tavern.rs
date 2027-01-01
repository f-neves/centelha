//! A Taverna com os objetos do motor (ADR 0019): o que se vira e o que se quebra mudam o caminho e a cobertura, e o grupo só sabe
//! do objeto que viu. Os objetos de pé passam pelas provas de todo mapa pronto, no `ready_maps`.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "arquivo de teste: a falha do teste é o aviso"
)]

use centelha_grid::Point;
use centelha_grid::board::{Board, wire};
use centelha_grid::map::{Map, ObjectKind};
use centelha_grid::path::check_path;
use centelha_grid::sight::{CoverLevel, Viewer};
use serde_json::{Value, json};

const TAVERN: &str = include_str!("../../centelha-web/art/grid/mapas/taverna.json");
/// O corpo de uma peça no formato da mesa.
const BODY: &str =
    include_str!("../../centelha-grid/tests/fixtures/mesa/cenario/02-por-a-peca-1.json");
const KEY: &str = "000102030405060708090a0b0c0d0e0f";

type Spot = (i32, i32);

fn read(text: &str) -> Value {
    serde_json::from_str(text).unwrap()
}

/// Os bytes do instantâneo, que a resposta traz em base64.
fn snapshot(reply: &Value) -> Vec<u8> {
    const LETTERS: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let text = reply["instantaneo"]
        .as_str()
        .unwrap_or_else(|| panic!("{reply}"));
    let (mut out, mut acc, mut bits) = (Vec::new(), 0_u32, 0);
    for c in text.bytes().filter(|&c| c != b'=') {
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

fn start(text: &str) -> Vec<u8> {
    snapshot(&read(&wire::new_combat(text, "pgr")))
}

fn master(now: &[u8], text: &str, intent: &Value) -> Vec<u8> {
    snapshot(&read(&wire::intent(
        now,
        text,
        "mestre",
        &intent.to_string(),
    )))
}

/// O Mestre põe o objeto `id` no centro dado, de pé ou caído para `fallen`, com a Vida `left`.
fn arrange(id: usize, center: Spot, fallen: Option<Spot>, left: Option<u32>) -> Value {
    json!({"v": 2, "tipo": "ajustar_objeto", "objeto": id, "centro": [center.0, center.1], "giro": [1, 0],
        "tombado": fallen.map(|d| [d.0, d.1]), "resta": left})
}

/// O número do objeto do tipo com o meio em `center`.
fn object(map: &Map, kind: ObjectKind, center: Spot) -> usize {
    map.objects()
        .iter()
        .position(|o| o.kind == kind && o.center() == Some(at(center)))
        .unwrap_or_else(|| panic!("sem {kind:?} em {center:?}"))
}

fn at((x, y): Spot) -> Point {
    Point::new(x, y).unwrap()
}

/// O custo de andar reto de um ponto a outro, em milésimos de cm, com os objetos como estão no combate. Nada, se algo barra.
fn walk(now: &[u8], map: &Map, [a, b]: [Spot; 2]) -> Option<i64> {
    let board = Board::read(now, map).unwrap();
    let map = board.objects().furnish(map);
    let cost = check_path(
        25,
        &[at(a), at(b)],
        &map.path_walls(),
        &[],
        &map.difficult(),
    );
    cost.ok().map(|c| i64::try_from(c).unwrap())
}

/// A cobertura de quem está em `target` contra quem ataca de `from`.
fn cover(now: &[u8], map: &Map, from: Spot, target: Spot) -> CoverLevel {
    let board = Board::read(now, map).unwrap();
    let map = board.objects().furnish(map);
    let body = |spot| Viewer {
        pos: at(spot),
        radius: 25,
        foot: 0,
        height: 170,
    };
    let ground = map.ground();
    map.sight()
        .cover(Some(&ground), body(from), body(target))
        .level
}

/// O que o jogador recebe com a peça dele em `mine`.
fn player_sees(text: &str, mine: Spot) -> (Value, String) {
    let mut body = read(BODY)["intencao"]["corpo"].take();
    body["pos"] = json!([mine.0, mine.1]);
    (body["lado"], body["dono"]) = (json!(0), json!(7));
    let place = json!({"v": 1, "tipo": "por", "peca": 1, "corpo": body});
    let now = master(&start(text), text, &place);
    (
        read(&wire::view(&now, text, "jogadores", "chao", KEY)),
        wire::players_map(&now, text),
    )
}

/// A Taverna sem os objetos que `gone` aceita.
fn without(gone: impl Fn(&Value) -> bool) -> String {
    let mut v = read(TAVERN);
    let list = v["objetos"].as_array_mut().unwrap();
    let before = list.len();
    list.retain(|o| !gone(o));
    assert!(list.len() < before);
    v.to_string()
}

/// O que há na casa, e nenhum número próprio: o peso, a Absorção e a Vida são os do tipo.
#[test]
fn the_furniture_has_the_numbers_of_its_kind() {
    let map = Map::from_json(TAVERN).unwrap();
    let count = |kind| map.objects().iter().filter(|o| o.kind == kind).count();
    assert_eq!(
        ObjectKind::ALL.map(count),
        // cadeira, mesa, mesa de carvalho, caixote, baú com ferragens, barril, estante e estátua
        [11, 2, 1, 3, 1, 4, 2, 0]
    );
    for o in map.objects() {
        assert!(o.own.is_none() && o.own_weight.is_none(), "{o:?}");
    }
    // o balcão continua mureta
    let low = map.walls().iter().filter(|w| w.thickness() == 40).count();
    assert_eq!(low, 1);
}

/// A mesa de pé barra e não cobre. Virada, deixa livre o lugar em que estava, barra onde caiu e cobre quem fica atrás.
#[test]
fn the_tipped_table_opens_a_way_and_gives_cover() {
    let map = Map::from_json(TAVERN).unwrap();
    let center = (410, 950);
    let table = object(&map, ObjectKind::Table, center);
    let (foe, behind) = ((700, 950), (270, 950));
    let (across, beyond) = ([behind, (440, 950)], [(620, 890), (620, 980)]);
    let (up, landing) = (start(TAVERN), [(555, 1030), (555, 900)]);
    assert_eq!(walk(&up, &map, across), None);
    assert!(walk(&up, &map, landing).is_some() && walk(&up, &map, beyond).is_some());
    assert_eq!(cover(&up, &map, foe, behind), CoverLevel::Open);
    let down = master(&up, TAVERN, &arrange(table, center, Some((1, 0)), None));
    assert_eq!(walk(&down, &map, across), Some(170_000));
    assert_eq!(walk(&down, &map, landing), None);
    assert!(walk(&down, &map, beyond).is_some());
    assert_ne!(cover(&down, &map, foe, (440, 950)), CoverLevel::Open);
}

/// O barril de pé barra e cobre em parte. Quebrado, não faz nenhum dos dois, e os 60 cm de escombros contam em dobro.
#[test]
fn the_broken_barrel_leaves_rubble_and_no_cover() {
    let map = Map::from_json(TAVERN).unwrap();
    let center = (1230, 990);
    let barrel = object(&map, ObjectKind::Barrel, center);
    let leg = [(1120, 985), (1320, 985)];
    let whole = start(TAVERN);
    assert_eq!(walk(&whole, &map, leg), None);
    assert_eq!(cover(&whole, &map, leg[0], leg[1]), CoverLevel::Partial);
    let hurt = master(&whole, TAVERN, &arrange(barrel, center, None, Some(1)));
    assert_eq!(walk(&hurt, &map, leg), None);
    let broken = master(&whole, TAVERN, &arrange(barrel, center, None, Some(0)));
    assert_eq!(walk(&broken, &map, leg), Some(260_000));
    assert_eq!(cover(&broken, &map, leg[0], leg[1]), CoverLevel::Open);
}

/// Do salão, o grupo recebe o que vê nele, e o depósito cheio é igual, byte a byte, ao vazio.
#[test]
fn the_group_gets_only_the_objects_it_saw() {
    let hall = (700, 800);
    let (view, players) = player_sees(TAVERN, hall);
    let kinds = |view: &Value| -> Vec<String> {
        let list = view["vista"]["objetos"].as_array().unwrap();
        list.iter()
            .map(|o| o["tipo"].as_str().unwrap().to_owned())
            .collect()
    };
    let seen = kinds(&view);
    let count = |kind: &str| seen.iter().filter(|k| *k == kind).count();
    // a de carvalho chega como mesa
    assert_eq!((count("mesa"), count("caixote")), (3, 0), "{seen:?}");
    assert!(count("cadeira") >= 9, "{seen:?}");
    let stored = |o: &Value| o["pontos"][0][0].as_i64().unwrap() > 1050;
    let empty = without(stored);
    assert_eq!(player_sees(&empty, hall), (view, players.clone()));
    // o mapa que o jogador recebe não traz objeto nenhum
    let bare = without(|_| true);
    assert_eq!(player_sees(&bare, hall).1, players);
    assert!(!players.contains("objeto"));

    // dentro do depósito, o baú com ferragens chega como caixote, e nenhum número vai junto
    let (view, _) = player_sees(TAVERN, (1200, 800));
    let seen = kinds(&view);
    assert_eq!(seen.iter().filter(|k| *k == "caixote").count(), 4);
    for o in view["vista"]["objetos"].as_array().unwrap() {
        for secret in ["objeto", "peso", "absorcao", "vida", "resta"] {
            assert!(o.get(secret).is_none(), "{o}");
        }
    }
}
