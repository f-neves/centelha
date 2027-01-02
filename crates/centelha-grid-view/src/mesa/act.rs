//! A ação que o Mestre declara por qualquer peça (tarefa 145, F7a): o que cabe na fase dela, a ação do formulário, a
//! prévia no relógio e as frases do registro. A régua, a recusa e a fase são do motor.
//!
//! Três regras do autor, cada uma num lugar só:
//! 1. a lista das armas do livro com a régua pronta vem no bloco de dados da página (`armas`, em `combat_page`); sem ela, o
//!    formulário fica com a Corrida, o Salto e a régua digitada;
//! 2. a peça livre só aparece na lista ([`Table::free`]) e não impede de fechar o Tick (o botão do Tick não a consulta);
//! 3. o golpe não tem alvo na mesa: quem o diz é a frase do painel, na página.

use centelha_grid::board::{Event, EventKind, Intent};
use centelha_grid::clock::{Action, ActionKind, Clock, ClockEvent, OffBeat};
use centelha_grid::door::DoorUse;
use centelha_grid::map::Map;
use centelha_grid::timing::{MOVEMENT_TIMING, TimingPhase};

use super::{Table, fita_columns};
use crate::combat::{self, capital, comma};
use crate::fita::{self, Declaration, Weapon};
use crate::menu::named;

/// Até quantos Ticks adiante a prévia procura o fim da ação.
const HORIZON: u32 = 60;

/// O que o Mestre escolheu na lista de ações.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Choice {
    #[default]
    Nothing,
    Run,
    Jump,
    /// Uma arma do livro, pelo índice na lista da página.
    Weapon(usize),
    /// Um ataque da própria peça, pelo índice na lista dela ([`Table::own_weapons`]).
    Own(usize),
    /// A régua digitada.
    Other,
    /// O item que abre as armas do livro, na lista da criatura.
    Book,
}

impl Choice {
    /// O valor da opção na lista.
    pub fn read(value: &str) -> Self {
        match value {
            "corrida" => Self::Run,
            "salto" => Self::Jump,
            "outra" => Self::Other,
            "livro" => Self::Book,
            n => match n.strip_prefix('p') {
                Some(i) => i.parse().map_or(Self::Nothing, Self::Own),
                None => n.parse().map_or(Self::Nothing, Self::Weapon),
            },
        }
    }

    pub fn value(self) -> String {
        match self {
            Self::Nothing => String::new(),
            Self::Run => "corrida".to_owned(),
            Self::Jump => "salto".to_owned(),
            Self::Other => "outra".to_owned(),
            Self::Book => "livro".to_owned(),
            Self::Weapon(i) => i.to_string(),
            Self::Own(i) => format!("p{i}"),
        }
    }

    pub fn strikes(self) -> bool {
        matches!(self, Self::Weapon(_) | Self::Own(_) | Self::Other)
    }

    /// Um ataque com nome: a Rajada dele tem teto próprio.
    pub fn named(self) -> bool {
        matches!(self, Self::Weapon(_) | Self::Own(_))
    }
}

/// O formulário da ação. A tela guarda um por peça: ela costuma repetir a mesma arma.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Form {
    pub choice: Choice,
    /// A régua digitada: Preparo, Golpes e Recuperação.
    pub typed: (u32, u32, u32),
    /// A arma da régua digitada é a distância.
    pub ranged: bool,
    pub with: Declaration,
    /// O Mestre abriu as armas do livro para esta peça.
    pub book: bool,
}

impl Default for Form {
    fn default() -> Self {
        Self {
            choice: Choice::Nothing,
            typed: (0, 1, 0),
            ranged: false,
            with: Declaration {
                flurry: 1,
                aim: 0,
                charge: false,
            },
            book: false,
        }
    }
}

impl Form {
    /// O formulário que a página mostra agora, com o que só a tela guarda: as armas do livro, uma vez abertas, ficam. O item que
    /// as abre não é uma ação.
    #[must_use]
    pub fn after(self, was: Self) -> Self {
        let opens = self.choice == Choice::Book;
        Self {
            choice: if opens { Choice::Nothing } else { self.choice },
            book: was.book || opens,
            ..self
        }
    }

