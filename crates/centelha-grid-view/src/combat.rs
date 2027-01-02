//! O combate da mesa na tela (tarefa 145): o que a página do Mestre e a do jogador dividem. A cena sai do `Board` do
//! motor, venha ele dos eventos (o Mestre) ou da vista do grupo (o jogador), e a fita, do relógio dele. O que é só do
//! Mestre está no módulo `mesa`, da feature `mestre`, que o pacote do jogador não liga.

use centelha_grid::Point;
use centelha_grid::board::floor::SeenFloor;
use centelha_grid::board::{Board, Hold, Intent, Piece, Refusal, wire};
use centelha_grid::clock::{ActionKind, ById, Clock, ClockRefusal, MoveRefusal, step};
use centelha_grid::door::DoorUse;
use centelha_grid::map::{DoorState, Map};
use centelha_grid::path::check_path;
use centelha_grid::tick::{Field, Order};
use centelha_grid::timing::TimingPhase;

use crate::fita::{Cell, Column};
use crate::perch::{self, Grip};
use crate::scene::{self, Art, Scene};

/// Os números das peças do tabuleiro, em ordem.
pub fn ids_of(board: &Board) -> Vec<u32> {
    board.pieces().iter().map(|(&id, _)| id).collect()
}

/// A cena do combate: o mapa dado (`sala::from_map`) com as peças do `Board`, uma por número, em ordem
/// (`ids[i]` é o número da peça `i` da cena), e as portas no estado do `Board`. `name` é o rótulo de cada
/// peça, e `arts` são as ilustrações de
/// teste da página (a camada de cada peça é o número menos 1, em rodízio). `floor` é o chão que o grupo viu, no combate em
/// que ele vai na vista.
pub fn scene_of(
    board: &Board,
    (map, floor): (&Map, Option<&SeenFloor>),
    name: &dyn Fn(u32) -> String,
    arts: &[Art],
) -> (Scene, Vec<u32>) {
    let mut s = crate::sala::from_seen(map, floor, &[]);
    let ids = ids_of(board);
    let blank = Art {
        name: String::new(),
        width: 1,
        height: 1,
    };
    let pieces = ids
        .iter()
        .filter_map(|&id| {
            let p = board.pieces().get(id)?;
            let layer = if arts.is_empty() {
                0
            } else {
                (id.saturating_sub(1) as usize) % arts.len()
            };
            let art = arts.get(layer).unwrap_or(&blank);
            let cm = (p.pos.x(), p.pos.y());
            let mut q = scene::piece(&s.regions, 0.0, 0.0, 0.0, layer as u32, art);
            q.cm = cm;
            q.dir = p.facing.components();
            q.name = name(id);
            q.side = p.side;
            q.standing = p.standing;
            q.lift = p.overhead_lift;
            q.reach = p.reach;
            q.tall_cm = p.height;
            q.size_cm = (2 * p.radius, 2 * p.radius);
            q.radius = p.radius;
            q.swarm = p.swarm;
            q.support = p.support;
            if let Some(v) = board.vitals().get(id) {
                q.faint = v.is_faint();
                q.note = crate::life::note(v.hp, q.faint);
            }
            Some(q)
        })
        .collect();
    s.pieces = pieces;
    for i in 0..s.pieces.len() {
        s.pieces[i].pos = s.pieces[i].lifted(s.foot(s.pieces[i].cm));
    }
    for (i, &id) in ids.iter().enumerate() {
        if let Some(at) = grip(board, map, id) {
            perch::settle(&mut s, map, i, at);
        }
    }
    if let Some(d) = s.doors.as_mut() {
        d.set_now(board.doors().clone());
    }
    s.selected = None;
    (s, ids)
}

/// Em que a peça se apoia, se está fora do chão. O tabuleiro do jogador o tira da vista.
fn grip(board: &Board, map: &Map, id: u32) -> Option<Grip> {
    Some(match board.climbers().get(id)?.hold? {
        Hold::Ceiling { z } => Grip::Ceiling { z },
        Hold::Wall {
            wall, z, facing, ..
        } => {
            let w = map.walls().get(wall)?;
            Grip::Wall {
                ends: [w.a(), w.b()].map(|p| (p.x(), p.y())),
                z,
                look: facing.components(),
            }
        }
    })
}

