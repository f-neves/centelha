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

/// Uma abertura: o muro da lista `walls()` que ela é e os campos dela.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Opening {
    pub(super) wall: usize,
    pub(super) kind: OpeningKind,
    pub(super) initial: DoorState,
    pub(super) secret: bool,
    pub(super) opener: Opener,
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

    /// O que a abertura faz no estado dado: se barra o caminho e se tapa a visão.
    pub fn effect(&self, state: DoorState) -> (bool, bool) {
        match (self.kind, state) {
            (OpeningKind::Door, DoorState::Open) => (false, false),
            (OpeningKind::Door, DoorState::Closed) => (true, true),
            (OpeningKind::Window, _) => (true, false),
        }
    }
}
