//! O caminho escolhido ponto a ponto: cada ponto de passagem fecha um trecho achado pela busca, e o clique que fecha o caminho
//! manda uma jogada só, com todos os trechos. O motor e o servidor recebem o que já recebiam: uma lista de pontos.

use centelha_grid::Point;
use centelha_grid::board::{Intent, ROUTE_MAX};
use centelha_grid::tick::Order;

use crate::board::{Outcome, Route};
use crate::combat::meters;

/// Como se usa, dito uma vez em cada abertura da página. Cabe numa linha: na página do jogador, uma segunda mudaria a altura
/// do tabuleiro debaixo do ponteiro.
pub const HOW: &str =
    "“Traçar caminho”, ou Shift e clique, põe pontos de passagem. Esc tira o último ponto.";
/// O ponto aonde a peça não chega, ou onde não cabe.
pub const NO_WAY: &str = "A peça não chega a esse ponto: escolha outro.";
/// O caminho passa dos pontos que uma jogada leva.
pub const TOO_LONG: &str = "Pontos demais no caminho: tire um com Esc, ou vá mais perto.";

/// O ponto por onde o caminho já passa.
pub const HERE: &str = "O caminho já passa por esse ponto.";
/// O ponto arrastado para onde a peça não chega, ou para fora do tabuleiro.
pub const KEPT: &str = "A peça não chega a esse ponto: ele volta para onde estava.";
pub const OUTSIDE: &str = "Fora do tabuleiro: o ponto volta para onde estava.";
/// O ponto que não sai, porque os vizinhos dele não se ligam.
pub const NEEDED: &str = "Sem esse ponto a peça não chega aos outros: ele fica.";
/// O caminho que acaba onde a peça não pode parar.
pub const NO_STOP: &str = "A peça não pode parar no último ponto: arraste-o, ou ponha outro.";

/// De quem é o caminho: a peça e onde ela está.
pub type Of = (u32, (i32, i32));

/// O caminho `route` pode terminar num ponto de passagem?
fn takes(route: &Route) -> Result<(), &'static str> {
    if !route.confirmable() {
        return Err(NO_WAY);
    }
    if route.points.len() > ROUTE_MAX {
        return Err(TOO_LONG);
    }
    Ok(())
}

const UNSEEN: &str = "Ponto de passagem: não dá para ver todo o chão até aqui";
const UNSEEN_ALL: &str = "Caminho com o ponto aqui: não dá para ver todo o chão";

/// O que se diz do ponto `k` com o ponteiro em cima dele e o "Traçar caminho" ligado.
pub fn over(k: usize) -> String {
    format!("Clique para tirar o ponto {}, ou arraste-o", k + 1)
}

/// O caminho já mudado, ou por que não muda; e o caminho para a régua, até o último trecho achado ou o que não serve.
pub type Changed = (Result<Way, &'static str>, Option<Route>);

/// A prévia do ponto que se arrasta, e se ele fica ali.
pub fn tell_moved(changed: &Changed) -> (String, bool) {
    match changed {
        (Err(TOO_LONG), _) => (TOO_LONG.to_owned(), false),
        (Err(_), _) => (NO_WAY.to_owned(), false),
        (Ok(_), Some(r)) if r.outcome == Outcome::Unseen => (UNSEEN_ALL.to_owned(), true),
        (Ok(_), r) => {
            let cost = meters(r.as_ref().and_then(|r| r.cost).unwrap_or(0));
            (
                format!("Caminho com o ponto aqui: {cost} m de movimento"),
                true,
            )
        }
    }
}

/// A prévia do ponto de passagem no fim de `route`, e se ele entra.
pub fn tell(route: &Route) -> (String, bool) {
    match takes(route) {
        Err(why) => (why.to_owned(), false),
        Ok(()) if route.outcome == Outcome::Unseen => (UNSEEN.to_owned(), true),
        Ok(()) => {
            let cost = meters(route.cost.unwrap_or(0));
            (
                format!("Ponto de passagem: até aqui, {cost} m de movimento"),
                true,
            )
        }
    }
}

/// Por que a ordem de andar até o fim de `route` não sai: o motor a guardaria, e a peça iria reta contra o que barra. Fora da
/// luta, a resposta é a do motor. A peça em cima de um muro, que a busca não sabe de onde tirar, sai com a ordem de sempre.
pub fn barred(intent: &Intent, route: &Route) -> Option<&'static str> {
    let order = matches!(
        intent,
        Intent::Order {
            order: Order::GoAlong { .. },
            ..
        }
    );
    if !order || route.inside {
        return None;
    }
    match route.outcome {
        Outcome::Ok | Outcome::Over | Outcome::Jump | Outcome::Unseen => None,
        Outcome::NoRoom(_) => Some("A peça não cabe aí: escolha outro lugar."),
        Outcome::OnAlly => Some("Não dá para parar em cima de uma peça aliada."),
        Outcome::Refused(_) | Outcome::NoPath | Outcome::Climb(_) => {
            Some("Não há caminho até aí: escolha outro lugar.")
        }
    }
}

