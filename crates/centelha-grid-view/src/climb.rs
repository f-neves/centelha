//! Mandar a peça pela parede e pelo teto (ADR 0024, fatia 5): o lugar que o clique aponta, o caminho que a busca do motor acha até ele, o que
//! se diz dele e a linha no desenho. Só a peça que escala e está na luta passa por aqui.
//!
//! A busca pode levar mais de um segundo no pior mapa: ela sai uma vez, no clique, e nunca do movimento do ponteiro.

use centelha_grid::Point;
use centelha_grid::board::seek::{Goal, seek};
use centelha_grid::board::{BARE_WALL_CM, Board, Climbing, Face, Hold, Intent, foot_on};
use centelha_grid::climb::Way;
use centelha_grid::geometry::Shape;
use centelha_grid::ground::Ground;
use centelha_grid::map::Map;
use centelha_grid::tick::Order;
use centelha_grid::way::Tiles;

use crate::math::{Vec3, sqrt};
use crate::scene::Scene;

/// O que se diz enquanto a busca não volta.
pub const SEEKING: &str = "Procurando o caminho…";
pub const NOWHERE: &str = "Não há caminho até aí: escolha outro lugar.";
pub const HERE: &str = "A peça já está aí.";
/// Com o caminho na tela, o que o manda.
pub const AGAIN: &str =
    "Clique de novo no mesmo lugar, ou em “Ir”, para mandar a peça. Esc desiste.";
/// Até onde o segundo clique ainda é no mesmo lugar, em cm.
const SAME_CM: i32 = 40;

const UP: Vec3 = Vec3::new(0.0, 1.0, 0.0);

/// A peça que pode ir pela parede agora.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Who {
    pub piece: u32,
    /// Ela vai ao teto, e o mapa tem algum.
    pub ceiling: bool,
    /// Ela está fora do chão.
    pub up: bool,
}

/// A peça `id`, se ela escala e está na luta: fora dela não há ordem.
pub fn who(board: &Board, map: &Map, id: u32) -> Option<Who> {
    let c = board.climbers().get(id)?;
    board.clock().piece(id)?;
    let Climbing { ceiling, .. } = c.climbing;
    Some(Who {
        piece: id,
        ceiling: ceiling && map.regions().iter().any(|r| r.ceiling().is_some()),
        up: c.hold.is_some(),
    })
}

/// O muro `i` serve para subir, pelo que o mapa de quem olha diz: a porta e a janela têm o clique delas.
pub fn is_plain(map: &Map, i: usize) -> bool {
    i < map.walls().len() && map.openings().iter().all(|o| o.wall() != i)
}

/// O lugar da face do muro `wall` em que o raio do clique bateu, em `at` (metros).
pub fn on_wall(map: &Map, wall: usize, at: Vec3) -> Option<Goal> {
    let w = map.walls().get(wall).filter(|_| is_plain(map, wall))?;
    let m = |v: i32| v as f32 / 100.0;
    let a = (m(w.a().x()), m(w.a().y()));
    let (dx, dz) = (m(w.b().x()) - a.0, m(w.b().y()) - a.1);
    let long = sqrt(dx * dx + dz * dz);
    let (x, z) = (at.x - a.0, at.z - a.1);
    let along = (x * dx + z * dz) / long.max(1e-6);
    Some(Goal::Wall {
        wall,
        face: if dx * z > dz * x {
            Face::Right
        } else {
            Face::Left
        },
        along: crate::pick::to_cm(along.max(0.0).min(long))?,
        z: crate::pick::to_cm(at.y)?,
    })
}

/// O que se diz do lugar antes do clique, e se ele serve.
pub fn hint(map: &Map, goal: Goal) -> (String, bool) {
    let floor = |p: Point| map.ground().floor_at(p);
    let place = match goal {
        Goal::Floor(_) => "No chão".to_owned(),
        Goal::Ceiling(at) => match map.ceiling_at(at) {
            Some(z) => crate::perch::note(false, z - floor(at))[0].clone(),
            None => return ("Não há teto em cima deste ponto".to_owned(), false),
        },
        Goal::Wall { wall, z, .. } => {
            let low = map.walls().get(wall).map_or(0, |w| floor(w.a()));
            crate::perch::note(true, z - low)[0].clone()
        }
    };
    let place = crate::combat::capital(&place);
    (format!("{place}: clique para achar o caminho"), true)
}

