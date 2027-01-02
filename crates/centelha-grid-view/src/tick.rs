//! O Tick e as áreas (tarefa G003, fatia 3): as ordens de várias peças, o `resolve_tick` do motor (CB5) e quem a
//! área pega, com a faixa (CB7). A tela guarda as ordens e anima o resultado; quem decide onde cada peça para, e
//! quanto do corpo fica dentro da área, é o motor.
//!
//! A ordem de ir guarda os pontos do caminho que a tela achou e vai inteira ao motor (`Order::GoAlong`): o passo,
//! o terreno e o encontro contam ao longo das dobras. Depois do Tick, a ordem fica com o que falta a partir de onde
//! o motor pôs a peça.

use std::collections::BTreeMap;

use centelha_grid::area::{Area, AreaBand, band, fraction_in_volume};
use centelha_grid::clock::{ById, MoveRefusal, Pace, StepOutcome};
use centelha_grid::sight::Sight;
use centelha_grid::tick::{Body, Order};
use centelha_grid::{Dir, Point, Shape};

use crate::board::{Board, point};
use crate::elevation::viewer;
use crate::fita::Fita;
use crate::scene::{AreaShape, STEP_CM, Scene, TOKEN_R_CM};

/// A ordem de uma peça, guardada entre os Ticks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Plan {
    /// Ir pelo caminho: os pontos que faltam, sem o começo (o motor recebe todos).
    Go(Vec<Point>),
    /// Ir pelo caminho saltando a primeira descida acima da que se anda (R73, A4): a ordem vai com `jump: true`, e
    /// o motor para a peça no pouso.
    Jump(Vec<Point>),
    /// Ir de encontro à peça (para no alcance de quem vai).
    Approach(usize),
    /// Seguir a peça (para ao encostar).
    Follow(usize),
}

impl Plan {
    /// O nome da ordem no estado da página.
    pub fn kind(&self) -> &'static str {
        match self {
            Self::Go(_) => "ir",
            Self::Jump(_) => "salto",
            Self::Approach(_) => "encontro",
            Self::Follow(_) => "seguir",
        }
    }
}

/// Uma peça que se moveu no Tick: de onde, para onde (em cm) e para onde fica olhando.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Move {
    pub piece: usize,
    pub from: (i32, i32),
    pub to: (i32, i32),
    pub dir: (i32, i32),
    /// Por onde passou, de `from` a `to`: as dobras do caminho que o motor andou (em reta, só as duas pontas).
    pub via: Vec<(i32, i32)>,
    /// A altura da queda, em cm, se a peça saltou para baixo neste Tick (`drops` do motor). Sem dano: o motor de
    /// regras é quem decide a queda.
    pub fall: Option<i32>,
}

/// As ordens guardadas, uma vaga por peça (pelo índice na cena).
pub type Plans = Vec<Option<Plan>>;

/// Os corpos do motor no começo do Tick, um por peça (o número é o índice na cena). Montados um a um: o
/// `collect` de um mapa ordenado traz uma ordenação inteira por tipo, e o pacote cresce à toa.
pub fn bodies(scene: &Scene) -> BTreeMap<u32, Body> {
    let mut out = BTreeMap::new();
    for (i, p) in scene.pieces.iter().enumerate() {
        let (Ok(id), Some(pos)) = (u32::try_from(i), point(p.cm)) else {
            continue;
        };
        out.insert(
            id,
            Body {
                pos,
                radius: TOKEN_R_CM,
                side: p.side,
                standing: p.standing,
                overhead_lift: p.lift,
                reach: p.reach,
                height: p.body_height(),
                support: p.support,
                swarm: None,
            },
        );
    }
    out
}

/// As ordens do motor para este Tick, todas com o passo de teste.
pub fn orders(plans: &[Option<Plan>]) -> BTreeMap<u32, Order> {
    let speed = STEP_CM;
    let mut out = BTreeMap::new();
    for (i, plan) in plans.iter().enumerate() {
        let Ok(id) = u32::try_from(i) else { continue };
        let order = match plan {
            Some(Plan::Go(rest)) if !rest.is_empty() => Some(Order::GoAlong {
                path: rest.clone(),
                speed,
                jump: false,
            }),
            Some(Plan::Jump(rest)) if !rest.is_empty() => Some(Order::GoAlong {
                path: rest.clone(),
                speed,
                jump: true,
            }),
            Some(Plan::Go(_) | Plan::Jump(_)) => None,
            Some(Plan::Approach(t)) => u32::try_from(*t).ok().map(|target| Order::Approach {
                target,
                speed,
                jump: false,
            }),
            Some(Plan::Follow(t)) => u32::try_from(*t)
                .ok()
                .map(|target| Order::Follow { target, speed }),
            None => None,
        };
        if let Some(o) = order {
            out.insert(id, o);
        }
    }
    out
}

