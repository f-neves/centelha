//! O chão que o grupo já viu (`known`): o que entra na memória, o limite de cada passada e o sigilo.

use centelha_grid::Point;
use centelha_grid::ground::{Ground, GroundLevel, Slope};
use centelha_grid::known::{CELL_CM, FloorEye, KnownFloor};
use centelha_grid::path::Wall;
use centelha_grid::sight::{Sight, Viewer};
use centelha_grid::stance::Stance;
use proptest::prelude::*;

const SIDE: i32 = 1000;
const FREE: u64 = u64::MAX;

#[allow(clippy::panic)]
fn bad<T>(what: &str) -> T {
    panic!("valor de teste inválido: {what}")
}

fn p(x: i32, y: i32) -> Point {
    Point::new(x, y).unwrap_or_else(|_| bad("ponto"))
}

fn level((x0, y0, x1, y1): (i32, i32, i32, i32), slope: Slope) -> GroundLevel {
    GroundLevel::new(vec![p(x0, y0), p(x1, y0), p(x1, y1), p(x0, y1)], slope)
}

fn wall(x0: i32, y0: i32, x1: i32, y1: i32) -> Wall {
    Wall::new(p(x0, y0), p(x1, y1), 10).unwrap_or_else(|_| bad("muro"))
}

fn eye(ground: &Ground, x: i32, y: i32, moved: bool) -> FloorEye {
    FloorEye {
        viewer: Viewer {
            pos: p(x, y),
            radius: 25,
            foot: ground.surface_ceil(p(x, y)),
            height: 170,
            stance: Stance::Upright,
        },
        moved,
    }
}

/// Se a memória tem a célula do ponto.
fn at(k: &KnownFloor, x: i32, y: i32) -> bool {
    let cell = |v: i32| usize::try_from(v / CELL_CM).unwrap_or(usize::MAX);
    k.has(cell(x), cell(y))
}

fn new() -> KnownFloor {
    KnownFloor::new(SIDE, SIDE)
}

/// O chão aberto entra todo; atrás do muro, nada, nem o encostado na peça do outro lado dele.
#[test]
fn the_wall_hides_the_floor() {
    let g = Ground::new(vec![]);
    let mut k = new();
    k.look(
        &g,
        &Sight::new(&[]),
        &[eye(&g, 300, 500, true)],
        false,
        FREE,
    );
    assert_eq!(k.count(), 1600);
    let mut k = new();
    let s = Sight::new(&[wall(500, 0, 500, 1000)]);
    k.look(&g, &s, &[eye(&g, 470, 500, true)], false, FREE);
    assert!(at(&k, 10, 10) && at(&k, 480, 500));
    assert!(!at(&k, 515, 500) && !at(&k, 900, 500));
    assert!(k.is_settled());
}

/// Do alto, longe da beira, o fundo encostado nela não aparece. Na beira, o fundo encostado na peça entra.
#[test]
fn the_edge_hides_the_bottom_until_the_piece_is_there() {
    let g = Ground::new(vec![level((500, 0, 1000, 1000), Slope::Flat(-250))]);
    let s = Sight::new(&[]);
    let mut k = new();
    k.look(&g, &s, &[eye(&g, 300, 500, true)], false, FREE);
    assert!(!at(&k, 510, 500));
    k.look(&g, &s, &[eye(&g, 440, 500, true)], false, FREE);
    assert!(at(&k, 510, 500));
    assert!(!at(&k, 560, 500), "o resto do pé da beira segue tapado");
}

/// A plataforma acima dos olhos não aparece; a que fica abaixo deles, sim.
#[test]
fn the_top_above_the_eyes_stays_unseen() {
    let s = Sight::new(&[]);
    for (z, seen) in [(100, true), (250, false)] {
        let g = Ground::new(vec![level((500, 0, 1000, 1000), Slope::Flat(z))]);
        let mut k = new();
        k.look(&g, &s, &[eye(&g, 200, 500, true)], false, FREE);
        assert_eq!(at(&k, 700, 500), seen, "a {z} cm");
    }
}

/// O que já entrou não sai, e o olho parado só confere de novo quando uma porta muda.
#[test]
fn it_only_grows_and_the_still_eye_waits_for_a_door() {
    let g = Ground::new(vec![]);
    let shut = Sight::new(&[wall(500, 0, 500, 1000)]);
    let open = Sight::new(&[]);
    let mut k = new();
    k.look(&g, &shut, &[eye(&g, 300, 500, true)], false, FREE);
    let half = k.clone();
    k.look(&g, &open, &[eye(&g, 300, 500, false)], false, FREE);
    assert_eq!(k, half, "ninguém andou e nenhuma porta mudou");
    k.look(&g, &open, &[eye(&g, 300, 500, false)], true, FREE);
    assert_eq!(k.count(), 1600);
    k.look(&g, &shut, &[eye(&g, 700, 500, true)], true, FREE);
    assert_eq!(k.count(), 1600);
}

