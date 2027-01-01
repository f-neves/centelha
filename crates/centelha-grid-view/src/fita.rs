//! A fita do tempo ligada ao motor (tarefa G016, variação A do ensaio G006): uma linha por peça, os Ticks na
//! horizontal. A tela não conta fase nem Defesa: tudo sai do relógio do motor (`centelha_grid::clock`).
//!
//! - Os Ticks que já passaram ficam guardados como o relógio os mostrou, antes de cada `step`.
//! - O Tick de agora e os que vêm saem de uma cópia do relógio que anda sozinha, sem peças nem ordens
//!   (`step` com o chão vazio): a fase e a Defesa de cada Tick futuro são as que o motor dará se nada mudar.
//! - Declarar passa pela régua do livro (as linhas que o gerador tirou do catálogo, com a recusa `NoBookLine`
//!   já em texto), pela Rajada e pelo Mirar do `Timing`, e pelo `apply` do relógio. Toda recusa volta em texto.
//! - A entrada na luta pela Iniciativa (G019) é a do motor (`entry` e `Clock::join_at`), e o contrapé de cada Tick
//!   e a ordem de declaração também (`Clock::off_balance` e `Clock::declaration_order`): a tela não faz conta.

use std::collections::BTreeMap;

use centelha_data::{SheetRules, Weapon as CatalogWeapon};
use centelha_engine::sheet::{extra_lines, other_use, sheet_time_class};
use centelha_engine::ticks::{BookLine, TickError, flurry_cap_ticks, weapon_line, whole};
use centelha_engine::timeline::{TimeClass, weapon_class};
use centelha_grid::clock::{
    Action, ActionKind, ById, Clock, ClockEvent, DeclareKey, Mode, MoveRefusal, OffBeat, Pace,
    StepOutcome, Stride, entry, step,
};
use centelha_grid::tick::{Body, Field, Order};
use centelha_grid::timing::{MOVEMENT_TIMING, Timing, TimingPhase};

/// Quantos Ticks passados a fita mostra antes do de agora.
pub const PAST: u32 = 2;

/// Quantos Ticks a fita mostra ao todo.
pub const WIDTH: u32 = 16;

/// Uma arma do catálogo para declarar: a linha do livro em Ticks inteiros (o gerador a tira pelo
/// `centelha_engine::ticks::weapon_line`), ou o motivo da recusa.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Weapon {
    /// O nome, como o catálogo traz.
    pub name: String,
    /// Preparo, Golpe e Recuperação; `Err` com o motivo se a arma não tem linha no livro.
    pub line: Result<(u32, u32, u32), String>,
    /// O teto da Rajada da classe da arma (`combate.rajada.teto`); 1 sem Rajada.
    pub flurry_cap: u32,
    /// Arma a distância (tiro ou arremesso, do `BookLine::ranged`): não investe.
    pub ranged: bool,
    /// Arma com recarga (a besta, do `BookLine::reload`): o Preparo não anda (L10).
    pub reload: bool,
    /// A Efetiva da arma a distância, em cm, quando o livro a diz.
    pub effective: Option<i32>,
}

/// A ação de teste, a primeira da lista: uma linha curta inventada (Preparo 3, Golpe 1, Recuperação 2) com
/// Rajada até 3, para ver a fita andar sem depender do catálogo.
pub fn test_action() -> Weapon {
    Weapon {
        name: "Ação de teste".into(),
        line: Ok((3, 1, 2)),
        flurry_cap: 3,
        ranged: false,
        reload: false,
        effective: None,
    }
}

/// O rótulo da ação na lista: o nome e a linha do livro, ou o motivo de não ter linha.
pub fn action_label(w: &Weapon) -> String {
    match &w.line {
        Ok((p, g, r)) => format!("{} (P {p}, G {g}, R {r})", w.name),
        Err(why) => format!("{} ({why})", w.name),
    }
}

/// As armas do catálogo com a linha do livro, para o bloco de dados da página (o gerador chama; o pacote não).
/// A linha sai do `weapon_line` do motor de regras, a mesma da ficha, e o teto da Rajada do
/// `flurry_cap_ticks` pela classe do catálogo. A arma sem linha fica na lista com o motivo da recusa.
///
/// Logo depois da arma vêm as outras linhas dela: o outro uso ("Adaga (no arremesso)", "Azagaia (na mão)") e a do item
/// extra ("Azagaia com atlatl"; `extras` é o `armas-extras.json`).
pub fn catalog(
    rules: &SheetRules,
    weapons: &[CatalogWeapon],
    extras: &serde_json::Value,
) -> Vec<Weapon> {
    let entry =
        |name: String, book: Result<BookLine, TickError>, class: TimeClass, meters: Option<f64>| {
            let (ranged, reload) = book
                .as_ref()
                .map_or((false, false), |l| (l.ranged, l.reload));
            Weapon {
                name,
                line: book
                    .map(|l| (l.windup, l.blow, l.recovery))
                    .map_err(|e| e.to_string()),
                flurry_cap: flurry_cap_ticks(rules, class).unwrap_or(1).max(1),
                ranged,
                reload,
                effective: meters
                    .filter(|_| ranged)
                    .map(|m| libm::round(m * 100.0) as i32),
            }
        };
    let mut list = Vec::new();
    for w in weapons.iter().filter(|w| w.stats.is_some()) {
        let ticks = w.stats.as_ref().and_then(|s| s.ticks);
        let far = w.stats.as_ref().and_then(|s| s.effective);
        let item = serde_json::json!({ "id": w.id, "nome": w.name, "ticks": ticks });
        let class = weapon_class(weapons, Some(&w.id));
        let book = weapon_line(rules, weapons, &item);
        list.push(entry(w.name.clone(), book, class, far));
        if let Some((other, said)) = other_use(rules, &item) {
            let class = sheet_time_class(weapons, &other);
            let how = if class == TimeClass::Thrown {
                "no arremesso"
            } else {
                "na mão"
            };
            let book = weapon_line(rules, weapons, &other);
            list.push(entry(
                format!("{} ({how})", w.name),
                book,
                class,
                said.effective,
            ));
        }
        for e in extra_lines(rules, extras, &item) {
            let book = book.and_then(|l| {
                Ok(BookLine {
                    speed: whole("velocidade", e.cycle)?,
                    windup: whole("preparo", e.windup)?,
                    blow: whole("golpe", e.blows)?,
                    recovery: whole("recuperacao", e.recovery)?,
                    ..l
                })
            });
            let name = format!("{} com {}", w.name, e.name.to_lowercase());
            // o item extra não muda a Efetiva
            list.push(entry(name, book, class, far));
        }
    }
    list
}

/// O que a peça declara com a arma: a Rajada (`flurry` golpes, 1 sem Rajada), o Mirar (`aim` Ticks de 1 a 3, 0 sem
/// Mirar; combate.md, "Mirar": vale para todo ataque) e a Investida (`charge`: o Preparo se gasta correndo; só
/// corpo a corpo, o motor recusa a arma a distância).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Declaration {
    pub flurry: u32,
    pub aim: u32,
    pub charge: bool,
}

/// A ação de ataque da arma `w` com a régua dada: a distância e a recarga vêm da arma. Num lugar só: a forma do
/// `Action` muda com o motor.
pub fn strike(timing: Timing, w: &Weapon, charge: bool) -> Action {
    Action {
        timing,
        kind: ActionKind::Strike {
            charge,
            jumping: false,
            off_hand_guard: false,
            dual: false,
            ranged: w.ranged,
            reload: w.reload,
        },
    }
}

/// A régua da declaração, ou o motivo da recusa (do livro ou da régua do motor).
pub fn timing(w: &Weapon, d: Declaration) -> Result<Timing, String> {
    let (windup, blows, recovery) = w.line.clone()?;
    let mut t = Timing::new(windup, blows, recovery).map_err(|e| e.to_string())?;
    if d.flurry > 1 {
        t = t
            .flurry(d.flurry, w.flurry_cap)
            .map_err(|e| e.to_string())?;
    }
    if d.aim > 0 {
        t = t.aim(d.aim).map_err(|e| e.to_string())?;
    }
    Ok(t)
}