/// O que falta do caminho `rest` (sem o começo `from`) com a peça em `to`: os pontos depois do trecho em que ela
/// parou. O motor guarda a posição em cm inteiros, então o trecho é o primeiro a até 2 cm dela (ou o mais perto).
///
/// Isso só vale porque o caminho da tela é o menor que a busca achou e não cruza a si mesmo: o primeiro trecho
/// perto da peça é o trecho em que ela está. Com um caminho desenhado à mão, que pode cruzar a si mesmo, o motor
/// teria de devolver o trecho em que a peça parou.
pub fn remaining(from: Point, rest: &[Point], to: Point) -> Vec<Point> {
    use centelha_grid::geometry::dist2_point_segment;
    let mut prev = from;
    let mut best = (i128::MAX, rest.len());
    for (k, &q) in rest.iter().enumerate() {
        let d = dist2_point_segment(to, prev, q);
        let (n, den) = (d.num(), d.den().max(1));
        if n <= 4 * den {
            best = (0, k);
            break;
        }
        let approx = n / den;
        if approx < best.0 {
            best = (approx, k);
        }
        prev = q;
    }
    let k = best.1.min(rest.len());
    let mut out: Vec<Point> = rest[k..].to_vec();
    if out.first() == Some(&to) {
        out.remove(0);
    }
    out
}

/// Os passos de cada peça para o relógio: o passo de teste nos três (o Deslocamento, o Arranque e a Corrida das
/// fichas ainda não chegam ao tabuleiro).
pub fn paces(scene: &Scene) -> ById<Pace> {
    let mut out = ById::new();
    for i in 0..scene.pieces.len() {
        if let Ok(id) = u32::try_from(i) {
            out.insert(
                id,
                Pace {
                    movement_cm: STEP_CM,
                    dash_cm: STEP_CM,
                    run_cm: STEP_CM,
                },
            );
        }
    }
    out
}

/// Roda um Tick pelo relógio (G016): cada ordem passa pela fase da peça, e o motor resolve as que passaram todas
/// juntas. Devolve quem se moveu e as ordens recusadas pela fase, e atualiza as ordens: a de ir fica com o que
/// falta do caminho e acaba no último ponto; qualquer ordem acaba se a peça não saiu do lugar. A de saltar acaba
/// no pouso: o salto encerra o movimento da peça. A ordem recusada fica como estava, para o próximo Tick.
pub fn run(
    scene: &Scene,
    board: &Board,
    plans: &mut Plans,
    fita: &mut Fita,
) -> (Vec<Move>, ById<MoveRefusal>) {
    let start = bodies(scene);
    let StepOutcome {
        tick: outcome,
        refused,
    } = fita.step(&start, &orders(plans), board.field(), &paces(scene));
    let end = &outcome.positions;
    let mut moves = Vec::new();
    for (&id, body) in &start {
        let i = id as usize;
        if refused.contains(id) {
            continue;
        }
        let Some(&to) = end.get(&id) else { continue };
        let still = to == body.pos;
        let fall = outcome.drops.get(&id).map(|d| d.height);
        let mut via = vec![body.pos];
        let done = match plans.get_mut(i).and_then(Option::as_mut) {
            Some(Plan::Go(rest) | Plan::Jump(rest)) => {
                let left = remaining(body.pos, rest, to);
                via.extend_from_slice(&rest[..rest.len() - left.len()]);
                *rest = left;
                still || rest.is_empty() || fall.is_some()
            }
            Some(_) => still,
            None => false,
        };
        if done && let Some(slot) = plans.get_mut(i) {
            *slot = None;
        }
        if still {
            continue;
        }
        if via.last() != Some(&to) {
            via.push(to);
        }
        let before = scene.pieces[i].dir;
        let last = via.len().saturating_sub(2);
        let dir = Dir::between(via[last], to).map_or(before, Dir::components);
        moves.push(Move {
            piece: i,
            from: (body.pos.x(), body.pos.y()),
            to: (to.x(), to.y()),
            dir,
            via: via.iter().map(|q| (q.x(), q.y())).collect(),
            fall,
        });
    }
    // Quem vai de encontro fica olhando para onde o alvo terminou (vira para quem ataca). Quem segue não ataca
    // (CB14): fica com a direção do último trecho que andou, como quem vai.
    let ends: Vec<(usize, (i32, i32))> = moves.iter().map(|m| (m.piece, m.to)).collect();
    let at = |j: usize| {
        ends.iter()
            .find(|e| e.0 == j)
            .map(|e| e.1)
            .or(scene.pieces.get(j).map(|p| p.cm))
    };
    for m in &mut moves {
        let target = match plans.get(m.piece) {
            Some(Some(Plan::Approach(t))) => Some(*t),
            _ => None,
        };
        if let Some(t) = target.and_then(at).and_then(point)
            && let Some(from) = point(m.to)
            && let Ok(d) = Dir::between(from, t)
        {
            m.dir = d.components();
        }
    }
    (moves, refused)
}

