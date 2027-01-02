//! A vista de uma audiência (ADR 0018, fatia a): o que o grupo vê do estado da mesa, para ir ao navegador dos
//! jogadores no lugar do estado inteiro.
//!
//! A projeção ([`project`]) é uma função pura do estado, do mapa e da vista anterior da mesma audiência:
//! - **o grupo** são as peças de jogador (`Owner::Player`, de qualquer membro) e os NPC aliados (fatia d3). As peças
//!   de jogador vão sempre, com os campos do corpo e os do dono ([`Own`]). O aliado vai sempre, salvo escondido: com
//!   os campos do dono se o Mestre escolheu as `mostra_intencoes`, e só com os do corpo se não. Todo aliado, escondido ou não,
//!   é olho do grupo: o que ele vê vai à vista, e a porta que ele vê também. A peça desmaiada ([`super::Vitals::is_faint`]) não é olho
//!   de ninguém: a de jogador segue na vista, no lugar dela, mas o que só ela veria fica de fora até ela acordar;
//! - **a visão** é a do motor, [`Sight::sees_with_height`] nos dois sentidos (CB3), sobre o mapa dos jogadores
//!   ([`Doors::players_map`](crate::door::Doors::players_map)) com as portas no estado de agora: a porta secreta
//!   não revelada é muro para o grupo, mesmo aberta. A peça de fora do grupo vai quando alguma peça do grupo a vê,
//!   e só com os campos do corpo. Antes da conta dos raios, o índice de cada olho ([`Sight::eye`]) descarta o par
//!   que muros de altura cheia tapam nos dois sentidos, sem mudar a resposta;
//! - **a peça escondida** (fatia d2) nunca vai à vista, mesmo à vista de uma peça do grupo;
//! - **as portas** são as aberturas do mapa dos jogadores, cada uma com o estado que o grupo conhece: o de agora,
//!   quando alguma peça do grupo vê o meio do vão ([`sees_gap_middle`], "Porta vista de longe (19/12/2026)", na
//!   DECISOES); o da vista anterior, quando não vê; e o do mapa dos jogadores, quando não há vista anterior. A
//!   porta da vista anterior é achada pelas pontas do trecho, e não pelo número do muro, que muda quando o Mestre
//!   revela uma porta secreta (o mapa dos jogadores separa os pedaços que a escondiam);
//! - **as marcas** ([`LastSeen`]): a peça do Mestre (aliada ou não) que estava na vista anterior e saiu da vista
//!   deixa a marca, com a posição e o Tick daquela vista. A marca fica até a peça voltar à vista. A peça que some do
//!   tabuleiro enquanto está à vista não deixa marca; a que some longe da vista deixa a marca onde estava. A peça
//!   escondida à vista deixa a marca só se o Mestre escolheu (a `marca` da `escondida`); a escondida longe da vista
//!   mantém a marca que havia.
//!
//! - **o apoio** ([`SeenHold`], ADR 0024) de quem está na parede ou no teto vai com a peça e com a marca, com as pontas do muro do mapa
//!   dos jogadores. Como ela escala, só na peça de jogador;
//! - **o chão** ([`SeenFloor`], `board::floor`), só no combate que nasceu com ele ([`Memory::Floor`]): quem liga é a
//!   própria vista anterior, e a de um combate de antes segue sem ele até o fim.
//!
//! A memória (as marcas, as portas conhecidas e o chão) vem só da vista anterior, que o servidor guarda por audiência:
//! não entra no `Board` nem no instantâneo. Sem a vista anterior (a primeira vez, ou o servidor a perdeu), a vista
//! sai sem memória: sem marcas e com as portas que o grupo não vê no estado do mapa dos jogadores. Perde-se o
//! lembrado, e nunca se mostra o que o grupo não viu.
//!
//! O hash da vista ([`View::hash`]) é o XXH64 dos bytes canônicos ([`View::write`]), como o do estado: o navegador
//! escreve a vista que tem pelo mesmo motor e confere. O JSON da vista é o do `board::wire`.
//!
//! A projeção trabalha nos números do motor. As chamadas do `board::wire` saem com o número da audiência
//! (`super::number`, ADR 0018, item 13), e até a fatia d inteira a vista não vai a nenhum jogador: o formato da
//! vista só congela quando ela for ao primeiro jogador.

use std::borrow::Cow;
use std::collections::BTreeSet;

use super::floor::{FLOOR_BYTES, FLOOR_BYTES_MAX, FLOOR_WORK, Glance, SeenFloor};
use super::objects::KnownObject;
use super::shown::Faces;
use super::{
    Board, Climbing, Owner, Piece, foot,
    intent::{at_hand, viewer},
    vitals::is_faint,
    write_order,
};
use crate::climb::Way;
use crate::clock::{ActionKind, Clock, Mode, Pace, PieceClock};
use crate::door::Wear;
use crate::door::sees_gap_middle;
use crate::geometry::{Dir, Point};
use crate::ground::{Ground, Support};
use crate::hash::Canonical;
use crate::known::FloorEye;
use crate::map::{DoorState, Map, Opening};
use crate::path::{Wall, check_path};
use crate::run::Runs;
use crate::sight::{Eye, Sight, Viewer};
use crate::tick::Order;
use crate::timing::TimingPhase;
use crate::wounds::Wounds;

/// A versão da vista: entra no hash e no JSON (`"v"`).
pub const VIEW_VERSION: u8 = 1;

/// Para quem é a vista. O Mestre não tem vista: vê o estado inteiro (ADR 0018, item 1). A audiência de um jogador
/// só (`jogador:N`) fica reservada no formato, sem caso por enquanto.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Audience {
    /// O grupo, os jogadores juntos (a TV recebe a mesma vista).
    Players,
}

