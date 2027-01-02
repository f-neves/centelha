//! A busca do caminho por trechos (ADR 0024): tudo o que ela oferece o motor aceita, e o caminho é o de menos Ticks, nos mapas do
//! repositório com teto posto aqui.

mod table;

use std::cell::RefCell;
use std::time::Instant;

use centelha_grid::board::preview::board_of;
use centelha_grid::board::seek::{Found, Goal, seek, tiles};
use centelha_grid::board::view::{Audience, project};
use centelha_grid::board::{
    Board, Climbing, Event, EventKind, Face, Hold, Intent, Owner, Piece, Role, apply, validate,
};
use centelha_grid::climb::Way;
use centelha_grid::clock::{Mode, Pace};
use centelha_grid::geometry::length_millis;
use centelha_grid::ground::Support;
use centelha_grid::map::{Map, Opening};
use centelha_grid::path::check_path;
use centelha_grid::tick::{Field, Order};
use centelha_grid::way::{Tiles, Walk, Walker};
use centelha_grid::{Point, Shape};
use proptest::prelude::*;
use proptest::sample::Index;
use serde_json::{Value, json};
use table::{bad, p, piece};

const GM: Role = Role::Master;

/// De quantos em quantos mapas, e quantos cliques em cada um, na prova do chão de sempre.
const STEP: usize = 4;
const CLICKS: u32 = 8;

/// Os mapas do repositório, cada piso com um teto `over` cm acima do ponto mais alto dele.
fn ready(over: i64) -> Vec<(String, Map)> {
    let dir = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../centelha-web/art/grid/mapas"
    );
    let files = std::fs::read_dir(dir).unwrap_or_else(|e| bad(&format!("{e}")));
    let mut paths: Vec<_> = files.flatten().map(|f| f.path()).collect();
    paths.retain(|p| p.extension().is_some_and(|e| e == "json"));
    paths.sort();
    let mut out = Vec::new();
    for path in paths {
        let text = std::fs::read_to_string(&path).unwrap_or_default();
        let mut m: Value = serde_json::from_str(&text).unwrap_or_default();
        m["version"] = json!(7);
        for r in m["regioes"].as_array_mut().into_iter().flatten() {
            if r["tipo"] == "piso" {
                r["teto"] = json!(highest(r) + over);
            }
        }
        let map = Map::from_json(&m.to_string());
        let map = map.unwrap_or_else(|e| bad(&format!("{}: {e}", path.display())));
        let name = path.file_stem().unwrap_or_default().to_string_lossy();
        out.push((name.into_owned(), map));
    }
    out
}

/// O ponto mais alto do piso: a `altura` dele, ou a da ponta de cima da rampa.
fn highest(region: &Value) -> i64 {
    let end = |k: &str| region["rampa"][k][2].as_i64();
    let all = [region["altura"].as_i64(), end("de"), end("ate")];
    all.into_iter().flatten().max().unwrap_or(0)
}

/// Uma peça do sorteio: a base, a altura, e os passos no chão e na parede.
#[derive(Debug, Clone, Copy)]
struct Who {
    radius: i32,
    height: i32,
    floor: i32,
    climb: i32,
    swarm: bool,
}

/// A mesa com a peça 1, que se move, e as inimigas dela.
struct Mesa {
    m: Map,
    board: Board,
    tiles: Tiles,
    /// O lado de quem se põe, se não é o de sempre: a 1 de um, as outras do outro.
    side: Option<u32>,
}

impl Mesa {
    fn new(m: &Map) -> Self {
        let board = Board::new(m, Mode::Pgr);
        Self {
            tiles: tiles(&board, m),
            m: m.clone(),
            board,
            side: None,
        }
    }

    fn event(&mut self, kind: EventKind) -> bool {
        let e = Event {
            v: kind.version(),
            seq: self.board.seq() + 1,
            kind,
        };
        apply(&mut self.board, &self.m, &e).is_ok()
    }

