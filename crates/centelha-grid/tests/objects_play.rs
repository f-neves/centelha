//! Os objetos nas jogadas: a rota, o Tick, a visão e o sigilo. O objeto que o grupo não vê não recusa nada: a peça esbarra nele.

use centelha_grid::board::batch::{ViewBatch, apply_batch, diff};
use centelha_grid::board::objects::{Arranged, Kept, ObjectRefusal};
use centelha_grid::board::preview::preview;
use centelha_grid::board::view::{Audience, Memory, View, project, project_with, seen_now};
use centelha_grid::board::wire::{
    batch_from_json, batch_to_json, event_from_json, event_to_json, intent_from_json,
    intent_to_json, view_from_json, view_to_json,
};
use centelha_grid::board::{
    ApplyError, Board, Bump, Event, EventKind, Intent, Owner, Piece, Refusal, Role, apply, replay,
    undo, validate,
};
use centelha_grid::clock::{Mode, Pace};
use centelha_grid::door::{DoorAction, Wear};
use centelha_grid::ground::Support;
use centelha_grid::map::Map;
use centelha_grid::map::ObjectKind;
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
    let (mut told, bare) = (view(&a, &with), view(&b, &without));
    // o objeto à vista chega pela lista dele, e só por ela
    assert_eq!(std::mem::take(&mut told.objects).len(), 1);
    assert_eq!(told, bare);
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

/// O que o jogador recebe é o texto: vai e volta, a diferença leva de uma vista à outra, e o hash acompanha.
fn player_view(b: &Board, m: &Map, before: Option<&View>) -> View {
    let v = project_with(
        b,
        m,
        Audience::Players,
        before.map_or(Memory::Floor, Memory::View),
    );
    let text = view_to_json(&v).unwrap_or_else(|e| bad(&format!("{e:?}")));
    assert_eq!(view_from_json(&text).as_ref(), Ok(&v), "{text}");
    if let Some(a) = before {
        let changes = diff(a, &v);
        if !changes.is_empty() {
            let batch = ViewBatch::Diff {
                audience: Audience::Players,
                changes,
                narration: Vec::new(),
            };
            let text = batch_to_json(&batch).unwrap_or_else(|e| bad(&format!("{e:?}")));
            assert_eq!(batch_from_json(&text).as_ref(), Ok(&batch), "{text}");
            let next = apply_batch(a, &batch);
            assert_eq!(next.as_ref(), Ok(&v));
            assert_eq!(next.map(|n| n.hash()), Ok(v.hash()));
            assert_ne!(a.hash(), v.hash());
        }
    }
    v
}

fn teleport(b: &mut Board, m: &Map, to: Point) {
    assert!(run(b, m, Role::Master, &Intent::Reposition { piece: 1, to }).is_ok());
}

/// O jogador vê a forma e o estrago, e nada do que é do Mestre: nem o número, nem a madeira, nem a Vida.
#[test]
fn the_player_sees_the_object_and_not_the_numbers() {
    let plain = thing("mesa", (400, 400), (160, 80), 80);
    let oak = plain
        .replace("\"mesa\"", "\"mesa-de-carvalho\"")
        .replace("80}", "80,\"peso\":300,\"absorcao\":9,\"vida\":90}");
    let hidden = thing("estatua", (1400, 400), (60, 60), 200);
    let (a, b) = (map(&plain), map(&format!("{hidden},{oak}")));
    let (mut x, mut y) = (board(&a, p(200, 440), None), board(&b, p(200, 440), None));
    let whole = player_view(&x, &a, None);
    assert_eq!(whole, player_view(&y, &b, None));
    assert_eq!(whole.objects.len(), 1);
    // ferida e tombada: os mesmos sinais, com Vidas diferentes
    let home = p(480, 440);
    assert!(master(&mut x, &a, &arrange(0, home, Some(dir(0, 1)), Some(3))).is_ok());
    assert!(master(&mut y, &b, &arrange(1, home, Some(dir(0, 1)), Some(77))).is_ok());
    let hurt = player_view(&x, &a, Some(&whole));
    assert_eq!(hurt, player_view(&y, &b, Some(&whole)));
    let [k] = hurt.objects.as_slice() else {
        bad(&format!("{:?}", hurt.objects))
    };
    assert_eq!(
        (k.kind, k.fallen, k.wear, k.remembered),
        (ObjectKind::Table, true, Wear::Damaged, false)
    );
}

