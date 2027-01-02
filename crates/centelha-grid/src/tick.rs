//! CB5: o movimento no Tick simultâneo.
//!
//! Todas as peças que andam no mesmo Tick andam juntas, em 40 subpassos iguais, e cada decisão de um subpasso
//! usa só o que valia no começo dele (posições, caminhos e quem já parou): nos subpassos, o resultado não depende da
//! ordem em que o motor percorre as peças. O corte é fixo: não olha o passo de ninguém nem quantas peças há, porque o
//! grupo veria nele o que anda escondido. A exceção é o assentamento do fim, quando
//! peças de pé terminam uma sobre a outra (caso 3): entre inimigos decide a FAH;
//! entre aliados no mesmo lugar, fica a de menor número; com três ou mais, os pares se resolvem em ordem
//! de número, e a volta ao começo do Tick, se ainda sobrar alguém sobre alguém, também. Os quatro casos:
//!
//! 1. Caminhos que se cruzam, destinos diferentes: passam, se uma não quer interferir na outra (`Order::GoTo`, em
//!    reta, ou `Order::GoAlong`, pelos pontos do caminho que a tela achou; o passo, o terreno e o encontro contam
//!    ao longo das dobras).
//! 2. Uma vai de encontro à outra (`Order::Approach`): anda até a distância de combate (o alcance dela) e para;
//!    se as duas vão uma contra a outra, cada uma anda na proporção da própria velocidade.
//! 3. Mesmo destino: entre aliados, fica a de menor número (ou a que não andou) e a outra vai para o lado; entre
//!    inimigos, fica com o lugar quem tem a maior FAH, e a outra vai para o lugar livre mais perto, encostada; sem
//!    lugar livre em volta, ela recua pelo próprio caminho. O desvio não gasta movimento e pode passar do passo;
//!    FAH igual, as duas ficam encostadas onde disputaram, afastadas o mínimo, metade cada uma; sem lugar, recuam
//!    juntas, cada uma pelo próprio caminho, até encostar.
//! 4. Uma segue a outra (`Order::Follow`): mira a posição do alvo no começo do Tick e para ao encostar.
//!
//! Atravessar (combate, no livro): a aliada de pé deixa passar, parada ou não, e quem pararia sobre uma que não andou
//! recua pelo próprio caminho até o último ponto livre. A inimiga de pé barra. A caída, de qualquer lado, não barra.
//!
//! O enxame ([`Body::swarm`]) não barra nem é barrado por peça nenhuma, e não disputa lugar: ele ocupa o espaço das
//! outras. Os muros, as portas e o terreno ele passa com o raio do indivíduo. Quem ele mira, de encontro ou seguindo, ele
//! alcança quando a base menor das duas fica toda dentro da maior.
//!
//! O destino de `Approach` e de `Follow` é a posição do alvo no começo do Tick; a distância de parada é medida
//! ao longo do caminho, contra onde o alvo está no mesmo instante. A busca do encontro mede em 1/16 de
//! centímetro (um raspão não escapa); a parada é conferida nas posições em centímetros (ninguém termina sobre o
//! alvo).

use std::borrow::Cow;
use std::cmp::{Ordering, Reverse};
use std::collections::BTreeMap;

use crate::board::Hold;
use crate::climb::{self, End, Pose, Site, Solid, Walk, Way};
use crate::door::DoorUse;
use crate::geometry::{
    Point, REACH_MAX, Shape, dist2, dist2_segment_segment, length_millis, lerp, prev_turn,
};
use crate::ground::{Ground, JumpDown, Steps, Support, walked_limit};
use crate::low::{SWARM_STEPS, fits, over_walls};
use crate::path::{
    Astride, Param, Wall, check_path, difficult_cuts, inside_at, on_line, piece_free, prefix_free,
    segment_pieces,
};

/// Os subpassos de todo Tick. O número é fixo: se dependesse do passo de alguma peça, uma escondida que só anda
/// mudaria onde as do grupo param. Quem anda até 10 m por Tick tem subpassos de até 25 cm.
const SUBSTEPS: i64 = 40;

/// Os instantes de um subpasso na busca do ponto exato de parada. Também é fixo, pelo mesmo motivo: no maior passo
/// que o motor aceita (1 km), um instante anda 0,024 cm.
const SLICE: i64 = 102_400;

/// As frações do caminho no recuo do assentamento.
const FINE: i64 = 1024;

/// O teto de voltas do assentamento do fim. É fixo, e não pelo número de peças, que conta as escondidas.
const SETTLE_ROUNDS: usize = 256;

/// A busca do contato mede em 1/16 de centímetro.
const SUB_CM: i128 = 16;

/// Uma peça no começo do Tick.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Body {
    /// O centro, em centímetros.
    pub pos: Point,
    /// O raio da base.
    pub radius: i32,
    /// O lado (peças do mesmo lado são aliadas).
    pub side: u32,
    /// De pé (quem está caído não barra nem é barrado).
    pub standing: bool,
    /// A FAH (levantar acima da cabeça), que decide o lugar disputado entre inimigos: a maior fica com ele.
    pub overhead_lift: u32,
    /// O alcance do ataque declarado, em centímetros, de borda a borda (a distância de combate).
    pub reach: i32,
    /// A altura do corpo, em cm (CB13, no mínimo 1): escala o degrau e a descida (CB10).
    pub height: i32,
    /// O apoio (`corpo.apoio`): decide quanto custa subir (CB10, R75).
    pub support: Support,
    /// O enxame: o raio do indivíduo, por onde a peça passa. `None` na peça comum.
    pub swarm: Option<i32>,
}

impl Body {
    /// O raio com que a peça passa por muro, porta e terreno: o do indivíduo no enxame, o da base nas outras.
    pub fn pass_radius(&self) -> i32 {
        self.swarm.unwrap_or(self.radius)
    }

    /// O que a peça sobe e desce andando numa divisa: o enxame, os degraus baixos; as outras, pela altura.
    pub(crate) fn steps(&self) -> Steps {
        if self.swarm.is_some() {
            SWARM_STEPS
        } else {
            self.height.into()
        }
    }

    /// O apoio que diz o custo da subida: o enxame paga o passo em dobro, seja qual for o dele.
    pub(crate) fn climber(&self) -> Support {
        if self.swarm.is_some() {
            Support::Biped
        } else {
            self.support
        }
    }

    /// Se a peça barra as outras e é barrada por elas: de pé, e não é enxame. Duas peças só se barram se as duas são
    /// assim.
    pub fn solid(&self) -> bool {
        self.standing && self.swarm.is_none()
    }
}

/// O que a peça declarou para o chão neste Tick.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Order {
    /// Ir a um ponto, sem interferir em ninguém.
    GoTo {
        /// O destino.
        dest: Point,
        /// Quanto anda neste Tick, em centímetros.
        speed: i32,
        /// Declara "saltar para baixo" (R73, A4): a primeira descida do caminho maior que a da peça, numa divisa,
        /// vira salto; a peça pousa logo depois da divisa e para ali. Sem a declaração, essa descida barra.
        jump: bool,
    },
    /// Ir pelos pontos de um caminho, em ordem, sem interferir em ninguém (CB8: o caminho que a tela achou e
    /// conferiu). Os pontos vêm depois do começo; pontos repetidos em seguida contam uma vez, e o último é o
    /// destino. Um caminho de um ponto só anda igual a `GoTo` até esse ponto; um caminho vazio fica parado.
    GoAlong {
        /// Os pontos do caminho, sem o começo.
        path: Vec<Point>,
        /// Quanto anda neste Tick, em centímetros.
        speed: i32,
        /// Declara "saltar para baixo" (R73, A4): a primeira descida do caminho maior que a da peça, numa divisa,
        /// vira salto; a peça pousa logo depois da divisa e para ali. Sem a declaração, essa descida barra.
        jump: bool,
    },
    /// Ir a uma porta e abrir ou fechar, ou a uma janela aberta e passar por ela. Anda como o `GoAlong`, sem salto; a ação
    /// começa no Tick seguinte ao da chegada.
    Use {
        /// O muro da porta ou da janela: no número do mapa do Mestre, e na vista, no do mapa dos jogadores.
        wall: usize,
        /// O que a peça faz com ela.
        what: DoorUse,
        /// Os pontos do caminho até a porta, sem o começo.
        path: Vec<Point>,
        /// Quanto anda neste Tick, em centímetros.
        speed: i32,
    },
    /// Ir de encontro a uma peça para atacar ou segurar: para na distância de combate.
    Approach {
        /// A peça alvo.
        target: u32,
        /// Quanto anda neste Tick, em centímetros.
        speed: i32,
        /// Declara "saltar para baixo" (R73, A4): a primeira descida do caminho maior que a da peça, numa divisa,
        /// vira salto; a peça pousa logo depois da divisa e para ali. Sem a declaração, essa descida barra.
        jump: bool,
    },
    /// Seguir uma peça: mira onde ela estava no começo do Tick e para ao encostar.
    Follow {
        /// A peça seguida.
        target: u32,
        /// Quanto anda neste Tick, em centímetros.
        speed: i32,
    },
    /// Ir por um caminho que passa pela parede ou pelo teto (ADR 0024), sem interferir em ninguém. Só a peça que escala a recebe.
    Climb {
        /// Os trechos, em ordem, cada um num apoio.
        route: Vec<Way>,
        /// Quanto anda neste Tick no chão, em centímetros. O passo na parede se corta na mesma proporção.
        speed: i32,
    },
}

impl Order {
    pub(crate) fn speed(&self) -> i32 {
        match self {
            Self::GoTo { speed, .. }
            | Self::GoAlong { speed, .. }
            | Self::Use { speed, .. }
            | Self::Approach { speed, .. }
            | Self::Follow { speed, .. }
            | Self::Climb { speed, .. } => (*speed).max(0),
        }
    }

    /// A ordem com o passo `cm`.
    pub(crate) fn at_speed(mut self, cm: i32) -> Self {
        match &mut self {
            Self::GoTo { speed, .. }
            | Self::GoAlong { speed, .. }
            | Self::Use { speed, .. }
            | Self::Approach { speed, .. }
            | Self::Follow { speed, .. }
            | Self::Climb { speed, .. } => *speed = cm,
        }
        self
    }

    /// A ordem sem o salto.
    pub(crate) fn grounded(mut self) -> Self {
        match &mut self {
            Self::GoTo { jump, .. } | Self::GoAlong { jump, .. } | Self::Approach { jump, .. } => {
                *jump = false;
            }
            Self::Follow { .. } | Self::Use { .. } | Self::Climb { .. } => {}
        }
        self
    }

    pub(crate) fn jump(&self) -> bool {
        match self {
            Self::GoTo { jump, .. } | Self::GoAlong { jump, .. } | Self::Approach { jump, .. } => {
                *jump
            }
            Self::Follow { .. } | Self::Use { .. } | Self::Climb { .. } => false,
        }
    }
}

/// Por onde vai, neste Tick, quem persegue com a reta barrada (ADR 0025).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Route {
    /// Pelos pontos, sem o começo. Ela para na distância da ordem, como em reta.
    Along(Vec<Point>),
    /// Fica onde está: o Tick já buscou o que podia.
    Wait,
}

/// A linha entre a peça e o alvo, de onde cada um está, pelo que a peça sabe: se nada há entre os dois.
pub(crate) type InLine<'a> = &'a dyn Fn(u32, Point, Point) -> bool;

/// O que se decidiu antes do Tick de quem persegue.
#[derive(Clone, Copy)]
pub(crate) struct Chase<'a> {
    pub(crate) routes: &'a BTreeMap<u32, Route>,
    pub(crate) in_line: InLine<'a>,
}

/// O chão do Tick (CB8, CB10): os muros, o terreno difícil e as alturas.
#[derive(Debug, Clone, Copy, Default)]
pub struct Field<'a> {
    /// Os muros: ninguém atravessa nem termina dentro de um.
    pub walls: &'a [Wall],
    /// As regiões de terreno difícil (polígonos), onde o passo custa o dobro.
    pub difficult: &'a [Vec<Point>],
    /// O chão com alturas (CB10). `None` é o chão plano: ninguém sobe nem desce.
    pub ground: Option<&'a Ground>,
}

/// Um pedaço de um trecho: o comprimento e o custo, em milésimos de centímetro, e se é o degrau de uma divisa
/// (comprimento zero, pago ao passar por ela).
type Piece = (u64, u64, bool);

/// Um trecho do trajeto, de um ponto ao seguinte: o comprimento, os pedaços, e o custo do trecho inteiro, tudo
/// em milésimos de centímetro.
#[derive(Debug, Clone)]
struct Leg {
    full: u64,
    pieces: Vec<Piece>,
    cost: u64,
}

impl Leg {
    /// O custo dos primeiros `walked` milésimos do trecho.
    fn paid(&self, walked: u64) -> u64 {
        let mut left = walked;
        let mut paid: u64 = 0;
        for &(len, cost, _) in &self.pieces {
            if left < len {
                let part = u128::from(cost) * u128::from(left) / u128::from(len);
                return paid.saturating_add(u64::try_from(part).unwrap_or(cost));
            }
            left -= len;
            paid = paid.saturating_add(cost);
        }
        paid
    }

    /// Põe um degrau de custo `cost` depois de `at` milésimos andados, cortando ao meio o pedaço em que ele cai.
    fn insert_step(&mut self, at: u64, cost: u64) {
        let mut before: u64 = 0;
        let mut k = 0;
        while let Some(&(len, whole, step)) = self.pieces.get(k) {
            if before + len > at {
                let part = at - before;
                if part > 0 {
                    let paid = u128::from(whole) * u128::from(part) / u128::from(len);
                    let paid = u64::try_from(paid).unwrap_or(whole);
                    self.pieces[k] = (len - part, whole - paid, step);
                    self.pieces.insert(k, (part, paid, step));
                    k += 1;
                }
                break;
            }
            before += len;
            k += 1;
        }
        self.pieces.insert(k, (0, cost, true));
        self.cost = self.cost.saturating_add(cost);
    }
}

/// Os pedaços do trecho `a-b`, em ordem: o comprimento e o custo de cada um, em milésimos de centímetro. O
/// terreno difícil custa o dobro do comprimento (CB8), e a subida soma `k` vezes o que sobe (CB10, R74 e R75): na
/// rampa, ao longo do pedaço; na divisa, num pedaço de comprimento zero, pago ao passar por ela. A descida na rampa
/// devolve 0,25 × o que desce, até 0,25 × o comprimento do pedaço (R78). Sem chão com
/// alturas, os pedaços são os do terreno difícil, como antes da altura.
fn leg_pieces(a: Point, b: Point, field: Field<'_>, support: Support) -> Option<Vec<Piece>> {
    let plain = |len: u64, doubled: bool| {
        (
            len,
            if doubled { len.saturating_mul(2) } else { len },
            false,
        )
    };
    let Some(ground) = field.ground.filter(|g| !g.is_flat()) else {
        let pieces = segment_pieces(a, b, field.difficult)?;
        return Some(pieces.into_iter().map(|(l, d)| plain(l, d)).collect());
    };
    let full = u128::from(length_millis(b.x() - a.x(), b.y() - a.y()));
    if full == 0 {
        return Some(Vec::new());
    }
    let marks = ground.marks(support, a, b, &difficult_cuts(a, b, field.difficult));
    let mut out = Vec::with_capacity(2 * marks.params.len());
    // o comprimento até cada corte, full · t para cima: os pedaços somam `full`, e a divisa do corte `t` fica
    // exatamente em ceil(full · t) andados
    let upto = |t: Param| -> Option<u64> {
        let (n, d) = (u128::try_from(t.n).ok()?, u128::try_from(t.d).ok()?);
        u64::try_from((full * n).div_ceil(d)).ok()
    };
    for (g, w) in marks.params.windows(2).enumerate() {
        if marks.steps[g] > 0 {
            out.push((0, marks.steps[g], true));
        }
        let (p, q) = (w[0], w[1]);
        let mid = Param {
            n: p.n * q.d + q.n * p.d,
            d: 2 * p.d * q.d,
        };
        let doubled = field
            .difficult
            .iter()
            .any(|poly| inside_at(a, b, mid, poly));
        let (len, cost, _) = plain(upto(q)?.saturating_sub(upto(p)?), doubled);
        // a descida devolve no máximo 0,25 × `len` (R78): o custo do pedaço fica em pelo menos 0,75 × `len`
        let cost = cost
            .saturating_add(marks.ramps[g])
            .saturating_sub(marks.gains[g]);
        out.push((len, cost, false));
    }
    if let Some(&last) = marks.steps.last().filter(|&&c| c > 0) {
        out.push((0, last, true));
    }
    Some(out)
}

/// O trajeto de uma peça no Tick: os pontos do começo ao destino (uma reta, ou o caminho de `GoAlong`), os
/// trechos entre eles, e o teto do gasto (o passo, ou menos se um muro estiver no caminho), em milésimos de
/// centímetro.
#[derive(Debug, Clone)]
struct Track {
    points: Vec<Point>,
    legs: Vec<Leg>,
    /// O trecho da ordem de cada trecho do trajeto (os pontos repetidos em seguida não fazem trecho).
    src: Vec<u32>,
    cap: u64,
    /// A beira do que barra o trajeto (muro ou chão): o gasto que chega a ela, o trecho e o milésimo andado, o último
    /// que passa. Sem ela, o gasto em milésimos inteiros pode pular esse milésimo, numa rampa que desce.
    brink: Option<(u64, usize, u64)>,
    speed_millis: u64,
    /// O salto, quando a peça o declarou e tem passo para chegar ao pouso: o teto é então o gasto até o pouso.
    jump: Option<Leap>,
    /// As portas sobre cuja linha a peça começou.
    astride: Astride,
    /// No enxame, até onde os muros deixam andar em cada trecho ([`over_walls`]). `None` na peça comum.
    over: Option<Vec<Option<u64>>>,
}

/// O salto de um trajeto: o gasto até a beira (onde a peça para sem saltar), a beira, o pouso, o pé na beira
/// (cm) e o trecho da ordem.
#[derive(Debug, Clone, Copy)]
struct Leap {
    pre: u64,
    edge: Point,
    land: Point,
    foot: i32,
    segment: u32,
}

impl Track {
    /// O trajeto de `start` pelos pontos de `path`. Um trecho cujos pedaços não dá para contar encerra o
    /// trajeto ali (a peça não passa dele), como a reta sem pedaços não sai do lugar.
    fn new(start: Point, path: &[Point], speed: i32, field: Field<'_>, support: Support) -> Self {
        let mut points = vec![start];
        let mut legs = Vec::new();
        let mut src = Vec::new();
        for (k, &next) in path.iter().enumerate() {
            let Some(&last) = points.last() else { break };
            if next == last {
                continue;
            }
            let Some(pieces) = leg_pieces(last, next, field, support) else {
                break;
            };
            let cost = pieces
                .iter()
                .fold(0_u64, |acc, &(_, cost, _)| acc.saturating_add(cost));
            legs.push(Leg {
                full: length_millis(next.x() - last.x(), next.y() - last.y()),
                pieces,
                cost,
            });
            src.push(u32::try_from(k).unwrap_or(u32::MAX));
            points.push(next);
        }
        let speed_millis = u64::try_from(speed).unwrap_or(0) * 1000;
        Self {
            points,
            legs,
            src,
            cap: speed_millis,
            speed_millis,
            jump: None,
            brink: None,
            astride: Astride::default(),
            over: None,
        }
    }

    /// O trajeto do enxame: os muros baixos entram nos trechos como degraus, pagos onde ele entra em cada um, e os que
    /// barram ficam anotados para o [`Track::limit`].
    fn climb_over(&mut self, radius: i32, field: Field<'_>) {
        let mut stops = Vec::with_capacity(self.legs.len());
        for (i, (leg, w)) in self.legs.iter_mut().zip(self.points.windows(2)).enumerate() {
            let walls = self.astride.barring(&self.points[..=i], field.walls);
            let over = over_walls(radius, (w[0], w[1]), &walls, field.ground);
            for (at, cost) in over.climbs {
                leg.insert_step(at, cost);
            }
            stops.push(over.stop);
        }
        self.over = Some(stops);
    }

