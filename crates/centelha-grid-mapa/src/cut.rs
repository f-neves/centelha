//! Cortar porta ou janela num trecho de muro (passo 3 da S4, CB12, mapa v4).
//!
//! O trecho `a-b` se parte em três, `a-p`, `p-q` e `q-b`, com `p` e `q` exatamente sobre o eixo e os vértices
//! compartilhados: o fim de um pedaço é o mesmo ponto que o começo do seguinte. O do meio vira a abertura; os
//! dos lados ficam muros comuns com a espessura, a base, o topo e o `tapa` do trecho de antes, e os três ficam
//! juntos na lista, no lugar do trecho. É isso que deixa `Map::for_players` juntar a porta secreta com os
//! vizinhos e mandar aos jogadores a parede inteira, igual à de antes do corte.
//!
//! Os pontos do corte caem nos pontos inteiros do eixo: com `g = mdc(|dx|, |dy|)`, o eixo tem `g + 1` pontos
//! inteiros, a cada `(dx/g, dy/g)`. No muro reto (horizontal ou vertical) o passo é 1 cm; no diagonal pode ser
//! grande, e o corte recusa o muro cujo passo passa de `MAX_STEP` cm (o editor oferece mover a ponta).

use centelha_grid::Point;
use centelha_grid::map::{DoorState, MAX_OPENINGS, OpeningKind, OpeningPart, Parts, WallPart};
use centelha_grid::path::Wall;

use crate::compile::MARGIN;

/// O maior passo entre pontos inteiros do eixo em que o corte ainda cai perto do clique, em cm.
pub const MAX_STEP: i64 = 10;

/// Por que o corte não foi feito.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CutError {
    /// Não há muro com esse índice.
    NoWall,
    /// O trecho já é uma abertura.
    AlreadyOpening,
    /// Os pontos inteiros do eixo ficam longe demais uns dos outros (o passo, em cm, arredondado para cima).
    OffLattice(i64),
    /// O vão ficaria de comprimento zero ou encostado na ponta do trecho.
    TooShort,
    /// A porta secreta só pode ser porta fechada, num trecho que tapa.
    BadSecret,
    /// O mapa já tem `MAX_OPENINGS` aberturas.
    TooManyOpenings,
}

fn gcd(mut a: i64, mut b: i64) -> i64 {
    while b != 0 {
        (a, b) = (b, a % b);
    }
    a.abs()
}

/// Um pedaço do muro `w`, de `a` a `b`, com a mesma espessura, base e topo.
pub fn piece(w: &Wall, a: Point, b: Point) -> Option<Wall> {
    let p = Wall::new(a, b, w.thickness()).ok()?;
    match w.heights() {
        Some((base, top)) => p.with_heights(base, top).ok(),
        None => Some(p),
    }
}

/// O índice do ponto inteiro do eixo `a-b` mais perto da projeção de `p`, de 0 a `g`.
fn lattice_index(a: Point, b: Point, g: i64, p: (i32, i32)) -> i64 {
    let (dx, dy) = (
        i64::from(b.x()) - i64::from(a.x()),
        i64::from(b.y()) - i64::from(a.y()),
    );
    let (px, py) = (
        i64::from(p.0) - i64::from(a.x()),
        i64::from(p.1) - i64::from(a.y()),
    );
    let len2 = dx * dx + dy * dy;
    let dot = px * dx + py * dy;
    // round(dot·g / len2), com o meio arredondado para cima
    let num = 2 * dot * g + len2;
    num.div_euclid(2 * len2).clamp(0, g)
}

/// O resultado de um corte.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Cut {
    /// O índice da abertura na lista de muros (o pedaço de antes fica em `opening - 1`, o de depois em
    /// `opening + 1`).
    pub opening: usize,
    /// O comprimento do vão, em cm (arredondado para baixo).
    pub width: i64,
    /// O maior raio de peça que passa pelo vão aberto, em cm, contando a espessura dos pedaços dos lados e a
    /// folga da compilação.
    pub passes_radius: i64,
}