/// A prévia de andar por `route` com `intent`, e se sai. `tell` é a resposta de sempre, com o custo do caminho.
pub fn tell_walk(
    intent: &Intent,
    route: &Route,
    tell: impl Fn(&Intent, Option<u64>) -> (String, bool),
) -> (String, bool) {
    barred(intent, route).map_or_else(|| tell(intent, route.cost), |why| (why.to_owned(), false))
}

/// A jogada de andar cabe no que o motor aceita.
pub fn fits(intent: &Intent) -> bool {
    match intent {
        Intent::Move { route, .. } => route.len() <= ROUTE_MAX,
        // a ordem não leva o lugar de partida
        Intent::Order {
            order: Order::GoAlong { path, .. },
            ..
        } => path.len() <= ROUTE_MAX,
        _ => true,
    }
}

/// Os trechos até o último ponto de passagem.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Way {
    of: Option<Of>,
    path: Vec<Point>,
    /// Quantos pontos o caminho tem no fim de cada trecho.
    ends: Vec<usize>,
}

impl Way {
    /// O caminho já escolhido, do lugar da peça ao último ponto de passagem. Vazio sem nenhum ponto.
    pub fn path(&self) -> &[Point] {
        &self.path
    }

    /// Os pontos de passagem, na ordem.
    pub fn stops(&self) -> impl Iterator<Item = Point> + '_ {
        self.ends
            .iter()
            .filter_map(|&n| self.path.get(n.checked_sub(1)?).copied())
    }

    /// Põe o ponto em que `route` termina: ela já é o caminho inteiro, do lugar da peça até ele. O ponto repetido não conta.
    ///
    /// # Errors
    ///
    /// A frase de por que o ponto não entrou.
    pub fn add(&mut self, of: Of, route: Route) -> Result<(), &'static str> {
        self.keep(Some(of));
        takes(&route)?;
        if route.points.len() > self.path.len().max(1) {
            self.of = Some(of);
            self.path = route.points;
            self.ends.push(self.path.len());
        }
        Ok(())
    }

    /// O caminho com o ponto `k` em `to`, ou sem ele. Os trechos de antes dele ficam, e os outros se acham de novo com `find`,
    /// que recebe o caminho até ali e o ponto seguinte. Não vale se um deles não fecha, ou se os pontos passam do limite.
    pub fn changed(
        &self,
        k: usize,
        to: Option<Point>,
        mut find: impl FnMut(&[Point], Point) -> Option<Route>,
    ) -> Changed {
        let stops: Vec<Point> = self.stops().collect();
        let (Some(of), true) = (self.of, k < stops.len()) else {
            return (Err(NO_WAY), None);
        };
        let ends: Vec<usize> = self.ends.iter().copied().take(k).collect();
        let kept = ends.last().copied().unwrap_or(0);
        let mut new = Self {
            of: self.of,
            path: self.path.iter().copied().take(kept).collect(),
            ends,
        };
        let mut last = None;
        for at in to.into_iter().chain(stops.into_iter().skip(k + 1)) {
            let Some(route) = find(new.path(), at) else {
                return (Err(NO_WAY), None);
            };
            if let Err(why) = new.add(of, route.clone()) {
                return (Err(why), Some(route));
            }
            last = Some(route);
        }
        (Ok(new), last)
    }

    /// Tira o último ponto de passagem. Diz se havia um.
    pub fn back(&mut self) -> bool {
        let had = self.ends.pop().is_some();
        self.path.truncate(self.ends.last().copied().unwrap_or(0));
        had
    }

    /// O caminho só vale para a peça que o começou, e de onde ela estava: outra peça, ou a mesma noutro lugar, o apaga.
    pub fn keep(&mut self, of: Option<Of>) {
        if self.of != of {
            self.clear();
        }
    }

    pub fn clear(&mut self) {
        *self = Self::default();
    }

    /// Quantos pontos há, para o painel da peça escolhida.
    pub fn label(&self) -> String {
        match self.ends.len() {
            0 => String::new(),
            1 => " Caminho com 1 ponto de passagem.".to_owned(),
            n => format!(" Caminho com {n} pontos de passagem."),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(x: i32, y: i32) -> Point {
        Point::new(x, y).expect("ponto")
    }

    fn route(points: Vec<Point>, outcome: Outcome) -> Route {
        Route {
            mover: 0,
            points,
            length: 0,
            cost: Some(0),
            climb: 0,
            outcome,
            jump: None,
            inside: false,
        }
    }

    /// Sem caminho, a ordem não sai; a da peça que já está em cima de um muro sai, e a que não é de andar também.
    #[test]
    fn the_order_without_a_way_is_held() {
        let order = |order| Intent::Order { piece: 1, order };
        let go = order(Order::GoAlong {
            path: vec![p(200, 100)],
            speed: 250,
            jump: false,
        });
        let follow = order(Order::Follow {
            target: 2,
            speed: 250,
        });
        let mut r = route(vec![p(100, 100), p(200, 100)], Outcome::NoPath);
        assert!(barred(&go, &r).is_some());
        assert!(barred(&follow, &r).is_none());
        r.inside = true;
        assert!(barred(&go, &r).is_none());
    }

    #[test]
    fn each_point_closes_a_stretch_and_comes_off_alone() {
        let of = (7, (0, 0));
        let mut w = Way::default();
        assert!(!w.back() && w.label().is_empty());
        w.add(of, route(vec![p(0, 0), p(50, 0), p(100, 0)], Outcome::Ok))
            .unwrap();
        let two = vec![p(0, 0), p(50, 0), p(100, 0), p(100, 90)];
        // passar do passo do Tick é só aviso
        w.add(of, route(two.clone(), Outcome::Over)).unwrap();
        assert_eq!(w.stops().collect::<Vec<_>>(), [p(100, 0), p(100, 90)]);
        assert_eq!(w.path(), two);
        assert_eq!(w.label(), " Caminho com 2 pontos de passagem.");
        // o mesmo ponto de novo não conta
        w.add(of, route(two, Outcome::Ok)).unwrap();
        assert_eq!(w.stops().count(), 2);
        // o que não passa não entra, e não estraga o que há
        assert_eq!(
            w.add(of, route(vec![p(0, 0), p(9, 9)], Outcome::NoPath)),
            Err(NO_WAY)
        );
        assert!(w.back());
        assert_eq!(w.path(), [p(0, 0), p(50, 0), p(100, 0)]);
        assert_eq!(w.label(), " Caminho com 1 ponto de passagem.");
        assert!(w.back() && w.path().is_empty() && !w.back());
        // o ponto onde a peça já está também não conta
        w.add(of, route(vec![p(0, 0)], Outcome::Ok)).unwrap();
        assert_eq!(w.stops().count(), 0);
    }

    #[test]
    fn the_way_is_of_one_piece_in_one_place() {
        let line = || route(vec![p(0, 0), p(50, 0)], Outcome::Ok);
        for (of, kept) in [
            (Some((7, (0, 0))), 1),
            (Some((7, (1, 0))), 0),
            (Some((8, (0, 0))), 0),
            (None, 0),
        ] {
            let mut w = Way::default();
            w.add((7, (0, 0)), line()).unwrap();
            w.keep(of);
            assert_eq!(w.stops().count(), kept, "{of:?}");
        }
        let mut w = Way::default();
        w.add((7, (0, 0)), line()).unwrap();
        w.add((8, (0, 0)), line()).unwrap();
        assert_eq!(w.stops().count(), 1);
    }

    #[test]
    fn the_way_fits_in_one_move() {
        let of = (7, (0, 0));
        let long = |n: usize| route((0..n as i32).map(|x| p(x, 0)).collect(), Outcome::Ok);
        let mut w = Way::default();
        assert_eq!(w.add(of, long(ROUTE_MAX)), Ok(()));
        assert_eq!(w.add(of, long(ROUTE_MAX + 1)), Err(TOO_LONG));
        assert_eq!(w.path().len(), ROUTE_MAX);
        // o clique que fecha: fora da luta a rota leva o lugar de partida, e a ordem não
        let path = |n| long(n).points;
        let walk = |n| Intent::Move {
            piece: 7,
            expect: p(0, 0),
            route: path(n),
        };
        let order = |n| Intent::Order {
            piece: 7,
            order: Order::GoAlong {
                path: path(n),
                speed: 250,
                jump: false,
            },
        };
        assert!(fits(&walk(ROUTE_MAX)) && !fits(&walk(ROUTE_MAX + 1)));
        assert!(fits(&order(ROUTE_MAX)) && !fits(&order(ROUTE_MAX + 1)));
        assert!(fits(&Intent::CloseTick));
    }

    /// A prévia do ponto diz o que o clique com Shift faria.
    #[test]
    fn the_preview_of_a_point_agrees_with_the_click() {
        for (n, outcome, said) in [
            (2, Outcome::Ok, Ok(())),
            (2, Outcome::Over, Ok(())),
            (2, Outcome::NoPath, Err(NO_WAY)),
            (2, Outcome::OnAlly, Err(NO_WAY)),
            (ROUTE_MAX + 1, Outcome::Ok, Err(TOO_LONG)),
        ] {
            let mut r = route((0..n as i32).map(|x| p(x, 0)).collect(), outcome);
            r.cost = Some(320_000);
            let text = said.err().map_or_else(
                || "Ponto de passagem: até aqui, 3,20 m de movimento".to_owned(),
                str::to_owned,
            );
            assert_eq!(tell(&r), (text, said.is_ok()));
            assert_eq!(Way::default().add((7, (0, 0)), r), said);
        }
    }

    /// Uma busca de mentira: em linha reta, e nada chega a x = 999.
    fn straight(so_far: &[Point], at: Point) -> Option<Route> {
        let mut points = so_far.to_vec();
        if points.is_empty() {
            points.push(p(0, 0));
        }
        if points.last() != Some(&at) {
            points.push(at);
        }
        let bad = at.x() == 999;
        Some(route(
            points,
            if bad { Outcome::NoPath } else { Outcome::Ok },
        ))
    }

    fn three() -> Way {
        let mut w = Way::default();
        for at in [p(100, 0), p(100, 100), p(200, 100)] {
            let r = straight(w.path(), at).unwrap();
            w.add((7, (0, 0)), r).unwrap();
        }
        w
    }

    #[test]
    fn one_point_moves_and_the_others_stay() {
        let w = three();
        let ends = [p(100, 0), p(100, 100), p(200, 100)];
        for k in 0..3 {
            let mut asked = Vec::new();
            let (new, last) = w.changed(k, Some(p(50, 50)), |path, at| {
                asked.push(at);
                straight(path, at)
            });
            let new = new.unwrap();
            let mut want = ends;
            want[k] = p(50, 50);
            assert_eq!(new.stops().collect::<Vec<_>>(), want);
            // só os trechos daí em diante se acham de novo, e a régua mostra o caminho inteiro
            assert_eq!(asked, want[k..]);
            assert_eq!(last.unwrap().points, new.path());
            assert_eq!(new.path().first(), Some(&p(0, 0)));
            // o caminho mudado ainda é da mesma peça
            let mut kept = new.clone();
            kept.keep(Some((7, (0, 0))));
            assert_eq!(kept, new);
        }
    }

    #[test]
    fn one_point_comes_out_and_the_others_join() {
        let w = three();
        for k in 0..3 {
            let (new, last) = w.changed(k, None, straight);
            let mut want = vec![p(100, 0), p(100, 100), p(200, 100)];
            want.remove(k);
            assert_eq!(new.unwrap().stops().collect::<Vec<_>>(), want);
            // tirar o último não acha trecho nenhum
            assert_eq!(last.is_none(), k == 2);
        }
        let mut one = Way::default();
        one.add((7, (0, 0)), straight(&[], p(100, 0)).unwrap())
            .unwrap();
        let none = one.changed(0, None, straight).0.unwrap();
        assert!(none.path().is_empty() && none.label().is_empty());
    }

    #[test]
    fn what_does_not_close_changes_nothing() {
        let w = three();
        // o lugar que não serve, e o ponto que não existe
        let bad = w.changed(1, Some(p(999, 0)), straight);
        assert_eq!((bad.0.clone(), w.stops().count()), (Err(NO_WAY), 3));
        assert_eq!(tell_moved(&bad), (NO_WAY.to_owned(), false));
        assert_eq!(bad.1.unwrap().outcome, Outcome::NoPath);
        for to in [None, Some(p(5, 5))] {
            assert_eq!(w.changed(3, to, straight).0, Err(NO_WAY));
            assert_eq!(Way::default().changed(0, to, straight).0, Err(NO_WAY));
        }
        // o vizinho seguinte que já não se alcança
        let cut = w.changed(0, None, |path, at| {
            straight(path, at).filter(|_| at != p(200, 100))
        });
        assert_eq!(cut.0, Err(NO_WAY));
        // o limite dos pontos
        let long = w.changed(1, Some(p(50, 50)), |path, at| {
            let mut r = straight(path, at)?;
            r.points = vec![at; ROUTE_MAX + 1];
            Some(r)
        });
        assert_eq!(tell_moved(&long), (TOO_LONG.to_owned(), false));
    }

    /// Levado para cima do vizinho, o ponto vira um só com ele.
    #[test]
    fn a_point_on_its_neighbour_is_one() {
        let (new, _) = three().changed(1, Some(p(100, 0)), straight);
        assert_eq!(
            new.unwrap().stops().collect::<Vec<_>>(),
            [p(100, 0), p(200, 100)]
        );
    }

    #[test]
    fn the_moved_point_tells_the_whole_way() {
        let told = |outcome, cost| {
            let mut r = route(vec![p(0, 0), p(9, 9)], outcome);
            r.cost = cost;
            tell_moved(&(Ok(three()), Some(r)))
        };
        assert_eq!(
            told(Outcome::Over, Some(320_000)),
            (
                "Caminho com o ponto aqui: 3,20 m de movimento".to_owned(),
                true
            )
        );
        assert_eq!(told(Outcome::Unseen, None), (UNSEEN_ALL.to_owned(), true));
        assert_eq!(over(0), "Clique para tirar o ponto 1, ou arraste-o");
    }
}
