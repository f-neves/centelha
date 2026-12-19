//! As intenções da mesa e os eventos (ADR 0017, fatia 2): o que o navegador pede ([`Intent`]), a validação pura
//! que devolve os eventos com o resultado já resolvido ([`validate`]) e a aplicação de um evento ([`apply`]).
//!
//! Dono e papel (ADR 0017, item 3): o Mestre faz tudo; o jogador move, vira, declara e age só com as peças dele,
//! e nas portas pelas regras da porta. A recusa ao jogador não distingue o escondido do inexistente: a peça de
//! outro e a que não existe recebem [`Refusal::NotYours`], e a porta secreta não revelada é o muro comum, na
//! porta e no caminho (para o jogador, ela barra como muro mesmo aberta).
//!
//! Andar (decisão de 19/12/2026): fora do relógio, a peça anda a rota pelos muros com as portas de agora e pelas
//! outras peças de pé ([`Intent::Move`]); no relógio, o movimento é do Tick (fatia 3), e fora de hora só pela
//! intenção atômica [`Intent::OffBeatMove`], que paga o relógio e anda juntos. O Mestre põe a peça noutro lugar
//! sem caminho por [`Intent::Reposition`], que mantém o tempo dela no relógio.

use std::fmt;

use super::{Board, MAX_PIECES, Owner, Piece};
use crate::clock::{Action, ClockEvent, ClockRefusal, OffBeat};
use crate::door::{DoorAction, DoorActor, DoorRefusal, reaches_opening};
use crate::geometry::{Dir, Point, Shape};
use crate::ground::{ClimbRefusal, Ground};
use crate::map::{DoorState, Map};
use crate::path::{PathRefusal, Wall, check_path};
use crate::sight::{Viewer, lying_height};

/// A versão do formato do evento.
pub const EVENT_VERSION: u8 = 1;

/// O máximo de pontos de uma rota (o começo incluído).
pub const ROUTE_MAX: usize = 256;

/// Quem pede. Na função, vem do JWT, nunca do corpo do pedido.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    /// O Mestre.
    Master,
    /// Um jogador: o número do membro da mesa.
    Player(u32),
}

/// O que o navegador pede.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Intent {
    /// Pôr a peça `piece` (o número dela) no tabuleiro. Só o Mestre.
    Place {
        /// O número da peça nova.
        piece: u32,
        /// A peça.
        body: Piece,
    },
    /// Tirar a peça do tabuleiro, e do relógio se estiver nele. Só o Mestre.
    Remove {
        /// A peça.
        piece: u32,
    },
    /// Andar a rota, fora do relógio. `route` começa na posição da peça; `expect` é onde o cliente viu a peça.
    Move {
        /// A peça.
        piece: u32,
        /// Os pontos, o primeiro igual a `expect`.
        route: Vec<Point>,
        /// Onde o cliente viu a peça.
        expect: Point,
    },
    /// O Mestre põe a peça noutro lugar, sem caminho, com o tempo dela no relógio intacto. O destino tem de estar
    /// livre de muro e de peça de pé.
    Reposition {
        /// A peça.
        piece: u32,
        /// O destino.
        to: Point,
    },
    /// Virar a peça.
    Face {
        /// A peça.
        piece: u32,
        /// A direção nova.
        facing: Dir,
    },
    /// Declarar a ação ([`ClockEvent::Declare`]).
    Declare {
        /// A peça.
        piece: u32,
        /// A ação.
        action: Action,
    },
    /// Desistir da ação ([`ClockEvent::GiveUp`]).
    GiveUp {
        /// A peça.
        piece: u32,
    },
    /// A ação fora de hora que não anda ([`OffBeat::Other`]), com o preço em Ticks.
    OffBeat {
        /// A peça.
        piece: u32,
        /// O preço.
        ticks: u32,
    },
    /// A ação fora de hora que anda ([`OffBeat::Move`], ou [`OffBeat::AreaDodge`] com `area`), numa intenção só:
    /// o relógio cobra o custo da rota e a peça anda, ou nada acontece. A recusa do relógio vem antes da do
    /// caminho.
    OffBeatMove {
        /// A peça.
        piece: u32,
        /// Os pontos, o primeiro igual a `expect`.
        route: Vec<Point>,
        /// Onde o cliente viu a peça.
        expect: Point,
        /// Sair de uma área (o desvio de área), em vez de andar.
        area: bool,
    },
    /// O espelho ([`ClockEvent::Delay`]). Só o Mestre.
    Delay {
        /// A peça atingida.
        piece: u32,
        /// Os Ticks.
        ticks: u32,
    },
    /// O limiar ([`ClockEvent::Dropped`]). Só o Mestre.
    Dropped {
        /// A peça.
        piece: u32,
    },
    /// Sem alvo no Tick do Golpe ([`ClockEvent::NoTarget`]). Só o Mestre.
    NoTarget {
        /// A peça.
        piece: u32,
    },
    /// A queda ([`ClockEvent::Fall`]), com os Ticks de Recuperação. Só o Mestre.
    Fall {
        /// A peça.
        piece: u32,
        /// Os Ticks de Recuperação da queda.
        rest: u32,
    },
    /// Agir na abertura do muro `wall`. Com `piece`, a peça age e precisa alcançar a porta; sem peça, só o Mestre,
    /// pelo controle dele.
    Door {
        /// A peça que age.
        piece: Option<u32>,
        /// O muro, em `Map::walls` do Mestre.
        wall: usize,
        /// Abrir, fechar ou revelar.
        action: DoorAction,
    },
}

