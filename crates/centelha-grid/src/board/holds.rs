//! Quem escala, e o apoio de quem está fora do chão (ADR 0024): a parede ou o teto.
//!
//! O `pos` continua sendo um ponto do chão: na parede, onde a base encosta nela; no teto, embaixo do centro. Na parede quem manda é
//! o apoio, e o `pos` sai dele por uma conta só ([`foot`]): a leitura e o evento que não batem com ela são recusados.
//!
//! Só se guarda a peça que tem escalada, que é dada ao pôr a peça. Quem a leva de um apoio a outro é a ordem por trechos
//! ([`super::climbs`]). O que a vista dos jogadores diz daqui está em `super::shown`.

use super::{Board, BoardError, EventKind, MAX_PIECES, Piece, flag, len_max, vitals};
use crate::clock::{ById, Pace};
use crate::codec::{Reader, Writer};
use crate::geometry::{COORD_MAX, Dir, Point, REACH_MAX, dist2_segment_segment};
use crate::ground::Ground;
use crate::hash::Canonical;
use crate::map::{DoorState, Map, Room};
use crate::path::Wall;
use crate::run::{Part, Run, Runs};
use crate::stance::Stance;

/// Até onde se sobe o muro sem topo num mapa sem teto, em cm do chão: a altura em que a tela o desenha.
pub const BARE_WALL_CM: i32 = 200;

/// O menor tamanho no arquivo: o número, os três passos, se vai ao teto e o apoio, um byte cada.
const CLIMBER_MIN: usize = 6;

/// A face de um muro, para quem vai de `de` a `ate` no mapa, que tem o y para baixo.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Face {
    /// A da esquerda.
    Left,
    /// A da direita.
    Right,
}

/// O apoio de quem está fora do chão.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hold {
    /// Numa parede.
    Wall {
        /// O muro, no mapa do Mestre.
        wall: usize,
        /// A face.
        face: Face,
        /// Quanto o centro da base está ao longo do muro, em cm da ponta `de`.
        along: i32,
        /// A altura do centro da base, em cm absolutos.
        z: i32,
        /// Para onde a peça olha no plano da parede: ao longo do muro e para cima.
        facing: Dir,
    },
    /// No teto. A direção é a da peça, vista de cima.
    Ceiling {
        /// A altura do teto, em cm absolutos.
        z: i32,
    },
}

/// Como a peça escala: vem da ficha quando ela é posta.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Climbing {
    /// Os passos na parede e no teto. O de batalha é de pelo menos 1.
    pub pace: Pace,
    /// Pode ir ao teto.
    pub ceiling: bool,
}

impl Climbing {
    /// Os passos estão nos limites.
    pub fn is_valid(&self) -> bool {
        let Pace {
            movement_cm,
            dash_cm,
            run_cm,
        } = self.pace;
        (1..=REACH_MAX).contains(&movement_cm)
            && [dash_cm, run_cm]
                .iter()
                .all(|v| (0..=REACH_MAX).contains(v))
    }
}

/// Uma peça que escala.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Climber {
    /// Como escala.
    pub climbing: Climbing,
    /// Onde se apoia. `None` no chão.
    pub hold: Option<Hold>,
}

/// O ponto do chão em que a base de raio `radius` encosta no muro, com o centro a `along` cm da ponta `de`: dos inteiros em que ela não
/// o invade, o mais perto do lugar exato; no empate, o de menor y e, depois, o de menor x. `None` se o muro não chega até `along`, ou fora das coordenadas.
pub fn foot(wall: &Wall, face: Face, along: i32, radius: i32) -> Option<Point> {
    let (a, b) = (wall.a(), wall.b());
    let (dx, dy) = (b.x() - a.x(), b.y() - a.y());
    if radius < 1 || (dx == 0) == (dy == 0) {
        return foot_askew(wall, face, along, radius);
    }
    // no muro a prumo com os eixos, que é quase todo muro, a conta é de soma
    if !(0..=dx.abs().max(dy.abs())).contains(&along) {
        return None;
    }
    let out = (2 * radius + wall.thickness() + 1).div_euclid(2);
    let out = if face == Face::Right { out } else { -out };
    let (ux, uy) = (dx.signum(), dy.signum());
    Point::new(a.x() + along * ux - out * uy, a.y() + along * uy + out * ux).ok()
}

