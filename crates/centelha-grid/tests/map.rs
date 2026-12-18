//! O `mapa.json` (ADR 0015, item 8): o mapa de teste do repositório, um teste por erro da leitura estrita, e as
//! propriedades: bytes quaisquer nunca derrubam o leitor, e um mapa escrito volta igual.

use centelha_grid::ground::Slope;
use centelha_grid::map::{DoorState, MAX_BYTES, Map, MapError, Opener, OpeningKind, RegionKind};
use centelha_grid::path::{Wall, check_path};
use centelha_grid::sight::{MAX_CELL_IDS, Sight, cell_ids};
use centelha_grid::{GridError, Point};
use proptest::prelude::*;

#[allow(clippy::panic)]
fn bad<T>(what: &str) -> T {
    panic!("valor de teste inválido: {what}")
}

fn p(x: i32, y: i32) -> Point {
    Point::new(x, y).unwrap_or_else(|_| bad("ponto"))
}

fn wall(a: (i32, i32), b: (i32, i32), t: i32) -> Wall {
    Wall::new(p(a.0, a.1), p(b.0, b.1), t).unwrap_or_else(|_| bad("muro"))
}

const ROOM: &str = include_str!("../maps/sala-de-teste/mapa-v1.json");

/// A sala na versão 3 (G009), guardada como era: a sala de hoje é a v4, com a porta, a janela e a secreta.
const ROOM_V3: &str = include_str!("../maps/sala-de-teste/mapa-v3.json");
/// A sala de hoje (versão 4): a v3 com a porta aberta no vão, a janela no muro 2 e a porta secreta no muro 0.
const ROOM_V4: &str = include_str!("../maps/sala-de-teste/mapa.json");

/// Um mapa mínimo de 10 × 10 m, com as três listas dadas.
fn small(regions: &str, walls: &str, edges: &str) -> String {
    format!(
        r#"{{"version": 1, "nome": "m", "fonte": "Centelha", "licenca": "x", "largura": 1000, "altura": 1000,
        "regioes": [{regions}], "muros": [{walls}], "beiras": [{edges}]}}"#
    )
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

/// O mapa v3 da sala: os quatro pisos com altura, os nove muros (a mureta com topo, a viga com base) e o chão
/// em três pontos. Uma mudança no arquivo da sala aparece aqui, e não só na P2 da página.
#[test]
fn the_v3_test_room_brings_its_heights() {
    let m = read(ROOM_V3);
    assert_eq!(m.version(), 3);
    let g = m.ground();
    let ramp = |from: (i32, i32), to: (i32, i32)| Slope::Ramp {
        from: p(from.0, from.1),
        z_from: 0,
        to: p(to.0, to.1),
        z_to: 100,
    };
    let slopes: Vec<Slope> = g.levels().iter().map(|l| l.slope()).collect();
    assert_eq!(
        slopes,
        vec![
            Slope::Flat(300),
            ramp((1800, 800), (1800, 1000)),
            ramp((1200, 1425), (1600, 1425)),
            Slope::Flat(100),
        ]
    );
    assert_eq!(m.walls().len(), 9);
    let heights: Vec<_> = m.walls().iter().map(|w| w.heights()).collect();
    let mut want = vec![None; 7];
    want.extend([Some((i32::MIN, 100)), Some((200, i32::MAX))]);
    assert_eq!(heights, want);
    assert_eq!(g.floor_at(p(1400, 1425)), 50);
    assert_eq!(g.floor_at(p(1900, 1200)), 100);
    assert_eq!(g.floor_at(p(1600, 200)), 300);
}