/// O comprimento da linha quebrada, em cm.
pub fn via_len(via: &[(i32, i32)]) -> f32 {
    via.windows(2)
        .map(|w| {
            let (dx, dy) = ((w[1].0 - w[0].0) as f32, (w[1].1 - w[0].1) as f32);
            crate::math::sqrt(dx * dx + dy * dy)
        })
        .sum()
}

/// O ponto a `d` cm do começo da linha quebrada, parado no fim dela (o desenho da peça andando o Tick).
pub fn at_distance(via: &[(i32, i32)], d: f32) -> (i32, i32) {
    let mut left = d.max(0.0);
    for w in via.windows(2) {
        let (dx, dy) = ((w[1].0 - w[0].0) as f32, (w[1].1 - w[0].1) as f32);
        let len = crate::math::sqrt(dx * dx + dy * dy);
        if left <= len && len > 0.0 {
            let t = left / len;
            return (
                w[0].0 + libm::roundf(dx * t) as i32,
                w[0].1 + libm::roundf(dy * t) as i32,
            );
        }
        left -= len;
    }
    via.last().copied().unwrap_or((0, 0))
}

/// Um ponto do caminho de uma peça no Tick e o instante dele, de 0 a 1000.
pub type Stop = ((i32, i32), u16);

/// Uma peça a andar na tela: qual, os pontos, e os instantes deles.
pub type TickWalk = (u32, Vec<(i32, i32)>, Vec<u16>);

/// Por onde andam na tela as peças de um `tick`: as que mudaram de lugar, em `moved`, e as que foram e voltaram. Com
/// `caminhos`, os pontos têm instante. Sem, vai em linha reta de onde estava, sem instantes (lista vazia). A peça que
/// não está em `before` não anda: a tela não a tem.
pub fn tick_walks(
    before: &[(u32, (i32, i32))],
    moved: &[(u32, (i32, i32))],
    paths: &[(u32, Vec<Stop>)],
) -> Vec<TickWalk> {
    let mut out = Vec::new();
    for (piece, path) in paths {
        if before.iter().any(|(n, _)| n == piece) {
            let (via, at) = path.iter().copied().unzip();
            out.push((*piece, via, at));
        }
    }
    for (piece, to) in moved {
        let from = before.iter().find(|(n, _)| n == piece);
        if let Some((_, from)) = from.filter(|_| !paths.iter().any(|(n, _)| n == piece)) {
            out.push((*piece, vec![*from, *to], Vec::new()));
        }
    }
    out
}

/// Onde a peça está no instante `t` (de 0 a 1000) do Tick, pelos pontos e pelos instantes deles.
pub fn at_instant(via: &[(i32, i32)], at: &[u16], t: f32) -> (i32, i32) {
    for (w, s) in via.windows(2).zip(at.windows(2)) {
        let (from, to) = (f32::from(s[0]), f32::from(s[1]));
        if t < to {
            let part = ((t - from) / (to - from)).max(0.0);
            let walk = |a: i32, b: i32| a + libm::roundf((b - a) as f32 * part) as i32;
            return (walk(w[0].0, w[1].0), walk(w[0].1, w[1].1));
        }
    }
    via.last().copied().unwrap_or((0, 0))
}

/// As ferramentas de área: os três moldes do Arcano, com as medidas de teste.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tool {
    /// A Explosão de 3 m de raio, no ponto apontado.
    Burst,
    /// O Leque de 6 m a partir da borda de quem lança, na direção do ponto apontado.
    Fan,
    /// A Linha de 10 m × 1 m a partir da borda de quem lança, na direção do ponto apontado.
    Line,
}

/// O raio de teste da Explosão, em cm.
pub const BURST_CM: i32 = 300;
/// O comprimento de teste do Leque, da frente da base de quem lança (R70), em cm.
pub const FAN_CM: i32 = 600;
/// O comprimento e a largura de teste da Linha, em cm.
pub const LINE_CM: (i32, i32) = (1000, 100);

