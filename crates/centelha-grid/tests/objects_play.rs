//! Os objetos nas jogadas: a rota, o Tick, a visão e o sigilo. O objeto que o grupo não vê não recusa nada: a peça esbarra nele.

use centelha_grid::board::objects::{Arranged, Kept, ObjectRefusal};
use centelha_grid::board::view::{Audience, Memory, project, project_with, seen_now};
use centelha_grid::board::wire::{
    event_from_json, event_to_json, intent_from_json, intent_to_json,
};
use centelha_grid::board::{
    ApplyError, Board, Bump, Event, EventKind, Intent, Owner, Piece, Refusal, Role, apply, replay,
    undo, validate,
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

fn dir(dx: i32, dy: i32) -> Dir {
    Dir::new(dx, dy).unwrap_or_else(|_| bad("direção"))
}

/// O pedido do Mestre sobre o objeto `id`, como o navegador o mandaria: vai e volta pelo texto antes de valer, e o evento também.
fn master(b: &mut Board, m: &Map, i: &Intent) -> Result<EventKind, Refusal> {
    let text = intent_to_json(i).unwrap_or_else(|e| bad(&format!("{e:?}")));
    assert_eq!(intent_from_json(&text).as_ref(), Ok(i), "{text}");
    let events = validate(b, m, Role::Master, i)?;
    let [e] = events.as_slice() else {
        bad("um evento só")
    };
    let text = event_to_json(e).unwrap_or_else(|e| bad(&format!("{e:?}")));
    assert_eq!(event_from_json(&text).as_ref(), Ok(e), "{text}");
    assert_eq!(apply(b, m, e), Ok(()));
    // o que ficou guardado passa pelo instantâneo
    let bytes = b.encode().unwrap_or_else(|e| bad(&format!("{e:?}")));
    assert_eq!(Board::decode(&bytes).as_ref(), Ok(&*b));
    Ok(e.kind.clone())
}

fn arrange(id: u32, center: Point, fallen: Option<Dir>, left: Option<u32>) -> Intent {
    let to = Arranged {
        center,
        turn: dir(1, 0),
        fallen,
        left,
    };
    Intent::ArrangeObject { id, to }
}

/// O Mestre move, tomba, quebra, conserta, tira e põe, e o objeto que volta a ser o do mapa não deixa nada no estado.
#[test]
fn the_master_arranges_the_objects() {
    let m = map(&thing("mesa", (400, 400), (160, 80), 80));
    let clean = board(&m, p(200, 440), None);
    let mut b = clean.clone();
    let home = p(480, 440);
    let same = arrange(0, home, None, None);
    assert_eq!(
        master(&mut b, &m, &same),
        Err(Refusal::Object(ObjectRefusal::Unchanged))
    );
    // empurrada 1 m para a direita, e tombada para o norte: 160 de lado por 80 de altura, e a altura nova é o que ela media
    assert!(master(&mut b, &m, &arrange(0, p(580, 440), None, None)).is_ok());
    let tip = master(&mut b, &m, &arrange(0, p(580, 440), Some(dir(0, 1)), None));
    let Ok(EventKind::ObjectSet {
        id: 0,
        now: Some(Kept {
            pose: Some(pose), ..
        }),
    }) = tip
    else {
        bad(&format!("{tip:?}"))
    };
    assert_eq!(pose.height, 80);
    let mut corners: Vec<(i32, i32)> = pose.outline.iter().map(|q| (q.x(), q.y())).collect();
    corners.sort_unstable();
    assert_eq!(
        corners,
        vec![(500, 480), (500, 560), (660, 480), (660, 560)]
    );
    // quebrada, passa; a Vida além da inteira não serve
    let too_much = arrange(0, home, None, Some(21));
    assert_eq!(
        master(&mut b, &m, &too_much),
        Err(Refusal::Object(ObjectRefusal::BadNumbers))
    );
    assert!(master(&mut b, &m, &arrange(0, home, None, Some(0))).is_ok());
    let mut through = b.clone();
    let step = walk(&b, &[p(200, 440), p(480, 440)]);
    assert!(run(&mut through, &m, PLAYER, &step).is_ok());
    // com a peça em cima, ela não volta a ficar inteira
    assert_eq!(master(&mut through, &m, &same), Err(Refusal::Occupied));
    assert!(master(&mut b, &m, &same).is_ok());
    assert!(b.objects().is_empty());
    assert_eq!(b.pieces(), clean.pieces());
    // tirada do jogo, o caminho abre; o que já saiu não se tira de novo
    assert!(master(&mut b, &m, &Intent::RemoveObject { id: 0 }).is_ok());
    assert!(validate(&b, &m, PLAYER, &step).is_ok());
    let again = master(&mut b, &m, &Intent::RemoveObject { id: 0 });
    assert_eq!(again, Err(Refusal::Object(ObjectRefusal::Unknown)));
}

#[test]
fn the_master_adds_an_object() {
    let m = map("");
    let spare = map(&thing("bau-com-ferragens", (400, 400), (90, 60), 60));
    let Some(object) = spare.objects().first().cloned() else {
        bad("objeto")
    };
    let mut b = board(&m, p(200, 430), None);
    let clean = b.clone();
    assert!(
        master(
            &mut b,
            &m,
            &Intent::AddObject {
                object: object.clone()
            }
        )
        .is_ok()
    );
    let step = walk(&b, &[p(200, 430), p(800, 430)]);
    assert_eq!(
        validate(&b, &m, PLAYER, &step),
        Err(Refusal::Blocked { segment: 0 })
    );
    // em cima de uma peça, ou fora do mapa, não
    let onto = |x: i32| {
        let mut o = object.clone();
        o.outline = [(x, 400), (x + 90, 400), (x + 90, 460), (x, 460)]
            .map(|(x, y)| p(x, y))
            .to_vec();
        Intent::AddObject { object: o }
    };
    assert_eq!(master(&mut b, &m, &onto(150)), Err(Refusal::Occupied));
    assert_eq!(
        master(&mut b, &m, &onto(1950)),
        Err(Refusal::Object(ObjectRefusal::DoesNotFit))
    );
    let out = arrange(0, p(20, 430), None, None);
    assert_eq!(
        master(&mut b, &m, &out),
        Err(Refusal::Object(ObjectRefusal::DoesNotFit))
    );
    assert!(master(&mut b, &m, &Intent::RemoveObject { id: 0 }).is_ok());
    assert!(b.objects().is_empty());
    assert_eq!(b.pieces(), clean.pieces());
}

/// O jogador não mexe por aqui, e a recusa é a mesma com e sem o objeto: não conta quantos há.
#[test]
fn the_player_asks_and_learns_nothing() {
    let (with, without) = (map(&thing("mesa", (1400, 400), (160, 80), 80)), map(""));
    let (a, b) = (
        board(&with, p(200, 440), None),
        board(&without, p(200, 440), None),
    );
    for i in [
        arrange(0, p(480, 440), None, None),
        Intent::RemoveObject { id: 0 },
    ] {
        assert_eq!(validate(&a, &with, PLAYER, &i), Err(Refusal::MasterOnly));
        assert_eq!(validate(&b, &without, PLAYER, &i), Err(Refusal::MasterOnly));
    }
}

/// O desfazer refaz o estado pelo histórico, e os pontos valem como vieram no evento, sem a conta de novo.
#[test]
fn undo_reads_the_points_of_the_event() {
    let m = map(&thing("mesa", (400, 400), (160, 80), 80));
    let base = Board::new(&m, Mode::Pgr);
    let mut b = base.clone();
    let mut log = Vec::new();
    for i in [
        arrange(0, p(580, 440), None, None),
        arrange(0, p(580, 440), Some(dir(3, 1)), Some(4)),
    ] {
        let events = validate(&b, &m, Role::Master, &i).unwrap_or_else(|e| bad(&format!("{e}")));
        for mut e in events {
            // um centímetro fora do que a conta daria
            if let EventKind::ObjectSet {
                now: Some(Kept {
                    pose: Some(pose), ..
                }),
                ..
            } = &mut e.kind
            {
                pose.outline = pose.outline.iter().map(|q| p(q.x() + 1, q.y())).collect();
            }
            assert_eq!(apply(&mut b, &m, &e), Ok(()));
            log.push(e);
        }
    }
    assert_eq!(replay(&base, &m, &log).as_ref(), Ok(&b));
    let undone =
        undo(&base, &m, Role::Master, &log, 2, None).unwrap_or_else(|e| bad(&format!("{e}")));
    let kept = undone.1.objects().kept(0).and_then(|k| k.pose.as_ref());
    assert!(
        kept.is_some_and(|q| q.fallen.is_none() && q.outline.contains(&p(501, 400))),
        "{kept:?}"
    );
}

/// A estante posta entre o perseguidor e o alvo tira o alvo da vista: a ordem de seguir vira ir até onde ele estava.
#[test]
fn an_added_object_breaks_the_chase() {
    // com outro objeto no mapa: a conta não pode partir do mapa já com os objetos de antes no lugar
    let m = map(&thing("caixote", (100, 1500), (60, 60), 60));
    let spare = map(&thing("estante", (400, 300), (40, 400), 180));
    let Some(object) = spare.objects().first().cloned() else {
        bad("objeto")
    };
    let mut b = board(&m, p(200, 500), Some(p(600, 500)));
    let enter = Intent::Initiative {
        rolls: vec![(1, 10, 3), (2, 9, 3)],
    };
    assert!(run(&mut b, &m, Role::Master, &enter).is_ok());
    let follow = Order::Follow {
        target: 2,
        speed: 100,
    };
    assert!(
        run(
            &mut b,
            &m,
            PLAYER,
            &Intent::Order {
                piece: 1,
                order: follow
            }
        )
        .is_ok()
    );
    let events = run(&mut b, &m, Role::Master, &Intent::AddObject { object });
    let Ok(
        [
            EventKind::ObjectSet { .. },
            EventKind::Ordered { piece: 1, order },
        ],
    ) = events.as_deref()
    else {
        bad(&format!("{events:?}"))
    };
    assert!(
        matches!(order, Order::GoTo { dest, .. } if *dest == p(600, 500)),
        "{order:?}"
    );
}

/// Cada estado tem uma escrita: o evento que guardaria "nada mudou", ou que não muda nada, não se aplica.
#[test]
fn an_event_that_changes_nothing_does_not_apply() {
    let m = map(&thing("mesa", (400, 400), (160, 80), 80));
    let mut b = Board::new(&m, Mode::Pgr);
    let mut set = |now: Option<Kept>| {
        let kind = EventKind::ObjectSet { id: 0, now };
        let e = Event {
            v: kind.version(),
            seq: b.seq() + 1,
            kind,
        };
        apply(&mut b, &m, &e)
    };
    let gone = Kept {
        gone: true,
        ..Kept::default()
    };
    assert_eq!(set(None), Err(ApplyError::Mismatch));
    assert_eq!(set(Some(gone.clone())), Ok(()));
    assert_eq!(set(Some(gone)), Err(ApplyError::Mismatch));
    assert_eq!(set(Some(Kept::default())), Err(ApplyError::Mismatch));
    assert_eq!(set(None), Ok(()));
}
