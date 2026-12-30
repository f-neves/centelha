//! O relógio da mesa (a fita do tempo, partes b1 e b2): a ação em curso de cada peça, a fase dela em cada Tick,
//! a Defesa que a fase cobra, os eventos da mesa que mexem no tempo e o Tick que junta o tempo com o chão
//! (`step`, por cima do [`resolve_tick_full`], que continua só geometria).
//!
//! Pelas lacunas da fita aceitas em 18/12/2026:
//! - L2: o Tick da declaração é o primeiro do Preparo, e a peça fica livre no Tick seguinte ao último da
//!   Recuperação. A contagem começa no Tick 1.
//! - L3: a Rajada sem alvo perde os golpes restantes (veja [`ClockEvent::NoTarget`]).
//! - L7: a Defesa de cada fase (veja [`Clock::guard`]).
//! - L8: o motor guarda a fase, a dívida e a trava, e confere as travas de tempo; o que depende de dado (o acerto
//!   do espelho, o teste do limiar, a falta de alvo) chega como evento da mesa ([`Clock::apply`]), entre um Tick
//!   e outro.
//! - L11: o que a peça pode andar em cada fase (veja [`step`]).
//! - L10: a besta recarrega parada: o Preparo com recarga não anda, nem no primeiro Tick de graça
//!   ([`MoveRefusal::Reload`]). A Investida é só corpo a corpo ([`ClockRefusal::ChargeNeedsMelee`]).
//! - L12: a Corrida conta os Ticks seguidos correndo (Arranque nos 3 primeiros, Corrida depois), e o Salto não
//!   se interrompe.
//! - L9: a Recuperação da queda (veja [`ClockEvent::Fall`]).

use std::collections::BTreeMap;
use std::fmt;

use crate::board::objects::{direction, put_direction};
use crate::board::{BoardError, flag, len_max};
use crate::codec::{Reader, Writer};
use crate::door::DoorUse;
use crate::geometry::Dir;
use crate::hash::Canonical;
use crate::tick::{Body, Field, Order, TickOutcome, resolve_tick_full};
use crate::timing::{MAX_CYCLE_TICKS, STAND_TIMING, TOPPLE_TIMING, Timing, TimingPhase};

/// O sistema de tempo da mesa (combate.md, "Dois sistemas de tempo"). A régua P/G/R é a mesma nos dois (L6); o
/// Simultâneo é o P/G/R rodando Tick a Tick, e não um terceiro sistema.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    /// Três fases: a Recuperação cobra −2 de Defesa por golpe pendurado, e acaba nela.
    Pgr,
    /// A versão simplificada: a ação rola na declaração, e os Ticks só marcam a Defesa; o −2 por golpe dado vale
    /// até a próxima ação.
    Simplified,
}

/// O tipo da ação.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActionKind {
    /// Um ataque (de arma, natural ou Arte), com o que muda a Defesa e o passo.
    Strike {
        /// Investida: o Preparo se gasta correndo (combate.md, "Investida"), com −2 a mais de Defesa no Preparo.
        charge: bool,
        /// Golpe saltando (R79): −2 a mais de Defesa no Preparo, no Golpe e na Recuperação.
        jumping: bool,
        /// Golpeia com uma mão e guarda com a outra arma (ou tem Ambidestria): o Golpe cobra −2 em vez de −4.
        off_hand_guard: bool,
        /// A empunhadura dupla (`Timing::dual`): o ciclo não depende do número de golpes, e o golpe perdido sem alvo
        /// vira Recuperação ([`ClockEvent::NoTarget`]).
        dual: bool,
        /// Arma a distância (tiro ou arremesso): não investe ([`ClockRefusal::ChargeNeedsMelee`]).
        ranged: bool,
        /// Arma com recarga (a besta): o Preparo não anda, nem no primeiro Tick de graça ([`MoveRefusal::Reload`]);
        /// para andar, a peça desiste primeiro ([`ClockEvent::GiveUp`]). Não investe.
        reload: bool,
    },
    /// A Corrida (combate.md, "Corrida"): corre todos os Ticks, interrompe-se a qualquer Tick, e a Defesa fica em
    /// −4 enquanto corre e até a próxima ação começar.
    Run,
    /// O Salto (combate.md, "Salto"): não se interrompe, não muda a Defesa, e o passo é o do salto (a ordem com
    /// `jump`, PR 412).
    Jump,
    /// Abrir ou fechar uma porta, ou passar por uma janela. A régua é sempre a do [`DoorUse::timing`]. Ela só começa quando a peça chega à porta com a
    /// ordem de usar ([`Order::Use`]); a declaração a recusa.
    Door {
        /// O muro da porta: no número do mapa do Mestre, e na vista, no do mapa dos jogadores.
        wall: usize,
        /// O que a peça faz.
        what: DoorUse,
    },
    /// Levantar-se do chão (Combate, *Derrubar*): a peça não anda, a Defesa não muda, e ela fica de pé no Tick da Ação. A régua é
    /// sempre a [`STAND_TIMING`].
    Stand,
    /// Tombar um objeto: o número dele e o rumo da queda, que a vista não traz (`None`). A peça não anda, e a Defesa é a do ataque comum.
    /// A régua é sempre a [`TOPPLE_TIMING`].
    Topple(Option<(u32, Dir)>),
    /// O que o jogador descreveu e o Mestre aceitou com um preço em Ticks (regra do autor, 26/12/2026): o passo e a Defesa
    /// são os do ataque comum, com um Tick de Ação só. O motor não sabe o que é: quem muda o tabuleiro é o Mestre.
    Other,
}

impl ActionKind {
    /// A régua `(Preparo, Golpes, Recuperação)`, se ela serve à ação: a da porta é a do [`DoorUse::timing`] e só ela, a
    /// [`Self::Other`] tem um Tick de Ação, e a das outras é a do [`Timing::new`].
    pub(crate) fn timing(self, (windup, blows, recovery): (u32, u32, u32)) -> Option<Timing> {
        match self {
            Self::Door { what, .. } => {
                let t = what.timing();
                ((windup, blows, recovery) == (t.windup(), t.blows(), t.recovery())).then_some(t)
            }
            Self::Stand | Self::Topple(_) => {
                let t = if self == Self::Stand {
                    STAND_TIMING
                } else {
                    TOPPLE_TIMING
                };
                ((windup, blows, recovery) == (t.windup(), t.blows(), t.recovery())).then_some(t)
            }
            Self::Other if blows != 1 => None,
            _ => Timing::new(windup, blows, recovery).ok(),
        }
    }
}

/// A ação que a peça declara: a régua (com a Rajada, o Mirar e a dupla já feitos no [`Timing`]) e o tipo.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Action {
    /// A régua.
    pub timing: Timing,
    /// O tipo.
    pub kind: ActionKind,
}

/// A ação em curso de uma peça, o Tick em que foi declarada e as pausas do espelho: `(início, Ticks)`, contados
/// da declaração, em ordem.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Running {
    pub(crate) action: Action,
    pub(crate) declared_at: u32,
    pub(crate) pauses: Vec<(u32, u32)>,
}

/// Onde a ação está num Tick: os Ticks de régua andados (sem as pausas) e se o Tick é de pausa do espelho.
struct Position {
    along: u32,
    paused: bool,
}

impl Running {
    fn position(&self, tick: u32) -> Position {
        let rel = tick.saturating_sub(self.declared_at);
        let mut shift = 0_u32;
        for &(start, len) in &self.pauses {
            if rel < start {
                break;
            }
            if rel < start.saturating_add(len) {
                return Position {
                    along: start.saturating_sub(shift),
                    paused: true,
                };
            }
            shift = shift.saturating_add(len);
        }
        Position {
            along: rel.saturating_sub(shift),
            paused: false,
        }
    }

    /// A fase no Tick: a pausa do espelho conta como Preparo (a mão volta a armar).
    fn phase(&self, tick: u32) -> TimingPhase {
        let at = self.position(tick);
        if at.paused {
            TimingPhase::Windup
        } else {
            self.action.timing.phase(at.along)
        }
    }

    /// Antes do primeiro Golpe: o único trecho que se interrompe (combate.md, "Rajada": "só o Preparo é
    /// interrompível; os golpes seguidos não têm janela").
    fn before_first_blow(&self, tick: u32) -> bool {
        self.position(tick).along < self.action.timing.windup()
    }

    fn length(&self) -> u32 {
        self.pauses
            .iter()
            .fold(self.action.timing.speed(), |s, &(_, l)| s.saturating_add(l))
    }
}

/// O tempo de uma peça.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct PieceClock {
    pub(crate) running: Option<Running>,
    /// A dívida: Ticks de ação fora de hora, pagos depois da Recuperação (e da queda).
    pub(crate) debt: u32,
    /// A trava de uma ação fora de hora por ação.
    pub(crate) off_beat_used: bool,
    /// Já declarou a primeira ação na luta.
    pub(crate) acted: bool,
    /// Ticks seguidos correndo (Corrida ou Investida no Preparo).
    pub(crate) run_streak: u32,
    /// A Defesa que vale até a próxima ação começar (o −4 da Corrida; na simplificada, o −2 por golpe dado).
    pub(crate) guard_carry: i32,
    /// O Tick em que a peça desistiu (nele não declara ataque).
    pub(crate) gave_up_at: Option<u32>,
    /// Centímetros pagos neste Tick com ação fora de hora (andar ou sair da área).
    pub(crate) move_paid: i32,
    /// L9: o Tick em que a Recuperação da queda acaba (o primeiro sem ela).
    pub(crate) fall_until: Option<u32>,
    /// L13: a entrada na luta (o Tick e os degraus do contrapé); `None` para quem entrou pelo [`Clock::join`].
    pub(crate) entry: Option<Entry>,
}

