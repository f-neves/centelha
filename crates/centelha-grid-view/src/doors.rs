//! As portas e as janelas da página `grid/` (G015, CB12): o estado de cada abertura na tela e as listas do motor
//! que saem dele.
//!
//! O mapa diz o estado inicial; o estado durante a partida é da tela (na mesa, será um evento). As listas que
//! barram o caminho e que tapam a visão vêm do motor, com os estados atuais: `Map::path_walls_with` e
//! `Map::sight_with`. A tela não decide o que uma porta aberta faz.
//!
//! **Os dois modos.** No modo Mestre (o de sempre), a tela usa o mapa completo: a porta secreta aparece marcada,
//! e o Mestre abre e fecha qualquer abertura. No modo "ver como jogador", a tela usa a versão dos jogadores
//! (`Map::for_players_with_origin`): a porta secreta não revelada é um muro comum, e só abre o que tem
//! `quem_abre: todos`. Os estados do Mestre passam para os índices dos jogadores pela lista de origem.
//!
//! **Revelar.** O Mestre revela a porta secreta: a versão dos jogadores passa a sair do mapa com ela revelada
//! (`Map::reveal`), e nela a porta é comum. O evento de rede fica para quando houver servidor.

use centelha_grid::map::{DoorState, Map, Opener, OpeningKind};
use centelha_grid::path::Wall;
use centelha_grid::sight::Sight;

/// Uma abertura na tela: o muro do mapa (do Mestre) que ela é e o estado agora.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Door {
    /// O índice do muro em `Map::walls` do Mestre (e em `Scene::walls`, que segue a mesma ordem).
    pub wall: usize,
    pub kind: OpeningKind,
    pub state: DoorState,
    pub secret: bool,
    pub opener: Opener,
    /// A porta secreta que o Mestre já revelou: para os jogadores, é porta comum.
    pub revealed: bool,
}

impl Door {
    pub fn is_open(&self) -> bool {
        self.state == DoorState::Open
    }

    /// A porta secreta que os jogadores ainda não conhecem.
    pub fn hidden(&self) -> bool {
        self.secret && !self.revealed
    }
}

/// O que o desenho mostra de cada muro da cena.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Look {
    /// Muro comum (e a porta secreta no modo jogador).
    Stone,
    /// Porta fechada.
    DoorClosed,
    /// Porta aberta: a folha girada na dobradiça.
    DoorOpen,
    /// Janela.
    Window,
    /// Porta secreta no modo Mestre, fechada.
    Secret,
}

impl Look {
    /// O código do material no vértice do muro (o shader separa a luz pelo dobro dele).
    pub fn code(self) -> f32 {
        match self {
            Self::Stone => 0.0,
            Self::DoorClosed => 1.0,
            Self::DoorOpen => 2.0,
            Self::Window => 3.0,
            Self::Secret => 4.0,
        }
    }
}

/// As aberturas do mapa e o modo da tela.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Doors {
    master: Map,
    players: Map,
    /// Para cada muro da versão dos jogadores, os muros do Mestre que ele cobre.
    origin: Vec<Vec<usize>>,
    doors: Vec<Door>,
    as_player: bool,
}

impl Doors {
    /// As aberturas do mapa, nos estados iniciais, no modo Mestre.
    pub fn new(map: &Map) -> Self {
        let doors = map
            .openings()
            .iter()
            .map(|o| Door {
                wall: o.wall(),
                kind: o.kind(),
                state: o.initial(),
                secret: o.secret(),
                opener: o.opener(),
                revealed: false,
            })
            .collect();
        let (players, origin) = map.for_players_with_origin();
        Self {
            master: map.clone(),
            players,
            origin,
            doors,
            as_player: false,
        }
    }

    pub fn doors(&self) -> &[Door] {
        &self.doors
    }

    /// A abertura do muro `wall` (índice do Mestre), se houver.
    pub fn at(&self, wall: usize) -> Option<&Door> {
        self.doors.iter().find(|d| d.wall == wall)
    }

    pub fn as_player(&self) -> bool {
        self.as_player
    }

    /// Liga ou desliga o modo "ver como jogador".
    pub fn set_as_player(&mut self, on: bool) {
        self.as_player = on;
    }

    /// Os estados de agora, pelos índices do Mestre.
    fn master_states(&self) -> Vec<(usize, DoorState)> {
        self.doors.iter().map(|d| (d.wall, d.state)).collect()
    }