    /// Onde a peça está depois de gastar `spent` (milésimos de centímetro de passo), sem passar do destino nem
    /// do teto: o trecho e quanto andou dentro dele. Ao fechar um trecho que não é o último, ela está no começo
    /// do seguinte. Sem trecho nenhum, `None`: ela não sai do começo.
    fn locate(&self, spent: u64) -> Option<(usize, u64)> {
        let last = self.legs.len().checked_sub(1)?;
        if let Some((at, i, walked)) = self.brink
            && spent.min(self.cap) == at
        {
            return Some((i, walked));
        }
        let mut left = spent.min(self.cap);
        for (i, leg) in self.legs.iter().enumerate() {
            if i < last && left >= leg.cost {
                left -= leg.cost;
                continue;
            }
            let mut walked: u64 = 0;
            for &(len, cost, step) in &leg.pieces {
                if left >= cost {
                    left -= cost;
                    walked = walked.saturating_add(len);
                } else if step {
                    // sem passo para o degrau: fica antes da divisa, que já é do nível de cima (P2); a divisa
                    // está em ceil(full · t) andados, então um milésimo antes fica antes de `t`
                    walked = walked.saturating_sub(1);
                    break;
                } else {
                    // o custo cresce em linha reta ao longo do pedaço
                    let part = u128::from(len) * u128::from(left) / u128::from(cost);
                    walked = walked.saturating_add(u64::try_from(part).unwrap_or(len));
                    break;
                }
            }
            return Some((i, walked.min(leg.full)));
        }
        None
    }

    /// O trecho em que a peça está depois de gastar `spent` (0 sem trecho nenhum).
    fn leg_at(&self, spent: u64) -> usize {
        self.locate(spent).map_or(0, |(i, _)| i)
    }

    /// A posição depois de gastar `spent` (milésimos de centímetro de passo), sem passar do destino nem do teto.
    fn at_cost(&self, spent: u64) -> Point {
        match self.locate(spent) {
            Some((i, walked)) => lerp(
                self.points[i],
                self.points[i + 1],
                walked,
                self.legs[i].full,
            ),
            None => self.points[0],
        }
    }

    /// O passo gasto (milésimos de centímetro) até o instante `u` de `units`: proporcional ao tempo, para
    /// baixo, e preso entre o começo e o fim do Tick.
    fn spent_at(&self, u: i64, units: i64) -> u64 {
        if units <= 0 {
            return 0;
        }
        let u = u64::try_from(u.clamp(0, units)).unwrap_or(0);
        let units = u64::try_from(units).unwrap_or(1);
        let spent = u128::from(self.speed_millis) * u128::from(u) / u128::from(units);
        u64::try_from(spent).unwrap_or(u64::MAX)
    }

    /// A posição no instante `u` em 1/`SUB_CM` de centímetro, para a busca do contato: o arredondamento para o
    /// centímetro inteiro esconderia um encontro raspando.
    fn fine(&self, u: i64, units: i64) -> (i128, i128) {
        let Some((i, walked)) = self.locate(self.spent_at(u, units)) else {
            let s = self.points[0];
            return (i128::from(s.x()) * SUB_CM, i128::from(s.y()) * SUB_CM);
        };
        let (a, b) = (self.points[i], self.points[i + 1]);
        let (walked, full) = (i128::from(walked), i128::from(self.legs[i].full));
        let at = |p: i32, q: i32| {
            let base = i128::from(p) * SUB_CM;
            if full == 0 {
                return base;
            }
            base + (i128::from(q) - i128::from(p)) * SUB_CM * walked / full
        };
        (at(a.x(), b.x()), at(a.y(), b.y()))
    }

    /// A posição no instante `u` de `units` do Tick: o gasto é proporcional ao tempo.
    fn at(&self, u: i64, units: i64) -> Point {
        self.at_cost(self.spent_at(u, units))
    }

    /// O primeiro instante depois de `u`, até `top`, em que o ponto inteiro é outro. Dentro de um trecho, cada
    /// coordenada só anda para um lado, então o ponto que mudou não volta, e a busca corta ao meio; o trecho seguinte
    /// começa no ponto do caminho, e a busca recomeça ali.
    fn next_point(&self, mut u: i64, top: i64, units: i64) -> Option<i64> {
        let q = self.at(u, units);
        // o primeiro instante em `(lo, hi]` que passa em `ok`, que vale em `hi` e, se vale num, vale nos seguintes
        let first = |mut lo: i64, mut hi: i64, ok: &dyn Fn(i64) -> bool| {
            while hi - lo > 1 {
                let mid = lo + (hi - lo) / 2;
                if ok(mid) {
                    hi = mid;
                } else {
                    lo = mid;
                }
            }
            hi
        };
        while u < top {
            let leg = self.leg_at(self.spent_at(u, units));
            let later = |v: i64| self.leg_at(self.spent_at(v, units)) > leg;
            // o último instante no mesmo trecho
            let end = if later(top) {
                first(u, top, &later) - 1
            } else {
                top
            };
            let moved = |v: i64| self.at(v, units) != q;
            if end > u && moved(end) {
                return Some(first(u, end, &moved));
            }
            if end >= top {
                return None;
            }
            if moved(end + 1) {
                return Some(end + 1);
            }
            u = end + 1;
        }
        None
    }

    /// Se o pedaço exato do trajeto entre os instantes `from` e `to` (sem arredondar as pontas ao centímetro) passa
    /// pelos eixos `walls` sem invadir nenhum, com a peça de raio `radius` ([`piece_free`] trecho a trecho). O
    /// pedaço só cresce com `to`, então o resultado nunca volta a ser `true` quando `to` cresce.
    fn span_free(&self, radius: i32, (from, to): (i64, i64), units: i64, walls: &[Wall]) -> bool {
        let (Some((i0, w0)), Some((i1, w1))) = (
            self.locate(self.spent_at(from, units)),
            self.locate(self.spent_at(to, units)),
        ) else {
            let s = self.points[0];
            return piece_free(radius, (s, s), (0, 0), 1, walls);
        };
        (i0..=i1).all(|i| {
            let (Some(&a), Some(&b), Some(leg)) =
                (self.points.get(i), self.points.get(i + 1), self.legs.get(i))
            else {
                return true;
            };
            let lo = if i == i0 { w0 } else { 0 };
            let hi = if i == i1 { w1 } else { leg.full };
            piece_free(radius, (a, b), (lo, hi), leg.full, walls)
        })
    }

    /// A caixa do caminho entre o instante `from` e o fim do trajeto: as pontas e os pontos entre elas. Os menores e os
    /// maiores `x` e `y`.
    fn rest_box(&self, from: i64, units: i64) -> (i32, i32, i32, i32) {
        let (i0, i1) = (
            self.leg_at(self.spent_at(from, units)),
            self.leg_at(self.cap),
        );
        [self.at(from, units), self.at_cost(self.cap)]
            .into_iter()
            .chain(self.points.iter().take(i1 + 1).skip(i0 + 1).copied())
            .fold(
                (i32::MAX, i32::MIN, i32::MAX, i32::MIN),
                |(x0, x1, y0, y1), q| (x0.min(q.x()), x1.max(q.x()), y0.min(q.y()), y1.max(q.y())),
            )
    }

    /// O primeiro instante depois de `from`, até o fim do Tick, em que o caminho exato invade `bar`, que ele não invade
    /// em `from`. `None` se o trajeto acaba sem invadir.
    fn first_hit(&self, radius: i32, from: i64, units: i64, bar: Wall) -> Option<i64> {
        let free = |u: i64| self.span_free(radius, (from, u), units, &[bar]);
        if free(units) {
            return None;
        }
        let (mut lo, mut hi) = (from, units);
        while hi - lo > 1 {
            let mid = lo + (hi - lo) / 2;
            if free(mid) {
                lo = mid;
            } else {
                hi = mid;
            }
        }
        Some(hi)
    }

    /// O último instante de `from` a `hi` em que o ponto exato não invade `bar`, que ele invade em `hi`; `from`, se
    /// invade desde lá. A distância a uma peça parada diminui e depois aumenta ao longo de um trecho: dentro dele, os
    /// instantes em que invade são seguidos, e a busca corta ao meio, trecho a trecho, para trás.
    fn last_clear(&self, radius: i32, (from, hi): (i64, i64), units: i64, bar: Wall) -> i64 {
        let clear = |u: i64| self.span_free(radius, (u, u), units, &[bar]);
        let leg = |u: i64| self.leg_at(self.spent_at(u, units));
        // o último instante de `lo` a `hi` em que `ok` vale, se vale em `lo`, não em `hi`, e muda uma vez só
        let last = |mut lo: i64, mut hi: i64, ok: &dyn Fn(i64) -> bool| {
            while hi - lo > 1 {
                let mid = lo + (hi - lo) / 2;
                if ok(mid) {
                    lo = mid;
                } else {
                    hi = mid;
                }
            }
            lo
        };
        let mut hi = hi;
        loop {
            let here = leg(hi);
            // o último instante antes do trecho, e o primeiro dele
            let before = (leg(from) < here).then(|| last(from, hi, &|u| leg(u) < here));
            let start = before.map_or(from, |b| b + 1);
            if start < hi && clear(start) {
                return last(start, hi, &clear);
            }
            match before {
                Some(b) if clear(b) => return b,
                Some(b) => hi = b,
                None => return from,
            }
        }
    }

    /// O caminho do começo até gastar `spent`: os pontos do trajeto já passados e a posição.
    fn walked_path(&self, spent: u64) -> Vec<Point> {
        let i = self.leg_at(spent);
        let mut out: Vec<Point> = self.points.iter().take(i + 1).copied().collect();
        out.push(self.at_cost(spent));
        out
    }

    /// Quantos pontos, com o começo e o fim, o caminho tem até onde o passo da ordem leva, sem contar muro nem peça: o
    /// que barrou a peça não pode mudar esse número, porque ela pode ter terminado no mesmo lugar sem ser barrada.
    fn reach(&self) -> usize {
        let mut left = self.speed_millis;
        let mut n = 1;
        for leg in &self.legs {
            n += 1;
            let Some(rest) = left.checked_sub(leg.cost).filter(|&r| r > 0) else {
                break;
            };
            left = rest;
        }
        n
    }

    /// O caminho `told` com o instante de cada ponto, para a peça que andou `trail` e gastou `spent`.
    fn timed(&self, trail: &Trail, told: Vec<Point>, spent: u64) -> Vec<(Point, u16)> {
        let end = u128::from(self.speed_millis.max(1));
        // o gasto é o do fim do subpasso em que ela chegou, e pode passar do caminho inteiro
        let all = self
            .legs
            .iter()
            .fold(0_u64, |acc, leg| acc.saturating_add(leg.cost));
        let spent = spent.min(all);
        let instant = |spent: u64| {
            let at = u128::from(spent) * u128::from(TICK_END) / end;
            u16::try_from(at).unwrap_or(TICK_END).min(TICK_END)
        };
        let mut before: u64 = 0;
        let mut out: Vec<(Point, u16)> = Vec::with_capacity(told.len());
        for (k, q) in told.into_iter().enumerate() {
            // as dobras são as do trajeto; só o último ponto pode ser outro: o da peça posta de lado, ou a parada no
            // meio do trecho, pelo que ela andou nele (o gasto passa um pouco disso em quem um muro para)
            let leg = k
                .checked_sub(1)
                .and_then(|j| Some((self.points.get(j)?, self.legs.get(j)?)));
            let at = match leg {
                _ if self.points.get(k) == Some(&q) => before,
                Some((&from, leg)) if !trail.aside => before
                    .saturating_sub(leg.cost)
                    .saturating_add(leg.paid(millis(from, q))),
                _ => spent,
            };
            // o arredondamento pode pôr a parada na dobra um pouco antes de o passo chegar a ela
            let at = instant(at.min(spent));
            if out.last().is_none_or(|p| p.0 != q) {
                out.push((q, at));
            }
            before = before.saturating_add(self.legs.get(k).map_or(0, |leg| leg.cost));
        }
        out
    }

    /// Baixa o teto pelo que barra a peça no caminho, os muros (CB8: o trecho que bate não recusa a ordem; a peça
    /// anda até encostar e para) e o chão (CB10), de modo que quem tem mais passo nunca para antes.
    ///
    /// Primeiro o ponto exato do trajeto, na direção da ordem: a posição arredondada ao centímetro mudaria a
    /// direção do último trecho, e com ela o que ele toca (um muro de raspão, a inclinação andada, as divisas),
    /// e o que barra num gasto deixaria de barrar num gasto maior. No primeiro trecho barrado, o último milésimo
    /// andado cujo pedaço exato, do começo do trecho até ali, não invade muro ([`prefix_free`]) nem é recusado pelo
    /// chão (`Ground::climb_block`); o teto é o maior gasto até lá. Depois, a posição arredondada: a peça fica
    /// no último ponto inteiro, até esse gasto, a que a reta do começo do trecho chega sem muro nem chão que a
    /// barre (o arredondamento não a põe de lado dentro de um muro, nem sobre um nível que a reta da ordem não
    /// toca). As duas buscas dependem só do trajeto, e o teto de cada uma é o maior gasto que passa até o teto
    /// anterior, então o resultado nunca diminui com o passo.
    ///
    /// Com o salto declarado (`jump`), se o que barra primeiro é uma descida maior que a da peça numa divisa, e os
    /// muros deixam passar dela, a peça pousa no primeiro ponto inteiro depois da divisa
    /// ([`Ground::landing`]) cuja reta do começo do trecho também não invade muro, quando tem passo para chegar
    /// lá: o teto vira o gasto até o pouso, e o salto encerra o trajeto. Sem passo para o pouso, ela para na beira,
    /// como sem o salto. O pouso não depende do passo, e fica depois da beira, então o resultado continua sem
    /// diminuir com o passo.
    fn limit(&mut self, radius: i32, steps: Steps, field: Field<'_>, jump: bool) {
        let mut cap = self.cap;
        // só os trechos até onde o passo chega, e os muros perto deles
        let reach = self.leg_at(cap);
        let near = walls_near(radius, self.points.get(..reach + 2), field.walls);
        let field = Field {
            walls: &near,
            ..field
        };
        let limit = self
            .legs
            .iter()
            .enumerate()
            .take(reach + 1)
            .find_map(|(i, leg)| {
                let (a, b) = (self.points[i], self.points[i + 1]);
                // o chão: walked / full <= t, ou < t (full · t para baixo, ou para cima menos um), e se é um salto
                let by_ground = field.ground.and_then(|g| {
                    let (t, upto, drop) = g.climb_block(steps, a, b)?;
                    Some((walked_limit(t, upto, leg.full), drop))
                });
                // os muros: o maior milésimo cujo pedaço exato passa (o começo do trecho passa, senão o trecho
                // anterior já teria parado nele; no primeiro, a peça fica onde está)
                let walls = self.walls(i, field);
                let free = |w: u64| prefix_free(radius, a, b, w, leg.full, &walls);
                let bisect = || {
                    let (mut lo, mut hi) = (0, leg.full);
                    while hi - lo > 1 {
                        let mid = lo + (hi - lo) / 2;
                        if free(mid) {
                            lo = mid;
                        } else {
                            hi = mid;
                        }
                    }
                    lo
                };
                let by_walls = match &self.over {
                    Some(stops) => stops.get(i).copied().flatten(),
                    None => (!free(leg.full)).then(bisect),
                };
                let w = match (by_ground, by_walls) {
                    (Some((g, _)), Some(m)) => Some(g.min(m)),
                    (g, m) => g.map(|g| g.0).or(m),
                };
                // o salto: a descida barra primeiro, e os muros deixam passar dela (até o milésimo `until`)
                let leap = by_ground
                    .filter(|&(g, drop)| drop && by_walls.is_none_or(|m| m > g))
                    .map(|(g, _)| (g, by_walls.unwrap_or(leg.full)));
                w.map(|w| (i, w, leap))
            });
        if let Some((li, lw, _)) = limit {
            let passes = |spent: u64| {
                self.locate(spent)
                    .is_none_or(|(i, walked)| i < li || (i == li && walked <= lw))
            };
            if !passes(cap) {
                // `passes(0)` vale: o começo não anda nada
                let (mut lo, mut hi) = (0, cap);
                while hi - lo > 1 {
                    let mid = lo + (hi - lo) / 2;
                    if passes(mid) {
                        lo = mid;
                    } else {
                        hi = mid;
                    }
                }
                cap = lo;
                // a beira do que barra: o passo que chega a ela anda até o último milésimo que passa
                if self.locate(cap).is_some_and(|(i, _)| i == li) {
                    self.brink = Some((cap, li, lw));
                }
            }
        }
        cap = self.last_free((radius, steps), field, cap, &|spent| spent, &mut |_| true);
        if jump
            && let (Some((li, _, Some(edge))), Some(ground)) = (limit, field.ground)
            && let Some(leap) = self.leap(
                radius,
                steps,
                &self.walls(li, field),
                ground,
                (li, edge),
                cap,
            )
        {
            cap = leap.0;
            self.jump = Some(leap.1);
        }
        self.cap = cap;
    }

    /// Os muros que barram a peça no trecho `leg` ([`Astride`]).
    fn walls<'f>(&self, leg: usize, field: Field<'f>) -> Cow<'f, [Wall]> {
        self.astride.barring(&self.points[..=leg], field.walls)
    }

    /// O último instante até `u` cujo ponto inteiro a reta do começo do trecho alcança sem invadir muro nem subir ou
    /// descer demais: o ponto exato passa, mas o arredondado pode ficar a menos de 1 cm dentro de um muro. `spent` dá o
    /// gasto do instante, e não diminui com ele, e `clear` recusa o ponto por outro motivo (uma peça ali). Anda
    /// para trás de ponto em ponto; o começo do trecho sempre alcança.
    fn last_free(
        &self,
        (radius, steps): (i32, Steps),
        field: Field<'_>,
        mut u: u64,
        spent: &dyn Fn(u64) -> u64,
        clear: &mut dyn FnMut(Point) -> bool,
    ) -> u64 {
        while let Some((i, walked)) = self.locate(spent(u)) {
            let at = self.at_cost(spent(u));
            // o ponto exato já é inteiro: a reta até ele é a da ordem, já conferida
            let whole = |a: i32, b: i32| {
                (i128::from(b) - i128::from(a)) * i128::from(walked)
                    % i128::from(self.legs[i].full.max(1))
                    == 0
            };
            let (from, to) = (self.points[i], self.points[i + 1]);
            let reached = || {
                let climbs = || {
                    let ok = |g: &Ground| g.check_climb(steps, &[from, at]).is_ok();
                    field.ground.is_none_or(ok)
                };
                // o enxame passa por cima do muro baixo, e não para nele: o ponto inteiro também se confere
                if self.over.is_some() {
                    return fits(radius, (from, at), &self.walls(i, field), field.ground)
                        && climbs();
                }
                (whole(from.x(), to.x()) && whole(from.y(), to.y()))
                    || (check_path(radius, &[from, at], &self.walls(i, field), &[], &[]).is_ok()
                        && climbs())
            };
            if u == 0 || (reached() && clear(at)) {
                break;
            }
            // o maior instante antes deste ponto: dentro do trecho a posição só anda para a frente, então a busca corta ao
            // meio. O que está no trecho anterior também conta como antes
            let before = |v: u64| self.leg_at(spent(v)) < i || self.at_cost(spent(v)) != at;
            let (mut lo, mut hi) = (0, u);
            while hi - lo > 1 {
                let mid = lo + (hi - lo) / 2;
                if before(mid) {
                    lo = mid;
                } else {
                    hi = mid;
                }
            }
            u = lo;
        }
        u
    }

    /// O salto do trecho `li`, cuja divisa exata está logo depois do milésimo `from` e cujos muros deixam passar
    /// até o milésimo `until`, para quem para na beira, com o gasto `pre`, sem saltar: o gasto até o pouso e o
    /// salto, se o passo chega ao pouso. O pouso é procurado depois da divisa, no milésimo andado: um ponto
    /// arredondado antes dela que caia fora do nível (numa ordem que corre rente à borda) não é salto.
    fn leap(
        &self,
        radius: i32,
        steps: Steps,
        walls: &[Wall],
        ground: &Ground,
        (li, (from, until)): (usize, (u64, u64)),
        pre: u64,
    ) -> Option<(u64, Leap)> {
        let (a, b) = (self.points[li], self.points[li + 1]);
        let full = self.legs[li].full;
        let ok = |p: Point| {
            if self.over.is_some() {
                fits(radius, (a, p), walls, Some(ground))
            } else {
                check_path(radius, &[a, p], walls, &[], &[]).is_ok()
            }
        };
        let (w, land, foot) = ground.landing(steps, a, b, (from, until, full), ok)?;
        // o primeiro milésimo em que a posição já é o pouso (a busca do pouso pode ter começado no meio dele)
        let w = prev_turn(a, b, w, full).map_or(0, |v| v + 1);
        // o menor gasto que chega ao pouso: a posição anda para a frente com o gasto
        let reached = |spent: u64| {
            self.locate(spent)
                .is_some_and(|(i, walked)| i > li || (i == li && walked >= w))
        };
        if !reached(self.speed_millis) {
            return None;
        }
        let (mut lo, mut hi) = (0, self.speed_millis);
        while hi - lo > 1 {
            let mid = lo + (hi - lo) / 2;
            if reached(mid) {
                hi = mid;
            } else {
                lo = mid;
            }
        }
        // o gasto mínimo para no pouso (o andado passa por todos os milésimos), e antes dele a posição é outra: o
        // Tick para a peça ali, e o salto é inteiro; se não parar no pouso, não salta
        (self.at_cost(hi) == land).then_some((
            hi,
            Leap {
                pre,
                edge: self.at_cost(pre),
                land,
                foot,
                segment: self.src.get(li).copied().unwrap_or(u32::MAX),
            },
        ))
    }
}

