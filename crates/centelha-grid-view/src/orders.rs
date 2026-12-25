//! As ordens de movimento que as peças do combate ainda têm (tarefa 145): o que a tela do Mestre e a do jogador
//! mostram em cada peça, e a ordem de parar. Quem desenha é o `web::orders`.
//!
//! Saem todas do `Board` da tela. O do jogador vem da vista do grupo, que já não traz a ordem de quem ele não vê, nem
//! a que mira uma peça fora da vista.

use centelha_grid::Point;
use centelha_grid::board::{Board, Intent};
use centelha_grid::tick::Order;

/// Uma ordem, pronta para mostrar.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Shown {
    /// A peça.
    pub piece: u32,
    /// O rótulo da peça.
    pub name: String,
    /// O que ela vai fazer: "Vai andar", "Vai seguir Corvo".
    pub text: String,
    /// Por onde ela quer ir, a partir de onde está: os pontos do caminho.
    pub way: Vec<Point>,
    /// A peça que ela mira: a linha vai até onde ela está na tela.
    pub target: Option<u32>,
    /// Quem olha pode mandar parar.
    pub stops: bool,
}

/// As ordens do tabuleiro, em ordem de peça. A de caminho vazio é a de parar, e não aparece.
pub fn shown(
    board: &Board,
    label: &dyn Fn(u32) -> String,
    stops: &dyn Fn(u32) -> bool,
) -> Vec<Shown> {
    let one = |(&piece, order): (&u32, &Order)| {
        let (text, way, target) = match order {
            Order::GoAlong { path, .. } if path.is_empty() => return None,
            Order::GoAlong { path, .. } => ("Vai andar".to_owned(), path.clone(), None),
            Order::GoTo { dest, .. } => ("Vai andar".to_owned(), vec![*dest], None),
            Order::Follow { target, .. } => (
                format!("Vai seguir {}", label(*target)),
                Vec::new(),
                Some(*target),
            ),
            Order::Approach { target, .. } => (
                format!("Vai de encontro a {}", label(*target)),
                Vec::new(),
                Some(*target),
            ),
        };
        Some(Shown {
            piece,
            name: label(piece),
            text,
            way,
            target,
            stops: stops(piece),
        })
    };
    board.orders().iter().filter_map(one).collect()
}

/// A ordem de parar: o caminho vazio, que troca a ordem que a peça tinha. `None` se ela não tem nenhuma.
pub fn stop_intent(board: &Board, piece: u32) -> Option<Intent> {
    let speed = match board.orders().get(piece)? {
        Order::GoAlong { path, .. } if path.is_empty() => return None,
        Order::GoAlong { speed, .. }
        | Order::GoTo { speed, .. }
        | Order::Follow { speed, .. }
        | Order::Approach { speed, .. } => *speed,
    };
    let order = Order::GoAlong {
        path: Vec::new(),
        speed,
        jump: false,
    };
    Some(Intent::Order { piece, order })
}

/// Um retângulo da tela, em pixels do tabuleiro.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Area {
    pub x0: f64,
    pub y0: f64,
    pub x1: f64,
    pub y1: f64,
}

impl Area {
    /// Quanto de `other` este cobre, em pixels quadrados.
    pub fn over(&self, other: &Self) -> f64 {
        let w = self.x1.min(other.x1) - self.x0.max(other.x0);
        let h = self.y1.min(other.y1) - self.y0.max(other.y0);
        w.max(0.0) * h.max(0.0)
    }

    /// O menor retângulo com os dois.
    pub fn with(&self, other: &Self) -> Self {
        Self {
            x0: self.x0.min(other.x0),
            y0: self.y0.min(other.y0),
            x1: self.x1.max(other.x1),
            y1: self.y1.max(other.y1),
        }
    }

    /// Se o ponto está dentro.
    pub fn has(&self, x: f64, y: f64) -> bool {
        (self.x0..=self.x1).contains(&x) && (self.y0..=self.y1).contains(&y)
    }
}

/// Quanto o botão entra na peça: sem fresta entre os dois, o ponteiro vai de um ao outro sem passar pelo chão.
const TOUCH: f64 = 3.0;

