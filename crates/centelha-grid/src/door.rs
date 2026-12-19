//! A porta em jogo (CB12): abrir, fechar e revelar durante a partida.
//!
//! O mapa guarda as aberturas no estado inicial ([`Map::openings`]); o estado de cada uma na partida é da mesa,
//! e fica aqui ([`Doors`]): aberta ou fechada, e, na porta secreta, se já foi revelada aos jogadores. Os estados
//! vão ao caminho e à visão por [`Doors::states`] (`Map::path_walls_with`, `Map::sight_with`), e o mapa dos
//! jogadores sai por [`Doors::players_map`].
//!
//! Quem pode o quê:
//! - abrir e fechar: o Mestre e as peças dele (NPC) sempre; o jogador só na abertura com `quem_abre: todos`, e
//!   nunca na porta secreta que ele não conhece (para ele ali é um muro, e a recusa é a mesma do muro, na
//!   variante e na frase);
//! - revelar: só o Mestre.
//!
//! A porta secreta aberta à vista ("Porta secreta aberta à vista (19/12/2026)", na DECISOES): se ela se abre, pelo
//! Mestre ou por um NPC, enquanto alguma peça de jogador vê aquele trecho, fica revelada aos jogadores e vira
//! porta comum; aberta longe da vista, continua secreta. Fechar não revela. Fora disso, só o Mestre revela.
//!
//! **Ver o trecho** ([`sees_opening`]) é a visão que já existe ([`Sight::clear_with_height`]), no estado de antes
//! da abertura: a peça vê o trecho se do olho dela (no topo, com o pé subido ao chão exato, como em
//! [`Sight::sees_with_height`]) sai um raio livre a algum dos 21 pontos do trecho: 7 pontos no eixo da porta, a
//! 1/8, 2/8, ... 7/8 do comprimento (arredondados para baixo), cada um em 3 alturas: o pé da porta (o chão
//! naquele ponto ou a base dela, a maior), a altura do olho presa entre o pé e o topo, e o topo (na porta de
//! altura cheia, o topo é a própria altura do olho). A própria porta não tapa o raio (olha-se para ela); os
//! outros muros e o chão tapam como na visão, com as outras portas nos estados de antes. As pontas do eixo
//! ficam de fora, porque nelas a parede vizinha encosta e taparia sempre.

use crate::board::{BoardError, flag, len_max};
use crate::codec::{Reader, Writer};
use crate::geometry::Point;
use crate::hash::Canonical;
use crate::map::{DoorState, Map, Opener};
use crate::sight::{Sight, Viewer};

/// Os pontos do eixo olhados (os de dentro, de 1/8 a 7/8).
const AXIS_PARTS: i64 = 8;

/// Quem age na porta.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DoorActor {
    /// O Mestre.
    Master,
    /// Uma peça do Mestre (NPC).
    Npc,
    /// Um jogador.
    Player,
}

/// O que se faz na porta.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DoorAction {
    /// Abrir.
    Open,
    /// Fechar.
    Close,
    /// Revelar a porta secreta aos jogadores (só o Mestre).
    Reveal,
}

/// Por que a mesa recusou a ação na porta. A recusa não muda nada.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DoorRefusal {
    /// O muro dado não é uma abertura do mapa; para o jogador, também a porta secreta não revelada, que para ele
    /// é um muro (a mesma variante e a mesma frase, para a recusa não dizer que ali há porta).
    NotAnOpening,
    /// A abertura é do Mestre (`quem_abre: mestre`).
    MasterOpens,
    /// Já está aberta.
    AlreadyOpen,
    /// Já está fechada.
    AlreadyClosed,
    /// Só o Mestre revela.
    MasterReveals,
    /// Só a porta secreta se revela.
    NotSecret,
    /// Já foi revelada.
    AlreadyRevealed,
}

impl DoorRefusal {
    /// A frase para a tela.
    pub fn text(self) -> &'static str {
        match self {
            Self::NotAnOpening => "aqui não há porta nem janela",
            Self::MasterOpens => "só o Mestre abre esta",
            Self::AlreadyOpen => "já está aberta",
            Self::AlreadyClosed => "já está fechada",
            Self::MasterReveals => "só o Mestre revela",
            Self::NotSecret => "esta não é secreta",
            Self::AlreadyRevealed => "já foi revelada",
        }
    }
}