    fn act(&mut self, intent: &Intent) {
        let events = validate(&self.board, &self.m, GM, intent);
        let events = events.unwrap_or_else(|why| bad(&format!("{why} {intent:?}")));
        for e in &events {
            apply(&mut self.board, &self.m, e).unwrap_or_else(|why| bad(&format!("{why}")));
        }
    }

    /// Põe a peça na luta, se ela couber ali.
    fn put(&mut self, id: u32, at: Point, who: Who) -> bool {
        let mut body = piece(at.x(), at.y(), Owner::Master);
        (body.radius, body.height, body.side) =
            (who.radius, who.height, self.side.unwrap_or(id.min(2) - 1));
        if id == 1 {
            body.owner = Owner::Player(7);
        }
        body.swarm = who.swarm.then_some(who.radius / 2 + 1);
        let pace = |movement_cm| Pace {
            movement_cm,
            dash_cm: 0,
            run_cm: 0,
        };
        body.pace = pace(who.floor);
        let climbing = (who.climb > 0).then(|| Climbing {
            pace: pace(who.climb),
            ceiling: true,
        });
        let placed = self.event(EventKind::Placed {
            piece: id,
            body,
            hp: None,
            climbing,
        });
        if placed {
            self.act(&Intent::Initiative {
                rolls: vec![(id, 12, 0)],
            });
        }
        placed
    }

    fn seek(&self, id: u32, goal: Goal) -> Option<Found> {
        let me = self.board.pieces().get(id)?;
        let tokens = foes(&self.board, id, 0);
        let paces = (id, me.pace.movement_cm);
        seek(&self.board, &self.m, (&self.tiles, &tokens), paces, goal)
    }

    /// Dá a ordem e a completa: a peça chega a `goal`.
    fn goes(&mut self, id: u32, found: &Found, goal: Goal) {
        if found.route.is_empty() {
            return;
        }
        let Some(me) = self.board.pieces().get(id).copied() else {
            return;
        };
        let speed = me.pace.movement_cm;
        // a busca do chão passa rente a uma inimiga, e o arredondamento do Tick pode parar a peça nela
        let near = foes(&self.board, id, 2);
        let tight = |(k, way): (usize, &Way)| {
            let Way::Floor(points) = way else {
                return false;
            };
            let from = (k == 0).then_some(me.pos);
            let line: Vec<Point> = from.into_iter().chain(points.iter().copied()).collect();
            check_path(me.radius, &line, &[], &near, &[]).is_err()
        };
        // e a ordem só de chão não conta com quem está pendurado no caminho
        let hangs = |(o, _): (&u32, &Piece)| {
            let c = self.board.climbers().get(*o);
            *o != id && c.is_some_and(|c| c.hold.is_some())
        };
        let hung = found.on_floor().is_some() && self.board.pieces().iter().any(hangs);
        let close = hung || found.route.iter().enumerate().any(tight);
        let order = order(found, speed);
        self.act(&Intent::Order { piece: id, order });
        self.act(&Intent::Complete { piece: id });
        let at = self.board.pieces().get(id).map(|p| p.pos);
        let hold = self.board.climbers().get(id).and_then(|c| c.hold);
        let arrived = match (goal, hold) {
            (Goal::Floor(q), None) | (Goal::Ceiling(q), Some(Hold::Ceiling { .. })) => {
                at == Some(q)
            }
            (Goal::Wall { .. }, Some(Hold::Wall { .. })) => true,
            _ => false,
        };
        COUNT.with_borrow_mut(|c| {
            c.went += 1;
            c.stopped += usize::from(!arrived);
        });
        assert!(arrived || close, "{goal:?} {at:?} {hold:?} {found:?}");
    }
}

/// A ordem do caminho: a de sempre, se ele é só de chão.
fn order(found: &Found, speed: i32) -> Order {
    match found.on_floor() {
        Some(path) => Order::GoAlong {
            path: path.to_vec(),
            speed,
            jump: false,
        },
        None => Order::Climb {
            route: found.route.clone(),
            speed,
        },
    }
}