    /// A ação, com a recusa da régua em texto; nada enquanto não há escolha. `own` são os ataques da peça.
    pub fn action(&self, weapons: &[Weapon], own: &[Weapon]) -> Option<Result<Action, String>> {
        let movement = |kind| {
            Some(Ok(Action {
                timing: MOVEMENT_TIMING,
                kind,
            }))
        };
        let strike = |w: &Weapon, with: Declaration| {
            Some(fita::timing(w, with).map(|t| fita::strike(t, w, with.charge)))
        };
        match self.choice {
            Choice::Nothing | Choice::Book => None,
            // a régua ainda por digitar não é um erro
            Choice::Other if self.typed.0 == 0 => None,
            Choice::Run => movement(ActionKind::Run),
            Choice::Jump => movement(ActionKind::Jump),
            Choice::Weapon(i) => strike(weapons.get(i)?, self.with),
            Choice::Own(i) => strike(own.get(i)?, self.with),
            Choice::Other => strike(
                &Weapon {
                    name: String::new(),
                    line: Ok(self.typed),
                    flurry_cap: 1,
                    ranged: self.ranged,
                    reload: false,
                    effective: None,
                },
                // os golpes já vêm digitados
                Declaration {
                    flurry: 1,
                    ..self.with
                },
            ),
        }
    }

    /// O nome da arma do livro ou do ataque da peça, para o registro desta tela: o evento guarda só a régua.
    pub fn weapon<'a>(&self, weapons: &'a [Weapon], own: &'a [Weapon]) -> Option<&'a str> {
        match self.choice {
            Choice::Weapon(i) => weapons.get(i).map(|w| w.name.as_str()),
            Choice::Own(i) => own.get(i).map(|w| w.name.as_str()),
            _ => None,
        }
    }
}

/// O que o painel mostra para a peça escolhida.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Acting {
    /// A situação dela, em frase.
    pub text: String,
    /// Está livre: dá para declarar.
    pub free: bool,
    /// O motor deixa desistir agora.
    pub can_give_up: bool,
}

/// `3`, `3 e 4`, `3, 4 e 5`.
fn ticks(list: &[u32]) -> String {
    let words: Vec<String> = list.iter().map(u32::to_string).collect();
    match words.split_last() {
        Some((last, rest)) if !rest.is_empty() => format!("{} e {last}", rest.join(", ")),
        _ => words.concat(),
    }
}

/// Os golpes que faltam (ou o Tick da Ação, na porta e na outra ação) e o Tick em que a peça fica livre, com o relógio andando sozinho.
fn course(clock: &Clock, piece: u32) -> String {
    let columns = fita_columns(clock, &[piece], HORIZON);
    let mut blows = Vec::new();
    let mut act = None;
    let mut free = None;
    for c in &columns {
        match c
            .cells
            .first()
            .copied()
            .flatten()
            .map(|c| (c.phase, c.movement, c.door || c.other))
        {
            Some((TimingPhase::Idle, ..)) => {
                free = Some(c.tick);
                break;
            }
            Some((TimingPhase::Blow(_), _, true)) => act = Some(c.tick),
            Some((TimingPhase::Blow(_), None, _)) => blows.push(c.tick),
            _ => {}
        }
    }
    let free = free.map_or_else(
        || "livre só bem mais adiante".to_owned(),
        |t| format!("livre no Tick {t}"),
    );
    // no próprio Tick da Ação, a frase já o diz
    if let Some(t) = act.filter(|&t| t != clock.tick()) {
        return format!("o Tick da Ação é o {t}, {free}");
    }
    match blows.as_slice() {
        [] => free,
        [one] => format!("golpe no Tick {one}, {free}"),
        many => format!("golpes nos Ticks {}, {free}", ticks(many)),
    }
}

impl Table {
    /// As peças livres neste Tick: as que ainda podem declarar. A desmaiada não pode. A ordem é a do número até as peças terem os atributos da
    /// ficha, que a ordem de declaração do livro pede.
    pub fn free(&self) -> Vec<u32> {
        let clock = self.board().clock();
        self.ids()
            .into_iter()
            .filter(|&id| clock.phase(id) == Some(TimingPhase::Idle) && !self.is_faint(id))
            .collect()
    }

