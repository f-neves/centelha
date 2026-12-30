//! O chão visto e as portas: o chão atrás de uma porta só chega com ela aberta na vista, e a porta que o Mestre abre ou fecha sem
//! ninguém ver não muda o que o grupo aprende.
#![allow(dead_code)]

mod table;

use centelha_grid::board::view::{Audience, Memory, View, project_with};
use centelha_grid::board::{Board, Intent, Owner, Role, apply, validate};
use centelha_grid::clock::Mode;
use centelha_grid::door::DoorAction;
use centelha_grid::map::{DoorState, Map};
use proptest::prelude::*;
use table::{MAP, bad, p, piece};

/// Uma mesa com o chão na vista.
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

    fn look(&mut self) {
        let memory = Memory::View(&self.view);
        self.view = project_with(&self.board, &self.map, Audience::Players, memory);
    }

    /// O gesto do Mestre; `false` se a mesa o recusa.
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

    fn put(&mut self, id: u32, x: i32, y: i32, owner: Owner) {
        let body = piece(x, y, owner);
        assert!(self.act(&Intent::Place { piece: id, body }));
    }

    fn to(&mut self, id: u32, x: i32, y: i32) {
        assert!(self.act(&Intent::Reposition {
            piece: id,
            to: p(x, y),
        }));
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

    fn knows(&self, x: i32, y: i32) -> bool {
        let cell = |v: i32| usize::try_from(v / 25).unwrap_or(usize::MAX);
        let floor = self.view.floor.as_ref();
        floor.is_some_and(|f| f.known().has(cell(x), cell(y)))
    }

    fn state(&self, wall: usize) -> Option<DoorState> {
        // a secreta que o grupo não conhece muda os números: acha pelas pontas
        let w = self.map.walls().get(wall)?;
        let mut doors = self.view.doors.iter();
        doors.find(|d| d.ends == (w.a(), w.b())).map(|d| d.state)
    }

    /// A vista sem o chão.
    fn rest(&self) -> View {
        View {
            floor: None,
            objects: Vec::new(),
            ..self.view.clone()
        }
    }
}

const ME: Owner = Owner::Player(7);

/// Uma parede em x = 500 com uma porta de 100 cm (muro 1), no estado `state`; o grupo fica à esquerda.
fn one_door(state: &str) -> String {
    format!(
        r#"{{"version":4,"nome":"m","fonte":"Centelha","licenca":"x","largura":1000,"altura":1000,"regioes":[],"beiras":[],"muros":[
        {{"de":[500,0],"ate":[500,400],"espessura":10,"tapa":true}},
        {{"de":[500,400],"ate":[500,500],"espessura":10,"tipo":"porta","estado":"{state}","secreta":false,"quem_abre":"todos"}},
        {{"de":[500,500],"ate":[500,1000],"espessura":10,"tapa":true}},
        {{"de":[440,440],"ate":[440,900],"espessura":10,"tapa":true}}]}}"#
    )
}

/// O caso que caiu na prova dos dois mundos: a porta 6 aberta sem ninguém ver, e a peça que volta para onde vê o vão, mas não o
/// meio dele. A vista diz `fechada`, e o chão atrás dela não chega.
#[test]
fn the_door_opened_out_of_sight_teaches_no_floor() {
    let walk = |open: bool| {
        let mut t = Eyes::new(MAP);
        t.put(2, 344, 149, ME);
        assert!(!open || t.door(6, true));
        t.to(2, 279, 124);
        t.to(2, 344, 149);
        t
    };
    let (a, b) = (walk(false), walk(true));
    assert_eq!(
        b.board.doors().get(6).map(|d| d.state),
        Some(DoorState::Open)
    );
    assert_eq!(b.state(6), Some(DoorState::Closed));
    assert!(![130, 155, 180].iter().any(|&x| b.knows(x, 12)));
    assert_eq!(a.view, b.view);
    // vendo o meio do vão, o estado e o chão chegam juntos
    let mut b = b;
    b.to(2, 300, 60);
    assert_eq!(b.state(6), Some(DoorState::Open));
    assert!(b.knows(180, 60));
}

/// A peça parada em frente à porta: abri-la ensina o chão de trás no mesmo gesto em que a vista a dá como aberta.
#[test]
fn opening_in_sight_teaches_at_once() {
    let mut t = Eyes::new(&one_door("fechada"));
    t.put(1, 300, 300, ME);
    assert!(!t.knows(700, 560));
    assert!(t.door(1, true));
    assert_eq!(t.state(1), Some(DoorState::Open));
    assert!(t.knows(700, 560));
}

