//! CB7: quem a área atinge, e quanto do corpo dela fica dentro.
//!
//! A área é um dos moldes do Arcano (`regras.json`, `arcano.moldes.lista`): a Explosão (círculo), o Leque (setor
//! de 60° a partir de quem lança) e a Linha (faixa de 1 m de largura). O motor mede a fração da base da peça que
//! fica dentro, em milésimos, e a faixa de dano sai dela (T175): mais de 50%, inteiro; mais de 10%, metade; até
//! 10%, metade com teste leve; nada dentro, fora.
//!
//! O Leque e a Linha nascem na frente da base de quem lança, na direção dada, e o comprimento conta dali (R70):
//! quem lança nunca fica na própria área. A Explosão nasce no centro dela. A borda da área conta (P2), menos a
//! de trás do Leque e da Linha (o ápice, e a linha que passa pelo início): ela passa na frente de quem lança, e
//! nenhum ponto da base dele fica à frente dela.
//!
//! A fração é contada numa grade fixa de 32 × 32 pontos sobre a caixa da base (os centros das células), com as
//! contas em inteiros escalados por 64: a mesma peça na mesma área dá sempre a mesma contagem, em qualquer máquina.
//! A resolução é de cerca de um milésimo da caixa; uma peça com menos que isso dentro conta como fora.
//!
//! O muro tapa a área (CB7): com a visão do mapa (`fraction_seen`), um ponto da base só conta se o raio da origem
//! da área até ele passa livre, pela mesma regra da linha de visão (`sight`). A origem é o centro da Explosão ou a
//! frente de quem lança. Sem a visão (`fraction_inside`), nenhum muro conta: é o caso de o Mestre desligar a regra.
//!
//! Com altura (5d-1; R80, GitLab 197): a área no chão acompanha o chão de cada ponto e pega até uma altura acima
//! dele, que quem chama dá (`fraction_on_ground`; o número é do autor, GitLab 196). Um ponto da base só conta se,
//! ali, o corpo da peça (do pé ao pé mais a altura) cruza a faixa do chão ao chão mais a altura da área. O degrau
//! não barra a área: só o muro, como sem altura.
//!
//! Quem voa (R80, GitLab 196) fica a pelo menos 50 cm do chão e nunca é pego por área no chão, qualquer que seja a
//! altura dela: só por volume. A área de contato (tremor, ácido, gelo, eletricidade) tem altura 0 e pega só quem
//! toca o chão; a que pega acima do chão (fogo e lava, espinhos, frio intenso) vai a 50 cm, salvo quando a Arte
//! disser outro número (GitLab 202).

use std::cmp::Ordering;

use crate::GridError;
use crate::geometry::{Dir, Point, REACH_MAX, Shape};
use crate::ground::Ground;
use crate::rules::{AREA_FULL_ABOVE_MILLIS, AREA_HALF_ABOVE_MILLIS};
use crate::sight::{Sight, Viewer};

/// A altura da área de contato (R80, GitLab 196): tremor, ácido, gelo, eletricidade. Pega só quem toca o chão.
pub const AREA_CONTACT_CM: i32 = 0;

/// A altura padrão da área no chão que pega acima dele (R80, GitLab 202): fogo e lava, espinhos, frio intenso,
/// até 50 cm, salvo quando a Arte disser outro número.
pub const AREA_ABOVE_GROUND_CM: i32 = 50;

/// O corpo da peça para a área no chão: o pé e a altura do corpo (cm) e se ela voa.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Standing {
    /// O pé, em cm absolutos.
    pub foot: i32,
    /// A altura do corpo, em cm (com piso de 1 cm).
    pub height: i32,
    /// A peça voa: a área no chão não a pega (R80, GitLab 196).
    pub flying: bool,
}

/// Pontos por lado da grade de amostra.
const SAMPLES: i128 = 32;

/// A escala das contas da amostra: o dobro de `SAMPLES`, para os centros das células caírem em inteiros.
const SCALE: i128 = 2 * SAMPLES;