/// A sala v4: a v3 com a porta aberta no vão de 800 a 1000, a janela no lugar do muro 2 (que barrava sem tapar) e
/// a porta secreta de 300 a 400 dentro do muro 0, partido em 0 e 11. Nos estados iniciais, o caminho e a visão
/// são os da v3; a versão dos jogadores junta o muro 0 de volta, sem pista da secreta.
#[test]
fn the_v4_test_room_is_the_v3_with_doors() {
    let v3 = read(ROOM_V3);
    let v4 = read(ROOM_V4);
    assert_eq!(v4.version(), 4);
    assert_eq!(v4.walls().len(), 12);
    // as aberturas: (muro, tipo, estado inicial, secreta, quem abre)
    let openings: Vec<_> = v4
        .openings()
        .iter()
        .map(|o| (o.wall(), o.kind(), o.initial(), o.secret(), o.opener()))
        .collect();
    assert_eq!(
        openings,
        vec![
            (
                2,
                OpeningKind::Window,
                DoorState::Closed,
                false,
                Opener::Everyone
            ),
            (
                9,
                OpeningKind::Door,
                DoorState::Open,
                false,
                Opener::Everyone
            ),
            (
                10,
                OpeningKind::Door,
                DoorState::Closed,
                true,
                Opener::Master
            ),
        ]
    );
    // os muros de 1 a 8 não mudaram; o 0 virou 0 + 10 + 11, e o 9 tapa o vão
    assert_eq!(v4.walls()[1..9], v3.walls()[1..9]);
    assert_eq!(v4.walls()[0], wall((0, 700), (300, 700), 20));
    assert_eq!(v4.walls()[9], wall((800, 700), (1000, 700), 20));
    assert_eq!(v4.walls()[10], wall((300, 700), (400, 700), 20));
    assert_eq!(v4.walls()[11], wall((400, 700), (800, 700), 20));
    assert_eq!(v4.edges(), v3.edges());
    assert_eq!(v4.regions(), v3.regions());

    // o caminho e a visão, nos estados iniciais, iguais aos da v3: pelo vão, pela janela, pela secreta, pelo
    // resto do muro 0 e pelo muro 1
    let pairs = [
        (p(900, 500), p(900, 900)),
        (p(1550, 500), p(1550, 900)),
        (p(350, 500), p(350, 900)),
        (p(150, 500), p(150, 900)),
        (p(600, 500), p(600, 900)),
        (p(1200, 500), p(1200, 900)),
        (p(100, 690), p(1900, 690)),
    ];
    let walls = |m: &Map, st: &[(usize, DoorState)]| m.path_walls_with(st);
    let go = |w: &[Wall], m: &Map, (a, b): (Point, Point)| {
        check_path(25, &[a, b], w, &[], &m.difficult()).is_ok()
    };
    let (w3, w4) = (v3.path_walls(), walls(&v4, &[]));
    let (s3, s4) = (v3.sight(), v4.sight());
    for pair in pairs {
        assert_eq!(go(&w4, &v4, pair), go(&w3, &v3, pair), "caminho {pair:?}");
        assert_eq!(
            s4.clear(pair.0, pair.1),
            s3.clear(pair.0, pair.1),
            "visão {pair:?}"
        );
    }
    assert!(go(&w4, &v4, pairs[0]) && s4.clear(pairs[0].0, pairs[0].1));
    assert!(!go(&w4, &v4, pairs[1]) && s4.clear(pairs[1].0, pairs[1].1));
    assert!(!go(&w4, &v4, pairs[2]) && !s4.clear(pairs[2].0, pairs[2].1));

    // a porta 9 fechada barra e tapa; a secreta aberta pelo Mestre deixa passar e ver
    let closed = [(9, DoorState::Closed)];
    assert!(!go(&walls(&v4, &closed), &v4, pairs[0]));
    assert!(!v4.sight_with(&closed).clear(pairs[0].0, pairs[0].1));
    let secret = [(10, DoorState::Open)];
    assert!(go(&walls(&v4, &secret), &v4, pairs[2]));
    assert!(v4.sight_with(&secret).clear(pairs[2].0, pairs[2].1));
}

/// A versão dos jogadores da sala v4: o muro 0 inteiro, como na v3, e as outras aberturas na mesma ordem.
#[test]
fn the_v4_test_room_for_players_hides_the_secret_door() {
    let v3 = read(ROOM_V3);
    let v4 = read(ROOM_V4);
    let (players, origin) = v4.for_players_with_origin();
    assert_eq!(players.walls().len(), 10);
    assert_eq!(players.walls()[..9], v3.walls()[..]);
    assert_eq!(players.walls()[9], wall((800, 700), (1000, 700), 20));
    assert_eq!(players.hides()[..9], v3.hides()[..]);
    assert_eq!(origin[0], vec![0, 10, 11]);
    assert_eq!(origin[9], vec![9]);
    let kept: Vec<_> = players
        .openings()
        .iter()
        .map(|o| (o.wall(), o.secret()))
        .collect();
    assert_eq!(kept, vec![(2, false), (9, false)]);
    assert!(!players.players_json().contains("secreta\": true"));
    assert_eq!(read(&v4.players_json()), players);
    assert_eq!(read(&v4.to_json()), v4);

    // revelada, a secreta aparece para os jogadores, e o mapa não esconde mais nada
    let shown = v4.reveal(10);
    assert_eq!(shown.walls(), v4.walls());
    assert_eq!(shown.for_players(), shown);
    assert_eq!(
        shown.for_players().walls()[10],
        wall((300, 700), (400, 700), 20)
    );
    // revelar o que não é porta secreta não muda nada
    for i in [0, 2, 9, 11, 99] {
        assert_eq!(v4.reveal(i), v4, "{i}");
    }
}