/// Corta a abertura `opening` no muro `wall`, entre as projeções de `from` e `to` no eixo (em cm).
pub fn cut(
    parts: &mut Parts,
    wall: usize,
    from: (i32, i32),
    to: (i32, i32),
    opening: OpeningPart,
) -> Result<Cut, CutError> {
    let w = *parts.walls.get(wall).ok_or(CutError::NoWall)?;
    if w.opening.is_some() {
        return Err(CutError::AlreadyOpening);
    }
    // a porta fechada sempre tapa: num trecho que não tapa, a porta secreta não se junta aos vizinhos na versão
    // dos jogadores e fica à vista, então o corte a recusa
    if opening.secret
        && (opening.kind != OpeningKind::Door || opening.initial != DoorState::Closed || !w.hides)
    {
        return Err(CutError::BadSecret);
    }
    if parts.walls.iter().filter(|w| w.opening.is_some()).count() >= MAX_OPENINGS {
        return Err(CutError::TooManyOpenings);
    }
    let (a, b) = (w.wall.a(), w.wall.b());
    let (dx, dy) = (
        i64::from(b.x()) - i64::from(a.x()),
        i64::from(b.y()) - i64::from(a.y()),
    );
    let g = gcd(dx, dy);
    let (sx, sy) = (dx / g, dy / g);
    let step2 = sx * sx + sy * sy;
    if step2 > MAX_STEP * MAX_STEP {
        return Err(CutError::OffLattice(step2.isqrt() + 1));
    }
    let (mut t0, mut t1) = (lattice_index(a, b, g, from), lattice_index(a, b, g, to));
    if t0 > t1 {
        (t0, t1) = (t1, t0);
    }
    if t0 == 0 || t1 == g || t0 == t1 {
        return Err(CutError::TooShort);
    }
    let at = |t: i64| {
        Point::new(
            (i64::from(a.x()) + sx * t) as i32,
            (i64::from(a.y()) + sy * t) as i32,
        )
    };
    let (Ok(p), Ok(q)) = (at(t0), at(t1)) else {
        return Err(CutError::NoWall);
    };
    let (Some(before), Some(middle), Some(after)) = (
        piece(&w.wall, a, p),
        piece(&w.wall, p, q),
        piece(&w.wall, q, b),
    ) else {
        return Err(CutError::NoWall);
    };
    let plain = |wall| WallPart {
        wall,
        hides: w.hides,
        opening: None,
    };
    parts.walls.splice(
        wall..=wall,
        [
            plain(before),
            WallPart {
                wall: middle,
                hides: w.hides,
                opening: Some(opening),
            },
            plain(after),
        ],
    );
    let width = ((t1 - t0) * (t1 - t0) * step2).isqrt();
    let half = i64::from(w.wall.thickness() + 1) / 2;
    Ok(Cut {
        opening: wall + 1,
        width,
        passes_radius: width / 2 - half - i64::from(MARGIN),
    })
}

#[cfg(test)]
mod tests {
    use centelha_grid::map::{Map, Opener};

    use super::*;

    fn pt(x: i32, y: i32) -> Point {
        Point::new(x, y).unwrap_or_else(|_| unreachable_point())
    }

    fn unreachable_point() -> Point {
        Point::new(0, 0).unwrap_or_else(|_| std::process::abort())
    }

    fn wall(a: (i32, i32), b: (i32, i32), t: i32) -> WallPart {
        WallPart {
            wall: Wall::new(pt(a.0, a.1), pt(b.0, b.1), t)
                .unwrap_or_else(|_| std::process::abort()),
            hides: true,
            opening: None,
        }
    }

    /// Um muro de 15 cm de espessura com base 0 e topo 100 (uma mureta alta que tapa).
    fn low_wall() -> WallPart {
        let mut w = wall((300, 900), (1100, 900), 15);
        w.wall = w
            .wall
            .with_heights(0, 100)
            .unwrap_or_else(|_| std::process::abort());
        w
    }

    /// Uma sala de 20 × 12 m com quatro paredes, uma diagonal e uma mureta de 1 m.
    fn room() -> Parts {
        Parts {
            name: "Sala do corte".into(),
            source: "Centelha".into(),
            license: "CC0".into(),
            width: 2400,
            height: 1600,
            regions: Vec::new(),
            walls: vec![
                wall((200, 200), (2200, 200), 20),
                wall((2200, 200), (2200, 1400), 20),
                wall((2200, 1400), (200, 1400), 20),
                wall((200, 1400), (200, 200), 20),
                wall((600, 600), (1500, 1200), 10),
                low_wall(),
            ],
            edges: Vec::new(),
        }
    }

    fn secret() -> OpeningPart {
        OpeningPart {
            kind: OpeningKind::Door,
            initial: DoorState::Closed,
            secret: true,
            opener: Opener::Master,
        }
    }

    fn door() -> OpeningPart {
        OpeningPart {
            kind: OpeningKind::Door,
            initial: DoorState::Open,
            secret: false,
            opener: Opener::Everyone,
        }
    }

    #[test]
    fn the_cut_shares_the_vertices_and_keeps_the_wall() {
        let mut p = room();
        let c = cut(&mut p, 0, (900, 210), (1100, 190), door());
        assert_eq!(
            c,
            Ok(Cut {
                opening: 1,
                width: 200,
                passes_radius: 100 - 10 - 1
            })
        );
        let w: Vec<Wall> = p.walls.iter().map(|w| w.wall).collect();
        // sem fresta: o fim de cada pedaço é o começo do seguinte, e as pontas são as do trecho
        assert_eq!((w[0].a(), w[0].b()), (pt(200, 200), pt(900, 200)));
        assert_eq!(w[0].b(), w[1].a());
        assert_eq!(w[1].b(), w[2].a());
        assert_eq!(w[2].b(), pt(2200, 200));
        assert!(w[..3].iter().all(|x| x.thickness() == 20));
        assert_eq!(p.walls[1].opening, Some(door()));
        assert!(Map::from_parts(p).is_ok(), "o motor lê o corte");
    }

