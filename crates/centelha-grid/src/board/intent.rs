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

use std::borrow::Cow;
use std::cell::OnceCell;
use std::cmp::Ordering;
use std::fmt;

use std::collections::{BTreeMap, BTreeSet};

use super::chase::Minds;
use super::climbs::{self, Rested};
use super::falls::{self, Fall};
use super::floor::SeenFloor;
use super::holds::{self, Climber, Climbing, Hold};
use super::objects::{Arranged, Kept, ObjectRefusal, Objects};
use super::one::{PieceState, apply_back};
use super::prone::{self, Rise};
use super::view::{Audience, Seen, hides_order, is_eye, seen_among, seen_now, visible};
use super::vitals::{self, HpGesture, Vitals};
use super::window::{Crossing, Through, Way, barred, crossings, gap, way};
use super::{Board, MAX_PIECES, Owner, Piece};
use crate::climb;
use crate::clock::{
    Action, ActionKind, ById, Clock, ClockEvent, ClockRefusal, Entry, MoveRefusal, OffBeat, Pace,
    capped, entry, step_with,
};
use crate::door::{
    Condition, DoorAction, DoorActor, DoorNow, DoorRefusal, DoorUse, Doors, Hurt, Weapon,
    reaches_face, reaches_opening, sees_opening, touch_reach,
};
use crate::geometry::{
    Dir, Point, REACH_MAX, Shape, dist2_segment_segment, length_millis, lerp, prev_turn,
};
use crate::ground::{ClimbRefusal, Ground, JumpDown, walked_limit};
use crate::low::{fits, over_walls};
use crate::map::{DOOR_NUMBER_MAX, DoorMake, DoorState, Map, Object, Opener, Opening, OpeningKind};
use crate::path::{Astride, PathRefusal, Wall, check_path, on_line, prefix_free};
use crate::rules::{OBJECT_MATERIAL, door_damage};
use crate::run::Runs;
use crate::sight::{Viewer, lying_height};
use crate::stance::Stance;
use crate::tick::{
    Body, Chase, Field, Order, PATH_POINTS_MAX, TICK_END, TickOutcome, passed_points, split_path,
    swarm_walk,
};
use crate::timing::TimingPhase;
use crate::wounds::Wounds;

/// A versão do formato dos tipos de evento e de intenção da v1. Os tipos novos da fatia d2 do ADR 0018 (esconder e
/// mostrar, e o aliado da fatia d3) são da versão 2 ([`EventKind::version`], [`Intent::version`]): cada tipo tem uma versão só, e a v1 está
/// congelada.
pub const EVENT_VERSION: u8 = 1;

/// Com mais peças que isto no tabuleiro, o `tick` sai sem `caminhos`: o evento podia passar do teto do JSON.
pub const TICK_PATHS_MAX: usize = 256;

/// O que o `tick` pode trazer a mais, cada campo ausente do JSON quando vazio. Nada disto vai na narração do jogador.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TickMore {
    /// `seguem`: as ordens que continuam no Tick seguinte, em ordem de peça. As outras acabam com o Tick. O `apply` recusa
    /// o `tick` em que alguma não casa com a ordem que a peça tinha ([`Going`]). É o fechamento que
    /// conta os pontos que já passaram: o `apply` não tem como saber se faltou um.
    pub going: Vec<Going>,
    /// `usam`: as peças que chegaram à porta da ordem de usar, em ordem. A ordem acaba, e a ação na porta começa no Tick
    /// seguinte. A porta e o que se faz com ela estão na ordem.
    pub users: Vec<u32>,
    /// `portas`: as portas que mudaram neste Tick, em ordem de muro: o estado novo, e se a secreta foi revelada.
    pub doors: Vec<(usize, DoorState, bool)>,
    /// `barulho`: as portas fechadas depressa, em ordem de muro, e quem as fechou. É só do Mestre, que decide quem ouviu.
    pub noise: Vec<(usize, u32)>,
    /// `no_vao`: as portas que se fecharam sobre uma peça, em ordem de muro, e a peça de menor número em cada uma. É só do
    /// Mestre.
    pub in_gap: Vec<(usize, u32)>,
    /// `janelas`: o que houve com cada peça no Tick da Ação para passar por uma janela, em ordem de peça. O lugar novo vai nas
    /// posições, e a queda, nos saltos. É só do Mestre.
    pub windows: Vec<(u32, usize, Through)>,
    /// `trancas`: as portas em que mudou a tranca, ou o que o grupo sabe dela, em ordem de muro: se está trancada, e se o
    /// grupo a tem por trancada. É só do Mestre.
    pub locks: Vec<(usize, bool, bool)>,
    /// `forcadas`: quem acabou uma tentativa de forçar uma fechadura, em ordem de peça, e o muro. A porta não muda: o Mestre
    /// diz se cedeu. É só dele.
    pub forced: Vec<(u32, usize)>,
    /// `levantaram` e `sem_lugar`: quem estava no Tick da Ação de se levantar, em ordem de peça, e se ficou de pé. O lugar novo vai nas
    /// posições. É só do Mestre.
    pub risen: Vec<(u32, bool)>,
    /// `caminhos`: por onde andou cada peça, em ordem de peça ([`TickOutcome::paths`]). É só o desenho: nenhuma regra o
    /// lê, e o último trecho pode cruzar um muro, na peça que o assentamento pôs ali.
    pub paths: Vec<(u32, Vec<(Point, u16)>)>,
    /// `apoios`: quem passou pela parede ou pelo teto neste Tick, em ordem de peça: onde se apoia no fim, e por onde andou. O lugar novo
    /// vai nas posições. É só do Mestre.
    pub climbs: Vec<(u32, Rested)>,
}

/// Uma ordem que continua no Tick seguinte ([`TickMore::going`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Going {
    /// `[peca, n]`: a ordem de antes, sem os `n` primeiros pontos do caminho, os que já passaram. Sobra ao menos um; nas
    /// ordens sem caminho, `n` é 0.
    Same {
        /// A peça.
        piece: u32,
        /// Quantos pontos do caminho já passaram.
        passed: u32,
    },
    /// `[peca, 0, [x, y]]`: a ordem da peça de jogador cujo alvo saiu da vista do grupo vira a ida até a marca, onde o alvo
    /// estava no começo do Tick.
    ToMark {
        /// A peça.
        piece: u32,
        /// A marca.
        mark: Point,
    },
}

impl Going {
    /// A peça da ordem.
    pub fn piece(self) -> u32 {
        match self {
            Self::Same { piece, .. } | Self::ToMark { piece, .. } => piece,
        }
    }
}

/// O máximo de pontos de uma rota (o começo incluído).
pub const ROUTE_MAX: usize = 256;

/// Quem pede. Na função, vem do banco, pela conta do JWT, nunca do corpo do pedido.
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
    /// A queda ([`ClockEvent::Fall`]), com os Ticks de Recuperação dela. O evento leva os que valem
    /// ([`Clock::fall_rest`]). Só o Mestre.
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
    /// O Mestre diz como a abertura do muro `wall` está, na hora e sem gastar Ticks: do que é feita, se está trancada, se a
    /// chave está na fechadura e a Vida que resta.
    AdjustDoor {
        /// O muro, em `Map::walls` do Mestre.
        wall: usize,
        /// O feitio de agora em diante.
        make: DoorMake,
        /// A Vida que resta: `None` é a porta inteira, e 0 a quebra. A que a porta tem inteira continua a de quando ela se
        /// feriu, salvo se a Absorção ou a Vida do feitio mudou.
        left: Option<u32>,
        /// Se o grupo a tem por trancada de agora em diante; `None` deixa como estava.
        told: Option<bool>,
    },
    /// O Mestre põe um objeto em jogo, com o número que o motor dá. Na hora e sem gastar Ticks, como os outros dois.
    AddObject {
        /// O objeto, como o mapa o descreveria.
        object: Object,
    },
    /// O Mestre diz como um objeto está: onde, girado, de pé ou tombado, e a Vida que resta.
    ArrangeObject {
        /// O número do objeto.
        id: u32,
        /// Como ele fica.
        to: Arranged,
    },
    /// O Mestre tira um objeto de jogo.
    RemoveObject {
        /// O número do objeto.
        id: u32,
    },
    /// A peça golpeia uma porta ou uma janela, com o dano que rolou quem age (regra do autor, 28/12/2026).
    StrikeDoor {
        /// A peça.
        piece: u32,
        /// O muro, no número de quem pede.
        wall: usize,
        /// O golpe.
        blow: DoorBlow,
        /// No ataque fora de hora, os Ticks que ele custa.
        price: Option<u32>,
    },
    /// A peça golpeia um objeto, com o dano que rolou quem age, pela mesma conta do golpe na porta (regra do autor, 29/12/2026).
    StrikeObject {
        /// A peça.
        piece: u32,
        /// O contorno do objeto, como a vista o deu: o número diria ao jogador quantos há.
        outline: Vec<Point>,
        /// O golpe.
        blow: DoorBlow,
        /// No ataque fora de hora, os Ticks que ele custa.
        price: Option<u32>,
    },
    /// A iniciativa rolada pela mesa (só o Mestre): `(peça, iniciativa, 1d6 de desempate)`, o 1d6 de 0 (não houve)
    /// a 6. As peças entram no relógio a partir do Tick de agora ([`entry`]), e a iniciativa e o 1d6 vão para as
    /// chaves da peça. Recusada inteira se alguma peça não existe, já está no relógio ou vem repetida.
    Initiative {
        /// As rolagens.
        rolls: Vec<(u32, i32, u8)>,
    },
    /// A ordem de movimento da peça para o Tick (do dono ou do Mestre), para peça no relógio. A ordem nova troca a
    /// anterior; vale quando o Mestre fecha o Tick.
    Order {
        /// A peça.
        piece: u32,
        /// A ordem.
        order: Order,
    },
    /// Fechar o Tick (só o Mestre).
    CloseTick,
    /// Desfazer o evento `seq`, o último que ainda vale (só o Mestre). Pede o histórico: vai pelo [`undo`], não
    /// pelo [`validate`].
    ///
    /// Com `until`, desfaz de uma vez o `seq` e o que veio depois dele, até o `until`, que é então o último que ainda vale.
    /// Depois do `seq` só pode haver o que não muda o estado: o `esbarrou` e o `esbarroes_omitidos`.
    Undo {
        /// O evento.
        seq: u64,
        /// O último evento a desfazer com ele, se são vários.
        until: Option<u64>,
    },
    /// Refazer o evento `seq`, o último desfeito, com o que é da mesma intenção (só o Mestre). Pede o histórico: vai pelo
    /// [`restore`], não pelo [`validate`].
    Restore {
        /// O evento.
        seq: u64,
    },
    /// Desfazer a última mudança de uma peça só (só o Mestre). Pede o histórico: vai pelo [`super::undo_piece`], não pelo
    /// [`validate`].
    UndoPiece {
        /// A peça.
        piece: u32,
    },
    /// Refazer a última mudança desfeita de uma peça só (só o Mestre). Vai pelo [`super::redo_piece`].
    RedoPiece {
        /// A peça.
        piece: u32,
    },
    /// Esconder a peça dos jogadores (só o Mestre, só peça do Mestre). Com `mark`, a peça que o grupo está vendo
    /// deixa a marca "visto por último"; sem, some sem rastro. Versão 2.
    Hide {
        /// A peça.
        piece: u32,
        /// Deixar a marca.
        mark: bool,
    },
    /// Completar já o que a peça faz (só o Mestre): a ordem de movimento vai até onde o caminho deixa, e a ação conta
    /// como feita, sem gastar Ticks.
    Complete {
        /// A peça.
        piece: u32,
    },
    /// Mostrar a peça escondida (só o Mestre): ela volta à regra da visão. Versão 2.
    Show {
        /// A peça.
        piece: u32,
    },
    /// Pôr a peça já escondida (só o Mestre, só peça do Mestre): a `colocada` e a `escondida` sem marca numa
    /// intenção só, para a peça nunca aparecer na vista. Versão 2.
    PlaceHidden {
        /// O número da peça nova.
        piece: u32,
        /// A peça.
        body: Piece,
    },
    /// Marcar o NPC como aliado (só o Mestre, só peça do Mestre): ele dá vista ao grupo. Com `shows_intents`, o grupo vê
    /// as intenções dele quando ele está à vista. Marcar de novo com o outro valor troca a escolha. Versão 2.
    Ally {
        /// A peça.
        piece: u32,
        /// O grupo vê as intenções.
        shows_intents: bool,
    },
    /// Desmarcar o aliado (só o Mestre). Versão 2.
    Unally {
        /// A peça.
        piece: u32,
    },
    /// O Mestre derruba a peça: ela fica Caída onde está, na hora. Versão 2.
    Down {
        /// A peça.
        piece: u32,
    },
    /// A peça se levanta. Versão 2.
    Stand {
        /// A peça.
        piece: u32,
        /// Como.
        how: Rise,
    },
    /// Pôr a peça já com a Vida dela, escondida ou não: o `por` e o `por_escondida` com `vida` no corpo (ADR 0021). Só o Mestre.
    PlaceWithHp {
        /// O número da peça nova.
        piece: u32,
        /// A peça.
        body: Piece,
        /// A Vida.
        hp: Wounds,
        /// Já escondida, como no [`Intent::PlaceHidden`].
        hidden: bool,
    },
    /// Pôr a peça que escala, com a Vida dela ou sem, escondida ou não: o `por` e o `por_escondida` com `escalada` no corpo (ADR 0024).
    /// Só o Mestre.
    PlaceClimber {
        /// O número da peça nova.
        piece: u32,
        /// A peça.
        body: Piece,
        /// Como ela escala.
        climbing: Climbing,
        /// A Vida.
        hp: Option<Wounds>,
        /// Já escondida, como no [`Intent::PlaceHidden`].
        hidden: bool,
    },
    /// O Mestre fere (`ferir`) ou cura (`curar`) a peça. Versão 2.
    Hp {
        /// A peça.
        piece: u32,
        /// O dano ou a cura.
        gesture: HpGesture,
    },
    /// O Mestre dá, corrige ou tira (`None`) a Vida da peça. Versão 2.
    AdjustHp {
        /// A peça.
        piece: u32,
        /// A Vida.
        hp: Option<Wounds>,
    },
    /// O Mestre marca uma condição na peça, troca se o grupo a vê, ou a tira (`None`). Versão 2.
    Condition {
        /// A peça.
        piece: u32,
        /// O `id` do catálogo.
        id: String,
        /// Se o grupo a vê.
        shown: Option<bool>,
    },
    /// O Mestre diz que a peça não desmaia em 0, ou que volta a desmaiar (`nao_desmaia`). Versão 2.
    StaysUp {
        /// A peça.
        piece: u32,
        /// Não desmaia.
        on: bool,
    },
    /// O Mestre mostra ao grupo a Vida de todas as peças dele, ou deixa de mostrar (`mostrar_vida`). Versão 2.
    ShowFoes {
        /// Mostra.
        on: bool,
    },
}

impl Intent {
    /// A versão do tipo: 2 para os da fatia d2, 1 para os outros.
    pub fn version(&self) -> u8 {
        match self {
            Self::Hide { .. }
            | Self::Show { .. }
            | Self::PlaceHidden { .. }
            | Self::Ally { .. }
            | Self::Unally { .. }
            | Self::AdjustDoor { .. }
            | Self::AddObject { .. }
            | Self::ArrangeObject { .. }
            | Self::RemoveObject { .. }
            | Self::StrikeDoor { .. }
            | Self::StrikeObject { .. }
            | Self::Down { .. }
            | Self::Stand { .. }
            | Self::PlaceWithHp { hidden: true, .. }
            | Self::PlaceClimber { hidden: true, .. }
            | Self::Hp { .. }
            | Self::AdjustHp { .. }
            | Self::ShowFoes { .. }
            | Self::StaysUp { .. }
            | Self::Condition { .. } => 2,
            _ => EVENT_VERSION,
        }
    }
}

/// A entrada de uma peça no relógio pela iniciativa.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Entering {
    /// A peça.
    pub piece: u32,
    /// O Tick e os degraus da entrada.
    pub entry: Entry,
    /// A iniciativa rolada.
    pub initiative: i32,
    /// O 1d6 de desempate (0 quando não houve).
    pub roll: u8,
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
        /// A Vida com que ela entra.
        hp: Option<Wounds>,
        /// Como escala, se escala.
        climbing: Option<Climbing>,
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
        /// Em que se apoia ao chegar; `None` no chão. É só do Mestre: o muro é o do mapa dele.
        hold: Option<Hold>,
    },
    /// `reposicionada`: o destino.
    Repositioned {
        /// A peça.
        piece: u32,
        /// O destino.
        to: Point,
        /// Em que se apoia ali; `None` no chão.
        hold: Option<Hold>,
    },
    /// `caida`: o Mestre derrubou a peça.
    Downed {
        /// A peça.
        piece: u32,
    },
    /// `de_pe`: a peça ficou de pé fora do fechamento do Tick, e o lugar novo, se mudou.
    Stood {
        /// A peça.
        piece: u32,
        /// O lugar.
        to: Option<Point>,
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
        /// `sabem`: o que muda no que o grupo sabe da tranca. `None` se nada muda.
        told: Option<bool>,
    },
    /// `porta_golpeada`: a peça golpeou a abertura. Traz o golpe como foi dito, para o Mestre conferir o número de quem rolou, e
    /// a Vida que restou, sem os descontos: a tabela pode mudar depois. É só do Mestre, que decide quem ouviu; o grupo recebe a
    /// mudança pela vista.
    DoorStruck {
        /// Quem golpeou.
        piece: u32,
        /// O muro.
        wall: usize,
        /// O golpe, como veio no pedido.
        blow: DoorBlow,
        /// O estado: a que se quebra fica aberta.
        state: DoorState,
        /// O golpe quebrou uma secreta à vista do grupo.
        revealed: bool,
        /// A Vida, se ferida.
        hurt: Option<Hurt>,
        /// O que muda no que o grupo sabe da tranca.
        told: Option<bool>,
    },
    /// `porta_ajustada`: como o Mestre deixou a abertura. O estado só muda na que se quebra, que se abre, e a secreta
    /// quebrada à vista do grupo se revela, como a que se abre.
    DoorAdjusted {
        /// O muro.
        wall: usize,
        /// O estado.
        state: DoorState,
        /// O ajuste revelou a porta.
        revealed: bool,
        /// O feitio e a Vida.
        now: Condition,
    },
    /// `objeto`: como um objeto ficou, com os pontos do contorno já prontos, para refazer o combate só os ler. É só do Mestre: o
    /// grupo recebe a mudança pela vista.
    ObjectSet {
        /// O número do objeto.
        id: u32,
        /// O que se guarda dele; `None` no do mapa que voltou a ser o do mapa e no do Mestre que saiu de jogo.
        now: Option<Kept>,
    },
    /// `objeto_golpeado`: a peça golpeou um objeto. Traz o golpe como foi dito e a Vida que restou, sem os descontos, como o
    /// `porta_golpeada`. É só do Mestre: o grupo recebe a mudança pela vista.
    ObjectStruck {
        /// Quem golpeou.
        piece: u32,
        /// O número do objeto.
        id: u32,
        /// O golpe, como veio no pedido.
        blow: DoorBlow,
        /// A Vida, se ferido; com 0, quebrou.
        hurt: Option<Hurt>,
    },
    /// `entrada`: a entrada de cada peça, com a iniciativa e o 1d6.
    Entered {
        /// As entradas, em ordem de peça.
        entries: Vec<Entering>,
    },
    /// `ordem`: a ordem de movimento da peça para o Tick.
    Ordered {
        /// A peça.
        piece: u32,
        /// A ordem.
        order: Order,
    },
    /// `tick`: o Tick que fechou, as posições que mudaram, as recusas de passo e os saltos para baixo.
    TickClosed {
        /// O Tick que fechou.
        tick: u32,
        /// As posições novas, em ordem de peça.
        positions: Vec<(u32, Point)>,
        /// As ordens que não andaram, e por quê.
        refused: Vec<(u32, MoveRefusal)>,
        /// Os saltos, para o Mestre decidir a queda.
        drops: Vec<(u32, JumpDown)>,
        /// Os campos novos, que podem faltar.
        more: TickMore,
    },
    /// `completada`: a peça fez já, sem o Tick andar, o que tinha por fazer. A ordem dela acaba, e a ação em curso conta
    /// como feita (`Clock::finish`). Vêm depois os `esbarrou`. É do Mestre: o jogador só recebe a vista nova.
    Completed {
        /// A peça.
        piece: u32,
        /// Onde ela terminou, se saiu do lugar.
        to: Option<Point>,
        /// O salto dela, para o Mestre decidir a queda.
        drops: Vec<(u32, JumpDown)>,
        /// As portas que ela mudou, com o barulho e a peça no vão; por onde andou; e em `going`, só as ordens que viram a
        /// ida à marca, porque ela saiu da vista ou a porta tapou o alvo.
        more: TickMore,
    },
    /// `desfeito`: o evento desfeito.
    Reverted {
        /// O evento.
        seq: u64,
    },
    /// `restaurado`: o evento desfeito que voltou a valer.
    Restored {
        /// O evento.
        seq: u64,
    },
    /// `peca_devolvida`: uma peça só voltou a como estava, pelo desfazer ou pelo refazer dela. O estado inteiro vai no
    /// evento, com o tempo já acertado para o Tick de agora. É do Mestre: o jogador só recebe a vista nova.
    PieceBack {
        /// A peça.
        piece: u32,
        /// A mudança que se desfez ou se refez, pelo primeiro evento dela.
        seq: u64,
        /// Refez, em vez de desfazer.
        redo: bool,
        /// A peça depois do gesto. `None` se ela sai do tabuleiro.
        state: Option<Box<PieceState>>,
        /// As ordens das outras que viram a ida à marca, porque esta saiu da vista ou não dá mais vista ao alvo. Só
        /// [`Going::ToMark`].
        going: Vec<Going>,
    },
    /// `escondida`: a peça sai da vista dos jogadores; com `mark`, a que o grupo via deixa a marca. Versão 2.
    Hidden {
        /// A peça.
        piece: u32,
        /// Deixar a marca.
        mark: bool,
    },
    /// `mostrada`: a peça volta à regra da visão. Versão 2.
    Shown {
        /// A peça.
        piece: u32,
    },
    /// `aliado`: o NPC passa a dar vista ao grupo, com a escolha das intenções. Versão 2.
    Allied {
        /// A peça.
        piece: u32,
        /// O grupo vê as intenções.
        shows_intents: bool,
    },
    /// `sem_aliado`: o NPC deixa de ser aliado. Versão 2.
    Unallied {
        /// A peça.
        piece: u32,
    },
    /// `vida`: a Vida com que a peça ficou, e o gesto que a mudou. Quem chega a 0 desmaia, e a ação e a ordem dela acabam. É só do
    /// Mestre. Versão 2.
    HpSet {
        /// A peça.
        piece: u32,
        /// O dano ou a cura; `None` no ajuste.
        gesture: Option<HpGesture>,
        /// A Vida de agora; `None` se o ajuste a tirou.
        hp: Option<Wounds>,
        /// Ela desmaiou de pé, e caiu.
        fell: bool,
    },
    /// `nao_desmaia`: a peça passa a não desmaiar em 0, ou volta a desmaiar. É só do Mestre. Versão 2.
    StaysUpSet {
        /// A peça.
        piece: u32,
        /// Não desmaia.
        on: bool,
        /// Desligado com a Vida em 0 ou menos: ela desmaiou de pé, e caiu.
        fell: bool,
        /// Ligado em quem estava desmaiada: onde ela ficou de pé. `None` se não havia lugar, ou se não era o caso.
        up: Option<Point>,
    },
    /// `vida_dos_inimigos`: o grupo passa a ver a Vida das peças do Mestre, ou deixa de ver. Não é de peça nenhuma. Versão 2.
    FoesShown {
        /// O grupo a vê.
        on: bool,
    },
    /// `condicao`: uma condição marcada, à vista do grupo ou não, ou tirada (`None`). É só do Mestre. Versão 2.
    ConditionSet {
        /// A peça.
        piece: u32,
        /// O `id` do catálogo.
        id: String,
        /// Se o grupo a vê.
        shown: Option<bool>,
    },
    /// `esbarrou`: a rota do jogador parou numa peça ou numa porta fechada que o grupo não vê (ADR 0018, item 11).
    /// Vem depois da `movida` cortada, ou sozinho se a peça nem saiu do lugar. É do Mestre: não muda o estado e não
    /// é narrado. Versão 2.
    Bumped {
        /// A peça do jogador.
        piece: u32,
        /// Em que ela esbarrou.
        into: Bump,
        /// Onde a peça do jogador parou.
        pos: Point,
    },
    /// `despencou`: quem caiu da parede ou do teto com o evento logo antes, que o derrubou, desmaiou ou tirou o apoio. É do Mestre, e não é
    /// narrado. Versão 2.
    Fell {
        /// As quedas, em ordem de peça.
        falls: Vec<Fall>,
    },
    /// `esbarroes_omitidos`: quantos `esbarrou` o fechamento do Tick deixou de fora, por não caberem. Vem no fim dos
    /// eventos dele. É do Mestre, como o `esbarrou`: não muda o estado e não é narrado. Versão 2.
    BumpsOmitted {
        /// Quantos eventos `esbarrou` (a mesma peça pode contar mais de uma vez), de 1 em diante.
        count: u32,
    },
}

impl EventKind {
    /// É um golpe numa porta ou num objeto: a tela do Mestre lhe dá o botão de desfazer.
    pub fn is_blow_on_things(&self) -> bool {
        matches!(self, Self::DoorStruck { .. } | Self::ObjectStruck { .. })
    }

    /// A versão do tipo: 2 para os da fatia d2, 1 para os outros.
    pub fn version(&self) -> u8 {
        match self {
            Self::Hidden { .. }
            | Self::Shown { .. }
            | Self::Allied { .. }
            | Self::Unallied { .. }
            | Self::DoorAdjusted { .. }
            | Self::DoorStruck { .. }
            | Self::ObjectSet { .. }
            | Self::ObjectStruck { .. }
            | Self::Bumped { .. }
            | Self::Fell { .. }
            | Self::Downed { .. }
            | Self::Stood { .. }
            | Self::HpSet { .. }
            | Self::FoesShown { .. }
            | Self::StaysUpSet { .. }
            | Self::ConditionSet { .. }
            | Self::BumpsOmitted { .. } => 2,
            _ => EVENT_VERSION,
        }
    }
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
    /// A rota termina sobre uma aliada de pé: dá para atravessar, e não para parar ali.
    OnAlly,
    /// O caminho não sobe ou não desce ali (CB10).
    Climb(ClimbRefusal),
    /// O custo do caminho passa do limite.
    TooLong,
    /// O relógio recusou.
    Clock(ClockRefusal),
    /// A porta recusou.
    Door(DoorRefusal),
    /// O objeto recusou.
    Object(ObjectRefusal),
    /// A peça não alcança a porta.
    Reach,
    /// O jogador age na porta com uma peça.
    NeedsPiece,
    /// O número do evento passaria do limite.
    Overflow,
    /// A peça já está no relógio.
    AlreadyIn,
    /// A mesma peça veio duas vezes.
    Repeated,
    /// A rolagem está vazia, ou o 1d6 passa de 6.
    BadRoll,
    /// A ordem tem passo, caminho ou alvo fora do limite.
    BadOrder,
    /// A fase da peça não deixa andar agora.
    Move(MoveRefusal),
    /// Desfazer e refazer pedem o histórico ([`undo`] e [`restore`]).
    NeedsHistory,
    /// O histórico não casa com o instantâneo.
    BadHistory,
    /// O último evento que ainda vale está no instantâneo dado ou antes: refaça de um mais antigo.
    OlderBase,
    /// Não há o que desfazer.
    NothingToUndo,
    /// Só o último evento que ainda vale se desfaz.
    NotLast,
    /// O desfazer e o refazer não se desfazem.
    UndoUndo,
    /// São mais de 256 eventos para desfazer de uma vez: um fechamento do Tick inteiro sempre cabe.
    TooManyToUndo,
    /// Não há o que refazer: nada foi desfeito, ou algo novo aconteceu depois.
    NothingToRedo,
    /// Só o último evento desfeito se refaz.
    NotLastUndone,
    /// O histórico é longo demais para procurar nele a mudança de uma peça ([`super::PIECE_LOG_BYTES_MAX`]).
    LongHistory,
    /// Outra peça está no lugar para onde a peça voltaria.
    TakenBy {
        /// Quem está lá.
        piece: u32,
    },
    /// A peça está na parede ou no teto, e isso só se faz do chão; ou a ordem mira uma que está.
    OffTheFloor,
    /// A peça não tem ordem de andar nem ação em curso.
    NothingToComplete,
    /// A peça já está escondida.
    AlreadyHidden,
    /// A peça não está escondida.
    NotHidden,
    /// A peça de jogador não se esconde (até a vista por jogador) nem é aliada (já é do grupo).
    PlayerPiece,
    /// O NPC já é aliado, com a mesma escolha das intenções.
    AlreadyAlly,
    /// O NPC não é aliado.
    NotAlly,
    /// A peça já está Caída.
    AlreadyDown,
    /// A peça já está de pé.
    AlreadyUp,
    /// O enxame não cai.
    SwarmStays,
    /// Levantar-se se pede pela intenção própria ([`Intent::Stand`]), e não se declara.
    StandByGesture,
    /// A peça não tem Vida anotada.
    NoHp,
    /// O dano ou a cura passa do limite, ou é zero.
    BadHp,
    /// A Vida já está assim: não há o que fechar, ou o ajuste é o que ela tem.
    SameHp,
    /// O `id` da condição não tem a forma de um.
    BadCondition,
    /// A peça já tem [`super::CONDITIONS_MAX`] condições.
    TooManyConditions,
    /// A condição já está marcada assim.
    SameCondition,
    /// A peça não tem essa condição.
    NoCondition,
    /// O "não desmaia" já está assim.
    SameStaysUp,
    /// A peça está desmaiada, e não age.
    Fainted,
    /// A Vida dos inimigos já está à vista, ou já não está.
    SameFoesShown,
    /// Há uma peça no vão da porta que se quer fechar, e o grupo a vê.
    InGap,
    /// Com o chão na vista: a peça já está encostada no chão que a barra, e não sai do lugar. Não diz o que é.
    NoWay,
}