/// Os campos que só o dono vê: vão nas peças de jogador e nos aliados com `mostra_intencoes`. Todo efeito duradouro de um evento narrado ao grupo está
/// aqui (ADR 0018, item 7): a posição e o corpo, o tempo inteiro do relógio e a ordem de movimento do Tick. Assim o
/// desfazer desse evento muda a vista, e a vista inteira vai de novo.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Own {
    /// O dono da peça: o membro da mesa, ou o Mestre (o aliado).
    pub owner: Owner,
    /// O alcance de toque, em cm.
    pub reach: i32,
    /// Os passos da ficha.
    pub pace: Pace,
    /// A fase do relógio no Tick de agora; `None` se a peça não está no relógio.
    pub phase: Option<TimingPhase>,
    /// O tempo inteiro da peça no relógio (a ação e o Tick dela, as pausas do espelho, a dívida, as travas, os Ticks
    /// correndo, a Defesa até agir, a desistência, os centímetros pagos, a queda e a entrada); `None` fora dele.
    pub time: Option<PieceClock>,
    /// A ordem de movimento para o Tick, se há; a que mira uma peça fora do grupo e fora da vista não vai (como na
    /// narração), nem a de caminho que cruza um muro do mapa dos jogadores; na peça de jogador, esta vai com o lugar da
    /// própria peça como caminho.
    pub order: Option<Order>,
    /// O raio do indivíduo, só no enxame ([`SeenPiece::swarm`]): por onde a peça passa. Fica nos campos do dono porque,
    /// com o bestiário público, diria ao grupo qual é a criatura.
    pub passes: Option<i32>,
    /// Como a peça escala, só na do jogador: na do Mestre, com o bestiário público, diria qual é a criatura (ADR 0024, item 7).
    pub climbing: Option<Climbing>,
}

/// O apoio de quem está fora do chão, como o grupo o vê (ADR 0024, item 7). O lado da parede é o do `pos`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SeenHold {
    /// Numa parede.
    Wall {
        /// As pontas do muro no mapa dos jogadores. O número do muro do Mestre diria onde está uma secreta.
        ends: (Point, Point),
        /// A altura do centro da base, em cm absolutos.
        z: i32,
        /// Para onde a peça olha no plano da parede: ao longo do muro, da primeira ponta à segunda, e para cima.
        look: Dir,
    },
    /// No teto.
    Ceiling {
        /// A altura do teto, em cm absolutos.
        z: i32,
    },
}

/// O que o grupo sabe da Vida e das condições de uma peça que vê (ADR 0021, item 6).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SeenVitals {
    /// A Vida, com as três marcas: sempre na peça de jogador, e na do Mestre só com o botão dos inimigos ligado, também na aliada.
    pub hp: Option<Wounds>,
    /// Desmaiada, com o botão ou sem: quem a vê, a vê sem sentidos.
    pub faint: bool,
    /// O `id` das condições à vista, em ordem.
    pub conditions: Vec<String>,
}

/// Uma peça na vista: os campos do corpo e, nas do grupo, os do dono.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SeenPiece {
    /// O número da peça: o do motor na projeção, o da audiência na saída do `board::wire`.
    pub piece: u32,
    /// O centro, em cm.
    pub pos: Point,
    /// Para onde a peça olha.
    pub facing: Dir,
    /// O raio da base.
    pub radius: i32,
    /// A altura de pé; 170 na peça sem os campos do dono.
    pub height: i32,
    /// O lado.
    pub side: u32,
    /// De pé ou caída.
    pub standing: bool,
    /// O apoio; bípede na peça sem os campos do dono.
    pub support: Support,
    /// Aliada do grupo (ADR 0018, item 15, fatia c3): o grupo sabe quem são os aliados que vê.
    pub ally: bool,
    /// Enxame: o grupo sabe que é um, e não o raio do indivíduo.
    pub swarm: bool,
    /// A Vida e as condições.
    pub vitals: SeenVitals,
    /// O apoio, na parede ou no teto.
    pub hold: Option<SeenHold>,
    /// Os campos do dono: nas peças de jogador e nos aliados com `mostra_intencoes`.
    pub own: Option<Own>,
}

/// Uma porta como o grupo a conhece.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KnownDoor {
    /// O número do muro no mapa dos jogadores de agora.
    pub wall: usize,
    /// As pontas do trecho (a e b do muro), que acham a porta na vista seguinte.
    pub ends: (Point, Point),
    /// O estado conhecido.
    pub state: DoorState,
    /// O estrago conhecido. Diz só que ela está danificada, nunca quanto; a quebrada é sempre aberta.
    pub wear: Wear,
    /// Fechada, e o grupo a tem por trancada. Pode já não estar: ele só sabe do que tentou ou viu.
    pub locked: bool,
    /// Há chave na fechadura. Só quem alcança a porta a vê.
    pub key: bool,
}

/// A marca "visto por último": onde e em que Tick o grupo viu a peça pela última vez.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LastSeen {
    /// O número da peça.
    pub piece: u32,
    /// Onde ela estava.
    pub pos: Point,
    /// O Tick da vista em que ela foi vista por último.
    pub tick: u32,
    /// O apoio em que ela estava.
    pub hold: Option<SeenHold>,
}

/// A vista de uma audiência: as peças em ordem de número, as portas em ordem de muro e as marcas em ordem de peça.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct View {
    /// Para quem.
    pub audience: Audience,
    /// O Tick do relógio.
    pub tick: u32,
    /// O sistema de tempo do combate (não é segredo; a prévia do navegador precisa dele).
    pub mode: Mode,
    /// As peças do grupo e as que ele vê.
    pub pieces: Vec<SeenPiece>,
    /// As aberturas do mapa dos jogadores, com o estado conhecido.
    pub doors: Vec<KnownDoor>,
    /// As marcas das peças que saíram da vista.
    pub marks: Vec<LastSeen>,
    /// O chão visto; `None` no combate de antes dele, em que o mapa dos jogadores traz o chão inteiro.
    pub floor: Option<SeenFloor>,
    /// Os objetos que o grupo vê e os de que se lembra, em ordem do que se sabe deles.
    pub objects: Vec<KnownObject>,
}

/// O que a projeção sabe de antes.
#[derive(Debug, Clone, Copy)]
pub enum Memory<'a> {
    /// Nada, no combate sem o chão na vista.
    Nothing,
    /// Nada, no combate com o chão na vista: a primeira vista dele, ou a de quando a guardada se perdeu.
    Floor,
    /// A vista anterior, que diz se o chão vai.
    View(&'a View),
}

impl<'a> Memory<'a> {
    /// A vista anterior, se há.
    pub(super) fn view(self) -> Option<&'a View> {
        match self {
            Self::View(v) => Some(v),
            Self::Nothing | Self::Floor => None,
        }
    }
}

impl<'a> From<Option<&'a View>> for Memory<'a> {
    fn from(v: Option<&'a View>) -> Self {
        v.map_or(Self::Nothing, Self::View)
    }
}