/// O segundo clique é no lugar do primeiro.
pub fn same(a: Goal, b: Goal) -> bool {
    let near = |p: i32, q: i32| p.abs_diff(q) <= SAME_CM.unsigned_abs();
    let at = |p: Point, q: Point| near(p.x(), q.x()) && near(p.y(), q.y());
    match (a, b) {
        (Goal::Floor(p), Goal::Floor(q)) | (Goal::Ceiling(p), Goal::Ceiling(q)) => at(p, q),
        (
            Goal::Wall {
                wall,
                face,
                along,
                z,
            },
            Goal::Wall {
                wall: w,
                face: f,
                along: s,
                z: h,
            },
        ) => (wall, face) == (w, f) && near(along, s) && near(z, h),
        _ => false,
    }
}

/// Onde o lugar fica no desenho, para o aviso de que se procura.
pub fn spot(map: &Map, goal: Goal) -> Option<Vec3> {
    let m = |v: i32| v as f32 / 100.0;
    let over = |p: Point, z: i32| Vec3::new(m(p.x()), m(z), m(p.y()));
    Some(match goal {
        Goal::Floor(p) => over(p, map.ground().floor_at(p)),
        Goal::Ceiling(p) => over(p, map.ceiling_at(p)?),
        Goal::Wall { wall, along, z, .. } => {
            let w = map.walls().get(wall)?;
            let (a, b) = (over(w.a(), z), over(w.b(), z));
            a + (b - a).normalize() * m(along)
        }
    })
}

/// O caminho achado, à espera de quem o mande.
#[derive(Debug, Clone, PartialEq)]
pub struct Plan {
    pub piece: u32,
    pub goal: Goal,
    pub intent: Intent,
    pub line: Vec<Bend>,
    /// Por onde, os metros e os Ticks.
    pub text: String,
}

/// O que a busca respondeu.
#[derive(Debug, Clone, PartialEq)]
pub enum Answer {
    /// Só pelo chão: a ordem de sempre, que sai na hora.
    Floor(Intent),
    /// Pela parede ou pelo teto.
    Plan(Plan),
    Here,
    Nowhere,
}

/// Procura o caminho da peça `piece` até `goal`. `grid` é a grade de agora ([`centelha_grid::board::seek::tiles`]), e `tokens`, as peças
/// de que a régua desvia.
pub fn search(
    board: &Board,
    map: &Map,
    grid: (&Tiles, &[Shape]),
    piece: u32,
    goal: Goal,
) -> Answer {
    let found = || {
        let p = board.pieces().get(piece)?;
        let speed = p.pace.movement_cm;
        let found = seek(board, map, grid, (piece, speed), goal)?;
        if found.route.is_empty() {
            return Some(Answer::Here);
        }
        if let Some(points) = found.on_floor() {
            let mut route = vec![p.pos];
            route.extend(points);
            let go = crate::combat::floor_intent(board, piece, &route, false)?;
            return Some(Answer::Floor(go));
        }
        let hold = board.climbers().get(piece).and_then(|c| c.hold);
        let radius = p.body().pass_radius();
        let line = line(map, radius, (p.pos, hold), &found.route)?;
        let ticks = found.spent.div_ceil(found.tick.max(1)).max(1);
        Some(Answer::Plan(Plan {
            piece,
            goal,
            text: told(&found.route, length(&line), ticks),
            line,
            intent: Intent::Order {
                piece,
                order: Order::Climb {
                    route: found.route,
                    speed,
                },
            },
        }))
    };
    found().unwrap_or(Answer::Nowhere)
}

fn told(route: &[Way], meters: f32, ticks: u64) -> String {
    let wall = route.iter().any(|w| matches!(w, Way::Wall { .. }));
    let ceiling = route.iter().any(|w| matches!(w, Way::Ceiling(_)));
    let by = match (wall, ceiling) {
        (true, true) => "Pela parede e pelo teto",
        (true, false) => "Pela parede",
        (false, true) => "Pelo teto",
        (false, false) => "Pelo chão",
    };
    let m = crate::num::comma(f64::from(meters), 1);
    let s = if ticks == 1 { "" } else { "s" };
    format!("{by}: {m} m, {ticks} Tick{s} no passo de Batalha")
}