/// Um evento da mesa na peça, entre um Tick e outro (G017). Na tela são de teste: na mesa de verdade eles chegam
/// da rede. Cada um vira um `ClockEvent`, e o relógio decide se aceita.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TableEvent {
    /// Ação fora de hora: andar `cm` (1 Tick por metro começado).
    OffBeatMove { cm: i32 },
    /// Ação fora de hora: sair de uma área andando `cm`.
    AreaDodge { cm: i32 },
    /// Ação fora de hora: outra, com o preço em Ticks.
    OffBeatOther { ticks: u32 },
    /// O espelho: a ação atrasa `ticks`.
    Delay { ticks: u32 },
    /// O limiar: a ação cai.
    Dropped,
    /// Desistir da ação.
    GiveUp,
    /// Sem alvo no Tick do Golpe.
    NoTarget,
    /// A queda, com os Ticks de Recuperação.
    Fall { rest: u32 },
}

impl TableEvent {
    fn clock(self, piece: u32) -> ClockEvent {
        match self {
            Self::OffBeatMove { cm } => ClockEvent::OffBeat {
                piece,
                what: OffBeat::Move { cm },
            },
            Self::AreaDodge { cm } => ClockEvent::OffBeat {
                piece,
                what: OffBeat::AreaDodge { cm },
            },
            Self::OffBeatOther { ticks } => ClockEvent::OffBeat {
                piece,
                what: OffBeat::Other { ticks },
            },
            Self::Delay { ticks } => ClockEvent::Delay { piece, ticks },
            Self::Dropped => ClockEvent::Dropped { piece },
            Self::GiveUp => ClockEvent::GiveUp { piece },
            Self::NoTarget => ClockEvent::NoTarget { piece },
            Self::Fall { rest } => ClockEvent::Fall { piece, rest },
        }
    }

    /// O nome do evento na tela.
    pub fn name(self) -> &'static str {
        match self {
            Self::OffBeatMove { .. } => "a ação fora de hora (mover)",
            Self::AreaDodge { .. } => "a ação fora de hora (desvio de área)",
            Self::OffBeatOther { .. } => "a ação fora de hora (outra)",
            Self::Delay { .. } => "o espelho",
            Self::Dropped => "o limiar (a ação caiu)",
            Self::GiveUp => "a desistência",
            Self::NoTarget => "o sem alvo",
            Self::Fall { .. } => "a queda",
        }
    }
}

/// A ação de movimento que se declara pela fita (G017): a Corrida e o Salto, com a régua do motor
/// (`MOVEMENT_TIMING`, a Velocidade 3 do livro).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Movement {
    Run,
    Jump,
}

impl Movement {
    /// O nome com o artigo, para o aviso.
    pub fn name(self) -> &'static str {
        match self {
            Self::Run => "a Corrida",
            Self::Jump => "o Salto",
        }
    }
}

/// Uma célula da fita: a fase do motor, a Defesa que ela cobra, o passo de quem corre (o `stride` do relógio:
/// Arranque ou Corrida), se a ação em curso é a Corrida ou o Salto, e se é a de uma porta. `None` para a peça fora do
/// relógio.
///
/// O contrapé (G019) vem do `Clock::off_balance`: `off_balance` é o do Tick da célula, e `action_off_balance` o
/// que vale para a ação em curso, o do Tick em que ela foi declarada (nos dois sistemas).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Cell {
    pub phase: TimingPhase,
    pub guard: i32,
    pub stride: Option<Stride>,
    pub movement: Option<Movement>,
    /// A ação em curso é abrir ou fechar uma porta.
    pub door: bool,
    /// Essa abertura é uma janela, por onde ela passa.
    pub window: bool,
    /// A ação em curso é a que o Mestre aceitou com um preço (`ActionKind::Other`), ou a de se levantar.
    pub other: bool,
    /// A peça está desmaiada: no Tick em que estaria livre, ela não age.
    pub faint: bool,
    pub off_balance: u32,
    pub action_off_balance: Option<u32>,
}

impl Cell {
    /// O Tick da Ação de quem não ataca: na porta e na outra ação.
    fn acts(self) -> bool {
        (self.door || self.other) && matches!(self.phase, TimingPhase::Blow(_))
    }

    /// O Tick em que ela estaria livre, se não estivesse desmaiada.
    fn is_out(self) -> bool {
        self.faint && self.phase == TimingPhase::Idle
    }

    /// A letra da célula: a da fase, ou A (Arranque), C (Corrida) e S (Salto) na ação de movimento, e T (Tick da Ação)
    /// na porta e na outra ação.
    pub fn letter(self) -> &'static str {
        match (self.movement, self.stride) {
            (Some(Movement::Run), Some(Stride::Dash)) => "A",
            (Some(Movement::Run), _) => "C",
            (Some(Movement::Jump), _) => "S",
            _ if self.acts() => "T",
            _ if self.is_out() => "×",
            _ => phase_letter(self.phase),
        }
    }

    /// O nome na célula: o da fase, o da ação de movimento, e o passo de quem investe no Preparo.
    pub fn name(self) -> &'static str {
        match (self.movement, self.stride) {
            (Some(Movement::Run), Some(Stride::Dash)) => "Arranque",
            (Some(Movement::Run), _) => "Corrida",
            (Some(Movement::Jump), _) => "Salto",
            (None, Some(Stride::Dash)) => "Preparo correndo, no Arranque",
            (None, Some(Stride::Run)) => "Preparo correndo, na Corrida",
            (None, None) if self.acts() && self.window => "Tick da Ação, na janela",
            (None, None) if self.acts() && self.door => "Tick da Ação, na porta ou janela",
            (None, None) if self.acts() => "Tick da Ação",
            (None, None) if self.is_out() => "desmaiada",
            (None, None) if self.window && self.phase == TimingPhase::Windup => {
                "Preparo, na janela"
            }
            (None, None) if self.door && self.phase == TimingPhase::Windup => {
                "Preparo, na porta ou janela"
            }
            (None, None) => phase_name(self.phase),
        }
    }

    /// A classe CSS da célula.
    pub fn class(self) -> &'static str {
        match (self.movement, self.stride) {
            (Some(Movement::Run), Some(Stride::Dash)) => "fita-arranque",
            (Some(Movement::Run), _) => "fita-corrida",
            (Some(Movement::Jump), _) => "fita-salto",
            _ if self.is_out() => "fita-fora",
            _ => phase_class(self.phase),
        }
    }
}

/// Uma coluna da fita: o Tick e uma célula por peça (pelo índice na cena).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Column {
    pub tick: u32,
    pub cells: Vec<Option<Cell>>,
}

/// O nome da fase na tela (a fase tem texto, além da cor).
pub fn phase_name(p: TimingPhase) -> &'static str {
    match p {
        TimingPhase::Windup => "Preparo",
        TimingPhase::Blow(_) => "Golpe",
        TimingPhase::Recovery => "Recuperação",
        TimingPhase::Debt => "Dívida",
        TimingPhase::FallRest => "Recuperação da queda",
        TimingPhase::Idle => "livre",
        TimingPhase::OutOfCombat => "fora da luta",
    }
}

/// A letra da célula: P, G, R, D, Q, F (fora da luta) ou nada (livre).
pub fn phase_letter(p: TimingPhase) -> &'static str {
    match p {
        TimingPhase::Windup => "P",
        TimingPhase::Blow(_) => "G",
        TimingPhase::Recovery => "R",
        TimingPhase::Debt => "D",
        TimingPhase::FallRest => "Q",
        TimingPhase::OutOfCombat => "F",
        TimingPhase::Idle => "",
    }
}

/// A classe CSS da célula (as do ensaio G006).
pub fn phase_class(p: TimingPhase) -> &'static str {
    match p {
        TimingPhase::Windup => "fita-preparo",
        TimingPhase::Blow(_) => "fita-golpe",
        TimingPhase::Recovery => "fita-recuperacao",
        TimingPhase::Debt => "fita-divida",
        TimingPhase::FallRest => "fita-queda",
        TimingPhase::Idle => "fita-livre",
        // antes da entrada na luta (L13), com cor própria
        TimingPhase::OutOfCombat => "fita-entrada",
    }
}

/// O nome do sistema de tempo.
pub fn mode_name(m: Mode) -> &'static str {
    match m {
        Mode::Pgr => "P/G/R",
        Mode::Simplified => "simplificada",
    }
}

/// A fita: o relógio do motor e os Ticks que já passaram. O Tick em que cada peça declarou a ação em curso vem
/// do próprio relógio (`Clock::declared_at`).
#[derive(Debug, Clone)]
pub struct Fita {
    clock: Clock,
    pieces: usize,
    history: Vec<Column>,
}

impl Fita {
    /// O relógio no Tick 1, com as `pieces` peças da cena na luta, livres.
    pub fn new(mode: Mode, pieces: usize) -> Self {
        Self::entering(mode, pieces, 1, &[])
    }

