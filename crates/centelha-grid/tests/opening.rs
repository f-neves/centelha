//! As aberturas do `mapa.json` versão 4 (CB12): a leitura e os erros, o que a porta e a janela barram em cada
//! estado, a sala de teste que não muda, e a versão do mapa para os jogadores, em que a porta secreta é um muro
//! comum (o canário e as propriedades).

use centelha_grid::map::{DoorState, Map, MapError, Opener, OpeningKind};
use centelha_grid::path::{Wall, check_path};
use centelha_grid::{GridError, Point};
use proptest::prelude::*;

#[allow(clippy::panic)]
fn bad<T>(what: &str) -> T {
    panic!("valor de teste inválido: {what}")
}

fn p(x: i32, y: i32) -> Point {
    Point::new(x, y).unwrap_or_else(|_| bad("ponto"))
}

fn err(text: &str) -> MapError {
    match Map::from_json(text) {
        Err(GridError::Map(e)) => e,
        other => bad(&format!("devia recusar, deu {other:?}")),
    }
}

fn read(text: &str) -> Map {
    Map::from_json(text).unwrap_or_else(|e| bad(&format!("devia ler: {e}")))
}

/// Lê, ou `None` se a leitura recusa a porta secreta ao lado de um muro igual que não tapa (os sorteios com
/// porta secreta podem cair nisso).
fn read_unless_see_through(text: &str) -> Option<Map> {
    match Map::from_json(text) {
        Ok(m) => Some(m),
        Err(GridError::Map(MapError::SecretInSeeThroughWall { .. })) => None,
        Err(e) => bad(&format!("devia ler: {e}")),
    }
}

const ROOM_V3: &str = include_str!("../maps/sala-de-teste/mapa-v3.json");

/// Um mapa de 10 × 10 m na versão dada, só com os muros dados.
fn small(version: i64, walls: &str) -> String {
    format!(
        r#"{{"version": {version}, "nome": "m", "fonte": "Centelha", "licenca": "x", "largura": 1000,
        "altura": 1000, "regioes": [], "muros": [{walls}], "beiras": []}}"#
    )
}

/// Uma abertura de 2 m na linha y = 500, com os quatro campos dados (texto de JSON, já com as aspas).
fn opening(kind: &str, state: &str, secret: &str, who: &str) -> String {
    format!(
        r#"{{"de": [400, 500], "ate": [600, 500], "espessura": 20, "tipo": "{kind}", "estado": "{state}",
        "secreta": {secret}, "quem_abre": "{who}"}}"#
    )
}

/// A parede em y = 500 com a abertura dada no vão de 400 a 600: o muro da esquerda, a abertura (índice 1) e o da
/// direita.
fn wall_with(open: &str) -> String {
    small(
        4,
        &format!(
            r#"{{"de": [0, 500], "ate": [400, 500], "espessura": 20, "tapa": true}}, {open},
            {{"de": [600, 500], "ate": [1000, 500], "espessura": 20, "tapa": true}}"#
        ),
    )
}

fn walks(walls: &[Wall], from: Point, to: Point) -> bool {
    check_path(25, &[from, to], walls, &[], &[]).is_ok()
}

const NORTH: (i32, i32) = (500, 300);
const SOUTH: (i32, i32) = (500, 700);

#[test]
fn a_v4_map_reads_its_openings() {
    let text = small(
        4,
        &format!(
            "{}, {}, {}, {}",
            opening("porta", "fechada", "false", "todos"),
            opening("porta", "aberta", "false", "mestre"),
            opening("porta", "fechada", "true", "mestre"),
            opening("janela", "aberta", "false", "todos"),
        ),
    );
    let m = read(&text);
    assert_eq!(m.version(), 4);
    assert_eq!(m.walls().len(), 4);
    let o = m.openings();
    assert_eq!(o.len(), 4);
    assert_eq!(o.iter().map(|o| o.wall()).collect::<Vec<_>>(), [0, 1, 2, 3]);
    assert_eq!(
        o.iter().map(|o| o.kind()).collect::<Vec<_>>(),
        [
            OpeningKind::Door,
            OpeningKind::Door,
            OpeningKind::Door,
            OpeningKind::Window
        ]
    );
    assert_eq!(
        o.iter().map(|o| o.initial()).collect::<Vec<_>>(),
        [
            DoorState::Closed,
            DoorState::Open,
            DoorState::Closed,
            DoorState::Open
        ]
    );
    assert_eq!(
        o.iter().map(|o| o.secret()).collect::<Vec<_>>(),
        [false, false, true, false]
    );
    assert_eq!(
        o.iter().map(|o| o.opener()).collect::<Vec<_>>(),
        [
            Opener::Everyone,
            Opener::Master,
            Opener::Master,
            Opener::Everyone
        ]
    );
    // o `hides` de uma abertura é o do estado inicial: a porta fechada tapa, a aberta e a janela não
    assert_eq!(m.hides(), [true, false, true, false]);
    // sem estados, valem os iniciais: só a porta aberta deixa o muro de fora do caminho
    assert_eq!(m.path_walls().len(), 3 + 4);
}

#[test]
fn a_door_is_a_wall_that_depends_on_its_state() {
    let (n, s) = (p(NORTH.0, NORTH.1), p(SOUTH.0, SOUTH.1));
    let closed = read(&wall_with(&opening("porta", "fechada", "false", "todos")));
    let open = read(&wall_with(&opening("porta", "aberta", "false", "todos")));
    // sem estado nenhum, o inicial
    assert!(!walks(&closed.path_walls(), n, s));
    assert!(!closed.sight().clear(n, s));
    assert!(walks(&open.path_walls(), n, s));
    assert!(open.sight().clear(n, s));
    // os estados de quem chama mandam, nos dois sentidos
    let to_open = [(1, DoorState::Open)];
    assert!(walks(&closed.path_walls_with(&to_open), n, s));
    assert!(closed.sight_with(&to_open).clear(n, s));
    let to_close = [(1, DoorState::Closed)];
    assert!(!walks(&open.path_walls_with(&to_close), n, s));
    assert!(!open.sight_with(&to_close).clear(n, s));
    // a porta fechada barra os dois: o caminho e a visão, e o muro ao lado também
    assert!(!walks(&closed.path_walls(), p(100, 300), p(100, 700)));
    assert!(!closed.sight().clear(p(100, 300), p(100, 700)));
    // a lista de quem barra perde a porta aberta, e só ela
    assert_eq!(closed.path_walls().len(), 3 + 4);
    assert_eq!(closed.path_walls_with(&to_open).len(), 2 + 4);
}