/// O que mudou longe da vista continua onde estava, como lembrado, até o grupo ver o lugar vazio.
#[test]
fn the_object_moved_out_of_sight_stays_in_memory() {
    let m = map(&thing("caixote", (1400, 400), (80, 80), 80));
    let mut b = board(&m, p(1300, 440), None);
    let near = player_view(&b, &m, None);
    teleport(&mut b, &m, p(500, 440));
    let far = player_view(&b, &m, Some(&near));
    let mut old = near.objects.clone();
    for k in &mut old {
        k.remembered = true;
    }
    assert_eq!((far.objects.len(), &far.objects), (1, &old));
    assert!(master(&mut b, &m, &arrange(0, p(1440, 1800), None, None)).is_ok());
    let after = player_view(&b, &m, Some(&far));
    assert_eq!(after, far);
    teleport(&mut b, &m, p(1300, 440));
    let back = player_view(&b, &m, Some(&after));
    let [k] = back.objects.as_slice() else {
        bad(&format!("{:?}", back.objects))
    };
    assert!(!k.remembered && k.outline.contains(&p(1400, 1760)), "{k:?}");
    // tirado à vista: não fica lembrança
    assert!(master(&mut b, &m, &Intent::RemoveObject { id: 0 }).is_ok());
    assert!(player_view(&b, &m, Some(&back)).objects.is_empty());
}