/// Os muros que uma peça de raio `radius` pode tocar na caixa dos pontos `way`, na ordem de antes. Sem os pontos, todos.
fn walls_near(radius: i32, way: Option<&[Point]>, walls: &[Wall]) -> Vec<Wall> {
    let Some((x0, x1, y0, y1)) = way.and_then(bounds) else {
        return walls.to_vec();
    };
    let near = |w: &&Wall| {
        let pad = i64::from(radius) + i64::from(w.thickness);
        let meets = |a: i32, b: i32, lo: i64, hi: i64| {
            i64::from(a.max(b)) + pad >= lo && i64::from(a.min(b)) - pad <= hi
        };
        meets(w.a.x(), w.b.x(), x0, x1) && meets(w.a.y(), w.b.y(), y0, y1)
    };
    walls.iter().filter(near).copied().collect()
}

/// A caixa dos pontos: os menores e os maiores `x` e `y`.
fn bounds(way: &[Point]) -> Option<(i64, i64, i64, i64)> {
    let side = |of: fn(Point) -> i32| {
        let all = way.iter().map(|&q| i64::from(of(q)));
        Some((all.clone().min()?, all.max()?))
    };
    let ((x0, x1), (y0, y1)) = (side(Point::x)?, side(Point::y)?);
    Some((x0, x1, y0, y1))
}

fn shape(b: &Body, pos: Point) -> Option<Shape> {
    Shape::circle(pos, b.radius).ok()
}

/// Os pontos que a ordem manda percorrer depois do começo, pelas posições do começo do Tick.
fn path_of(
    order: &Order,
    start: &BTreeMap<u32, Body>,
    own: Point,
    route: Option<&Route>,
) -> Vec<Point> {
    match order {
        Order::Approach { .. } | Order::Follow { .. } if route.is_some() => match route {
            Some(Route::Along(path)) => path.clone(),
            _ => Vec::new(),
        },
        Order::GoTo { dest, .. } => vec![*dest],
        Order::GoAlong { path, .. } | Order::Use { path, .. } => path.clone(),
        Order::Approach { target, .. } | Order::Follow { target, .. } => {
            vec![start.get(target).map_or(own, |t| t.pos)]
        }
        // anda à parte ([`Ups::walks`])
        Order::Climb { .. } => Vec::new(),
    }
}

/// A distância de parada contra o alvo: o alcance em `Approach`, encostar em `Follow`.
fn stop_distance(order: &Order, body: &Body) -> Option<(u32, i32)> {
    match order {
        Order::GoTo { .. } | Order::GoAlong { .. } | Order::Use { .. } | Order::Climb { .. } => {
            None
        }
        Order::Approach { target, .. } => Some((*target, body.reach.max(0))),
        Order::Follow { target, .. } => Some((*target, 0)),
    }
}

/// Os instantes (em `u` de `units`) em `(from, to)` em que o trajeto muda de ritmo ou de rumo: as divisas do
/// terreno difícil e do chão, os pontos do caminho, o teto e o destino. Entre dois deles a peça anda em reta com
/// velocidade constante.
fn kinks(track: &Track, units: i64, from: i64, to: i64, out: &mut Vec<i64>) {
    if track.speed_millis == 0 {
        return;
    }
    let mut costs = Vec::new();
    let mut acc: u64 = 0;
    for &(_, cost, _) in track.legs.iter().flat_map(|leg| &leg.pieces) {
        acc = acc.saturating_add(cost);
        costs.push(acc);
    }
    costs.push(track.cap);
    for c in costs {
        let u = i128::from(c) * i128::from(units) / i128::from(track.speed_millis);
        // `u` e `u + 1`: o instante da divisa cai entre dois inteiros. Pendente de teste: tirar o `u + 1` mudou
        // um caso em 120 mil, em 1 cm, sem dar para dizer com segurança qual dos dois está certo.
        for v in [u, u + 1] {
            if let Ok(v) = i64::try_from(v)
                && from < v
                && v < to
            {
                out.push(v);
            }
        }
    }
}

/// O segmento de `r0` a `r1` passa a até `reach` da origem (a borda conta).
fn passes_within(r0: (i128, i128), r1: (i128, i128), reach: i128) -> bool {
    let rr = reach * reach;
    let (vx, vy) = (r1.0 - r0.0, r1.1 - r0.1);
    let vv = vx * vx + vy * vy;
    let a2 = r0.0 * r0.0 + r0.1 * r0.1;
    if vv == 0 {
        return a2 <= rr;
    }
    let t = -(r0.0 * vx + r0.1 * vy);
    if t <= 0 {
        a2 <= rr
    } else if t >= vv {
        r1.0 * r1.0 + r1.1 * r1.1 <= rr
    } else {
        // |r0|² - t²/vv <= reach², vezes vv
        a2 * vv - t * t <= rr * vv
    }
}

fn rel(p: Point, q: Point) -> (i128, i128) {
    (
        i128::from(p.x()) - i128::from(q.x()),
        i128::from(p.y()) - i128::from(q.y()),
    )
}

/// A peça parada que barra o caminho de quem anda: o instante em que ele passa a menos de 1 cm de encostar nela, o último
/// antes dele a 2 cm ou mais (onde a peça para), e qual é.
#[derive(Debug, Clone, Copy)]
struct Ahead {
    hi: i64,
    lo: i64,
    by: usize,
}

/// Uma peça andando no subpasso: o trajeto e o corpo.
struct Mover<'a> {
    body: &'a Body,
    track: &'a Track,
}

/// O alvo de quem vai de encontro ou segue, no subpasso: onde está em cada instante, em centímetros e na medida fina, as
/// dobras do trajeto e o instante do próximo ponto inteiro dele.
struct Target<'a> {
    body: &'a Body,
    at: &'a dyn Fn(i64) -> Point,
    fine: &'a dyn Fn(i64) -> (i128, i128),
    kinks: &'a [i64],
    next: &'a dyn Fn(i64) -> Option<i64>,
}

/// O primeiro instante em `[from, to]` em que `me` chega a `dist` (de borda a borda) do alvo, que está em
/// `target.at(u)`. Devolve o instante em que ela para: o do contato, se ali ela não invade o alvo; senão o de
/// antes. A busca olha o caminho inteiro do subpasso, pedaço a pedaço, e não só as pontas: quem cruza o alvo no
/// meio do subpasso para no encontro. A busca mede em 1/16 de centímetro; a parada é conferida nas posições em
/// centímetros.
///
/// O enxame não para na borda: ele entra no alvo, até a base menor ficar toda dentro da maior, seja qual for `dist`.
///
/// Com `dist` maior que zero, ou no enxame, só conta o lugar de onde `clear` diz que nada há até o alvo (ADR 0025): à distância, pode
/// haver um muro entre os dois.
///
/// Com `dist` maior que zero (ir de encontro), ou no enxame, ela segue do contato exato, de ponto inteiro em ponto inteiro, até o
/// primeiro que também está no alcance: o ponto truncado do contato ficaria até 2 cm fora dele, e a peça não o
/// completaria nunca. Sem esse ponto neste subpasso, `None`: a peça continua.
fn first_contact(
    me: &Mover<'_>,
    target: &Target<'_>,
    (dist, clear): (i32, &dyn Fn(Point, Point) -> bool),
    (from, to, units): (i64, i64, i64),
) -> Option<i64> {
    let (mine, its) = (i128::from(me.body.radius), i128::from(target.body.radius));
    let enters = me.body.swarm.is_some();
    let reach = if enters {
        (mine - its).abs()
    } else {
        mine + its + i128::from(dist.max(0))
    };
    let fine_reach = reach * SUB_CM;
    // o caminho relativo em 1/16 de cm, para achar o encontro; a parada confere as posições de verdade
    let rf = |u: i64| {
        let (m, t) = (me.track.fine(u, units), (target.fine)(u));
        (m.0 - t.0, m.1 - t.1)
    };
    let r = |u: i64| rel(me.track.at(u, units), (target.at)(u));
    let hits = |u: i64| {
        let shapes = (
            shape(me.body, me.track.at(u, units)),
            shape(target.body, (target.at)(u)),
        );
        !enters && !matches!(shapes, (Some(x), Some(y)) if !x.overlaps(y))
    };
    // do contato exato em `u` ao primeiro ponto inteiro no alcance, o dela ou o do alvo que anda
    let enter = |mut u: i64| {
        loop {
            if hits(u) {
                return Some((u - 1).max(from));
            }
            if passes_within(r(u), r(u), reach) && clear(me.track.at(u, units), (target.at)(u)) {
                return Some(u);
            }
            let next = [me.track.next_point(u, to, units), (target.next)(u)];
            u = next.into_iter().flatten().min()?;
        }
    };
    // só pela medida fina: a posição arredondada ao centímetro inventaria um contato no começo de cada subpasso
    if passes_within(rf(from), rf(from), fine_reach) {
        return if dist > 0 || enters {
            enter(from)
        } else {
            Some(from)
        };
    }
    let mut cuts = vec![from, to];
    kinks(me.track, units, from, to, &mut cuts);
    cuts.extend(
        target
            .kinks
            .iter()
            .copied()
            .filter(|u| from < *u && *u < to),
    );
    cuts.sort_unstable();
    cuts.dedup();
    for w in cuts.windows(2) {
        let (a, b) = (w[0], w[1]);
        let ra = rf(a);
        if !passes_within(ra, rf(b), fine_reach) {
            continue;
        }
        let (mut lo, mut hi) = (a, b);
        while hi - lo > 1 {
            let mid = lo + (hi - lo) / 2;
            if passes_within(ra, rf(mid), fine_reach) {
                hi = mid;
            } else {
                lo = mid;
            }
        }
        if dist > 0 || enters {
            return enter(hi);
        }
        let touches = !hits(hi) && passes_within(r(hi), r(hi), reach);
        return Some(if touches { hi } else { lo });
    }
    None
}

/// CB5 e CB8: resolve o movimento de um Tick simultâneo. Devolve a posição final de cada peça (as que não andam
/// ficam onde estão).
///
/// Cada peça anda para o destino, em reta ou pelos pontos do caminho (`GoAlong`), todas ao mesmo tempo, em
/// subpassos. O terreno difícil gasta o passo em dobro. Muro barra sempre; peça de pé barra quando está parada
/// (não andou, ou já parou neste Tick); peças andando se cruzam (caso 1). Quem vai de encontro ou segue para ao
/// chegar à distância do alvo, conferida ao longo do caminho e contra onde o alvo está no mesmo instante; dentro
/// de um subpasso, quem para primeiro para antes, e as outras passam a ver essa peça parada. Ordens de peças que
/// não existem são ignoradas.
///
/// É [`resolve_tick_full`] sem os saltos.
pub fn resolve_tick(
    bodies: &BTreeMap<u32, Body>,
    orders: &BTreeMap<u32, Order>,
    field: Field<'_>,
) -> BTreeMap<u32, Point> {
    resolve_tick_full(bodies, orders, field).positions
}

/// O resultado de um Tick: a posição final de cada peça e os saltos para baixo (R73, A4) de quem saltou.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct TickOutcome {
    /// A posição final de cada peça (as que não andam ficam onde estão).
    pub positions: BTreeMap<u32, Point>,
    /// Os saltos, pela peça: a altura e o pouso, para o motor de regras decidir a queda.
    pub drops: BTreeMap<u32, JumpDown>,
    /// Quem barrou, pela peça: a peça de pé parada em que ela parou no caminho (não o alvo de `Approach` ou de
    /// `Follow`, nem o assentamento do fim). A mesa usa para o `esbarrou` do fechamento do Tick.
    pub hits: BTreeMap<u32, u32>,
    /// Quem mudou o lugar da peça no assentamento do fim: a peça, e as que juntas a tiraram de um lugar. São a que
    /// ficou com o lugar (ou que recuou com ela, ou que cedeu metade junto, com FAH igual) e, para cada lugar em volta que
    /// só outras peças ocupavam, essas peças: sem todas elas, a peça ficaria ali. Na FAH igual o lugar é o par de lugares
    /// da metade: quem ocupava um dos dois conta para as duas peças.
    /// O mesmo par pode vir mais de uma vez.
    pub pushes: Vec<(u32, Vec<u32>)>,
    /// Os enxames em que um muro barra algum trecho do trajeto, com a ordem que andaram (o passo já cortado pelo relógio):
    /// a mesa confere se foi uma porta que o grupo não vê.
    pub walled: BTreeMap<u32, Order>,
    /// Por onde andou cada peça que saiu do lugar: os pontos, do começo até onde ela ficou, e o instante de cada um, de
    /// 0 a [`TICK_END`]. A que perdeu o lugar no assentamento e foi posta de lado vai da última dobra livre, ou do
    /// começo, direto a onde terminou, e só esse trecho pode cruzar um muro: passar pelo ponto ocupado, ou por uma
    /// dobra em que ela invadiria quem terminou ali, diria que há alguém. É o desenho, e nenhuma regra o lê. Falta quem
    /// teria mais de [`PATH_POINTS_MAX`] pontos no passo da ordem.
    pub paths: BTreeMap<u32, Vec<(Point, u16)>>,
    /// Quem andou por trechos ([`Order::Climb`]): onde se apoia no fim, e por onde passou.
    pub climbs: BTreeMap<u32, Climbed>,
}

/// O fim do Tick de quem andou por trechos.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Climbed {
    /// Onde se apoia. `None` no chão.
    pub hold: Option<Hold>,
    /// Quantos pontos da ordem já passaram.
    pub passed: u32,
    /// Saiu do lugar.
    pub moved: bool,
    /// Os lugares por onde passou, com o instante de cada um: o começo, as dobras, as trocas de apoio e o fim. O número é o do trecho.
    pub trail: Vec<(u32, Point, Option<Hold>, u16)>,
}

/// Quem está fora do chão no começo do Tick, e quem anda por trechos nele.
pub(crate) struct Ups<'a> {
    pub(crate) site: Site<'a>,
    /// O apoio de cada um, no começo.
    pub(crate) holds: BTreeMap<u32, Hold>,
    /// Até onde cada um iria, se ninguém o barrasse.
    pub(crate) walks: BTreeMap<u32, Walk>,
}

/// Um lugar do trecho de chão de quem anda por trechos: o ponto, os milésimos gastos até ele e quantos pontos do caminho já passaram.
pub(crate) struct FloorStop {
    pub(crate) at: Point,
    pub(crate) millis: u64,
    pub(crate) passed: usize,
}

/// Por onde a peça anda no chão com `millis` milésimos de passo, de ponto inteiro em ponto inteiro, com o que o trajeto de sempre
/// barra e cobra, e onde para.
pub(crate) fn floor_walk(
    body: &Body,
    path: &[Point],
    field: Field<'_>,
    millis: u64,
) -> (Vec<FloorStop>, End) {
    let mut t = Track::new(body.pos, path, 0, field, body.climber());
    (t.cap, t.speed_millis) = (millis, millis);
    t.astride = Astride::new(body.pass_radius(), body.pos, field.walls);
    if body.swarm.is_some() {
        t.climb_over(body.pass_radius(), field);
    }
    t.limit(body.pass_radius(), body.steps(), field, false);
    let passed = |spent: u64| {
        let leg = t.leg_at(spent);
        let there = t.points.get(leg + 1) == Some(&t.at_cost(spent));
        let src = t.src.get(leg).and_then(|&k| usize::try_from(k).ok());
        src.map_or(0, |k| k + usize::from(there))
    };
    let as_time = |spent: u64| i64::try_from(spent).unwrap_or(i64::MAX);
    let (units, top) = (as_time(millis), as_time(t.cap));
    let mut out = Vec::new();
    let mut u = 0;
    while let Some(next) = t.next_point(u, top, units) {
        let spent = next.unsigned_abs();
        out.push(FloorStop {
            at: t.at_cost(spent),
            millis: spent,
            passed: passed(spent),
        });
        u = next;
    }
    let end = t.points.last().copied().unwrap_or(body.pos);
    let last = t.legs.len().saturating_sub(1);
    let there = t.at_cost(t.cap) == end && t.leg_at(t.cap) >= last;
    let end = if there && path.last().is_none_or(|q| *q == end) {
        End::There
    } else if t.cap < millis {
        End::Barred
    } else {
        End::Spent
    };
    (out, end)
}

/// As peças do Tick fora do chão ou andando por trechos: onde cada uma está, e quem elas barram.
struct High<'a, 'b> {
    ups: &'b Ups<'a>,
    all: &'b [Body],
    /// O apoio do começo.
    held: Vec<Option<Hold>>,
    walks: Vec<Option<&'b Walk>>,
    /// O lugar de cada uma no seu caminho.
    at: Vec<usize>,
    /// As paradas que cada uma pode encontrar.
    near: Vec<Vec<(usize, Solid)>>,
    /// O retângulo do caminho de cada uma, com o alcance do corpo dela.
    boxes: Vec<Option<[i64; 4]>>,
}

impl<'a, 'b> High<'a, 'b> {
    fn new(ups: &'b Ups<'a>, ids: &[u32], all: &'b [Body]) -> Self {
        let around = |(id, body): (&u32, &Body)| {
            let stops = &ups.walks.get(id)?.stops;
            let mut out = [i64::MAX, i64::MAX, i64::MIN, i64::MIN];
            for s in stops {
                let r = Solid::reach(body, s.pose.hold);
                let (x, y) = (i64::from(s.pose.at.x()), i64::from(s.pose.at.y()));
                out = [
                    out[0].min(x - r),
                    out[1].min(y - r),
                    out[2].max(x + r),
                    out[3].max(y + r),
                ];
            }
            Some(out)
        };
        Self {
            boxes: ids.iter().zip(all).map(around).collect(),
            ups,
            all,
            held: ids.iter().map(|id| ups.holds.get(id).copied()).collect(),
            walks: ids.iter().map(|id| ups.walks.get(id)).collect(),
            at: vec![0; ids.len()],
            near: vec![Vec::new(); ids.len()],
        }
    }

    /// Se o assentamento do chão não cuida da peça.
    fn is(&self, i: usize) -> bool {
        self.held[i].is_some() || self.walks[i].is_some()
    }