/// Um ponto da linha, em metros.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Bend {
    pub at: Vec3,
    /// Para onde o apoio olha no trecho que acaba aqui: para cima no chão, para fora na parede, para baixo no teto.
    pub out: Vec3,
    /// Quanto a peça andou desde o ponto de antes. Encostar na parede não conta.
    pub walked: f32,
}

/// Quanto a linha anda, em metros.
pub fn length(line: &[Bend]) -> f32 {
    line.iter().map(|b| b.walked).sum()
}

/// Em que a peça está num ponto do caminho.
#[derive(Clone, Copy)]
enum On {
    Floor,
    Ceiling,
    /// O muro e a face.
    Wall(usize, Face),
}

/// O lugar da peça: o ponto do chão, a altura da base em cm, e em que ela está.
#[derive(Clone, Copy)]
struct Place {
    at: Point,
    z: i32,
    on: On,
    out: Vec3,
}

/// O desenho do caminho `route` de uma peça de raio `radius`, desde o lugar e o apoio dela. Nada, se um trecho não cabe no mapa.
pub fn line(
    map: &Map,
    radius: i32,
    (from, hold): (Point, Option<Hold>),
    route: &[Way],
) -> Option<Vec<Bend>> {
    let pen = Pen::new(map, radius);
    let mut last = match hold {
        None => pen.floor(from),
        Some(Hold::Ceiling { z }) => Place {
            at: from,
            z,
            on: On::Ceiling,
            out: -UP,
        },
        Some(Hold::Wall {
            wall,
            face,
            along,
            z,
            ..
        }) => pen.wall((wall, face), (along, z))?,
    };
    let mut out = vec![pen.bend(last, None)];
    for way in route {
        let places: Option<Vec<Place>> = match way {
            Way::Floor(points) => Some(points.iter().map(|&p| pen.floor(p)).collect()),
            Way::Ceiling(points) => points.iter().map(|&p| pen.ceiling(p)).collect(),
            Way::Wall { wall, face, points } => points
                .iter()
                .map(|&at| pen.wall((*wall, *face), at))
                .collect(),
        };
        for next in places? {
            pen.step(last, next, &mut out);
            last = next;
        }
    }
    Some(out)
}

struct Pen<'a> {
    map: &'a Map,
    ground: Ground,
    radius: i32,
}

impl<'a> Pen<'a> {
    fn new(map: &'a Map, radius: i32) -> Self {
        Self {
            map,
            ground: map.ground(),
            radius,
        }
    }

    fn floor(&self, at: Point) -> Place {
        Place {
            at,
            z: self.ground.floor_at(at),
            on: On::Floor,
            out: UP,
        }
    }

    fn ceiling(&self, at: Point) -> Option<Place> {
        Some(Place {
            at,
            z: self.map.ceiling_at(at)?,
            on: On::Ceiling,
            out: -UP,
        })
    }

    fn wall(&self, (wall, face): (usize, Face), (along, z): (i32, i32)) -> Option<Place> {
        let at = foot_on(self.map, wall, face, along, self.radius)?;
        let w = self.map.walls().get(wall)?;
        let (dx, dy) = (w.b().x() - w.a().x(), w.b().y() - w.a().y());
        let right = Vec3::new(-dy as f32, 0.0, dx as f32).normalize();
        Some(Place {
            at,
            z,
            on: On::Wall(wall, face),
            out: if face == Face::Right { right } else { -right },
        })
    }

    /// O centro da base em `p`, na altura `z`. Na parede, na face dela.
    fn base(&self, p: Place, z: i32) -> Vec3 {
        let m = |v: i32| v as f32 / 100.0;
        let at = Vec3::new(m(p.at.x()), m(z), m(p.at.y()));
        match p.on {
            On::Wall(..) => at - p.out * m(self.radius),
            On::Floor | On::Ceiling => at,
        }
    }

    fn bend(&self, p: Place, walked: Option<f32>) -> Bend {
        Bend {
            at: self.base(p, p.z),
            out: p.out,
            walked: walked.unwrap_or(0.0),
        }
    }