/// A prévia do navegador recusa a rota pelo objeto à vista, como o servidor, e o quebrado não a barra.
#[test]
fn the_preview_knows_the_objects() {
    let m = map(&thing("caixote", (400, 400), (80, 80), 80));
    let mut b = board(&m, p(200, 440), None);
    let players = Map::from_json(&m.players_json()).unwrap_or_else(|e| bad(&format!("{e}")));
    let step = walk(&b, &[p(200, 440), p(800, 440)]);
    let ask = |b: &Board| {
        let v = project(b, &m, Audience::Players, None);
        let real = validate(b, &m, PLAYER, &step)
            .map(|e| e.into_iter().map(|e| e.kind).collect::<Vec<_>>());
        (preview(&v, &players, PLAYER, &step), real)
    };
    let (shown, real) = ask(&b);
    assert_eq!(
        (&shown, &real),
        (&Err(Refusal::Blocked { segment: 0 }), &shown)
    );
    assert!(master(&mut b, &m, &arrange(0, p(440, 440), None, Some(0))).is_ok());
    let (shown, real) = ask(&b);
    assert!(shown.is_ok());
    // com o custo dos escombros
    assert_eq!(shown, real);
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(96))]
    /// Dois mundos que só diferem no que o Mestre fez, longe da vista, a objetos que o grupo já viu ou nunca viu: a mesma vista, a
    /// mesma diferença e a mesma resposta, antes e depois de o grupo andar do lado de cá.
    #[test]
    fn what_changes_out_of_sight_changes_nothing(
        start_there in any::<bool>(),
        kind in prop::sample::select(vec!["mesa", "estante", "estatua", "caixote"]),
        // longe da parede: o que tomba rente a ela cai do lado de cá, e aí o grupo vê
        gestures in prop::collection::vec((0..3_u32, 1200..1900_i32, 100..1900_i32, (-3..4_i32, -3..4_i32), any::<bool>(), prop::option::of(0..4_u32)), 1..5),
        dest in (30..960_i32, 30..1960_i32),
    ) {
        let list = format!("{},{},{}", thing("caixote", (300, 300), (60, 60), 60),
            thing(kind, (1500, 500), (90, 60), 120), thing("barril", (1200, 1500), (50, 50), 90));
        let m = map(&list);
        let mut a = board(&m, p(1300, 1000), None);
        let first = start_there.then(|| player_view(&a, &m, None));
        teleport(&mut a, &m, p(700, 1000));
        let mut b = a.clone();
        let seen = player_view(&a, &m, first.as_ref());
        for (id, x, y, turn, tips, left) in gestures {
            let Ok(d) = Dir::new(turn.0, turn.1) else { continue };
            let to = Arranged { center: p(x, y), turn: d, fallen: tips.then_some(d), left };
            let i = match id {
                0 => Intent::RemoveObject { id: 2 },
                id => Intent::ArrangeObject { id, to },
            };
            // a recusa do Mestre não interessa aqui
            let _ = master(&mut a, &m, &i);
        }
        prop_assert_eq!(&player_view(&a, &m, Some(&seen)), &seen);
        prop_assert_eq!(&player_view(&b, &m, Some(&seen)), &seen);
        let step = walk(&a, &[p(700, 1000), p(dest.0, dest.1)]);
        let (ra, rb) = (run(&mut a, &m, PLAYER, &step), run(&mut b, &m, PLAYER, &step));
        prop_assert_eq!(ra, rb);
        prop_assert_eq!(player_view(&a, &m, Some(&seen)), player_view(&b, &m, Some(&seen)));
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(192))]
    /// Numa sala atulhada, tirar do mapa um objeto que o grupo não vê não muda nada do que ele vê: nem as peças, nem os outros
    /// objetos, nem o chão. Vale para o que está só em parte atrás de outro, na quina, e com mais de um olho.
    #[test]
    fn an_unseen_object_hides_nothing(
        list in prop::collection::vec((
            prop::sample::select(vec!["estante", "caixote", "mesa", "cadeira"]),
            (30..900_i32, 30..1900_i32), (10..300_i32, 10..300_i32), prop::sample::select(vec![40, 90, 170, 250]),
        ), 2..9),
        // o cômodo de lá tem um vão pequeno, para a vista chegar em fresta
        other in (1100..1900_i32, 100..1900_i32), foe in (30..1900_i32, 30..1900_i32), open in any::<bool>(),
    ) {
        let texts: Vec<String> = list.iter()
            .map(|&(kind, at, (w, h), tall)| thing(kind, at, (w.min(970 - at.0).max(5), h.min(1990 - at.1).max(5)), tall))
            .collect();
        let m = map(&texts.join(","));
        let mut b = Board::new(&m, Mode::Pgr);
        // as peças entram no mapa vazio de objetos e valem no outro: aqui só importa a vista
        let bodies = [(1, p(500, 1000), Owner::Player(7)), (3, p(other.0, other.1), Owner::Player(8)), (2, p(foe.0, foe.1), Owner::Master)];
        for (id, at, owner) in bodies {
            let i = Intent::Place { piece: id, body: piece(at, owner) };
            // a que cai em cima de um objeto fica de fora
            let _ = run(&mut b, &m, Role::Master, &i);
        }
        if open {
            let i = Intent::Door { piece: None, wall: 1, action: DoorAction::Open };
            prop_assert!(run(&mut b, &m, Role::Master, &i).is_ok());
        }
        let v = player_view(&b, &m, None);
        let now = seen_now(&b, &m, Audience::Players);
        for id in (0..).take(texts.len()).filter(|id| !now.objects.contains(id)) {
            let mut without = b.clone();
            let gone = Kept { gone: true, ..Kept::default() };
            prop_assert!(without.objects_mut().keep(&m, id, gone));
            prop_assert_eq!(&player_view(&without, &m, None), &v);
            prop_assert_eq!(&seen_now(&without, &m, Audience::Players), &now);
        }
    }
}