impl fmt::Display for Refusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Clock(r) => r.fmt(f),
            Self::Door(r) => f.write_str(r.text()),
            Self::Object(r) => f.write_str(r.text()),
            Self::Move(r) => r.fmt(f),
            Self::TakenBy { piece } => {
                write!(f, "a peça {piece} está no lugar para onde ela voltaria")
            }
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
                Self::OnAlly => "não dá para parar em cima de um aliado",
                Self::Climb(_) => "o caminho não sobe ou não desce ali",
                Self::TooLong => "o caminho é longo demais",
                Self::Reach => "a peça não alcança a porta",
                Self::NeedsPiece => "escolha uma peça",
                Self::AlreadyIn => "a peça já está na luta",
                Self::Repeated => "a mesma peça veio duas vezes",
                Self::BadRoll => "a rolagem está vazia ou o 1d6 passa de 6",
                Self::BadOrder => "a ordem tem passo, caminho ou alvo fora do limite",
                Self::NeedsHistory => "desfazer pede o histórico",
                Self::BadHistory => "o histórico não casa com o instantâneo",
                Self::OlderBase => {
                    "o evento a desfazer está antes do instantâneo: refaça de um mais antigo"
                }
                Self::NothingToUndo => "não há o que desfazer",
                Self::NotLast => "só o último evento que ainda vale se desfaz",
                Self::UndoUndo => "desfazer não se desfaz",
                Self::TooManyToUndo => {
                    "são eventos demais para desfazer de uma vez: desfaça um por um"
                }
                Self::NothingToRedo => "não há o que refazer",
                Self::NotLastUndone => "só o último evento desfeito se refaz",
                Self::LongHistory => {
                    "faz tempo demais que nada mexe nesta peça: desfaça por todos, ou acerte-a no modo livre"
                }
                Self::OffTheFloor => "isso só se faz com as peças no chão",
                Self::NothingToComplete => "a peça não tem ordem nem ação para completar",
                Self::AlreadyDown => "a peça já está caída",
                Self::AlreadyUp => "a peça já está de pé",
                Self::SwarmStays => "o enxame não cai",
                Self::StandByGesture => "levantar-se tem gesto próprio, e não se declara",
                Self::AlreadyHidden => "a peça já está escondida",
                Self::NotHidden => "a peça não está escondida",
                Self::PlayerPiece => "a peça de jogador não se esconde nem é aliada",
                Self::AlreadyAlly => "a peça já é aliada assim",
                Self::NotAlly => "a peça não é aliada",
                Self::NoHp => "a peça não tem Vida anotada",
                Self::BadHp => "o dano ou a cura está fora do limite",
                Self::SameHp => "a Vida da peça já está assim",
                Self::BadCondition => "essa condição não existe",
                Self::TooManyConditions => "a peça já tem 16 condições",
                Self::SameCondition => "a peça já tem essa condição",
                Self::NoCondition => "a peça não tem essa condição",
                Self::SameStaysUp => "a peça já está assim",
                Self::Fainted => "a peça está desmaiada",
                Self::SameFoesShown => "a Vida dos inimigos já está assim",
                Self::InGap => "há alguém no vão da porta",
                Self::NoWay => "a peça não passa dali",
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
    /// O desfeito não se aplica sozinho: o estado se refaz pelo histórico ([`replay`]).
    NeedsHistory,
    /// O histórico desfaz um evento do instantâneo dado ou de antes: refaça de um mais antigo.
    OlderBase,
}

impl fmt::Display for ApplyError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Version => "a versão do evento é desconhecida",
            Self::Seq => "o evento não é o seguinte",
            Self::MapMismatch => "o mapa não é o do combate",
            Self::Mismatch => "o evento não casa com o estado",
            Self::NeedsHistory => "o desfeito se aplica pelo histórico",
            Self::OlderBase => "o histórico desfaz um evento do instantâneo ou de antes",
        })
    }
}

impl std::error::Error for ApplyError {}

/// A peça que quem pede pode usar: o Mestre, qualquer uma que exista; o jogador, só a dele, com a mesma recusa
/// para a de outro e a que não existe.
pub(super) fn own(board: &Board, role: Role, piece: u32) -> Result<&Piece, Refusal> {
    match role {
        Role::Master => board.pieces.get(piece).ok_or(Refusal::UnknownPiece),
        Role::Player(m) => board
            .pieces
            .get(piece)
            .filter(|p| p.owner == Owner::Player(m))
            .ok_or(Refusal::NotYours),
    }
}

pub(super) fn master(role: Role) -> Result<(), Refusal> {
    if role == Role::Master {
        Ok(())
    } else {
        Err(Refusal::MasterOnly)
    }
}

/// O relógio aceita o evento? Confere numa cópia.
pub(super) fn clock(board: &Board, map: &Map, event: ClockEvent) -> Result<EventKind, Refusal> {
    if let ClockEvent::OffBeat { piece, .. } = event
        && silent(board, map, piece)
        && let Some(phase) = board.clock.phase(piece)
    {
        return Err(Refusal::Clock(ClockRefusal::NoOffBeatNow(phase)));
    }
    board.clock.clone().apply(event).map_err(Refusal::Clock)?;
    Ok(EventKind::Clock(event))
}

/// A peça abre ou fecha uma porta secreta que o grupo não conhece: na vista, ela aparece livre, e nada do que ela faz na
/// porta fica no tempo dela.
fn silent(board: &Board, map: &Map, piece: u32) -> bool {
    matches!(board.clock.action(piece), Some(Action { kind: ActionKind::Door { wall, .. }, .. })
        if board.doors.unknown(map, wall))
}

/// O evento do relógio no estado. Quem está numa porta secreta que o grupo não conhece não age fora de hora, porque a
/// dívida correria noutro Tick, e a desistência dela não fica marcada.
///
/// A ação na porta, que o relógio recusa a quem a declara, começa aqui para a peça livre que já está ao alcance dela. Ela
/// tira a ordem que a peça ainda tenha: é a que o grupo não vê ([`hides_order`]), porque antes da ação vem a de parar para
/// as outras. A de parar fica, e assim, numa secreta, o grupo vê só essa.
fn apply_clock(board: &mut Board, map: &Map, event: ClockEvent) -> bool {
    if let ClockEvent::Declare { piece, .. } = event
        && vitals::is_faint(board, piece)
    {
        return false;
    }
    if let ClockEvent::Declare { piece, action } = event
        && let ActionKind::Door { wall, what } = action.kind
    {
        let fits = action.timing == what.timing()
            && board.clock.phase(piece) == Some(TimingPhase::Idle)
            && may_use(board, map, piece, (wall, what))
            && board
                .pieces
                .get(piece)
                .is_some_and(|p| touches(board, map, piece, p, wall));
        let silent = board.doors.unknown(map, wall);
        let starts = fits && board.clock.start(piece, action, silent);
        if starts && !board.orders.get(piece).is_none_or(halts) {
            board.orders.remove(piece);
        }
        return starts;
    }
    if let ClockEvent::Declare { piece, action } = event
        && action.kind == ActionKind::Stand
        && (action != prone::STAND || board.pieces.get(piece).is_none_or(|p| p.standing))
    {
        return false;
    }
    let quiet = match event {
        ClockEvent::OffBeat { piece, .. } if silent(board, map, piece) => return false,
        ClockEvent::GiveUp { piece } => silent(board, map, piece).then_some(piece),
        _ => None,
    };
    let gave_up = |piece| board.clock.piece(piece).and_then(|t| t.gave_up_at);
    let before = quiet.and_then(gave_up);
    let fits = board.clock.apply(event).is_ok();
    if let Some(piece) = quiet.filter(|_| fits) {
        board.clock.forget_gave_up(piece, before);
    }
    fits
}

/// A peça, posta em `at`, alcança a porta ou a janela do muro `wall`, e pode abri-la ou fechá-la: onde ela está, na
/// luta, a ordem de usar não precisa de caminho. `false` para o muro e a secreta que o grupo não conhece, se a peça é de
/// jogador. Com o tabuleiro da vista ([`preview::board_of`](super::preview::board_of)) e o mapa dos jogadores, vale para
/// a tela deles.
pub fn reaches_door(board: &Board, map: &Map, (piece, at): (u32, Point), wall: usize) -> bool {
    let map = &*board.objects.furnish(map);
    let near = |p: &Piece| touches(board, map, piece, &Piece { pos: at, ..*p }, wall);
    may_use(board, map, piece, (wall, DoorUse::Open)) && board.pieces.get(piece).is_some_and(near)
}

/// O [`reaches_door`] da janela: a peça, posta em `at`, a alcança e pode passar por ela.
pub fn reaches_window(board: &Board, map: &Map, (piece, at): (u32, Point), wall: usize) -> bool {
    let map = &*board.objects.furnish(map);
    let near = |p: &Piece| touches(board, map, piece, &Piece { pos: at, ..*p }, wall);
    may_use(board, map, piece, (wall, DoorUse::Pass)) && board.pieces.get(piece).is_some_and(near)
}

/// A peça `p`, onde está, alcança a porta do muro `wall`, como no gesto da porta ([`reaches_opening`]).
fn touches(board: &Board, map: &Map, piece: u32, p: &Piece, wall: usize) -> bool {
    let actor = if is_player(board, piece) {
        DoorActor::Player
    } else {
        DoorActor::Npc
    };
    let reach = touch_reach(p.support, p.height, p.reach);
    let who = viewer(board, (map, &map.ground()), (piece, p));
    reaches_opening(map, &board.doors, actor, who, reach, wall).unwrap_or(false)
}

/// Alguma peça que o grupo acompanha alcança com a mão a porta do muro `wall`. É o alcance da recusa de quem não tem a chave.
pub(super) fn at_hand(board: &Board, map: &Map, wall: usize) -> bool {
    let mut pieces = board.pieces.iter();
    pieces.any(|(&id, p)| tells(board, id) && touches(board, map, id, p, wall))
}

/// A peça que saiu do alcance da porta no Preparo perde a ação. No Tick da Ação, não: a porta muda.
fn out_of_reach(board: &mut Board, map: &Map, piece: u32) {
    let Some(ActionKind::Door { wall, .. }) = board.clock.action(piece).map(|a| a.kind) else {
        return;
    };
    let near = |p: &Piece| touches(board, map, piece, p, wall);
    if board.clock.phase(piece) == Some(TimingPhase::Windup)
        && !board.pieces.get(piece).is_some_and(near)
    {
        board.clock.stop(piece);
    }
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
///
/// O enxame paga também a subida dos muros baixos por cima dos quais passa ([`crate::low`]), entre os que barram o `role`.
fn measure(
    (board, map, ground): (&Board, &Map, &Ground),
    role: Role,
    p: &Piece,
    route: &[Point],
) -> Result<u64, Refusal> {
    let flat = check_path(p.pass_radius(), route, &[], &[], &map.difficult())
        .map_err(|_| Refusal::TooLong)?;
    let mut over: u64 = 0;
    if p.swarm.is_some() {
        // o sem topo não se sobe: ou recusa a rota, ou é a porta que o jogador não vê, e o preço é o que ele já sabia
        let mut walls = walls_for(board, map, role != Role::Master, &[]);
        walls.retain(|w| w.top < i32::MAX);
        let astride = Astride::new(p.pass_radius(), p.pos, &walls);
        for (k, w) in route.windows(2).enumerate() {
            let walls = astride.barring(&route[..=k], &walls);
            let leg = over_walls(p.pass_radius(), (w[0], w[1]), &walls, Some(ground));
            over = leg
                .climbs
                .iter()
                .fold(over, |acc, c| acc.saturating_add(c.1));
        }
    }
    Ok(flat
        .saturating_add(over)
        .saturating_add(ground.climb_cost(p.body().climber(), route))
        .saturating_sub(ground.descent_gain(route)))
}

/// Os muros que barram, com as portas de agora; com `hide` (o jogador, e o Tick para todos), a porta secreta
/// não revelada barra como o muro que o jogador vê, mesmo aberta. As portas de `open` contam como abertas: as
/// fechadas que o jogador não vê, que cortam a rota em vez de recusá-la.
///
/// A porta e a janela saem de altura cheia, para barrarem também o enxame, que passa por cima do muro baixo. A secreta
/// não revelada que barra fica com a altura do mapa, para o Mestre também: é o muro que o jogador vê, e o Tick, que
/// vale para todos, a toma assim. Se ele a pudesse distinguir do muro, a rota a contaria.
pub(super) fn walls_for(board: &Board, map: &Map, hide: bool, open: &[usize]) -> Vec<Wall> {
    let opening = |wall: usize| map.openings().iter().find(|o| o.wall() == wall);
    let hidden = |d: &DoorNow| !d.revealed && opening(d.wall).is_some_and(|o| o.secret());
    let doors = board.doors.all();
    let states: Vec<(usize, DoorState)> = doors
        .iter()
        .map(|d| {
            let state = if hide && hidden(d) {
                DoorState::Closed
            } else if open.contains(&d.wall) {
                DoorState::Open
            } else {
                d.state
            };
            (d.wall, state)
        })
        .collect();
    map.walls_with_doors(&states, &|wall| {
        doors.iter().any(|d| d.wall == wall && !hidden(d))
    })
}

/// Os muros `walls` sem o muro `w` do mapa: a janela por onde a peça passa.
pub(super) fn minus_wall(mut walls: Vec<Wall>, w: &Wall) -> Vec<Wall> {
    let same = |x: &Wall| (x.a(), x.b(), x.thickness()) == (w.a(), w.b(), w.thickness());
    if let Some(k) = walls.iter().position(same) {
        walls.remove(k);
    }
    walls
}

/// O mapa com os objetos que quem pede conhece: para o Mestre, todos; para o jogador, os que o grupo vê agora. Os outros não
/// recusam a rota, porque a recusa contaria que estão ali: cortam-na no contato, como a peça que ele não vê.
struct Known<'a> {
    /// O mapa com os objetos conhecidos no lugar.
    map: Cow<'a, Map>,
    /// O mesmo, sobre o mapa sem o chão ([`Shown`]).
    shown: Option<Cow<'a, Map>>,
    /// Os lados dos que não se veem, com o número do objeto.
    unseen: Vec<(u32, Wall)>,
}

impl<'a> Known<'a> {
    fn new(
        board: &Board,
        map: &'a Map,
        role: Role,
        group: &dyn Fn() -> Seen,
        shown: Option<&'a Map>,
    ) -> Self {
        // sem objeto no tabuleiro não se calcula a vista
        let any = !map.objects().is_empty() || !board.objects.is_empty();
        let seen = (any && role != Role::Master).then(|| group().objects);
        let knows = |id: u32| seen.as_ref().is_none_or(|s| s.contains(&id));
        Self {
            map: board.objects.furnish_onto(map, map, &knows),
            shown: shown.map(|m| board.objects.furnish_onto(map, m, &knows)),
            unseen: match &seen {
                Some(_) => board.objects.bars(map, &|id| !knows(id)),
                None => Vec::new(),
            },
        }
    }
}

/// Em que a rota do jogador esbarrou (o `em` do `esbarrou`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Bump {
    /// A peça de número dado (`{"peca": n}`).
    Piece(u32),
    /// A porta fechada do muro dado, no número do mapa do Mestre (`{"muro": n}`).
    Wall(usize),
    /// O objeto de número dado (`{"objeto": n}`).
    Object(u32),
}

/// Uma peça de pé como círculo, com o número.
type Numbered = (u32, Shape);

/// As outras peças que barram a peça `p`, de número `id`, com o número, como círculos (a caída não barra, CB5, nem o
/// enxame, que também não é barrado).
///
/// Quem está na parede ou no teto só barra se desce até a altura da peça, que está no chão; na parede, com o corpo que sai dela.
pub(super) fn blockers(board: &Board, map: &Map, id: Option<u32>, p: &Piece) -> Vec<Numbered> {
    let ground = OnceCell::new();
    let shape = |other: u32, q: &Piece| {
        if !climbs::is_up(board, other) {
            return Shape::circle(q.pos, q.radius).ok();
        }
        let ground = ground.get_or_init(|| map.ground());
        let v = viewer(board, (map, ground), (other, q));
        let low = v.span(Some(ground)).0;
        let reaches = low < ground.surface_ceil(q.pos).saturating_add(p.height);
        reaches.then(|| v.plan_shape()).flatten()
    };
    let others = board.pieces.iter();
    others
        .filter(|&(&other, q)| Some(other) != id && p.blocked_by(q))
        .filter_map(|(&other, q)| Some((other, shape(other, q)?)))
        .collect()
}

/// A rota passa pelos muros, pelas peças de pé e pelo chão. Para o jogador, só as peças e as portas que o grupo vê
/// agora ([`Seen`]) recusam; a peça que ele não vê, escondida ou não, e a porta fechada que ele não vê cortam a
/// rota no contato ([`cut`], ADR 0018, item 11). A aliada de pé, do mesmo lado, deixa passar, mas a peça não termina
/// sobre ela: a que o grupo vê recusa a rota que termina ali, e a que ele não vê a faz parar antes. Devolve a rota
/// andada e o que ela esbarrou, se esbarrou. Com `window`, a rota é a de quem passa por essa janela, que então não barra.
fn passes(
    board: &Board,
    known: &Known<'_>,
    (ground, group): (&Ground, &dyn Fn() -> Seen),
    role: Role,
    (id, p): (u32, &Piece),
    (route, window): (&[Point], Option<&Wall>),
    shown: Option<&Map>,
) -> Result<(Vec<Point>, Option<Bump>), Refusal> {
    let map = &*known.map;
    let others = blockers(board, map, Some(id), p);
    let (refuse, unseen, shut): (Vec<Numbered>, Vec<Numbered>, Vec<usize>) = match role {
        Role::Master => (others, Vec::new(), Vec::new()),
        Role::Player(_) => {
            let now = group();
            let (refuse, unseen) = others
                .into_iter()
                .partition(|(o, _)| now.pieces.contains(o));
            // a porta fechada fora da vista; a janela barra sempre, e a secreta escondida é muro
            let shut = board
                .doors
                .all()
                .iter()
                .filter(|d| d.state == DoorState::Closed && !now.doors.contains(&d.wall))
                .filter(|d| {
                    map.openings().iter().any(|o| {
                        o.wall() == d.wall
                            && o.kind() == OpeningKind::Door
                            && (d.revealed || !o.secret())
                    })
                })
                // a que se fechou com a peça no vão está sob ela: é muro, de que ela sai ([`Astride`])
                .filter(|d| {
                    let door = map.walls().get(d.wall);
                    door.is_none_or(|w| !on_line(p.pass_radius(), p.pos, w))
                })
                .map(|d| d.wall)
                .collect();
            (refuse, unseen, shut)
        }
    };
    let ally = |&(o, _): &Numbered| board.pieces.get(o).is_some_and(|q| q.side == p.side);
    let (friends, refuse): (Vec<Numbered>, Vec<Numbered>) = refuse.into_iter().partition(ally);
    let (hidden, unseen): (Vec<Numbered>, Vec<Numbered>) = unseen.into_iter().partition(ally);
    let shapes: Vec<Shape> = refuse.iter().map(|&(_, s)| s).collect();
    let walls_in = |map: &Map| {
        let walls = walls_for(board, map, role != Role::Master, &shut);
        match window {
            Some(w) => minus_wall(walls, w),
            None => walls,
        }
    };
    let real = ground;
    let level = shown.map(Map::ground);
    let ground = level.as_ref().unwrap_or(real);
    let mut walls = walls_in(shown.unwrap_or(map));
    if shown.is_some() && p.swarm.is_some() {
        // o enxame passa por cima do muro baixo: o que o grupo já mediu corta, e o outro barra como o de altura cheia
        walls.retain(|w| w.heights().is_none());
    }
    let refused = |(leg, e): (usize, PathRefusal)| match e {
        PathRefusal::Blocked { segment, .. } => Refusal::Blocked {
            segment: segment.saturating_add(u32::try_from(leg).unwrap_or(u32::MAX)),
        },
        PathRefusal::Overflow => Refusal::TooLong,
    };
    let astride = Astride::new(p.pass_radius(), p.pos, &walls);
    // o enxame passa por cima dos muros baixos e não para em nenhum, e peça nenhuma o barra
    let low = p.swarm.is_some().then_some(ground);
    if low.is_some() {
        let barred = |(leg, w): (usize, &[Point])| {
            let walls = astride.barring(&route[..=leg], &walls);
            !fits(p.pass_radius(), (w[0], w[1]), &walls, low)
        };
        if let Some(leg) = route.windows(2).enumerate().position(barred) {
            return Err(Refusal::Blocked {
                segment: u32::try_from(leg).unwrap_or(u32::MAX),
            });
        }
    } else if astride.is_empty() {
        check_path(p.pass_radius(), route, &walls, &shapes, &[]).map_err(|e| refused((0, e)))?;
    } else {
        for (leg, w) in route.windows(2).enumerate() {
            let walls = astride.barring(&route[..=leg], &walls);
            check_path(p.pass_radius(), w, &walls, &shapes, &[]).map_err(|e| refused((leg, e)))?;
        }
    }
    if let Some(&end) = route.last()
        && on_top(p.radius, end, &friends).next().is_some()
    {
        return Err(Refusal::OnAlly);
    }
    ground
        .check_climb(p.body().steps(), route)
        .map_err(Refusal::Climb)?;
    // o chão de verdade não recusa: corta
    let kept: Vec<Point>;
    let route = if shown.is_some() {
        walls = walls_in(map);
        kept = until_barred(p, (map, real), &walls, route);
        &kept
    } else {
        route
    };
    let low = low.map(|_| real);
    let doors = shut.iter();
    let doors = doors.filter_map(|&w| map.walls().get(w).map(|x| (Bump::Wall(w), *x)));
    let objects = known.unseen.iter().map(|&(id, w)| (Bump::Object(id), w));
    let doors: Vec<(Bump, Wall)> = doors.chain(objects).collect();
    Ok(cut(
        p.pass_radius(),
        route,
        (&walls, &shapes, low),
        (&unseen, &doors),
        (&friends, &hidden),
    ))
}

/// A rota da peça `p` até o que a barra no chão: o desnível que ela não sobe nem desce, a beira e, para o enxame, o muro baixo.
/// Para no último ponto inteiro a que se chega em reta do começo do trecho, como no Tick. Só com um ponto, ela não sai do lugar.
fn until_barred(
    p: &Piece,
    (map, ground): (&Map, &Ground),
    walls: &[Wall],
    route: &[Point],
) -> Vec<Point> {
    let (radius, steps) = (p.pass_radius(), p.body().steps());
    let mut out: Vec<Point> = route.first().copied().into_iter().collect();
    let astride = Astride::new(radius, p.pos, walls);
    for (leg, w) in route.windows(2).enumerate() {
        let (a, b) = (w[0], w[1]);
        let full = length_millis(b.x() - a.x(), b.y() - a.y());
        let free = |to: u64| prefix_free(radius, a, b, to, full, map.edges());
        let by_ground = ground
            .climb_block(steps, a, b)
            .map(|(t, upto, _)| walked_limit(t, upto, full));
        let by_edge = (!free(full)).then(|| {
            let (mut lo, mut hi) = (0, full);
            while hi - lo > 1 {
                let mid = lo + (hi - lo) / 2;
                if free(mid) {
                    lo = mid;
                } else {
                    hi = mid;
                }
            }
            lo
        });
        let by_low = p
            .swarm
            .and_then(|_| over_walls(radius, (a, b), walls, Some(ground)).stop);
        let Some(mut at) = [by_ground, by_edge, by_low].into_iter().flatten().min() else {
            out.push(b);
            continue;
        };
        // o ponto arredondado pode sair da reta para dentro do que barra, ou de um muro em que ela só encosta
        let walls = astride.barring(&route[..=leg], walls);
        let stands = |q: Point| {
            ground.check_climb(steps, &[a, q]).is_ok()
                && match p.swarm {
                    Some(_) => fits(radius, (a, q), &walls, Some(ground)),
                    None => check_path(radius, &[a, q], &walls, &[], &[]).is_ok(),
                }
        };
        let stop = loop {
            let q = lerp(a, b, at, full);
            if q == a || stands(q) {
                break q;
            }
            match prev_turn(a, b, at, full) {
                Some(before) => at = before,
                None => break a,
            }
        };
        if stop != a {
            out.push(stop);
        }
        break;
    }
    out
}

/// As peças de `list` que a de raio `radius` parada em `at` invade.
pub(super) fn on_top(radius: i32, at: Point, list: &[Numbered]) -> impl Iterator<Item = u32> + '_ {
    let me = Shape::circle(at, radius).ok();
    list.iter()
        .filter(move |(_, s)| me.is_some_and(|me| me.overlaps(*s)))
        .map(|&(id, _)| id)
}

/// O ponto a `j / n` do trecho de `a` a `b`, arredondado ao centímetro mais perto.
fn along(a: Point, b: Point, j: i64, n: i64) -> Point {
    let step = |from: i32, to: i32| {
        let d = i64::from(to) - i64::from(from);
        let v = i64::from(from) + (2 * d * j + n).div_euclid(2 * n);
        i32::try_from(v).unwrap_or(from)
    };
    Point::new(step(a.x(), b.x()), step(a.y(), b.y())).unwrap_or(a)
}

/// A porta fora da vista como ela barra com folga: sem as pontas encostadas num muro que o jogador vê (`walls`).
/// Cada ponta sobre o eixo de um muro recua, pela porta, até o primeiro ponto inteiro a 2 cm ou mais dele, a
/// distância da parada: do outro lado do muro, a folga não alcança a porta. `None` se não sobra porta.
///
/// Só vale o muro pelo menos tão grosso quanto a porta: a ponta redonda dela sobra para fora de um muro mais fino,
/// e ali a folga é o que impede o ponto arredondado de terminar sobre a porta.
fn trimmed(door: Wall, walls: &[Wall]) -> Option<Wall> {
    let near = |q: Point| {
        walls.iter().any(|w| {
            w.thickness >= door.thickness
                && dist2_segment_segment(q, q, w.a, w.b).cmp_int(4) == Ordering::Less
        })
    };
    let n = (door.b.x() - door.a.x())
        .abs()
        .max((door.b.y() - door.a.y()).abs());
    let n = i64::from(n);
    let at = |j: i64| along(door.a, door.b, j, n.max(1));
    let first = (0..=n).find(|&j| !near(at(j)))?;
    let last = (0..=n).rev().find(|&j| !near(at(j)))?;
    (first < last).then(|| Wall {
        a: at(first),
        b: at(last),
        ..door
    })
}

