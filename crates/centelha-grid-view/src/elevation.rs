//! O terreno alto e as faixas de voo na tela (tarefa G011; CB10, R73 A3 e A6): a marca de terreno alto sobre o
//! alvo e a etiqueta da faixa na peça que voa. Só isso: o −2 na Defesa e o que cada faixa permite são do motor de
//! regras. As contas são do motor (`high_ground` e `flight_band`); daqui sai só a peça como o motor a lê.

use centelha_grid::Point;
use centelha_grid::elevation::{FlightBand, flight_band, high_ground};
use centelha_grid::ground::Ground;
use centelha_grid::sight::Viewer;
use centelha_grid::stance::Stance;

use crate::board::{Board, point};
use crate::perch::Rest;
use crate::scene::Scene;

/// A peça `i` como o motor a lê: o centro e a base, o pé e a altura do corpo. No chão, o pé é o `floor_at`; quem
/// voa conta do chão exato sob o centro (`surface_ceil`, como o motor sobe o pé), mais o quanto voa: numa rampa,
/// o `floor_at` arredonda para baixo e tiraria 1 cm da elevação.
pub fn viewer(scene: &Scene, board: &Board, i: usize) -> Option<Viewer> {
    let p = scene.pieces.get(i)?;
    let pos = point(p.cm)?;
    if let Some(perch) = &p.perch {
        let radius = p.pass_radius();
        return Some(Viewer {
            pos,
            radius,
            foot: perch.rest.z,
            height: p.body_height(),
            stance: stance(perch.rest, radius, board.ground().map(|g| (g, pos))),
        });
    }
    let floor = board.ground().map_or(0, |g| {
        if p.fly_cm() > 0 {
            g.surface_ceil(pos)
        } else {
            g.floor_at(pos)
        }
    });
    Some(Viewer {
        pos,
        radius: p.radius,
        foot: floor.saturating_add(p.fly_cm()),
        height: p.body_height(),
        stance: Stance::Upright,
    })
}

/// Como o corpo de quem está fora do chão se põe, pela conta do motor: na parede, vai do centro da base o raio para cada lado, sem
/// passar do chão nem do teto, e com pelo menos 1 cm.
fn stance(rest: Rest, radius: i32, under: Option<(&Ground, Point)>) -> Stance {
    let Some((along, face, _)) = rest.wall else {
        return Stance::Hung;
    };
    let (z, floor) = (rest.z, under.map_or(0, |(g, at)| g.surface_ceil(at)));
    let low = z.saturating_sub(radius).max(floor).min(z - 1);
    let top = z
        .saturating_add(radius)
        .min(rest.ceiling.unwrap_or(i32::MAX));
    let span = (low, top.max(z + 1));
    Stance::Flat { along, face, span }
}

/// O atacante `a` está em terreno alto contra o alvo `t` (pelo motor), ou nada se uma das peças não existe.
pub fn high(scene: &Scene, board: &Board, a: usize, t: usize) -> Option<bool> {
    Some(high_ground(
        board.ground(),
        viewer(scene, board, a)?,
        viewer(scene, board, t)?,
    ))
}

/// A faixa de voo da peça `i` (pelo motor); sem a peça, no chão.
pub fn band(scene: &Scene, board: &Board, i: usize) -> FlightBand {
    viewer(scene, board, i).map_or(FlightBand::Grounded, |v| flight_band(board.ground(), v))
}

/// A etiqueta da faixa na peça: nenhuma no chão.
pub fn band_text(b: FlightBand) -> Option<&'static str> {
    match b {
        FlightBand::Grounded => None,
        FlightBand::Low => Some("Rente"),
        FlightBand::Aloft => Some("No ar"),
        FlightBand::High => Some("Alto"),
    }
}

/// O nome da faixa no estado da página.
pub fn band_name(b: FlightBand) -> &'static str {
    match b {
        FlightBand::Grounded => "chao",
        FlightBand::Low => "rente",
        FlightBand::Aloft => "no_ar",
        FlightBand::High => "alto",
    }
}
