//! Os objetos e as aberturas: o que o grupo não vê não recusa a janela nem o golpe na porta, e não muda o que ele sabe dela.

mod table;

use centelha_grid::Point;
use centelha_grid::board::view::{Audience, Memory, View, project_with, seen_now};
use centelha_grid::board::{
    Board, Bump, DoorBlow, Event, EventKind, Intent, Owner, Refusal, Role, Through, apply,
    validate, validate_seen,
};
use centelha_grid::clock::Mode;
use centelha_grid::door::{DoorAction, DoorUse, Weapon};
use centelha_grid::map::{DoorState, Map};
use centelha_grid::tick::Order;
use proptest::prelude::*;
use table::{bad, p, piece};

const ME: Owner = Owner::Player(7);
const PLAYER: Role = Role::Player(7);

fn map(walls: &str, objects: &str) -> Map {
    let text = format!(
        r#"{{"version":6,"nome":"m","fonte":"Centelha","licenca":"x","largura":2000,"altura":2000,"regioes":[],"beiras":[],
        "muros":[{walls}],"objetos":[{objects}]}}"#
    );
    Map::from_json(&text).unwrap_or_else(|e| bad(&format!("{e}: {text}")))
}

/// Uma parede em x = 500 com uma janela aberta (muro 1) de y = 400 a 500 e peitoril de 90 cm.
fn window(objects: &str) -> Map {
    let walls = r#"{"de":[500,0],"ate":[500,400],"espessura":20,"tapa":true},
        {"de":[500,400],"ate":[500,500],"espessura":20,"tipo":"janela","estado":"aberta","secreta":false,"quem_abre":"todos","base":90},
        {"de":[500,500],"ate":[500,2000],"espessura":20,"tapa":true}"#;
    map(walls, objects)
}

/// Uma fresta de 20 cm em x = 600 e, atrás dela, uma porta fechada (muro 2) em x = 900.
fn slit(secret: bool, objects: &str) -> Map {
    let walls = format!(
        r#"{{"de":[600,0],"ate":[600,990],"espessura":0,"tapa":true}},
        {{"de":[600,1010],"ate":[600,2000],"espessura":0,"tapa":true}},
        {{"de":[900,980],"ate":[900,1020],"espessura":10,"tipo":"porta","estado":"fechada","secreta":{secret},"quem_abre":"todos"}}"#
    );
    map(&walls, objects)
}

fn thing(kind: &str, (x, y): (i32, i32), (w, h): (i32, i32), height: i32) -> String {
    let (x1, y1) = (x + w, y + h);
    format!(
        r#"{{"tipo":"{kind}","pontos":[[{x},{y}],[{x1},{y}],[{x1},{y1}],[{x},{y1}]],"altura":{height}}}"#
    )
}

/// A estante que a fresta não deixa ver, no meio do caminho do olhar.
fn shelf() -> String {
    thing("estante", (700, 973), (40, 96), 250)
}

struct Scene {
    map: Map,
    board: Board,
}

impl Scene {
    fn new(map: Map, pieces: &[(u32, (i32, i32), Owner)], fights: bool) -> Self {
        let board = Board::new(&map, Mode::Pgr);
        let mut s = Self { map, board };
        for &(id, (x, y), owner) in pieces {
            s.master(&Intent::Place {
                piece: id,
                body: piece(x, y, owner),
            });
        }
        if fights {
            let rolls = pieces.iter().map(|q| (q.0, 10, 0)).collect();
            s.master(&Intent::Initiative { rolls });
        }
        s
    }

    fn take(&mut self, events: Vec<Event>) -> Vec<EventKind> {
        for e in &events {
            assert_eq!(apply(&mut self.board, &self.map, e), Ok(()), "{e:?}");
        }
        events.into_iter().map(|e| e.kind).collect()
    }

    fn master(&mut self, i: &Intent) -> Vec<EventKind> {
        let done = validate(&self.board, &self.map, Role::Master, i);
        let events = done.unwrap_or_else(|e| bad(&format!("{i:?}: {e}")));
        self.take(events)
    }