/// Uma abertura na partida.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DoorNow {
    /// O índice do muro em `Map::walls`.
    pub wall: usize,
    /// Aberta ou fechada.
    pub state: DoorState,
    /// Na porta secreta, se já foi revelada aos jogadores (na outra, sempre `false`).
    pub revealed: bool,
}

/// O estado das aberturas de um mapa na partida, na ordem de `Map::openings` (crescente pelo muro).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Doors {
    doors: Vec<DoorNow>,
}

impl Doors {
    /// As aberturas do mapa nos estados iniciais, nenhuma revelada.
    pub fn new(map: &Map) -> Self {
        Self {
            doors: map
                .openings()
                .iter()
                .map(|o| DoorNow {
                    wall: o.wall(),
                    state: o.initial(),
                    revealed: false,
                })
                .collect(),
        }
    }

    /// A abertura do muro dado, se há.
    pub fn get(&self, wall: usize) -> Option<DoorNow> {
        let k = self.doors.binary_search_by_key(&wall, |d| d.wall).ok()?;
        self.doors.get(k).copied()
    }

    /// Todas, na ordem.
    pub fn all(&self) -> &[DoorNow] {
        &self.doors
    }

    /// Os pares (muro, estado) para `Map::path_walls_with` e `Map::sight_with`.
    pub fn states(&self) -> Vec<(usize, DoorState)> {
        self.doors.iter().map(|d| (d.wall, d.state)).collect()
    }

    /// Aplica a ação de `actor` na abertura do muro `wall`. `watchers` são as peças de jogador no tabuleiro, para
    /// a porta secreta aberta à vista. Devolve se a ação revelou a porta aos jogadores. Se recusa, nada muda.
    pub fn apply(
        &mut self,
        map: &Map,
        actor: DoorActor,
        action: DoorAction,
        wall: usize,
        watchers: &[Viewer],
    ) -> Result<bool, DoorRefusal> {
        let k = self
            .doors
            .binary_search_by_key(&wall, |d| d.wall)
            .map_err(|_| DoorRefusal::NotAnOpening)?;
        let o = map
            .openings()
            .iter()
            .find(|o| o.wall() == wall)
            .ok_or(DoorRefusal::NotAnOpening)?;
        let now = self
            .doors
            .get(k)
            .copied()
            .ok_or(DoorRefusal::NotAnOpening)?;
        let hidden = o.secret() && !now.revealed;
        if actor == DoorActor::Player {
            if hidden {
                return Err(DoorRefusal::NotAnOpening);
            }
            if action != DoorAction::Reveal && o.opener() == Opener::Master {
                return Err(DoorRefusal::MasterOpens);
            }
        }
        let mut next = now;
        let revealed = match action {
            DoorAction::Reveal => {
                if actor != DoorActor::Master {
                    return Err(DoorRefusal::MasterReveals);
                }
                if !o.secret() {
                    return Err(DoorRefusal::NotSecret);
                }
                if now.revealed {
                    return Err(DoorRefusal::AlreadyRevealed);
                }
                next.revealed = true;
                true
            }
            DoorAction::Open => {
                if now.state == DoorState::Open {
                    return Err(DoorRefusal::AlreadyOpen);
                }
                next.state = DoorState::Open;
                // só a porta é secreta: o mapa recusa a janela secreta (`MapError::SecretOpening`)
                let seen = hidden && sees_opening(map, &self.states(), watchers, wall);
                next.revealed |= seen;
                seen
            }
            DoorAction::Close => {
                if now.state == DoorState::Closed {
                    return Err(DoorRefusal::AlreadyClosed);
                }
                next.state = DoorState::Closed;
                false
            }
        };
        if let Some(slot) = self.doors.get_mut(k) {
            *slot = next;
        }
        Ok(revealed)
    }

    /// O mapa dos jogadores com as portas secretas reveladas até aqui: cada uma vira porta comum, e as outras
    /// secretas continuam muro (`Map::for_players_with_origin`, com a lista de origem de cada muro).
    pub fn players_map(&self, map: &Map) -> (Map, Vec<Vec<usize>>) {
        let mut m = map.clone();
        for d in self.doors.iter().filter(|d| d.revealed) {
            m = m.reveal(d.wall);
        }
        m.for_players_with_origin()
    }