    /// Leva a linha de `a` a `b`.
    fn step(&self, a: Place, b: Place, out: &mut Vec<Bend>) {
        let mut go = |p: Place, z: i32, side: Vec3, counts: bool| {
            let at = self.base(p, z);
            let walked = out.last().map_or(0.0, |l| (at - l.at).length());
            out.push(Bend {
                at,
                out: side,
                walked: if counts { walked } else { 0.0 },
            });
        };
        match (a.on, b.on) {
            // pelo chão, a linha segue as rampas, e o que conta é a distância no plano
            (On::Floor, On::Floor) => {
                let (dx, dy) = (b.at.x() - a.at.x(), b.at.y() - a.at.y());
                let far = sqrt((dx as f32).powi(2) + (dy as f32).powi(2)) / 100.0;
                let n = ((far / 0.25) as i32).max(1);
                for k in 1..=n {
                    let on = |p: i32, d: i32| p + d * k / n;
                    let at = Point::new(on(a.at.x(), dx), on(a.at.y(), dy)).unwrap_or(b.at);
                    let mut next = self.bend(self.floor(at), Some(far / n as f32));
                    next.out = UP;
                    out.push(next);
                }
            }
            (On::Wall(w, f), On::Wall(v, g)) if f != g && self.over(w, v) => {
                let top = self.map.walls().get(w).and_then(|w| w.heights());
                let top = top.map_or(a.z, |h| h.1);
                go(a, top, a.out, true);
                go(b, top, UP, true);
                go(b, b.z, b.out, true);
            }
            // a quina: a peça passa de uma parede à outra sem andar
            (On::Wall(w, f), On::Wall(v, g)) => {
                let same = (w, f) == (v, g) || a.out == b.out;
                go(b, b.z, b.out, same);
            }
            (On::Wall(..), _) => {
                go(a, b.z, a.out, true);
                go(b, b.z, b.out, false);
            }
            (_, On::Wall(..)) => {
                go(b, a.z, a.out, false);
                go(b, b.z, b.out, true);
            }
            _ => go(b, b.z, b.out, true),
        }
    }

    /// Os dois muros são o mesmo, ou estão na mesma reta: de uma face à outra, a peça vai por cima.
    fn over(&self, w: usize, v: usize) -> bool {
        let walls = self.map.walls();
        let (Some(w), Some(v)) = (walls.get(w), walls.get(v)) else {
            return false;
        };
        let (dx, dy) = (w.b().x() - w.a().x(), w.b().y() - w.a().y());
        let off = |p: Point| {
            i64::from(dx) * i64::from(p.y() - w.a().y())
                == i64::from(dy) * i64::from(p.x() - w.a().x())
        };
        off(v.a()) && off(v.b())
    }
}

/// A linha da ordem por trechos que a peça já tem, em cm: `(x, altura, z)`.
pub fn ordered(board: &Board, map: &Map, piece: u32) -> Vec<(i32, i32, i32)> {
    let Some(Order::Climb { route, .. }) = board.orders().get(piece) else {
        return Vec::new();
    };
    let found = || {
        let p = board.pieces().get(piece)?;
        let hold = board.climbers().get(piece).and_then(|c| c.hold);
        line(map, p.body().pass_radius(), (p.pos, hold), route)
    };
    let cm = |v: f32| libm::roundf(v * 100.0) as i32;
    let bends = found().unwrap_or_default();
    bends
        .iter()
        .map(|b| (cm(b.at.x), cm(b.at.y), cm(b.at.z)))
        .collect()
}

/// Quanto cada muro sobe, em metros, para se escolher nele um lugar mais alto do que o desenho mostra: o sem topo vai até o teto ou, sem
/// teto, até onde ele apoia. Quem já está mais alto, por ter alguém nele, fica.
pub fn raised(scene: &Scene, map: &Map) -> Vec<f32> {
    let one = |(i, w): (usize, &crate::scene::Wall)| {
        let now = scene.raised.get(i).copied().unwrap_or(0.0);
        let Some(wall) = map.walls().get(i).filter(|_| is_plain(map, i)) else {
            return now;
        };
        if scene.grown(i).is_some() || wall.heights().is_some_and(|(_, top)| top != i32::MAX) {
            return now;
        }
        let mid = |p: i32, q: i32| i32::midpoint(p, q);
        let middle = Point::new(
            mid(wall.a().x(), wall.b().x()),
            mid(wall.a().y(), wall.b().y()),
        )
        .ok();
        let spots = [middle, Some(wall.a()), Some(wall.b())];
        let ceiling = spots.iter().flatten().filter_map(|&p| map.ceiling_at(p));
        let floor = map.ground().floor_at(middle.unwrap_or(wall.a()));
        let top = ceiling.max().unwrap_or(floor + BARE_WALL_CM);
        now.max(top as f32 / 100.0 - w.base - w.height)
    };
    scene.walls.iter().enumerate().map(one).collect()
}

