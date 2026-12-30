//! As portas e as janelas da página `grid/` (G015, G021, CB12): a tela das aberturas sobre a porta em jogo do motor.
//!
//! O estado de cada abertura na partida (aberta ou fechada, revelada ou não) é o `centelha_grid::door::Doors` do
//! motor, o mesmo que o estado da mesa guarda. Abrir, fechar e revelar passam pelo `Doors::apply` dele, com o ator
//! que age, e a recusa volta com a frase do motor. As listas que barram o caminho e que tapam a visão também vêm
//! do motor, com os estados atuais: `Map::path_walls_with` e `Map::sight_with`. A tela não decide o que uma porta
//! aberta faz, nem quem pode abri-la.
//!
//! **Os dois modos.** No modo Mestre (o de sempre), a tela usa o mapa completo: a porta secreta aparece marcada.
//! No modo "ver como jogador", a tela usa o mapa dos jogadores (`door::Doors::players_map`): a porta secreta não
//! revelada é um muro comum, e a revelada, porta comum. O mapa dos jogadores renumera os muros, e os estados
//! passam para os índices dele pela lista de origem que vem junto.
//!
//! **Quem age** ([`actor`]): no modo jogador, sempre o jogador; no modo Mestre, a peça escolhida pelo lado dela
//! (lado 0, jogador; lado 1, NPC) e, sem peça, o Mestre. A secreta aberta à vista de uma peça de jogador fica
//! revelada (o motor decide, com as peças do lado 0 como vigias).

use centelha_grid::door::{self, DoorAction, DoorActor, DoorRefusal};
use centelha_grid::map::{DoorState, Map, Opener, OpeningKind};
use centelha_grid::path::Wall;
use centelha_grid::sight::{Sight, Viewer};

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

/// Quem age na porta, pelo modo da tela e pelo lado da peça escolhida (`None` sem peça). No modo jogador, sempre o
/// jogador; no modo Mestre, a peça do lado 0 é de jogador, a do outro lado é NPC, e sem peça age o Mestre.
pub fn actor(as_player: bool, piece_side: Option<u32>) -> DoorActor {
    match (as_player, piece_side) {
        (true, _) | (false, Some(0)) => DoorActor::Player,
        (false, Some(_)) => DoorActor::Npc,
        (false, None) => DoorActor::Master,
    }
}

/// Uma mudança feita numa porta, para o registro do Tick.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Note {
    /// Quem agiu: o nome da peça, ou `None` para o Mestre pelo controle dele.
    pub who: Option<String>,
    pub action: DoorAction,
    /// O motor revelou a porta aos jogadores nesta ação.
    pub revealed: bool,
    /// Depois da ação, a porta segue escondida dos jogadores: a nota não aparece no modo jogador.
    pub hidden: bool,
}

impl Note {
    /// A frase da nota no registro.
    pub fn text(&self) -> String {
        let who = self.who.as_deref().unwrap_or("O Mestre");
        let mut t = String::from(who);
        t.push_str(match (self.action, self.revealed, self.hidden) {
            (DoorAction::Reveal, ..) => " revelou a porta secreta aos jogadores.",
            (DoorAction::Open, true, _) => {
                " abriu a porta secreta à vista de uma peça de jogador: ela fica revelada."
            }
            (DoorAction::Open, false, true) => {
                " abriu a porta secreta longe da vista dos jogadores: ela segue secreta."
            }
            (DoorAction::Open, false, false) => " abriu a porta.",
            (DoorAction::Close, _, true) => " fechou a porta secreta.",
            (DoorAction::Close, _, false) => " fechou a porta.",
            (DoorAction::Pass, ..) => " passou pela janela.",
            (DoorAction::Lock, ..) => " trancou a porta.",
            (DoorAction::Unlock, ..) => " destrancou a porta.",
        });
        t
    }
}

/// O registro das notas de porta: no modo jogador, sem as da porta que segue escondida.
pub fn notes_text(notes: &[Note], as_player: bool) -> String {
    notes
        .iter()
        .filter(|n| !(as_player && n.hidden))
        .map(Note::text)
        .collect::<Vec<_>>()
        .join(" ")
}