/// O eixo com `cm` de folga de cada lado (em dobro na espessura).
fn thicker(w: Wall, cm: i32) -> Wall {
    Wall {
        thickness: w.thickness.saturating_add(2 * cm),
        ..w
    }
}

/// O que barra a rota do jogador sem ele ver, como eixo com espessura.
struct Bar {
    what: Bump,
    /// A peça ou a porta inteira.
    whole: Wall,
    /// A parte que barra com folga: a peça inteira, ou a porta sem as pontas encostadas nos muros ([`trimmed`]).
    loose: Option<Wall>,
}

impl Bar {
    /// Os eixos que a rota não pode invadir para ficar a `cm` da que barra: a parte com folga, engordada, e a porta
    /// inteira, sem folga.
    fn padded(&self, cm: i32) -> impl Iterator<Item = Wall> + '_ {
        let door = (!matches!(self.what, Bump::Piece(_))).then_some(self.whole);
        self.loose.map(|w| thicker(w, cm)).into_iter().chain(door)
    }
}

/// A rota da peça de raio `radius` até o primeiro contato com uma das peças `others` ou das portas `doors` (as que
/// o jogador não vê), e o que ela esbarrou. Sem contato, a rota inteira e nada.
///
/// O que o jogador não vê barra com 1 cm de folga, pela rota exata (`prefix_free`, em frações, sem arredondar): a
/// rota bate na peça ou na porta de que o trecho exato passa a menos de 1 cm de encostar, e o esbarrão é a
/// que faz a peça parar antes, entre as que batem no primeiro passo de 1 cm do eixo mais longo em que alguma bate
/// (no empate, a primeira em ordem de número, as peças antes das portas). A peça para no ponto inteiro do último
/// passo cujo pedaço exato fica a 2 cm ou mais de encostar nela. A folga não atravessa o muro que o jogador vê: a
/// porta barra com folga sem as pontas encostadas nele ([`trimmed`]), e inteira no contato exato. Como o ponto
/// arredondado sai no máximo 0,71 cm da reta, nem ele nem a reta até ele chegam a 1 cm do que o jogador não vê, e a
/// parada não depende do que a rota não bateu: a escondida que passa rente, de um lado ou do outro, ou barra (com a
/// folga) ou não muda nada. A peça parada fica a mais de 1 cm de
/// encostar, livre para a rota seguinte. O recuo, um passo de cada vez, é só pelos muros `walls` e pelas peças
/// `fixed` que o jogador vê.
///
/// A colada, a peça ou a porta fora da vista que já está a menos de 1 cm de encostar no começo da rota (posta ali
/// pelo Mestre, ou pelo fechamento do Tick), barra o ponto inteiro: a peça para no passo anterior ao primeiro cujo
/// ponto inteiro a invadiria, e o esbarrão é ela. Assim a peça pode se afastar da colada, como no Tick, e nunca
/// termina sobre ela; a colada que não barra não muda nada.
///
/// O enxame, que passa por cima do muro baixo sem parar nele, traz em `low` o chão.
///
/// Ninguém termina sobre uma aliada, das que o jogador vê (`friends`) ou não (`hidden`): se a parada, ou o fim da rota,
/// cai sobre uma, a peça volta pela rota, de passo em passo, até o último ponto a 2 cm ou mais de encostar em todas
/// elas. O começo da rota sempre serve. O esbarrão é o de quem a fez
/// parar onde parou: a última que só o jogador não vê e que recusou um ponto da volta, ou o que cortou a rota.
fn cut(
    radius: i32,
    route: &[Point],
    (walls, fixed, low): (&[Wall], &[Shape], Option<&Ground>),
    (others, doors): (&[Numbered], &[(Bump, Wall)]),
    (friends, hidden): (&[Numbered], &[Numbered]),
) -> (Vec<Point>, Option<Bump>) {
    let whole = || (route.to_vec(), None);
    let Some(&start) = route.first() else {
        return whole();
    };
    // o que barra, em ordem: as peças (o eixo dela com o diâmetro), depois as portas
    let bars: Vec<Bar> = others
        .iter()
        .filter_map(|&(id, sh)| {
            let (p, q) = sh.axis();
            let whole = Wall::new(p, q, 2 * sh.radius()).ok()?;
            Some(Bar {
                what: Bump::Piece(id),
                whole,
                loose: Some(whole),
            })
        })
        .chain(doors.iter().map(|&(what, whole)| Bar {
            what,
            whole,
            loose: trimmed(whole, walls),
        }))
        .collect();
    let (glued, loose): (Vec<&Bar>, Vec<&Bar>) = bars.iter().partition(|bar| {
        let near: Vec<Wall> = bar.padded(1).collect();
        !prefix_free(radius, start, start, 0, 1, &near)
    });
    // de cada uma, os eixos que ela barra com 1 cm de folga
    let each: Vec<Vec<Wall>> = loose.iter().map(|bar| bar.padded(1).collect()).collect();
    let hit: Vec<Wall> = each.iter().flatten().copied().collect();
    // o ponto inteiro `j` de `n` do trecho `a-b`, recuado pelo que o jogador vê (até 0,71 cm da reta que já passou)
    let astride = Astride::new(radius, start, walls);
    let back = |s: usize, (a, b): (Point, Point), n: i32, mut j: i64| {
        let at = |j: i64| along(a, b, j, i64::from(n));
        let walls = astride.barring(&route[..=s], walls);
        let serves = |q: Point| match low {
            Some(ground) => fits(radius, (a, q), &walls, Some(ground)),
            None => check_path(radius, &[a, q], &walls, fixed, &[]).is_ok(),
        };
        while j > 0 && !serves(at(j)) {
            j -= 1;
        }
        at(j)
    };
    let steps_of = |a: Point, b: Point| (b.x() - a.x()).abs().max((b.y() - a.y()).abs()).max(1);
    // a que não está colada barra com 1 cm de folga, pela conta exata
    let mut out: Option<(usize, i64, Option<Bump>)> = None;
    if let Some(s) = route
        .windows(2)
        .position(|w| !prefix_free(radius, w[0], w[1], 1, 1, &hit))
        && let (Some(&a), Some(&b)) = (route.get(s), route.get(s + 1))
    {
        let n = steps_of(a, b);
        let steps = u64::from(n.unsigned_abs());
        // o maior passo em que o pedaço exato passa pelos eixos dados; nunca volta a passar quando o passo cresce
        let last_free = |bars: &[Wall], top: u64| {
            if prefix_free(radius, a, b, top, steps, bars) {
                return top;
            }
            let (mut lo, mut hi) = (0, top);
            while hi - lo > 1 {
                let mid = lo + (hi - lo) / 2;
                if prefix_free(radius, a, b, mid, steps, bars) {
                    lo = mid;
                } else {
                    hi = mid;
                }
            }
            lo
        };
        let before = last_free(&hit, steps);
        // as que barram, as que o pedaço exato até o passo seguinte bate, com a parada de cada uma: o último passo a
        // 2 cm ou mais de encostar nela. Vale a que para antes, e no empate a primeira
        let (lo, into) = loose
            .iter()
            .zip(&each)
            .filter(|(_, near)| !prefix_free(radius, a, b, before + 1, steps, near))
            .map(|(bar, _)| {
                let mut far: Vec<Wall> = bar.padded(2).collect();
                // a porta invadida de verdade, e não só pela folga, para a peça a 2 cm dela inteira
                if !prefix_free(radius, a, b, before + 1, steps, &[bar.whole]) {
                    far.push(thicker(bar.whole, 2));
                }
                (last_free(&far, before), Some(bar.what))
            })
            .min_by_key(|&(lo, _)| lo)
            .unwrap_or((before, None));
        out = Some((s, i64::try_from(lo).unwrap_or(0), into));
    }
    // a colada barra o ponto inteiro: o primeiro passo, até a parada acima, cujo ponto a invadiria
    if !glued.is_empty() {
        let over = |q: Point| {
            glued
                .iter()
                .find(|bar| check_path(radius, &[q, q], &[bar.whole], &[], &[]).is_err())
        };
        let last = out.map_or(route.len().saturating_sub(2), |o| o.0);
        'legs: for (k, w) in route.windows(2).enumerate().take(last + 1) {
            let (a, b) = (w[0], w[1]);
            let n = steps_of(a, b);
            let top = match out {
                Some((s, lo, _)) if s == k => lo,
                _ => i64::from(n),
            };
            for j in 1..=top {
                if let Some(bar) = over(along(a, b, j, i64::from(n))) {
                    out = Some((k, j - 1, Some(bar.what)));
                    break 'legs;
                }
            }
        }
    }
    let stop_at = |s: usize, lo: i64| {
        let (a, b) = (*route.get(s)?, *route.get(s + 1)?);
        Some((a, back(s, (a, b), steps_of(a, b), lo)))
    };
    // o que recusa a parada em `q` com a folga `gap`: sobre uma aliada que o jogador vê (`None`), ou só sobre as que
    // ele não vê (a primeira delas)
    let refuses = |q: Point, gap: i32| {
        let wide = radius.saturating_add(gap);
        let unseen = on_top(wide, q, hidden).map(Bump::Piece).next();
        let seen = on_top(wide, q, friends).next().is_some();
        (seen || unseen.is_some()).then_some(if seen { None } else { unseen })
    };
    // sobre uma aliada: a volta pela rota
    let last = route.len().saturating_sub(2);
    let whole_leg = |s: usize| {
        let legs = route.get(s).zip(route.get(s + 1));
        legs.map_or(0, |(&a, &b)| i64::from(steps_of(a, b)))
    };
    let (mut s, mut j, mut into) = out.unwrap_or((last, whole_leg(last), None));
    let mut gap = 0;
    while let Some(by) = stop_at(s, j).and_then(|(_, q)| refuses(q, gap)) {
        gap = 2;
        into = by.or(into);
        if j > 0 {
            j -= 1;
        } else if s > 0 {
            s -= 1;
            j = whole_leg(s);
        } else {
            break;
        }
    }
    if gap > 0 {
        out = Some((s, j, into));
    }
    let Some((s, lo, into)) = out else {
        return whole();
    };
    let Some((a, stop)) = stop_at(s, lo) else {
        return whole();
    };
    let mut path = route.get(..=s).unwrap_or(&[]).to_vec();
    if stop != a {
        path.push(stop);
    }
    (path, into)
}
/// A peça que o chão não deixa sair do lugar recusa.
fn stays((path, into): &(Vec<Point>, Option<Bump>)) -> Result<(), Refusal> {
    if path.len() < 2 && into.is_none() {
        return Err(Refusal::NoWay);
    }
    Ok(())
}

/// Os eventos da rota andada: a `movida` (se a peça saiu do lugar) e o `esbarrou` (se parou numa peça que o
/// jogador não vê).
fn walked(
    (piece, p): (u32, &Piece),
    (board, map, ground): (&Board, &Map, &Ground),
    role: Role,
    (path, into): (Vec<Point>, Option<Bump>),
) -> Result<Vec<EventKind>, Refusal> {
    let mut out = Vec::new();
    let end = path.last().copied().unwrap_or(p.pos);
    if path.len() >= 2 {
        let cost = measure((board, map, ground), role, p, &path)?;
        out.push(EventKind::Moved {
            piece,
            path,
            cost,
            hold: None,
        });
    }
    if let Some(into) = into {
        out.push(EventKind::Bumped {
            piece,
            into,
            pos: end,
        });
    }
    Ok(out)
}

/// O lugar `at` está livre de muro, de objeto e de peça que barra para a peça `p` (de número `id`, se já está no tabuleiro).
pub(super) fn fits_place(
    board: &Board,
    map: &Map,
    (id, p): (Option<u32>, &Piece),
    at: Point,
) -> bool {
    // o enxame fica por cima de um objeto, como quando o Mestre põe um ali
    let map = if p.swarm.is_some() {
        map.bare()
    } else {
        board.objects.furnish(map)
    };
    if map.is_solid(at) {
        return false;
    }
    let others: Vec<Shape> = blockers(board, &map, id, p)
        .iter()
        .map(|&(_, s)| s)
        .collect();
    check_path(
        p.pass_radius(),
        &[at, at],
        &walls_for(board, &map, false, &[]),
        &others,
        &[],
    )
    .is_ok()
}

/// A peça como a visão e o alcance a leem: o pé no chão exato sob o centro, e a altura de pé ou caída (leitura:
/// caída, a menor medida entre o diâmetro da base e a altura). O enxame vê e é visto com o raio do indivíduo: a porção
/// chega a 1 cm do muro, e a base dela sobra do outro lado.
///
/// Na parede e no teto, o pé está no apoio ([`holds::stance`]), enquanto `p` está onde o tabuleiro a tem. `map` é o mapa do Mestre, com os
/// objetos no lugar ou sem eles.
pub(super) fn viewer(
    board: &Board,
    (map, ground): (&Map, &Ground),
    (id, p): (u32, &Piece),
) -> Viewer {
    let height = if p.standing {
        p.height
    } else {
        lying_height(2 * p.radius, 2 * p.radius, p.height)
    };
    let (foot, stance) = holds::stance(board, (map, ground), (id, p))
        .unwrap_or_else(|| (ground.surface_ceil(p.pos), Stance::Upright));
    Viewer {
        pos: p.pos,
        radius: p.pass_radius(),
        foot,
        height,
        stance,
    }
}

/// Os milésimos de centímetro em centímetros começados, para o relógio.
fn cm(cost: u64) -> Result<i32, Refusal> {
    i32::try_from(cost.div_ceil(1000)).map_err(|_| Refusal::TooLong)
}

/// O muro que a intenção diz, no número do mapa do Mestre. O jogador fala no número do muro do mapa dos jogadores, o da
/// vista (ADR 0018, item 11); o Mestre, no do mapa dele. O muro dos jogadores sobre uma secreta escondida não é abertura,
/// como o muro comum.
fn asked_wall(board: &Board, map: &Map, role: Role, wall: usize) -> Result<usize, Refusal> {
    if role == Role::Master {
        return Ok(wall);
    }
    let (players, origin) = board.doors.players_map(map);
    let opening = players.openings().iter().any(|o| o.wall() == wall);
    match origin.get(wall).map(Vec::as_slice) {
        Some(&[w]) if opening => Ok(w),
        _ => Err(Refusal::Door(DoorRefusal::NotAnOpening)),
    }
}

/// Quem vê o vão de uma porta que se abre: os olhos do grupo, também o aliado escondido (ADR 0018, item 14).
fn watchers(board: &Board, map: &Map, ground: &Ground) -> Vec<Viewer> {
    board
        .pieces
        .iter()
        .filter(|&(&id, p)| is_eye(Audience::Players, board, id, p))
        .map(|(&id, p)| viewer(board, (map, ground), (id, p)))
        .collect()
}

/// A peça na luta usa a porta (a ordem de usar `order`, ou o gesto da porta, com a ordem sem caminho). Livre e já ao
/// alcance, ela começa a ação agora; se tinha ordem de andar, antes vem a de parar. Senão, fica com a ordem, que o
/// fechamento do Tick cumpre.
///
/// As recusas da porta vêm como no gesto fora da luta: primeiro as que não leem o estado dela, e a que lê (já aberta, já
/// fechada) só de quem a alcança. Quem vai fechá-la já é avisado da peça no vão que a seguraria ([`holds`]); de longe, não,
/// porque ela pode sair antes.
///
/// `map` traz só os objetos que quem pede conhece ([`Known`]): o que o grupo não vê não recusa a janela, e quem a barra é o
/// fechamento do Tick ([`Through::NoRoom`]).
fn use_order(
    board: &Board,
    map: &Map,
    role: Role,
    (piece, order): (u32, &Order),
    group: &dyn Fn() -> Seen,
    shown: bool,
) -> Result<Vec<EventKind>, Refusal> {
    let p = own(board, role, piece)?;
    let Order::Use {
        wall,
        what,
        path,
        speed,
    } = order
    else {
        return Err(Refusal::BadOrder);
    };
    let (what, speed) = (*what, *speed);
    let phase = board
        .clock
        .phase(piece)
        .ok_or(Refusal::Clock(ClockRefusal::UnknownPiece))?;
    if !order_fits(piece, order, &board.pieces) {
        return Err(Refusal::BadOrder);
    }
    let wall = asked_wall(board, map, role, *wall)?;
    if !may_use(board, map, piece, (wall, what)) {
        return Err(Refusal::Door(DoorRefusal::NotAnOpening));
    }
    let masters = |o: &Opening| o.wall() == wall && o.opener() == Opener::Master;
    // passar por ela já aberta não é abrir
    let opens = what != DoorUse::Pass;
    if opens && is_player(board, piece) && map.openings().iter().any(masters) {
        return Err(Refusal::Door(DoorRefusal::MasterOpens));
    }
    board
        .clock
        .move_cap(piece, Some(&p.pace))
        .map_err(Refusal::Move)?;
    let ordered = |order| EventKind::Ordered { piece, order };
    // com o chão na vista, o que há do outro lado e a altura do peitoril ficam para o Tick da Ação
    let ahead = |p: &Piece| {
        if shown {
            gap(board, map, p, wall)
        } else {
            way(board, (map, &map.ground()), p, wall)
        }
    };
    if what == DoorUse::Pass {
        // de longe, só o que é fixo, e de onde o caminho acaba: as peças ainda podem sair de lá
        let pos = path.last().copied().unwrap_or(p.pos);
        let end = Piece { pos, ..*p };
        if touches(board, map, piece, &end, wall) {
            ahead(&end)?;
        }
    }
    if touches(board, map, piece, p, wall) {
        if is_done(&board.doors, map, wall, what) {
            return Err(Refusal::Door(match what.state() {
                None if what.is_at_lock() && board.doors.broken(wall) => DoorRefusal::Broken,
                None if what.is_at_lock() => {
                    let shut = |d: DoorNow| d.state == DoorState::Closed;
                    if board.doors.get(wall).is_some_and(shut) {
                        DoorRefusal::NoKey
                    } else {
                        DoorRefusal::LockNeedsShut
                    }
                }
                Some(_) if board.doors.broken(wall) => DoorRefusal::Broken,
                Some(DoorState::Open) => DoorRefusal::AlreadyOpen,
                Some(DoorState::Closed) => DoorRefusal::AlreadyClosed,
                None => DoorRefusal::Shut,
            }));
        }
        if what == DoorUse::Pass && phase == TimingPhase::Idle {
            let way = ahead(p)?;
            // o jogador só ouve das peças que o grupo vê
            let seen = (role != Role::Master).then(|| group().pieces);
            let known = |id: u32| seen.as_ref().is_none_or(|s| s.contains(&id));
            if barred(board, map, piece, &way, known, |_| false).is_some() {
                return Err(Refusal::Occupied);
            }
        }
        if phase == TimingPhase::Idle {
            if what.state() == Some(DoorState::Closed) {
                let gap = in_gap(board, map, wall);
                if holds(board, piece, &gap, || !group().pieces.is_disjoint(&gap)) {
                    return Err(Refusal::InGap);
                }
            }
            let stop = ordered(Order::GoAlong {
                path: Vec::new(),
                speed,
                jump: false,
            });
            let action = Action {
                timing: what.timing(),
                kind: ActionKind::Door { wall, what },
            };
            let start = EventKind::Clock(ClockEvent::Declare { piece, action });
            let halted = board.orders.get(piece).is_none_or(halts);
            // a parada do que o grupo não via contaria que havia uma ordem: a ação a tira sem dizer
            return Ok(if halted || hides_order(board, map, piece) {
                vec![start]
            } else {
                vec![stop, start]
            });
        }
    }
    Ok(vec![ordered(Order::Use {
        wall,
        what,
        path: path.clone(),
        speed,
    })])
}

/// A porta do muro `wall` já está como `what` a deixaria, ou está quebrada e nada a muda; para quem quer passar, a janela
/// está fechada; e para quem usa a chave, não há chave na fechadura. Que ela já está trancada, ou destrancada, não conta: só
/// se descobre tentando, e com o tempo gasto.
fn is_done(doors: &Doors, map: &Map, wall: usize, what: DoorUse) -> bool {
    let state = doors.get(wall).map(|d| d.state);
    stays_as_it_is(doors, map, (wall, state), what)
}

/// O [`is_done`] com a porta no estado `state`.
fn stays_as_it_is(
    doors: &Doors,
    map: &Map,
    (wall, state): (usize, Option<DoorState>),
    what: DoorUse,
) -> bool {
    let key = || doors.condition(map, wall).is_some_and(|c| c.make.key);
    state == Some(what.moot_when())
        || (what != DoorUse::Pass && doors.broken(wall))
        || (what.needs_key() && !key())
}

/// Passar pela janela fora da luta: a `movida` de sempre, só com aquela janela fora dos muros. A descida que só se faz caindo
/// recusa, como no caminho a pé: fora da luta não há salto. Barrada por quem o grupo não vê, a peça nem sai do lugar, para não
/// parar no vão. Com o chão na vista (`floor`), a que não pode passar para em frente à janela, salvo se uma peça que o grupo vê
/// já a barraria: aí ela recusa, seja qual for o chão que ele não viu.
///
/// `map` traz só os objetos que quem pede conhece ([`Known`]): o outro não recusa, e a peça que esbarra nele fica onde está.
fn pass_now(
    board: &Board,
    (map, ground): (&Map, &Ground),
    role: Role,
    (piece, wall): (u32, usize),
    group: &dyn Fn() -> Seen,
    (floor, known): (Option<Shown<'_>>, &Known<'_>),
) -> Result<Vec<EventKind>, Refusal> {
    let p = own(board, role, piece)?;
    let wall = asked_wall(board, map, role, wall)?;
    if !may_use(board, map, piece, (wall, DoorUse::Pass)) {
        return Err(Refusal::Door(DoorRefusal::NotAnOpening));
    }
    if !touches(board, map, piece, p, wall) {
        return Err(Refusal::Reach);
    }
    if is_done(&board.doors, map, wall, DoorUse::Pass) {
        return Err(Refusal::Door(DoorRefusal::Shut));
    }
    let shown = floor.map(|f| f.map);
    let mut window = map.walls().get(wall);
    let walk = |route: &[Point], window: Option<&Wall>| {
        let who = (piece, p);
        passes(
            board,
            known,
            (ground, group),
            role,
            who,
            (route, window),
            shown,
        )
    };
    let route = if let Some(floor) = floor {
        let mut route = gap(board, map, p, wall)?.route;
        // a que o chão de lá ou o peitoril não deixa passar andando para em frente à janela
        if !matches!(
            way(board, (map, ground), p, wall),
            Ok(Way { drop: None, .. })
        ) {
            // o que o grupo ainda não viu, no chão do caminho ou na altura do peitoril: as peças que ele vê recusam antes, como
            // se ela passasse, ou a resposta contaria o que há ali
            if floor.floor.known().misses(&route) || floor.map.walls().get(wall) != window {
                walk(&route, window)?;
            }
            route.pop();
            window = None;
        }
        route
    } else {
        way(board, (map, ground), p, wall)?.route
    };
    let (path, into) = walk(&route, window)?;
    stays(&(path.clone(), into))?;
    let path = if into.is_some() { Vec::new() } else { path };
    walked((piece, p), (board, map, ground), role, (path, into))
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
    let wall = asked_wall(board, map, role, wall)?;
    let watchers = watchers(board, map, ground);
    // primeiro a recusa da porta que não lê o estado, depois o alcance, e só então a que lê (já aberta, trancada...):
    // para o jogador, a secreta escondida recusa como o muro, e a porta longe dele não diz se está aberta (ADR 0018,
    // item 11)
    let mut doors = board.doors.clone();
    // o objeto que o grupo não vê não tapa a secreta que se abre
    let applied = doors.apply(
        &visible(board, map, Audience::Players).0,
        actor,
        action,
        wall,
        &watchers,
    );
    if let Err(e) = applied
        && !matches!(
            e,
            DoorRefusal::AlreadyOpen
                | DoorRefusal::AlreadyClosed
                | DoorRefusal::Broken
                | DoorRefusal::Locked
                | DoorRefusal::LockNeedsShut
                | DoorRefusal::NoKey
        )
    {
        return Err(Refusal::Door(e));
    }
    if let (Some(p), Some(id)) = (who, piece)
        && !reaches_opening(
            map,
            &board.doors,
            actor,
            viewer(board, (map, ground), (id, p)),
            touch_reach(p.support, p.height, p.reach),
            wall,
        )
        .unwrap_or(false)
    {
        return Err(Refusal::Reach);
    }
    let none = Refusal::Door(DoorRefusal::NotAnOpening);
    let before = board.doors.condition(map, wall).ok_or(none)?;
    let party = piece.is_some_and(|id| tells(board, id));
    // a primeira tentativa do grupo numa trancada não a abre, e ele fica sabendo; daí em diante ela só recusa
    if applied == Err(DoorRefusal::Locked) && party && !before.told {
        return Ok(EventKind::Door {
            wall,
            state: DoorState::Closed,
            revealed: false,
            told: Some(true),
        });
    }
    let revealed = applied.map_err(Refusal::Door)?;
    let state = doors.get(wall).map(|d| d.state).ok_or(none)?;
    let sees = || party || sees_change(board, (map, ground), wall);
    if matches!(action, DoorAction::Lock | DoorAction::Unlock) {
        let mut now = doors.condition(map, wall).ok_or(none)?;
        let turned = now.make.locked != before.make.locked;
        if now.make.locked {
            now.told |= !board.doors.unknown(map, wall) && (party || (turned && sees()));
        } else {
            now.told &= !sees();
        }
        if now == before {
            return Err(Refusal::Door(DoorRefusal::Unchanged));
        }
        return Ok(EventKind::DoorAdjusted {
            wall,
            state,
            revealed,
            now,
        });
    }
    let moved = action != DoorAction::Reveal;
    Ok(EventKind::Door {
        wall,
        state,
        revealed,
        told: (moved && before.told && sees()).then_some(false),
    })
}

/// A peça é do grupo no que ela tenta numa porta, ou alcança dela: a de jogador, e o aliado à vista que mostra as intenções
/// ([`shows`]). A desmaiada não conta nada a ninguém.
fn tells(board: &Board, id: u32) -> bool {
    shows(board, id) && !board.hidden.contains(id) && !vitals::is_faint(board, id)
}

/// O grupo vê a porta do muro `wall`, com as portas como ele as conhece.
fn sees_change(board: &Board, (map, ground): (&Map, &Ground), wall: usize) -> bool {
    let map = &*visible(board, map, Audience::Players).0;
    let states = board.doors.states_for_group(map);
    sees_opening(map, &states, &watchers(board, map, ground), wall)
}

/// O golpe pedido numa porta ([`Intent::StrikeDoor`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DoorBlow {
    /// O dano rolado, antes de qualquer desconto.
    pub damage: u32,
    /// O que entra por fora do dano da arma, como o de Romper.
    pub bonus: u32,
    /// A classe da arma.
    pub weapon: Weapon,
}

impl DoorBlow {
    /// Os dois números cabem no limite.
    fn fits(self) -> bool {
        self.damage.max(self.bonus) <= DOOR_NUMBER_MAX
    }
}

/// A peça golpeia a porta do muro `wall`. Na luta, no Tick de Golpe do ataque dela, uma vez por Tick (na versão
/// simplificada, no Tick da declaração, até o número de golpes); com `price`, é o ataque fora de hora, e o pagamento sai
/// junto; fora da luta, na hora.
///
/// As recusas: primeiro o tempo da peça, depois a porta que não lê o estado (a secreta escondida é muro para o jogador), o
/// alcance, e só então a quebrada.
fn strike_door(
    board: &Board,
    (map, ground): (&Map, &Ground),
    role: Role,
    (piece, wall): (u32, usize),
    blow: DoorBlow,
    price: Option<u32>,
) -> Result<Vec<EventKind>, Refusal> {
    let refuse = |e| Err(Refusal::Door(e));
    let p = own(board, role, piece)?;
    let mut out: Vec<EventKind> = blow_time(board, map, piece, (blow, price))?
        .into_iter()
        .collect();
    let wall = asked_wall(board, map, role, wall)?;
    if !may_use(board, map, piece, (wall, DoorUse::Force)) {
        return refuse(DoorRefusal::NotAnOpening);
    }
    let (Some(door), Some(before)) = (board.doors.get(wall), board.doors.condition(map, wall))
    else {
        return refuse(DoorRefusal::NotAnOpening);
    };
    if !hits_door(board, (map, ground), (piece, p), (wall, blow.weapon)) {
        return Err(Refusal::Reach);
    }
    if before.broken() {
        return refuse(DoorRefusal::Broken);
    }
    let whole = before.make.toughness();
    let (left, max) = before
        .hurt
        .map_or((whole.life, whole.life), |h| (h.left, h.max));
    let made = (before.make.material, whole.absorption);
    let left = left.saturating_sub(door_damage(made, blow.weapon, (blow.damage, blow.bonus)));
    let breaks = left == 0;
    let state = if breaks { DoorState::Open } else { door.state };
    let seen = || sees_change(board, (map, ground), wall);
    out.push(EventKind::DoorStruck {
        piece,
        wall,
        blow,
        state,
        revealed: breaks
            && door.state == DoorState::Closed
            && board.doors.unknown(map, wall)
            && seen(),
        hurt: (left < max).then_some(Hurt { left, max }),
        told: (breaks && before.told && (tells(board, piece) || seen())).then_some(false),
    });
    Ok(out)
}