/// A linha do registro de uma recusa: a frase do motor.
pub fn refusal_line(phrase: &str) -> String {
    let mut t = String::from("Recusado: ");
    t.push_str(phrase);
    if !t.ends_with('.') {
        t.push('.');
    }
    t
}

/// O número com vírgula e `places` casas.
pub fn comma(v: i64, scale: i64, places: u32) -> String {
    let neg = v < 0;
    let v = v.unsigned_abs();
    let scale = scale.unsigned_abs();
    let unit = 10u64.pow(places);
    let scaled = (u128::from(v) * u128::from(unit) + u128::from(scale) / 2) / u128::from(scale);
    let (int, frac) = (scaled / u128::from(unit), scaled % u128::from(unit));
    let mut s = String::new();
    if neg {
        s.push('-');
    }
    s.push_str(&int.to_string());
    if places > 0 {
        s.push(',');
        let f = frac.to_string();
        for _ in f.len()..places as usize {
            s.push('0');
        }
        s.push_str(&f);
    }
    s
}

/// Uma porta que alguém ia acabar de fechar e ficou aberta, com as peças sobre a linha dela.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Held {
    pub wall: usize,
    pub gap: Vec<u32>,
}

/// As portas de `closing` que estavam abertas em `before` e continuam em `after`. O motor segura a porta com alguém no vão e
/// não diz nada no evento: a tela deduz, pelos dois estados que ela tem.
pub fn held(before: &Board, after: &Board, map: &Map, mut closing: Vec<usize>) -> Vec<Held> {
    closing.sort_unstable();
    closing.dedup();
    let open = |b: &Board, w| b.doors().get(w).is_some_and(|d| d.state == DoorState::Open);
    closing
        .into_iter()
        .filter(|&w| open(before, w) && open(after, w))
        .filter_map(|wall| {
            let line = *map.walls().get(wall)?;
            // como o motor conta quem está no vão: o enxame, com 1 cm
            let over = |p: &Piece| {
                let radius = p.swarm.map_or(p.radius, |_| 1);
                check_path(radius, &[p.pos, p.pos], &[line], &[], &[]).is_err()
            };
            let gap = after.pieces().iter().filter(|(_, p)| over(p));
            Some(Held {
                wall,
                gap: gap.map(|(&id, _)| id).collect(),
            })
        })
        .collect()
}

/// As portas que alguém acaba de fechar neste Tick: as de quem está no Tick da Ação.
pub fn closing(board: &Board) -> Vec<usize> {
    let clock = board.clock();
    let wall = |id| match (clock.phase(id)?, clock.action(id)?.kind) {
        (TimingPhase::Blow(_), ActionKind::Door { wall, what }) => {
            (what.state() == Some(DoorState::Closed)).then_some(wall)
        }
        _ => None,
    };
    let pieces = board.pieces().iter();
    pieces.filter_map(|(&id, _)| wall(id)).collect()
}

/// "A porta não fechou: Lobo está no vão.", ou "A janela", pelo que há em `map`. `who` diz o nome ("Lobo", "a peça 3").
pub fn held_line(h: &Held, map: &Map, who: &dyn Fn(u32) -> String) -> String {
    let names: Vec<String> = h.gap.iter().map(|&id| who(id)).collect();
    let what = capital(&format!("a {}", crate::menu::opening_noun(map, h.wall)));
    let is = match names.len() {
        0 => return format!("{what} não fechou."),
        1 => "está",
        _ => "estão",
    };
    format!("{what} não fechou: {} {is} no vão.", listed(&names))
}

/// As peças no Golpe de um ataque neste Tick.
pub fn on_blow(board: &Board) -> Vec<u32> {
    let clock = board.clock();
    let strikes = |id| {
        matches!(clock.phase(id), Some(TimingPhase::Blow(_)))
            && clock
                .action(id)
                .is_some_and(|a| matches!(a.kind, ActionKind::Strike { .. }))
    };
    let ids = board.pieces().iter().map(|(&id, _)| id);
    ids.filter(|&id| strikes(id)).collect()
}

/// "Golpe de Lobo neste Tick: hora de rolar." `of` diz de quem ("de Lobo", "da peça 3").
pub fn strike_line(ids: &[u32], of: &dyn Fn(u32) -> String) -> Option<String> {
    let who = listed(&ids.iter().map(|&id| of(id)).collect::<Vec<_>>());
    let blow = match ids.len() {
        0 => return None,
        1 => "Golpe",
        _ => "Golpes",
    };
    Some(format!("{blow} {who} neste Tick: hora de rolar."))
}