/// Um evento da mesa: a versão do formato, o número e o que aconteceu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Event {
    /// A versão do formato ([`EVENT_VERSION`]).
    pub v: u8,
    /// O número do evento no combate, de 1 em diante.
    pub seq: u64,
    /// O que aconteceu.
    pub kind: EventKind,
}

/// O que aconteceu, sempre com o resultado já resolvido, nunca com o pedido.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EventKind {
    /// `colocada`: a peça inteira.
    Placed {
        /// O número da peça.
        piece: u32,
        /// A peça.
        body: Piece,
    },
    /// `retirada`.
    Removed {
        /// A peça.
        piece: u32,
    },
    /// `movida`: o caminho andado (do lugar da peça ao destino) e o custo em milésimos de centímetro de passo.
    Moved {
        /// A peça.
        piece: u32,
        /// O caminho.
        path: Vec<Point>,
        /// O custo.
        cost: u64,
    },
    /// `reposicionada`: o destino.
    Repositioned {
        /// A peça.
        piece: u32,
        /// O destino.
        to: Point,
    },
    /// `virada`: a direção.
    Faced {
        /// A peça.
        piece: u32,
        /// A direção.
        facing: Dir,
    },
    /// `relogio`: o evento aplicado ao relógio.
    Clock(ClockEvent),
    /// `porta`: o estado da abertura depois da ação e se a ação a revelou aos jogadores.
    Door {
        /// O muro.
        wall: usize,
        /// O estado.
        state: DoorState,
        /// A ação revelou a porta.
        revealed: bool,
    },
}

/// Por que a mesa recusou a intenção. A recusa não muda nada.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    /// O mapa dado não é o do combate.
    MapMismatch,
    /// Só o Mestre faz isso.
    MasterOnly,
    /// Para o jogador: a peça não é dele, ou não existe (a mesma recusa).
    NotYours,
    /// Para o Mestre: não há peça com esse número.
    UnknownPiece,
    /// Já há peça com esse número.
    Taken,
    /// O tabuleiro chegou ao teto de peças.
    TooMany,
    /// Uma medida da peça está fora do limite.
    BadPiece,
    /// O lugar tem muro ou peça de pé.
    Occupied,
    /// A peça não está mais onde o cliente a viu.
    Moved,
    /// A rota não começa na peça, ou tem menos de 2 ou mais de [`ROUTE_MAX`] pontos.
    BadRoute,
    /// A peça está no relógio: na luta, ela anda pela ordem do Tick.
    InCombat,
    /// O trecho de índice dado bate num muro ou numa peça.
    Blocked {
        /// O trecho.
        segment: u32,
    },
    /// O caminho não sobe ou não desce ali (CB10).
    Climb(ClimbRefusal),
    /// O custo do caminho passa do limite.
    TooLong,
    /// O relógio recusou.
    Clock(ClockRefusal),
    /// A porta recusou.
    Door(DoorRefusal),
    /// A peça não alcança a porta.
    Reach,
    /// O jogador age na porta com uma peça.
    NeedsPiece,
    /// O número do evento passaria do limite.
    Overflow,
}

