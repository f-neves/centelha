//! O menu de interação do tabuleiro: o que dá para fazer com o que está sob o ponteiro. Aqui fica o que as duas telas do
//! combate dividem; as linhas do Mestre saem do `Table::menu`, e as do jogador, do `Seat::menu`.
//!
//! O preço e a recusa são os do motor, pela mesma prévia do clique. A linha apagada diz a recusa dessa prévia, que na
//! tela do jogador só sabe o que o grupo vê. O que o motor ainda não faz não tem linha.

use centelha_grid::Point;
use centelha_grid::board::{Board, Intent, Rise};
use centelha_grid::door::{DoorAction, DoorUse};
use centelha_grid::map::{Map, OpeningKind};
use centelha_grid::tick::Order;
use centelha_grid::timing::{STAND_TIMING, TimingPhase};

use crate::board::Route;
use crate::breach::{Form, state_words};
use crate::combat::meters;
use crate::life::FAINT;
use crate::scene::Scene;
use crate::way;

/// O que está sob o ponteiro.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Under<'a> {
    /// A peça, pelo número dela.
    Piece(u32),
    /// O muro, que pode ter uma porta ou uma janela.
    Wall(usize),
    /// O objeto do mapa, pelo número dele no tabuleiro desta tela.
    Thing(u32),
    /// O objeto que o grupo só lembra, com o caminho da peça escolhida até o lugar dele: ele pode já não estar ali.
    Remembered { id: u32, stop: Option<&'a Route> },
    /// O chão, com os dois caminhos da peça escolhida até lá, pelos pontos de passagem já postos: o de quem para ali, que é
    /// o do clique, e o de quem só passa, que é o do Shift e clique.
    Floor {
        at: Point,
        stop: Option<&'a Route>,
        pass: Option<&'a Route>,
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
    /// Pergunta antes de mandar a intenção, com o aviso: o segundo menu é o [`crate::window::sure`].
    Sure(Intent, String),
    /// Abre outro menu no lugar deste.
    Menu(Box<Menu>),
    /// Abre uma caixa de números.
    Form(Form),
    /// Espera o clique no chão, para mover ou tombar o objeto.
    #[cfg(feature = "mestre")]
    Carry(crate::things::Carry),
    /// Escolhe a peça e abre o painel da ação com o ataque `with` dela já posto. Nada sai antes de declarar.
    #[cfg(feature = "mestre")]
    Attack { piece: u32, with: usize },
    /// Abre o cartão da peça, só na tela.
    #[cfg(feature = "mestre")]
    See(u32),
    /// Só fecha a caixa.
    Stay,
    /// Abre a caixa de escrever ao Mestre o que a peça quer tentar no ponto, em centímetros.
    #[cfg(feature = "jogador")]
    Other { piece: u32, at: (i32, i32) },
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

    /// Só a parte do Mestre, que vale na hora: o modo livre diz que nada gasta Tick, e as linhas da peça gastam.
    #[cfg(all(feature = "mestre", any(feature = "web", test)))]
    pub(crate) fn at_once(self) -> Option<Self> {
        let lines = self.lines.into_iter().filter(|l| l.master).collect();
        Self::new(self.title, lines)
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

    /// A linha do ponto de passagem no fim de `pass`, com a resposta do Shift e clique. Nada no lugar da própria peça.
    pub(crate) fn way_point(at: Point, pass: Option<&Route>) -> Option<Self> {
        let route = pass.filter(|r| r.points.len() > 1)?;
        let (told, fits) = way::tell(route);
        Some(Self {
            price: route.cost.filter(|_| fits).map(length),
            refused: (!fits).then_some(told),
            ..Self::here("Pôr ponto de passagem", Does::WayPoint(at))
        })
    }

    #[cfg(feature = "mestre")]
    pub(crate) fn by_master(self) -> Self {
        Self {
            master: true,
            ..self
        }
    }
}

/// Quem age, embaixo do título: o nome da peça escolhida e como ela está neste Tick. `name` falta quando o título já é ela;
/// `posture` é a do [`crate::life::posture`].
pub fn who_line(name: Option<&str>, phase: Option<TimingPhase>, posture: &str) -> String {
    let now = match phase {
        Some(TimingPhase::Idle) => "livre neste Tick",
        Some(TimingPhase::Windup) => "no Preparo",
        Some(TimingPhase::Blow(_)) => "no Golpe",
        Some(TimingPhase::Recovery) => "na Recuperação",
        Some(TimingPhase::Debt) => "na Dívida",
        Some(TimingPhase::FallRest) => "na Recuperação da queda",
        Some(TimingPhase::OutOfCombat) | None => "fora da luta",
    };
    let now = match posture {
        "" => now.to_owned(),
        FAINT => FAINT.to_owned(),
        lying => format!("{lying}, {now}"),
    };
    name.map_or_else(|| crate::combat::capital(&now), |n| format!("{n}, {now}"))
}

/// O texto da linha de se levantar e o que ela gasta. `to` é o lugar em que ela ficaria de pé agora, se não é o dela. Na ação, o
/// lugar só se escolhe no Tick da Ação. `from` é onde a peça está; sem ele, não se diz a distância.
pub(crate) fn rise(
    text: &str,
    (piece, how): (u32, Rise),
    fights: bool,
    (to, from): (Option<Point>, Option<Point>),
) -> (String, Intent, Option<String>) {
    let waits = how == Rise::Action && fights;
    let place = match (to, from) {
        (None, _) => String::new(),
        (Some(to), Some(from)) if !waits => {
            let side = |a: i32, b: i32| f64::from(a - b);
            let far = side(to.x(), from.x()).hypot(side(to.y(), from.y()));
            format!(", a {} daqui", length((far * 1000.0) as u64))
        }
        _ => " ao lado".to_owned(),
    };
    let price = (how != Rise::Now && fights).then(|| format!("{} Ticks", STAND_TIMING.speed()));
    (
        format!("{text}{place}"),
        Intent::Stand { piece, how },
        price,
    )
}

fn length(cost: u64) -> String {
    format!("{} m", meters(cost))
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
                _ => "",
            };
            Some(format!("{ticks}{there}{noise}"))
        }
        _ => cost.map(length),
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
            (DoorUse::Pass, true) => "Passar pela janela",
            (DoorUse::Pass, false) => "Ir até lá e passar pela janela",
            (DoorUse::Lock, true) => "Trancar",
            (DoorUse::Lock, false) => "Ir até lá e trancar",
            (DoorUse::Unlock, true) => "Destrancar",
            (DoorUse::Unlock, false) => "Ir até lá e destrancar",
            (DoorUse::Force, true) => "Forçar a fechadura",
            (DoorUse::Force, false) => "Ir até lá e forçar a fechadura",
        },
        Intent::Door { action, .. } => match action {
            DoorAction::Open => "Abrir",
            DoorAction::Close => "Fechar",
            DoorAction::Reveal => "Revelar aos jogadores",
            DoorAction::Pass => "Passar pela janela",
            DoorAction::Lock => "Trancar",
            DoorAction::Unlock => "Destrancar",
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
    let Some(first) = crate::orders::use_door(state, ground, who, wall, false) else {
        return plain.into_iter().collect();
    };
    // a de fechar depressa vai pelo mesmo caminho; a porta fechada abre de um jeito só
    let mut fast = first.clone();
    match &mut fast {
        Intent::Order {
            order: Order::Use { what, .. },
            ..
        } if *what == DoorUse::Close => *what = DoorUse::Slam,
        _ => return vec![first],
    }
    vec![first, fast]
}