impl PieceClock {
    /// O tempo da peça `ticks` Ticks depois, com o mesmo que faltava: todo Tick da mesa guardado anda junto. As
    /// pausas contam da declaração, e ficam.
    pub(crate) fn later(mut self, ticks: u32) -> Self {
        let on = |t: &mut u32| *t = t.saturating_add(ticks);
        if let Some(r) = &mut self.running {
            on(&mut r.declared_at);
        }
        self.gave_up_at.iter_mut().for_each(on);
        self.fall_until.iter_mut().for_each(on);
        self.entry.iter_mut().for_each(|e| on(&mut e.tick));
        self
    }

    /// As pausas são as que o espelho faz, como o [`Clock::decode`] exige: de 1 Tick ou mais, cada uma depois do fim da
    /// anterior, e a ação inteira no teto do ciclo.
    pub(crate) fn is_valid(&self) -> bool {
        let Some(r) = &self.running else {
            return true;
        };
        // sem o que se tomba, só na vista
        if matches!(r.action.kind, ActionKind::Topple(None)) {
            return false;
        }
        let mut length = r.action.timing.speed();
        let mut end = 0;
        r.pauses.iter().all(|&(start, len)| {
            length = length.saturating_add(len);
            let fits = len > 0 && start >= end && length <= MAX_CYCLE_TICKS;
            end = start.saturating_add(len);
            fits
        })
    }

    /// O tempo da peça nos bytes canônicos, na ordem do [`Clock::write`] (sem o número da peça).
    pub fn write(&self, c: &mut Canonical) {
        match &self.running {
            None => {
                c.u8(0);
            }
            Some(r) => {
                let t = r.action.timing;
                let (kind, flags) = action_bytes(r.action.kind);
                c.u8(1)
                    .u8(kind)
                    .u32(t.windup())
                    .u32(t.blows())
                    .u32(t.recovery())
                    .u32(r.declared_at)
                    .u8(flags)
                    .u32(u32::try_from(r.pauses.len()).unwrap_or(u32::MAX));
                for &(start, len) in &r.pauses {
                    c.u32(start).u32(len);
                }
                if let ActionKind::Door { wall, .. } = r.action.kind {
                    c.u32(u32::try_from(wall).unwrap_or(u32::MAX));
                }
                if let ActionKind::Topple(Some((id, to))) = r.action.kind {
                    let (dx, dy) = to.components();
                    c.u32(id).i32(dx).i32(dy);
                }
            }
        }
        c.u32(self.debt)
            .u8(u8::from(self.off_beat_used) | (u8::from(self.acted) << 1))
            .u32(self.run_streak)
            .i32(self.guard_carry);
        match self.gave_up_at {
            None => c.u8(0),
            Some(t) => c.u8(1).u32(t),
        };
        c.i32(self.move_paid);
        match self.fall_until {
            None => c.u8(0),
            Some(t) => c.u8(1).u32(t),
        };
        match self.entry {
            None => c.u8(0),
            Some(e) => c.u8(1).u32(e.tick).u32(e.steps),
        };
    }
}

/// L13: a entrada de uma peça na luta (combate.md, "A linha do tempo: Ticks, Velocidade e Iniciativa"): o Tick em
/// que ela entra e os degraus de atraso, cada um de 6 pontos de iniciativa atrás da maior, que são também os
/// dados do contrapé no Tick da entrada.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Entry {
    /// O Tick em que a peça entra na luta.
    pub tick: u32,
    /// Os degraus de atraso: os dados do contrapé no Tick da entrada.
    pub steps: u32,
}

/// Os pontos de iniciativa de cada degrau de atraso (combate.md: "um Tick depois por degrau de 6 pontos").
pub const ENTRY_STEP_POINTS: i64 = 6;

/// L13: a entrada de cada peça pelas iniciativas que a mesa rolou (`(peça, iniciativa)`), a partir do Tick `base`
/// (1 no começo da luta; leitura Q4: na surpresa que gera iniciativa depois, a mesa passa o Tick). A maior entra
/// sozinha no `base`, e as empatadas com ela entram juntas, sem contrapé; as outras entram 1 Tick depois por
/// degrau de 6 pontos de atraso contados da maior, arredondando para cima, com 1d6 de contrapé por degrau. A
/// tabela do livro vai até 18 pontos atrás (Tick 4, −3d6); acima, vale a mesma conta (leitura Q3). A rolagem e o
/// desempate pelo 1d6 são da mesa; a peça repetida fica com a última iniciativa.
pub fn entry(base: u32, initiatives: &[(u32, i32)]) -> ById<Entry> {
    let rolls: ById<i32> = initiatives.iter().copied().collect();
    let top = rolls.iter().map(|(_, &i)| i).max().unwrap_or(0);
    rolls
        .iter()
        .map(|(&piece, &i)| {
            let behind = i64::from(top) - i64::from(i);
            let steps = (behind + ENTRY_STEP_POINTS - 1) / ENTRY_STEP_POINTS;
            let steps = u32::try_from(steps).unwrap_or(u32::MAX);
            (
                piece,
                Entry {
                    tick: base.saturating_add(steps),
                    steps,
                },
            )
        })
        .collect()
}

/// N4: as chaves da ordem de declaração de uma peça (combate.md, "Dois sistemas de tempo"), que a mesa passa: a
/// iniciativa rolada, os atributos da ficha ou do bestiário e o 1d6 de desempate (0 quando não houve).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct DeclareKey {
    /// A Iniciativa rolada.
    pub initiative: i32,
    /// Raciocínio.
    pub wits: i32,
    /// Prontidão.
    pub alertness: i32,
    /// Destreza.
    pub dexterity: i32,
    /// O 1d6 de desempate da mesa (0 quando não houve).
    pub roll: u8,
}

/// A chave da peça dentro do seu bloco, da menor para a maior: a do bloco de entrada (a iniciativa, o Raciocínio
/// e o 1d6 da mesa) e a de quem já está na luta (Raciocínio + Prontidão, Raciocínio, Destreza, a iniciativa e o
/// 1d6 da mesa). A peça sem chave fica no fim do bloco; o número da peça fecha todo empate. A chave inteira, da
/// esquerda para a direita: o bloco (0 entrando, 1 na luta), a falta de chave (1 sem chave), as cinco chaves e o
/// número da peça.
fn order_key(entering: bool, key: Option<&DeclareKey>, piece: u32) -> [i64; 8] {
    let block = i64::from(!entering);
    let Some(k) = key else {
        return [block, 1, 0, 0, 0, 0, 0, i64::from(piece)];
    };
    if entering {
        [
            block,
            0,
            i64::from(k.initiative),
            i64::from(k.wits),
            i64::from(k.roll),
            0,
            0,
            i64::from(piece),
        ]
    } else {
        [
            block,
            0,
            i64::from(k.wits) + i64::from(k.alertness),
            i64::from(k.wits),
            i64::from(k.dexterity),
            i64::from(k.initiative),
            i64::from(k.roll),
            i64::from(piece),
        ]
    }
}

/// Os passos da ficha que o Tick usa, em centímetros por Tick: o Deslocamento de Batalha, o Arranque e a
/// Corrida.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Pace {
    /// Deslocamento de Batalha.
    pub movement_cm: i32,
    /// Arranque (os 3 primeiros Ticks correndo).
    pub dash_cm: i32,
    /// Corrida (do 4º Tick correndo em diante).
    pub run_cm: i32,
}

/// Os Ticks do Arranque, antes da Corrida (combate.md, "Corrida": "os 3 primeiros Ticks").
pub const DASH_TICKS: u32 = 3;

/// O passo de quem corre no Tick (L12): o Arranque nos [`DASH_TICKS`] primeiros Ticks seguidos correndo, a Corrida
/// depois.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stride {
    /// Arranque (`Pace::dash_cm`).
    Dash,
    /// Corrida (`Pace::run_cm`).
    Run,
}

impl Stride {
    fn after(run_streak: u32) -> Self {
        if run_streak < DASH_TICKS {
            Self::Dash
        } else {
            Self::Run
        }
    }
}

/// Os centímetros de um Tick de ação fora de hora a pé (combate.md: "1 Tick por metro").
pub const CM_PER_PAID_TICK: i32 = 100;

/// A ação fora de hora (combate.md, "Três fases"): cobra Ticks de dívida.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OffBeat {
    /// Andar `cm` (1 Tick por metro começado). Conta na trava de uma por ação.
    Move {
        /// A distância.
        cm: i32,
    },
    /// Sair de uma área, andando `cm` (1 Tick por metro começado). Não conta na trava, os Ticks se somam, vale
    /// também no Tick do Golpe, para quem está livre e antes da primeira ação. No Preparo, só depois de desistir
    /// ([`ClockEvent::GiveUp`]).
    AreaDodge {
        /// A distância.
        cm: i32,
    },
    /// Outra ação fora de hora, com o preço do catálogo em Ticks (levantar-se 3, atacar a Velocidade da arma...).
    /// Conta na trava.
    Other {
        /// O preço.
        ticks: u32,
    },
}