#[cfg(test)]
mod tests {
    use centelha_grid::board::seek::tiles;
    use centelha_grid::board::{Role, apply, validate};

    use super::*;
    use crate::perch::tests::{MAP, board, everywhere, map, on};

    fn p(x: i32, y: i32) -> Point {
        Point::new(x, y).unwrap()
    }

    /// As aranhas de `holds`, da 2 em diante, na luta.
    fn fight(m: &Map, holds: &[(Point, Hold)], climb: bool) -> Board {
        let mut b = board(m, holds, climb);
        let rolls = b.pieces().iter().map(|(&id, _)| (id, 12, 0)).collect();
        act(&mut b, m, &Intent::Initiative { rolls });
        b
    }

    fn act(b: &mut Board, m: &Map, intent: &Intent) {
        for e in validate(b, m, Role::Master, intent).unwrap() {
            apply(b, m, &e).unwrap();
        }
    }

    fn find(b: &Board, m: &Map, goal: Goal) -> Answer {
        search(b, m, (&tiles(b, m), &[]), 2, goal)
    }

    fn plan(b: &Board, m: &Map, goal: Goal) -> Plan {
        match find(b, m, goal) {
            Answer::Plan(p) => p,
            other => panic!("{other:?}"),
        }
    }

    const fn wall(wall: usize, face: Face, along: i32, z: i32) -> Goal {
        Goal::Wall {
            wall,
            face,
            along,
            z,
        }
    }

    /// A linha mede o que o motor cobra, o texto diz os Ticks dele, e a ordem passa. Os passos são 3 m no chão e 2 m na parede.
    #[test]
    fn the_line_measures_what_the_engine_charges() {
        let m = map();
        let low = [(p(300, 300), Hold::Ceiling { z: 300 })];
        let high = [on(&m, 0, Face::Left, 200, 150, (1, 1))];
        let top = [on(&m, 1, Face::Right, 150, 120, (1, 0))];
        let goals = [
            Goal::Ceiling(p(500, 250)),
            wall(0, Face::Left, 300, 250),
            wall(1, Face::Left, 150, 100),
            wall(2, Face::Left, 250, 120),
        ];
        let mut seen = 0;
        for holds in [&low, &high, &top] {
            let b = fight(&m, holds, true);
            let speed = b.pieces().get(2).unwrap().pace.movement_cm;
            let grid = tiles(&b, &m);
            for goal in goals {
                let Some(found) = seek(&b, &m, (&grid, &[]), (2, speed), goal) else {
                    continue;
                };
                let Answer::Plan(plan) = find(&b, &m, goal) else {
                    continue;
                };
                assert!(validate(&b, &m, Role::Master, &plan.intent).is_ok());
                // em Ticks: o chão a 3 m e a parede a 2 m
                let mut ticks = 0.0;
                for s in &plan.line {
                    ticks += s.walked / if s.out == UP { 3.0 } else { 2.0 };
                }
                let want = found.spent as f32 / found.tick as f32;
                assert!((ticks - want).abs() < 0.06, "{goal:?}: {ticks} e {want}");
                let n = found.spent.div_ceil(found.tick);
                assert!(plan.text.contains(&format!(", {n} Tick")), "{}", plan.text);
                let end = plan.line.last().unwrap().at;
                assert!((end - spot(&m, goal).unwrap()).length() < 0.15, "{goal:?}");
                seen += 1;
            }
        }
        assert!(seen >= 8, "{seen}");
    }

    #[test]
    fn the_plan_says_where_it_goes() {
        let m = map();
        let b = fight(&m, &[(p(300, 300), Hold::Ceiling { z: 300 })], false);
        // no chão, a dois passos: a ordem de sempre, na hora
        let Answer::Floor(Intent::Order { order, .. }) = find(&b, &m, Goal::Floor(p(500, 250)))
        else {
            panic!("pelo chão")
        };
        assert!(matches!(order, Order::GoAlong { .. }));
        assert_eq!(find(&b, &m, Goal::Floor(p(300, 300))), Answer::Here);
    }