impl fmt::Display for Refusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Clock(r) => r.fmt(f),
            Self::Door(r) => f.write_str(r.text()),
            other => f.write_str(match other {
                Self::MapMismatch => "o mapa não é o do combate",
                Self::MasterOnly => "só o Mestre faz isso",
                Self::NotYours => "esta peça não é sua",
                Self::UnknownPiece => "não há peça com esse número",
                Self::Taken => "já há peça com esse número",
                Self::TooMany => "o tabuleiro está cheio",
                Self::BadPiece => "uma medida da peça está fora do limite",
                Self::Occupied => "o lugar tem muro ou peça",
                Self::Moved => "a peça não está mais onde estava",
                Self::BadRoute => "o caminho precisa começar na peça e ter de 2 a 256 pontos",
                Self::InCombat => "na luta, a peça anda pela ordem do Tick",
                Self::Blocked { .. } => "o caminho bate num muro ou numa peça",
                Self::Climb(_) => "o caminho não sobe ou não desce ali",
                Self::TooLong => "o caminho é longo demais",
                Self::Reach => "a peça não alcança a porta",
                Self::NeedsPiece => "escolha uma peça",
                _ => "o combate chegou ao fim da numeração",
            }),
        }
    }
}

impl std::error::Error for Refusal {}

/// Por que o evento não se aplica: ele não casa com o estado. Nada muda.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ApplyError {
    /// A versão do evento é desconhecida.
    Version,
    /// O número não é o seguinte ao último aplicado.
    Seq,
    /// O mapa dado não é o do combate.
    MapMismatch,
    /// O evento não casa com o estado (a peça que não existe, o caminho que não começa nela, o relógio que
    /// recusa, o muro que não é abertura).
    Mismatch,
}

impl fmt::Display for ApplyError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Version => "a versão do evento é desconhecida",
            Self::Seq => "o evento não é o seguinte",
            Self::MapMismatch => "o mapa não é o do combate",
            Self::Mismatch => "o evento não casa com o estado",
        })
    }
}

impl std::error::Error for ApplyError {}

/// A peça que quem pede pode usar: o Mestre, qualquer uma que exista; o jogador, só a dele, com a mesma recusa
/// para a de outro e a que não existe.
fn own(board: &Board, role: Role, piece: u32) -> Result<&Piece, Refusal> {
    match role {
        Role::Master => board.pieces.get(piece).ok_or(Refusal::UnknownPiece),
        Role::Player(m) => board
            .pieces
            .get(piece)
            .filter(|p| p.owner == Owner::Player(m))
            .ok_or(Refusal::NotYours),
    }
}

fn master(role: Role) -> Result<(), Refusal> {
    if role == Role::Master {
        Ok(())
    } else {
        Err(Refusal::MasterOnly)
    }
}

/// O relógio aceita o evento? Confere numa cópia.
fn clock(board: &Board, event: ClockEvent) -> Result<EventKind, Refusal> {
    board.clock.clone().apply(event).map_err(Refusal::Clock)?;
    Ok(EventKind::Clock(event))
}

/// A rota tem de 2 a [`ROUTE_MAX`] pontos e começa em `expect`.
fn route_shape(route: &[Point], expect: Point) -> Result<(), Refusal> {
    if (2..=ROUTE_MAX).contains(&route.len()) && route.first() == Some(&expect) {
        Ok(())
    } else {
        Err(Refusal::BadRoute)
    }
}