/// "porta" ou "janela": o nome da abertura do muro `wall`. Os dois pedem o mesmo artigo. O muro sem abertura é "porta": a
/// secreta que o mapa não mostra não ganha nome próprio.
pub(crate) fn opening_noun(map: &Map, wall: usize) -> &'static str {
    match map.openings().iter().find(|o| o.wall() == wall) {
        Some(o) if o.kind() == OpeningKind::Window => "janela",
        _ => "porta",
    }
}

/// `text`, que fala em "porta", com o nome certo da abertura do muro `wall`.
pub(crate) fn named(map: &Map, wall: usize, text: &str) -> String {
    text.replace("porta", opening_noun(map, wall))
}

/// O título da caixa do golpe na abertura do muro `wall`.
pub(crate) fn strike_title(map: &Map, wall: usize) -> String {
    format!("Golpear a {}", opening_noun(map, wall))
}

/// A recusa de `intent`, que o motor diz sempre com "porta", com o nome certo da abertura.
pub(crate) fn name_opening(map: &Map, intent: &Intent, why: &str) -> String {
    match intent {
        Intent::Door { wall, .. }
        | Intent::StrikeDoor { wall, .. }
        | Intent::Order {
            order: Order::Use { wall, .. },
            ..
        } => named(map, *wall, why),
        _ => why.to_owned(),
    }
}

/// O nome da abertura do muro `wall`, com o estado dela. `locked` é se quem olha a tem por trancada. Nada, se ali só há muro.
pub(crate) fn opening_title(board: &Board, map: &Map, wall: usize, locked: bool) -> Option<String> {
    map.openings().iter().find(|o| o.wall() == wall)?;
    let open = board.doors().get(wall)?.state == centelha_grid::map::DoorState::Open;
    let what = crate::combat::capital(opening_noun(map, wall));
    let now = board.doors().condition(map, wall)?;
    let state = match (now.broken(), open) {
        (true, _) => "quebrada",
        (_, true) => "aberta",
        _ => "fechada",
    };
    Some(format!("{what} {state}{}", state_words(now, locked)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn who_acts_and_how_it_is_now() {
        let idle = Some(TimingPhase::Idle);
        assert_eq!(
            who_line(Some("Peça 3 · Ana"), idle, ""),
            "Peça 3 · Ana, livre neste Tick"
        );
        assert_eq!(who_line(None, idle, ""), "Livre neste Tick");
        assert_eq!(who_line(None, None, ""), "Fora da luta");
        assert_eq!(
            who_line(Some("Peça 1"), Some(TimingPhase::Windup), ""),
            "Peça 1, no Preparo"
        );
        assert_eq!(who_line(None, idle, "caída"), "Caída, livre neste Tick");
        // desmaiada, o relógio não diz nada: ela não age
        assert_eq!(who_line(Some("Ana"), idle, FAINT), "Ana, desmaiada");
    }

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
