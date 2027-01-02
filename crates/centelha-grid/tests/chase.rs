//! Quem persegue contorna os obstáculos (ADR 0025): chega, para com a linha livre, não fica em cima de ninguém, e não conta ao grupo o
//! que ele não sabe.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "arquivo de teste: a falha do teste é o aviso"
)]

mod table;

use centelha_grid::Point;
use centelha_grid::board::view::{Audience, Memory, View, project_with, seen_now};
use centelha_grid::board::{
    Bump, EventKind, Intent, Owner, Piece, Role, apply, validate, validate_seen,
};
use centelha_grid::clock::Mode;
use centelha_grid::door::DoorAction;
use centelha_grid::path::check_path;
use centelha_grid::tick::{Body, Field, Order, resolve_tick_full};
use centelha_grid::way::{Tiles, Walk, Walker};
use std::collections::BTreeMap;
use table::{Fight, foe, go_to, mine};

/// Um mapa de 1000 por 1000 com os muros `walls` (de, até, e o que mais o muro tiver) e as regiões `more`.
fn map(walls: &[([i32; 4], &str)], more: &str) -> String {
    let wall = |(w, what): &([i32; 4], &str)| {
        let [a, b, c, d] = w;
        let what = if what.is_empty() {
            r#""tapa":true"#
        } else {
            what
        };
        format!(r#"{{"de":[{a},{b}],"ate":[{c},{d}],"espessura":10,{what}}}"#)
    };
    let walls: Vec<String> = walls.iter().map(wall).collect();
    format!(
        r#"{{"version":4,"nome":"m","fonte":"Centelha","licenca":"x","largura":1000,"altura":1000,"regioes":[{{"tipo":"piso","pontos":[[0,0],[1000,0],[1000,1000],[0,1000]]}}{more}],"beiras":[],"muros":[{}]}}"#,
        walls.join(",")
    )
}

/// O beco: um U aberto para a esquerda, com o alvo do outro lado do fundo.
const ALLEY: [([i32; 4], &str); 3] = [
    ([300, 300, 600, 300], ""),
    ([600, 300, 600, 700], ""),
    ([300, 700, 600, 700], ""),
];

const DOOR: &str = r#""tipo":"porta","estado":"fechada","secreta":false,"quem_abre":"todos""#;
const SECRET: &str = r#""tipo":"porta","estado":"fechada","secreta":true,"quem_abre":"todos""#;

const fn approach(target: u32) -> Order {
    Order::Approach {
        target,
        speed: 100,
        jump: false,
    }
}

const fn follow(target: u32) -> Order {
    Order::Follow { target, speed: 100 }
}

const TICK: Intent = Intent::CloseTick;

/// O alvo e quem o persegue, de encontro.
fn hunt(map: &str, prey: Piece, hunters: &[(i32, i32)]) -> Fight {
    let mut all = vec![(1, prey)];
    all.extend((2..).zip(hunters.iter().map(|&(x, y)| foe(x, y))));
    let mut f = Fight::on(map, Mode::Pgr, &all);
    for &(id, _) in &all[1..] {
        f.order(id, approach(1));
    }
    f
}

fn clear(f: &Fight, a: Point, b: Point) -> bool {
    check_path(1, &[a, b], &f.map.path_walls(), &[], &[]).is_ok()
}

fn apart(a: Point, b: Point) -> f64 {
    f64::from(a.x() - b.x()).hypot(f64::from(a.y() - b.y()))
}

/// Quanto falta de caminho até o alvo, pela busca fina, em cm.
fn left(f: &Fight, id: u32) -> u64 {
    let (walls, body) = (f.map.path_walls(), f.board.pieces().get(id).unwrap().body());
    let field = Field {
        walls: &walls,
        difficult: &[],
        ground: None,
    };
    let tiles = Tiles::new(field, (1000, 1000));
    let walk = Walk {
        tiles: &tiles,
        field,
        tokens: &[],
        body: Walker {
            radius: body.radius,
            steps: centelha_grid::low::LOW_CM.into(),
            support: body.support,
            over: false,
        },
    };
    let way = walk.find(f.at(id), f.at(1), 0).unwrap();
    let mut from = f.at(id);
    let mut sum = 0.0;
    for q in way {
        sum += apart(from, q);
        from = q;
    }
    sum as u64
}

#[test]
fn the_chaser_gets_out_of_the_alley() {
    for order in [approach(1), follow(1)] {
        let mut f = Fight::on(
            &map(&ALLEY, ""),
            Mode::Pgr,
            &[(1, mine(800, 500)), (2, foe(500, 500))],
        );
        f.order(2, order.clone());
        // em reta, ela encostaria no fundo do U e ficaria
        let mut before = left(&f, 2);
        for _ in 0..20 {
            f.go(&TICK);
            let now = left(&f, 2);
            assert!(now <= before, "{now} depois de {before}, em {:?}", f.at(2));
            before = now;
        }
        let d = apart(f.at(2), f.at(1));
        let far = if matches!(order, Order::Follow { .. }) {
            55.0
        } else {
            151.0
        };
        assert!(d <= far && clear(&f, f.at(2), f.at(1)), "{d}");
    }
}

#[test]
fn completing_walks_the_whole_way() {
    let mut f = hunt(&map(&ALLEY, ""), mine(800, 500), &[(500, 500)]);
    f.complete(2);
    assert!(apart(f.at(2), f.at(1)) <= 151.0, "{:?}", f.at(2));
}

#[test]
fn it_stops_only_with_the_line_free() {
    // encostada no muro, a menos do alcance do alvo, mas do outro lado
    let walls = [([500, 0, 500, 700], "")];
    let mut f = hunt(&map(&walls, ""), mine(540, 300), &[(460, 300)]);
    for _ in 0..25 {
        f.go(&TICK);
    }
    assert!(
        f.at(2).x() > 500 && clear(&f, f.at(2), f.at(1)),
        "{:?}",
        f.at(2)
    );
    assert!(apart(f.at(2), f.at(1)) <= 151.0);
}

#[test]
fn nobody_ends_over_an_ally() {
    let hunters: Vec<(i32, i32)> = (0..8)
        .map(|n| (340 + 70 * (n % 3), 380 + 70 * (n / 3)))
        .collect();
    let mut f = hunt(&map(&ALLEY, ""), mine(800, 500), &hunters);
    for _ in 0..40 {
        f.go(&TICK);
    }
    for a in 1..10 {
        eprintln!("{a} {:?} {:?}", f.at(a), f.board.orders().get(a));
    }
    for a in 2..10 {
        let d = apart(f.at(a), f.at(1));
        assert!(d <= 152.0 && clear(&f, f.at(a), f.at(1)), "{a}: {d}");
        for b in 2..a {
            assert!(apart(f.at(a), f.at(b)) >= 49.0, "{a} e {b}");
        }
    }
}

#[test]
fn a_gap_of_the_exact_width_lets_the_body_through() {
    // o vão de 50 cm, da largura da base, em cada lugar dentro da célula de 20 cm
    for y in 600..620 {
        let walls = [([500, 0, 500, y], ""), ([500, y + 60, 500, 1000], "")];
        let mut f = hunt(&map(&walls, ""), mine(800, 300), &[(300, 300)]);
        for _ in 0..20 {
            f.go(&TICK);
        }
        assert!(apart(f.at(2), f.at(1)) <= 151.0, "{y}: {:?}", f.at(2));
    }
}

#[test]
fn a_closed_door_is_a_wall_and_no_way_goes_straight() {
    let walls = |x: i32| {
        [
            ([500, 0, 500, 400], ""),
            ([500, 400, 500, 500], DOOR),
            ([500, 500, 500, x], ""),
        ]
    };
    // com a volta por baixo, ela dá a volta; sem volta, encosta na porta e fica
    for (end, arrives) in [(800, true), (1000, false)] {
        let mut f = hunt(&map(&walls(end), ""), mine(700, 450), &[(300, 450)]);
        for _ in 0..25 {
            f.go(&TICK);
        }
        assert_eq!(f.at(2).x() > 500, arrives, "{:?}", f.at(2));
        assert_eq!(f.door(1), Some(centelha_grid::map::DoorState::Closed));
    }
}

#[test]
fn a_standing_enemy_is_gone_around() {
    // o corredor de dois corpos com um inimigo parado no meio
    let walls = [([0, 400, 1000, 400], ""), ([0, 530, 1000, 530], "")];
    let mut f = Fight::on(
        &map(&walls, ""),
        Mode::Pgr,
        &[(1, mine(800, 465)), (2, foe(200, 465)), (3, mine(500, 434))],
    );
    f.order(2, approach(1));
    for _ in 0..12 {
        f.go(&TICK);
    }
    assert!(apart(f.at(2), f.at(1)) <= 151.0, "{:?}", f.at(2));
}

#[test]
fn who_the_others_hold_gives_up() {
    // no corredor da largura de uma peça, com um inimigo parado que se mexe uns centímetros por Tick
    let walls = [([0, 400, 1000, 400], ""), ([0, 470, 1000, 470], "")];
    let mut f = Fight::on(
        &map(&walls, ""),
        Mode::Pgr,
        &[(1, mine(360, 435)), (2, foe(305, 435))],
    );
    f.order(2, go_to(800, 435));
    f.go(&TICK);
    assert!(f.at(2).x() > 305 && f.at(2).x() < 315, "{:?}", f.at(2));
    assert_eq!(f.board.orders().get(2), None);
}

/// O mundo do grupo: a mesa e a vista dele, com o chão.
#[derive(Clone)]
struct Eyes {
    f: Fight,
    view: View,
    lots: Vec<View>,
    bumps: Vec<Bump>,
}

impl Eyes {
    fn new(f: Fight) -> Self {
        let view = project_with(&f.board, &f.map, Audience::Players, Memory::Floor);
        Self {
            f,
            view,
            lots: Vec::new(),
            bumps: Vec::new(),
        }
    }

    fn act(&mut self, intent: &Intent) {
        let floor = self.view.floor.as_ref().unwrap();
        let events =
            validate_seen(&self.f.board, &self.f.map, Role::Master, intent, floor).unwrap();
        for e in &events {
            apply(&mut self.f.board, &self.f.map, e).unwrap();
            if let EventKind::Bumped { into, .. } = &e.kind {
                self.bumps.push(*into);
            }
        }
        let memory = Memory::View(&self.view);
        self.view = project_with(&self.f.board, &self.f.map, Audience::Players, memory);
        self.lots.push(self.view.clone());
    }

    fn order(&mut self, piece: u32, order: Order) {
        self.act(&Intent::Order { piece, order });
    }
}

/// Os dois mundos, com o mesmo que o grupo sabe, por `ticks` Ticks: a mesma vista a cada um.
fn same_for_the_group(mut a: Eyes, mut b: Eyes, ticks: usize) -> (Eyes, Eyes) {
    assert_eq!(a.view, b.view, "o começo");
    for n in 0..ticks {
        a.act(&TICK);
        b.act(&TICK);
        assert_eq!(a.view, b.view, "no Tick {n}");
    }
    (a, b)
}

/// A mesa com o alvo do Mestre à vista, e a peça de jogador que o persegue.
fn player_hunt(map: &str, at: (i32, i32), prey: (i32, i32), more: &[(u32, Piece)]) -> Eyes {
    let mut all = vec![(1, mine(at.0, at.1)), (2, foe(prey.0, prey.1))];
    all.extend_from_slice(more);
    let mut e = Eyes::new(Fight::on(map, Mode::Pgr, &all));
    e.order(1, approach(2));
    e
}

#[test]
fn the_secret_door_is_a_wall_for_all() {
    let walls = |secret: bool| {
        let kind = if secret { SECRET } else { "" };
        map(
            &[
                ([500, 0, 500, 400], ""),
                ([500, 400, 500, 500], kind),
                ([500, 500, 500, 800], ""),
            ],
            "",
        )
    };
    // outra peça do grupo vê o alvo
    let world = |secret| {
        let watcher = [(3, mine(900, 600))];
        player_hunt(&walls(secret), (420, 450), (600, 600), &watcher)
    };
    let (a, _) = same_for_the_group(world(false), world(true), 12);
    assert!(a.f.at(1).x() > 500);
}

/// A secreta que fecha a única passagem e um muro no lugar dela: a mesma vista, com a do grupo sem caminho e outra com caminho.
#[test]
fn the_secret_door_gives_no_passage() {
    let world = |secret: bool| {
        let kind = if secret { SECRET } else { "" };
        let walls = [
            ([500, 0, 500, 400], ""),
            ([500, 400, 500, 500], kind),
            ([500, 500, 500, 1000], ""),
            ([600, 300, 800, 300], ""),
        ];
        let more = [(3, mine(700, 200)), (4, foe(900, 800))];
        let mut e = player_hunt(&map(&walls, ""), (420, 450), (700, 400), &more);
        e.order(3, approach(2));
        e.order(4, approach(1));
        e
    };
    let (a, b) = same_for_the_group(world(false), world(true), 12);
    for e in [a, b] {
        // a secreta fechada é muro também para a do Mestre
        assert!(e.f.at(1).x() < 500 && e.f.at(4).x() > 500);
        assert!(apart(e.f.at(3), e.f.at(2)) <= 151.0);
    }
}

#[test]
fn the_piece_of_a_player_does_not_know_of_the_closed_door() {
    // o alvo à vista por cima do muro baixo; a passagem de trás tem uma porta que o grupo não vê, aberta num mundo e fechada no outro
    let low = r#""tapa":false"#;
    let walls = map(
        &[
            ([500, 0, 500, 300], ""),
            ([500, 300, 500, 700], low),
            ([500, 700, 500, 860], ""),
            ([500, 860, 500, 1000], DOOR),
            ([300, 800, 490, 800], ""),
            ([300, 800, 300, 900], ""),
            ([500, 800, 700, 800], ""),
        ],
        "",
    );
    let world = |open: bool| {
        let mut f = Fight::on(
            &walls,
            Mode::Pgr,
            &[(1, mine(350, 500)), (2, foe(700, 500))],
        );
        if open {
            f.go(&Intent::Door {
                piece: None,
                wall: 3,
                action: DoorAction::Open,
            });
        }
        let mut e = Eyes::new(f);
        e.order(1, approach(2));
        e
    };
    let (mut a, mut b) = (world(false), world(true));
    let mut blind = 0;
    for _ in 0..6 {
        a.act(&TICK);
        b.act(&TICK);
        let sees = |e: &Eyes| {
            let seen = seen_now(&e.f.board, &e.f.map, Audience::Players);
            seen.doors.contains(&3)
        };
        if sees(&a) || sees(&b) {
            break;
        }
        assert_eq!(a.f.at(1), b.f.at(1));
        blind += 1;
    }
    assert!(blind > 1, "{blind}");
    // de uma vez: a fechada a barra, e o Mestre sabe em que porta; a aberta a deixa chegar
    for (open, hit) in [(false, true), (true, false)] {
        let mut e = world(open);
        let seq = e.f.board.seq();
        e.act(&Intent::Complete { piece: 1 });
        assert!(e.f.board.seq() > seq);
        assert_eq!(e.f.at(1).x() < 500, hit, "{:?}", e.f.at(1));
        assert_eq!(e.bumps, if hit { vec![Bump::Wall(3)] } else { vec![] });
    }
}

#[test]
fn the_hidden_piece_bends_no_way() {
    let walls = [([500, 200, 500, 800], "")];
    // a escondida fecha o lado mais curto
    let world = |hidden: bool, hunter: Owner| {
        let mut f = Fight::on(
            &map(&walls, ""),
            Mode::Pgr,
            &[
                // do outro lado da escondida, para ela barrar a que a soubesse
                (
                    1,
                    Piece {
                        side: 2,
                        ..table::piece(300, 400, hunter)
                    },
                ),
                (2, mine(700, 400)),
                (3, mine(900, 900)),
            ],
        );
        if hidden {
            f.go(&Intent::PlaceHidden {
                piece: 9,
                body: foe(500, 130),
            });
        }
        f.order(1, approach(2));
        f
    };
    for hunter in [Owner::Master, Owner::Player(9)] {
        let (mut a, mut b) = (world(false, hunter), world(true, hunter));
        for _ in 0..2 {
            a.go(&TICK);
            b.go(&TICK);
            assert_eq!(a.at(1), b.at(1), "{hunter:?}");
        }
    }
}

/// Atrás de quem o grupo não vê, a peça de jogador vai em reta: a volta contaria onde o alvo está.
#[test]
fn the_piece_of_a_player_goes_straight_after_the_unseen() {
    let walls = map(&[([500, 200, 500, 800], "")], "");
    let end = |watcher: &[(u32, Piece)]| {
        let mut e = player_hunt(&walls, (400, 500), (700, 500), watcher);
        e.act(&TICK);
        e.f.at(1)
    };
    let (blind, seeing) = (end(&[]), end(&[(3, mine(900, 500))]));
    assert_eq!(blind.y(), 500);
    assert!(blind.x() < 500);
    assert_ne!(seeing.y(), 500);
}

#[test]
fn the_floor_the_group_has_not_seen_bends_no_way() {
    // atrás do muro que tapa, um buraco de um lado: o grupo só o vê de perto
    let walls = [
        ([500, 200, 500, 1000], ""),
        ([500, 200, 800, 200], ""),
        ([400, 190, 500, 190], ""),
    ];
    let hole = r#",{"tipo":"piso","altura":-400,"pontos":[[520,0],[680,0],[680,180],[520,180]]}"#;
    let world = |deep: bool| {
        let more = if deep { hole } else { "" };
        // outra peça do grupo vê o alvo, de onde o fosso não se vê
        let watcher = [(3, mine(900, 500))];
        player_hunt(&map(&walls, more), (300, 600), (700, 500), &watcher)
    };
    let (mut a, mut b) = (world(false), world(true));
    let mut blind = 0;
    for _ in 0..6 {
        a.act(&TICK);
        b.act(&TICK);
        if a.view.floor != b.view.floor {
            break;
        }
        assert_eq!(a.f.at(1), b.f.at(1));
        blind += 1;
    }
    assert!(blind > 1, "{blind}");
}

#[test]
fn a_hidden_crowd_changes_nothing_in_view() {
    // cem peças escondidas do Mestre atrás do mesmo alvo: o limite acaba com elas, depois de quem está à vista
    let walls: Vec<([i32; 4], &str)> = vec![
        ([300, 300, 600, 300], ""),
        ([600, 300, 600, 700], ""),
        ([300, 700, 600, 700], ""),
        ([20, 860, 880, 860], ""),
    ];
    let text = map(&walls, "");
    let base = [
        (1, mine(400, 500)),
        (2, foe(520, 450)),
        (3, foe(520, 550)),
        (4, foe(800, 500)),
    ];
    let world = |crowd: bool| {
        let mut f = Fight::on(&text, Mode::Pgr, &base);
        if crowd {
            for n in 0..34 {
                let body = Piece {
                    radius: 20 + n % 7,
                    ..foe(50 + 54 * (n % 17), 895 + 54 * (n / 17))
                };
                let piece = 100 + n as u32;
                f.go(&Intent::PlaceHidden { piece, body });
            }
            let rolls = (100..134).map(|id| (id, 12, 1)).collect();
            f.go(&Intent::Initiative { rolls });
        }
        f.order(1, approach(4));
        f.order(2, follow(4));
        f.order(3, approach(1));
        for id in 100..if crowd { 134 } else { 100 } {
            f.order(id, approach(1));
        }
        f
    };
    let (mut a, mut b) = (world(false), world(true));
    for _ in 0..12 {
        a.go(&TICK);
        b.go(&TICK);
        for id in 1..5 {
            assert_eq!(a.at(id), b.at(id), "{id}");
        }
    }
}

#[test]
fn without_a_wall_the_tick_is_the_same_as_straight() {
    // o motor puro e o fechamento dão o mesmo lugar a quem vai em reta
    let mut f = hunt(&map(&[], ""), mine(800, 500), &[(300, 420), (300, 600)]);
    for _ in 0..8 {
        let bodies: BTreeMap<u32, Body> = f
            .board
            .pieces()
            .iter()
            .map(|(&id, q)| (id, q.body()))
            .collect();
        let orders = BTreeMap::from([(2, approach(1)), (3, approach(1))]);
        let field = Field {
            walls: &[],
            difficult: &[],
            ground: None,
        };
        let plain = resolve_tick_full(&bodies, &orders, field).positions;
        let free = f.board.orders().get(2).is_some();
        f.go(&TICK);
        if free {
            assert_eq!((f.at(2), f.at(3)), (plain[&2], plain[&3]));
        }
    }
}

#[test]
fn the_master_hears_the_same_with_and_without_the_floor() {
    // entre quem não persegue, o chão visto não muda o fechamento
    let mut f = Fight::on(
        &map(&ALLEY, ""),
        Mode::Pgr,
        &[(1, mine(400, 500)), (2, foe(800, 500))],
    );
    f.order(1, go_to(480, 500));
    let view = project_with(&f.board, &f.map, Audience::Players, Memory::Floor);
    let floor = view.floor.as_ref().unwrap();
    assert_eq!(
        validate_seen(&f.board, &f.map, Role::Master, &TICK, floor),
        validate(&f.board, &f.map, Role::Master, &TICK)
    );
}