/// Se a peça é olho do grupo da audiência: as de jogador e os aliados, escondidos ou não. A desmaiada não vê nada.
pub(super) fn is_eye(audience: Audience, board: &Board, id: u32, p: &Piece) -> bool {
    match audience {
        Audience::Players => {
            (matches!(p.owner, Owner::Player(_)) || board.allies().contains(id))
                && !is_faint(board, id)
        }
    }
}

/// Os campos do dono da peça.
fn own(board: &Board, id: u32, p: &Piece) -> Own {
    let clock = board.clock();
    Own {
        owner: p.owner,
        reach: p.reach,
        pace: p.pace,
        phase: clock.phase(id),
        time: clock.piece(id).cloned(),
        order: board.orders().get(id).cloned(),
        passes: p.swarm,
        climbing: matches!(p.owner, Owner::Player(_))
            .then(|| board.climbers().get(id).map(|c| c.climbing))
            .flatten(),
    }
}

/// O que o grupo sabe da Vida e das condições da peça.
fn seen_vitals(board: &Board, id: u32, p: &Piece) -> SeenVitals {
    let Some(v) = board.vitals().get(id) else {
        return SeenVitals::default();
    };
    let party = matches!(p.owner, Owner::Player(_));
    let shown = v.conditions.iter().filter(|c| c.shown);
    SeenVitals {
        hp: v.hp.filter(|_| party || board.shows_foes()),
        faint: v.is_faint(),
        conditions: shown.map(|c| c.id.clone()).collect(),
    }
}

/// A altura que a vista diz da peça sem os campos do dono.
const PLAIN_HEIGHT_CM: i32 = 170;

/// O corpo da peça na vista. Sem os campos do dono (a do Mestre e o aliado que não mostra as intenções), a altura e o
/// apoio são sempre os mesmos: os certos, com o bestiário público, diriam ao grupo qual é a criatura.
fn body(board: &Board, (id, p): (u32, &Piece), ally: bool, own: Option<Own>) -> SeenPiece {
    let (height, support) = match own {
        Some(_) => (p.height, p.support),
        None => (PLAIN_HEIGHT_CM, Support::Biped),
    };
    SeenPiece {
        piece: id,
        pos: p.pos,
        facing: p.facing,
        radius: p.radius,
        height,
        side: p.side,
        standing: p.standing,
        support,
        ally,
        swarm: p.swarm.is_some(),
        vitals: seen_vitals(board, id, p),
        // quem o diz é o `project_with`, que tem os muros dos jogadores
        hold: None,
        own,
    }
}

/// O mapa só com os objetos que a audiência vê no lugar, e quais são. É por ele que se calcula tudo o que ela vê: o objeto fora da
/// vista não tapa nada, ou o que falta na vista contaria que ele está ali. Serve o mapa com ou sem os objetos já postos.
pub(super) fn visible<'a>(
    board: &Board,
    map: &'a Map,
    audience: Audience,
) -> (Cow<'a, Map>, BTreeSet<u32>) {
    if map.objects().is_empty() && board.objects().is_empty() {
        return (Cow::Borrowed(map), BTreeSet::new());
    }
    let bare = map.bare();
    let (players, _) = board.doors().players_map(&bare);
    let sight = players.sight_with(&board.doors().players_states(&bare));
    let ground = players.ground();
    let eyes = board.pieces().iter();
    let eyes = eyes.filter(|&(&id, p)| is_eye(audience, board, id, p));
    let party = eyes.map(|(&id, p)| viewer(board, (&bare, &ground), (id, p)));
    let party: Vec<Viewer> = party.collect();
    let ids = board.objects().seen(&bare, &sight, &party);
    let with = board
        .objects()
        .furnish_onto(&bare, &bare, &|id| ids.contains(&id));
    (Cow::Owned(with.into_owned()), ids)
}

/// Muros de altura cheia tapam toda a silhueta de `to` do olho `eye`, que é o de `from`.
fn covers(eye: &mut Eye, (from, to): (&Viewer, &Viewer)) -> bool {
    let (center, half) = to.outline(from.eye_at());
    eye.covers(center, half)
}

/// As peças que a audiência vê, das que `only` aceita, e os olhos do grupo, que são todos, com o chão e a visão do mapa dos
/// jogadores já montados. `map` é o do Mestre. É a parte da vista que não depende das portas conhecidas nem da vista anterior.
fn sighted_with(
    board: &Board,
    (map, ground, sight): (&Map, &Ground, &Sight),
    audience: Audience,
    only: &dyn Fn(u32) -> bool,
) -> (Vec<SeenPiece>, Vec<Viewer>) {
    let party: Vec<Viewer> = board
        .pieces()
        .iter()
        .filter(|&(&id, p)| is_eye(audience, board, id, p))
        .map(|(&id, p)| viewer(board, (map, ground), (id, p)))
        .collect();
    // o índice de cada olho do grupo; o de cada peça de fora, só quando a ida já saiu tapada
    let mut eyes: Vec<Eye> = party.iter().map(|w| sight.eye(w.eye_at())).collect();
    let mut pieces = Vec::new();
    for (&id, p) in board.pieces().iter() {
        if !only(id) {
            continue;
        }
        if matches!(p.owner, Owner::Player(_)) {
            pieces.push(body(board, (id, p), false, Some(own(board, id, p))));
        } else if board.hidden().contains(id) {
            // a escondida nunca vai, nem a aliada
        } else if let Some(&shows_intents) = board.allies().get(id) {
            let own = shows_intents.then(|| own(board, id, p));
            pieces.push(body(board, (id, p), true, own));
        } else {
            let v = viewer(board, (map, ground), (id, p));
            let mut own_eye: Option<Eye> = None;
            let seen = party.iter().zip(eyes.iter_mut()).any(|(&w, eye)| {
                // os dois sentidos atrás de muros de altura cheia: não se veem, sem a conta dos raios
                let hidden = covers(eye, (&w, &v))
                    && covers(
                        own_eye.get_or_insert_with(|| sight.eye(v.eye_at())),
                        (&v, &w),
                    );
                !hidden && sight.sees_with_height(Some(ground), w, v)
            });
            if seen {
                pieces.push(body(board, (id, p), false, None));
            }
        }
    }
    (pieces, party)
}

