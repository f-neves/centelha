//! O golpe numa porta (28/12/2026): a conta, quem pode golpear e quando, o fora de hora, e o que o grupo recebe.

mod table;

use centelha_grid::board::preview::preview;
use centelha_grid::board::wire;
use centelha_grid::board::{
    ApplyError, Board, DoorBlow, Event, EventKind, Intent, Owner, Piece, Refusal, Role, apply,
    restore, undo, validate,
};
use centelha_grid::clock::{Action, ActionKind, ClockRefusal, Mode};
use centelha_grid::door::{DoorAction, DoorRefusal, Hurt, Weapon};
use centelha_grid::map::{
    DOOR_NUMBER_MAX, DoorMake, DoorState, Map, Material, OpeningKind, Toughness,
};
use centelha_grid::timing::Timing;
use proptest::prelude::*;
use table::{Fight, MAP, World, arb_pick, bad, intent_of, mine, p, piece, sees_corner, worlds};

const DOOR: usize = 1;
const SECRET: usize = 2;
const CORNER: usize = 6;
const PLAYER: Role = Role::Player(7);

fn hit(piece: u32, wall: usize, damage: u32, weapon: Weapon) -> Intent {
    Intent::StrikeDoor {
        piece,
        wall,
        blow: DoorBlow {
            damage,
            bonus: 0,
            weapon,
        },
        price: None,
    }
}