/// Uma área no chão, já com as medidas em centímetros a partir da origem dela.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Area {
    /// A Explosão: o círculo de centro e raio dados.
    Burst {
        /// O centro.
        center: Point,
        /// O raio.
        radius: i32,
    },
    /// O Leque: o setor de 60° (30° para cada lado da direção) a partir do ápice, até o raio dado.
    Fan {
        /// O ápice (a frente de quem lança, `front_of`).
        apex: Point,
        /// A direção do meio do leque.
        dir: Dir,
        /// O comprimento a partir do ápice.
        radius: i32,
    },
    /// A Linha: a faixa que sai do início na direção dada, com o comprimento e a largura dados.
    Line {
        /// O início (a frente de quem lança, `front_of`).
        start: Point,
        /// A direção.
        dir: Dir,
        /// O comprimento a partir do início.
        length: i32,
        /// A largura total (1 m na Linha do livro), centrada no eixo.
        width: i32,
    },
}

fn check_len(v: i32) -> Result<i32, GridError> {
    if (0..=REACH_MAX).contains(&v) {
        Ok(v)
    } else {
        Err(GridError::BadReach)
    }
}

impl Area {
    /// A Explosão de raio `radius` em `center`.
    pub fn burst(center: Point, radius: i32) -> Result<Self, GridError> {
        Ok(Self::Burst {
            center,
            radius: check_len(radius)?,
        })
    }

    /// O Leque de quem lança, com a base `caster`, na direção `dir`: o ápice fica na frente da base (`front_of`,
    /// R70) e o raio é o comprimento do molde, contado dali.
    pub fn fan_from(caster: Shape, dir: Dir, length: i32) -> Result<Self, GridError> {
        Ok(Self::Fan {
            apex: front_of(caster, dir)?,
            dir,
            radius: check_len(length)?,
        })
    }

    /// A Linha de quem lança, com a base `caster`, na direção `dir`: começa na frente da base (`front_of`, R70),
    /// com o comprimento contado dali e a largura total `width`.
    pub fn line_from(caster: Shape, dir: Dir, length: i32, width: i32) -> Result<Self, GridError> {
        Ok(Self::Line {
            start: front_of(caster, dir)?,
            dir,
            length: check_len(length)?,
            width: check_len(width)?,
        })
    }

    /// A origem: o centro da Explosão, o ápice do Leque ou o início da Linha. É dela que o muro tapa (CB7).
    pub fn origin(self) -> Point {
        match self {
            Self::Burst { center, .. } => center,
            Self::Fan { apex, .. } => apex,
            Self::Line { start, .. } => start,
        }
    }

    /// O ponto escalado `(x, y)` (coordenadas vezes `SCALE`) está dentro da área, borda incluída (P2).
    fn contains_scaled(self, x: i128, y: i128) -> bool {
        match self {
            Self::Burst { center, radius } => {
                let (dx, dy) = (x - scaled(center.x()), y - scaled(center.y()));
                let r = scaled(radius);
                dx * dx + dy * dy <= r * r
            }
            Self::Fan { apex, dir, radius } => {
                let (vx, vy) = (x - scaled(apex.x()), y - scaled(apex.y()));
                let r = scaled(radius);
                if vx * vx + vy * vy > r * r {
                    return false;
                }
                let (fx, fy) = dir_i128(dir);
                let d = fx * vx + fy * vy;
                let c = fx * vy - fy * vx;
                // dentro de 30° para cada lado: d > 0 e tan² <= 1/3, ou seja 3c² <= d²; o ápice é a frente de
                // quem lança e fica fora (R70)
                d > 0 && 3 * c * c <= d * d
            }
            Self::Line {
                start,
                dir,
                length,
                width,
            } => {
                let (vx, vy) = (x - scaled(start.x()), y - scaled(start.y()));
                let (fx, fy) = dir_i128(dir);
                let n = fx * fx + fy * fy;
                let d = fx * vx + fy * vy;
                let c = fx * vy - fy * vx;
                // a meia largura escalada é exata (SCALE é par): largura ímpar não perde o meio centímetro
                let (l, w) = (scaled(length), scaled(width) / 2);
                // d > 0: a linha de trás passa na frente de quem lança e fica fora (R70)
                d > 0 && d * d <= l * l * n && c * c <= w * w * n
            }
        }
    }
}