/// A porta da ordem e da ação da peça passa ao número do mapa dos jogadores, que o `number` dá. Numa secreta que o grupo não
/// conhece, a peça aparece livre, sem a ação e sem ordem de andar: dizer que ela está numa porta já contaria a secreta. A de
/// parar fica, porque vale em qualquer fase.
fn door_numbers(own: &mut Own, clock: &Clock, number: impl Fn(usize) -> Option<usize>) {
    if let Some(time) = own.time.as_mut()
        && let Some(r) = time.running.as_mut()
        && let ActionKind::Door { wall, .. } = &mut r.action.kind
    {
        if let Some(n) = number(*wall) {
            *wall = n;
        } else {
            let (free, phase) = clock.without_action(time);
            *time = free;
            own.phase = Some(phase);
            let stops = |o: &Order| matches!(o, Order::GoAlong { path, .. } if path.is_empty());
            own.order = own.order.take().filter(stops);
        }
    }
    if let Some(Order::Use { wall, .. }) = own.order.as_mut() {
        match number(*wall) {
            Some(n) => *wall = n,
            None => own.order = None,
        }
    }
}

/// A vista da audiência no estado `board` (no mapa do Mestre, `map`), com a memória da vista anterior
/// `previous` (veja o módulo). Sem a vista anterior, a vista sai sem memória.
pub fn project(board: &Board, map: &Map, audience: Audience, previous: Option<&View>) -> View {
    project_with(board, map, audience, previous.into())
}

/// A [`project`] com o que se sabe de antes, que diz também se o chão vai na vista ([`Memory`]).
pub fn project_with(board: &Board, map: &Map, audience: Audience, memory: Memory<'_>) -> View {
    let previous = memory.view();
    let (players, origin) = board.doors().players_map(map);
    let states = board.doors().players_states(map);
    // só o objeto à vista tapa, e só a visão o conhece: o que mais sai do mapa (o chão, os muros da ordem que se esconde) sai do
    // mapa sem ele
    let (furnished, near) = visible(board, map, audience);
    let solid_map = match &furnished {
        Cow::Borrowed(_) => Cow::Borrowed(&players),
        Cow::Owned(m) => Cow::Owned(board.doors().players_map(m).0),
    };
    let (ground, sight) = (players.ground(), solid_map.sight_with(&states));
    let (mut pieces, party) = sighted_with(board, (map, &ground, &sight), audience, &|_| true);
    let clock = board.clock();
    let seen: BTreeSet<u32> = pieces.iter().map(|q| q.piece).collect();
    // a ordem que mira uma peça que o grupo não vê não vai: nem na narração, nem aqui. Nem a de caminho que cruza um muro
    // do mapa dele, que pode ser uma secreta; na peça de jogador fica só que ela tem ordem, para o dono poder pará-la
    let mut solid = None;
    // a porta do Mestre no mapa dos jogadores
    let number = |wall: usize| {
        let mut known = players.openings().iter().map(Opening::wall);
        known.find(|&w| origin.get(w).is_some_and(|from| from[..] == [wall]))
    };
    let faces = Faces::new(map, &players, &origin);
    for q in &mut pieces {
        let hold = board.climbers().get(q.piece).and_then(|c| c.hold);
        q.hold = hold.and_then(|h| faces.hold(h));
        let Some(own) = q.own.as_mut() else { continue };
        door_numbers(own, clock, number);
        let Some(order) = &own.order else { continue };
        let (line, speed) = match order {
            Order::Climb { route, speed } => {
                let solid = solid.get_or_insert_with(|| solid_walls(&players));
                let hides = passes_through(map, faces.runs(), solid, (q.pos, q.radius), route);
                let told = faces.order_out(route, hold).filter(|_| !hides);
                let speed = *speed;
                let parked = Order::GoAlong {
                    path: vec![q.pos],
                    speed,
                    jump: false,
                };
                let own_piece = matches!(own.owner, Owner::Player(_));
                own.order = match told {
                    Some(route) => Some(Order::Climb { route, speed }),
                    None => own_piece.then_some(parked),
                };
                continue;
            }
            Order::Approach { target, .. } | Order::Follow { target, .. } => {
                if !seen.contains(target) {
                    own.order = None;
                }
                continue;
            }
            Order::GoTo { dest, speed, .. } => (vec![q.pos, *dest], *speed),
            Order::GoAlong { path, speed, .. } | Order::Use { path, speed, .. } => {
                let line = std::iter::once(q.pos).chain(path.iter().copied());
                (line.collect(), *speed)
            }
        };
        if crosses(solid.get_or_insert_with(|| solid_walls(&players)), &line) {
            let own_piece = matches!(own.owner, Owner::Player(_));
            own.order = own_piece.then(|| Order::GoAlong {
                path: vec![q.pos],
                speed,
                jump: false,
            });
        }
    }
    let mut marks: Vec<LastSeen> = Vec::new();
    if let Some(prev) = previous {
        marks.extend(prev.marks.iter().filter(|m| !seen.contains(&m.piece)));
        // a peça do Mestre que estava à vista e saiu dela; a que sumiu do tabuleiro à vista não deixa marca, nem a
        // escondida sem marca
        marks.extend(
            prev.pieces
                .iter()
                .filter(|q| {
                    // do Mestre na vista anterior: só o corpo, ou o aliado com as intenções
                    q.own.as_ref().is_none_or(|o| o.owner == Owner::Master)
                        && !seen.contains(&q.piece)
                        && board.pieces().contains(q.piece)
                        && board.hidden().get(q.piece) != Some(&false)
                })
                .map(|q| LastSeen {
                    piece: q.piece,
                    pos: q.pos,
                    tick: prev.tick,
                    hold: q.hold,
                }),
        );
        marks.sort_by_key(|m| m.piece);
        marks.dedup_by_key(|m| m.piece);
    }
    let mut remembered: Vec<Option<&KnownDoor>> = previous
        .map(|p| p.doors.iter().map(Some).collect())
        .unwrap_or_default();
    let mut doors = Vec::new();
    let conditions = board.doors().players_conditions(map);
    // as abertas que alguém do grupo vê agora
    let mut open = Vec::new();
    for o in players.openings() {
        let wall = o.wall();
        let Some(w) = players.walls().get(wall) else {
            continue;
        };
        let ends = (w.a(), w.b());
        // a da vista anterior com as mesmas pontas, uma vez só cada
        let before = remembered
            .iter_mut()
            .find(|d| d.is_some_and(|d| d.ends == ends))
            .and_then(Option::take);
        let condition = conditions.iter().find(|c| c.0 == wall);
        let (state, wear) = if sees_gap_middle(&solid_map, &states, &party, wall) {
            let now = states.iter().find(|&&(i, _)| i == wall);
            let now = now.map_or(o.initial(), |&(_, s)| s);
            if now == DoorState::Open {
                open.push(wall);
            }
            (now, condition.map_or(Wear::Whole, |c| c.2.wear()))
        } else {
            before.map_or((o.initial(), Wear::Whole), |d| (d.state, d.wear))
        };
        doors.push(KnownDoor {
            wall,
            ends,
            state,
            wear,
            locked: condition.is_some_and(|c| c.2.told) && state == DoorState::Closed,
            key: condition.is_some_and(|c| c.2.make.key && at_hand(board, &furnished, c.1)),
        });
    }
    let place = (map, &*solid_map, &ground, &states[..]);
    for wall in doors_given_away(board, place, &pieces, &doors) {
        if let Some(d) = doors.iter_mut().find(|d| d.wall == wall) {
            d.state = DoorState::Open;
            d.locked = false;
        }
    }
    // o braço sem o chão fica direto aqui: o navegador só passa por ele, e o pacote dele sai sem a conta do chão
    let floor = match memory {
        Memory::Nothing => None,
        Memory::Floor | Memory::View(_) => floor_now(
            board,
            (map, &players, &solid_map, &ground),
            (&pieces, &doors, open),
            memory,
        ),
    };
    let before = previous.map_or(&[][..], |v| &v.objects);
    let objects = board.objects().known(map, (&sight, &party, &near), before);
    View {
        audience,
        tick: clock.tick(),
        mode: clock.mode(),
        pieces,
        doors,
        marks,
        floor,
        objects,
    }
}

