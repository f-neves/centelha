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

use crate::GridError;
use crate::board::{BoardError, flag, len_max};
use crate::codec::{Reader, Writer};
use crate::geometry::{Point, RADIUS_MAX, REACH_MAX, dist2_point_segment};
use crate::ground::Support;
use crate::hash::Canonical;
use crate::map::{DoorState, Map, Opener, Opening};
use crate::sight::{Sight, Viewer};
use crate::timing::{DOOR_SLAM_TIMING, DOOR_TIMING, Timing};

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
    /// Passar pela janela aberta. Não muda a abertura: quem anda é a peça, e o [`Doors::apply`] a recusa.
    Pass,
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
    /// Está fechada, e não dá para passar.
    Shut,
    /// O peitoril é alto: passar por ali é Escalar.
    TooHigh,
    /// A peça não cabe no vão.
    TooNarrow,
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
            Self::Shut => "está fechada",
            Self::TooHigh => "é alta demais: passar por ela é Escalar",
            Self::TooNarrow => "a peça não cabe nela",
        }
    }
}

/// O que uma peça faz com uma porta ou uma janela na luta, gastando Ticks (regra do autor, 24/12/2026; a janela, 27/12/2026): abrir e fechar levam um Tick de
/// Preparo, que se interrompe, e o Tick da Ação; fechar depressa é só o Tick da Ação, e faz barulho. Passar pela janela
/// aberta leva o tempo de abrir (27/12/2026).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DoorUse {
    /// Abrir.
    Open,
    /// Fechar sem barulho.
    Close,
    /// Fechar depressa.
    Slam,
    /// Passar pela janela aberta ([`crate::board`]): a porta não muda, quem anda é a peça.
    Pass,
}

impl DoorUse {
    /// O estado a que leva a porta. `None` em quem passa, que não a muda.
    pub fn state(self) -> Option<DoorState> {
        match self {
            Self::Open => Some(DoorState::Open),
            Self::Close | Self::Slam => Some(DoorState::Closed),
            Self::Pass => None,
        }
    }

    /// O estado em que não há o que fazer: a porta já como a peça a queria, e a janela fechada para quem quer passar.
    pub(crate) fn moot_when(self) -> DoorState {
        self.state().unwrap_or(DoorState::Closed)
    }

    /// A queda com Recuperação no Tick da Ação ainda a interrompe: a porta muda com a peça caída, mas quem passa pela janela é
    /// o corpo, e ele fica do lado em que estava (regra do autor, 27/12/2026).
    /// O `apply` também a segue: em `doors_after` (`board/intent.rs`), quem age só cai se passou (`passed`).
    pub(crate) fn ends_with_a_fall(self) -> bool {
        self == Self::Pass
    }

    /// A régua: `[1, 1, 0]`, ou `[0, 1, 0]` ao fechar depressa. Não há Recuperação.
    pub fn timing(self) -> Timing {
        match self {
            Self::Open | Self::Close | Self::Pass => DOOR_TIMING,
            Self::Slam => DOOR_SLAM_TIMING,
        }
    }

    /// O byte no hash e no instantâneo.
    pub(crate) fn byte(self) -> u8 {
        match self {
            Self::Open => 0,
            Self::Close => 1,
            Self::Slam => 2,
            Self::Pass => 3,
        }
    }

