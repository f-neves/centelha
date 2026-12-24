//! O caminho escolhido ponto a ponto: cada ponto de passagem fecha um trecho achado pela busca, e o clique que fecha o caminho
//! manda uma jogada só, com todos os trechos. O motor e o servidor recebem o que já recebiam: uma lista de pontos.

use centelha_grid::Point;
use centelha_grid::board::ROUTE_MAX;

use crate::board::Route;

/// Como se usa, dito uma vez em cada abertura da página. Cabe numa linha: na página do jogador, uma segunda mudaria a altura
/// do tabuleiro debaixo do ponteiro.
pub const HOW: &str =
    "Shift e clique põe um ponto de passagem no caminho. Esc tira o último ponto.";
/// O ponto aonde a peça não chega, ou onde não cabe.
pub const NO_WAY: &str = "A peça não chega a esse ponto: escolha outro.";
/// O caminho já tem os pontos que uma jogada leva.
pub const TOO_LONG: &str = "O caminho já tem pontos demais: feche-o com um clique comum.";

/// De quem é o caminho: a peça e onde ela está.
pub type Of = (u32, (i32, i32));

/// Os trechos até o último ponto de passagem.
#[derive(Debug, Default)]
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
        if !route.confirmable() {
            return Err(NO_WAY);
        }
        if route.points.len() > ROUTE_MAX {
            return Err(TOO_LONG);
        }
        if route.points.len() > self.path.len().max(1) {
            self.of = Some(of);
            self.path = route.points;
            self.ends.push(self.path.len());
        }
        Ok(())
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
    use crate::board::Outcome;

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
        }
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
    }
}
