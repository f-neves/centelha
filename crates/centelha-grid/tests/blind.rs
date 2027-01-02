//! A peça desmaiada não dá vista ao grupo (ADR 0021, item 4): ela segue na vista, no lugar dela, e o que só ela veria fica de
//! fora até ela acordar.

mod table;

use centelha_grid::Point;
use centelha_grid::board::number::{self, renumber_intent};
use centelha_grid::board::view::{
    Audience, LastSeen, Memory, SeenPiece, project, project_with, seen_now,
};
use centelha_grid::board::{
    Board, EventKind, HpGesture, Intent, Owner, Role, Vitals, preview, undo_piece, validate, wire,
};
use centelha_grid::clock::Mode;
use centelha_grid::door::DoorAction;
use centelha_grid::map::{DoorState, Map};
use centelha_grid::tick::Order;
use centelha_grid::wounds::{Harm, Wounds};
use proptest::prelude::*;
use table::{MAP, World, arb_pick, bad, intent_of, p, piece};

const GM: Role = Role::Master;
const KEY: &str = "000102030405060708090a0b0c0d0e0f";

fn the_map() -> Map {
    Map::from_json(MAP).unwrap_or_else(|e| bad(&format!("{e}")))
}

fn hurt(piece: u32, n: i32) -> Intent {
    let gesture = HpGesture::Hurt(Harm::Lethal, n);
    Intent::Hp { piece, gesture }
}

fn heal(piece: u32, n: i32) -> Intent {
    let gesture = HpGesture::Heal(n);
    Intent::Hp { piece, gesture }
}

fn door(wall: usize, action: DoorAction) -> Intent {
    Intent::Door {
        piece: None,
        wall,
        action,
    }
}

fn walk(piece: u32, dest: Point) -> Intent {
    let order = Order::GoTo {
        dest,
        speed: 100,
        jump: false,
    };
    Intent::Order { piece, order }
}

/// As peças dadas, cada uma com 30 de Vida, todas na luta, e a porta comum aberta. A 1, em frente à porta, vê a 4 do outro lado; a
/// 2, na mesma sala, não.
fn scene(pieces: &[(u32, i32, i32, Owner)]) -> (Map, World) {
    let m = the_map();
    let mut w = World::new(Board::new(&m, Mode::Pgr), &m);
    for &(id, x, y, owner) in pieces {
        let it = Intent::PlaceWithHp {
            piece: id,
            body: piece(x, y, owner),
            hp: Wounds::new(30, 0, 0, 0).unwrap_or_else(|e| bad(&format!("{e:?}"))),
            hidden: false,
        };
        act(&mut w, &m, &it);
    }
    let rolls = pieces.iter().map(|q| (q.0, 12, 1)).collect();
    act(&mut w, &m, &Intent::Initiative { rolls });
    for _ in 0..14 {
        act(&mut w, &m, &Intent::CloseTick);
    }
    act(&mut w, &m, &door(1, DoorAction::Open));
    w.lots.clear();
    (m, w)
}

const ONE: (u32, i32, i32, Owner) = (1, 300, 450, Owner::Player(7));
const TWO: (u32, i32, i32, Owner) = (2, 300, 800, Owner::Player(8));
const FOE: (u32, i32, i32, Owner) = (4, 650, 450, Owner::Master);

/// Faz o gesto e diz quantos lotes ele mandou.
fn act(w: &mut World, m: &Map, it: &Intent) -> usize {
    let n = w.lots.len();
    assert!(w.act(m, GM, it, false), "{it:?}");
    w.lots.len() - n
}

fn seen(w: &World, id: u32) -> Option<&SeenPiece> {
    w.view.pieces.iter().find(|q| q.piece == id)
}

fn ids(w: &World) -> Vec<u32> {
    w.view.pieces.iter().map(|q| q.piece).collect()
}

fn shown_door(w: &World, wall: usize) -> Option<DoorState> {
    w.view
        .doors
        .iter()
        .find(|d| d.wall == wall)
        .map(|d| d.state)
}