    /// A situação da peça no relógio e o que cabe nela.
    pub fn acting(&self, id: u32) -> Acting {
        let clock = self.board().clock();
        let who = self.label(id);
        let phase = clock.phase(id);
        let faint = self.is_faint(id);
        let text = match phase {
            _ if faint => {
                let enter = match phase {
                    None => " Está também fora da luta: para entrar, dê a Iniciativa dela, abaixo.",
                    _ => "",
                };
                format!("{who} está desmaiada: não age até ter Vida 1 ou mais.{enter}")
            }
            None => format!("{who} está fora da luta. Para entrar, dê a Iniciativa dela, abaixo."),
            Some(TimingPhase::OutOfCombat) => match combat::enters_at(self.board(), id) {
                Some(t) => format!("{who} entra na luta no Tick {t}."),
                None => format!("{who} ainda não entrou na luta."),
            },
            Some(TimingPhase::Idle) if self.posture(id).is_empty() => {
                format!("{who} está livre neste Tick.")
            }
            Some(TimingPhase::Idle) => format!("{who} está livre neste Tick, e caída."),
            Some(p) => {
                let what = match clock.action(id).map(|a| a.kind) {
                    Some(ActionKind::Door { what, .. }) if p == TimingPhase::Windup => match what {
                        DoorUse::Open => "abrindo a porta, no Preparo",
                        DoorUse::Close | DoorUse::Slam => "fechando a porta, no Preparo",
                        DoorUse::Pass => "passando pela janela, no Preparo",
                        DoorUse::Lock => "trancando a porta, no Preparo",
                        DoorUse::Unlock => "destrancando a porta, no Preparo",
                        DoorUse::Force => "forçando a fechadura, no Preparo",
                    },
                    Some(ActionKind::Door { what, .. }) if matches!(p, TimingPhase::Blow(_)) => {
                        match what {
                            DoorUse::Open => "abrindo a porta, no Tick da Ação",
                            DoorUse::Close => "fechando a porta, no Tick da Ação",
                            DoorUse::Slam => "fechando a porta depressa, no Tick da Ação",
                            DoorUse::Pass => "passando pela janela, no Tick da Ação",
                            DoorUse::Lock => "trancando a porta, no Tick da Ação",
                            DoorUse::Unlock => "destrancando a porta, no Tick da Ação",
                            DoorUse::Force => "forçando a fechadura",
                        }
                    }
                    Some(ActionKind::Run) => "na Corrida",
                    Some(ActionKind::Jump) => "no Salto",
                    Some(ActionKind::Stand) => match p {
                        TimingPhase::Windup => "se levantando, no Preparo",
                        TimingPhase::Blow(_) => "se levantando, no Tick da Ação",
                        _ => "na Recuperação de se levantar",
                    },
                    Some(ActionKind::Other) => match p {
                        TimingPhase::Windup => "no Preparo de outra ação",
                        TimingPhase::Blow(_) => "em outra ação, no Tick da Ação",
                        _ => "na Recuperação de outra ação",
                    },
                    _ => match p {
                        TimingPhase::Windup => "no Preparo de um ataque",
                        TimingPhase::Blow(_) => "no Golpe",
                        TimingPhase::Recovery => "na Recuperação",
                        TimingPhase::Debt => "pagando Ticks de ação fora de hora",
                        _ => "se recuperando de uma queda",
                    },
                };
                let what = match clock.action(id).map(|a| a.kind) {
                    Some(ActionKind::Door { wall, .. }) => named(self.map(), wall, what),
                    _ => what.to_owned(),
                };
                format!("{who} está {what}: {}.", course(clock, id))
            }
        };
        Acting {
            text,
            free: phase == Some(TimingPhase::Idle) && !faint,
            can_give_up: self.preview(&give_up_intent(id)).is_ok(),
        }
    }

    /// O que acontece se a peça declarar a ação agora: a frase, e o relógio com ela dentro (nada, se o motor a recusa).
    pub fn if_declared(&self, piece: u32, action: Action) -> (String, Option<Clock>) {
        if let Err(why) = self.preview(&declare_intent(piece, action)) {
            return (format!("{}.", capital(&why.to_string())), None);
        }
        // o `validate` já passou pelo mesmo relógio: aqui ele não recusa
        let mut clock = self.board().clock().clone();
        let _ = clock.apply(ClockEvent::Declare { piece, action });
        (
            format!("Se declarar: {}.", course(&clock, piece)),
            Some(clock),
        )
    }
}

pub fn declare_intent(piece: u32, action: Action) -> Intent {
    Intent::Declare { piece, action }
}

pub fn give_up_intent(piece: u32) -> Intent {
    Intent::GiveUp { piece }
}