/// "7", "7 e 8", "7, 8 e 9".
pub fn listed(l: &[String]) -> String {
    match l {
        [rest @ .., last] if !rest.is_empty() => format!("{} e {last}", rest.join(", ")),
        _ => l.concat(),
    }
}

/// O Tick em que a peça entra na luta, se ela ainda não entrou.
pub fn enters_at(board: &Board, id: u32) -> Option<u32> {
    let clock = board.clock();
    clock
        .entry(id)
        .map(|e| e.tick)
        .filter(|&t| t > clock.tick())
}

/// A recusa de quem ainda não entrou na luta.
pub fn not_entered(why: &Refusal) -> bool {
    matches!(
        why,
        Refusal::Move(MoveRefusal::NotEntered) | Refusal::Clock(ClockRefusal::NotEntered)
    )
}

/// A mesa recusou, pela distância, o gesto na porta de uma peça que está na luta (`fights`): ela não tem caminho até lá.
pub(crate) fn is_far_door(intent: &Intent, phrase: &str, fights: impl Fn(u32) -> bool) -> bool {
    matches!(intent, Intent::Door { piece: Some(id), .. } if fights(*id))
        && phrase == Refusal::Reach.to_string()
}

/// O que a ordem custa e o que a peça gasta por Tick. O custo é o do motor (conta o terreno e a subida), e não a
/// distância; e uma peça, um muro ou a fase podem parar a peça antes: por isso o "pode" e o "até".
pub fn order_text(cost: u64, speed: i32) -> String {
    let step = u64::from(speed.unsigned_abs()) * 1000;
    let cost_m = meters(cost);
    if cost <= step {
        format!("O caminho custa {cost_m} m de movimento: pode chegar neste Tick, se nada barrar")
    } else {
        format!(
            "O caminho custa {cost_m} m de movimento, e neste Tick a peça gasta até {} m",
            meters(step)
        )
    }
}

/// Uma distância em milésimos de centímetro, em metros com duas casas.
pub fn meters(millis: u64) -> String {
    comma(i64::try_from(millis).unwrap_or(i64::MAX), 100_000, 2)
}

/// A frase com a primeira letra maiúscula.
pub fn capital(t: &str) -> String {
    let mut c = t.chars();
    c.next()
        .map(|f| f.to_uppercase().chain(c).collect())
        .unwrap_or_default()
}

/// O clique no chão com a peça escolhida, pelo caminho que a régua achou (`route`, do lugar da peça ao destino):
/// fora do relógio, andar a rota agora (`mover`); na luta, a ordem para o Tick (`ordem`, pelos pontos do caminho, no
/// passo de Batalha da peça).
pub fn floor_intent(board: &Board, piece: u32, route: &[Point], jump: bool) -> Option<Intent> {
    let p = board.pieces().get(piece)?;
    if route.len() < 2 {
        return None;
    }
    // a rota sai de onde o motor tem a peça, não de onde a tela a desenha
    let mut route = route.to_vec();
    route[0] = p.pos;
    Some(if board.clock().piece(piece).is_some() {
        Intent::Order {
            piece,
            order: Order::GoAlong {
                path: route[1..].to_vec(),
                speed: p.pace.movement_cm,
                jump,
            },
        }
    } else {
        Intent::Move {
            piece,
            expect: p.pos,
            route,
        }
    })
}

/// O que se diz com "Saltar para baixo" ligado e sem salto no caminho.
pub const NO_JUMP: &str =
    "Não há salto até ali: aponte o chão logo abaixo de uma beira de mais de 2 m";
/// E fora da luta.
const JUMP_IN_FIGHT: &str = "O salto para baixo é uma ordem da luta: a peça precisa estar nela";

/// O salto para baixo pela rota que a régua achou (`Board::route_with`): a ordem de ir até o pouso, onde o movimento acaba.
/// No erro, por que não há salto.
pub fn jump_intent(
    board: &Board,
    piece: u32,
    route: Option<&crate::board::Route>,
) -> Result<Intent, &'static str> {
    if board.clock().piece(piece).is_none() {
        return Err(JUMP_IN_FIGHT);
    }
    let route = route.filter(|r| r.jump.is_some()).ok_or(NO_JUMP)?;
    floor_intent(board, piece, &route.points, true).ok_or(NO_JUMP)
}