fn scaled(v: i32) -> i128 {
    i128::from(v) * SCALE
}

fn dir_i128(d: Dir) -> (i128, i128) {
    let (x, y) = d.components();
    (i128::from(x), i128::from(y))
}

/// R70: a frente da base na direção `dir`, onde o Leque e a Linha nascem. É o ponto da borda mais à frente: a
/// ponta do eixo mais à frente (o meio do eixo, se as duas pontas estão igualmente à frente) mais o raio na
/// direção. Cada coordenada é arredondada para fora, no sentido da direção (menos de 1,5 cm por eixo, contando o
/// meio centímetro do meio do eixo): assim nenhum ponto da base fica mais à frente que a origem. A borda pode
/// coincidir com ela (direção 3-4-5 numa cápsula de lado, por exemplo, em que nada arredonda), e por isso o Leque
/// e a Linha não contam a borda de trás: quem lança fica fora da própria área, qualquer que seja a base.
pub fn front_of(base: Shape, dir: Dir) -> Result<Point, GridError> {
    let (a, b) = base.axis();
    let (fx, fy) = dir.components();
    let ahead = |p: Point| i64::from(p.x()) * i64::from(fx) + i64::from(p.y()) * i64::from(fy);
    // a ponta mais à frente, em dobro: o meio do eixo pode cair no meio centímetro
    let (sx2, sy2) = match ahead(a).cmp(&ahead(b)) {
        Ordering::Greater => (2 * i64::from(a.x()), 2 * i64::from(a.y())),
        Ordering::Less => (2 * i64::from(b.x()), 2 * i64::from(b.y())),
        Ordering::Equal => (
            i64::from(a.x()) + i64::from(b.x()),
            i64::from(a.y()) + i64::from(b.y()),
        ),
    };
    let n = i128::from(fx) * i128::from(fx) + i128::from(fy) * i128::from(fy);
    let r = i128::from(base.radius());
    let coord = |s2: i64, f: i32| -> Result<i32, GridError> {
        // |r·f| / |dir| arredondado para cima: k² · n >= r² · f², com k o menor inteiro assim
        let q = r * r * i128::from(f) * i128::from(f);
        let floor = u128::try_from(q / n)
            .map_err(|_| GridError::Overflow)?
            .isqrt();
        let mut k = i64::try_from(floor).map_err(|_| GridError::Overflow)?;
        if i128::from(k) * i128::from(k) * n < q {
            k += 1;
        }
        let v = match f.cmp(&0) {
            Ordering::Greater => s2.div_euclid(2) + s2.rem_euclid(2) + k,
            Ordering::Less => s2.div_euclid(2) - k,
            Ordering::Equal => s2.div_euclid(2),
        };
        i32::try_from(v).map_err(|_| GridError::OutOfMap)
    };
    Point::new(coord(sx2, fx)?, coord(sy2, fy)?)
}

/// O ponto escalado está dentro da base (o eixo engordado pelo raio).
fn base_contains_scaled(base: Shape, x: i128, y: i128) -> bool {
    let (a, b) = base.axis();
    let (ax, ay, bx, by) = (scaled(a.x()), scaled(a.y()), scaled(b.x()), scaled(b.y()));
    let r = scaled(base.radius());
    let (abx, aby) = (bx - ax, by - ay);
    let (apx, apy) = (x - ax, y - ay);
    let den = abx * abx + aby * aby;
    let t = apx * abx + apy * aby;
    let r2 = r * r;
    if den == 0 || t <= 0 {
        return apx * apx + apy * apy <= r2;
    }
    if t >= den {
        let (bpx, bpy) = (x - bx, y - by);
        return bpx * bpx + bpy * bpy <= r2;
    }
    // |ap|² - t²/den <= r², multiplicado por den
    (apx * apx + apy * apy) * den - t * t <= r2 * den
}

/// CB7: a fração da base dentro da área, em milésimos (de 0 a 1000), arredondada para cima: assim as faixas
/// (mais de 10%, mais de 50%) saem exatas, porque o teto passa de um inteiro só quando a fração passa dele.
/// Nenhum muro conta (o Mestre desligou a regra, ou o mapa não tem muro).
pub fn fraction_inside(base: Shape, area: Area) -> u32 {
    fraction(base, area, None, None)
}

