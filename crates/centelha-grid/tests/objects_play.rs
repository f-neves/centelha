//! Os objetos nas jogadas: a rota, o Tick, a visão e o sigilo. O objeto que o grupo não vê não recusa nada: a peça esbarra nele.

use centelha_grid::board::objects::Kept;
use centelha_grid::board::view::{Audience, Memory, project, project_with, seen_now};
use centelha_grid::board::{
    Board, Bump, EventKind, Intent, Owner, Piece, Refusal, Role, apply, validate,
};
use centelha_grid::clock::{Mode, Pace};
use centelha_grid::ground::Support;
use centelha_grid::map::Map;
use centelha_grid::tick::Order;
use centelha_grid::{Dir, Point};
use proptest::prelude::*;

#[allow(clippy::panic)]
fn bad<T>(what: &str) -> T {
    panic!("valor de teste inválido: {what}")
}

fn p(x: i32, y: i32) -> Point {
    Point::new(x, y).unwrap_or_else(|_| bad("ponto"))
}

/// Um mapa de 20 × 20 m com uma parede inteira em x = 1000, que tem uma porta fechada de y = 900 a 1100, e os objetos dados.
fn map(objects: &str) -> Map {
    let list = if objects.is_empty() {
        String::new()
    } else {
        format!(",\"objetos\":[{objects}]")
    };
    let text = format!(
        r#"{{"version":6,"nome":"m","fonte":"Centelha","licenca":"x","largura":2000,"altura":2000,"regioes":[],"muros":[
        {{"de":[1000,0],"ate":[1000,900],"espessura":10,"tapa":true}},
        {{"de":[1000,900],"ate":[1000,1100],"espessura":10,"tipo":"porta","estado":"fechada","secreta":false,"quem_abre":"todos"}},
        {{"de":[1000,1100],"ate":[1000,2000],"espessura":10,"tapa":true}}],"beiras":[]{list}}}"#
    );
    Map::from_json(&text).unwrap_or_else(|e| bad(&format!("mapa: {e}")))
}

/// Um objeto de `w` × `h` cm com o canto em (x, y).
fn thing(kind: &str, (x, y): (i32, i32), (w, h): (i32, i32), height: i32) -> String {
    let (x1, y1) = (x + w, y + h);
    format!(
        r#"{{"tipo":"{kind}","pontos":[[{x},{y}],[{x1},{y}],[{x1},{y1}],[{x},{y1}]],"altura":{height}}}"#
    )
}

fn piece(at: Point, owner: Owner) -> Piece {
    Piece {
        pos: at,
        radius: 25,
        facing: Dir::new(1, 0).unwrap_or_else(|_| bad("direção")),
        standing: true,
        side: u32::from(owner == Owner::Master),
        overhead_lift: 60,
        reach: 100,
        height: 170,
        support: Support::Biped,
        owner,
        pace: Pace {
            movement_cm: 400,
            dash_cm: 700,
            run_cm: 900,
        },
        key: None,
        swarm: None,
    }
}

fn run(b: &mut Board, m: &Map, role: Role, i: &Intent) -> Result<Vec<EventKind>, Refusal> {
    let events = validate(b, m, role, i)?;
    for e in &events {
        assert_eq!(apply(b, m, e), Ok(()), "{e:?}");
    }
    Ok(events.into_iter().map(|e| e.kind).collect())
}

const PLAYER: Role = Role::Player(7);

/// Uma peça de jogador (1) em `at` e, se houver, uma do Mestre (2).
fn board(m: &Map, at: Point, foe: Option<Point>) -> Board {
    let mut b = Board::new(m, Mode::Pgr);
    let pieces = [(1, Some(at), Owner::Player(7)), (2, foe, Owner::Master)];
    for (id, at, owner) in pieces {
        let Some(at) = at else { continue };
        let i = Intent::Place {
            piece: id,
            body: piece(at, owner),
        };
        assert!(run(&mut b, m, Role::Master, &i).is_ok());
    }
    b
}

fn walk(b: &Board, route: &[Point]) -> Intent {
    let expect = b.pieces().get(1).map_or(p(0, 0), |q| q.pos);
    Intent::Move {
        piece: 1,
        route: route.to_vec(),
        expect,
    }
}