    #[test]
    fn the_cut_keeps_the_heights_of_the_low_wall() {
        let mut p = room();
        assert!(cut(&mut p, 5, (500, 900), (700, 900), secret()).is_ok());
        for (k, w) in p.walls.iter().enumerate().skip(5).take(3) {
            assert_eq!(w.wall.heights(), Some((0, 100)), "pedaço {k}");
            assert_eq!(w.wall.thickness(), 15, "pedaço {k}");
            assert!(w.hides, "pedaço {k}");
        }
        assert_eq!(p.walls[5].wall.b(), p.walls[6].wall.a());
        assert_eq!(p.walls[6].wall.b(), p.walls[7].wall.a());
        assert!(Map::from_parts(p).is_ok(), "o motor lê o corte");
    }

    #[test]
    fn a_diagonal_wall_is_cut_on_its_whole_points() {
        // (900, 600) tem mdc 300: um ponto inteiro a cada (3, 2), 3,6 cm
        let mut p = room();
        let c = cut(&mut p, 4, (900, 800), (1200, 1000), door());
        assert!(c.is_ok(), "{c:?}");
        let (a, b) = (p.walls[5].wall.a(), p.walls[5].wall.b());
        for q in [a, b] {
            let (x, y) = (i64::from(q.x() - 600), i64::from(q.y() - 600));
            assert_eq!(x * 600 - y * 900, 0, "{q:?} sobre o eixo");
        }
        // um muro sem ponto inteiro no meio
        let mut p = room();
        p.walls.push(wall((100, 100), (1101, 1700), 10));
        let last = p.walls.len() - 1;
        assert_eq!(
            cut(&mut p, last, (300, 400), (500, 700), door()),
            Err(CutError::OffLattice(1888))
        );
    }

    #[test]
    fn the_cut_refuses_what_the_engine_refuses() {
        let mut p = room();
        let open_secret = OpeningPart {
            initial: DoorState::Open,
            ..secret()
        };
        assert_eq!(
            cut(&mut p, 0, (900, 200), (1100, 200), open_secret),
            Err(CutError::BadSecret)
        );
        assert_eq!(
            cut(&mut p, 0, (100, 200), (1100, 200), door()),
            Err(CutError::TooShort)
        );
        assert_eq!(
            cut(&mut p, 9, (100, 200), (1100, 200), door()),
            Err(CutError::NoWall)
        );
        // o trecho que não tapa não esconde porta secreta
        let mut see_through = room();
        see_through.walls[5].hides = false;
        assert_eq!(
            cut(&mut see_through, 5, (500, 900), (700, 900), secret()),
            Err(CutError::BadSecret)
        );
        assert!(cut(&mut p, 0, (900, 200), (1100, 200), door()).is_ok());
        assert_eq!(
            cut(&mut p, 1, (900, 200), (1100, 200), door()),
            Err(CutError::AlreadyOpening)
        );
    }

    /// Medida 7b da S4: a porta secreta cortada pelo editor não muda a versão dos jogadores, byte a byte, em
    /// 1.000 cortes sorteados (as quatro paredes, a diagonal e a mureta com base e topo, larguras e lugares
    /// variados).
    #[test]
    fn the_secret_cut_leaves_the_players_map_as_the_whole_wall() {
        let whole = Map::from_parts(room()).map(|m| m.players_json());
        assert!(whole.is_ok());
        let mut seed = 0x2545_f491_4f6c_dd1du64;
        let mut rand = |n: i64| {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            (seed % n as u64) as i64
        };
        let mut done = 0;
        let mut differ = 0;
        let mut low = 0;
        while done < 1000 {
            let wall = rand(6) as usize;
            let w = room().walls[wall].wall;
            let (a, b) = (w.a(), w.b());
            let t0 = 50 + rand(800);
            let t1 = t0 + 80 + rand(300);
            let lerp = |t: i64| {
                (
                    (i64::from(a.x()) + (i64::from(b.x()) - i64::from(a.x())) * t / 1300) as i32,
                    (i64::from(a.y()) + (i64::from(b.y()) - i64::from(a.y())) * t / 1300) as i32,
                )
            };
            let mut p = room();
            if cut(&mut p, wall, lerp(t0), lerp(t1), secret()).is_err() {
                continue;
            }
            done += 1;
            low += usize::from(wall == 5);
            let players = Map::from_parts(p).map(|m| m.players_json());
            if players != whole {
                differ += 1;
            }
        }
        assert_eq!(differ, 0);
        assert!(low > 100, "a mureta entra nos sorteios: {low}");
    }
}