#[test]
fn a_window_bars_the_way_but_not_the_sight() {
    let (n, s) = (p(NORTH.0, NORTH.1), p(SOUTH.0, SOUTH.1));
    for state in ["aberta", "fechada"] {
        let m = read(&wall_with(&opening("janela", state, "false", "todos")));
        assert!(!walks(&m.path_walls(), n, s), "{state}");
        assert!(m.sight().clear(n, s), "{state}");
        for to in [DoorState::Open, DoorState::Closed] {
            let st = [(1, to)];
            assert!(!walks(&m.path_walls_with(&st), n, s), "{state} {to:?}");
            assert!(m.sight_with(&st).clear(n, s), "{state} {to:?}");
            assert_eq!(m.path_walls_with(&st).len(), 3 + 4);
        }
    }
}

#[test]
fn a_state_for_a_plain_wall_or_a_missing_index_changes_nothing() {
    let m = read(&wall_with(&opening("porta", "fechada", "false", "todos")));
    let base = m.path_walls();
    // o muro 0 é comum, o 9 não existe: os dois pares são ignorados
    let st = [(0, DoorState::Open), (9, DoorState::Open)];
    assert_eq!(m.path_walls_with(&st), base);
    assert!(!m.sight_with(&st).clear(p(100, 300), p(100, 700)));
    // o último par do mesmo índice vale
    let st = [(1, DoorState::Open), (1, DoorState::Closed)];
    assert_eq!(m.path_walls_with(&st), base);
    let st = [(1, DoorState::Closed), (1, DoorState::Open)];
    assert_eq!(m.path_walls_with(&st).len(), base.len() - 1);
}

#[test]
fn the_test_room_does_not_change() {
    let v3 = read(ROOM_V3);
    // a sala não tem aberturas, e com os estados que quiserem dá o mesmo que sempre
    assert!(v3.openings().is_empty());
    assert_eq!(v3.path_walls_with(&[(2, DoorState::Open)]), v3.path_walls());
    assert_eq!(v3.path_walls().len(), 9 + 2 + 4);
    // a mesma sala no formato novo é o mesmo mapa, o mesmo caminho e a mesma visão
    let v4 = read(&ROOM_V3.replace("\"version\": 3", "\"version\": 4"));
    assert_eq!(v4.version(), 4);
    assert_eq!(v4.walls(), v3.walls());
    assert_eq!(v4.hides(), v3.hides());
    assert_eq!(v4.edges(), v3.edges());
    assert_eq!(v4.regions(), v3.regions());
    assert_eq!(v4.path_walls(), v3.path_walls());
    let (a, b) = (p(500, 500), p(500, 900));
    assert_eq!(v4.sight().clear(a, b), v3.sight().clear(a, b));
    // e a versão dos jogadores de uma sala sem segredo é a própria sala
    assert_eq!(v3.for_players(), v3);
    assert_eq!(read(&v3.players_json()), v3);
    assert_eq!(read(&v3.to_json()), v3);
}

#[test]
fn the_older_versions_stay_the_same() {
    // as versões 1 a 3 não conhecem a abertura: `tipo` num muro é campo desconhecido
    let door = opening("porta", "fechada", "false", "todos");
    for v in 1..=3 {
        assert_eq!(
            err(&small(v, &door)),
            MapError::UnknownField("muro"),
            "v{v}"
        );
    }
    // e o muro comum é o mesmo em todas
    let plain = r#"{"de": [0, 500], "ate": [400, 500], "espessura": 20, "tapa": true}"#;
    for v in 1..=4 {
        let m = read(&small(v, plain));
        assert_eq!(
            (m.version(), m.walls().len(), m.openings().len()),
            (v, 1, 0)
        );
    }
}