/// Por que o clique na porta não fez nada: a recusa do motor, ou a peça que não alcança a porta.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refused {
    Door(DoorRefusal),
    /// A peça não alcança a porta (só depois de o motor aceitar a ação; veja [`Doors::attempt`]).
    Reach,
    /// O jogador sem peça escolhida: quem age na porta é uma peça (só o Mestre age pelo controle dele).
    NoPiece,
}

impl Refused {
    pub fn text(self) -> &'static str {
        match self {
            Self::Door(r) => r.text(),
            Self::Reach => "a peça não alcança a porta",
            Self::NoPiece => "escolha uma peça para agir na porta",
        }
    }
}

/// A frase da recusa no registro: quem tentou e o porquê, na frase do motor.
pub fn refusal_text(who: Option<&str>, why: Refused) -> String {
    let mut t = String::from(who.unwrap_or("O Mestre"));
    t.push_str(": ");
    t.push_str(why.text());
    t.push('.');
    t
}

/// As aberturas do mapa e o modo da tela.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Doors {
    master: Map,
    /// O estado da partida, do motor.
    now: door::Doors,
    players: Map,
    /// Para cada muro da versão dos jogadores, os muros do Mestre que ele cobre.
    origin: Vec<Vec<usize>>,
    as_player: bool,
    /// O mapa com os objetos no lugar, no combate que os tem: é dele o que barra e o que tapa.
    furnished: Option<Map>,
    /// O mesmo sem os objetos que o jogador só lembra, quando há algum: eles podem já não estar ali.
    sure: Option<Map>,
}

impl Doors {
    /// As aberturas do mapa, nos estados iniciais, no modo Mestre.
    pub fn new(map: &Map) -> Self {
        let now = door::Doors::new(map);
        let (players, origin) = now.players_map(map);
        Self {
            master: map.clone(),
            now,
            players,
            origin,
            as_player: false,
            furnished: None,
            sure: None,
        }
    }

    /// As aberturas, na ordem do mapa, com o estado de agora.
    pub fn doors(&self) -> Vec<Door> {
        self.now
            .all()
            .iter()
            .filter_map(|d| self.at(d.wall))
            .collect()
    }

    /// A abertura do muro `wall` (índice do Mestre), se houver, com o estado de agora.
    pub fn at(&self, wall: usize) -> Option<Door> {
        let d = self.now.get(wall)?;
        let o = self.master.openings().iter().find(|o| o.wall() == wall)?;
        Some(Door {
            wall,
            kind: o.kind(),
            state: d.state,
            secret: o.secret(),
            opener: o.opener(),
            revealed: d.revealed,
        })
    }

    /// Põe os objetos: `all` é o mapa com todos no lugar; `sure`, só com os que se veem agora, se algum é só lembrado. Os muros
    /// do mapa continuam na frente, com os mesmos números.
    pub fn furnish(&mut self, all: Option<Map>, sure: Option<Map>) {
        (self.furnished, self.sure) = (all, sure);
    }

    /// As mesmas portas sem os objetos só lembrados; nada, se não há nenhum.
    pub fn without_remembered(&self) -> Option<Self> {
        let sure = self.sure.clone()?;
        Some(Self {
            furnished: Some(sure),
            sure: None,
            ..self.clone()
        })
    }

    pub fn as_player(&self) -> bool {
        self.as_player
    }

    /// Liga ou desliga o modo "ver como jogador".
    pub fn set_as_player(&mut self, on: bool) {
        self.as_player = on;
    }

    /// Há porta secreta que os jogadores ainda não conhecem (para o botão de revelar do Mestre).
    pub fn any_hidden(&self) -> bool {
        self.doors().iter().any(Door::hidden)
    }

