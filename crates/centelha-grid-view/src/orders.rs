//! As ordens de movimento que as peças do combate ainda têm (tarefa 145): o que a tela do Mestre e a do jogador
//! mostram em cada peça, e a ordem de parar. Quem desenha é o `web::orders`.
//!
//! Saem todas do `Board` da tela. O do jogador vem da vista do grupo, que já não traz a ordem de quem ele não vê, nem
//! a que mira uma peça fora da vista.

use centelha_grid::Point;
use centelha_grid::board::view::{crosses, solid_walls};
use centelha_grid::board::{Board, EventKind, Intent, Owner, Piece, reaches_door};
use centelha_grid::clock::ClockEvent;
use centelha_grid::door::DoorUse;
use centelha_grid::map::{DoorState, Map, Opening};
use centelha_grid::path::Wall;
use centelha_grid::tick::Order;

use crate::board::Outcome;
use crate::combat::capital;
use crate::menu::{Line, named};
use crate::scene::Scene;

/// O que se faz com outra peça como alvo.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Aim {
    /// Seguir: vai para onde ela está e para ao encostar.
    Follow,
    /// Ir ao encontro: para na distância de combate.
    Approach,
}

/// A ordem de `piece` com outra peça como alvo, no passo de Batalha. Nada, se ela não está na luta ou o alvo é ela mesma.
pub fn aim(board: &Board, piece: u32, target: u32, how: Aim) -> Option<Intent> {
    if piece == target || board.clock().piece(piece).is_none() || !board.pieces().contains(target) {
        return None;
    }
    let speed = board.pieces().get(piece)?.pace.movement_cm;
    let order = match how {
        Aim::Follow => Order::Follow { target, speed },
        Aim::Approach => Order::Approach {
            target,
            speed,
            jump: false,
        },
    };
    Some(Intent::Order { piece, order })
}

/// A prévia de um gesto, com o custo do caminho dele, e se ele passa.
type Tell<'a> = &'a dyn Fn(&Intent, Option<u64>) -> (String, bool);

/// As linhas do menu da peça `target` que mandam a peça `who` (o lugar dela na cena e o número) até ela. O motor anda em linha
/// reta: se algo barra a reta e há como dar a volta, a ordem é ir pelo caminho até a distância de combate de onde a outra está
/// agora, e a linha o diz. `tell` é a prévia de quem olha, com o custo do caminho.
pub(crate) fn aim_lines(
    board: &Board,
    (tiles, scene): crate::menu::Ground,
    (mover, piece): (usize, u32),
    target: u32,
    tell: Tell<'_>,
) -> Vec<Line> {
    // a cena segue a ordem das peças do motor
    let at = board.pieces().iter().position(|(&id, _)| id == target);
    let way = at.zip(board.pieces().get(piece)).and_then(|(at, p)| {
        let route = tiles.around(scene, mover, at, p.reach)?;
        let go = crate::combat::floor_intent(board, piece, &route.points, false)?;
        crate::way::fits(&go).then_some((go, route.cost))
    });
    let line = |(text, how): (&str, Aim)| {
        let straight = aim(board, piece, target, how)?;
        Some(match &way {
            Some((go, cost)) => {
                let text = format!("{text}, dando a volta");
                Line::ask(&text, go.clone(), tell(go, *cost), *cost)
            }
            None => {
                let told = tell(&straight, None);
                Line::ask(text, straight, told, None)
            }
        })
    };
    [("Seguir", Aim::Follow), ("Ir ao encontro", Aim::Approach)]
        .into_iter()
        .filter_map(line)
        .collect()
}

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
    /// Por onde ela quer ir pela parede e pelo teto, desde onde está, em cm: `(x, altura, z)`.
    pub climb: Vec<(i32, i32, i32)>,
    /// A peça que ela mira: a linha vai até onde ela está na tela.
    pub target: Option<u32>,
    /// Quem olha pode mandar parar.
    pub stops: bool,
}