/// CB7 com o muro: como `fraction_inside`, mas um ponto da base só conta se o raio da origem da área até ele
/// passa livre dos muros de `sight` (a regra da linha de visão: o muro tapa o raio que encosta nele).
pub fn fraction_seen(base: Shape, area: Area, sight: &Sight) -> u32 {
    fraction(base, area, Some(sight), None)
}

/// O corpo da peça e a altura que a área pega acima do chão, para a conta com altura.
#[derive(Clone, Copy)]
struct Reach<'g> {
    ground: Option<&'g Ground>,
    foot: i64,
    top: i64,
    area_height: i64,
}

/// CB7 com o chão (5d-1; R80, GitLab 197): como `fraction_seen` (ou `fraction_inside`, sem `sight`), mas um ponto
/// da base só conta se, ali, o corpo da peça cruza a faixa da área: do chão sob o ponto ao chão mais
/// `area_height` (cm, de quem chama: a altura da área é do autor, GitLab 196), bordas incluídas (P2).
///
/// - O corpo vai do pé ao pé mais `height` (com piso de 1 cm). O pé que conta é o maior entre o dado e o chão sob
///   as pontas do eixo da base (o [`Ground::surface_ceil`], ou 0 sem chão, como na elevação): ninguém fica abaixo
///   do chão.
/// - O chão sob o ponto é o do ponto da amostra arredondado ao centímetro mais perto (o meio para cima), com a
///   altura do nível ali arredondada para cima, como o pé de quem está de pé ([`Ground::surface_ceil`]): assim
///   quem está de pé na rampa toca o chão da área mesmo com a altura 0. O corpo cruza a faixa se o pé não passa
///   do chão mais a altura da área e o topo alcança o chão.
/// - Sem chão (`None`), o chão é 0 em todo ponto. O degrau não barra a área; o muro barra como em `fraction_seen`.
/// - Com a altura 0 ([`AREA_CONTACT_CM`]), a área pega só o corpo que toca o chão. Mais altura nunca pega menos.
/// - Quem voa (`body.flying`, R80, GitLab 196) dá 0, qualquer que seja a altura da área: área no chão não pega quem
///   voa, só volume.
///
/// Erro: `GridError::BadReach` se `area_height` sai de 0 a `REACH_MAX`.
pub fn fraction_on_ground(
    base: Shape,
    body: Standing,
    area: Area,
    ground: Option<&Ground>,
    sight: Option<&Sight>,
    area_height: i32,
) -> Result<u32, GridError> {
    let area_height = i64::from(check_len(area_height)?);
    if body.flying {
        return Ok(0);
    }
    let Standing { foot, height, .. } = body;
    let ground = ground.filter(|g| !g.is_flat());
    let (a, b) = base.axis();
    let raised = ground.map_or(foot.max(0), |g| {
        foot.max(g.surface_ceil(a)).max(g.surface_ceil(b))
    });
    let foot = i64::from(raised);
    let reach = Reach {
        ground,
        foot,
        top: foot + i64::from(height.max(1)),
        area_height,
    };
    Ok(fraction(base, area, sight, Some(reach)))
}

/// A [`fraction_on_ground`] do corpo de `who`, com a base redonda. No teto, o corpo vai do teto para baixo; na parede, é a faixa que sai
/// dela (ADR 0024, seção 5). A área no chão só o pega na altura a que ele desce. `flying` só vale para quem está de pé.
///
/// Erro: `GridError::BadReach` se `area_height` sai de 0 a `REACH_MAX`.
pub fn fraction_of_body(
    (who, flying): (Viewer, bool),
    area: Area,
    ground: Option<&Ground>,
    sight: Option<&Sight>,
    area_height: i32,
) -> Result<u32, GridError> {
    if !who.is_up() {
        let body = Standing {
            foot: who.foot,
            height: who.height,
            flying,
        };
        let base = Shape::circle(who.pos, who.radius)?;
        return fraction_on_ground(base, body, area, ground, sight, area_height);
    }
    let area_height = i64::from(check_len(area_height)?);
    let ground = ground.filter(|g| !g.is_flat());
    let (foot, top) = who.span(ground);
    let reach = Reach {
        ground,
        foot: i64::from(foot),
        top: i64::from(top),
        area_height,
    };
    Ok(body_fraction(who, area, sight, Some(reach)))
}