/// Com limite, o que faltou entra nas passadas seguintes, com a peça já parada, e o fim é o mesmo. O chão
/// encostado na peça vem na primeira, mesmo sem limite nenhum para gastar.
#[test]
fn the_limit_leaves_the_rest_for_the_next_pass() {
    let g = Ground::new(vec![level((600, 0, 1000, 400), Slope::Flat(-250))]);
    let s = Sight::new(&[wall(500, 0, 500, 600)]);
    let mut whole = new();
    whole.look(
        &g,
        &s,
        &[eye(&g, 300, 900, true), eye(&g, 800, 700, true)],
        false,
        FREE,
    );
    let mut k = new();
    k.look(
        &g,
        &s,
        &[eye(&g, 300, 900, true), eye(&g, 800, 700, true)],
        false,
        0,
    );
    assert!(at(&k, 300, 900) && at(&k, 760, 700) && !at(&k, 100, 100));
    let mut passes = 0;
    while !k.is_settled() {
        let before = k.count();
        k.look(
            &g,
            &s,
            &[eye(&g, 300, 900, false), eye(&g, 800, 700, false)],
            false,
            1000,
        );
        assert!(k.count() >= before);
        passes += 1;
        assert!(passes < 100, "a volta não acaba");
    }
    assert!(passes > 3);
    assert_eq!(k.count(), whole.count());
}

/// Quem anda sem parar não deixa o fim do mapa para trás: a passada continua de onde a anterior parou, mesmo com o
/// começo do mapa cheio de chão que ninguém vê e que se confere de novo a cada volta.
#[test]
fn the_walking_piece_still_sees_the_far_end() {
    let g = Ground::new(vec![]);
    let s = Sight::new(&[wall(0, 500, 1000, 500)]);
    let mut k = new();
    for n in 0..40 {
        k.look(&g, &s, &[eye(&g, 100 + n, 900, true)], false, 500);
    }
    assert!(at(&k, 990, 990) && !at(&k, 990, 400));
}

/// Num mapa grande, o chão da sala em que a peça está vem na frente da volta, que leva muitas passadas.
#[test]
fn the_floor_around_the_piece_goes_first() {
    let g = Ground::new(vec![]);
    let mut k = KnownFloor::new(20_000, 20_000);
    let s = Sight::new(&[]);
    k.look(&g, &s, &[eye(&g, 15_000, 15_000, true)], false, 60_000);
    assert!(at(&k, 14_010, 14_010) && at(&k, 15_990, 15_990));
    assert!(!at(&k, 12_000, 15_000) && !k.is_settled());
}

/// O chão de perto que entrou conta de novo na volta: com ou sem um muro na frente, a passada para no mesmo ponto.
#[test]
fn the_pass_costs_the_same_whatever_it_sees() {
    let g = Ground::new(vec![]);
    let from = p(500, 500);
    let cost = |n: i32| {
        let (x, y) = (n % 40 * CELL_CM + 12, n / 40 * CELL_CM + 12);
        let away = (x - from.x()).abs().max((y - from.y()).abs());
        u64::from(1 + away.unsigned_abs() / 200)
    };
    let lap: u64 = (0..1600).map(cost).sum();
    for walls in [vec![], vec![wall(550, 0, 550, 1000)]] {
        let mut k = new();
        let s = Sight::new(&walls);
        k.look(&g, &s, &[eye(&g, 500, 500, true)], false, lap * 19 / 10);
        assert!(!k.is_settled());
    }
}

/// O olho de longe não entra no chão de perto de outro: a célula que só ele vê espera a volta.
#[test]
fn the_far_eye_waits_for_the_lap() {
    let g = Ground::new(vec![]);
    let s = Sight::new(&[wall(14_800, 14_900, 14_800, 15_100)]);
    let eyes = [eye(&g, 15_000, 15_000, true), eye(&g, 16_200, 17_000, true)];
    let mut k = KnownFloor::new(20_000, 20_000);
    k.look(&g, &s, &eyes, false, 100_000);
    assert!(at(&k, 15_200, 15_000) && !at(&k, 14_600, 15_000));
    while !k.is_settled() {
        k.look(
            &g,
            &s,
            &eyes.map(|e| FloorEye { moved: false, ..e }),
            false,
            FREE,
        );
    }
    assert!(at(&k, 14_600, 15_000));
}

/// O mapa cujo lado não é múltiplo da célula: a última é cortada, e o centro dela fica dentro do mapa.
#[test]
fn the_last_cell_may_be_cut() {
    let g = Ground::new(vec![]);
    let mut k = KnownFloor::new(260, 30);
    assert_eq!((k.columns(), k.rows()), (11, 2));
    assert_eq!(k.center(10, 1), Some(p(260, 30)));
    k.look(&g, &Sight::new(&[]), &[eye(&g, 100, 1, true)], false, FREE);
    assert_eq!(k.count(), 22);
    assert!(k.has(10, 1) && !k.has(11, 0) && !k.has(0, 2));
}

