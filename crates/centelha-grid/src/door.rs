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
use crate::map::{DoorMake, DoorState, Map, Material, Opener, Opening, Toughness};
use crate::sight::{Sight, Viewer};
use crate::stance::Stance;
use crate::timing::{DOOR_FORCE_TIMING, DOOR_SLAM_TIMING, DOOR_TIMING, Timing};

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
    /// Trancar com a chave que está na fechadura.
    Lock,
    /// Destrancar com a chave que está na fechadura.
    Unlock,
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
    /// Está trancada.
    Locked,
    /// Está quebrada: não abre, não fecha e não se tranca.
    Broken,
    /// Só a fechada se tranca.
    LockNeedsShut,
    /// A Absorção ou a Vida que o Mestre deu não serve.
    BadNumbers,
    /// O ajuste do Mestre, ou o gesto na tranca, não muda nada.
    Unchanged,
    /// Não há chave na fechadura.
    NoKey,
    /// A peça não está no Tick de Golpe de um ataque.
    NotTheBlow,
    /// A peça já deu os golpes deste Tick.
    BlowsSpent,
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
            Self::Locked => "está trancada",
            Self::Broken => "está quebrada",
            Self::LockNeedsShut => "está aberta: a tranca é da que está fechada",
            Self::BadNumbers => "a Absorção ou a Vida não serve",
            Self::Unchanged => "já está assim",
            Self::NoKey => "não há chave na fechadura",
            Self::NotTheBlow => "a peça não está no Tick do golpe",
            Self::BlowsSpent => "a peça já deu os golpes deste Tick",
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
    /// Trancar com a chave que está na fechadura (regra do autor, 28/12/2026).
    Lock,
    /// Destrancar com ela.
    Unlock,
    /// Forçar a fechadura sem a chave, para trancar ou destrancar: 10 Ticks de Preparo por tentativa, que se interrompe em
    /// qualquer um. A porta não muda: quem age rola, e o Mestre diz se cedeu.
    Force,
}

impl DoorUse {
    /// Todos, na ordem do byte e das palavras do formato.
    pub(crate) const ALL: [Self; 7] = [
        Self::Open,
        Self::Close,
        Self::Slam,
        Self::Pass,
        Self::Lock,
        Self::Unlock,
        Self::Force,
    ];

    /// O estado a que leva a porta. `None` em quem passa e em quem mexe na tranca, que não a abrem nem fecham.
    pub fn state(self) -> Option<DoorState> {
        match self {
            Self::Open => Some(DoorState::Open),
            Self::Close | Self::Slam => Some(DoorState::Closed),
            Self::Pass | Self::Lock | Self::Unlock | Self::Force => None,
        }
    }

    /// O estado em que não há o que fazer: a porta já como a peça a queria, a janela fechada para quem quer passar, e a porta
    /// aberta para quem quer mexer na tranca.
    pub(crate) fn moot_when(self) -> DoorState {
        match self {
            Self::Open | Self::Lock | Self::Unlock | Self::Force => DoorState::Open,
            Self::Close | Self::Slam | Self::Pass => DoorState::Closed,
        }
    }

    /// Usa a chave que está na fechadura.
    pub(crate) fn needs_key(self) -> bool {
        matches!(self, Self::Lock | Self::Unlock)
    }

    /// Mexe na tranca.
    pub(crate) fn is_at_lock(self) -> bool {
        self.needs_key() || self == Self::Force
    }

    /// A queda com Recuperação no Tick da Ação ainda a interrompe: a porta muda com a peça caída, mas quem passa pela janela é
    /// o corpo, e ele fica do lado em que estava (regra do autor, 27/12/2026).
    /// O `apply` também a segue: em `doors_after` (`board/intent.rs`), quem age só cai se passou (`passed`).
    pub(crate) fn ends_with_a_fall(self) -> bool {
        self == Self::Pass
    }

    /// A régua: `[1, 1, 0]`, `[0, 1, 0]` ao fechar depressa, ou `[10, 0, 0]` ao forçar a fechadura. Não há Recuperação.
    pub fn timing(self) -> Timing {
        match self {
            Self::Open | Self::Close | Self::Pass | Self::Lock | Self::Unlock => DOOR_TIMING,
            Self::Slam => DOOR_SLAM_TIMING,
            Self::Force => DOOR_FORCE_TIMING,
        }
    }

    /// O byte no hash e no instantâneo.
    pub(crate) fn byte(self) -> u8 {
        match self {
            Self::Open => 0,
            Self::Close => 1,
            Self::Slam => 2,
            Self::Pass => 3,
            Self::Lock => 4,
            Self::Unlock => 5,
            Self::Force => 6,
        }
    }

