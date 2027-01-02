//! A ponte com o motor (tarefa G003, fatia 2): mover uma peça.
//!
//! A tela procura o caminho e o motor confere (CB8): a busca roda numa grade de 10 cm sobre a cena, com o corpo de quem
//! anda e uma folga de 3 cm além do que o motor pede, que só falta no vão justo, e o caminho achado é esticado (cada atalho só entra se o motor o aceitar e
//! não custar mais que o trecho que ele troca). O que vale é sempre o `check_path` do motor no caminho final: a
//! distância, o custo (terreno difícil em dobro) e a recusa (muro, beira ou peça). O lado do ataque sai do
//! `attack_side` do motor (CB1 e CB2). Nada daqui decide regra; o `f32` fica só na busca e no desenho.
//!
//! Com o chão do motor (G009, CB10), o caminho também passa pelo `check_climb` (o degrau, a descida e o paredão,
//! escalados pela altura de quem anda) e o custo soma o `climb_cost` (cada centímetro subido custa 2, ou 1,5 no
//! quadrúpede). A busca só não atravessa a divisa que o motor recusa e já prefere o caminho que sobe menos.
//!
//! Com "saltar para baixo" ligado (G011, R73 A4), a descida acima da que se anda vira salto pelo
//! `check_climb_jump` do motor: a régua mostra a altura da queda e a ordem vai com `jump: true`. O paredão
//! continua recusado.
//!
//! A queda do salto (G012, R77) sai do `centelha_engine::fall`: a Dificuldade do Aterrissar para chegar de pé, o
//! dano em dados de quem a alcança sem margem (com o Tamanho de quem salta) e o menor total que chega sem dano. A
//! conta não se refaz aqui; a Centelha fica de fora (o dano é o de antes dela).

use std::cell::{OnceCell, RefCell};
use std::cmp::Reverse;
use std::collections::BinaryHeap;
use std::rc::Rc;

use centelha_data::bestiary::Size;
use centelha_engine::fall::{
    Damage, Fall, Landing, air_ticks, clean_total, difficulty, fall, interrupts, recovery_ticks,
};
use centelha_grid::geometry::{
    Dir, Point, Shape, Side, attack_side, length_millis, point_in_polygon,
};
use centelha_grid::ground::{ClimbRefusal, Ground, GroundLevel, JumpDown, Slope, Steps, Support};
use centelha_grid::known::KnownFloor;
use centelha_grid::low::LOW_CM;
use centelha_grid::path::{Blocker, PathRefusal, Wall, check_path};
use centelha_grid::sight::Sight;

use crate::clear::{Bar, Clear, OPEN, SHUT, TIGHT, center};
use crate::math::Vec3;
use crate::mesh::{KIND_DIFFICULT, KIND_NORMAL, KIND_OVER, KIND_REFUSED};
use crate::num::comma;
use crate::scene::{Piece, STEP_CM, Scene};

/// O lado da célula da busca, em centímetros.
pub const CELL_CM: i32 = 10;
/// A folga dos trechos esticados da rota, em cm. A ordem que segue por vários Ticks recomeça do centímetro inteiro em
/// que a peça parou, fora da reta por até uns centímetros: rente a um canto, o que falta do trecho bateria nele.
const SLACK_CM: i32 = 2;
/// Quantas vezes a busca se refaz sem a passagem justa que o motor não aceitou.
const RETRIES: usize = 6;
/// A que distância, em cm, a busca procura por onde a peça encostada em algo sai do lugar, ou chega a ele. Sem nada aí,
/// procura até o dobro.
const NEAR_CM: i32 = 30;

/// O ponto do motor em centímetros, ou nada fora de ±32 767.
pub fn point(cm: (i32, i32)) -> Option<Point> {
    Point::new(cm.0, cm.1).ok()
}

/// O que o caminho até o ponteiro deu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    /// Passa por chão que o grupo não viu: a peça vai até onde der, e o preço não se sabe.
    Unseen,
    /// O motor aceita, e o custo cabe no passo.
    Ok,
    /// O motor aceita, mas o custo passa do passo de teste: só um aviso na régua (a ordem vale).
    Over,
    /// O motor recusa o caminho: o trecho bate no que está indicado.
    Refused(Blocker),
    /// O lugar de chegada não cabe a peça (o motor recusa ficar parado ali).
    NoRoom(Blocker),
    /// O lugar de chegada fica sobre uma aliada de pé: dá para atravessar, e não para parar ali.
    OnAlly,
    /// A busca não achou caminho, nem em linha reta (ou a conta passaria do limite). Não é recusa do motor: a
    /// tela só não tem o que propor.
    NoPath,
    /// O motor recusa subir ou descer (CB10): o degrau alto, a descida acima da que se anda, ou o paredão. A
    /// tela só mostra isso quando a busca não acha outro caminho e a linha reta para nisso.
    Climb(ClimbRefusal),
    /// Com "saltar para baixo" ligado, o motor aceita o caminho com o salto (`check_climb_jump`): a peça anda até
    /// a beira, pousa logo depois da divisa e para ali.
    Jump,
}

/// O salto de uma rota: o que o motor mediu e o caminho inteiro que vai na ordem (o motor para a peça no pouso).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Jump {
    pub down: JumpDown,
    pub path: Vec<Point>,
    /// O que a queda custa pela regra de Quedas, com o Tamanho de quem salta.
    pub fall: JumpFall,
}

/// A queda do salto pelo motor de regras (G012, R77): o teste do Aterrissar e o dano.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct JumpFall {
    /// A Dificuldade do Aterrissar para chegar de pé; nenhuma abaixo de 1 m (não há teste).
    pub difficulty: Option<i32>,
    /// O dano de quem alcança a Dificuldade sem margem (o mesmo de quem fica abaixo, que fica Caído), com o
    /// Tamanho, antes da Centelha.
    pub damage: Damage,
    /// O menor total que chega de pé e sem dano.
    pub clean: Option<i32>,
    /// Os Ticks no ar (G014), iguais para todos os Tamanhos.
    pub air: u32,
    /// Os Ticks de Recuperação, pelo Tamanho e pela altura do corpo de quem cai.
    pub recovery: u32,
    /// A ação em curso é interrompida.
    pub interrupts: bool,
    /// O Despencar, de quem não pode agir: o dano inteiro, sem teste, e o Caído do motor.
    pub plummet: Fall,
}

/// A queda de `height_cm` para uma criatura de Tamanho `size` e corpo de `body_cm` de altura (a da postura
/// atual), toda pelo `centelha_engine::fall`.
pub fn jump_fall(height_cm: i32, size: Size, body_cm: i32) -> JumpFall {
    let difficulty = difficulty(height_cm);
    let total = difficulty.unwrap_or(0);
    JumpFall {
        difficulty,
        damage: fall(
            height_cm,
            Landing::Land {
                total,
                circumstance: 0,
            },
            size,
        )
        .damage,
        clean: clean_total(height_cm, size),
        air: air_ticks(height_cm),
        recovery: recovery_ticks(height_cm, size, body_cm),
        interrupts: interrupts(height_cm, size, body_cm),
        plummet: fall(height_cm, Landing::Plummet, size),
    }
}

/// O dano em dados ("3d6", "1d6+2"), o fixo sozinho com a palavra ("2 de dano"), ou "sem dano".
pub fn damage_text(d: Damage) -> String {
    match (d.dice, d.flat) {
        (0, 0) => "sem dano".to_owned(),
        (0, f) => format!("{f} de dano"),
        (n, 0) => format!("{n}d6"),
        (n, f) => format!("{n}d6+{f}"),
    }
}

/// O texto da queda na régua. Os Ticks no ar vêm primeiro, quando há. Quem pode agir (Aterrissar) tem depois a
/// Recuperação, se a ação em curso é interrompida, a Dificuldade, o dano de quem chega de pé no limite e o total
/// que chega sem dano ("1 Tick no ar · 1 de Recuperação · interrompe a ação · D10 de pé · 3d6 · sem dano com
/// 28"); abaixo de 1 m, "sem teste". Quem não pode agir (`plummet`, Despencar) tem o dano inteiro e o Caído
/// ("1 Tick no ar · 3d6 · Caído").
pub fn fall_text(f: JumpFall, plummet: bool) -> String {
    let mut s = String::new();
    let mut part = |p: &str| {
        if !s.is_empty() {
            s.push_str(" · ");
        }
        s.push_str(p);
    };
    if f.air > 0 {
        part(&format!("{} no ar", ticks(f.air)));
    }
    if plummet {
        part(&damage_text(f.plummet.damage));
        if f.plummet.prone {
            part("Caído");
        }
        return s;
    }
    if f.recovery > 0 {
        part(&format!("{} de Recuperação", f.recovery));
    }
    if f.interrupts {
        part("interrompe a ação");
    }
    let Some(d) = f.difficulty else {
        part("sem teste");
        return s;
    };
    part(&format!("D{d} de pé · {}", damage_text(f.damage)));
    if let Some(c) = f.clean.filter(|_| !f.damage.is_zero()) {
        part(&format!("sem dano com {c}"));
    }
    s
}

/// "1 Tick", "2 Ticks".
pub(crate) fn ticks(n: u32) -> String {
    if n == 1 {
        "1 Tick".to_owned()
    } else {
        format!("{n} Ticks")
    }
}

/// O caminho de uma peça até um ponto, com o que o motor disse.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Route {
    pub mover: usize,
    pub points: Vec<Point>,
    /// O comprimento, em milésimos de centímetro (a soma do `length_millis` do motor por trecho).
    pub length: u64,
    /// O custo do `check_path` mais o da subida, em milésimos de centímetro, quando o motor aceita.
    pub cost: Option<u64>,
    /// A parte do custo que é subida (`climb_cost` do motor), em milésimos de centímetro.
    pub climb: u64,
    pub outcome: Outcome,
    /// O salto, quando o resultado é [`Outcome::Jump`]; os `points` vão só até o pouso.
    pub jump: Option<Jump>,
    /// A peça já está em cima de um muro (a porta que fechou com ela no vão), e a busca não tem de onde sair. Só se diz do
    /// caminho que não serve.
    pub inside: bool,
}

impl Route {
    /// O caminho pode virar ordem: o motor aceita. Passar do passo de teste é só aviso.
    pub fn confirmable(&self) -> bool {
        matches!(
            self.outcome,
            Outcome::Ok | Outcome::Over | Outcome::Jump | Outcome::Unseen
        )
    }
}