    /// O relógio no Tick 1 com a entrada na luta pela Iniciativa (G019): as peças com Iniciativa
    /// (`(peça, iniciativa)`) entram pelo `entry(base, ...)` do motor e o `Clock::join_at`, fora da luta até o
    /// Tick delas; as outras já estão na luta, livres (como quem surpreende, com o `base` acima de 1).
    pub fn entering(mode: Mode, pieces: usize, base: u32, initiatives: &[(usize, i32)]) -> Self {
        let rolls: Vec<(u32, i32)> = initiatives
            .iter()
            .filter(|(p, _)| *p < pieces)
            .filter_map(|&(p, i)| Some((u32::try_from(p).ok()?, i)))
            .collect();
        let entries = entry(base, &rolls);
        let mut clock = Clock::new(mode);
        for i in 0..pieces {
            if let Ok(id) = u32::try_from(i) {
                match entries.get(id) {
                    Some(&e) => clock.join_at(id, e),
                    None => clock.join(id),
                }
            }
        }
        Self {
            clock,
            pieces,
            history: Vec::new(),
        }
    }

    /// Os dados de contrapé da peça no Tick de agora, pelo motor (0 sem contrapé ou fora do relógio).
    pub fn off_balance(&self, piece: usize) -> u32 {
        u32::try_from(piece)
            .ok()
            .and_then(|id| self.clock.off_balance(id, self.clock.tick()))
            .unwrap_or(0)
    }

    /// A ordem em que as peças livres no Tick de agora declaram, pelo `Clock::declaration_order`, com as chaves
    /// por peça (`None`: sem chave, vai para o fim do bloco).
    pub fn declaration_order(&self, keys: &[Option<DeclareKey>]) -> Vec<usize> {
        let keys: ById<DeclareKey> = keys
            .iter()
            .enumerate()
            .filter_map(|(i, k)| Some((u32::try_from(i).ok()?, (*k)?)))
            .collect();
        self.clock
            .declaration_order(&keys)
            .into_iter()
            .filter_map(|id| usize::try_from(id).ok())
            .collect()
    }

    /// O relógio (só leitura).
    pub fn clock(&self) -> &Clock {
        &self.clock
    }

    /// A coluna do Tick de agora de um relógio. O contrapé da ação é o do Tick em que o relógio diz que ela foi
    /// declarada.
    fn column(clock: &Clock, pieces: usize) -> Column {
        let now = clock.tick();
        let cells = (0..pieces)
            .map(|i| {
                let id = u32::try_from(i).ok()?;
                let phase = clock.phase(id)?;
                let acting = matches!(
                    phase,
                    TimingPhase::Windup | TimingPhase::Blow(_) | TimingPhase::Recovery
                );
                let movement = match clock.action(id).map(|a| a.kind) {
                    Some(ActionKind::Run) if acting => Some(Movement::Run),
                    Some(ActionKind::Jump) if acting => Some(Movement::Jump),
                    _ => None,
                };
                let action_off_balance = clock
                    .declared_at(id)
                    .filter(|_| acting)
                    .and_then(|t| clock.off_balance(id, t));
                Some(Cell {
                    phase,
                    guard: clock.guard(id)?,
                    stride: clock.stride(id),
                    movement,
                    // a página `grid/` abre a porta na hora, fora do relógio
                    door: false,
                    window: false,
                    other: false,
                    faint: false,
                    off_balance: clock.off_balance(id, now)?,
                    action_off_balance,
                })
            })
            .collect();
        Column {
            tick: clock.tick(),
            cells,
        }
    }

    /// A peça declara a arma `w`, no Tick de agora. A recusa volta em texto, com o motivo; recusada, nada muda.
    pub fn declare(&mut self, piece: usize, w: &Weapon, d: Declaration) -> Result<Timing, String> {
        let t = timing(w, d)?;
        let id = u32::try_from(piece).map_err(|_| "peça fora da conta".to_string())?;
        self.clock
            .apply(ClockEvent::Declare {
                piece: id,
                action: strike(t, w, d.charge),
            })
            .map_err(|e| e.to_string())?;
        Ok(t)
    }