/// O completar da peça: ela faz já o que tinha por fazer, sem o Tick andar.
pub fn complete_intent(piece: u32) -> Intent {
    Intent::Complete { piece }
}

/// O desfazer só da peça, a última mudança dela.
pub fn undo_one_intent(piece: u32) -> Intent {
    Intent::UndoPiece { piece }
}

/// O refazer só da peça, a última mudança desfeita dela.
pub fn redo_one_intent(piece: u32) -> Intent {
    Intent::RedoPiece { piece }
}

/// A linha da declaração. `weapon` é o nome da arma, que só a tela que declarou sabe.
fn declared(map: &Map, who: &str, action: &Action, weapon: Option<&str>) -> String {
    let t = action.timing;
    match action.kind {
        ActionKind::Run => format!("{who} declarou a Corrida."),
        ActionKind::Jump => format!("{who} declarou o Salto."),
        ActionKind::Stand => format!("{who} começou a se levantar."),
        ActionKind::Other => format!(
            "{who} começou outra ação: Preparo {}, Ação 1, Recuperação {}.",
            t.windup(),
            t.recovery()
        ),
        ActionKind::Door { wall, what } => {
            let what = match what {
                DoorUse::Open => "abrir a porta",
                DoorUse::Close => "fechar a porta",
                DoorUse::Slam => "fechar a porta depressa",
                DoorUse::Pass => "passar pela janela",
                DoorUse::Lock => "trancar a porta",
                DoorUse::Unlock => "destrancar a porta",
                DoorUse::Force => "forçar a fechadura da porta",
            };
            format!("{who} começou a {}.", named(map, wall, what))
        }
        ActionKind::Strike { charge, .. } => format!(
            "{who} declarou {}{}: Preparo {}, Golpe {}, Recuperação {}.",
            weapon.map_or_else(|| "um ataque".to_owned(), |w| format!("um ataque com {w}")),
            if charge { ", em Investida" } else { "" },
            t.windup(),
            t.blows(),
            t.recovery()
        ),
    }
}

impl Table {
    /// O que um evento do relógio fez, em frase.
    pub(super) fn clock_line(&self, e: &ClockEvent) -> String {
        let many = |n: u32| {
            if n == 1 {
                "1 Tick".to_owned()
            } else {
                format!("{n} Ticks")
            }
        };
        let meters = |cm: i32| comma(i64::from(cm), 100, 2);
        let (ClockEvent::Declare { piece, .. }
        | ClockEvent::GiveUp { piece }
        | ClockEvent::OffBeat { piece, .. }
        | ClockEvent::Delay { piece, .. }
        | ClockEvent::Dropped { piece }
        | ClockEvent::NoTarget { piece }
        | ClockEvent::Fall { piece, .. }) = e;
        let who = self.who(*piece);
        match e {
            ClockEvent::Declare { action, .. } => declared(self.map(), &who, action, None),
            ClockEvent::GiveUp { .. } => format!("{who} desistiu da ação."),
            ClockEvent::OffBeat { what, .. } => match what {
                OffBeat::Move { cm } => format!("{who} andou {} m fora de hora.", meters(*cm)),
                OffBeat::AreaDodge { cm } => {
                    format!(
                        "{who} saiu de uma área fora de hora, andando {} m.",
                        meters(*cm)
                    )
                }
                OffBeat::Other { ticks } => {
                    format!("{who} pagou {} por uma ação fora de hora.", many(*ticks))
                }
            },
            ClockEvent::Delay { ticks, .. } => {
                format!("a ação {} atrasou {}.", self.of(*piece), many(*ticks))
            }
            ClockEvent::Dropped { .. } => format!("{who} perdeu a ação no Preparo."),
            ClockEvent::NoTarget { .. } => format!("{who} ficou sem alvo no Golpe."),
            ClockEvent::Fall { rest: 0, .. } => {
                format!("{who} caiu, sem Recuperação por essa queda.")
            }
            // os Ticks que valem, que podem ser os que faltavam de outra queda
            ClockEvent::Fall { rest, .. } => {
                format!("{who} caiu, e fica {} em Recuperação.", many(*rest))
            }
        }
    }
}

/// A declaração que esta tela mandou com um ataque de nome conhecido: o evento só guarda a régua, e o nome fica aqui.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sent {
    pub piece: u32,
    pub action: Action,
    pub weapon: String,
    /// O ataque da própria peça, pelo índice; nada, com arma do livro.
    pub own: Option<usize>,
}