#[test]
fn the_test_room_reads() {
    let m = read(ROOM);
    assert_eq!(
        (m.name(), m.source(), m.license()),
        ("Sala de teste", "Centelha", "a definir pelo autor")
    );
    assert_eq!((m.width(), m.height()), (2000, 1500));
    assert_eq!(m.regions().len(), 3);
    assert_eq!(m.regions()[0].kind(), RegionKind::Floor);
    assert_eq!(m.difficult().len(), 2);
    assert_eq!(m.walls().len(), 7);
    assert_eq!(m.walls()[0], wall((0, 700), (800, 700), 20));
    assert_eq!(m.hides(), [true, true, false, true, true, true, true]);
    assert_eq!(
        m.edges(),
        [
            wall((1450, 0), (1450, 350), 0),
            wall((1450, 350), (1800, 350), 0)
        ]
    );
    // os muros, as beiras e a borda de quatro lados barram o caminho
    assert_eq!(m.path_walls().len(), 7 + 2 + 4);
}

#[test]
fn the_test_room_bars_and_hides() {
    let m = read(ROOM);
    let walls = m.path_walls();
    let go = |a: Point, b: Point| check_path(25, &[a, b], &walls, &[], &m.difficult());
    // pela porta (de 800 a 1000 cm, menos a meia espessura) passa; pelo muro, não
    assert!(go(p(900, 500), p(900, 900)).is_ok());
    assert!(go(p(500, 500), p(500, 900)).is_err());
    // a janela barra, mas não tapa
    assert!(go(p(1550, 500), p(1550, 900)).is_err());
    let s = m.sight();
    assert!(s.clear(p(1550, 500), p(1550, 900)), "pela janela se vê");
    assert!(!s.clear(p(500, 500), p(500, 900)), "o muro tapa");
    // a beira barra o caminho, mas não tapa a visão sem altura
    assert!(go(p(1600, 200), p(1600, 500)).is_err());
    assert!(s.clear(p(1600, 200), p(1600, 500)));
    // a borda barra: ninguém sai do mapa
    assert!(go(p(100, 1400), p(100, 1490)).is_err());
    // o lamaçal custa em dobro só dentro
    let mud = go(p(1000, 1100), p(1100, 1100)).unwrap_or_else(|_| bad("lama"));
    assert_eq!(mud, 200_000);
}

#[test]
fn a_small_map_reads_with_escapes() {
    let m = read(&small("", "", "").replace("\"m\"", "\"Sala \\u00e7\\n\""));
    assert_eq!(m.name(), "Sala ç\n");
    assert!(m.walls().is_empty() && m.regions().is_empty() && m.edges().is_empty());
}

#[test]
fn not_json() {
    assert!(matches!(err("{\"version\": 1,"), MapError::Syntax { .. }));
    assert!(matches!(
        err(&format!("{} x", small("", "", ""))),
        MapError::Syntax { .. }
    ));
}

#[test]
fn too_large() {
    let pad = " ".repeat(MAX_BYTES);
    assert_eq!(
        err(&format!("{}{pad}", small("", "", ""))),
        MapError::TooLarge
    );
}

#[test]
fn too_deep() {
    let deep = format!("{}{}", "[".repeat(20), "]".repeat(20));
    assert_eq!(
        err(&small("", "", "").replace("\"x\"", &deep)),
        MapError::TooDeep
    );
}

