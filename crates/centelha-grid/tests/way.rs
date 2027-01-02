//! A busca do caminho (ADR 0025): acha por onde o corpo cabe, diz o que barra e para perto de outra peça.

#![allow(
    clippy::unwrap_used,
    reason = "arquivo de teste: a falha do teste é o aviso"
)]

use centelha_grid::geometry::{Point, Shape, length_millis};
use centelha_grid::ground::Support;
use centelha_grid::low::LOW_CM;
use centelha_grid::path::{Blocker, PathRefusal, Wall};
use centelha_grid::tick::Field;
use centelha_grid::way::{Refusal, Tiles, Walk, Walker};

const SIZE: (i32, i32) = (1000, 600);

fn p(x: i32, y: i32) -> Point {
    Point::new(x, y).unwrap()
}

fn wall(a: (i32, i32), b: (i32, i32)) -> Wall {
    Wall::new(p(a.0, a.1), p(b.0, b.1), 10).unwrap()
}

fn field(walls: &[Wall]) -> Field<'_> {
    Field {
        walls,
        difficult: &[],
        ground: None,
    }
}

fn body(radius: i32, over: bool) -> Walker {
    Walker {
        radius,
        steps: LOW_CM.into(),
        support: Support::Biped,
        over,
    }
}

/// Uma parede de cima a baixo no meio do mapa, com um vão de `gap` cm entre as faces, a partir de `y`.
fn parted(y: i32, gap: i32) -> [Wall; 2] {
    [
        wall((500, 0), (500, y)),
        wall((500, y + gap + 10), (500, SIZE.1)),
    ]
}

#[test]
fn the_body_passes_where_it_fits_and_only_there() {
    // o vão em cada posição dentro da célula, da largura exata da peça e um centímetro mais justo
    for y in 300..310 {
        for (gap, fits) in [(80, true), (79, false)] {
            let walls = parted(y, gap);
            let tiles = Tiles::new(field(&walls), SIZE);
            let walk = Walk {
                tiles: &tiles,
                field: field(&walls),
                tokens: &[],
                body: body(40, false),
            };
            let way = walk.find(p(200, 100), p(800, 500), 2);
            let good = way.as_ref().filter(|w| walk.check(w).is_ok());
            assert_eq!(good.is_some(), fits, "{y} {gap}: {way:?}");
        }
    }
}

#[test]
fn the_refusal_names_the_wall_of_the_whole_list() {
    let far = wall((0, 590), (50, 590));
    let walls = [far, far, wall((500, 0), (500, 600))];
    let tiles = Tiles::new(field(&walls), SIZE);
    for over in [false, true] {
        let walk = Walk {
            tiles: &tiles,
            field: field(&walls),
            tokens: &[],
            body: body(23, over),
        };
        // o segundo trecho é que bate
        let refused = walk.check(&[p(200, 100), p(200, 300), p(800, 300)]);
        let blocked = PathRefusal::Blocked {
            segment: 1,
            by: Blocker::Wall(2),
        };
        assert_eq!(refused, Err(Refusal::Path(blocked)));
    }
}

#[test]
fn the_low_wall_is_climbed_or_gone_around() {
    let low = wall((500, 0), (500, 400)).with_heights(0, 50).unwrap();
    let walls = [low];
    let tiles = Tiles::new(field(&walls), SIZE);
    let (from, to) = (p(200, 100), p(800, 100));
    let walk = |over| Walk {
        tiles: &tiles,
        field: field(&walls),
        tokens: &[],
        body: body(15, over),
    };
    let straight = walk(true).find(from, to, 2).unwrap();
    assert_eq!(straight, [from, to]);
    // os 50 cm da subida custam o dobro
    assert_eq!(walk(true).passes(&straight), Ok(600_000 + 100_000));
    let around = walk(false).find(from, to, 2).unwrap();
    assert!(around.len() > 2 && walk(false).check(&around).is_ok());
    // em cima do muro não se para
    assert!(walk(true).passes(&[from, p(500, 100)]).is_err());
}

/// O muro baixo em que o enxame está não tapa nada a ele: dali, e até ali, a linha está livre.
#[test]
fn the_low_wall_under_it_hides_nothing() {
    let free = |height: i32, goal: Point| {
        let low = wall((500, 0), (500, 400)).with_heights(0, height).unwrap();
        let walls = [low];
        let tiles = Tiles::new(field(&walls), SIZE);
        let walk = Walk {
            tiles: &tiles,
            field: field(&walls),
            tokens: &[],
            body: body(15, true),
        };
        walk.close_to(p(300, 200), goal, (0, 60), &|_| true)
            .is_some()
    };
    assert!(free(LOW_CM, p(500, 200)));
    // o alto, sim
    assert!(!free(LOW_CM + 1, p(500, 200)));
}

#[test]
fn close_to_the_other_means_with_nothing_between() {
    let walls = parted(450, 100);
    let tiles = Tiles::new(field(&walls), SIZE);
    // do outro lado da parede, encostada nela
    let goal = p(530, 200);
    let tokens = [Shape::circle(goal, 23).unwrap()];
    let walk = Walk {
        tiles: &tiles,
        field: field(&walls),
        tokens: &tokens,
        body: body(23, false),
    };
    let start = p(470, 200);
    let alone = Walk {
        tokens: &[],
        ..walk
    };
    assert!(!alone.straight(start, goal, 80), "a parede está no meio");
    assert!(alone.straight(p(800, 200), goal, 80));
    let end = walk.close_to(start, goal, (46, 80), &|_| true).unwrap();
    assert!(end.x() > 500, "{end:?}");
    let apart = length_millis(end.x() - goal.x(), end.y() - goal.y());
    assert!((46_000..=80_000).contains(&apart), "{apart}");
    // onde não se deixa parar, não se para
    let other = walk.close_to(start, goal, (46, 80), &|q| q != end);
    assert!(other.is_some_and(|q| q != end && q.x() > 500));
    assert_eq!(walk.close_to(start, goal, (46, 80), &|_| false), None);
}

#[test]
fn the_line_that_only_just_enters_the_wall_is_not_straight() {
    // encostada no muro à direita, a reta entra nele um centímetro em 130
    let walls = [wall((720, 0), (720, 600))];
    let tiles = Tiles::new(field(&walls), SIZE);
    let walk = Walk {
        tiles: &tiles,
        field: field(&walls),
        tokens: &[],
        body: body(15, false),
    };
    assert!(walk.straight(p(700, 100), p(700, 230), 38));
    assert!(!walk.straight(p(700, 100), p(701, 230), 38));
}