/// Quanto custa um mapa cheio: 200 objetos, 6 jogadores e 14 inimigos com ordem de andar. Só mede, e por isso não roda sozinho:
/// `cargo test --release -p centelha-grid --test objects_play -- --ignored --nocapture`.
#[test]
#[ignore = "medida"]
fn a_full_map() {
    let texts: Vec<String> = (0..200)
        .map(|i| {
            thing(
                ["estante", "caixote", "mesa", "barril"][i as usize % 4],
                (40 + (i % 20) * 95, 60 + (i / 20) * 190),
                (45, 45),
                90 + 30 * (i % 4),
            )
        })
        .collect();
    for (name, m) in [("sem objeto", map("")), ("com 200", map(&texts.join(",")))] {
        let mut b = Board::new(&m, Mode::Pgr);
        let mut rolls = Vec::new();
        for id in 0..20_u32 {
            let at = p(
                60 + i32::try_from(id % 10).unwrap_or(0) * 180,
                170 + i32::try_from(id / 10).unwrap_or(0) * 950,
            );
            let owner = if id < 6 {
                Owner::Player(id)
            } else {
                Owner::Master
            };
            let placed = run(
                &mut b,
                &m,
                Role::Master,
                &Intent::Place {
                    piece: id,
                    body: piece(at, owner),
                },
            );
            assert!(placed.is_ok(), "{id} {placed:?}");
            rolls.push((id, 10, 3));
        }
        assert!(run(&mut b, &m, Role::Master, &Intent::Initiative { rolls }).is_ok());
        for id in 0..20_u32 {
            let Some(q) = b.pieces().get(id).map(|q| q.pos) else {
                continue;
            };
            let order = Order::GoTo {
                dest: p(q.x() + 80, q.y()),
                speed: 80,
                jump: false,
            };
            let _ = run(
                &mut b,
                &m,
                Role::Master,
                &Intent::Order { piece: id, order },
            );
        }
        let first = project_with(&b, &m, Audience::Players, Memory::Floor);
        let mut times = [Vec::new(), Vec::new()];
        for _ in 0..9 {
            let t = std::time::Instant::now();
            let closed = validate(&b, &m, Role::Master, &Intent::CloseTick);
            times[0].push(t.elapsed());
            assert!(closed.is_ok());
            let t = std::time::Instant::now();
            let v = project_with(&b, &m, Audience::Players, Memory::View(&first));
            times[1].push(t.elapsed());
            assert_eq!(v.objects.len(), first.objects.len());
        }
        times.iter_mut().for_each(|t| t.sort_unstable());
        let bytes = view_to_json(&first).map_or(0, |t| t.len());
        eprintln!(
            "{name}: fechar {:?}, vista {:?}, {} à vista, {bytes} B",
            times[0][4],
            times[1][4],
            first.objects.len()
        );
    }
}

/// Por uma fresta de 20 cm, a estante cruza a linha de visão entre dois dos pontos em que se procura por ela: o grupo não a vê, e
/// por isso ela também não esconde quem está atrás, nem o caixote, que se vê como se ela não estivesse ali.
#[test]
fn what_crosses_a_slit_unseen_hides_nothing() {
    let make = |objects: &str| {
        let text = format!(
            r#"{{"version":6,"nome":"m","fonte":"Centelha","licenca":"x","largura":2000,"altura":2000,"regioes":[],"muros":[
            {{"de":[600,0],"ate":[600,990],"espessura":0,"tapa":true}},
            {{"de":[600,1010],"ate":[600,2000],"espessura":0,"tapa":true}}],"beiras":[],"objetos":[{objects}]}}"#
        );
        Map::from_json(&text).unwrap_or_else(|e| bad(&format!("mapa: {e}")))
    };
    // o olho em (200, 1000): em x = 700, a fresta mostra de y = 987 a 1013, e a estante se procura em 971 (menos 2), 1021 e 1071
    let shelf = thing("estante", (700, 973), (40, 96), 250);
    let chest = thing("caixote", (900, 990), (20, 20), 60);
    let (with, without) = (make(&format!("{chest},{shelf}")), make(&chest));
    let (a, b) = (
        board(&with, p(200, 1000), Some(p(1100, 1000))),
        board(&without, p(200, 1000), Some(p(1100, 1000))),
    );
    let now = seen_now(&a, &with, Audience::Players);
    assert_eq!(now, seen_now(&b, &without, Audience::Players));
    assert_eq!(
        (
            now.pieces.contains(&2),
            now.objects.into_iter().collect::<Vec<_>>()
        ),
        (true, vec![0])
    );
    assert_eq!(
        player_view(&a, &with, None),
        player_view(&b, &without, None)
    );
}

/// O lembrado que ficaria dentro de outro objeto, agora à vista, some, mesmo sem dar para ver o lugar dele.
#[test]
fn a_memory_under_a_seen_object_goes_away() {
    let m = map(&thing("cadeira", (1450, 450), (30, 30), 90));
    let mut b = board(&m, p(1300, 465), None);
    let near = player_view(&b, &m, None);
    teleport(&mut b, &m, p(500, 465));
    let far = player_view(&b, &m, Some(&near));
    assert_eq!(far.objects.len(), 1);
    assert!(master(&mut b, &m, &Intent::RemoveObject { id: 0 }).is_ok());
    let spare = map(&thing("estante", (1400, 400), (130, 130), 200));
    let Some(object) = spare.objects().first().cloned() else {
        bad("objeto")
    };
    assert!(master(&mut b, &m, &Intent::AddObject { object }).is_ok());
    teleport(&mut b, &m, p(1300, 465));
    let back = player_view(&b, &m, Some(&far));
    let kinds: Vec<_> = back
        .objects
        .iter()
        .map(|k| (k.kind, k.remembered))
        .collect();
    assert_eq!(kinds, vec![(ObjectKind::Shelf, false)]);
}