#[test]
fn not_integer() {
    assert_eq!(
        err(&small("", "", "").replace("1000,", "1000.0,")),
        MapError::NotInteger
    );
    assert_eq!(
        err(&small("", "", "").replace("1000,", "1e3,")),
        MapError::NotInteger
    );
}

#[test]
fn duplicate_field() {
    assert_eq!(
        err(&small("", "", "").replace("\"nome\"", "\"fonte\": \"a\", \"nome\"")),
        MapError::DuplicateField
    );
}

#[test]
fn unknown_field() {
    assert_eq!(
        err(&small("", "", "").replace("\"nome\"", "\"cor\": 1, \"nome\"")),
        MapError::UnknownField("mapa")
    );
    let w = r#"{"de": [0, 0], "ate": [10, 0], "espessura": 20, "tapa": true, "porta": false}"#;
    assert_eq!(err(&small("", w, "")), MapError::UnknownField("muro"));
    assert_eq!(
        err(&small(
            "",
            "",
            r#"{"de": [0, 0], "ate": [10, 0], "espessura": 0}"#
        )),
        MapError::UnknownField("beira")
    );
    let r = r#"{"tipo": "piso", "pontos": [[0, 0], [10, 0], [0, 10]], "cor": 1}"#;
    assert_eq!(err(&small(r, "", "")), MapError::UnknownField("regiao"));
    // a mensagem diz onde
    assert_eq!(
        MapError::UnknownField("muro").to_string(),
        "campo desconhecido em muro"
    );
}

#[test]
fn missing_field() {
    assert_eq!(
        err(&small("", "", "").replace("\"licenca\": \"x\",", "")),
        MapError::MissingField("licenca")
    );
    assert_eq!(
        err(&small("", "", "").replace("\"version\": 1,", "")),
        MapError::MissingField("version")
    );
    assert_eq!(
        err(&small(
            "",
            r#"{"de": [0, 0], "ate": [10, 0], "espessura": 20}"#,
            ""
        )),
        MapError::MissingField("tapa")
    );
    assert_eq!(
        MapError::MissingField("tapa").to_string(),
        "falta o campo tapa"
    );
}