/// Um evento da mesa para o relógio.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClockEvent {
    /// A peça declara uma ação, no Tick de agora.
    Declare {
        /// A peça.
        piece: u32,
        /// A ação.
        action: Action,
    },
    /// A peça paga uma ação fora de hora, na Recuperação, na dívida ou na queda (e, só o desvio de área, no
    /// Golpe).
    OffBeat {
        /// A peça.
        piece: u32,
        /// O que ela faz.
        what: OffBeat,
    },
    /// O espelho: o ataque fora de hora acertou a peça, e a ação dela atrasa `ticks`. No Preparo, ou entre os
    /// Golpes de uma ação de vários Golpes (empurra os que faltam; combate.md, "Rajada").
    Delay {
        /// A peça atingida.
        piece: u32,
        /// Os Ticks que o atacante pagou.
        ticks: u32,
    },
    /// O limiar: a peça falhou o teste do golpe no Preparo, e a ação cai. Só no P/G/R ("A regra vale no P/G/R").
    Dropped {
        /// A peça.
        piece: u32,
    },
    /// A peça desiste da ação no Preparo e fica livre no Tick de agora, para mover, desviar de área ou se
    /// interpor, nunca para atacar. A Corrida desiste a qualquer Tick; o Salto, nunca.
    GiveUp {
        /// A peça.
        piece: u32,
    },
    /// Sem alvo ao alcance no Tick do Golpe (L3): os golpes restantes se perdem. Na Rajada e no multiataque, a
    /// Recuperação conta só os que saíram (1 Tick a menos por golpe perdido). Na dupla, leitura: o ciclo é o da
    /// arma mais lenta mais o `cicloExtra`, e não depende do número de golpes, então o golpe perdido vira
    /// Recuperação e o ciclo fica igual. Leitura: sem alvo no primeiro golpe, ele sai no ar e conta.
    NoTarget {
        /// A peça.
        piece: u32,
    },
    /// L9: a peça caiu, e a mesa dá os Ticks de Recuperação da queda (`fall::recovery_ticks`). Com
    /// Recuperação, a ação em curso é interrompida (a mesma altura que dá Recuperação interrompe, `fall::interrupts`)
    /// e a Recuperação da queda começa no Tick de agora, o seguinte ao pouso. Sem Recuperação, nada muda.
    /// O `rest` é o que vale a partir de agora: quem cai de novo ainda na Recuperação de outra queda leva o do
    /// [`Clock::fall_rest`].
    Fall {
        /// A peça.
        piece: u32,
        /// Os Ticks de Recuperação da queda.
        rest: u32,
    },
}

/// O que o relógio recusa, com a trava que barrou.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClockRefusal {
    /// A peça não está no relógio.
    UnknownPiece,
    /// A peça ainda está ocupada, na fase dada: só quem está livre declara.
    Busy(TimingPhase),
    /// No Tick em que desistiu, a peça não declara ataque.
    AttackAfterGiveUp,
    /// Quem está em Preparo não reage.
    WindupDoesNotReact,
    /// Ninguém reage antes da própria primeira ação na luta (o desvio de área é a exceção).
    BeforeFirstAction,
    /// Uma ação fora de hora por ação (o desvio de área não conta).
    OneOffBeatPerAction,
    /// Não há ação fora de hora nesta fase.
    NoOffBeatNow(TimingPhase),
    /// Não há ação em curso.
    NoAction,
    /// L13: a peça ainda não entrou na luta (leitura Q2: antes do Tick de entrada, não declara nem reage).
    NotEntered,
    /// O espelho só atrasa no Preparo, ou entre os Golpes de uma ação de vários Golpes.
    NotDelayable(TimingPhase),
    /// Só se interrompe (limiar ou desistência) antes do primeiro Golpe.
    PastTheWindup(TimingPhase),
    /// Entre os Golpes (na pausa do espelho) não se interrompe: os golpes seguidos não têm janela.
    BetweenBlows,
    /// O Salto não se interrompe.
    JumpCannotStop,
    /// O limiar vale só no P/G/R.
    OnlyInPgr,
    /// "Sem alvo" só no Tick de Golpe de um ataque.
    NotInBlow(TimingPhase),
    /// Preço zero.
    NoTicks,
    /// Passaria do teto da régua (`MAX_CYCLE_TICKS`).
    TooLong,
    /// A Investida é só corpo a corpo: arco, besta e arremesso não investem.
    ChargeNeedsMelee,
    /// A ação na porta não se declara: começa quando a peça chega a ela com a ordem de usar.
    DoorByOrder,
    /// [`ActionKind::Other`] tem um Tick de Ação só.
    OneActionTick,
}

impl fmt::Display for ClockRefusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnknownPiece => f.write_str("a peça não está na luta"),
            Self::Busy(p) => write!(
                f,
                "só quem está livre declara, e a peça está em {}",
                phase_name(*p)
            ),
            Self::AttackAfterGiveUp => f.write_str("quem desistiu não ataca no mesmo Tick"),
            Self::WindupDoesNotReact => f.write_str("quem está em Preparo não reage"),
            Self::BeforeFirstAction => f.write_str("ninguém reage antes da própria primeira ação"),
            Self::OneOffBeatPerAction => f.write_str("é uma ação fora de hora por ação"),
            Self::NoOffBeatNow(p) => write!(f, "não há ação fora de hora em {}", phase_name(*p)),
            Self::NoAction => f.write_str("a peça não tem ação em curso"),
            Self::NotEntered => f.write_str("a peça ainda não entrou na luta"),
            Self::NotDelayable(p) => write!(
                f,
                "o espelho atrasa só no Preparo ou entre golpes, e a peça está em {}",
                phase_name(*p)
            ),
            Self::PastTheWindup(p) => write!(
                f,
                "só se interrompe no Preparo, e a peça está em {}",
                phase_name(*p)
            ),
            Self::BetweenBlows => f.write_str("entre os golpes não se interrompe"),
            Self::JumpCannotStop => f.write_str("o Salto não se interrompe"),
            Self::OnlyInPgr => f.write_str("o limiar vale só no P/G/R"),
            // no Tick da Ação, só o que não é ataque chega aqui
            Self::NotInBlow(TimingPhase::Blow(_)) => f.write_str("o sem alvo só vale no ataque"),
            Self::NotInBlow(p) => write!(
                f,
                "sem alvo só no Tick do Golpe, e a peça está em {}",
                phase_name(*p)
            ),
            Self::NoTicks => f.write_str("a ação fora de hora tem preço"),
            Self::TooLong => f.write_str("a ação passaria do teto de Ticks"),
            Self::ChargeNeedsMelee => f.write_str("a Investida é só corpo a corpo"),
            Self::DoorByOrder => f.write_str("a porta se abre e se fecha pela ordem de ir até ela"),
            Self::OneActionTick => f.write_str("esta ação tem um Tick de Ação só"),
        }
    }
}

impl std::error::Error for ClockRefusal {}

fn phase_name(phase: TimingPhase) -> &'static str {
    match phase {
        TimingPhase::Windup => "Preparo",
        TimingPhase::Blow(_) => "Golpe",
        TimingPhase::Recovery => "Recuperação",
        TimingPhase::Idle => "nada",
        TimingPhase::Debt => "dívida",
        TimingPhase::FallRest => "Recuperação da queda",
        TimingPhase::OutOfCombat => "fora da luta",
    }
}

/// Por que a ordem de movimento de uma peça não andou neste Tick (L11).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MoveRefusal {
    /// No Tick do Golpe não se anda (só saindo da área, pago).
    Blow,
    /// Na Recuperação só se anda pagando, como ação fora de hora.
    Recovery,
    /// Na dívida só se anda pagando, como ação fora de hora.
    Debt,
    /// Na Recuperação da queda só se anda pagando, como ação fora de hora (L9).
    FallRest,
    /// Na versão simplificada, só o primeiro Tick do ataque anda de graça (combate.md, "Movimento"; L11).
    NotFirstTick,
    /// Sem os passos da ficha ([`Pace`]) não há como saber quanto anda.
    NoPace,
    /// A arma com recarga não anda no Preparo, nos dois sistemas e inclusive no primeiro Tick (combate.md,
    /// "Recarga"): para andar, a peça desiste da recarga primeiro.
    Reload,
    /// L13: a peça ainda não entrou na luta (leitura Q2: antes do Tick de entrada, não anda).
    NotEntered,
    /// Quem abre ou fecha uma porta não anda, no Preparo nem no Tick da Ação.
    Door,
    /// Quem está se levantando não anda até acabar.
    Rising,
    /// Quem está tombando um objeto não anda, no Preparo nem no Tick da Ação.
    Toppling,
}

impl fmt::Display for MoveRefusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Blow => "no Tick do Golpe não se anda",
            Self::Recovery => "na Recuperação só se anda pagando, como ação fora de hora",
            Self::Debt => "na dívida só se anda pagando, como ação fora de hora",
            Self::FallRest => "na Recuperação da queda só se anda pagando, como ação fora de hora",
            Self::NotFirstTick => "na versão simplificada só o primeiro Tick da ação anda de graça",
            Self::NoPace => "falta o Deslocamento da peça",
            Self::Reload => "a besta recarrega parada: para andar, desista da recarga",
            Self::NotEntered => "a peça ainda não entrou na luta",
            Self::Door => "a peça está na porta, e não anda até acabar",
            Self::Rising => "a peça está se levantando, e não anda até acabar",
            Self::Toppling => "a peça está tombando um objeto, e não anda até acabar",
        })
    }
}