/// Um muro de `y = 5` com os campos dados no fim, cada um já em texto de JSON.
fn raw(fields: &[(&str, &str)]) -> String {
    let rest: String = fields
        .iter()
        .map(|(k, v)| format!(", \"{k}\": {v}"))
        .collect();
    format!(r#"{{"de": [0, 5], "ate": [9, 5], "espessura": 2{rest}}}"#)
}

/// Os quatro campos de uma porta fechada que todos abrem.
const DOOR: [(&str, &str); 4] = [
    ("tipo", "\"porta\""),
    ("estado", "\"fechada\""),
    ("secreta", "false"),
    ("quem_abre", "\"todos\""),
];

/// A porta de `DOOR` com o campo `key` trocado por `value`.
fn door_with(key: &str, value: &str) -> String {
    let fields: Vec<(&str, &str)> = DOOR
        .iter()
        .map(|&(k, v)| if k == key { (k, value) } else { (k, v) })
        .collect();
    small(4, &raw(&fields))
}

#[test]
fn the_reader_names_the_field_that_is_wrong() {
    assert!(Map::from_json(&small(4, &raw(&DOOR))).is_ok());
    // valor que o campo não tem (o texto é exato: nada de maiúscula nem de espaço)
    for bad in [
        "\"portao\"",
        "\"Porta\"",
        "\"porta \"",
        "\"\"",
        "\"janela2\"",
    ] {
        assert_eq!(
            err(&door_with("tipo", bad)),
            MapError::BadValue("tipo"),
            "{bad}"
        );
    }
    for bad in ["\"entreaberta\"", "\"Aberta\"", "\"abertas\""] {
        assert_eq!(
            err(&door_with("estado", bad)),
            MapError::BadValue("estado"),
            "{bad}"
        );
    }
    for bad in ["\"ninguem\"", "\"Todos\"", "\"mestres\""] {
        assert_eq!(
            err(&door_with("quem_abre", bad)),
            MapError::BadValue("quem_abre"),
            "{bad}"
        );
    }
    // tipo errado
    assert_eq!(err(&door_with("tipo", "1")), MapError::WrongType);
    assert_eq!(err(&door_with("estado", "true")), MapError::WrongType);
    assert_eq!(err(&door_with("quem_abre", "null")), MapError::WrongType);
    assert_eq!(err(&door_with("secreta", "0")), MapError::WrongType);
    assert_eq!(err(&door_with("secreta", "\"false\"")), MapError::WrongType);
    // os valores certos dos três textos são lidos
    for (key, value) in [
        ("tipo", "\"janela\""),
        ("estado", "\"aberta\""),
        ("quem_abre", "\"mestre\""),
    ] {
        assert!(Map::from_json(&door_with(key, value)).is_ok(), "{key}");
    }
}

#[test]
fn the_four_fields_come_together_and_without_tapa() {
    // falta um dos quatro: o erro diz qual
    for key in ["tipo", "estado", "secreta", "quem_abre"] {
        let fields: Vec<(&str, &str)> = DOOR.iter().copied().filter(|&(k, _)| k != key).collect();
        let want = if key == "tipo" {
            // sem `tipo` o muro é comum, e os outros três não cabem nele
            MapError::OpeningField("estado")
        } else {
            match key {
                "estado" => MapError::MissingField("estado"),
                "secreta" => MapError::MissingField("secreta"),
                _ => MapError::MissingField("quem_abre"),
            }
        };
        assert_eq!(err(&small(4, &raw(&fields))), want, "sem {key}");
    }
    // `tapa` numa abertura: quem tapa é o tipo com o estado
    let mut with_tapa = DOOR.to_vec();
    with_tapa.push(("tapa", "true"));
    assert_eq!(
        err(&small(4, &raw(&with_tapa))),
        MapError::OpeningField("tapa")
    );
    // e cada campo da abertura, sozinho, num muro sem `tipo`
    for (key, value) in [
        ("estado", "\"aberta\""),
        ("secreta", "false"),
        ("quem_abre", "\"todos\""),
    ] {
        let want = match key {
            "estado" => MapError::OpeningField("estado"),
            "secreta" => MapError::OpeningField("secreta"),
            _ => MapError::OpeningField("quem_abre"),
        };
        assert_eq!(
            err(&small(4, &raw(&[("tapa", "true"), (key, value)]))),
            want
        );
    }
    // sem `tipo` nem `tapa`, o muro continua pedindo o `tapa`
    assert_eq!(err(&small(4, &raw(&[]))), MapError::MissingField("tapa"));
    // campo que a versão 4 também não tem
    let mut extra = DOOR.to_vec();
    extra.push(("cor", "1"));
    assert_eq!(err(&small(4, &raw(&extra))), MapError::UnknownField("muro"));
    // o teto de chaves: 17 num muro param no leitor
    let many: Vec<(String, &str)> = (0..17).map(|i| (format!("k{i}"), "1")).collect();
    let many: Vec<(&str, &str)> = many.iter().map(|(k, v)| (k.as_str(), *v)).collect();
    assert_eq!(err(&small(4, &raw(&many))), MapError::TooManyFields);
}

#[test]
fn a_map_takes_at_most_200_openings() {
    let one = |i: i32| {
        format!(
            r#"{{"de": [0, {i}], "ate": [9, {i}], "espessura": 2, "tipo": "janela", "estado": "aberta",
            "secreta": false, "quem_abre": "todos"}}"#
        )
    };
    let plain =
        |i: i32| format!(r#"{{"de": [0, {i}], "ate": [9, {i}], "espessura": 2, "tapa": true}}"#);
    let map = |n: i32, extra: i32| {
        let mut walls: Vec<String> = (0..n).map(one).collect();
        walls.extend((n..n + extra).map(plain));
        small(4, &walls.join(", "))
    };
    assert_eq!(read(&map(200, 0)).openings().len(), 200);
    assert_eq!(err(&map(201, 0)), MapError::TooManyOpenings);
    // os muros comuns não contam: 200 aberturas e mais 300 muros passam, e o 201º depois de muros também cai
    assert_eq!(read(&map(200, 300)).walls().len(), 500);
    let mut late: Vec<String> = (0..300).map(plain).collect();
    late.extend((300..501).map(one));
    assert_eq!(err(&small(4, &late.join(", "))), MapError::TooManyOpenings);
    // as secretas contam, e a janela e a porta contam igual
    let secret = |i: i32| {
        format!(
            r#"{{"de": [0, {i}], "ate": [9, {i}], "espessura": 2, "tipo": "porta", "estado": "fechada",
            "secreta": true, "quem_abre": "mestre"}}"#
        )
    };
    let all: Vec<String> = (0..201).map(secret).collect();
    assert_eq!(err(&small(4, &all.join(", "))), MapError::TooManyOpenings);
    assert!(Map::from_json(&small(4, &all[..200].join(", "))).is_ok());
}

#[test]
fn only_a_closed_door_can_be_secret() {
    let secret = |kind, state| opening(kind, state, "true", "mestre");
    assert_eq!(
        err(&small(4, &secret("porta", "aberta"))),
        MapError::SecretOpening
    );
    assert_eq!(
        err(&small(4, &secret("janela", "fechada"))),
        MapError::SecretOpening
    );
    assert_eq!(
        err(&small(4, &secret("janela", "aberta"))),
        MapError::SecretOpening
    );
    let m = read(&small(4, &secret("porta", "fechada")));
    assert!(m.openings().iter().all(|o| o.secret()));
}