/// O tabuleiro do motor tirado da cena: os muros (os da cena com 20 cm, as beiras e a borda do mapa com 0), o
/// terreno difícil, e a grade da busca já com os muros carimbados. Na cena com portas (G015), os muros que barram
/// e a visão são os do motor com os estados de agora (`Map::path_walls_with` e `Map::sight_with`).
#[derive(Debug, Clone)]
pub struct Board {
    walls: Vec<Wall>,
    /// Quantos dos `walls` são muros da cena (os outros são beiras e a borda do mapa).
    scene_walls: usize,
    /// A visão do motor: os muros que tapam a visão e a área agora.
    sight: Sight,
    difficult: Vec<Vec<Point>>,
    cols: i32,
    rows: i32,
    /// O que barra, para a folga da busca; e a folga, medida no primeiro caminho, para quem anda no chão e para o enxame.
    bars: Vec<Bar>,
    clear: [RefCell<Option<Rc<Clear>>>; 2],
    /// Os muros por cima dos quais o enxame não passa, e os baixos, por cima dos quais ele passa.
    swarm: OnceCell<SwarmWalls>,
    hard: Vec<bool>,
    /// O chão do motor (CB10), se a cena tem altura, e a altura do chão no centro de cada célula da busca, em cm.
    ground: Option<Ground>,
    floor: Vec<i32>,
    /// O chão que o grupo viu, na tela de quem joga.
    known: Option<KnownFloor>,
    /// O que cada lado vê de cada peça (`seen[lado][peça]`), da visão do motor (CB3, `vision`). Sem visão
    /// posta, tudo conta como visto.
    seen: [Vec<bool>; 2],
    /// O tabuleiro sem os objetos que o jogador só lembra, quando há algum. O caminho os contorna; onde não há volta, vale este,
    /// e a mesa corta o caminho se o objeto ainda está lá.
    #[cfg(feature = "mesa")]
    sure: Option<Box<Self>>,
    /// O interruptor de teste "não pode agir" (G014): a régua do salto mostra o Despencar no lugar do Aterrissar.
    pub plummet: bool,
}

/// Os muros como o enxame os encontra: os que o barram, com o lugar de cada um na lista inteira, e os baixos.
#[derive(Debug, Clone)]
struct SwarmWalls {
    bar: Vec<Wall>,
    at: Vec<u32>,
    low: Vec<(u32, Wall)>,
}

/// A ponta do caminho: de onde a peça sai, ou aonde chega.
#[derive(Debug, Clone, Copy)]
enum End {
    From,
    To,
}

/// O corpo de quem anda, como o motor o toma.
#[derive(Debug, Clone, Copy)]
struct Walker {
    /// O raio com que passa.
    radius: i32,
    steps: Steps,
    support: Support,
    swarm: bool,
    /// Passa por cima do muro baixo, como o enxame; sem isto, o contorna.
    over: bool,
}

impl Walker {
    fn of(p: &Piece) -> Self {
        let swarm = p.swarm.is_some();
        Self {
            radius: p.pass_radius(),
            steps: if swarm {
                Steps {
                    up: LOW_CM,
                    down: LOW_CM,
                }
            } else {
                p.tall_cm.into()
            },
            support: if swarm { Support::Biped } else { p.support },
            swarm,
            over: swarm,
        }
    }
}

/// De onde a onde, em milésimos de cm andados no trecho, o corpo de raio `radius` fica por cima do muro `w`, que ele toca no trecho.
///
/// Como no motor, a entrada desce ao milésimo inteiro e a saída sobe: a cadeira que acaba no milésimo em que a outra começa conta à
/// parte, e a que acaba entre dois milésimos conta junto.
fn over(leg: (Point, Point), w: &Wall, radius: i32) -> (u64, u64) {
    /// A sobra da conta em ponto flutuante, que não muda o milésimo.
    const SLIP: f64 = 1e-5;
    let xy = |p: Point| (f64::from(p.x()), f64::from(p.y()));
    let (a, b, c, d) = (xy(leg.0), xy(leg.1), xy(w.a()), xy(w.b()));
    let (wx, wy) = (d.0 - c.0, d.1 - c.1);
    let long = (wx * wx + wy * wy).max(1e-9);
    let off = |t: f64| {
        let q = (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t);
        let u = (((q.0 - c.0) * wx + (q.1 - c.1) * wy) / long).clamp(0.0, 1.0);
        (q.0 - c.0 - u * wx).hypot(q.1 - c.1 - u * wy)
    };
    // a distância até o muro desce até o ponto mais perto e sobe depois dele
    let (mut lo, mut hi) = (0.0, 1.0);
    for _ in 0..80 {
        let third = (hi - lo) / 3.0;
        if off(lo + third) <= off(hi - third) {
            hi -= third;
        } else {
            lo += third;
        }
    }
    let near = f64::midpoint(lo, hi);
    let touch = f64::from(radius) + f64::from(w.thickness()) / 2.0;
    let edge = |far: f64| {
        if off(far) < touch {
            return far;
        }
        let (mut inside, mut out) = (near, far);
        for _ in 0..40 {
            let mid = f64::midpoint(inside, out);
            if off(mid) < touch {
                inside = mid;
            } else {
                out = mid;
            }
        }
        out
    };
    let full = length(&[leg.0, leg.1]) as f64;
    let (enter, leave) = (edge(0.0) * full, edge(1.0) * full);
    (
        libm::floor(enter + SLIP) as u64,
        libm::ceil(leave - SLIP) as u64,
    )
}

/// A altura do chão a `walked` milésimos do começo do trecho, no ponto exato, como no motor: na beira de um piso, o centímetro
/// arredondado já pode ser do outro lado.
pub(crate) fn floor_along(ground: &Ground, (a, b): (Point, Point), walked: u64) -> i32 {
    // tudo multiplicado pelo comprimento do trecho
    let d = i128::from(length(&[a, b]).max(1));
    let on = |p: i32, q: i32| i128::from(p) * d + i128::from(q - p) * i128::from(walked);
    let (px, py) = (on(a.x(), b.x()), on(a.y(), b.y()));
    let from = |p: Point| (px - i128::from(p.x()) * d, py - i128::from(p.y()) * d);
    // borda incluída
    let holds = |polygon: &[Point]| {
        let mut inside = false;
        for (&c, &e) in polygon.iter().zip(polygon.iter().cycle().skip(1)) {
            let ((cx, cy), (ex, ey)) = (from(c), from(e));
            let o = cx * ey - cy * ex;
            if o == 0 && cx * ex <= 0 && cy * ey <= 0 {
                return true;
            }
            if (cy >= 0 && ey < 0 && o > 0) || (ey >= 0 && cy < 0 && o < 0) {
                inside = !inside;
            }
        }
        inside
    };
    let level = ground.levels().iter().rev().find(|l| holds(l.polygon()));
    let z = match level.map(GroundLevel::slope) {
        None => 0,
        Some(Slope::Flat(z)) => i128::from(z),
        Some(Slope::Plane(p)) => {
            let [x, y, c, by] = [p.a, p.b, p.c, p.d].map(i128::from);
            (x * px + y * py + c * d).div_euclid(by.max(1) * d)
        }
        Some(Slope::Ramp {
            from: foot,
            z_from,
            to,
            z_to,
        }) => {
            let (vx, vy) = (i128::from(to.x() - foot.x()), i128::from(to.y() - foot.y()));
            let (x, y) = from(foot);
            let den = ((vx * vx + vy * vy) * d).max(1);
            let num = (x * vx + y * vy).clamp(0, den);
            i128::from(z_from) + (i128::from(z_to - z_from) * num).div_euclid(den)
        }
    };
    i32::try_from(z).unwrap_or(0)
}

/// O muro com a base e o topo, se o mapa os diz.
fn tall(w: Wall, heights: Option<(i32, i32)>) -> Wall {
    heights
        .and_then(|(lo, hi)| w.with_heights(lo, hi).ok())
        .unwrap_or(w)
}

fn cm_of(v: f32) -> i32 {
    libm::roundf(v * 100.0) as i32
}

impl Board {
    pub fn new(scene: &Scene) -> Self {
        let mut walls = Vec::new();
        let mut bars = Vec::new();
        let mut push = |a: (f32, f32), b: (f32, f32), t_cm: i32, heights, walls: &mut Vec<Wall>| {
            let (pa, pb) = (
                point((cm_of(a.0), cm_of(a.1))),
                point((cm_of(b.0), cm_of(b.1))),
            );
            if let (Some(pa), Some(pb)) = (pa, pb)
                && let Ok(w) = Wall::new(pa, pb, t_cm)
            {
                walls.push(tall(w, heights));
                bars.push(Bar {
                    a,
                    b,
                    half_cm: t_cm as f32 * 0.5,
                });
            }
        };
        let (mw, mh) = (scene.width, scene.height);
        let (scene_walls, sight) = if let Some(doors) = &scene.doors {
            // as listas do motor, com as portas como estão agora: o que barra (muros, beiras e borda) e a visão
            let engine = doors.path_walls();
            for w in &engine {
                let (a, b) = (w.a(), w.b());
                let m = |p: Point| (p.x() as f32 / 100.0, p.y() as f32 / 100.0);
                push(m(a), m(b), w.thickness(), w.heights(), &mut walls);
            }
            (
                engine.len().saturating_sub(doors.not_walls()),
                doors.sight(),
            )
        } else {
            let mut hiding = Vec::new();
            for w in &scene.walls {
                let before = walls.len();
                push(w.a, w.b, cm_of(w.thickness), w.heights_cm, &mut walls);
                if w.hides && walls.len() > before {
                    // para a visão, o muro com base e topo (mapa v3); o caminho barra o muro inteiro
                    hiding.extend(walls.last());
                }
            }
            let scene_walls = walls.len();
            for &(a, b) in &scene.ledges {
                push(a, b, 0, None, &mut walls);
            }
            let c = [(0.0, 0.0), (mw, 0.0), (mw, mh), (0.0, mh)];
            for k in 0..4 {
                push(c[k], c[(k + 1) % 4], 0, None, &mut walls);
            }
            (scene_walls, Sight::new(&hiding))
        };
        let difficult: Vec<Vec<Point>> = scene
            .difficult
            .iter()
            .map(|poly| poly.iter().filter_map(|&p| point(p)).collect())
            .collect();
        let cols = (cm_of(mw) + CELL_CM - 1) / CELL_CM;
        let rows = (cm_of(mh) + CELL_CM - 1) / CELL_CM;
        let n = (cols * rows) as usize;
        // O terreno difícil por célula: só as células dentro da caixa de cada polígono fazem a conta.
        let mut hard = vec![false; n];
        for poly in &difficult {
            let (Some(x0), Some(x1), Some(y0), Some(y1)) = (
                poly.iter().map(|p| p.x()).min(),
                poly.iter().map(|p| p.x()).max(),
                poly.iter().map(|p| p.y()).min(),
                poly.iter().map(|p| p.y()).max(),
            ) else {
                continue;
            };
            for j in (y0 / CELL_CM).max(0)..=(y1 / CELL_CM).min(rows - 1) {
                for i in (x0 / CELL_CM).max(0)..=(x1 / CELL_CM).min(cols - 1) {
                    let k = (j * cols + i) as usize;
                    if point(center(k, cols)).is_some_and(|p| point_in_polygon(p, poly)) {
                        hard[k] = true;
                    }
                }
            }
        }
        let ground = scene.ground.clone().filter(|g| !g.is_flat());
        let floor = ground
            .as_ref()
            .map_or_else(Vec::new, |g| g.floor_grid(CELL_CM, cols, rows));
        Self {
            ground,
            floor,
            known: scene.known.clone(),
            walls,
            scene_walls,
            sight,
            difficult,
            cols,
            rows,
            bars,
            clear: Default::default(),
            swarm: OnceCell::new(),
            hard,
            seen: [Vec::new(), Vec::new()],
            #[cfg(feature = "mesa")]
            sure: scene
                .doors
                .as_ref()
                .and_then(crate::doors::Doors::without_remembered)
                .map(|doors| {
                    let scene = Scene {
                        doors: Some(doors),
                        ..scene.clone()
                    };
                    Box::new(Self::new(&scene))
                }),
            plummet: false,
        }
    }

