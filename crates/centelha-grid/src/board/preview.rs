//! A prévia do jogador (ADR 0018, item 11, fatia c3): a recusa que o servidor daria a uma intenção do jogador,
//! calculada só com a vista que o navegador tem e o mapa dos jogadores.
//!
//! O tabuleiro da prévia sai da vista: as peças vistas (as do grupo com o dono, o alcance, os passos, o tempo no
//! relógio e a ordem; as outras como do Mestre), o relógio pelo Tick e pelo modo, e as portas no estado que o
//! grupo conhece, sobre o mapa dos jogadores. As peças vistas são as da vista, e as portas vistas agora se calculam
//! sobre esse tabuleiro. A conta é a mesma do servidor: o [`super::validate`] com as peças e as portas vistas dadas.
//!
//! As divergências aceitas:
//! - a peça que o grupo não vê não está na vista, então a rota que o servidor corta nela (com o `esbarrou`) passa
//!   na prévia; a do mesmo lado que ele não vê só para a rota que termina sobre ela, e a prévia também passa;
//! - a porta que o grupo nunca viu vem na vista no estado que o mapa traz, e a prévia a toma assim: se o mapa a traz
//!   fechada, a prévia corta a rota no contato com ela, mesmo que no servidor esteja aberta e a rota passe; se o mapa
//!   a traz aberta e no servidor está fechada, a prévia passa e o servidor corta (o muro do `esbarrou` da prévia
//!   vem no número do mapa dos jogadores);
//! - o objeto que o grupo não vê não está na vista, e a rota que o servidor corta nele passa na prévia; o lembrado, que pode
//!   já não estar lá, corta a rota na prévia, com o lugar dele na lista da vista no `esbarrou`, e tapa a visão dela;
//! - a vista só diz que a porta está trancada quando o grupo já sabe, e pode ser notícia velha: a prévia a abre sempre, e
//!   quem diz se ela cedeu é o servidor. Pela mesma razão, trancar ou destrancar a que parece já estar assim passa na
//!   prévia, sem nenhum evento;
//! - o golpe numa porta sai na prévia com os números de uma porta inteira qualquer: ela só diz se a peça pode golpear;
//! - a peça do jogador que o Mestre pôs no vão de uma secreta aberta e não revelada está, no mapa dos jogadores, sobre um
//!   muro comum: a prévia recusa a rota, e o servidor a deixa sair;
//! - o aliado escondido, olho do grupo que não está na vista, não conta para as portas vistas agora;
//! - a peça sem os campos do dono (a do Mestre à vista e o aliado que não mostra as intenções) vem na vista com 1,70 m e
//!   bípede, seja qual for o corpo dela, e a prévia calcula com isso. Ela pode errar o que esse aliado vê, porta ou peça,
//!   por cima de um muro baixo; e pode errar se uma dessas peças, alvo de uma ordem do grupo, saiu da vista com o próprio
//!   gesto do jogador: a ordem de ir à marca pode sair na prévia e não no servidor, ou o contrário;
//! - o muro comum do mapa dos jogadores pode ser uma secreta aberta no servidor: a ordem por trechos passa na prévia e no servidor, e a
//!   peça para nela;
//! - o enxame sem os campos do dono vem sem o raio do indivíduo, e a prévia toma 1 cm. A rota não depende disso: ela só
//!   lê o da peça que anda, que é do próprio jogador, e a porta se vê do centro da peça. Mas o enxame aliado vê, na
//!   quina de um muro, uma peça ou outra conforme esse raio, e a prévia pode errar como no caso acima: na ordem de ir à
//!   marca, quando a porta que o jogador abre põe a vista de novo em conta.
//!
//! O aliado à vista vem marcado (`aliado`) e é olho.

use std::collections::BTreeSet;

use super::intent::validate_with;
use super::objects::Objects;
use super::shown;
use super::view::{Audience, Seen, View, seen_now, sees_floor};
use super::window::{Landing, landing_point};
use super::{Board, EventKind, Intent, Owner, Piece, Refusal, Role, Stretch, Vitals};
use crate::clock::{ById, Clock, Pace, PieceClock};
use crate::door::DoorRefusal;
use crate::geometry::Point;
use crate::map::{Map, OpeningKind};
use crate::run::Runs;
use crate::tick::Order;
use crate::wounds::Wounds;