/// Onde pôr o botão de tamanho `size`, encostado na peça que ocupa `piece`, dentro do tabuleiro `stage`: o primeiro
/// lugar que não cobre peça nem outro botão (`busy`), de preferência também nenhum nome (`names`). Tenta a direita, a
/// esquerda, embaixo, em cima e os cantos; sem lugar livre, fica o que cobre menos.
pub fn beside(
    piece: &Area,
    size: (f64, f64),
    stage: (f64, f64),
    busy: &[Area],
    names: &[Area],
) -> Area {
    let (w, h) = size;
    let (right, left) = (piece.x1 - TOUCH, piece.x0 + TOUCH - w);
    let (under, above) = (piece.y1 - TOUCH, piece.y0 + TOUCH - h);
    let middle = (piece.y0 + piece.y1 - h) * 0.5;
    let center = (piece.x0 + piece.x1 - w) * 0.5;
    let (low, high) = (piece.y1 - h, piece.y0);
    let spots = [
        (right, middle),
        (left, middle),
        (right, low),
        (left, low),
        (right, high),
        (left, high),
        (center, under),
        (center, above),
        (right, under),
        (left, under),
        (right, above),
        (left, above),
    ];
    // o que passa da borda volta para dentro, e então cobre a própria peça
    let own = Area {
        x0: piece.x0 + TOUCH,
        y0: piece.y0 + TOUCH,
        x1: piece.x1 - TOUCH,
        y1: piece.y1 - TOUCH,
    };
    let put = |(x, y): (f64, f64)| {
        let x = x.min(stage.0 - w).max(0.0);
        let y = y.min(stage.1 - h).max(0.0);
        Area {
            x0: x,
            y0: y,
            x1: x + w,
            y1: y + h,
        }
    };
    let cost = |a: &Area| {
        let sum = |all: &[Area]| all.iter().map(|o| a.over(o)).sum::<f64>();
        (sum(busy) + a.over(&own), sum(names))
    };
    let mut best = put(spots[0]);
    let mut least = cost(&best);
    for spot in &spots[1..] {
        let at = put(*spot);
        let c = cost(&at);
        if c < least {
            (best, least) = (at, c);
        }
    }
    best
}

#[cfg(test)]
mod place_tests {
    use super::{Area, beside};

    const STAGE: (f64, f64) = (600.0, 400.0);
    const SIZE: (f64, f64) = (60.0, 24.0);

    fn area(x0: f64, y0: f64, x1: f64, y1: f64) -> Area {
        Area { x0, y0, x1, y1 }
    }

    /// Com lugar, à direita, encostado e no meio da altura; tomado, passa ao outro lado; e assim por diante.
    #[test]
    fn it_goes_to_the_other_side_when_there_is_no_room() {
        let piece = area(200.0, 200.0, 240.0, 240.0);
        let put = |busy: &[Area], names: &[Area]| beside(&piece, SIZE, STAGE, busy, names);
        let right = area(237.0, 208.0, 297.0, 232.0);
        let left = area(143.0, 208.0, 203.0, 232.0);
        assert_eq!(put(&[], &[]), right);
        let east = area(250.0, 150.0, 290.0, 290.0);
        assert_eq!(put(&[east], &[]), left);
        // um nome também o afasta, mas a peça pesa mais
        assert_eq!(put(&[], &[east]), left);
        let rest = area(0.0, 0.0, 236.0, 400.0);
        assert_eq!(put(&[], &[rest]), right);
        assert_eq!(put(&[east], &[rest]).over(&east), 0.0);
        // os dois lados tomados: embaixo
        let west = area(150.0, 150.0, 188.0, 290.0);
        assert_eq!(
            put(&[area(252.0, 150.0, 290.0, 290.0), west], &[]).y0,
            237.0
        );
    }

    /// Na borda do tabuleiro ele fica inteiro do lado de dentro, sem cobrir a peça.
    #[test]
    fn at_the_edge_it_stays_inside() {
        let cards = [
            area(555.0, 200.0, 595.0, 240.0),
            area(5.0, 200.0, 45.0, 240.0),
            area(560.0, 0.0, 600.0, 40.0),
            area(0.0, 360.0, 40.0, 400.0),
        ];
        for piece in cards {
            let at = beside(&piece, SIZE, STAGE, &[], &[]);
            assert!(at.x0 >= 0.0 && at.y0 >= 0.0 && at.x1 <= STAGE.0 && at.y1 <= STAGE.1);
            // encosta: entra 3 px na peça, na altura do botão, e não mais
            assert_eq!(at.over(&piece), 3.0 * SIZE.1, "{piece:?} {at:?}");
        }
    }

    /// A peça mais baixa que o botão, na borda de cima e na de baixo: ele também não sai do tabuleiro.
    #[test]
    fn a_low_piece_keeps_it_inside_too() {
        let high = beside(&area(300.0, 0.0, 340.0, 10.0), SIZE, STAGE, &[], &[]);
        assert_eq!((high.x0, high.y0), (337.0, 0.0));
        let low = beside(&area(300.0, 390.0, 340.0, 400.0), SIZE, STAGE, &[], &[]);
        assert_eq!((low.x0, low.y0), (337.0, 376.0));
    }