    #[test]
    fn up_and_down() {
        let m = map();
        let b = fight(&m, &[(p(300, 300), Hold::Ceiling { z: 300 })], true);
        assert!(who(&b, &m, 2).is_some_and(|w| w.up && w.ceiling));
        assert_eq!(who(&b, &m, 1), None);
        assert_eq!(
            who(
                &board(&m, &[(p(300, 300), Hold::Ceiling { z: 300 })], true),
                &m,
                2
            ),
            None
        );
        let down = plan(&b, &m, Goal::Floor(p(300, 200)));
        assert!(
            down.text.starts_with("Pela parede e pelo teto: "),
            "{}",
            down.text
        );
        assert_eq!(down.line[0].out, -UP);
        assert_eq!(down.line.last().unwrap().out, UP);
        let on = plan(&b, &m, Goal::Ceiling(p(500, 300)));
        assert_eq!(on.text, "Pelo teto: 2,0 m, 1 Tick no passo de Batalha");
        // sem teto no mapa, não há aonde mandar
        let open = Map::from_json(&MAP.replace(", \"teto\": 300", "")).unwrap();
        let c = fight(&open, &[on_open(&open)], true);
        assert!(who(&c, &open, 2).is_some_and(|w| w.up && !w.ceiling));
        assert_eq!(find(&c, &open, Goal::Ceiling(p(500, 300))), Answer::Nowhere);
        assert!(!hint(&open, Goal::Ceiling(p(500, 300))).1);
    }

    fn on_open(m: &Map) -> (Point, Hold) {
        on(m, 0, Face::Left, 200, 150, (1, 1))
    }

    /// A ordem dada tem a mesma linha do plano.
    #[test]
    fn the_order_keeps_the_line() {
        let m = map();
        let mut b = fight(&m, &[(p(300, 300), Hold::Ceiling { z: 300 })], true);
        assert!(ordered(&b, &m, 2).is_empty());
        let go = plan(&b, &m, wall(0, Face::Left, 300, 100));
        act(&mut b, &m, &go.intent);
        let line = ordered(&b, &m, 2);
        assert_eq!(line.len(), go.line.len());
        assert_eq!(line.first(), Some(&(300, 300, 300)));
        assert_eq!(line.last(), Some(&(500, 100, 390)));
        let all = crate::orders::shown(&b, &m, &|_| String::new(), &|_| false);
        assert!(all.iter().any(|o| o.piece == 2 && o.climb == line));
        // a faixa do pedaço que sobe tem largura, como a do deitado
        let bends = [(0.0, UP), (2.0, Vec3::new(0.0, 0.0, 1.0))].map(|(y, out)| Bend {
            at: Vec3::new(0.0, y, 0.0),
            out,
            walked: 0.0,
        });
        let (bytes, n) = crate::mesh::bends(&bends, 0.12);
        let x = |k: usize| f32::from_le_bytes(bytes.0[k * 20..k * 20 + 4].try_into().unwrap());
        assert_eq!(n, 6);
        assert!(((x(1) - x(2)).abs() - 0.12).abs() < 1e-4);
    }

    /// O clique de cada lado do muro é na face daquele lado, também no muro torto.
    #[test]
    fn the_click_is_on_the_face_it_touched() {
        let m = map();
        for (i, (_, hold)) in everywhere(&m).into_iter().enumerate() {
            let Hold::Wall {
                wall: w,
                face,
                along,
                z,
                ..
            } = hold
            else {
                continue;
            };
            let pen = Pen::new(&m, 60);
            let at = pen.wall((w, face), (along, z)).unwrap();
            let Some(goal) = on_wall(&m, w, pen.base(at, z)) else {
                panic!("{i}")
            };
            assert!(same(goal, wall(w, face, along, z)), "{i}: {goal:?}");
        }
        let (a, b) = (
            wall(0, Face::Left, 200, 100),
            wall(0, Face::Right, 200, 100),
        );
        assert!(!same(a, b) && !same(a, wall(0, Face::Left, 260, 100)));
        assert!(!same(a, wall(0, Face::Left, 200, 160)) && same(a, wall(0, Face::Left, 230, 120)));
        assert!(!same(Goal::Floor(p(1, 1)), Goal::Ceiling(p(1, 1))));
        assert_eq!(
            hint(&m, a).0,
            "Na parede, a 1 m do chão: clique para achar o caminho"
        );
    }