    /// A peça declara a Corrida ou o Salto, no Tick de agora, com a régua do motor. A recusa volta em texto.
    pub fn declare_movement(&mut self, piece: usize, m: Movement) -> Result<(), String> {
        let id = u32::try_from(piece).map_err(|_| "peça fora da conta".to_string())?;
        let kind = match m {
            Movement::Run => ActionKind::Run,
            Movement::Jump => ActionKind::Jump,
        };
        self.clock
            .apply(ClockEvent::Declare {
                piece: id,
                action: Action {
                    timing: MOVEMENT_TIMING,
                    kind,
                },
            })
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    /// Um evento da mesa na peça, no Tick de agora. A recusa volta em texto, com o motivo do motor; recusado,
    /// nada muda.
    pub fn event(&mut self, piece: usize, e: TableEvent) -> Result<(), String> {
        let id = u32::try_from(piece).map_err(|_| "peça fora da conta".to_string())?;
        let e = match e {
            TableEvent::Fall { rest } => TableEvent::Fall {
                rest: self.clock.fall_rest(id, rest),
            },
            e => e,
        };
        self.clock.apply(e.clock(id)).map_err(|why| why.to_string())
    }

    /// Um Tick: guarda a coluna de agora e passa o relógio pelo `step` do motor, com as ordens e o chão.
    pub fn step(
        &mut self,
        bodies: &BTreeMap<u32, Body>,
        orders: &BTreeMap<u32, Order>,
        field: Field<'_>,
        paces: &ById<Pace>,
    ) -> StepOutcome {
        self.history.push(Self::column(&self.clock, self.pieces));
        step(&mut self.clock, bodies, orders, field, paces)
    }

    /// As colunas de `first` a `first + count - 1`: as passadas da memória, a de agora e as futuras de uma cópia
    /// do relógio andando sem peças. Tick passado que não está guardado (antes do 1) fica de fora.
    pub fn columns(&self, first: u32, count: u32) -> Vec<Column> {
        let now = self.clock.tick();
        let mut out: Vec<Column> = self
            .history
            .iter()
            .filter(|c| c.tick >= first && c.tick < now && c.tick < first.saturating_add(count))
            .cloned()
            .collect();
        let mut ahead = self.clock.clone();
        let (none_b, none_o, none_p) = (BTreeMap::new(), BTreeMap::new(), ById::new());
        while ahead.tick() < first.saturating_add(count) {
            if ahead.tick() >= first {
                out.push(Self::column(&ahead, self.pieces));
            }
            step(&mut ahead, &none_b, &none_o, Field::default(), &none_p);
        }
        out
    }

    /// A janela da fita: `PAST` Ticks antes do de agora e o resto para a frente.
    pub fn window(&self) -> Vec<Column> {
        let first = self.clock.tick().saturating_sub(PAST).max(1);
        self.columns(first, WIDTH)
    }
}

/// O texto com `<`, `>`, `&` e aspas escapados.
fn esc(t: &str) -> String {
    let mut o = String::with_capacity(t.len());
    for ch in t.chars() {
        match ch {
            '<' => o.push_str("&lt;"),
            '>' => o.push_str("&gt;"),
            '&' => o.push_str("&amp;"),
            '"' => o.push_str("&quot;"),
            c => o.push(c),
        }
    }
    o
}

/// A Defesa da célula em texto: "Defesa 0" ou "Defesa −2" (o sinal de menos tipográfico, como no resto do site).
pub fn guard_text(g: i32) -> String {
    if g < 0 {
        format!("Defesa \u{2212}{}", g.unsigned_abs())
    } else {
        format!("Defesa {g}")
    }
}

/// Os dados de contrapé em texto: "−2d6" (o sinal de menos tipográfico). Os textos daqui se montam com
/// `push_str`, que pesa menos no WebAssembly que o `format!`.
pub fn off_balance_text(dice: u32) -> String {
    let mut t = String::from("\u{2212}");
    t.push_str(&dice.to_string());
    t.push_str("d6");
    t
}

/// O pedaço do aviso de quem declarou com contrapé: o do Tick da declaração, que vale para a ação nos dois
/// sistemas. Vazio sem contrapé.
pub fn declared_off_balance(dice: u32, tick: u32) -> String {
    if dice == 0 {
        return String::new();
    }
    let mut t = String::from(", com ");
    t.push_str(&off_balance_text(dice));
    t.push_str(" de contrapé (o do Tick ");
    t.push_str(&tick.to_string());
    t.push_str(", o da declaração)");
    t
}

/// Como a peça entra na luta, no aviso: o Tick e, se houver, o contrapé.
pub fn entry_text(name: &str, tick: u32, steps: u32) -> String {
    let mut t = String::from(name);
    t.push_str(" entra no Tick ");
    t.push_str(&tick.to_string());
    if steps > 0 {
        t.push_str(", com ");
        t.push_str(&off_balance_text(steps));
        t.push_str(" de contrapé");
    }
    t
}

/// A linha da ordem de declaração do Tick, com os nomes na ordem do motor. O que ela decide e o que não decide
/// está escrito na página, ao lado.
pub fn order_text(tick: u32, names: &[&str]) -> String {
    let mut t = String::from("Ordem de declaração no Tick ");
    t.push_str(&tick.to_string());
    t.push_str(": ");
    if names.is_empty() {
        t.push_str("ninguém está livre para declarar");
    } else {
        t.push_str(&names.join(", "));
    }
    t.push('.');
    t
}

/// O texto da célula para o leitor de tela e para a linha da Defesa: a fase, a Defesa, o contrapé do Tick e, na
/// ação em curso, o contrapé que vale para ela (o do Tick da declaração).
pub fn cell_text(name: &str, tick: u32, cell: Option<Cell>) -> String {
    let mut t = String::from("Tick ");
    t.push_str(&tick.to_string());
    t.push_str(", ");
    t.push_str(name);
    t.push_str(": ");
    let Some(c) = cell else {
        t.push_str("fora da luta");
        return t;
    };
    t.push_str(c.name());
    t.push_str(", ");
    t.push_str(&guard_text(c.guard));
    if c.off_balance > 0 {
        t.push_str(", contrapé ");
        t.push_str(&off_balance_text(c.off_balance));
    }
    if let Some(d) = c.action_off_balance.filter(|&d| d > 0) {
        t.push_str(", a ação leva o contrapé da declaração, ");
        t.push_str(&off_balance_text(d));
    }
    t
}

/// A fita em HTML (a tabela da variação A): o gerador a escreve com o relógio no Tick 1, e a tela a reescreve a
/// cada mudança com a mesma função, então o texto da página não muda na hidratação. Uma linha por peça, os Ticks
/// nas colunas, o Tick de agora marcado. Só a célula `focus` (peça, Tick) entra na ordem do Tab; as setas andam
/// pelas outras (a tela cuida disso).
pub fn html(names: &[String], cols: &[Column], now: u32, focus: (usize, u32)) -> String {
    html_with(names, cols, now, focus, None)
}

/// A fita com a linha `planned` prevista: a ação que a peça ainda não declarou, com a borda tracejada e o rótulo que diz
/// que é prévia.
pub fn html_with(
    names: &[String],
    cols: &[Column],
    now: u32,
    focus: (usize, u32),
    planned: Option<usize>,
) -> String {
    let mut o = String::from(
        "<table class=\"fita-grade\" role=\"grid\" aria-label=\"A fita do tempo: uma linha por peça, um Tick por coluna\"><thead><tr><th scope=\"col\">Peça</th>",
    );
    for c in cols {
        let now_class = if c.tick == now { " fita-agora-n" } else { "" };
        let label = if c.tick == now { " (agora)" } else { "" };
        o.push_str(&format!(
            "<th scope=\"col\" class=\"fita-n{now_class}\" aria-label=\"Tick {t}{label}\">{t}</th>",
            t = c.tick
        ));
    }
    o.push_str("</tr></thead><tbody>");
    for (i, name) in names.iter().enumerate() {
        let name = esc(name);
        o.push_str(&format!(
            "<tr><th scope=\"row\" class=\"fita-quem\">{name}</th>"
        ));
        for c in cols {
            let cell = c.cells.get(i).copied().flatten();
            let mut class = String::from("fita-bloco ");
            class.push_str(cell.map_or("fita-fora", Cell::class));
            let foreseen = planned == Some(i) && cell.is_some_and(|c| c.phase != TimingPhase::Idle);
            if foreseen {
                class.push_str(" fita-previa");
            }
            if c.tick == now {
                class.push_str(" fita-agora");
            } else if c.tick < now {
                class.push_str(" fita-passado");
            }
            let tab = if focus == (i, c.tick) { "0" } else { "-1" };
            // o contrapé do Tick, à parte da letra (o rótulo já o diz por extenso)
            let mut dice = String::new();
            if let Some(d) = cell.map(|c| c.off_balance).filter(|&d| d > 0) {
                dice.push_str("<span class=\"fita-contrape\" aria-hidden=\"true\">\u{2212}");
                dice.push_str(&d.to_string());
                dice.push_str("</span>");
            }
            o.push_str(&format!(
                "<td role=\"gridcell\" class=\"{class}\" tabindex=\"{tab}\" data-p=\"{i}\" data-t=\"{t}\" aria-label=\"{label}{foreseen}\">{letter}{dice}</td>",
                t = c.tick,
                label = cell_text(&name, c.tick, cell),
                foreseen = if foreseen { ", prévia" } else { "" },
                letter = cell.map_or("", Cell::letter),
            ));
        }
        o.push_str("</tr>");
    }
    o.push_str("</tbody></table>");
    o
}

/// O texto de uma ordem recusada pela fase.
pub fn refusal_text(name: &str, why: MoveRefusal) -> String {
    format!("{name} não andou: {why}.")
}

#[cfg(test)]
mod tests {
    use centelha_grid::Point;
    use centelha_grid::ground::Support;
    use centelha_grid::tick::Order;

    use super::*;

    fn crossbow() -> Weapon {
        // a Besta Média do livro: P 9, G 1, R 2
        Weapon {
            name: "Besta Média".into(),
            line: Ok((9, 1, 2)),
            flurry_cap: 1,
            ranged: true,
            reload: true,
            effective: None,
        }
    }

    fn dagger() -> Weapon {
        // a arma leve: P 2, G 1, R 1, Rajada até 3
        Weapon {
            name: "Adaga".into(),
            line: Ok((2, 1, 1)),
            flurry_cap: 3,
            ranged: false,
            reload: false,
            effective: None,
        }
    }

    const PLAIN: Declaration = Declaration {
        flurry: 1,
        aim: 0,
        charge: false,
    };

    fn row(f: &Fita, piece: usize, first: u32, count: u32) -> Vec<&'static str> {
        f.columns(first, count)
            .iter()
            .map(|c| c.cells[piece].map_or("-", Cell::letter))
            .collect()
    }

    #[test]
    fn the_crossbow_declared_on_tick_1_fills_the_row() {
        let mut f = Fita::new(Mode::Pgr, 2);
        assert!(f.declare(0, &crossbow(), PLAIN).is_ok());
        let r = row(&f, 0, 1, 13);
        // Preparo do 1 ao 9, Golpe no 10, Recuperação no 11 e 12, livre no 13
        assert_eq!(r[..9], ["P"; 9]);
        assert_eq!(r[9], "G");
        assert_eq!(r[10..12], ["R", "R"]);
        assert_eq!(r[12], "");
        assert_eq!(row(&f, 1, 1, 13), vec![""; 13]);
        // e as colunas passadas, guardadas pelo step, são as mesmas
        for _ in 0..12 {
            f.step(
                &BTreeMap::new(),
                &BTreeMap::new(),
                Field::default(),
                &ById::new(),
            );
        }
        assert_eq!(f.clock().tick(), 13);
        assert_eq!(row(&f, 0, 1, 13), r);
    }

    #[test]
    fn the_light_weapon_flurry_of_3() {
        let mut f = Fita::new(Mode::Pgr, 1);
        let t = f.declare(
            0,
            &dagger(),
            Declaration {
                flurry: 3,
                aim: 0,
                charge: false,
            },
        );
        assert_eq!(
            t.map(|t| (t.windup(), t.blows(), t.recovery())),
            Ok((2, 3, 3))
        );
        assert_eq!(
            row(&f, 0, 1, 9),
            ["P", "P", "G", "G", "G", "R", "R", "R", ""]
        );
        // a quarta passa do teto
        let mut g = Fita::new(Mode::Pgr, 1);
        assert_eq!(
            g.declare(
                0,
                &dagger(),
                Declaration {
                    flurry: 4,
                    aim: 0,
                    charge: false
                }
            ),
            Err("a Rajada passa do teto da arma".into())
        );
    }