    /// O mapa do modo de agora e os estados nos índices dele.
    fn current(&self) -> (&Map, Vec<(usize, DoorState)>) {
        if self.as_player {
            // os estados que o jogador conhece, nos índices do mapa dele, pelo motor
            (&self.players, self.now.players_states(&self.master))
        } else {
            (
                self.furnished.as_ref().unwrap_or(&self.master),
                self.now.states(),
            )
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

    /// O que o clique no muro `wall` pede: fechar a aberta, abrir as outras (também o muro que não é abertura, para
    /// o motor recusar com a frase dele). `None` na janela, que a tela não abre nem fecha.
    pub fn click_action(&self, wall: usize) -> Option<DoorAction> {
        match self.at(wall) {
            Some(d) if d.kind == OpeningKind::Window => None,
            Some(d) if d.is_open() => Some(DoorAction::Close),
            _ => Some(DoorAction::Open),
        }
    }

    /// `actor` faz `action` na abertura do muro `wall`, pelo motor (`door::Doors::apply`), com as peças de jogador
    /// `watchers` como vigias. Devolve a nota da mudança, ou a recusa do motor (e nada muda).
    pub fn act(
        &mut self,
        actor: DoorActor,
        action: DoorAction,
        wall: usize,
        watchers: &[Viewer],
        who: Option<String>,
    ) -> Result<Note, DoorRefusal> {
        let revealed = self
            .now
            .apply(&self.master, actor, action, wall, watchers)?;
        if revealed {
            (self.players, self.origin) = self.now.players_map(&self.master);
        }
        Ok(Note {
            who,
            action,
            revealed,
            hidden: self.at(wall).is_some_and(|d| d.hidden()),
        })
    }

    /// O clique de quem age, na ordem que não denuncia a porta secreta: primeiro a ação numa cópia, pelo motor, e a
    /// recusa dele sai (para o jogador, o muro comum e a porta secreta escondida dão a mesma); só se o motor aceita,
    /// o alcance de toque da peça (`door::reaches_opening`, com o estado de verdade e o mesmo ator; o Mestre pelo
    /// controle dele não tem alcance, e quem não é o Mestre precisa de peça). Se alcança, a ação vale de verdade.
    /// `piece` é a peça escolhida, como a visão a olha, e o alcance de toque dela em cm.
    pub fn attempt(
        &mut self,
        actor: DoorActor,
        action: DoorAction,
        wall: usize,
        watchers: &[Viewer],
        who: Option<String>,
        piece: Option<(Viewer, i32)>,
    ) -> Result<Note, Refused> {
        self.now
            .clone()
            .apply(&self.master, actor, action, wall, &[])
            .map_err(Refused::Door)?;
        if actor != DoorActor::Master {
            let (viewer, reach) = piece.ok_or(Refused::NoPiece)?;
            let reaches =
                door::reaches_opening(&self.master, &self.now, actor, viewer, reach, wall);
            if reaches != Ok(true) {
                return Err(Refused::Reach);
            }
        }
        self.act(actor, action, wall, watchers, who)
            .map_err(Refused::Door)
    }

    /// Quem está na tela (o Mestre, ou o jogador no modo jogador) pode abrir ou fechar a porta do muro `wall`
    /// agora? Pergunta ao motor numa cópia; a janela fica de fora, como no clique.
    pub fn can_toggle(&self, wall: usize) -> bool {
        let Some(action) = self.click_action(wall) else {
            return false;
        };
        let who = actor(self.as_player, None);
        self.at(wall).is_some()
            && self
                .now
                .clone()
                .apply(&self.master, who, action, wall, &[])
                .is_ok()
    }

    /// As aberturas como o modo de agora as conhece, para o estado da P2: no modo Mestre, todas, pelo índice do
    /// Mestre; no modo jogador, só as da versão dos jogadores, pelo índice dela, sem nada da porta secreta (nem a
    /// escondida, nem a marca de secreta ou de revelada da que já foi revelada).
    pub fn shown(&self) -> Vec<(usize, Door)> {
        if !self.as_player {
            return self.doors().into_iter().map(|d| (d.wall, d)).collect();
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
                            ..d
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

// No fim do arquivo para não mudar as linhas do código de antes: o pacote da `grid/` leva o arquivo e a linha de
// cada pânico, e ficaria diferente sem mudar nada (tarefa 135).
impl Doors {
    /// Troca o estado das aberturas pelo do `Board` do motor (a mesa de verdade, tarefa 135): a tela mostra as
    /// portas que o servidor diz, e não as de uma partida local.
    pub fn set_now(&mut self, now: door::Doors) {
        self.now = now;
    }
}