fn paid(piece: u32, damage: u32, price: u32) -> Intent {
    match hit(piece, DOOR, damage, Weapon::Impact) {
        Intent::StrikeDoor {
            piece, wall, blow, ..
        } => Intent::StrikeDoor {
            piece,
            wall,
            blow,
            price: Some(price),
        },
        other => other,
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

fn usual() -> DoorMake {
    DoorMake::usual(OpeningKind::Door)
}

fn theirs(x: i32, y: i32) -> Piece {
    piece(x, y, Owner::Master)
}

fn both() -> [(u32, Piece); 2] {
    [(1, mine(420, 450)), (4, theirs(580, 450))]
}

fn calm(pieces: &[(u32, Piece)]) -> Fight {
    let map = Map::from_json(MAP).unwrap_or_else(|e| bad(&format!("{e}")));
    let board = Board::new(&map, Mode::Pgr);
    let mut f = Fight { map, board };
    for &(piece, body) in pieces {
        f.go(&Intent::Place { piece, body });
    }
    f
}

fn attack(piece: u32, (windup, blows, rest): (u32, u32, u32), dual: bool, ranged: bool) -> Intent {
    Intent::Declare {
        piece,
        action: Action {
            timing: Timing::new(windup, blows, rest).unwrap_or_else(|_| bad("régua")),
            kind: ActionKind::Strike {
                charge: false,
                jumping: false,
                off_hand_guard: false,
                dual,
                ranged,
                reload: false,
            },
        },
    }
}

fn hurt(f: &Fight, wall: usize) -> Option<Hurt> {
    f.board.doors().condition(&f.map, wall)?.hurt
}

fn left(f: &Fight) -> u32 {
    hurt(f, DOOR).map_or(25, |h| h.left)
}

fn why(f: &Fight, role: Role, it: &Intent) -> Option<Refusal> {
    validate(&f.board, &f.map, role, it).err()
}

fn door(r: DoorRefusal) -> Option<Refusal> {
    Some(Refusal::Door(r))
}

fn round(f: &Fight) {
    let bytes = f.board.encode().unwrap_or_else(|e| bad(&format!("{e}")));
    let back = Board::read(&bytes, &f.map).unwrap_or_else(|e| bad(&format!("{e}")));
    assert_eq!((&back, back.hash()), (&f.board, f.board.hash()));
}

fn travels(events: &[Event]) {
    for e in events {
        let text = wire::event_to_json(e).unwrap_or_else(|e| bad(&format!("{e}")));
        assert_eq!(wire::event_from_json(&text).as_ref(), Ok(e), "{text}");
    }
}

/// A conta das regras do autor: a metade da arma ruim, para baixo; o bônus, inteiro, depois dela; e a Absorção. O projétil
/// tira no máximo 1, salvo do vidro.
#[test]
fn the_count_is_the_authors() {
    use Material::{Glass, Light, Metal, Oak, Planks, Reinforced};
    use Weapon::{Axe, Impact, Other, Projectile};
    let taken = |material, weapon, damage, bonus| {
        let mut f = calm(&both());
        let own = Some(Toughness {
            absorption: DoorMake {
                material,
                ..usual()
            }
            .toughness()
            .absorption,
            life: 100,
        });
        let make = DoorMake {
            material,
            own,
            ..usual()
        };
        f.go(&adjust(DOOR, make, None));
        let blow = DoorBlow {
            damage,
            bonus,
            weapon,
        };
        f.go(&Intent::StrikeDoor {
            piece: 1,
            wall: DOOR,
            blow,
            price: None,
        });
        100 - hurt(&f, DOOR).map_or(100, |h| h.left)
    };
    for material in [Light, Planks, Reinforced, Oak] {
        let absorption = DoorMake {
            material,
            ..usual()
        }
        .toughness()
        .absorption;
        for weapon in [Axe, Impact] {
            assert_eq!(taken(material, weapon, 31, 0), 31 - absorption);
        }
        assert_eq!(taken(material, Other, 31, 0), 15 - absorption);
    }
    assert_eq!(taken(Metal, Impact, 31, 0), 16);
    // o machado é ruim no metal, e a metade é uma só
    assert_eq!(taken(Metal, Axe, 31, 0), 0);
    assert_eq!(taken(Metal, Axe, 40, 0), 5);
    assert_eq!(taken(Metal, Other, 40, 0), 5);
    for weapon in Weapon::ALL {
        assert_eq!(taken(Glass, weapon, 7, 0), 7);
    }
    // o bônus não se divide, e a Absorção sai uma vez só
    assert_eq!(taken(Planks, Other, 9, 6), 6);
    assert_eq!(taken(Planks, Axe, 9, 6), 11);
    // o projétil
    assert_eq!(taken(Planks, Projectile, 90, 0), 1);
    assert_eq!(taken(Planks, Projectile, 9, 0), 0);
    assert_eq!(taken(Planks, Projectile, 8, 90), 1);
}

#[test]
fn out_of_the_fight_every_blow_counts_at_once() {
    let mut f = calm(&both());
    let axe = hit(1, DOOR, 14, Weapon::Axe);
    travels(&f.go(&axe));
    assert_eq!(left(&f), 15);
    round(&f);
    f.go(&axe);
    assert_eq!(left(&f), 5);
    let events = f.go(&axe);
    travels(&events);
    assert_eq!(f.door(DOOR), Some(DoorState::Open));
    assert_eq!(hurt(&f, DOOR), Some(Hurt { left: 0, max: 25 }));
    assert_eq!(why(&f, PLAYER, &axe), door(DoorRefusal::Broken));
    for action in [DoorAction::Close, DoorAction::Lock] {
        let turn = Intent::Door {
            piece: Some(1),
            wall: DOOR,
            action,
        };
        assert_eq!(why(&f, PLAYER, &turn), door(DoorRefusal::Broken));
    }
}

#[test]
fn a_weak_blow_is_an_event_and_hurts_nothing() {
    let mut f = calm(&both());
    let events = f.go(&hit(1, DOOR, 4, Weapon::Axe));
    assert!(matches!(
        events[..],
        [Event {
            kind: EventKind::DoorStruck { hurt: None, .. },
            ..
        }]
    ));
    assert_eq!(f.view(), calm(&both()).view());
}

#[test]
fn a_locked_door_breaks_open_and_the_group_forgets_the_lock() {
    let mut f = calm(&both());
    let locked = DoorMake {
        locked: true,
        ..usual()
    };
    f.go(&adjust(DOOR, locked, Some(1)));
    f.go(&Intent::Door {
        piece: Some(1),
        wall: DOOR,
        action: DoorAction::Open,
    });
    travels(&f.go(&hit(1, DOOR, 9, Weapon::Axe)));
    let now = f.board.doors().condition(&f.map, DOOR);
    assert_eq!(now.map(|c| (c.make.locked, c.told)), Some((false, false)));
    round(&f);
}

#[test]
fn a_door_only_the_master_opens_can_be_struck() {
    let text = MAP.replacen("\"quem_abre\": \"todos\"", "\"quem_abre\": \"mestre\"", 1);
    let mut f = Fight::on(&text, Mode::Pgr, &both());
    f.go(&attack(1, (1, 1, 2), false, false));
    f.go(&Intent::CloseTick);
    assert_eq!(why(&f, PLAYER, &hit(1, DOOR, 14, Weapon::Axe)), None);
}

/// Na luta, um golpe em cada Tick de Golpe, no Tick dele: nenhum se perde e nenhum se repete, na Rajada e com duas armas.
#[test]
fn each_blow_counts_once_in_its_tick() {
    let make = DoorMake {
        own: Some(Toughness {
            absorption: 0,
            life: 100,
        }),
        ..usual()
    };
    let one = hit(1, DOOR, 1, Weapon::Impact);
    for (blows, dual) in [(1, false), (3, false), (2, true)] {
        let mut f = Fight::new(&both());
        f.go(&adjust(DOOR, make, None));
        assert_eq!(why(&f, PLAYER, &one), door(DoorRefusal::NotTheBlow));
        f.go(&attack(1, (2, blows, 2), dual, false));
        let mut given = 0;
        for tick in 1..=(2 + blows + 2) {
            let strikes = (3..3 + blows).contains(&tick);
            if strikes {
                assert_eq!(why(&f, PLAYER, &one), None, "{tick}");
                travels(&f.go(&one));
                given += 1;
                round(&f);
                assert_eq!(why(&f, PLAYER, &one), door(DoorRefusal::BlowsSpent));
            } else {
                assert_eq!(why(&f, PLAYER, &one), door(DoorRefusal::NotTheBlow));
            }
            f.go(&Intent::CloseTick);
            round(&f);
        }
        assert_eq!(given, blows);
        assert_eq!(hurt(&f, DOOR).map(|h| h.left), Some(100 - blows));
        assert!(f.free(1));
        // o seguinte tem os golpes dele
        f.go(&attack(1, (1, 1, 1), false, false));
        f.go(&Intent::CloseTick);
        assert_eq!(why(&f, PLAYER, &one), None);
    }
}

/// Na versão simplificada, todos no Tick em que a ação se declara.
#[test]
fn in_the_simple_rules_the_blows_come_with_the_declaration() {
    let mut f = Fight::on(MAP, Mode::Simplified, &both());
    let one = hit(1, DOOR, 5, Weapon::Impact);
    f.go(&attack(1, (2, 2, 2), false, false));
    f.go(&one);
    round(&f);
    f.go(&one);
    assert_eq!(left(&f), 23);
    assert_eq!(why(&f, PLAYER, &one), door(DoorRefusal::BlowsSpent));
    f.go(&Intent::CloseTick);
    assert_eq!(why(&f, PLAYER, &one), door(DoorRefusal::NotTheBlow));
}

/// O fora de hora paga e golpeia num pedido só, ou nada.
#[test]
fn the_off_beat_blow_is_all_or_nothing() {
    let mut f = Fight::new(&both());
    let clock = |r| Some(Refusal::Clock(r));
    let ask = paid(1, 14, 3);
    let early = why(&f, Role::Master, &ask);
    assert!(matches!(early, Some(Refusal::Clock(_))), "{early:?}");
    f.go(&attack(1, (1, 1, 2), false, false));
    let windup = clock(ClockRefusal::WindupDoesNotReact);
    assert_eq!(why(&f, Role::Master, &ask), windup);
    f.go(&Intent::CloseTick);
    f.go(&Intent::CloseTick);
    let before = f.board.clone();
    // o golpe que não vale não cobra nada
    let far = Intent::Reposition {
        piece: 1,
        to: p(200, 450),
    };
    let mut away = f.clone();
    away.go(&far);
    assert_eq!(why(&away, Role::Master, &ask), Some(Refusal::Reach));
    let none = clock(ClockRefusal::NoTicks);
    assert_eq!(why(&f, Role::Master, &paid(1, 14, 0)), none);
    let log = f.go(&ask);
    travels(&log);
    assert!(matches!(
        log[..],
        [
            Event {
                kind: EventKind::Clock(_),
                ..
            },
            Event {
                kind: EventKind::DoorStruck { .. },
                ..
            }
        ]
    ));
    assert_eq!(left(&f), 15);
    let once = clock(ClockRefusal::OneOffBeatPerAction);
    assert_eq!(why(&f, Role::Master, &ask), once);
    // desfazer e refazer levam os dois
    let first = log[0].seq;
    let undone = undo(&before, &f.map, Role::Master, &log, first, Some(log[1].seq));
    let (back, board) = undone.unwrap_or_else(|e| bad(&format!("{e}")));
    assert_eq!(board.doors(), before.doors());
    assert_eq!(board.clock(), before.clock());
    let mut all = log;
    all.extend(back);
    let (_, again) = restore(&before, &f.map, Role::Master, &all, first)
        .unwrap_or_else(|e| bad(&format!("{e}")));
    assert_eq!(again.doors(), f.board.doors());
    assert_eq!(again.clock(), f.board.clock());
}

/// As recusas, na ordem: a peça, o tempo, a porta que não se conhece, o alcance e, por último, a quebrada.
#[test]
fn the_refusals_come_in_order() {
    let axe = |id, wall| hit(id, wall, 14, Weapon::Axe);
    let mut f = calm(&[(1, mine(420, 450)), (4, theirs(580, 450))]);
    assert_eq!(why(&f, PLAYER, &axe(4, DOOR)), Some(Refusal::NotYours));
    assert_eq!(why(&f, PLAYER, &axe(9, DOOR)), Some(Refusal::NotYours));
    // a secreta e o muro comum, no número do mapa do jogador, são a mesma coisa
    let (players, _) = f.board.doors().players_map(&f.map);
    for wall in 0..players.walls().len() + 1 {
        if players.openings().iter().all(|o| o.wall() != wall) {
            let no = door(DoorRefusal::NotAnOpening);
            assert_eq!(why(&f, PLAYER, &axe(1, wall)), no, "{wall}");
        }
    }
    let big = hit(1, DOOR, 10_001, Weapon::Axe);
    assert_eq!(why(&f, PLAYER, &big), door(DoorRefusal::BadNumbers));
    f.go(&adjust(DOOR, usual(), Some(0)));
    assert_eq!(why(&f, PLAYER, &axe(1, DOOR)), door(DoorRefusal::Broken));
    f.go(&Intent::Reposition {
        piece: 1,
        to: p(200, 450),
    });
    assert_eq!(why(&f, PLAYER, &axe(1, DOOR)), Some(Refusal::Reach));
}

/// De longe, só quem atira, e só no que vê.
#[test]
fn from_afar_only_a_shot_that_sees_the_door() {
    let mut f = calm(&[(1, mine(200, 450))]);
    let axe = hit(1, DOOR, 14, Weapon::Axe);
    let shot = hit(1, DOOR, 14, Weapon::Projectile);
    assert_eq!(why(&f, PLAYER, &axe), Some(Refusal::Reach));
    assert_eq!(why(&f, PLAYER, &shot), None);
    f.go(&Intent::Reposition {
        piece: 1,
        to: p(100, 50),
    });
    assert_eq!(why(&f, PLAYER, &shot), Some(Refusal::Reach));
    // na luta quem diz é a ação: a arremessada vai longe, e o ataque de perto não, seja qual for a classe dita
    for ranged in [true, false] {
        let mut f = Fight::new(&[(1, mine(200, 450))]);
        f.go(&attack(1, (1, 1, 2), false, ranged));
        f.go(&Intent::CloseTick);
        for weapon in Weapon::ALL {
            let got = why(&f, PLAYER, &hit(1, DOOR, 14, weapon));
            assert_eq!(got, (!ranged).then_some(Refusal::Reach), "{weapon:?}");
        }
    }
}

#[test]
fn a_secret_broken_in_sight_is_revealed() {
    for (at, sees) in [(p(420, 550), true), (p(100, 50), false)] {
        let mut f = calm(&[(1, mine(at.x(), at.y())), (4, theirs(580, 550))]);
        let first = f.view();
        f.go(&hit(4, SECRET, 14, Weapon::Axe));
        assert_eq!(f.view(), first);
        travels(&f.go(&hit(4, SECRET, 40, Weapon::Axe)));
        let now = f.board.doors().get(SECRET);
        assert_eq!(now.map(|d| d.revealed), Some(sees));
        assert_eq!(now.map(|d| d.state), Some(DoorState::Open));
        round(&f);
    }
}

/// O evento só se aplica se casa com o estado.
#[test]
fn the_event_has_to_fit() {
    let mut f = Fight::new(&both());
    f.go(&adjust(DOOR, usual(), Some(20)));
    let shut = DoorState::Closed;
    let open = DoorState::Open;
    let at = |left| Some(Hurt { left, max: 25 });
    // o golpe dito não refaz a conta: só tem de caber no limite
    let said = DoorBlow {
        damage: 1,
        bonus: 0,
        weapon: Weapon::Other,
    };
    let struck = |wall, state, revealed, hurt, told| EventKind::DoorStruck {
        piece: 1,
        wall,
        blow: said,
        state,
        revealed,
        hurt,
        told,
    };
    let fits = |f: &Fight, kind: EventKind| {
        let e = Event {
            v: kind.version(),
            seq: f.board.seq() + 1,
            kind,
        };
        let mut b = f.board.clone();
        let got = apply(&mut b, &f.map, &e);
        if got.is_err() {
            assert_eq!(got, Err(ApplyError::Mismatch));
            assert_eq!(b, f.board);
        }
        got.is_ok()
    };
    // fora do Tick de Golpe
    assert!(!fits(&f, struck(DOOR, shut, false, at(9), None)));
    f.go(&attack(1, (1, 1, 2), false, false));
    f.go(&Intent::CloseTick);
    assert!(fits(&f, struck(DOOR, shut, false, at(9), None)));
    assert!(fits(&f, struck(DOOR, shut, false, at(20), None)));
    assert!(fits(&f, struck(DOOR, open, false, at(0), None)));
    let over = |damage, bonus| {
        let mut kind = struck(DOOR, shut, false, at(9), None);
        if let EventKind::DoorStruck { blow, .. } = &mut kind {
            *blow = DoorBlow {
                damage,
                bonus,
                ..said
            };
        }
        kind
    };
    assert!(fits(&f, over(DOOR_NUMBER_MAX, DOOR_NUMBER_MAX)));
    assert!(!fits(&f, over(DOOR_NUMBER_MAX + 1, 0)));
    assert!(!fits(&f, over(0, DOOR_NUMBER_MAX + 1)));
    let other = Some(Hurt { left: 9, max: 30 });
    for kind in [
        struck(DOOR, shut, false, at(21), None),
        struck(DOOR, shut, false, None, None),
        struck(DOOR, shut, false, other, None),
        struck(DOOR, open, false, at(9), None),
        struck(DOOR, shut, false, at(0), None),
        struck(DOOR, open, true, at(0), None),
        struck(DOOR, open, false, at(0), Some(false)),
        struck(DOOR, shut, false, at(9), Some(true)),
        struck(SECRET, shut, false, at(9), None),
        struck(0, shut, false, at(9), None),
    ] {
        assert!(!fits(&f, kind.clone()), "{kind:?}");
    }
    f.go(&hit(1, DOOR, 9, Weapon::Axe));
    assert!(!fits(&f, struck(DOOR, shut, false, at(9), None)));
}

/// O jogador ouve o mesmo com qualquer resultado: a resposta não traz os eventos, e a vista só diz danificada ou quebrada.
#[test]
fn the_view_never_says_how_much() {
    let views: Vec<_> = [9, 14, 28]
        .into_iter()
        .map(|damage| {
            let mut f = calm(&both());
            f.go(&hit(1, DOOR, damage, Weapon::Axe));
            let text = wire::view_to_json(&f.view()).unwrap_or_else(|e| bad(&format!("{e}")));
            (text, f.view().hash())
        })
        .collect();
    assert_eq!(views[0], views[1]);
    assert_eq!(views[1], views[2]);
    assert!(views[0].0.contains("danificada"));
}

#[test]
fn the_preview_says_who_can_strike() {
    let mut f = Fight::new(&both());
    let ask = hit(1, DOOR, 14, Weapon::Axe);
    let say = |f: &Fight| {
        let (players, _) = f.board.doors().players_map(&f.map);
        preview(&f.view(), &players, PLAYER, &ask).err()
    };
    assert_eq!(say(&f), door(DoorRefusal::NotTheBlow));
    f.go(&attack(1, (1, 1, 2), false, false));
    f.go(&Intent::CloseTick);
    assert_eq!(say(&f), None);
    f.go(&adjust(DOOR, usual(), Some(0)));
    assert_eq!(say(&f), door(DoorRefusal::Broken));
}

/// O preço é o Mestre quem declara, como em todo fora de hora.
#[test]
fn a_player_does_not_name_the_price() {
    let mut f = Fight::new(&both());
    f.go(&attack(1, (1, 1, 2), false, false));
    f.go(&Intent::CloseTick);
    let bytes = f.board.encode().unwrap_or_default();
    let key = "000102030405060708090a0b0c0d0e0f";
    let view = wire::view(&bytes, MAP, "jogadores", "", key);
    let view: serde_json::Value = serde_json::from_str(&view).unwrap_or_default();
    let id = view["vista"]["pecas"][0]["peca"].as_u64();
    let id = id.and_then(|n| u32::try_from(n).ok());
    let id = id.unwrap_or_else(|| bad("peça"));
    let say = |it: &Intent| {
        let it = wire::intent_to_json(it).unwrap_or_default();
        wire::player_intent(&bytes, MAP, "jogador:7", &it, key)
    };
    let said = say(&paid(id, 14, 3));
    assert!(said.contains(r#""recusa":"mestre_declara""#), "{said}");
    let said = say(&hit(id, DOOR, 14, Weapon::Axe));
    assert!(said.contains(r#""tipo":"porta_golpeada""#), "{said}");
}

/// O evento leva o golpe como o jogador o disse, para o Mestre conferir; a resposta e o lote do jogador são os mesmos com
/// qualquer golpe que deixe a porta danificada, e não trazem nem o nome dos campos.
#[test]
fn the_master_reads_the_blow_and_the_player_does_not() {
    const KEY: &str = "000102030405060708090a0b0c0d0e0f";
    let json = |t: &str| serde_json::from_str::<serde_json::Value>(t).unwrap_or_default();
    let mut f = Fight::new(&both());
    f.go(&attack(1, (1, 1, 2), false, false));
    f.go(&Intent::CloseTick);
    let bytes = f.board.encode().unwrap_or_default();
    let view = json(&wire::view(&bytes, MAP, "jogadores", "", KEY))["vista"].to_string();
    let number = json(&wire::audience_number(KEY, "jogadores", 1))["numero"].clone();
    let mut told = Vec::new();
    for (damage, bonus, weapon, name) in [
        (14, 3, Weapon::Axe, "machado"),
        (11, 0, Weapon::Impact, "impacto"),
        (19, 7, Weapon::Other, "outra"),
        (20, 8, Weapon::Projectile, "projetil"),
    ] {
        let ask = Intent::StrikeDoor {
            piece: 1,
            wall: DOOR,
            blow: DoorBlow {
                damage,
                bonus,
                weapon,
            },
            price: None,
        };
        let mut ask = json(&wire::intent_to_json(&ask).unwrap_or_default());
        ask["peca"] = number.clone();
        let ask = ask.to_string();
        let got = wire::player_intent_seen(&bytes, MAP, "jogador:7", &ask, KEY, &view);
        let got = json(&got);
        let e = &got["eventos"][0];
        assert_eq!(e["tipo"], "porta_golpeada");
        assert_eq!(e["dano"], damage);
        assert_eq!(e["bonus"], bonus);
        assert_eq!(e["arma"], name);
        let mut after = f.board.clone();
        let event = wire::event_from_json(&e.to_string());
        let event = event.unwrap_or_else(|e| bad(&format!("{e}")));
        assert_eq!(apply(&mut after, &f.map, &event), Ok(()));
        let after = after.encode().unwrap_or_default();
        let lot = wire::filter(
            &view,
            &after,
            MAP,
            "jogadores",
            &got["eventos"].to_string(),
            KEY,
        );
        told.push((got["jogador"].to_string(), lot));
    }
    for t in &told {
        assert_eq!(t, &told[0]);
        assert!(t.1.contains("danificada"), "{}", t.1);
        for word in [
            "porta_golpeada",
            "\"dano\":1",
            "\"dano\":2",
            "bonus",
            "arma",
            "machado",
        ] {
            assert!(!t.0.contains(word) && !t.1.contains(word), "{word}");
        }
    }
}

#[test]
fn whoever_leaves_takes_the_count_along() {
    let mut f = Fight::new(&both());
    f.go(&attack(1, (1, 1, 2), false, false));
    f.go(&Intent::CloseTick);
    f.go(&hit(1, DOOR, 14, Weapon::Axe));
    f.go(&Intent::Remove { piece: 1 });
    round(&f);
    assert_eq!(left(&f), 15);
}

#[test]
fn the_intent_travels() {
    let it = paid(1, 14, 3);
    let text = wire::intent_to_json(&it).unwrap_or_else(|e| bad(&format!("{e}")));
    assert_eq!(
        text,
        r#"{"v":2,"tipo":"golpear_porta","peca":1,"muro":1,"dano":14,"bonus":0,"arma":"impacto","preco":3}"#
    );
    assert_eq!(wire::intent_from_json(&text), Ok(it));
    for weapon in Weapon::ALL {
        let it = hit(1, DOOR, 14, weapon);
        let text = wire::intent_to_json(&it).unwrap_or_else(|e| bad(&format!("{e}")));
        assert_eq!(wire::intent_from_json(&text), Ok(it));
    }
    for (from, to) in [
        ("\"v\":2", "\"v\":1"),
        ("impacto", "colher"),
        (",\"bonus\":0", ""),
        ("\"dano\":14", "\"dano\":-1"),
        (",\"preco\":3", ""),
    ] {
        let lie = text.replace(from, to);
        assert!(wire::intent_from_json(&lie).is_err(), "{from}");
    }
}

proptest! {
    /// O golpe na porta do canto e na secreta, por peça que o grupo não vê, não lhe diz nada enquanto ela não se quebra à
    /// vista dele: nem lote, nem vista, faça-se o que se fizer no resto da mesa.
    #[test]
    fn blows_out_of_sight_never_show(
        picks in proptest::collection::vec((arb_pick(), 0..60_u32, 0..4_usize), 1..14),
    ) {
        let m = Map::from_json(MAP).unwrap_or_else(|e| bad(&format!("{e}")));
        let (mut a, _) = worlds(&m);
        let mut b = a.clone();
        let there = Intent::PlaceHidden { piece: 14, body: theirs(150, 55) };
        prop_assert!(b.act(&m, Role::Master, &there, true));
        let near = |w: &World| sees_corner(&w.board, &m, &[1, 2, 3, 4]);
        let mut struck = 0;
        for (pick, damage, weapon) in &picks {
            let to = Intent::Reposition { piece: 14, to: p(150, 55) };
            b.act(&m, Role::Master, &to, true);
            let blow = hit(14, CORNER, *damage, Weapon::ALL[*weapon]);
            struck += u32::from(b.act(&m, Role::Master, &blow, true));
            prop_assert_eq!(&a.lots, &b.lots);
            prop_assert_eq!(&a.view, &b.view);
            let it = intent_of(&a.board, &[1, 2, 3, 4], pick);
            let corner = matches!(
                it,
                Intent::Door { wall: CORNER, .. }
                    | Intent::Order { order: centelha_grid::tick::Order::Use { wall: CORNER, .. }, .. }
            );
            if corner {
                continue;
            }
            let (mut a2, mut b2) = (a.clone(), b.clone());
            let did = (a2.act(&m, Role::Master, &it, false), b2.act(&m, Role::Master, &it, false));
            if near(&a2) || near(&b2) {
                continue;
            }
            // o lugar da 14 só o Mestre ouve que está tomado
            if did.0 != did.1 {
                continue;
            }
            prop_assert_eq!(&a2.view, &b2.view);
            prop_assert_eq!(&a2.lots, &b2.lots);
            (a, b) = (a2, b2);
        }
        prop_assert!(struck > 0);
    }

    /// Dois golpes que deixam a porta danificada são o mesmo mundo para o jogador, sejam quais forem o dano, o bônus e a arma
    /// ditos: a vista e os lotes.
    #[test]
    fn the_number_never_shows(
        one in (10..21_u32, 0..9_u32, 0..4_usize),
        two in (10..21_u32, 0..9_u32, 0..4_usize),
    ) {
        let m = Map::from_json(MAP).unwrap_or_else(|e| bad(&format!("{e}")));
        let (mut a, _) = worlds(&m);
        let near = Intent::Reposition { piece: 1, to: p(420, 450) };
        prop_assert!(a.act(&m, Role::Master, &near, false));
        for _ in 0..8 {
            a.act(&m, Role::Master, &Intent::CloseTick, false);
        }
        prop_assert!(a.act(&m, Role::Master, &attack(1, (1, 1, 2), false, false), false));
        prop_assert!(a.act(&m, Role::Master, &Intent::CloseTick, false));
        let mut b = a.clone();
        let ask = |(damage, bonus, weapon): (u32, u32, usize)| Intent::StrikeDoor {
            piece: 1,
            wall: DOOR,
            blow: DoorBlow { damage, bonus, weapon: Weapon::ALL[weapon] },
            price: None,
        };
        prop_assert!(a.act(&m, PLAYER, &ask(one), false) && b.act(&m, PLAYER, &ask(two), false));
        prop_assert_eq!(&a.view, &b.view);
        prop_assert_eq!(&a.lots, &b.lots);
        prop_assert_eq!(a.board.seq(), b.board.seq());
    }
}

/// Só o ataque golpeia: a outra ação, no Tick dela, não.
#[test]
fn only_an_attack_strikes() {
    let mut f = Fight::new(&both());
    f.go(&Intent::Declare {
        piece: 1,
        action: Action {
            timing: Timing::new(1, 1, 1).unwrap_or_else(|_| bad("régua")),
            kind: ActionKind::Other,
        },
    });
    f.go(&Intent::CloseTick);
    let one = hit(1, DOOR, 14, Weapon::Axe);
    assert_eq!(why(&f, PLAYER, &one), door(DoorRefusal::NotTheBlow));
}

/// O golpe que nada tira também conta, e o estado o guarda mesmo com a porta como o mapa a fez.
#[test]
fn a_weak_blow_is_counted_too() {
    let mut f = Fight::new(&both());
    f.go(&attack(1, (1, 1, 2), false, false));
    f.go(&Intent::CloseTick);
    let one = hit(1, DOOR, 1, Weapon::Axe);
    f.go(&one);
    assert_eq!(hurt(&f, DOOR), None);
    round(&f);
    assert_eq!(why(&f, PLAYER, &one), door(DoorRefusal::BlowsSpent));
}

/// A ação declarada no mesmo Tick de outra tem os golpes dela.
#[test]
fn a_new_attack_has_its_own_blows() {
    let mut f = Fight::on(MAP, Mode::Simplified, &both());
    let one = hit(1, DOOR, 14, Weapon::Axe);
    f.go(&attack(1, (2, 1, 2), false, false));
    f.go(&one);
    f.go(&Intent::Complete { piece: 1 });
    f.go(&attack(1, (2, 1, 2), false, false));
    f.go(&one);
    assert_eq!(left(&f), 5);
}

/// Quebrada longe do grupo, ele a tem por trancada até a ver; e nela não se bate mais, nem por evento.
#[test]
fn a_door_broken_out_of_sight_keeps_the_old_news() {
    for (at, sees) in [(p(420, 450), true), (p(100, 50), false)] {
        let mut f = calm(&[(1, mine(at.x(), at.y())), (4, theirs(580, 450))]);
        f.go(&Intent::AdjustDoor {
            wall: DOOR,
            make: usual(),
            left: None,
            told: Some(true),
        });
        let mut events = f.go(&hit(4, DOOR, 40, Weapon::Axe));
        let told = f.board.doors().condition(&f.map, DOOR).map(|c| c.told);
        assert_eq!(told, Some(!sees));
        round(&f);
        events[0].seq += 1;
        if let EventKind::DoorStruck { told, .. } = &mut events[0].kind {
            *told = None;
        }
        let got = apply(&mut f.board.clone(), &f.map, &events[0]);
        assert_eq!(got, Err(ApplyError::Mismatch));
    }
}