/// Se a peça pode dar o golpe agora, na porta ou no objeto; com `price`, o pagamento do ataque fora de hora.
fn blow_time(
    board: &Board,
    map: &Map,
    piece: u32,
    (blow, price): (DoorBlow, Option<u32>),
) -> Result<Option<EventKind>, Refusal> {
    let refuse = |e| Err(Refusal::Door(e));
    if !blow.fits() {
        return refuse(DoorRefusal::BadNumbers);
    }
    if let Some(ticks) = price {
        let what = OffBeat::Other { ticks };
        return clock(board, map, ClockEvent::OffBeat { piece, what }).map(Some);
    }
    if board.clock.phase(piece).is_some() {
        let blows = board.clock.blows_now(piece);
        if blows == 0 {
            return refuse(DoorRefusal::NotTheBlow);
        }
        if board.struck.get(piece).is_some_and(|&n| n >= blows) {
            return refuse(DoorRefusal::BlowsSpent);
        }
    }
    Ok(None)
}

/// A peça golpeia o objeto de contorno `outline`, no tempo do golpe na porta ([`strike_door`]). `bare` é o mapa sem os objetos no
/// lugar, e `map`, com eles.
///
/// Para a peça de jogador, só existem os objetos que o grupo vê agora: os outros não são achados, não tapam e não mudam recusa
/// nenhuma, e o lembrado recusa sempre igual, tenha mudado ou não.
fn strike_object(
    board: &Board,
    (bare, map, ground): (&Map, &Map, &Ground),
    role: Role,
    (piece, outline): (u32, &[Point]),
    (blow, price): (DoorBlow, Option<u32>),
) -> Result<Vec<EventKind>, Refusal> {
    let refuse = |e| Err(Refusal::Object(e));
    let p = own(board, role, piece)?;
    let paid = blow_time(board, map, piece, (blow, price))?;
    let bare = &*bare.bare();
    let (ids, states) = if is_player(board, piece) {
        let seen = visible(board, bare, Audience::Players).1;
        (Some(seen), board.doors.states_for_group(bare))
    } else {
        (None, board.doors.states())
    };
    let only = |id: u32| ids.as_ref().is_none_or(|s| s.contains(&id));
    let Some(target) = board.objects.at(bare, outline, &only) else {
        return refuse(ObjectRefusal::NotInSight);
    };
    let who = viewer(board, (map, ground), (piece, p));
    let near = || {
        let own_ground = i64::from(ground.surface_ceil(p.pos));
        let sides = crate::map::sides(target.outline, target.height, ground);
        let over = || {
            // de pé no objeto, ela o alcança sempre; no teto e na parede, só se ele chega perto dela
            let (low, _) = who.span(Some(ground));
            let stand = crate::map::stand(target.outline, ground, |q| ground.surface_ceil(q));
            let top = stand
                .map_or(0, |(_, rest)| rest)
                .saturating_add(target.height);
            !who.is_up() || low.saturating_sub(top) <= p.reach
        };
        (crate::map::covers(target.outline, p.pos) && over())
            || sides.iter().any(|w| {
                let (foot, top) = w.heights().unwrap_or((0, 0));
                let face = (w, i64::from(foot), i64::from(top));
                reaches_face(who, own_ground, p.reach, face)
            })
    };
    let sight = bare.sight_with(&states);
    let sees = || board.objects.sees((bare, &sight), who, &target, &only);
    if !((shoots(board, piece, blow.weapon) || near()) && sees()) {
        return Err(Refusal::Reach);
    }
    if target.is_broken() {
        return refuse(ObjectRefusal::Broken);
    }
    let whole = target.object.toughness();
    let Some(whole) = whole.filter(|_| target.object.breaks_by_blow()) else {
        return refuse(ObjectRefusal::OnlyByForce);
    };
    let (left, max) = target
        .hurt
        .map_or((whole.life, whole.life), |h| (h.left, h.max));
    let made = (OBJECT_MATERIAL, whole.absorption);
    let left = left.saturating_sub(door_damage(made, blow.weapon, (blow.damage, blow.bonus)));
    let struck = EventKind::ObjectStruck {
        piece,
        id: target.id,
        blow,
        hurt: (left < max).then_some(Hurt { left, max }),
    };
    Ok(paid.into_iter().chain([struck]).collect())
}

/// O golpe é tiro: o do ataque declarado a distância, e, sem ataque em curso, o da classe projétil.
fn shoots(board: &Board, piece: u32, weapon: Weapon) -> bool {
    match board.clock.action(piece).map(|a| a.kind) {
        Some(ActionKind::Strike { ranged, .. }) if board.clock.blows_now(piece) > 0 => ranged,
        _ => weapon == Weapon::Projectile,
    }
}

/// O golpe que o evento traz cabe no tempo da peça e no limite dos números.
fn blow_counts(board: &Board, piece: u32, blow: DoorBlow) -> bool {
    let given = board.struck.get(piece).copied().unwrap_or(0);
    let counts = board.clock.blows_now(piece);
    // sem Tick de golpe, só o fora de hora, que se paga antes, e quem está fora da luta
    let paid = || board.clock.piece(piece).is_none_or(|t| t.off_beat_used);
    blow.fits() && board.pieces.contains(piece) && if counts > 0 { given < counts } else { paid() }
}

/// Conta o golpe dado no Tick de Golpe da peça.
fn count_blow(board: &mut Board, piece: u32) {
    if board.clock.blows_now(piece) > 0 {
        let given = board.struck.get(piece).copied().unwrap_or(0);
        board.struck.insert(piece, given.saturating_add(1));
    }
}

/// A peça alcança a porta com a arma: vê a porta, e, no corpo a corpo, chega a ela com o alcance do ataque. É tiro o do
/// ataque declarado a distância, e, sem ataque em curso, o da classe projétil.
fn hits_door(
    board: &Board,
    (map, ground): (&Map, &Ground),
    (piece, p): (u32, &Piece),
    (wall, weapon): (usize, Weapon),
) -> bool {
    let (actor, states) = if is_player(board, piece) {
        (DoorActor::Player, board.doors.states_for_group(map))
    } else {
        (DoorActor::Npc, board.doors.states())
    };
    let who = viewer(board, (map, ground), (piece, p));
    let near = || reaches_opening(map, &board.doors, actor, who, p.reach, wall).unwrap_or(false);
    // para o jogador, só tapa o objeto que o grupo vê: a recusa contaria o outro
    let sees = || match actor {
        DoorActor::Player => {
            let map = &*visible(board, map, Audience::Players).0;
            sees_opening(map, &states, &[who], wall)
        }
        DoorActor::Npc | DoorActor::Master => sees_opening(map, &states, &[who], wall),
    };
    (shoots(board, piece, weapon) || near()) && sees()
}

/// Aplica o `porta_golpeada`. `false`, e nada muda, se ele não casa com o estado: a peça que não podia golpear, a Vida que
/// aumenta ou muda de conta, e a porta que se abre sem se quebrar. O golpe dito só tem de caber no limite: a Vida que vale é
/// a do evento, e não se refaz a conta.
fn apply_struck(
    board: &mut Board,
    map: &Map,
    (piece, wall): (u32, usize),
    blow: DoorBlow,
    (state, revealed): (DoorState, bool),
    (hurt, told): (Option<Hurt>, Option<bool>),
) -> bool {
    let (Some(door), Some(before)) = (board.doors.get(wall), board.doors.condition(map, wall))
    else {
        return false;
    };
    let time = blow_counts(board, piece, blow);
    let wounds = match (before.hurt, hurt) {
        (Some(a), Some(b)) => a.max == b.max && b.left <= a.left,
        (Some(_), None) => false,
        (None, _) => true,
    };
    let now = Condition {
        hurt,
        told: told.unwrap_or(before.told),
        ..before
    };
    let now = Condition {
        make: DoorMake {
            locked: before.make.locked && !now.broken(),
            ..before.make
        },
        ..now
    };
    let opens = door.state == DoorState::Closed && now.broken();
    let expected = if now.broken() {
        DoorState::Open
    } else {
        door.state
    };
    let fits = time
        && wounds
        && !before.broken()
        && may_use(board, map, piece, (wall, DoorUse::Force))
        && state == expected
        && told.is_none_or(|t| !t && now.broken() && before.told)
        && (!revealed || (opens && board.doors.unknown(map, wall)))
        && board.doors.adjust(map, wall, (state, now, revealed));
    if fits {
        count_blow(board, piece);
    }
    fits
}

/// O ajuste do Mestre na abertura do muro `wall` ([`Intent::AdjustDoor`]).
fn adjust_door(
    board: &Board,
    (map, ground): (&Map, &Ground),
    (wall, make, left, told): (usize, DoorMake, Option<u32>, Option<bool>),
) -> Result<EventKind, Refusal> {
    let refuse = |e| Err(Refusal::Door(e));
    let (Some(door), Some(before)) = (board.doors.get(wall), board.doors.condition(map, wall))
    else {
        return refuse(DoorRefusal::NotAnOpening);
    };
    let whole = make.toughness();
    // a ferida continua contada da Vida de quando se feriu, e não da tabela de agora
    let max = match before.hurt {
        Some(h) if (make.material, make.own) == (before.make.material, before.make.own) => h.max,
        _ => whole.life,
    };
    if !whole.is_valid() || left.is_some_and(|n| n > max) {
        return refuse(DoorRefusal::BadNumbers);
    }
    let hurt = left.filter(|&n| n < max).map(|left| Hurt { left, max });
    let told = told.unwrap_or(before.told);
    if told && board.doors.unknown(map, wall) {
        return refuse(DoorRefusal::NotSecret);
    }
    let mut now = Condition { make, hurt, told };
    let state = if now.broken() {
        DoorState::Open
    } else {
        door.state
    };
    if now.broken() && make.locked {
        return refuse(DoorRefusal::Broken);
    }
    if make.locked && state == DoorState::Open {
        return refuse(DoorRefusal::LockNeedsShut);
    }
    if now == before {
        return refuse(DoorRefusal::Unchanged);
    }
    let opens = state != door.state;
    // a quebrada à vista do grupo se revela, e deixa de ser trancada para ele
    let shown = |asks: bool| opens && asks && sees_change(board, (map, ground), wall);
    let revealed = shown(board.doors.unknown(map, wall));
    now.told &= !shown(now.told);
    Ok(EventKind::DoorAdjusted {
        wall,
        state,
        revealed,
        now,
    })
}

/// Pôr a peça: o número livre, o teto de peças, as medidas e o lugar livre. A que já vem em 0 ou menos entra desmaiada, no chão.
fn place(
    board: &Board,
    map: &Map,
    (piece, body): (u32, &Piece),
    hp: Option<Wounds>,
) -> Result<EventKind, Refusal> {
    if board.pieces.contains(piece) {
        return Err(Refusal::Taken);
    }
    if board.pieces.len() >= MAX_PIECES {
        return Err(Refusal::TooMany);
    }
    if !body.is_valid() {
        return Err(Refusal::BadPiece);
    }
    let mut body = *body;
    body.standing &= body.swarm.is_some() || !hp.is_some_and(Wounds::is_out);
    if !fits_place(board, map, (None, &body), body.pos) {
        return Err(Refusal::Occupied);
    }
    Ok(EventKind::Placed {
        piece,
        body,
        hp,
        climbing: None,
    })
}

/// Pôr a peça do Mestre já escondida, sem a marca.
fn place_hidden(
    board: &Board,
    map: &Map,
    (piece, body): (u32, &Piece),
    hp: Option<Wounds>,
) -> Result<Vec<EventKind>, Refusal> {
    if body.owner != Owner::Master {
        return Err(Refusal::PlayerPiece);
    }
    let mark = false;
    Ok(vec![
        place(board, map, (piece, body), hp)?,
        EventKind::Hidden { piece, mark },
    ])
}

/// A iniciativa: as peças existem, fora do relógio e sem repetir, e o 1d6 de 0 a 6; a entrada a partir do Tick de
/// agora.
fn initiative(board: &Board, rolls: &[(u32, i32, u8)]) -> Result<EventKind, Refusal> {
    if rolls.is_empty() || rolls.iter().any(|&(_, _, d)| d > 6) {
        return Err(Refusal::BadRoll);
    }
    for (k, &(piece, _, _)) in rolls.iter().enumerate() {
        if rolls[..k].iter().any(|&(q, _, _)| q == piece) {
            return Err(Refusal::Repeated);
        }
        if !board.pieces.contains(piece) {
            return Err(Refusal::UnknownPiece);
        }
        if board.clock.phase(piece).is_some() {
            return Err(Refusal::AlreadyIn);
        }
    }
    let pairs: Vec<(u32, i32)> = rolls.iter().map(|&(p, i, _)| (p, i)).collect();
    let entries = entry(board.clock.tick(), &pairs);
    let mut list: Vec<Entering> = rolls
        .iter()
        .filter_map(|&(piece, initiative, roll)| {
            entries.get(piece).map(|&entry| Entering {
                piece,
                entry,
                initiative,
                roll,
            })
        })
        .collect();
    list.sort_by_key(|e| e.piece);
    Ok(EventKind::Entered { entries: list })
}

/// Valida a intenção de quem pede no estado e no mapa: devolve os eventos, numerados depois do último aplicado,
/// com o resultado já resolvido, ou a recusa. É pura: não muda nada.
pub fn validate(
    board: &Board,
    map: &Map,
    role: Role,
    intent: &Intent,
) -> Result<Vec<Event>, Refusal> {
    validate_with(
        board,
        map,
        role,
        intent,
        (&|| seen_now(board, map, Audience::Players), &|ids| {
            seen_among(board, map, Audience::Players, ids)
        }),
        None,
    )
}

/// O que o grupo sabe do chão, no combate em que ele vem na vista ([`validate_seen`]).
#[derive(Clone, Copy)]
pub(crate) struct Shown<'a> {
    /// O mapa sem o chão, com as alturas dos muros que ele já viu.
    map: &'a Map,
    /// O chão que ele já viu.
    floor: &'a SeenFloor,
}

/// Das peças dadas, as que o grupo via antes da intenção.
pub(crate) type Before<'a> = &'a dyn Fn(&BTreeSet<u32>) -> BTreeSet<u32>;

/// O [`validate`] da intenção do jogador no combate com o chão na vista: `floor` é o que o grupo já viu dele, na vista que o
/// servidor guardou, com os muros nos números do mapa dos jogadores.
///
/// Nada do chão recusa, nem o já visto, que a tela confere antes de pedir: o desnível, a beira e o muro baixo cortam a rota, e a
/// peça para antes, como no Tick. A recusa contaria de longe o que há ali. A peça que não sai do lugar dá [`Refusal::NoWay`], seja o que for
/// que a barra. O movimento fora de hora cobra o que a peça andou, e não o que pediu, e a janela não diz o que há do outro lado.
pub fn validate_seen(
    board: &Board,
    map: &Map,
    role: Role,
    intent: &Intent,
    floor: &SeenFloor,
) -> Result<Vec<Event>, Refusal> {
    // do Mestre, só o que fecha o Tick ou completa uma ação olha o que o grupo viu: quem persegue desvia pelo que sabe
    if role == Role::Master && !chases(intent) {
        return validate(board, map, role, intent);
    }
    let (_, origin) = board.doors.players_map(map);
    let shown = map.without_floor().with_wall_heights(floor, &origin);
    let group = || seen_now(board, map, Audience::Players);
    let before = |ids: &BTreeSet<u32>| seen_among(board, map, Audience::Players, ids);
    let shown = Shown { map: &shown, floor };
    validate_with(board, map, role, intent, (&group, &before), Some(shown))
}

/// Se a intenção move quem persegue: o que o grupo viu do chão diz por onde a peça dele vai (ADR 0025).
pub(crate) fn moves_a_chaser(board: &Board, intent: &Intent) -> bool {
    match intent {
        Intent::CloseTick => board.orders.iter().any(|(_, o)| target(o).is_some()),
        Intent::Complete { piece } => board.orders.get(*piece).and_then(target).is_some(),
        _ => false,
    }
}

/// O que move quem persegue: fechar o Tick e completar a ação.
fn chases(intent: &Intent) -> bool {
    matches!(intent, Intent::CloseTick | Intent::Complete { .. })
}

/// Se a [`validate_seen`] pode responder outra coisa que o [`validate`] à intenção: só o que anda ou passa por uma janela olha
/// o chão. Nas outras, quem chama não precisa ler o chão visto.
pub fn asks_floor(intent: &Intent) -> bool {
    match intent {
        Intent::Move { .. } | Intent::OffBeatMove { .. } => true,
        Intent::Door { action, .. } => *action == DoorAction::Pass,
        Intent::Order { order, .. } => match order {
            Order::Use { what, .. } => *what == DoorUse::Pass,
            Order::GoTo { .. }
            | Order::GoAlong { .. }
            | Order::Approach { .. }
            | Order::Follow { .. }
            | Order::Climb { .. } => false,
        },
        Intent::Place { .. }
        | Intent::PlaceHidden { .. }
        | Intent::Remove { .. }
        | Intent::Reposition { .. }
        | Intent::Face { .. }
        | Intent::Declare { .. }
        | Intent::GiveUp { .. }
        | Intent::OffBeat { .. }
        | Intent::Delay { .. }
        | Intent::Dropped { .. }
        | Intent::NoTarget { .. }
        | Intent::Fall { .. }
        | Intent::Initiative { .. }
        | Intent::AdjustDoor { .. }
        | Intent::AddObject { .. }
        | Intent::ArrangeObject { .. }
        | Intent::RemoveObject { .. }
        | Intent::StrikeDoor { .. }
        | Intent::StrikeObject { .. }
        | Intent::CloseTick
        | Intent::Undo { .. }
        | Intent::Restore { .. }
        | Intent::UndoPiece { .. }
        | Intent::RedoPiece { .. }
        | Intent::Hide { .. }
        | Intent::Show { .. }
        | Intent::Ally { .. }
        | Intent::Unally { .. }
        | Intent::Down { .. }
        | Intent::Stand { .. }
        | Intent::PlaceWithHp { .. }
        | Intent::PlaceClimber { .. }
        | Intent::Hp { .. }
        | Intent::AdjustHp { .. }
        | Intent::ShowFoes { .. }
        | Intent::StaysUp { .. }
        | Intent::Condition { .. }
        | Intent::Complete { .. } => false,
    }
}