/// A linha da declaração que esta tela mandou, com o nome da arma. Nada para os outros eventos, e nem para a declaração de
/// outra peça ou de outra ação, que outra tela pode ter feito antes.
pub fn declared_line(t: &Table, e: &Event, sent: &Sent) -> Option<String> {
    match &e.kind {
        EventKind::Clock(ClockEvent::Declare { piece, action })
            if *piece == sent.piece && *action == sent.action =>
        {
            let who = capital(&t.who(*piece));
            Some(declared(t.map(), &who, action, Some(&sent.weapon)))
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::{event_line, log_through, map, uid};
    use super::super::*;
    use super::*;
    use centelha_grid::timing::Timing;

    /// O passo 14 da partida: as peças 1 e 3 entram no Tick 1, a 2, no Tick 2, e as outras estão fora da luta.
    fn fight() -> Table {
        Table::open(&map(), Mode::Pgr, &log_through(14)).unwrap()
    }

    fn weapons() -> Vec<Weapon> {
        let one = |name: &str, line, flurry_cap, ranged| Weapon {
            name: name.to_owned(),
            line: Ok(line),
            flurry_cap,
            ranged,
            reload: false,
            effective: None,
        };
        vec![
            one("Adaga", (2, 1, 1), 3, false),
            one("Arco", (4, 1, 1), 1, true),
        ]
    }

    fn plan(f: &Form) -> Result<Action, String> {
        f.action(&weapons(), &[]).unwrap()
    }

    fn with(choice: Choice) -> Form {
        Form {
            choice,
            ..Form::default()
        }
    }

    fn send(t: &mut Table, intent: &Intent) -> Vec<Event> {
        let events = t.preview(intent).unwrap();
        t.take_fresh(events).unwrap()
    }

    /// As intenções saem byte a byte como as das fixtures do motor.
    #[test]
    fn the_gestures_are_the_intents_of_the_engine() {
        let read = |n: &str| {
            std::fs::read_to_string(format!(
                "{}/../centelha-grid/tests/fixtures/mesa/intencoes/{n}.json",
                env!("CARGO_MANIFEST_DIR")
            ))
            .unwrap()
        };
        let f = Form {
            typed: (2, 1, 2),
            ..with(Choice::Other)
        };
        let i = declare_intent(1, plan(&f).unwrap());
        assert_eq!(intent_text(&i).unwrap(), read("declarar").trim());
        assert_eq!(
            intent_text(&give_up_intent(1)).unwrap(),
            read("desistir").trim()
        );
    }

    #[test]
    fn the_choice_goes_to_the_list_and_back() {
        for c in [
            Choice::Nothing,
            Choice::Run,
            Choice::Jump,
            Choice::Other,
            Choice::Book,
            Choice::Weapon(0),
            Choice::Weapon(41),
            Choice::Own(0),
            Choice::Own(12),
        ] {
            assert_eq!(Choice::read(&c.value()), c);
        }
        assert_eq!(Choice::read("-1"), Choice::Nothing);
        assert_eq!(Choice::read("p"), Choice::Nothing);
        assert!(with(Choice::Nothing).action(&weapons(), &[]).is_none());
        assert!(with(Choice::Weapon(9)).action(&weapons(), &[]).is_none());
    }

    #[test]
    fn the_form_makes_the_line_of_the_book() {
        let line = |a: Action| (a.timing.windup(), a.timing.blows(), a.timing.recovery());
        let mut f = with(Choice::Weapon(0));
        assert_eq!(line(plan(&f).unwrap()), (2, 1, 1));
        assert_eq!(f.weapon(&weapons(), &[]), Some("Adaga"));
        // a Rajada e o Mirar são contas do motor
        f.with.flurry = 3;
        f.with.aim = 2;
        let t = Timing::new(2, 1, 1)
            .unwrap()
            .flurry(3, 3)
            .unwrap()
            .aim(2)
            .unwrap();
        assert_eq!(plan(&f).unwrap().timing, t);
        f.with.flurry = 4;
        assert!(plan(&f).is_err(), "passou do teto da arma");
        // a digitada traz os golpes nela: a Rajada que ficou no campo da outra arma não conta
        f.choice = Choice::Other;
        f.typed = (3, 2, 2);
        f.with.aim = 0;
        assert_eq!(line(plan(&f).unwrap()), (3, 2, 2));
        assert_eq!(f.weapon(&weapons(), &[]), None);
        f.typed = (0, 1, 0);
        assert!(
            f.action(&weapons(), &[]).is_none(),
            "o Preparo ainda por digitar"
        );
        f.typed = (1, 0, 0);
        assert!(plan(&f).is_err(), "sem Golpe");
        assert_eq!(plan(&with(Choice::Run)).unwrap().kind, ActionKind::Run);
        assert_eq!(plan(&with(Choice::Jump)).unwrap().kind, ActionKind::Jump);
    }

    #[test]
    fn the_panel_says_where_the_piece_is_and_what_fits() {
        let mut t = fight();
        let see = |t: &Table, id| {
            let a = t.acting(id);
            (a.text, a.free, a.can_give_up)
        };
        assert_eq!(t.free(), vec![1, 3]);
        assert_eq!(
            see(&t, 1),
            ("Peça 1 está livre neste Tick.".to_owned(), true, false)
        );
        assert_eq!(
            see(&t, 2),
            ("Peça 2 entra na luta no Tick 2.".to_owned(), false, false)
        );
        let before = Table::open(&map(), Mode::Pgr, &log_through(4)).unwrap();
        assert_eq!(
            see(&before, 1),
            (
                "Peça 1 está fora da luta. Para entrar, dê a Iniciativa dela, abaixo.".to_owned(),
                false,
                false
            )
        );
        assert_eq!(before.free(), Vec::<u32>::new());

        // a adaga: Preparo 1 e 2, Golpe 3, Recuperação 4, livre no 5
        let dagger = plan(&with(Choice::Weapon(0))).unwrap();
        let (text, clock) = t.if_declared(1, dagger);
        assert_eq!(text, "Se declarar: golpe no Tick 3, livre no Tick 5.");
        let ahead = fita_columns(&clock.unwrap(), &[1], 5);
        assert_eq!(t.free(), vec![1, 3], "a prévia não muda nada");
        send(&mut t, &declare_intent(1, dagger));
        // e o que se viu é o que acontece
        assert_eq!(fita_columns(t.board().clock(), &[1], 5), ahead);
        assert_eq!(t.free(), vec![3]);
        assert_eq!(
            see(&t, 1),
            (
                "Peça 1 está no Preparo de um ataque: golpe no Tick 3, livre no Tick 5.".to_owned(),
                false,
                true
            )
        );
        let (why, none) = t.if_declared(1, dagger);
        assert!(
            none.is_none() && why.starts_with("Só quem está livre declara"),
            "{why}"
        );
        send(&mut t, &close_tick_intent());
        send(&mut t, &close_tick_intent());
        assert_eq!(
            see(&t, 1),
            (
                "Peça 1 está no Golpe: golpe no Tick 3, livre no Tick 5.".to_owned(),
                false,
                false
            )
        );
        send(&mut t, &close_tick_intent());
        assert_eq!(
            see(&t, 1),
            (
                "Peça 1 está na Recuperação: livre no Tick 5.".to_owned(),
                false,
                false
            )
        );
    }

    /// Quem faz a outra ação: nem o painel nem a fita a chamam de ataque ou de Golpe.
    #[test]
    fn the_other_action_is_not_a_strike() {
        let mut t = fight();
        let action = Action {
            timing: Timing::new(2, 1, 1).unwrap(),
            kind: ActionKind::Other,
        };
        let line = t.clock_line(&ClockEvent::Declare { piece: 1, action });
        assert_eq!(
            line,
            "a peça 1 começou outra ação: Preparo 2, Ação 1, Recuperação 1."
        );
        send(&mut t, &declare_intent(1, action));
        let mut said = Vec::new();
        for _ in 0..4 {
            let cell = fita_columns(t.board().clock(), &[1], 1)[0].cells[0].unwrap();
            said.push((t.acting(1).text, cell.letter(), cell.name()));
            assert!(combat::on_blow(t.board()).is_empty());
            send(&mut t, &close_tick_intent());
        }
        let want = [
            (
                "no Preparo de outra ação: o Tick da Ação é o 3, livre no Tick 5",
                "P",
                "Preparo",
            ),
            (
                "no Preparo de outra ação: o Tick da Ação é o 3, livre no Tick 5",
                "P",
                "Preparo",
            ),
            (
                "em outra ação, no Tick da Ação: livre no Tick 5",
                "T",
                "Tick da Ação",
            ),
            (
                "na Recuperação de outra ação: livre no Tick 5",
                "R",
                "Recuperação",
            ),
        ];
        assert_eq!(
            said,
            want.map(|(w, l, n)| (format!("Peça 1 está {w}."), l, n))
        );
        assert!(t.acting(1).free);
    }

    /// Quem está na porta: o painel diz o gesto e o Tick da Ação, e a fita não o chama de Golpe. A Defesa é a mesma do
    /// ataque.
    #[test]
    fn at_the_door_the_table_says_the_gesture() {
        for (what, words, ticks) in [
            (DoorUse::Open, "abrindo a porta", 2),
            (DoorUse::Close, "fechando a porta", 2),
            (DoorUse::Slam, "fechando a porta depressa", 1),
        ] {
            let mut t = fight();
            let action = Action {
                timing: what.timing(),
                kind: ActionKind::Door { wall: 1, what },
            };
            let kind = EventKind::Clock(ClockEvent::Declare { piece: 1, action });
            t.take(&[Event {
                v: 1,
                seq: t.seq() + 1,
                kind,
            }])
            .unwrap();
            let cells = |t: &Table| {
                let columns = fita_columns(t.board().clock(), &[1], 3);
                let cell = |c: &fita::Column| {
                    let c = c.cells[0].unwrap();
                    (c.letter(), c.name(), c.guard, c.class())
                };
                columns.iter().map(cell).collect::<Vec<_>>()
            };
            let windup = ("P", "Preparo, na porta ou janela", -2, "fita-preparo");
            let act = ("T", "Tick da Ação, na porta ou janela", -4, "fita-golpe");
            let idle = ("", "livre", 0, "fita-livre");
            if ticks == 2 {
                assert_eq!(cells(&t), [windup, act, idle]);
                let text = format!(
                    "Peça 1 está {words}, no Preparo: o Tick da Ação é o 2, livre no Tick 3."
                );
                let now = t.acting(1);
                assert_eq!((now.text, now.free, now.can_give_up), (text, false, true));
                send(&mut t, &close_tick_intent());
            }
            assert_eq!(cells(&t)[..2], [act, idle]);
            let text = format!(
                "Peça 1 está {words}, no Tick da Ação: livre no Tick {}.",
                ticks + 1
            );
            let now = t.acting(1);
            assert_eq!((now.text, now.free, now.can_give_up), (text, false, false));
        }
    }

    /// Na janela, o painel e o registro dizem o nome dela.
    #[test]
    fn at_the_window_the_table_says_its_name() {
        let mut t = fight();
        let to = Point::new(435, 850).unwrap();
        send(&mut t, &Intent::Reposition { piece: 1, to });
        let what = DoorUse::Open;
        let action = Action {
            timing: what.timing(),
            kind: ActionKind::Door { wall: 4, what },
        };
        let declare = ClockEvent::Declare { piece: 1, action };
        assert_eq!(t.clock_line(&declare), "a peça 1 começou a abrir a janela.");
        t.take(&[Event {
            v: 1,
            seq: t.seq() + 1,
            kind: EventKind::Clock(declare),
        }])
        .unwrap();
        assert!(
            t.acting(1)
                .text
                .contains("está abrindo a janela, no Preparo")
        );
    }

    #[test]
    fn who_gives_up_is_free_and_does_not_attack_in_the_same_tick() {
        let mut t = fight();
        let dagger = plan(&with(Choice::Weapon(0))).unwrap();
        send(&mut t, &declare_intent(1, dagger));
        send(&mut t, &give_up_intent(1));
        assert_eq!(t.free(), vec![1, 3]);
        assert_eq!(
            t.if_declared(1, dagger).0,
            "Quem desistiu não ataca no mesmo Tick."
        );
        let run = plan(&with(Choice::Run)).unwrap();
        assert_eq!(t.if_declared(1, run).0, "Se declarar: livre no Tick 4.");
        send(&mut t, &declare_intent(1, run));
        assert!(t.acting(1).text.contains("está na Corrida") && t.acting(1).can_give_up);
        let jump = plan(&with(Choice::Jump)).unwrap();
        send(&mut t, &declare_intent(3, jump));
        assert!(t.acting(3).text.contains("está no Salto") && !t.acting(3).can_give_up);
    }

    #[test]
    fn a_flurry_names_each_blow() {
        let mut f = with(Choice::Weapon(0));
        f.with.flurry = 3;
        let (text, _) = fight().if_declared(1, plan(&f).unwrap());
        assert_eq!(
            text,
            "Se declarar: golpes nos Ticks 3, 4 e 5, livre no Tick 9."
        );
        assert_eq!(
            (ticks(&[]), ticks(&[2]), ticks(&[2, 3])),
            (String::new(), "2".into(), "2 e 3".into())
        );
    }

    #[test]
    fn the_log_tells_each_clock_event() {
        let mut t = fight();
        let mut f = with(Choice::Weapon(0));
        f.with.charge = true;
        let e = send(&mut t, &declare_intent(1, plan(&f).unwrap())).remove(0);
        assert_eq!(
            t.line(e.seq).0,
            "A peça 1 declarou um ataque, em Investida: Preparo 2, Golpe 1, Recuperação 1."
        );
        let sent = Sent {
            piece: 1,
            action: plan(&f).unwrap(),
            weapon: "Adaga".to_owned(),
            own: None,
        };
        // a de outra peça, ou com outra régua, não leva o nome desta
        let other = Sent {
            piece: 3,
            ..sent.clone()
        };
        assert_eq!(declared_line(&t, &e, &other), None);
        let run = Sent {
            action: plan(&with(Choice::Run)).unwrap(),
            ..sent.clone()
        };
        assert_eq!(declared_line(&t, &e, &run), None);
        assert_eq!(
            declared_line(&t, &e, &sent).unwrap(),
            "A peça 1 declarou um ataque com Adaga, em Investida: Preparo 2, Golpe 1, Recuperação 1."
        );
        let e = send(&mut t, &give_up_intent(1)).remove(0);
        assert_eq!(declared_line(&t, &e, &sent), None);
        assert_eq!(t.line(e.seq).0, "A peça 1 desistiu da ação.");
        for (e, want) in [
            (
                ClockEvent::OffBeat {
                    piece: 2,
                    what: OffBeat::Move { cm: 150 },
                },
                "A peça 2 andou 1,50 m fora de hora.",
            ),
            (
                ClockEvent::OffBeat {
                    piece: 2,
                    what: OffBeat::AreaDodge { cm: 90 },
                },
                "A peça 2 saiu de uma área fora de hora, andando 0,90 m.",
            ),
            (
                ClockEvent::OffBeat {
                    piece: 2,
                    what: OffBeat::Other { ticks: 1 },
                },
                "A peça 2 pagou 1 Tick por uma ação fora de hora.",
            ),
            (
                ClockEvent::Delay { piece: 2, ticks: 3 },
                "A ação da peça 2 atrasou 3 Ticks.",
            ),
            (
                ClockEvent::Dropped { piece: 2 },
                "A peça 2 perdeu a ação no Preparo.",
            ),
            (
                ClockEvent::NoTarget { piece: 2 },
                "A peça 2 ficou sem alvo no Golpe.",
            ),
            (
                ClockEvent::Fall { piece: 2, rest: 2 },
                "A peça 2 caiu, e fica 2 Ticks em Recuperação.",
            ),
            (
                ClockEvent::Fall { piece: 2, rest: 0 },
                "A peça 2 caiu, sem Recuperação por essa queda.",
            ),
        ] {
            assert_eq!(event_line(&EventKind::Clock(e)), want);
        }
    }

    /// O servidor de mentira roda a mesma chamada da função: o que a tela prevê é o que ele grava.
    #[test]
    fn the_server_records_what_the_screen_foresaw() {
        let mut t = fight();
        let f = FakeServer::new(&map(), Mode::Pgr, &log_through(14)).unwrap();
        let dagger = plan(&with(Choice::Weapon(0))).unwrap();
        for (n, i) in [declare_intent(3, dagger), give_up_intent(3)]
            .iter()
            .enumerate()
        {
            let text = intent_text(i).unwrap();
            let Ok(Reply::Events { events, hash, .. }) = read_reply(&f.answer(&text, &uid(n)))
            else {
                panic!("recusado");
            };
            t.take_fresh(events).unwrap();
            assert_eq!(t.hash_text(), hash);
        }
    }
}