    /// Só o muro sem topo sobe, e a porta não é parede.
    #[test]
    fn only_bare_walls_go_up() {
        let m = map();
        let s = crate::combat::scene_of(&board(&m, &[], true), (&m, None), &|_| String::new(), &[]);
        let tall: Vec<f32> = raised(&s.0, &m)
            .iter()
            .zip(&s.0.walls)
            .map(|(up, w)| up + w.height)
            .collect();
        assert_eq!(tall, [3.0, 1.8, 3.0]);
        // só a parede que subiu recebe o clique a 2,5 m
        let ray = crate::camera::Ray {
            origin: Vec3::new(4.0, 2.5, 2.0),
            dir: Vec3::new(0.0, 0.0, 1.0),
        };
        let eye = crate::perch::Eye {
            at: ray.origin,
            right: Vec3::new(1.0, 0.0, 0.0),
        };
        let mut high = s.0.clone();
        high.raised = raised(&s.0, &m);
        let hit = |s: &Scene| crate::pick::pick_wall(s, &ray, eye).map(|h| h.0);
        assert!(hit(&s.0) != Some(crate::pick::Hit::Wall(0)));
        assert_eq!(hit(&high), Some(crate::pick::Hit::Wall(0)));
        let door = MAP.replace(
            "\"tapa\": true, \"topo\": 180",
            "\"tipo\": \"porta\", \"estado\": \"fechada\", \"secreta\": false, \"quem_abre\": \"todos\"",
        );
        let m = Map::from_json(&door).unwrap();
        assert!(is_plain(&m, 0) && !is_plain(&m, 1) && !is_plain(&m, 9));
        assert_eq!(on_wall(&m, 1, Vec3::new(2.0, 1.0, 7.1)), None);
    }

    /// A peça 1 do jogador, que escala, em (400, 250): o combate, o mapa do Mestre, a tela do jogador e o que o servidor mandou a ela.
    #[cfg(feature = "jogador")]
    fn seated(text: &str, floor: bool) -> (Board, Map, crate::player::Seat, String) {
        use centelha_grid::board::view::{Audience, Memory, project_with};
        use centelha_grid::board::{Event, EventKind, wire};
        use centelha_grid::clock::{Mode, Pace};
        let m = Map::from_json(text).unwrap();
        let mut b = Board::new(&m, Mode::Pgr);
        let kind = EventKind::Placed {
            piece: 1,
            body: crate::perch::tests::body(p(400, 250), 25),
            hp: None,
            climbing: Some(Climbing {
                pace: Pace {
                    movement_cm: 200,
                    dash_cm: 0,
                    run_cm: 0,
                },
                ceiling: true,
            }),
        };
        let (v, seq) = (kind.version(), 1);
        apply(&mut b, &m, &Event { v, seq, kind }).unwrap();
        let rolls = vec![(1, 12, 0)];
        act(&mut b, &m, &Intent::Initiative { rolls });
        let memory = if floor {
            Memory::Floor
        } else {
            Memory::Nothing
        };
        let view = project_with(&b, &m, Audience::Players, memory);
        let (known, _) = centelha_grid::door::Doors::new(&m).players_map(&m);
        let known = if floor { known.without_floor() } else { known };
        let players = known.players_text();
        let (text, hash) = (
            wire::view_to_json(&view).unwrap(),
            wire::view_hash_text(&view),
        );
        let file = format!("{{\"mapa\":{players},\"vista\":{text},\"hash_visao\":\"{hash}\"}}");
        let seat = crate::player::Seat::open(&text, &hash, &players, Some(7), Vec::new()).unwrap();
        (b, m, seat, file)
    }