    /// A visão do motor (CB3, com a base e o topo do mapa v3): só os muros que tapam agora, sem as beiras, sem a
    /// borda do mapa e sem o muro que não tapa (`tapa: false` no mapa). A beira só tapa quando houver altura
    /// (CONTRACTS, `sight`).
    pub fn sight(&self) -> &Sight {
        &self.sight
    }

    /// Os muros que barram o caminho, como o motor os lê (com as beiras e a borda do mapa no fim).
    pub fn walls(&self) -> &[Wall] {
        &self.walls
    }

    /// O mesmo tabuleiro com os muros refeitos pela cena (as portas mudaram): o resto fica (a visão de cada lado
    /// e o "Não pode agir").
    pub fn rebuilt(&self, scene: &Scene) -> Self {
        let mut b = Self::new(scene);
        b.seen = self.seen.clone();
        b.plummet = self.plummet;
        b
    }

    /// Põe o que o lado `side` (0 ou 1) vê de cada peça, na ordem da cena.
    pub fn set_seen(&mut self, side: u32, seen: Vec<bool>) {
        if let Some(s) = self.seen.get_mut(side as usize) {
            *s = seen;
        }
    }

    /// O lado `side` vê a peça `piece` agora (pela visão posta; sem visão, tudo conta como visto).
    pub fn side_sees(&self, side: u32, piece: usize) -> bool {
        self.seen
            .get(side as usize)
            .and_then(|s| s.get(piece))
            .copied()
            .unwrap_or(true)
    }

    /// As peças que barram o caminho de `mover` na conta da tela: as do outro lado, de pé (a caída não barra, CB5, e a
    /// aliada deixa passar), menos as que o lado de quem anda não vê agora, pelo `sees` do motor (CB8: a régua
    /// não revela quem o jogador não vê; no Tick, o motor conta com todas).
    pub fn blocker_ids(&self, scene: &Scene, mover: usize) -> Vec<usize> {
        let side = scene.pieces.get(mover).map_or(0, |p| p.side);
        // o enxame não barra nem é barrado
        let free = scene.pieces.get(mover).is_some_and(|p| p.swarm.is_some());
        scene
            .pieces
            .iter()
            .enumerate()
            .filter(|&(i, p)| !free && i != mover && p.solid())
            .filter(|&(i, p)| p.side != side && self.side_sees(side, i))
            .map(|(i, _)| i)
            .collect()
    }

    fn tokens(&self, scene: &Scene, mover: usize) -> Vec<Shape> {
        self.blocker_ids(scene, mover)
            .into_iter()
            .filter_map(|i| base(&scene.pieces[i], point(scene.pieces[i].cm)?))
            .collect()
    }

    /// A peça `mover` parada em `at` invade uma aliada de pé: dá para atravessar, e não para parar ali.
    fn on_ally(&self, scene: &Scene, mover: usize, at: Point) -> bool {
        let Some(me) = scene.pieces.get(mover).filter(|p| p.swarm.is_none()) else {
            return false;
        };
        scene.pieces.iter().enumerate().any(|(i, p)| {
            i != mover
                && p.solid()
                && p.side == me.side
                && matches!((base(me, at), point(p.cm).and_then(|q| base(p, q))), (Some(a), Some(b)) if a.overlaps(b))
        })
    }

    /// O índice na cena da peça que o motor apontou (`Blocker::Token(k)` conta na lista de [`Self::blocker_ids`]).
    pub fn token_piece(&self, scene: &Scene, mover: usize, k: u32) -> Option<usize> {
        self.blocker_ids(scene, mover).get(k as usize).copied()
    }