#[test]
fn a_door_counts_as_closed_for_the_sight_grid_ceiling() {
    // um muro que não tapa não pesa na grade da visão, mas a mesa pode fechar a porta: o teto vale para a porta
    // como se estivesse fechada. Cada diagonal de 320 m cobre uns 25 mil ids, e o teto é de 2 milhões.
    let big = |walls: &str| {
        format!(
            r#"{{"version": 4, "nome": "m", "fonte": "Centelha", "licenca": "x", "largura": 32767,
            "altura": 32767, "regioes": [], "muros": [{walls}], "beiras": []}}"#
        )
    };
    let door = |i: i32| {
        format!(
            r#"{{"de": [0, {i}], "ate": [32000, {}], "espessura": 0, "tipo": "porta", "estado": "aberta",
            "secreta": false, "quem_abre": "todos"}}"#,
            32000 - i
        )
    };
    let plain = |i: i32| {
        format!(
            r#"{{"de": [0, {i}], "ate": [32000, {}], "espessura": 0, "tapa": false}}"#,
            32000 - i
        )
    };
    let list =
        |n: i32, wall: &dyn Fn(i32) -> String| (0..n).map(wall).collect::<Vec<_>>().join(", ");
    assert!(Map::from_json(&big(&list(2, &door))).is_ok());
    let over = (1..400)
        .find(|&n| Map::from_json(&big(&list(n, &door))).is_err())
        .unwrap_or_else(|| bad("o teto não apareceu"));
    assert_eq!(err(&big(&list(over, &door))), MapError::OutOfRange);
    // a mesma quantidade de muros que não tapam passa, e uma a menos de portas também
    assert!(Map::from_json(&big(&list(over, &plain))).is_ok());
    assert!(Map::from_json(&big(&list(over - 1, &door))).is_ok());
}

// ---------------------------------------------------------------------------------------------------------------
// A versão dos jogadores (CB12).

/// Um mapa com os três tipos: uma porta secreta (a de índice 1), uma porta que todos veem e uma janela.
const FIRST: &str = r#"{"de": [0, 500], "ate": [400, 500], "espessura": 20, "tapa": true}"#;

fn mixed() -> String {
    small(
        4,
        &format!(
            r#"{FIRST}, {},
            {{"de": [600, 500], "ate": [1000, 500], "espessura": 20, "tapa": true, "topo": 250}}, {}, {}"#,
            opening("porta", "fechada", "true", "mestre"),
            opening("porta", "aberta", "false", "todos").replace("500", "700"),
            opening("janela", "fechada", "false", "mestre").replace("500", "300"),
        ),
    )
}

/// O mesmo mapa com a porta secreta já escrita como um muro comum, junto com o pedaço da esquerda (o da direita
/// tem outro topo e não se junta): o que o navegador deve receber.
fn mixed_plain() -> String {
    mixed().replacen(
        &format!("{FIRST}, {}", opening("porta", "fechada", "true", "mestre")),
        r#"{"de": [0, 500], "ate": [600, 500], "espessura": 20, "tapa": true}"#,
        1,
    )
}

fn wall(a: (i32, i32), b: (i32, i32), t: i32) -> Wall {
    Wall::new(p(a.0, a.1), p(b.0, b.1), t).unwrap_or_else(|_| bad("muro"))
}

#[test]
fn the_players_map_has_the_secret_door_as_a_plain_wall() {
    let m = read(&mixed());
    assert_eq!(m.openings().len(), 3);
    let (players, origin) = m.for_players_with_origin();
    assert_eq!(players, m.for_players());
    // a secreta juntou-se ao pedaço da esquerda: 5 muros viraram 4, e a lista diz de onde cada um veio
    assert_eq!(origin, vec![vec![0, 1], vec![2], vec![3], vec![4]]);
    assert_eq!(players.walls().len(), 4);
    assert_eq!(
        players.walls().first(),
        Some(&wall((0, 500), (600, 500), 20))
    );
    assert_eq!(players.hides(), [true, true, false, false]);
    // só a lista das aberturas perde a secreta, e as outras seguem os muros novos
    assert_eq!(
        players
            .openings()
            .iter()
            .map(|o| o.wall())
            .collect::<Vec<_>>(),
        [2, 3]
    );
    assert!(players.openings().iter().all(|o| !o.secret()));
    for o in players.openings() {
        assert_eq!(origin[o.wall()].len(), 1);
    }
    // o muro da porta secreta tapa e barra, como muro (e como a porta fechada do Mestre)
    assert_eq!(players.path_walls().len(), m.path_walls().len() - 1);
    let (n, s) = (p(500, 400), p(500, 600));
    assert!(!walks(&players.path_walls(), n, s));
    assert!(!players.sight().clear(n, s));
    // com a secreta aberta na mesa, o Mestre passa; os jogadores ainda não sabem de nada
    let opened = [(1, DoorState::Open)];
    assert!(walks(&m.path_walls_with(&opened), n, s));
    // a versão dos jogadores lida de volta é a mesma, e a porta que todos veem e a janela seguem lá
    let back = read(&m.players_json());
    assert_eq!(back.walls(), players.walls());
    assert_eq!(back.hides(), players.hides());
    assert_eq!(back.openings(), players.openings());
    assert_eq!(back.openings().len(), 2);
    assert_eq!(
        back.openings().first().map(|o| o.opener()),
        Some(Opener::Everyone)
    );
}