/// A ordem dos pontos no arquivo não chega ao jogador.
#[test]
fn the_outline_has_one_writing() {
    let there = thing("mesa", (400, 400), (160, 80), 80);
    let back = there.replace(
        "[[400,400],[560,400],[560,480],[400,480]]",
        "[[560,480],[560,400],[400,400],[400,480]]",
    );
    assert_ne!(there, back);
    let (a, c) = (map(&there), map(&back));
    let views = [&a, &c].map(|m| player_view(&board(m, p(200, 440), None), m, None));
    assert_eq!(views[0].objects.len(), 1);
    assert_eq!(views[0], views[1]);
}

/// O lembrado não recusa a rota na prévia, porque pode já não estar lá: corta, como a porta fechada fora da vista.
#[test]
fn the_preview_stops_at_the_remembered() {
    // a estante esconde o caixote de quem está em (200, 500)
    let m = map(&format!(
        "{},{}",
        thing("estante", (400, 300), (40, 400), 250),
        thing("caixote", (600, 480), (40, 40), 60)
    ));
    let mut b = board(&m, p(800, 500), None);
    let near = player_view(&b, &m, None);
    teleport(&mut b, &m, p(200, 500));
    let far = player_view(&b, &m, Some(&near));
    assert_eq!(far.objects.iter().filter(|k| k.remembered).count(), 1);
    let players = Map::from_json(&m.players_json()).unwrap_or_else(|e| bad(&format!("{e}")));
    let step = walk(
        &b,
        &[
            p(200, 500),
            p(200, 750),
            p(480, 750),
            p(620, 750),
            p(620, 300),
        ],
    );
    let shown = preview(&far, &players, PLAYER, &step);
    let real =
        validate(&b, &m, PLAYER, &step).map(|e| e.into_iter().map(|e| e.kind).collect::<Vec<_>>());
    let ends = |r: &Result<Vec<EventKind>, Refusal>| match r.as_deref() {
        Ok(
            [
                moved @ EventKind::Moved { .. },
                EventKind::Bumped {
                    into: Bump::Object(_),
                    ..
                },
            ],
        ) => moved.clone(),
        other => bad(&format!("{other:?}")),
    };
    assert_eq!(ends(&shown), ends(&real));
}

/// Um mapa vazio de 60 × 60 m com um objeto, de contorno e altura quaisquer, e o canto alto de quem salta (x até 1000, 3 m).
fn field(object: &str, high: bool) -> Map {
    let floor = if high {
        r#"{"tipo":"piso","pontos":[[0,0],[1000,0],[1000,6000],[0,6000]],"altura":300}"#
    } else {
        ""
    };
    let text = format!(
        r#"{{"version":6,"nome":"m","fonte":"Centelha","licenca":"x","largura":6000,"altura":6000,"regioes":[{floor}],"muros":[],"beiras":[],"objetos":[{object}]}}"#
    );
    Map::from_json(&text).unwrap_or_else(|e| bad(&format!("mapa: {e}")))
}

/// O que o Mestre fez com o objeto 0 volta igual do texto da vista e dos bytes do instantâneo, a prévia o põe no mesmo lugar, e o
/// lembrado também se lê.
fn goes_around(b: &Board, m: &Map) {
    let v = player_view(b, m, None);
    assert_eq!(v.objects.len(), 1);
    let mut old = v.clone();
    old.objects[0].remembered = true;
    for v in [&v, &old] {
        let text = view_to_json(v).unwrap_or_else(|e| bad(&format!("{e:?}")));
        assert_eq!(view_from_json(&text).as_ref(), Ok(v));
        let players = Map::from_json(&m.players_json()).unwrap_or_else(|e| bad(&format!("{e}")));
        let kept = centelha_grid::board::objects::Objects::from_known(&players, &v.objects);
        let there: Vec<_> = kept
            .standing(&players)
            .map(|s| (s.outline.to_vec(), s.height))
            .collect();
        assert_eq!(there, [(v.objects[0].outline.clone(), v.objects[0].height)]);
    }
    let bytes = b.encode().unwrap_or_else(|e| bad(&e.to_string()));
    assert_eq!(Board::read(&bytes, m).as_ref(), Ok(b));
}