/// A fração do corpo de `who` dentro da área que é um volume, a partir da altura `from` (da mais baixa à mais alta, em cm absolutos): a de
/// quem lança, ou a do ponto onde ela estoura. É a da régua do Mestre (ADR 0024, resposta 6).
///
/// Quem está de pé entra pela conta no plano ([`fraction_seen`]). Quem está na parede ou no teto entra na Explosão e no Leque se está dentro
/// do raio, contado também na altura; e na Linha, só se o corpo cruza a altura dela.
pub fn fraction_in_volume(
    who: Viewer,
    area: Area,
    (low, high): (i32, i32),
    ground: Option<&Ground>,
    sight: Option<&Sight>,
) -> u32 {
    if !who.is_up() {
        return Shape::circle(who.pos, who.radius).map_or(0, |b| fraction(b, area, sight, None));
    }
    let wide = i64::from;
    let (foot, top) = who.span(ground);
    let gap = (wide(foot) - wide(high)).max(wide(low) - wide(top)).max(0);
    // o que sobra do raio na altura do corpo
    let left = |radius: i32| {
        let r = wide(radius);
        let s = u64::try_from(r * r - gap * gap).ok()?;
        i32::try_from(s.isqrt()).ok()
    };
    let cut = match area {
        Area::Burst { center, radius } => left(radius).map(|radius| Area::Burst { center, radius }),
        Area::Fan { apex, dir, radius } => {
            left(radius).map(|radius| Area::Fan { apex, dir, radius })
        }
        Area::Line { .. } => (gap == 0).then_some(area),
    };
    cut.map_or(0, |area| body_fraction(who, area, sight, None))
}

/// A [`fraction`] de quem está na parede ou no teto.
fn body_fraction(who: Viewer, area: Area, sight: Option<&Sight>, reach: Option<Reach>) -> u32 {
    let Some((least, most)) = who.strip_box() else {
        let base = Shape::circle(who.pos, who.radius);
        return base.map_or(0, |b| fraction(b, area, sight, reach));
    };
    let inside = |x: i128, y: i128| who.covers_scaled((x, y), SCALE);
    let sides = (most.0 - least.0, most.1 - least.1);
    sampled((least, sides, &inside), area, sight, reach)
}

fn fraction(base: Shape, area: Area, sight: Option<&Sight>, reach: Option<Reach>) -> u32 {
    let (a, b) = base.axis();
    let r = i128::from(base.radius());
    let min_x = i128::from(a.x().min(b.x())) - r;
    let min_y = i128::from(a.y().min(b.y())) - r;
    let span_x = i128::from(a.x().abs_diff(b.x())) + 2 * r;
    let span_y = i128::from(a.y().abs_diff(b.y())) + 2 * r;
    let inside = |x: i128, y: i128| base_contains_scaled(base, x, y);
    sampled(
        ((min_x, min_y), (span_x, span_y), &inside),
        area,
        sight,
        reach,
    )
}

/// Um corpo para a amostra: o canto e os lados da caixa dele, e se o ponto escalado está nele.
type Sampled<'a> = ((i128, i128), (i128, i128), &'a dyn Fn(i128, i128) -> bool);