/// O custo da rota, sem olhar o que barra: o comprimento com o terreno difícil em dobro (CB8), mais a subida
/// (CB10), menos o que a descida pela rampa devolve (R78), como no Tick.
fn measure(map: &Map, ground: &Ground, p: &Piece, route: &[Point]) -> Result<u64, Refusal> {
    let flat =
        check_path(p.radius, route, &[], &[], &map.difficult()).map_err(|_| Refusal::TooLong)?;
    Ok(flat
        .saturating_add(ground.climb_cost(p.support, route))
        .saturating_sub(ground.descent_gain(route)))
}

/// Os muros que barram para quem pede: para o Mestre, as portas como estão; para o jogador, a porta secreta não
/// revelada barra como o muro que ele vê, mesmo aberta.
fn walls_for(board: &Board, map: &Map, role: Role) -> Vec<Wall> {
    let states: Vec<(usize, DoorState)> = board
        .doors
        .all()
        .iter()
        .map(|d| {
            let hidden = role != Role::Master
                && !d.revealed
                && map
                    .openings()
                    .iter()
                    .any(|o| o.wall() == d.wall && o.secret());
            (d.wall, if hidden { DoorState::Closed } else { d.state })
        })
        .collect();
    map.path_walls_with(&states)
}

/// As outras peças de pé, como círculos (a caída não barra, CB5).
fn blockers(board: &Board, except: u32) -> Vec<Shape> {
    board
        .pieces
        .iter()
        .filter(|&(&id, p)| id != except && p.standing)
        .filter_map(|(_, p)| Shape::circle(p.pos, p.radius).ok())
        .collect()
}

/// A rota passa pelos muros, pelas peças de pé e pelo chão.
fn passes(
    board: &Board,
    map: &Map,
    ground: &Ground,
    role: Role,
    (id, p): (u32, &Piece),
    route: &[Point],
) -> Result<(), Refusal> {
    check_path(
        p.radius,
        route,
        &walls_for(board, map, role),
        &blockers(board, id),
        &[],
    )
    .map_err(|e| match e {
        PathRefusal::Blocked { segment, .. } => Refusal::Blocked { segment },
        PathRefusal::Overflow => Refusal::TooLong,
    })?;
    ground.check_climb(p.height, route).map_err(Refusal::Climb)
}

/// O lugar `at` está livre de muro e de peça de pé para a peça de raio `radius` (sem contar a peça `except`).
fn free(board: &Board, map: &Map, radius: i32, at: Point, except: Option<u32>) -> bool {
    let others: Vec<Shape> = board
        .pieces
        .iter()
        .filter(|&(&id, p)| Some(id) != except && p.standing)
        .filter_map(|(_, p)| Shape::circle(p.pos, p.radius).ok())
        .collect();
    check_path(
        radius,
        &[at, at],
        &walls_for(board, map, Role::Master),
        &others,
        &[],
    )
    .is_ok()
}

/// A peça como a visão e o alcance a leem: o pé no chão exato sob o centro, e a altura de pé ou caída (leitura:
/// caída, a menor medida entre o diâmetro da base e a altura).
fn viewer(ground: &Ground, p: &Piece) -> Viewer {
    let height = if p.standing {
        p.height
    } else {
        lying_height(2 * p.radius, 2 * p.radius, p.height)
    };
    Viewer {
        pos: p.pos,
        radius: p.radius,
        foot: ground.surface_ceil(p.pos),
        height,
    }
}

/// Os milésimos de centímetro em centímetros começados, para o relógio.
fn cm(cost: u64) -> Result<i32, Refusal> {
    i32::try_from(cost.div_ceil(1000)).map_err(|_| Refusal::TooLong)
}

