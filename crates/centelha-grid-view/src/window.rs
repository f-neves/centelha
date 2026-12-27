//! Passar pela janela, no menu das duas telas do combate: a ordem, a linha, o aviso da queda e a pergunta antes dela.
//!
//! O autor ainda pode mudar três leituras desta regra. Os números e as regras moram no motor (`board::window`), e todo texto
//! que fala delas, aqui.

use centelha_grid::Point;
use centelha_grid::board::{Board, Intent, Landing, Refusal, reaches_window};
use centelha_grid::door::{DoorAction, DoorRefusal, DoorUse};
use centelha_grid::map::{DoorState, Map, OpeningKind};
use centelha_grid::tick::Order;

use crate::combat::{capital, meters};
use crate::menu::{Does, Ground, Line, Menu, door_text, opening_noun};
use crate::orders::path_beside;

/// Quem joga não vê o chão do outro lado: a frase é a mesma, haja queda ou não.
pub(crate) const UNSEEN: &str = "Daqui não dá para ver o chão do outro lado: pode haver queda.";
const TITLE: &str = "Passar pela janela";
const STAY: &str = "Ficar deste lado";
const GO: &str = "Passar assim mesmo";

/// O que se diz da janela do muro `wall` ao apontar ou abrir, conforme ela fique aberta ou fechada. Vazio na porta.
pub(crate) fn hint(map: &Map, wall: usize, open: bool) -> &'static str {
    match (opening_noun(map, wall) == "janela", open) {
        (false, _) => "",
        (true, true) => ": deixa ver e, pelo menu, passar",
        (true, false) => ": deixa ver, não deixa passar",
    }
}

/// O que a peça `who` pede para passar pela janela do muro `wall`, e de onde ela passaria: na luta, a ordem, com o caminho até
/// lá; fora dela, ou sem caminho, o gesto do lugar em que está. Nada, se o muro não é uma janela.
pub(crate) fn pass(
    (board, map): (&Board, &Map),
    ground: Ground,
    (mover, piece): (usize, u32),
    wall: usize,
) -> Option<(Intent, Point)> {
    let window = |o: &&centelha_grid::map::Opening| o.wall() == wall;
    let opening = map.openings().iter().find(window)?;
    let p = board.pieces().get(piece)?;
    if opening.kind() != OpeningKind::Window {
        return None;
    }
    let fights = board.clock().piece(piece).is_some();
    let reaches = |at: Point| reaches_window(board, map, (piece, at), wall);
    let path = map.walls().get(wall).filter(|_| fights);
    let path = path.and_then(|w| path_beside(w, ground, (mover, p), reaches));
    let from = path.as_ref().and_then(|p| p.last().copied());
    let intent = match path {
        Some(path) => Intent::Order {
            piece,
            order: Order::Use {
                wall,
                what: DoorUse::Pass,
                path,
                speed: p.pace.movement_cm,
            },
        },
        None => Intent::Door {
            piece: Some(piece),
            wall,
            action: DoorAction::Pass,
        },
    };
    Some((intent, from.unwrap_or(p.pos)))
}

/// A linha de passar pela janela do muro `wall`. `ahead` é o que há do outro lado, `told` é a prévia em texto, e `why`, a recusa
/// dela, se há.
///
/// Sem ver o chão de lá, a recusa que fala da altura dele não aparece: a linha é a mesma, qualquer que ele seja.
pub(crate) fn line(
    board: &Board,
    wall: usize,
    intent: Intent,
    ahead: Result<Landing, Refusal>,
    (told, why): ((String, bool), Option<Refusal>),
) -> Option<Line> {
    let text = door_text(&intent)?;
    let shut = board.doors().get(wall)?.state == DoorState::Closed;
    let named = |why: DoorRefusal| (capital(&Refusal::Door(why).to_string()), false);
    let blind = ahead == Ok(Landing::Unseen) && matches!(why, Some(Refusal::Climb(_)));
    let warning = match ahead {
        Ok(Landing::Level) | Err(_) => None,
        Ok(Landing::Falls(cm)) => {
            let height = meters(u64::from(cm.unsigned_abs()) * 1000);
            Some(format!("Do outro lado há uma queda de {height} m."))
        }
        Ok(Landing::Unseen) => Some(UNSEEN.to_owned()),
    };
    let told = match ahead {
        _ if shut => named(DoorRefusal::Shut),
        _ if blind => (String::new(), true),
        _ => told,
    };
    let mut line = Line::ask(text, intent.clone(), told, None);
    if let Some(warning) = warning {
        line.does = Does::Sure(intent, warning);
    }
    Some(line)
}

/// A pergunta antes de passar com queda, ou sem ver o chão. A primeira linha, que recebe o foco, não gasta nada.
pub fn sure(intent: Intent, warning: String) -> (Menu, &'static str) {
    let go = Line::ask(GO, intent, (String::new(), true), None);
    let lines = vec![Line::here(STAY, Does::Stay), go];
    let title = warning;
    (Menu { title, lines }, TITLE)
}