/// O `validate` com o que o grupo vê dado por `group`, e, das peças dadas, as que ele vê por `before`: o
/// `validate` calcula os dois pela vista do estado, e a prévia os lê da vista que o navegador tem. O `group` só o
/// jogador lê (o alvo da ordem e o que recusa a rota); o `before`, a conferência do alvo que sai da vista. Com `floor`, só o mapa
/// sem o chão recusa, e o chão de verdade corta ([`validate_seen`]).
pub(crate) fn validate_with(
    board: &Board,
    map: &Map,
    role: Role,
    intent: &Intent,
    (group, before): (&dyn Fn() -> Seen, Before<'_>),
    floor: Option<Shown<'_>>,
) -> Result<Vec<Event>, Refusal> {
    if board.map != Board::map_hash(map) {
        return Err(Refusal::MapMismatch);
    }
    vitals::awake(board, role, intent)?;
    climbs::grounded(board, role, intent)?;
    // o tabuleiro não muda durante a conferência: o que o grupo vê se procura uma vez só
    let once = OnceCell::new();
    let group: &dyn Fn() -> Seen = &|| once.get_or_init(group).clone();
    // com os objetos no lugar: o que recusa a rota do jogador é só o que ele vê ([`Known`])
    let seen_floor = floor.map(|f| f.floor);
    let floor = floor.filter(|_| role != Role::Master);
    let known = Known::new(board, map, role, group, floor.map(|f| f.map));
    let bare = map;
    let map = &*board.objects.furnish(map);
    let floor = floor.map(|f| Shown {
        map: known.shown.as_deref().unwrap_or(f.map),
        ..f
    });
    let ground = map.ground();
    let shown = floor.map(|f| f.map);
    let level = shown.map(|m| (m, m.ground()));
    let asked = match &level {
        Some((m, g)) => (board, *m, g),
        None => (board, &*known.map, &ground),
    };
    let mut kinds = match intent {
        Intent::Place { piece, body } => {
            master(role)?;
            vec![place(board, map, (*piece, body), None)?]
        }
        Intent::PlaceHidden { piece, body } => {
            master(role)?;
            place_hidden(board, map, (*piece, body), None)?
        }
        Intent::PlaceWithHp {
            piece,
            body,
            hp,
            hidden,
        } => {
            master(role)?;
            if *hidden {
                place_hidden(board, map, (*piece, body), Some(*hp))?
            } else {
                vec![place(board, map, (*piece, body), Some(*hp))?]
            }
        }
        Intent::PlaceClimber {
            piece,
            body,
            climbing,
            hp,
            hidden,
        } => {
            master(role)?;
            if !climbing.is_valid() {
                return Err(Refusal::BadPiece);
            }
            let mut kinds = if *hidden {
                place_hidden(board, map, (*piece, body), *hp)?
            } else {
                vec![place(board, map, (*piece, body), *hp)?]
            };
            for k in &mut kinds {
                if let EventKind::Placed { climbing: c, .. } = k {
                    *c = Some(*climbing);
                }
            }
            kinds
        }
        Intent::Hp { piece, gesture } => {
            master(role)?;
            vec![vitals::gesture(board, role, *piece, *gesture)?]
        }
        Intent::AdjustHp { piece, hp } => {
            master(role)?;
            vec![vitals::adjust(board, role, *piece, *hp)?]
        }
        Intent::Condition { piece, id, shown } => {
            master(role)?;
            vec![vitals::condition(board, role, *piece, (id, *shown))?]
        }
        Intent::StaysUp { piece, on } => {
            master(role)?;
            vec![vitals::stay_up(board, map, role, (*piece, *on))?]
        }
        Intent::ShowFoes { on } => {
            master(role)?;
            vec![vitals::show_foes(board, *on)?]
        }
        Intent::Hide { piece, mark } => {
            master(role)?;
            let p = own(board, role, *piece)?;
            if p.owner != Owner::Master {
                return Err(Refusal::PlayerPiece);
            }
            if board.hidden.contains(*piece) {
                return Err(Refusal::AlreadyHidden);
            }
            vec![EventKind::Hidden {
                piece: *piece,
                mark: *mark,
            }]
        }
        Intent::Show { piece } => {
            master(role)?;
            own(board, role, *piece)?;
            if !board.hidden.contains(*piece) {
                return Err(Refusal::NotHidden);
            }
            vec![EventKind::Shown { piece: *piece }]
        }
        Intent::Ally {
            piece,
            shows_intents,
        } => {
            master(role)?;
            let p = own(board, role, *piece)?;
            if p.owner != Owner::Master {
                return Err(Refusal::PlayerPiece);
            }
            if board.allies.get(*piece) == Some(shows_intents) {
                return Err(Refusal::AlreadyAlly);
            }
            vec![EventKind::Allied {
                piece: *piece,
                shows_intents: *shows_intents,
            }]
        }
        Intent::Unally { piece } => {
            master(role)?;
            own(board, role, *piece)?;
            if !board.allies.contains(*piece) {
                return Err(Refusal::NotAlly);
            }
            vec![EventKind::Unallied { piece: *piece }]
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
            measure(asked, role, p, route)?;
            let went = passes(
                board,
                &known,
                (&ground, group),
                role,
                (*piece, p),
                (route, None),
                shown,
            )?;
            stays(&went)?;
            walked((*piece, p), (board, map, &ground), role, went)?
        }
        Intent::Reposition { piece, to } => {
            master(role)?;
            let p = own(board, role, *piece)?;
            if !fits_place(board, map, (Some(*piece), p), *to) {
                return Err(Refusal::Occupied);
            }
            vec![EventKind::Repositioned {
                piece: *piece,
                to: *to,
                hold: None,
            }]
        }
        Intent::Face { piece, facing } => {
            own(board, role, *piece)?;
            vec![EventKind::Faced {
                piece: *piece,
                facing: *facing,
            }]
        }
        Intent::Down { piece } => vec![prone::down(board, role, *piece)?],
        Intent::Stand { piece, how } => prone::stand(board, map, role, (*piece, *how))?,
        Intent::Declare { piece, action } => {
            own(board, role, *piece)?;
            if action.kind == ActionKind::Stand {
                return Err(Refusal::StandByGesture);
            }
            vec![clock(
                board,
                map,
                ClockEvent::Declare {
                    piece: *piece,
                    action: *action,
                },
            )?]
        }
        Intent::GiveUp { piece } => {
            own(board, role, *piece)?;
            vec![clock(board, map, ClockEvent::GiveUp { piece: *piece })?]
        }
        Intent::OffBeat { piece, ticks } => {
            own(board, role, *piece)?;
            vec![clock(
                board,
                map,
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
            // a recusa do relógio vem antes da do caminho
            let pay = |cost: u64| {
                let cm = cm(cost)?;
                let what = if *area {
                    OffBeat::AreaDodge { cm }
                } else {
                    OffBeat::Move { cm }
                };
                let piece = *piece;
                clock(board, map, ClockEvent::OffBeat { piece, what })
            };
            let mut paid = pay(measure(asked, role, p, route)?)?;
            if p.pos != *expect {
                return Err(Refusal::Moved);
            }
            // o relógio cobra a rota pedida: o corte no esbarrão não muda o preço, que o jogador já sabia
            let went = passes(
                board,
                &known,
                (&ground, group),
                role,
                (*piece, p),
                (route, None),
                shown,
            )?;
            stays(&went)?;
            if shown.is_some() {
                // o preço do que não andou contaria o chão adiante; e a recusa por ele, também
                let walked = measure((board, map, &ground), role, p, &went.0)?;
                paid = pay(walked.max(1000)).unwrap_or(paid);
            }
            let mut out = vec![paid];
            out.extend(walked((*piece, p), (board, map, &ground), role, went)?);
            out
        }
        Intent::Delay { piece, ticks } => {
            master(role)?;
            own(board, role, *piece)?;
            vec![clock(
                board,
                map,
                ClockEvent::Delay {
                    piece: *piece,
                    ticks: *ticks,
                },
            )?]
        }
        Intent::Dropped { piece } => {
            master(role)?;
            own(board, role, *piece)?;
            vec![clock(board, map, ClockEvent::Dropped { piece: *piece })?]
        }
        Intent::NoTarget { piece } => {
            master(role)?;
            own(board, role, *piece)?;
            vec![clock(board, map, ClockEvent::NoTarget { piece: *piece })?]
        }
        Intent::Fall { piece, rest } => {
            master(role)?;
            own(board, role, *piece)?;
            vec![clock(
                board,
                map,
                ClockEvent::Fall {
                    piece: *piece,
                    rest: board.clock.fall_rest(*piece, *rest),
                },
            )?]
        }
        Intent::Door {
            piece,
            wall,
            action,
        } => {
            let what = match action {
                DoorAction::Open => Some(DoorUse::Open),
                DoorAction::Close => Some(DoorUse::Close),
                DoorAction::Pass => Some(DoorUse::Pass),
                DoorAction::Lock => Some(DoorUse::Lock),
                DoorAction::Unlock => Some(DoorUse::Unlock),
                DoorAction::Reveal => None,
            };
            let passes = *action == DoorAction::Pass;
            // na luta, a porta e a janela gastam Ticks; o Mestre pelo controle dele, não
            let fights = |id: &u32| board.clock.phase(*id).is_some();
            match (piece.filter(fights), what) {
                (Some(id), Some(what)) => {
                    let p = own(board, role, id)?;
                    let order = Order::Use {
                        wall: *wall,
                        what,
                        path: Vec::new(),
                        speed: p.pace.movement_cm.clamp(0, REACH_MAX),
                    };
                    let kinds = use_order(
                        board,
                        &known.map,
                        role,
                        (id, &order),
                        group,
                        shown.is_some(),
                    )?;
                    let wall = asked_wall(board, map, role, *wall)?;
                    if !touches(board, map, id, p, wall) {
                        return Err(Refusal::Reach);
                    }
                    kinds
                }
                // pelo controle dele, o Mestre ajusta a porta, com chave ou sem
                (None, Some(DoorUse::Lock | DoorUse::Unlock)) if piece.is_none() => {
                    return Err(Refusal::NeedsPiece);
                }
                _ if passes => {
                    let id = piece.ok_or(Refusal::NeedsPiece)?;
                    pass_now(
                        board,
                        (&known.map, &ground),
                        role,
                        (id, *wall),
                        group,
                        (floor, &known),
                    )?
                }
                _ => vec![door(board, map, &ground, role, (*piece, *wall, *action))?],
            }
        }
        Intent::StrikeDoor {
            piece,
            wall,
            blow,
            price,
        } => strike_door(board, (map, &ground), role, (*piece, *wall), *blow, *price)?,
        Intent::StrikeObject {
            piece,
            outline,
            blow,
            price,
        } => {
            let maps = (bare, map, &ground);
            strike_object(board, maps, role, (*piece, outline), (*blow, *price))?
        }
        Intent::AdjustDoor {
            wall,
            make,
            left,
            told,
        } => {
            master(role)?;
            vec![adjust_door(
                board,
                (map, &ground),
                (*wall, *make, *left, *told),
            )?]
        }
        Intent::AddObject { object } => {
            master(role)?;
            let added = Objects::added(board, bare, object).map_err(Refusal::Object)?;
            let (id, kept) = added.ok_or(Refusal::Occupied)?;
            let now = Some(kept);
            vec![EventKind::ObjectSet { id, now }]
        }
        Intent::ArrangeObject { id, to } => {
            master(role)?;
            let now = Objects::arranged(board, bare, *id, Some(*to)).map_err(Refusal::Object)?;
            let now = now.ok_or(Refusal::Occupied)?;
            vec![EventKind::ObjectSet { id: *id, now }]
        }
        Intent::RemoveObject { id } => {
            master(role)?;
            let now = Objects::arranged(board, bare, *id, None).map_err(Refusal::Object)?;
            let now = now.ok_or(Refusal::Occupied)?;
            vec![EventKind::ObjectSet { id: *id, now }]
        }
        Intent::Initiative { rolls } => {
            master(role)?;
            vec![initiative(board, rolls)?]
        }
        Intent::Order { piece, order } => {
            if matches!(order, Order::Use { .. }) {
                use_order(
                    board,
                    &known.map,
                    role,
                    (*piece, order),
                    group,
                    shown.is_some(),
                )?
            } else {
                let p = own(board, role, *piece)?;
                if board.clock.phase(*piece).is_none() {
                    return Err(Refusal::Clock(ClockRefusal::UnknownPiece));
                }
                if !order_fits(*piece, order, &board.pieces) {
                    return Err(Refusal::BadOrder);
                }
                // o jogador só mira o que o grupo vê: o alvo fora da vista recusa como o que não existe (ADR 0018,
                // item 11)
                if let (Role::Player(_), Some(t)) = (role, target(order))
                    && !group().pieces.contains(&t)
                {
                    return Err(Refusal::BadOrder);
                }
                let order = climbs::asked(board, bare, role, (*piece, order))?;
                if target(&order).is_some_and(|t| climbs::is_up(board, t)) {
                    return Err(Refusal::OffTheFloor);
                }
                // parar vale em qualquer fase: não anda, e não gasta nem devolve nada
                if !halts(&order) {
                    board
                        .clock
                        .move_cap(*piece, Some(&p.pace))
                        .map_err(Refusal::Move)?;
                    if order.jump() && is_at_door(board, *piece) {
                        return Err(Refusal::Move(MoveRefusal::Door));
                    }
                }
                vec![EventKind::Ordered {
                    piece: *piece,
                    order: order.into_owned(),
                }]
            }
        }
        Intent::CloseTick => {
            master(role)?;
            close(board, (map, &ground), before, (group, seen_floor))
        }
        Intent::Complete { piece } => {
            master(role)?;
            complete(board, (map, &ground), *piece, before, (group, seen_floor))?
        }
        Intent::Undo { .. }
        | Intent::Restore { .. }
        | Intent::UndoPiece { .. }
        | Intent::RedoPiece { .. } => {
            master(role)?;
            return Err(Refusal::NeedsHistory);
        }
    };
    // o do Tick e o do completar já trazem as quedas
    if !matches!(intent, Intent::CloseTick | Intent::Complete { .. }) {
        let fell = falls::of(board, bare, &kinds);
        kinds.extend(fell);
    }
    // o objeto que muda tira da vista pelo lugar novo dele: a conta parte do mapa sem os objetos
    let lost = lost_targets(board, bare, &kinds, before);
    kinds.extend(lost);
    let mut seq = board.seq;
    kinds
        .into_iter()
        .map(|kind| {
            seq = seq.checked_add(1).ok_or(Refusal::Overflow)?;
            Ok(Event {
                v: kind.version(),
                seq,
                kind,
            })
        })
        .collect()
}

/// Aplica um evento ao estado. O erro só aparece quando o evento não casa com o estado (a versão, o número fora
/// de ordem, o mapa trocado, a peça que não existe), e aí nada muda. O desfeito e o restaurado não se aplicam sozinhos: o
/// estado se refaz pelo histórico ([`replay`]).
pub fn apply(board: &mut Board, map: &Map, event: &Event) -> Result<(), ApplyError> {
    if event.v != event.kind.version() {
        return Err(ApplyError::Version);
    }
    if board.seq.checked_add(1) != Some(event.seq) {
        return Err(ApplyError::Seq);
    }
    if board.map != Board::map_hash(map) {
        return Err(ApplyError::MapMismatch);
    }
    if is_turn(&event.kind) {
        return Err(ApplyError::NeedsHistory);
    }
    if !apply_kind(board, map, &event.kind) {
        return Err(ApplyError::Mismatch);
    }
    board.seq = event.seq;
    Ok(())
}

/// Aplica o que o evento traz, sem olhar o número. Devolve `false` (e nada muda) se não casa com o estado.
pub(super) fn apply_kind(board: &mut Board, map: &Map, kind: &EventKind) -> bool {
    put_up(board, map, kind).is_some()
}

/// O [`apply_kind`], com quem caiu da parede ou do teto, e o apoio que tinha. `None`, e nada muda, se o evento não casa com o estado.
pub(super) fn put_up(board: &mut Board, map: &Map, kind: &EventKind) -> Option<Vec<(u32, Hold)>> {
    let held = holds::held(board);
    change(board, map, kind).then(|| holds::let_go(board, map, kind, &held))
}

/// A peça vai para `to`, no apoio `hold` ou no chão. `false`, e nada muda, se não pode estar ali.
fn put_at(board: &mut Board, map: &Map, (piece, to): (u32, Point), hold: Option<Hold>) -> bool {
    let bare = &*map.bare();
    let fits = holds::settle(board, (bare, &Runs::new(bare.walls())), (piece, to), hold);
    if fits {
        if let Some(p) = board.pieces.get_mut(piece) {
            p.pos = to;
        }
        out_of_reach(board, map, piece);
    }
    fits
}

/// O [`apply_kind`], sem olhar quem perdeu o apoio.
fn change(board: &mut Board, map: &Map, kind: &EventKind) -> bool {
    if let EventKind::ObjectSet { id, now } = kind {
        // antes de pôr os objetos no mapa: a lista do arquivo é que diz quais números são dele
        return board.objects.set(map, *id, now.as_ref());
    }
    if let EventKind::ObjectStruck {
        piece,
        id,
        blow,
        hurt,
    } = kind
    {
        let fits = blow_counts(board, *piece, *blow) && board.objects.wound(map, *id, *hurt);
        if fits {
            count_blow(board, *piece);
        }
        return fits;
    }
    let map = &*board.objects.furnish(map);
    match kind {
        EventKind::Placed {
            piece,
            body,
            hp,
            climbing,
        } => {
            let vitals = Vitals {
                hp: *hp,
                ..Vitals::default()
            };
            // a desmaiada entra no chão, salvo o enxame
            let lies = !body.standing || body.swarm.is_some();
            let fits = !board.pieces.contains(*piece)
                && board.pieces.len() < MAX_PIECES
                && body.is_valid()
                && (lies || !vitals.is_faint())
                && climbing.is_none_or(|c| c.is_valid());
            if fits {
                board.pieces.insert(*piece, *body);
                vitals::put(board, *piece, vitals);
                if let Some(climbing) = *climbing {
                    let hold = None;
                    board.climbers.insert(*piece, Climber { climbing, hold });
                }
            }
            fits
        }
        EventKind::HpSet {
            piece,
            gesture,
            hp,
            fell,
        } => vitals::apply_hp(board, *piece, *gesture, (*hp, *fell)),
        EventKind::StaysUpSet {
            piece,
            on,
            fell,
            up,
        } => vitals::apply_stays_up(board, *piece, *on, (*fell, *up)),
        EventKind::FoesShown { on } => {
            let fits = board.foes_shown != *on;
            board.foes_shown = *on;
            fits
        }
        EventKind::ConditionSet { piece, id, shown } => {
            vitals::apply_condition(board, *piece, id, *shown)
        }
        EventKind::Removed { piece } => {
            let out = board.pieces.remove(*piece).is_some();
            if out {
                board.clock.leave(*piece);
                board.hidden.remove(*piece);
                board.allies.remove(*piece);
                board.struck.remove(*piece);
                board.vitals.remove(*piece);
                board.climbers.remove(*piece);
                // a ordem da peça e as que miram nela saem junto
                board.orders = board
                    .orders
                    .iter()
                    .filter(|&(&id, o)| id != *piece && target(o) != Some(*piece))
                    .map(|(&id, o)| (id, o.clone()))
                    .collect();
            }
            out
        }
        EventKind::Moved {
            piece, path, hold, ..
        } => {
            let at = board.pieces.get(*piece).map(|p| p.pos);
            let to = path.last().filter(|_| path.len() >= 2);
            let to = to.filter(|_| path.first().copied() == at);
            to.is_some_and(|&to| put_at(board, map, (*piece, to), *hold))
        }
        EventKind::Repositioned { piece, to, hold } => {
            board.pieces.contains(*piece) && put_at(board, map, (*piece, *to), *hold)
        }
        EventKind::Downed { piece } => prone::apply_down(board, *piece),
        EventKind::Stood { piece, to } => {
            let fits = !vitals::is_faint(board, *piece) && prone::apply_stand(board, *piece, *to);
            if fits {
                out_of_reach(board, map, *piece);
            }
            fits
        }
        EventKind::Faced { piece, facing } => board
            .pieces
            .get_mut(*piece)
            .map(|p| p.facing = *facing)
            .is_some(),
        EventKind::Clock(e) => {
            let fits = apply_clock(board, map, *e);
            // a ação nova tem os golpes dela
            if let ClockEvent::Declare { piece, .. } = e
                && fits
            {
                board.struck.remove(*piece);
            }
            fits
        }
        EventKind::DoorStruck {
            piece,
            wall,
            blow,
            state,
            revealed,
            hurt,
            told,
        } => apply_struck(
            board,
            map,
            (*piece, *wall),
            *blow,
            (*state, *revealed),
            (*hurt, *told),
        ),
        EventKind::Door {
            wall,
            state,
            revealed,
            told,
        } => {
            let secret = map
                .openings()
                .iter()
                .any(|o| o.wall() == *wall && o.secret());
            // o que o grupo já sabia não volta a ser dito, e o que muda cabe na porta que ele conhece
            let known = board.doors.condition(map, *wall).is_some_and(|c| c.told);
            told.is_none_or(|t| t != known)
                && (secret || !revealed)
                && board.doors.set(map, *wall, *state, *revealed)
                && told.is_none_or(|t| board.doors.tell(map, *wall, t))
        }
        EventKind::DoorAdjusted {
            wall,
            state,
            revealed,
            now,
        } => {
            let same = board.doors.get(*wall).is_some_and(|d| d.state == *state);
            let opens = !same && *state == DoorState::Open && now.broken();
            (same || opens)
                && (!revealed || (opens && board.doors.unknown(map, *wall)))
                && board.doors.adjust(map, *wall, (*state, *now, *revealed))
        }
        // já aplicado acima
        EventKind::ObjectSet { .. } | EventKind::ObjectStruck { .. } => false,
        EventKind::Entered { entries } => {
            let mut seen = Vec::with_capacity(entries.len());
            let fits = !entries.is_empty()
                && entries.iter().all(|e| {
                    let new = !seen.contains(&e.piece);
                    seen.push(e.piece);
                    new && e.roll <= 6
                        && board.pieces.contains(e.piece)
                        && board.clock.phase(e.piece).is_none()
                });
            if fits {
                for e in entries {
                    board.clock.join_at(e.piece, e.entry);
                    if let Some(k) = board.pieces.get_mut(e.piece).and_then(|p| p.key.as_mut()) {
                        k.initiative = e.initiative;
                        k.roll = e.roll;
                    }
                }
            }
            fits
        }
        EventKind::Ordered { piece, order } => {
            let fits = board.clock.phase(*piece).is_some()
                && !vitals::is_faint(board, *piece)
                && order_fits(*piece, order, &board.pieces)
                && use_fits(board, map, *piece, order)
                && climbs::serves(board, map, *piece, order);
            if fits {
                board.orders.insert(*piece, order.clone());
            }
            fits
        }
        EventKind::TickClosed {
            tick,
            positions,
            drops,
            more,
            ..
        } => {
            // as ordens que ficam se conferem com as peças onde estavam no começo do Tick
            let mut orders = ById::new();
            // o mesmo que a leitura do JSON exige: em ordem de peça, sem repetição, e quem saltou não segue
            let listed = more.going.windows(2).all(|w| w[0].piece() < w[1].piece())
                && !drops
                    .iter()
                    .any(|(id, _)| more.going.binary_search_by_key(id, |g| g.piece()).is_ok());
            let going = listed
                && more.going.iter().all(|&g| {
                    still_going(board, g).is_some_and(|o| orders.insert(g.piece(), o).is_none())
                })
                && marks_were_seen(board, map, &more.going);
            let acting: Vec<(u32, usize, DoorUse)> = acting(board).collect();
            let moved = |id: u32| positions.iter().any(|m| m.0 == id);
            let doors = doors_after(board, map, drops, more, &acting)
                .filter(|_| windows_fit(board, more, moved, &acting));
            let clock = clock_after(board, map, (positions, drops), more);
            let (Some(doors), Some(clock)) = (doors, clock) else {
                return false;
            };
            let rising = prone::rising_now(board).into_iter();
            let rising = rising.filter(|id| !drops.iter().any(|d| d.0 == *id));
            let fits = going
                && *tick == board.clock.tick()
                && prone::raised_fits(&more.risen, rising)
                && positions.iter().all(|(id, _)| board.pieces.contains(*id))
                && climbs::fit(board, map, &more.climbs, positions);
            if fits {
                climbs::settle(board, map, &more.climbs, positions);
                for (id, at) in positions {
                    if let Some(p) = board.pieces.get_mut(*id) {
                        p.pos = *at;
                    }
                }
                prone::lift(board, &more.risen);
                board.doors = doors;
                board.clock = clock;
                board.orders = orders;
                board.struck = ById::new();
            }
            fits
        }
        EventKind::Completed {
            piece,
            to,
            drops,
            more,
        } => apply_completed(board, map, (*piece, *to), drops, more),
        EventKind::PieceBack {
            piece,
            state,
            going,
            ..
        } => apply_back(board, map, *piece, state.as_deref(), going),
        EventKind::Reverted { .. } | EventKind::Restored { .. } => false,
        EventKind::Hidden { piece, mark } => {
            let fits = board
                .pieces
                .get(*piece)
                .is_some_and(|p| p.owner == Owner::Master)
                && !board.hidden.contains(*piece);
            fits && board.hidden.insert(*piece, *mark).is_none()
        }
        EventKind::Shown { piece } => board.hidden.remove(*piece).is_some(),
        EventKind::Allied {
            piece,
            shows_intents,
        } => {
            let fits = board
                .pieces
                .get(*piece)
                .is_some_and(|p| p.owner == Owner::Master)
                && board.allies.get(*piece) != Some(shows_intents);
            if fits {
                board.allies.insert(*piece, *shows_intents);
            }
            fits
        }
        EventKind::Unallied { piece } => board.allies.remove(*piece).is_some(),
        // não muda o estado: confere que a peça está onde parou e que a outra existe
        EventKind::Bumped { piece, into, pos } => {
            (match into {
                Bump::Piece(q) => q != piece && board.pieces.contains(*q),
                Bump::Wall(w) => board.doors.get(*w).is_some(),
                Bump::Object(_) => true,
            }) && board.pieces.get(*piece).is_some_and(|p| p.pos == *pos)
        }
        EventKind::Fell { falls } => falls::apply(board, falls),
        // não muda o estado: sem nenhum de fora, o evento não existe
        EventKind::BumpsOmitted { count } => *count > 0,
    }
}

/// O alvo da ordem, se ela mira uma peça.
pub(super) fn target(o: &Order) -> Option<u32> {
    match o {
        Order::Approach { target, .. } | Order::Follow { target, .. } => Some(*target),
        Order::GoTo { .. } | Order::GoAlong { .. } | Order::Use { .. } | Order::Climb { .. } => {
            None
        }
    }
}

/// A ordem de usar serve ao mapa e à peça ([`may_use`]). As outras ordens servem sempre.
pub(super) fn use_fits(board: &Board, map: &Map, piece: u32, order: &Order) -> bool {
    match order {
        Order::Use { wall, what, .. } => may_use(board, map, piece, (*wall, *what)),
        _ => true,
    }
}

/// O muro é uma porta ou uma janela, e só por esta se passa com [`DoorUse::Pass`]; e a peça de jogador não usa a secreta que
/// o grupo não conhece, porque a ação dela apareceria na vista.
pub(super) fn may_use(
    board: &Board,
    map: &Map,
    piece: u32,
    (wall, what): (usize, DoorUse),
) -> bool {
    let serves = |o: &Opening| what != DoorUse::Pass || o.kind() == OpeningKind::Window;
    let fits = |o: &Opening| o.wall() == wall && serves(o);
    map.openings().iter().any(fits) && !(is_player(board, piece) && board.doors.unknown(map, wall))
}

/// Os muros em ordem, sem repetição.
fn walls_in_order<T>(list: &[T], wall: impl Fn(&T) -> usize) -> bool {
    list.windows(2).all(|w| wall(&w[0]) < wall(&w[1]))
}

/// Quem está no Tick da Ação numa porta, o muro e o que faz; e quem acaba neste Tick de forçar a fechadura.
fn acting(board: &Board) -> impl Iterator<Item = (u32, usize, DoorUse)> + '_ {
    let clock = &board.clock;
    let blow = |id| matches!(clock.phase(id), Some(TimingPhase::Blow(_)));
    let forced = clock
        .forcing_ends()
        .map(|(id, wall)| (id, wall, DoorUse::Force));
    clock.at_doors().filter(move |a| blow(a.0)).chain(forced)
}

/// As portas depois do `tick`, ou do `completada`, que traz `more`, com quem age em cada uma em `acting`. `None` se ele não casa com o estado: a que não é porta, a que não mudou, a
/// que ninguém leva àquele estado no Tick da Ação dele, a revelada que não era segredo ou que ficou fechada, e o barulho ou a
/// peça no vão de uma que não se fechou neste Tick. O barulho é de quem a fecha depressa, e quem age não salta, salvo quem
/// passou por uma janela e caiu do outro lado.
fn doors_after(
    board: &Board,
    map: &Map,
    drops: &[(u32, JumpDown)],
    more: &TickMore,
    acting: &[(u32, usize, DoorUse)],
) -> Option<Doors> {
    let mut doors = board.doors.clone();
    // só cai quem já passou: a queda antes disso acaba com a passagem ([`DoorUse::ends_with_a_fall`])
    let passed = |id: u32| {
        more.windows
            .iter()
            .any(|w| (w.0, w.2) == (id, Through::Passed))
    };
    if drops.iter().any(|d| {
        let acts = |a: &(u32, usize, DoorUse)| a.0 == d.0 && a.2 != DoorUse::Force;
        acting.iter().any(acts) && !passed(d.0)
    }) {
        return None;
    }
    let does = |wall: usize, what: DoorUse| acting.iter().any(|a| (a.1, a.2) == (wall, what));
    // a tranca de quem abre sai antes, e a de quem tranca entra depois
    let turn = |doors: &mut Doors, locks: bool| {
        more.locks
            .iter()
            .filter(|l| l.1 == locks)
            .all(|&(wall, locked, told)| {
                let Some(was) = board.doors.condition(map, wall) else {
                    return false;
                };
                let key = if locked {
                    DoorUse::Lock
                } else {
                    DoorUse::Unlock
                };
                (was.make.locked, was.told) != (locked, told)
                    && (was.make.locked == locked || (was.make.key && does(wall, key)))
                    && acting.iter().any(|a| a.1 == wall)
                    && doors.turn_lock(map, wall, (locked, told))
            })
    };
    if !turn(&mut doors, false) {
        return None;
    }
    for &(wall, state, revealed) in &more.doors {
        let changed = doors.get(wall)?.state != state;
        let reveals = state == DoorState::Open && doors.unknown(map, wall);
        let done = acting
            .iter()
            .any(|a| a.1 == wall && a.2.state() == Some(state));
        let stuck = doors.broken(wall) || (state == DoorState::Open && doors.locked(map, wall));
        if !changed || !done || stuck || (revealed && !reveals) {
            return None;
        }
        doors.set(map, wall, state, revealed);
    }
    let shut = |wall: usize| {
        doors
            .get(wall)
            .is_some_and(|d| d.state == DoorState::Closed)
    };
    let ended = more.forced.windows(2).all(|w| w[0].0 < w[1].0)
        && more.forced.iter().all(|&(id, wall)| {
            acting.contains(&(id, wall, DoorUse::Force))
                && shut(wall)
                && !drops.iter().any(|d| d.0 == id)
        });
    if !ended || !turn(&mut doors, true) {
        return None;
    }
    let closed = |&(wall, piece): &(usize, u32)| {
        more.doors.contains(&(wall, DoorState::Closed, false)) && board.pieces.contains(piece)
    };
    let fits = walls_in_order(&more.doors, |d| d.0)
        && walls_in_order(&more.locks, |l| l.0)
        && walls_in_order(&more.noise, |n| n.0)
        && walls_in_order(&more.in_gap, |g| g.0)
        && more.noise.iter().chain(&more.in_gap).all(closed)
        && more
            .noise
            .iter()
            .all(|&(wall, id)| acting.contains(&(id, wall, DoorUse::Slam)));
    fits.then_some(doors)
}

/// As `janelas` do evento `more` casam com o estado: em ordem de peça, uma para cada peça de `acting` que passa por uma, a
/// `fechada` só com a janela fechada, e a que passou, só se ela saiu do lugar (`moved`).
fn windows_fit(
    board: &Board,
    more: &TickMore,
    moved: impl Fn(u32) -> bool,
    acting: &[(u32, usize, DoorUse)],
) -> bool {
    let passing = acting.iter().filter(|a| a.2 == DoorUse::Pass).count();
    let fits = |&(id, wall, how): &(u32, usize, Through)| {
        let shut = board.doors.get(wall).map(|d| d.state) == Some(DoorState::Closed);
        acting.contains(&(id, wall, DoorUse::Pass))
            && shut == (how == Through::Shut)
            && (how != Through::Passed || moved(id))
    };
    more.windows.len() == passing
        && more.windows.windows(2).all(|w| w[0].0 < w[1].0)
        && more.windows.iter().all(fits)
}

/// Onde as peças terminaram o Tick, e os saltos dele.
type Ends<'a> = (&'a [(u32, Point)], &'a [(u32, JumpDown)]);

/// O relógio no Tick seguinte, com a ação na porta de cada peça do `usam` já começada. `None` se alguma não tem ordem de
/// usar, saltou, segue com a ordem, não fica livre no Tick seguinte, ou terminou longe da porta, ou se a lista está fora de
/// ordem.
///
/// Quem estava no Preparo numa porta e terminou o Tick fora do alcance dela perde a ação, como na [`out_of_reach`]. A de quem
/// estava no Tick da Ação já acabou.
fn clock_after(
    board: &Board,
    map: &Map,
    (positions, drops): Ends<'_>,
    more: &TickMore,
) -> Option<Clock> {
    if !more.users.windows(2).all(|w| w[0] < w[1]) {
        return None;
    }
    let mut clock = board.clock.clone();
    clock.advance();
    // quem esteve fora do chão recomeça os Ticks de Arranque
    let up = holds::held(board).into_iter().map(|h| h.0);
    for piece in up.chain(more.climbs.iter().map(|c| c.0)) {
        clock.restart_run(piece);
    }
    let ends = |piece: u32| {
        let mut there = *board.pieces.get(piece)?;
        if let Some(moved) = positions.iter().find(|m| m.0 == piece) {
            there.pos = moved.1;
        }
        Some(there)
    };
    for (piece, wall, _) in board.clock.at_doors() {
        let near = |p: Piece| touches(board, map, piece, &p, wall);
        if !ends(piece).is_some_and(near) {
            clock.stop(piece);
        }
    }
    for &piece in &more.users {
        let Some(&Order::Use { wall, what, .. }) = board.orders.get(piece) else {
            return None;
        };
        // livre no Tick em que começa: a que acaba neste outra ação não espera mais um
        let busy = clock.phase(piece) != Some(TimingPhase::Idle)
            || drops.iter().any(|d| d.0 == piece)
            || more.going.iter().any(|g| g.piece() == piece);
        let action = Action {
            timing: what.timing(),
            kind: ActionKind::Door { wall, what },
        };
        let near = touches(board, map, piece, &ends(piece)?, wall);
        // a secreta revelada neste Tick já não é segredo quando a ação começa
        let revealed = more.doors.iter().any(|d| d.0 == wall && d.2);
        let silent = board.doors.unknown(map, wall) && !revealed;
        if busy || !near || !clock.start(piece, action, silent) {
            return None;
        }
    }
    Some(clock)
}

/// A ordem de parar: o caminho vazio. A peça fica onde está, e a ordem acaba com o Tick.
pub(super) fn halts(o: &Order) -> bool {
    matches!(o, Order::GoAlong { path, .. } if path.is_empty())
}

/// A ordem com que a peça de `going` começa o Tick seguinte, se ele casa com a que ela tem em `board`, o estado do começo
/// do Tick que fechou.
pub(super) fn still_going(board: &Board, going: Going) -> Option<Order> {
    let order = board.orders.get(going.piece())?;
    match (going, order) {
        (Going::Same { passed, .. }, Order::GoAlong { path, speed, jump }) => {
            let rest = path.get(usize::try_from(passed).ok()?..)?;
            (!rest.is_empty()).then(|| Order::GoAlong {
                path: rest.to_vec(),
                speed: *speed,
                jump: *jump,
            })
        }
        (
            Going::Same { passed, .. },
            Order::Use {
                wall,
                what,
                path,
                speed,
            },
        ) => {
            let rest = path.get(usize::try_from(passed).ok()?..)?;
            // sem caminho, a peça já está à porta: a que não pode começar neste Tick guarda a ordem
            (passed == 0 || !rest.is_empty()).then(|| Order::Use {
                wall: *wall,
                what: *what,
                path: rest.to_vec(),
                speed: *speed,
            })
        }
        (Going::Same { passed, .. }, Order::Climb { route, speed }) => {
            let route = climb::rest(route, usize::try_from(passed).ok()?);
            (!route.is_empty()).then_some(Order::Climb {
                route,
                speed: *speed,
            })
        }
        (Going::Same { passed, .. }, _) => (passed == 0).then(|| order.clone()),
        (Going::ToMark { piece, mark }, _) => {
            let there = board.pieces.get(target(order)?)?.pos;
            (is_player(board, piece) && there == mark).then(|| to_mark(order, mark))
        }
    }
}

/// Se o grupo via, no começo do Tick, o alvo de cada ordem que vira a ida à marca. A marca de um alvo que ele não via
/// contaria, na vista, o lugar de uma peça escondida.
pub(super) fn marks_were_seen(board: &Board, map: &Map, going: &[Going]) -> bool {
    let targets: BTreeSet<u32> = going
        .iter()
        .filter(|g| matches!(g, Going::ToMark { .. }))
        .filter_map(|g| target(board.orders.get(g.piece())?))
        .collect();
    targets.is_empty() || seen_among(board, map, Audience::Players, &targets) == targets
}

/// A ordem da peça `id` vale: o passo de 0 a `REACH_MAX`, o caminho de até [`ROUTE_MAX`] pontos, e o alvo uma
/// outra peça do tabuleiro.
pub(super) fn order_fits(id: u32, o: &Order, pieces: &ById<Piece>) -> bool {
    let speed = match o {
        Order::GoTo { speed, .. }
        | Order::GoAlong { speed, .. }
        | Order::Use { speed, .. }
        | Order::Approach { speed, .. }
        | Order::Follow { speed, .. }
        | Order::Climb { speed, .. } => *speed,
    };
    let path_ok = match o {
        Order::GoAlong { path, .. } | Order::Use { path, .. } => path.len() <= ROUTE_MAX,
        Order::Climb { route, .. } => climbs::shape(route),
        _ => true,
    };
    (0..=REACH_MAX).contains(&speed)
        && path_ok
        && target(o).is_none_or(|t| t != id && pieces.contains(t))
}

/// A peça abre ou fecha uma porta, no Preparo ou no Tick da Ação.
fn is_at_door(board: &Board, id: u32) -> bool {
    let action = board.clock.action(id);
    action.is_some_and(|a| matches!(a.kind, ActionKind::Door { .. }))
}

/// A ordem com o passo que a peça livre tem: no máximo o Deslocamento de Batalha. Quem está numa porta não salta, nem com
/// o passo que pagou: a ordem anda, e o salto dela não conta neste Tick.
fn paced(board: &Board, id: u32, o: &Order) -> Order {
    if is_at_door(board, id) {
        return o.clone().grounded();
    }
    let free = board.clock.phase(id) == Some(TimingPhase::Idle);
    match board.pieces.get(id) {
        Some(p) if free => capped(o, p.pace.movement_cm.max(0)),
        _ => o.clone(),
    }
}

/// A ordem com o teto de passo da fase da peça, o que o relógio aplica no Tick: 0 para quem não anda nela.
fn in_phase(board: &Board, id: u32, o: &Order) -> Order {
    let pace = board.pieces.get(id).map(|p| &p.pace);
    match board.clock.move_cap(id, pace) {
        Ok(None) => o.clone(),
        Ok(Some(cap)) => capped(o, cap),
        Err(_) => capped(o, 0),
    }
}

/// Uma ordem de ir, repartida no que cabe neste Tick e no resto ([`stretch`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Stretch {
    /// De onde a peça está até onde ela para neste Tick, com as dobras. Só o lugar dela, se não anda.
    pub now: Vec<Point>,
    /// De onde ela para até o fim do caminho; vazio, se chega.
    pub rest: Vec<Point>,
}

/// Até onde a peça vai neste Tick com a ordem de ir `order`, dada ou só desenhada, pela conta do fechamento: o passo da
/// fase, os muros, o terreno e o chão. As outras peças não contam, porque também andam. `None` se a peça não está na
/// luta, ou se a ordem mira outra peça, que anda no mesmo Tick.
pub fn stretch(board: &Board, map: &Map, piece: u32, order: &Order) -> Option<Stretch> {
    let map = &*board.objects.furnish(map);
    let p = board.pieces.get(piece)?;
    board.clock.phase(piece)?;
    let path = match order {
        Order::GoTo { dest, .. } => std::slice::from_ref(dest),
        Order::GoAlong { path, .. } | Order::Use { path, .. } => path.as_slice(),
        // o desenho do caminho por trechos vem com a tela
        Order::Approach { .. } | Order::Follow { .. } | Order::Climb { .. } => return None,
    };
    let order = in_phase(board, piece, &paced(board, piece, order));
    let walls = walls_for(board, map, true, &[]);
    let field = Field {
        walls: &walls,
        difficult: &map.difficult(),
        ground: Some(&map.ground()),
    };
    let (now, rest) = split_path(&p.body(), &order, path, field);
    Some(Stretch { now, rest })
}

/// Fecha o Tick (ADR 0017, fatia 3): o `step` com todas as peças, as ordens pendentes (a peça livre até o
/// Deslocamento de Batalha), os muros com as portas de agora (a secreta escondida barra todos, como muro), o
/// terreno difícil e o chão. O evento traz o resultado: as posições que mudaram, as recusas de passo e os saltos. Depois
/// dele vêm os `esbarrou`, os que cabem em [`CLOSE_EVENTS_MAX`] ([`fitted`]).
///
/// As ordens que não acabaram vão no `seguem` ([`goes_on`]), e a que perdeu o alvo de vista segue até a marca (a R1).
///
/// Quem persegue com a reta barrada contorna ([`Minds`]), com o que o grupo vê (`group`) e o chão que ele já viu (`floor`).
fn close(
    board: &Board,
    (map, ground): (&Map, &Ground),
    before: Before<'_>,
    (group, floor): (&dyn Fn() -> Seen, Option<&SeenFloor>),
) -> Vec<EventKind> {
    let bodies: BTreeMap<u32, Body> = board.pieces.iter().map(|(&id, p)| (id, p.body())).collect();
    let paces: ById<Pace> = board.pieces.iter().map(|(&id, p)| (id, p.pace)).collect();
    let orders: BTreeMap<u32, Order> = board
        .orders
        .iter()
        // quem mandou parar não tenta andar: a fase não tem o que recusar
        .filter(|(_, o)| !halts(o))
        .filter(|&(&id, o)| climbs::may_walk(board, id, o))
        .map(|(&id, o)| (id, paced(board, id, o)))
        .collect();
    let walls = walls_for(board, map, true, &[]);
    let difficult = map.difficult();
    let mut clock = board.clock.clone();
    let tick = clock.tick();
    let field = Field {
        walls: &walls,
        difficult: &difficult,
        ground: Some(ground),
    };
    let minds = Minds::new(board, (map, field), group, floor);
    let in_line = |id: u32, a: Point, b: Point| minds.in_line(id, a, b);
    let mut out = step_with(&mut clock, &orders, &paces, &|clock, allowed| {
        let routes = minds.routes(&bodies, allowed, false);
        let chase = Chase {
            routes: &routes,
            in_line: &in_line,
        };
        climbs::tick(board, map, (&bodies, allowed), field, clock, Some(chase))
    });
    let crossed = crossings(board, (map, ground), &out.tick.positions, acting(board));
    cross(board, &mut out.tick, &crossed);
    let mut turned = doors_turned(board, (map, ground), &out.tick);
    turned.windows = told(&crossed);
    let who = prone::rising_now(board);
    turned.risen = risen(board, map, &mut out.tick, (who, &turned));
    let mut users = Vec::new();
    let going: Vec<Going> = orders
        .iter()
        .filter_map(|(&id, o)| {
            if let Order::Climb { .. } = o {
                return climbs::goes_on(board, (id, o), &out.tick);
            }
            let goes = || goes_on(board, (id, o), &out.tick, field, &minds);
            match arrived(board, map, (id, o), &out.tick, (&clock, &turned)) {
                Arrival::Not => goes(),
                Arrival::Done => None,
                Arrival::Starts => {
                    users.push(id);
                    None
                }
                // o último ponto fica, mesmo já passado: sem ele, a ordem acabaria
                Arrival::Waits => goes().or_else(|| {
                    let len = match o {
                        Order::Use { path, .. } => path.len(),
                        _ => 0,
                    };
                    Some(Going::Same {
                        piece: id,
                        passed: u32::try_from(len.saturating_sub(1)).unwrap_or(u32::MAX),
                    })
                }),
            }
        })
        .collect();
    let paths = if board.pieces.len() > TICK_PATHS_MAX {
        Vec::new()
    } else {
        climbs::with_floor_paths(&out.tick)
    };
    let drawn = board.pieces.len() <= TICK_PATHS_MAX;
    let mut closed = EventKind::TickClosed {
        tick,
        positions: out
            .tick
            .positions
            .iter()
            .filter(|&(id, at)| bodies.get(id).is_some_and(|b| b.pos != *at))
            .map(|(&id, &at)| (id, at))
            .collect(),
        refused: out.refused.iter().map(|(&id, &r)| (id, r)).collect(),
        drops: out.tick.drops.iter().map(|(&id, &d)| (id, d)).collect(),
        more: TickMore {
            going,
            paths,
            users,
            climbs: climbs::told(&out.tick, drawn),
            ..turned
        },
    };
    let fell = falls::of(board, map, std::slice::from_ref(&closed));
    let lost = match &fell {
        Some(fell) => lost_after(board, map, &[closed.clone(), fell.clone()], before),
        None => lost_after(board, map, std::slice::from_ref(&closed), before),
    };
    if let EventKind::TickClosed { more, .. } = &mut closed {
        for (piece, mark) in lost {
            // a que já está na marca chegou; e a que mira quem o grupo não vê (o Mestre a deu) acaba, senão o caminho da
            // peça contaria, Tick após Tick, por onde a escondida anda
            let mark = mark.filter(|m| out.tick.positions.get(&piece) != Some(m));
            let Some(mark) = mark else {
                more.going.retain(|g| g.piece() != piece);
                continue;
            };
            for g in more.going.iter_mut().filter(|g| g.piece() == piece) {
                *g = Going::ToMark { piece, mark };
            }
        }
        // só se vai de encontro a quem está no chão, e só se segue quem está nele
        more.going.retain(|g| {
            let aimed = board.orders.get(g.piece()).and_then(target);
            let same = matches!(g, Going::Same { .. });
            !(same && aimed.is_some_and(|t| climbs::ends_up(board, &out.tick, t)))
        });
    }
    let mut bumps = tick_bumps(board, (map, ground), &bodies, &out.tick);
    bumps.extend(window_bumps(board, map, &out.tick, &crossed));
    let mut all = vec![closed];
    with_fall(&mut all, &mut bumps, fell);
    let room = CLOSE_EVENTS_MAX - all.len();
    all.extend(fitted(bumps, room, &|id| is_player(board, id)));
    all
}

/// Quem se levanta das peças `who`, depois de todos andarem, com as portas que mudaram em `turned`: o `levantaram` do evento.
fn risen(
    board: &Board,
    map: &Map,
    tick: &mut TickOutcome,
    (who, turned): (Vec<u32>, &TickMore),
) -> Vec<(u32, bool)> {
    if who.is_empty() {
        return Vec::new();
    }
    let mut after = board.clone();
    for &(wall, state, revealed) in &turned.doors {
        after.doors.set(map, wall, state, revealed);
    }
    prone::raise(after, map, tick, who)
}

/// Completa já o que a peça tem por fazer (só o Mestre). As outras ficam paradas, e o Tick não muda.
///
/// - A ordem de movimento anda inteira de uma vez (`resolve_whole`), com os muros, as portas, o chão e as peças de
///   agora. A que mira uma peça vai até ela uma vez; a de jogador que mira quem o grupo não vê dá só o passo que a
///   fase dela tem neste Tick, e acaba, como no fechamento: ir até lá contaria onde a escondida está. Quem não anda (o passo 0) fica onde está. A ordem acaba.
/// - A ação em curso conta como feita, e a peça fica livre no Tick de agora (`Clock::finish`).
/// - A porta, a da ação ou a da ordem de usar, muda já ([`used`]).
/// - Quem está se levantando completa só isso, e fica de pé: a ordem de movimento dela é do que vem depois, e fica.
///
/// A ordem de parar não é o que completar, e fica: ela acaba com o Tick, como sempre.
fn complete(
    board: &Board,
    (map, ground): (&Map, &Ground),
    piece: u32,
    before: Before<'_>,
    (group, floor): (&dyn Fn() -> Seen, Option<&SeenFloor>),
) -> Result<Vec<EventKind>, Refusal> {
    let me = board.pieces.get(piece).ok_or(Refusal::UnknownPiece)?;
    let rising = prone::is_rising(board, piece);
    let order = board.orders.get(piece).filter(|o| !halts(o) && !rising);
    let order = order.filter(|o| climbs::may_walk(board, piece, o));
    if order.is_none() && board.clock.action(piece).is_none() {
        return Err(Refusal::NothingToComplete);
    }
    let bodies: BTreeMap<u32, Body> = board.pieces.iter().map(|(&id, p)| (id, p.body())).collect();
    let mut out = match order {
        Some(o @ Order::Climb { .. }) => {
            let field = Field {
                walls: &walls_for(board, map, true, &[]),
                difficult: &map.difficult(),
                ground: Some(ground),
            };
            climbs::complete(board, map, (piece, o), &bodies, field, None)
                .ok_or(Refusal::TooLong)?
        }
        Some(o) if o.speed().min(me.pace.movement_cm) > 0 => {
            let field = Field {
                walls: &walls_for(board, map, true, &[]),
                difficult: &map.difficult(),
                ground: Some(ground),
            };
            let order = paced(board, piece, o);
            let minds = Minds::new(board, (map, field), group, floor);
            let in_line = |id: u32, a: Point, b: Point| minds.in_line(id, a, b);
            let unseen = |t| is_player(board, piece) && before(&BTreeSet::from([t])).is_empty();
            if target(o).is_some_and(unseen) {
                let order = in_phase(board, piece, &order);
                let orders = BTreeMap::from([(piece, order)]);
                let chase = Chase {
                    routes: &BTreeMap::new(),
                    in_line: &in_line,
                };
                climbs::tick(
                    board,
                    map,
                    (&bodies, &orders),
                    field,
                    &board.clock,
                    Some(chase),
                )
            } else {
                let one = BTreeMap::from([(piece, order)]);
                let routes = minds.routes(&bodies, &one, true);
                let chase = Chase {
                    routes: &routes,
                    in_line: &in_line,
                };
                climbs::complete(
                    board,
                    map,
                    (piece, &one[&piece]),
                    &bodies,
                    field,
                    Some(chase),
                )
                .ok_or(Refusal::TooLong)?
            }
        }
        _ => TickOutcome::default(),
    };
    let ends = |out: &TickOutcome| {
        let at = out.positions.get(&piece).copied();
        at.filter(|&at| at != me.pos)
    };
    let used = used(board, map, (piece, ends(&out)), None);
    let crossed = crossings(board, (map, ground), &out.positions, used.iter().copied());
    cross(board, &mut out, &crossed);
    let drops: Vec<(u32, JumpDown)> = out.drops.iter().map(|(&id, &d)| (id, d)).collect();
    let mut more = turned(board, (map, ground), &out, used.into_iter());
    more.paths = climbs::with_floor_paths(&out);
    more.climbs = climbs::told(&out, true);
    more.windows = told(&crossed);
    let who = rising.then_some(piece).into_iter().collect();
    more.risen = risen(board, map, &mut out, (who, &more));
    let to = ends(&out);
    let mut done = EventKind::Completed {
        piece,
        to,
        drops,
        more,
    };
    let fell = falls::of(board, map, std::slice::from_ref(&done));
    let lost = match &fell {
        Some(fell) => lost_after(board, map, &[done.clone(), fell.clone()], before),
        None => lost_after(board, map, std::slice::from_ref(&done), before),
    };
    if let EventKind::Completed { more, .. } = &mut done {
        let marks = lost.into_iter();
        more.going = marks
            .filter_map(|(piece, mark)| Some(Going::ToMark { piece, mark: mark? }))
            .collect();
    }
    let mut bumps = tick_bumps(board, (map, ground), &bodies, &out);
    bumps.extend(window_bumps(board, map, &out, &crossed));
    let mut all = vec![done];
    with_fall(&mut all, &mut bumps, fell);
    let room = CLOSE_EVENTS_MAX - all.len();
    all.extend(fitted(bumps, room, &|id| is_player(board, id)));
    Ok(all)
}

/// As portas que a peça usa ao completar o que faz: a da ação em curso, e a da ordem de usar, se ela a alcança de onde
/// terminou. Se são a mesma, vale a ordem, que vem depois. Só se passa por uma janela: a da ação em curso perde para outra
/// ordem de usar e para o passo que tirou a peça do lugar. `passed` é a janela por onde ela passou, no evento já escrito: de
/// onde terminou, ela já não a alcança como antes.
fn used(
    board: &Board,
    map: &Map,
    (piece, to): (u32, Option<Point>),
    passed: Option<usize>,
) -> Vec<(u32, usize, DoorUse)> {
    let Some(me) = board.pieces.get(piece) else {
        return Vec::new();
    };
    let there = Piece {
        pos: to.unwrap_or(me.pos),
        ..*me
    };
    let ordered = match board.orders.get(piece) {
        // quem se levanta completa só isso
        _ if prone::is_rising(board, piece) => None,
        Some(&Order::Use { wall, what, .. })
            if passed.map_or_else(
                || touches(board, map, piece, &there, wall),
                |w| (w, DoorUse::Pass) == (wall, what),
            ) =>
        {
            Some((piece, wall, what))
        }
        _ => None,
    };
    let mut at_doors = board.clock.at_doors();
    let running = at_doors.find(|a| a.0 == piece);
    let stays = |wall| ordered.is_none() && passed.map_or(to.is_none(), |w| w == wall);
    let running = running
        .filter(|a| ordered.is_none_or(|o| o.1 != a.1) && (a.2 != DoorUse::Pass || stays(a.1)));
    running.into_iter().chain(ordered).collect()
}

/// Aplica o `completada`. `false`, e nada muda, se ele não casa com o estado: a peça que não tem o que completar, a que saiu
/// do lugar sem ordem de andar, o salto de outra, a porta que ela não usa de onde terminou ([`doors_after`]), e a ida à
/// marca que o fechamento do Tick também não aceitaria.
fn apply_completed(
    board: &mut Board,
    map: &Map,
    (piece, to): (u32, Option<Point>),
    drops: &[(u32, JumpDown)],
    more: &TickMore,
) -> bool {
    let Some(&me) = board.pieces.get(piece) else {
        return false;
    };
    let rising = prone::is_rising(board, piece);
    let order = board.orders.get(piece).filter(|o| !halts(o) && !rising);
    let passed = more.windows.iter().any(|w| w.2 == Through::Passed);
    let fits = (order.is_some()
        || (board.clock.action(piece).is_some() && (to.is_none() || passed || rising)))
        && prone::raised_fits(&more.risen, rising.then_some(piece).into_iter())
        && to != Some(me.pos)
        && (drops.is_empty() || (drops.len() == 1 && to.is_some() && !rising))
        && drops.iter().all(|d| d.0 == piece)
        && more.users.is_empty()
        && more.paths.iter().all(|p| p.0 == piece)
        && more.climbs.iter().all(|c| c.0 == piece)
        && climbs::fit(
            board,
            map,
            &more.climbs,
            &Vec::from_iter(to.map(|at| (piece, at))),
        )
        && more.going.windows(2).all(|w| w[0].piece() < w[1].piece())
        && marks_were_seen(board, map, &more.going);
    let marks = more.going.iter().map(|&g| {
        let mark = matches!(g, Going::ToMark { .. }) && g.piece() != piece;
        still_going(board, g)
            .filter(|_| mark)
            .map(|o| (g.piece(), o))
    });
    let marks: Option<Vec<(u32, Order)>> = marks.collect();
    let passed = more.windows.iter().find(|w| w.2 == Through::Passed);
    let used = used(board, map, (piece, to), passed.map(|w| w.1));
    let doors = doors_after(board, map, drops, more, &used)
        .filter(|_| windows_fit(board, more, |_| to.is_some(), &used));
    let (true, Some(marks), Some(doors)) = (fits, marks, doors) else {
        return false;
    };
    board.clock.finish(piece, true);
    // a ação na porta da ordem de usar começa e acaba já, e deixa no tempo da peça o que deixaria nos Ticks dela. A dívida
    // que ainda há é de uma ação que já tinha acabado, e fica
    if let Some(&Order::Use { wall, what, .. }) = order
        && used.iter().any(|u| u.1 == wall)
        && !is_done(&board.doors, map, wall, what)
    {
        let action = Action {
            timing: what.timing(),
            kind: ActionKind::Door { wall, what },
        };
        let silent = board.doors.unknown(map, wall);
        board.clock.start(piece, action, silent);
        board.clock.finish(piece, false);
    }
    if order.is_some() {
        board.orders.remove(piece);
    }
    climbs::settle(
        board,
        map,
        &more.climbs,
        &Vec::from_iter(to.map(|at| (piece, at))),
    );
    if !more.climbs.is_empty() {
        board.clock.restart_run(piece);
    }
    if let (Some(p), Some(at)) = (board.pieces.get_mut(piece), to) {
        p.pos = at;
    }
    prone::lift(board, &more.risen);
    for (id, order) in marks {
        board.orders.insert(id, order);
    }
    board.doors = doors;
    true
}

/// O que a chegada à porta faz com a ordem de usar, no fechamento do Tick.
enum Arrival {
    /// Não é a de usar, ou a peça não alcança a porta, ou saltou.
    Not,
    /// A porta já está como ela queria: a ordem acaba, sem gastar Ticks.
    Done,
    /// Fica livre no Tick seguinte: a ordem acaba, e a ação começa no Tick seguinte.
    Starts,
    /// Não fica: guarda a ordem.
    Waits,
}

/// A chegada da peça `id`, com a ordem `order`, de onde ela terminou o Tick. `next` é o
/// relógio no Tick seguinte, em que a ação começaria, e `turned`, as portas que mudaram neste.
fn arrived(
    board: &Board,
    map: &Map,
    (id, order): (u32, &Order),
    out: &TickOutcome,
    (next, turned): (&Clock, &TickMore),
) -> Arrival {
    let (Order::Use { wall, what, .. }, Some(p)) = (order, board.pieces.get(id)) else {
        return Arrival::Not;
    };
    let pos = out.positions.get(&id).copied().unwrap_or(p.pos);
    if out.drops.contains_key(&id) || !touches(board, map, id, &Piece { pos, ..*p }, *wall) {
        return Arrival::Not;
    }
    let state = match turned.doors.iter().find(|d| d.0 == *wall) {
        Some(d) => Some(d.1),
        None => board.doors.get(*wall).map(|d| d.state),
    };
    let there = Piece { pos, ..*p };
    let fits = || way(board, (map, &map.ground()), &there, *wall).is_ok();
    if *what == DoorUse::Pass && !fits() {
        // dali não passa: se ainda há caminho, segue por ele
        return Arrival::Not;
    }
    if stays_as_it_is(&board.doors, map, (*wall, state), *what) {
        Arrival::Done
    } else if next.phase(id) == Some(TimingPhase::Idle) {
        Arrival::Starts
    } else {
        Arrival::Waits
    }
}

/// Põe quem passou por uma janela do outro lado: o lugar, a queda e o caminho desenhado.
fn cross(board: &Board, tick: &mut TickOutcome, crossed: &[Crossing]) {
    for c in crossed {
        let Some(Way { route, drop }) = &c.way else {
            continue;
        };
        let (Some(p), Some(&end)) = (board.pieces.get(c.piece), route.last()) else {
            continue;
        };
        // o salto vem da ordem, e o de quem age não vale: não há queda de antes para perder
        debug_assert!(!tick.drops.contains_key(&c.piece));
        tick.positions.insert(c.piece, end);
        if let Some(d) = drop {
            tick.drops.insert(c.piece, *d);
        }
        // quem age não anda, mas o assentamento pode tê-la tirado do lugar: o resto vem depois do que ela já andou
        let path = tick
            .paths
            .entry(c.piece)
            .or_insert_with(|| vec![(p.pos, 0)]);
        for &q in route.iter().skip(1) {
            let at = if q == end { TICK_END } else { TICK_END / 2 };
            let at = path.last().map_or(at, |l| l.1.max(at));
            path.push((q, at));
        }
        if path.len() > PATH_POINTS_MAX {
            tick.paths.remove(&c.piece);
        }
    }
}

/// As `janelas` do evento.
fn told(crossed: &[Crossing]) -> Vec<(u32, usize, Through)> {
    crossed.iter().map(|c| (c.piece, c.wall, c.how)).collect()
}

/// O `esbarrou` de quem não passou pela janela por causa de uma peça que o grupo não via (ADR 0018, item 11).
fn window_bumps(
    board: &Board,
    map: &Map,
    tick: &TickOutcome,
    crossed: &[Crossing],
) -> Vec<EventKind> {
    let met: Vec<(u32, u32)> = crossed
        .iter()
        .filter_map(|c| Some((c.piece, c.by?)))
        .collect();
    if met.is_empty() {
        return Vec::new();
    }
    let ids = met.iter().flat_map(|&(a, b)| [a, b]).collect();
    let seen = seen_among(board, map, Audience::Players, &ids);
    let unseen = met
        .into_iter()
        .filter(|(a, b)| seen.contains(a) && !seen.contains(b));
    unseen
        .filter_map(|(piece, q)| {
            let me = board.pieces.get(piece)?;
            Some(EventKind::Bumped {
                piece,
                into: Bump::Piece(q),
                pos: tick.positions.get(&piece).copied().unwrap_or(me.pos),
            })
        })
        .collect()
}

/// As portas que mudam no fechamento do Tick, com o barulho e a peça no vão: as de quem está no Tick da Ação, depois de
/// todos andarem ([`turned`]).
fn doors_turned(board: &Board, at: (&Map, &Ground), tick: &TickOutcome) -> TickMore {
    turned(board, at, tick, acting(board))
}

/// As portas que quem age em `users` muda, com as peças em `positions`. A que já está como a peça queria não muda.
///
/// **Ao fechar,** a peça no vão, de onde terminou, segura a porta aberta ([`holds`]). A que o grupo não vê não segura a
/// de quem ele acompanha: a porta se fecha, e só o Mestre fica sabendo.
fn turned(
    board: &Board,
    (map, ground): (&Map, &Ground),
    out: &TickOutcome,
    users: impl Iterator<Item = (u32, usize, DoorUse)>,
) -> TickMore {
    let mut more = TickMore::default();
    let mut acting: BTreeMap<usize, Vec<(u32, DoorUse)>> = BTreeMap::new();
    for (id, wall, what) in users {
        // quem tranca age depois de quem fecha: a aberta que se fecha neste Tick ainda se tranca
        let state = board.doors.get(wall).map(|d| d.state);
        let state = state.filter(|_| what != DoorUse::Lock);
        if what != DoorUse::Pass && !stays_as_it_is(&board.doors, map, (wall, state), what) {
            acting.entry(wall).or_default().push((id, what));
        }
    }
    if acting.is_empty() {
        return more;
    }
    let mut after = board.clone();
    for (&id, &at) in &out.positions {
        if let Some(p) = after.pieces.get_mut(id) {
            p.pos = at;
        }
    }
    // quem age quer a mesma coisa em cada porta: a que pedia o estado de agora já saiu
    let shut = |wall: usize| board.doors.get(wall).map(|d| d.state) == Some(DoorState::Closed);
    let gaps: BTreeMap<usize, BTreeSet<u32>> = acting
        .keys()
        .filter(|&&wall| !shut(wall))
        .map(|&wall| (wall, in_gap(&after, map, wall)))
        .collect();
    let all: BTreeSet<u32> = gaps.values().flatten().copied().collect();
    let seen = if all.is_empty() {
        BTreeSet::new()
    } else {
        seen_among(&after, map, Audience::Players, &all)
    };
    let watchers = watchers(&after, map, ground);
    // o que o grupo fica sabendo de uma porta não pode depender de um objeto que ele não vê
    let near = visible(&after, map, Audience::Players).0;
    let sees = |wall| sees_opening(&near, &board.doors.states_for_group(map), &watchers, wall);
    for (wall, who) in acting {
        let Some(before) = board.doors.condition(map, wall) else {
            continue;
        };
        let Some(gap) = gaps.get(&wall) else {
            shut_turned(board, map, (wall, before), &who, &sees, &mut more);
            let ends = who.iter().filter(|u| u.1 == DoorUse::Force);
            // quem forçou até o fim ainda está à porta, e de pé
            // (hoje ninguém que força cai neste Tick: na porta o salto não vale, o Preparo não paga movimento, e a queda do
            // Mestre já tirou a ação. Se um dia cair, perde só a tentativa, e o Tick fecha)
            let near = |id: &u32| {
                let there = after.pieces.get(*id);
                !out.drops.contains_key(id)
                    && there.is_some_and(|p| touches(board, map, *id, p, wall))
            };
            let open = more.doors.last().is_some_and(|d| d.0 == wall);
            let ends = ends.map(|u| u.0).filter(|id| !open && near(id));
            more.forced.extend(ends.map(|id| (id, wall)));
            continue;
        };
        let locking: Vec<u32> = who
            .iter()
            .filter(|u| u.1 == DoorUse::Lock)
            .map(|u| u.0)
            .collect();
        let closing: Vec<(u32, DoorUse)> = who
            .into_iter()
            .filter(|&(id, what)| {
                what.state().is_some() && !holds(board, id, gap, || !seen.is_disjoint(gap))
            })
            .collect();
        if closing.is_empty() {
            continue;
        }
        more.doors.push((wall, DoorState::Closed, false));
        // a que se fecha à vista do grupo não está trancada para ele, salvo se alguém a tranca logo em seguida
        let party = |ids: &[u32]| ids.iter().any(|&id| tells(board, id));
        let closers: Vec<u32> = closing.iter().map(|u| u.0).collect();
        let known = sees(wall) || party(&closers);
        let locks = !locking.is_empty();
        let told = if locks && (sees(wall) || party(&locking)) {
            !board.doors.unknown(map, wall)
        } else {
            before.told && !known
        };
        if (locks, told) != (false, before.told) {
            more.locks.push((wall, locks, told));
        }
        more.in_gap.extend(gap.first().map(|&id| (wall, id)));
        // em ordem de peça: o barulho é da primeira que a fecha depressa
        let slam = closing.iter().find(|(_, what)| *what == DoorUse::Slam);
        more.noise.extend(slam.map(|&(id, _)| (wall, id)));
    }
    more.forced.sort_unstable();
    more
}

/// O que muda na porta fechada do muro `wall`, que estava como em `before`, com quem age nela em `who`. No mesmo Tick, quem
/// destranca vem antes de quem abre, e quem tranca, depois, seja qual for o número das peças.
///
/// **O que o grupo sabe da tranca:** a que uma peça dele tentou abrir e não abriu, ou que ele viu trancarem, ele tem por
/// trancada; a que ele viu destrancarem ou abrirem, não. O que se faz longe da vista não mexe nisso.
fn shut_turned(
    board: &Board,
    map: &Map,
    (wall, before): (usize, Condition),
    who: &[(u32, DoorUse)],
    sees: &dyn Fn(usize) -> bool,
    more: &mut TickMore,
) {
    let does = |what| who.iter().any(|u| u.1 == what);
    let party = |what| who.iter().any(|&(id, w)| w == what && tells(board, id));
    let (mut locked, mut told) = (before.make.locked, before.told);
    let mut opened = false;
    if does(DoorUse::Unlock) {
        locked = false;
        told = told && !party(DoorUse::Unlock) && !sees(wall);
    }
    if does(DoorUse::Open) {
        if locked {
            // a trancada não se abre: quem tentou gastou o tempo
            told |= party(DoorUse::Open);
        } else {
            let revealed = board.doors.unknown(map, wall) && sees(wall);
            more.doors.push((wall, DoorState::Open, revealed));
            told = told && !party(DoorUse::Open) && !sees(wall);
            opened = true;
        }
    }
    if does(DoorUse::Lock) && !opened {
        told |= party(DoorUse::Lock) || (!locked && sees(wall));
        locked = true;
    }
    // da secreta que ele não conhece, o grupo não sabe nada
    told &= !board.doors.unknown(map, wall);
    if (locked, told) != (before.make.locked, before.told) {
        more.locks.push((wall, locked, told));
    }
}

/// As peças sobre a linha da porta do muro `wall`: o corpo ocupa o lugar dela fechada. O enxame conta com 1 cm, seja qual
/// for o raio do indivíduo: esse raio é do dono, e a vista dos outros não o traz ([`super::preview`]).
fn in_gap(board: &Board, map: &Map, wall: usize) -> BTreeSet<u32> {
    let Some(w) = map.walls().get(wall) else {
        return BTreeSet::new();
    };
    let over = |p: &Piece| {
        let radius = p.swarm.map_or(p.radius, |_| 1);
        check_path(radius, &[p.pos, p.pos], &[*w], &[], &[]).is_err()
    };
    let pieces = board.pieces.iter();
    pieces.filter(|(_, p)| over(p)).map(|(&id, _)| id).collect()
}

/// O grupo vê o que a peça `id` tenta: a de jogador, e o aliado que mostra as intenções.
pub(super) fn shows(board: &Board, id: u32) -> bool {
    is_player(board, id) || board.allies.get(id) == Some(&true)
}

/// As peças do vão `gap` seguram a porta que a peça `id` fecha. Para a que o grupo acompanha ([`shows`]), só contam as que
/// ele vê (`seen`), porque a porta que não se fechasse contaria a escondida. Para a outra do Mestre, contam todas.
fn holds(board: &Board, id: u32, gap: &BTreeSet<u32>, seen: impl FnOnce() -> bool) -> bool {
    !gap.is_empty() && (!shows(board, id) || seen())
}

/// Como a ordem `order` (com o passo que o fechamento usou) da peça `id` segue no Tick seguinte. `None` se acabou: a
/// peça saltou, chegou ao fim do caminho, ou podia andar e não saiu do lugar, ou quase: as outras peças a deixaram andar menos de um
/// décimo do que andaria sem elas (ADR 0025, item 5). A que mira uma peça só acaba no salto.
/// Quem não podia andar nesta fase guarda a ordem inteira.
///
/// Só lê o que o grupo vê: a ordem, a fase da peça e onde ela terminou. "Foi barrada" não serve: o passo dela pode
/// acabar no mesmo lugar com e sem uma escondida logo adiante (ADR 0018).
fn goes_on(
    board: &Board,
    (id, order): (u32, &Order),
    out: &TickOutcome,
    field: Field<'_>,
    minds: &Minds<'_>,
) -> Option<Going> {
    if out.drops.contains_key(&id) {
        return None;
    }
    let whole = Going::Same {
        piece: id,
        passed: 0,
    };
    let p = board.pieces.get(id)?;
    if target(order).is_some() || board.clock.move_cap(id, Some(&p.pace)).is_err() {
        return Some(whole);
    }
    let at = *out.positions.get(&id)?;
    let passed = passed_points(&p.body(), &in_phase(board, id, order), at, field);
    // os pontos em cima dela já estavam passados. A que terminou onde começou só andou se o caminho deu a volta até ali
    let (len, before) = match order {
        Order::GoAlong { path, .. } | Order::Use { path, .. } => {
            let here = path.iter().take_while(|&&q| q == p.pos).count();
            (path.len(), here)
        }
        _ => (1, 0),
    };
    let held = || minds.is_held(id, &in_phase(board, id, order), at);
    (passed < len && (at != p.pos || passed > before) && !held()).then(|| Going::Same {
        piece: id,
        passed: u32::try_from(passed).unwrap_or(u32::MAX),
    })
}

/// O máximo de eventos do fechamento do Tick, contando o `tick`. O limite é deste fechamento, e quem corta é o motor; o
/// do banco é de 1.100 por intenção, e um Tick cheio poderia passar dele e não fecharia.
const CLOSE_EVENTS_MAX: usize = 256;

/// As quedas do fechamento vêm logo depois dele, e o `esbarrou` de quem parou noutro lugar ao cair sai: ele diz onde a peça está.
fn with_fall(all: &mut Vec<EventKind>, bumps: &mut Vec<EventKind>, fell: Option<EventKind>) {
    if let Some(EventKind::Fell { falls }) = &fell {
        let moved = |id: u32| falls.iter().any(|f| f.piece == id && f.to.is_some());
        bumps.retain(|b| !matches!(b, EventKind::Bumped { piece, .. } if moved(*piece)));
    }
    all.extend(fell);
}

/// Os `esbarrou` que cabem em `room` eventos. Se todos cabem, são eles, sem mudar nada. Se não, saem na mesma ordem os
/// que ficam, e no fim o `esbarroes_omitidos` com quantos ficaram de fora. Ficam primeiro os das peças de jogador
/// (`player`), e depois os das do Mestre; em cada grupo, o primeiro de cada peça antes do segundo de qualquer uma, e no
/// empate a peça de número menor: uma peça só não gasta o lugar das outras.
fn fitted(bumps: Vec<EventKind>, room: usize, player: &dyn Fn(u32) -> bool) -> Vec<EventKind> {
    if bumps.len() <= room {
        return bumps;
    }
    let mut times: BTreeMap<u32, usize> = BTreeMap::new();
    let mut ranks: Vec<(bool, usize, u32, usize)> = bumps
        .iter()
        .enumerate()
        .filter_map(|(at, e)| {
            let EventKind::Bumped { piece, .. } = e else {
                return None;
            };
            let time = times.entry(*piece).or_default();
            *time += 1;
            Some((!player(*piece), *time, *piece, at))
        })
        .collect();
    ranks.sort_unstable();
    let stay: BTreeSet<usize> = ranks
        .iter()
        .take(room.saturating_sub(1))
        .map(|r| r.3)
        .collect();
    let count = u32::try_from(bumps.len() - stay.len()).unwrap_or(u32::MAX);
    let mut out: Vec<EventKind> = bumps
        .into_iter()
        .enumerate()
        .filter(|(at, _)| stay.contains(at))
        .map(|(_, e)| e)
        .collect();
    out.push(EventKind::BumpsOmitted { count });
    out
}

/// A peça de jogador.
pub(super) fn is_player(board: &Board, id: u32) -> bool {
    board
        .pieces
        .get(id)
        .is_some_and(|p| matches!(p.owner, Owner::Player(_)))
}

/// Os `esbarrou` do fechamento do Tick (ADR 0018, item 11): o Mestre sabe de todo encontro do que o grupo via no começo
/// do Tick com o que ele não via. São os das peças ([`piece_bumps`]) e os das portas ([`door_bumps`]), em ordem de número
/// da peça, as peças (pelo número) antes das portas (pelo muro).
fn tick_bumps(
    board: &Board,
    (map, ground): (&Map, &Ground),
    bodies: &BTreeMap<u32, Body>,
    tick: &TickOutcome,
) -> Vec<EventKind> {
    let mut all = piece_bumps(board, map, tick);
    all.extend(door_bumps(board, (map, ground), bodies, tick));
    // estável: para a mesma peça, as peças vêm antes das portas
    all.sort_by_key(|e| match e {
        EventKind::Bumped { piece, .. } => *piece,
        _ => u32::MAX,
    });
    all
}

/// Se a peça de raio `radius` em `at` está encostada na porta: a menos de 2 cm da parte dela que barra com folga
/// (`loose`, a de [`trimmed`]), ou sobre a porta inteira `door`.
fn at_door(at: Point, radius: i32, (door, loose): (Wall, Option<Wall>)) -> bool {
    let hits = |r: i32, w: Wall| check_path(r, &[at, at], &[w], &[], &[]).is_err();
    hits(radius, door) || loose.is_some_and(|w| hits(radius + 2, w))
}

/// O `esbarrou` na porta fechada do fechamento do Tick (ADR 0018, item 11): a peça com ordem, de jogador ou do Mestre,
/// que o grupo via no começo do Tick e que termina encostada numa porta fechada (a menos de 2 cm, a folga do
/// arredondamento da parada) em que não estava encostada no começo, quando o grupo não via essa porta. Só a porta que o
/// grupo conhece como porta: a comum e a secreta revelada (a secreta escondida é muro para o grupo, e a janela barra
/// sempre). O `em` é o muro no número do Mestre, como na `mover`.
///
/// O enxame barrado por uma porta encostada num muro baixo para antes do muro, longe dela. Por isso, o que terminaria
/// noutro lugar com as portas que o grupo não vê abertas também esbarra: em cada uma que, sozinha, o para ali. Nada diz
/// se ele já estava parado por ela no Tick anterior, e por isso avisa a cada Tick, até o que não saiu do lugar. Só se
/// confere a porta que o trajeto da ordem dele toca: a outra não muda onde ele termina.
fn door_bumps(
    board: &Board,
    (map, ground): (&Map, &Ground),
    bodies: &BTreeMap<u32, Body>,
    tick: &TickOutcome,
) -> Vec<EventKind> {
    let shut: Vec<(usize, Wall)> = board
        .doors
        .all()
        .iter()
        .filter(|d| d.state == DoorState::Closed)
        .filter(|d| {
            map.openings().iter().any(|o| {
                o.wall() == d.wall && o.kind() == OpeningKind::Door && (d.revealed || !o.secret())
            })
        })
        .filter_map(|d| map.walls().get(d.wall).map(|w| (d.wall, *w)))
        .collect();
    if shut.is_empty() {
        return Vec::new();
    }
    let ends: Vec<(u32, &Piece, Point)> = board
        .orders
        .iter()
        .filter_map(|(&id, _)| Some((id, board.pieces.get(id)?, *tick.positions.get(&id)?)))
        .collect();
    // sem ninguém perto da porta inteira, a vista não se calcula
    let near = |w: Wall| {
        ends.iter()
            .any(|&(_, p, end)| at_door(end, p.pass_radius(), (w, Some(w))))
    };
    if tick.walled.is_empty() && !shut.iter().any(|&(_, w)| near(w)) {
        return Vec::new();
    }
    let now = seen_now(board, map, Audience::Players);
    // a faixa de 2 cm não atravessa muro: vale para a porta sem as pontas encostadas nele ([`trimmed`]). Como na rota, a
    // porta fechada que o grupo vê é muro, e só as outras saem da conta
    let unseen: Vec<(usize, Wall)> = shut
        .into_iter()
        .filter(|(id, _)| !now.doors.contains(id))
        .collect();
    let open: Vec<usize> = unseen.iter().map(|&(id, _)| id).collect();
    let walls = walls_for(board, map, true, &open);
    let difficult = map.difficult();
    let walk_with = |walls: &[Wall], swarm: (u32, &Order)| {
        let field = Field {
            walls,
            difficult: &difficult,
            ground: Some(ground),
        };
        swarm_walk(bodies, swarm, field)
    };
    // os enxames à vista que uma porta destas parou, com o trajeto da ordem de cada um
    let held: Vec<(u32, &Order, Point, Vec<Point>)> = tick
        .walled
        .iter()
        .filter(|&(id, _)| !unseen.is_empty() && now.pieces.contains(id))
        .filter_map(|(&id, order)| {
            let pos = *tick.positions.get(&id)?;
            let (end, path) = walk_with(&walls, (id, order))?;
            (end != pos).then_some((id, order, pos, path))
        })
        .collect();
    let mut bumps = Vec::new();
    for (wall, w) in unseen {
        let door = (w, trimmed(w, &walls));
        // a folga cobre o arredondamento: nenhum ponto inteiro do Tick sai 1 cm da reta
        let meets = |id: u32, path: &[Point]| {
            let radius = bodies.get(&id).map_or(0, Body::pass_radius);
            check_path(radius + 2, path, &[w], &[], &[]).is_err()
        };
        let mut met = held.iter().filter(|h| meets(h.0, &h.3)).peekable();
        let mut stopped: Vec<u32> = Vec::new();
        if met.peek().is_some() {
            let others: Vec<usize> = open.iter().copied().filter(|&o| o != wall).collect();
            let alone = walls_for(board, map, true, &others);
            let stops = |&(id, order, pos, _): &&(u32, &Order, Point, Vec<Point>)| {
                walk_with(&alone, (*id, order)).is_some_and(|(end, _)| end == *pos)
            };
            stopped.extend(met.filter(stops).map(|h| h.0));
        }
        for &(piece, p, pos) in &ends {
            let touches = now.pieces.contains(&piece)
                && at_door(pos, p.pass_radius(), door)
                && !at_door(p.pos, p.pass_radius(), door);
            if touches || stopped.contains(&piece) {
                bumps.push(EventKind::Bumped {
                    piece,
                    into: Bump::Wall(wall),
                    pos,
                });
            }
        }
    }
    bumps
}

/// A colada do Tick (`crate::tick`): a peça de raio `ra` em `a` está a menos de 1 cm de encostar na de raio `rb` em
/// `b`. Entre pontos inteiros é a mesma conta da partição do Tick.
fn glued_at((a, ra): (Point, i32), (b, rb): (Point, i32)) -> bool {
    let dx = i64::from(a.x()) - i64::from(b.x());
    let dy = i64::from(a.y()) - i64::from(b.y());
    let r = i64::from(ra) + i64::from(rb) + 1;
    dx * dx + dy * dy < r * r
}

/// O `esbarrou` nas peças do fechamento do Tick: para cada peça que o grupo via no começo dele, de jogador ou do Mestre,
/// com ou sem ordem, e cada peça de pé que ele não via, se as duas não começaram coladas ([`glued_at`]). Vale quando a
/// que ele não via:
/// - barrou a outra no caminho ([`TickOutcome::hits`]);
/// - mudou o lugar dela no assentamento ([`TickOutcome::pushes`]), sozinha ou só com outras que ele também não via;
/// - terminou colada nela, sem importar qual das duas andou.
///
/// O enxame fica de fora, de um lado e do outro: ele não barra nem é barrado.
fn piece_bumps(board: &Board, map: &Map, tick: &TickOutcome) -> Vec<EventKind> {
    let end = |id: u32, p: &Piece| tick.positions.get(&id).copied().unwrap_or(p.pos);
    let mut met: Vec<(u32, Vec<u32>)> = tick.hits.iter().map(|(&id, &q)| (id, vec![q])).collect();
    met.extend(tick.pushes.iter().cloned());
    let all: Vec<(u32, &Piece, Point)> = board
        .pieces
        .iter()
        .filter(|(_, p)| p.swarm.is_none())
        .map(|(&id, p)| (id, p, end(id, p)))
        .collect();
    for &(a, pa, ea) in all.iter().filter(|(_, p, e)| p.pos != *e) {
        for &(b, pb, eb) in &all {
            if a != b && glued_at((ea, pa.radius), (eb, pb.radius)) {
                met.push((a, vec![b]));
                met.push((b, vec![a]));
            }
        }
    }
    // a de jogador o grupo sempre vê, e a escondida, nunca: esses pares saem sem a vista
    met.retain(|(id, by)| {
        (is_player(board, *id) || !board.hidden.contains(*id))
            && !by.iter().any(|&q| is_player(board, q))
    });
    if met.is_empty() {
        return Vec::new();
    }
    let ids = met
        .iter()
        .flat_map(|(id, by)| by.iter().chain([id]))
        .copied()
        .collect();
    let seen = seen_among(board, map, Audience::Players, &ids);
    met.retain(|(_, by)| !by.iter().any(|q| seen.contains(q)));
    // em ordem da peça e depois da outra, cada par uma vez
    let mut bumps = Vec::new();
    for &piece in &seen {
        let by = met.iter().filter(|(id, _)| *id == piece);
        let by: BTreeSet<u32> = by.flat_map(|(_, by)| by.iter().copied()).collect();
        let Some(me) = board.pieces.get(piece) else {
            continue;
        };
        bumps.extend(by.into_iter().filter_map(|q| {
            let other = board.pieces.get(q)?;
            let new = other.standing && !glued_at((me.pos, me.radius), (other.pos, other.radius));
            new.then(|| EventKind::Bumped {
                piece,
                into: Bump::Piece(q),
                pos: end(piece, me),
            })
        }));
    }
    bumps
}

/// A R1 (ADR 0018, item 11): a ordem de peça de jogador que mira uma peça que o grupo via e deixou de ver com os
/// eventos `kinds` vira um `ordem` de ir até onde o alvo estava antes deles (a marca) e parar. Vale com ou sem a
/// marca na vista: o grupo já viu o alvo ali. O alvo tirado conta como o que saiu da vista. A ordem que os eventos
/// trocaram, ou tiraram por outro motivo, fica como está.
fn lost_targets(
    board: &Board,
    map: &Map,
    kinds: &[EventKind],
    before: Before<'_>,
) -> Vec<EventKind> {
    if !kinds.iter().any(may_hide) {
        return Vec::new();
    }
    lost_after(board, map, kinds, before)
        .into_iter()
        .filter_map(|(piece, mark)| {
            Some(EventKind::Ordered {
                piece,
                order: to_mark(board.orders.get(piece)?, mark?),
            })
        })
        .collect()
}

/// As peças de jogador cuja ordem, depois de `kinds`, mira uma peça fora da vista do grupo: com a marca, onde o alvo
/// estava, se o grupo o via antes, e sem ela, se já não o via.
pub(super) fn lost_after(
    board: &Board,
    map: &Map,
    kinds: &[EventKind],
    before: Before<'_>,
) -> Vec<(u32, Option<Point>)> {
    let chasing = || {
        board
            .orders
            .iter()
            .filter(|&(&id, _)| is_player(board, id))
            .filter_map(|(&id, o)| target(o).map(|t| (id, o, t)))
    };
    if chasing().next().is_none() {
        return Vec::new();
    }
    let mut after = board.clone();
    if !kinds.iter().all(|k| apply_kind(&mut after, map, k)) {
        return Vec::new();
    }
    // só os alvos das ordens que ficaram (e das que caíram porque o alvo foi tirado: para o grupo, o alvo tirado e
    // o escondido são iguais), e a vista de antes só dos que não estão à vista agora
    let kept: Vec<(u32, &Order, u32)> = chasing()
        .filter(|&(id, o, t)| {
            after.orders.get(id) == Some(o)
                || (after.orders.get(id).is_none()
                    && after.pieces.get(id).is_some()
                    && after.pieces.get(t).is_none())
        })
        .collect();
    let targets: BTreeSet<u32> = kept.iter().map(|&(_, _, t)| t).collect();
    let now = seen_among(&after, map, Audience::Players, &targets);
    let lost: Vec<(u32, u32)> = kept
        .into_iter()
        .filter(|&(_, _, t)| !now.contains(&t))
        .map(|(id, _, t)| (id, t))
        .collect();
    if lost.is_empty() {
        return Vec::new();
    }
    let before = before(&lost.iter().map(|&(_, t)| t).collect());
    lost.into_iter()
        .map(|(id, t)| {
            let there = board.pieces.get(t).filter(|_| before.contains(&t));
            (id, there.map(|p| p.pos))
        })
        .collect()
}

/// O evento pode tirar uma peça da vista do grupo: muda o lugar de uma peça, uma porta, um olho do grupo ou a
/// escondida. Virar, o relógio, as ordens, a Vida de quem segue acima de 0 e as condições não mudam a vista; pôr, mostrar e aliar só a aumentam. O fechamento
/// do Tick muda o lugar das peças, e quem confere é ele mesmo ([`close`]), porque a marca vai
/// no `seguem`. O completar também ([`complete`]), e a peça que volta ([`super::one`]).
pub(super) fn may_hide(kind: &EventKind) -> bool {
    match kind {
        // quem desmaia deixa de ver, também o enxame e quem já estava no chão, que não caem
        EventKind::HpSet { hp, .. } => hp.is_some_and(Wounds::is_out),
        // desligado, pode desmaiar; ligado, só muda a vista quem se levanta
        EventKind::StaysUpSet { on, up, .. } => !on || up.is_some(),
        EventKind::Removed { .. }
        | EventKind::Moved { .. }
        | EventKind::Repositioned { .. }
        | EventKind::Downed { .. }
        | EventKind::Fell { .. }
        | EventKind::Stood { .. }
        | EventKind::Door { .. }
        | EventKind::DoorAdjusted { .. }
        | EventKind::DoorStruck { .. }
        | EventKind::ObjectSet { .. }
        | EventKind::ObjectStruck { .. }
        | EventKind::Hidden { .. }
        | EventKind::Unallied { .. } => true,
        EventKind::Placed { .. }
        | EventKind::Faced { .. }
        | EventKind::Clock(_)
        | EventKind::Entered { .. }
        | EventKind::Ordered { .. }
        | EventKind::TickClosed { .. }
        | EventKind::Completed { .. }
        | EventKind::PieceBack { .. }
        | EventKind::Reverted { .. }
        | EventKind::Restored { .. }
        | EventKind::Shown { .. }
        | EventKind::Allied { .. }
        | EventKind::FoesShown { .. }
        | EventKind::ConditionSet { .. }
        | EventKind::Bumped { .. }
        | EventKind::BumpsOmitted { .. } => false,
    }
}

/// A ordem de ir até `dest` e parar, com o passo da ordem `o` (e o salto, se ela declarava).
pub(super) fn to_mark(o: &Order, dest: Point) -> Order {
    let (speed, jump) = match o {
        Order::GoTo { speed, jump, .. }
        | Order::GoAlong { speed, jump, .. }
        | Order::Approach { speed, jump, .. } => (*speed, *jump),
        Order::Follow { speed, .. } | Order::Use { speed, .. } | Order::Climb { speed, .. } => {
            (*speed, false)
        }
    };
    Order::GoTo { dest, speed, jump }
}

/// O que o histórico deixa valendo, e o que se pode refazer: os números dos eventos.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct History {
    /// Os eventos que ainda valem, em ordem. O último é o que o desfazer desfaz.
    pub valid: Vec<u64>,
    /// Os desfeitos que ainda voltam, do mais novo ao mais velho. O último é o que o refazer devolve.
    pub undone: Vec<u64>,
}

