//! O teto da região de piso (mapa versão 7, ADR 0024): a leitura, as recusas, a altura em cada ponto e o que vai aos jogadores.

use centelha_grid::map::{Map, MapError};
use centelha_grid::{GridError, Point};

#[allow(clippy::panic)]
fn bad<T>(what: &str) -> T {
    panic!("valor de teste inválido: {what}")
}

fn p(x: i32, y: i32) -> Point {
    Point::new(x, y).unwrap_or_else(|_| bad("ponto"))
}

/// Um mapa de 20 × 20 m com as regiões e os muros dados.
fn text(version: u8, regions: &str, walls: &str) -> String {
    format!(
        r#"{{"version":{version},"nome":"m","fonte":"Centelha","licenca":"x","largura":2000,"altura":2000,"regioes":[{regions}],"muros":[{walls}],"beiras":[]}}"#
    )
}

fn read(text: &str) -> Map {
    Map::from_json(text).unwrap_or_else(|e| bad(&format!("devia ler {text}: {e}")))
}

fn err(regions: &str) -> MapError {
    match Map::from_json(&text(7, regions, "")) {
        Err(GridError::Map(e)) => e,
        other => bad(&format!("devia recusar {regions}, deu {other:?}")),
    }
}

/// Um piso quadrado, de um canto ao outro.
fn floor((x0, y0): (i32, i32), (x1, y1): (i32, i32), more: &str) -> String {
    format!(r#"{{"tipo":"piso","pontos":[[{x0},{y0}],[{x1},{y0}],[{x1},{y1}],[{x0},{y1}]]{more}}}"#)
}

fn room(more: &str) -> String {
    floor((0, 0), (1000, 1000), more)
}

const RAMP: &str = r#","rampa":{"de":[0,0,0],"ate":[3,0,100]}"#;

#[test]
fn it_reads_back_the_same() {
    for more in [
        ",\"teto\":300",
        ",\"altura\":-200,\"teto\":-50",
        &format!("{RAMP},\"teto\":400"),
    ] {
        let t = text(7, &room(more), "");
        let m = read(&t);
        assert_eq!(m.to_json(), t);
        assert_eq!(Map::from_parts(m.parts()), Ok(m));
    }
}

/// O mapa sem teto não muda de versão, e só o piso da 7 tem teto.
#[test]
fn only_version_seven_has_it() {
    let high = room(",\"teto\":300");
    for v in 1..=6 {
        assert_eq!(
            Map::from_json(&text(v, &high, "")),
            Err(GridError::Map(MapError::UnknownField("regiao")))
        );
    }
    let plain = read(&text(7, &room(""), ""));
    assert_eq!(Map::from_parts(plain.parts()).map(|m| m.version()), Ok(4));
    let hard = high.replace("piso", "terreno-dificil");
    assert_eq!(err(&hard), MapError::UnknownField("regiao"));
}

#[test]
fn it_is_above_its_own_floor() {
    assert_eq!(err(&room(",\"teto\":0")), MapError::LowCeiling);
    assert_eq!(err(&room(",\"teto\":-50")), MapError::LowCeiling);
    for (floor, low) in [(-200, -200), (150, 150), (150, 100)] {
        let more = format!(",\"altura\":{floor},\"teto\":{low}");
        assert_eq!(err(&room(&more)), MapError::LowCeiling, "{more}");
    }
    // a rampa chega a 100 dentro da região; cortada em x = 2, só a 66 e dois terços
    assert_eq!(
        err(&room(&format!("{RAMP},\"teto\":100"))),
        MapError::LowCeiling
    );
    let short = |z: i32| floor((0, 0), (2, 1000), &format!("{RAMP},\"teto\":{z}"));
    assert_eq!(err(&short(66)), MapError::LowCeiling);
    assert_eq!(read(&text(7, &short(67), "")).ceiling_at(p(1, 1)), Some(67));
    assert_eq!(err(&room(",\"teto\":32768")), MapError::OutOfRange);
    assert_eq!(err(&room(",\"teto\":\"300\"")), MapError::WrongType);
}

/// Onde dois se sobrepõem, vale o último; a região sem teto não o tira; e a borda é de quem a tem.
#[test]
fn the_last_one_counts() {
    let regions = [
        room(",\"teto\":300"),
        floor((500, 500), (1500, 1500), ",\"teto\":450"),
        floor((0, 0), (2000, 2000), ""),
    ];
    let m = read(&text(7, &regions.join(","), ""));
    for (at, z) in [
        (p(100, 100), Some(300)),
        (p(0, 1000), Some(300)),
        (p(499, 499), Some(300)),
        (p(500, 500), Some(450)),
        (p(1500, 700), Some(450)),
        (p(1501, 700), None),
        (p(100, 1001), None),
    ] {
        assert_eq!(m.ceiling_at(at), z, "{at:?}");
    }
}

#[test]
fn it_has_a_limit_of_its_own() {
    let many = |n: usize, more: &str| vec![floor((0, 0), (10, 10), more); n].join(",");
    let both = |n: usize| [many(1024, ",\"altura\":10"), many(n, ",\"teto\":300")].join(",");
    assert!(Map::from_json(&text(7, &both(1024), "")).is_ok());
    assert_eq!(err(&both(1025)), MapError::OutOfRange);
}

/// O teto é público, como o piso. O resto que é do Mestre continua sem chegar: o mapa com a porta secreta dá o mesmo texto que o
/// da parede inteira.
#[test]
fn the_players_get_it() {
    let high = room(",\"teto\":300");
    let wall = |from: i32, to: i32, more: &str| {
        format!(r#"{{"de":[{from},500],"ate":[{to},500],"espessura":20{more}}}"#)
    };
    let whole = wall(0, 1000, r#","tapa":true"#);
    let door =
        r#","tipo":"porta","estado":"fechada","secreta":true,"quem_abre":"mestre","trancada":true"#;
    let parts = [
        wall(0, 400, r#","tapa":true"#),
        wall(400, 600, door),
        wall(600, 1000, r#","tapa":true"#),
    ];
    let whole = read(&text(7, &high, &whole));
    let secret = read(&text(7, &high, &parts.join(",")));
    assert_eq!(whole.players_json(), secret.players_json());
    let players = read(&whole.players_json());
    assert_eq!(players.ceiling_at(p(100, 100)), Some(300));
    // sem teto, o texto é o de sempre, seja qual for a versão do arquivo
    let (new, old) = (text(7, &room(""), ""), text(3, &room(""), ""));
    assert_eq!(read(&new).players_json(), read(&old).players_json());
}
