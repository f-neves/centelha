//! A porta que uma peça à vista entrega: o grupo vê a peça por uma porta que a vista dava como fechada, e a vista passa a dá-la
//! como aberta. Só se não podia ser por outra, e sem dizer nada além do que a vista já mostrava.
#![allow(dead_code)]

mod table;

use centelha_grid::board::view::{Audience, Memory, View, project_with};
use centelha_grid::board::{Board, Intent, Owner, Role, apply, validate};
use centelha_grid::clock::Mode;
use centelha_grid::door::DoorAction;
use centelha_grid::map::{DoorState, Map};
use proptest::prelude::*;
use table::{MAP, bad, p, piece};

const ME: Owner = Owner::Player(7);

#[derive(Clone)]
struct Eyes {
    map: Map,
    board: Board,
    view: View,
}

impl Eyes {
    fn new(map: &str) -> Self {
        let map = Map::from_json(map).unwrap_or_else(|e| bad(&format!("{e}")));
        let board = Board::new(&map, Mode::Pgr);
        let view = project_with(&board, &map, Audience::Players, Memory::Floor);
        Self { map, board, view }
    }

    fn act(&mut self, intent: &Intent) -> bool {
        let Ok(events) = validate(&self.board, &self.map, Role::Master, intent) else {
            return false;
        };
        for e in &events {
            apply(&mut self.board, &self.map, e).unwrap_or_else(|e| bad(&format!("{e}")));
        }
        self.look();
        true
    }

    fn look(&mut self) {
        let memory = Memory::View(&self.view);
        self.view = project_with(&self.board, &self.map, Audience::Players, memory);
    }

    fn put(&mut self, id: u32, x: i32, y: i32, owner: Owner) -> bool {
        let body = piece(x, y, owner);
        self.act(&Intent::Place { piece: id, body })
    }

    fn to(&mut self, id: u32, x: i32, y: i32) -> bool {
        self.act(&Intent::Reposition {
            piece: id,
            to: p(x, y),
        })
    }

    fn door(&mut self, wall: usize, open: bool) -> bool {
        let action = if open {
            DoorAction::Open
        } else {
            DoorAction::Close
        };
        self.act(&Intent::Door {
            piece: None,
            wall,
            action,
        })
    }

    fn sees(&self, id: u32) -> bool {
        self.view.pieces.iter().any(|q| q.piece == id)
    }

    /// O estado na vista, pelas pontas: a secreta que o grupo não conhece muda os números.
    fn state(&self, wall: usize) -> Option<DoorState> {
        let w = self.map.walls().get(wall)?;
        let mut doors = self.view.doors.iter();
        doors.find(|d| d.ends == (w.a(), w.b())).map(|d| d.state)
    }
}

/// O caso da mesa: a porta 6 aberta sem ninguém ver, e a peça do Mestre atrás dela, à vista por um pedaço do vão.
#[test]
fn a_piece_seen_through_the_door_gives_it_away() {
    let mut t = Eyes::new(MAP);
    assert!(t.put(2, 344, 149, ME));
    assert!(t.door(6, true));
    assert_eq!(t.state(6), Some(DoorState::Closed));
    assert!(t.put(9, 100, 30, Owner::Master));
    assert!(t.sees(9));
    assert_eq!(t.state(6), Some(DoorState::Open));
    // a peça some, e o grupo lembra a porta aberta
    assert!(t.to(9, 800, 800));
    assert!(!t.sees(9));
    assert_eq!(t.state(6), Some(DoorState::Open));
    // a que se vê sem porta nenhuma não entrega
    let mut t = Eyes::new(MAP);
    assert!(t.put(2, 344, 149, ME) && t.door(6, true));
    assert!(t.put(9, 400, 300, Owner::Master));
    assert!(t.sees(9));
    assert_eq!(t.state(6), Some(DoorState::Closed));
}