/// O contrário: o grupo a crê aberta. De onde não se vê o meio do vão, o chão novo atrás dela não chega, esteja ela aberta ou
/// fechada de verdade: a falta dele não conta que ela se fechou.
#[test]
fn the_door_closed_out_of_sight_is_not_told() {
    let walk = |shut: bool| {
        let mut t = Eyes::new(&one_door("aberta"));
        t.put(1, 380, 800, ME);
        assert!(!shut || t.door(1, false));
        // atrás do biombo: vê um pedaço do vão, e o meio não
        t.to(1, 380, 455);
        t
    };
    let (open, shut) = (walk(false), walk(true));
    assert_eq!(
        shut.board.doors().get(1).map(|d| d.state),
        Some(DoorState::Closed)
    );
    assert_eq!(shut.state(1), open.state(1));
    assert_eq!(open.view, shut.view);
    // nem o chão de trás da que está fechada, que ninguém viu
    let beyond = (0..40).flat_map(|j| (21..40).map(move |i| (i * 25, j * 25)));
    assert!(!beyond.clone().any(|(x, y)| shut.knows(x, y)));
    // um aliado escondido que vê o meio do vão não muda nada
    let mut ally = Eyes::new(&one_door("aberta"));
    let body = piece(300, 300, Owner::Master);
    assert!(ally.act(&Intent::PlaceHidden { piece: 9, body }));
    assert!(ally.act(&Intent::Ally {
        piece: 9,
        shows_intents: false,
    }));
    ally.put(1, 380, 800, ME);
    ally.to(1, 380, 455);
    assert_eq!(ally.view, open.view);
    // à vista do meio do vão, o chão de trás chega
    let mut open = open;
    open.to(1, 300, 300);
    assert!(beyond.clone().any(|(x, y)| open.knows(x, y)));
}

/// A porta que só se vê por outra que se abriu sem ninguém ver não conta como vista; nem a que só um aliado escondido vê.
#[test]
fn a_door_counts_only_through_what_the_view_shows() {
    let two = r#"{"version":4,"nome":"m","fonte":"Centelha","licenca":"x","largura":1000,"altura":1000,"regioes":[],"beiras":[],"muros":[
        {"de":[500,0],"ate":[500,400],"espessura":10,"tapa":true},
        {"de":[500,400],"ate":[500,500],"espessura":10,"tipo":"porta","estado":"aberta","secreta":false,"quem_abre":"todos"},
        {"de":[500,500],"ate":[500,1000],"espessura":10,"tapa":true},
        {"de":[700,0],"ate":[700,400],"espessura":10,"tapa":true},
        {"de":[700,400],"ate":[700,500],"espessura":10,"tipo":"porta","estado":"aberta","secreta":false,"quem_abre":"todos"},
        {"de":[700,500],"ate":[700,1000],"espessura":10,"tapa":true}]}"#;
    let mut t = Eyes::new(two);
    t.put(1, 200, 450, ME);
    assert!(t.knows(600, 450) && t.knows(900, 450));
    // e do outro lado, em que a de número maior vem na frente
    let mut t = Eyes::new(two);
    t.put(1, 900, 450, ME);
    assert!(t.knows(600, 450) && t.knows(200, 450));
    let mut t = Eyes::new(two);
    assert!(t.door(1, false));
    t.put(1, 200, 450, ME);
    assert!(!t.knows(600, 450) && !t.knows(900, 450));
    // aberta a da frente, entram as duas salas
    assert!(t.door(1, true));
    assert!(t.knows(600, 450) && t.knows(900, 450));
}

/// Quatro salas em volta de um corredor, com portas abertas e fechadas, e o grupo no corredor.
const ROOMS: &str = r#"{"version":4,"nome":"m","fonte":"Centelha","licenca":"x","largura":1000,"altura":1000,"regioes":[],"beiras":[],"muros":[
    {"de":[400,0],"ate":[400,200],"espessura":10,"tapa":true},
    {"de":[400,200],"ate":[400,300],"espessura":10,"tipo":"porta","estado":"aberta","secreta":false,"quem_abre":"todos"},
    {"de":[400,300],"ate":[400,700],"espessura":10,"tapa":true},
    {"de":[400,700],"ate":[400,800],"espessura":10,"tipo":"porta","estado":"fechada","secreta":false,"quem_abre":"todos"},
    {"de":[400,800],"ate":[400,1000],"espessura":10,"tapa":true},
    {"de":[600,0],"ate":[600,220],"espessura":10,"tapa":true},
    {"de":[600,220],"ate":[600,320],"espessura":10,"tipo":"porta","estado":"fechada","secreta":false,"quem_abre":"todos"},
    {"de":[600,320],"ate":[600,680],"espessura":10,"tapa":true},
    {"de":[600,680],"ate":[600,780],"espessura":10,"tipo":"porta","estado":"aberta","secreta":false,"quem_abre":"todos"},
    {"de":[600,780],"ate":[600,1000],"espessura":10,"tapa":true},
    {"de":[0,500],"ate":[150,500],"espessura":10,"tapa":true},
    {"de":[150,500],"ate":[250,500],"espessura":10,"tipo":"porta","estado":"aberta","secreta":false,"quem_abre":"todos"},
    {"de":[250,500],"ate":[400,500],"espessura":10,"tapa":true},
    {"de":[600,500],"ate":[750,500],"espessura":10,"tapa":true},
    {"de":[750,500],"ate":[850,500],"espessura":10,"tipo":"porta","estado":"fechada","secreta":false,"quem_abre":"todos"},
    {"de":[850,500],"ate":[1000,500],"espessura":10,"tapa":true}]}"#;