fn door(
    board: &Board,
    map: &Map,
    ground: &Ground,
    role: Role,
    (piece, wall, action): (Option<u32>, usize, DoorAction),
) -> Result<EventKind, Refusal> {
    let (actor, who) = match (role, piece) {
        (Role::Master, None) => (DoorActor::Master, None),
        (Role::Player(_), None) => return Err(Refusal::NeedsPiece),
        (_, Some(id)) => {
            let p = own(board, role, id)?;
            let actor = match p.owner {
                Owner::Player(_) => DoorActor::Player,
                Owner::Master => DoorActor::Npc,
            };
            (actor, Some(p))
        }
    };
    let watchers: Vec<Viewer> = board
        .pieces
        .iter()
        .filter(|(_, p)| matches!(p.owner, Owner::Player(_)))
        .map(|(_, p)| viewer(ground, p))
        .collect();
    // primeiro a recusa da porta, depois o alcance: para o jogador, a secreta escondida recusa como o muro
    let mut doors = board.doors.clone();
    let revealed = doors
        .apply(map, actor, action, wall, &watchers)
        .map_err(Refusal::Door)?;
    if let Some(p) = who
        && !reaches_opening(map, &board.doors, actor, viewer(ground, p), p.reach, wall)
            .unwrap_or(false)
    {
        return Err(Refusal::Reach);
    }
    let state = doors
        .get(wall)
        .map(|d| d.state)
        .ok_or(Refusal::Door(DoorRefusal::NotAnOpening))?;
    Ok(EventKind::Door {
        wall,
        state,
        revealed,
    })
}

/// Valida a intenção de quem pede no estado e no mapa: devolve os eventos, numerados depois do último aplicado,
/// com o resultado já resolvido, ou a recusa. É pura: não muda nada.
pub fn validate(
    board: &Board,
    map: &Map,
    role: Role,
    intent: &Intent,
) -> Result<Vec<Event>, Refusal> {
    if board.map != Board::map_hash(map) {
        return Err(Refusal::MapMismatch);
    }
    let ground = map.ground();
    let kinds = match intent {
        Intent::Place { piece, body } => {
            master(role)?;
            if board.pieces.contains(*piece) {
                return Err(Refusal::Taken);
            }
            if board.pieces.len() >= MAX_PIECES {
                return Err(Refusal::TooMany);
            }
            if !body.is_valid() {
                return Err(Refusal::BadPiece);
            }
            if !free(board, map, body.radius, body.pos, None) {
                return Err(Refusal::Occupied);
            }
            vec![EventKind::Placed {
                piece: *piece,
                body: *body,
            }]
        }
        Intent::Remove { piece } => {
            master(role)?;
            own(board, role, *piece)?;
            vec![EventKind::Removed { piece: *piece }]
        }
        Intent::Move {
            piece,
            route,
            expect,
        } => {
            let p = own(board, role, *piece)?;
            if board.clock.phase(*piece).is_some() {
                return Err(Refusal::InCombat);
            }
            if p.pos != *expect {
                return Err(Refusal::Moved);
            }
            route_shape(route, *expect)?;
            let cost = measure(map, &ground, p, route)?;
            passes(board, map, &ground, role, (*piece, p), route)?;
            vec![EventKind::Moved {
                piece: *piece,
                path: route.clone(),
                cost,
            }]
        }
        Intent::Reposition { piece, to } => {
            master(role)?;
            let p = own(board, role, *piece)?;
            if !free(board, map, p.radius, *to, Some(*piece)) {
                return Err(Refusal::Occupied);
            }
            vec![EventKind::Repositioned {
                piece: *piece,
                to: *to,
            }]
        }
        Intent::Face { piece, facing } => {
            own(board, role, *piece)?;
            vec![EventKind::Faced {
                piece: *piece,
                facing: *facing,
            }]
        }
        Intent::Declare { piece, action } => {
            own(board, role, *piece)?;
            vec![clock(
                board,
                ClockEvent::Declare {
                    piece: *piece,
                    action: *action,
                },
            )?]
        }
        Intent::GiveUp { piece } => {
            own(board, role, *piece)?;
            vec![clock(board, ClockEvent::GiveUp { piece: *piece })?]
        }
        Intent::OffBeat { piece, ticks } => {
            own(board, role, *piece)?;
            vec![clock(
                board,
                ClockEvent::OffBeat {
                    piece: *piece,
                    what: OffBeat::Other { ticks: *ticks },
                },
            )?]
        }
        Intent::OffBeatMove {
            piece,
            route,
            expect,
            area,
        } => {
            let p = own(board, role, *piece)?;
            route_shape(route, *expect)?;
            let cost = measure(map, &ground, p, route)?;
            let cm = cm(cost)?;
            let what = if *area {
                OffBeat::AreaDodge { cm }
            } else {
                OffBeat::Move { cm }
            };
            // a recusa do relógio vem antes da do caminho
            let paid = clock(
                board,
                ClockEvent::OffBeat {
                    piece: *piece,
                    what,
                },
            )?;
            if p.pos != *expect {
                return Err(Refusal::Moved);
            }
            passes(board, map, &ground, role, (*piece, p), route)?;
            vec![
                paid,
                EventKind::Moved {
                    piece: *piece,
                    path: route.clone(),
                    cost,
                },
            ]
        }
        Intent::Delay { piece, ticks } => {
            master(role)?;
            own(board, role, *piece)?;
            vec![clock(
                board,
                ClockEvent::Delay {
                    piece: *piece,
                    ticks: *ticks,
                },
            )?]
        }
        Intent::Dropped { piece } => {
            master(role)?;
            own(board, role, *piece)?;
            vec![clock(board, ClockEvent::Dropped { piece: *piece })?]
        }
        Intent::NoTarget { piece } => {
            master(role)?;
            own(board, role, *piece)?;
            vec![clock(board, ClockEvent::NoTarget { piece: *piece })?]
        }
        Intent::Fall { piece, rest } => {
            master(role)?;
            own(board, role, *piece)?;
            vec![clock(
                board,
                ClockEvent::Fall {
                    piece: *piece,
                    rest: *rest,
                },
            )?]
        }
        Intent::Door {
            piece,
            wall,
            action,
        } => vec![door(board, map, &ground, role, (*piece, *wall, *action))?],
    };
    let mut seq = board.seq;
    kinds
        .into_iter()
        .map(|kind| {
            seq = seq.checked_add(1).ok_or(Refusal::Overflow)?;
            Ok(Event {
                v: EVENT_VERSION,
                seq,
                kind,
            })
        })
        .collect()
}