/// O caixote de 9 × 9 m girado um oitavo mede 12,7 m de lado a lado, e a vista o escreve e o lê; tombado, também.
#[test]
fn a_big_object_turns_and_still_reads() {
    let m = field(&thing("caixote", (2000, 2000), (900, 900), 1000), false);
    for fallen in [None, Some(dir(1, 1)), Some(dir(1, 0))] {
        let mut b = board(&m, p(200, 200), None);
        let to = Arranged {
            center: p(3000, 3000),
            turn: dir(1, 1),
            fallen,
            left: None,
        };
        assert!(master(&mut b, &m, &Intent::ArrangeObject { id: 0, to }).is_ok());
        goes_around(&b, &m);
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]
    /// Todo objeto que o mapa aceita, com qualquer giro e qualquer queda, se escreve e se lê, na vista e no instantâneo. Longe das
    /// bordas, o Mestre sempre consegue virá-lo e tombá-lo.
    #[test]
    fn any_object_in_any_pose_reads_back(
        // um polígono convexo: pontos de uma elipse, em ordem de ângulo
        n in 3..=8_usize, (w, h) in (prop::sample::select(vec![40, 300, 1000]), prop::sample::select(vec![40, 300, 1000])),
        tall in prop::sample::select(vec![10, 80, 1000]),
        turn in (-9..=9_i32, -9..=9_i32), tips in prop::option::of((-9..=9_i32, -9..=9_i32)), box_shaped in any::<bool>(),
    ) {
        let points: Vec<[i32; 2]> = if box_shaped {
            vec![[2000, 2000], [2000 + w, 2000], [2000 + w, 2000 + h], [2000, 2000 + h]]
        } else {
            // oito pontos do octógono, em milésimos do meio lado
            let round = [(1000, 0), (707, 707), (0, 1000), (-707, 707), (-1000, 0), (-707, -707), (0, -1000), (707, -707)];
            round.iter().take(n).map(|&(x, y)| [2500 + x * w / 2000, 2500 + y * h / 2000]).collect()
        };
        let text = format!(r#"{{"tipo":"caixote","pontos":{points:?},"altura":{tall}}}"#);
        let m = field(&text, false);
        let mut b = board(&m, p(100, 100), None);
        let (Ok(turn), tips) = (Dir::new(turn.0, turn.1), tips.and_then(|d| Dir::new(d.0, d.1).ok())) else { return Ok(()) };
        let to = Arranged { center: p(3500, 3500), turn, fallen: tips, left: None };
        let turned = Intent::ArrangeObject { id: 0, to };
        prop_assert!(master(&mut b, &m, &turned).is_ok());
        goes_around(&b, &m);
    }
}

/// O enxame fica por cima do objeto dos dois jeitos: o Mestre põe um caixote sobre ele, ou o põe sobre o caixote.
#[test]
fn the_swarm_shares_the_place() {
    let m = field(&thing("caixote", (2000, 2000), (400, 400), 100), false);
    let mut b = board(&m, p(200, 200), None);
    let swarm = Piece {
        swarm: Some(2),
        ..piece(p(500, 500), Owner::Master)
    };
    let place = |piece, body| Intent::Place { piece, body };
    assert!(master(&mut b, &m, &place(5, swarm)).is_ok());
    for to in [p(2200, 2200), p(2010, 2200), p(500, 500)] {
        assert!(
            master(&mut b, &m, &Intent::Reposition { piece: 5, to }).is_ok(),
            "{to:?}"
        );
    }
    assert!(master(&mut b, &m, &arrange(0, p(500, 500), None, None)).is_ok());
    let solid = piece(p(500, 500), Owner::Master);
    assert_eq!(
        master(&mut b, &m, &place(6, solid)).err(),
        Some(Refusal::Occupied)
    );
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]
    /// Nenhuma peça termina um Tick dentro de um objeto inteiro: nem andando, nem saltando do alto, nem parando ao lado do alvo ou
    /// de outra peça.
    #[test]
    fn no_tick_ends_inside_an_object(
        corner in (1000..1500_i32, 300..900_i32), size in (60..900_i32, 60..900_i32), tall in 20..400_i32,
        starts in prop::collection::vec(((100..2600_i32, 100..1900_i32), (100..2600_i32, 100..1900_i32), 0..4_u8, any::<bool>()), 2..6),
    ) {
        let m = field(&thing("caixote", corner, size, tall), true);
        let mut b = Board::new(&m, Mode::Pgr);
        let mut rolls = Vec::new();
        for (id, s) in (1_u32..).zip(&starts) {
            let body = piece(p(s.0.0, s.0.1), Owner::Master);
            if master(&mut b, &m, &Intent::Place { piece: id, body }).is_ok() {
                rolls.push((id, 10, 3));
            }
        }
        prop_assume!(!rolls.is_empty());
        let ids: Vec<u32> = rolls.iter().map(|r| r.0).collect();
        let enter = Intent::Initiative { rolls };
        prop_assert!(master(&mut b, &m, &enter).is_ok());
        for (id, s) in (1_u32..).zip(&starts) {
            let (dest, speed, jump) = (p(s.1.0, s.1.1), 400, s.3);
            let target = ids.iter().copied().find(|&t| t != id).unwrap_or(id);
            let order = match s.2 {
                0 => Order::GoTo { dest, speed, jump },
                1 => Order::GoAlong { path: vec![dest, p(s.0.0, s.0.1)], speed, jump },
                2 => Order::Approach { target, speed, jump },
                _ => Order::Follow { target, speed },
            };
            // a recusada fica parada
            let _ = master(&mut b, &m, &Intent::Order { piece: id, order });
        }
        for _ in 0..6 {
            prop_assert!(run(&mut b, &m, Role::Master, &Intent::CloseTick).is_ok());
            for (id, q) in b.pieces().iter() {
                let (x, y) = (q.pos.x(), q.pos.y());
                let inside = (corner.0..=corner.0 + size.0).contains(&x) && (corner.1..=corner.1 + size.1).contains(&y);
                prop_assert!(!inside, "{id} em ({x}, {y})");
            }
        }
    }
}