/// O que a ordem faz: "vai andar", "vai seguir Corvo", "vai ao encontro de Corvo". Nada na de parar. `who` diz o alvo, e `of`,
/// o alvo com "de".
pub(crate) fn order_words(
    order: &Order,
    map: &Map,
    who: &dyn Fn(u32) -> String,
    of: &dyn Fn(u32) -> String,
) -> Option<String> {
    Some(match order {
        Order::GoAlong { path, .. } if path.is_empty() => return None,
        Order::GoAlong { .. } | Order::GoTo { .. } => "vai andar".to_owned(),
        Order::Climb { .. } => "vai escalar".to_owned(),
        Order::Use { wall, what, .. } => named(
            map,
            *wall,
            match what {
                DoorUse::Open => "vai abrir a porta",
                DoorUse::Close => "vai fechar a porta",
                DoorUse::Slam => "vai fechar a porta depressa",
                DoorUse::Pass => "vai passar pela janela",
                DoorUse::Lock => "vai trancar a porta",
                DoorUse::Unlock => "vai destrancar a porta",
                DoorUse::Force => "vai forçar a fechadura da porta",
            },
        ),
        Order::Follow { target, .. } => format!("vai seguir {}", who(*target)),
        Order::Approach { target, .. } => format!("vai ao encontro {}", of(*target)),
    })
}

/// As ordens do tabuleiro, em ordem de peça, com as aberturas pelo nome que têm em `map`. A de caminho vazio é a de parar, e não aparece.
pub fn shown(
    board: &Board,
    map: &Map,
    label: &dyn Fn(u32) -> String,
    stops: &dyn Fn(u32) -> bool,
) -> Vec<Shown> {
    let one = |(&piece, order): (&u32, &Order)| {
        let text = order_words(order, map, label, &|id| format!("de {}", label(id)))?;
        let (way, target) = match order {
            Order::GoAlong { path, .. } | Order::Use { path, .. } => (path.clone(), None),
            Order::GoTo { dest, .. } => (vec![*dest], None),
            Order::Climb { .. } => (Vec::new(), None),
            Order::Follow { target, .. } | Order::Approach { target, .. } => {
                (Vec::new(), Some(*target))
            }
        };
        Some(Shown {
            piece,
            name: label(piece),
            text: capital(&text),
            way,
            climb: crate::climb::ordered(board, map, piece),
            target,
            stops: stops(piece),
        })
    };
    board.orders().iter().filter_map(one).collect()
}

/// As ordens de `all` que a tela do jogador mostra, com o mapa dos jogadores (`map`). O Mestre pode traçar um caminho por
/// uma porta secreta que o grupo não conhece, e a linha que cruza o muro a contaria. A ordem assim some inteira; na peça
/// de quem olha (`mine`), some a linha, e ficam o texto e o botão. A porta e a janela do mapa dele não escondem nada.
pub fn known(all: Vec<Shown>, board: &Board, map: &Map, mine: &dyn Fn(u32) -> bool) -> Vec<Shown> {
    let walls = solid_walls(map);
    let seen = |mut o: Shown| {
        let mut line = vec![board.pieces().get(o.piece)?.pos];
        line.extend(&o.way);
        if crosses(&walls, &line) {
            if !mine(o.piece) {
                return None;
            }
            o.way.clear();
        }
        Some(o)
    };
    all.into_iter().filter_map(seen).collect()
}

/// A distância do corpo à porta aonde a peça vai, em cm.
const DOOR_GAP_CM: i32 = 10;