    fn view(&self) -> View {
        project_with(&self.board, &self.map, Audience::Players, Memory::Floor)
    }

    /// O pedido do jogador, com o chão na vista ou sem ele.
    fn ask(&self, i: &Intent, floor: bool) -> Result<Vec<Event>, Refusal> {
        if !floor {
            return validate(&self.board, &self.map, PLAYER, i);
        }
        let view = self.view();
        let seen = view.floor.as_ref().unwrap_or_else(|| bad("sem chão"));
        validate_seen(&self.board, &self.map, PLAYER, i, seen)
    }

    fn sees(&self, id: u32) -> bool {
        let now = seen_now(&self.board, &self.map, Audience::Players);
        now.objects.contains(&id)
    }

    fn at(&self, id: u32) -> Point {
        self.board.pieces().get(id).map_or(p(0, 0), |q| q.pos)
    }
}

fn through() -> Intent {
    Intent::Door {
        piece: Some(1),
        wall: 1,
        action: DoorAction::Pass,
    }
}

/// A ordem de passar pela janela depois de andar até `end`.
fn from_afar(end: Point) -> Intent {
    Intent::Order {
        piece: 1,
        order: Order::Use {
            wall: 1,
            what: DoorUse::Pass,
            path: vec![end],
            speed: 300,
        },
    }
}

/// O caixote do outro lado, encoberto pela quina da parede: os três gestos saem como se ele não estivesse ali. No fechamento do
/// Tick, e fora da luta, a peça não passa.
#[test]
fn the_crate_behind_the_window_is_not_told() {
    let chest = thing("caixote", (530, 487), (40, 60), 40);
    for floor in [false, true] {
        let make = |at, fights| {
            let who = [(1, at, ME)];
            let with = Scene::new(window(&chest), &who, fights);
            assert!(!with.sees(0));
            (with, Scene::new(window(""), &who, fights))
        };
        // de longe
        let (with, without) = make((400, 900), true);
        let order = from_afar(p(464, 520));
        let got = with.ask(&order, floor);
        assert!(got.is_ok(), "{got:?}");
        assert_eq!(got, without.ask(&order, floor));
        // ao alcance, na luta
        let (mut with, mut without) = make((464, 520), true);
        let (a, b) = (with.ask(&through(), floor), without.ask(&through(), floor));
        assert_eq!(a, b);
        let (Ok(a), Ok(b)) = (a, b) else {
            return bad("passar na luta");
        };
        assert_eq!(with.take(a), without.take(b));
        assert_eq!(with.view(), without.view());
        with.master(&Intent::CloseTick);
        let closed = with.master(&Intent::CloseTick);
        let through_it = closed.iter().find_map(|k| match k {
            EventKind::TickClosed { more, .. } => more.windows.first().map(|w| w.2),
            _ => None,
        });
        assert_eq!(through_it, Some(Through::NoRoom));
        assert_eq!(with.at(1), p(464, 520));
        // fora da luta
        let (with, without) = make((464, 520), false);
        let got = with
            .ask(&through(), floor)
            .map(|l| l.into_iter().map(|e| e.kind).collect::<Vec<_>>());
        assert_eq!(
            got,
            Ok(vec![EventKind::Bumped {
                piece: 1,
                into: Bump::Object(0),
                pos: p(464, 520)
            }])
        );
        assert!(without.ask(&through(), floor).is_ok());
    }
}