/// O maior objeto que o mapa aceita, de 10 m nos três lados, cabe no teto em todo giro e em toda queda.
#[test]
fn the_biggest_object_takes_any_pose() {
    let m = field(&thing("caixote", (2000, 2000), (1000, 1000), 1000), false);
    let cube = &m.objects()[0];
    let around = || (-9..=9).flat_map(|x| (-9..=9).map(move |y| (x, y)));
    let mut widest = 0;
    for turn in around().filter(|&(x, y)| x > 0 && y >= 0) {
        for fall in around().filter(|&d| d != (0, 0)) {
            let to = (
                p(3000, 3000),
                dir(turn.0, turn.1),
                Some(dir(fall.0, fall.1)),
            );
            let Some(pose) = cube.posed(to, (6000, 6000)) else {
                return bad(&format!("{turn:?} {fall:?}"));
            };
            let xs = || pose.outline.iter().map(|q| q.x());
            widest = widest.max(xs().max().unwrap_or(0) - xs().min().unwrap_or(0));
        }
    }
    assert!((1725..=1740).contains(&widest), "{widest}");
}

/// Quem salta do alto para onde há um objeto, em qualquer distância da beira, pousa fora dele ou não salta.
#[test]
fn nobody_jumps_into_an_object() {
    let mut jumps = 0;
    for x in (1000..1200).step_by(5) {
        let m = field(&thing("caixote", (x, 300), (600, 600), 100), true);
        let mut b = board(&m, p(900, 600), None);
        let rolls = vec![(1, 10, 3)];
        assert!(master(&mut b, &m, &Intent::Initiative { rolls }).is_ok());
        let order = Order::GoTo {
            dest: p(1900, 600),
            speed: 400,
            jump: true,
        };
        assert!(master(&mut b, &m, &Intent::Order { piece: 1, order }).is_ok());
        for _ in 0..3 {
            let done = run(&mut b, &m, Role::Master, &Intent::CloseTick);
            let done = done.unwrap_or_else(|e| bad(&format!("{e}")));
            jumps += done
                .iter()
                .filter(|k| matches!(k, EventKind::TickClosed { drops, .. } if !drops.is_empty()))
                .count();
            let at = b.pieces().get(1).map_or(0, |q| q.pos.x());
            assert!(at + 25 <= x, "{at} com o objeto em {x}");
        }
    }
    assert!(jumps > 10, "{jumps}");
}