/// A ordem de ir até a porta do muro `wall` e usá-la: abrir a fechada, fechar a aberta. Só para a peça que está na
/// luta. Quem já alcança a porta não anda; quem está longe vai ao lado dela a que chega gastando menos. `None` se ali
/// não há porta que ela possa usar, ou se a tela não achou caminho: aí vale o gesto de sempre, que diz por quê. Com
/// `hurry`, fecha depressa; a fechada abre do mesmo jeito.
///
/// `who` é o lugar da peça na cena e o número dela; `(board, map)` são os do motor, e `(tiles, scene)`, os da tela.
pub fn use_door(
    (board, map): (&Board, &Map),
    (tiles, scene): (&crate::board::Board, &Scene),
    who: (usize, u32),
    wall: usize,
    hurry: bool,
) -> Option<Intent> {
    let (mover, piece) = who;
    board.clock().piece(piece)?;
    let here = |o: &&Opening| o.wall() == wall;
    let secret = map.openings().iter().find(here)?.secret();
    let now = board.doors().get(wall)?;
    let player = matches!(board.pieces().get(piece)?.owner, Owner::Player(_));
    if player && secret && !now.revealed {
        return None;
    }
    let what = match now.state {
        DoorState::Open if hurry => DoorUse::Slam,
        DoorState::Open => DoorUse::Close,
        DoorState::Closed => DoorUse::Open,
    };
    let p = board.pieces().get(piece)?;
    let reaches = |at: Point| reaches_door(board, map, (piece, at), wall);
    let path = path_beside(map.walls().get(wall)?, (tiles, scene), (mover, p), reaches)?;
    let order = Order::Use {
        wall,
        what,
        path,
        speed: p.pace.movement_cm,
    };
    Some(Intent::Order { piece, order })
}

/// O caminho da peça `p`, a `mover` da cena, até o lado mais perto do vão `w` de onde ela o alcança (`reaches`). Vazio se já o
/// alcança; nada se não há como chegar.
pub(crate) fn path_beside(
    w: &Wall,
    (tiles, scene): (&crate::board::Board, &Scene),
    (mover, p): (usize, &Piece),
    reaches: impl Fn(Point) -> bool,
) -> Option<Vec<Point>> {
    if reaches(p.pos) {
        return Some(Vec::new());
    }
    let radius = p.swarm.unwrap_or(p.radius);
    let to_side = |side: i64| {
        let at = Some(beside_door(w, side, radius)?).filter(|&at| reaches(at))?;
        let r = tiles.route_with(scene, mover, at, false)?;
        // pelo chão que o grupo não viu também se vai, como ao andar: sem preço, e só se o outro lado não o tem
        let cost = match r.cost {
            Some(cost) => (false, cost),
            None if r.outcome == Outcome::Unseen => (true, r.length),
            None => return None,
        };
        (r.points.len() > 1).then_some((cost, r.points))
    };
    let sides = [1, -1].into_iter().filter_map(to_side);
    Some(sides.min_by_key(|(cost, _)| *cost)?.1.split_off(1))
}

/// O lugar diante do meio da porta, do lado `side` (1 ou -1), com o corpo de raio `radius` a [`DOOR_GAP_CM`] dela.
/// `None` se ele cai fora do limite das coordenadas.
fn beside_door(w: &Wall, side: i64, radius: i32) -> Option<Point> {
    let (a, b) = (w.a(), w.b());
    let mid = (
        i64::midpoint(i64::from(a.x()), i64::from(b.x())),
        i64::midpoint(i64::from(a.y()), i64::from(b.y())),
    );
    let d = (
        i64::from(b.x()) - i64::from(a.x()),
        i64::from(b.y()) - i64::from(a.y()),
    );
    let len = i64::try_from((d.0 * d.0 + d.1 * d.1).unsigned_abs().isqrt())
        .unwrap_or(1)
        .max(1);
    let off = i64::from(radius + w.thickness() / 2 + DOOR_GAP_CM);
    let x = i32::try_from(mid.0 - side * d.1 * off / len).ok()?;
    let y = i32::try_from(mid.1 + side * d.0 * off / len).ok()?;
    Point::new(x, y).ok()
}