#[test]
fn the_seen_object_refuses_the_route() {
    let m = map(&thing("mesa", (400, 400), (160, 80), 80));
    let mut b = board(&m, p(200, 440), None);
    assert_eq!(seen_now(&b, &m, Audience::Players).objects.len(), 1);
    let through = walk(&b, &[p(200, 440), p(800, 440)]);
    for role in [Role::Master, PLAYER] {
        assert_eq!(
            validate(&b, &m, role, &through),
            Err(Refusal::Blocked { segment: 0 })
        );
    }
    let around = walk(&b, &[p(200, 440), p(200, 300), p(800, 300)]);
    assert!(run(&mut b, &m, PLAYER, &around).is_ok());
}

/// A mesa atrás do barril grande, que a esconde: a rota até lá é aceita, e a peça para no contato. A resposta diz o objeto só
/// no `esbarrou`, que é do Mestre.
#[test]
fn the_unseen_object_stops_the_piece() {
    // a estante de 180 cm tapa tudo o que está logo atrás dela para quem está em (200, 500)
    let shelf = thing("estante", (400, 300), (40, 400), 180);
    let chair = thing("cadeira", (600, 480), (40, 40), 90);
    let (with, without) = (map(&format!("{shelf},{chair}")), map(&shelf));
    let route = [
        p(200, 500),
        p(200, 750),
        p(480, 750),
        p(620, 750),
        p(620, 300),
    ];
    let (mut a, mut c) = (
        board(&with, route[0], None),
        board(&without, route[0], None),
    );
    let seen = seen_now(&a, &with, Audience::Players).objects;
    assert_eq!(seen.into_iter().collect::<Vec<_>>(), vec![0]);
    let step = walk(&c, &route);
    let free = run(&mut c, &without, PLAYER, &step).unwrap_or_else(|e| bad(&format!("{e}")));
    assert!(
        matches!(free.as_slice(), [EventKind::Moved { path, .. }] if path.last() == route.last())
    );
    let step = walk(&a, &route);
    let went = run(&mut a, &with, PLAYER, &step).unwrap_or_else(|e| bad(&format!("{e}")));
    let [
        EventKind::Moved { path, .. },
        EventKind::Bumped { into, pos, .. },
    ] = went.as_slice()
    else {
        bad(&format!("{went:?}"))
    };
    assert_eq!((into, Some(pos)), (&Bump::Object(1), path.last()));
    // a cadeira vai até y = 520, e a peça tem 25 cm de raio: para entre 1 e 4 cm antes de encostar
    assert_eq!(pos.x(), 620);
    assert!((546..=549).contains(&pos.y()), "{pos:?}");
}

/// O objeto quebrado que o grupo não vê não para ninguém: a mesma rota vai até o fim, sem esbarrão.
#[test]
fn the_unseen_broken_object_stops_nobody() {
    let shelf = thing("estante", (400, 300), (40, 400), 180);
    let m = map(&format!(
        "{shelf},{}",
        thing("cadeira", (600, 480), (40, 40), 90)
    ));
    let route = [
        p(200, 500),
        p(200, 750),
        p(480, 750),
        p(620, 750),
        p(620, 300),
    ];
    let mut b = board(&m, route[0], None);
    let hurt = Some(centelha_grid::door::Hurt { left: 0, max: 5 });
    assert!(b.objects_mut().keep(
        &m,
        1,
        Kept {
            hurt,
            ..Kept::default()
        }
    ));
    assert!(!seen_now(&b, &m, Audience::Players).objects.contains(&1));
    let step = walk(&b, &route);
    let went = run(&mut b, &m, PLAYER, &step).unwrap_or_else(|e| bad(&format!("{e}")));
    assert!(
        matches!(went.as_slice(), [EventKind::Moved { path, .. }] if path.last() == route.last()),
        "{went:?}"
    );
}