/// As inimigas de `id`, com `more` cm a mais: as que a régua desvia.
fn foes(board: &Board, id: u32, more: i32) -> Vec<Shape> {
    let side = board.pieces().get(id).map(|p| p.side);
    let others = { board.pieces().iter() }.filter(|o| Some(o.1.side) != side);
    others
        .filter_map(|o| Shape::circle(o.1.pos, o.1.radius + more).ok())
        .collect()
}

/// Um destino sorteado: o que é, onde no mapa, o muro, a face e a altura.
type Spot = (u8, (u32, u32), Index, bool, u32);

fn any_spot() -> impl Strategy<Value = Spot> {
    let along = || 0..1000_u32;
    (
        0..5_u8,
        (along(), along()),
        any::<Index>(),
        any::<bool>(),
        along(),
    )
}

fn part(of: i32, f: u32) -> i32 {
    i32::try_from(i64::from(f) * i64::from(of) / 1000).unwrap_or(0)
}

fn floor(m: &Map, at: (u32, u32)) -> Point {
    p(part(m.width(), at.0), part(m.height(), at.1))
}

fn goal(m: &Map, (kind, at, k, face, high): Spot) -> Goal {
    match kind {
        0 | 1 => Goal::Floor(floor(m, at)),
        2 => Goal::Ceiling(floor(m, at)),
        _ => {
            let wall = k.index(m.walls().len());
            let w = m.walls()[wall];
            let (x, y) = (w.b().x() - w.a().x(), w.b().y() - w.a().y());
            let long = i32::try_from(length_millis(x, y) / 1000).unwrap_or(0);
            Goal::Wall {
                wall,
                face: if face { Face::Left } else { Face::Right },
                along: part(long, at.0),
                z: part(400, high),
            }
        }
    }
}

fn anyone() -> impl Strategy<Value = Who> {
    (10..90_i32, 20..180_i32, 100..400_i32, 50..400_i32, 0..6_u8).prop_map(
        |(radius, height, floor, climb, swarm)| Who {
            radius,
            height,
            floor,
            climb,
            swarm: swarm == 0,
        },
    )
}

/// O que o sorteio conta: os pedidos a mais de um destino, os com caminho, os com troca de apoio, e os que vão direto em mais Ticks que
/// por um lugar do meio.
#[derive(Debug, Default)]
struct Count {
    asked: usize,
    found: usize,
    climbs: usize,
    worse: usize,
    /// As ordens completadas, e as que pararam rente a uma inimiga.
    went: usize,
    stopped: usize,
    times: Vec<(u128, String)>,
}

thread_local! {
    static MAPS: Vec<(String, Map)> = [200, 400].into_iter().flat_map(ready).collect();
    static COUNT: RefCell<Count> = RefCell::default();
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 40, failure_persistence: None, ..ProptestConfig::default() })]

    fn offers(
        map in any::<Index>(),
        from in (0..1000_u32, 0..1000_u32),
        (to, then) in (any_spot(), any_spot()),
        who in anyone(),
        foes in prop::collection::vec(((0..1000_u32, 0..1000_u32), any_spot(), anyone()), 0..4),
    ) {
        MAPS.with(|maps| draw(map.get(maps), from, [to, then], who, &foes));
    }
}