/// As aberturas como a visão do chão as conta: aberta é só a porta aberta que um dos olhos `eyes` vê agora pelo meio do vão
/// ([`sees_gap_middle`]), com as outras contadas do mesmo jeito; toda outra é fechada. `open` são as candidatas, as abertas
/// que o grupo vê.
///
/// O estado delas está sempre na vista de agora. Assim o chão atrás de uma porta só chega com ela aberta na vista, e a porta
/// que se abriu ou se fechou sem ninguém ver não muda o que se aprende.
fn shown_open(players: &Map, eyes: &[FloorEye], mut open: Vec<usize>) -> Vec<(usize, DoorState)> {
    let eyes: Vec<Viewer> = eyes.iter().map(|e| e.viewer).collect();
    let openings = players.openings().iter();
    let mut states: Vec<(usize, DoorState)> =
        openings.map(|o| (o.wall(), DoorState::Closed)).collect();
    // uma porta aberta à vista pode deixar ver outra: repete até nenhuma entrar
    loop {
        let before = open.len();
        open.retain(|&wall| {
            let seen = sees_gap_middle(players, &states, &eyes, wall);
            if seen {
                states
                    .iter_mut()
                    .filter(|s| s.0 == wall)
                    .for_each(|s| s.1 = DoorState::Open);
            }
            !seen
        });
        if open.len() == before {
            return states;
        }
    }
}

/// As portas que a vista ainda dá como fechadas e que uma peça à vista entrega: mesmo com todas as outras abertas, ela ficaria
/// atrás de muros de altura cheia. Se podia ser vista por outra porta, nenhuma das duas sai daqui.
///
/// A resposta sai só do que a vista mostra: o lugar e o raio das peças, os olhos à vista e as portas. A altura da peça não
/// entra, porque a vista não a diz: na parede, onde ela muda o que se vê de cima, conta a que a vista dá. O estado verdadeiro só poupa trabalho: a porta de que a peça precisa está sempre aberta.
fn doors_given_away(
    board: &Board,
    (map, players, ground, states): (&Map, &Map, &Ground, &[(usize, DoorState)]),
    pieces: &[SeenPiece],
    doors: &[KnownDoor],
) -> Vec<usize> {
    let shut = |wall: usize| {
        let mut known = doors.iter();
        known.any(|d| d.wall == wall && d.state == DoorState::Closed)
    };
    let now_open = states.iter().filter(|s| s.1 == DoorState::Open);
    let mut news: Vec<usize> = now_open.map(|s| s.0).filter(|&w| shut(w)).collect();
    if news.is_empty() {
        return news;
    }
    let (mut eyes, mut met) = (Vec::new(), Vec::new());
    for q in pieces {
        let Some(p) = board.pieces().get(q.piece) else {
            continue;
        };
        let ours = is_eye(Audience::Players, board, q.piece, p);
        let mut body = *p;
        if q.own.is_none() && board.climbers().contains(q.piece) {
            body.height = q.height;
        }
        let v = viewer(board, (map, ground), (q.piece, &body));
        if ours { &mut eyes } else { &mut met }.push(v);
    }
    // a que só um aliado escondido vê não conta: a porta diria que ele está ali
    let sight = players.sight_with(states);
    met.retain(|&v| {
        let mut eyes = eyes.iter();
        eyes.any(|&w| sight.sees_with_height(Some(ground), w, v))
    });
    // as que ficam tapadas de todos os olhos com as aberturas nestes estados
    let covered = |states: &[(usize, DoorState)], met: &[Viewer]| -> Vec<Viewer> {
        let sight = players.sight_with(states);
        let mut from: Vec<(Viewer, Eye)> =
            eyes.iter().map(|&w| (w, sight.eye(w.eye_at()))).collect();
        let hidden = |v: &Viewer| {
            let mut back = sight.eye(v.eye_at());
            from.iter_mut()
                .all(|(w, eye)| covers(eye, (w, v)) && covers(&mut back, (v, w)))
        };
        met.iter().copied().filter(hidden).collect()
    };
    let known: Vec<(usize, DoorState)> = doors.iter().map(|d| (d.wall, d.state)).collect();
    let met = covered(&known, &met);
    news.retain(|&wall| {
        let others = doors.iter().map(|d| match d.wall == wall {
            true => (d.wall, DoorState::Closed),
            false => (d.wall, DoorState::Open),
        });
        !met.is_empty() && !covered(&others.collect::<Vec<_>>(), &met).is_empty()
    });
    news
}