/// Uma sala atrás de `x = 500`, com duas portas vizinhas, 1 e 2, fechadas no mapa. Os biombos tapam o meio dos dois vãos a
/// quem está em (300, 500).
const TWINS: &str = r#"{"version":4,"nome":"m","fonte":"Centelha","licenca":"x","largura":1000,"altura":1000,"regioes":[],"beiras":[],"muros":[
    {"de":[500,0],"ate":[500,400],"espessura":10,"tapa":true},
    {"de":[500,400],"ate":[500,500],"espessura":10,"tipo":"porta","estado":"fechada","secreta":false,"quem_abre":"todos"},
    {"de":[500,500],"ate":[500,600],"espessura":10,"tipo":"porta","estado":"fechada","secreta":false,"quem_abre":"todos"},
    {"de":[500,600],"ate":[500,1000],"espessura":10,"tapa":true},
    {"de":[460,430],"ate":[460,470],"espessura":10,"tapa":true},
    {"de":[460,530],"ate":[460,570],"espessura":10,"tapa":true}]}"#;

/// Com duas portas possíveis, nenhuma sai: a vista é a mesma, esteja aberta uma, a outra ou as duas.
#[test]
fn a_doubt_between_two_doors_marks_neither() {
    let walk = |open: &[usize]| {
        let mut t = Eyes::new(TWINS);
        assert!(t.put(1, 300, 500, ME));
        assert!(open.iter().all(|&w| t.door(w, true)));
        assert!(t.put(9, 700, 500, Owner::Master));
        assert!(t.sees(9));
        t
    };
    let (one, other, both) = (walk(&[1]), walk(&[2]), walk(&[1, 2]));
    assert_eq!(one.state(1), Some(DoorState::Closed));
    assert_eq!(one.state(2), Some(DoorState::Closed));
    assert_eq!(one.view, other.view);
    assert_eq!(one.view, both.view);
}

/// A altura da peça não muda a resposta: a alta também se vê por cima do muro baixo ao lado da porta, a baixa só pelo vão, e a
/// vista não diz qual é qual.
#[test]
fn the_height_of_the_piece_is_not_told() {
    let low = r#"{"version":4,"nome":"m","fonte":"Centelha","licenca":"x","largura":1000,"altura":1000,"regioes":[],"beiras":[],"muros":[
        {"de":[500,0],"ate":[500,400],"espessura":10,"tapa":true,"base":0,"topo":200},
        {"de":[500,400],"ate":[500,500],"espessura":10,"tipo":"porta","estado":"fechada","secreta":false,"quem_abre":"todos"},
        {"de":[500,500],"ate":[500,1000],"espessura":10,"tapa":true},
        {"de":[460,416],"ate":[460,436],"espessura":10,"tapa":true}]}"#;
    let walk = |height: i32, open: bool| {
        let mut t = Eyes::new(low);
        assert!(t.put(1, 300, 330, ME));
        assert!(!open || t.door(1, true));
        assert_eq!(t.state(1), Some(DoorState::Closed));
        let mut body = piece(700, 480, Owner::Master);
        body.height = height;
        assert!(t.act(&Intent::Place { piece: 9, body }));
        t
    };
    // com a porta fechada, só a alta se vê
    assert!(!walk(150, false).sees(9) && walk(900, false).sees(9));
    let (short, tall) = (walk(150, true), walk(900, true));
    assert!(short.sees(9));
    assert_eq!(short.view, tall.view);
}

/// Só o aliado escondido vê a peça: a porta por onde ele a vê não sai.
#[test]
fn a_hidden_ally_gives_no_door_away() {
    let mut t = Eyes::new(MAP);
    assert!(t.put(2, 344, 900, ME) && t.door(6, true));
    let body = piece(344, 149, Owner::Master);
    assert!(t.act(&Intent::PlaceHidden { piece: 8, body }));
    assert!(t.act(&Intent::Ally {
        piece: 8,
        shows_intents: false,
    }));
    assert!(t.put(9, 100, 30, Owner::Master));
    assert!(t.sees(9));
    assert_eq!(t.state(6), Some(DoorState::Closed));
}