/// Lê o histórico depois do `base`, conferindo-o: a versão, os números seguidos a partir do `base`, cada desfeito mirando o
/// último que ainda valia, e cada restaurado, o último desfeito. Um evento comum esvazia o que se podia refazer. O desfeito
/// ou o restaurado que mira um evento do `base` ou de antes pede um `base` mais antigo (`OlderBase`).
pub fn history(base: u64, log: &[Event]) -> Result<History, ApplyError> {
    let mut h = History::default();
    let mut expect = base;
    // tira do topo de `from` o evento `seq` e o põe em `to`
    let pass = |from: &mut Vec<u64>, to: &mut Vec<u64>, seq: u64| match from.pop() {
        Some(top) if top == seq => {
            to.push(top);
            Ok(())
        }
        None if seq <= base => Err(ApplyError::OlderBase),
        _ => Err(ApplyError::Mismatch),
    };
    for e in log {
        expect = expect.checked_add(1).ok_or(ApplyError::Seq)?;
        if e.v != e.kind.version() {
            return Err(ApplyError::Version);
        }
        if e.seq != expect {
            return Err(ApplyError::Seq);
        }
        match e.kind {
            EventKind::Reverted { seq } => pass(&mut h.valid, &mut h.undone, seq)?,
            EventKind::Restored { seq } => pass(&mut h.undone, &mut h.valid, seq)?,
            _ => {
                h.undone.clear();
                h.valid.push(e.seq);
            }
        }
    }
    Ok(h)
}