/// O chão visto de agora: o de antes, com o que as peças à vista ensinam. `None` se a vista anterior não o leva.
fn floor_now(
    board: &Board,
    (map, players, solid, ground): (&Map, &Map, &Map, &Ground),
    (pieces, doors, open): (&[SeenPiece], &[KnownDoor], Vec<usize>),
    memory: Memory<'_>,
) -> Option<SeenFloor> {
    let previous = memory.view();
    let mut floor = match previous {
        Some(v) => v.floor.clone()?,
        None => SeenFloor::new(players),
    };
    let (eyes, others) = floor_eyes(board, (map, ground), pieces, previous);
    let tick = board.clock().tick();
    let glance = Glance {
        players,
        ground,
        sight: &solid.sight_with(&shown_open(solid, &eyes, open)),
        eyes: &eyes,
        others: &others,
        doors: previous.is_none_or(|p| p.doors != doors),
        tick: previous.is_none_or(|p| p.tick != tick),
    };
    floor.learn(&glance, FLOOR_WORK, (FLOOR_BYTES, FLOOR_BYTES_MAX));
    Some(floor)
}

/// Quem ensina o chão ao grupo: os olhos dele à vista, com quem se mexeu desde a vista anterior, e as outras peças à
/// vista, com as desmaiadas do grupo, só pelo chão embaixo delas. O aliado escondido não está em nenhuma das duas listas.
fn floor_eyes(
    board: &Board,
    (map, ground): (&Map, &Ground),
    pieces: &[SeenPiece],
    previous: Option<&View>,
) -> (Vec<FloorEye>, Vec<(Point, i32)>) {
    let (mut eyes, mut others) = (Vec::new(), Vec::new());
    for q in pieces {
        let Some(p) = board.pieces().get(q.piece) else {
            continue;
        };
        if !is_eye(Audience::Players, board, q.piece, p) {
            // quem está na parede ou no teto não mostra o chão de baixo
            if q.hold.is_none() {
                others.push((q.pos, q.radius));
            }
            continue;
        }
        let stood = previous.and_then(|v| {
            let i = v.pieces.binary_search_by_key(&q.piece, |b| b.piece).ok()?;
            let b = v.pieces.get(i)?;
            // a peça do Mestre que já estava à vista e virou aliada começa a ver agora, e a que acordou, de novo
            let ours = b.ally || matches!(&b.own, Some(o) if matches!(o.owner, Owner::Player(_)));
            let was_eye = ours && !b.vitals.faint;
            let was = (b.pos, b.standing, b.height, b.hold);
            Some(was_eye && was == (q.pos, q.standing, q.height, q.hold))
        });
        eyes.push(FloorEye {
            viewer: Viewer {
                // o corpo inteiro, também no enxame: é o chão debaixo dele que conta
                radius: p.radius,
                ..viewer(board, (map, ground), (q.piece, p))
            },
            moved: stood != Some(true),
        });
    }
    (eyes, others)
}

/// A peça mostra as intenções ao grupo, mas a ordem que ela tem não vai na vista dele: usar uma secreta que ele não conhece,
/// cruzar um muro dele, ou mirar uma peça que ele não vê.
pub(crate) fn hides_order(board: &Board, map: &Map, piece: u32) -> bool {
    let view = project(board, map, Audience::Players, None);
    let own = view.pieces.iter().find(|q| q.piece == piece);
    let own = own.and_then(|q| q.own.as_ref());
    board.orders().contains(piece) && own.is_some_and(|o| o.order.is_none())
}

/// Os muros do mapa dos jogadores `players`, sem as portas e as janelas dele. A secreta que o grupo não conhece é um deles.
pub fn solid_walls(players: &Map) -> Vec<Wall> {
    let mut walls = players.walls().to_vec();
    let mut open: Vec<usize> = players.openings().iter().map(|o| o.wall()).collect();
    open.sort_unstable();
    let mut at = 0;
    walls.retain(|_| {
        at += 1;
        open.binary_search(&(at - 1)).is_err()
    });
    walls
}

/// Se a ordem por trechos, da peça que está em `at`, passa no chão ou no teto por um dos muros `walls`, que pode ser uma secreta. No teto,
/// por cima do muro que não chega até ele passa qualquer um.
fn passes_through(
    map: &Map,
    runs: &Runs<'_>,
    walls: &[Wall],
    (mut at, radius): (Point, i32),
    route: &[Way],
) -> bool {
    for way in route {
        let points = match way {
            Way::Floor(points) | Way::Ceiling(points) => points,
            Way::Wall { wall, face, points } => {
                // o fim do trecho pode ficar em outro muro da mesma parede. Além dela, a peça não passa dali
                let end = runs.get(*wall).and_then(|(run, part)| {
                    let shift = part.shift;
                    let along = shift.at(points.last()?.0);
                    foot(&run.axis, shift.face(*face), along, radius)
                });
                let Some(end) = end else {
                    return false;
                };
                at = end;
                continue;
            }
        };
        let line: Vec<Point> = std::iter::once(at).chain(points.iter().copied()).collect();
        let full = |w: &Wall| {
            let top = w.heights().map_or(i32::MAX, |h| h.1);
            map.ceiling_at(at).is_none_or(|z| top >= z)
        };
        let hit = match way {
            Way::Ceiling(_) => {
                let walls: Vec<Wall> = walls.iter().copied().filter(full).collect();
                crosses(&walls, &line)
            }
            _ => crosses(walls, &line),
        };
        if hit {
            return true;
        }
        at = line.last().copied().unwrap_or(at);
    }
    false
}

/// Se a linha `line`, da largura da menor peça (1 cm de raio), cruza ou encosta num dos muros `walls`.
pub fn crosses(walls: &[Wall], line: &[Point]) -> bool {
    // o retângulo da linha contra o do muro: quase todo muro fica longe, e a conta exata custa mais. Primeiro a linha
    // inteira, porque o mapa pode ter 100 mil muros
    let near = |line: &[Point]| {
        let span = |axis: fn(Point) -> i32| {
            let all = line.iter().map(|&q| axis(q));
            (all.clone().min().unwrap_or(0), all.max().unwrap_or(0))
        };
        let (x, y) = (span(Point::x), span(Point::y));
        move |w: &Wall| {
            let gap = w.thickness() / 2 + 2;
            let meets = |(low, high): (i32, i32), a: i32, b: i32| {
                low - gap <= a.max(b) && a.min(b) <= high + gap
            };
            meets(x, w.a().x(), w.b().x()) && meets(y, w.a().y(), w.b().y())
        }
    };
    let whole = near(line);
    let close: Vec<Wall> = walls.iter().copied().filter(|w| whole(w)).collect();
    line.windows(2).any(|leg| {
        let near_leg = near(leg);
        close
            .iter()
            .any(|w| near_leg(w) && check_path(1, leg, std::slice::from_ref(w), &[], &[]).is_err())
    })
}