/// A prévia do salto: "Saltar para baixo, de 4,00 m · 1 Tick no ar · D10 de pé · 1d6 · sem dano com 16".
pub fn jump_text(route: Option<&crate::board::Route>) -> String {
    let Some(j) = route.and_then(|r| r.jump.as_ref()) else {
        return NO_JUMP.to_owned();
    };
    format!(
        "Saltar para baixo, de {} m · {}",
        comma(i64::from(j.down.height), 100, 2),
        crate::board::fall_text(j.fall, false)
    )
}

/// O texto exato da intenção (o `intent_to_json` do motor).
pub fn intent_text(i: &Intent) -> Option<String> {
    wire::intent_to_json(i).ok()
}

/// Quantas letras de um nome um rótulo mostra.
const NAME_SHOWN: usize = 40;

/// Um nome escrito por uma pessoa (o da peça, o da conta), pronto para ficar no meio de um rótulo: sem os caracteres
/// invisíveis que mudam a direção do texto vizinho, cortado no tamanho de um rótulo, e isolado quando é de uma escrita da
/// direita para a esquerda. O que se grava continua como foi escrito; isto é só para mostrar. Vazio quando não sobra nada
/// que se veja: quem monta o rótulo trata a peça como sem nome.
pub fn shown_name(name: &str) -> String {
    cut_name(name, NAME_SHOWN)
}

/// O nome que fica em cima da peça.
pub fn short_name(name: &str) -> String {
    cut_name(name, crate::names::TAG_LETTERS)
}

fn cut_name(name: &str, most: usize) -> String {
    let plain = |c: &char| !matches!(c, '\u{61c}' | '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}');
    let mut letters = name.chars().filter(plain);
    let mut t: String = letters.by_ref().take(most).collect();
    // os que não se veem sozinhos: os espaços, os de largura zero, os de preencher do coreano e as variações de desenho
    let unseen = |c: char| {
        c.is_whitespace()
            || c.is_control()
            || matches!(c, '\u{ad}' | '\u{34f}' | '\u{115f}' | '\u{1160}' | '\u{180b}'..='\u{180f}' | '\u{200b}'..='\u{200d}'
                | '\u{2060}'..='\u{206f}' | '\u{2800}' | '\u{3164}' | '\u{fe00}'..='\u{fe0f}' | '\u{feff}' | '\u{ffa0}'
                | '\u{e0000}'..='\u{e0fff}')
    };
    if t.chars().all(unseen) {
        return String::new();
    }
    if letters.next().is_some() {
        t.push('…');
    }
    // o hebraico, o árabe e vizinhos, e as escritas de fora do plano básico (o fenício, o adlam)
    let leftward = |c: char| {
        matches!(c, '\u{590}'..='\u{8ff}' | '\u{fb1d}'..='\u{fdff}' | '\u{fe70}'..='\u{fefe}'
        | '\u{10800}'..='\u{10fff}' | '\u{1e800}'..='\u{1efff}')
    };
    if t.contains(leftward) {
        t = format!("\u{2068}{t}\u{2069}");
    }
    t
}

/// O texto como valor JSON.
pub fn json_quoted(t: &str) -> String {
    let mut o = String::from("\"");
    for c in t.chars() {
        match c {
            '"' => o.push_str("\\\""),
            '\\' => o.push_str("\\\\"),
            c if (c as u32) < 0x20 => o.push_str(&format!("\\u{:04x}", c as u32)),
            c => o.push(c),
        }
    }
    o.push('"');
    o
}

/// Um UUID como a função `mesa-intencao` aceita (o id do combate na barra de endereço e o id de cada pedido): 36
/// caracteres, hexadecimais em minúsculas e hífens nos lugares.
pub fn is_uuid(t: &str) -> bool {
    t.len() == 36
        && t.char_indices().all(|(i, c)| {
            if matches!(i, 8 | 13 | 18 | 23) {
                c == '-'
            } else {
                c.is_ascii_digit() || ('a'..='f').contains(&c)
            }
        })
}