/// O grupo de dois: some o que só a caída via, com a marca de onde estava, e ela fica, com a Vida. Ao acordar, volta tudo na hora.
#[test]
fn the_party_loses_only_what_she_alone_saw() {
    let near = (3, 300, 650, Owner::Master);
    let (m, mut w) = scene(&[ONE, TWO, near, FOE]);
    assert_eq!(ids(&w), [1, 2, 3, 4]);
    let floor = w.view.floor.clone();
    assert_eq!(act(&mut w, &m, &hurt(1, 30)), 1);
    assert_eq!(ids(&w), [1, 2, 3]);
    let mark = LastSeen {
        piece: 4,
        pos: p(650, 450),
        tick: w.view.tick,
        hold: None,
    };
    assert_eq!(w.view.marks, [mark]);
    let hers = seen(&w, 1).unwrap_or_else(|| bad("a caída saiu da vista"));
    assert!(hers.vitals.faint && hers.vitals.hp.is_some() && hers.own.is_some());
    assert_eq!((hers.pos, &w.view.floor), (p(300, 450), &floor));
    // o que ela já via da outra sala não se perde, e o que muda lá não chega
    let far = Intent::Reposition {
        piece: 4,
        to: p(700, 480),
    };
    assert_eq!(act(&mut w, &m, &far), 0);
    assert_eq!(act(&mut w, &m, &heal(1, 1)), 1);
    assert_eq!(seen(&w, 4).map(|q| q.pos), Some(p(700, 480)));
    assert_eq!(w.view.marks, []);
}

/// Sozinha, ou com todos no chão: sobram as próprias peças, no lugar, e o que já se explorou.
#[test]
fn with_everyone_down_only_the_own_pieces_stay() {
    for party in [vec![ONE], vec![ONE, TWO]] {
        let mut all = party.clone();
        all.extend([(3, 300, 650, Owner::Master), FOE]);
        let (m, mut w) = scene(&all);
        for q in &party {
            act(&mut w, &m, &hurt(q.0, 45));
        }
        let own: Vec<u32> = party.iter().map(|q| q.0).collect();
        assert_eq!(ids(&w), own);
        assert_eq!(w.view.marks.len(), 2);
        assert_eq!(shown_door(&w, 1), Some(DoorState::Open));
        assert!(
            w.view
                .floor
                .as_ref()
                .is_some_and(|f| f.known().has_point(p(300, 700)))
        );
        assert!(seen_now(&w.board, &m, Audience::Players).doors.is_empty());
        // levada pelo Mestre no escuro, a própria peça aparece no lugar novo, e nada em volta
        let to = p(700, 700);
        act(&mut w, &m, &Intent::Reposition { piece: 1, to });
        assert_eq!(seen(&w, 1).map(|q| q.pos), Some(to));
        assert_eq!(ids(&w), own);
        let known = |at| {
            w.view
                .floor
                .as_ref()
                .is_some_and(|f| f.known().has_point(at))
        };
        assert!(known(to) && !known(p(900, 700)));
        // a página que se religa: com a vista guardada, a mesma; sem ela, nada do que se viu
        let text = wire::view_to_json(&w.view).unwrap_or_default();
        let kept = wire::view_from_json(&text).unwrap_or_else(|e| bad(&format!("{e:?}")));
        let again = project_with(&w.board, &m, Audience::Players, Memory::View(&kept));
        assert_eq!(again, w.view);
        let blank = project(&w.board, &m, Audience::Players, None);
        assert_eq!((blank.pieces, blank.marks), (w.view.pieces.clone(), vec![]));
        // acordada, ela vê de novo na mesma hora, sem sair do lugar
        act(&mut w, &m, &heal(1, 40));
        let floor = w.view.floor.as_ref();
        assert!(floor.is_some_and(|f| f.known().has_point(p(900, 700))));
        assert!(ids(&w).contains(&4));
    }
}