/// As peças que a audiência vê agora: as da vista sem memória (as peças vistas não dependem da vista anterior). O
/// `validate` do jogador lê só estas, para a recusa nunca dizer o que o grupo não vê (ADR 0018, item 11).
pub fn seen(board: &Board, map: &Map, audience: Audience) -> BTreeSet<u32> {
    seen_now(board, map, audience).pieces
}

/// As peças de `ids` que a audiência vê agora: o [`seen`] que só olha essas, para a conferência do alvo que sai da
/// vista (ADR 0018, item 11) não pagar a vista inteira.
pub(crate) fn seen_among(
    board: &Board,
    map: &Map,
    audience: Audience,
    ids: &BTreeSet<u32>,
) -> BTreeSet<u32> {
    let map = &*visible(board, map, audience).0;
    let (players, _) = board.doors().players_map(map);
    let states = board.doors().players_states(map);
    let (ground, sight) = (players.ground(), players.sight_with(&states));
    let only = |id| ids.contains(&id);
    let (pieces, _) = sighted_with(board, (map, &ground, &sight), audience, &only);
    pieces.iter().map(|q| q.piece).collect()
}

/// O que a audiência vê agora, sem memória: as peças e as aberturas.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Seen {
    /// As peças vistas (as de [`seen`]).
    pub pieces: BTreeSet<u32>,
    /// As aberturas com o meio do vão à vista ([`sees_gap_middle`]), nos números dos muros de `map`.
    pub doors: BTreeSet<usize>,
    /// Os objetos à vista, pelo número do motor.
    pub objects: BTreeSet<u32>,
}

/// As peças e as aberturas que a audiência vê agora. O `validate` do jogador lê só isto: a porta fechada que o
/// grupo não vê não recusa a rota, ela a corta (ADR 0018, item 11).
pub fn seen_now(board: &Board, map: &Map, audience: Audience) -> Seen {
    let (map, objects) = visible(board, map, audience);
    let map = &*map;
    let (players, origin) = board.doors().players_map(map);
    let states = board.doors().players_states(map);
    let (ground, sight) = (players.ground(), players.sight_with(&states));
    let (pieces, party) = sighted_with(board, (map, &ground, &sight), audience, &|_| true);
    let doors = players
        .openings()
        .iter()
        .filter(|o| sees_gap_middle(&players, &states, &party, o.wall()))
        .filter_map(|o| match origin.get(o.wall())?.as_slice() {
            [w] => Some(*w),
            _ => None,
        })
        .collect();
    Seen {
        pieces: pieces.iter().map(|q| q.piece).collect(),
        doors,
        objects,
    }
}

/// Um olho da audiência vê agora o chão no ponto `at`. O tabuleiro é o da vista, sobre o mapa dos jogadores `players`.
pub(super) fn sees_floor(board: &Board, players: &Map, audience: Audience, at: Point) -> bool {
    let ground = players.ground();
    let sight: Sight = players.sight_with(&board.doors().players_states(players));
    let z = ground.surface_ceil(at);
    let mut eyes = board.pieces().iter();
    eyes.any(|(&id, p)| {
        let v = viewer(board, (players, &ground), (id, p));
        let (from, eye) = v.eye(Some(&ground));
        is_eye(audience, board, id, p) && sight.clear_with_height(Some(&ground), from, eye, at, z)
    })
}

fn len32(n: usize) -> u32 {
    u32::try_from(n).unwrap_or(u32::MAX)
}

fn point(c: &mut Canonical, p: Point) {
    c.i32(p.x()).i32(p.y());
}

impl SeenHold {
    /// 1 na parede, com as pontas, a altura e a direção; 2 no teto, com a altura.
    fn write(&self, c: &mut Canonical) {
        match self {
            Self::Wall { ends, z, look } => {
                let (dx, dy) = look.components();
                c.u8(1);
                point(c, ends.0);
                point(c, ends.1);
                c.i32(*z).i32(dx).i32(dy);
            }
            Self::Ceiling { z } => {
                c.u8(2).i32(*z);
            }
        }
    }
}

impl SeenVitals {
    /// Os sinais somados ao `u8` de pé da peça: 4 com a Vida, 8 desmaiada, 16 com condição.
    fn bits(&self) -> u8 {
        4 * u8::from(self.hp.is_some())
            + 8 * u8::from(self.faint)
            + 16 * u8::from(!self.conditions.is_empty())
    }

    /// O que os sinais dizem que há; sem nenhum, nada.
    fn write(&self, c: &mut Canonical) {
        if let Some(hp) = self.hp {
            for n in super::vitals::numbers(hp) {
                c.i32(n);
            }
        }
        if !self.conditions.is_empty() {
            c.u32(len32(self.conditions.len()));
            for id in &self.conditions {
                c.u32(len32(id.len()));
                for b in id.bytes() {
                    c.u8(b);
                }
            }
        }
    }
}