fn draw(
    (name, m): &(String, Map),
    from: (u32, u32),
    [to, then]: [Spot; 2],
    who: Who,
    foes: &[((u32, u32), Spot, Who)],
) {
    let mut t = Mesa::new(m);
    let here = floor(m, from);
    // de dentro de um muro só se sai pelo chão
    let free = check_path(
        if who.swarm {
            who.radius / 2 + 1
        } else {
            who.radius
        },
        &[here, here],
        &m.path_walls(),
        &[],
        &[],
    )
    .is_ok();
    if !free || !t.put(1, here, who) {
        return;
    }
    for (id, &(at, hangs, foe)) in (2..).zip(foes) {
        // duas peças postas uma sobre a outra pelo Mestre: nenhuma ordem sai dali
        let (at, r) = (floor(m, at), i64::from(who.radius + foe.radius) * 1000);
        let gap = length_millis(at.x() - here.x(), at.y() - here.y());
        if i64::try_from(gap).unwrap_or(0) < r {
            continue;
        }
        // a inimiga vai para o lugar dela como a peça vai: também a da parede e a do teto
        if t.put(id, at, foe)
            && let Some(found) = t.seek(id, goal(m, hangs))
        {
            t.goes(id, &found, goal(m, hangs));
        }
    }
    let last = goal(m, then);
    let now = Instant::now();
    let direct = t.seek(1, last);
    let took = now.elapsed().as_millis();
    COUNT.with_borrow_mut(|c| {
        c.asked += 1;
        c.found += usize::from(direct.is_some());
        let climbs = direct.as_ref().is_some_and(|f| f.on_floor().is_none());
        c.climbs += usize::from(climbs);
        c.times.push((took, name.clone()));
    });
    // por um lugar do meio também se chega: o direto existe, e não gasta mais Ticks
    let mut whole = 0;
    for goal in [goal(m, to), last] {
        let Some(found) = t.seek(1, goal) else {
            return;
        };
        t.goes(1, &found, goal);
        whole += found.spent;
    }
    let ticks = |spent: u64, tick: u64| spent.div_ceil(tick);
    let fewest = |f: &Found| ticks(f.spent, f.tick) <= ticks(whole + whole / 50, f.tick);
    // o chão em linha reta e livre é a ordem de sempre, ainda que por cima se ganhasse um Tick
    let straight = |f: &Found| f.on_floor().is_some_and(|p| p.len() < 2);
    if !direct.as_ref().is_some_and(|f| fewest(f) || straight(f)) {
        println!(
            "pior: {name} {from:?} {who:?} {last:?} por {:?}",
            goal(m, to)
        );
        println!("  {whole} {direct:?}");
        COUNT.with_borrow_mut(|c| c.worse += 1);
    }
}

/// O que a busca oferece, a ordem aceita, e completada leva a peça até lá. A grade é de 20 cm, e num vão justo ela pode não ver o caminho
/// melhor: isso não passa de um em cem.
#[test]
fn what_it_offers_is_accepted() {
    offers();
    COUNT.with_borrow_mut(|c| {
        c.times.sort();
        let n = c.times.len();
        let at = |k: usize| c.times.get(n * k / 1000);
        println!(
            "{} pedidos, {} com caminho, {} com troca, {} piores; {} ordens, {} paradas; ms: {:?} {:?} {:?} {:?}",
            c.asked,
            c.found,
            c.climbs,
            c.worse,
            c.went,
            c.stopped,
            at(500),
            at(900),
            at(990),
            c.times.last()
        );
        assert!(c.found > 0 && c.climbs > 0);
        assert!(c.worse * 100 <= c.asked.max(100));
    });
}