    #[test]
    fn declaring_while_busy_is_refused_with_the_reason() {
        let mut f = Fita::new(Mode::Pgr, 1);
        assert!(f.declare(0, &crossbow(), PLAIN).is_ok());
        let before = f.clock().clone();
        assert_eq!(
            f.declare(0, &dagger(), PLAIN),
            Err("só quem está livre declara, e a peça está em Preparo".into())
        );
        assert_eq!(f.clock(), &before, "a recusa não muda nada");
        // sem linha no livro, e Mirar com arma que não Mira
        let ram = Weapon {
            name: "Aríete".into(),
            line: Err("sem linha no livro".into()),
            flurry_cap: 1,
            ranged: false,
            reload: false,
            effective: None,
        };
        let mut g = Fita::new(Mode::Pgr, 1);
        assert_eq!(g.declare(0, &ram, PLAIN), Err("sem linha no livro".into()));
        // o Mirar de 2 compra 2 Ticks de Preparo
        let mut h = Fita::new(Mode::Pgr, 1);
        let aimed = h.declare(
            0,
            &crossbow(),
            Declaration {
                flurry: 1,
                aim: 2,
                charge: false,
            },
        );
        assert_eq!(aimed.map(|t| t.windup()), Ok(11));
        assert_eq!(row(&h, 0, 11, 2), ["P", "G"]);
        assert_eq!(
            g.declare(
                0,
                &crossbow(),
                Declaration {
                    flurry: 1,
                    aim: 4,
                    charge: false
                }
            ),
            Err("o Mirar vai de 1 a 3 Ticks".into())
        );
    }

    fn pt(x: i32, y: i32) -> Point {
        Point::new(x, y).unwrap_or_else(|_| std::process::abort())
    }

    #[test]
    fn the_blow_refuses_the_move() {
        let mut f = Fita::new(Mode::Pgr, 1);
        // Adaga: P 2, G 1: o Golpe cai no Tick 3
        assert!(f.declare(0, &dagger(), PLAIN).is_ok());
        let mut bodies = BTreeMap::new();
        bodies.insert(
            0,
            Body {
                pos: pt(500, 500),
                radius: 30,
                side: 0,
                standing: true,
                overhead_lift: 0,
                reach: 100,
                height: 170,
                support: Support::Biped,
                swarm: None,
            },
        );
        let order = Order::GoTo {
            dest: pt(900, 500),
            speed: 100,
            jump: false,
        };
        let orders: BTreeMap<u32, Order> = [(0, order)].into_iter().collect();
        let paces: ById<Pace> = [(
            0,
            Pace {
                movement_cm: 100,
                dash_cm: 100,
                run_cm: 100,
            },
        )]
        .into_iter()
        .collect();
        let (nb, no) = (BTreeMap::new(), BTreeMap::new());
        f.step(&nb, &no, Field::default(), &paces);
        f.step(&nb, &no, Field::default(), &paces);
        let out = f.step(&bodies, &orders, Field::default(), &paces);
        assert_eq!(out.refused.get(0), Some(&MoveRefusal::Blow));
        assert_eq!(out.tick.positions.get(&0), Some(&pt(500, 500)));
        assert_eq!(
            refusal_text("Lobo", MoveRefusal::Blow),
            "Lobo não andou: no Tick do Golpe não se anda."
        );
    }

    /// L10: a besta declarada pela fita leva a recarga ao relógio, e o Preparo não anda, nem no primeiro Tick, nas
    /// duas versões; a tela diz por quê.
    #[test]
    fn the_crossbow_from_the_fita_reloads_standing_still() {
        for mode in [Mode::Pgr, Mode::Simplified] {
            let mut f = Fita::new(mode, 1);
            assert!(f.declare(0, &crossbow(), PLAIN).is_ok());
            let bodies: BTreeMap<u32, Body> = [(
                0,
                Body {
                    pos: pt(500, 500),
                    radius: 30,
                    side: 0,
                    standing: true,
                    overhead_lift: 0,
                    reach: 100,
                    height: 170,
                    support: Support::Biped,
                    swarm: None,
                },
            )]
            .into();
            let orders: BTreeMap<u32, Order> = [(
                0,
                Order::GoTo {
                    dest: pt(900, 500),
                    speed: 100,
                    jump: false,
                },
            )]
            .into();
            let paces: ById<Pace> = [(
                0,
                Pace {
                    movement_cm: 100,
                    dash_cm: 100,
                    run_cm: 100,
                },
            )]
            .into_iter()
            .collect();
            let out = f.step(&bodies, &orders, Field::default(), &paces);
            assert_eq!(out.refused.get(0), Some(&MoveRefusal::Reload), "{mode:?}");
            assert_eq!(out.tick.positions.get(&0), Some(&pt(500, 500)));
        }
        assert_eq!(
            refusal_text("Lobo", MoveRefusal::Reload),
            "Lobo não andou: a besta recarrega parada: para andar, desista da recarga."
        );
    }

    #[test]
    fn every_guard_shown_is_the_engines() {
        for mode in [Mode::Pgr, Mode::Simplified] {
            let mut f = Fita::new(mode, 3);
            assert!(f.declare(0, &crossbow(), PLAIN).is_ok());
            assert!(
                f.declare(
                    1,
                    &dagger(),
                    Declaration {
                        flurry: 3,
                        aim: 0,
                        charge: false
                    }
                )
                .is_ok()
            );
            // a fita de agora em diante, contra o relógio andando Tick a Tick
            let shown = f.columns(1, 14);
            let mut clock = f.clock().clone();
            let (nb, no, np) = (BTreeMap::new(), BTreeMap::new(), ById::new());
            for col in &shown {
                assert_eq!(col.tick, clock.tick());
                for (i, cell) in col.cells.iter().enumerate() {
                    let id = u32::try_from(i).unwrap_or(0);
                    assert_eq!(
                        cell.map(|c| c.guard),
                        clock.guard(id),
                        "{mode:?} Tick {}",
                        col.tick
                    );
                    assert_eq!(cell.map(|c| c.phase), clock.phase(id));
                }
                step(&mut clock, &nb, &no, Field::default(), &np);
            }
            // a Recuperação da Rajada de 3 cobra −2 por golpe (a regra é do motor; aqui só se confere que a
            // célula a traz)
            let rec = shown[5].cells[1].map(|c| (c.phase, c.guard));
            assert_eq!(rec, Some((TimingPhase::Recovery, -6)), "{mode:?}");
        }
    }

    #[test]
    fn the_html_has_one_row_per_piece_and_the_phase_in_text() {
        let mut f = Fita::new(Mode::Pgr, 2);
        assert!(f.declare(1, &dagger(), PLAIN).is_ok());
        let names = vec!["Lobo <1>".to_string(), "Orc".to_string()];
        let h = html(&names, &f.window(), f.clock().tick(), (0, 1));
        assert_eq!(h.matches("<tr><th scope=\"row\"").count(), 2);
        assert!(h.contains("Lobo &lt;1&gt;"));
        assert!(h.contains("aria-label=\"Tick 1, Orc: Preparo, Defesa \u{2212}2\">P</td>"));
        assert!(h.contains("aria-label=\"Tick 3, Orc: Golpe, Defesa \u{2212}4\">G</td>"));
        assert_eq!(h.matches("tabindex=\"0\"").count(), 1);
        assert_eq!(
            h.matches("fita-agora\"").count() + h.matches("fita-agora ").count(),
            2
        );
    }

    fn idle(f: &mut Fita, n: usize) {
        let (nb, no, np) = (BTreeMap::new(), BTreeMap::new(), ById::new());
        for _ in 0..n {
            f.step(&nb, &no, Field::default(), &np);
        }
    }

    fn test_action() -> Weapon {
        super::test_action()
    }

    const FLURRY3: Declaration = Declaration {
        flurry: 3,
        aim: 0,
        charge: false,
    };

    fn one(x: i32, y: i32) -> (BTreeMap<u32, Body>, BTreeMap<u32, Order>, ById<Pace>) {
        let bodies = [(
            0,
            Body {
                pos: pt(x, y),
                radius: 30,
                side: 0,
                standing: true,
                overhead_lift: 0,
                reach: 100,
                height: 170,
                support: Support::Biped,
                swarm: None,
            },
        )]
        .into();
        let orders = [(
            0,
            Order::GoTo {
                dest: pt(x + 400, y),
                speed: 100,
                jump: false,
            },
        )]
        .into();
        let paces = [(
            0,
            Pace {
                movement_cm: 100,
                dash_cm: 100,
                run_cm: 100,
            },
        )]
        .into_iter()
        .collect();
        (bodies, orders, paces)
    }