/// Uma lista por peça, em ordem de id, com no máximo uma entrada por peça. Faz o papel de um `BTreeMap<u32, T>`
/// no relógio com menos código no WebAssembly: a busca é binária, e pôr uma peça que já está troca a entrada
/// (como no `BTreeMap`). Monta-se com [`ById::insert`] ou com `collect` de pares `(id, valor)`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ById<T>(Vec<(u32, T)>);

impl<T> Default for ById<T> {
    fn default() -> Self {
        Self(Vec::new())
    }
}

impl<T> ById<T> {
    /// A lista vazia.
    pub fn new() -> Self {
        Self::default()
    }

    fn find(&self, id: u32) -> Result<usize, usize> {
        self.0.binary_search_by_key(&id, |(k, _)| *k)
    }

    /// Põe a entrada da peça, trocando a que houver; devolve a antiga.
    pub fn insert(&mut self, id: u32, value: T) -> Option<T> {
        match self.find(id) {
            Ok(i) => self
                .0
                .get_mut(i)
                .map(|slot| std::mem::replace(&mut slot.1, value)),
            Err(i) => {
                self.0.insert(i, (id, value));
                None
            }
        }
    }

    /// A entrada da peça.
    pub fn get(&self, id: u32) -> Option<&T> {
        let i = self.find(id).ok()?;
        self.0.get(i).map(|(_, v)| v)
    }

    pub(crate) fn get_mut(&mut self, id: u32) -> Option<&mut T> {
        let i = self.find(id).ok()?;
        self.0.get_mut(i).map(|(_, v)| v)
    }

    /// Tira a entrada da peça; devolve a que havia.
    pub(crate) fn remove(&mut self, id: u32) -> Option<T> {
        let i = self.find(id).ok()?;
        Some(self.0.remove(i).1)
    }

    /// Se a peça tem entrada.
    pub fn contains(&self, id: u32) -> bool {
        self.find(id).is_ok()
    }

    /// Quantas peças têm entrada.
    pub fn len(&self) -> usize {
        self.0.len()
    }

    /// Se a lista está vazia.
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// As entradas, em ordem de id.
    pub fn iter(&self) -> impl Iterator<Item = (&u32, &T)> {
        self.into_iter()
    }
}

impl<'a, T> IntoIterator for &'a ById<T> {
    type Item = (&'a u32, &'a T);
    type IntoIter =
        std::iter::Map<std::slice::Iter<'a, (u32, T)>, fn(&'a (u32, T)) -> (&'a u32, &'a T)>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.iter().map(|(k, v)| (k, v))
    }
}

impl<T> FromIterator<(u32, T)> for ById<T> {
    /// Com peça repetida, vale a última (como no `BTreeMap`).
    fn from_iter<I: IntoIterator<Item = (u32, T)>>(items: I) -> Self {
        let mut list = Self::new();
        for (id, value) in items {
            list.insert(id, value);
        }
        list
    }
}

/// O resultado de um Tick com o relógio.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct StepOutcome {
    /// O Tick do chão (posições e saltos).
    pub tick: TickOutcome,
    /// As ordens que não andaram, e por quê.
    pub refused: ById<MoveRefusal>,
}

/// O relógio da mesa: o Tick de agora, o sistema de tempo e o tempo de cada peça na luta.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Clock {
    tick: u32,
    mode: Mode,
    pieces: ById<PieceClock>,
}

/// O tipo da ação (`u8`: 0 ataque, 1 Corrida, 2 Salto, 3 porta, 4 outra, 5 levantar-se, 6 tombar) e os sinais do ataque (Investida 1, saltando 2, guarda da
/// outra mão 4, dupla 8, recarga 16, a distância 32), ou o que se faz com a porta, como no hash.
fn action_bytes(kind: ActionKind) -> (u8, u8) {
    match kind {
        ActionKind::Strike {
            charge,
            jumping,
            off_hand_guard,
            dual,
            ranged,
            reload,
        } => (
            0,
            u8::from(charge)
                | (u8::from(jumping) << 1)
                | (u8::from(off_hand_guard) << 2)
                | (u8::from(dual) << 3)
                | (u8::from(reload) << 4)
                | (u8::from(ranged) << 5),
        ),
        ActionKind::Run => (1, 0),
        ActionKind::Jump => (2, 0),
        ActionKind::Door { what, .. } => (3, what.byte()),
        ActionKind::Other => (4, 0),
        ActionKind::Stand => (5, 0),
        ActionKind::Topple(what) => (6, u8::from(what.is_some())),
    }
}

/// O inverso de [`action_bytes`]: recusa o tipo que não existe, o sinal além dos seis e o sinal fora do ataque. O muro da
/// porta vem depois, e aqui é 0.
fn action_kind(kind: u8, flags: u8) -> Result<ActionKind, BoardError> {
    match (kind, flags) {
        (0, f) if f < 64 => Ok(ActionKind::Strike {
            charge: f & 1 != 0,
            jumping: f & 2 != 0,
            off_hand_guard: f & 4 != 0,
            dual: f & 8 != 0,
            reload: f & 16 != 0,
            ranged: f & 32 != 0,
        }),
        (1, 0) => Ok(ActionKind::Run),
        (2, 0) => Ok(ActionKind::Jump),
        (3, b) => {
            let what = DoorUse::from_byte(b).ok_or(BoardError::Invalid)?;
            Ok(ActionKind::Door { wall: 0, what })
        }
        (4, 0) => Ok(ActionKind::Other),
        (5, 0) => Ok(ActionKind::Stand),
        // o que se tomba vem depois; o instantâneo sempre o traz
        (6, 1) => Ok(ActionKind::Topple(None)),
        _ => Err(BoardError::Invalid),
    }
}

/// Os Ticks de `cm` pagos a 1 por metro começado.
fn paid_ticks(cm: i32) -> Result<u32, ClockRefusal> {
    if cm <= 0 {
        return Err(ClockRefusal::NoTicks);
    }
    let ticks = (i64::from(cm) + i64::from(CM_PER_PAID_TICK) - 1) / i64::from(CM_PER_PAID_TICK);
    u32::try_from(ticks).map_err(|_| ClockRefusal::TooLong)
}

/// O −2 por golpe (a Guarda sob pressão).
fn per_blow(blows: u32) -> i32 {
    // o teto da régua (1.000 Ticks) cabe folgado no i32
    -2 * i32::try_from(blows).unwrap_or(i32::MAX / 4)
}

/// O que barra interromper (limiar ou desistência) a ação `r` no Tick: só antes do primeiro Golpe, e nunca no
/// Salto.
fn interruptible(r: &Running, tick: u32, phase: TimingPhase) -> Result<(), ClockRefusal> {
    if r.action.kind == ActionKind::Jump {
        return Err(ClockRefusal::JumpCannotStop);
    }
    if r.before_first_blow(tick) {
        return Ok(());
    }
    if r.position(tick).paused {
        return Err(ClockRefusal::BetweenBlows);
    }
    Err(ClockRefusal::PastTheWindup(phase))
}

impl Clock {
    /// O relógio no Tick 1 (L2), sem peças.
    pub fn new(mode: Mode) -> Self {
        Self {
            tick: 1,
            mode,
            pieces: ById::new(),
        }
    }

    /// O relógio montado pela vista do jogador (a prévia, ADR 0018, item 11): o Tick, o modo e o tempo das peças
    /// do grupo. As recusas do relógio para uma peça só leem o tempo dela, o Tick e o modo.
    pub(crate) fn from_view(tick: u32, mode: Mode, pieces: ById<PieceClock>) -> Self {
        Self { tick, mode, pieces }
    }