    pub(crate) fn from_byte(b: u8) -> Option<Self> {
        Self::ALL.get(usize::from(b)).copied()
    }
}

/// A classe da arma que golpeia a porta, pelo modo do golpe ([`crate::rules::DOOR_WEAPONS`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Weapon {
    /// O Corte de um machado.
    Axe,
    /// O Impacto de arma média, de haste ou pesada.
    Impact,
    /// As outras: lâmina, ponta, arma leve, punho, chute, e a arremessada com a mão.
    Other,
    /// O tiro de arco, besta, funda ou zarabatana.
    Projectile,
}

impl Weapon {
    /// Todas, na ordem das palavras do formato.
    pub const ALL: [Self; 4] = [Self::Axe, Self::Impact, Self::Other, Self::Projectile];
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

/// A Vida de uma porta ferida.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Hurt {
    /// A que resta: 0 é a porta quebrada.
    pub left: u32,
    /// A que ela tinha inteira quando se feriu. É dela que se conta, e não da tabela, que pode mudar depois.
    pub max: u32,
}

impl Hurt {
    /// Se os números servem: a que resta é menor que a inteira.
    pub(crate) fn is_valid(self) -> bool {
        self.left < self.max
    }
}

/// Como uma abertura está agora: o feitio e a Vida, se ferida.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Condition {
    /// O feitio de agora.
    pub make: DoorMake,
    /// `None` na porta inteira.
    pub hurt: Option<Hurt>,
    /// O grupo a tem por trancada: alguém dele tentou abri-la, ou viu trancarem. Fica como está enquanto ele não vê outra
    /// coisa, mesmo que ela já não esteja: apagar a marca contaria que alguém a destrancou longe dele.
    pub told: bool,
}

impl Condition {
    /// A que não abre, não fecha e não se tranca: a Vida acabou.
    pub fn broken(self) -> bool {
        self.hurt.is_some_and(|h| h.left == 0)
    }

    /// Se ela cabe no estado `state`: os números servem, a quebrada é aberta e a trancada é fechada.
    pub(crate) fn fits(self, state: DoorState) -> bool {
        self.hurt.is_none_or(Hurt::is_valid)
            && self.make.own.is_none_or(Toughness::is_valid)
            && !(self.broken() && state == DoorState::Closed)
            && !(self.make.locked && state == DoorState::Open)
    }

    /// Como quem a vê a conhece: sem número nenhum.
    pub fn wear(self) -> Wear {
        match self.hurt {
            None => Wear::Whole,
            Some(Hurt { left: 0, .. }) => Wear::Broken,
            Some(_) => Wear::Damaged,
        }
    }
}

/// O que se vê do estrago de uma porta (regra do autor, 28/12/2026): nunca quanto falta.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Wear {
    /// Inteira.
    Whole,
    /// Danificada.
    Damaged,
    /// Quebrada.
    Broken,
}

/// O estado das aberturas de um mapa na partida, na ordem de `Map::openings` (crescente pelo muro).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Doors {
    doors: Vec<DoorNow>,
    /// Só as que não estão como o mapa as fez, em ordem de muro.
    changed: Vec<(usize, Condition)>,
}

/// Os sinais da condição num byte ([`Doors::encode_changed`]).
fn signs(c: &Condition) -> u8 {
    u8::from(c.make.locked)
        | (u8::from(c.make.key) << 1)
        | (u8::from(c.make.own.is_some()) << 2)
        | (u8::from(c.hurt.is_some()) << 3)
        | (u8::from(c.told) << 4)
}

/// Os números da condição, na ordem dos sinais.
fn numbers(c: &Condition) -> impl Iterator<Item = u32> {
    let own = c.make.own.map(|t| [t.absorption, t.life]);
    let hurt = c.hurt.map(|h| [h.left, h.max]);
    own.into_iter().chain(hurt).flatten()
}