impl Tool {
    /// O nome da ferramenta no estado da página.
    pub fn name(self) -> &'static str {
        match self {
            Self::Burst => "explosao",
            Self::Fan => "leque",
            Self::Line => "linha",
        }
    }

    /// A área do motor lançada pela base `caster` para o ponto `at`. A Explosão não precisa de quem lança.
    pub fn area(self, caster: Option<Shape>, at: Point) -> Option<Area> {
        let dir = |c: Shape| Dir::between(c.axis().0, at).ok();
        match self {
            Self::Burst => Area::burst(at, BURST_CM).ok(),
            Self::Fan => {
                let c = caster?;
                Area::fan_from(c, dir(c)?, FAN_CM).ok()
            }
            Self::Line => {
                let c = caster?;
                Area::line_from(c, dir(c)?, LINE_CM.0, LINE_CM.1).ok()
            }
        }
    }
}

/// O que a área faz numa peça: a fração da base dentro, em milésimos, e a faixa, as duas do motor.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AreaHit {
    pub piece: usize,
    pub millis: u32,
    pub band: AreaBand,
}

/// A faixa como número para o anel: 0 fora, 1 leve, 2 metade, 3 inteiro.
pub fn band_index(b: AreaBand) -> u8 {
    match b {
        AreaBand::Out => 0,
        AreaBand::Light => 1,
        AreaBand::Half => 2,
        AreaBand::Full => 3,
    }
}

/// O nome da faixa no texto da página.
pub fn band_name(b: AreaBand) -> &'static str {
    match b {
        AreaBand::Out => "fora",
        AreaBand::Light => "leve",
        AreaBand::Half => "metade",
        AreaBand::Full => "inteiro",
    }
}

/// Quem a área pega: as peças com alguma fração dentro que a origem vê (CB7: o muro que tapa corta a área, pelo
/// `fraction_seen` do motor com o `sight` dos muros que tapam). A faixa `Out` fica de fora. `caster` fica de fora
/// no Leque e na Linha; o motor já põe a origem na frente dele (R70), então o pulo não muda mais nada. O enxame também
/// fica fora: o motor ainda não diz como a área o pega.
///
/// Quem está na parede ou no teto entra na Explosão e no Leque se está dentro do raio contado também na altura, e na Linha só se ela passa
/// na altura do corpo dele. A Explosão estoura no chão do ponto; o Leque e a Linha saem do corpo de quem lança.
pub fn hits(
    scene: &Scene,
    board: &Board,
    area: Area,
    caster: Option<usize>,
    sight: &Sight,
) -> Vec<AreaHit> {
    let ground = board.ground();
    let from = match area {
        Area::Burst { center, .. } => {
            let z = ground.map_or(0, |g| g.surface_ceil(center));
            (z, z)
        }
        _ => caster
            .and_then(|i| viewer(scene, board, i))
            .map_or((0, 0), |v| v.span(ground)),
    };
    let skip = match area {
        Area::Burst { .. } => None,
        _ => caster,
    };
    scene
        .pieces
        .iter()
        .enumerate()
        .filter(|&(i, p)| Some(i) != skip && p.swarm.is_none())
        .filter_map(|(i, _)| {
            let who = viewer(scene, board, i)?;
            let millis = fraction_in_volume(who, area, from, ground, Some(sight));
            let b = band(millis);
            (b != AreaBand::Out).then_some(AreaHit {
                piece: i,
                millis,
                band: b,
            })
        })
        .collect()
}

fn angle(d: Dir) -> f32 {
    let (x, y) = d.components();
    libm::atan2f(y as f32, x as f32)
}

/// A forma da área para o desenho, em metros.
pub fn shape(area: Area) -> AreaShape {
    let m = |v: i32| v as f32 / 100.0;
    match area {
        Area::Burst { center, radius } => AreaShape::Circle {
            x: m(center.x()),
            z: m(center.y()),
            r: m(radius),
        },
        Area::Fan { apex, dir, radius } => AreaShape::Fan {
            x: m(apex.x()),
            z: m(apex.y()),
            dir: angle(dir),
            half: core::f32::consts::FRAC_PI_6,
            len: m(radius),
        },
        Area::Line {
            start,
            dir,
            length,
            width,
        } => AreaShape::Line {
            x: m(start.x()),
            z: m(start.y()),
            dir: angle(dir),
            len: m(length),
            width: m(width),
        },
    }
}

