//! O enxame por cima dos muros baixos: ele sobe degraus e muros baixos, como terreno difícil.
//!
//! O muro é baixo num trecho se o topo dele fica até [`LOW_CM`] acima do chão onde a peça entra nele e onde ela sai. Por
//! cima dele cada centímetro subido custa o mesmo que num degrau, e descer não custa, como no chão. Barram, de qualquer
//! altura, o muro sem topo, a beira, a janela e a porta fechada, que chegam aqui sem topo. Ninguém para em cima do muro:
//! o trecho que acaba dentro de um barra antes dele.
//!
//! Os muros que se encostam no trecho contam como um só, com o topo do mais alto: uma parede em pedaços custa e barra como
//! a parede inteira, que é como o mapa dos jogadores a mostra quando um dos pedaços é uma porta secreta.

use crate::geometry::{Point, length_millis};
use crate::ground::{CLIMB_HALVES_BIPED, Ground, Steps};
use crate::path::{Param, Wall, piece_free};

/// Até que altura o degrau e o muro são baixos para o enxame, em cm, para subir e para descer.
pub const LOW_CM: i32 = 100;

/// O degrau do enxame: [`LOW_CM`] para cima e para baixo, seja qual for a altura do corpo.
pub(crate) const SWARM_STEPS: Steps = Steps {
    up: LOW_CM,
    down: LOW_CM,
};

/// O que os muros fazem num trecho do enxame, em milésimos de centímetro andados.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Over {
    /// Os muros por cima dos quais ele passa, em ordem: onde entra e quanto custa subir.
    pub(crate) climbs: Vec<(u64, u64)>,
    /// Até onde ele anda, se um muro barra o trecho.
    pub(crate) stop: Option<u64>,
}

/// Os muros `walls` no trecho `a-b` da porção cujo indivíduo tem raio `radius`, sobre o chão `ground`.
pub(crate) fn over_walls(
    radius: i32,
    (a, b): (Point, Point),
    walls: &[Wall],
    ground: Option<&Ground>,
) -> Over {
    let full = length_millis(b.x() - a.x(), b.y() - a.y());
    let free = |w: &Wall, from: u64, to: u64| {
        piece_free(radius, (a, b), (from, to), full, std::slice::from_ref(w))
    };
    // o último de `lo` a `hi` que passa em `ok`, que vale em `lo`, não em `hi`, e muda uma vez só
    let last = |mut lo: u64, mut hi: u64, ok: &dyn Fn(u64) -> bool| {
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
    // de cada muro que o trecho invade: onde entra, onde sai (se sai) e o topo
    let mut met: Vec<(u64, Option<u64>, i32)> = Vec::new();
    for w in walls.iter().filter(|w| !free(w, 0, full)) {
        let enter = if free(w, 0, 0) {
            last(0, full, &|u| free(w, 0, u))
        } else {
            0
        };
        // o sem topo sai como os outros, e o topo dele, `i32::MAX`, barra a seguir
        let leave = free(w, full, full).then(|| last(0, full, &|u| !free(w, u, full)) + 1);
        met.push((enter, leave, w.top));
    }
    met.sort_unstable();
    let floor = |u: u64| {
        let t = Param {
            n: i128::from(u),
            d: i128::from(full.max(1)),
        };
        ground.map_or(0, |g| i64::from(g.floor_along(a, b, t)))
    };
    let mut out = Over::default();
    let mut next = met.into_iter().peekable();
    while let Some((enter, mut leave, mut top)) = next.next() {
        // os que se encostam nele no trecho
        while let Some(end) = leave
            && let Some((_, l, t)) = next.next_if(|n| n.0 < end)
        {
            leave = l.map(|l| l.max(end));
            top = top.max(t);
        }
        let sides = leave.map(|l| (floor(enter), floor(l)));
        let top = i64::from(top);
        let Some((from, to)) = sides.filter(|&(p, q)| top - p.min(q) <= i64::from(LOW_CM)) else {
            out.stop = Some(enter);
            break;
        };
        // o chão já cobra a subida da entrada até a saída
        let rise = u64::try_from(top - from.max(to)).unwrap_or(0);
        out.climbs.push((enter, rise * CLIMB_HALVES_BIPED * 500));
    }
    out
}

/// Se o enxame anda em reta de `a` a `b` e pode parar em `b`.
pub(crate) fn fits(
    radius: i32,
    ends: (Point, Point),
    walls: &[Wall],
    ground: Option<&Ground>,
) -> bool {
    over_walls(radius, ends, walls, ground).stop.is_none()
}