/// O que o grupo vê recusa, e para o Mestre todo objeto recusa.
#[test]
fn the_seen_one_refuses_the_window() {
    let tall = Scene::new(
        window(&thing("estante", (520, 400), (40, 100), 200)),
        &[(1, (440, 450), ME)],
        true,
    );
    assert!(tall.sees(0));
    let low = Scene::new(
        window(&thing("caixote", (512, 430), (38, 40), 40)),
        &[(1, (440, 450), ME)],
        true,
    );
    let no = Some(Refusal::Occupied);
    assert_eq!(tall.ask(&through(), false).err(), no);
    assert_eq!(tall.ask(&through(), true).err(), no);
    let master = validate(&low.board, &low.map, Role::Master, &through());
    assert_eq!(master.err(), no);
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(192))]
    /// Dois mundos que só diferem num objeto que o grupo não vê, perto da janela: a mesma resposta na luta, ao alcance ou de
    /// longe, e fora dela a recusa de um é a do outro.
    #[test]
    fn an_unseen_object_never_refuses_the_window(
        kind in prop::sample::select(vec!["caixote", "mesa", "estante"]),
        corner in (512..560_i32, 470..510_i32), size in (10..250_i32, 10..250_i32), tall in 5..200_i32,
        at in (420..465_i32, 505..560_i32), end in (420..465_i32, 420..480_i32),
        broken in any::<bool>(), floor in any::<bool>(),
    ) {
        let object = thing(kind, corner, size, tall);
        for fights in [true, false] {
            let who = [(1, at, ME)];
            let mut with = Scene::new(window(&object), &who, fights);
            let without = Scene::new(window(""), &who, fights);
            if broken {
                let life = if kind == "caixote" { 25 } else { 20 };
                let k = centelha_grid::board::objects::Kept {
                    hurt: Some(centelha_grid::door::Hurt { left: 0, max: life }),
                    ..Default::default()
                };
                prop_assert!(with.board.objects_mut().keep(&with.map, 0, k));
            }
            prop_assume!(!with.sees(0));
            let (a, b) = (with.ask(&through(), floor), without.ask(&through(), floor));
            if fights {
                prop_assert_eq!(a, b);
                let order = from_afar(p(end.0, end.1));
                prop_assert_eq!(with.ask(&order, floor), without.ask(&order, floor));
            } else {
                prop_assert_eq!(a.err(), b.err());
            }
        }
    }
}

fn shot() -> Intent {
    Intent::StrikeDoor {
        piece: 1,
        wall: 2,
        blow: DoorBlow {
            damage: 9,
            bonus: 0,
            weapon: Weapon::Projectile,
        },
        price: None,
    }
}

/// O tiro na porta que o grupo vê pela fresta: a estante no meio, que ele não vê, não o recusa. A que ele vê recusa, e a que ele
/// não vê segue recusando a peça do Mestre, que sabe dela.
#[test]
fn an_unseen_object_never_refuses_the_blow() {
    let who = [(1, (200, 1000), ME)];
    let with = Scene::new(slit(false, &shelf()), &who, false);
    let without = Scene::new(slit(false, ""), &who, false);
    assert!(!with.sees(0));
    let got = with.ask(&shot(), false);
    assert!(got.is_ok(), "{got:?}");
    assert_eq!(got, without.ask(&shot(), false));
    let wide = thing("estante", (640, 900), (40, 200), 250);
    let seen = Scene::new(slit(false, &wide), &who, false);
    assert!(seen.sees(0));
    assert_eq!(seen.ask(&shot(), false).err(), Some(Refusal::Reach));
    let foe = Scene::new(
        slit(false, &shelf()),
        &[(1, (200, 1000), Owner::Master)],
        false,
    );
    let master = validate(&foe.board, &foe.map, Role::Master, &shot());
    assert_eq!(master.err(), Some(Refusal::Reach));
}

/// A secreta que se abre à vista do grupo fica conhecida com a estante que ele não vê no meio, como sem ela: pelo controle do
/// Mestre e no fechamento do Tick.
#[test]
fn an_unseen_object_does_not_keep_the_secret() {
    let who = [(1, (200, 1000), ME), (2, (960, 1000), Owner::Master)];
    let worlds =
        |fights| [shelf(), String::new()].map(|o| Scene::new(slit(true, &o), &who, fights));
    let open = |piece| Intent::Door {
        piece,
        wall: 2,
        action: DoorAction::Open,
    };
    let [a, b] = worlds(false).map(|mut s| (s.master(&open(None)), s.view()));
    assert!(
        matches!(a.0.as_slice(), [EventKind::Door { revealed: true, .. }]),
        "{:?}",
        a.0
    );
    assert_eq!(a, b);
    let [a, b] = worlds(true).map(|mut s| {
        s.master(&open(Some(2)));
        s.master(&Intent::CloseTick);
        (s.master(&Intent::CloseTick), s.view())
    });
    let doors = a.0.iter().find_map(|k| match k {
        EventKind::TickClosed { more, .. } => Some(more.doors.clone()),
        _ => None,
    });
    assert_eq!(doors, Some(vec![(2, DoorState::Open, true)]));
    assert_eq!(a, b);
}