    fn pose(&self, i: usize, cur: &[Point]) -> Pose {
        let stop = self.walks[i].and_then(|w| w.stops.get(self.at[i]));
        stop.map_or(
            Pose {
                at: cur[i],
                hold: self.held[i],
            },
            |s| s.pose,
        )
    }

    fn solid(&self, i: usize, pose: Pose) -> Solid {
        Solid::new(&self.ups.site, &self.all[i], pose)
    }

    /// Quanto do caminho a peça já pode ter andado no instante `u`.
    fn stop_at(walk: &Walk, u: i64, units: i64) -> usize {
        let (u, units) = (
            u128::from(u.max(0).unsigned_abs()),
            u128::from(units.max(1).unsigned_abs()),
        );
        let now = u128::from(walk.total) * u / units;
        let n = walk.stops.partition_point(|s| u128::from(s.spent) <= now);
        n.saturating_sub(1)
    }

    /// O instante em que a peça chega ao lugar `k` do caminho.
    fn when(walk: &Walk, k: usize, units: i64) -> i64 {
        let spent = walk.stops.get(k).map_or(0, |s| u128::from(s.spent));
        let units = u128::from(units.max(0).unsigned_abs());
        let u = (spent * units).div_ceil(u128::from(walk.total.max(1)));
        i64::try_from(u).unwrap_or(i64::MAX)
    }

    /// A peça `i`, que anda por `walk`, pode ficar onde está.
    fn rests(&self, i: usize, walk: &Walk) -> bool {
        climb::rests(&self.ups.site, &self.all[i], walk, self.at[i])
    }

    /// Com quem a peça `i` se invade em `pose`, entre as que barram, todas onde estão.
    fn over(&self, i: usize, pose: Pose, cur: &[Point]) -> Vec<usize> {
        if !self.all[i].solid() {
            return Vec::new();
        }
        let me = self.solid(i, pose);
        let mine = Solid::reach(&self.all[i], pose.hold);
        let meets = |j: &usize| {
            if *j == i || !self.all[*j].solid() {
                return false;
            }
            let other = self.pose(*j, cur);
            let most = mine + Solid::reach(&self.all[*j], other.hold);
            let apart = |a: i32, b: i32| (i64::from(a) - i64::from(b)).abs();
            let (p, q) = (pose.at, other.at);
            apart(p.x(), q.x()) <= most
                && apart(p.y(), q.y()) <= most
                && me.meets(&self.solid(*j, other))
        };
        (0..self.all.len()).filter(meets).collect()
    }

    /// Anda com quem vai por trechos até o instante `to`. Devolve quem parou numa peça, e em qual.
    fn advance(
        &mut self,
        (to, units): (i64, i64),
        (stopped, fresh): (&mut [bool], &[usize]),
        lets_pass: &dyn Fn(usize, usize) -> bool,
        cur: &mut [Point],
    ) -> Vec<(usize, usize)> {
        let fresh: Vec<(usize, Solid)> = fresh
            .iter()
            .map(|&j| (j, self.solid(j, self.pose(j, cur))))
            .collect();
        let mut hits = Vec::new();
        for i in 0..self.all.len() {
            let Some(walk) = self.walks[i].filter(|_| !stopped[i]) else {
                continue;
            };
            let bars = |j: usize| j != i && self.all[i].solid() && !lets_pass(i, j);
            let close = |j: usize, s: &Solid| {
                let r = Solid::reach(&self.all[j], s.pose.hold);
                let (x, y) = (i64::from(s.pose.at.x()), i64::from(s.pose.at.y()));
                self.boxes[i].is_none_or(|[a, b, c, d]| {
                    (a - r..=c + r).contains(&x) && (b - r..=d + r).contains(&y)
                })
            };
            let met = fresh.iter().filter(|f| bars(f.0) && close(f.0, &f.1));
            self.near[i].extend(met);
            let end = Self::stop_at(walk, to, units);
            while self.at[i] < end {
                let pose = walk.stops[self.at[i] + 1].pose;
                let by = (!self.near[i].is_empty()).then(|| {
                    let me = self.solid(i, pose);
                    self.near[i].iter().find(|(_, s)| me.meets(s)).map(|n| n.0)
                });
                if let Some(Some(j)) = by {
                    hits.push((i, j));
                    stopped[i] = true;
                    while !self.rests(i, walk) {
                        self.at[i] -= 1;
                    }
                    break;
                }
                self.at[i] += 1;
            }
            stopped[i] |= self.at[i] + 1 >= walk.stops.len();
            cur[i] = self.pose(i, cur).at;
        }
        hits
    }

    /// Ninguém termina sobre ninguém: quem andou por trechos recua pelo próprio caminho até o último lugar livre. Se ainda sobra alguém
    /// sobre quem está fora do chão, volta ao começo do Tick quem andou. No começo ninguém se invadia.
    fn settle(
        &mut self,
        floor: &[Body],
        trails: &mut [Trail],
        cur: &mut [Point],
        pushes: &mut Vec<(usize, Vec<usize>)>,
    ) {
        loop {
            let mut still = true;
            for i in 0..self.all.len() {
                let Some(walk) = self.walks[i] else { continue };
                while self.at[i] > 0 {
                    let by = self.over(i, self.pose(i, cur), cur);
                    if by.is_empty() && self.rests(i, walk) {
                        break;
                    }
                    if !by.is_empty() && pushes.last().is_none_or(|l| (l.0, &l.1) != (i, &by)) {
                        pushes.push((i, by));
                    }
                    self.at[i] -= 1;
                    cur[i] = walk.stops[self.at[i]].pose.at;
                    still = false;
                }
            }
            for i in 0..self.all.len() {
                if self.is(i) || cur[i] == self.all[i].pos {
                    continue;
                }
                let mut by = self.over(i, self.pose(i, cur), cur);
                by.retain(|&j| self.is(j));
                if !by.is_empty() {
                    pushes.push((i, by));
                    let mut taken = Vec::new();
                    let (mut place, field) = (cur.to_vec(), self.ups.site.field);
                    let under = |q: Point| {
                        let me = self.solid(i, Pose { at: q, hold: None });
                        let high = |j: usize| self.is(j) && j != i && self.all[j].solid();
                        (0..self.all.len())
                            .any(|j| high(j) && me.meets(&self.solid(j, self.pose(j, cur))))
                    };
                    retreat(floor, (i, &under), field, trails, &mut place, &mut taken);
                    cur[i] = place[i];
                    still = false;
                }
            }
            if still {
                return;
            }
            send_back(floor, trails, cur, pushes);
        }
    }

    /// O que cada uma fez.
    fn climbed(&self, ids: &[u32]) -> BTreeMap<u32, Climbed> {
        let one = |(i, &id): (usize, &u32)| {
            let walk = self.walks[i]?;
            let now = walk.stops.get(..=self.at[i])?;
            let last = now.last()?;
            let when = |spent: u64| {
                let at = u128::from(spent) * u128::from(TICK_END) / u128::from(walk.total.max(1));
                u16::try_from(at).unwrap_or(TICK_END).min(TICK_END)
            };
            let mut trail: Vec<(u32, Point, Option<Hold>, u16)> = Vec::new();
            for (k, s) in now.iter().enumerate() {
                if k > 0 && k + 1 < now.len() && !s.turn {
                    continue;
                }
                let same = |t: &(u32, Point, Option<Hold>, u16)| {
                    t.0 == s.group && t.1 == s.pose.at && spot(t.2) == spot(s.pose.hold)
                };
                if !trail.last().is_some_and(same) {
                    trail.push((s.group, s.pose.at, s.pose.hold, when(s.spent)));
                }
            }
            let climbed = Climbed {
                hold: last.pose.hold,
                passed: last.passed,
                moved: now.len() > 1,
                trail,
            };
            Some((id, climbed))
        };
        ids.iter().enumerate().filter_map(one).collect()
    }
}

/// O lugar no apoio, sem a direção.
fn spot(hold: Option<Hold>) -> Option<(i32, i32)> {
    hold.map(|h| match h {
        Hold::Wall { along, z, .. } => (along, z),
        Hold::Ceiling { z } => (0, z),
    })
}

/// O máximo de pontos no caminho de uma peça em [`TickOutcome::paths`], com o começo e o fim.
pub const PATH_POINTS_MAX: usize = 13;

/// O fim do Tick, nos instantes de [`TickOutcome::paths`].
pub const TICK_END: u16 = 1000;

/// O trajeto de uma peça no Tick, com o teto já baixado pelos muros e pelo chão.
fn track_of(body: &Body, order: &Order, path: &[Point], field: Field<'_>) -> Track {
    let mut t = unbarred(body, order, path, field);
    t.limit(body.pass_radius(), body.steps(), field, order.jump());
    t
}

/// O trajeto com o custo de cada trecho, sem parar no que barra.
fn unbarred(body: &Body, order: &Order, path: &[Point], field: Field<'_>) -> Track {
    let mut t = Track::new(body.pos, path, order.speed(), field, body.climber());
    t.astride = Astride::new(body.pass_radius(), body.pos, field.walls);
    if body.swarm.is_some() {
        t.climb_over(body.pass_radius(), field);
    }
    t
}

/// Onde o enxame `id` termina o Tick, se o alvo da ordem não o parar antes, e os pontos do trajeto da ordem inteira,
/// além do passo dele. As outras peças não contam: ele não é barrado e não entra no assentamento.
pub(crate) fn swarm_walk(
    bodies: &BTreeMap<u32, Body>,
    (id, order): (u32, &Order),
    field: Field<'_>,
) -> Option<(Point, Vec<Point>)> {
    let body = bodies.get(&id)?;
    let track = track_of(body, order, &path_of(order, bodies, body.pos, None), field);
    Some((track.at_cost(track.cap), track.points))
}

/// O caminho `path` da ordem de um corpo sem ninguém por perto: os pontos do começo até onde ele para neste Tick, e daí
/// até o fim do caminho (vazio, se ele chega).
pub(crate) fn split_path(
    body: &Body,
    order: &Order,
    path: &[Point],
    field: Field<'_>,
) -> (Vec<Point>, Vec<Point>) {
    let track = track_of(body, order, path, field);
    let mut now = track.walked_path(track.cap);
    now.dedup();
    let stop = track.at_cost(track.cap);
    let mut rest = vec![stop];
    rest.extend(track.points.iter().skip(track.leg_at(track.cap) + 1));
    rest.dedup();
    if rest.len() < 2 {
        rest.clear();
    }
    (now, rest)
}

/// A ordem inteira da peça `id`, de uma vez, com todas as outras paradas: as regras do Tick, sem o passo de um Tick. O salto
/// ainda a encerra. Ninguém mais anda: no assentamento só cede quem andou. `None` se o caminho custa mais que [`REACH_MAX`]
/// centímetros de passo, com ou sem o que o barre: é o teto, e ela não para no meio.
pub(crate) fn resolve_whole(
    bodies: &BTreeMap<u32, Body>,
    (id, order): (u32, &Order),
    field: Field<'_>,
    ups: Option<&Ups<'_>>,
    chase: Option<Chase<'_>>,
) -> Option<TickOutcome> {
    let body = bodies.get(&id)?;
    let route = chase.and_then(|c| c.routes.get(&id));
    let legs = unbarred(body, order, &path_of(order, bodies, body.pos, route), field).legs;
    let cost = legs.iter();
    let cost = cost.fold(0_u64, |sum, leg| sum.saturating_add(leg.cost));
    // o passo justo do caminho: os instantes do desenho vão do começo ao fim
    let speed = i32::try_from(cost.div_ceil(1000)).ok()?;
    let order = order.clone().at_speed(speed.max(1));
    let orders = BTreeMap::from([(id, order)]);
    (speed <= REACH_MAX).then(|| resolve_tick_up(bodies, &orders, field, ups, chase))
}

/// Quanto do caminho da ordem a peça que terminou o Tick em `at` andou, e quanto andaria se nenhuma outra peça a segurasse, em
/// milésimos de centímetro de passo. Sai do lugar do caminho mais perto de `at`; perto de uma dobra que volta sobre si, do que vem
/// depois. A que mira outra peça e a por trechos dão 0 e 0.
pub(crate) fn walked_of(body: &Body, order: &Order, at: Point, field: Field<'_>) -> (u64, u64) {
    let path = match order {
        Order::GoAlong { path, .. } | Order::Use { path, .. } => path.as_slice(),
        Order::GoTo { dest, .. } => std::slice::from_ref(dest),
        Order::Approach { .. } | Order::Follow { .. } | Order::Climb { .. } => return (0, 0),
    };
    let track = track_of(body, order, path, field);
    let last = track.leg_at(track.cap);
    let mut before: u64 = 0;
    let mut best: Option<((i128, i128), u64)> = None;
    // o arredondamento põe a peça a até 1 cm do caminho: o trecho seguinte que passe a 2 cm dela também serve
    let beside = |away: (i128, i128)| away.0 <= 4 * away.1;
    for (i, leg) in track.legs.iter().enumerate().take(last + 1) {
        let (a, b) = (track.points[i], track.points[i + 1]);
        let (away, there) = away_from(at, a, b);
        // o pé da perpendicular, pelo que se anda dele a `at`, que fica a poucos centímetros
        let paid = if there {
            leg.cost
        } else {
            leg.paid(millis(a, at).min(leg.full))
        };
        let nearer = |(least, _): ((i128, i128), u64)| away.0 * least.1 <= least.0 * away.1;
        if best.is_none_or(nearer) || beside(away) {
            best = Some((away, before.saturating_add(paid)));
        }
        before = before.saturating_add(leg.cost);
    }
    let walked = best.map_or(0, |b| b.1).min(track.cap);
    (walked, track.cap.min(before))
}

/// Quantos pontos do caminho da ordem já passaram para a peça que terminou o Tick em `at`: todos, se ela chegou ao fim.
///
/// Sai do lugar do caminho mais perto de `at`, dentro do passo de `order`; no empate, o mais adiante. O que a barrou,
/// peça ou muro, não entra na conta: a ordem que sobra vai na vista, e o mesmo lugar tem de dar a mesma ordem com ou
/// sem quem o grupo não vê (ADR 0018).
pub(crate) fn passed_points(body: &Body, order: &Order, at: Point, field: Field<'_>) -> usize {
    let path = match order {
        Order::GoAlong { path, .. } | Order::Use { path, .. } => path.as_slice(),
        Order::GoTo { dest, .. } => std::slice::from_ref(dest),
        // quem mira uma peça não tem pontos
        Order::Approach { .. } | Order::Follow { .. } | Order::Climb { .. } => return 0,
    };
    let track = unbarred(body, order, path, field);
    let end = track.at_cost(track.cap);
    let last = track.leg_at(track.cap);
    let mut best: Option<((i128, i128), usize)> = None;
    for (i, (leg, &src)) in track
        .points
        .windows(2)
        .zip(&track.src)
        .enumerate()
        .take(last + 1)
    {
        let src = usize::try_from(src).unwrap_or(usize::MAX);
        let (a, b) = (leg[0], if i == last { end } else { leg[1] });
        let (away, there) = away_from(at, a, b);
        let passed = if there && b == leg[1] { src + 1 } else { src };
        // a / b <= c / d, com os denominadores positivos
        if best.is_none_or(|(least, _)| away.0 * least.1 <= least.0 * away.1) {
            best = Some((away, passed));
        }
    }
    let mut passed = best.map_or(0, |b| b.1);
    // o ponto repetido passa junto
    while passed > 0
        && path
            .get(passed)
            .is_some_and(|q| Some(q) == path.get(passed - 1))
    {
        passed += 1;
    }
    passed
}

/// O quadrado da distância de `p` ao trecho de `a` a `b`, numa fração exata, e se o lugar mais perto é o fim dele.
fn away_from(p: Point, a: Point, b: Point) -> ((i128, i128), bool) {
    let v = |p: Point, q: Point| {
        (
            i128::from(q.x()) - i128::from(p.x()),
            i128::from(q.y()) - i128::from(p.y()),
        )
    };
    let (leg, to) = (v(a, b), v(a, p));
    let full = leg.0 * leg.0 + leg.1 * leg.1;
    let along = leg.0 * to.0 + leg.1 * to.1;
    if along >= full {
        let rest = v(b, p);
        return ((rest.0 * rest.0 + rest.1 * rest.1, 1), true);
    }
    if along <= 0 {
        return ((to.0 * to.0 + to.1 * to.1, 1), false);
    }
    let side = leg.0 * to.1 - leg.1 * to.0;
    ((side * side, full), false)
}

/// Quanto o chão de quem parou na beira do salto pode diferir da altura dela, em cm: a parada fica um pouco antes dela, e
/// numa rampa o chão ali já é outro.
const EDGE_SLACK_CM: i64 = 5;

/// CB5, CB8 e CB10: [`resolve_tick`] com os saltos para baixo declarados nas ordens (`jump`).
///
/// A peça que salta anda até a beira, pousa no primeiro ponto inteiro depois da divisa, no nível de baixo, e
/// para ali: o salto encerra o movimento dela neste Tick, porque o motor de regras ainda vai decidir a queda.
/// Descer não custa passo, então o salto custa só a distância no plano até o pouso. O salto é inteiro ou não é:
/// quem é parado antes do pouso (por uma peça, ou pelo alvo de `Approach`) fica na beira. Se o assentamento do
/// fim a tira do pouso, o salto conta quando o lugar final se alcança andando do pouso e não da beira, e o pouso
/// passa a ser esse lugar. Não conta se ela recuou pelo próprio caminho até antes do trecho do salto, ou voltou ao
/// começo do Tick, a não ser que de lá o assentamento a tenha posto num nível a que não se vai andando.
pub fn resolve_tick_full(
    bodies: &BTreeMap<u32, Body>,
    orders: &BTreeMap<u32, Order>,
    field: Field<'_>,
) -> TickOutcome {
    resolve_tick_up(bodies, orders, field, None, None)
}