/// O evento `next` sai e volta junto com o `first`, da mesma intenção: o que não muda o estado, ou a ação da porta que a
/// ordem de parar começou logo depois, ou o esconder da peça posta já escondida.
fn goes_with(first: &Event, next: &Event) -> bool {
    matches!(
        next.kind,
        EventKind::Bumped { .. } | EventKind::BumpsOmitted { .. } | EventKind::Fell { .. }
    ) || (first.seq.checked_add(1) == Some(next.seq)
        && (starts_after(&first.kind, &next.kind)
            || placed_hidden(&first.kind, &next.kind)
            || strikes_after(&first.kind, &next.kind)))
}

/// Refaz o estado a partir do `base` (o instantâneo do começo de um Tick, ou o combate novo) com o histórico
/// depois dele: aplica os eventos que ainda valem (os restaurados também) e pula os desfeitos. O `seq` do estado refeito é o do último
/// evento gravado. Puro.
pub fn replay(base: &Board, map: &Map, log: &[Event]) -> Result<Board, ApplyError> {
    if base.map != Board::map_hash(map) {
        return Err(ApplyError::MapMismatch);
    }
    let valid = history(base.seq, log)?.valid;
    let mut b = base.clone();
    for e in log.iter().filter(|e| valid.binary_search(&e.seq).is_ok()) {
        if !apply_kind(&mut b, map, &e.kind) {
            return Err(ApplyError::Mismatch);
        }
    }
    b.seq = log.last().map_or(base.seq, |e| e.seq);
    Ok(b)
}

/// Quantos eventos um desfazer tira, ou um refazer devolve, de uma vez, no máximo: um fechamento do Tick inteiro sempre cabe.
const UNDO_EVENTS_MAX: usize = CLOSE_EVENTS_MAX;

/// `next` é o começo da ação na porta que vem com a ordem de parar `stop`, da mesma peça, na mesma intenção.
pub fn starts_after(stop: &EventKind, next: &EventKind) -> bool {
    match (stop, next) {
        (
            EventKind::Ordered { piece, order },
            EventKind::Clock(ClockEvent::Declare { piece: who, action }),
        ) => piece == who && halts(order) && matches!(action.kind, ActionKind::Door { .. }),
        _ => false,
    }
}