    pub(crate) fn from_byte(b: u8) -> Option<Self> {
        [Self::Open, Self::Close, Self::Slam, Self::Pass]
            .get(usize::from(b))
            .copied()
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

    /// Os estados para saber o que o grupo vê: a secreta que ele não conhece conta como o muro que é para ele, mesmo aberta.
    /// Senão, o que ele visse através dela a contaria.
    pub(crate) fn states_for_group(&self, map: &Map) -> Vec<(usize, DoorState)> {
        let state = |d: &DoorNow| match self.unknown(map, d.wall) {
            true => DoorState::Closed,
            false => d.state,
        };
        self.doors.iter().map(|d| (d.wall, state(d))).collect()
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
                let seen = hidden && sees_opening(map, &self.states_for_group(map), watchers, wall);
                next.revealed |= seen;
                seen
            }
            DoorAction::Pass => return Err(DoorRefusal::NotAnOpening),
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

    /// Põe o estado da abertura do muro `wall` e, se `reveal`, a revelação, como um evento da mesa já validado os
    /// traz. Devolve `false` (e nada muda) se o muro não é abertura.
    pub(crate) fn set(&mut self, wall: usize, state: DoorState, reveal: bool) -> bool {
        let Ok(k) = self.doors.binary_search_by_key(&wall, |d| d.wall) else {
            return false;
        };
        self.doors.get_mut(k).is_some_and(|d| {
            d.state = state;
            d.revealed |= reveal;
            true
        })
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

    /// Se o muro `wall` é uma porta secreta que os jogadores ainda não conhecem.
    pub(crate) fn unknown(&self, map: &Map, wall: usize) -> bool {
        let secret = |o: &Opening| o.wall() == wall && o.secret();
        map.openings().iter().any(secret) && !self.get(wall).is_some_and(|d| d.revealed)
    }

    /// O estado de agora das aberturas que o jogador conhece, nos índices do mapa dos jogadores
    /// ([`Doors::players_map`]): as aberturas daquele mapa, cada uma com o estado da porta do Mestre de onde veio.
    /// A secreta escondida é muro ali, e fica de fora sem deixar buraco: o resultado é o mesmo do mapa com a parede
    /// inteira no lugar dela, aberta ou fechada.
    pub fn players_states(&self, map: &Map) -> Vec<(usize, DoorState)> {
        let (players, origin) = self.players_map(map);
        players
            .openings()
            .iter()
            .filter_map(|o| match origin.get(o.wall())?.as_slice() {
                [from] => Some((o.wall(), self.get(*from)?.state)),
                _ => None,
            })
            .collect()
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
    sees_axis(map, states, watchers, wall, 1..AXIS_PARTS)
}

/// A porta vista de longe ("Porta vista de longe (19/12/2026)", na DECISOES, para a vista dos jogadores do ADR
/// 0018): alguma das peças `watchers` vê o meio do vão do muro `wall`, o ponto a 4/8 do eixo (arredondado para
/// baixo, o do meio dos 7 de [`sees_opening`]), com a altura: nas mesmas três alturas e com a mesma linha de visão
/// ([`Sight::clear_with_height`]), as aberturas nos estados `states` e o próprio trecho sem tapar. Muro que não
/// existe: `false`.
pub fn sees_gap_middle(
    map: &Map,
    states: &[(usize, DoorState)],
    watchers: &[Viewer],
    wall: usize,
) -> bool {
    sees_axis(
        map,
        states,
        watchers,
        wall,
        AXIS_PARTS / 2..AXIS_PARTS / 2 + 1,
    )
}

/// O teste de [`sees_opening`] nos pontos `parts` do eixo (em oitavos).
fn sees_axis(
    map: &Map,
    states: &[(usize, DoorState)],
    watchers: &[Viewer],
    wall: usize,
    parts: std::ops::Range<i64>,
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
    let points: Vec<Point> = parts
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

/// A altura do vão sem topo no mapa (leitura, para o [`reaches_opening`]): 2 m acima do piso do vão. O `mapa.json`
/// guarda da abertura só a base e o topo do muro dela (versão 3), sem altura própria da porta.
pub const OPENING_HEIGHT_CM: i32 = 200;

/// O produto de dois `u128` em 256 bits, como (alto, baixo).
fn mul_wide(a: u128, b: u128) -> (u128, u128) {
    const LOW: u128 = u64::MAX as u128;
    let (a0, a1, b0, b1) = (a & LOW, a >> 64, b & LOW, b >> 64);
    let (p00, p01, p10, p11) = (a0 * b0, a0 * b1, a1 * b0, a1 * b1);
    // cada parcela do meio tem menos de 2^64, e a soma das três cabe com folga
    let mid = (p00 >> 64) + (p01 & LOW) + (p10 & LOW);
    let low = (p00 & LOW) | ((mid & LOW) << 64);
    let high = p11 + (p01 >> 64) + (p10 >> 64) + (mid >> 64);
    (high, low)
}

/// O alcance de toque de uma peça para abrir ou fechar uma porta (resposta do autor, 23/12/2026): só o do corpo, sem a
/// arma. Para o bípede, 2/5 da altura de pé, arredondados; os outros apoios ficam com o alcance da peça, `reach`.
pub fn touch_reach(support: Support, height: i32, reach: i32) -> i32 {
    match support {
        Support::Biped => height.max(0).saturating_mul(2).saturating_add(2) / 5,
        Support::Quadruped | Support::Other => reach,
    }
}

/// Alcance para abrir porta ("Alcance para abrir porta (19/12/2026)", na DECISOES): a peça abre ou fecha a porta
/// do muro `wall` se a borda da base dela chega ao vão dentro do alcance de toque `reach` (cm), o mesmo do ataque
/// corpo a corpo de borda a borda, que cresce com o Tamanho. A altura conta como no ataque (CB4, o [`reaches`]
/// do `elevation`): a distância é `√(g² + v²)`, borda incluída.
///
/// - `g` é a folga no plano entre o círculo da base e o vão, o eixo do muro engordado pela metade da espessura.
/// - `v` é a folga entre a faixa do corpo, `[pé, pé + altura]` (o pé subido ao chão sob o centro, a altura com
///   piso de 1 cm), e a faixa do vão: do chão mais baixo ao longo do eixo (nas pontas e nos oitavos), ou da base
///   do muro, se for mais alta, até o topo do muro. Sem topo no mapa (o muro de altura cheia, ou só com base), o
///   vão sobe [`OPENING_HEIGHT_CM`] acima do piso: o que se alcança é o vão, e não o muro.
///
/// A conta é exata, em inteiros. Muro que não é abertura, ou que não existe: `false`. Raio ou alcance fora do
/// limite: o erro do [`Shape::within`](crate::geometry::Shape::within) (`BadRadius`, `BadReach`). Para o
/// `DoorActor::Player`, a porta secreta não revelada em `doors` dá a mesma resposta do muro comum (`false`, e os
/// mesmos erros), seja qual for a distância: a resposta não denuncia a porta, chamada antes ou depois do
/// [`Doors::apply`].
///
/// [`reaches`]: crate::elevation::reaches
pub fn reaches_opening(
    map: &Map,
    doors: &Doors,
    actor: DoorActor,
    piece: Viewer,
    reach: i32,
    wall: usize,
) -> Result<bool, GridError> {
    if !(0..=REACH_MAX).contains(&reach) {
        return Err(GridError::BadReach);
    }
    if !(0..=RADIUS_MAX).contains(&piece.radius) {
        return Err(GridError::BadRadius);
    }
    let Some(o) = map.openings().iter().find(|o| o.wall() == wall) else {
        return Ok(false);
    };
    // para o jogador, a secreta não revelada é muro: a mesma resposta do muro comum, em qualquer ordem de chamada
    let hidden = o.secret() && !doors.get(wall).is_some_and(|d| d.revealed);
    if actor == DoorActor::Player && hidden {
        return Ok(false);
    }
    let Some(w) = map.walls().get(wall).copied() else {
        return Ok(false);
    };
    let ground = map.ground();
    let g = (!ground.is_flat()).then_some(&ground);
    let surface = |q: Point| i64::from(g.map_or(0, |g| g.surface_ceil(q)));
    // a faixa do vão
    let (ax, ay) = (i64::from(w.a().x()), i64::from(w.a().y()));
    let (dx, dy) = (i64::from(w.b().x()) - ax, i64::from(w.b().y()) - ay);
    let low_ground = (0..=AXIS_PARTS)
        .filter_map(|k| {
            let x = i32::try_from(ax + (dx * k).div_euclid(AXIS_PARTS)).ok()?;
            let y = i32::try_from(ay + (dy * k).div_euclid(AXIS_PARTS)).ok()?;
            Point::new(x, y).ok()
        })
        .map(surface)
        .min()
        .unwrap_or(0);
    let (base, top) = w.heights().unwrap_or((i32::MIN, i32::MAX));
    let floor = low_ground.max(i64::from(base));
    // o topo do vão: o do muro, quando o mapa o dá; senão, a altura de porta padrão acima do piso
    let top = if top == i32::MAX {
        floor + i64::from(OPENING_HEIGHT_CM)
    } else {
        i64::from(top)
    };
    // a faixa do corpo
    let foot = i64::from(piece.foot).max(surface(piece.pos));
    let head = foot + i64::from(piece.height.max(1));
    let v = (floor - head).max(foot - top).max(0);
    let r = i128::from(reach);
    let v = i128::from(v);
    if v > r {
        return Ok(false);
    }
    // g ≤ √s, com s = r² − v². Em dobro, para a metade da espessura não arredondar: com R2 = 2·raio + espessura e
    // d² = N/D o quadrado da distância do centro ao eixo, 2d ≤ R2 + 2√s, que ao quadrado e vezes D dá
    // L ≤ K√s, com L = 4N − D(R2² + 4s) e K = 4·R2·D; com L positivo, de novo ao quadrado: L² ≤ K²s, em 256 bits.
    let s = r * r - v * v;
    let d2 = dist2_point_segment(piece.pos, w.a(), w.b());
    let (n, d) = (d2.num(), d2.den());
    let r2 = 2 * i128::from(piece.radius) + i128::from(w.thickness());
    let left = 4 * n - d * (r2 * r2 + 4 * s);
    if left <= 0 {
        return Ok(true);
    }
    let k = 4 * r2 * d;
    let (Ok(left), Ok(k), Ok(s)) = (u128::try_from(left), u128::try_from(k), u128::try_from(s))
    else {
        return Ok(false);
    };
    Ok(mul_wide(left, left) <= mul_wide(k * k, s))
}

#[cfg(test)]
mod tests {
    use super::mul_wide;

    #[test]
    fn the_wide_product() {
        let m = u128::MAX;
        assert_eq!(mul_wide(m, m), (m - 1, 1));
        assert_eq!(mul_wide(m, 1), (0, m));
        assert_eq!(mul_wide(1 << 64, 1 << 64), (1, 0));
        // (2^64 + 1)² = 2^128 + 2^65 + 1
        assert_eq!(mul_wide((1 << 64) + 1, (1 << 64) + 1), (1, (1 << 65) + 1));
        // o vai-um do meio: (2^127 + 2^63)·2 = 2^128 + 2^64
        assert_eq!(mul_wide((1 << 127) + (1 << 63), 2), (1, 1 << 64));
        // contra a conta em partes de 32 bits
        let mut x = 0x9e37_79b9_7f4a_7c15_u64;
        for _ in 0..1000 {
            let mut take = || {
                x ^= x << 13;
                x ^= x >> 7;
                x ^= x << 17;
                x
            };
            let a = (u128::from(take()) << 64) | u128::from(take());
            let b = (u128::from(take()) << 64) | u128::from(take());
            let limbs = |v: u128| [0, 32, 64, 96].map(|k| (v >> k) & 0xffff_ffff);
            let (la, lb) = (limbs(a), limbs(b));
            let mut out = [0_u128; 9];
            for i in 0..4 {
                for j in 0..4 {
                    out[i + j] += (la[i] * lb[j]) & 0xffff_ffff;
                    out[i + j + 1] += (la[i] * lb[j]) >> 32;
                }
            }
            for i in 0..8 {
                out[i + 1] += out[i] >> 32;
                out[i] &= 0xffff_ffff;
            }
            let low = out[0] | (out[1] << 32) | (out[2] << 64) | (out[3] << 96);
            let high = out[4] | (out[5] << 32) | (out[6] << 64) | (out[7] << 96);
            assert_eq!(mul_wide(a, b), (high, low));
        }
    }
}