    #[test]
    fn the_debt_pushes_the_next_action() {
        // a ação de teste (P 3, G 1, R 2) no Tick 1; na Recuperação (Tick 5), mover 2,5 m fora de hora custa 3
        // Ticks de dívida, que vêm depois da Recuperação; só no Tick 10 a peça declara de novo
        let mut f = Fita::new(Mode::Pgr, 1);
        assert!(f.declare(0, &test_action(), PLAIN).is_ok());
        idle(&mut f, 4);
        assert_eq!(f.clock().phase(0), Some(TimingPhase::Recovery));
        assert_eq!(f.event(0, TableEvent::OffBeatMove { cm: 250 }), Ok(()));
        assert_eq!(
            row(&f, 0, 1, 11),
            ["P", "P", "P", "G", "R", "R", "D", "D", "D", "", ""]
        );
        // uma por ação
        assert_eq!(
            f.event(0, TableEvent::OffBeatOther { ticks: 1 }),
            Err("é uma ação fora de hora por ação".into())
        );
        idle(&mut f, 2);
        assert_eq!(
            f.declare(0, &dagger(), PLAIN),
            Err("só quem está livre declara, e a peça está em dívida".into())
        );
        idle(&mut f, 3);
        assert_eq!(f.clock().tick(), 10);
        assert!(f.declare(0, &dagger(), PLAIN).is_ok());
    }

    #[test]
    fn the_mirror_delays_the_windup_and_the_flurry() {
        // no Preparo: 2 Ticks a mais antes do Golpe
        let mut f = Fita::new(Mode::Pgr, 1);
        assert!(f.declare(0, &test_action(), PLAIN).is_ok());
        assert_eq!(f.event(0, TableEvent::Delay { ticks: 2 }), Ok(()));
        assert_eq!(
            row(&f, 0, 1, 9),
            ["P", "P", "P", "P", "P", "G", "R", "R", ""]
        );
        // entre os golpes da Rajada (no segundo Golpe, Tick 4): os golpes que faltam vão para depois da pausa
        let mut g = Fita::new(Mode::Pgr, 1);
        assert!(g.declare(0, &dagger(), FLURRY3).is_ok());
        idle(&mut g, 3);
        assert_eq!(g.clock().phase(0), Some(TimingPhase::Blow(1)));
        assert_eq!(g.event(0, TableEvent::Delay { ticks: 2 }), Ok(()));
        assert_eq!(
            row(&g, 0, 1, 11),
            ["P", "P", "G", "P", "P", "G", "G", "R", "R", "R", ""]
        );
        // na Recuperação o espelho não atrasa
        idle(&mut g, 4);
        assert!(g.event(0, TableEvent::Delay { ticks: 1 }).is_err());
    }

    #[test]
    fn giving_up_frees_the_piece_to_walk_the_same_tick() {
        // na simplificada, o segundo Tick do Preparo não anda; desistindo, anda no mesmo Tick
        let mut f = Fita::new(Mode::Simplified, 1);
        assert!(f.declare(0, &test_action(), PLAIN).is_ok());
        idle(&mut f, 1);
        let (bodies, orders, paces) = one(500, 500);
        let held = f.clone().step(&bodies, &orders, Field::default(), &paces);
        assert_eq!(held.refused.get(0), Some(&MoveRefusal::NotFirstTick));
        assert_eq!(f.event(0, TableEvent::GiveUp), Ok(()));
        assert_eq!(f.clock().phase(0), Some(TimingPhase::Idle));
        let out = f.step(&bodies, &orders, Field::default(), &paces);
        assert!(out.refused.is_empty());
        assert_ne!(out.tick.positions.get(&0), Some(&pt(500, 500)));
        // e a besta, que recarrega parada, também anda depois de desistir
        let mut b = Fita::new(Mode::Pgr, 1);
        assert!(b.declare(0, &crossbow(), PLAIN).is_ok());
        assert_eq!(b.event(0, TableEvent::GiveUp), Ok(()));
        assert!(
            b.step(&bodies, &orders, Field::default(), &paces)
                .refused
                .is_empty()
        );
        // depois do primeiro Golpe não se desiste
        let mut c = Fita::new(Mode::Pgr, 1);
        assert!(c.declare(0, &dagger(), PLAIN).is_ok());
        idle(&mut c, 2);
        assert!(c.event(0, TableEvent::GiveUp).is_err());
    }

    #[test]
    fn the_flurry_without_target_ends_on_tick_5() {
        // combate.md, "Rajada": a Rajada Leve de três golpes do Tick 1, com o alvo fora do alcance depois do
        // primeiro, termina no Tick 5, e a próxima ação começa no Tick 6
        let light = Weapon {
            name: "Adaga".into(),
            line: Ok((1, 1, 3)),
            flurry_cap: 3,
            ranged: false,
            reload: false,
            effective: None,
        };
        let mut f = Fita::new(Mode::Pgr, 1);
        assert!(f.declare(0, &light, FLURRY3).is_ok());
        idle(&mut f, 2);
        assert_eq!(f.event(0, TableEvent::NoTarget), Ok(()));
        assert_eq!(row(&f, 0, 1, 6), ["P", "G", "R", "R", "R", ""]);
        // fora do Golpe, o motor recusa
        idle(&mut f, 1);
        assert!(f.event(0, TableEvent::NoTarget).is_err());
    }

    #[test]
    fn a_second_fall_keeps_the_later_end() {
        let mut f = Fita::new(Mode::Pgr, 1);
        assert_eq!(f.event(0, TableEvent::Fall { rest: 3 }), Ok(()));
        assert_eq!(f.event(0, TableEvent::Fall { rest: 1 }), Ok(()));
        let falling = |c: &Column| c.cells[0].map(|x| phase_letter(x.phase)) == Some("Q");
        let cols = f.columns(1, 5);
        assert_eq!(cols.iter().filter(|c| falling(c)).count(), 3);
    }

    #[test]
    fn the_fall_rest_follows_the_landing() {
        // a queda no Tick 2 interrompe a ação; a Recuperação da queda vai do 2 ao 3, com Defesa 0, e a peça fica
        // livre no 4
        let mut f = Fita::new(Mode::Pgr, 1);
        assert!(f.declare(0, &test_action(), PLAIN).is_ok());
        idle(&mut f, 1);
        assert_eq!(f.event(0, TableEvent::Fall { rest: 2 }), Ok(()));
        let cols = f.columns(1, 5);
        let cells: Vec<_> = cols
            .iter()
            .map(|c| c.cells[0].map(|x| (phase_letter(x.phase), x.guard)))
            .collect();
        assert_eq!(
            cells,
            [
                Some(("P", -2)),
                Some(("Q", 0)),
                Some(("Q", 0)),
                Some(("", 0)),
                Some(("", 0))
            ]
        );
        assert_eq!(phase_name(TimingPhase::FallRest), "Recuperação da queda");
    }

    #[test]
    fn the_ranged_charge_is_refused() {
        let charge = Declaration {
            flurry: 1,
            aim: 0,
            charge: true,
        };
        let mut f = Fita::new(Mode::Pgr, 1);
        assert_eq!(
            f.declare(0, &crossbow(), charge),
            Err("a Investida é só corpo a corpo".into())
        );
        assert_eq!(f.clock().phase(0), Some(TimingPhase::Idle));
        // a corpo a corpo investe
        assert!(f.declare(0, &dagger(), charge).is_ok());
    }

    #[test]
    fn the_run_shows_the_dash_then_the_run_and_the_jump_does_not_stop() {
        // a Corrida do Tick 1: Arranque nos 3 primeiros Ticks; a seguinte, emendada no Tick 4, já corre na Corrida
        let mut f = Fita::new(Mode::Pgr, 1);
        assert_eq!(f.declare_movement(0, Movement::Run), Ok(()));
        assert_eq!(row(&f, 0, 1, 4), ["A", "A", "A", ""]);
        idle(&mut f, 3);
        assert_eq!(f.declare_movement(0, Movement::Run), Ok(()));
        assert_eq!(row(&f, 0, 1, 7), ["A", "A", "A", "C", "C", "C", ""]);
        let cols = f.columns(4, 1);
        let c = cols[0].cells[0];
        assert_eq!(c.map(|c| (c.name(), c.guard)), Some(("Corrida", -4)));
        // a Corrida para a qualquer Tick
        assert_eq!(f.event(0, TableEvent::GiveUp), Ok(()));
        // o Salto: três Ticks, Defesa 0, e não se desiste dele
        let mut j = Fita::new(Mode::Pgr, 1);
        assert_eq!(j.declare_movement(0, Movement::Jump), Ok(()));
        assert_eq!(row(&j, 0, 1, 4), ["S", "S", "S", ""]);
        assert!(j.event(0, TableEvent::GiveUp).is_err());
        // a Investida corre no Preparo: a célula diz o passo
        let mut i = Fita::new(Mode::Pgr, 1);
        let charge = Declaration {
            flurry: 1,
            aim: 0,
            charge: true,
        };
        assert!(i.declare(0, &test_action(), charge).is_ok());
        let c = i.columns(1, 1)[0].cells[0];
        assert_eq!(
            c.map(|c| (c.letter(), c.name())),
            Some(("P", "Preparo correndo, no Arranque"))
        );
    }