fn sampled(
    ((min_x, min_y), (span_x, span_y), inside): Sampled<'_>,
    area: Area,
    sight: Option<&Sight>,
    reach: Option<Reach>,
) -> u32 {
    // os muros que podem tapar: os que encostam na caixa que junta a origem e a base (todo raio fica nela)
    let o = area.origin();
    let (ox, oy) = (i128::from(o.x()), i128::from(o.y()));
    let near = sight.map_or_else(Vec::new, |s| {
        s.walls_in_box(
            min_x.min(ox),
            (min_x + span_x).max(ox),
            min_y.min(oy),
            (min_y + span_y).max(oy),
        )
    });
    let seen = |x: i128, y: i128| match sight {
        Some(s) if !near.is_empty() => {
            s.clear_scaled(&near, (scaled(o.x()), scaled(o.y())), (x, y), SCALE)
        }
        _ => true,
    };
    // a faixa da área no ponto: o chão sob o ponto arredondado ao centímetro, e o corpo cruzando do chão ao chão
    // mais a altura da área
    let levels = match reach {
        Some(Reach {
            ground: Some(g), ..
        }) => {
            let corner = |x: i128, y: i128| {
                let c = |v: i128| i32::try_from(v).unwrap_or(0);
                Point::new(c(x), c(y)).ok()
            };
            // os pontos da amostra ficam dentro da caixa da base, e arredondados ao centímetro mais perto não saem
            // dela (a caixa tem cantos inteiros)
            match (corner(min_x, min_y), corner(min_x + span_x, min_y + span_y)) {
                (Some(lo), Some(hi)) => g.levels_near(lo, hi),
                _ => (0..g.levels().len()).collect(),
            }
        }
        _ => Vec::new(),
    };
    // o atalho: com o chão de todo ponto entre `lo` e `hi` (os níveis por perto e o chão de fora, 0), o corpo
    // que cruza a faixa nos dois extremos cruza em todo ponto, e o que não alcança nenhum dos dois não cruza em
    // nenhum; só o resto olha ponto a ponto
    let shortcut = reach.and_then(|r| {
        let (lo, hi) = r.ground.map_or((0, 0), |g| {
            levels.iter().fold((0_i64, 0_i64), |(lo, hi), &i| {
                let (a, b) = g.levels()[i].z_range();
                (lo.min(i64::from(a)), hi.max(i64::from(b)))
            })
        });
        if r.foot <= lo + r.area_height && r.top >= hi {
            Some(true)
        } else if r.foot > hi + r.area_height || r.top < lo {
            Some(false)
        } else {
            None
        }
    });
    let reached = |x: i128, y: i128| match (reach, shortcut) {
        (None, _) => true,
        (Some(_), Some(all)) => all,
        (Some(r), None) => {
            let floor = r.ground.map_or(0, |g| {
                let round = |v: i128| i32::try_from((v + SCALE / 2).div_euclid(SCALE)).ok();
                match (round(x), round(y)) {
                    (Some(px), Some(py)) => {
                        Point::new(px, py).map_or(0, |q| g.surface_ceil_in(&levels, q))
                    }
                    _ => 0,
                }
            });
            let floor = i64::from(floor);
            r.foot <= floor + r.area_height && r.top >= floor
        }
    };
    let (mut in_base, mut in_area) = (0i128, 0i128);
    for i in 0..SAMPLES {
        let x = SCALE * min_x + (2 * i + 1) * span_x;
        for j in 0..SAMPLES {
            let y = SCALE * min_y + (2 * j + 1) * span_y;
            if inside(x, y) {
                in_base += 1;
                if area.contains_scaled(x, y) && reached(x, y) && seen(x, y) {
                    in_area += 1;
                }
            }
        }
    }
    if in_base == 0 {
        // não acontece: o eixo é uma diagonal da caixa, e as amostras da diagonal caem nele (mesmo com raio zero);
        // fica só para não dividir por zero
        return 0;
    }
    u32::try_from((in_area * 1000 + in_base - 1) / in_base).unwrap_or(1000)
}

/// A faixa de dano pela fração do corpo dentro da área (CB7, T175).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum AreaBand {
    /// Nada dentro: a área não pega.
    Out,
    /// Até 10% dentro: metade do dano, com teste leve (dificuldade 5) para não tomar nada.
    Light,
    /// Mais de 10% e até 50%: metade do dano.
    Half,
    /// Mais de 50%: o dano inteiro.
    Full,
}

/// A faixa de uma fração em milésimos. Depois dela, quem ainda pode sair rola o teste do livro e, se passar,
/// desce um degrau (T175): isso é da resolução do dano, não da geometria.
pub fn band(millis: u32) -> AreaBand {
    if millis == 0 {
        AreaBand::Out
    } else if millis <= AREA_HALF_ABOVE_MILLIS {
        AreaBand::Light
    } else if millis <= AREA_FULL_ABOVE_MILLIS {
        AreaBand::Half
    } else {
        AreaBand::Full
    }
}