    /// O chão do Tick para o motor: os mesmos muros (com beiras e borda) e o terreno difícil da régua.
    pub fn field(&self) -> centelha_grid::tick::Field<'_> {
        centelha_grid::tick::Field {
            walls: &self.walls,
            difficult: &self.difficult,
            ground: self.ground.as_ref(),
        }
    }

    /// O chão do motor, se a cena tem altura.
    pub fn ground(&self) -> Option<&Ground> {
        self.ground.as_ref()
    }

    /// O muro do motor de índice `i` é um muro da cena (e não uma beira ou a borda do mapa)?
    pub fn is_scene_wall(&self, i: u32) -> bool {
        (i as usize) < self.scene_walls
    }

    /// O motor no caminho: o `check_path` (muros e peças) e, com chão, o `check_climb` e o `climb_cost`. Devolve
    /// o custo total e a parte da subida.
    fn check(
        &self,
        points: &[Point],
        tokens: &[Shape],
        body: Walker,
    ) -> Result<(u64, u64), Refusal> {
        let cost = self.passes(points, tokens, body).map_err(Refusal::Path)?;
        let Some(g) = &self.ground else {
            return Ok((cost, 0));
        };
        g.check_climb(body.steps, points).map_err(Refusal::Climb)?;
        let climb = g.climb_cost(body.support, points);
        // o custo do Tick: a descida pela rampa devolve passo (R78)
        let cost = cost
            .saturating_add(climb)
            .saturating_sub(g.descent_gain(points));
        Ok((cost, climb))
    }

    /// O que a tela diz que o caminho `points` custa à peça `mover`, sem busca.
    #[cfg(all(test, feature = "mestre"))]
    pub(crate) fn price(&self, scene: &Scene, mover: usize, points: &[Point]) -> Option<u64> {
        let body = Walker::of(&scene.pieces[mover]);
        let paid = self.check(points, &self.tokens(scene, mover), body);
        paid.ok().map(|c| c.0)
    }

    /// Os muros e as peças no caminho do corpo `body`, e o que ele custa no plano.
    fn passes(&self, points: &[Point], tokens: &[Shape], body: Walker) -> Result<u64, PathRefusal> {
        if !body.over {
            let tokens = if body.swarm { &[] } else { tokens };
            return check_path(body.radius, points, &self.walls, tokens, &self.difficult);
        }
        let walls = self.swarm_walls();
        let cost = check_path(body.radius, points, &walls.bar, &[], &self.difficult).map_err(
            |e| match e {
                PathRefusal::Blocked {
                    segment,
                    by: Blocker::Wall(i),
                } => PathRefusal::Blocked {
                    segment,
                    by: Blocker::Wall(walls.at.get(i as usize).copied().unwrap_or(i)),
                },
                e => e,
            },
        )?;
        // por cima do muro baixo se passa, e não se para nem se dobra
        for (segment, &q) in points.iter().skip(1).enumerate() {
            if let Some(i) = self.over_low(body.radius, q) {
                return Err(PathRefusal::Blocked {
                    segment: segment as u32,
                    by: Blocker::Wall(i),
                });
            }
        }
        Ok(cost.saturating_add(self.climbed(body.radius, points)?))
    }

    /// Os muros como o enxame os encontra. Baixo é o que tem o topo até [`LOW_CM`] do chão, dos dois lados e por todo ele.
    fn swarm_walls(&self) -> &SwarmWalls {
        self.swarm.get_or_init(|| {
            let mut out = SwarmWalls {
                bar: Vec::new(),
                at: Vec::new(),
                low: Vec::new(),
            };
            for (i, w) in (0_u32..).zip(&self.walls) {
                let (a, b) = (w.a(), w.b());
                let mid = Point::new(i32::midpoint(a.x(), b.x()), i32::midpoint(a.y(), b.y()));
                let ends = [Some(a), Some(b), mid.ok()].into_iter().flatten();
                let floor = ends.map(|q| self.floor_at(q)).min().unwrap_or(0);
                if w.heights().is_some_and(|(_, top)| top - floor <= LOW_CM) {
                    out.low.push((i, *w));
                } else {
                    out.bar.push(*w);
                    out.at.push(i);
                }
            }
            out
        })
    }

    fn floor_at(&self, q: Point) -> i32 {
        self.ground.as_ref().map_or(0, |g| g.floor_at(q))
    }

    /// O muro baixo debaixo do corpo parado em `q`.
    fn over_low(&self, radius: i32, q: Point) -> Option<u32> {
        let low = &self.swarm_walls().low;
        low.iter()
            .find(|(_, w)| check_path(radius, &[q, q], &[*w], &[], &[]).is_err())
            .map(|&(i, _)| i)
    }

    /// O que o enxame paga para subir os muros baixos do caminho, como o degrau, ou o que ele não sobe: baixo é o muro até
    /// [`LOW_CM`] acima do chão de onde se entra nele e de onde se sai. Os que se encostam contam como um só, como no motor.
    fn climbed(&self, radius: i32, points: &[Point]) -> Result<u64, PathRefusal> {
        let mut sum = 0;
        for (segment, leg) in (0_u32..).zip(points.windows(2)) {
            let (a, b) = (leg[0], leg[1]);
            let low = &self.swarm_walls().low;
            let mut met: Vec<((u64, u64), i32, u32)> = low
                .iter()
                .filter(|(_, w)| check_path(radius, leg, &[*w], &[], &[]).is_err())
                .filter_map(|(i, w)| Some((over((a, b), w, radius), w.heights()?.1, *i)))
                .collect();
            met.sort_unstable();
            let ground = self.ground.as_ref();
            let floor = |walked: u64| ground.map_or(0, |g| floor_along(g, (a, b), walked));
            let mut next = met.into_iter().peekable();
            while let Some(((enter, mut leave), mut top, i)) = next.next() {
                while let Some(((_, end), t, _)) = next.next_if(|n| n.0.0 < leave) {
                    leave = leave.max(end);
                    top = top.max(t);
                }
                let (from, to) = (floor(enter), floor(leave));
                if top - from.min(to) > LOW_CM {
                    let by = Blocker::Wall(i);
                    return Err(PathRefusal::Blocked { segment, by });
                }
                let rise = (top - from.max(to)).max(0).unsigned_abs();
                sum += u64::from(rise) * Support::Biped.climb_halves() * 500;
            }
        }
        Ok(sum)
    }

    /// A folga do mapa para um corpo como `body`. Mede de novo só para o primeiro corpo maior que os de antes.
    fn clear(&self, body: Walker) -> Rc<Clear> {
        let slot = &self.clear[usize::from(body.over)];
        if let Some(c) = slot.borrow().as_ref().filter(|c| c.reach() >= body.radius) {
            return Rc::clone(c);
        }
        let size = (self.cols, self.rows);
        let new = Rc::new(if body.over {
            // `walls` e `bars` saem juntas, na mesma ordem
            let at = &self.swarm_walls().at;
            let bars: Vec<Bar> = at
                .iter()
                .filter_map(|&i| self.bars.get(i as usize).copied())
                .collect();
            Clear::new(&bars, size, body.radius)
        } else {
            Clear::new(&self.bars, size, body.radius)
        });
        *slot.borrow_mut() = Some(Rc::clone(&new));
        new
    }

    /// O ponto está em terreno difícil (pelo motor: a borda conta como dentro).
    pub fn is_difficult(&self, p: Point) -> bool {
        self.difficult.iter().any(|poly| point_in_polygon(p, poly))
    }

    /// O caminho da peça `mover` até `goal`: a busca, o esticar e a conferência do motor.
    pub fn route(&self, scene: &Scene, mover: usize, goal: Point) -> Option<Route> {
        let start = point(scene.pieces.get(mover)?.cm)?;
        self.leg(scene, mover, (start, goal), true, SLACK_CM)
    }

    /// O caminho que segue o já escolhido (`so_far`, do lugar da peça ao último ponto de passagem) até `goal`: a busca acha
    /// só o trecho novo, e o motor confere o caminho inteiro. Vazio, é o [`Self::route`]. Com `stop`, a peça para em
    /// `goal`; sem, é ponto de passagem, e por cima de uma aliada pode.
    #[cfg(feature = "mesa")]
    pub fn route_on(
        &self,
        scene: &Scene,
        mover: usize,
        so_far: &[Point],
        goal: Point,
        stop: bool,
    ) -> Option<Route> {
        let piece = scene.pieces.get(mover)?;
        let start = so_far.last().copied().or_else(|| point(piece.cm))?;
        let mut leg = self.leg(scene, mover, (start, goal), stop, SLACK_CM)?;
        if !leg.confirmable()
            && let Some(sure) = &self.sure
            && let Some(way) = sure.route_on(scene, mover, so_far, goal, stop)
            && way.confirmable()
        {
            return Some(way);
        }
        if so_far.is_empty() {
            return Some(leg);
        }
        let new = std::mem::replace(&mut leg.points, so_far.to_vec());
        leg.points.extend(new.into_iter().skip(1));
        if leg.confirmable() {
            let body = Walker::of(piece);
            return Some(self.judge(mover, leg.points, &self.tokens(scene, mover), body));
        }
        leg.length = length(&leg.points);
        Some(leg)
    }

    /// O caminho até perto da peça `target`, a no máximo `reach` cm de borda a borda de onde ela está, com nada entre as duas.
    /// Nada, se a reta até lá está livre, se a peça já está a essa distância ou se não há como chegar.
    #[cfg(feature = "mesa")]
    pub fn around(&self, scene: &Scene, mover: usize, target: usize, reach: i32) -> Option<Route> {
        let (me, it) = (scene.pieces.get(mover)?, scene.pieces.get(target)?);
        let (start, goal) = (point(me.cm)?, point(it.cm)?);
        let touch = me.radius + it.radius;
        let far = f64::from(touch + reach.max(0));
        let (dx, dy) = (
            f64::from(goal.x() - start.x()),
            f64::from(goal.y() - start.y()),
        );
        let long = dx.hypot(dy);
        let body = Walker::of(me);
        let ids = self.blocker_ids(scene, mover);
        let tokens = self.tokens(scene, mover);
        let others: Vec<Shape> = ids
            .iter()
            .zip(&tokens)
            .filter(|&(&i, _)| i != target)
            .map(|(_, &t)| t)
            .collect();
        // a reta do motor, até onde ela pararia, e dali à outra, por cima do muro baixo
        let line = Walker {
            radius: 1,
            over: true,
            ..body
        };
        let part = ((long - far) / long.max(1.0)).max(0.0);
        let on = |from: i32, d: f64| from + libm::round(d * part) as i32;
        let stop = point((on(start.x(), dx), on(start.y(), dy)))?;
        if self.check(&[start, stop], &others, body).is_ok()
            && self.check(&[stop, goal], &[], line).is_ok()
        {
            return None;
        }
        // perto dela, sem encostar, e com a linha entre as duas livre de muro alto e de degrau
        let far = far.max(f64::from(touch + CELL_CM + CELL_CM / 2));
        let there = |q: Point| {
            let d = f64::from(q.x() - goal.x()).hypot(f64::from(q.y() - goal.y()));
            d <= far
                && d >= f64::from(touch)
                && !self.on_ally(scene, mover, q)
                && self.check(&[q, goal], &[], line).is_ok()
        };
        let clear = self.clear(body);
        let marks = self.marks(&clear, &tokens, body);
        let from = self.beside(&clear, &marks, (start, End::From), &tokens, body);
        let spot = |k: usize| point(clear.spot(k, marks[k]));
        let accept = |k: usize| marks[k] != SHUT && spot(k).is_some_and(there);
        let cells = self.search(&marks, &from, (goal, far as i32), &accept, body);
        let end = cells.and_then(|c| spot(*c.last()?));
        let found = end.and_then(|end| self.leg(scene, mover, (start, end), true, SLACK_CM));
        found
            .filter(|r| r.confirmable() && r.points.len() > 1)
            .or_else(|| {
                let sure = self.sure.as_ref()?;
                sure.around(scene, mover, target, reach)
            })
    }

    /// O que cada célula é para o corpo `body`, com as peças `tokens` no lugar delas.
    fn marks(&self, clear: &Clear, tokens: &[Shape], body: Walker) -> Vec<u8> {
        let mut marks = clear.marks(body.radius);
        for t in tokens {
            let (c, _) = t.axis();
            clear.stamp(&mut marks, (c.x(), c.y()), body.radius + t.radius());
        }
        marks
    }

    /// Um trecho, de `start` a `goal`. Com `stop`, a peça para no fim dele; `slack` é a folga dos trechos esticados, em cm.
    fn leg(
        &self,
        scene: &Scene,
        mover: usize,
        ends: (Point, Point),
        stop: bool,
        slack: i32,
    ) -> Option<Route> {
        let body = Walker::of(scene.pieces.get(mover)?);
        let mut r = self.find_leg(scene, (mover, body), ends, stop, slack)?;
        if body.over {
            // o enxame passa por cima do muro baixo ou dá a volta, o que custar menos
            let flat = Walker {
                over: false,
                ..body
            };
            let by = self.find_leg(scene, (mover, flat), ends, stop, slack)?;
            let price = |r: &Route| (!r.confirmable(), r.cost.unwrap_or(r.length));
            if price(&by) < price(&r) {
                r = by;
            }
        }
        if !r.confirmable() {
            r.inside = self.passes(&[ends.0, ends.0], &[], body).is_err();
        }
        Some(r)
    }

    fn find_leg(
        &self,
        scene: &Scene,
        (mover, body): (usize, Walker),
        (start, goal): (Point, Point),
        stop: bool,
        slack: i32,
    ) -> Option<Route> {
        let tokens = self.tokens(scene, mover);
        let done = |points: Vec<Point>, cost: Option<(u64, u64)>, outcome: Outcome| Route {
            mover,
            length: length(&points),
            points,
            cost: cost.map(|c| c.0),
            climb: cost.map_or(0, |c| c.1),
            outcome,
            jump: None,
            inside: false,
        };
        // Parar no ponto de chegada: o motor recusa se a peça não cabe ali.
        if let Err(Refusal::Path(PathRefusal::Blocked { by, .. })) =
            self.check(&[goal, goal], &tokens, body)
        {
            return Some(done(vec![start, goal], None, Outcome::NoRoom(by)));
        }
        if stop && self.on_ally(scene, mover, goal) {
            return Some(done(vec![start, goal], None, Outcome::OnAlly));
        }
        if start == goal {
            return Some(done(vec![start], Some((0, 0)), Outcome::Ok));
        }
        let clear = self.clear(body);
        let mut marks = self.marks(&clear, &tokens, body);
        let mut from = self.beside(&clear, &marks, (start, End::From), &tokens, body);
        let mut to = self.beside(&clear, &marks, (goal, End::To), &tokens, body);
        let mut found = None;
        for _ in 0..RETRIES {
            let far = if to.len() > 1 { 2 * NEAR_CM } else { 0 };
            let Some(cells) = self.search(
                &marks,
                &from,
                (goal, far),
                &|k| to.iter().any(|t| t.0 == k),
                body,
            ) else {
                break;
            };
            // a célula da peça e a do destino, com folga, dão lugar ao ponto exato
            let first = usize::from(from.len() == 1);
            let last = cells.len() - usize::from(to.len() == 1);
            let inner = cells.get(first..last).unwrap_or_default();
            let spots = inner
                .iter()
                .filter_map(|&k| Some((k, point(clear.spot(k, marks[k]))?)));
            // o enxame não dobra por cima do muro baixo
            let spots = spots
                .filter(|&(_, q)| !body.over || self.over_low(body.radius + slack, q).is_none());
            let (ks, mut raw): (Vec<usize>, Vec<Point>) = spots.unzip();
            raw.insert(0, start);
            raw.push(goal);
            // a busca confere a subida entre os centros: à beira de uma rampa, do centro ao ponto exato pode haver um degrau
            let steep =
                |leg: &[Point]| matches!(self.check(leg, &tokens, body), Err(Refusal::Climb(_)));
            let mut other = false;
            for (list, at, leg) in [
                (&mut from, (start, End::From), &raw[..2]),
                (&mut to, (goal, End::To), &raw[raw.len() - 2..]),
            ] {
                if list.len() == 1 && steep(leg) {
                    let near = self.around_point(&clear, &marks, at, &tokens, body);
                    other |= near.len() > 1;
                    if near.len() > 1 {
                        *list = near;
                    }
                }
            }
            if other {
                continue;
            }
            let draw = |raw: &[Point]| {
                let line = self.stretched(raw, &tokens, body, slack);
                // sem rota com a folga, vale a sem ela
                if slack > 0 && self.check(&line, &tokens, body).is_err() {
                    return self.stretched(raw, &tokens, body, 0);
                }
                line
            };
            let mut line = draw(&raw);
            let mut fits = self.passes(&line, &tokens, body).is_ok();
            if !fits && let Some(square) = self.squared(&raw, &tokens, body) {
                line = draw(&square);
                fits = self.passes(&line, &tokens, body).is_ok();
            }
            found = Some(line);
            if fits {
                break;
            }
            // a passagem justa que o motor não aceita sai da busca; sem nenhuma, a recusa dele é a resposta
            let mut again = false;
            for (n, leg) in raw.windows(2).enumerate() {
                if self.passes(leg, &tokens, body).is_err() {
                    for &k in [n.checked_sub(1).and_then(|n| ks.get(n)), ks.get(n)]
                        .into_iter()
                        .flatten()
                    {
                        again |= marks[k] == TIGHT;
                        marks[k] = if marks[k] == TIGHT { SHUT } else { marks[k] };
                    }
                }
            }
            if !again {
                break;
            }
        }
        // Sem rota pela grade (a folga dela é maior que a do motor): a linha reta, se o motor aceitar, antes
        // de dizer que não há caminho. Se a reta só para no degrau, na descida ou no paredão, a régua diz isso.
        let points = match found {
            Some(line) => line,
            None => match self.check(&[start, goal], &tokens, body) {
                Ok(_) => vec![start, goal],
                Err(Refusal::Climb(_)) if self.dark(&[start, goal]) => {
                    return Some(done(vec![start, goal], None, Outcome::Unseen));
                }
                Err(Refusal::Climb(c)) => {
                    return Some(done(vec![start, goal], None, Outcome::Climb(c)));
                }
                Err(_) => return Some(done(vec![start, goal], None, Outcome::NoPath)),
            },
        };
        Some(self.judge(mover, points, &tokens, body))
    }

    /// O caminho passa por chão que o grupo não viu.
    fn dark(&self, points: &[Point]) -> bool {
        self.known.as_ref().is_some_and(|k| k.misses(points))
    }

    /// O que o motor diz do caminho inteiro.
    fn judge(&self, mover: usize, points: Vec<Point>, tokens: &[Shape], body: Walker) -> Route {
        let (cost, outcome) = match self.check(&points, tokens, body) {
            Ok(_) | Err(Refusal::Climb(_)) if self.dark(&points) => (None, Outcome::Unseen),
            Ok(cost) if cost.0 > u64::from(STEP_CM.unsigned_abs()) * 1000 => {
                (Some(cost), Outcome::Over)
            }
            Ok(cost) => (Some(cost), Outcome::Ok),
            Err(Refusal::Path(PathRefusal::Blocked { by, .. })) => (None, Outcome::Refused(by)),
            Err(Refusal::Climb(c)) => (None, Outcome::Climb(c)),
            Err(Refusal::Path(PathRefusal::Overflow)) => (None, Outcome::NoPath),
        };
        Route {
            mover,
            length: length(&points),
            points,
            cost: cost.map(|c| c.0),
            climb: cost.map_or(0, |c| c.1),
            outcome,
            jump: None,
            inside: false,
        }
    }

    /// O caminho da peça `mover` até `goal`, com "saltar para baixo" ligado ou não. Ligado, a descida que barra
    /// vira salto quando o motor aceita (`check_climb_jump`), pelo caminho recusado ou em linha reta; se nenhum
    /// serve, fica a rota andando, com a recusa dela.
    pub fn route_with(
        &self,
        scene: &Scene,
        mover: usize,
        goal: Point,
        jump: bool,
    ) -> Option<Route> {
        let walk = self.route(scene, mover, goal)?;
        if !jump {
            return Some(walk);
        }
        let start = *walk.points.first()?;
        let mut tries = Vec::new();
        if matches!(walk.outcome, Outcome::Climb(_)) {
            tries.push(walk.points.clone());
        }
        let straight = vec![start, goal];
        if !tries.contains(&straight) {
            tries.push(straight);
        }
        Some(
            tries
                .into_iter()
                .find_map(|path| self.jump_route(scene, mover, path))
                .unwrap_or(walk),
        )
    }

    /// A rota do salto pelo caminho `path`, se o motor aceita saltar nele: até a beira andando, a queda e o pouso.
    /// Os muros e as peças contam até o pouso; o custo é o do plano (a queda não custa passo) mais o que sobe antes,
    /// menos o que a descida pela rampa devolve (R78), o mesmo do Tick.
    fn jump_route(&self, scene: &Scene, mover: usize, path: Vec<Point>) -> Option<Route> {
        let g = self.ground.as_ref()?;
        let piece = scene.pieces.get(mover)?;
        let down = g.check_climb_jump(piece.body_height(), &path).ok()??;
        let mut walked = path.get(..=down.segment as usize)?.to_vec();
        walked.push(down.land);
        if self.on_ally(scene, mover, down.land) {
            return None;
        }
        let tokens = self.tokens(scene, mover);
        let body = Walker::of(piece);
        let cost = self.passes(&walked, &tokens, body).ok()?;
        let climb = g.climb_cost(body.support, &walked);
        // o custo do Tick: a descida pela rampa antes da beira devolve passo (R78)
        let cost = cost
            .saturating_add(climb)
            .saturating_sub(g.descent_gain(&walked));
        Some(Route {
            mover,
            length: length(&walked),
            points: walked,
            cost: Some(cost),
            climb,
            outcome: Outcome::Jump,
            jump: Some(Jump {
                fall: jump_fall(down.height, piece.size, piece.body_height()),
                down,
                path,
            }),
            inside: false,
        })
    }

    fn cell_of(&self, p: Point) -> usize {
        let i = (p.x() / CELL_CM).clamp(0, self.cols - 1);
        let j = (p.y() / CELL_CM).clamp(0, self.rows - 1);
        (j * self.cols + i) as usize
    }

    /// As células por onde a busca sai de um ponto, ou chega a ele, com o custo até o centro de cada uma: a dele, se tem
    /// folga; com a peça encostada em algo, as livres em volta a que o motor a deixa ir em linha reta.
    fn beside(
        &self,
        clear: &Clear,
        marks: &[u8],
        at: (Point, End),
        tokens: &[Shape],
        body: Walker,
    ) -> Vec<(usize, u32)> {
        let k = self.cell_of(at.0);
        if marks[k] == OPEN {
            return vec![(k, 0)];
        }
        self.around_point(clear, marks, at, tokens, body)
    }

    /// As células em volta de um ponto a que o motor deixa a peça ir dele, ou de que a deixa chegar a ele, em linha reta. Se um
    /// degrau o separa de todas, valem as que só ele separa: a recusa do motor diz o que barra.
    fn around_point(
        &self,
        clear: &Clear,
        marks: &[u8],
        (at, end): (Point, End),
        tokens: &[Shape],
        body: Walker,
    ) -> Vec<(usize, u32)> {
        let k = self.cell_of(at);
        let (i, j) = ((k as i32) % self.cols, (k as i32) / self.cols);
        let n = NEAR_CM / CELL_CM;
        let around = |n: i32| (-n..=n).flat_map(move |y| (-n..=n).map(move |x| (i + x, j + y)));
        let free = |(i, j): (i32, i32), climb: bool| {
            let inside = (0..self.cols).contains(&i) && (0..self.rows).contains(&j);
            let m = inside.then_some((j * self.cols + i) as usize)?;
            let spot = point(clear.spot(m, marks[m])).filter(|_| marks[m] != SHUT)?;
            let leg = match end {
                End::From => [at, spot],
                End::To => [spot, at],
            };
            self.passes(&leg, tokens, body).ok()?;
            if climb && let Some(g) = &self.ground {
                g.check_climb(body.steps, &leg).ok()?;
            }
            Some((m, (length(&[at, spot]) / 1000) as u32))
        };
        [(n, true), (2 * n, true), (n, false), (2 * n, false)]
            .into_iter()
            .map(|(n, climb)| {
                let cells = around(n).filter_map(|c| free(c, climb));
                cells.collect::<Vec<_>>()
            })
            .find(|l| !l.is_empty())
            .unwrap_or_default()
    }

    /// A* em 8 direções (sem cortar quina), com o passo em dobro na célula de terreno difícil. Com chão, o passo
    /// entre células de alturas diferentes só vale se o motor aceita subir ou descer ali (`check_climb` entre os
    /// centros), e a subida soma `k` vezes o que sobe.
    ///
    /// Sai das células `from_cells`, cada uma com o que custa chegar a ela, e acaba na primeira que `there` aceita, a até `far`
    /// cm de `goal`.
    fn search(
        &self,
        marks: &[u8],
        from_cells: &[(usize, u32)],
        (goal, far): (Point, i32),
        there: &dyn Fn(usize) -> bool,
        body: Walker,
    ) -> Option<Vec<usize>> {
        let g = self.cell_of(goal);
        let open = |k: usize| marks[k] != SHUT;
        let cols = self.cols;
        let (gi, gj) = ((g as i32) % cols, (g as i32) / cols);
        let h = |k: usize| {
            let (i, j) = ((k as i32) % cols, (k as i32) / cols);
            let (dx, dy) = ((i - gi).unsigned_abs(), (j - gj).unsigned_abs());
            // no pior rumo, cada 10 cm da grade custam 10,8
            (10 * dx.max(dy) + 4 * dx.min(dy))
                .saturating_sub(11 * far as u32 / 10 + 14 * u32::from(far > 0))
        };
        let n = marks.len();
        let mut cost = vec![u32::MAX; n];
        let mut from = vec![u32::MAX; n];
        let mut heap = BinaryHeap::new();
        for &(s, c) in from_cells {
            cost[s] = c;
            from[s] = s as u32;
            heap.push(Reverse((c + h(s), s)));
        }
        while let Some(Reverse((f, k))) = heap.pop() {
            // já se achou um caminho melhor até ela
            if f > cost[k].saturating_add(h(k)) {
                continue;
            }
            if there(k) {
                let mut out = vec![k];
                let mut c = k;
                while from[c] as usize != c {
                    c = from[c] as usize;
                    out.push(c);
                }
                out.reverse();
                return Some(out);
            }
            let (i, j) = ((k as i32) % cols, (k as i32) / cols);
            for (di, dj) in [
                (1, 0),
                (-1, 0),
                (0, 1),
                (0, -1),
                (1, 1),
                (1, -1),
                (-1, 1),
                (-1, -1),
            ] {
                let (ni, nj) = (i + di, j + dj);
                if ni < 0 || nj < 0 || ni >= cols || nj >= self.rows {
                    continue;
                }
                let m = (nj * cols + ni) as usize;
                if !open(m) {
                    continue;
                }
                let diagonal = di != 0 && dj != 0;
                let sides = [(j * cols + ni) as usize, (nj * cols + i) as usize];
                if diagonal && !sides.into_iter().all(open) {
                    continue;
                }
                let mut step: u32 =
                    if diagonal { 14 } else { 10 } * if self.hard[m] { 2 } else { 1 };
                // a passagem justa só compensa se poupa uma volta
                if marks[m] == TIGHT {
                    step += step / 2;
                }
                if self.ground.is_some() {
                    // o passo da grade é 1 por cm; a subida, k por cm (em meios)
                    let rise = (self.floor[m] - self.floor[k]).max(0) as u64;
                    step = step.saturating_add((rise * body.support.climb_halves() / 2) as u32);
                }
                let c = cost[k].saturating_add(step);
                if c >= cost[m] {
                    continue;
                }
                // a conta do degrau é cara: só para o passo que melhora o caminho
                if let Some(g) = &self.ground
                    && (self.floor[m] != self.floor[k]
                        // na diagonal, também a quina de um estrado que fica entre as duas
                        || diagonal && sides.into_iter().any(|q| self.floor[q] != self.floor[k]))
                {
                    let ends = (point(center(k, cols)), point(center(m, cols)));
                    let (Some(a), Some(b)) = ends else { continue };
                    if g.check_climb(body.steps, &[a, b]).is_err() {
                        continue;
                    }
                }
                cost[m] = c;
                from[m] = k as u32;
                heap.push(Reverse((c + h(m), m)));
            }
        }
        None
    }

    /// O caminho da grade com cada trecho que o motor recusa trocado por dois em ângulo reto, se assim a peça passa: no vão da
    /// largura exata dela, só se entra de frente. Nada, se algum continua recusado.
    fn squared(&self, raw: &[Point], tokens: &[Shape], body: Walker) -> Option<Vec<Point>> {
        let mut out = vec![*raw.first()?];
        for leg in raw.windows(2) {
            let (a, b) = (leg[0], leg[1]);
            if self.passes(leg, tokens, body).is_err() {
                let corners = [(b.x(), a.y()), (a.x(), b.y())];
                let turn = corners.into_iter().filter_map(point);
                let pass = |&q: &Point| self.passes(&[a, q, b], tokens, body).is_ok();
                out.push({ turn }.find(pass)?);
            }
            out.push(b);
        }
        Some(out)
    }

    /// Estica o caminho da grade: de cada ponto fixo, segue o mais longe que o motor aceita em linha reta, com `slack`
    /// cm de folga, sem custar mais que os trechos que o atalho troca. Por um lugar justo demais para a folga (um vão da
    /// largura da peça, ou a saída de onde ela encosta num muro), o atalho passa sem ela, e acaba onde a folga volta.
    fn stretched(&self, raw: &[Point], tokens: &[Shape], body: Walker, slack: i32) -> Vec<Point> {
        if raw.len() <= 2 {
            return raw.to_vec();
        }
        // O custo acumulado pelos trechos da grade (um trecho que o motor recusa pesa muito).
        let mut acc = Vec::with_capacity(raw.len());
        acc.push(0_u64);
        // e quantos trechos da grade não têm a folga: o atalho que só troca desses também não precisa dela
        let mut tight = vec![0_usize];
        let wide = Walker {
            radius: body.radius + slack,
            ..body
        };
        let loose = |line: &[Point]| slack == 0 || self.passes(line, tokens, wide).is_ok();
        for pair in raw.windows(2) {
            tight.push(tight[tight.len() - 1] + usize::from(!loose(pair)));
            let c = self.check(pair, tokens, body).map_or(u64::MAX / 4, |c| c.0);
            acc.push(acc[acc.len() - 1].saturating_add(c));
        }
        let fits = |a: usize, b: usize| {
            let line = [raw[a], raw[b]];
            self.check(&line, tokens, body)
                .is_ok_and(|c| c.0 <= acc[b] - acc[a])
                && (tight[b] - tight[a] == b - a || loose(&line))
        };
        let mut out = vec![raw[0]];
        let mut anchor = 0;
        for k in 2..raw.len() {
            if !fits(anchor, k) {
                out.push(raw[k - 1]);
                anchor = k - 1;
            }
        }
        out.push(raw[raw.len() - 1]);
        out
    }

    /// O caminho para o desenho: cortado a cada 25 cm, na altura do chão, com o tipo de cada ponto (normal,
    /// terreno difícil, além do passo ou recusado). O âmbar ("além do passo") segue o resultado do motor: com
    /// `Ok`, nenhum ponto; com `Over`, pelo menos o último. A conta do desenho, em f32 e com o terreno amostrado a
    /// cada 25 cm, só posiciona onde ele começa. Com `accepted`, a mesa aceita o gesto, e quem manda é
    /// ela: nada sai com o vermelho de quem foi recusado.
    pub fn drawn(&self, scene: &Scene, route: &Route, accepted: bool) -> (Vec<Vec3>, Vec<f32>) {
        let pts: Vec<(f32, f32)> = route
            .points
            .iter()
            .map(|p| (p.x() as f32 / 100.0, p.y() as f32 / 100.0))
            .collect();
        let line = crate::scene::path(&scene.regions, &pts);
        let refused = !accepted
            && matches!(
                route.outcome,
                Outcome::Refused(_)
                    | Outcome::NoRoom(_)
                    | Outcome::OnAlly
                    | Outcome::NoPath
                    | Outcome::Climb(_)
            );
        let k = scene
            .pieces
            .get(route.mover)
            .map_or(2.0, |p| p.support.climb_halves() as f32 * 0.5);
        let step = STEP_CM as f32;
        let mut spent = 0.0;
        let mut kinds = Vec::with_capacity(line.len());
        for (i, p) in line.iter().enumerate() {
            let hard = point((cm_of(p.x), cm_of(p.z))).is_some_and(|q| self.is_difficult(q));
            if i > 0 {
                let q = line[i - 1];
                let (dx, dz) = (p.x - q.x, p.z - q.z);
                spent +=
                    crate::math::sqrt(dx * dx + dz * dz) * 100.0 * if hard { 2.0 } else { 1.0 };
                spent += (p.y - q.y).max(0.0) * 100.0 * k;
            }
            let over = match route.outcome {
                Outcome::Over => spent > step + 0.5 || i + 1 == line.len(),
                _ => false,
            };
            kinds.push(if refused {
                KIND_REFUSED
            } else if over {
                KIND_OVER
            } else if hard {
                KIND_DIFFICULT
            } else {
                KIND_NORMAL
            });
        }
        (line, kinds)
    }

    /// O texto da régua, com os números do motor: o que anda, o que gasta e o que sobra do passo, ou por que não.
    pub fn ruler(&self, scene: &Scene, route: &Route) -> String {
        let m = |v: u64| comma(v as f64 / 100_000.0, 1);
        let step = u64::from(STEP_CM.unsigned_abs()) * 1000;
        let what = |by: Blocker| match by {
            Blocker::Wall(i) if self.is_scene_wall(i) => "um muro".to_owned(),
            Blocker::Wall(_) => "uma beira".to_owned(),
            Blocker::Token(k) => scene
                .pieces
                .get(
                    self.token_piece(scene, route.mover, k)
                        .unwrap_or(usize::MAX),
                )
                .map_or_else(|| "outra peça".to_owned(), |p| p.name.clone()),
        };
        let climb = if route.climb > 0 {
            format!(" · subida +{} m", m(route.climb))
        } else {
            String::new()
        };
        match (route.outcome, route.cost) {
            (Outcome::Ok, Some(cost)) => {
                let mut s = format!("anda {} m{climb}", m(route.length));
                let hard = cost - route.climb != route.length;
                if cost != route.length {
                    let why = match (hard, route.climb > 0) {
                        (true, true) => " (terreno difícil e subida)",
                        (true, false) => " (terreno difícil)",
                        _ => " (subida)",
                    };
                    s.push_str(&format!(" · gasta {} m{why}", m(cost)));
                }
                s.push_str(&format!(" · sobram {} m", m(step - cost)));
                s
            }
            (Outcome::Over, Some(cost)) => format!(
                "gasta {} m: passa {} m do passo de teste de {} m{climb}",
                m(cost),
                m(cost - step),
                m(step)
            ),
            (Outcome::Refused(by), _) => format!("o caminho bate em {}", what(by)),
            (Outcome::NoRoom(by), _) => format!("não cabe aí: {}", what(by)),
            (Outcome::Unseen, _) => "não dá para ver todo o chão do caminho".to_owned(),
            (Outcome::OnAlly, _) => "não dá para parar em cima de um aliado".to_owned(),
            (Outcome::Climb(c), _) => climb_text(c),
            (Outcome::Jump, Some(cost)) => {
                let Some(j) = route.jump.as_ref() else {
                    return "não achei caminho até aí".to_owned();
                };
                let mut s = format!(
                    "salta para baixo: queda de {} m · {} · anda {} m até o pouso{climb}",
                    comma(f64::from(j.down.height) / 100.0, 1),
                    fall_text(j.fall, self.plummet),
                    m(route.length)
                );
                if cost > step {
                    s.push_str(&format!(" · passa {} m do passo de teste", m(cost - step)));
                }
                s
            }
            _ => "não achei caminho até aí".to_owned(),
        }
    }
}

