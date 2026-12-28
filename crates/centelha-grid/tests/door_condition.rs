//! Como a porta está (28/12/2026): o feitio, a tranca e a Vida, o ajuste do Mestre, o que se guarda e o que o grupo vê.

mod table;

use centelha_grid::GridError;
use centelha_grid::board::preview::preview;
use centelha_grid::board::view::{Audience, Memory, project, project_with};
use centelha_grid::board::wire;
use centelha_grid::board::{
    ApplyError, Board, BoardError, Event, EventKind, Intent, Owner, Refusal, Role, apply, undo,
    validate,
};
use centelha_grid::clock::Mode;
use centelha_grid::door::{Condition, DoorAction, DoorRefusal, DoorUse, Hurt, Wear};
use centelha_grid::map::{DoorMake, DoorState, Map, MapError, Material, OpeningKind, Toughness};
use centelha_grid::rules::DOOR_TOUGHNESS;
use centelha_grid::tick::Order;
use proptest::prelude::*;
use table::{Fight, MAP, World, arb_pick, bad, intent_of, mine, p, piece, worlds};

const DOOR: usize = 1;
const SECRET: usize = 2;
const CORNER: usize = 6;

fn usual() -> DoorMake {
    DoorMake::usual(OpeningKind::Door)
}

fn locked() -> DoorMake {
    DoorMake {
        locked: true,
        ..usual()
    }
}

fn adjust(wall: usize, make: DoorMake, left: Option<u32>) -> Intent {
    Intent::AdjustDoor {
        wall,
        make,
        left,
        told: None,
    }
}

fn map_of(text: &str) -> Map {
    Map::from_json(text).unwrap_or_else(|e| bad(&format!("{e}")))
}