    /// O muro sem topo na divisa de duas regiões: o jogador sobe até o teto do lado em que está, ou até 2 m sem ele. O teto do outro
    /// lado, que o grupo não viu, não muda um byte do que a tela recebe.
    #[cfg(feature = "jogador")]
    #[test]
    fn the_ceiling_behind_the_wall_is_not_told() {
        let map = |near: &str, far: &str| {
            format!(
                r#"{{"version": 7, "nome": "m", "fonte": "Centelha", "licenca": "x", "largura": 1000, "altura": 600, "regioes": [
                {{"tipo": "piso", "pontos": [[0, 0], [500, 0], [500, 600], [0, 600]]{near}}},
                {{"tipo": "piso", "pontos": [[500, 0], [1000, 0], [1000, 600], [500, 600]]{far}}},
                {{"tipo": "piso", "pontos": [[950, 0], [1000, 0], [1000, 50], [950, 50]], "teto": 800}}], "beiras": [], "muros": [
                {{"de": [500, 0], "ate": [500, 600], "espessura": 20, "tapa": true}}]}}"#
            )
        };
        for (near, high) in [
            ("", 200),
            (r#", "teto": 320"#, 320),
            (r#", "teto": 150"#, 150),
        ] {
            let told = |far: &str| {
                let (_, _, seat, file) = seated(&map(near, far), true);
                let (board, map) = (seat.board(), seat.map());
                let grid = tiles(board, map);
                let face = if map.walls()[0].a().y() == 0 {
                    Face::Right
                } else {
                    Face::Left
                };
                // o clique acima do que se alcança vai até onde dá
                let Answer::Plan(plan) =
                    search(board, map, (&grid, &[]), 1, wall(0, face, 250, 900))
                else {
                    panic!("{near} {far}")
                };
                let end = match plan.intent {
                    Intent::Order {
                        order: Order::Climb { route, .. },
                        ..
                    } => match route.last() {
                        Some(Way::Wall { points, .. }) => points.last().map(|p| p.1),
                        _ => None,
                    },
                    _ => None,
                };
                (end, file)
            };
            let plain = told("");
            assert_eq!(plain.0, Some(high), "{near}");
            for far in [r#", "teto": 120"#, r#", "teto": 700"#] {
                assert_eq!(told(far), plain, "{near} {far}");
            }
        }
    }

    /// O jogador sobe com a peça dele num muro em que há uma secreta que o grupo não conhece: a vista, o caminho, a linha e o texto são os
    /// do muro inteiro, byte a byte.
    #[cfg(feature = "jogador")]
    #[test]
    fn the_player_climbs_a_secret_as_a_wall() {
        let parts = MAP.replace(
            r#"{"de": [200, 400], "ate": [600, 400], "espessura": 20, "tapa": true}"#,
            r#"{"de": [200, 400], "ate": [350, 400], "espessura": 20, "tapa": true},
            {"de": [350, 400], "ate": [450, 400], "espessura": 20, "tipo": "porta", "estado": "fechada", "secreta": true, "quem_abre": "mestre"},
            {"de": [450, 400], "ate": [600, 400], "espessura": 20, "tapa": true}"#,
        );
        // o combate de antes do chão na vista traz o teto no mapa. No de agora, quem diz o teto é a vista
        let told = |text: &str, floor: bool| {
            let (b, m, seat, file) = seated(text, floor);
            let (board, map) = (seat.board(), seat.map());
            let grid = tiles(board, map);
            let wall_of = |y| map.walls().iter().position(|w| w.a().y() == y).unwrap();
            let plans = [
                wall(wall_of(400), Face::Left, 200, 250),
                Goal::Ceiling(p(300, 300)),
            ]
            .map(|goal| search(board, map, (&grid, &[]), 1, goal));
            assert_eq!(who(board, map, 1).map(|w| w.ceiling), Some(true));
            for plan in &plans {
                let Answer::Plan(plan) = plan else {
                    panic!("{plan:?}")
                };
                // o servidor aceita, e quem confere é o motor com o mapa do Mestre
                let role = Role::Player(7);
                assert!(validate(&b, &m, role, &plan.intent).is_ok());
            }
            (plans, file)
        };
        let both = [false, true].map(|floor| {
            let whole = told(MAP, floor);
            assert_eq!(whole, told(&parts, floor));
            whole.1
        });
        let file = format!("[{}]\n", both.join(","));
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/sobe.json");
        if std::env::var("MESA_FIXTURES").is_ok_and(|v| v == "regravar") {
            std::fs::write(path, &file).unwrap();
        }
        assert!(
            std::fs::read_to_string(path).unwrap() == file,
            "{path}: MESA_FIXTURES=regravar o refaz"
        );
    }
}