    /// Os números das peças no relógio, em ordem.
    pub fn piece_ids(&self) -> impl Iterator<Item = u32> + '_ {
        self.pieces.iter().map(|(&id, _)| id)
    }

    /// O Tick de agora: o próximo a se resolver.
    pub fn tick(&self) -> u32 {
        self.tick
    }

    /// O sistema de tempo.
    pub fn mode(&self) -> Mode {
        self.mode
    }

    /// Põe a peça na luta, livre, no Tick de agora e sem contrapé. Se já estava, nada muda.
    pub fn join(&mut self, piece: u32) {
        if !self.pieces.contains(piece) {
            self.pieces.insert(piece, PieceClock::default());
        }
    }

    /// O tempo da peça passa a ser `time`; com `None`, ela fica fora do relógio.
    pub(crate) fn put(&mut self, piece: u32, time: Option<PieceClock>) {
        self.pieces.remove(piece);
        if let Some(time) = time {
            self.pieces.insert(piece, time);
        }
    }

    /// Tira a peça do relógio, com todo o tempo dela (a peça saiu do tabuleiro). Se não estava, nada muda.
    pub(crate) fn leave(&mut self, piece: u32) {
        self.pieces.remove(piece);
    }

    /// L13: põe a peça no relógio com a entrada dada (do [`entry`]): fora da luta ([`TimingPhase::OutOfCombat`])
    /// até o Tick da entrada, e livre nele. Se já estava, nada muda.
    pub fn join_at(&mut self, piece: u32, entry: Entry) {
        if !self.pieces.contains(piece) {
            self.pieces.insert(
                piece,
                PieceClock {
                    entry: Some(entry),
                    ..PieceClock::default()
                },
            );
        }
    }

    /// L13: os dados do contrapé da peça no Tick `tick` (combate.md, "O contrapé desce sozinho"): os degraus da
    /// entrada no Tick dela, 1d6 a menos a cada Tick que passa, seja qual for a ação, e nunca abaixo de 0. Antes
    /// da entrada, os degraus inteiros. Quem entrou pelo [`Clock::join`] não tem contrapé. `None` se a peça não
    /// está no relógio. Vale o contrapé do Tick em que a ação é declarada, nos dois sistemas (no P/G/R, o Preparo
    /// que vem depois não o desconta): quem chama passa o Tick da declaração.
    pub fn off_balance(&self, piece: u32, tick: u32) -> Option<u32> {
        let p = self.pieces.get(piece)?;
        Some(
            p.entry
                .map_or(0, |e| e.steps.saturating_sub(tick.saturating_sub(e.tick))),
        )
    }

    /// L13: a entrada da peça, se ela entrou pelo [`Clock::join_at`].
    pub fn entry(&self, piece: u32) -> Option<Entry> {
        self.pieces.get(piece)?.entry
    }

    /// N4: a ordem em que as peças livres no Tick de agora declaram (combate.md, "Dois sistemas de tempo", o item
    /// do P/G/R), da menor chave para a maior, em dois blocos. Primeiro quem ainda está entrando: a peça que
    /// entrou pela iniciativa ([`Clock::join_at`]) e ainda não declarou a primeira ação, também a que espera o
    /// contrapé cair (texto do livro: a regra da entrada vale só na primeira declaração), pela menor iniciativa;
    /// no empate, o menor Raciocínio declara antes, e depois o 1d6 da mesa (leitura O1: "age primeiro quem tiver
    /// o maior Raciocínio" é resolver primeiro, e a resolução é a inversa da declaração). Depois quem já está na
    /// luta, e a peça que entrou pelo [`Clock::join`] (leitura O3), pelo menor Raciocínio + Prontidão, depois
    /// Raciocínio, Destreza e a iniciativa; e então o 1d6 da mesa e o número da peça (leitura O2). A peça sem
    /// chave vai para o fim do seu bloco, por número. Livre é a fase [`TimingPhase::Idle`], também a de quem
    /// desistiu no Tick (leitura O6); quem já declarou no Tick sai da lista. A mesma ordem vale nos dois sistemas
    /// (leitura O5). A resolução é na ordem inversa e só decide o que se narra primeiro; o relógio não recusa a
    /// declaração fora da ordem, porque a dependência entre ações vence a ordem e o encaixe é do Mestre.
    pub fn declaration_order(&self, keys: &ById<DeclareKey>) -> Vec<u32> {
        let mut free: Vec<[i64; 8]> = self
            .pieces
            .iter()
            .filter(|(_, p)| self.phase_of(p) == TimingPhase::Idle)
            .map(|(&id, p)| {
                let entering = p.entry.is_some() && !p.acted;
                order_key(entering, keys.get(id), id)
            })
            .collect();
        // por inserção, como o `sort_params` do caminho: o sort da biblioteca traria código ao pacote só para esta
        // lista (as peças livres no Tick, que o número da peça deixa sem empate). O(n²) nas trocas: com as 1.024
        // peças em ordem inversa, uns 520 mil passos.
        for i in 1..free.len() {
            let mut j = i;
            while j > 0 && free[j - 1] > free[j] {
                free.swap(j - 1, j);
                j -= 1;
            }
        }
        free.into_iter()
            .filter_map(|k| u32::try_from(k[7]).ok())
            .collect()
    }

    /// A ação em curso da peça, se houver.
    pub fn action(&self, piece: u32) -> Option<Action> {
        self.pieces.get(piece)?.running.as_ref().map(|r| r.action)
    }

    /// O Tick em que a ação em curso da peça foi declarada, se houver ação em curso: o mesmo do começo ao fim
    /// dela, também com o espelho. O contrapé da ação é o desse Tick ([`Clock::off_balance`]).
    pub fn declared_at(&self, piece: u32) -> Option<u32> {
        self.pieces
            .get(piece)?
            .running
            .as_ref()
            .map(|r| r.declared_at)
    }

    /// O passo que a peça corre no Tick de agora: `Some` na Corrida (em qualquer fase dela) e no Preparo da
    /// Investida, com o Arranque ou a Corrida pelos Ticks seguidos correndo (a Corrida emendada já corre na
    /// Corrida); `None` quando a peça não corre, ou não está no relógio. É o mesmo passo que o [`step`] usa.
    pub fn stride(&self, piece: u32) -> Option<Stride> {
        let p = self.pieces.get(piece)?;
        self.stride_of(p)
    }

    fn stride_of(&self, p: &PieceClock) -> Option<Stride> {
        // a ação que acaba sai do relógio no `advance`, e a queda a interrompe: na dívida e na Recuperação da queda
        // não há ação em curso
        let kind = p.running.as_ref().map(|r| r.action.kind);
        let runs = matches!(
            (self.phase_of(p), kind),
            (_, Some(ActionKind::Run))
                | (
                    TimingPhase::Windup,
                    Some(ActionKind::Strike {
                        charge: true,
                        reload: false,
                        ..
                    }),
                )
        );
        runs.then(|| Stride::after(p.run_streak))
    }

    /// O tempo inteiro da peça, se ela está no relógio.
    pub fn piece(&self, piece: u32) -> Option<&PieceClock> {
        self.pieces.get(piece)
    }

    /// A dívida da peça, em Ticks.
    pub fn debt(&self, piece: u32) -> Option<u32> {
        self.pieces.get(piece).map(|p| p.debt)
    }

    /// A fase da peça no Tick de agora; `None` se ela não está no relógio. Depois da ação vêm a Recuperação da
    /// queda e a dívida, nessa ordem, e só então a peça fica livre.
    pub fn phase(&self, piece: u32) -> Option<TimingPhase> {
        let p = self.pieces.get(piece)?;
        Some(self.phase_of(p))
    }

    fn phase_of(&self, p: &PieceClock) -> TimingPhase {
        if p.entry.is_some_and(|e| self.tick < e.tick) {
            return TimingPhase::OutOfCombat;
        }
        if let Some(r) = &p.running {
            let phase = r.phase(self.tick);
            if phase != TimingPhase::Idle {
                return phase;
            }
        }
        // a Recuperação da queda começa no Tick do evento e sai no `advance` do último Tick dela
        if p.fall_until.is_some() {
            return TimingPhase::FallRest;
        }
        if p.debt > 0 {
            return TimingPhase::Debt;
        }
        TimingPhase::Idle
    }

    /// Aplica um evento da mesa, entre um Tick e outro. Se recusa, nada muda.
    pub fn apply(&mut self, event: ClockEvent) -> Result<(), ClockRefusal> {
        let tick = self.tick;
        let mode = self.mode;
        let piece = match event {
            ClockEvent::Declare { piece, .. }
            | ClockEvent::OffBeat { piece, .. }
            | ClockEvent::Delay { piece, .. }
            | ClockEvent::Dropped { piece }
            | ClockEvent::GiveUp { piece }
            | ClockEvent::NoTarget { piece }
            | ClockEvent::Fall { piece, .. } => piece,
        };
        let phase = self.phase(piece).ok_or(ClockRefusal::UnknownPiece)?;
        // leitura Q2: antes de entrar, a peça não declara nem reage, e nada lhe acontece no relógio
        if phase == TimingPhase::OutOfCombat {
            return Err(ClockRefusal::NotEntered);
        }
        let Some(p) = self.pieces.get_mut(piece) else {
            return Err(ClockRefusal::UnknownPiece);
        };
        match event {
            ClockEvent::Declare { action, .. } => {
                // a da porta começa pela ordem de usar ([`Clock::start`]); e só ela pode não ter Preparo
                if matches!(action.kind, ActionKind::Door { .. }) || action.timing.windup() == 0 {
                    return Err(ClockRefusal::DoorByOrder);
                }
                if action.kind == ActionKind::Other && action.timing.blows() != 1 {
                    return Err(ClockRefusal::OneActionTick);
                }
                if let ActionKind::Strike {
                    charge: true,
                    ranged,
                    reload,
                    ..
                } = action.kind
                    && (ranged || reload)
                {
                    return Err(ClockRefusal::ChargeNeedsMelee);
                }
                if phase != TimingPhase::Idle {
                    return Err(ClockRefusal::Busy(phase));
                }
                if p.gave_up_at == Some(tick) && matches!(action.kind, ActionKind::Strike { .. }) {
                    return Err(ClockRefusal::AttackAfterGiveUp);
                }
                p.running = Some(Running {
                    action,
                    declared_at: tick,
                    pauses: Vec::new(),
                });
                p.acted = true;
                p.off_beat_used = false;
                p.guard_carry = 0;
                Ok(())
            }
            ClockEvent::OffBeat { what, .. } => {
                let (ticks, cm, counts) = match what {
                    OffBeat::Move { cm } => (paid_ticks(cm)?, cm, true),
                    OffBeat::AreaDodge { cm } => (paid_ticks(cm)?, cm, false),
                    OffBeat::Other { ticks } => {
                        if ticks == 0 {
                            return Err(ClockRefusal::NoTicks);
                        }
                        (ticks, 0, true)
                    }
                };
                match phase {
                    TimingPhase::Recovery | TimingPhase::Debt | TimingPhase::FallRest => {}
                    // o desvio de área vale no Golpe e também para quem está livre (quem ainda não entrou na
                    // luta, ou quem desistiu para desviar)
                    TimingPhase::Blow(_) | TimingPhase::Idle if !counts => {}
                    TimingPhase::Windup => return Err(ClockRefusal::WindupDoesNotReact),
                    other => return Err(ClockRefusal::NoOffBeatNow(other)),
                }
                if counts {
                    if !p.acted {
                        return Err(ClockRefusal::BeforeFirstAction);
                    }
                    if p.off_beat_used {
                        return Err(ClockRefusal::OneOffBeatPerAction);
                    }
                }
                let debt = p.debt.saturating_add(ticks);
                if debt > MAX_CYCLE_TICKS {
                    return Err(ClockRefusal::TooLong);
                }
                p.debt = debt;
                p.off_beat_used |= counts;
                p.move_paid = p.move_paid.saturating_add(cm);
                Ok(())
            }
            ClockEvent::Delay { ticks, .. } => {
                if ticks == 0 {
                    return Err(ClockRefusal::NoTicks);
                }
                let Some(r) = p.running.as_mut() else {
                    return Err(ClockRefusal::NoAction);
                };
                if r.action.kind == ActionKind::Jump {
                    return Err(ClockRefusal::JumpCannotStop);
                }
                let at = r.position(tick);
                // entre os golpes: do segundo em diante (o primeiro Golpe sem Preparo é o da ação de golpe único)
                let delayable = match phase {
                    TimingPhase::Windup => true,
                    TimingPhase::Blow(j) => j >= 1,
                    _ => false,
                };
                if !delayable {
                    return Err(ClockRefusal::NotDelayable(phase));
                }
                if r.length().saturating_add(ticks) > MAX_CYCLE_TICKS {
                    return Err(ClockRefusal::TooLong);
                }
                let rel = tick.saturating_sub(r.declared_at);
                match r.pauses.last_mut() {
                    // já numa pausa: ela cresce
                    Some(last) if at.paused => last.1 = last.1.saturating_add(ticks),
                    _ => r.pauses.push((rel, ticks)),
                }
                Ok(())
            }
            ClockEvent::Dropped { .. } => {
                if mode != Mode::Pgr {
                    return Err(ClockRefusal::OnlyInPgr);
                }
                let Some(r) = &p.running else {
                    return Err(ClockRefusal::NoAction);
                };
                interruptible(r, tick, phase)?;
                p.running = None;
                Ok(())
            }
            ClockEvent::GiveUp { .. } => {
                let Some(r) = &p.running else {
                    return Err(ClockRefusal::NoAction);
                };
                if r.action.kind == ActionKind::Run {
                    // a Corrida para a qualquer Tick; quem correu leva o −4 até a próxima ação
                    if tick > r.declared_at {
                        p.guard_carry = -4;
                    }
                } else {
                    interruptible(r, tick, phase)?;
                }
                p.running = None;
                p.gave_up_at = Some(tick);
                Ok(())
            }
            ClockEvent::NoTarget { .. } => {
                let Some(r) = p.running.as_mut() else {
                    return Err(ClockRefusal::NoAction);
                };
                let (TimingPhase::Blow(j), ActionKind::Strike { dual, .. }) =
                    (phase, r.action.kind)
                else {
                    return Err(ClockRefusal::NotInBlow(phase));
                };
                let t = r.action.timing;
                // os golpes que saíram: os de antes deste; sem nenhum, o primeiro sai no ar e conta
                let out = j.max(1);
                if out < t.blows() {
                    let lost = t.blows() - out;
                    // na dupla o golpe perdido vira Recuperação; na Rajada, sai 1 Tick de Recuperação por golpe
                    let recovery = if dual {
                        t.recovery().saturating_add(lost)
                    } else {
                        t.recovery().saturating_sub(lost)
                    };
                    r.action.timing = Timing::new(t.windup(), out, recovery)
                        .map_err(|_| ClockRefusal::TooLong)?;
                }
                Ok(())
            }
            ClockEvent::Fall { rest, .. } => {
                if rest > MAX_CYCLE_TICKS {
                    return Err(ClockRefusal::TooLong);
                }
                if rest > 0 {
                    // no Tick da Ação a porta já não se interrompe: ela muda no fim dele, com a peça caída
                    let door = |r: &Running| matches!(r.action.kind, ActionKind::Door { what, .. } if !what.ends_with_a_fall());
                    if !(matches!(phase, TimingPhase::Blow(_))
                        && p.running.as_ref().is_some_and(door))
                    {
                        p.running = None;
                    }
                    p.fall_until = Some(tick.saturating_add(rest));
                }
                Ok(())
            }
        }
    }

    /// Os Ticks de Recuperação que valem numa queda de `rest` agora: duas quedas não somam, e vale a Recuperação que acaba mais
    /// tarde (regra do autor, 26/12/2026). Quem aceita a queda põe o número no evento, e o [`Clock::apply`] só o segue. A
    /// queda sem Recuperação fica sem, e não mexe na que há.
    pub fn fall_rest(&self, piece: u32, rest: u32) -> u32 {
        let until = self.pieces.get(piece).and_then(|p| p.fall_until);
        let left = until.map_or(0, |t| t.saturating_sub(self.tick));
        if rest == 0 { 0 } else { rest.max(left) }
    }

    /// Começa a ação `action`, a da porta, da peça livre (quem chama confere). Com `silent`, o resto do tempo dela fica como
    /// está, também quando a ação acaba: é a porta secreta que o grupo não conhece, e na vista o tempo da peça tem de ser o de quem não faz nada.
    pub(crate) fn start(&mut self, piece: u32, action: Action, silent: bool) -> bool {
        let tick = self.tick;
        let Some(p) = self.pieces.get_mut(piece) else {
            return false;
        };
        p.running = Some(Running {
            action,
            declared_at: tick,
            pauses: Vec::new(),
        });
        if !silent {
            p.acted = true;
            p.off_beat_used = false;
            p.guard_carry = 0;
        }
        true
    }

    /// A desistência que não fica no tempo da peça ([`Clock::start`], `silent`): volta a marca `before`, de antes dela.
    pub(crate) fn forget_gave_up(&mut self, piece: u32, before: Option<u32>) {
        if let Some(p) = self.pieces.get_mut(piece) {
            p.gave_up_at = before;
        }
    }

    /// O tempo e a fase da peça como se ela não tivesse ação em curso.
    pub(crate) fn without_action(&self, time: &PieceClock) -> (PieceClock, TimingPhase) {
        let time = PieceClock {
            running: None,
            ..time.clone()
        };
        let phase = self.phase_of(&time);
        (time, phase)
    }

    /// A ação da peça acaba já, sem marca nenhuma no tempo dela.
    pub(crate) fn stop(&mut self, piece: u32) {
        if let Some(p) = self.pieces.get_mut(piece) {
            p.running = None;
        }
    }

    /// A ação da peça acaba já, como feita: a Defesa que ela deixaria no fim ([`Clock::advance`]) vale até a próxima ação.
    /// Com `clears`, a dívida some com ela; sem, fica, porque é de uma ação anterior. A Recuperação de uma queda fica. Sem
    /// ação em curso, nada muda.
    pub(crate) fn finish(&mut self, piece: u32, clears: bool) {
        let mode = self.mode;
        if let Some(p) = self.pieces.get_mut(piece)
            && let Some(r) = p.running.take()
        {
            p.guard_carry = guard_after(r.action, mode, p.guard_carry);
            if clears {
                p.debt = 0;
            }
        }
    }

    /// Quem chega ao fim de forçar uma fechadura neste Tick, o último do Preparo: a peça e o muro.
    pub(crate) fn forcing_ends(&self) -> impl Iterator<Item = (u32, usize)> + '_ {
        let next = self.tick.saturating_add(1);
        self.pieces.iter().filter_map(move |(&id, p)| {
            let r = p.running.as_ref()?;
            let ActionKind::Door {
                wall,
                what: DoorUse::Force,
            } = r.action.kind
            else {
                return None;
            };
            let ends =
                self.phase_of(p) == TimingPhase::Windup && r.phase(next) == TimingPhase::Idle;
            ends.then_some((id, wall))
        })
    }

    /// Quantos golpes de ataque a peça pode dar neste Tick, sem contar os que já deu: um no Tick de Golpe, e, na versão
    /// simplificada, todos os da ação no Tick em que ela a declara, que é quando a mesa os rola.
    pub(crate) fn blows_now(&self, piece: u32) -> u32 {
        let time = self.pieces.get(piece);
        let Some((p, r)) = time.and_then(|p| Some((p, p.running.as_ref()?))) else {
            return 0;
        };
        let strikes = matches!(r.action.kind, ActionKind::Strike { .. });
        match (self.mode, self.phase_of(p)) {
            _ if !strikes => 0,
            (Mode::Pgr, TimingPhase::Blow(_)) => 1,
            (Mode::Simplified, TimingPhase::Windup) if r.declared_at == self.tick => {
                r.action.timing.blows()
            }
            _ => 0,
        }
    }

    /// Alguém está se levantando ou tombando um objeto: só a versão 6 do instantâneo guarda essas ações.
    pub(crate) fn has_risers(&self) -> bool {
        let stands = |p: &PieceClock| {
            let kind = p.running.as_ref().map(|r| r.action.kind);
            matches!(kind, Some(ActionKind::Stand | ActionKind::Topple(_)))
        };
        self.pieces.iter().any(|(_, p)| stands(p))
    }

    /// Quem age numa porta: a peça, o muro e o que ela faz.
    pub(crate) fn at_doors(&self) -> impl Iterator<Item = (u32, usize, DoorUse)> + '_ {
        self.pieces
            .iter()
            .filter_map(|(&id, p)| match p.running.as_ref()?.action.kind {
                ActionKind::Door { wall, what } => Some((id, wall, what)),
                _ => None,
            })
    }

    /// A Defesa que a fase da peça cobra no Tick de agora (L7; combate.md, "O tempo de cada ataque", "Dois
    /// sistemas de tempo", "Rajada", "Corrida", "Investida" e "Golpe saltando"), sempre zero ou negativa:
    /// - ataque no Preparo (e na pausa do espelho): −2, com −2 a mais na Investida;
    /// - ataque no Golpe: −4, ou −2 para quem guarda com a outra arma;
    /// - ataque na Recuperação: −2 por golpe dado (a Guarda sob pressão), nos dois sistemas;
    /// - Golpe saltando: −2 a mais no Preparo, no Golpe e na Recuperação;
    /// - Corrida: −4 em todos os Ticks dela;
    /// - Salto e levantar-se: 0;
    /// - porta: −2 no Preparo e −4 no Tick da Ação (regra do autor, 25/12/2026), e −4 em todos ao forçar a fechadura;
    /// - tombar um objeto e a outra ação ([`ActionKind::Other`]): a do ataque comum, −2, −4 e −2 (regra do autor, 26/12/2026);
    /// - livre e dívida: o que vale até a próxima ação: o −4 de quem correu e, na simplificada, o −2 por golpe
    ///   do último ataque (combate.md, "Rajada": "−6 até a sua próxima ação" na Rajada de 3);
    /// - Recuperação da queda: 0 (L9: a Defesa só cai pelas condições, como Caído).
    ///
    /// As condições (Caído e as outras) são da mesa. `None` se a peça não está no relógio.
    pub fn guard(&self, piece: u32) -> Option<i32> {
        let p = self.pieces.get(piece)?;
        let phase = self.phase_of(p);
        let running = p.running.as_ref().map(|r| r.action);
        Some(match (phase, running) {
            // leitura Q2: antes de entrar, a Defesa fica inteira
            (TimingPhase::FallRest | TimingPhase::OutOfCombat, _) => 0,
            (TimingPhase::Idle | TimingPhase::Debt, _) | (_, None) => p.guard_carry,
            (
                _,
                Some(Action {
                    kind: ActionKind::Run,
                    ..
                }),
            ) => -4,
            (
                _,
                Some(Action {
                    kind: ActionKind::Jump | ActionKind::Stand,
                    ..
                }),
            ) => 0,
            (
                phase,
                Some(Action {
                    kind:
                        kind @ (ActionKind::Door { .. } | ActionKind::Other | ActionKind::Topple(_)),
                    ..
                }),
            ) => {
                // forçar a fechadura cobra o do Golpe em todos os Ticks (regra do autor, 28/12/2026)
                let forces =
                    matches!(kind, ActionKind::Door { what, .. } if what == DoorUse::Force);
                if forces || matches!(phase, TimingPhase::Blow(_)) {
                    -4
                } else {
                    -2
                }
            }
            (
                phase,
                Some(Action {
                    timing,
                    kind:
                        ActionKind::Strike {
                            charge,
                            jumping,
                            off_hand_guard,
                            ..
                        },
                }),
            ) => {
                let air = if jumping { -2 } else { 0 };
                match phase {
                    TimingPhase::Windup => -2 + if charge { -2 } else { 0 } + air,
                    TimingPhase::Blow(_) => (if off_hand_guard { -2 } else { -4 }) + air,
                    _ => per_blow(timing.blows()) + air,
                }
            }
        })
    }

    /// Escreve o relógio no hash, nesta ordem: o Tick (`u32`), o sistema (`u8`: 0 P/G/R, 1 simplificada), o
    /// número de peças (`u32`) e, peça a peça em ordem de número:
    /// - o número (`u32`);
    /// - a ação: `u8` 0 sem ação; ou 1 e então o tipo (`u8`: 0 ataque, 1 Corrida, 2 Salto, 4 outra, 5 levantar-se), o Preparo, os Golpes,
    ///   a Recuperação e o Tick da declaração (`u32`), os sinais do ataque num `u8` (Investida 1, saltando 2,
    ///   guarda da outra mão 4, dupla 8, recarga 16, a distância 32), o número de pausas do espelho (`u32`) e cada uma, início e Ticks (`u32`);
    ///   na ação de porta (tipo 3), os sinais são o que se faz (0 abrir, 1 fechar, 2 fechar depressa, 3 passar,
    ///   4 trancar, 5 destrancar, 6 forçar), e o muro (`u32`)
    ///   vem no fim; na de tombar (tipo 6), o sinal é 1, e no fim vêm o objeto (`u32`) e o rumo (dois `i32`);
    /// - a dívida (`u32`), as travas num `u8` (ação fora de hora usada 1, já agiu 2), os Ticks correndo
    ///   (`u32`), a Defesa até a próxima ação (`i32`), o Tick da desistência (`u8` 0, ou 1 e o `u32`), os
    ///   centímetros pagos no Tick (`i32`), a Recuperação da queda (`u8` 0, ou 1 e o Tick em que acaba, o primeiro
    ///   sem ela, em `u32`) e a entrada (`u8` 0 pelo `join`, ou 1, o Tick e os degraus em `u32`).
    pub fn write(&self, c: &mut Canonical) {
        c.u32(self.tick).u8(match self.mode {
            Mode::Pgr => 0,
            Mode::Simplified => 1,
        });
        c.u32(u32::try_from(self.pieces.len()).unwrap_or(u32::MAX));
        for (id, p) in self.pieces.iter() {
            c.u32(*id);
            p.write(c);
        }
    }

    /// O relógio no instantâneo da mesa (ADR 0017, item 6), na mesma ordem do [`Clock::write`], em LEB128.
    pub(crate) fn encode(&self, w: &mut Writer) {
        w.u(u64::from(self.tick)).byte(match self.mode {
            Mode::Pgr => 0,
            Mode::Simplified => 1,
        });
        w.len(self.pieces.len());
        for (id, p) in self.pieces.iter() {
            w.u(u64::from(*id));
            match &p.running {
                None => {
                    w.byte(0);
                }
                Some(r) => {
                    let t = r.action.timing;
                    let (kind, flags) = action_bytes(r.action.kind);
                    w.byte(1)
                        .byte(kind)
                        .byte(flags)
                        .u(u64::from(t.windup()))
                        .u(u64::from(t.blows()))
                        .u(u64::from(t.recovery()))
                        .u(u64::from(r.declared_at))
                        .len(r.pauses.len());
                    for &(start, len) in &r.pauses {
                        w.u(u64::from(start)).u(u64::from(len));
                    }
                    if let ActionKind::Door { wall, .. } = r.action.kind {
                        w.len(wall);
                    }
                    if let ActionKind::Topple(Some((id, to))) = r.action.kind {
                        w.u(u64::from(id));
                        put_direction(to, w);
                    }
                }
            }
            w.u(u64::from(p.debt))
                .byte(u8::from(p.off_beat_used) | (u8::from(p.acted) << 1))
                .u(u64::from(p.run_streak))
                .i(i64::from(p.guard_carry));
            match p.gave_up_at {
                None => w.byte(0),
                Some(t) => w.byte(1).u(u64::from(t)),
            };
            w.i(i64::from(p.move_paid));
            match p.fall_until {
                None => w.byte(0),
                Some(t) => w.byte(1).u(u64::from(t)),
            };
            match p.entry {
                None => w.byte(0),
                Some(e) => w.byte(1).u(u64::from(e.tick)).u(u64::from(e.steps)),
            };
        }
    }

    /// Lê o relógio do instantâneo: o que o [`Clock::encode`] escreve, com as peças em ordem crescente, os sinais
    /// e os bytes de escolha dentro do que existe, e a régua válida ([`Timing::new`]). Nada é reservado pela
    /// contagem lida.
    pub(crate) fn decode(r: &mut Reader<'_>) -> Result<Self, BoardError> {
        /// O menor tamanho de uma peça no arquivo: o número, a ação, a dívida, as travas, os Ticks correndo, a
        /// Defesa, a desistência, os centímetros, a queda e a entrada, um byte cada.
        const PIECE_MIN: usize = 10;
        let tick = r.u32()?;
        let mode = match r.byte()? {
            0 => Mode::Pgr,
            1 => Mode::Simplified,
            _ => return Err(BoardError::Invalid),
        };
        let n = len_max(r, PIECE_MIN, crate::board::MAX_PIECES)?;
        let mut pieces = ById::new();
        let mut last: Option<u32> = None;
        for _ in 0..n {
            let id = r.u32()?;
            if last.is_some_and(|l| l >= id) {
                return Err(BoardError::Order);
            }
            last = Some(id);
            let running = if flag(r)? {
                let mut kind = action_kind(r.byte()?, r.byte()?)?;
                let ruler = (r.u32()?, r.u32()?, r.u32()?);
                let timing = kind.timing(ruler).ok_or(BoardError::Invalid)?;
                let declared_at = r.u32()?;
                // as pausas são as que o espelho faz: de 1 Tick ou mais, cada uma depois do fim da anterior, e a
                // ação inteira cabe no teto do ciclo (por isso nunca passam de MAX_CYCLE_TICKS)
                let k = r.len(2)?;
                let mut pauses: Vec<(u32, u32)> = Vec::new();
                let mut length = timing.speed();
                for _ in 0..k {
                    let (start, len) = (r.u32()?, r.u32()?);
                    length = length.saturating_add(len);
                    let after = pauses.last().map_or(0, |&(s, l)| s.saturating_add(l));
                    if len == 0 || start < after || length > MAX_CYCLE_TICKS {
                        return Err(BoardError::Invalid);
                    }
                    pauses.push((start, len));
                }
                if let ActionKind::Door { wall, .. } = &mut kind {
                    *wall = usize::try_from(r.u()?).map_err(|_| BoardError::Overflow)?;
                }
                if let ActionKind::Topple(what) = &mut kind {
                    *what = Some((r.u32()?, direction(r)?));
                }
                Some(Running {
                    action: Action { timing, kind },
                    declared_at,
                    pauses,
                })
            } else {
                None
            };
            let debt = r.u32()?;
            let locks = r.byte()?;
            if locks > 3 {
                return Err(BoardError::Invalid);
            }
            let run_streak = r.u32()?;
            let guard_carry = r.i32()?;
            let gave_up_at = if flag(r)? { Some(r.u32()?) } else { None };
            let move_paid = r.i32()?;
            let fall_until = if flag(r)? { Some(r.u32()?) } else { None };
            let entry = if flag(r)? {
                Some(Entry {
                    tick: r.u32()?,
                    steps: r.u32()?,
                })
            } else {
                None
            };
            pieces.insert(
                id,
                PieceClock {
                    running,
                    debt,
                    off_beat_used: locks & 1 != 0,
                    acted: locks & 2 != 0,
                    run_streak,
                    guard_carry,
                    gave_up_at,
                    move_paid,
                    fall_until,
                    entry,
                },
            );
        }
        Ok(Self { tick, mode, pieces })
    }

    /// Quanto a peça pode andar neste Tick pela fase (L11): `Ok(None)` sem teto (livre, Salto, ou fora do
    /// relógio), `Ok(Some(cm))` com teto, ou a recusa.
    pub(crate) fn move_cap(
        &self,
        piece: u32,
        pace: Option<&Pace>,
    ) -> Result<Option<i32>, MoveRefusal> {
        let Some(p) = self.pieces.get(piece) else {
            return Ok(None);
        };
        let phase = self.phase_of(p);
        let paid = (p.move_paid > 0).then_some(p.move_paid);
        let kind = p.running.as_ref().map(|r| r.action.kind);
        match (phase, kind) {
            (TimingPhase::OutOfCombat, _) => return Err(MoveRefusal::NotEntered),
            (TimingPhase::Idle, _) => return Ok(None),
            (TimingPhase::Debt, _) => return paid.map(Some).ok_or(MoveRefusal::Debt),
            (TimingPhase::FallRest, _) => return paid.map(Some).ok_or(MoveRefusal::FallRest),
            (_, Some(ActionKind::Jump)) => return Ok(None),
            (TimingPhase::Windup, Some(ActionKind::Strike { reload: true, .. })) => {
                return Err(MoveRefusal::Reload);
            }
            // quem abre ou fecha uma porta não anda, salvo o que pagou para sair da área
            (_, Some(ActionKind::Door { .. })) => {
                return paid.map(Some).ok_or(MoveRefusal::Door);
            }
            (_, Some(ActionKind::Stand)) => {
                return paid.map(Some).ok_or(MoveRefusal::Rising);
            }
            // na Recuperação, vale o de toda Recuperação
            (TimingPhase::Windup | TimingPhase::Blow(_), Some(ActionKind::Topple(_))) => {
                return paid.map(Some).ok_or(MoveRefusal::Toppling);
            }
            _ => {}
        }
        // quem corre (a Corrida e o Preparo da Investida) anda o passo do `stride`, a mesma conta que a fita mostra
        if let Some(stride) = self.stride_of(p) {
            let pace = pace.ok_or(MoveRefusal::NoPace)?;
            let cm = match stride {
                Stride::Dash => pace.dash_cm,
                Stride::Run => pace.run_cm,
            };
            return Ok(Some(cm.max(0)));
        }
        match phase {
            TimingPhase::Windup => {
                // na simplificada, o passo de graça é só o do primeiro Tick da ação (L11)
                let first = p
                    .running
                    .as_ref()
                    .is_some_and(|r| r.declared_at == self.tick);
                if self.mode == Mode::Simplified && !first {
                    return Err(MoveRefusal::NotFirstTick);
                }
                let pace = pace.ok_or(MoveRefusal::NoPace)?;
                Ok(Some(pace.movement_cm.max(0)))
            }
            TimingPhase::Blow(_) => paid.map(Some).ok_or(MoveRefusal::Blow),
            _ => paid.map(Some).ok_or(MoveRefusal::Recovery),
        }
    }

    /// O relógio anda um Tick: os Ticks correndo contam, a dívida paga um Tick, o que foi pago no Tick some, e a
    /// ação que terminou sai, deixando a Defesa que vale até a próxima.
    pub(crate) fn advance(&mut self) {
        let tick = self.tick;
        let next = tick.saturating_add(1);
        let mode = self.mode;
        let phases: Vec<TimingPhase> = self
            .pieces
            .0
            .iter()
            .map(|(_, p)| self.phase_of(p))
            .collect();
        for ((_, p), phase) in self.pieces.0.iter_mut().zip(phases) {
            let running = p.running.as_ref().map(|r| r.action.kind);
            let runs = match (running, phase) {
                (Some(ActionKind::Run), _) => true,
                (Some(ActionKind::Strike { charge, .. }), TimingPhase::Windup) => charge,
                _ => false,
            };
            p.run_streak = if runs {
                p.run_streak.saturating_add(1)
            } else {
                0
            };
            if phase == TimingPhase::Debt {
                p.debt = p.debt.saturating_sub(1);
            }
            p.move_paid = 0;
            p.gave_up_at = None;
            if let Some(r) = &p.running
                && r.phase(next) == TimingPhase::Idle
            {
                p.guard_carry = guard_after(r.action, mode, p.guard_carry);
                p.running = None;
            }
            if p.fall_until.is_some_and(|until| next >= until) {
                p.fall_until = None;
            }
        }
        self.tick = next;
    }
}