    #[test]
    fn the_area_dodge_does_not_count_toward_the_lock() {
        // na Recuperação, mover fora de hora trava a próxima ação fora de hora; o desvio de área não conta na trava
        let mut f = Fita::new(Mode::Pgr, 1);
        assert!(f.declare(0, &test_action(), PLAIN).is_ok());
        idle(&mut f, 4);
        assert_eq!(f.event(0, TableEvent::OffBeatMove { cm: 100 }), Ok(()));
        assert_eq!(f.event(0, TableEvent::AreaDodge { cm: 100 }), Ok(()));
        // e soma 1 Tick de dívida: R R e duas de dívida
        assert_eq!(row(&f, 0, 5, 5), ["R", "R", "D", "D", ""]);
        assert!(f.event(0, TableEvent::OffBeatMove { cm: 100 }).is_err());
    }

    #[test]
    fn the_dropped_action_frees_the_piece_in_the_windup() {
        // o limiar no Preparo: a ação cai e a peça está livre no Tick de agora (o sem alvo ali é recusado)
        let mut f = Fita::new(Mode::Pgr, 1);
        assert!(f.declare(0, &test_action(), PLAIN).is_ok());
        assert!(f.clone().event(0, TableEvent::NoTarget).is_err());
        assert_eq!(f.event(0, TableEvent::Dropped), Ok(()));
        assert_eq!(f.clock().phase(0), Some(TimingPhase::Idle));
        assert_eq!(row(&f, 0, 1, 3), ["", "", ""]);
        // só no P/G/R
        let mut g = Fita::new(Mode::Simplified, 1);
        assert!(g.declare(0, &test_action(), PLAIN).is_ok());
        assert!(g.event(0, TableEvent::Dropped).is_err());
    }

    /// O contrapé de cada célula da peça, do Tick `first` em diante.
    fn dice(f: &Fita, piece: usize, first: u32, count: u32) -> Vec<u32> {
        f.columns(first, count)
            .iter()
            .map(|c| c.cells[piece].map_or(99, |c| c.off_balance))
            .collect()
    }

    #[test]
    fn the_books_entry_example_on_the_fita() {
        // combate.md: 13, 12, 10, 9 e 5 entram nos Ticks 1, 2, 2, 2 e 3, com 0, 1, 1, 1 e 2 dados de contrapé
        let rolls = [(0, 13), (1, 12), (2, 10), (3, 9), (4, 5)];
        let f = Fita::entering(Mode::Pgr, 5, 1, &rolls);
        assert_eq!(row(&f, 0, 1, 3), ["", "", ""]);
        for p in 1..4 {
            assert_eq!(row(&f, p, 1, 3), ["F", "", ""], "peça {p}");
        }
        assert_eq!(row(&f, 4, 1, 3), ["F", "F", ""]);
        let at_entry: Vec<u32> = [(0, 1), (1, 2), (2, 2), (3, 2), (4, 3)]
            .iter()
            .map(|&(p, t)| dice(&f, p, t, 1)[0])
            .collect();
        assert_eq!(at_entry, [0, 1, 1, 1, 2]);
        // a célula fora da luta tem nome e cor próprios
        let c = f.columns(1, 1)[0].cells[4];
        assert_eq!(
            c.map(|c| (c.letter(), c.name(), c.class())),
            Some(("F", "fora da luta", "fita-entrada"))
        );
    }

    #[test]
    fn the_base_tick_moves_the_whole_entry() {
        // leitura Q4: na surpresa, a mesa passa o Tick base; com 7, a maior entra no 7 e as outras depois dele
        let f = Fita::entering(Mode::Pgr, 3, 7, &[(0, 13), (1, 12), (2, 5)]);
        let mut first = ["F"; 6].to_vec();
        first.push("");
        assert_eq!(row(&f, 0, 1, 7), first);
        assert_eq!(row(&f, 1, 7, 2), ["F", ""]);
        assert_eq!(row(&f, 2, 7, 3), ["F", "F", ""]);
        // o contrapé na entrada: 0, 1 e 2 dados, nos Ticks 7, 8 e 9
        assert_eq!(
            [
                dice(&f, 0, 7, 1)[0],
                dice(&f, 1, 8, 1)[0],
                dice(&f, 2, 9, 1)[0]
            ],
            [0, 1, 2]
        );
        assert_eq!(cell_text("Lobo", 1, None), "Tick 1, Lobo: fora da luta");
    }

    #[test]
    fn the_off_balance_falls_one_die_per_tick() {
        // quem entra no Tick 3 com −2d6 mostra 2, 1 e 0 nos Ticks 3, 4 e 5 (antes da entrada, os degraus inteiros)
        let f = Fita::entering(Mode::Pgr, 2, 1, &[(0, 13), (1, 5)]);
        assert_eq!(dice(&f, 1, 1, 6), [2, 2, 2, 1, 0, 0]);
        assert_eq!(dice(&f, 0, 1, 6), [0; 6]);
        let cols = f.columns(3, 3);
        let text = |k: usize| cell_text("Zumbi", cols[k].tick, cols[k].cells[1]);
        assert_eq!(
            text(0),
            "Tick 3, Zumbi: livre, Defesa 0, contrapé \u{2212}2d6"
        );
        assert_eq!(
            text(1),
            "Tick 4, Zumbi: livre, Defesa 0, contrapé \u{2212}1d6"
        );
        assert_eq!(text(2), "Tick 5, Zumbi: livre, Defesa 0");
        // no HTML, o contrapé vai à parte da letra
        let names = ["Lobo".to_string(), "Zumbi".to_string()];
        let html = html(&names, &cols, 3, (0, 3));
        assert!(
            html.contains("<span class=\"fita-contrape\" aria-hidden=\"true\">\u{2212}2</span>")
        );
    }

    #[test]
    fn the_action_takes_the_off_balance_of_the_declaration_tick() {
        // a declaração no Tick 3 de uma ação com Golpe no 5 leva −2d6, o contrapé do Tick 3, nos dois sistemas
        for mode in [Mode::Pgr, Mode::Simplified] {
            let mut f = Fita::entering(mode, 2, 1, &[(0, 13), (1, 5)]);
            idle(&mut f, 2);
            assert_eq!(f.clock().tick(), 3);
            assert_eq!(f.off_balance(1), 2);
            assert!(f.declare(1, &dagger(), PLAIN).is_ok(), "{mode:?}");
            let blow = f
                .columns(3, 6)
                .into_iter()
                .find(|c| matches!(c.cells[1].map(|c| c.phase), Some(TimingPhase::Blow(_))));
            let Some(blow) = blow else {
                panic!("{mode:?}: sem Golpe");
            };
            if mode == Mode::Pgr {
                // a Adaga: Preparo 2, então o Golpe no Tick 5
                assert_eq!(blow.tick, 5);
            }
            let c = blow.cells[1];
            assert_eq!(
                c.map(|c| (c.off_balance, c.action_off_balance)),
                Some((0, Some(2))),
                "{mode:?}"
            );
            assert!(
                cell_text("Zumbi", blow.tick, c)
                    .ends_with(", a ação leva o contrapé da declaração, \u{2212}2d6"),
                "{mode:?}"
            );
            // livre de novo, a célula não fala de ação
            let after = f.columns(3, 12);
            let free = after.iter().rev().find_map(|c| c.cells[1]);
            assert_eq!(free.map(|c| c.action_off_balance), Some(None), "{mode:?}");
        }
    }