/// O [`resolve_tick_full`] com quem está fora do chão e quem anda por trechos. As ordens por trechos não vêm em `orders`: o caminho
/// delas já vem andado em [`Ups::walks`]. Quem para numa peça parada recua pelo próprio caminho, sem ir para o lado: só no chão, e
/// entre ordens de chão, se disputa o lugar. Sem `chase`, quem persegue vai em reta e para só pela distância.
pub(crate) fn resolve_tick_up(
    bodies: &BTreeMap<u32, Body>,
    orders: &BTreeMap<u32, Order>,
    field: Field<'_>,
    ups: Option<&Ups<'_>>,
    chase: Option<Chase<'_>>,
) -> TickOutcome {
    let clear: InLine<'_> = chase.map_or(&|_, _, _| true, |c| c.in_line);
    // Por dentro, as peças vão por posição na lista, na ordem dos números (a do mapa de entrada): listas e não
    // mapas, para o pacote não levar uma cópia do código do mapa para cada tipo guardado.
    let ids: Vec<u32> = bodies.keys().copied().collect();
    let real: Vec<Body> = bodies.values().copied().collect();
    let mut all = real.clone();
    let mut high = ups.map(|u| High::new(u, &ids, &real));
    if let Some(h) = &high {
        // para as contas do chão, quem está no alto não barra: quem confere é o [`High`]
        for (i, b) in all.iter_mut().enumerate() {
            b.standing &= !h.is(i);
        }
    }
    let all = all;
    let index = |id: u32| ids.binary_search(&id).ok();
    let mut cur: Vec<Point> = all.iter().map(|b| b.pos).collect();
    let mut moving: Vec<(usize, &Order, Vec<Point>)> = Vec::new();
    for (id, o) in orders {
        // a por trechos já vem andada em [`Ups::walks`]
        let floor = !matches!(o, Order::Climb { .. });
        if let Some(i) = index(*id).filter(|_| floor) {
            let route = chase.and_then(|c| c.routes.get(id));
            moving.push((i, o, path_of(o, bodies, all[i].pos, route)));
        }
    }
    let units = SUBSTEPS * SLICE;
    // o muro baixa o teto de cada trajeto de uma vez; as peças paradas barram subpasso a subpasso
    // sem `vec![None; n]`, que levaria para o pacote o código de copiar um trajeto
    let mut tracks: Vec<Option<Track>> = (0..all.len()).map(|_| None).collect();
    for (i, order, path) in &moving {
        // o contorno não salta
        let routed = chase.is_some_and(|c| c.routes.contains_key(&ids[*i]));
        let (body, steps) = (&all[*i], all[*i].steps());
        let mut track = unbarred(body, order, path, field);
        track.limit(body.pass_radius(), steps, field, order.jump() && !routed);
        tracks[*i] = Some(track);
    }
    let walled = moving
        .iter()
        .filter(|(i, _, _)| {
            let stops = tracks[*i].as_ref().and_then(|t| t.over.as_ref());
            stops.is_some_and(|s| s.iter().any(Option::is_some))
        })
        .map(|(i, order, path)| {
            let routed = chase.is_some_and(|c| c.routes.contains_key(&ids[*i]));
            let along = || Order::GoAlong {
                path: path.clone(),
                speed: order.speed(),
                jump: false,
            };
            let order = if routed { along() } else { (*order).clone() };
            (ids[*i], order)
        })
        .collect();
    let mut progress: Vec<i64> = vec![0; all.len()];
    let mut hit: Vec<Option<usize>> = vec![None; all.len()];
    // parada: quem não tem ordem, ou cujo trajeto não sai do lugar (nem passa de um ponto do caminho)
    let mut stopped: Vec<bool> = all
        .iter()
        .zip(&tracks)
        .map(|(b, t)| {
            t.as_ref()
                .is_none_or(|t| t.at_cost(t.cap) == b.pos && t.leg_at(t.cap) == 0)
        })
        .collect();
    if let Some(h) = &high {
        for (i, s) in stopped.iter_mut().enumerate() {
            *s &= h.walks[i].is_none_or(|w| w.stops.len() < 2);
        }
    }
    // quem está no alto e já parou, com o corpo, para quem anda no chão
    let mut above: Vec<(usize, Solid)> = Vec::new();
    let mut known_high: Vec<bool> = vec![false; all.len()];

    // a aliada de pé deixa passar (o livro, Atravessar o espaço de outra criatura), salvo a que a ordem mira
    let mut aims: Vec<Option<usize>> = vec![None; all.len()];
    for &(i, order, _) in &moving {
        aims[i] = stop_distance(order, &all[i]).and_then(|(target, _)| index(target));
    }
    let lets_pass = |i: usize, j: usize| all[i].side == all[j].side && aims[i] != Some(j);

    // o que cada uma tem à frente, contra as paradas que já se conhecem: a parada mais cedo, e as coladas
    let mut ahead: Vec<Option<Ahead>> = vec![None; all.len()];
    let mut glued: Vec<Vec<usize>> = vec![Vec::new(); all.len()];
    let mut known: Vec<bool> = vec![false; all.len()];
    for k in 1..=SUBSTEPS {
        let to = k * SLICE;
        let snapshot = cur.clone();
        let stopped_before = stopped.clone();
        let is_stopped = |i: usize| stopped_before.get(i).copied().unwrap_or(true);
        // as peças de pé que pararam desde o subpasso anterior; quem para fica parada até o fim do Tick
        let fresh: Vec<usize> = (0..all.len())
            .filter(|&i| all[i].solid() && is_stopped(i) && !known[i])
            .collect();
        for &j in &fresh {
            known[j] = true;
        }
        if let Some(h) = &mut high {
            let now: Vec<usize> = (0..all.len())
                .filter(|&i| real[i].solid() && is_stopped(i) && !known_high[i])
                .collect();
            for &j in &now {
                known_high[j] = true;
                if h.is(j) {
                    above.push((j, h.solid(j, h.pose(j, &cur))));
                }
            }
            for (i, j) in h.advance((to, units), (&mut stopped, &now), &lets_pass, &mut cur) {
                hit[i] = Some(j);
            }
        }
        // quem anda neste subpasso, e até onde, se ninguém mais parar antes
        let active: Vec<(usize, &Order)> = moving
            .iter()
            .filter(|(i, _, _)| !is_stopped(*i))
            .map(|(i, o, _)| (*i, *o))
            .collect();
        let mut fixed: Vec<Option<(i64, bool)>> = vec![None; all.len()];
        // o limite pelas peças paradas não depende de ninguém mais: uma vez só
        let mut blocked: Vec<Option<i64>> = vec![None; all.len()];
        let mut barrier: Vec<Option<usize>> = vec![None; all.len()];
        for &(i, _) in &active {
            let (body, Some(track)) = (&all[i], tracks[i].as_ref()) else {
                continue;
            };
            let from = progress[i];
            if !body.solid() {
                continue;
            }
            // a peça parada como eixo com espessura (o diâmetro), com `cm` de folga de cada lado
            let bar = |j: usize, cm: i32| Wall {
                a: snapshot[j],
                b: snapshot[j],
                thickness: 2 * (all[j].radius + cm),
                base: i32::MIN,
                top: i32::MAX,
                door: false,
            };
            // só as que pararam agora perto do resto do caminho (a caixa dele com os dois raios e a folga em volta), e
            // as coladas, que podem ter deixado de ser
            let mut check = std::mem::take(&mut glued[i]);
            if !fresh.is_empty() {
                let (x0, x1, y0, y1) = track.rest_box(from, units);
                check.extend(fresh.iter().copied().filter(|&j| {
                    let pad = i64::from(body.radius) + i64::from(all[j].radius) + 2;
                    let within = |v: i32, lo: i32, hi: i32| {
                        (i64::from(lo) - pad..=i64::from(hi) + pad).contains(&i64::from(v))
                    };
                    j != i
                        && !lets_pass(i, j)
                        && within(snapshot[j].x(), x0, x1)
                        && within(snapshot[j].y(), y0, y1)
                }));
            }
            for j in check {
                // a colada: a menos de 1 cm de encostar no começo do subpasso
                if !track.span_free(body.radius, (from, from), units, &[bar(j, 1)]) {
                    glued[i].push(j);
                    continue;
                }
                let Some(hi) = track.first_hit(body.radius, from, units, bar(j, 1)) else {
                    continue;
                };
                let lo = track.last_clear(body.radius, (from, hi), units, bar(j, 2));
                ahead[i] = Some(match ahead[i] {
                    Some(a) if a.hi < hi => a,
                    Some(a) if a.hi == hi => Ahead {
                        hi,
                        lo: a.lo.min(lo),
                        by: a.by.min(j),
                    },
                    _ => Ahead { hi, lo, by: j },
                });
            }
            // a que não está colada barra com 1 cm de folga, pela conta exata: a parada fica no último instante a
            // 2 cm ou mais de encostar na que barra, que pode vir subpassos antes do contato
            let mut stop = ahead[i].filter(|a| a.lo <= to).map(|a| (a.lo, a.by));
            // a colada barra a posição arredondada: a peça para no instante anterior ao primeiro em que o ponto
            // inteiro a invadiria. Assim ela pode se afastar, e nunca termina sobre a colada
            // quem está no alto também: barra quando o corpo dele chega à altura do dela
            let high_up = high
                .as_ref()
                .filter(|_| above.iter().any(|a| !lets_pass(i, a.0)));
            if !glued[i].is_empty() || high_up.is_some() {
                let top = stop.map_or(to, |s| s.0);
                // o ponto inteiro muda poucas vezes no subpasso: só confere quando ele muda
                let mut u = from;
                while let Some(next) = track.next_point(u, top, units) {
                    let me = shape(body, track.at(next, units));
                    let over = glued[i].iter().find(|&&j| {
                        matches!((me, shape(&all[j], snapshot[j])), (Some(x), Some(y)) if x.overlaps(y))
                    });
                    let under = || {
                        let at = track.at(next, units);
                        let me = high_up?.solid(i, Pose { at, hold: None });
                        let bars = |a: &&(usize, Solid)| !lets_pass(i, a.0) && me.meets(&a.1);
                        above.iter().find(bars).map(|a| &a.0)
                    };
                    if let Some(&j) = over.or_else(under) {
                        stop = Some((next - 1, j));
                        break;
                    }
                    u = next;
                }
            }
            if let Some((lo, by)) = stop {
                blocked[i] = Some(lo);
                barrier[i] = Some(by);
            }
        }
        // quem chega primeiro ao alvo para primeiro; as outras passam a ver essa parada
        loop {
            let mut candidates: Vec<(i64, usize)> = Vec::new();
            for &(i, order) in &active {
                if fixed[i].is_some() {
                    continue;
                }
                let (body, Some(track)) = (&all[i], tracks[i].as_ref()) else {
                    continue;
                };
                let from = progress[i];
                let mut when = blocked[i];
                if let Some((target, dist)) = stop_distance(order, body)
                    && let Some(ti) = index(target)
                {
                    let (tb, tpos) = (&all[ti], snapshot[ti]);
                    let moving_target = tracks[ti].as_ref().filter(|_| !is_stopped(ti));
                    // o alvo que anda por trechos: de ponto inteiro em ponto inteiro, até onde ele para neste subpasso
                    let climbing = high.as_ref().and_then(|h| Some((h.walks[ti]?, h.at[ti])));
                    let climbing = climbing.filter(|_| !is_stopped(ti));
                    let walked = |u: i64| {
                        climbing.map_or(tpos, |(w, end)| {
                            w.stops[High::stop_at(w, u, units).min(end)].pose.at
                        })
                    };
                    let cap_u = fixed[ti].map(|f| f.0);
                    let capped = |u: i64| cap_u.map_or(u, |c| u.min(c));
                    let target_at = |u: i64| {
                        moving_target.map_or_else(|| walked(u), |t| t.at(capped(u), units))
                    };
                    let whole = |p: Point| (i128::from(p.x()) * SUB_CM, i128::from(p.y()) * SUB_CM);
                    let target_fine = |u: i64| {
                        moving_target.map_or_else(|| whole(walked(u)), |t| t.fine(capped(u), units))
                    };
                    let target_next = |u: i64| match climbing {
                        Some((w, end)) => {
                            let k = High::stop_at(w, u, units);
                            (k < end)
                                .then(|| High::when(w, k + 1, units))
                                .filter(|&v| v <= to)
                        }
                        None => moving_target.and_then(|t| t.next_point(u, to, units)),
                    };
                    let mut tk = Vec::new();
                    if let Some(t) = moving_target {
                        kinks(t, units, from, to, &mut tk);
                    }
                    if let Some((w, end)) = climbing {
                        let first = High::stop_at(w, from, units) + 1;
                        let turns = (first..=end).map(|k| High::when(w, k, units));
                        tk.extend(turns.flat_map(|u| [u - 1, u]));
                    }
                    if let Some(c) = cap_u {
                        // Pendente de teste: o alvo que para no meio do subpasso dobra o caminho relativo
                        // ali; nenhum caso em 120 mil cenários de busca dependeu deste corte.
                        tk.push(c);
                    }
                    let me = Mover { body, track };
                    let target = Target {
                        body: tb,
                        at: &target_at,
                        fine: &target_fine,
                        kinks: &tk,
                        next: &target_next,
                    };
                    if let Some(u) = first_contact(
                        &me,
                        &target,
                        (dist, &|a, b| clear(ids[i], a, b)),
                        (from, to, units),
                    ) {
                        when = Some(when.map_or(u, |w| w.min(u)));
                    }
                }
                if let Some(u) = when {
                    candidates.push((u, i));
                }
            }
            let Some(first) = candidates.iter().map(|c| c.0).min() else {
                break;
            };
            for (u, i) in candidates {
                if u == first {
                    fixed[i] = Some((u, true));
                }
            }
        }
        for &(i, _) in &active {
            let (reached, stops) = fixed[i].unwrap_or((to, false));
            let Some(track) = tracks[i].as_ref() else {
                continue;
            };
            progress[i] = reached;
            cur[i] = track.at(reached, units);
            // parou na peça parada (e não antes, no alvo): anota quem barrou
            if stops && blocked[i] == Some(reached) {
                hit[i] = barrier[i];
            }
            // chegou ao fim do trajeto (destino ou teto): também fica parada
            let done = track.at(reached, units) == track.at_cost(track.cap)
                && (track.legs.len() <= 1
                    || track.leg_at(track.spent_at(reached, units)) == track.leg_at(track.cap));
            // parou no meio do caminho: o fim do trajeto já é um ponto inteiro livre dos muros, e este pode não ser
            if stops && !done {
                let back = track.last_free(
                    (all[i].pass_radius(), all[i].steps()),
                    field,
                    u64::try_from(reached).unwrap_or(0),
                    &|u| track.spent_at(i64::try_from(u).unwrap_or(0), units),
                    &mut |_| true,
                );
                progress[i] = i64::try_from(back).unwrap_or(reached);
                cur[i] = track.at(progress[i], units);
            }
            if stops || done {
                stopped[i] = true;
            }
        }
    }
    // o gasto final de cada uma; quem saltou e foi parado antes do pouso fica na beira
    let mut spent: Vec<u64> = tracks
        .iter()
        .zip(&progress)
        .map(|(t, &u)| {
            t.as_ref().map_or(0, |t| {
                let s = t.spent_at(u, units);
                match t.jump {
                    Some(j) if s < t.cap => s.min(j.pre),
                    _ => s,
                }
            })
        })
        .collect();
    for (i, t) in tracks.iter().enumerate() {
        if let Some(t) = t.as_ref().filter(|t| t.jump.is_some()) {
            cur[i] = t.at_cost(spent[i]);
        }
    }
    let mut pushes = step_back(&all, field, &tracks, &mut spent, &mut cur);
    // o caminho que cada uma andou, para o recuo do assentamento ser pelo próprio caminho
    let mut trails: Vec<Trail> = tracks
        .iter()
        .zip(&spent)
        .zip(&cur)
        .map(|((t, &s), &at)| {
            t.as_ref().map_or_else(
                || Trail::new(vec![at]),
                |t| Trail {
                    astride: t.astride.clone(),
                    ..Trail::new(t.walked_path(s))
                },
            )
        })
        .collect();
    let stood = cur.clone();
    pushes.extend(settle(&all, field, &mut trails, &mut cur));
    if let Some(h) = &mut high {
        h.settle(&all, &mut trails, &mut cur, &mut pushes);
    }
    let climbs = high.as_ref().map(|h| h.climbed(&ids)).unwrap_or_default();
    let mut drops = BTreeMap::new();
    if let Some(ground) = field.ground {
        for (i, t) in tracks.iter().enumerate() {
            let Some((t, j)) = t.as_ref().and_then(|t| Some((t, t.jump?))) else {
                continue;
            };
            let (at, steps) = (cur[i], all[i].steps());
            // embaixo é abaixo da beira, onde se chega andando do pouso, ou mais do que se desce andando
            let below = |q: Point| {
                let down = ground.fall_height(j.foot, q);
                down > steps.down || (down > 0 && ground.check_climb(steps, &[j.land, q]).is_ok())
            };
            let fell = if trails[i].back {
                // quem voltou sem ter chegado ao pouso não saltou, e fica sem queda
                trails[i].fall.filter(|_| spent[i] >= t.cap)
            } else {
                // quem parou à altura da beira e foi posto embaixo cai da mesma altura de quem pousou e terminou no mesmo
                // lugar: outra diria ao grupo quem o barrou (ADR 0018). Quem parou mais abaixo, ainda na rampa, não: a
                // altura do pouso seria maior que a descida dele
                let foot = i64::from(ground.floor_at(stood[i]));
                let left = spent[i] >= t.cap
                    || ((foot - i64::from(j.foot)).abs() <= EDGE_SLACK_CM
                        && ground.check_climb(steps, &[stood[i], at]).is_err());
                // a queda acontece no pouso; o empurrão do assentamento vem depois, e não muda a altura
                (left && below(at)).then(|| ground.fall_height(j.foot, j.land))
            };
            if let Some(height) = fell {
                let drop = JumpDown {
                    segment: j.segment,
                    edge: j.edge,
                    land: at,
                    height,
                };
                drops.insert(ids[i], drop);
            }
        }
    }
    let mut paths = BTreeMap::new();
    for (i, t) in tracks.iter().enumerate() {
        if let Some(t) = t.as_ref().filter(|t| t.reach() <= PATH_POINTS_MAX) {
            let taken = |q: Point| !on_spot(&all, &cur, i, q).is_empty();
            let path = t.timed(&trails[i], trails[i].told(&taken), spent[i]);
            if path.len() > 1 {
                paths.insert(ids[i], path);
            }
        }
    }
    let hits = hit
        .iter()
        .enumerate()
        .filter_map(|(i, j)| Some((*ids.get(i)?, *ids.get((*j)?)?)))
        .collect();
    let id = |i: usize| ids.get(i).copied();
    let pushes = pushes
        .into_iter()
        .filter_map(|(i, by)| Some((id(i)?, by.into_iter().filter_map(id).collect())))
        .collect();
    let positions = ids.into_iter().zip(cur).collect();
    TickOutcome {
        positions,
        drops,
        hits,
        pushes,
        walled,
        paths,
        climbs,
    }
}

/// Ninguém termina o movimento sobre uma aliada (o livro, Atravessar o espaço de outra criatura): quem parou sobre
/// uma do mesmo lado que não andou recua pelo próprio caminho até o último ponto a 2 cm ou mais de encostar nas
/// aliadas de pé que não andaram. As que andaram ficam para o assentamento. Quem saltou e recua fica na beira ou
/// antes dela.
///
/// A inimiga não entra na conta: o caminho até a parada já não invade nenhuma, e a que ficou rente, sem barrar, não
/// pode mudar onde a peça para (o grupo pode não a ver).
///
/// Devolve, de cada lugar que a peça deixou, as aliadas que a tiraram dele.
fn step_back(
    all: &[Body],
    field: Field<'_>,
    tracks: &[Option<Track>],
    spent: &mut [u64],
    cur: &mut [Point],
) -> Vec<(usize, Vec<usize>)> {
    // quem recua até o começo não passa a contar como parada
    let halted: Vec<bool> = all.iter().zip(&*cur).map(|(b, &q)| q == b.pos).collect();
    let mut left = Vec::new();
    for (i, me) in all.iter().enumerate() {
        let (Some(track), false) = (tracks[i].as_ref(), cur[i] == me.pos || !me.solid()) else {
            continue;
        };
        let end = cur[i];
        // só as perto do que ela andou
        let mut way: Vec<Point> = track.points.clone();
        way.truncate(track.leg_at(spent[i]) + 2);
        way.push(end);
        let mut still = beside(all, cur, i, &way, 2);
        still.retain(|&j| all[j].side == me.side && halted[j]);
        // as aliadas paradas que a peça invade em `q`; fora do fim, contam as que ficam a menos de 2 cm de encostar
        let near = |q: Point| -> Vec<usize> {
            let cm = if q == end { 0 } else { 2 };
            let close = |j: usize| {
                let x = i64::from(q.x()) - i64::from(cur[j].x());
                let y = i64::from(q.y()) - i64::from(cur[j].y());
                let reach = i64::from(me.radius) + i64::from(all[j].radius) + cm;
                x * x + y * y < reach * reach
            };
            still.iter().copied().filter(|&j| close(j)).collect()
        };
        let over = near(end);
        if over.is_empty() {
            continue;
        }
        left.push((i, over));
        let top = track.jump.map_or(spent[i], |j| spent[i].min(j.pre));
        spent[i] = track.last_free((me.radius, me.steps()), field, top, &|s| s, &mut |q| {
            let by = near(q);
            let free = by.is_empty();
            if !free && left.last().is_none_or(|(_, last)| *last != by) {
                left.push((i, by));
            }
            free
        });
        cur[i] = track.at_cost(spent[i]);
    }
    left
}