/// O que o motor recusou no caminho.
enum Refusal {
    Path(PathRefusal),
    Climb(ClimbRefusal),
}

/// O texto da recusa de subir ou descer, montado dos campos do `ClimbRefusal` (R73, A4; R74 e R75). No paredão, o
/// `rise` é a inclinação, e não uma altura: o número não aparece. Na descida, "saltar para baixo" é o botão que
/// liga o salto (G011).
pub fn climb_text(c: ClimbRefusal) -> String {
    let h = comma(f64::from(c.rise.unsigned_abs()) / 100.0, 1);
    match (c.steep, c.rise > 0) {
        (true, true) => "paredão: subir aqui é escalar".to_owned(),
        (true, false) => "paredão: descer aqui é saltar para baixo".to_owned(),
        (false, true) => format!("degrau de {h} m: alto demais para subir andando"),
        (false, false) => {
            format!("descida de {h} m: acima do que se desce andando (saltar para baixo)")
        }
    }
}

/// O comprimento do caminho em milésimos de centímetro, trecho a trecho pelo motor.
fn length(points: &[Point]) -> u64 {
    points
        .windows(2)
        .map(|w| length_millis(w[1].x() - w[0].x(), w[1].y() - w[0].y()))
        .fold(0_u64, u64::saturating_add)
}