#[test]
fn wrong_type() {
    assert_eq!(err("[]"), MapError::WrongType);
    assert_eq!(
        err(&small("", "", "").replace("\"version\": 1", "\"version\": \"1\"")),
        MapError::WrongType
    );
    assert_eq!(
        err(&small("", "", "").replace("\"largura\": 1000", "\"largura\": \"1000\"")),
        MapError::WrongType
    );
    assert_eq!(
        err(&small(
            "",
            r#"{"de": [0, 0], "ate": [10, 0], "espessura": 20, "tapa": 1}"#,
            ""
        )),
        MapError::WrongType
    );
    assert_eq!(
        err(&small("", "", r#"{"de": [0, 0, 0], "ate": [10, 0]}"#)),
        MapError::WrongType
    );
    assert_eq!(
        err(&small("", "", r#"{"de": [0], "ate": [10, 0]}"#)),
        MapError::WrongType
    );
    assert_eq!(
        err(&small("", "", "").replace("\"muros\": []", "\"muros\": {}")),
        MapError::WrongType
    );
    assert_eq!(
        err(&small(r#"{"tipo": 1, "pontos": []}"#, "", "")),
        MapError::WrongType
    );
}

#[test]
fn version() {
    assert_eq!(
        err(&small("", "", "").replace("\"version\": 1", "\"version\": 5")),
        MapError::Version
    );
    for v in ["0", "-1", "9223372036854775807"] {
        assert_eq!(
            err(&small("", "", "").replace("\"version\": 1", &format!("\"version\": {v}"))),
            MapError::Version
        );
    }
    // a versão vem antes dos outros campos: uma versão nova pode ter campos novos
    assert_eq!(err(r#"{"version": 5, "outro": true}"#), MapError::Version);
}

#[test]
fn out_of_range() {
    let base = small("", "", "");
    assert_eq!(
        err(&base.replace("\"largura\": 1000", "\"largura\": 0")),
        MapError::OutOfRange
    );
    assert_eq!(
        err(&base.replace("\"altura\": 1000", "\"altura\": 32768")),
        MapError::OutOfRange
    );
    // fora do i32 não satura: é erro
    assert_eq!(
        err(&base.replace("\"altura\": 1000", "\"altura\": 4294968296")),
        MapError::OutOfRange
    );
    assert_eq!(
        err(&base.replace("\"altura\": 1000", "\"altura\": 99999999999999999999")),
        MapError::OutOfRange
    );
    // ponto fora do mapa
    assert_eq!(
        err(&small("", "", r#"{"de": [0, 0], "ate": [1001, 0]}"#)),
        MapError::OutOfRange
    );
    assert_eq!(
        err(&small("", "", r#"{"de": [-1, 0], "ate": [10, 0]}"#)),
        MapError::OutOfRange
    );
    // espessura acima de 8.192 e abaixo de 0
    let thick = |t: &str| {
        small(
            "",
            &format!(r#"{{"de": [0, 0], "ate": [10, 0], "espessura": {t}, "tapa": true}}"#),
            "",
        )
    };
    assert_eq!(err(&thick("8193")), MapError::OutOfRange);
    assert_eq!(err(&thick("-1")), MapError::OutOfRange);
    assert!(Map::from_json(&thick("8192")).is_ok());
    // região com vértices demais
    let many: Vec<String> = (0..1025)
        .map(|i| format!("[{}, {}]", i % 1000, i / 1000))
        .collect();
    let r = format!(r#"{{"tipo": "piso", "pontos": [{}]}}"#, many.join(","));
    assert_eq!(err(&small(&r, "", "")), MapError::OutOfRange);
}

#[test]
fn too_many_walls_and_edges_together() {
    // cada lista cabe no limite, mas as duas juntas passam de 100 mil
    let w = vec![r#"{"de":[0,0],"ate":[1,0],"espessura":0,"tapa":true}"#; 50_001].join(",");
    let e = vec![r#"{"de":[0,0],"ate":[1,0]}"#; 50_000].join(",");
    assert_eq!(err(&small("", &w, &e)), MapError::OutOfRange);
    let e = vec![r#"{"de":[0,0],"ate":[1,0]}"#; 49_999].join(",");
    assert_eq!(read(&small("", &w, &e)).path_walls().len(), 100_000 + 4);
}

#[test]
fn empty_text() {
    assert_eq!(
        err(&small("", "", "").replace("\"x\"", "\"  \"")),
        MapError::EmptyText
    );
    assert_eq!(
        err(&small("", "", "").replace("\"Centelha\"", "\"\"")),
        MapError::EmptyText
    );
}

#[test]
fn unknown_kind() {
    let r = r#"{"tipo": "agua", "pontos": [[0, 0], [10, 0], [10, 10]]}"#;
    assert_eq!(err(&small(r, "", "")), MapError::UnknownKind);
}

#[test]
fn degenerate_wall() {
    assert_eq!(
        err(&small(
            "",
            r#"{"de": [5, 5], "ate": [5, 5], "espessura": 20, "tapa": true}"#,
            ""
        )),
        MapError::DegenerateWall
    );
    assert_eq!(
        err(&small("", "", r#"{"de": [5, 5], "ate": [5, 5]}"#)),
        MapError::DegenerateWall
    );
}

#[test]
fn degenerate_region() {
    let region = |pts: &str| small(&format!(r#"{{"tipo": "piso", "pontos": [{pts}]}}"#), "", "");
    assert_eq!(
        err(&region("[0, 0], [10, 0]")),
        MapError::DegenerateRegion,
        "dois vértices"
    );
    assert_eq!(
        err(&region("[0, 0], [10, 0], [10, 0], [10, 10]")),
        MapError::DegenerateRegion,
        "lado zero"
    );
    assert_eq!(
        err(&region("[0, 0], [10, 0], [10, 10], [0, 0]")),
        MapError::DegenerateRegion,
        "fecha repetindo"
    );
    assert_eq!(
        err(&region("[0, 0], [10, 0], [20, 0]")),
        MapError::DegenerateRegion,
        "numa reta"
    );
    assert!(
        Map::from_json(&region("[0, 0], [10, 0], [20, 0], [20, 10]")).is_ok(),
        "três na reta, mas com área"
    );
}

#[test]
fn crossing_region() {
    let region = |pts: &str| small(&format!(r#"{{"tipo": "piso", "pontos": [{pts}]}}"#), "", "");
    assert_eq!(
        err(&region("[0, 0], [20, 10], [20, 0], [0, 20]")),
        MapError::CrossingRegion,
        "laço"
    );
    // um vértice encosta num lado que não é vizinho
    assert_eq!(
        err(&region("[0, 0], [20, 0], [20, 20], [10, 0], [0, 20]")),
        MapError::CrossingRegion,
        "encosta"
    );
    // um lado volta por cima do anterior
    assert_eq!(
        err(&region("[0, 0], [20, 0], [10, 0], [10, 10]")),
        MapError::CrossingRegion,
        "volta"
    );
    assert_eq!(
        err(&region("[10, 0], [20, 0], [0, 0], [10, 10]")),
        MapError::CrossingRegion,
        "volta passando"
    );
    assert_eq!(
        err(&region("[0, 0], [20, 0], [20, 10], [30, 0]")),
        MapError::CrossingRegion,
        "volta no fecho"
    );
}

/// Um mapa sorteado: lado, muros, beiras e retângulos.
type Drawn = (
    i32,
    i32,
    Vec<((i32, i32), (i32, i32), i32, bool)>,
    Vec<((i32, i32), (i32, i32))>,
    Vec<(i32, i32, i32, i32, bool)>,
);

fn drawn() -> impl Strategy<Value = Drawn> {
    (1..=32_767_i32, 1..=32_767_i32).prop_flat_map(|(w, h)| {
        let pt = (0..=w, 0..=h);
        (
            Just(w),
            Just(h),
            prop::collection::vec((pt.clone(), pt.clone(), 0..=8192_i32, any::<bool>()), 0..8),
            prop::collection::vec((pt.clone(), pt.clone()), 0..4),
            prop::collection::vec((0..w, 0..h, 1..=w, 1..=h, any::<bool>()), 0..4),
        )
    })
}

proptest! {
    // bytes quaisquer: o leitor responde Ok ou erro, nunca cai
    #[test]
    fn random_bytes_never_panic(bytes in prop::collection::vec(any::<u8>(), 0..400)) {
        let text = String::from_utf8_lossy(&bytes);
        let _ = Map::from_json(&text);
    }

    // o mapa de teste com um trecho trocado por lixo também nunca derruba o leitor
    #[test]
    fn a_damaged_room_never_panics(at in 0..ROOM.len(), cut in 0..40_usize, junk in "[\\[\\]{}\",:0-9a-z. -]{0,12}") {
        let (a, b) = (at.min(ROOM.len()), (at + cut).min(ROOM.len()));
        if let (Some(head), Some(tail)) = (ROOM.get(..a), ROOM.get(b..)) {
            let _ = Map::from_json(&format!("{head}{junk}{tail}"));
        }
    }

    // a resposta sobre a região não depende de por qual vértice ela começa nem do sentido
    #[test]
    fn a_region_does_not_depend_on_where_it_starts(pts in prop::collection::vec((0..=30_i32, 0..=30_i32), 3..7), shift in 0..7_usize) {
        let list = |v: &[(i32, i32)]| v.iter().map(|(x, y)| format!("[{x}, {y}]")).collect::<Vec<_>>().join(", ");
        let region = |v: &[(i32, i32)]| small(&format!(r#"{{"tipo": "piso", "pontos": [{}]}}"#, list(v)), "", "");
        let base = Map::from_json(&region(&pts)).map(|_| ());
        let mut turned = pts.clone();
        turned.rotate_left(shift % pts.len());
        prop_assert_eq!(Map::from_json(&region(&turned)).map(|_| ()), base);
        let mut back = pts.clone();
        back.reverse();
        prop_assert_eq!(Map::from_json(&region(&back)).map(|_| ()), base);
    }

    // um mapa escrito por fora volta igual pela leitura
    #[test]
    fn a_written_map_reads_back((w, h, walls, edges, rects) in drawn()) {
        let walls: Vec<_> = walls.into_iter().filter(|(a, b, _, _)| a != b).collect();
        let edges: Vec<_> = edges.into_iter().filter(|(a, b)| a != b).collect();
        let rects: Vec<_> = rects.into_iter().map(|(x, y, dx, dy, k)| (x, y, (x + dx).min(w), (y + dy).min(h), k)).filter(|&(x, y, x1, y1, _)| x1 > x && y1 > y).collect();
        let wj: Vec<String> = walls.iter().map(|((ax, ay), (bx, by), t, hide)| format!(r#"{{"tapa": {hide}, "de": [{ax}, {ay}], "espessura": {t}, "ate": [{bx},{by}]}}"#)).collect();
        let ej: Vec<String> = edges.iter().map(|((ax, ay), (bx, by))| format!(r#"{{"de":[{ax},{ay}],"ate":[{bx},{by}]}}"#)).collect();
        let rj: Vec<String> = rects.iter().map(|(x, y, x1, y1, k)| format!(r#"{{"pontos": [[{x},{y}],[{x1},{y}],[{x1},{y1}],[{x},{y1}]], "tipo": "{}"}}"#, if *k { "piso" } else { "terreno-dificil" })).collect();
        let text = format!(
            "{{\n\"beiras\": [{}], \"muros\": [{}], \"regioes\": [{}], \"altura\": {h}, \"largura\": {w},\n\"licenca\": \"x\", \"fonte\": \"Centelha\", \"nome\": \"sorteado\", \"version\": 1\n}}\n",
            ej.join(","), wj.join(","), rj.join(",")
        );
        let m = Map::from_json(&text).unwrap_or_else(|e| bad(&format!("{e}: {text}")));
        prop_assert_eq!((m.width(), m.height()), (w, h));
        let want: Vec<Wall> = walls.iter().map(|&(a, b, t, _)| wall(a, b, t)).collect();
        prop_assert_eq!(m.walls(), want.as_slice());
        let hides: Vec<bool> = walls.iter().map(|w| w.3).collect();
        prop_assert_eq!(m.hides(), hides.as_slice());
        let want: Vec<Wall> = edges.iter().map(|&(a, b)| wall(a, b, 0)).collect();
        prop_assert_eq!(m.edges(), want.as_slice());
        prop_assert_eq!(m.regions().len(), rects.len());
        for (r, &(x, y, x1, y1, k)) in m.regions().iter().zip(&rects) {
            let corners = [p(x, y), p(x1, y), p(x1, y1), p(x, y1)];
            prop_assert_eq!(r.points(), corners.as_slice());
            prop_assert_eq!(r.kind(), if k { RegionKind::Floor } else { RegionKind::Difficult });
        }
    }
}

#[test]
fn too_many_fields_in_one_object() {
    // 16 chaves passam pelo leitor (e caem depois, por não serem do formato); 17 param no leitor
    let keys = |n: usize| {
        let mut list = vec!["\"version\": 1".to_owned()];
        list.extend((1..n).map(|i| format!("\"k{i}\": 1")));
        format!("{{{}}}", list.join(", "))
    };
    assert_eq!(err(&keys(16)), MapError::UnknownField("mapa"));
    assert_eq!(err(&keys(17)), MapError::TooManyFields);
    // 80 mil chaves num objeto de 1 MB param na 17ª, sem comparar todas com todas
    let huge = keys(80_000);
    let start = std::time::Instant::now();
    assert_eq!(err(&huge), MapError::TooManyFields);
    assert!(start.elapsed() < std::time::Duration::from_secs(1));
    // o mesmo dentro de um muro
    let w = keys(17);
    assert_eq!(err(&small("", &w, "")), MapError::TooManyFields);
}

#[test]
fn a_bom_at_the_start_is_skipped() {
    let with_bom = format!("\u{feff}{ROOM}");
    assert_eq!(read(&with_bom).name(), read(ROOM).name());
    // só no começo: no meio é erro de sintaxe
    let inside = ROOM.replacen('{', "{\u{feff}", 1);
    assert!(matches!(err(&inside), MapError::Syntax { .. }));
    assert!(matches!(
        err(&format!("\u{feff}\u{feff}{ROOM}")),
        MapError::Syntax { .. }
    ));
}

/// Muros que tapam, de canto a canto do maior mapa e com a espessura máxima: a grade da visão de cada um cobre
/// dezenas de milhares de células.
fn huge_walls(n: usize, tapa: bool) -> (String, Vec<Wall>) {
    let one =
        format!(r#"{{"de": [0, 0], "ate": [32767, 32767], "espessura": 8192, "tapa": {tapa}}}"#);
    let list = vec![one; n].join(", ");
    let text = format!(
        r#"{{"version": 1, "nome": "m", "fonte": "Centelha", "licenca": "x", "largura": 32767, "altura": 32767,
        "regioes": [], "muros": [{list}], "beiras": []}}"#
    );
    (text, vec![wall((0, 0), (32767, 32767), 8192); n])
}

#[test]
fn the_sight_grid_has_a_memory_ceiling() {
    let per_wall = cell_ids(&huge_walls(1, true).1);
    assert!(per_wall > 30_000, "{per_wall}");
    // o maior número de muros que cabe no teto, e um a mais
    let fits = usize::try_from(MAX_CELL_IDS / per_wall).unwrap_or_else(|_| bad("conta"));
    let (ok, walls_ok) = huge_walls(fits, true);
    assert!(cell_ids(&walls_ok) <= MAX_CELL_IDS);
    let map = read(&ok);
    assert_eq!(map.walls().len(), fits);
    let (over, walls_over) = huge_walls(fits + 1, true);
    assert!(cell_ids(&walls_over) > MAX_CELL_IDS);
    assert_eq!(err(&over), MapError::OutOfRange);
    // muro que não tapa não entra na grade da visão, então não conta
    let (open, _) = huge_walls(fits + 1, false);
    assert_eq!(read(&open).walls().len(), fits + 1);
    // quem monta a visão sem mapa tem o mesmo teto
    assert!(Sight::try_new(&walls_ok).is_ok());
    assert_eq!(Sight::try_new(&walls_over).err(), Some(GridError::Overflow));
    assert_eq!(cell_ids(&[]), 0);
}

#[test]
fn the_cell_count_matches_the_grid() {
    // um muro curto, dentro de uma célula, e um que cruza a borda de célula: 1 e 2 células
    assert_eq!(cell_ids(&[wall((10, 10), (20, 10), 0)]), 1);
    assert_eq!(cell_ids(&[wall((10, 10), (210, 10), 0)]), 2);
    // a meia espessura alarga a caixa: 10 ± 2 em y, e x de 8 a 212
    assert_eq!(cell_ids(&[wall((10, 10), (210, 10), 4)]), 2);
    // dois muros contam a soma, com a grade começando no menor canto
    assert_eq!(
        cell_ids(&[wall((0, 0), (0, 400), 0), wall((0, 0), (400, 0), 0)]),
        6
    );
}

#[test]
fn the_walls_can_be_read_back() {
    let m = read(&small(
        "",
        r#"{"de": [10, 20], "ate": [300, 20], "espessura": 40, "tapa": true}"#,
        r#"{"de": [0, 500], "ate": [700, 500]}"#,
    ));
    let w = m.walls()[0];
    assert_eq!((w.a(), w.b(), w.thickness()), (p(10, 20), p(300, 20), 40));
    let e = m.edges()[0];
    assert_eq!((e.a(), e.b(), e.thickness()), (p(0, 500), p(700, 500), 0));
}

#[test]
fn version_three_reads_the_wall_heights() {
    let v3 = |walls: &str| small("", walls, "").replace("\"version\": 1", "\"version\": 3");
    let wall = r#""de": [0, 500], "ate": [800, 500], "espessura": 20, "tapa": true"#;
    let m = read(&v3(&format!(
        r#"{{{wall}, "base": 0, "topo": 100}}, {{{wall}, "base": 200}}, {{{wall}, "topo": -10}}, {{{wall}}}"#
    )));
    let heights: Vec<_> = m.walls().iter().map(|w| w.heights()).collect();
    assert_eq!(
        heights,
        [
            Some((0, 100)),
            Some((200, i32::MAX)),
            Some((i32::MIN, -10)),
            None
        ]
    );
    // a base precisa ficar abaixo do topo, e as duas na faixa das alturas
    assert_eq!(
        err(&v3(&format!(r#"{{{wall}, "base": 100, "topo": 100}}"#))),
        MapError::OutOfRange
    );
    assert_eq!(
        err(&v3(&format!(r#"{{{wall}, "topo": 32768}}"#))),
        MapError::OutOfRange
    );
    // a versão 2 não tem altura de muro
    let v2 = v3(&format!(r#"{{{wall}, "base": 0}}"#)).replace("\"version\": 3", "\"version\": 2");
    assert_eq!(err(&v2), MapError::UnknownField("muro"));
}