/// Duas portas em fila: a peça só se vê com as duas abertas, e as duas saem.
#[test]
fn doors_in_a_row_come_together() {
    let row = r#"{"version":4,"nome":"m","fonte":"Centelha","licenca":"x","largura":1000,"altura":1000,"regioes":[],"beiras":[],"muros":[
        {"de":[500,0],"ate":[500,400],"espessura":10,"tapa":true},
        {"de":[500,400],"ate":[500,500],"espessura":10,"tipo":"porta","estado":"fechada","secreta":false,"quem_abre":"todos"},
        {"de":[500,500],"ate":[500,1000],"espessura":10,"tapa":true},
        {"de":[700,0],"ate":[700,400],"espessura":10,"tapa":true},
        {"de":[700,400],"ate":[700,500],"espessura":10,"tipo":"porta","estado":"fechada","secreta":false,"quem_abre":"todos"},
        {"de":[700,500],"ate":[700,1000],"espessura":10,"tapa":true},
        {"de":[460,440],"ate":[460,460],"espessura":10,"tapa":true}]}"#;
    let mut t = Eyes::new(row);
    assert!(t.put(1, 300, 450, ME));
    assert!(t.door(1, true) && t.door(4, true));
    assert_eq!(t.state(1), Some(DoorState::Closed));
    assert_eq!(t.state(4), Some(DoorState::Closed));
    assert!(t.put(9, 800, 500, Owner::Master));
    assert!(t.sees(9));
    assert_eq!(t.state(1), Some(DoorState::Open));
    assert_eq!(t.state(4), Some(DoorState::Open));
}

/// Salas em volta de um corredor, com muros baixos por cima dos quais só a peça alta se vê.
const ROOMS: &str = r#"{"version":4,"nome":"m","fonte":"Centelha","licenca":"x","largura":1000,"altura":1000,"regioes":[],"beiras":[],"muros":[
    {"de":[400,0],"ate":[400,200],"espessura":10,"tapa":true},
    {"de":[400,200],"ate":[400,300],"espessura":10,"tipo":"porta","estado":"fechada","secreta":false,"quem_abre":"todos"},
    {"de":[400,300],"ate":[400,400],"espessura":10,"tipo":"porta","estado":"fechada","secreta":false,"quem_abre":"todos"},
    {"de":[400,400],"ate":[400,700],"espessura":10,"tapa":true,"base":0,"topo":200},
    {"de":[400,700],"ate":[400,800],"espessura":10,"tipo":"porta","estado":"aberta","secreta":false,"quem_abre":"todos"},
    {"de":[400,800],"ate":[400,1000],"espessura":10,"tapa":true},
    {"de":[600,0],"ate":[600,220],"espessura":10,"tapa":true},
    {"de":[600,220],"ate":[600,320],"espessura":10,"tipo":"porta","estado":"fechada","secreta":false,"quem_abre":"todos"},
    {"de":[600,320],"ate":[600,680],"espessura":10,"tapa":true},
    {"de":[600,680],"ate":[600,780],"espessura":10,"tipo":"porta","estado":"fechada","secreta":false,"quem_abre":"todos"},
    {"de":[600,780],"ate":[600,1000],"espessura":10,"tapa":true},
    {"de":[600,500],"ate":[1000,500],"espessura":10,"tapa":true},
    {"de":[440,220],"ate":[440,380],"espessura":10,"tapa":true},
    {"de":[560,240],"ate":[560,300],"espessura":10,"tapa":true},
    {"de":[560,700],"ate":[560,760],"espessura":10,"tapa":true}]}"#;
const DOORS: [usize; 5] = [1, 2, 4, 7, 9];

/// Um passo; os dois últimos dão a cada mundo a sua porta e a sua altura.
#[derive(Debug, Clone, Copy)]
enum Step {
    To(u32, i32, i32),
    Door(usize, bool),
    Turned(usize, bool, bool),
}