impl View {
    /// Os bytes canônicos da vista, que o hash lê: a versão (`u8`), a audiência (`u8`, 0 jogadores), o Tick
    /// (`u32`), o modo (`u8`, 0 P/G/R, 1 simplificado) e as três listas, cada uma com a contagem (`u32`) na frente.
    /// - A peça: o número (`u32`), x e y, a direção (dx, dy), o raio e a altura (`i32`), o lado (`u32`), de pé (`u8`, e
    ///   mais 2 no enxame, 4 com a Vida, 8 desmaiada e 16 com condição à vista) e o apoio (`u8`, 0 bípede, 1 quadrúpede, 2 outro) e se tem os campos do dono (`u8`). Com eles, segue o dono
    ///   (`u8` 0 o Mestre, ou 1 e o membro em `u32`), no enxame o raio do indivíduo (`i32`), o alcance e os três passos (`i32`) e a fase (`u8`: 0 fora do relógio, 1 Preparo, 2 Golpe, com o
    ///   índice do golpe em `u32` logo depois, 3 Recuperação, 4 livre, 5 dívida, 6 Recuperação da queda, 7 fora da
    ///   luta), o tempo (`u8` 0 fora do relógio, ou 1 e os bytes do [`PieceClock::write`]) e a ordem (`u8` 0 sem
    ///   ordem, ou 1 e os bytes da ordem no hash do estado).
    /// - No fim da peça, com a Vida, a máxima, o não letal, o letal e o agravado (`i32`); com condição, a contagem (`u32`) e, de cada
    ///   uma, o tamanho do `id` (`u32`) e os bytes dele.
    /// - A porta: o muro (`u32`), as pontas (x e y de cada uma, `i32`) e o estado (`u8`, 0 aberta, 1 fechada, 2 e 3 as
    ///   danificadas, 4 quebrada; mais 8 na que o grupo tem por trancada, e mais 16 com a chave à vista).
    /// - A marca: a peça (`u32`), x e y (`i32`) e o Tick (`u32`).
    /// - Na peça fora do chão, mais 32 no `u8` de pé, e o apoio no fim dela (`u8` 1 na parede, com as pontas, a altura e a direção em
    ///   `i32`; 2 no teto, com a altura). Na que diz como escala, mais 2 no `u8` dos campos do dono, e os três passos (`i32`) e se vai
    ///   ao teto (`u8`) no fim deles.
    ///
    /// Com o chão visto, seguem um `u8` 1 e os bytes dele. Com objetos, um `u8` 2, a contagem (`u32`) e cada um
    /// (o tipo, os sinais, a altura e os pontos). Com marca de quem estava fora do chão, um `u8` 3, a contagem (`u32`) e, de cada uma, a
    /// peça (`u32`) e o apoio. Sem nenhum, nada: a vista de antes tem os bytes de antes.
    pub fn write(&self, c: &mut Canonical) {
        c.u8(VIEW_VERSION);
        c.u8(match self.audience {
            Audience::Players => 0,
        });
        c.u32(self.tick)
            .u8(match self.mode {
                Mode::Pgr => 0,
                Mode::Simplified => 1,
            })
            .u32(len32(self.pieces.len()));
        for q in &self.pieces {
            let (dx, dy) = q.facing.components();
            c.u32(q.piece);
            point(c, q.pos);
            c.i32(dx)
                .i32(dy)
                .i32(q.radius)
                .i32(q.height)
                .u32(q.side)
                .u8(u8::from(q.standing)
                    + 2 * u8::from(q.swarm)
                    + q.vitals.bits()
                    + 32 * u8::from(q.hold.is_some()))
                .u8(match q.support {
                    Support::Biped => 0,
                    Support::Quadruped => 1,
                    Support::Other => 2,
                })
                .u8(u8::from(q.ally))
                .u8(match &q.own {
                    None => 0,
                    Some(o) => 1 + 2 * u8::from(o.climbing.is_some()),
                });
            if let Some(o) = &q.own {
                match o.owner {
                    Owner::Master => c.u8(0),
                    Owner::Player(m) => c.u8(1).u32(m),
                };
                if let Some(r) = o.passes {
                    c.i32(r);
                }
                c.i32(o.reach)
                    .i32(o.pace.movement_cm)
                    .i32(o.pace.dash_cm)
                    .i32(o.pace.run_cm);
                match o.phase {
                    None => c.u8(0),
                    Some(TimingPhase::Windup) => c.u8(1),
                    Some(TimingPhase::Blow(n)) => c.u8(2).u32(n),
                    Some(TimingPhase::Recovery) => c.u8(3),
                    Some(TimingPhase::Idle) => c.u8(4),
                    Some(TimingPhase::Debt) => c.u8(5),
                    Some(TimingPhase::FallRest) => c.u8(6),
                    Some(TimingPhase::OutOfCombat) => c.u8(7),
                };
                match &o.time {
                    None => {
                        c.u8(0);
                    }
                    Some(t) => {
                        c.u8(1);
                        t.write(c);
                    }
                }
                match &o.order {
                    None => {
                        c.u8(0);
                    }
                    Some(order) => {
                        c.u8(1);
                        write_order(order, c);
                    }
                }
                if let Some(k) = o.climbing {
                    c.i32(k.pace.movement_cm)
                        .i32(k.pace.dash_cm)
                        .i32(k.pace.run_cm)
                        .u8(u8::from(k.ceiling));
                }
            }
            q.vitals.write(c);
            if let Some(h) = &q.hold {
                h.write(c);
            }
        }
        c.u32(len32(self.doors.len()));
        for d in &self.doors {
            c.u32(len32(d.wall));
            point(c, d.ends.0);
            point(c, d.ends.1);
            let state = match (d.wear, d.state) {
                (Wear::Whole, DoorState::Open) => 0,
                (Wear::Whole, DoorState::Closed) => 1,
                (Wear::Damaged, DoorState::Open) => 2,
                (Wear::Damaged, DoorState::Closed) => 3,
                (Wear::Broken, _) => 4,
            };
            c.u8(state + 8 * u8::from(d.locked) + 16 * u8::from(d.key));
        }
        c.u32(len32(self.marks.len()));
        for m in &self.marks {
            c.u32(m.piece);
            point(c, m.pos);
            c.u32(m.tick);
        }
        if let Some(floor) = &self.floor {
            c.u8(1);
            floor.write(c);
        }
        if !self.objects.is_empty() {
            c.u8(2).u32(len32(self.objects.len()));
            for k in &self.objects {
                k.write(c);
            }
        }
        let up = self.marks.iter().filter_map(|m| Some((m.piece, m.hold?)));
        let up: Vec<(u32, SeenHold)> = up.collect();
        if !up.is_empty() {
            c.u8(3).u32(len32(up.len()));
            for (piece, hold) in up {
                c.u32(piece);
                hold.write(c);
            }
        }
        if let Some(floor) = &self.floor {
            floor.write_ceilings(c);
        }
    }

    /// O XXH64 dos bytes canônicos ([`View::write`]).
    pub fn hash(&self) -> u64 {
        let mut c = Canonical::new();
        self.write(&mut c);
        c.hash()
    }
}