/// O que o clique na porta ou na janela do muro `wall` faz, na luta, pelos eventos `kinds` que a ordem daria: a peça livre e ao alcance começa já, e a
/// ocupada guarda a ordem até ficar livre.
pub fn use_text<'a>(
    (map, wall): (&Map, usize),
    what: DoorUse,
    path: &[Point],
    kinds: impl IntoIterator<Item = &'a EventKind>,
) -> String {
    let begins = |k: &EventKind| matches!(k, EventKind::Clock(ClockEvent::Declare { .. }));
    let now = kinds.into_iter().any(begins);
    let text = match (what, path.is_empty()) {
        (DoorUse::Open, true) if now => "Clique para abrir a porta: o Preparo é neste Tick",
        (DoorUse::Open, true) => "Clique para abrir a porta quando a peça ficar livre",
        (DoorUse::Open, false) => "Clique para ir até a porta e abrir",
        (DoorUse::Close, true) if now => "Clique para fechar a porta em 2 Ticks",
        (DoorUse::Close, true) => "Clique para fechar a porta quando a peça ficar livre",
        (DoorUse::Close, false) => "Clique para ir até a porta e fechar",
        (DoorUse::Slam, true) if now => "Clique para fechar a porta depressa, neste Tick",
        (DoorUse::Slam, true) => "Clique para fechar a porta depressa quando a peça ficar livre",
        (DoorUse::Slam, false) => "Clique para ir até a porta e fechar depressa",
        (DoorUse::Pass, true) if now => "Clique para passar pela janela em 2 Ticks",
        (DoorUse::Pass, true) => "Clique para passar pela janela quando a peça ficar livre",
        (DoorUse::Pass, false) => "Clique para ir até a janela e passar",
        (DoorUse::Lock, true) => "Clique para trancar a porta em 2 Ticks",
        (DoorUse::Lock, false) => "Clique para ir até a porta e trancar",
        (DoorUse::Unlock, true) => "Clique para destrancar a porta em 2 Ticks",
        (DoorUse::Unlock, false) => "Clique para ir até a porta e destrancar",
        (DoorUse::Force, true) => "Clique para forçar a fechadura da porta: 10 Ticks de Preparo",
        (DoorUse::Force, false) => "Clique para ir até a porta e forçar a fechadura",
    };
    named(map, wall, text)
}

/// O que a prévia diz do Shift, quando ele fecha depressa: só sem caminho começado (com um, ele põe outro ponto).
pub fn shift_hint(intent: &Intent) -> &'static str {
    match intent {
        Intent::Order {
            order:
                Order::Use {
                    what: DoorUse::Close,
                    path,
                    ..
                },
            ..
        } if path.is_empty() => ". Com Shift, depressa: 1 Tick, com barulho",
        Intent::Order {
            order:
                Order::Use {
                    what: DoorUse::Close,
                    ..
                },
            ..
        } => ". Com Shift, depressa e com barulho",
        _ => "",
    }
}