/// O texto da área na régua: o molde, quantas peças pega e cada uma com a faixa e o milésimo da base que a origem
/// vê, do motor. Sem área (o Leque e a Linha sem peça escolhida), o que falta.
pub fn area_text(scene: &Scene, tool: Tool, hits: &[AreaHit], drawn: bool) -> String {
    let what = match tool {
        Tool::Burst => "explosão de 3 m",
        Tool::Fan => "leque de 6 m",
        Tool::Line => "linha de 10 m",
    };
    if !drawn {
        return format!("{what}: escolha a peça que lança");
    }
    // R70: o Leque e a Linha começam na frente de quem lança.
    let note = match tool {
        Tool::Burst => "",
        Tool::Fan | Tool::Line => " (da frente de quem lança)",
    };
    if hits.is_empty() {
        return format!("{what}: não pega ninguém{note}");
    }
    let list: Vec<String> = hits
        .iter()
        .map(|h| {
            // o nome curto, onde há: o inteiro já traz os pontos que aqui separam as peças
            let name = scene
                .pieces
                .get(h.piece)
                .map_or("?", |p| if p.tag.is_empty() { &p.name } else { &p.tag });
            let seen = percent(h.millis);
            let up = scene.pieces.get(h.piece).and_then(|p| p.perch);
            let up = up.map_or_else(String::new, |p| format!(", {}", p.note()[1]));
            format!("{name} {} ({seen}% à vista{up})", band_name(h.band))
        })
        .collect();
    format!("{what}: {}{note}", list.join(" · "))
}