/// No Tick, a peça com ordem para no objeto, e a que tem a mesa quebrada na frente passa.
#[test]
fn the_tick_stops_at_the_object() {
    let m = map(&thing("caixote", (400, 400), (80, 80), 80));
    let mut b = board(&m, p(200, 440), None);
    let enter = Intent::Initiative {
        rolls: vec![(1, 10, 3)],
    };
    assert!(run(&mut b, &m, Role::Master, &enter).is_ok());
    let go = Intent::Order {
        piece: 1,
        order: Order::GoTo {
            dest: p(600, 440),
            speed: 400,
            jump: false,
        },
    };
    assert!(run(&mut b, &m, PLAYER, &go).is_ok());
    let mut open = b.clone();
    let broken = Kept {
        hurt: Some(centelha_grid::door::Hurt { left: 0, max: 25 }),
        ..Kept::default()
    };
    assert!(open.objects_mut().keep(&m, 0, broken));
    for (b, stops) in [(&mut b, true), (&mut open, false)] {
        assert!(run(b, &m, Role::Master, &Intent::CloseTick).is_ok());
        let x = b.pieces().get(1).map_or(0, |q| q.pos.x());
        assert_eq!(x <= 375, stops, "{x}");
        assert!(x >= 370, "{x}");
    }
}

/// O que tapa a visão esconde quem está atrás: a estante, sim; a mesa de pé, não.
#[test]
fn who_hides_behind_what() {
    let sees = |kind: &str, height| {
        let m = map(&thing(kind, (400, 300), (40, 400), height));
        let b = board(&m, p(200, 500), Some(p(600, 500)));
        let v = project(&b, &m, Audience::Players, None);
        assert_eq!(
            seen_now(&b, &m, Audience::Players).pieces.contains(&2),
            v.pieces.len() == 2
        );
        v.pieces.len() == 2
    };
    assert!(!sees("estante", 180));
    assert!(sees("mesa", 180));
    assert!(sees("estante", 80));
}

/// O que o jogador recebe do chão não traz o objeto, nem o quebrado à vista: ele chega por outro caminho.
#[test]
fn the_floor_does_not_tell_the_object() {
    let (with, without) = (map(&thing("mesa", (400, 400), (160, 80), 80)), map(""));
    let (mut a, b) = (
        board(&with, p(200, 440), None),
        board(&without, p(200, 440), None),
    );
    let hurt = Some(centelha_grid::door::Hurt { left: 0, max: 20 });
    assert!(a.objects_mut().keep(
        &with,
        0,
        Kept {
            hurt,
            ..Kept::default()
        }
    ));
    let view = |b: &Board, m: &Map| project_with(b, m, Audience::Players, Memory::Floor);
    assert_eq!(view(&a, &with), view(&b, &without));
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(96))]
    /// Dois mundos que só diferem no objeto do outro lado da parede dão ao grupo a mesma vista, o mesmo mapa e a mesma resposta a
    /// toda rota deste lado, com o mesmo número de eventos.
    #[test]
    fn the_object_behind_the_wall_changes_nothing(
        at in (1010..1800_i32, 0..1650_i32), size in (20..190_i32, 20..190_i32), tall in 10..400_i32,
        kind in prop::sample::select(vec!["mesa", "estante", "estatua", "cadeira"]),
        dest in (30..960_i32, 30..1960_i32),
        broken in any::<bool>(),
    ) {
        let near = thing("caixote", (300, 300), (60, 60), 60);
        let with = map(&format!("{near},{}", thing(kind, at, size, tall)));
        let without = map(&near);
        let start = p(700, 1000);
        let (mut a, b) = (board(&with, start, Some(p(1900, 1950))), board(&without, start, Some(p(1900, 1950))));
        if broken {
            let k = Kept { hurt: Some(centelha_grid::door::Hurt { left: 0, max: 5 }), ..Kept::default() };
            prop_assert!(a.objects_mut().keep(&with, 1, k));
        }
        prop_assert_eq!(with.players_json(), without.players_json());
        let view = |b: &Board, m: &Map| project(b, m, Audience::Players, None);
        prop_assert_eq!(view(&a, &with), view(&b, &without));
        // e com o chão na vista: nem o escombro nem a altura do objeto entram nele
        let floor = |b: &Board, m: &Map| project_with(b, m, Audience::Players, Memory::Floor);
        prop_assert_eq!(floor(&a, &with), floor(&b, &without));
        prop_assert_eq!(seen_now(&a, &with, Audience::Players), seen_now(&b, &without, Audience::Players));
        let step = walk(&a, &[start, p(dest.0, dest.1)]);
        prop_assert_eq!(validate(&a, &with, PLAYER, &step), validate(&b, &without, PLAYER, &step));
    }
}