    #[test]
    fn before_entering_the_piece_is_refused_with_the_engines_reason() {
        let mut f = Fita::entering(Mode::Pgr, 2, 1, &[(0, 13), (1, 5)]);
        let why = "a peça ainda não entrou na luta";
        assert_eq!(f.declare(1, &dagger(), PLAIN), Err(why.to_string()));
        assert_eq!(f.declare_movement(1, Movement::Run), Err(why.to_string()));
        assert_eq!(f.event(1, TableEvent::GiveUp), Err(why.to_string()));
        assert_eq!(
            refusal_text("Zumbi", MoveRefusal::NotEntered),
            format!("Zumbi não andou: {}.", MoveRefusal::NotEntered)
        );
        // recusada, nada muda; no Tick da entrada, declara
        assert_eq!(row(&f, 1, 1, 3), ["F", "F", ""]);
        idle(&mut f, 2);
        assert!(f.declare(1, &dagger(), PLAIN).is_ok());
    }

    #[test]
    fn the_texts_of_the_entry_and_of_the_order() {
        assert_eq!(declared_off_balance(0, 3), "");
        assert_eq!(
            declared_off_balance(2, 3),
            ", com \u{2212}2d6 de contrapé (o do Tick 3, o da declaração)"
        );
        assert_eq!(entry_text("Lobo", 1, 0), "Lobo entra no Tick 1");
        assert_eq!(
            entry_text("Zumbi", 3, 2),
            "Zumbi entra no Tick 3, com \u{2212}2d6 de contrapé"
        );
        assert_eq!(
            order_text(2, &["Zumbi", "Lobo"]),
            "Ordem de declaração no Tick 2: Zumbi, Lobo."
        );
        assert_eq!(
            order_text(2, &[]),
            "Ordem de declaração no Tick 2: ninguém está livre para declarar."
        );
    }

    #[test]
    fn the_entering_block_declares_first() {
        // a 0 entra no Tick 1 (a maior), a 1 no 2, e a 2 já está na luta (sem Iniciativa)
        let mut f = Fita::entering(Mode::Pgr, 3, 1, &[(0, 15), (1, 12)]);
        let key = |initiative, wits, alertness| {
            Some(DeclareKey {
                initiative,
                wits,
                alertness,
                dexterity: 2,
                roll: 0,
            })
        };
        // a 2 tem a menor chave, mas quem está entrando declara antes; a 1 está fora da luta
        let keys = [key(15, 4, 3), key(12, 3, 1), key(0, 1, 0)];
        assert_eq!(f.declaration_order(&keys), [0, 2]);
        idle(&mut f, 1);
        // no Tick 2 a 1 entra: no bloco de entrada, a menor Iniciativa declara antes
        assert_eq!(f.declaration_order(&keys), [1, 0, 2]);
        // quem já declarou no Tick sai da lista
        assert!(f.declare(0, &dagger(), PLAIN).is_ok());
        assert_eq!(f.declaration_order(&keys), [1, 2]);
        // sem chave, vai para o fim do bloco
        assert_eq!(
            f.declaration_order(&[None, key(12, 3, 1), key(0, 1, 0)]),
            [1, 2]
        );
    }

    #[test]
    fn the_window_keeps_two_past_ticks() {
        let mut f = Fita::new(Mode::Pgr, 1);
        let (nb, no, np) = (BTreeMap::new(), BTreeMap::new(), ById::new());
        assert_eq!(f.window().first().map(|c| c.tick), Some(1));
        for _ in 0..5 {
            f.step(&nb, &no, Field::default(), &np);
        }
        let w = f.window();
        assert_eq!(w.len(), WIDTH as usize);
        assert_eq!(w.first().map(|c| c.tick), Some(4));
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod catalog_tests {
    use std::path::{Path, PathBuf};

    use super::*;

    fn content() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../content")
    }

    fn real() -> Vec<Weapon> {
        let text = std::fs::read_to_string(content().join("data/regras.json")).unwrap_or_default();
        let rules = centelha_data::parse_sheet_rules(&text);
        let weapons = centelha_data::load_weapons(&content());
        let extras = std::fs::read_to_string(content().join("data/armas-extras.json"))
            .ok()
            .and_then(|t| serde_json::from_str(&t).ok());
        match (rules, weapons, extras) {
            (Ok(r), Ok(w), Some(e)) => catalog(&r, &w, &e),
            _ => Vec::new(),
        }
    }

    fn named(list: &[Weapon], name: &str) -> Weapon {
        list.iter()
            .find(|w| w.name == name)
            .cloned()
            .unwrap_or_else(|| std::process::abort())
    }

    #[test]
    fn the_catalog_crossbow_and_light_flurry_are_the_books() {
        let list = real();
        assert!(list.len() > 20, "o catálogo leu: {}", list.len());
        // a Besta Média do catálogo, declarada no Tick 1
        let crossbow = named(&list, "Besta Média");
        assert_eq!(crossbow.line, Ok((9, 1, 2)));
        // a distância e a recarga vêm do motor: a besta tem as duas, o arco e a azagaia só a distância
        let flags = |name: &str| {
            let w = named(&list, name);
            (w.ranged, w.reload)
        };
        assert_eq!(
            [
                flags("Besta Média"),
                flags("Arco Curto"),
                flags("Azagaia"),
                flags("Adaga")
            ],
            [(true, true), (true, false), (true, false), (false, false)]
        );
        // a Efetiva, só na arma de longe: a do arco, e a do arremesso da arma de mão
        let far = |name: &str| named(&list, name).effective;
        assert_eq!(
            ["Arco Curto", "Besta Média", "Adaga (no arremesso)", "Adaga"].map(far),
            [Some(3000), Some(6000), Some(600), None]
        );
        let mut f = Fita::new(Mode::Pgr, 1);
        assert!(
            f.declare(
                0,
                &crossbow,
                Declaration {
                    flurry: 1,
                    aim: 0,
                    charge: false
                }
            )
            .is_ok()
        );
        let r: Vec<&str> = f
            .columns(1, 13)
            .iter()
            .map(|c| c.cells[0].map_or("-", |x| phase_letter(x.phase)))
            .collect();
        assert_eq!(
            r,
            [
                "P", "P", "P", "P", "P", "P", "P", "P", "P", "G", "R", "R", ""
            ]
        );
        // a Rajada de 3 da arma leve do catálogo
        let light = list
            .iter()
            .find(|w| w.flurry_cap >= 3 && w.line.as_ref().is_ok_and(|l| l.1 == 1))
            .cloned()
            .unwrap_or_else(|| std::process::abort());
        let (p, _, rec) = light.line.clone().unwrap_or((0, 0, 0));
        let mut g = Fita::new(Mode::Pgr, 1);
        let t = g.declare(
            0,
            &light,
            Declaration {
                flurry: 3,
                aim: 0,
                charge: false,
            },
        );
        assert_eq!(
            t.map(|t| (t.windup(), t.blows(), t.recovery())),
            Ok((p, 3, rec + 2)),
            "{}",
            light.name
        );
        // toda arma do catálogo tem linha no livro, o Aríete inclusive
        assert!(list.iter().all(|w| w.line.is_ok()));
        assert_eq!(named(&list, "Aríete").line, Ok((5, 1, 3)));
    }

    /// As armas de dois usos têm duas linhas, uma logo depois da outra; a arremessada é a distância e não faz Rajada.
    #[test]
    fn the_two_uses_of_a_weapon_are_two_lines() {
        let list = real();
        let twice = |name: &str, how: &str| {
            let at = list
                .iter()
                .position(|w| w.name == name)
                .unwrap_or_else(|| std::process::abort());
            let other = &list[at + 1];
            assert_eq!(other.name, format!("{name} {how}"));
            let of = |w: &Weapon| (w.line.clone(), w.ranged, w.flurry_cap);
            [of(&list[at]), of(other)]
        };
        assert_eq!(
            twice("Adaga", "(no arremesso)"),
            [(Ok((1, 1, 3)), false, 3), (Ok((3, 1, 1)), true, 1)]
        );
        for name in ["Lança", "Tridente", "Arpão"] {
            assert_eq!(
                twice(name, "(no arremesso)"),
                [(Ok((2, 1, 3)), false, 2), (Ok((3, 1, 2)), true, 1)],
                "{name}"
            );
        }
        assert_eq!(
            twice("Azagaia", "(na mão)"),
            [(Ok((3, 1, 2)), true, 1), (Ok((2, 1, 3)), false, 2)]
        );
        let sling = named(&list, "Azagaia com atlatl");
        assert_eq!((sling.line, sling.ranged), (Ok((5, 1, 2)), true));
        // nenhuma outra arma ganha linha a mais
        let extra = |w: &&Weapon| {
            w.name.contains("(no arremesso)")
                || w.name.contains("(na mão)")
                || w.name.contains(" com ")
        };
        assert_eq!(list.iter().filter(extra).count(), 6);
    }
}