/// Por dentro o objeto é cheio: ninguém é posto no meio de um caixote grande, nem sai de uma janela dentro dele. O quebrado
/// deixa.
#[test]
fn nobody_stands_inside() {
    let chest = thing("caixote", (1000, 1000), (200, 200), 100);
    let mut s = Scene::new(window(&chest), &[(1, (440, 450), ME)], false);
    let to = |x, y| Intent::Reposition {
        piece: 1,
        to: p(x, y),
    };
    let ask = |s: &Scene, i: &Intent| validate(&s.board, &s.map, Role::Master, i).err();
    assert_eq!(ask(&s, &to(1100, 1100)), Some(Refusal::Occupied));
    let body = piece(1100, 1100, Owner::Master);
    let put = Intent::Place { piece: 2, body };
    assert_eq!(ask(&s, &put), Some(Refusal::Occupied));
    assert_eq!(ask(&s, &to(1300, 1100)), None);
    let k = centelha_grid::board::objects::Kept {
        hurt: Some(centelha_grid::door::Hurt { left: 0, max: 25 }),
        ..Default::default()
    };
    assert!(s.board.objects_mut().keep(&s.map, 0, k));
    assert_eq!(ask(&s, &to(1100, 1100)), None);

    // o contorno começa na parede, e o destino fica a mais que o raio de todos os lados
    let big = thing("caixote", (501, 300), (300, 300), 200);
    let s = Scene::new(window(&big), &[(1, (440, 450), ME)], false);
    assert_eq!(ask(&s, &through()), Some(Refusal::Occupied));
}

/// O pior caso da vista: 200 objetos de até 10 m num mapa de 100 m, com muitos olhos de jogador. Só mede:
/// `cargo test --release -p centelha-grid --test objects_doors -- --ignored --nocapture`.
#[test]
#[ignore = "medida"]
fn many_eyes_and_long_objects() {
    let make = |kind: &str, (w, h): (i32, i32)| {
        let list: Vec<String> = (0..200)
            .map(|i| {
                thing(
                    kind,
                    (100 + (i % 10) * 980, 100 + (i / 10) * 490),
                    (w, h),
                    250,
                )
            })
            .collect();
        let text = format!(
            r#"{{"version":6,"nome":"m","fonte":"Centelha","licenca":"x","largura":10000,"altura":10000,"regioes":[],"beiras":[],"muros":[],"objetos":[{}]}}"#,
            list.join(",")
        );
        Map::from_json(&text).unwrap_or_else(|e| bad(&format!("{e}")))
    };
    let shapes = [
        ("estante", (900, 20)),
        ("estante", (20, 400)),
        ("caixote", (900, 400)),
        ("mesa", (900, 400)),
        ("estante", (45, 45)),
    ];
    for (kind, size) in shapes {
        let m = make(kind, size);
        for n in [1_i32, 6, 20, 60] {
            let who: Vec<_> = (0..n)
                .map(|i| {
                    let at = (50 + (i % 10) * 980 + i / 20 * 150, 50 + (i * 7 % 20) * 490);
                    (u32::try_from(i).unwrap_or(0), at, ME)
                })
                .collect();
            let s = Scene::new(m.clone(), &who, false);
            let t = std::time::Instant::now();
            let now = seen_now(&s.board, &s.map, Audience::Players);
            let seen = t.elapsed();
            let t = std::time::Instant::now();
            let _ = project_with(&s.board, &s.map, Audience::Players, Memory::Nothing);
            eprintln!(
                "{kind} {size:?}, {n} olhos: à vista {}, vistos {seen:?}, vista {:?}",
                now.objects.len(),
                t.elapsed()
            );
        }
    }
}