/// `next` é o golpe na porta ou no objeto, ou o ficar de pé, que a ação fora de hora `paid` acabou de pagar: os dois são de uma
/// intenção só.
pub fn strikes_after(paid: &EventKind, next: &EventKind) -> bool {
    match (paid, next) {
        (
            EventKind::Clock(ClockEvent::OffBeat { piece, what }),
            EventKind::DoorStruck { piece: who, .. }
            | EventKind::ObjectStruck { piece: who, .. }
            | EventKind::Stood { piece: who, .. },
        ) => piece == who && matches!(what, OffBeat::Other { .. }),
        _ => false,
    }
}

/// `next` é o esconder sem marca da peça que `first` pôs: o par que a intenção de pôr escondida grava.
pub fn placed_hidden(first: &EventKind, next: &EventKind) -> bool {
    match (first, next) {
        (EventKind::Placed { piece, .. }, EventKind::Hidden { piece: who, mark }) => {
            piece == who && !mark
        }
        _ => false,
    }
}

/// O Mestre desfaz o evento `seq`, que tem de ser o último que ainda vale (ADR 0017, item 8). `base` é o
/// instantâneo do começo de um Tick, ou o combate novo, e `log` o histórico depois dele. Devolve os eventos
/// `desfeito` e o estado refeito sem o que se desfez. Puro.
///
/// Com `until`, o último que ainda vale é ele, e saem de uma vez o `seq` e os que valem depois dele, se só o `seq` muda o
/// estado: um `desfeito` por evento, do mais novo ao mais velho. Vale também para a ordem de parar com a ação da porta que
/// a mesma peça começou logo depois, que saem da mesma intenção, e para o par da peça posta escondida.
///
/// A peça posta escondida sai num pedido só, também sem `until`: desfazer só o esconder a mostraria ao grupo. O esconder sem
/// marca que vem logo depois do pôr da mesma peça leva o pôr junto, também se foram dois gestos. Se o que veio antes do
/// esconder está no `base`, que não diz o que foi, a resposta é [`Refusal::OlderBase`].
///
/// O `seq` que está no `base` ou antes dá [`Refusal::OlderBase`] antes das outras, para quem chama descer a um base mais
/// antigo.
pub fn undo(
    base: &Board,
    map: &Map,
    role: Role,
    log: &[Event],
    seq: u64,
    until: Option<u64>,
) -> Result<(Vec<Event>, Board), Refusal> {
    master(role)?;
    if base.map != Board::map_hash(map) {
        return Err(Refusal::MapMismatch);
    }
    let valid = history(base.seq, log).map_err(bad_history)?.valid;
    if until.is_some() && base.seq > 0 && seq <= base.seq {
        return Err(Refusal::OlderBase);
    }
    if log.iter().any(|e| e.seq == seq && is_turn(&e.kind)) {
        return Err(Refusal::UndoUndo);
    }
    match valid.last() {
        None if base.seq == 0 => return Err(Refusal::NothingToUndo),
        None => return Err(Refusal::OlderBase),
        Some(&top) if top != until.unwrap_or(seq) => return Err(Refusal::NotLast),
        Some(_) => {}
    }
    valid.binary_search(&seq).map_err(|_| Refusal::NotLast)?;
    let at = |seq: u64| log.iter().find(|e| e.seq == seq).map(|e| &e.kind);
    let seq = match (at(seq), seq.checked_sub(1)) {
        // o base não diz se o último evento dele pôs a peça
        (Some(EventKind::Hidden { mark: false, .. }), Some(before)) if before == base.seq => {
            return Err(Refusal::OlderBase);
        }
        (Some(hidden), Some(before)) if at(before).is_some_and(|k| placed_hidden(k, hidden)) => {
            before
        }
        // a queda sai com o que a causou, que vem logo antes dela
        (Some(EventKind::Fell { .. }), Some(before)) => {
            if before == base.seq {
                return Err(Refusal::OlderBase);
            }
            before
        }
        _ => seq,
    };
    let at = valid.binary_search(&seq).map_err(|_| Refusal::NotLast)?;
    let gone = valid.get(at..).unwrap_or(&[]);
    let first = log.iter().find(|e| e.seq == seq);
    let with = |e: &Event| first.is_some_and(|f| goes_with(f, e));
    if log
        .iter()
        .any(|e| e.seq > seq && gone.binary_search(&e.seq).is_ok() && !with(e))
    {
        return Err(Refusal::NotLast);
    }
    if gone.len() > UNDO_EVENTS_MAX {
        return Err(Refusal::TooManyToUndo);
    }
    let kinds = gone.iter().rev().map(|&seq| EventKind::Reverted { seq });
    extend(base, map, log, kinds)
}

/// O `desfeito` ou o `restaurado`: só mexe no que vale do histórico, e não se aplica sozinho.
pub(super) fn is_turn(kind: &EventKind) -> bool {
    matches!(
        kind,
        EventKind::Reverted { .. } | EventKind::Restored { .. }
    )
}

pub(super) fn bad_history(e: ApplyError) -> Refusal {
    match e {
        ApplyError::OlderBase => Refusal::OlderBase,
        _ => Refusal::BadHistory,
    }
}

/// Os eventos `kinds` no fim do histórico, e o estado refeito com eles.
fn extend(
    base: &Board,
    map: &Map,
    log: &[Event],
    kinds: impl Iterator<Item = EventKind>,
) -> Result<(Vec<Event>, Board), Refusal> {
    let mut last = log.last().map_or(base.seq, |e| e.seq);
    let mut all = log.to_vec();
    for kind in kinds {
        last = last.checked_add(1).ok_or(Refusal::Overflow)?;
        all.push(Event {
            v: kind.version(),
            seq: last,
            kind,
        });
    }
    let board = replay(base, map, &all).map_err(|_| Refusal::BadHistory)?;
    Ok((all.split_off(log.len()), board))
}

/// O Mestre refaz o evento `seq`, que tem de ser o último desfeito, enquanto nada novo aconteceu depois. `base` e `log` são
/// os do [`undo`]. Volta também, dos desfeitos que vêm em seguida, o que é da mesma intenção: os `esbarrou` do fechamento do
/// Tick, a ação da porta que a ordem de parar começou, e o esconder da peça posta já escondida. Os `esbarrou` que passam do
/// teto de um pedido voltam no seguinte. Devolve um `restaurado` por evento, do mais velho ao mais novo, e o estado refeito.
/// Puro.
///
/// Se o que se podia refazer pode estar no `base` ou antes, dá [`Refusal::OlderBase`]; com um evento comum depois dele, não há
/// o que procurar mais atrás.
pub fn restore(
    base: &Board,
    map: &Map,
    role: Role,
    log: &[Event],
    seq: u64,
) -> Result<(Vec<Event>, Board), Refusal> {
    master(role)?;
    if base.map != Board::map_hash(map) {
        return Err(Refusal::MapMismatch);
    }
    let undone = history(base.seq, log).map_err(bad_history)?.undone;
    let Some(&top) = undone.last() else {
        return Err(if base.seq > 0 && log.iter().all(|e| is_turn(&e.kind)) {
            Refusal::OlderBase
        } else {
            Refusal::NothingToRedo
        });
    };
    if top != seq {
        return Err(Refusal::NotLastUndone);
    }
    let at = |seq: u64| {
        let i = log.binary_search_by_key(&seq, |e| e.seq).ok()?;
        log.get(i)
    };
    let first = at(seq).ok_or(Refusal::BadHistory)?;
    let rest = undone.iter().rev().skip(1);
    let rest = rest.take_while(|&&n| at(n).is_some_and(|e| goes_with(first, e)));
    let back = std::iter::once(&seq).chain(rest).take(UNDO_EVENTS_MAX);
    let kinds = back.map(|&seq| EventKind::Restored { seq });
    extend(base, map, log, kinds)
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;

    /// O corte da peça comum.
    fn cut(
        radius: i32,
        route: &[Point],
        (walls, fixed): (&[Wall], &[Shape]),
        unseen: (&[Numbered], &[(Bump, Wall)]),
        allies: (&[Numbered], &[Numbered]),
    ) -> (Vec<Point>, Option<Bump>) {
        super::cut(radius, route, (walls, fixed, None), unseen, allies)
    }

    fn p(x: i32, y: i32) -> Point {
        Point::new(x, y).unwrap_or_else(|_| panic!("ponto {x} {y}"))
    }

    fn wall(a: Point, b: Point, thickness: i32) -> Wall {
        Wall::new(a, b, thickness).unwrap_or_else(|_| panic!("muro {a:?} {b:?}"))
    }

    fn circle(at: Point, radius: i32) -> Shape {
        Shape::circle(at, radius).unwrap_or_else(|_| panic!("peça {at:?}"))
    }

    /// Os `esbarrou` das peças dadas, em ordem, cada um com o seu número no `em`.
    fn bumps(pieces: &[u32]) -> Vec<EventKind> {
        let at = p(0, 0);
        (0..)
            .zip(pieces)
            .map(|(n, &piece)| EventKind::Bumped {
                piece,
                into: Bump::Piece(n),
                pos: at,
            })
            .collect()
    }

    /// Os que ficam no corte (a peça e o número do `em`), e quantos ficaram de fora. As peças até a 9 são de jogador.
    fn kept(pieces: &[u32], room: usize) -> (Vec<(u32, u32)>, Option<u32>) {
        let mut out = fitted(bumps(pieces), room, &|id| id < 10);
        assert!(out.len() <= room);
        let count = match out.last() {
            Some(&EventKind::BumpsOmitted { count }) => {
                out.pop();
                Some(count)
            }
            _ => None,
        };
        let stay = out
            .iter()
            .map(|e| match e {
                EventKind::Bumped {
                    piece,
                    into: Bump::Piece(n),
                    ..
                } => (*piece, *n),
                _ => panic!("devia ser esbarrou: {e:?}"),
            })
            .collect();
        (stay, count)
    }

    /// Com objetos no mapa, o pedido do jogador procura uma vez só o que o grupo vê: é a parte cara da conta.
    #[test]
    fn the_group_looks_once() {
        let text = r#"{"version":6,"nome":"m","fonte":"Centelha","licenca":"x","largura":1000,"altura":1000,"regioes":[],"muros":[],"beiras":[],
            "objetos":[{"tipo":"caixote","pontos":[[600,600],[700,600],[700,700],[600,700]],"altura":100}]}"#;
        let map = Map::from_json(text).unwrap_or_else(|e| panic!("mapa: {e}"));
        let mut board = Board::new(&map, crate::clock::Mode::Pgr);
        for (piece, x, owner) in [(1, 200, Owner::Player(7)), (2, 400, Owner::Master)] {
            let body = Piece {
                pos: p(x, 200),
                radius: 25,
                facing: Dir::new(1, 0).unwrap_or_else(|_| panic!("direção")),
                standing: true,
                side: u32::from(owner == Owner::Master),
                overhead_lift: 60,
                reach: 100,
                height: 170,
                support: crate::ground::Support::Biped,
                owner,
                pace: Pace {
                    movement_cm: 400,
                    dash_cm: 700,
                    run_cm: 900,
                },
                key: None,
                swarm: None,
            };
            let events = validate(&board, &map, Role::Master, &Intent::Place { piece, body });
            for e in events.unwrap_or_else(|e| panic!("pôr: {e:?}")) {
                assert_eq!(apply(&mut board, &map, &e), Ok(()));
            }
        }
        let looks = std::cell::Cell::new(0);
        let group = || {
            looks.set(looks.get() + 1);
            seen_now(&board, &map, Audience::Players)
        };
        let before = |ids: &BTreeSet<u32>| seen_among(&board, &map, Audience::Players, ids);
        let walk = Intent::Move {
            piece: 1,
            route: vec![p(200, 200), p(200, 300)],
            expect: p(200, 200),
        };
        let role = Role::Player(7);
        let done = validate_with(&board, &map, role, &walk, (&group, &before), None);
        assert!(done.is_ok(), "{done:?}");
        assert_eq!(done, validate(&board, &map, role, &walk));
        assert_eq!(looks.get(), 1);
    }

    /// O corte à mão: o que cabe não muda; o que não cabe perde o lugar da conta; as de jogador primeiro, o primeiro de
    /// cada peça antes do segundo de qualquer uma, e a ordem dos que ficam é a de antes.
    #[test]
    fn the_cut_by_hand() {
        let all = [1, 1, 1, 2, 2, 20, 20, 21];
        let whole: Vec<(u32, u32)> = all.iter().copied().zip(0..).collect();
        assert_eq!(kept(&all, 9), (whole.clone(), None));
        assert_eq!(kept(&all, 8), (whole, None));
        // sete lugares: seis ficam. Todos os de jogador, e o primeiro da 20
        let six = vec![(1, 0), (1, 1), (1, 2), (2, 3), (2, 4), (20, 5)];
        assert_eq!(kept(&all, 7), (six, Some(2)));
        // o segundo da 2 antes do terceiro da 1
        let four = vec![(1, 0), (1, 1), (2, 3), (2, 4)];
        assert_eq!(kept(&all, 5), (four, Some(4)));
        assert_eq!(kept(&all, 4), (vec![(1, 0), (1, 1), (2, 3)], Some(5)));
        assert_eq!(kept(&all, 3), (vec![(1, 0), (2, 3)], Some(6)));
        // sem jogador, o primeiro da 21 antes do segundo da 20
        assert_eq!(kept(&[20, 20, 21], 3).1, None);
        assert_eq!(
            kept(&[20, 20, 21, 21], 3),
            (vec![(20, 0), (21, 2)], Some(2))
        );
    }

    /// Só a porta que barra é marcada, na ordem do arquivo: nem a janela, que barra sempre, nem o muro, nem a borda.
    #[test]
    fn only_the_shut_doors_are_marked() {
        let wall = |x: i32, tail: &str| {
            format!(r#"{{"de": [{x}, 0], "ate": [{x}, 90], "espessura": 10{tail}}}"#)
        };
        let gap = |kind: &str| {
            format!(
                r#", "tipo": "{kind}", "estado": "fechada", "secreta": false, "quem_abre": "todos""#
            )
        };
        let walls = [
            wall(100, &gap("janela")),
            wall(200, &gap("porta")),
            wall(300, r#", "tapa": true"#),
            wall(400, &gap("porta")),
        ];
        let text = format!(
            r#"{{"version": 4, "nome": "m", "fonte": "Centelha", "licenca": "x", "largura": 1000, "altura": 1000,
            "regioes": [{{"tipo": "piso", "pontos": [[0, 0], [1000, 0], [1000, 1000], [0, 1000]]}}],
            "muros": [{}], "beiras": []}}"#,
            walls.join(", ")
        );
        let map = Map::from_json(&text).unwrap_or_else(|e| panic!("{e}"));
        let marked = |states: &[(usize, DoorState)]| -> Vec<(i32, bool)> {
            let walls = map.walls_with_doors(states, &|_| false);
            assert_eq!(walls.len(), map.path_walls_with(states).len());
            walls
                .iter()
                .take(walls.len() - 4)
                .map(|w| (w.a.x(), w.door))
                .collect()
        };
        let all = [(100, false), (200, true), (300, false), (400, true)];
        assert_eq!(marked(&[]), all);
        assert_eq!(marked(&[(1, DoorState::Open)]), [all[0], all[2], all[3]]);
        assert!(
            map.walls_with_doors(&[], &|_| false)
                .iter()
                .rev()
                .take(4)
                .all(|w| !w.door)
        );
    }

    /// A ponta da porta sobre o eixo do muro recua até 2 cm dele, e só a que está sobre ele; em ângulo raso, recua
    /// mais; o muro mais fino que a porta não conta; e a porta curta demais some.
    #[test]
    fn the_door_is_trimmed_by_the_wall() {
        let m = wall(p(700, 1000), p(1300, 1000), 10);
        let door = wall(p(1000, 1000), p(1000, 900), 10);
        let cut = |d: Wall, walls: &[Wall]| trimmed(d, walls).map(|w| (w.a, w.b, w.thickness));
        assert_eq!(cut(door, &[m]), Some((p(1000, 998), p(1000, 900), 10)));
        let flipped = wall(door.b, door.a, 10);
        assert_eq!(cut(flipped, &[m]), Some((p(1000, 900), p(1000, 998), 10)));
        let far = wall(p(700, 900), p(1300, 900), 12);
        assert_eq!(cut(door, &[m, far]), Some((p(1000, 998), p(1000, 902), 10)));
        // em ângulo raso, 1 cm de altura a cada 5 de lado: o primeiro ponto a 2 cm do eixo
        let shallow = wall(p(1000, 1000), p(1100, 980), 10);
        assert_eq!(cut(shallow, &[m]).map(|w| w.0.y()), Some(998));
        // em linha com o muro, a distância é até a ponta dele
        let line = wall(p(700, 1000), p(1000, 1000), 10);
        let along = wall(p(1000, 1000), p(1100, 1000), 10);
        assert_eq!(
            cut(along, &[line]),
            Some((p(1002, 1000), p(1100, 1000), 10))
        );
        let thin = wall(m.a, m.b, 9);
        assert_eq!(cut(door, &[thin]), Some((door.a, door.b, 10)));
        assert_eq!(cut(door, &[]), Some((door.a, door.b, 10)));
        assert_eq!(
            cut(
                wall(p(1000, 1000), p(1000, 997), 10),
                &[m, wall(p(700, 997), p(1300, 997), 10)]
            ),
            None
        );
    }

    /// O muro mais fino que a porta não a recua: a ponta redonda dela sobra 3 cm para fora dele. A rota de cima passa
    /// rente à ponta, sem tocá-la, e a escondida 5 a corta logo depois. Sem a folga da porta, a peça pararia no ponto
    /// arredondado (1006, 1019), sobre a porta; com ela, para antes.
    #[test]
    fn the_door_thicker_than_the_wall_keeps_its_gap() {
        let thin = wall(p(700, 1000), p(1300, 1000), 4);
        let door = wall(p(1000, 1000), p(1000, 900), 10);
        let route = [p(900, 1032), p(1027, 1017)];
        let hidden = [(5, circle(p(1037, 1030), 15))];
        let clear = |route: &[Point]| check_path(15, route, &[door], &[], &[]).is_ok();
        assert!(clear(&route));
        let (bare, _) = cut(15, &route, (&[thin], &[]), (&hidden, &[]), (&[], &[]));
        assert_eq!(bare.last(), Some(&p(1006, 1019)));
        assert!(!clear(&[p(1006, 1019), p(1006, 1019)]));
        let (path, into) = cut(
            15,
            &route,
            (&[thin], &[]),
            (&hidden, &[(Bump::Wall(1), door)]),
            (&[], &[]),
        );
        let end = path.last().copied().unwrap_or(route[0]);
        assert_eq!(into, Some(Bump::Wall(1)), "{path:?}");
        assert!(end != route[0] && clear(&[end, end]), "{path:?}");
    }

    /// O `esbarrou` é no que define a parada: a rota bate no mesmo passo na escondida 5, à frente, e na porta em
    /// linha com o muro, de que passa rente. A porta para a peça 11 cm antes, então o `esbarrou` é nela; sem a porta,
    /// é na 5, e a peça vai mais longe.
    #[test]
    fn the_bump_names_what_stops_the_route() {
        let walls = [wall(p(700, 1000), p(1000, 1000), 10)];
        let door = wall(p(1000, 1000), p(1150, 1000), 10);
        let route = [p(900, 1031), p(1027, 1020)];
        let hidden = [(5, circle(p(1056, 1018), 25))];
        let (shut, into) = cut(
            15,
            &route,
            (&walls, &[]),
            (&hidden, &[(Bump::Wall(1), door)]),
            (&[], &[]),
        );
        assert_eq!(into, Some(Bump::Wall(1)), "{shut:?}");
        let (open, into) = cut(15, &route, (&walls, &[]), (&hidden, &[]), (&[], &[]));
        assert_eq!(into, Some(Bump::Piece(5)), "{open:?}");
        assert_eq!(
            (shut.last(), open.last()),
            (Some(&p(1003, 1022)), Some(&p(1014, 1021)))
        );
        // no empate, as peças antes das portas, e a de número menor antes
        let twins = [(5, hidden[0].1), (6, hidden[0].1)];
        assert_eq!(
            cut(15, &route, (&walls, &[]), (&twins, &[]), (&[], &[])),
            (open, Some(Bump::Piece(5)))
        );
        let ahead = [p(900, 700), p(1100, 700)];
        let post = wall(p(1100, 700), p(1100, 700), 50);
        let same = [(7, circle(p(1100, 700), 25))];
        assert_eq!(
            cut(
                15,
                &ahead,
                (&[], &[]),
                (&same, &[(Bump::Wall(2), post)]),
                (&[], &[])
            )
            .1,
            Some(Bump::Piece(7))
        );
    }

    /// A porta em ângulo raso com um muro da mesma espessura: junto da ponta, só a porta inteira barra, porque a parte
    /// com folga começa longe. A rota que terminaria sobre ela para antes, com o `esbarrou` nela, e nunca sobre ela.
    #[test]
    fn the_shallow_door_stops_at_the_contact() {
        let mut only_whole = 0;
        for (thick, dx, dy) in [(2, 150, -26), (2, 150, -15), (10, 150, -15), (10, 147, -39)] {
            let door = wall(p(1000, 1000), p(1000 + dx, 1000 + dy), thick);
            let walls = [wall(p(700, 1000), p(1300, 1000), thick)];
            let loose = trimmed(door, &walls);
            let over = |q: Point, r: i32, w: Wall| check_path(r, &[q, q], &[w], &[], &[]).is_err();
            for r in [15, 25] {
                let top = 1000 - r - thick / 2;
                for (x, y) in (980..1030).flat_map(|x| (top - 3..=top).map(move |y| (x, y))) {
                    let at = p(x, y);
                    if over(at, r, walls[0]) || !over(at, r, door) {
                        continue;
                    }
                    only_whole += i32::from(loose.is_some_and(|w| !over(at, r + 2, w)));
                    assert!(at_door(at, r, (door, loose)), "{at:?}");
                    for from in [
                        p(x - 80, y),
                        p(x - 60, y - 30),
                        p(x, y - 60),
                        p(x - 90, y - 9),
                    ] {
                        if over(from, r, door) {
                            continue;
                        }
                        let (path, into) = cut(
                            r,
                            &[from, at],
                            (&walls, &[]),
                            (&[], &[(Bump::Wall(1), door)]),
                            (&[], &[]),
                        );
                        assert_eq!(into, Some(Bump::Wall(1)), "{from:?} {at:?}");
                        let end = path.last().copied().unwrap_or(from);
                        assert!(!over(end, r, door), "{from:?} {at:?} {path:?}");
                    }
                }
            }
        }
        assert!(only_whole > 0);
    }

    /// A colada vale até a peça de raio máximo: encostada, é colada; a 1 cm de encostar, não é.
    #[test]
    fn the_largest_piece_can_be_glued() {
        use crate::geometry::RADIUS_MAX;
        let big = |gap: i32| (p(1000 + 25 + RADIUS_MAX + gap, 1000), RADIUS_MAX);
        assert!(glued_at((p(1000, 1000), 25), big(0)));
        assert!(!glued_at((p(1000, 1000), 25), big(1)));
    }

    proptest! {
        /// O corte com listas sorteadas: a conta fecha, os que ficam seguem na ordem, e nenhum de fora passaria à frente
        /// de um que ficou (de jogador primeiro, depois a vez dentro da peça, depois o número).
        #[test]
        fn the_cut_is_fair(
            mut pieces in prop::collection::vec(prop_oneof![1..6_u32, 10..16_u32], 0..60),
            room in 1..40_usize,
        ) {
            pieces.sort_unstable();
            let (stay, count) = kept(&pieces, room);
            let left = usize::try_from(count.unwrap_or(0)).unwrap_or(usize::MAX);
            prop_assert_eq!(stay.len() + left, pieces.len());
            prop_assert_eq!(count.is_some(), pieces.len() > room);
            if count.is_some() {
                prop_assert_eq!(stay.len(), room - 1);
            }
            prop_assert!(stay.windows(2).all(|w| w[0].1 < w[1].1));
            let rank = |n: usize| {
                let id = pieces[n];
                (id >= 10, pieces[..n].iter().filter(|&&q| q == id).count(), id)
            };
            let inside: BTreeSet<usize> = stay.iter().map(|&(_, n)| usize::try_from(n).unwrap_or(0)).collect();
            let worst = inside.iter().map(|&n| rank(n)).max();
            for n in (0..pieces.len()).filter(|n| !inside.contains(n)) {
                prop_assert!(worst.is_none_or(|w| w < rank(n)));
            }
        }

        /// A colada entre pontos inteiros é a da conta exata do Tick e da rota.
        #[test]
        fn the_glued_is_the_exact_one((x, y) in (-250..250_i32, -250..250_i32), ra in 1..100_i32, rb in 1..100_i32) {
            let (a, b) = (p(1000, 1000), p(1000 + x, 1000 + y));
            let exact = Wall::new(b, b, 2 * rb).is_ok_and(|w| !prefix_free(ra, a, a, 0, 1, &[thicker(w, 1)]));
            prop_assert_eq!(glued_at((a, ra), (b, rb)), exact);
        }
    }

    /// `v` na direção `(x, y)`, em cm, a partir de `from` (em milésimos de cm), arredondado ao ponto inteiro.
    fn toward((fx, fy): (i64, i64), (x, y): (i64, i64), millis: i64) -> (i64, i64) {
        let len = ((x * x + y * y) * 1_000_000).isqrt().max(1);
        (fx + x * millis * 1000 / len, fy + y * millis * 1000 / len)
    }

    fn rounded((x, y): (i64, i64)) -> Point {
        let cm = |v: i64| i32::try_from((v + 500).div_euclid(1000)).unwrap_or(0);
        p(cm(x), cm(y))
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(4_000))]

        /// A rota rente à ponta da porta (em T, em ângulo raso ou em linha com o muro, com o muro de qualquer
        /// espessura), com uma escondida que a corta: a peça nunca termina sobre a porta. E, contra o mundo com a porta
        /// aberta, ou o `esbarrou` é na porta, ou os eventos são os mesmos.
        #[test]
        fn the_route_by_the_door_end(
            (thick, wide) in (0..=20_i32, prop_oneof![Just(2), Just(4), Just(10), Just(20)]),
            // a porta: em linha, rasa (10 a 30 graus) ou mais aberta
            (dx, dy) in prop_oneof![
                Just((150, 0)),
                (Just(150), 26..=87_i64),
                (0..=150_i64, 87..=150_i64),
            ],
            radius in prop_oneof![Just(15), Just(25), Just(50)],
            (ux, uy) in (-60..=60_i64, -60..=60_i64),
            (along_door, gap) in (0..=14_i64, 0..=15_i64),
            (back, ahead, hide) in (5..=200_i64, 5..=200_i64, 0..=60_i64),
        ) {
            if (ux, uy) == (0, 0) {
                return Ok(());
            }
            let corner = (1_000_000, 1_000_000);
            let door = wall(p(1000, 1000), rounded((1_000_000 + dx * 1000, 1_000_000 - dy * 1000)), wide);
            let end = if dy == 0 { p(1000, 1000) } else { p(1300, 1000) };
            let walls = [wall(p(700, 1000), end, thick)];
            // a reta tangente a um ponto da porta perto da ponta, de 0 a 1,5 cm de encostar
            let on = toward(corner, (dx, -dy), along_door * 1000);
            let off = i64::from(radius) * 1000 + i64::from(wide) * 500 + gap * 100;
            let mid = toward(on, (-uy, ux), off);
            let at = |t: i64| rounded(toward(mid, (ux, uy), t * 1000));
            let route = [at(-back), at(ahead)];
            // a rota que o muro ou a porta já barram no começo não diz nada
            if check_path(radius, &route, &walls, &[], &[]).is_err()
                || check_path(radius, &[route[0], route[0]], &[door], &[], &[]).is_err()
            {
                return Ok(());
            }
            let hidden = [(5, circle(at(i64::from(radius) + hide), 25))];
            let shut = cut(radius, &route, (&walls, &[]), (&hidden, &[(Bump::Wall(1), door)]), (&[], &[]));
            let open = cut(radius, &route, (&walls, &[]), (&hidden, &[]), (&[], &[]));
            if let Some(&q) = shut.0.last() {
                prop_assert!(check_path(radius, &[q, q], &[door], &[], &[]).is_ok(), "{:?} {:?}", route, shut);
            }
            if shut.1 != Some(Bump::Wall(1)) {
                prop_assert_eq!(shut, open, "{:?}", route);
            }
        }
    }
}