    /// As aberturas no instantâneo da mesa (ADR 0017, item 6): a contagem e, uma a uma, o muro, o estado (0
    /// aberta, 1 fechada) e a revelação.
    pub(crate) fn encode(&self, w: &mut Writer) {
        w.len(self.doors.len());
        for d in &self.doors {
            w.len(d.wall)
                .byte(match d.state {
                    DoorState::Open => 0,
                    DoorState::Closed => 1,
                })
                .byte(u8::from(d.revealed));
        }
    }

    /// Lê as aberturas do instantâneo, com os muros em ordem crescente. Que elas são as do mapa, quem confere é
    /// o `Board::read`.
    pub(crate) fn decode(r: &mut Reader<'_>) -> Result<Self, BoardError> {
        let n = len_max(r, 3, crate::map::MAX_OPENINGS)?;
        let mut doors: Vec<DoorNow> = Vec::new();
        for _ in 0..n {
            let wall = usize::try_from(r.u()?).map_err(|_| BoardError::Overflow)?;
            if doors.last().is_some_and(|d| d.wall >= wall) {
                return Err(BoardError::Order);
            }
            let state = match r.byte()? {
                0 => DoorState::Open,
                1 => DoorState::Closed,
                _ => return Err(BoardError::Invalid),
            };
            let revealed = flag(r)?;
            doors.push(DoorNow {
                wall,
                state,
                revealed,
            });
        }
        Ok(Self { doors })
    }

    /// Se estas aberturas são as do mapa: os mesmos muros, e revelada só a secreta.
    pub(crate) fn fits(&self, map: &Map) -> bool {
        self.doors.len() == map.openings().len()
            && self
                .doors
                .iter()
                .zip(map.openings())
                .all(|(d, o)| d.wall == o.wall() && (o.secret() || !d.revealed))
    }

    /// O estado das aberturas no hash: a contagem (`u32`) e, uma a uma em ordem, o muro (`u32`), o estado (`u8`,
    /// 0 aberta, 1 fechada) e a revelação (`u8`).
    pub fn write(&self, c: &mut Canonical) {
        c.u32(u32::try_from(self.doors.len()).unwrap_or(u32::MAX));
        for d in &self.doors {
            c.u32(u32::try_from(d.wall).unwrap_or(u32::MAX))
                .u8(match d.state {
                    DoorState::Open => 0,
                    DoorState::Closed => 1,
                })
                .u8(u8::from(d.revealed));
        }
    }
}

/// Se alguma das peças `watchers` vê o trecho do muro `wall`, com as aberturas nos estados `states` e o próprio
/// trecho sem tapar (veja o módulo). Muro que não existe: `false`.
pub fn sees_opening(
    map: &Map,
    states: &[(usize, DoorState)],
    watchers: &[Viewer],
    wall: usize,
) -> bool {
    let Some(w) = map.walls().get(wall).copied() else {
        return false;
    };
    if watchers.is_empty() {
        return false;
    }
    let mut look = states.to_vec();
    look.push((wall, DoorState::Open));
    let sight: Sight = map.sight_with(&look);
    let ground = map.ground();
    let g = (!ground.is_flat()).then_some(&ground);
    let (ax, ay) = (i64::from(w.a().x()), i64::from(w.a().y()));
    let (dx, dy) = (i64::from(w.b().x()) - ax, i64::from(w.b().y()) - ay);
    let points: Vec<Point> = (1..AXIS_PARTS)
        .filter_map(|k| {
            let x = ax + (dx * k).div_euclid(AXIS_PARTS);
            let y = ay + (dy * k).div_euclid(AXIS_PARTS);
            Point::new(i32::try_from(x).ok()?, i32::try_from(y).ok()?).ok()
        })
        .collect();
    let (base, top) = w.heights().unwrap_or((i32::MIN, i32::MAX));
    watchers.iter().any(|v| {
        let foot = g.map_or(v.foot, |g| v.foot.max(g.surface_ceil(v.pos)));
        let ez = foot.saturating_add(v.height);
        points.iter().any(|&q| {
            let floor = g.map_or(0, |g| g.surface_ceil(q)).max(base);
            let roof = if top == i32::MAX {
                ez.max(floor)
            } else {
                top.max(floor)
            };
            [floor, ez.clamp(floor, roof), roof]
                .iter()
                .any(|&z| sight.clear_with_height(g, v.pos, ez, q, z))
        })
    })
}