/// Como o mapa fez a abertura do muro `wall`.
fn made(map: &Map, wall: usize) -> Option<Condition> {
    let o = map.openings().iter().find(|o| o.wall() == wall)?;
    Some(Condition {
        make: o.make(),
        hurt: None,
        told: false,
    })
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
            changed: Vec::new(),
        }
    }

    /// Como a abertura do muro `wall` está: a condição guardada, ou a do mapa.
    pub fn condition(&self, map: &Map, wall: usize) -> Option<Condition> {
        let kept = self.changed.binary_search_by_key(&wall, |c| c.0);
        match kept.ok().and_then(|k| self.changed.get(k)) {
            Some(c) => Some(c.1),
            None => made(map, wall),
        }
    }

    /// Guarda a condição da abertura do muro `wall`. A que volta a ser a do mapa deixa de ser guardada, para cada estado ter
    /// uma escrita só.
    fn keep(&mut self, map: &Map, wall: usize, now: Condition) {
        let usual = made(map, wall) == Some(now);
        match (self.changed.binary_search_by_key(&wall, |c| c.0), usual) {
            (Ok(k), true) => {
                self.changed.remove(k);
            }
            (Ok(k), false) => {
                if let Some(c) = self.changed.get_mut(k) {
                    c.1 = now;
                }
            }
            (Err(_), true) => {}
            (Err(k), false) => self.changed.insert(k, (wall, now)),
        }
    }

    /// Se a do muro `wall` está quebrada. Não pede o mapa, que nunca a traz assim.
    pub(crate) fn broken(&self, wall: usize) -> bool {
        self.changed.iter().any(|c| c.0 == wall && c.1.broken())
    }

    /// Se a do muro `wall` está trancada.
    pub(crate) fn locked(&self, map: &Map, wall: usize) -> bool {
        self.condition(map, wall).is_some_and(|c| c.make.locked)
    }

    /// Se há alguma fora de como o mapa a fez, e o instantâneo precisa da versão que a guarda.
    pub(crate) fn any_changed(&self) -> bool {
        !self.changed.is_empty()
    }

    /// Põe a condição, o estado e, se `reveal`, a revelação da abertura do muro `wall`. Devolve `false` (e nada muda) se o
    /// muro não é abertura ou se a condição não cabe no estado.
    pub(crate) fn adjust(
        &mut self,
        map: &Map,
        wall: usize,
        (state, now, reveal): (DoorState, Condition, bool),
    ) -> bool {
        // a trancada que se quebra se destranca antes de abrir
        let hidden = now.told && self.unknown(map, wall) && !reveal;
        let fits = !hidden && now.fits(state) && self.set(map, wall, state, reveal);
        if fits {
            self.keep(map, wall, now);
        }
        fits
    }

    /// Marca a do muro `wall` como a vista a conhece: quem prevê só sabe se ela está inteira, danificada ou quebrada, se o
    /// grupo a tem por trancada e se vê a chave.
    pub(crate) fn as_known(
        &mut self,
        map: &Map,
        wall: usize,
        (wear, told, key): (Wear, bool, bool),
    ) {
        let hurt = match wear {
            Wear::Whole => None,
            Wear::Damaged => Some(Hurt { left: 1, max: 2 }),
            Wear::Broken => Some(Hurt { left: 0, max: 2 }),
        };
        if let Some(c) = self.condition(map, wall) {
            // que ela ainda está trancada, só o servidor sabe
            let make = DoorMake { key, ..c.make };
            self.keep(map, wall, Condition { make, hurt, told });
        }
    }

    /// O grupo passa a ter, ou deixa de ter, a do muro `wall` por trancada. `false` se o muro não é abertura, ou se é uma
    /// secreta que ele não conhece.
    pub(crate) fn tell(&mut self, map: &Map, wall: usize, told: bool) -> bool {
        let Some(c) = self.condition(map, wall) else {
            return false;
        };
        let fits = !(told && self.unknown(map, wall));
        if fits {
            self.keep(map, wall, Condition { told, ..c });
        }
        fits
    }

    /// Põe a tranca da fechada e o que o grupo sabe dela, como um evento do Tick os traz. `false`, e nada muda, se não cabe.
    pub(crate) fn turn_lock(
        &mut self,
        map: &Map,
        wall: usize,
        (locked, told): (bool, bool),
    ) -> bool {
        let (Some(d), Some(mut c)) = (self.get(wall), self.condition(map, wall)) else {
            return false;
        };
        c.make.locked = locked;
        c.told = told;
        let fits = c.fits(d.state) && !(told && self.unknown(map, wall));
        if fits {
            self.keep(map, wall, c);
        }
        fits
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
        let condition = self.condition(map, wall);
        let turns = !matches!(action, DoorAction::Reveal | DoorAction::Pass);
        if turns && condition.is_some_and(Condition::broken) {
            return Err(DoorRefusal::Broken);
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
                // o Mestre, pelo controle dele, abre a trancada, e ela se destranca
                if actor != DoorActor::Master && condition.is_some_and(|c| c.make.locked) {
                    return Err(DoorRefusal::Locked);
                }
                next.state = DoorState::Open;
                // só a porta é secreta: o mapa recusa a janela secreta (`MapError::SecretOpening`)
                let seen = hidden && sees_opening(map, &self.states_for_group(map), watchers, wall);
                next.revealed |= seen;
                seen
            }
            DoorAction::Pass => return Err(DoorRefusal::NotAnOpening),
            DoorAction::Lock | DoorAction::Unlock => {
                if now.state == DoorState::Open {
                    return Err(DoorRefusal::LockNeedsShut);
                }
                let mut c = condition.ok_or(DoorRefusal::NotAnOpening)?;
                if !c.make.key {
                    return Err(DoorRefusal::NoKey);
                }
                c.make.locked = action == DoorAction::Lock;
                self.keep(map, wall, c);
                return Ok(false);
            }
            DoorAction::Close => {
                if now.state == DoorState::Closed {
                    return Err(DoorRefusal::AlreadyClosed);
                }
                next.state = DoorState::Closed;
                false
            }
        };
        self.set(map, wall, next.state, next.revealed);
        Ok(revealed)
    }

    /// Põe o estado da abertura do muro `wall` e, se `reveal`, a revelação, como um evento da mesa já validado os
    /// traz. Devolve `false` (e nada muda) se o muro não é abertura.
    /// A trancada que se abre se destranca.
    pub(crate) fn set(&mut self, map: &Map, wall: usize, state: DoorState, reveal: bool) -> bool {
        let Ok(k) = self.doors.binary_search_by_key(&wall, |d| d.wall) else {
            return false;
        };
        if state == DoorState::Open
            && let Some(mut c) = self.condition(map, wall).filter(|c| c.make.locked)
        {
            c.make.locked = false;
            self.keep(map, wall, c);
        }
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
        Ok(Self {
            doors,
            changed: Vec::new(),
        })
    }

    /// As que não estão como o mapa as fez, na parte nova do instantâneo: a contagem e, uma a uma, o muro, o material, os
    /// sinais num byte (trancada 1, chave 2, números próprios 4, ferida 8, o grupo a tem por trancada 16), a Absorção e a Vida
    /// próprias, e a Vida que resta e a inteira. Cada par só com o sinal dele.
    pub(crate) fn encode_changed(&self, w: &mut Writer) {
        w.len(self.changed.len());
        for (wall, c) in &self.changed {
            w.len(*wall).byte(c.make.material.byte()).byte(signs(c));
            for n in numbers(c) {
                w.u(u64::from(n));
            }
        }
    }

    /// Lê o que o [`Doors::encode_changed`] escreveu. Recusa a lista fora de ordem, o sinal que não existe, a que não
    /// é destas portas e a que não cabe no estado dela. Que cada uma difere do mapa, quem confere é o [`Doors::fits`].
    pub(crate) fn decode_changed(&mut self, r: &mut Reader<'_>) -> Result<(), BoardError> {
        let n = len_max(r, 3, crate::map::MAX_OPENINGS)?;
        for _ in 0..n {
            let wall = usize::try_from(r.u()?).map_err(|_| BoardError::Overflow)?;
            if self.changed.last().is_some_and(|c| c.0 >= wall) {
                return Err(BoardError::Order);
            }
            let material = Material::from_index(usize::from(r.byte()?));
            let material = material.ok_or(BoardError::Invalid)?;
            let signs = r.byte()?;
            if signs > 31 {
                return Err(BoardError::Invalid);
            }
            let mut pair = |sign: u8| -> Result<Option<(u32, u32)>, BoardError> {
                Ok(if signs & sign == 0 {
                    None
                } else {
                    Some((r.u32()?, r.u32()?))
                })
            };
            let own = pair(4)?.map(|(absorption, life)| Toughness { absorption, life });
            let hurt = pair(8)?.map(|(left, max)| Hurt { left, max });
            let now = Condition {
                make: DoorMake {
                    material,
                    own,
                    locked: signs & 1 != 0,
                    key: signs & 2 != 0,
                },
                hurt,
                told: signs & 16 != 0,
            };
            if !self.get(wall).is_some_and(|d| now.fits(d.state)) {
                return Err(BoardError::Invalid);
            }
            self.changed.push((wall, now));
        }
        Ok(())
    }

    /// A parte nova no hash, como no instantâneo, com a contagem, o muro e os números em `u32`.
    pub(crate) fn write_changed(&self, c: &mut Canonical) {
        c.u32(u32::try_from(self.changed.len()).unwrap_or(u32::MAX));
        for (wall, now) in &self.changed {
            c.u32(u32::try_from(*wall).unwrap_or(u32::MAX))
                .u8(now.make.material.byte())
                .u8(signs(now));
            for n in numbers(now) {
                c.u32(n);
            }
        }
    }

    /// Se estas aberturas são as do mapa: os mesmos muros, revelada só a secreta, guardada só a que difere dele, e cada uma
    /// com a condição que cabe no estado (a que o mapa tranca e está aberta se destrancou, e isso se guarda).
    pub(crate) fn fits(&self, map: &Map) -> bool {
        self.doors.len() == map.openings().len()
            && self
                .doors
                .iter()
                .zip(map.openings())
                .all(|(d, o)| d.wall == o.wall() && (o.secret() || !d.revealed))
            && self.changed.iter().all(|c| made(map, c.0) != Some(c.1))
            && !self
                .changed
                .iter()
                .any(|c| c.1.told && self.unknown(map, c.0))
            && self.doors.iter().all(|d| {
                let now = self.condition(map, d.wall);
                now.is_some_and(|c| c.fits(d.state))
            })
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

    /// A condição de agora das aberturas que o jogador conhece, nos muros do mapa dele, como no [`Doors::players_states`],
    /// com o muro do Mestre no meio. Só as que têm algo que ele possa saber: o estrago, a tranca que ele conhece ou a chave.
    pub(crate) fn players_conditions(&self, map: &Map) -> Vec<(usize, usize, Condition)> {
        let tells = |c: &Condition| c.wear() != Wear::Whole || c.told || c.make.key;
        let made = map.openings().iter().any(|o| o.make().key);
        if !made && !self.changed.iter().any(|c| tells(&c.1)) {
            return Vec::new();
        }
        let (players, origin) = self.players_map(map);
        let from = |wall: usize| match origin.get(wall)?.as_slice() {
            [from] => Some((*from, self.condition(map, *from)?)),
            _ => None,
        };
        let openings = players.openings().iter();
        openings
            .filter_map(|o| {
                let (master, c) = from(o.wall())?;
                Some((o.wall(), master, c))
            })
            .filter(|w| tells(&w.2))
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
        let (eye, ez) = v.eye(g);
        points.iter().any(|&q| {
            let floor = g.map_or(0, |g| g.surface_ceil(q)).max(base);
            let roof = if top == i32::MAX {
                ez.max(floor)
            } else {
                top.max(floor)
            };
            [floor, ez.clamp(floor, roof), roof]
                .iter()
                .any(|&z| sight.clear_with_height(g, eye, ez, q, z))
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
///   piso de 1 cm), e a faixa do vão: do chão sob o centro da peça, ou da base do muro, se for mais alta, até o
///   topo do muro. O chão do vão e o do outro lado não contam: a porta fechada os esconde, e a recusa os contaria.
///   A porta no alto de um desnível, que quem está embaixo não deve alcançar, leva a base no mapa. Sem topo no mapa (o muro de altura cheia, ou só com base), o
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
    // a faixa do vão, com o piso de quem abre
    let own_ground = surface(piece.pos);
    let (base, top) = w.heights().unwrap_or((i32::MIN, i32::MAX));
    let floor = own_ground.max(i64::from(base));
    // o topo do vão: o do muro, quando o mapa o dá; senão, a altura de porta padrão acima do piso
    let top = if top == i32::MAX {
        floor + i64::from(OPENING_HEIGHT_CM)
    } else {
        i64::from(top)
    };
    Ok(reaches_face(piece, own_ground, reach, (&w, floor, top)))
}

/// Se o corpo da peça, com o chão `own_ground` embaixo dela, chega com o alcance `reach` ao retângulo em pé sobre o muro `w`, do
/// piso `floor` ao topo `top`: a conta da [`reaches_opening`], que serve também ao lado de um objeto.
pub(crate) fn reaches_face(
    piece: Viewer,
    own_ground: i64,
    reach: i32,
    (w, floor, top): (&crate::path::Wall, i64, i64),
) -> bool {
    // a faixa do corpo
    let (foot, head) = piece.span(None);
    let (foot, head) = match piece.stance {
        Stance::Upright => {
            let foot = i64::from(foot).max(own_ground);
            (foot, foot + i64::from(piece.height.max(1)))
        }
        Stance::Hung | Stance::Flat { .. } => (i64::from(foot), i64::from(head)),
    };
    let v = (floor - head).max(foot - top).max(0);
    if matches!(piece.stance, Stance::Flat { .. }) {
        return piece.within_wall(w, v, reach);
    }
    let r = i128::from(reach);
    let v = i128::from(v);
    if v > r {
        return false;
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
        return true;
    }
    let k = 4 * r2 * d;
    let (Ok(left), Ok(k), Ok(s)) = (u128::try_from(left), u128::try_from(k), u128::try_from(s))
    else {
        return false;
    };
    mul_wide(left, left) <= mul_wide(k * k, s)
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