fn step() -> impl Strategy<Value = Step> {
    let at = || 30..970i32;
    prop_oneof![
        3 => (1..3u32, 435..565i32, at()).prop_map(|(id, x, y)| Step::To(id, x, y)),
        4 => (8..10u32, at(), at()).prop_map(|(id, x, y)| Step::To(id, x, y)),
        1 => (0..5usize, any::<bool>()).prop_map(|(k, open)| Step::Door(DOORS[k], open)),
        5 => (0..5usize, any::<bool>(), any::<bool>())
            .prop_map(|(k, a, b)| Step::Turned(DOORS[k], a, b)),
    ]
}

/// A vista sem os estados das portas e sem o chão.
fn shown(v: &View) -> View {
    let mut v = v.clone();
    v.floor = None;
    v.doors.iter_mut().for_each(|d| d.state = DoorState::Closed);
    v
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(600))]

    /// Dois mundos com a mesma vista, que diferem nas portas fora dela e na altura das peças do Mestre: depois de um gesto,
    /// se as peças são as mesmas e nenhum meio de vão mostra diferença, as portas da vista também são.
    #[test]
    fn the_door_tells_no_more_than_the_view(
        steps in prop::collection::vec(step(), 4..24),
        heights in prop::collection::vec(100..500i32, 4),
    ) {
        let mut worlds = [Eyes::new(ROOMS), Eyes::new(ROOMS)];
        for (w, h) in worlds.iter_mut().zip(heights.chunks(2)) {
            prop_assert!(w.put(1, 500, 100, ME) && w.put(2, 500, 900, Owner::Player(8)));
            for ((id, x), &height) in [(8, 100), (9, 900)].into_iter().zip(h) {
                let mut body = piece(x, 100, Owner::Master);
                body.height = height;
                let placed = w.act(&Intent::Place { piece: id, body });
                prop_assert!(placed);
            }
        }
        for s in steps {
            let [a, b] = &mut worlds;
            if a.view != b.view {
                break;
            }
            let before = a.view.clone();
            match s {
                Step::To(id, x, y) => if a.to(id, x, y) != b.to(id, x, y) { break },
                Step::Door(wall, open) => { let _ = (a.door(wall, open), b.door(wall, open)); }
                Step::Turned(wall, x, y) => { let _ = (a.door(wall, x), b.door(wall, y)); }
            }
            // a porta que a vista mostra aberta está aberta, ou é a de antes
            for w in [&*a, &*b] {
                for (now, old) in w.view.doors.iter().zip(&before.doors) {
                    if now.state == DoorState::Open && old.state == DoorState::Closed {
                        let real = w.board.doors().get(now.wall).map(|d| d.state);
                        prop_assert_eq!(real, Some(DoorState::Open));
                    }
                }
            }
            if shown(&a.view) != shown(&b.view) || differs_in_sight(a, b) {
                break;
            }
            prop_assert_eq!(&a.view.doors, &b.view.doors);
        }
    }
}

/// Uma porta cujo meio do vão algum dos dois grupos vê, com estados diferentes: isso a vista diz com razão.
fn differs_in_sight(a: &Eyes, b: &Eyes) -> bool {
    let seen = |w: &Eyes, wall: usize| {
        let eyes: Vec<_> = [1, 2]
            .iter()
            .filter_map(|id| w.board.pieces().get(*id))
            .map(|q| centelha_grid::sight::Viewer {
                pos: q.pos,
                radius: q.radius,
                foot: 0,
                height: q.height,
                stance: centelha_grid::stance::Stance::Upright,
            })
            .collect();
        let states = w.board.doors().states();
        centelha_grid::door::sees_gap_middle(&w.map, &states, &eyes, wall)
    };
    DOORS.iter().any(|&wall| {
        let state = |w: &Eyes| w.board.doors().get(wall).map(|d| d.state);
        (state(a), seen(a, wall)) != (state(b), seen(b, wall)) && (seen(a, wall) || seen(b, wall))
    })
}
