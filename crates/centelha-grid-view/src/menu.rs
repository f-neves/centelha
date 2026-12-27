//! O menu de interação do tabuleiro: o que dá para fazer com o que está sob o ponteiro. Aqui fica o que as duas telas do
//! combate dividem; as linhas do Mestre saem do `Table::menu`, e as do jogador, do `Seat::menu`.
//!
//! O preço e a recusa são os do motor, pela mesma prévia do clique. A linha apagada diz a recusa dessa prévia, que na
//! tela do jogador só sabe o que o grupo vê. O que o motor ainda não faz não tem linha.

use centelha_grid::Point;
use centelha_grid::board::{Board, Intent};
use centelha_grid::door::{DoorAction, DoorUse};
use centelha_grid::map::{Map, OpeningKind};
use centelha_grid::tick::Order;

use crate::combat::meters;
use crate::scene::Scene;

/// O que está sob o ponteiro.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Under<'a> {
    /// A peça, pelo número dela.
    Piece(u32),
    /// O muro, que pode ter uma porta ou uma janela.
    Wall(usize),
    /// O chão, com o caminho que a régua achou da peça escolhida até lá e o custo dele, em milésimos de centímetro.
    Floor {
        at: Point,
        route: &'a [Point],
        cost: Option<u64>,
    },
}

/// Os ladrilhos e a cena da tela, para achar o caminho até a porta.
pub type Ground<'a> = (&'a crate::board::Board, &'a Scene);

/// O que a linha faz.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Does {
    /// Manda a intenção à mesa.
    Ask(Intent),
    /// Escolhe a peça, só na tela.
    Choose(u32),
    /// Põe um ponto de passagem no caminho, só na tela.
    WayPoint(Point),
}

/// Uma linha do menu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Line {
    pub text: String,
    /// O que ela gasta: "2 Ticks", "3,20 m". Nada, se não gasta ou se o motor não diz.
    pub price: Option<String>,
    pub does: Does,
    /// Por que não dá agora: a linha fica apagada, com isto.
    pub refused: Option<String>,
    /// É da parte do Mestre: vale na hora, sem gastar Tick.
    pub master: bool,
}

/// O menu: o que é a coisa, e as linhas, as da peça antes das do Mestre.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Menu {
    pub title: String,
    pub lines: Vec<Line>,
}

impl Menu {
    /// Sem linha não há menu.
    pub(crate) fn new(title: String, lines: Vec<Line>) -> Option<Self> {
        (!lines.is_empty()).then_some(Self { title, lines })
    }
}

impl Line {
    /// A linha que manda `intent`, com o que a prévia respondeu: o texto dela e se passa. `cost` é o do caminho.
    pub(crate) fn ask(
        text: &str,
        intent: Intent,
        (told, fits): (String, bool),
        cost: Option<u64>,
    ) -> Self {
        Self {
            text: text.to_owned(),
            price: price(&intent, cost),
            does: Does::Ask(intent),
            refused: (!fits).then_some(told),
            master: false,
        }
    }

    /// A linha que só mexe na tela.
    pub(crate) fn here(text: &str, does: Does) -> Self {
        Self {
            text: text.to_owned(),
            price: None,
            does,
            refused: None,
            master: false,
        }
    }

    pub(crate) fn by_master(self) -> Self {
        Self {
            price: None,
            master: true,
            ..self
        }
    }
}

/// O que a intenção gasta, pela régua do motor.
fn price(intent: &Intent, cost: Option<u64>) -> Option<String> {
    match intent {
        Intent::Order {
            order: Order::Use { what, path, .. },
            ..
        } => {
            let ticks = match what.timing().speed() {
                1 => "1 Tick".to_owned(),
                n => format!("{n} Ticks"),
            };
            // o caminho até a porta gasta à parte
            let there = if path.is_empty() { "" } else { " ao chegar" };
            let noise = match what {
                DoorUse::Slam => ", faz barulho",
                DoorUse::Open | DoorUse::Close => "",
            };
            Some(format!("{ticks}{there}{noise}"))
        }
        _ => cost.map(|c| format!("{} m", meters(c))),
    }
}

/// O texto da linha que usa a porta. Nada para o que não é usar uma porta.
pub(crate) fn door_text(intent: &Intent) -> Option<&'static str> {
    Some(match intent {
        Intent::Order {
            order: Order::Use { what, path, .. },
            ..
        } => match (what, path.is_empty()) {
            (DoorUse::Open, true) => "Abrir",
            (DoorUse::Open, false) => "Ir até lá e abrir",
            (DoorUse::Close, true) => "Fechar",
            (DoorUse::Close, false) => "Ir até lá e fechar",
            (DoorUse::Slam, true) => "Fechar depressa",
            (DoorUse::Slam, false) => "Ir até lá e fechar depressa",
        },
        Intent::Door { action, .. } => match action {
            DoorAction::Open => "Abrir",
            DoorAction::Close => "Fechar",
            DoorAction::Reveal => "Revelar aos jogadores",
        },
        _ => return None,
    })
}

/// As intenções da peça `who` na porta do muro `wall`: na luta, a de sempre e, na porta aberta, a de fechar depressa; fora
/// dela, ou onde não cabe a ordem, `plain`, o gesto de sempre.
pub(crate) fn door_uses(
    state: (&Board, &Map),
    ground: Ground,
    who: (usize, u32),
    wall: usize,
    plain: Option<Intent>,
) -> Vec<Intent> {
    let used = |hurry| crate::orders::use_door(state, ground, who, wall, hurry);
    let Some(first) = used(false) else {
        return plain.into_iter().collect();
    };
    // a porta fechada abre igual, com pressa ou sem
    let fast = used(true).filter(|i| *i != first);
    std::iter::once(first).chain(fast).collect()
}

/// O nome da abertura do muro `wall`, com o estado dela. Nada, se ali só há muro.
pub(crate) fn opening_title(board: &Board, map: &Map, wall: usize) -> Option<String> {
    let kind = map.openings().iter().find(|o| o.wall() == wall)?.kind();
    let open = board.doors().get(wall)?.state == centelha_grid::map::DoorState::Open;
    let what = match kind {
        OpeningKind::Door => "Porta",
        OpeningKind::Window => "Janela",
    };
    Some(format!(
        "{what} {}",
        if open { "aberta" } else { "fechada" }
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_price_is_the_rule_of_the_engine() {
        let order = |what, path| Intent::Order {
            piece: 1,
            order: Order::Use {
                wall: 1,
                what,
                path,
                speed: 250,
            },
        };
        let ticks = |what: DoorUse| what.timing().speed();
        assert_eq!((ticks(DoorUse::Open), ticks(DoorUse::Slam)), (2, 1));
        // o custo do caminho não entra no preço da porta
        assert_eq!(
            [DoorUse::Open, DoorUse::Close, DoorUse::Slam].map(|w| price(
                &order(w, Vec::new()),
                Some(1)
            )
            .unwrap()),
            ["2 Ticks", "2 Ticks", "1 Tick, faz barulho"]
        );
        let far = |w| price(&order(w, vec![Point::new(1, 1).unwrap()]), None).unwrap();
        assert_eq!(
            [DoorUse::Open, DoorUse::Slam].map(far),
            ["2 Ticks ao chegar", "1 Tick ao chegar, faz barulho"]
        );
        let stop = Intent::GiveUp { piece: 1 };
        assert_eq!(price(&stop, None), None);
        assert_eq!(price(&stop, Some(320_000)).unwrap(), "3,20 m");
        assert_eq!(door_text(&stop), None);
    }
}