/// O tabuleiro que a vista descreve, sobre o mapa dos jogadores `players`.
pub fn board_of(view: &View, players: &Map) -> Board {
    let mut b = Board::new(players, view.mode);
    let mut times: ById<PieceClock> = ById::new();
    let runs = Runs::new(players.walls());
    for q in &view.pieces {
        let own = q.own.as_ref();
        b.pieces.insert(
            q.piece,
            Piece {
                pos: q.pos,
                radius: q.radius,
                facing: q.facing,
                standing: q.standing,
                side: q.side,
                overhead_lift: 0,
                reach: own.map_or(0, |o| o.reach),
                height: q.height,
                support: q.support,
                owner: own.map_or(Owner::Master, |o| o.owner),
                pace: own.map_or(
                    Pace {
                        movement_cm: 0,
                        dash_cm: 0,
                        run_cm: 0,
                    },
                    |o| o.pace,
                ),
                key: None,
                // o grupo sabe que é enxame; o raio do indivíduo, só o dono
                swarm: q.swarm.then(|| own.and_then(|o| o.passes).unwrap_or(1)),
            },
        );
        // a prévia só pergunta se a peça está desmaiada: a de quem pede, que não age, e a do grupo, que não vê. A do Mestre pode vir
        // sem a Vida, e então qualquer Vida em 0 serve
        let faint = || q.vitals.faint.then(|| Wounds::new(1, 1, 0, 0).ok())?;
        if let Some(hp) = q.vitals.hp.or_else(faint) {
            let stays_up = hp.is_out() && !q.vitals.faint;
            let v = Vitals {
                hp: Some(hp),
                stays_up,
                ..Vitals::default()
            };
            b.vitals.insert(q.piece, v);
        }
        let climbing = own.and_then(|o| o.climbing);
        let climber = b
            .pieces
            .get(q.piece)
            .and_then(|p| shown::climber(&runs, p, climbing, q.hold));
        if let Some(c) = climber {
            b.climbers.insert(q.piece, c);
        }
        if let Some(o) = own {
            if let Some(t) = &o.time {
                times.insert(q.piece, t.clone());
            }
            if let Some(order) = &o.order {
                b.orders.insert(q.piece, order.clone());
            }
        }
    }
    b.clock = Clock::from_view(view.tick, view.mode, times);
    for q in view.pieces.iter().filter(|q| q.ally) {
        // o aliado à vista é olho do grupo; `mostra_intencoes` é ter os campos do dono
        b.allies.insert(q.piece, q.own.is_some());
    }
    b.objects = Objects::from_known(players, &view.objects);
    for d in &view.doors {
        b.doors.set(players, d.wall, d.state, false);
        b.doors.as_known(players, d.wall, (d.wear, d.locked, d.key));
    }
    b
}

/// A prévia: os eventos que o servidor daria à intenção do jogador, ou a recusa, pela vista `view` e pelo mapa
/// dos jogadores `players`. Fora as divergências aceitas (veja o módulo), a recusa é a do servidor.
pub fn preview(
    view: &View,
    players: &Map,
    role: Role,
    intent: &Intent,
) -> Result<Vec<EventKind>, Refusal> {
    let board = board_of(view, players);
    let pieces: BTreeSet<u32> = view.pieces.iter().map(|q| q.piece).collect();
    let group = || Seen {
        // os lembrados não recusam a rota: cortam-na, porque podem já não estar lá
        objects: (0_u32..)
            .zip(&view.objects)
            .filter(|(_, k)| !k.remembered)
            .map(|(id, _)| id)
            .collect(),
        pieces: pieces.clone(),
        doors: seen_now(&board, players, Audience::Players).doors,
    };
    let before = |ids: &BTreeSet<u32>| ids.intersection(&pieces).copied().collect();
    match validate_with(&board, players, role, intent, (&group, &before), None) {
        // que a tranca já está assim, a vista não sabe
        Err(Refusal::Door(DoorRefusal::Unchanged)) => Ok(Vec::new()),
        // a queda é só do Mestre
        done => done.map(|events| {
            let kinds = events.into_iter().map(|e| e.kind);
            kinds
                .filter(|k| !matches!(k, EventKind::Fell { .. }))
                .collect()
        }),
    }
}

/// Até onde a peça vai neste Tick com a ordem de ir `order` ([`super::stretch`]), pelo que a vista diz: a porta que o
/// grupo nunca viu conta no estado que o mapa traz.
pub fn stretch(view: &View, players: &Map, piece: u32, order: &Order) -> Option<Stretch> {
    super::stretch(&board_of(view, players), players, piece, order)
}

/// Onde a peça caída ficaria de pé agora, pelo que a vista diz: o lugar dela, ou o livre mais perto. Nada, se não há lugar.
pub fn place_to_stand(view: &View, players: &Map, piece: u32) -> Option<Point> {
    let board = board_of(view, players);
    let p = board.pieces.get(piece).filter(|p| !p.standing)?;
    super::prone::place_to_stand(&board, players, piece, p)
}

/// O [`super::window_ahead`] para quem joga: o chão do outro lado só entra se o grupo vê agora o ponto a que a peça chega. Senão
/// é [`Landing::Unseen`], seja como for o chão de lá, que o mapa dos jogadores traz inteiro.
pub fn window_ahead(
    view: &View,
    players: &Map,
    who: (u32, Point),
    wall: usize,
) -> Result<Landing, Refusal> {
    let board = board_of(view, players);
    let far = landing_point(&board, players, who, wall)?;
    // com o chão na vista, o que o grupo já viu dele; sem ela, o que ele vê agora
    let known = match &view.floor {
        Some(floor) => floor.known().has_point(far),
        None => sees_floor(&board, players, Audience::Players, far),
    };
    if known {
        super::window_ahead(&board, players, who, wall)
    } else {
        Ok(Landing::Unseen)
    }
}

/// As portas que o grupo vê agora, nos números dos muros do mapa dos jogadores, para a tela destacar. A janela não
/// entra. A secreta escondida é muro nesse mapa, e não aparece.
pub fn doors_in_sight(view: &View, players: &Map) -> BTreeSet<usize> {
    let seen = seen_now(&board_of(view, players), players, Audience::Players).doors;
    let doors = players.openings().iter();
    doors
        .filter(|o| o.kind() == OpeningKind::Door && seen.contains(&o.wall()))
        .map(|o| o.wall())
        .collect()
}