/// A ordem de parar: o caminho vazio, que troca a ordem que a peça tinha. `None` se ela não tem nenhuma.
pub fn stop_intent(board: &Board, piece: u32) -> Option<Intent> {
    let speed = match board.orders().get(piece)? {
        Order::GoAlong { path, .. } if path.is_empty() => return None,
        Order::GoAlong { speed, .. }
        | Order::GoTo { speed, .. }
        | Order::Use { speed, .. }
        | Order::Follow { speed, .. }
        | Order::Approach { speed, .. }
        | Order::Climb { speed, .. } => *speed,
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

    /// Dois retângulos só se cobrem quando se cruzam nos dois eixos: separados num deles, ou nos dois, é zero.
    #[test]
    fn apart_they_cover_nothing() {
        let a = area(100.0, 100.0, 140.0, 140.0);
        for other in [
            area(150.0, 150.0, 190.0, 190.0),
            area(10.0, 10.0, 90.0, 90.0),
            area(150.0, 10.0, 190.0, 90.0),
            area(150.0, 100.0, 190.0, 140.0),
            area(100.0, 150.0, 140.0, 190.0),
        ] {
            assert_eq!((a.over(&other), other.over(&a)), (0.0, 0.0), "{other:?}");
        }
        assert_eq!(a.over(&area(130.0, 120.0, 190.0, 190.0)), 200.0);
    }

    /// Na borda esquerda, com a direita tomada: a esquerda poria o botão em cima da própria peça, e ele vai para baixo.
    #[test]
    fn at_the_left_edge_with_the_right_taken_it_goes_under() {
        let piece = area(5.0, 200.0, 45.0, 240.0);
        let east = area(46.0, 150.0, 120.0, 290.0);
        let at = beside(&piece, SIZE, STAGE, &[east], &[]);
        assert_eq!((at.x0, at.y0), (0.0, 237.0));
        assert_eq!(at.over(&east), 14.0 * 24.0);
    }

    /// Com os lados e embaixo tomados, em cima; com o meio de cima também, os cantos de cima, a direita antes.
    #[test]
    fn above_and_the_corners_above() {
        let piece = area(200.0, 200.0, 240.0, 240.0);
        let put = |busy: &[Area]| {
            let at = beside(&piece, SIZE, STAGE, busy, &[]);
            assert!(busy.iter().all(|b| at.over(b) == 0.0), "{at:?}");
            (at.x0, at.y0)
        };
        let west = area(100.0, 205.0, 199.0, 300.0);
        let east = area(241.0, 205.0, 340.0, 300.0);
        let under = area(199.0, 241.0, 241.0, 300.0);
        assert_eq!(put(&[west, east, under]), (190.0, 179.0));
        let top = area(205.0, 100.0, 235.0, 199.0);
        assert_eq!(put(&[west, east, under, top]), (237.0, 179.0));
        let corner = area(241.0, 100.0, 340.0, 199.0);
        assert_eq!(put(&[west, east, under, top, corner]), (143.0, 179.0));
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
    use crate::names::Tags;
    use centelha_grid::board::{Event, Role, apply, validate};
    use centelha_grid::clock::Mode;
    use centelha_grid::ground::Support;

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

    /// Na luta, o clique na porta dá a ordem de usar: sem caminho para quem já a alcança, e até o lado mais perto para
    /// quem está longe. A janela, o muro, a secreta que o grupo não conhece e a peça fora da luta ficam com o gesto de
    /// sempre.
    #[test]
    fn the_door_in_the_fight_is_an_order() {
        let order = |t: &Table, piece: u32, wall: usize| {
            let (scene, ids) = crate::mesa::scene_of(t, &[], &mut Tags::default());
            let tiles = crate::board::Board::new(&scene);
            let at = ids.iter().position(|&n| n == piece).unwrap();
            let i = use_door(
                (t.board(), t.map()),
                (&tiles, &scene),
                (at, piece),
                wall,
                false,
            )?;
            match i {
                Intent::Order { piece: who, order } if who == piece => Some(order),
                _ => panic!("{i:?}"),
            }
        };
        let using = |wall, path| {
            Some(Order::Use {
                wall,
                what: DoorUse::Close,
                path,
                speed: 250,
            })
        };
        // a 1 está em (440, 450), junto da porta aberta do muro 1; a 3, do Mestre, em (700, 200)
        let mut t = Table::open(&map(), Mode::Pgr, &log_through(14)).unwrap();
        assert_eq!(order(&t, 1, 1), using(1, vec![]));
        let far = order(&t, 3, 1).unwrap();
        let Order::Use { path, .. } = &far else {
            panic!("{far:?}")
        };
        assert_eq!(path.last(), Some(&p(540, 450)));
        assert!(
            !path.contains(&p(700, 200)),
            "o lugar dela não é ponto do caminho"
        );
        assert_eq!(far, using(1, path.clone()).unwrap());
        // do outro lado da mesma porta, com a 1 fora do caminho, o outro lugar
        let mut left = t.clone();
        for (piece, to) in [(1, p(200, 900)), (3, p(200, 450))] {
            let put = Intent::Reposition { piece, to };
            let events = validate(left.board(), left.map(), Role::Master, &put).unwrap();
            left.take(&events).unwrap();
        }
        let Some(Order::Use { path, .. }) = order(&left, 3, 1) else {
            panic!("sem ordem")
        };
        assert_eq!(path.last(), Some(&p(460, 450)));
        // chegando lá, ela alcança a porta
        let mut board = t.board().clone();
        let put = Intent::Reposition {
            piece: 3,
            to: p(565, 450),
        };
        assert!(!reaches_door(
            &board,
            t.map(),
            (3, board.pieces().get(3).unwrap().pos),
            1
        ));
        act(&mut board, &t, Role::Master, &put);
        assert!(reaches_door(
            &board,
            t.map(),
            (3, board.pieces().get(3).unwrap().pos),
            1
        ));
        // a janela se abre como a porta, e as frases dizem o nome dela
        let Some(Order::Use { what, path, .. }) = order(&t, 1, 4) else {
            panic!("sem ordem")
        };
        assert_eq!((what, path.len()), (DoorUse::Open, 1));
        assert_eq!(
            use_text((t.map(), 4), what, &path, []),
            "Clique para ir até a janela e abrir"
        );
        let mut going = t.board().clone();
        let intent = Intent::Order {
            piece: 1,
            order: order(&t, 1, 4).unwrap(),
        };
        act(&mut going, &t, Role::Master, &intent);
        let told = shown(&going, t.map(), &|n| n.to_string(), &|_| true);
        assert_eq!(told[0].text, "Vai abrir a janela");
        // o muro, o que não existe, e a secreta, que só a do Mestre usa
        for wall in [0, 3, 99] {
            assert_eq!((order(&t, 1, wall), order(&t, 3, wall)), (None, None));
        }
        assert_eq!(order(&t, 1, 2), None);
        assert!(order(&t, 3, 2).is_some());
        let reveal = crate::mesa::door_intent(None, 2, Some(true), true);
        let events = validate(t.board(), t.map(), Role::Master, &reveal).unwrap();
        t.take(&events).unwrap();
        assert!(order(&t, 1, 2).is_some());
        let before = Table::open(&map(), Mode::Pgr, &log_through(12)).unwrap();
        assert_eq!(order(&before, 1, 1), None);
        // a fechada, abre
        let shut = Table::open(&map(), Mode::Pgr, &log_through(14)).unwrap();
        let mut shut = shut;
        let close = crate::mesa::door_intent(None, 1, Some(true), false);
        let events = validate(shut.board(), shut.map(), Role::Master, &close).unwrap();
        shut.take(&events).unwrap();
        let Some(Order::Use { what, .. }) = order(&shut, 1, 1) else {
            panic!("sem ordem")
        };
        assert_eq!(what, DoorUse::Open);
        let begins = EventKind::Clock(ClockEvent::Declare {
            piece: 1,
            action: centelha_grid::clock::Action {
                timing: what.timing(),
                kind: centelha_grid::clock::ActionKind::Door { wall: 1, what },
            },
        });
        assert_eq!(
            [
                use_text((shut.map(), 1), what, &[], [&begins]),
                use_text((shut.map(), 1), what, &[p(1, 1)], []),
            ],
            [
                "Clique para abrir a porta: o Preparo é neste Tick",
                "Clique para ir até a porta e abrir"
            ]
        );
    }

    /// Ao lado da porta aberta, depressa ou não, a ordem é a mesma, menos o que se faz.
    #[test]
    fn in_a_hurry_only_the_use_changes() {
        let ask = |t: &Table, hurry| {
            let (scene, ids) = crate::mesa::scene_of(t, &[], &mut Tags::default());
            let tiles = crate::board::Board::new(&scene);
            let at = ids.iter().position(|&n| n == 1).unwrap();
            use_door((t.board(), t.map()), (&tiles, &scene), (at, 1), 1, hurry).unwrap()
        };
        let what = |i: &Intent| match i {
            Intent::Order {
                order: Order::Use { what, path, .. },
                ..
            } if path.is_empty() => *what,
            _ => panic!("{i:?}"),
        };
        let mut t = Table::open(&map(), Mode::Pgr, &log_through(14)).unwrap();
        assert_eq!(what(&ask(&t, false)), DoorUse::Close);
        assert_eq!(what(&ask(&t, true)), DoorUse::Slam);
        // com Shift, a fechada abre do mesmo jeito
        let shut = crate::mesa::door_intent(None, 1, Some(true), false);
        let events = validate(t.board(), t.map(), Role::Master, &shut).unwrap();
        t.take(&events).unwrap();
        assert_eq!(what(&ask(&t, true)), DoorUse::Open);
        assert_eq!(ask(&t, true), ask(&t, false));
    }

    /// Quem aponta pelo teclado acha a peça em cima do ponto, a folha da porta aberta, e nada no chão limpo.
    #[test]
    fn the_point_of_the_keyboard_finds_the_piece_and_the_door() {
        use crate::pick::Hit;
        let t = Table::open(&map(), Mode::Pgr, &log_through(14)).unwrap();
        let (scene, _) = crate::mesa::scene_of(&t, &[], &mut Tags::default());
        for (i, p) in scene.pieces.iter().enumerate() {
            assert_eq!(scene.near(p.cm), Some(Hit::Piece(i)));
        }
        let leaf = scene.drawn_wall(1).unwrap();
        let cm = |v: f32| (v * 100.0).round() as i32;
        assert_eq!(scene.near((cm(leaf.b.0), cm(leaf.b.1))), Some(Hit::Wall(1)));
        let clear = (0..20)
            .map(|k| (25 + 50 * k, 25))
            .find(|&at| scene.near(at).is_none());
        assert!(clear.is_some());
    }

    /// O fim do caminho é um lugar de onde a peça alcança a porta: a pequena chega mais perto, a grande fica mais longe, e
    /// a que não alcança de lugar nenhum não ganha a ordem.
    #[test]
    fn the_way_to_the_door_ends_in_reach() {
        let way = |radius: i32, reach: i32| {
            let mut t = Table::open(&map(), Mode::Pgr, &log_through(4)).unwrap();
            let mut body = *t.board().pieces().get(3).unwrap();
            // quem não é bípede alcança a porta com o alcance da peça
            (body.radius, body.reach, body.support) = (radius, reach, Support::Other);
            let roll = Intent::Initiative {
                rolls: vec![(3, 12, 0)],
            };
            for i in [
                Intent::Remove { piece: 3 },
                Intent::Place { piece: 3, body },
                roll,
            ] {
                let events = validate(t.board(), t.map(), Role::Master, &i).unwrap();
                t.take(&events).unwrap();
            }
            let (scene, ids) = crate::mesa::scene_of(&t, &[], &mut Tags::default());
            let tiles = crate::board::Board::new(&scene);
            let at = ids.iter().position(|&n| n == 3).unwrap();
            let i = use_door((t.board(), t.map()), (&tiles, &scene), (at, 3), 1, false)?;
            let Intent::Order {
                order: Order::Use { path, .. },
                ..
            } = i
            else {
                panic!("{i:?}")
            };
            let end = *path.last().unwrap();
            assert!(reaches_door(t.board(), t.map(), (3, end), 1));
            Some((path.len(), end))
        };
        let (steps, end) = way(25, 100).unwrap();
        assert_eq!(end, p(540, 450));
        assert_eq!(way(20, 20), Some((steps, p(535, 450))));
        assert_eq!(way(100, 20).map(|w| w.1), Some(p(615, 450)));
        assert_eq!(way(20, 5), None);
    }

    /// Cada tipo de ordem aparece com o texto e a linha dela; mandada parar, some, e a peça não sai do lugar.
    #[test]
    fn every_order_shows_until_it_is_stopped() {
        let table = Table::open(&map(), Mode::Pgr, &log_through(14)).unwrap();
        let mut board = table.board().clone();
        let label = |id: u32| format!("Peça {id}");
        let see = |b: &Board| shown(b, table.map(), &label, &|id| id == 1);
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
                    format!("Vai ao encontro de Peça {other}"),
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
                climb: Vec::new(),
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

    /// A ordem do aliado que cruza um muro do mapa dos jogadores não aparece para eles: ali pode haver uma secreta. Na
    /// peça de quem olha some só a linha. Pela porta do mapa, e sem cruzar nada, aparece inteira.
    #[test]
    fn a_line_across_a_wall_is_not_told() {
        let table = Table::open(&map(), Mode::Pgr, &log_through(14)).unwrap();
        let mut board = table.board().clone();
        // a 1 em (440, 450); no muro de x 500, a porta comum vai de y 400 a 500, e a secreta de 500 a 600
        let along = |path: &[(i32, i32)]| Order::GoAlong {
            path: path.iter().map(|&(x, y)| p(x, y)).collect(),
            speed: 250,
            jump: false,
        };
        let secret = along(&[(440, 550), (600, 550)]);
        let cases = [
            (secret.clone(), false),
            // a volta por ela também, e a reta para lá do muro
            (along(&[(440, 550), (600, 550), (440, 550)]), false),
            (
                Order::GoTo {
                    dest: p(600, 300),
                    speed: 250,
                    jump: false,
                },
                false,
            ),
            (along(&[(600, 450)]), true),
            (along(&[(440, 550), (300, 550)]), true),
        ];
        let see = |b: &Board, map: &Map, mine: bool| {
            let all = shown(b, table.map(), &|n| n.to_string(), &|_| mine);
            (all.clone(), known(all, b, map, &|_| mine))
        };
        for (order, whole) in cases {
            act(
                &mut board,
                &table,
                Role::Master,
                &Intent::Order { piece: 1, order },
            );
            let players = board.doors().players_map(table.map()).0;
            let (all, others) = see(&board, &players, false);
            assert_eq!(others, if whole { all } else { vec![] });
            let (mut all, own) = see(&board, &players, true);
            if !whole {
                all[0].way.clear();
            }
            assert_eq!(own, all);
        }
        // revelada, a secreta é uma porta do mapa deles
        act(
            &mut board,
            &table,
            Role::Master,
            &Intent::Order {
                piece: 1,
                order: secret,
            },
        );
        let (all, seen) = see(&board, &table.map().reveal(2), false);
        assert_eq!(seen, all);
    }

    /// A de outra peça aparece, sem o botão para quem não pode parar.
    /// O Shift só muda o fechar: ao alcance, a prévia diz quanto gasta; de longe, só que é depressa.
    #[test]
    fn the_hint_of_the_shift_is_only_for_the_plain_close() {
        let hint = |what, path| {
            let order = Order::Use {
                wall: 1,
                what,
                path,
                speed: 250,
            };
            shift_hint(&Intent::Order { piece: 1, order })
        };
        assert_eq!(
            hint(DoorUse::Close, vec![]),
            ". Com Shift, depressa: 1 Tick, com barulho"
        );
        assert_eq!(
            hint(DoorUse::Close, vec![Point::new(1, 1).unwrap()]),
            ". Com Shift, depressa e com barulho"
        );
        assert_eq!(hint(DoorUse::Open, vec![]), "");
        assert_eq!(hint(DoorUse::Slam, vec![]), "");
    }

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
        let all = shown(&board, table.map(), &|n| n.to_string(), &|_| false);
        assert_eq!(
            all.iter().map(|o| (o.piece, o.stops)).collect::<Vec<_>>(),
            [(1, false)]
        );
    }
}