/// A parede reta de 0 a 1.000 em y = 500, cortada nos pontos dados, cada pedaço com a direção e o texto dados.
fn cut_wall(cuts: &[i32], reversed: &[bool], secret: usize) -> String {
    let xs: Vec<i32> = std::iter::once(0)
        .chain(cuts.iter().copied())
        .chain(std::iter::once(1000))
        .collect();
    let pieces: Vec<String> = xs
        .windows(2)
        .enumerate()
        .map(|(i, w)| {
            let (a, b) = if reversed.get(i).copied().unwrap_or(false) {
                (w[1], w[0])
            } else {
                (w[0], w[1])
            };
            if i == secret {
                format!(
                    r#"{{"de": [{a}, 500], "ate": [{b}, 500], "espessura": 20, "tipo": "porta", "estado": "fechada", "secreta": true, "quem_abre": "mestre"}}"#
                )
            } else {
                format!(r#"{{"de": [{a}, 500], "ate": [{b}, 500], "espessura": 20, "tapa": true}}"#)
            }
        })
        .collect();
    small(4, &pieces.join(", "))
}

/// O canário: o JSON dos jogadores não tem nenhuma marca da porta secreta, e é, byte a byte, o JSON do mapa em
/// que a porta já era um muro comum.
#[test]
fn the_canary_the_players_json_does_not_betray_the_secret_door() {
    // só a porta secreta, sem vizinho: o JSON sai sem nenhuma palavra de abertura, e na versão 3
    let only = small(4, &opening("porta", "fechada", "true", "mestre"));
    let json = read(&only).players_json();
    for word in [
        "secreta",
        "secret",
        "quem_abre",
        "estado",
        "tipo",
        "porta",
        "janela",
        "door",
        "mestre",
        "todos",
        "aberta",
        "fechada",
        "id",
    ] {
        assert!(!json.contains(word), "{word} em {json}");
    }
    assert!(json.contains("\"version\":3"), "{json}");
    let plain = small(
        3,
        r#"{"de": [400, 500], "ate": [600, 500], "espessura": 20, "tapa": true}"#,
    );
    assert_eq!(json, read(&plain).to_json());
    // o limite: sem vizinho, a porta fica sozinha, do tamanho dela (o CONTRACTS registra)
    assert!(json.contains(r#"{"de":[400,500],"ate":[600,500],"espessura":20,"tapa":true}"#));
    // com outras aberturas à vista, a versão fica 4 e o muro da secreta é igual ao de um muro comum
    let json = read(&mixed()).players_json();
    assert_eq!(json, read(&mixed_plain()).to_json());
    assert!(!json.contains("\"secreta\":true"));
    assert_eq!(json.matches("\"quem_abre\"").count(), 2);
    assert_eq!(json.matches("\"secreta\"").count(), 2);
    // o do Mestre, sim, a tem
    assert!(read(&mixed()).to_json().contains("\"secreta\":true"));
}

/// O canário da parede: a parede reta com a porta secreta no meio chega aos jogadores como um trecho só, igual
/// à parede sem porta, qualquer que seja a direção em que cada pedaço foi desenhado.
#[test]
fn the_canary_a_straight_wall_with_a_secret_door_arrives_as_one_wall() {
    let whole = |reversed: bool| {
        let (a, b) = if reversed { (1000, 0) } else { (0, 1000) };
        small(
            3,
            &format!(r#"{{"de": [{a}, 500], "ate": [{b}, 500], "espessura": 20, "tapa": true}}"#),
        )
    };
    let plain = read(&whole(false)).to_json();
    assert_eq!(read(&cut_wall(&[400, 600], &[], 1)).players_json(), plain);
    // a porta desenhada ao contrário não aparece: a direção é a do primeiro pedaço que não é porta
    assert_eq!(
        read(&cut_wall(&[400, 600], &[false, true, false], 1)).players_json(),
        plain
    );
    assert_eq!(
        read(&cut_wall(&[400, 600], &[true, true, true], 1)).players_json(),
        read(&whole(true)).to_json()
    );
    // a porta num pedaço da ponta se junta ao vizinho que tem, e o resultado também é a parede inteira
    assert_eq!(read(&cut_wall(&[400], &[], 1)).players_json(), plain);
    assert_eq!(read(&cut_wall(&[400], &[], 0)).players_json(), plain);
    // cada porta junta só os vizinhos dela: a parede de cinco pedaços com a porta no meio fica em três
    let five = read(&cut_wall(&[200, 400, 600, 800], &[], 2));
    let (players, origin) = five.for_players_with_origin();
    assert_eq!(origin, vec![vec![0], vec![1, 2, 3], vec![4]]);
    assert_eq!(players.walls().len(), 3);
    // e uma parede sem porta secreta não é mexida
    let (same, ids) = read(&whole(false)).for_players_with_origin();
    assert_eq!((same.walls().len(), ids), (1, vec![vec![0]]));
}

/// Um muro comum de `y = 500` com os pontos dados, e a porta secreta do mesmo tipo entre dois pontos.
fn flat(x0: i32, x1: i32) -> String {
    format!(r#"{{"de": [{x0}, 500], "ate": [{x1}, 500], "espessura": 20, "tapa": true}}"#)
}

fn secret_door(x0: i32, x1: i32) -> String {
    opening("porta", "fechada", "true", "mestre")
        .replace("[400, 500]", &format!("[{x0}, 500]"))
        .replace("[600, 500]", &format!("[{x1}, 500]"))
}

/// Os casos da junção: duas portas secretas seguidas, o canto e o T, a porta à vista
/// ao lado, e três muros na mesma ponta (vale a ordem do arquivo).
#[test]
fn the_join_handles_chains_corners_public_doors_and_ties() {
    // duas portas secretas seguidas entre dois muros: um trecho só, igual à parede sem porta
    let chain = read(&small(
        4,
        &format!(
            "{}, {}, {}, {}",
            flat(0, 300),
            secret_door(300, 500),
            secret_door(500, 700),
            flat(700, 1000)
        ),
    ));
    let (players, origin) = chain.for_players_with_origin();
    assert_eq!(origin, vec![vec![0, 1, 2, 3]]);
    assert_eq!(players.walls(), [wall((0, 500), (1000, 500), 20)]);
    assert_eq!(
        chain.players_json(),
        read(&small(3, &flat(0, 1000))).to_json()
    );
    // o canto e o T: o muro que encosta em ângulo não se junta; o da mesma reta, sim, em qualquer ordem
    let up = r#"{"de": [400, 500], "ate": [400, 800], "espessura": 20, "tapa": true}"#;
    let down = r#"{"de": [400, 100], "ate": [400, 500], "espessura": 20, "tapa": true}"#;
    for order in [
        format!("{up}, {}, {}", flat(0, 400), secret_door(400, 600)),
        format!("{}, {up}, {}", flat(0, 400), secret_door(400, 600)),
        format!("{}, {}, {up}", flat(0, 400), secret_door(400, 600)),
        format!("{up}, {down}, {}", secret_door(400, 600)),
    ] {
        let m = read(&small(4, &order));
        let (players, origin) = m.for_players_with_origin();
        let joined = origin.iter().filter(|g| g.len() > 1).count();
        let has_flat = order.contains(&flat(0, 400));
        assert_eq!(joined, usize::from(has_flat), "{order}");
        assert_eq!(
            players.walls().len(),
            m.walls().len() - usize::from(has_flat),
            "{order}"
        );
        // o muro em ângulo segue lá, inteiro
        assert!(players.walls().contains(&wall((400, 500), (400, 800), 20)) || !order.contains(up));
    }
    // a porta à vista ao lado (fechada, com tudo igual) nunca entra: perderia o tipo e o estado
    let public = opening("porta", "fechada", "false", "todos")
        .replace("[400, 500]", "[0, 500]")
        .replace("[600, 500]", "[400, 500]");
    let m = read(&small(4, &format!("{public}, {}", secret_door(400, 600))));
    let (players, origin) = m.for_players_with_origin();
    assert_eq!(origin, vec![vec![0], vec![1]]);
    assert_eq!(players.openings().len(), 1);
    // três muros na mesma ponta: o primeiro do arquivo se junta, e o outro fica como está
    for (first, second, joined_from) in [((0, 400), (100, 400), 0), ((100, 400), (0, 400), 100)] {
        let m = read(&small(
            4,
            &format!(
                "{}, {}, {}",
                flat(first.0, first.1),
                flat(second.0, second.1),
                secret_door(400, 600)
            ),
        ));
        let (players, origin) = m.for_players_with_origin();
        assert_eq!(origin, vec![vec![0, 2], vec![1]]);
        assert_eq!(players.walls()[0], wall((joined_from, 500), (600, 500), 20));
        assert_eq!(players.walls()[1], m.walls()[1]);
    }
}

/// Quem não serve de vizinho (outra espessura, outra altura, ou fora da reta) fica como está, e a porta fica
/// sozinha: é o limite que o CONTRACTS registra. O vizinho igual que não tapa é recusado na leitura (abaixo).
#[test]
fn a_neighbour_that_does_not_match_is_not_joined() {
    let door = opening("porta", "fechada", "true", "mestre");
    let left = |extra: &str| {
        format!(r#"{{"de": [0, 500], "ate": [400, 500], "espessura": 20, "tapa": true{extra}}}"#)
    };
    for (what, bad_left) in [
        ("espessura", left("").replace("20", "30")),
        ("topo", left(r#", "topo": 200"#)),
        ("base", left(r#", "base": 5"#)),
        ("reta", left("").replace("[400, 500]", "[400, 501]")),
        ("longe", left("").replace("[400, 500]", "[399, 500]")),
    ] {
        let m = read(&small(4, &format!("{bad_left}, {door}")));
        let (players, origin) = m.for_players_with_origin();
        assert_eq!(origin, vec![vec![0], vec![1]], "{what}");
        assert_eq!(players.walls().len(), 2, "{what}");
    }
    // a janela ou a porta à vista ao lado não se juntam: são aberturas
    let window = opening("janela", "fechada", "false", "todos")
        .replace("[400, 500]", "[200, 500]")
        .replace("[600, 500]", "[400, 500]");
    let m = read(&small(4, &format!("{window}, {door}")));
    assert_eq!(m.for_players_with_origin().1, vec![vec![0], vec![1]]);
    // dois pedaços do mesmo lado que se sobrepõem à porta não são vizinhos
    let overlap = left("").replace("[400, 500]", "[500, 500]");
    let m = read(&small(4, &format!("{overlap}, {door}")));
    assert_eq!(m.for_players_with_origin().1, vec![vec![0], vec![1]]);
}

/// A porta secreta que continua um muro igual a ela que não tapa é recusada, com o índice do muro dela: na
/// versão dos jogadores ela seria o único pedaço que tapa na parede. Vale dos dois lados e nos dois sentidos.
#[test]
fn a_secret_door_in_a_see_through_wall_is_refused() {
    let door = opening("porta", "fechada", "true", "mestre");
    let left = r#"{"de": [0, 500], "ate": [400, 500], "espessura": 20, "tapa": false}"#;
    let right = r#"{"de": [1000, 500], "ate": [600, 500], "espessura": 20, "tapa": false}"#;
    assert_eq!(
        err(&small(4, &format!("{left}, {door}"))),
        MapError::SecretInSeeThroughWall { wall: 1 }
    );
    assert_eq!(
        err(&small(4, &format!("{door}, {right}"))),
        MapError::SecretInSeeThroughWall { wall: 0 }
    );
    // o outro lado tapa, mas um lado basta para a porta aparecer
    let hiding_left = left.replace("false", "true");
    assert_eq!(
        err(&small(4, &format!("{hiding_left}, {door}, {right}"))),
        MapError::SecretInSeeThroughWall { wall: 1 }
    );
    // dois vidros na mesma ponta da porta, o em L primeiro na lista: o colinear, que vem depois, ainda recusa
    let corner = r#"{"de": [400, 500], "ate": [400, 800], "espessura": 20, "tapa": false}"#;
    assert_eq!(
        err(&small(4, &format!("{corner}, {left}, {door}"))),
        MapError::SecretInSeeThroughWall { wall: 2 }
    );
    read(&small(4, &format!("{corner}, {hiding_left}, {door}")));
    assert_eq!(
        MapError::SecretInSeeThroughWall { wall: 1 }.to_string(),
        "a porta secreta do muro 1 continua um muro com tapa: false, e se veria na versão dos jogadores"
    );
    // a mureta com altura também conta, quando a porta tem a mesma altura
    let low = |s: &str| {
        s.replace(
            r#""espessura": 20"#,
            r#""espessura": 20, "base": 0, "topo": 100"#,
        )
    };
    assert_eq!(
        err(&small(4, &format!("{}, {}", low(left), low(&door)))),
        MapError::SecretInSeeThroughWall { wall: 1 }
    );
    // passam: a porta à vista, a janela, o vizinho de outra forma (o limite do CONTRACTS) e o que não encosta
    let seen = opening("porta", "fechada", "false", "todos");
    read(&small(4, &format!("{left}, {seen}")));
    let window = opening("janela", "fechada", "false", "todos");
    read(&small(4, &format!("{left}, {window}")));
    // com uma porta secreta bem posta em outra parede, a porta à vista ao lado do muro que não tapa segue passando
    let elsewhere = door.replace("500]", "900]");
    let hiding_elsewhere = r#"{"de": [0, 900], "ate": [400, 900], "espessura": 20, "tapa": true}"#;
    read(&small(
        4,
        &format!("{hiding_elsewhere}, {elsewhere}, {left}, {seen}"),
    ));
    for other in [
        left.replace("20,", "30,"),
        left.replace(r#""espessura": 20"#, r#""espessura": 20, "topo": 200"#),
        left.replace("[400, 500]", "[400, 501]"),
        left.replace("[400, 500]", "[399, 500]"),
        // encosta na ponta da porta, mas volta por cima dela, ou faz canto (em L)
        left.replace("[0, 500]", "[500, 500]"),
        left.replace("[0, 500]", "[400, 800]"),
    ] {
        read(&small(4, &format!("{other}, {door}")));
    }
    // a porta secreta entre muros que não tapam, mas separada deles por pedaços que tapam, passa
    let hiding_mid = r#"{"de": [300, 500], "ate": [400, 500], "espessura": 20, "tapa": true}"#;
    let open_far = r#"{"de": [0, 500], "ate": [300, 500], "espessura": 20, "tapa": false}"#;
    read(&small(4, &format!("{open_far}, {hiding_mid}, {door}")));
}

#[test]
fn the_master_json_reads_back_the_same_map() {
    for text in [mixed(), mixed_plain(), ROOM_V3.to_owned()] {
        let m = read(&text);
        assert_eq!(read(&m.to_json()), m);
    }
    // texto com aspas, barra, controle e acentos passa pela escrita
    let m = read(&small(1, "").replace("\"nome\": \"m\"", r#""nome": "a\"b\\c\n\u0001é😀""#));
    assert_eq!(m.name(), "a\"b\\c\n\u{1}é😀");
    assert_eq!(read(&m.to_json()), m);
}

// ---------------------------------------------------------------------------------------------------------------
// Propriedades.

/// Um muro sorteado: comum (tapa ou não), porta (estado, secreta, quem abre) ou janela.
#[derive(Debug, Clone, Copy)]
enum Piece {
    Plain(bool),
    Door { open: bool, secret: bool, all: bool },
    Window { open: bool, all: bool },
}

fn piece(secrets: bool) -> impl Strategy<Value = Piece> {
    prop_oneof![
        any::<bool>().prop_map(Piece::Plain),
        (any::<bool>(), any::<bool>(), any::<bool>()).prop_map(move |(open, secret, all)| {
            // a secreta começa fechada; sem segredos, nenhuma é secreta
            let secret = secrets && secret;
            Piece::Door {
                open: open && !secret,
                secret,
                all,
            }
        }),
        (any::<bool>(), any::<bool>()).prop_map(|(open, all)| Piece::Window { open, all }),
    ]
}

type Drawn = Vec<(Piece, (i32, i32), (i32, i32), i32, Option<i32>)>;

fn drawn(secrets: bool) -> impl Strategy<Value = Drawn> {
    let pt = (0..=1000_i32, 0..=1000_i32);
    prop::collection::vec(
        (
            piece(secrets),
            pt.clone(),
            pt,
            0..=60_i32,
            prop::option::of(-50..=300_i32),
        ),
        0..10,
    )
}

fn text_of(walls: &Drawn) -> String {
    let list: Vec<String> = walls
        .iter()
        .filter(|(_, a, b, _, _)| a != b)
        .map(|&(piece, (ax, ay), (bx, by), t, top)| {
            let kind = match piece {
                Piece::Plain(hide) => format!("\"tapa\": {hide}"),
                Piece::Door { open, secret, all } => format!(
                    "\"tipo\": \"porta\", \"estado\": \"{}\", \"secreta\": {secret}, \"quem_abre\": \"{}\"",
                    if open { "aberta" } else { "fechada" },
                    if all { "todos" } else { "mestre" }
                ),
                Piece::Window { open, all } => format!(
                    "\"tipo\": \"janela\", \"estado\": \"{}\", \"secreta\": false, \"quem_abre\": \"{}\"",
                    if open { "aberta" } else { "fechada" },
                    if all { "todos" } else { "mestre" }
                ),
            };
            let top = top.map_or(String::new(), |z| format!(", \"topo\": {z}"));
            format!(
                "{{\"de\": [{ax}, {ay}], \"ate\": [{bx}, {by}], \"espessura\": {t}, {kind}{top}}}"
            )
        })
        .collect();
    small(4, &list.join(", "))
}

/// Segmentos de prova para a visão e o caminho.
const PROBES: [((i32, i32), (i32, i32)); 5] = [
    ((10, 10), (990, 990)),
    ((500, 10), (500, 990)),
    ((10, 500), (990, 500)),
    ((250, 100), (250, 900)),
    ((750, 900), (750, 100)),
];

proptest! {
    // um mapa escrito pelo motor volta igual
    #[test]
    fn a_written_map_reads_back(walls in drawn(true)) {
        let Some(m) = read_unless_see_through(&text_of(&walls)) else {
            return Ok(());
        };
        prop_assert_eq!(read(&m.to_json()), m);
    }

    // sem porta secreta, a versão dos jogadores é o próprio mapa, e o texto dela lê de volta o mesmo mapa
    #[test]
    fn without_secrets_the_players_map_is_the_map(walls in drawn(false)) {
        let m = read(&text_of(&walls));
        prop_assert_eq!(m.for_players(), m.clone());
        let back = read(&m.players_json());
        prop_assert_eq!(back.walls(), m.walls());
        prop_assert_eq!(back.hides(), m.hides());
        prop_assert_eq!(back.openings(), m.openings());
        prop_assert_eq!(back.regions(), m.regions());
    }

    // com segredos: a dos jogadores não tem nenhuma secreta, cada muro dela diz de onde veio, e o caminho e a
    // visão iniciais são os mesmos; vale uma vez só (`for_players` da dos jogadores é ela mesma)
    #[test]
    fn the_players_map_has_no_secret_and_the_same_walls(walls in drawn(true)) {
        let Some(m) = read_unless_see_through(&text_of(&walls)) else {
            return Ok(());
        };
        let (players, origin) = m.for_players_with_origin();
        prop_assert!(players.openings().iter().all(|o| !o.secret()));
        let visible: Vec<_> = m.openings().iter().filter(|o| !o.secret()).collect();
        prop_assert_eq!(players.openings().len(), visible.len());
        // a lista de origem é uma partição dos muros do Mestre, e a porta à vista aponta para o muro dela
        prop_assert_eq!(origin.len(), players.walls().len());
        let mut all: Vec<usize> = origin.iter().flatten().copied().collect();
        all.sort_unstable();
        prop_assert_eq!(all, (0..m.walls().len()).collect::<Vec<_>>());
        for (po, mo) in players.openings().iter().zip(&visible) {
            prop_assert_eq!(origin[po.wall()].clone(), vec![mo.wall()]);
            prop_assert_eq!((po.kind(), po.initial(), po.opener()), (mo.kind(), mo.initial(), mo.opener()));
            prop_assert_eq!(players.walls()[po.wall()], m.walls()[mo.wall()]);
        }
        for (j, from) in origin.iter().enumerate() {
            prop_assert_eq!(players.hides()[j], m.hides()[from[0]]);
            prop_assert_eq!(players.walls()[j].thickness(), m.walls()[from[0]].thickness());
        }
        for (a, b) in PROBES {
            let (a, b) = (p(a.0, a.1), p(b.0, b.1));
            prop_assert_eq!(players.sight().clear(a, b), m.sight().clear(a, b));
            prop_assert_eq!(walks(&players.path_walls(), a, b), walks(&m.path_walls(), a, b));
        }
        prop_assert_eq!(players.for_players(), players.clone());
        // o texto: nenhuma marca de segredo, e a mesma quantidade de aberturas à vista
        let json = m.players_json();
        prop_assert!(!json.contains("\"secreta\":true"));
        prop_assert_eq!(json.matches("\"tipo\"").count(), players.openings().len());
    }

    // a parede reta cortada em pedaços, com a porta secreta num deles: chega aos jogadores como o modelo diz,
    // com a porta junta dos vizinhos, e a porta sozinha só quando não tem vizinho
    #[test]
    fn a_cut_wall_arrives_without_the_door_piece(
        cuts in prop::collection::btree_set(1..1000_i32, 0..5),
        reversed in prop::collection::vec(any::<bool>(), 6),
        pick in 0..6_usize,
    ) {
        let cuts: Vec<i32> = cuts.into_iter().collect();
        let n = cuts.len() + 1;
        let s = pick % n;
        let m = read(&cut_wall(&cuts, &reversed, s));
        // o modelo: os vizinhos imediatos da porta se juntam a ela
        let xs: Vec<i32> = std::iter::once(0).chain(cuts.iter().copied()).chain(std::iter::once(1000)).collect();
        let (g0, g1) = (s.saturating_sub(1), (s + 1).min(n - 1));
        let lead = if g0 < s { g0 } else { g1.max(s) };
        let lead = if lead == s && g1 > s { g1 } else { lead };
        let piece = |i: usize| {
            let (a, b) = (xs[i], xs[i + 1]);
            if reversed[i] { (b, a) } else { (a, b) }
        };
        let mut want: Vec<(i32, i32)> = (0..g0).map(piece).collect();
        let (lo, hi) = (xs[g0], xs[g1 + 1]);
        want.push(if lead == s && g0 == g1 { piece(s) } else if reversed[lead] { (hi, lo) } else { (lo, hi) });
        want.extend((g1 + 1..n).map(piece));
        let plain = want
            .iter()
            .map(|&(a, b)| format!(r#"{{"de": [{a}, 500], "ate": [{b}, 500], "espessura": 20, "tapa": true}}"#))
            .collect::<Vec<_>>()
            .join(", ");
        prop_assert_eq!(m.players_json(), read(&small(3, &plain)).to_json());
    }

    // o que uma abertura barra depende só do tipo e do estado dado, e os pares de quem chama mandam
    #[test]
    fn the_states_decide_what_bars(
        walls in drawn(true),
        states in prop::collection::vec((0..12_usize, any::<bool>()), 0..6),
    ) {
        let m = read(&text_of(&walls));
        let states: Vec<(usize, DoorState)> = states
            .into_iter()
            .map(|(i, open)| (i, if open { DoorState::Open } else { DoorState::Closed }))
            .collect();
        // o que se espera, muro a muro: o último par do índice, ou o inicial
        let state_of = |i: usize, initial: DoorState| {
            states.iter().rev().find(|&&(k, _)| k == i).map_or(initial, |&(_, s)| s)
        };
        let mut want_bars = Vec::new();
        let mut want_hides = Vec::new();
        for (i, w) in m.walls().iter().enumerate() {
            let (bars, hides) = match m.openings().iter().find(|o| o.wall() == i) {
                Some(o) => match (o.kind(), state_of(i, o.initial())) {
                    (OpeningKind::Door, DoorState::Open) => (false, false),
                    (OpeningKind::Door, DoorState::Closed) => (true, true),
                    (OpeningKind::Window, _) => (true, false),
                },
                None => (true, m.hides().get(i).copied().unwrap_or(true)),
            };
            if bars {
                want_bars.push(*w);
            }
            want_hides.push(hides);
        }
        let mut got = m.path_walls_with(&states);
        let border = got.split_off(want_bars.len() + m.edges().len());
        prop_assert_eq!(border.len(), 4);
        want_bars.extend_from_slice(m.edges());
        prop_assert_eq!(got, want_bars);
        // a visão: a mesma de um mapa montado só com os muros que tapam
        let hiding: Vec<Wall> = m
            .walls()
            .iter()
            .zip(&want_hides)
            .filter(|&(_, &h)| h)
            .map(|(w, _)| *w)
            .collect();
        let sight = centelha_grid::sight::Sight::new(&hiding);
        let seen = m.sight_with(&states);
        for (a, b) in PROBES {
            prop_assert_eq!(
                seen.clear(p(a.0, a.1), p(b.0, b.1)),
                sight.clear(p(a.0, a.1), p(b.0, b.1))
            );
        }
        // sem estado nenhum, ou com os iniciais, é o `path_walls`
        let initial: Vec<(usize, DoorState)> =
            m.openings().iter().map(|o| (o.wall(), o.initial())).collect();
        prop_assert_eq!(m.path_walls_with(&initial), m.path_walls());
    }

    // bytes quaisquer na lista de muros da versão 4 nunca derrubam o leitor
    #[test]
    fn a_damaged_v4_map_never_panics(walls in drawn(true), at in 0..400_usize, cut in 0..30_usize, junk in "[\\[\\]{}\",:0-9a-z. -]{0,12}") {
        let text = text_of(&walls);
        let (a, b) = (at.min(text.len()), (at + cut).min(text.len()));
        if let (Some(head), Some(tail)) = (text.get(..a), text.get(b..)) {
            let _ = Map::from_json(&format!("{head}{junk}{tail}"));
        }
    }
}