/// As colunas da fita do relógio do `Board`, de `first` em diante, para as peças `ids` (uma linha por peça):
/// o Tick de agora e os que vêm, de uma cópia do relógio andando sem peças, como na fita da `grid/`.
pub fn fita_columns(clock: &Clock, ids: &[u32], count: u32) -> Vec<Column> {
    let mut ahead = clock.clone();
    let mut out = Vec::new();
    let (none_b, none_o, none_p) = (
        std::collections::BTreeMap::new(),
        std::collections::BTreeMap::new(),
        ById::new(),
    );
    let end = clock.tick().saturating_add(count);
    while ahead.tick() < end {
        out.push(column(&ahead, ids));
        let before = ahead.tick();
        step(&mut ahead, &none_b, &none_o, Field::default(), &none_p);
        if ahead.tick() == before {
            break;
        }
    }
    out
}

/// Marca nas colunas as linhas de quem está desmaiado. `faint` responde pelo número da peça, na ordem de `ids`.
pub fn mark_faint(columns: &mut [Column], ids: &[u32], faint: &dyn Fn(u32) -> bool) {
    let out: Vec<bool> = ids.iter().map(|&id| faint(id)).collect();
    for c in columns {
        for (cell, &faint) in c.cells.iter_mut().zip(&out) {
            if let Some(cell) = cell {
                cell.faint = faint;
            }
        }
    }
}

fn column(clock: &Clock, ids: &[u32]) -> Column {
    use crate::fita::Movement;
    use centelha_grid::clock::ActionKind;
    let now = clock.tick();
    let cells = ids
        .iter()
        .map(|&id| {
            let phase = clock.phase(id)?;
            let acting = matches!(
                phase,
                TimingPhase::Windup | TimingPhase::Blow(_) | TimingPhase::Recovery
            );
            let kind = clock.action(id).map(|a| a.kind);
            let movement = match kind {
                Some(ActionKind::Run) if acting => Some(Movement::Run),
                Some(ActionKind::Jump) if acting => Some(Movement::Jump),
                _ => None,
            };
            let action_off_balance = clock
                .declared_at(id)
                .filter(|_| acting)
                .and_then(|t| clock.off_balance(id, t));
            Some(Cell {
                phase,
                guard: clock.guard(id)?,
                stride: clock.stride(id),
                movement,
                door: acting && matches!(kind, Some(ActionKind::Door { .. })),
                window: acting
                    && matches!(
                        kind,
                        Some(ActionKind::Door {
                            what: DoorUse::Pass,
                            ..
                        })
                    ),
                other: acting && matches!(kind, Some(ActionKind::Other | ActionKind::Stand)),
                faint: false,
                off_balance: clock.off_balance(id, now)?,
                action_off_balance,
            })
        })
        .collect();
    Column { tick: now, cells }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_cannot_turn_or_flood_the_label() {
        assert_eq!(shown_name("Capitão Zé"), "Capitão Zé");
        // o que inverte o resto da linha some
        assert_eq!(shown_name("Lobo\u{202e}oãtipaC\u{2069}"), "LobooãtipaC");
        assert_eq!(shown_name("\u{200f}\u{61c}"), "");
        // a escrita da direita para a esquerda fica, isolada
        for name in [
            "דוד",
            "\u{10900}\u{10901}",
            "\u{10fff}",
            "\u{1e900}\u{1e901}",
            "\u{1e800}",
            "\u{1efff}",
        ] {
            assert_eq!(shown_name(name), format!("\u{2068}{name}\u{2069}"));
        }
        // o vizinho do intervalo não é
        for name in ["\u{107ff}", "\u{11000}", "\u{1e7ff}", "\u{1f000}"] {
            assert_eq!(shown_name(name), name);
        }
        // o que não se vê é como nenhum nome; no meio de um nome, fica
        for name in [
            "",
            "\u{200f}",
            " \u{202e} ",
            "\u{200b}\u{feff}",
            "\u{3164}",
            "\u{2800}",
        ] {
            assert_eq!(shown_name(name), "", "{name:?}");
        }
        assert_eq!(shown_name("a\u{200d}b"), "a\u{200d}b");
        assert_eq!(shown_name(&"é".repeat(40)), "é".repeat(40));
        assert_eq!(shown_name(&"é".repeat(41)), format!("{}…", "é".repeat(40)));
    }
}