const DOORS: [usize; 6] = [1, 3, 6, 8, 11, 14];

#[derive(Debug, Clone, Copy)]
enum Step {
    To(u32, i32, i32),
    Door(usize, bool),
    Tick,
    /// A porta, ou o aliado escondido, só no segundo mundo.
    Only(usize, bool),
    Ally(i32, i32),
}

fn step() -> impl Strategy<Value = Step> {
    prop_oneof![
        6 => (1..3u32, 30..970i32, 30..970i32).prop_map(|(id, x, y)| Step::To(id, x, y)),
        1 => (0..6usize, any::<bool>()).prop_map(|(k, open)| Step::Door(DOORS[k], open)),
        1 => Just(Step::Tick),
        5 => (0..6usize, any::<bool>()).prop_map(|(k, open)| Step::Only(DOORS[k], open)),
        1 => (30..970i32, 30..970i32).prop_map(|(x, y)| Step::Ally(x, y)),
    ]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(600))]

    /// Enquanto o resto da vista é igual nos dois mundos, o chão também é: portas que só o segundo abriu ou fechou e um aliado
    /// escondido dele não mudam célula nenhuma.
    #[test]
    fn the_floor_tells_no_more_than_the_view(steps in prop::collection::vec(step(), 1..14)) {
        let mut a = Eyes::new(ROOMS);
        a.put(1, 500, 100, ME);
        a.put(2, 500, 900, Owner::Player(8));
        let mut b = a.clone();
        for s in steps {
            match s {
                Step::To(id, x, y) => {
                    let to = Intent::Reposition { piece: id, to: p(x, y) };
                    // o aliado escondido pode estar no lugar
                    if a.act(&to) != b.act(&to) {
                        break;
                    }
                }
                Step::Door(wall, open) => {
                    let _ = (a.door(wall, open), b.door(wall, open));
                }
                Step::Tick => {
                    let tick = Intent::CloseTick;
                    prop_assert_eq!(a.act(&tick), b.act(&tick));
                }
                Step::Only(wall, open) => {
                    b.door(wall, open);
                }
                Step::Ally(x, y) => {
                    let body = piece(x, y, Owner::Master);
                    if b.act(&Intent::PlaceHidden { piece: 9, body }) {
                        let shown = Intent::Ally { piece: 9, shows_intents: false };
                        prop_assert!(b.act(&shown));
                    }
                }
            }
            if a.rest() != b.rest() {
                break;
            }
            prop_assert_eq!(&a.view.floor, &b.view.floor);
        }
    }

    /// Desfazer passa pela mesma conta: a peça que volta não aprende pela porta que ninguém viu abrir.
    #[test]
    fn undoing_a_move_tells_no_door(
        from in (435..565i32, 30..970i32),
        to in (30..970i32, 30..970i32),
        turned in prop::collection::vec((0..6usize, any::<bool>()), 1..5),
    ) {
        let mut a = Eyes::new(ROOMS);
        let body = piece(from.0, from.1, ME);
        prop_assume!(a.act(&Intent::Place { piece: 1, body }));
        let mut b = a.clone();
        for (k, open) in turned {
            let mut trial = b.clone();
            if trial.door(DOORS[k], open) && trial.rest() == a.rest() {
                b = trial;
            }
        }
        prop_assert_eq!(&a.view, &b.view);
        let go = Intent::Reposition { piece: 1, to: p(to.0, to.1) };
        for w in [&mut a, &mut b] {
            let Ok(events) = validate(&w.board, &w.map, Role::Master, &go) else { continue };
            let before = w.board.clone();
            for e in &events {
                apply(&mut w.board, &w.map, e).unwrap_or_else(|e| bad(&format!("{e}")));
            }
            w.look();
            w.board = before;
        }
        if a.rest() != b.rest() {
            return Ok(());
        }
        prop_assert_eq!(&a.view.floor, &b.view.floor);
        a.look();
        b.look();
        if a.rest() == b.rest() {
            prop_assert_eq!(&a.view.floor, &b.view.floor);
        }
    }
}