    /// Os estados de agora, pelos índices da versão dos jogadores: só as aberturas que eles veem (uma porta à
    /// vista cobre sempre um muro só).
    fn player_states(&self) -> Vec<(usize, DoorState)> {
        self.origin
            .iter()
            .enumerate()
            .filter_map(|(j, from)| match from.as_slice() {
                [i] => self.at(*i).filter(|d| !d.hidden()).map(|d| (j, d.state)),
                _ => None,
            })
            .collect()
    }

    /// O mapa do modo de agora e os estados nos índices dele.
    fn current(&self) -> (&Map, Vec<(usize, DoorState)>) {
        if self.as_player {
            (&self.players, self.player_states())
        } else {
            (&self.master, self.master_states())
        }
    }

    /// O que barra o caminho agora (`Map::path_walls_with`): os muros que barram, as beiras e a borda.
    pub fn path_walls(&self) -> Vec<Wall> {
        let (map, states) = self.current();
        map.path_walls_with(&states)
    }

    /// Quantos dos `path_walls` são beiras e borda do mapa (vêm no fim da lista).
    pub fn not_walls(&self) -> usize {
        self.master.edges().len() + 4
    }

    /// A visão agora (`Map::sight_with`).
    pub fn sight(&self) -> Sight {
        let (map, states) = self.current();
        map.sight_with(&states)
    }

    /// Quem está na tela pode abrir ou fechar a abertura do muro `wall`? A janela não muda o que barra, e não
    /// abre aqui. No modo Mestre, toda porta; no modo jogador, só a de `quem_abre: todos` que eles conhecem.
    pub fn can_toggle(&self, wall: usize) -> bool {
        self.at(wall).is_some_and(|d| {
            d.kind == OpeningKind::Door
                && (!self.as_player || (d.opener == Opener::Everyone && !d.hidden()))
        })
    }

    /// Abre a porta fechada e fecha a aberta, se quem está na tela pode. Devolve se mudou.
    pub fn toggle(&mut self, wall: usize) -> bool {
        if !self.can_toggle(wall) {
            return false;
        }
        match self.doors.iter_mut().find(|d| d.wall == wall) {
            Some(d) => {
                d.state = match d.state {
                    DoorState::Open => DoorState::Closed,
                    DoorState::Closed => DoorState::Open,
                };
                true
            }
            None => false,
        }
    }

    /// O Mestre revela as portas secretas: a versão dos jogadores sai do mapa com elas reveladas. Só no modo
    /// Mestre. Devolve se alguma foi revelada agora.
    pub fn reveal_all(&mut self) -> bool {
        if self.as_player || !self.doors.iter().any(Door::hidden) {
            return false;
        }
        for d in &mut self.doors {
            if d.secret {
                d.revealed = true;
            }
        }
        let shown = self
            .doors
            .iter()
            .filter(|d| d.revealed)
            .fold(self.master.clone(), |m, d| m.reveal(d.wall));
        (self.players, self.origin) = shown.for_players_with_origin();
        true
    }

    /// As aberturas como o modo de agora as conhece, para o estado da P2: no modo Mestre, todas, pelo índice do
    /// Mestre; no modo jogador, só as da versão dos jogadores, pelo índice dela, sem nada da porta secreta (nem a
    /// escondida, nem a marca de secreta ou de revelada da que já foi revelada).
    pub fn shown(&self) -> Vec<(usize, Door)> {
        if !self.as_player {
            return self.doors.iter().map(|d| (d.wall, *d)).collect();
        }
        self.origin
            .iter()
            .enumerate()
            .filter_map(|(j, from)| match from.as_slice() {
                [i] => self.at(*i).filter(|d| !d.hidden()).map(|d| {
                    (
                        j,
                        Door {
                            secret: false,
                            revealed: false,
                            ..*d
                        },
                    )
                }),
                _ => None,
            })
            .collect()
    }

    /// Quantos muros a versão dos jogadores tem e quantos tapam no estado inicial (o `muros` da P2 no modo
    /// jogador); `None` no modo Mestre.
    pub fn player_walls(&self) -> Option<(usize, usize)> {
        self.as_player.then(|| {
            (
                self.players.walls().len(),
                self.players.hides().iter().filter(|&&h| h).count(),
            )
        })
    }

    /// O que o desenho mostra do muro `wall` da cena.
    pub fn look(&self, wall: usize) -> Look {
        match self.at(wall) {
            None => Look::Stone,
            Some(d) if d.hidden() && self.as_player => Look::Stone,
            Some(d) => match (d.kind, d.state) {
                (OpeningKind::Window, _) => Look::Window,
                (OpeningKind::Door, DoorState::Open) => Look::DoorOpen,
                (OpeningKind::Door, DoorState::Closed) if d.hidden() => Look::Secret,
                (OpeningKind::Door, DoorState::Closed) => Look::DoorClosed,
            },
        }
    }
}