/// Aplica um evento ao estado. O erro só aparece quando o evento não casa com o estado (a versão, o número fora
/// de ordem, o mapa trocado, a peça que não existe), e aí nada muda.
pub fn apply(board: &mut Board, map: &Map, event: &Event) -> Result<(), ApplyError> {
    if event.v != EVENT_VERSION {
        return Err(ApplyError::Version);
    }
    if board.seq.checked_add(1) != Some(event.seq) {
        return Err(ApplyError::Seq);
    }
    if board.map != Board::map_hash(map) {
        return Err(ApplyError::MapMismatch);
    }
    let ok =
        match &event.kind {
            EventKind::Placed { piece, body } => {
                let fits = !board.pieces.contains(*piece)
                    && board.pieces.len() < MAX_PIECES
                    && body.is_valid();
                fits && board.pieces.insert(*piece, *body).is_none()
            }
            EventKind::Removed { piece } => {
                let out = board.pieces.remove(*piece).is_some();
                if out {
                    board.clock.leave(*piece);
                }
                out
            }
            EventKind::Moved { piece, path, .. } => board.pieces.get_mut(*piece).is_some_and(|p| {
                match (path.first(), path.last(), path.len() >= 2) {
                    (Some(&from), Some(&to), true) if from == p.pos => {
                        p.pos = to;
                        true
                    }
                    _ => false,
                }
            }),
            EventKind::Repositioned { piece, to } => {
                board.pieces.get_mut(*piece).map(|p| p.pos = *to).is_some()
            }
            EventKind::Faced { piece, facing } => board
                .pieces
                .get_mut(*piece)
                .map(|p| p.facing = *facing)
                .is_some(),
            EventKind::Clock(e) => board.clock.apply(*e).is_ok(),
            EventKind::Door {
                wall,
                state,
                revealed,
            } => {
                let secret = map
                    .openings()
                    .iter()
                    .any(|o| o.wall() == *wall && o.secret());
                (secret || !revealed) && board.doors.set(*wall, *state, *revealed)
            }
        };
    if !ok {
        return Err(ApplyError::Mismatch);
    }
    board.seq = event.seq;
    Ok(())
}