/// A Defesa que a ação que acabou deixa até a próxima, com `carry` a que valia.
fn guard_after(action: Action, mode: Mode, carry: i32) -> i32 {
    match (action.kind, mode) {
        (ActionKind::Run, _) => -4,
        (
            ActionKind::Strike { .. } | ActionKind::Other | ActionKind::Topple(_),
            Mode::Simplified,
        ) => per_blow(action.timing.blows()),
        // já ficou como tinha de ficar no começo dela
        (ActionKind::Door { .. }, _) => carry,
        _ => 0,
    }
}

/// A ordem com o passo cortado em `cap`.
pub(crate) fn capped(order: &Order, cap: i32) -> Order {
    order.clone().at_speed(order.speed().min(cap))
}

/// Um Tick com o relógio: cada ordem passa pela fase da peça (L11), o chão anda ([`resolve_tick_full`]) e o
/// relógio passa ao Tick seguinte.
///
/// - Preparo do ataque: anda até o Deslocamento de Batalha; na Investida, corre (abaixo). A ordem com passo
///   maior é cortada no teto. Na versão simplificada, o ataque sem Investida anda só no primeiro Tick (o passo
///   de graça, combate.md, "Movimento"; L11), e os outros Ticks do Preparo são recusados
///   ([`MoveRefusal::NotFirstTick`]). Com recarga (a besta), o Preparo não anda nos dois sistemas, nem no primeiro
///   Tick ([`MoveRefusal::Reload`]): para andar, a peça desiste primeiro.
/// - Corrida, e a Investida no Preparo: o Arranque nos 3 primeiros Ticks seguidos correndo e a Corrida depois
///   (L12); a Corrida declarada logo depois de outra já corre na velocidade de Corrida.
/// - Salto: a ordem inteira (o salto é a regra da ordem com `jump`).
/// - Golpe: não anda ([`MoveRefusal::Blow`]), salvo os centímetros pagos para sair da área.
/// - Recuperação, dívida e Recuperação da queda: só os centímetros pagos com ação fora de hora neste Tick.
/// - Livre, e a peça fora do relógio: anda como a ordem pede.
///
/// A ordem recusada fica de fora do Tick, e a peça fica onde está.
pub fn step(
    clock: &mut Clock,
    bodies: &BTreeMap<u32, Body>,
    orders: &BTreeMap<u32, Order>,
    field: Field<'_>,
    paces: &ById<Pace>,
) -> StepOutcome {
    let mut allowed: BTreeMap<u32, Order> = BTreeMap::new();
    let mut refused = ById::new();
    for (id, order) in orders {
        match clock.move_cap(*id, paces.get(*id)) {
            Ok(None) => {
                allowed.insert(*id, order.clone());
            }
            Ok(Some(cap)) => {
                allowed.insert(*id, capped(order, cap));
            }
            Err(why) => {
                refused.insert(*id, why);
            }
        }
    }
    let tick = resolve_tick_full(bodies, &allowed, field);
    clock.advance();
    StepOutcome { tick, refused }
}