/// O mapa das provas com `fields` na porta comum, na versão 5.
fn made(fields: &str) -> String {
    let door = r#""estado": "fechada", "secreta": false, "quem_abre": "todos"}"#;
    let with =
        format!(r#""estado": "fechada", "secreta": false, "quem_abre": "todos", {fields}}}"#);
    MAP.replacen(door, &with, 1)
        .replacen("\"version\": 4", "\"version\": 5", 1)
}

fn table() -> Fight {
    Fight::new(&[(1, mine(420, 450)), (4, piece(580, 450, Owner::Master))])
}

fn condition(f: &Fight, wall: usize) -> Condition {
    let c = f.board.doors().condition(&f.map, wall);
    c.unwrap_or_else(|| bad("porta"))
}

fn refused(f: &Fight, role: Role, it: &Intent) -> Option<DoorRefusal> {
    match validate(&f.board, &f.map, role, it) {
        Err(Refusal::Door(r)) => Some(r),
        _ => None,
    }
}

fn bytes(b: &Board) -> Vec<u8> {
    b.encode().unwrap_or_else(|e| bad(&format!("{e}")))
}

/// Lê, grava igual e guarda o hash.
fn round(f: &Fight) {
    let b = Board::read(&bytes(&f.board), &f.map).unwrap_or_else(|e| bad(&format!("{e}")));
    assert_eq!(b, f.board);
    assert_eq!(b.hash(), f.board.hash());
}

fn usual_or(piece: u32, wall: usize, what: DoorUse) -> Intent {
    Intent::Order {
        piece,
        order: Order::Use {
            wall,
            what,
            path: Vec::new(),
            speed: 100,
        },
    }
}

fn by_hand(wall: usize, action: DoorAction) -> Intent {
    Intent::Door {
        piece: None,
        wall,
        action,
    }
}

fn worn(f: &Fight, wall: usize) -> Option<(DoorState, Wear)> {
    let v = f.view();
    v.doors
        .iter()
        .find(|d| d.wall == wall)
        .map(|d| (d.state, d.wear))
}

#[test]
fn the_table_is_the_authors() {
    let numbers = [(2, 20), (4, 25), (6, 35), (9, 45), (15, 60), (0, 5)];
    assert_eq!(DOOR_TOUGHNESS.len(), Material::ALL.len());
    for (m, (absorption, life)) in Material::ALL.into_iter().zip(numbers) {
        assert_eq!(m.toughness(), Toughness { absorption, life });
    }
    assert_eq!(usual().material, Material::Planks);
    let window = DoorMake::usual(OpeningKind::Window);
    assert_eq!(window.material, Material::Glass);
    let own = Some(Toughness {
        absorption: 1,
        life: 9,
    });
    assert_eq!(DoorMake { own, ..usual() }.toughness().life, 9);
}

#[test]
fn the_snapshots_of_before_keep_their_bytes_and_hash() {
    let v3 = include_str!("fixtures/instantaneo-v3.txt");
    let mut read = 0;
    for line in v3.lines() {
        let mut parts = line.split(' ');
        let (Some(hex), Some(hash)) = (parts.next(), parts.next()) else {
            bad("linha")
        };
        let old: Vec<u8> = (0..hex.len() / 2)
            .map(|i| u8::from_str_radix(&hex[2 * i..2 * i + 2], 16).unwrap_or_else(|_| bad("hex")))
            .collect();
        assert_eq!(old[3], 3);
        let b = Board::decode(&old).unwrap_or_else(|e| bad(&format!("{e}")));
        assert_eq!(bytes(&b), old);
        assert_eq!(format!("{:016x}", b.hash()), hash);
        read += 1;
    }
    assert!(read >= 10, "{read}");
}

#[test]
fn only_a_changed_door_writes_the_new_version() {
    let mut f = table();
    let (plain, hash) = (bytes(&f.board), f.board.hash());
    assert_eq!(plain[3], 3);
    let own = Some(Toughness {
        absorption: 300,
        life: 700,
    });
    let make = DoorMake {
        material: Material::Oak,
        own,
        locked: true,
        key: true,
    };
    f.go(&adjust(DOOR, make, Some(200)));
    let hurt = Some(Hurt {
        left: 200,
        max: 700,
    });
    assert_eq!(
        condition(&f, DOOR),
        Condition {
            make,
            hurt,
            told: false,
        }
    );
    assert_eq!(bytes(&f.board)[3], 4);
    assert_ne!(f.board.hash(), hash);
    round(&f);
    // consertada e com o feitio de costume, volta a versão de antes, com os mesmos bytes fora o `seq`
    f.go(&adjust(DOOR, usual(), None));
    let back = bytes(&f.board);
    assert_eq!((back[3], back.len()), (3, plain.len()));
    round(&f);
}

/// O instantâneo da porta comum com a parte nova `tail`. A 0 mexe em nada, e as portas são 1, 2 e 6.
fn tailed(f: &Fight, tail: &[u8]) -> Vec<u8> {
    let mut b = bytes(&f.board);
    assert_eq!(b[3], 3);
    b[3] = 4;
    b.extend_from_slice(tail);
    b
}

#[test]
fn the_new_part_has_one_writing_only() {
    let f = table();
    let read = |tail: &[u8]| Board::read(&tailed(&f, tail), &f.map);
    // porta 1, tábuas, chave; e a contagem dos golpes
    let good = read(&[1, 1, 1, 2, 0]).unwrap_or_else(|e| bad(&format!("{e}")));
    assert_eq!(bytes(&good), tailed(&f, &[1, 1, 1, 2, 0]));
    // ferida: 3 de 200, seja qual for a tabela de agora
    assert!(read(&[1, 1, 1, 8, 3, 0xc8, 1, 0]).is_ok());
    let bad_ones: [(&str, &[u8], BoardError); 16] = [
        ("vazia", &[0, 0], BoardError::Invalid),
        ("sem a contagem", &[1, 1, 1, 2], BoardError::Truncated),
        (
            "golpe de quem não está na mesa",
            &[1, 1, 1, 2, 1, 99, 1],
            BoardError::Invalid,
        ),
        (
            "nenhum golpe contado",
            &[1, 1, 1, 2, 1, 1, 0],
            BoardError::Invalid,
        ),
        (
            "golpes repetidos",
            &[1, 1, 1, 2, 2, 1, 1, 1, 1],
            BoardError::Order,
        ),
        ("sobra", &[1, 1, 1, 2, 0, 0], BoardError::Trailing),
        ("repetida", &[2, 1, 1, 2, 1, 1, 2, 0], BoardError::Order),
        (
            "fora de ordem",
            &[2, 2, 1, 2, 1, 1, 2, 0],
            BoardError::Order,
        ),
        ("muro", &[1, 3, 1, 2, 0], BoardError::Invalid),
        ("material", &[1, 1, 6, 2, 0], BoardError::Invalid),
        ("sinal", &[1, 1, 1, 32, 0], BoardError::Invalid),
        ("Vida cheia", &[1, 1, 1, 8, 9, 9, 0], BoardError::Invalid),
        (
            "quebrada e fechada",
            &[1, 1, 1, 8, 0, 9, 0],
            BoardError::Invalid,
        ),
        (
            "Vida própria 0",
            &[1, 1, 1, 4, 1, 0, 0],
            BoardError::Invalid,
        ),
        (
            "Vida inteira 0",
            &[1, 1, 1, 8, 0, 0, 0],
            BoardError::Invalid,
        ),
        // como o mapa a fez: só o mapa diz
        ("igual ao mapa", &[1, 1, 1, 0, 0], BoardError::MapMismatch),
    ];
    for (what, tail, why) in bad_ones {
        assert_eq!(read(tail).err(), Some(why), "{what}");
    }
    // trancada e aberta
    let mut open = table();
    open.go(&by_hand(DOOR, DoorAction::Open));
    let tail = [1, 1, 1, 1, 0];
    let got = Board::read(&tailed(&open, &tail), &open.map);
    assert_eq!(got.err(), Some(BoardError::Invalid));
}

#[test]
fn the_door_the_map_locks_is_kept_only_when_it_opens() {
    let text = made(r#""trancada": true, "chave": true"#);
    let mut f = Fight::on(&text, Mode::Pgr, &[(1, mine(420, 450))]);
    assert_eq!(bytes(&f.board)[3], 3);
    assert!(condition(&f, DOOR).make.locked);
    // o Mestre a abre pelo controle dele, e ela se destranca
    f.go(&by_hand(DOOR, DoorAction::Open));
    let now = condition(&f, DOOR).make;
    assert_eq!((now.locked, now.key), (false, true));
    assert_eq!(bytes(&f.board)[3], 4);
    round(&f);
    // a aberta que o arquivo diz de antes, sem a parte nova, estaria trancada e aberta
    let mut lie = bytes(&f.board);
    lie[3] = 3;
    lie.truncate(lie.len() - 5);
    assert_eq!(
        Board::read(&lie, &f.map).err(),
        Some(BoardError::MapMismatch)
    );
    f.go(&by_hand(DOOR, DoorAction::Close));
    assert!(!condition(&f, DOOR).make.locked);
}

#[test]
fn the_master_adjusts_and_only_the_master() {
    let mut f = table();
    let it = adjust(DOOR, locked(), None);
    let player = validate(&f.board, &f.map, Role::Player(7), &it);
    assert_eq!(player.err(), Some(Refusal::MasterOnly));
    let no = |f: &Fight, make, left| refused(f, Role::Master, &adjust(DOOR, make, left));
    assert_eq!(no(&f, usual(), None), Some(DoorRefusal::Unchanged));
    assert_eq!(no(&f, usual(), Some(25)), Some(DoorRefusal::Unchanged));
    assert_eq!(no(&f, usual(), Some(26)), Some(DoorRefusal::BadNumbers));
    let own = |absorption, life| DoorMake {
        own: Some(Toughness { absorption, life }),
        ..usual()
    };
    assert_eq!(no(&f, own(1, 0), None), Some(DoorRefusal::BadNumbers));
    assert_eq!(no(&f, own(10_001, 1), None), Some(DoorRefusal::BadNumbers));
    assert_eq!(no(&f, own(1, 10_001), None), Some(DoorRefusal::BadNumbers));
    assert_eq!(no(&f, own(10_000, 10_000), None), None);
    assert_eq!(no(&f, locked(), Some(0)), Some(DoorRefusal::Broken));
    let wall = refused(&f, Role::Master, &adjust(0, locked(), None));
    assert_eq!(wall, Some(DoorRefusal::NotAnOpening));
    f.go(&by_hand(DOOR, DoorAction::Open));
    assert_eq!(no(&f, locked(), None), Some(DoorRefusal::LockNeedsShut));
}

#[test]
fn a_hurt_door_counts_from_the_life_it_had() {
    let f = table();
    // ferida num dia em que a tabela dava 200 às tábuas
    let kept = tailed(&f, &[1, 1, 1, 8, 3, 0xc8, 1, 0]);
    let board = Board::read(&kept, &f.map).unwrap_or_else(|e| bad(&format!("{e}")));
    let mut f = Fight { board, ..f };
    let left = |f: &Fight| condition(f, DOOR).hurt.map(|h| (h.left, h.max));
    f.go(&adjust(DOOR, locked(), Some(150)));
    assert_eq!(left(&f), Some((150, 200)));
    let too_much = refused(&f, Role::Master, &adjust(DOOR, usual(), Some(201)));
    assert_eq!(too_much, Some(DoorRefusal::BadNumbers));
    // de outro material, conta da Vida dele
    let oak = DoorMake {
        material: Material::Oak,
        ..usual()
    };
    f.go(&adjust(DOOR, oak, Some(44)));
    assert_eq!(left(&f), Some((44, 45)));
    f.go(&adjust(DOOR, oak, Some(45)));
    assert_eq!(left(&f), None);
}

#[test]
fn a_broken_door_is_open_and_nothing_turns_it() {
    let mut f = table();
    // a 4 vai fechá-la, de longe da vez dela
    f.go(&adjust(DOOR, usual(), Some(0)));
    assert_eq!(f.door(DOOR), Some(DoorState::Open));
    round(&f);
    assert_eq!(worn(&f, DOOR), Some((DoorState::Open, Wear::Broken)));
    for action in [DoorAction::Open, DoorAction::Close] {
        let why = refused(&f, Role::Master, &by_hand(DOOR, action));
        assert_eq!(why, Some(DoorRefusal::Broken));
    }
    for what in [DoorUse::Open, DoorUse::Close, DoorUse::Slam] {
        let ask = usual_or(1, DOOR, what);
        let why = refused(&f, Role::Player(7), &ask);
        assert_eq!(why, Some(DoorRefusal::Broken));
        // a prévia do jogador diz o mesmo
        let (players, _) = f.board.doors().players_map(&f.map);
        let said = preview(&f.view(), &players, Role::Player(7), &ask);
        assert_eq!(said.err(), Some(Refusal::Door(DoorRefusal::Broken)));
    }
    // passa-se por ela
    let through = Order::GoTo {
        dest: p(700, 450),
        speed: 250,
        jump: false,
    };
    f.go(&Intent::Reposition {
        piece: 4,
        to: p(580, 800),
    });
    f.order(1, through);
    f.go(&Intent::CloseTick);
    assert!(f.at(1).x() > 520, "{:?}", f.at(1));
    // consertada, continua aberta e volta a fechar
    f.go(&adjust(DOOR, usual(), None));
    assert_eq!(f.door(DOOR), Some(DoorState::Open));
    f.go(&by_hand(DOOR, DoorAction::Close));
    assert_eq!(f.door(DOOR), Some(DoorState::Closed));
}

#[test]
fn who_passes_a_broken_window_takes_two_ticks() {
    let window = MAP.replacen("\"tipo\": \"porta\"", "\"tipo\": \"janela\"", 1);
    let mut f = Fight::on(&window, Mode::Pgr, &[(1, mine(420, 450))]);
    let pass = usual_or(1, DOOR, DoorUse::Pass);
    let shut = refused(&f, Role::Player(7), &pass);
    assert_eq!(shut, Some(DoorRefusal::Shut));
    let glass = DoorMake::usual(OpeningKind::Window);
    f.go(&adjust(DOOR, glass, Some(0)));
    f.go(&pass);
    f.go(&Intent::CloseTick);
    assert!(f.at(1).x() < 500);
    f.go(&Intent::CloseTick);
    assert!(f.at(1).x() > 500);
    assert_eq!(worn(&f, DOOR), Some((DoorState::Open, Wear::Broken)));
}

#[test]
fn who_was_closing_it_when_it_broke_changes_nothing() {
    for what in [DoorUse::Close, DoorUse::Slam] {
        let mut f = table();
        f.go(&by_hand(DOOR, DoorAction::Open));
        f.go(&usual_or(4, DOOR, what));
        f.go(&adjust(DOOR, usual(), Some(0)));
        for _ in 0..3 {
            let events = f.go(&Intent::CloseTick);
            let quiet = events.iter().all(|e| match &e.kind {
                EventKind::TickClosed { more, .. } => {
                    more.doors.is_empty() && more.noise.is_empty()
                }
                _ => true,
            });
            assert!(quiet, "{what:?}");
        }
        assert_eq!(f.door(DOOR), Some(DoorState::Open));
        assert!(f.free(4));
        round(&f);
    }
}

#[test]
fn a_locked_door_does_not_open_and_the_time_is_spent() {
    for role in [Role::Master, Role::Player(7)] {
        let id = if role == Role::Master { 4 } else { 1 };
        let mut f = table();
        let mut free = f.clone();
        f.go(&adjust(DOOR, locked(), None));
        let ask = usual_or(id, DOOR, DoorUse::Open);
        for f in [&mut f, &mut free] {
            let events =
                validate(&f.board, &f.map, role, &ask).unwrap_or_else(|e| bad(&format!("{e}")));
            for e in &events {
                assert_eq!(apply(&mut f.board, &f.map, e), Ok(()));
            }
        }
        // até o Tick da Ação, o grupo não sabe de nada
        assert_eq!(f.view(), free.view());
        f.go(&Intent::CloseTick);
        free.go(&Intent::CloseTick);
        assert_eq!(f.view(), free.view());
        assert_eq!(f.door(DOOR), Some(DoorState::Closed));
        f.go(&Intent::CloseTick);
        free.go(&Intent::CloseTick);
        assert_eq!(free.door(DOOR), Some(DoorState::Open));
        assert_eq!(f.door(DOOR), Some(DoorState::Closed));
        assert!(f.free(id));
        assert!(condition(&f, DOOR).make.locked);
    }
}

#[test]
fn completing_the_action_does_not_open_the_locked_door() {
    let mut f = table();
    f.go(&adjust(DOOR, locked(), None));
    f.go(&usual_or(1, DOOR, DoorUse::Open));
    f.complete(1);
    assert_eq!(f.door(DOOR), Some(DoorState::Closed));
    assert!(condition(&f, DOOR).make.locked);
}

#[test]
fn a_tick_cannot_say_it_opened_a_locked_door() {
    let mut f = table();
    f.go(&usual_or(1, DOOR, DoorUse::Open));
    f.go(&Intent::CloseTick);
    let opened = f
        .ask(&Intent::CloseTick)
        .unwrap_or_else(|e| bad(&format!("{e}")));
    for (make, left) in [(locked(), None), (usual(), Some(0))] {
        let mut g = f.clone();
        let done = g.go(&adjust(DOOR, make, left)).len();
        let shift = u64::try_from(done).unwrap_or(0);
        let mut e: Event = opened[0].clone();
        e.seq += shift;
        let got = apply(&mut g.board, &g.map, &e);
        assert_eq!(got, Err(ApplyError::Mismatch), "{make:?}");
    }
}

/// Fora da luta, quem alcança a porta ouve que está trancada, e quem não a alcança, só que está longe.
#[test]
fn only_who_reaches_it_hears_that_it_is_locked_or_broken() {
    let m = map_of(MAP);
    for (make, left, why) in [
        (locked(), None, DoorRefusal::Locked),
        (usual(), Some(0), DoorRefusal::Broken),
    ] {
        for (at, heard) in [(420, Refusal::Door(why)), (200, Refusal::Reach)] {
            let mut w = World::new(Board::new(&m, Mode::Pgr), &m);
            let body = mine(at, 450);
            assert!(w.act(&m, Role::Master, &Intent::Place { piece: 1, body }, false));
            assert!(w.act(&m, Role::Master, &adjust(DOOR, make, left), false));
            let open = Intent::Door {
                piece: Some(1),
                wall: DOOR,
                action: DoorAction::Open,
            };
            if at == 420 && why == DoorRefusal::Locked {
                // a primeira tentativa é a que conta ao grupo
                assert!(w.act(&m, Role::Player(7), &open, false));
            }
            let got = validate(&w.board, &m, Role::Player(7), &open);
            assert_eq!(got.err(), Some(heard));
        }
    }
    // o NPC também não a abre
    let mut w = World::new(Board::new(&m, Mode::Pgr), &m);
    let body = piece(580, 450, Owner::Master);
    assert!(w.act(&m, Role::Master, &Intent::Place { piece: 4, body }, false));
    assert!(w.act(&m, Role::Master, &adjust(DOOR, locked(), None), false));
    let open = Intent::Door {
        piece: Some(4),
        wall: DOOR,
        action: DoorAction::Open,
    };
    let got = validate(&w.board, &m, Role::Master, &open);
    assert_eq!(got.err(), Some(Refusal::Door(DoorRefusal::Locked)));
}

#[test]
fn a_secret_door_broken_in_sight_is_revealed() {
    for (at, seen) in [(p(420, 550), true), (p(100, 50), false)] {
        let mut f = Fight::new(&[(1, mine(at.x(), at.y()))]);
        let events = f.go(&adjust(SECRET, usual(), Some(0)));
        let told = events.iter().any(
            |e| matches!(e.kind, EventKind::DoorAdjusted { revealed, .. } if revealed == seen),
        );
        assert!(told, "{at:?}");
        assert_eq!(f.board.doors().get(SECRET).map(|d| d.revealed), Some(seen));
        round(&f);
        // trancar ou ferir não revela
        let mut f = Fight::new(&[(1, mine(at.x(), at.y()))]);
        f.go(&adjust(SECRET, locked(), Some(3)));
        assert_eq!(f.board.doors().get(SECRET).map(|d| d.revealed), Some(false));
    }
}

#[test]
fn the_event_has_to_fit_the_door() {
    let f = table();
    let make = usual();
    let whole = Condition {
        make,
        hurt: None,
        told: false,
    };
    let broken = Condition {
        make,
        hurt: Some(Hurt { left: 0, max: 25 }),
        told: false,
    };
    let open = DoorState::Open;
    let shut = DoorState::Closed;
    let lock = Condition {
        make: locked(),
        hurt: None,
        told: false,
    };
    let full = Condition {
        make,
        hurt: Some(Hurt { left: 25, max: 25 }),
        told: false,
    };
    let cases = [
        (DOOR, open, false, broken, true),
        (DOOR, shut, false, lock, true),
        // abrir sem quebrar, a quebrada fechada, a que não é secreta revelada, a trancada aberta e a Vida cheia
        (DOOR, open, false, whole, false),
        (DOOR, shut, false, broken, false),
        (DOOR, open, true, broken, false),
        (DOOR, open, false, lock, false),
        (DOOR, shut, false, full, false),
        (SECRET, open, true, broken, true),
        (SECRET, shut, true, lock, false),
        (0, shut, false, lock, false),
    ];
    for (wall, state, revealed, now, fits) in cases {
        let kind = EventKind::DoorAdjusted {
            wall,
            state,
            revealed,
            now,
        };
        let e = Event {
            v: kind.version(),
            seq: f.board.seq() + 1,
            kind,
        };
        let mut b = f.board.clone();
        assert_eq!(apply(&mut b, &f.map, &e).is_ok(), fits, "{e:?}");
        if !fits {
            assert_eq!(b, f.board);
        }
    }
}

#[test]
fn undoing_gives_the_door_back() {
    let base = table();
    let mut f = base.clone();
    let make = DoorMake {
        material: Material::Metal,
        ..locked()
    };
    let mut log = f.go(&adjust(DOOR, make, Some(7)));
    let before = f.board.clone();
    log.extend(f.go(&adjust(DOOR, usual(), Some(0))));
    let last = f.board.seq();
    let (_, back) = undo(&base.board, &f.map, Role::Master, &log, last, None)
        .unwrap_or_else(|e| bad(&format!("{e}")));
    assert_eq!(back.doors(), before.doors());
}

#[test]
fn the_group_sees_the_wear_and_no_number() {
    let mut f = table();
    let mut seen = Vec::new();
    for left in [24, 1] {
        f.go(&adjust(DOOR, usual(), Some(left)));
        assert_eq!(worn(&f, DOOR), Some((DoorState::Closed, Wear::Damaged)));
        let v = f.view();
        let text = wire::view_to_json(&v).unwrap_or_else(|e| bad(&format!("{e}")));
        assert!(
            text.contains(r#""estado":"fechada","dano":"danificada""#),
            "{text}"
        );
        assert_eq!(wire::view_from_json(&text).as_ref(), Ok(&v));
        seen.push((text, v.hash()));
    }
    assert_eq!(seen[0], seen[1]);
    f.go(&adjust(DOOR, usual(), None));
    assert_ne!(f.view().hash(), seen[0].1);
    f.go(&adjust(DOOR, usual(), Some(0)));
    let v = f.view();
    let text = wire::view_to_json(&v).unwrap_or_else(|e| bad(&format!("{e}")));
    assert!(text.contains(r#""estado":"aberta","dano":"quebrada""#));
    assert_eq!(wire::view_from_json(&text).as_ref(), Ok(&v));
    let lie = text.replace(
        r#""estado":"aberta","dano":"quebrada""#,
        r#""estado":"fechada","dano":"quebrada""#,
    );
    assert!(wire::view_from_json(&lie).is_err());
    let lie = text.replace(r#""dano":"quebrada""#, r#""dano":"inteira""#);
    assert!(wire::view_from_json(&lie).is_err());
}

#[test]
fn the_wear_out_of_sight_is_the_last_one_seen() {
    let mut f = table();
    f.go(&adjust(DOOR, usual(), Some(9)));
    let before = f.view();
    // o grupo vai para o canto, de onde não a vê
    f.go(&Intent::Reposition {
        piece: 1,
        to: p(100, 50),
    });
    f.go(&adjust(DOOR, usual(), Some(0)));
    let now = project(&f.board, &f.map, Audience::Players, Some(&before));
    let door = now
        .doors
        .iter()
        .find(|d| d.state == DoorState::Closed && d.wear == Wear::Damaged);
    assert!(door.is_some(), "{:?}", now.doors);
    // sem nunca a ter visto, é a do mapa
    let first = project(&f.board, &f.map, Audience::Players, None);
    assert!(first.doors.iter().all(|d| d.wear == Wear::Whole));
}

#[test]
fn the_intent_and_the_event_travel() {
    let mut f = table();
    let make = DoorMake {
        material: Material::Reinforced,
        own: Some(Toughness {
            absorption: 0,
            life: 12,
        }),
        locked: true,
        key: false,
    };
    let it = adjust(DOOR, make, Some(5));
    let text = wire::intent_to_json(&it).unwrap_or_else(|e| bad(&format!("{e}")));
    assert_eq!(
        text,
        r#"{"v":2,"tipo":"ajustar_porta","muro":1,"feitio":{"material":"reforcada","propria":{"absorcao":0,"vida":12},"trancada":true,"chave":false},"resta":5}"#
    );
    assert_eq!(wire::intent_from_json(&text), Ok(it.clone()));
    for (from, to) in [
        ("\"v\":2", "\"v\":1"),
        ("reforcada", "papel"),
        ("\"vida\":12", "\"vida\":0"),
        ("\"absorcao\":0,", ""),
        (",\"resta\":5", ""),
        ("\"resta\":5", "\"resta\":-1"),
    ] {
        assert!(
            wire::intent_from_json(&text.replace(from, to)).is_err(),
            "{from}"
        );
    }
    for ask in [
        it,
        adjust(DOOR, usual(), Some(0)),
        adjust(DOOR, usual(), None),
    ] {
        for e in f.go(&ask) {
            let text = wire::event_to_json(&e).unwrap_or_else(|e| bad(&format!("{e}")));
            assert_eq!(wire::event_from_json(&text).as_ref(), Ok(&e), "{text}");
        }
    }
}

#[test]
fn the_map_says_how_the_door_is_made() {
    let text =
        made(r#""material": "metal", "absorcao": 3, "vida": 80, "trancada": true, "chave": true"#);
    let m = map_of(&text);
    let door = m
        .openings()
        .iter()
        .find(|o| o.wall() == DOOR)
        .map(|o| o.make());
    let own = Some(Toughness {
        absorption: 3,
        life: 80,
    });
    let make = DoorMake {
        material: Material::Metal,
        own,
        locked: true,
        key: true,
    };
    assert_eq!(door, Some(make));
    assert_eq!(map_of(&m.to_json()), m);
    // sem nada dito, a porta de tábuas, com os bytes de sempre
    let plain = map_of(MAP);
    assert!(!plain.to_json().contains("material"));
    assert_eq!(plain.openings()[0].make(), usual());
    let error = |text: &str| match Map::from_json(text) {
        Err(GridError::Map(e)) => Some(e),
        _ => None,
    };
    let v4 = text.replace("\"version\": 5", "\"version\": 4");
    assert_eq!(error(&v4), Some(MapError::UnknownField("muro")));
    let field = |f: &str| error(&made(f));
    assert_eq!(
        field(r#""vida": 3"#),
        Some(MapError::MissingField("absorcao"))
    );
    assert_eq!(
        field(r#""absorcao": 3"#),
        Some(MapError::MissingField("vida"))
    );
    assert_eq!(
        field(r#""absorcao": 3, "vida": 0"#),
        Some(MapError::OutOfRange)
    );
    assert_eq!(
        field(r#""absorcao": 3, "vida": 10001"#),
        Some(MapError::OutOfRange)
    );
    assert_eq!(
        field(r#""material": "papel""#),
        Some(MapError::BadValue("material"))
    );
    let open = made(r#""trancada": true"#).replacen("\"fechada\"", "\"aberta\"", 1);
    assert_eq!(error(&open), Some(MapError::OpeningField("trancada")));
    let wall = MAP
        .replacen("\"version\": 4", "\"version\": 5", 1)
        .replacen("\"tapa\": true", "\"tapa\": true, \"chave\": true", 1);
    assert_eq!(error(&wall), Some(MapError::OpeningField("chave")));
}

/// O mapa dos jogadores é o mesmo, byte a byte, seja qual for o feitio de cada porta, também com a secreta revelada e sem o
/// chão.
#[test]
fn the_players_map_never_says_how_a_door_is_made() {
    let plain = map_of(MAP);
    let rich = MAP
        .replace("\"quem_abre\": \"todos\"", "\"quem_abre\": \"todos\", \"material\": \"oak\", \"absorcao\": 1, \"vida\": 7, \"trancada\": true, \"chave\": true")
        .replace("oak", "carvalho")
        .replacen("\"version\": 4", "\"version\": 5", 1);
    let rich = map_of(&rich);
    assert_eq!(rich.players_json(), plain.players_json());
    let (a, b) = (rich.reveal(SECRET), plain.reveal(SECRET));
    assert_eq!(a.players_json(), b.players_json());
    let floorless = |m: &Map| m.for_players().without_floor().players_text();
    assert_eq!(floorless(&a), floorless(&b));
    assert_eq!(rich.for_players(), plain.for_players());
}

fn arb_make() -> impl Strategy<Value = DoorMake> {
    let own = proptest::option::of((0..20_u32, 1..90_u32));
    (0..6_usize, own, any::<bool>()).prop_map(|(m, own, key)| DoorMake {
        material: Material::ALL[m],
        own: own.map(|(absorption, life)| Toughness { absorption, life }),
        locked: false,
        key,
    })
}

proptest! {
    /// O feitio e a Vida própria de cada porta não mudam nada do que o grupo recebe, faça-se o que se fizer.
    #[test]
    fn how_a_door_is_made_never_shows(
        makes in proptest::collection::vec(arb_make(), 3),
        picks in proptest::collection::vec(arb_pick(), 1..14),
    ) {
        let m = map_of(MAP);
        let (mut a, _) = worlds(&m);
        let mut b = a.clone();
        for (wall, make) in [DOOR, SECRET, CORNER].into_iter().zip(makes) {
            // a chave aparece a quem alcança a porta, e tem a prova dela em `door_lock`
            let make = DoorMake { key: false, ..make };
            if make != usual() {
                prop_assert!(b.act(&m, Role::Master, &adjust(wall, make, None), true));
            }
        }
        prop_assert!(b.lots.is_empty(), "{:?}", b.lots);
        for pick in &picks {
            let it = intent_of(&a.board, &[1, 2, 3, 4], pick);
            prop_assert_eq!(a.act(&m, Role::Master, &it, false), b.act(&m, Role::Master, &it, false));
            prop_assert_eq!(&a.view, &b.view);
            prop_assert_eq!(&a.lots, &b.lots);
        }
    }

    /// Trancar, ferir e quebrar a porta que o grupo não vê, ou a secreta, não lhe diz nada: nem lote, nem vista.
    #[test]
    fn what_happens_to_a_door_out_of_sight_never_shows(
        (x, y) in (240..470_i32, 330..960_i32),
        makes in proptest::collection::vec((arb_make(), any::<bool>(), proptest::option::of(0..90_u32)), 1..6),
    ) {
        let m = map_of(MAP);
        let mut w = World::new(Board::new(&m, Mode::Pgr), &m);
        let body = mine(x, y);
        let put = Intent::Place { piece: 1, body };
        prop_assert!(w.act(&m, Role::Master, &put, false));
        w.lots.clear();
        let still = w.view.clone();
        for (make, locked, left) in makes {
            let make = DoorMake { locked, ..make };
            // a do canto, atrás do muro, de qualquer jeito
            w.act(&m, Role::Master, &adjust(CORNER, make, left), false);
            // a secreta, enquanto não se abre à vista dele
            w.act(&m, Role::Master, &adjust(SECRET, make, left.map(|n| n.max(1))), false);
            prop_assert!(w.lots.is_empty(), "{:?}", w.lots);
            prop_assert_eq!(&w.view, &still);
            let anew = project_with(&w.board, &m, Audience::Players, Memory::Floor);
            prop_assert_eq!(&anew, &still);
            let bytes = w.board.encode().unwrap_or_default();
            let read = Board::read(&bytes, &m);
            prop_assert_eq!(read.as_ref(), Ok(&w.board));
        }
    }

    /// Bytes quaisquer na parte nova nunca derrubam a leitura, e o que se lê se grava igual.
    #[test]
    fn any_bytes_read_back_the_same(tail in proptest::collection::vec(any::<u8>(), 0..24)) {
        let f = table();
        let file = tailed(&f, &tail);
        if let Ok(b) = Board::read(&file, &f.map) {
            prop_assert_eq!(b.encode().ok(), Some(file));
        }
    }
}