/// O `pos` de quem está no lugar `along` do muro `wall` do mapa: o [`foot`] na parede inteira, que pode continuar em outros muros da mesma
/// reta. É o que o estado guarda. Num muro sozinho, só na diagonal e do maior x ao menor os dois podem diferir, em 1 cm.
pub fn foot_on(map: &Map, wall: usize, face: Face, along: i32, radius: i32) -> Option<Point> {
    foot_of(&Runs::new(map.walls()), (wall, face, along), radius)
}

/// O [`foot_on`], com as paredes que já se conhecem.
fn foot_of(runs: &Runs<'_>, (wall, face, along): (usize, Face, i32), radius: i32) -> Option<Point> {
    let w = runs.walls().get(wall)?;
    if w.a().x() == w.b().x() || w.a().y() == w.b().y() {
        // reto, o lugar é inteiro, e o da parede é o do muro
        return foot(w, face, along, radius);
    }
    let (run, part) = runs.get(wall)?;
    foot_in(&run, part, (face, along), radius)
}

/// O [`foot`] na parede `run` inteira, do lugar `along` do pedaço `part` dela.
pub(crate) fn foot_in(
    run: &Run,
    part: Part,
    (face, along): (Face, i32),
    radius: i32,
) -> Option<Point> {
    let (face, along) = (part.shift.face(face), part.shift.at(along));
    part.has(along)
        .then(|| foot(&run.axis, face, along, radius))?
}

/// O [`foot`] do muro em qualquer direção.
fn foot_askew(wall: &Wall, face: Face, along: i32, radius: i32) -> Option<Point> {
    let wide = i128::from;
    let (a, b) = (wall.a(), wall.b());
    let (dx, dy) = (wide(b.x()) - wide(a.x()), wide(b.y()) - wide(a.y()));
    let (len2, s) = (dx * dx + dy * dy, wide(along));
    if s < 0 || s * s > len2 {
        return None;
    }
    // do eixo do muro ao centro, em dobro, para a espessura ímpar
    let twice = 2 * wide(radius) + wide(wall.thickness());
    let out = match face {
        Face::Left => -twice,
        Face::Right => twice,
    };
    // n / (2·√len2), para o inteiro mais perto
    let round = |n: i128| {
        let doubled = (n * n / len2).unsigned_abs().isqrt();
        i32::try_from(doubled.div_ceil(2)).map(|v| if n < 0 { -v } else { v })
    };
    // o lugar exato, a partir de `a`, é `(nx, ny) / (2·√len2)`
    let (nx, ny) = (2 * s * dx - out * dy, 2 * s * dy + out * dx);
    let x = a.x() + round(nx).ok()?;
    let y = a.y() + round(ny).ok()?;
    // o lugar exato está na borda do que é livre: um dos quatro cantos do cm dele é livre, a até √2, e o mais perto está entre
    // estes
    const NEAR: [(i32, i32); 9] = [
        (-1, -1),
        (0, -1),
        (1, -1),
        (-1, 0),
        (0, 0),
        (1, 0),
        (-1, 1),
        (0, 1),
        (1, 1),
    ];
    let near = NEAR
        .into_iter()
        .filter_map(|(i, j)| Point::new(x + i, y + j).ok());
    let free = near.filter(|&p| {
        let apart = dist2_segment_segment(p, p, a, b).times(4);
        apart.is_some_and(|d| d.cmp_int(twice * twice).is_ge())
    });
    // `p` está mais perto que `q` do lugar exato se `(|p|² − |q|²)·√len2 < (p − q)·n`, com os dois a partir de `a`
    let closer = |p: Point, q: Point| {
        let from = |v: Point| (wide(v.x()) - wide(a.x()), wide(v.y()) - wide(a.y()));
        let ((px, py), (qx, qy)) = (from(p), from(q));
        let left = px * px + py * py - qx * qx - qy * qy;
        let right = (px - qx) * nx + (py - qy) * ny;
        let signed = |v: i128, k: i128| v.signum() * v * v * k;
        signed(left, len2) < signed(right, 1)
    };
    free.reduce(|best, p| if closer(p, best) { p } else { best })
}