/// Duas peças de pé terminam uma sobre a outra: aplica o caso 3 (mesmo destino). Os pares são vistos em ordem
/// de número, de novo e de novo, até nenhum par se invadir; com três ou mais no mesmo lugar, a ordem dos números
/// decide quem é resolvido antes. Quando uma volta não muda mais nada (ou depois de [`SETTLE_ROUNDS`] voltas), quem ainda
/// invade alguém volta ao começo do Tick. As peças vão por posição na lista, na ordem dos números. Devolve quem mudou o
/// lugar de quem ([`TickOutcome::pushes`]).
fn settle(
    all: &[Body],
    field: Field<'_>,
    trails: &mut [Trail],
    cur: &mut [Point],
) -> Vec<(usize, Vec<usize>)> {
    let n = all.len();
    let mut pushes = Vec::new();
    let moved = |cur: &[Point], i: usize| cur[i] != all[i].pos;
    for _ in 0..SETTLE_ROUNDS {
        let before = cur.to_vec();
        for a in 0..n {
            for b in a + 1..n {
                if !moved(cur, a) && !moved(cur, b) {
                    continue;
                }
                if !overlapping(all, cur, a, b) {
                    continue;
                }
                let (ba, bb) = (&all[a], &all[b]);
                let was = (cur[a], cur[b]);
                // quem fica com o lugar: entre aliados, quem não andou ou o de menor número; entre inimigos, a
                // maior FAH
                let winner = if ba.side == bb.side {
                    Some(if moved(cur, a) && !moved(cur, b) {
                        b
                    } else {
                        a
                    })
                } else {
                    match ba.overhead_lift.cmp(&bb.overhead_lift) {
                        Ordering::Greater => Some(a),
                        Ordering::Less => Some(b),
                        Ordering::Equal => None,
                    }
                };
                match winner.map(|w| (w, if w == a { b } else { a })) {
                    Some((winner, loser)) if moved(cur, loser) || !moved(cur, winner) => {
                        for by in displace(all, (winner, loser), field, trails, cur) {
                            pushes.push((loser, by));
                        }
                    }
                    // FAH igual: nenhuma fica com o lugar, e cada uma cede metade
                    None if moved(cur, a) && moved(cur, b) => {
                        let (parted, taken) = part(all, (a, b), field, trails, cur);
                        for by in taken {
                            pushes.push((a, by.clone()));
                            pushes.push((b, by));
                        }
                        if !parted {
                            back_off_pair(all, field, trails, (a, b), cur);
                        }
                    }
                    // quem perdeu estava parado: quem chegou não fica, volta pelo próprio caminho
                    _ => back_off_pair(all, field, trails, (a, b), cur),
                }
                if cur[a] != was.0 {
                    pushes.push((a, vec![b]));
                }
                if cur[b] != was.1 {
                    pushes.push((b, vec![a]));
                }
            }
        }
        if *cur == *before {
            break; // nenhuma volta mexe mais em ninguém
        }
    }
    // o que cada uma fez, andando, posta de lado e recuando, não atravessa muro
    // (o centro não chega ao muro; a folga de 1 cm não vale no trecho até a vencedora, que pode passar rente à ponta de um)
    debug_assert!(
        trails.iter().zip(all).zip(cur.iter()).all(|((t, b), q)| {
            let crosses = |(k, w): (usize, &[Point])| {
                let walls = t.walls(k, field.walls);
                walls.iter().any(|wall| {
                    let d2 = dist2_segment_segment(w[0], w[1], wall.a, wall.b);
                    b.radius > 0 && d2.cmp_int(0) == Ordering::Equal
                }) || check_path(0, w, &walls, &[], &[]).is_err()
            };
            // o enxame passa por cima do muro baixo, e o assentamento não o toca
            b.swarm.is_some()
                || t.points.last() == Some(q)
                    && !t
                        .points
                        .windows(2)
                        .enumerate()
                        .any(|w| w.1[0] != w.1[1] && crosses(w))
        }),
        "{trails:?}"
    );
    send_back(all, trails, cur, &mut pushes);
    pushes
}

/// Se as duas peças se invadem onde estão e se barram ([`Body::solid`]): quem está de pé pode terminar sobre a caída, e o
/// enxame, sobre qualquer uma.
fn overlapping(all: &[Body], cur: &[Point], a: usize, b: usize) -> bool {
    let (ba, bb) = (&all[a], &all[b]);
    if !ba.solid() || !bb.solid() {
        return false;
    }
    let far = |p: i32, q: i32| {
        (i64::from(p) - i64::from(q)).abs() >= i64::from(ba.radius) + i64::from(bb.radius)
    };
    if far(cur[a].x(), cur[b].x()) || far(cur[a].y(), cur[b].y()) {
        return false;
    }
    match (shape(ba, cur[a]), shape(bb, cur[b])) {
        (Some(x), Some(y)) => x.overlaps(y),
        _ => false,
    }
}

/// O que sobrou do assentamento: quem ainda invade alguém volta ao começo do Tick, até ninguém invadir. Dos dois de um
/// par, volta o de menor número que andou, e o par é olhado de novo. Anota em `pushes` quem fez cada uma voltar.
fn send_back(
    all: &[Body],
    trails: &mut [Trail],
    cur: &mut [Point],
    pushes: &mut Vec<(usize, Vec<usize>)>,
) {
    let n = all.len();
    loop {
        let mut back = None;
        'pairs: for a in 0..n {
            for b in a + 1..n {
                if overlapping(all, cur, a, b) {
                    back = [(a, b), (b, a)]
                        .into_iter()
                        .find(|&(i, _)| cur[i] != all[i].pos);
                    if back.is_some() {
                        break 'pairs;
                    }
                }
            }
        }
        let Some((i, by)) = back else {
            return;
        };
        pushes.push((i, vec![by]));
        trails[i].turn_back(all[i].pos);
        cur[i] = all[i].pos;
    }
}

/// O caminho que a peça fez no Tick, do começo até onde ela está: o que andou, e os trechos a que o assentamento a
/// levou. Nenhum trecho atravessa muro, então recuar por ele não a põe do outro lado.
#[derive(Debug, Clone)]
struct Trail {
    points: Vec<Point>,
    /// Quantos dos pontos ela andou; os outros são do assentamento.
    walked: usize,
    /// Quanto ela andou, em milésimos de centímetro.
    millis: u64,
    /// Voltou ao começo do Tick, ou pelo que andou até antes da beira ou do último trecho: o salto, que é sempre no
    /// último trecho, não aconteceu.
    back: bool,
    /// As portas sobre cuja linha a peça começou.
    astride: Astride,
    /// A altura da queda de quem, depois de voltar, foi posta num nível a que só se desce caindo: do chão de onde ela
    /// saiu ao chão a que chegou. O que vem depois não a muda, salvo se a peça torna a subir o que não se sobe andando.
    fall: Option<i32>,
    /// Perdeu o lugar para outra e foi posta ao lado dela, ou cedeu metade dele (FAH igual).
    aside: bool,
}

impl Trail {
    fn new(points: Vec<Point>) -> Self {
        Self {
            walked: points.len(),
            millis: points.windows(2).map(|w| millis(w[0], w[1])).sum(),
            points,
            back: false,
            astride: Astride::default(),
            fall: None,
            aside: false,
        }
    }

    /// O caminho a contar ([`TickOutcome::paths`]): o da peça posta de lado vai direto a onde ela ficou, sem passar pelo
    /// ponto que perdeu, nem pelas últimas dobras de onde ela invadiria (`taken`) quem terminou ali: sai da última que
    /// sobra, ou do começo.
    fn told(&self, taken: &dyn Fn(Point) -> bool) -> Vec<Point> {
        let mut out = self.points.clone();
        if !self.aside {
            return out;
        }
        let end = out.pop();
        // com um muro no meio, ela foi pelo ponto que perdeu
        out.truncate(self.walked.saturating_sub(1).max(1));
        while out.len() > 1 && out.last().is_some_and(|&q| taken(q)) {
            out.pop();
        }
        out.extend(end);
        out
    }

    /// A peça foi posta em `spot`, encostada na vencedora, que está em `winner`. O caminho passa a ir direto do último
    /// ponto do trajeto antes do fim até lá; se um muro barra essa reta, vai por onde a peça foi posta: do lugar em
    /// que ela estava ao centro da vencedora, que ela invadia (nenhum muro cabe entre as duas), e dali ao lugar.
    fn push(&mut self, winner: Point, spot: Point, walls: &[Wall]) {
        self.aside = true;
        let keep = self.walked.saturating_sub(1);
        if let Some(&turn) = self.points.get(..keep).and_then(<[Point]>::last)
            && open_line(turn, spot, &self.walls(keep - 1, walls))
        {
            self.points.truncate(keep);
        } else {
            self.points.push(winner);
        }
        self.points.push(spot);
    }

    /// A peça voltou ao começo do Tick.
    fn turn_back(&mut self, start: Point) {
        *self = Self {
            back: true,
            astride: std::mem::take(&mut self.astride),
            ..Self::new(vec![start])
        };
    }

    /// Os muros que barram a peça no trecho que sai do ponto `leg` do caminho ([`Astride`]).
    fn walls<'w>(&self, leg: usize, walls: &'w [Wall]) -> Cow<'w, [Wall]> {
        self.astride.barring(&self.points[..=leg], walls)
    }

    /// Os que a barram de onde ela está.
    fn walls_here<'w>(&self, walls: &'w [Wall]) -> Cow<'w, [Wall]> {
        self.astride.barring(&self.points, walls)
    }

    /// A peça de altura `height` foi de um ponto a outro de `way` no assentamento: se já tinha voltado, a descida que
    /// não se desce andando é uma queda, e a subida que não se sobe andando a desfaz.
    fn moved(&mut self, way: &[Point], height: i32, ground: Option<&Ground>) {
        let Some(g) = ground.filter(|_| self.back) else {
            return;
        };
        for w in way.windows(2) {
            match g.check_climb(height, w) {
                Err(e) if e.rise > 0 => self.fall = None,
                Err(_) if self.fall.is_none() => {
                    let fall = g.fall_height(g.floor_at(w[0]), w[1]);
                    // a reta que passa por cima de um vão e acaba, do outro lado, numa altura que se desce andando não é
                    // queda; a que fica embaixo da divisa é, mesmo que a peça tenha saído de um chão mais baixo que ela
                    let steps = Steps::from(height);
                    let fell = fall > steps.down || g.jumps_down(steps, w[0], w[1]);
                    self.fall = (fell && fall > 0).then_some(fall);
                }
                _ => {}
            }
        }
    }

    /// A peça de altura `height` recuou até `at`, no trecho que sai do ponto `leg` do caminho.
    fn cut(&mut self, (leg, at): (usize, Point), height: i32, ground: Option<&Ground>) {
        let mut way: Vec<Point> = self.points.iter().skip(leg + 1).rev().copied().collect();
        way.push(at);
        // também quando, no próprio trecho do salto, ela volta para cima da beira
        self.back |= leg + 2 < self.walked
            || ground.is_some_and(|g| {
                way.windows(2)
                    .any(|w| g.check_climb(height, w).is_err_and(|e| e.rise > 0))
            });
        self.moved(&way, height, ground);
        self.points.truncate(leg + 1);
        self.points.push(at);
        self.walked = self.walked.min(self.points.len());
    }
}

/// Se a reta de `a` a `b` não atravessa muro (a de uma peça de 1 cm de raio, o menor).
fn open_line(a: Point, b: Point, walls: &[Wall]) -> bool {
    check_path(1, &[a, b], walls, &[], &[]).is_ok()
}

/// O comprimento da reta de `a` a `b`, em milésimos de centímetro.
fn millis(a: Point, b: Point) -> u64 {
    length_millis(b.x() - a.x(), b.y() - a.y())
}

/// O ponto à fração `u / FINE` do caminho `path`, medida pelo comprimento, arredondado para o lado do começo
/// de cada trecho, e o número do trecho. Numa reta é o mesmo que `lerp(começo, fim, u, FINE)`. Caminho vazio: `None`.
fn along(path: &[Point], u: u64) -> Option<(usize, Point)> {
    let lens: Vec<u64> = path.windows(2).map(|w| millis(w[0], w[1])).collect();
    let total = lens.iter().fold(0_u64, |acc, &l| acc.saturating_add(l));
    let (&first, &last) = (path.first()?, path.last()?);
    if total == 0 {
        return Some((0, first));
    }
    // a posição no caminho, na escala `total · FINE`
    let fine = i128::from(FINE);
    let target = i128::from(total) * i128::from(u);
    let mut before: i128 = 0;
    for (i, (w, &len)) in path.windows(2).zip(&lens).enumerate() {
        let len = i128::from(len);
        if len == 0 {
            continue;
        }
        if target <= (before + len) * fine {
            let (a, b) = (w[0], w[1]);
            let (num, den) = (target - before * fine, len * fine);
            let step = |d: i32| i32::try_from(i128::from(d) * num / den).unwrap_or(0);
            let at = Point::new(a.x() + step(b.x() - a.x()), a.y() + step(b.y() - a.y()));
            return Some((i, at.unwrap_or(a)));
        }
        before += len;
    }
    Some((lens.len().saturating_sub(1), last))
}