/// O chão do que o grupo não vê, igual na borda: liso, fosso ou rampa, sempre dentro do lugar.
fn inside(kind: u8, z: i32, (x0, y0, x1, y1): (i32, i32, i32, i32)) -> Slope {
    match kind {
        0 => Slope::Flat(z),
        1 => Slope::Ramp {
            from: p(x0, y0),
            z_from: z,
            to: p(x1, y0),
            z_to: z - 200,
        },
        _ => Slope::Ramp {
            from: p(x0, y1),
            z_from: z - 90,
            to: p(x0, y0),
            z_to: z,
        },
    }
}

/// A sala fechada, à direita em cima, e o poço, à esquerda embaixo.
const ROOM: (i32, i32, i32, i32) = (600, 0, 1000, 400);
const PIT: (i32, i32, i32, i32) = (200, 600, 400, 800);

/// Anda por `steps` e devolve a memória depois de cada passo.
fn walk(room: Slope, pit: Slope, steps: &[(i32, i32, bool)], limit: u64) -> Vec<KnownFloor> {
    let g = Ground::new(vec![level(ROOM, room), level(PIT, pit)]);
    let s = Sight::new(&[wall(600, 0, 600, 400), wall(600, 400, 1000, 400)]);
    let mut k = new();
    let mut out = Vec::new();
    for &(x, y, moved) in steps {
        k.look(
            &g,
            &s,
            &[eye(&g, x, y, moved), eye(&g, 80, 80, false)],
            false,
            limit,
        );
        out.push(k.clone());
    }
    out
}

fn sees_the_pit(all: &[KnownFloor]) -> bool {
    let inner = |v: i32, from: i32| from + v * CELL_CM + 1;
    all.last()
        .is_some_and(|k| (0..64).any(|n| at(k, inner(n % 8, PIT.0), inner(n / 8, PIT.1))))
}

/// O par fixo do poço: longe dele, 6 m ou 9 m de fundo, liso ou em rampa, a memória é a mesma, byte a byte.
#[test]
fn the_depth_of_the_unseen_pit_does_not_show() {
    let steps = [(300, 300, true), (500, 500, true), (500, 500, false)];
    let flat = walk(Slope::Flat(0), Slope::Flat(-600), &steps, 700);
    assert!(!sees_the_pit(&flat));
    for kind in 0..3 {
        let other = walk(
            inside(kind, 250, ROOM),
            inside(kind, -900, PIT),
            &steps,
            700,
        );
        assert_eq!(flat, other);
    }
}

proptest! {
    /// Dois mundos que só diferem no chão que o grupo não vê (a sala fechada, sempre; o poço, enquanto ninguém vê o
    /// fundo) dão a mesma memória depois de cada passo, com o ponto em que a passada parou, em qualquer limite.
    #[test]
    fn two_worlds_with_other_unseen_floor(
        steps in prop::collection::vec((30..580i32, 30..580i32, any::<bool>()), 1..5),
        rooms in ((0..3u8, -400..400i32), (0..3u8, -400..400i32)),
        pits in ((0..3u8, -900..-300i32), (0..3u8, -900..-300i32)),
        limit in prop_oneof![0..5000u64, Just(FREE)],
    ) {
        let go = |room: (u8, i32), pit: (u8, i32)| {
            walk(inside(room.0, room.1, ROOM), inside(pit.0, pit.1, PIT), &steps, limit)
        };
        let a = go(rooms.0, pits.0);
        prop_assert_eq!(&a, &go(rooms.1, pits.0), "a sala fechada");
        let b = go(rooms.0, pits.1);
        if !sees_the_pit(&a) && !sees_the_pit(&b) {
            prop_assert_eq!(&a, &b, "o poço");
        }
    }

    /// O limite muda só quando o chão entra: depois da volta, a memória tem o mesmo chão da passada sem limite.
    #[test]
    fn the_limit_only_delays(x in 30..580i32, y in 30..580i32, limit in 1..4000u64) {
        let (room, pit) = (Slope::Flat(50), Slope::Flat(-300));
        let whole = walk(room, pit, &[(x, y, true)], FREE);
        let mut steps = vec![(x, y, true)];
        steps.extend(std::iter::repeat_n((x, y, false), 1700));
        let slow = walk(room, pit, &steps, limit);
        // o olho parado do canto só confere quando a passada não acaba na primeira
        let both = walk(room, pit, &[(x, y, true), (80, 80, true)], FREE);
        for (i, j) in (0..1600).map(|n| (n % 40, n / 40)) {
            let (Some(s), Some(w), Some(b)) = (slow.last(), whole.last(), both.last()) else {
                continue;
            };
            prop_assert!(!w.has(i, j) || s.has(i, j));
            prop_assert!(!s.has(i, j) || b.has(i, j));
        }
    }
}