/// Ela cai no meio do caminho de um inimigo: a marca fica onde ele foi visto por último, e o resto do caminho não chega.
#[test]
fn she_falls_while_the_foe_walks() {
    let (m, w) = scene(&[ONE, TWO, FOE]);
    // os dois mundos só diferem em para onde ele vai depois da queda
    let ends = [p(800, 450), p(650, 300)].map(|then| {
        let mut w = w.clone();
        act(&mut w, &m, &walk(4, p(900, 450)));
        act(&mut w, &m, &Intent::CloseTick);
        let last = seen(&w, 4)
            .map(|q| q.pos)
            .unwrap_or_else(|| bad("a 4 sumiu"));
        assert_ne!(last, p(650, 450));
        act(&mut w, &m, &hurt(1, 30));
        assert_eq!(act(&mut w, &m, &walk(4, then)), 0);
        for _ in 0..3 {
            act(&mut w, &m, &Intent::CloseTick);
        }
        assert_eq!(w.board.pieces().get(4).map(|q| q.pos), Some(then));
        assert_eq!(w.view.marks.first().map(|k| k.pos), Some(last));
        w
    });
    assert_eq!(ends[0].lots, ends[1].lots);
    assert_eq!(ends[0].view, ends[1].view);
}

/// A porta que só ela via fica como o grupo a viu, e a secreta que se abre na frente dela não se revela.
#[test]
fn the_doors_in_front_of_her() {
    let (m, mut w) = scene(&[ONE, FOE]);
    let known = |w: &World| w.board.doors().get(2).map(|d| (d.state, d.revealed));
    let mut awake = w.clone();
    assert!(act(&mut awake, &m, &door(2, DoorAction::Open)) > 0);
    assert_eq!(known(&awake), Some((DoorState::Open, true)));
    act(&mut w, &m, &hurt(1, 30));
    assert_eq!(act(&mut w, &m, &door(1, DoorAction::Close)), 0);
    assert_eq!(shown_door(&w, 1), Some(DoorState::Open));
    assert_eq!(act(&mut w, &m, &door(2, DoorAction::Open)), 0);
    assert_eq!(known(&w), Some((DoorState::Open, false)));
    act(&mut w, &m, &heal(1, 5));
    assert_eq!(shown_door(&w, 1), Some(DoorState::Closed));
}