/// Recua `a` e `b` juntas, cada uma pelo caminho de onde veio e na mesma fração dele, até a última fração em que
/// não se invadem nem invadem muro. A mesma conta para as duas, sem depender de qual vem primeiro.
fn back_off_pair(
    all: &[Body],
    field: Field<'_>,
    trails: &mut [Trail],
    (a, b): (usize, usize),
    cur: &mut [Point],
) {
    let walls = field.walls;
    let at =
        |i: usize, u: i64| along(&trails[i].points, u.unsigned_abs()).unwrap_or((0, all[i].pos));
    let clear = |u: i64| {
        let (pa, pb) = (at(a, u).1, at(b, u).1);
        matches!((shape(&all[a], pa), shape(&all[b], pb)), (Some(x), Some(y)) if !x.overlaps(y))
    };
    if !clear(0) {
        return; // já começaram uma sobre a outra: não há para onde recuar pelo caminho
    }
    let (mut lo, mut hi) = (0, FINE);
    while hi - lo > 1 {
        let mid = lo + (hi - lo) / 2;
        if clear(mid) {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    // o ponto arredondado do caminho pode ficar a menos de 1 cm dentro de um muro, ou do outro lado de um fino: recua
    // mais, no máximo até o começo
    let dry = |i: usize, u: i64| {
        let (leg, q) = at(i, u);
        let walls = trails[i].walls(leg, walls);
        near_enough(all[i].pos, trails[i].millis, q)
            && check_path(all[i].radius, &[q, q], &walls, &[], &[]).is_ok()
            && open_line(trails[i].points[leg], q, &walls)
    };
    while lo > 0 && !(clear(lo) && dry(a, lo) && dry(b, lo)) {
        lo -= 1;
    }
    let ends = [a, b].map(|i| (i, at(i, lo)));
    for (i, (leg, q)) in ends {
        trails[i].cut((leg, q), all[i].height, field.ground);
        cur[i] = q;
    }
}

/// As 16 direções em que o assentamento procura lugar, por vetores inteiros de comprimento 1000.
const DIRS: [(i64, i64); 16] = [
    (1000, 0),
    (924, 383),
    (707, 707),
    (383, 924),
    (0, 1000),
    (-383, 924),
    (-707, 707),
    (-924, 383),
    (-1000, 0),
    (-924, -383),
    (-707, -707),
    (-383, -924),
    (0, -1000),
    (383, -924),
    (707, -707),
    (924, -383),
];

/// FAH igual: afasta `a` e `b` o mínimo de onde chegaram, metade cada uma, até ficarem encostadas. Tenta primeiro a reta
/// entre as duas (a dos começos do Tick, se chegaram ao mesmo ponto), e depois as 16 direções, da que mais aponta para lá
/// à que menos aponta. Cada uma vai do ponto em que chegou ao lugar com o corpo inteiro, sem muro nem subida que a barre.
/// Devolve se achou lugar para as duas e, de cada par de lugares recusado só por causa de outras peças, quem os ocupava.
fn part(
    all: &[Body],
    (a, b): (usize, usize),
    field: Field<'_>,
    trails: &mut [Trail],
    cur: &mut [Point],
) -> (bool, Vec<Vec<usize>>) {
    // pelo começo do Tick, e não pelo número: trocar os números das duas não muda nada
    let order = |i: usize| (all[i].pos.x(), all[i].pos.y());
    let (a, b) = if order(a) <= order(b) { (a, b) } else { (b, a) };
    let (pa, pb) = (cur[a], cur[b]);
    let apart = |p: Point, q: Point| (i64::from(p.x() - q.x()), i64::from(p.y() - q.y()));
    let starts = apart(all[a].pos, all[b].pos);
    let line = if pa == pb { starts } else { apart(pa, pb) };
    let dot = |(x, y): (i64, i64), d: (i64, i64)| x * d.0 + y * d.1;
    let mut dirs = DIRS;
    dirs.sort_by_key(|&d| Reverse((dot(line, d), dot(starts, d))));
    let exact = if pa == pb {
        millis(all[a].pos, all[b].pos)
    } else {
        millis(pa, pb)
    };
    let exact = i64::try_from(exact).unwrap_or(i64::MAX).max(1);
    let tries = std::iter::once(((line.0 * 1000, line.1 * 1000), exact))
        .chain(dirs.into_iter().map(|d| (d, 1000)));
    let gap = i64::from(all[a].radius) + i64::from(all[b].radius) + 1;
    // do meio entre as duas, metade da distância para o lado de `d`, arredondado para longe do meio
    let half = |p: i32, q: i32, d: i64, len: i64| {
        let (num, den) = ((i64::from(p) + i64::from(q)) * len + gap * d, 2 * len);
        let low = num.div_euclid(den);
        i32::try_from(if d > 0 && num.rem_euclid(den) > 0 {
            low + 1
        } else {
            low
        })
        .ok()
    };
    let mut taken = Vec::new();
    for ((dx, dy), len) in tries {
        let spot = |sign: i64| {
            let x = half(pa.x(), pb.x(), sign * dx, len)?;
            Point::new(x, half(pa.y(), pb.y(), sign * dy, len)?).ok()
        };
        let (Some(qa), Some(qb)) = (spot(1), spot(-1)) else {
            continue;
        };
        let fits = |i: usize, from: Point, q: Point| {
            let walls = trails[i].walls_here(field.walls);
            near_enough(all[i].pos, trails[i].millis, q)
                && check_path(all[i].radius, &[from, q], &walls, &[], &[]).is_ok()
                && field
                    .ground
                    .is_none_or(|g| g.check_climb(all[i].height, &[from, q]).is_ok())
        };
        if !fits(a, pa, qa) || !fits(b, pb, qb) {
            continue;
        }
        let mut there = on_spot(all, cur, a, qa);
        there.extend(on_spot(all, cur, b, qb));
        there.retain(|&i| i != a && i != b);
        if there.is_empty() {
            for (i, q) in [(a, qa), (b, qb)] {
                trails[i].points.push(q);
                trails[i].aside = true;
                cur[i] = q;
            }
            return (true, taken);
        }
        taken.push(there);
    }
    (false, taken)
}

/// Põe `loser` no lugar livre mais perto de onde ele chegou, encostado em `winner`, entre 16 direções. A reta do centro de
/// `winner` até o lugar não cruza muro nem porta fechada: a peça não troca de lado. O lugar a que o corpo dela não passa
/// inteiro, do outro lado de uma fresta, só vale se não houver outro. O lugar a mais de 1 m além do que ela andou não vale
/// ([`near_enough`]). Sem lugar livre em volta, a peça recua pelo próprio caminho ([`retreat`]), no máximo até o começo
/// do Tick. Devolve, de cada lugar recusado só por causa de outras peças, quem o ocupava.
fn displace(
    all: &[Body],
    (winner, loser): (usize, usize),
    field: Field<'_>,
    trails: &mut [Trail],
    cur: &mut [Point],
) -> Vec<Vec<usize>> {
    let mut taken = Vec::new();
    let (w, l) = (&all[winner], &all[loser]);
    let (wp, from) = (cur[winner], cur[loser]);
    let gap = i64::from(w.radius) + i64::from(l.radius) + 1;
    // gap / 1000 · d, arredondado para longe do vencedor
    let off = |c: i32, d: i64| {
        let v = gap * d;
        let far = if v >= 0 { v + 999 } else { v - 999 } / 1000;
        i32::try_from(i64::from(c) + far).ok()
    };
    // a mais perto de onde a peça chegou primeiro: a direção que mais aponta para lá. Se ela chegou bem no centro de
    // `winner`, as 16 empatam, e vale o lado do começo do Tick
    let mut dirs = DIRS;
    dirs.sort_by_key(|&d| Reverse((toward(wp, from, d), toward(wp, l.pos, d))));
    let spots: Vec<Point> = dirs
        .iter()
        .filter_map(|&(dx, dy)| Point::new(off(wp.x(), dx)?, off(wp.y(), dy)?).ok())
        .collect();
    let open = |a: Point, b: Point, radius: i32, walls: &[Wall]| {
        check_path(radius, &[a, b], walls, &[], &[]).is_ok()
    };
    // a perdedora sai da linha em que está; o lugar continua do lado da vencedora de todo muro
    let own = trails[loser].walls_here(field.walls);
    // a vencedora sobre a linha de uma porta que barra a perdedora pode ter o centro do outro lado, e os lugares dali não
    // servem: a perdedora só vai aonde chega em reta de onde está
    let across = own.iter().any(|d| d.door && on_line(w.radius, wp, d));
    let close = beside(all, cur, loser, &spots, 0);
    let there_at = |spot: Point| -> Vec<usize> {
        let close = close.iter().copied();
        close
            .filter(|&j| meets(all, cur, (loser, j), spot))
            .collect()
    };
    // os do outro lado de uma fresta, para depois
    let mut narrow = Vec::new();
    let mut found = None;
    for (k, &spot) in spots.iter().enumerate() {
        let fits = near_enough(l.pos, trails[loser].millis, spot)
            && open(spot, spot, l.radius, &own)
            && open(wp, spot, 1, field.walls)
            && field
                .ground
                .is_none_or(|g| g.check_climb(l.height, &[wp, spot]).is_ok());
        if !fits {
            continue;
        }
        if !open(from, spot, l.radius, &own) {
            if !across {
                narrow.push(k);
            }
            continue;
        }
        let there = there_at(spot);
        if there.is_empty() {
            found = Some(spot);
            break;
        }
        taken.push(there);
    }
    if found.is_none() {
        for k in narrow {
            let there = there_at(spots[k]);
            if there.is_empty() {
                found = Some(spots[k]);
                break;
            }
            taken.push(there);
        }
    }
    if let Some(spot) = found {
        trails[loser].push(wp, spot, field.walls);
        trails[loser].moved(&[from, spot], l.height, field.ground);
        cur[loser] = spot;
    } else {
        retreat(all, (loser, &|_| false), field, trails, cur, &mut taken);
    }
    taken
}

/// Quanto o desvio pode passar do que a peça andou no Tick, em milésimos de centímetro: 1 m.
const BEYOND: u64 = 100_000;

/// Se o lugar `q` serve a quem começou o Tick em `start` e andou `walked` milésimos: em linha reta do começo, no máximo
/// 1 m além do que ela andou ([`BEYOND`]).
fn near_enough(start: Point, walked: u64, q: Point) -> bool {
    millis(start, q) <= walked + BEYOND
}

/// Quanto a direção `d`, a partir de `o`, aponta para `q` (o produto escalar).
fn toward(o: Point, q: Point, d: (i64, i64)) -> i64 {
    (i64::from(q.x()) - i64::from(o.x())) * d.0 + (i64::from(q.y()) - i64::from(o.y())) * d.1
}

/// As peças que barram e que `i` invadiria parada em `q`.
fn on_spot(all: &[Body], cur: &[Point], i: usize, q: Point) -> Vec<usize> {
    let mut there = beside(all, cur, i, &[q], 0);
    there.retain(|&j| meets(all, cur, (i, j), q));
    there
}

/// Se a peça `i`, parada em `q`, invadiria a `j`.
fn meets(all: &[Body], cur: &[Point], (i, j): (usize, usize), q: Point) -> bool {
    let gap = i64::from(all[i].radius) + i64::from(all[j].radius);
    dist2(cur[j], q) < gap * gap
}

/// As outras peças que barram e que `i` pode invadir, com `slack` cm de folga, em algum lugar da caixa dos pontos `way`. Nenhuma das de
/// fora conta em lugar nenhum dela: é para não olhar todas a cada centímetro.
fn beside(all: &[Body], cur: &[Point], i: usize, way: &[Point], slack: i32) -> Vec<usize> {
    let Some((x0, x1, y0, y1)) = bounds(way) else {
        return Vec::new();
    };
    let near = |&j: &usize| {
        let gap = i64::from(all[i].radius) + i64::from(all[j].radius) + i64::from(slack);
        let (x, y) = (i64::from(cur[j].x()), i64::from(cur[j].y()));
        x > x0 - gap && x < x1 + gap && y > y0 - gap && y < y1 + gap && j != i && all[j].solid()
    };
    (0..all.len()).filter(near).collect()
}

/// Recua a peça `i` pelo caminho que ela fez no Tick, de centímetro em centímetro, até o primeiro ponto livre de muro e de
/// peça, a no máximo 1 m além do que ela andou ([`near_enough`]). O começo do Tick sempre serve. Junta a `taken`
/// quem ocupava cada ponto recusado só por causa de peças. `under` recusa o ponto pelo que não é do chão.
fn retreat(
    all: &[Body],
    (i, under): (usize, &dyn Fn(Point) -> bool),
    field: Field<'_>,
    trails: &mut [Trail],
    cur: &mut [Point],
    taken: &mut Vec<Vec<usize>>,
) {
    let walls = field.walls;
    let points = trails[i].points.clone();
    for (leg, w) in points.windows(2).enumerate().rev() {
        let (a, b) = (w[0], w[1]);
        let steps = (b.x() - a.x()).abs().max((b.y() - a.y()).abs());
        let walls = trails[i].walls(leg, walls);
        let close = beside(all, cur, i, w, 0);
        for j in (0..steps).rev() {
            let q = lerp(
                a,
                b,
                u64::from(j.unsigned_abs()),
                u64::from(steps.unsigned_abs()),
            );
            let there = close.iter().copied();
            let there: Vec<usize> = there.filter(|&k| meets(all, cur, (i, k), q)).collect();
            if taken.last() == Some(&there) {
                continue;
            }
            // o centro da vencedora, por onde o caminho passa se um muro barra a reta, pode estar além do limite
            let dry = near_enough(all[i].pos, trails[i].millis, q)
                && check_path(all[i].radius, &[q, q], &walls, &[], &[]).is_ok()
                && open_line(a, q, &walls);
            if !dry {
                continue;
            }
            if there.is_empty() && under(q) {
                continue;
            }
            if there.is_empty() {
                trails[i].cut((leg, q), all[i].height, field.ground);
                cur[i] = q;
                return;
            }
            taken.push(there);
        }
    }
    trails[i].turn_back(all[i].pos);
    cur[i] = all[i].pos;
}

#[cfg(test)]
mod tests {
    use super::{BTreeMap, Order};
    use super::{
        Body, Field, Ground, Point, Support, Track, Trail, Wall, back_off_pair, check_path,
        displace, near_enough, open_line, part, passed_points, resolve_tick_full, retreat,
        send_back, settle,
    };
    use crate::ground::{GroundLevel, Slope};
    use proptest::prelude::*;

    #[allow(clippy::panic)]
    fn p(x: i32, y: i32) -> Point {
        Point::new(x, y).unwrap_or_else(|_| panic!("ponto"))
    }

    #[allow(clippy::panic)]
    fn wall(a: Point, b: Point) -> Wall {
        Wall::new(a, b, 0).unwrap_or_else(|_| panic!("muro"))
    }

    // a queda de quem tinha voltado: conta do chão de onde a peça foi posta, uma vez só; andar embaixo, ou ser posta
    // mais abaixo ainda, não a muda; tornar a subir o que não se sobe andando a desfaz, e voltar ao começo também
    #[test]
    fn who_went_back_falls_once() {
        let level = |x0: i32, x1: i32, z: i32| {
            let poly = vec![p(x0, 0), p(x1, 0), p(x1, 100), p(x0, 100)];
            GroundLevel::new(poly, Slope::Flat(z))
        };
        // de x 0 a 100, 700 cm; até 200, 640; até 300, 300; até 400, 0; até 500, 700
        let g = Ground::new(vec![
            level(0, 100, 700),
            level(100, 200, 640),
            level(200, 300, 300),
            level(400, 500, 700),
        ]);
        let at = |x: i32| p(x, 50);
        let fall = |xs: &[i32]| {
            let mut t = Trail::new(vec![at(-90), at(50)]);
            t.back = true;
            let way: Vec<Point> = xs.iter().map(|&x| at(x)).collect();
            t.moved(&way, 170, Some(&g));
            t.fall
        };
        assert_eq!(fall(&[50, 150]), None);
        assert_eq!(fall(&[50, 250]), Some(400));
        assert_eq!(fall(&[150, 250, 280, 350]), Some(340));
        // conta do lugar de onde caiu, e não de onde começou a ser empurrada
        assert_eq!(fall(&[50, 150, 250]), Some(340));
        // a reta passa por cima de um vão e chega à mesma altura
        assert_eq!(fall(&[50, 450]), None);
        assert_eq!(fall(&[150, 250, 150]), None);
        assert_eq!(fall(&[150, 250, 150, 350]), Some(640));
        // o vão com o outro lado mais baixo, a uma altura que se desce andando, também não é queda; mais que isso é
        let gap = |far: i32| {
            let g = Ground::new(vec![level(0, 100, 700), level(200, 300, far)]);
            let mut t = Trail::new(vec![at(-90), at(50)]);
            t.back = true;
            t.moved(&[at(50), at(250)], 170, Some(&g));
            t.fall
        };
        assert_eq!((gap(500), gap(499)), (None, Some(201)));
        // de um chão mais baixo que a divisa: a reta sobe a rampa e cai do alto dela, e conta do chão de onde saiu
        let slope = Slope::Ramp {
            from: p(0, 50),
            z_from: 100,
            to: p(100, 50),
            z_to: 199,
        };
        let poly = vec![p(0, 0), p(100, 0), p(100, 100), p(0, 100)];
        let low = Ground::new(vec![GroundLevel::new(poly, slope)]);
        let fell = |height: i32| {
            let mut t = Trail::new(vec![at(-90), at(50)]);
            t.back = true;
            t.moved(&[at(50), at(250)], height, Some(&low));
            t.fall
        };
        // 1,65 m de altura desce até 194 cm andando
        assert_eq!((fell(170), fell(165)), (None, Some(149)));
        // sobe a rampa e cai do alto dela até a altura de que saiu: não há queda
        let slope = Slope::Ramp {
            from: p(0, 50),
            z_from: 0,
            to: p(300, 50),
            z_to: 210,
        };
        let poly = vec![p(0, 0), p(300, 0), p(300, 100), p(0, 100)];
        let hill = Ground::new(vec![GroundLevel::new(poly, slope)]);
        let over = |x: i32| {
            let mut t = Trail::new(vec![at(-90), at(x)]);
            t.back = true;
            t.moved(&[at(x), at(400)], 170, Some(&hill));
            t.fall
        };
        assert_eq!((over(0), over(10)), (None, Some(7)));
        // sem ter voltado, a queda é a do salto, e não esta
        let mut t = Trail::new(vec![at(-90), at(50)]);
        t.moved(&[at(50), at(250)], 170, Some(&g));
        assert_eq!((t.back, t.fall), (false, None));
        // o recuo dentro do último trecho: abaixo da beira continua embaixo, e acima dela voltou
        let cut = |xs: &[i32], leg: usize, x: i32| {
            let mut t = Trail::new(xs.iter().map(|&x| at(x)).collect());
            t.cut((leg, at(x)), 170, Some(&g));
            t.back
        };
        assert!(!cut(&[0, 150, 250], 1, 220) && cut(&[0, 150, 250], 1, 190));
        // a um trecho anterior voltou, mesmo sem subir; a descida no recuo não é volta
        assert!(cut(&[-90, -50, -10], 0, -60) && !cut(&[350, 150], 0, 250));
        // quem caiu e recua para cima desfaz a queda
        let mut t = Trail::new(vec![at(50), at(250)]);
        (t.back, t.fall) = (true, Some(400));
        t.cut((0, at(60)), 170, Some(&g));
        assert_eq!((t.back, t.fall), (true, None));
    }

    // a volta ao começo, sem voltas de assentamento antes: do par que se invade volta só a de menor número que andou
    #[test]
    fn the_first_that_moved_goes_back() {
        let body = |x: i32| Body {
            pos: p(x, 0),
            radius: 25,
            side: 0,
            standing: true,
            overhead_lift: 0,
            reach: 100,
            height: 170,
            support: Support::Biped,
            swarm: None,
        };
        let all = [body(0), body(200), body(400)];
        let end = |ends: [i32; 3]| {
            let mut cur = ends.map(|x| p(x, 0));
            let mut pushes = Vec::new();
            let mut trails: Vec<Trail> = all
                .iter()
                .zip(&cur)
                .map(|(b, &q)| Trail::new(vec![b.pos, q]))
                .collect();
            send_back(&all, &mut trails, &mut cur, &mut pushes);
            // o caminho de quem volta é só o começo
            for &(i, _) in &pushes {
                assert_eq!(trails[i].points, [all[i].pos]);
            }
            let by: Vec<(usize, usize)> = pushes.iter().map(|(i, q)| (*i, q[0])).collect();
            (cur.map(Point::x), by)
        };
        assert_eq!(end([100, 100, 400]), ([0, 100, 400], vec![(0, 1)]));
        // a que não andou não volta: volta a outra
        assert_eq!(end([0, 30, 400]), ([0, 200, 400], vec![(1, 0)]));
        // a que volta invade a que tomou o lugar dela, que volta também
        assert_eq!(
            end([200, 0, 200]),
            ([0, 200, 400], vec![(0, 2), (1, 0), (2, 1)])
        );
    }

    // o caminho de quem foi posta de lado: a reta direta, se está livre; senão, por onde a peça foi posta
    #[test]
    fn the_trail_goes_around_the_wall() {
        let walked = vec![p(0, 0), p(100, 0), p(100, 100)];
        let (winner, spot) = (p(100, 110), p(60, 110));
        let mut t = Trail::new(walked.clone());
        t.push(winner, spot, &[]);
        assert_eq!(t.points, [p(0, 0), p(100, 0), spot]);
        let mut t = Trail::new(walked);
        t.push(winner, spot, &[wall(p(50, 50), p(90, 50))]);
        assert_eq!(t.points, [p(0, 0), p(100, 0), p(100, 100), winner, spot]);
    }

    // quem recuou esquece o que vinha depois do ponto em que parou, e um empurrão novo parte dali
    #[test]
    fn the_trail_ends_where_the_piece_stopped() {
        let mut t = Trail::new(vec![p(0, 0), p(100, 0), p(100, 100), p(0, 100)]);
        t.cut((0, p(60, 0)), 170, None);
        assert_eq!(t.points, [p(0, 0), p(60, 0)]);
        t.push(p(80, 0), p(80, 40), &[]);
        assert_eq!(t.points, [p(0, 0), p(80, 40)]);
    }

    // o desvio passa do que a peça andou por até 1 m exato, em linha reta do começo do Tick
    #[test]
    fn the_place_may_be_a_meter_past_the_walk() {
        assert!(near_enough(p(0, 0), 0, p(100, 0)));
        assert!(!near_enough(p(0, 0), 0, p(101, 0)));
        assert!(near_enough(p(-30, 0), 50_000, p(120, 0)));
        assert!(!near_enough(p(-30, 0), 50_000, p(121, 0)));
    }

    // a peça 1 perde o lugar para a 0, e a 2 está no primeiro lugar em volta. Com um muro ali, a 1 não caberia nem sem a
    // 2, e a 2 não mudou nada
    #[test]
    fn the_taken_place_must_fit() {
        let body = |x| Body {
            pos: p(x, 0),
            radius: 25,
            side: 0,
            standing: true,
            overhead_lift: 0,
            reach: 0,
            height: 170,
            support: Support::Biped,
            swarm: None,
        };
        let all = [body(0), body(200), body(100)];
        let end = [p(0, 0), p(10, 0), p(100, 0)];
        let taken = |walls: &[Wall]| {
            let mut trails = [0, 1, 2].map(|i: usize| Trail::new(vec![all[i].pos, end[i]]));
            let field = Field {
                walls,
                ..Field::default()
            };
            displace(&all, (0, 1), field, &mut trails, &mut end.clone())
        };
        assert_eq!(taken(&[]), [vec![2]]);
        assert!(taken(&[wall(p(70, -5), p(70, 5))]).is_empty());
    }

    // a vencedora numa caixa, encostada numa fresta de 2 cm por onde só a reta passa: o lugar do outro lado é o único que
    // sobra. A 1 vai para lá; ocupado pela 2, ela não vai, e o resultado diz quem o ocupava
    #[test]
    fn the_place_past_a_slit_is_the_last_one() {
        let body = |x| Body {
            pos: p(x, 0),
            radius: 25,
            side: 0,
            standing: true,
            overhead_lift: 0,
            reach: 0,
            height: 170,
            support: Support::Biped,
            swarm: None,
        };
        let walls = [
            wall(p(0, -35), p(0, -1)),
            wall(p(0, 1), p(0, 35)),
            wall(p(0, 35), p(60, 35)),
            wall(p(60, 35), p(60, -35)),
            wall(p(60, -35), p(0, -35)),
        ];
        let field = Field {
            walls: &walls,
            ..Field::default()
        };
        let end = |third: i32| {
            let all = [body(25), body(30), body(third)];
            let mut trails = all.map(|b| Trail::new(vec![b.pos]));
            let mut cur = all.map(|b| b.pos);
            let taken = displace(&all, (0, 1), field, &mut trails, &mut cur);
            (cur[1], taken)
        };
        assert_eq!(end(400), (p(-26, 0), vec![]));
        assert_eq!(end(-60), (p(30, 0), vec![vec![2]]));
    }

    /// Inimigas de FAH igual, de 25 cm de raio, uma peça por ponto; os lados se alternam.
    fn rivals<const N: usize>(starts: [Point; N]) -> [Body; N] {
        let mut side = 0;
        starts.map(|pos| {
            side += 1;
            Body {
                pos,
                radius: 25,
                side: side % 2,
                standing: true,
                overhead_lift: 0,
                reach: 0,
                height: 170,
                support: Support::Biped,
                swarm: None,
            }
        })
    }

    // as duas chegam ao mesmo ponto, uma de cada lado, e a reta entre os começos não serve: uma terceira a ocupa, ou há ali
    // uma plataforma alta. Vale a direção mais perto dela, e os números das duas não contam
    #[test]
    fn the_even_dispute_tries_the_nearest_way() {
        let (left, right, end) = (p(-300, 0), p(300, 0), p(0, 0));
        let run = |starts: [Point; 3], field: Field<'_>| {
            let all = rivals(starts);
            let mut trails = all.map(|b| Trail::new(vec![b.pos, end]));
            let mut cur = [end, end, starts[2]];
            let (parted, taken) = part(&all, (0, 1), field, &mut trails, &mut cur);
            assert!(parted && trails[0].points == [starts[0], end, cur[0]]);
            (cur[0], cur[1], taken)
        };
        let third = p(62, 0);
        let (l, r, taken) = run([left, right, third], Field::default());
        assert!(r.x() == 10 && l == p(-10, -r.y()), "{l:?} {r:?}");
        assert_eq!(taken, vec![vec![2]; 6]);
        assert_eq!(
            run([right, left, third], Field::default()),
            (r, l, vec![vec![2]; 6])
        );
        let deck = vec![p(20, -900), p(900, -900), p(900, 900), p(20, 900)];
        let ground = Ground::new(vec![GroundLevel::new(deck, Slope::Flat(300))]);
        let field = Field {
            ground: Some(&ground),
            ..Field::default()
        };
        let (l, r, _) = run([left, right, p(0, 800)], field);
        assert!(r.x() == 19 && l == p(-19, -r.y()), "{l:?} {r:?}");
    }

    // a reta entre as duas, (383, 76), fica bem no meio de duas das 16 direções, e uma peça pequena na ponta dela só deixa
    // as duas vizinhas: vale a do lado de onde cada uma veio
    #[test]
    fn the_start_settles_a_tie_between_two_ways() {
        let (pa, pb) = (p(383, 76), p(0, 0));
        let run = |sa: Point, sb: Point| {
            let mut all = rivals([sa, sb, p(583, 116)]);
            for (b, r) in all.iter_mut().zip([200, 200, 1]) {
                b.radius = r;
            }
            let mut trails = [vec![sa, pa], vec![sb, pb], vec![p(583, 116)]].map(Trail::new);
            let mut cur = [pa, pb, p(583, 116)];
            let (parted, taken) = part(&all, (0, 1), Field::default(), &mut trails, &mut cur);
            assert!(parted && taken == [[2]], "{taken:?}");
            (cur[0].x() - cur[1].x(), cur[0].y() - cur[1].y())
        };
        let (_, up) = run(p(0, 700), p(1, -700));
        let (_, down) = run(p(0, -700), p(1, 700));
        assert!((153..=156).contains(&up) && down == 0, "{up} {down}");
    }

    // um muro obrigou o caminho a passar pelo centro da vencedora, a mais de 1 m do que a peça andou, e ela saiu de lá: quem
    // recua por esse trecho não para nele, nem sozinha nem com outra
    #[test]
    fn backing_off_keeps_to_the_limit() {
        let (start, end, winner, spot) = (p(0, 0), p(0, 100), p(0, 260), p(100, 100));
        let piece = |pos, radius| Body {
            pos,
            radius,
            ..rivals([p(0, 0)])[0]
        };
        // andou 100: o limite é 200 do começo, e a vencedora estava a 260
        let walked = || {
            let mut t = Trail::new(vec![start, end]);
            t.points.extend([winner, spot]);
            t
        };
        let all = [piece(start, 25), piece(spot, 108)];
        let mut trails = [walked(), Trail::new(vec![spot])];
        let mut cur = [spot, spot];
        retreat(
            &all,
            (0, &|_| false),
            Field::default(),
            &mut trails,
            &mut cur,
            &mut Vec::new(),
        );
        assert_eq!(cur[0], p(0, 200));
        let all = [piece(start, 25), piece(p(110, 100), 108)];
        let mut trails = [walked(), Trail::new(vec![p(110, 100), spot])];
        let mut cur = [spot, spot];
        back_off_pair(&all, Field::default(), &mut trails, (0, 1), &mut cur);
        assert!(near_enough(start, 100_000, cur[0]), "{cur:?}");
    }

    // FAH igual, mas uma das duas não andou: ela fica, e a que chegou volta pelo próprio caminho
    #[test]
    fn who_did_not_move_does_not_give_half() {
        let all = rivals([p(-200, 0), p(0, 0)]);
        let end = p(-10, 0);
        let mut trails = [Trail::new(vec![all[0].pos, end]), Trail::new(vec![p(0, 0)])];
        let mut cur = [end, p(0, 0)];
        settle(&all, Field::default(), &mut trails, &mut cur);
        assert_eq!(cur[1], p(0, 0));
        assert!((-52..=-50).contains(&cur[0].x()), "{cur:?}");
    }

    // o primeiro ponto livre da volta, arredondado, é (-46, -12), que cabe ali; mas a reta do começo até ele fica a menos
    // de 1 cm do muro: a peça recua mais
    #[test]
    fn the_way_back_checks_its_own_line() {
        let (start, end) = (p(0, 0), p(-56, -15));
        let body = |pos, radius| Body {
            pos,
            radius,
            side: 0,
            standing: true,
            overhead_lift: 0,
            reach: 0,
            height: 170,
            support: Support::Biped,
            swarm: None,
        };
        let all = [body(start, 1), body(end, 9)];
        let back = |walls: &[Wall]| {
            let mut trails = [Trail::new(vec![start, end]), Trail::new(vec![end])];
            let mut cur = [end, end];
            let field = Field {
                walls,
                ..Field::default()
            };
            retreat(
                &all,
                (0, &|_| false),
                field,
                &mut trails,
                &mut cur,
                &mut Vec::new(),
            );
            assert_eq!(trails[0].points, [start, cur[0]]);
            cur[0]
        };
        assert_eq!(back(&[]), p(-46, -12));
        let walls = [wall(p(-19, -4), p(-15, -1))];
        let q = back(&walls);
        assert!(q.x() > -46 && open_line(start, q, &walls), "{q:?}");
    }

    // o ponto exato do recuo passa ao lado do muro, e o arredondado cabe em (-46, -12); mas a reta do começo até ele fica
    // a menos de 1 cm do muro: a peça recua mais
    #[test]
    fn the_step_back_checks_its_own_line() {
        let (start, end) = (p(0, 0), p(-56, -15));
        let walls = [wall(p(-19, -4), p(-15, -1))];
        let body = |pos, radius| Body {
            pos,
            radius,
            side: 0,
            standing: true,
            overhead_lift: 0,
            reach: 0,
            height: 170,
            support: Support::Biped,
            swarm: None,
        };
        let near = p(-46, -12);
        assert!(check_path(1, &[near, near], &walls, &[], &[]).is_ok());
        assert!(open_line(start, end, &walls) && !open_line(start, near, &walls));
        let mut trails = [Trail::new(vec![start, end]), Trail::new(vec![end])];
        let mut cur = [end, end];
        let all = [body(start, 1), body(end, 9)];
        let field = Field {
            walls: &walls,
            ..Field::default()
        };
        back_off_pair(&all, field, &mut trails, (0, 1), &mut cur);
        assert!(
            cur[0] != near && open_line(start, cur[0], &walls),
            "{cur:?}"
        );
        assert_eq!(trails[0].points, [start, cur[0]]);
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(512))]

        // a busca do ponto seguinte dá os mesmos instantes que olhar um a um, com dobras, voltas e terreno difícil
        #[test]
        fn the_next_point_is_the_one_by_one_scan(
            pts in prop::collection::vec((-12_i32..=12, -12_i32..=12), 2..7),
            (mx, my) in (-12_i32..=12, -12_i32..=12),
            speed in 0_i32..=90,
            (from, top) in (0_i64..=600, 0_i64..=600),
        ) {
            const UNITS: i64 = 600;
            let points: Vec<Point> = pts.iter().filter_map(|&(x, y)| Point::new(x, y).ok()).collect();
            let mud = [vec![(mx, my), (mx + 8, my), (mx + 8, my + 8), (mx, my + 8)]
                .into_iter()
                .filter_map(|(x, y)| Point::new(x, y).ok())
                .collect()];
            let field = Field { walls: &[], difficult: &mud, ground: None };
            let track = Track::new(points[0], &points[1..], speed, field, Support::Biped);
            let at = |u: i64| track.at(u, UNITS);
            let slow: Vec<i64> = (from + 1..=top).filter(|&u| at(u) != at(u - 1)).collect();
            let fast: Vec<i64> =
                std::iter::successors(track.next_point(from, top, UNITS), |&u| track.next_point(u, top, UNITS))
                    .collect();
            prop_assert_eq!(fast, slow);
        }
    }

    /// Uma peça de raio 25 em `pos`.
    fn token(pos: Point, side: u32) -> Body {
        Body {
            pos,
            radius: 25,
            side,
            standing: true,
            overhead_lift: 0,
            reach: 100,
            height: 170,
            support: Support::Biped,
            swarm: None,
        }
    }

    /// A peça posta de lado para além do passo dela, já na dobra: a dobra não passou, porque o passo não chegava lá.
    #[test]
    fn the_corner_beyond_the_step_has_not_passed() {
        let walk = |speed| Order::GoAlong {
            path: vec![p(400, 100), p(400, 700)],
            speed,
            jump: false,
        };
        let field = Field {
            walls: &[],
            difficult: &[],
            ground: None,
        };
        let me = token(p(100, 100), 0);
        assert_eq!(passed_points(&me, &walk(250), p(400, 100), field), 0);
        assert_eq!(passed_points(&me, &walk(300), p(400, 100), field), 1);
    }

    /// A porta que barra, de `a` a `b`.
    #[allow(clippy::panic)]
    fn shut(a: Point, b: Point, thickness: i32) -> Wall {
        let wall = Wall::new(a, b, thickness).unwrap_or_else(|_| panic!("porta"));
        Wall { door: true, ..wall }
    }

    /// Onde a peça que sai de `start` pelos pontos de `path` termina o Tick, sozinha.
    fn walk(start: Point, path: &[Point], walls: &[Wall]) -> Point {
        let bodies = BTreeMap::from([(1, token(start, 0))]);
        let path = path.to_vec();
        let order = Order::GoAlong {
            path,
            speed: 2000,
            jump: false,
        };
        let field = Field {
            walls,
            ..Field::default()
        };
        let out = resolve_tick_full(&bodies, &BTreeMap::from([(1, order)]), field);
        out.positions.get(&1).copied().unwrap_or(start)
    }

    // sobre a linha é a menos de raio + metade da espessura do eixo: a que está ali sai para os dois lados, e a encostada,
    // ou a menos de 1 cm de encostar, não atravessa. O muro comum barra as duas
    #[test]
    fn only_who_stands_on_the_line_of_the_door_leaves_it() {
        // a espessura, a última distância sobre a linha e a primeira fora dela
        for (thickness, on, off) in [(10, 29, 30), (5, 27, 28), (0, 24, 25), (1, 25, 26)] {
            let door = shut(p(0, -200), p(0, 200), thickness);
            let plain = Wall {
                door: false,
                ..door
            };
            for side in [1, -1] {
                for x in [-side * on, -side, 0, side * on] {
                    assert_eq!(walk(p(x, 0), &[p(side * 90, 0)], &[door]), p(side * 90, 0));
                    assert_eq!(walk(p(x, 0), &[p(side * 90, 0)], &[plain]), p(x, 0));
                }
                for x in [off, off + 1] {
                    let end = walk(p(-side * x, 0), &[p(side * 90, 0)], &[door]);
                    assert_eq!(end, p(-side * off, 0), "{thickness} {side} {x}");
                }
            }
        }
    }

    // a que saiu não cruza de volta no mesmo caminho; a que ainda está sobre a linha num ponto do caminho segue isenta
    #[test]
    fn who_left_the_line_does_not_cross_it_back() {
        let door = [shut(p(0, -200), p(0, 200), 10)];
        assert_eq!(walk(p(0, 0), &[p(90, 0), p(-90, 0)], &door), p(30, 0));
        assert_eq!(walk(p(0, 0), &[p(30, 0), p(-90, 0)], &door), p(30, 0));
        assert_eq!(walk(p(0, 0), &[p(29, 0), p(-90, 0)], &door), p(-90, 0));
        assert_eq!(
            walk(p(5, 0), &[p(-20, 9), p(20, 50), p(90, 50)], &door),
            p(90, 50)
        );
        // a isenção é só daquela porta
        let two = [door[0], shut(p(100, -200), p(100, 200), 10)];
        assert_eq!(walk(p(0, 0), &[p(190, 0)], &two), p(70, 0));
    }

    // a vencedora está sobre a linha, com o centro do outro lado, e a que chega a ela encostada na porta perde o lugar: vai
    // para o seu próprio lado, e não em volta do centro da vencedora
    #[test]
    fn the_displaced_piece_does_not_go_around_who_stands_on_the_line() {
        let walls = [shut(p(0, -150), p(0, 150), 10)];
        let mut first = token(p(-7, 36), 1);
        first.overhead_lift = 2;
        let bodies = BTreeMap::from([(1, first), (2, token(p(-44, 86), 0))]);
        let go = |x, y, speed| Order::GoTo {
            dest: p(x, y),
            speed,
            jump: false,
        };
        let orders = BTreeMap::from([(1, go(17, 51, 154)), (2, go(0, 0, 143))]);
        let field = Field {
            walls: &walls,
            ..Field::default()
        };
        let out = resolve_tick_full(&bodies, &orders, field);
        let end = |id| out.positions.get(&id).copied().unwrap_or(bodies[&id].pos);
        assert_eq!(end(1), p(17, 51));
        assert!(
            end(2) != bodies[&2].pos && end(2).x() <= -30,
            "{:?}",
            end(2)
        );
    }

    /// Uma peça da cena: o começo, o raio, o lado, a FAH, o caminho e a velocidade.
    type Runner<'a> = ((i32, i32), i32, u32, u32, &'a [(i32, i32)], i32);

    /// Onde as peças da cena terminam o Tick, com uma porta que barra em x = 0; todas saltam.
    fn by_the_door(
        thickness: i32,
        ground: Option<&Ground>,
        list: &[Runner<'_>],
    ) -> Vec<(i32, i32)> {
        let walls = [shut(p(0, -300), p(0, 300), thickness)];
        let mut bodies = BTreeMap::new();
        let mut orders = BTreeMap::new();
        for (id, &((x, y), radius, side, overhead_lift, path, speed)) in (1_u32..).zip(list) {
            let body = Body {
                radius,
                overhead_lift,
                ..token(p(x, y), side)
            };
            bodies.insert(id, body);
            let path = path.iter().map(|&(x, y)| p(x, y)).collect();
            let order = Order::GoAlong {
                path,
                speed,
                jump: true,
            };
            orders.insert(id, order);
        }
        let field = Field {
            walls: &walls,
            ground,
            ..Field::default()
        };
        let out = resolve_tick_full(&bodies, &orders, field);
        out.positions.values().map(|q| (q.x(), q.y())).collect()
    }

    // quem está sobre a linha sai dela também quando para no meio do trajeto, salta, divide o lugar, é posta de lado,
    // recua ou volta ao começo. Cenas tiradas de um sorteio, uma para cada conta que olha os muros
    #[test]
    fn every_way_out_of_the_line_takes_the_door_as_open() {
        // o ponto arredondado de quem para no meio
        let stop: Runner = ((11, 103), 10, 0, 0, &[(-58, 27), (107, -92)], 40);
        assert_eq!(by_the_door(10, None, &[stop]), [(-15, 74)]);
        // o pouso do salto, da plataforma em y de -2 (à esquerda) e 12 (à direita) para baixo
        let top = vec![p(-400, -2), p(400, 12), p(400, 400), p(-400, 400)];
        let g = Ground::new(vec![GroundLevel::new(top, Slope::Flat(300))]);
        let leap: Runner = ((-4, 32), 60, 0, 1, &[(42, -27), (-97, -58)], 600);
        assert_eq!(by_the_door(10, Some(&g), &[leap]), [(17, 5)]);
        // a metade de cada uma, com FAH igual
        let part: [Runner; 2] = [
            ((-87, 103), 100, 0, 0, &[(77, 26)], 600),
            ((16, 58), 10, 1, 0, &[(0, 105)], 100),
        ];
        assert_eq!(by_the_door(10, None, &part), [(-81, 100), (23, 57)]);
        // o lugar em volta da vencedora
        let aside: [Runner; 2] = [
            (
                (-77, -121),
                10,
                1,
                1,
                &[(85, -38), (-16, -105), (2, 53)],
                100,
            ),
            ((43, -11), 100, 1, 0, &[(-47, 57), (82, 35), (52, -60)], 600),
        ];
        assert_eq!(by_the_door(5, None, &aside), [(-13, -88), (-13, 23)]);
        // o recuo das duas juntas
        let pair: [Runner; 2] = [
            ((107, 20), 40, 1, 1, &[(14, 81), (97, -89), (45, 1)], 600),
            ((-85, 68), 100, 0, 0, &[(92, 2), (73, -24), (57, 51)], 40),
        ];
        assert_eq!(by_the_door(0, None, &pair), [(55, 54), (-85, 68)]);
        // o recuo de uma só
        let back: [Runner; 2] = [
            ((97, -37), 100, 1, 0, &[(-89, 7), (30, -89), (68, -78)], 40),
            ((-52, 54), 40, 0, 1, &[(-25, -87)], 40),
        ];
        assert_eq!(by_the_door(10, None, &back), [(84, -35), (-46, 18)]);
        // o recuo pelo caminho de quem já foi posta de lado
        let twice: [Runner; 3] = [
            ((127, 5), 60, 0, 1, &[(80, -60)], 600),
            ((-9, -29), 60, 1, 0, &[(-26, -25)], 100),
            ((40, -124), 25, 1, 1, &[(50, -5)], 600),
        ];
        let end = [(106, -25), (20, 61), (43, -83)];
        assert_eq!(by_the_door(10, None, &twice), end);
        // quem voltou ao começo, sobre a linha, ainda sai dela
        let start: [Runner; 2] = [
            ((-86, -82), 100, 1, 0, &[(103, 46), (76, 61)], 250),
            ((123, -110), 25, 0, 1, &[(-46, -58)], 600),
        ];
        assert_eq!(by_the_door(5, None, &start), [(-86, -82), (39, -85)]);
    }

    /// De que lado da porta em x = 0 (espessura 10) a peça de raio 25 está; 0 sobre a linha.
    fn side_of(q: Point) -> i32 {
        if q.x().abs() < 30 { 0 } else { q.x().signum() }
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(4096))]

        // peças que andam, disputam lugar e recuam junto de uma porta que divide a sala de ponta a ponta: quem começa fora
        // da linha termina do mesmo lado e fora dela, e ninguém termina dentro de um muro comum. A que começa sobre ela e
        // só tem um ponto a ir não termina do lado contrário ao dele, salvo posta pelo assentamento onde não há porta a
        // cruzar de novo
        #[test]
        fn nobody_goes_through_the_door_nor_ends_on_its_line(
            raw in prop::collection::vec(
                (-110_i32..=110, -110_i32..=110, 0_u32..2, 0_u32..3,
                 prop::collection::vec((-90_i32..=90, -90_i32..=90), 1..4), 0_i32..=400),
                2..6),
        ) {
            let room = 150;
            let door = shut(p(0, -room), p(0, room), 10);
            let plain = [
                wall(p(-room, -room), p(room, -room)),
                wall(p(-room, room), p(room, room)),
                wall(p(-room, -room), p(-room, room)),
                wall(p(room, -room), p(room, room)),
            ];
            let mut walls = plain.to_vec();
            walls.push(door);
            let mut bodies: BTreeMap<u32, Body> = BTreeMap::new();
            let mut orders = BTreeMap::new();
            for (id, (x, y, side, fah, path, speed)) in (1_u32..).zip(raw) {
                let mut b = token(p(x, y), side);
                b.overhead_lift = fah;
                let far = |o: &Body| (o.pos.x() - x).pow(2) + (o.pos.y() - y).pow(2) >= 2500;
                if !bodies.values().all(far) {
                    continue;
                }
                bodies.insert(id, b);
                let path = path.into_iter().map(|(x, y)| p(x, y)).collect();
                orders.insert(id, Order::GoAlong { path, speed, jump: false });
            }
            let field = Field { walls: &walls, ..Field::default() };
            let out = resolve_tick_full(&bodies, &orders, field);
            let mut dry = bodies.clone();
            for (id, b) in &bodies {
                let end = out.positions.get(id).copied().unwrap_or(b.pos);
                prop_assert!(check_path(25, &[end, end], &plain, &[], &[]).is_ok(), "{} {:?}", id, end);
                if side_of(b.pos) != 0 {
                    prop_assert_eq!(side_of(b.pos), side_of(end), "{} {:?} -> {:?}", id, b.pos, end);
                } else {
                    dry.remove(id);
                }
            }
            // sem ninguém sobre a linha, a porta é um muro qualquer
            if dry.len() == bodies.len() {
                walls.pop();
                walls.push(Wall { door: false, ..door });
                let field = Field { walls: &walls, ..Field::default() };
                let plain = resolve_tick_full(&bodies, &orders, field);
                prop_assert_eq!(plain.positions, out.positions);
                prop_assert_eq!(plain.paths, out.paths);
            }
        }
    }
}