/// A base da peça `p` no ponto `at`.
fn base(p: &Piece, at: Point) -> Option<Shape> {
    Shape::circle(at, p.radius).ok()
}

/// O lado do ataque da peça `attacker` contra a peça `target`, pelo motor (CB1 e CB2).
pub fn side(scene: &Scene, attacker: usize, target: usize) -> Option<Side> {
    let (a, t) = (scene.pieces.get(attacker)?, scene.pieces.get(target)?);
    let facing = Dir::new(t.dir.0, t.dir.1).ok()?;
    Some(attack_side(point(t.cm)?, facing, point(a.cm)?))
}

/// O setor do anel do lado: 0 frente, 1 flanco, 2 costas.
pub fn side_index(s: Side) -> u8 {
    match s {
        Side::Front => 0,
        Side::Flank => 1,
        Side::Rear => 2,
    }
}

/// O texto do lado do ataque.
pub fn side_text(s: Side) -> &'static str {
    match s {
        Side::Front => "ataque pela frente",
        Side::Flank => "ataque pelo flanco",
        Side::Rear => "ataque pelas costas",
    }
}

/// Para onde a peça olha depois de andar: a direção do último trecho, pelo motor; parada, a mesma.
pub fn facing_after(route: &Route, before: (i32, i32)) -> (i32, i32) {
    let n = route.points.len();
    if n < 2 {
        return before;
    }
    Dir::between(route.points[n - 2], route.points[n - 1]).map_or(before, Dir::components)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mesh::ring_sector;
    use crate::scene::{Art, TOKEN_R_CM, fixed};

    /// O corpo das peças da cena fixa.
    fn biped() -> Walker {
        Walker {
            radius: TOKEN_R_CM,
            steps: 170.into(),
            support: Support::Biped,
            swarm: false,
            over: false,
        }
    }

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
        point((x, y)).expect("ponto")
    }

    #[test]
    fn every_piece_stands_where_the_engine_lets_it() {
        let s = scene(60);
        let b = Board::new(&s);
        for i in 0..s.pieces.len() {
            let at = point(s.pieces[i].cm).expect("ponto");
            assert!(
                b.check(&[at, at], &b.tokens(&s, i), biped()).is_ok(),
                "a peça {i} em {:?} já invade algo",
                s.pieces[i].cm
            );
        }
    }

    /// Anda a rota em Ticks de `step` cm, recomeçando do centímetro inteiro em que parou: `false` se o que falta de um
    /// trecho passa a bater.
    fn walks(b: &Board, route: &[Point], step: f64) -> bool {
        let f = |q: Point| (f64::from(q.x()), f64::from(q.y()));
        let (mut at, mut next, mut left) = (route[0], 1, step);
        while next < route.len() {
            if b.check(&[at, route[next]], &[], biped()).is_err() {
                return false;
            }
            let ((x, y), (u, v)) = (f(at), f(route[next]));
            let long = (u - x).hypot(v - y);
            if long <= left {
                left -= long;
                at = route[next];
                next += 1;
            } else {
                let k = left / long;
                let on = |a: f64, b: f64| libm::round(a + (b - a) * k) as i32;
                at = p(on(x, u), on(y, v));
                left = step;
            }
        }
        true
    }

    /// As rotas com dobra se andam em vários Ticks sem bater num canto. Sem a folga, umas 7 em cada 100 batiam.
    #[test]
    fn the_route_holds_when_walked_tick_after_tick() {
        let mut s = scene(30);
        s.pieces.truncate(1);
        let b = Board::new(&s);
        let (w, h) = ((s.width * 100.0) as i32, (s.height * 100.0) as i32);
        let mut seed = 7_i64;
        let mut die = |n: i32| {
            seed = seed * 48_271 % 2_147_483_647;
            (seed % i64::from(n)) as i32
        };
        let mut bent = 0;
        for _ in 0..400 {
            let (start, goal) = (p(die(w), die(h)), p(die(w), die(h)));
            if b.check(&[start, start], &[], biped()).is_err() {
                continue;
            }
            s.pieces[0].cm = (start.x(), start.y());
            let step = 250.0 - f64::from(die(150));
            let Some(r) = b.route(&s, 0, goal) else {
                continue;
            };
            if !matches!(r.outcome, Outcome::Ok | Outcome::Over) || r.points.len() < 3 {
                continue;
            }
            bent += 1;
            assert!(walks(&b, &r.points, step), "{:?} de {step} cm", r.points);
        }
        assert!(bent > 40, "{bent} rotas com dobra");
    }

    /// A folga não fecha passagem: por um vão da largura exata da peça até 4 cm a mais, numa parede fina e num corredor de
    /// 3 m, há rota com ela sempre que há sem ela, e custa quase o mesmo. E o custo dito é o que o motor cobra dos pontos
    /// da rota, que são os que a página manda.
    #[test]
    fn the_slack_closes_no_passage() {
        let mut s = scene(30);
        s.pieces.truncate(1);
        s.ledges.clear();
        s.difficult.clear();
        let wall = s.walls[0];
        let m = |v: i32| v as f32 / 100.0;
        let bar = |a: (i32, i32), b: (i32, i32)| crate::scene::Wall {
            a: (m(a.0), m(a.1)),
            b: (m(b.0), m(b.1)),
            thickness: 0.0,
            ..wall
        };
        let good = |r: &Route| matches!(r.outcome, Outcome::Ok | Outcome::Over);
        let mut through = 0;
        for (thick, slant, off) in [10, 300]
            .into_iter()
            .flat_map(|t| [(t, 0, 0), (t, 0, 5), (t, 7, 1), (t, 30, 3), (t, 100, 8)])
        {
            for gap in 2 * TOKEN_R_CM..=2 * TOKEN_R_CM + 4 {
                let (x, y) = (800, 600 + off);
                let (far, low) = (x + thick, y + slant);
                s.walls = vec![
                    bar((x, 0), (x, y)),
                    bar((x, y), (far, low)),
                    bar((far, 0), (far, low)),
                    bar((x, y + gap), (x, 2000)),
                    bar((x, y + gap), (far, low + gap)),
                    bar((far, low + gap), (far, 2000)),
                ];
                let b = Board::new(&s);
                for (from, to) in [
                    ((735, y + 50), (far + 65, low + 50)),
                    ((740, y + 52), (far + 200, 900)),
                    ((400, 300), (far + 60, low + 51)),
                    ((300, 1000), (far + 300, 300)),
                    ((x + 20, y + 50), (far + 300, 300)),
                ] {
                    s.pieces[0].cm = from;
                    let ends = (p(from.0, from.1), p(to.0, to.1));
                    let bare = b.leg(&s, 0, ends, true, 0).filter(good);
                    let r = b.route(&s, 0, p(to.0, to.1)).filter(good);
                    assert_eq!(r.is_some(), bare.is_some(), "{thick} {gap} {from:?}");
                    let (Some(r), Some(bare)) = (r, bare) else {
                        continue;
                    };
                    through += 1;
                    let paid = b.check(&r.points, &[], biped()).ok().map(|c| c.0);
                    assert_eq!(r.cost, paid, "{:?}", r.points);
                    let (r, bare) = (r.cost.unwrap_or(0), bare.cost.unwrap_or(0));
                    assert!(r <= bare + 10_000, "{r} e {bare}, em {gap} de {from:?}");
                }
            }
        }
        // de longe, a busca da grade já pedia 3 cm de cada lado: por estes vãos só há rota de perto ou em reta
        assert!(through >= 30, "{through}");
    }

    #[test]
    fn the_route_leaves_the_room_through_the_door_and_the_engine_agrees() {
        let s = scene(30);
        let b = Board::new(&s);
        // Da primeira peça (no meio da sala de 9,6 a 13,2 m em x e 5,6 a 9,2 m em z) até o primeiro lugar livre
        // fora da sala, perto de (14,5 m; 10 m).
        let tokens = b.tokens(&s, 0);
        let mut spots: Vec<Point> = (0..60)
            .flat_map(|i| (0..40).map(move |j| p(i * 50, j * 50)))
            .filter(|q| !(900..=1400).contains(&q.x()) || !(500..=950).contains(&q.y()))
            .filter(|q| b.check(&[*q, *q], &tokens, biped()).is_ok())
            .collect();
        spots.sort_by_key(|q| (q.x() - 1450).pow(2) + (q.y() - 1000).pow(2));
        let goal = spots[0];
        let r = b.route(&s, 0, goal).expect("rota");
        assert!(matches!(r.outcome, Outcome::Ok | Outcome::Over), "{r:?}");
        assert_eq!(
            b.check(&r.points, &tokens, biped()).ok().map(|c| c.0),
            r.cost
        );
        assert_eq!(r.points.first(), point(s.pieces[0].cm).as_ref());
        assert_eq!(r.points.last(), Some(&goal));
        // Esticado: bem menos pontos que células.
        assert!(r.points.len() < 12, "{} pontos", r.points.len());
    }

    #[test]
    fn the_route_crosses_the_ally_and_does_not_stop_on_it() {
        let mut s = scene(3);
        s.walls.clear();
        s.pieces.truncate(3);
        for (i, (cm, side)) in [((300, 300), 0), ((500, 300), 0), ((500, 900), 1)]
            .into_iter()
            .enumerate()
        {
            s.pieces[i].cm = cm;
            s.pieces[i].side = side;
        }
        let b = Board::new(&s);
        let to = |goal: Point| b.route(&s, 0, goal).expect("rota");
        // em linha reta, por cima da aliada
        let r = to(p(700, 300));
        assert!(
            r.confirmable() && r.points == vec![p(300, 300), p(700, 300)],
            "{r:?}"
        );
        assert_eq!(to(p(400, 300)).points.last(), Some(&p(400, 300)));
        let r = to(p(500, 320));
        assert_eq!(r.outcome, Outcome::OnAlly);
        assert!(!r.confirmable());
        assert_eq!(b.ruler(&s, &r), "não dá para parar em cima de um aliado");
        // a do outro lado segue barrando
        assert!(matches!(
            to(p(500, 920)).outcome,
            Outcome::NoRoom(Blocker::Token(_))
        ));
        s.pieces[1].side = 1;
        let b = Board::new(&s);
        let r = b.route(&s, 0, p(700, 300)).expect("rota");
        assert!(r.points.len() > 2, "{r:?}");
    }

    #[cfg(feature = "mesa")]
    #[test]
    fn the_route_goes_by_the_chosen_points() {
        let mut s = scene(3);
        s.walls.clear();
        s.pieces.truncate(3);
        for (i, (cm, side)) in [((300, 300), 0), ((500, 300), 0), ((500, 900), 1)]
            .into_iter()
            .enumerate()
        {
            s.pieces[i].cm = cm;
            s.pieces[i].side = side;
        }
        let b = Board::new(&s);
        let on =
            |so_far: &[Point], goal, stop| b.route_on(&s, 0, so_far, goal, stop).expect("rota");
        // sem ponto nenhum, é a rota de sempre
        let straight = on(&[], p(700, 300), true);
        assert_eq!(Some(&straight), b.route(&s, 0, p(700, 300)).as_ref());
        // o desvio que a pessoa escolheu vale, mesmo com a reta livre, e o custo é o do caminho inteiro
        let by = on(&[], p(300, 600), false);
        let r = on(&by.points, p(700, 600), true);
        assert_eq!(r.points, [p(300, 300), p(300, 600), p(700, 600)]);
        assert_eq!((r.length, r.cost), (700_000, Some(700_000)));
        // passar por cima da aliada, sim; parar nela, não
        let over = on(&[], p(500, 300), false);
        assert!(over.confirmable(), "{over:?}");
        assert_eq!(on(&[], p(500, 300), true).outcome, Outcome::OnAlly);
        assert_eq!(on(&over.points, p(500, 300), true).outcome, Outcome::OnAlly);
        // fechar no último ponto não repete ponto
        assert_eq!(on(&by.points, p(300, 600), true).points, by.points);
        // o ponto em cima da inimiga não serve, e o desenho leva o caminho até ele
        let bad = on(&by.points, p(500, 900), false);
        assert!(!bad.confirmable() && bad.cost.is_none(), "{bad:?}");
        assert_eq!(bad.points[..2], by.points[..]);
        assert_eq!(bad.points.last(), Some(&p(500, 900)));
        // uma inimiga que chegou no meio do trecho antigo: o motor confere tudo, não só o trecho novo
        s.pieces[2].cm = (300, 450);
        let b = Board::new(&s);
        let r = b
            .route_on(&s, 0, &by.points, p(700, 600), true)
            .expect("rota");
        assert!(
            matches!(r.outcome, Outcome::Refused(Blocker::Token(_))),
            "{r:?}"
        );
    }

    #[test]
    fn a_goal_inside_a_wall_has_no_room() {
        let s = scene(30);
        let b = Board::new(&s);
        let w = s.walls[0];
        let mid = (
            libm::roundf((w.a.0 + w.b.0) * 50.0) as i32,
            libm::roundf((w.a.1 + w.b.1) * 50.0) as i32,
        );
        let r = b.route(&s, 0, p(mid.0, mid.1)).expect("rota");
        assert!(
            matches!(r.outcome, Outcome::NoRoom(Blocker::Wall(i)) if b.is_scene_wall(i)),
            "{r:?}"
        );
        assert!(!r.confirmable());
        // a mesa sabe o tamanho da peça: o que ela aceita não sai em vermelho
        let red = |accepted| {
            let (_, kinds) = b.drawn(&s, &r, accepted);
            kinds.contains(&KIND_REFUSED)
        };
        assert!(red(false) && !red(true));
    }

    #[test]
    fn difficult_ground_costs_double_and_the_ruler_says_so() {
        let s = scene(30);
        let b = Board::new(&s);
        // O lamaçal de 13 a 14 m em x, de 7,5 a 10 m em z: um caminho reto que o cruza inteiro.
        let mut t = s.clone();
        t.pieces[0].cm = (1350, 1100);
        let r = b.route(&t, 0, p(1350, 700)).expect("rota");
        if r.outcome == Outcome::Ok {
            let cost = r.cost.expect("custo");
            assert!(cost > r.length, "custo {cost} e comprimento {}", r.length);
            assert!(
                b.ruler(&t, &r).contains("terreno difícil"),
                "{}",
                b.ruler(&t, &r)
            );
        }
    }

    #[test]
    fn beyond_the_step_only_warns() {
        let r = Route {
            mover: 0,
            points: vec![p(0, 0), p(1000, 0)],
            length: 1_000_000,
            cost: Some(1_000_000),
            climb: 0,
            outcome: Outcome::Over,
            jump: None,
            inside: false,
        };
        assert!(r.confirmable());
        let s = scene(30);
        let b = Board::new(&s);
        assert_eq!(
            b.ruler(&s, &r),
            "gasta 10,0 m: passa 1,0 m do passo de teste de 9,0 m"
        );
    }

    #[test]
    fn the_amber_follows_the_engine() {
        // Uma reta que cruza a lama (140 cm, em dobro) e termina perto dos 9 m de custo: de 25 em 25 cm, a
        // conta do desenho erra a divisa, mas o âmbar só aparece quando o motor diz que passou do passo.
        let s = scene(30);
        let b = Board::new(&s);
        let mut seen = (false, false);
        for x0 in 700..=760 {
            let points = vec![p(x0, 970), p(1500, 970)];
            let cost = check_path(TOKEN_R_CM, &points, &[], &[], &b.difficult).expect("sem muros");
            let length = length_millis(1500 - x0, 0);
            assert!(cost > length, "a reta cruza a lama");
            let step = u64::from(STEP_CM.unsigned_abs()) * 1000;
            let outcome = if cost > step {
                Outcome::Over
            } else {
                Outcome::Ok
            };
            let r = Route {
                mover: 0,
                points,
                length,
                cost: Some(cost),
                climb: 0,
                outcome,
                jump: None,
                inside: false,
            };
            let (line, kinds) = b.drawn(&s, &r, false);
            assert_eq!(line.len(), kinds.len());
            match outcome {
                Outcome::Ok => {
                    seen.0 = true;
                    assert!(!kinds.contains(&KIND_OVER), "x0 {x0}: {}", b.ruler(&s, &r));
                }
                _ => {
                    seen.1 = true;
                    assert_eq!(kinds.last(), Some(&KIND_OVER), "x0 {x0}");
                }
            }
            if step - cost.min(step) == 10_000 {
                assert!(
                    b.ruler(&s, &r).ends_with("sobram 0,1 m"),
                    "{}",
                    b.ruler(&s, &r)
                );
                assert!(!kinds.contains(&KIND_OVER));
            }
        }
        assert_eq!(seen, (true, true));
    }

    #[test]
    fn with_no_grid_route_the_straight_line_is_tried() {
        // A grade toda fechada (só abre perto da origem e do alvo): a busca não acha nada, e a linha reta, que o
        // motor aceita, vale.
        let s = scene(30);
        let mut b = Board::new(&s);
        b.clear[0] = RefCell::new(Some(Rc::new(Clear::shut((b.cols, b.rows), TOKEN_R_CM))));
        let start = s.pieces[0].cm;
        let r = b.route(&s, 0, p(start.0 + 80, start.1)).expect("rota");
        assert_eq!(r.outcome, Outcome::Ok, "{r:?}");
        assert_eq!(r.points.len(), 2);
    }

    #[test]
    fn the_ring_sector_matches_the_engine_side() {
        // A frente gira de 15 em 15 graus; o atacante gira em volta, de 15 em 15 graus, e a 1 grau de cada lado
        // das quatro linhas (45° e 135° para cada lado). O desenho pinta o mesmo setor que o motor diz.
        let deg = core::f32::consts::PI / 180.0;
        let mut checked = 0;
        for f in (0..360).step_by(15) {
            let fa = f as f32 * deg;
            let dir = crate::scene::dir_from_angle(fa);
            let facing = Dir::new(dir.0, dir.1).expect("direção");
            let (fx, fz) = {
                let (x, z) = (dir.0 as f32, dir.1 as f32);
                let l = crate::math::sqrt(x * x + z * z);
                (x / l, z / l)
            };
            let base = crate::math::atan2(dir.1 as f32, dir.0 as f32);
            let mut offsets: Vec<f32> = (0..360).step_by(15).map(|o| o as f32).collect();
            for line in [45.0, 135.0, 225.0, 315.0] {
                offsets.push(line - 1.0);
                offsets.push(line + 1.0);
            }
            for o in offsets {
                if (o % 45.0 == 0.0) && (o % 90.0 != 0.0) {
                    continue; // em cima da linha: o f32 não garante o empate (testado à parte)
                }
                let a = base + o * deg;
                let (vx, vz) = (crate::math::cos(a) * 300.0, crate::math::sin(a) * 300.0);
                let attacker = p(
                    1000 + libm::roundf(vx) as i32,
                    1000 + libm::roundf(vz) as i32,
                );
                let engine = side_index(attack_side(p(1000, 1000), facing, attacker));
                let v = ((attacker.x() - 1000) as f32, (attacker.y() - 1000) as f32);
                assert_eq!(
                    ring_sector((fx, fz), v),
                    engine,
                    "frente {f}°, atacante a {o}° da frente"
                );
                checked += 1;
            }
        }
        assert_eq!(checked, 24 * 28);
    }

    #[test]
    fn on_the_exact_lines_the_tie_goes_to_the_defender() {
        // Em cima das linhas, com vetores inteiros: o motor dá a frente nos 45° e o flanco nos 135° (CB2), e a
        // conta do anel, sem normalizar, dá o mesmo.
        for f in [(1, 0), (0, 1), (-1, 0), (0, -1), (1, 1), (-1, 1), (3, 1)] {
            let facing = Dir::new(f.0, f.1).expect("direção");
            // girar 45° em inteiros: (x - y, x + y) e (x + y, y - x); girar 135°: (-x - y, x - y) e (y - x, -x - y).
            let (x, y) = f;
            for v in [(x - y, x + y), (x + y, y - x)] {
                let front = attack_side(p(0, 0), facing, p(v.0 * 100, v.1 * 100));
                assert_eq!(front, Side::Front, "{f:?} {v:?}");
                let ring = ring_sector(
                    (x as f32, y as f32),
                    ((v.0 * 100) as f32, (v.1 * 100) as f32),
                );
                assert_eq!(ring, 0);
            }
            for v in [(-x - y, x - y), (y - x, -x - y)] {
                let flank = attack_side(p(0, 0), facing, p(v.0 * 100, v.1 * 100));
                assert_eq!(flank, Side::Flank, "{f:?} {v:?}");
                let ring = ring_sector(
                    (x as f32, y as f32),
                    ((v.0 * 100) as f32, (v.1 * 100) as f32),
                );
                assert_eq!(ring, 1);
            }
        }
    }

    #[test]
    fn the_side_text_comes_from_the_engine() {
        let mut s = scene(30);
        s.pieces[1].cm = (1000, 1000);
        s.pieces[1].dir = (1, 0);
        s.pieces[0].cm = (1300, 1000);
        assert_eq!(side(&s, 0, 1), Some(Side::Front));
        s.pieces[0].cm = (1000, 1300);
        assert_eq!(side(&s, 0, 1), Some(Side::Flank));
        s.pieces[0].cm = (700, 1000);
        assert_eq!(side(&s, 0, 1), Some(Side::Rear));
        assert_eq!(side_text(Side::Rear), "ataque pelas costas");
    }

    #[test]
    fn after_moving_the_piece_faces_the_last_step() {
        let r = Route {
            mover: 0,
            points: vec![p(0, 0), p(300, 0), p(300, 200)],
            length: 0,
            cost: Some(0),
            climb: 0,
            outcome: Outcome::Ok,
            jump: None,
            inside: false,
        };
        assert_eq!(facing_after(&r, (1, 0)), (0, 1));
    }
}