/// A chave que se vê com a mão na porta: a desmaiada ao pé dela não a conta.
#[test]
fn the_key_under_her_hand() {
    let keyed = r#""estado": "fechada", "secreta": false, "quem_abre": "todos", "chave": true}"#;
    let plain = r#""estado": "fechada", "secreta": false, "quem_abre": "todos"}"#;
    let text = MAP.replacen(plain, keyed, 1);
    let text = text.replacen(r#""version": 4"#, r#""version": 5"#, 1);
    let m = Map::from_json(&text).unwrap_or_else(|e| bad(&format!("{e}")));
    let mut w = World::new(Board::new(&m, Mode::Pgr), &m);
    let place = Intent::PlaceWithHp {
        piece: 1,
        body: piece(450, 450, Owner::Player(7)),
        hp: Wounds::new(30, 0, 0, 0).unwrap_or_else(|e| bad(&format!("{e:?}"))),
        hidden: false,
    };
    act(&mut w, &m, &place);
    let key = |w: &World| w.view.doors.iter().any(|d| d.key);
    assert!(key(&w));
    act(&mut w, &m, &hurt(1, 30));
    assert!(!key(&w));
}

/// Desfazer e refazer a queda, no combate e só na peça, e duas vezes seguidas: a vista de cada ponto é a que era.
#[test]
fn undoing_the_fall_gives_the_same_view() {
    let (m, mut w) = scene(&[ONE, TWO, FOE]);
    let first = w.view.clone();
    let to = p(660, 460);
    act(&mut w, &m, &Intent::Reposition { piece: 4, to });
    let up = w.view.clone();
    act(&mut w, &m, &hurt(1, 30));
    let down = w.view.clone();
    assert_eq!(ids(&w), [1, 2]);
    for _ in 0..2 {
        w.turn(&m, true);
        assert_eq!(w.view, up);
        w.turn(&m, true);
        assert_eq!(w.view, first);
        w.turn(&m, false);
        assert_eq!(w.view, up);
        w.turn(&m, false);
        assert_eq!(w.view, down);
    }
    let (events, board) =
        undo_piece(&w.base, &m, GM, &w.log, 1).unwrap_or_else(|e| bad(&format!("{e}")));
    w.board = board;
    w.send(&m, &events);
    assert_eq!(w.view, up);
}

/// A que já estava no chão, e o enxame, não caem ao desmaiar, e deixam de ver do mesmo jeito: quem seguia o que só eles viam vai
/// até a marca.
#[test]
fn whoever_does_not_fall_goes_blind_too() {
    let (m, mut w) = scene(&[ONE, TWO, FOE]);
    act(&mut w, &m, &Intent::Down { piece: 1 });
    let order = Order::Follow {
        target: 4,
        speed: 100,
    };
    act(&mut w, &m, &Intent::Order { piece: 2, order });
    let mut stays = w.clone();
    let events = validate(&w.board, &m, GM, &hurt(1, 30)).unwrap_or_else(|e| bad(&format!("{e}")));
    let to_mark = |k: &EventKind| matches!(k, EventKind::Ordered { piece: 2, order: Order::GoTo { dest, .. } } if *dest == p(650, 450));
    assert!(matches!(
        events[0].kind,
        EventKind::HpSet { fell: false, .. }
    ));
    assert!(events.iter().any(|e| to_mark(&e.kind)), "{events:?}");
    act(&mut w, &m, &hurt(1, 30));
    assert_eq!(ids(&w), [1, 2]);
    // e pelo "não desmaia" que se desliga
    let up = |on| Intent::StaysUp { piece: 1, on };
    act(&mut stays, &m, &up(true));
    act(&mut stays, &m, &hurt(1, 30));
    assert_eq!(ids(&stays), [1, 2, 4]);
    let events =
        validate(&stays.board, &m, GM, &up(false)).unwrap_or_else(|e| bad(&format!("{e}")));
    assert!(events.iter().any(|e| to_mark(&e.kind)), "{events:?}");
}

/// O aliado desmaiado também não vê, escondido ou não. A prévia do jogador sabe disso sem a Vida dele.
#[test]
fn the_fainted_ally_is_no_eye() {
    let ally = (5, 300, 450, Owner::Master);
    // a 2 no canto, de onde não vê a porta aberta
    let corner = (2, 60, 50, Owner::Player(8));
    let (m, mut w) = scene(&[corner, ally, FOE]);
    let friend = Intent::Ally {
        piece: 5,
        shows_intents: false,
    };
    act(&mut w, &m, &friend);
    let (players, origin) = w.board.doors().players_map(&m);
    let near = |w: &World| {
        let here = preview::doors_in_sight(&w.view, &players).into_iter();
        let here: std::collections::BTreeSet<usize> = here.map(|d| origin[d][0]).collect();
        let there = seen_now(&w.board, &m, Audience::Players).doors;
        assert_eq!(here, there);
        here.contains(&1)
    };
    assert_eq!(ids(&w), [2, 4, 5]);
    assert!(near(&w));
    act(&mut w, &m, &hurt(5, 30));
    let hers = seen(&w, 5).map(|q| (q.vitals.faint, q.vitals.hp));
    assert_eq!((ids(&w), hers), (vec![2, 5], Some((true, None))));
    assert!(!near(&w));
    act(
        &mut w,
        &m,
        &Intent::Hide {
            piece: 5,
            mark: false,
        },
    );
    assert_eq!(ids(&w), [2]);
}

/// O que o jogador ouve do servidor.
fn told(w: &World, it: &Intent) -> String {
    let key = number::Key::from_hex(KEY).unwrap_or_else(|| bad("chave"));
    let it = renumber_intent(it, &|id| number::to_audience(&key, Audience::Players, id));
    let it = wire::intent_to_json(&it).unwrap_or_default();
    let bytes = w.board.encode().unwrap_or_default();
    let reply = wire::player_intent_seen(&bytes, MAP, "jogador:7", &it, KEY, "chao");
    let reply: serde_json::Value = serde_json::from_str(&reply).unwrap_or_default();
    reply["jogador"].to_string()
}

fn is_faint(b: &Board, id: u32) -> bool {
    b.vitals().get(id).is_some_and(Vitals::is_faint)
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(600))]

    /// Dois mundos com o grupo inteiro no chão: no segundo, os inimigos fazem o que quiserem e as portas comuns mexem. O grupo
    /// recebe o mesmo dos dois, lote por lote, também nos Ticks, no desfazer e no refazer.
    #[test]
    fn in_the_dark_two_worlds_are_one(
        steps in prop::collection::vec((arb_pick(), 0..8_u8, 1..40_i32, arb_pick()), 1..16),
    ) {
        let (m, mut a) = scene(&[ONE, TWO, (3, 300, 650, Owner::Master), FOE]);
        for id in [1, 2] {
            act(&mut a, &m, &hurt(id, 40));
        }
        a.done.clear();
        a.lots.clear();
        let mut b = a.clone();
        for (pick, what, n, asked) in &steps {
            let foe = [3, 4][pick.1 % 2];
            let only = match what {
                0..=3 => intent_of(&b.board, &[3, 4], pick),
                4 => hurt(foe, *n),
                5 => door([1, 6][pick.1 % 2], if n % 2 == 0 { DoorAction::Open } else { DoorAction::Close }),
                _ => Intent::CloseTick,
            };
            // o aliado é olho do grupo, revelar é contar, e o Tick é dos dois
            let shared = matches!(only, Intent::CloseTick);
            let told_to_all = matches!(only, Intent::Ally { .. } | Intent::Door { action: DoorAction::Reveal, .. });
            if shared {
                prop_assert_eq!(a.act(&m, GM, &only, false), b.act(&m, GM, &only, false));
            } else if !told_to_all && b.act(&m, GM, &only, true) {
                a.undone.clear();
            }
            if *what == 7 {
                for back in [true, false] {
                    prop_assert_eq!(a.turn_shared(&m, back), b.turn_shared(&m, back));
                }
            }
            prop_assert_eq!(&a.view, &b.view, "{:?}", only);
            prop_assert_eq!(&a.lots, &b.lots, "{:?}", only);
            let it = intent_of(&a.board, &[1, 2], asked);
            prop_assert_eq!(told(&a, &it), told(&b, &it), "{:?}", it);
        }
    }

    /// Em qualquer ponto de uma partida, desmaiar e desfazer deixa a vista como estava, e desmaiar nunca mostra nada novo.
    #[test]
    fn fainting_only_takes_away(
        steps in prop::collection::vec(arb_pick(), 1..14),
        who in 1..3_u32,
    ) {
        let (m, mut w) = scene(&[ONE, TWO, (3, 300, 650, Owner::Master), FOE]);
        for pick in &steps {
            w.act(&m, GM, &intent_of(&w.board, &[1, 2, 3, 4], pick), false);
        }
        prop_assume!(w.board.pieces().contains(who) && w.board.vitals().contains(who));
        prop_assume!(!is_faint(&w.board, who));
        let before = w.view.clone();
        act(&mut w, &m, &hurt(who, 30));
        for q in ids(&w) {
            prop_assert!(before.pieces.iter().any(|b| b.piece == q), "{q}");
        }
        for (d, was) in w.view.doors.iter().zip(&before.doors) {
            prop_assert_eq!((d.wall, d.state), (was.wall, was.state));
        }
        prop_assert!(w.turn(&m, true).is_some());
        let sees = |v: &centelha_grid::board::view::View| {
            (v.pieces.clone(), v.doors.clone(), v.marks.clone(), v.tick)
        };
        prop_assert_eq!(sees(&w.view), sees(&before));
    }
}