/// O jogador busca no mapa dele, e o motor aceita dele o que ela acha. A secreta que o grupo não conhece e um muro comum no lugar dela dão
/// a mesma resposta, e por essa parede se escala. A inimiga escondida no caminho não muda nada.
#[test]
fn the_secret_door_answers_like_a_wall() {
    let (mut asked, mut over, mut hidden) = (0, 0, 0);
    for (name, m) in ready(300) {
        let secret = |o: &&Opening| o.secret();
        let doors: Vec<usize> = { m.openings().iter().filter(secret) }
            .map(|o| o.wall())
            .collect();
        if doors.is_empty() {
            continue;
        }
        let (same, origin) = Board::new(&m, Mode::Pgr).doors().players_map(&m);
        for door in doors.into_iter().take(2) {
            let w = &m.walls()[door];
            let wall = origin.iter().position(|o| o.contains(&door));
            let wall = wall.unwrap_or_else(|| bad("o muro do grupo"));
            let (x, y) = (w.b().x() - w.a().x(), w.b().y() - w.a().y());
            let long = i32::try_from(length_millis(x, y) / 1000).unwrap_or(0);
            let at = |k: i32| {
                let side = |a: i32, b: i32, n: i32| i32::midpoint(a, b) + k * n / long.max(1);
                let (x, y) = (
                    side(w.a().x(), w.b().x(), y),
                    side(w.a().y(), w.b().y(), -x),
                );
                Point::new(x, y).ok()
            };
            for k in [-120, 120] {
                let (Some(from), Some(to), Some(between)) = (at(k), at(-k), at(k / 2)) else {
                    continue;
                };
                let hung = |face| Goal::Wall {
                    wall,
                    face,
                    along: 20,
                    z: 120,
                };
                let (left, right) = (hung(Face::Left), hung(Face::Right));
                let goals = [Goal::Floor(to), Goal::Ceiling(to), left, right];
                let world = |m: &Map, lurks: bool| {
                    let mut t = Mesa::new(m);
                    let who = Who {
                        radius: 25,
                        height: 60,
                        floor: 300,
                        climb: 200,
                        swarm: false,
                    };
                    if !t.put(1, from, who) {
                        return None;
                    }
                    if lurks {
                        if !t.put(2, between, who) {
                            return None;
                        }
                        t.act(&Intent::Hide {
                            piece: 2,
                            mark: false,
                        });
                    }
                    Some(t)
                };
                let answers = |t: &Mesa| {
                    let (mine, _) = t.board.doors().players_map(&t.m);
                    let view = project(&t.board, &t.m, Audience::Players, None);
                    let board = board_of(&view, &mine);
                    let (tiles, tokens) = (tiles(&board, &mine), foes(&board, 1, 0));
                    goals.map(|g| seek(&board, &mine, (&tiles, &tokens), (1, 300), g))
                };
                let Some(plain) = world(&m, false) else {
                    continue;
                };
                let answer = answers(&plain);
                let wall = world(&same, false).as_ref().map(answers);
                assert_eq!(Some(&answer), wall.as_ref(), "{name} {from:?} {to:?}");
                let lurks = world(&m, true);
                if let Some(t) = &lurks {
                    hidden += 1;
                    assert_eq!(answer, answers(t), "{name} {from:?} {to:?}");
                }
                for found in answer.iter().flatten().filter(|f| !f.route.is_empty()) {
                    asked += 1;
                    let on = |way: &Way| matches!(way, Way::Wall { .. });
                    over += usize::from(found.route.iter().any(on));
                    let order = Intent::Order {
                        piece: 1,
                        order: order(found, 300),
                    };
                    for t in [Some(&plain), lurks.as_ref()].into_iter().flatten() {
                        let said = validate(&t.board, &t.m, Role::Player(7), &order);
                        assert!(said.is_ok(), "{name} {said:?} {found:?}");
                    }
                }
            }
        }
    }
    assert!(
        asked > 5 && over > 5 && hidden > 3,
        "{asked} {over} {hidden}"
    );
}