/// De que altura a que altura o muro serve de apoio, para quem tem o `pos` em `at`.
pub(crate) fn span(room: &Room, wall: &Wall, at: Point) -> (i32, i32) {
    let ground = room.ground.surface_ceil(at);
    let (base, top) = wall.heights().unwrap_or((i32::MIN, i32::MAX));
    let ceiling = room.ceiling_at(at);
    let bare = if top == i32::MAX && ceiling.is_none() {
        ground.saturating_add(BARE_WALL_CM)
    } else {
        top
    };
    (ground.max(base), bare.min(ceiling.unwrap_or(i32::MAX)))
}

/// Se o muro serve de apoio: não é porta nem janela que o grupo conheça.
pub(super) fn is_plain(board: &Board, map: &Map, wall: usize) -> bool {
    let opens = map.openings().iter().any(|o| o.wall() == wall);
    let shut = |d: crate::door::DoorNow| d.state == DoorState::Closed;
    !opens || (board.doors.unknown(map, wall) && board.doors.get(wall).is_some_and(shut))
}

/// Se o apoio serve à peça em `at`: o muro existe, não é porta nem janela que o grupo conheça, vai até ali e bate com o `pos`; ou o teto
/// é o daquele ponto, e a peça pode ir a ele. A secreta fechada que o grupo não conhece é o muro que parece: recusar a contaria.
///
/// `map` é o mapa sem os objetos ([`Map::bare`]), que em jogo também viram muro e chão, e não servem de apoio; `runs`, as paredes dele.
pub(super) fn holds(
    board: &Board,
    (map, runs): (&Map, &Runs<'_>),
    (body, at): (&Piece, Point),
    climber: &Climber,
) -> bool {
    match climber.hold {
        None => true,
        // o piso de outra região pode estar acima do teto
        Some(Hold::Ceiling { z }) => {
            climber.climbing.ceiling
                && map.ceiling_at(at) == Some(z)
                && z > map.ground().surface_ceil(at)
        }
        Some(Hold::Wall {
            wall,
            face,
            along,
            z,
            ..
        }) => {
            let Some(w) = map.walls().get(wall) else {
                return false;
            };
            let (low, high) = span(&map.room(), w, at);
            is_plain(board, map, wall)
                && (low..=high).contains(&z)
                && foot_of(runs, (wall, face, along), body.pass_radius()) == Some(at)
        }
    }
}

/// O apoio de cada peça serve no mapa.
pub(super) fn fits(board: &Board, map: &Map) -> bool {
    let map = &*map.bare();
    let runs = Runs::new(map.walls());
    board.climbers.iter().all(|(&id, c)| {
        let body = board.pieces.get(id);
        body.is_some_and(|p| holds(board, (map, &runs), (p, p.pos), c))
    })
}

/// Cada uma é uma peça do tabuleiro, com os números nos limites; e quem está fora do chão está de pé e acordada.
pub(super) fn check(board: &Board) -> bool {
    board.climbers.iter().all(|(&id, c)| {
        let up = |p: &Piece| c.hold.is_none() || (p.standing && !vitals::is_faint(board, id));
        let high = matches!(c.hold, Some(Hold::Ceiling { .. }));
        c.climbing.is_valid()
            && (c.climbing.ceiling || !high)
            && board.pieces.get(id).is_some_and(up)
    })
}

/// A peça foi para `to`, no apoio `hold`, ou no chão. `false`, e nada muda, se ela não tem como estar ali.
pub(super) fn settle(
    board: &mut Board,
    map: (&Map, &Runs<'_>),
    (piece, to): (u32, Point),
    hold: Option<Hold>,
) -> bool {
    let Some(&now) = board.climbers.get(piece) else {
        return hold.is_none();
    };
    let next = Climber { hold, ..now };
    let fits = board.pieces.get(piece).is_some_and(|p| {
        let up = p.standing && !vitals::is_faint(board, piece);
        (hold.is_none() || up) && holds(board, map, (p, to), &next)
    });
    if fits {
        board.climbers.insert(piece, next);
    }
    fits
}

/// O pé e o corpo de quem está na parede ou no teto ([`Viewer`](crate::sight::Viewer)). `None` de quem está no chão, e da peça `p` posta
/// em outro lugar que não o dela.
pub(super) fn stance(
    board: &Board,
    (map, ground): (&Map, &Ground),
    (id, p): (u32, &Piece),
) -> Option<(i32, Stance)> {
    let hold = board.climbers.get(id)?.hold?;
    if board.pieces.get(id)?.pos != p.pos {
        return None;
    }
    match hold {
        Hold::Ceiling { z } => Some((z, Stance::Hung)),
        Hold::Wall { wall, face, z, .. } => {
            let w = map.walls().get(wall)?;
            let along = Dir::new(w.b().x() - w.a().x(), w.b().y() - w.a().y()).ok()?;
            let top = map.ceiling_at(p.pos).unwrap_or(i32::MAX);
            let span = clipped(z, p.pass_radius(), (ground.surface_ceil(p.pos), top));
            Some((z, Stance::Flat { along, face, span }))
        }
    }
}

/// De que altura a que altura vai o corpo na parede, com o centro da base na altura `z`: o raio para cada lado, sem passar do chão nem do
/// teto, e pelo menos 1 cm.
pub(crate) fn clipped(z: i32, radius: i32, (floor, ceiling): (i32, i32)) -> (i32, i32) {
    let low = z.saturating_sub(radius).max(floor).min(z - 1);
    (low, z.saturating_add(radius).min(ceiling).max(z + 1))
}

/// Quem está fora do chão, e onde.
pub(super) fn held(board: &Board) -> Vec<(u32, Point)> {
    let up = board.climbers.iter().filter(|(_, c)| c.hold.is_some());
    up.filter_map(|(&id, _)| Some((id, board.pieces.get(id)?.pos)))
        .collect()
}

/// Depois do evento `kind`, quem estava fora do chão (`before`), ou passou a estar com ele, e caiu, desmaiou, perdeu o apoio (a porta secreta que o grupo passou a
/// conhecer) ou mudou de lugar está no chão, onde o `pos` diz. Os eventos que dizem o apoio já puseram o novo.
///
/// Devolve quem caiu, com o apoio que tinha. Quem o Mestre arrasta, e a peça que volta a como estava, não caem.
pub(super) fn let_go(
    board: &mut Board,
    map: &Map,
    kind: &EventKind,
    before: &[(u32, Point)],
) -> Vec<(u32, Hold)> {
    let mut fell = Vec::new();
    let moved = matches!(
        kind,
        EventKind::Moved { .. } | EventKind::Repositioned { .. } | EventKind::PieceBack { .. }
    );
    let climbs = match kind {
        EventKind::TickClosed { more, .. } | EventKind::Completed { more, .. } => &more.climbs[..],
        _ => &[],
    };
    let map = &*map.bare();
    let runs = Runs::new(map.walls());
    // quem subiu neste evento também: o apoio dele serviu antes de a porta se abrir
    let before = |id: u32| before.iter().find(|b| b.0 == id).map(|b| b.1);
    for (id, at) in held(board) {
        let at = before(id).unwrap_or(at);
        let told = moved || climbs.iter().any(|c| c.0 == id);
        let Some(&c) = board.climbers.get(id) else {
            continue;
        };
        let stays = board.pieces.get(id).is_some_and(|p| {
            (told || p.pos == at) && p.standing && holds(board, (map, &runs), (p, p.pos), &c)
        }) && !vitals::is_faint(board, id);
        if !stays {
            board.climbers.insert(id, Climber { hold: None, ..c });
            fell.extend(c.hold.filter(|_| !moved).map(|h| (id, h)));
        }
    }
    fell
}

/// No hash: o tamanho em `u32` e os bytes do instantâneo.
pub(super) fn write(board: &Board, c: &mut Canonical) {
    let mut w = Writer(Vec::new());
    encode(board, &mut w);
    c.u32(u32::try_from(w.0.len()).unwrap_or(u32::MAX));
    for b in w.0 {
        c.u8(b);
    }
}

/// No instantâneo, a contagem e, por peça em ordem de número: ela, os passos (batalha, arranque e corrida), se vai ao teto, e o
/// apoio: 0 no chão; 1 na parede, com o muro, a face (0 a esquerda, 1 a direita), o lugar ao longo dele, a altura e a direção (dois
/// números); 2 no teto, com a altura. O 3 é o do ar, para o voo, que a leitura recusa.
pub(super) fn encode(board: &Board, w: &mut Writer) {
    w.len(board.climbers.len());
    for (&id, c) in board.climbers.iter() {
        let pace = c.climbing.pace;
        w.u(u64::from(id))
            .i(i64::from(pace.movement_cm))
            .i(i64::from(pace.dash_cm))
            .i(i64::from(pace.run_cm))
            .byte(u8::from(c.climbing.ceiling));
        match c.hold {
            None => w.byte(0),
            Some(Hold::Wall {
                wall,
                face,
                along,
                z,
                facing,
            }) => {
                let (dx, dy) = facing.components();
                w.byte(1)
                    .len(wall)
                    .byte(u8::from(face == Face::Right))
                    .i(i64::from(along))
                    .i(i64::from(z))
                    .i(i64::from(dx))
                    .i(i64::from(dy))
            }
            Some(Hold::Ceiling { z }) => w.byte(2).i(i64::from(z)),
        };
    }
}

fn decode_hold(r: &mut Reader<'_>) -> Result<Option<Hold>, BoardError> {
    let height = |r: &mut Reader<'_>| -> Result<i32, BoardError> {
        let z = r.i32()?;
        let fits = (-COORD_MAX..=COORD_MAX).contains(&z);
        fits.then_some(z).ok_or(BoardError::Invalid)
    };
    Ok(Some(match r.byte()? {
        0 => return Ok(None),
        1 => {
            let wall = usize::try_from(r.u()?).map_err(|_| BoardError::Overflow)?;
            let face = if flag(r)? { Face::Right } else { Face::Left };
            let (along, z) = (r.i32()?, height(r)?);
            let (dx, dy) = (r.i32()?, r.i32()?);
            let facing = Dir::new(dx, dy).map_err(|_| BoardError::Invalid)?;
            // reduzida, como a da peça
            if facing.components() != (dx, dy) {
                return Err(BoardError::Invalid);
            }
            Hold::Wall {
                wall,
                face,
                along,
                z,
                facing,
            }
        }
        2 => Hold::Ceiling { z: height(r)? },
        _ => return Err(BoardError::Invalid),
    }))
}

/// Lê o que o [`encode`] escreve. O que depende do tabuleiro quem confere é o [`check`], e o que depende do mapa, o [`fits`].
pub(super) fn decode(r: &mut Reader<'_>) -> Result<ById<Climber>, BoardError> {
    let n = len_max(r, CLIMBER_MIN, MAX_PIECES)?;
    let mut out: Vec<(u32, Climber)> = Vec::new();
    for _ in 0..n {
        let id = r.u32()?;
        if out.last().is_some_and(|l| l.0 >= id) {
            return Err(BoardError::Order);
        }
        let pace = Pace {
            movement_cm: r.i32()?,
            dash_cm: r.i32()?,
            run_cm: r.i32()?,
        };
        let climbing = Climbing {
            pace,
            ceiling: flag(r)?,
        };
        let hold = decode_hold(r)?;
        out.push((id, Climber { climbing, hold }));
    }
    Ok(out.into_iter().collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    proptest! {
        /// A conta curta do muro a prumo dá o mesmo lugar que a de todos os muros, também na borda das coordenadas.
        #[test]
        fn the_short_foot_is_the_same(
            (x, y) in (-COORD_MAX..=COORD_MAX, -COORD_MAX..=COORD_MAX), to in -COORD_MAX..=COORD_MAX, up: bool, right: bool,
            (thickness, radius) in (1..80_i32, 1..400_i32), along in -2..3000_i32, last: bool,
        ) {
            let point = |x, y| Point::new(x, y).ok();
            let end = if up { point(x, to) } else { point(to, y) };
            let (Some(a), Some(b)) = (point(x, y), end) else { return Ok(()) };
            let Ok(wall) = Wall::new(a, b, thickness) else { return Ok(()) };
            let len = (a.x() - b.x()).abs() + (a.y() - b.y()).abs();
            let along = if last { len - along } else { along };
            let face = if right { Face::Right } else { Face::Left };
            prop_assert_eq!(foot(&wall, face, along, radius), foot_askew(&wall, face, along, radius));
        }
    }
}