/// A parte à vista em centésimos: nunca 0 de quem a área pega, nem 100 de quem tem um pedaço de fora.
fn percent(millis: u32) -> u32 {
    if millis >= 1000 {
        100
    } else {
        ((millis + 5) / 10).clamp(1, 99)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_percentage_never_hides_a_sliver() {
        let all = [(1, 1), (4, 1), (454, 45), (455, 46), (996, 99), (1000, 100)];
        for (millis, want) in all {
            assert_eq!(percent(millis), want, "{millis}");
        }
    }

    fn body(c: Point) -> Option<Shape> {
        Shape::circle(c, TOKEN_R_CM).ok()
    }

    #[test]
    fn the_walk_follows_the_path_of_the_tick() {
        let before = [(1, (0, 0)), (2, (50, 50)), (3, (9, 9)), (4, (7, 7))];
        let moved = [(1, (100, 100)), (2, (80, 50)), (3, (30, 40)), (8, (1, 1))];
        let paths = [
            (1, vec![((0, 0), 0), ((100, 0), 400), ((100, 100), 800)]),
            (3, vec![((9, 9), 0), ((20, 9), 300), ((30, 40), 700)]),
            (4, vec![((7, 7), 0), ((17, 7), 100), ((7, 7), 200)]),
            // a tela não tem a 5 nem a 8
            (5, vec![((0, 0), 0), ((9, 9), 1000)]),
        ];
        let walks = tick_walks(&before, &moved, &paths);
        let want = vec![
            (1, vec![(0, 0), (100, 0), (100, 100)], vec![0, 400, 800]),
            (3, vec![(9, 9), (20, 9), (30, 40)], vec![0, 300, 700]),
            // foi e voltou
            (4, vec![(7, 7), (17, 7), (7, 7)], vec![0, 100, 200]),
            (2, vec![(50, 50), (80, 50)], vec![]),
        ];
        assert_eq!(walks, want);
        let (_, via, at) = &walks[0];
        for (t, to) in [
            (0.0, (0, 0)),
            (100.0, (25, 0)),
            (400.0, (100, 0)),
            (600.0, (100, 50)),
            (800.0, (100, 100)),
            (1000.0, (100, 100)),
        ] {
            assert_eq!(at_instant(via, at, t), to, "{t}");
        }
        // dois pontos no mesmo instante
        let twin = |t| at_instant(&[(0, 0), (1, 0), (5, 0)], &[0, 0, 10], t);
        assert_eq!((twin(0.0), twin(5.0)), ((1, 0), (3, 0)));
    }

    /// O Tick com todas as peças livres no relógio (as ordens andam inteiras).
    #[allow(unused_qualifications)]
    fn run_free(
        s: &crate::scene::Scene,
        b: &crate::board::Board,
        plans: &mut crate::tick::Plans,
    ) -> Vec<crate::tick::Move> {
        let mut f = crate::fita::Fita::new(centelha_grid::clock::Mode::Pgr, s.pieces.len());
        crate::tick::run(s, b, plans, &mut f).0
    }
    use crate::scene::{Art, fixed};
    use centelha_grid::area::fraction_inside;

    fn scene(n: usize) -> Scene {
        let arts: Vec<Art> = (0..60)
            .map(|i| Art {
                name: format!("c{i}"),
                width: 600,
                height: 400,
            })
            .collect();
        fixed(n, &arts)
    }

    fn p(x: i32, y: i32) -> Point {
        Point::new(x, y).expect("ponto")
    }

    #[test]
    fn a_tick_walks_the_whole_path_within_the_step() {
        // Uma peça só, sem muros: o caminho em L cabe no passo, e o motor o anda inteiro.
        let mut s = scene(1);
        s.walls.clear();
        let b = Board::new(&s);
        let start = s.pieces[0].cm;
        let mid = p(start.0 + 120, start.1);
        let end = p(start.0 + 120, start.1 + 80);
        let mut plans = vec![Some(Plan::Go(vec![mid, end]))];
        let moves = run_free(&s, &b, &mut plans);
        let m = moves.iter().find(|m| m.piece == 0).expect("andou");
        assert_eq!(
            m.to,
            (end.x(), end.y()),
            "o Tick dobra a curva e chega ao fim"
        );
        assert_eq!(m.dir, (0, 1));
        assert_eq!(plans[0], None, "a ordem acabou");
    }

    #[test]
    fn the_blow_refuses_the_move_and_keeps_the_order() {
        // G016: a peça no Golpe não anda; a ordem fica para o próximo Tick, e ela anda quando fica livre.
        let mut s = scene(1);
        s.walls.clear();
        let b = Board::new(&s);
        let start = s.pieces[0].cm;
        let end = p(start.0 + 120, start.1);
        let mut f = Fita::new(centelha_grid::clock::Mode::Pgr, 1);
        let light = crate::fita::Weapon {
            name: "teste".into(),
            line: Ok((1, 1, 1)),
            flurry_cap: 1,
            ranged: false,
            reload: false,
            effective: None,
        };
        let plain = crate::fita::Declaration {
            flurry: 1,
            aim: 0,
            charge: false,
        };
        assert!(f.declare(0, &light, plain).is_ok());
        // Tick 1, Preparo: sem ordem
        let mut none: Plans = vec![None];
        assert!(run(&s, &b, &mut none, &mut f).0.is_empty());
        // Tick 2, Golpe: a ordem é recusada, a peça fica e a ordem também
        let mut plans = vec![Some(Plan::Go(vec![end]))];
        let (moves, refused) = run(&s, &b, &mut plans, &mut f);
        assert!(moves.is_empty());
        assert_eq!(refused.get(0), Some(&MoveRefusal::Blow));
        assert_eq!(plans[0], Some(Plan::Go(vec![end])));
        // Tick 3, Recuperação: também não anda (só pagando, na parte b2 do motor)
        let (moves, refused) = run(&s, &b, &mut plans, &mut f);
        assert!(moves.is_empty());
        assert_eq!(refused.get(0), Some(&MoveRefusal::Recovery));
        // Tick 4, livre: anda
        let (moves, refused) = run(&s, &b, &mut plans, &mut f);
        assert!(refused.is_empty());
        assert_eq!(moves.first().map(|m| m.to), Some((end.x(), end.y())));
        assert_eq!(plans[0], None);
    }

    #[test]
    fn the_simplified_windup_walks_only_the_first_tick() {
        // G016 com o PR 429: na simplificada, o ataque anda de graça só no Tick da declaração; no resto do
        // Preparo a ordem é recusada com o motivo (NotFirstTick) e fica guardada.
        let mut s = scene(1);
        s.walls.clear();
        s.ledges.clear();
        s.difficult.clear();
        let b = Board::new(&s);
        let (x, y) = s.pieces[0].cm;
        let far = p(x + 1200, y);
        let mut f = Fita::new(centelha_grid::clock::Mode::Simplified, 1);
        let slow = crate::fita::Weapon {
            name: "teste".into(),
            line: Ok((3, 1, 1)),
            flurry_cap: 1,
            ranged: false,
            reload: false,
            effective: None,
        };
        let plain = crate::fita::Declaration {
            flurry: 1,
            aim: 0,
            charge: false,
        };
        assert!(f.declare(0, &slow, plain).is_ok());
        let mut plans = vec![Some(Plan::Go(vec![far]))];
        let (moves, refused) = run(&s, &b, &mut plans, &mut f);
        assert!(refused.is_empty(), "o primeiro Tick anda");
        assert_eq!(moves.len(), 1);
        let after = moves[0].to;
        s.pieces[0].cm = after;
        let (moves, refused) = run(&s, &b, &mut plans, &mut f);
        assert!(moves.is_empty());
        assert_eq!(refused.get(0), Some(&MoveRefusal::NotFirstTick));
        assert_eq!(plans[0], Some(Plan::Go(vec![far])));
        assert_eq!(
            crate::fita::refusal_text("Lobo", MoveRefusal::NotFirstTick),
            "Lobo não andou: na versão simplificada só o primeiro Tick da ação anda de graça."
        );
    }

    #[test]
    fn a_long_path_stops_at_the_step_and_keeps_the_rest() {
        let mut s = scene(1);
        s.walls.clear();
        s.ledges.clear();
        s.difficult.clear();
        let b = Board::new(&s);
        let (x, y) = s.pieces[0].cm;
        let corner = p(x + 600, y);
        let end = p(x + 600, y + 600);
        let mut plans = vec![Some(Plan::Go(vec![corner, end]))];
        let moves = run_free(&s, &b, &mut plans);
        let m = &moves[0];
        assert_eq!(
            m.to,
            (x + 600, y + 300),
            "9 m pelo caminho: 6 até a dobra e 3 depois"
        );
        assert_eq!(m.via, vec![(x, y), (x + 600, y), (x + 600, y + 300)]);
        assert_eq!(plans[0], Some(Plan::Go(vec![end])));
    }

    #[test]
    fn pieces_walk_the_same_distance_at_the_same_instant() {
        // CB5: duas peças com caminhos de tamanhos diferentes andam juntas, na mesma velocidade; a do caminho
        // curto chega antes e para no fim dele.
        let short = [(0, 0), (300, 0)];
        let long = [(0, 1000), (400, 1000), (400, 1500)];
        assert!((via_len(&short) - 300.0).abs() < 1e-3);
        assert!((via_len(&long) - 900.0).abs() < 1e-3);
        for d in [0.0, 150.0, 299.0] {
            let a = at_distance(&short, d);
            let b = at_distance(&long, d);
            let walked_a = a.0 as f32;
            let walked_b = if b.1 == 1000 {
                b.0 as f32
            } else {
                400.0 + (b.1 - 1000) as f32
            };
            assert!(
                (walked_a - d).abs() <= 1.0 && (walked_b - d).abs() <= 1.0,
                "{d}: {a:?} {b:?}"
            );
        }
        assert_eq!(at_distance(&short, 600.0), (300, 0), "a curta parou no fim");
        assert_eq!(
            at_distance(&long, 600.0),
            (400, 1200),
            "a longa segue pela dobra"
        );
        assert_eq!(at_distance(&long, 2000.0), (400, 1500));
    }

    #[test]
    fn who_follows_faces_where_it_walked() {
        // CB14: seguir não é ataque: quem segue fica com a direção do trecho que andou, não a do alvo.
        let mut s = scene(2);
        s.walls.clear();
        s.ledges.clear();
        s.difficult.clear();
        s.pieces[0].cm = (500, 1700);
        s.pieces[1].cm = (1200, 1200);
        let b = Board::new(&s);
        // o alvo anda para oeste no mesmo Tick: a frente de quem ataca iria para onde ele terminou
        let mut follow = vec![Some(Plan::Go(vec![p(100, 1700)])), Some(Plan::Follow(0))];
        let m = run_free(&s, &b, &mut follow)
            .into_iter()
            .find(|m| m.piece == 1)
            .expect("andou");
        let walked = Dir::between(point(m.from).expect("p"), point(m.to).expect("p"))
            .expect("d")
            .components();
        assert_eq!(m.dir, walked, "a frente é a do trecho, não a do alvo");
        let to_target = Dir::between(point(m.to).expect("p"), p(100, 1700))
            .expect("d")
            .components();
        assert_ne!(walked, to_target, "o caso distingue as duas frentes");
    }

    #[test]
    fn what_is_left_of_the_path() {
        let a = p(0, 0);
        let rest = [p(400, 0), p(400, 400), p(800, 400)];
        assert_eq!(remaining(a, &rest, p(200, 0)), rest.to_vec());
        assert_eq!(remaining(a, &rest, p(400, 0)), rest[1..].to_vec());
        assert_eq!(
            remaining(a, &rest, p(401, 150)),
            rest[1..].to_vec(),
            "1 cm fora do trecho"
        );
        assert_eq!(remaining(a, &rest, p(600, 400)), rest[2..].to_vec());
        assert!(remaining(a, &rest, p(800, 400)).is_empty());
    }

    #[test]
    fn the_engine_cuts_by_the_step() {
        // Um vértice a 12 m em reta livre? A conta é do motor: o teste só confere que a peça para no passo.
        let s = scene(1);
        let b = Board::new(&s);
        let start = s.pieces[0].cm;
        let far = p(start.0, start.1 + 1300);
        let mut plans = vec![Some(Plan::Go(vec![far]))];
        let moves = run_free(&s, &b, &mut plans);
        if let Some(m) = moves.first() {
            let (dx, dy) = (m.to.0 - m.from.0, m.to.1 - m.from.1);
            assert!(dx * dx + dy * dy <= STEP_CM * STEP_CM, "{m:?}");
        }
    }

    #[test]
    fn an_order_ends_when_the_piece_stays() {
        let s = scene(30);
        let b = Board::new(&s);
        let here = point(s.pieces[0].cm).expect("ponto");
        let mut plans = vec![Some(Plan::Go(vec![here]))];
        assert!(run_free(&s, &b, &mut plans).is_empty());
        assert!(plans.iter().all(Option::is_none));
    }

    #[test]
    fn approach_stops_at_reach_and_faces_the_target() {
        // Duas peças sozinhas num chão aberto: a 1 vai de encontro à 0 e para com 2 m de borda a borda.
        let mut s = scene(2);
        s.pieces[0].cm = (500, 1700);
        s.pieces[1].cm = (1200, 1700);
        s.walls.clear();
        let b = Board::new(&s);
        let mut plans = vec![None, Some(Plan::Approach(0))];
        let moves = run_free(&s, &b, &mut plans);
        let m = moves.iter().find(|m| m.piece == 1).expect("andou");
        let gap = (m.to.0 - 500) - 2 * TOKEN_R_CM;
        assert!(
            (gap - s.pieces[1].reach).abs() <= 1,
            "parou a {gap} cm de borda a borda"
        );
        assert_eq!(m.dir, (-1, 0));
    }

    #[test]
    fn the_bands_come_from_the_engine() {
        let s = scene(30);
        let c = point(s.pieces[0].cm).expect("ponto");
        let area = Tool::Burst.area(body(c), c).expect("área");
        let sight = Board::new(&s).sight().clone();
        let h = hits(&s, &Board::new(&s), area, Some(0), &sight);
        let first = h.iter().find(|h| h.piece == 0).expect("a peça do centro");
        assert_eq!(first.millis, 1000);
        assert_eq!(first.band, AreaBand::Full);
        for x in &h {
            let base =
                Shape::circle(point(s.pieces[x.piece].cm).expect("p"), TOKEN_R_CM).expect("s");
            assert_eq!(
                x.millis,
                centelha_grid::area::fraction_seen(base, area, &sight)
            );
            assert_eq!(x.band, band(x.millis));
        }
        // um ponto em que a borda da explosão corta a base: metade ou leve, nunca inteiro
        let edge = p(c.x() + BURST_CM + 20, c.y());
        let area = Tool::Burst.area(body(c), edge).expect("área");
        let base = Shape::circle(c, TOKEN_R_CM).expect("s");
        let millis = fraction_inside(base, area);
        assert!(millis > 0 && millis < 500, "{millis}");
    }

    #[test]
    fn fan_and_line_start_at_the_edge_of_the_caster() {
        let c = p(1000, 1000);
        let at = p(1500, 1000);
        match Tool::Fan.area(body(c), at) {
            Some(Area::Fan { apex, radius, .. }) => {
                assert_eq!((apex, radius), (p(1000 + TOKEN_R_CM, 1000), FAN_CM));
            }
            other => panic!("{other:?}"),
        }
        match Tool::Line.area(body(c), at) {
            Some(Area::Line { length, width, .. }) => {
                assert_eq!((length, width), LINE_CM);
            }
            other => panic!("{other:?}"),
        }
        assert!(
            Tool::Fan.area(body(c), c).is_none(),
            "sem direção, sem leque"
        );
        match shape(Tool::Line.area(body(c), at).expect("linha")) {
            AreaShape::Line { dir, len, .. } => {
                assert!(dir.abs() < 1e-6);
                assert!((len - 10.0).abs() < 1e-6);
            }
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn the_area_text_lists_band_and_millis() {
        let s = scene(30);
        let c = point(s.pieces[0].cm).expect("ponto");
        let area = Tool::Burst.area(body(c), c).expect("área");
        let sight = Board::new(&s).sight().clone();
        let t = area_text(
            &s,
            Tool::Burst,
            &hits(&s, &Board::new(&s), area, None, &sight),
            true,
        );
        assert!(
            t.starts_with("explosão de 3 m: c0 inteiro (100% à vista)"),
            "{t}"
        );
        assert_eq!(
            area_text(&s, Tool::Fan, &[], false),
            "leque de 6 m: escolha a peça que lança"
        );
        assert_eq!(
            area_text(&s, Tool::Line, &[], true),
            "linha de 10 m: não pega ninguém (da frente de quem lança)"
        );
        // R70: o Leque nasce na frente de quem lança, que fica fora mesmo sem o pulo
        let fan = Tool::Fan
            .area(body(c), p(c.x() + 300, c.y()))
            .expect("leque");
        assert!(
            hits(&s, &Board::new(&s), fan, None, &sight)
                .iter()
                .all(|h| h.piece != 0)
        );
        assert!(
            hits(&s, &Board::new(&s), fan, Some(0), &sight)
                .iter()
                .all(|h| h.piece != 0)
        );
    }
}