    /// O retângulo com a peça e o botão tem todo o caminho reto entre os dois, e nada além.
    #[test]
    fn the_way_to_the_button_is_held() {
        let (piece, button) = (area(10.0, 20.0, 30.0, 40.0), area(27.0, 35.0, 80.0, 60.0));
        let held = piece.with(&button);
        assert_eq!(held, button.with(&piece));
        assert_eq!(held, area(10.0, 20.0, 80.0, 60.0));
        for (x, y, inside) in [
            (10.0, 20.0, true),
            (80.0, 60.0, true),
            (9.0, 30.0, false),
            (81.0, 30.0, false),
            (40.0, 19.0, false),
            (40.0, 61.0, false),
        ] {
            assert_eq!(held.has(x, y), inside, "{x} {y}");
        }
    }

    /// Cercada, fica onde cobre menos.
    #[test]
    fn with_no_room_it_covers_the_least() {
        let piece = area(200.0, 200.0, 240.0, 240.0);
        let around = [
            area(100.0, 100.0, 198.0, 340.0),
            area(242.0, 100.0, 340.0, 340.0),
            area(198.0, 100.0, 242.0, 198.0),
            area(198.0, 250.0, 242.0, 340.0),
        ];
        let at = beside(&piece, SIZE, STAGE, &around, &[]);
        assert_eq!((at.x0, at.y0), (190.0, 237.0));
    }
}

#[cfg(test)]
#[cfg(feature = "mestre")]
mod tests {
    use super::*;
    use crate::mesa::Table;
    use crate::mesa::tests::{log_through, map};
    use centelha_grid::board::{Event, Role, apply, validate};
    use centelha_grid::clock::Mode;

    fn act(board: &mut Board, table: &Table, role: Role, intent: &Intent) -> Vec<Event> {
        let events = validate(board, table.map(), role, intent).unwrap();
        for e in &events {
            apply(board, table.map(), e).unwrap();
        }
        events
    }

    fn p(x: i32, y: i32) -> Point {
        Point::new(x, y).unwrap()
    }

    /// Cada tipo de ordem aparece com o texto e a linha dela; mandada parar, some, e a peça não sai do lugar.
    #[test]
    fn every_order_shows_until_it_is_stopped() {
        let table = Table::open(&map(), Mode::Pgr, &log_through(14)).unwrap();
        let mut board = table.board().clone();
        let label = |id: u32| format!("Peça {id}");
        let see = |b: &Board| shown(b, &label, &|id| id == 1);
        assert_eq!(stop_intent(&board, 1), None);
        let ids: Vec<u32> = table
            .ids()
            .into_iter()
            .filter(|&n| table.in_clock(n))
            .collect();
        let other = ids.iter().copied().find(|&n| n != 1).unwrap();
        let speed = 250;
        let path = vec![p(440, 300), p(450, 320)];
        let orders = [
            (
                Order::GoAlong {
                    path: path.clone(),
                    speed,
                    jump: true,
                },
                ("Vai andar".to_owned(), path, None),
            ),
            (
                Order::GoTo {
                    dest: p(450, 320),
                    speed,
                    jump: false,
                },
                ("Vai andar".to_owned(), vec![p(450, 320)], None),
            ),
            (
                Order::Follow {
                    target: other,
                    speed,
                },
                (format!("Vai seguir Peça {other}"), vec![], Some(other)),
            ),
            (
                Order::Approach {
                    target: other,
                    speed,
                    jump: false,
                },
                (
                    format!("Vai de encontro a Peça {other}"),
                    vec![],
                    Some(other),
                ),
            ),
        ];
        for (order, (text, way, target)) in orders {
            act(
                &mut board,
                &table,
                Role::Master,
                &Intent::Order { piece: 1, order },
            );
            let want = Shown {
                piece: 1,
                name: "Peça 1".to_owned(),
                text,
                way,
                target,
                stops: true,
            };
            assert_eq!(see(&board), [want]);
            let stop = stop_intent(&board, 1).unwrap();
            act(&mut board, &table, Role::Master, &stop);
            assert_eq!(see(&board), []);
            // já parada, não há o que parar
            assert_eq!(stop_intent(&board, 1), None);
        }
        let at = board.pieces().get(1).unwrap().pos;
        act(&mut board, &table, Role::Master, &Intent::CloseTick);
        assert_eq!(board.pieces().get(1).unwrap().pos, at);
    }

    /// A de outra peça aparece, sem o botão para quem não pode parar.
    #[test]
    fn who_cannot_stop_it_only_sees_it() {
        let table = Table::open(&map(), Mode::Pgr, &log_through(14)).unwrap();
        let mut board = table.board().clone();
        let order = Order::GoTo {
            dest: p(450, 320),
            speed: 100,
            jump: false,
        };
        act(
            &mut board,
            &table,
            Role::Master,
            &Intent::Order { piece: 1, order },
        );
        let all = shown(&board, &|n| n.to_string(), &|_| false);
        assert_eq!(
            all.iter().map(|o| (o.piece, o.stops)).collect::<Vec<_>>(),
            [(1, false)]
        );
    }
}