/// O clique no chão, com inimigas e aliadas perto do caminho. Quem não escala recebe os pontos da busca do chão, ou a reta, se ela não
/// acha nada e a reta serve; e nada, se nem isso. Quem escala também, salvo se por cima chega num Tick antes.
#[test]
fn the_floor_is_the_way_of_always() {
    let (mut asked, mut bends, mut over, mut none) = (0, 0, 0, 0);
    for (name, m) in ready(300).into_iter().step_by(STEP) {
        if !m.objects().is_empty() {
            continue;
        }
        let (walls, difficult, ground) = (m.path_walls(), m.difficult(), m.ground());
        for k in 0..CLICKS {
            let from = floor(&m, (k * 313 % 1000, k * 71 % 1000));
            let to = floor(&m, (k * 531 % 1000, k * 377 % 1000));
            if from == to {
                continue;
            }
            let world = |climb: i32| {
                let mut t = Mesa::new(&m);
                let mut who = Who {
                    radius: 30,
                    height: 170,
                    floor: 300,
                    climb,
                    swarm: false,
                };
                if !t.put(1, from, who) {
                    return None;
                }
                // três inimigas e uma aliada rente à reta, a poucos centímetros de a barrar, para um lado ou para o outro
                who.climb = 0;
                let (x, y) = (to.x() - from.x(), to.y() - from.y());
                let long = i32::try_from(length_millis(x, y) / 1000)
                    .unwrap_or(0)
                    .max(1);
                for (n, id) in (1..).zip([2, 3, 4, 5]) {
                    let off = (i32::try_from(k).unwrap_or(0) * 7 + n * 11) % 9 + 56;
                    let off = if n % 2 == 0 { off } else { -off };
                    let at = Point::new(
                        from.x() + x * n / 5 - y * off / long,
                        from.y() + y * n / 5 + x * off / long,
                    );
                    let Ok(at) = at else { continue };
                    let far = { t.board.pieces().iter() }.all(|o| {
                        length_millis(o.1.pos.x() - at.x(), o.1.pos.y() - at.y()) > 60_000
                    });
                    if far {
                        t.side = Some(if id == 5 { 0 } else { 1 });
                        t.put(id, at, who);
                        t.side = None;
                    }
                }
                Some(t)
            };
            let (Some(walks), Some(climbs)) = (world(0), world(250)) else {
                continue;
            };
            let tokens = foes(&walks.board, 1, 0);
            let walk = Walk {
                tiles: &walks.tiles,
                field: Field {
                    walls: &walls,
                    difficult: &difficult,
                    ground: Some(&ground),
                },
                tokens: &tokens,
                body: Walker {
                    radius: 30,
                    steps: 170.into(),
                    support: Support::Biped,
                    over: false,
                },
            };
            let line = walk.find(from, to, 2).unwrap_or_else(|| vec![from, to]);
            // em cima da aliada a tela não deixa parar
            let ally = walks.board.pieces().get(5).map(|a| a.pos);
            let free = ally.is_none_or(|a| length_millis(a.x() - to.x(), a.y() - to.y()) >= 60_000);
            let today = (free && walk.check(&line).is_ok()).then(|| line[1..].to_vec());
            let found = walks.seek(1, Goal::Floor(to));
            let got = found.as_ref().and_then(Found::on_floor);
            assert_eq!(got, today.as_deref(), "{name} {from:?} {to:?}");
            asked += 1;
            bends += usize::from(line.len() > 2);
            none += usize::from(today.is_none());
            if let Some(mine) = found {
                let other = climbs.seek(1, Goal::Floor(to));
                let other = other.unwrap_or_else(|| bad(&format!("{name} {from:?} {to:?}")));
                if other.on_floor() != today.as_deref() {
                    let ticks = |f: &Found| f.spent.div_ceil(f.tick);
                    assert!(
                        ticks(&other) < ticks(&mine),
                        "{name} {from:?} {to:?} {other:?} {mine:?}"
                    );
                    over += 1;
                }
            }
        }
    }
    println!("{asked} cliques, {bends} com dobra, {none} sem caminho, {over} por cima");
    assert!(asked > 10 && bends > 3, "{asked} {bends}");
}

/// O tempo de um clique no mapa com mais parede, para todo lado. Roda à parte, em `--release`.
#[test]
#[ignore = "mede o tempo"]
fn the_click_in_the_worst_map() {
    let mut all = Vec::new();
    for (name, m) in ready(300) {
        let mut times = Vec::new();
        for (radius, k) in [(25, 0), (75, 400)]
            .into_iter()
            .flat_map(|r| (0..40_u32).map(move |k| (r.0, k + r.1)))
        {
            let who = Who {
                radius,
                height: 60,
                floor: 300,
                climb: 200,
                swarm: false,
            };
            let mut t = Mesa::new(&m);
            if !t.put(1, floor(&m, (k * 313 % 1000, k * 71 % 1000)), who) {
                continue;
            }
            let to = floor(&m, (k * 531 % 1000, k * 377 % 1000));
            for goal in [Goal::Floor(to), Goal::Ceiling(to)] {
                let now = Instant::now();
                let found = t.seek(1, goal);
                times.push((now.elapsed().as_micros() / 100, found.is_some()));
            }
        }
        times.sort_unstable();
        let n = times.len();
        all.push((times[n - 1], times[n / 2], n, name));
    }
    all.sort();
    for a in all.iter().rev().take(6) {
        println!(
            "décimos de ms: pior {:?}, mediana {:?}, de {}, em {}",
            a.0, a.1, a.2, a.3
        );
    }
}
