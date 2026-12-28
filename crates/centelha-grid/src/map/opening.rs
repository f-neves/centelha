//! As aberturas do mapa (versão 4, CB12): a porta e a janela, que são um muro com um estado.
//!
//! A abertura é um muro da lista `muros` com `tipo` (`porta` ou `janela`), `estado` (`aberta` ou `fechada`, o
//! estado inicial), `secreta` e `quem_abre` (`mestre` ou `todos`). O que ela barra depende do estado:
//!
//! | abertura | caminho | visão |
//! |---|---|---|
//! | porta fechada | barra | tapa |
//! | porta aberta | livre | livre |
//! | janela, aberta ou fechada | barra | livre |
//!
//! Pela janela aberta só passa quem gasta a ação de passar (`DoorUse::Pass`); o caminho comum ela barra sempre. O estado
//! da porta durante a partida é da mesa (um evento), não do mapa: quem chama dá os estados (`Map::path_walls_with`,
//! `Map::sight_with`), e sem eles valem os iniciais.

/// O que a abertura é.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OpeningKind {
    /// Porta: fechada, barra o caminho e tapa a visão; aberta, não barra nada.
    Door,
    /// Janela: barra o caminho e deixa passar a visão, aberta ou fechada.
    Window,
}

/// O estado de uma porta (ou janela) numa partida.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DoorState {
    /// Aberta.
    Open,
    /// Fechada.
    Closed,
}

/// Quem pode abrir a abertura: o Mestre, ou qualquer jogador (`quem_abre`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Opener {
    /// Só o Mestre.
    Master,
    /// Todos.
    Everyone,
}

/// De que a porta ou a janela é feita. A Absorção e a Vida de cada material estão em [`crate::rules::DOOR_TOUGHNESS`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Material {
    /// Porta leve, ou a janela com a folha de madeira fechada.
    Light,
    /// Porta de tábuas: a comum, e a de quem não diz o material.
    Planks,
    /// Porta reforçada.
    Reinforced,
    /// Carvalho com barra.
    Oak,
    /// Metal.
    Metal,
    /// O vidro da janela, e o de quem não diz o material dela.
    Glass,
}

impl Material {
    /// Todos, na ordem do byte e da palavra.
    pub const ALL: [Self; 6] = [
        Self::Light,
        Self::Planks,
        Self::Reinforced,
        Self::Oak,
        Self::Metal,
        Self::Glass,
    ];

    /// As palavras do formato, na ordem de [`Material::ALL`].
    pub(crate) const WORDS: [&'static str; 6] =
        ["leve", "tabuas", "reforcada", "carvalho", "metal", "vidro"];

    /// O byte no hash e no instantâneo.
    pub(crate) fn byte(self) -> u8 {
        match self {
            Self::Light => 0,
            Self::Planks => 1,
            Self::Reinforced => 2,
            Self::Oak => 3,
            Self::Metal => 4,
            Self::Glass => 5,
        }
    }

    pub(crate) fn from_index(i: usize) -> Option<Self> {
        Self::ALL.get(i).copied()
    }

    /// A palavra do formato.
    pub(crate) fn word(self) -> &'static str {
        Self::WORDS
            .get(usize::from(self.byte()))
            .copied()
            .unwrap_or_default()
    }

    /// A Absorção e a Vida do material.
    pub fn toughness(self) -> Toughness {
        let (absorption, life) = crate::rules::door_toughness(self);
        Toughness { absorption, life }
    }
}

/// O que a porta aguenta.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Toughness {
    /// O que se tira do dano de cada golpe.
    pub absorption: u32,
    /// A Vida da porta inteira.
    pub life: u32,
}

/// A maior Absorção e a maior Vida que o Mestre dá a uma porta.
pub const DOOR_NUMBER_MAX: u32 = 10_000;

impl Toughness {
    /// Se os números servem: Vida de 1 a [`DOOR_NUMBER_MAX`], e a Absorção até ele.
    pub fn is_valid(self) -> bool {
        (1..=DOOR_NUMBER_MAX).contains(&self.life) && self.absorption <= DOOR_NUMBER_MAX
    }
}

/// O feitio de uma abertura: do que é feita e como está trancada.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DoorMake {
    /// O material.
    pub material: Material,
    /// A Absorção e a Vida próprias desta porta, no lugar das do material.
    pub own: Option<Toughness>,
    /// Trancada: só a fechada.
    pub locked: bool,
    /// A chave está na fechadura, ou há um ferrolho.
    pub key: bool,
}

impl DoorMake {
    /// O de quem não diz nada: a porta de tábuas e a janela de vidro, destrancadas e sem chave.
    pub fn usual(kind: OpeningKind) -> Self {
        Self {
            material: match kind {
                OpeningKind::Door => Material::Planks,
                OpeningKind::Window => Material::Glass,
            },
            own: None,
            locked: false,
            key: false,
        }
    }

    /// O que a porta aguenta inteira.
    pub fn toughness(self) -> Toughness {
        self.own.unwrap_or_else(|| self.material.toughness())
    }
}

/// Uma abertura: o muro da lista `walls()` que ela é e os campos dela.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Opening {
    pub(super) wall: usize,
    pub(super) kind: OpeningKind,
    pub(super) initial: DoorState,
    pub(super) secret: bool,
    pub(super) opener: Opener,
    pub(super) make: DoorMake,
}

impl Opening {
    /// O índice do muro em `Map::walls`, que é a chave dos estados.
    pub fn wall(&self) -> usize {
        self.wall
    }

    /// Porta ou janela.
    pub fn kind(&self) -> OpeningKind {
        self.kind
    }

    /// O estado inicial (`estado`).
    pub fn initial(&self) -> DoorState {
        self.initial
    }

    /// Se é secreta (`secreta`): só a versão do Mestre sabe. A porta secreta começa fechada.
    pub fn secret(&self) -> bool {
        self.secret
    }

    /// Quem abre (`quem_abre`).
    pub fn opener(&self) -> Opener {
        self.opener
    }

    /// O feitio inicial (versão 5). É do Mestre: a versão dos jogadores traz sempre o de costume.
    pub fn make(&self) -> DoorMake {
        self.make
    }

    /// O que a abertura faz no estado dado: se barra o caminho e se tapa a visão.
    pub fn effect(&self, state: DoorState) -> (bool, bool) {
        match (self.kind, state) {
            (OpeningKind::Door, DoorState::Open) => (false, false),
            (OpeningKind::Door, DoorState::Closed) => (true, true),
            (OpeningKind::Window, _) => (true, false),
        }
    }
}
