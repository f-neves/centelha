//! A página `grid/fita/` (tarefa G006): o ensaio de papel da fita do tempo e da fila do Tick simultâneo, para o
//! autor dizer se entende, olhando, quem age no próximo Tick. É estática: HTML e CSS, sem motor e sem pacote
//! próprio. Os dados são inventados e fixos (seis peças, quatro Ticks prontos); os números de Preparo, Golpe e
//! Recuperação saem da tabela do livro. Fica fora do menu e da busca, com `noindex`; só a página `grid/` leva a
//! ela.
//!
//! O que a página mostra da regra (o livro, combate.md, e as decisões N1 a N8 do Tick simultâneo):
//! - a ação declarada no Tick começa nele mesmo (N1);
//! - quem está livre declara da menor chave para a maior: nos Ticks de entrada, a iniciativa rolada; depois,
//!   Raciocínio + Prontidão. Quem ainda está entrando declara antes, em bloco;
//! - tudo começa junto; resolve na ordem inversa da declaração, mas todos com o retrato do fim das declarações:
//!   o ferimento, a condição, a queda, a posição e a Guarda sob pressão que nascem neste Tick só valem do próximo em diante (N6), fora a interposição e o desvio de área, que valem no Tick do Golpe. Golpes no mesmo Tick resolvem juntos;
//! - a declaração é aberta (N7), mas o alvo de tiro, arremesso e Arte fica escondido até resolver (N8);
//! - quem está em Preparo não reage, pode desistir e pode ser interrompido; quem está em Recuperação não pode
//!   desistir, mas pode pagar uma ação fora de hora, que empurra o fim para o futuro (a dívida).

use leptos::prelude::*;

/// O caminho da página, sem o caminho base.
pub const PATH: &str = "grid/fita";

pub const TITLE: &str = "Grid: ensaio da fita do tempo";

pub const DESCRIPTION: &str = "Ensaio de papel da fita do tempo do Grid: quem está em Preparo, Golpe ou Recuperação em cada Tick, e a fila de declaração do Tick simultâneo, com dados inventados.";

/// Os Ticks que o botão passa, um quadro pronto para cada.
pub const TICKS: [i32; 4] = [14, 15, 16, 17];

/// Quantos Ticks passados e futuros a fita mostra em volta do atual.
const PAST: i32 = 2;
const AHEAD: i32 = 9;

/// Em que parte do tempo a peça está num Tick.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum TimingPhase {
    /// Ainda não entrou na briga.
    OutOfCombat,
    /// Livre: nem Preparo, nem Golpe, nem Recuperação (`idle`).
    Idle,
    Windup,
    Blow,
    Recovery,
    /// O tempo que uma ação fora de hora, paga na Recuperação, empurrou para o futuro.
    Debt,
}

impl TimingPhase {
    fn class(self) -> &'static str {
        match self {
            TimingPhase::OutOfCombat => "fora",
            TimingPhase::Idle => "livre",
            TimingPhase::Windup => "preparo",
            TimingPhase::Blow => "golpe",
            TimingPhase::Recovery => "recuperacao",
            TimingPhase::Debt => "divida",
        }
    }

    fn name(self) -> &'static str {
        match self {
            TimingPhase::OutOfCombat => "fora",
            TimingPhase::Idle => "livre",
            TimingPhase::Windup => "Preparo",
            TimingPhase::Blow => "Golpe",
            TimingPhase::Recovery => "Recuperação",
            TimingPhase::Debt => "dívida",
        }
    }

    fn letter(self) -> &'static str {
        match self {
            TimingPhase::OutOfCombat | TimingPhase::Idle => "",
            TimingPhase::Windup => "P",
            TimingPhase::Blow => "G",
            TimingPhase::Recovery => "R",
            TimingPhase::Debt => "D",
        }
    }
}

/// A dívida: no Tick `at`, a peça em Recuperação pagou uma ação fora de hora que custou `ticks`.
#[derive(Debug)]
pub struct Debt {
    pub at: i32,
    pub ticks: i32,
    pub why: &'static str,
}

/// Uma ação: declarada no Tick `decl`, com Preparo de `windup` Ticks, Golpe de 1 e Recuperação de `recovery`.
#[derive(Debug)]
pub struct Action {
    pub decl: i32,
    pub what: &'static str,
    /// O alvo; `None` quando é tiro, arremesso ou Arte, que escondem o alvo até resolver (N8).
    pub target: Option<&'static str>,
    pub windup: i32,
    pub recovery: i32,
    pub debt: Option<Debt>,
}

impl Action {
    fn blow(&self) -> i32 {
        self.decl + self.windup
    }

    fn end(&self) -> i32 {
        self.blow() + self.recovery
    }
}

#[derive(Debug)]
pub struct Token {
    pub name: &'static str,
    /// Do mestre (senão, do jogador).
    pub game_master: bool,
    /// Raciocínio, Prontidão, Destreza e iniciativa: a chave e os desempates da declaração.
    pub wits: i32,
    pub alertness: i32,
    pub dexterity: i32,
    pub initiative: i32,
    /// Quem ainda está entrando: o Tick da entrada (declara pela iniciativa rolada).
    pub enters: Option<i32>,
    pub actions: &'static [Action],
    /// A marca na ficha da variação C (a inicial, ou duas letras quando duas começam igual).
    pub mark: &'static str,
    /// O lugar no tabuleiro da variação C, em % da largura e da altura.
    pub spot: (u8, u8),
}

/// A cena inventada. Os tempos vêm da tabela do livro: Leve 1/1/3, Pesada 3/1/3, Arco Curto 4/1/1 (Mirar soma
/// 1 Tick ao Preparo), Arte 3/1/1.
pub const TOKENS: &[Token] = &[
    Token {
        name: "Guerreira",
        game_master: false,
        wits: 4,
        alertness: 5,
        dexterity: 6,
        initiative: 12,
        enters: None,
        actions: &[
            Action {
                decl: 9,
                what: "espada leve",
                target: Some("Fera"),
                windup: 1,
                recovery: 3,
                debt: None,
            },
            Action {
                decl: 14,
                what: "espada leve",
                target: Some("Fera"),
                windup: 1,
                recovery: 3,
                debt: None,
            },
        ],
        mark: "G",
        spot: (30, 40),
    },
    Token {
        name: "Ogro",
        game_master: true,
        wits: 2,
        alertness: 2,
        dexterity: 3,
        initiative: 6,
        enters: None,
        actions: &[
            Action {
                decl: 7,
                what: "machado pesado",
                target: Some("Guerreira"),
                windup: 3,
                recovery: 3,
                debt: None,
            },
            Action {
                decl: 14,
                what: "machado pesado",
                target: Some("Guerreira"),
                windup: 3,
                recovery: 3,
                debt: None,
            },
        ],
        mark: "O",
        spot: (48, 22),
    },
    Token {
        name: "Arqueiro",
        game_master: false,
        wits: 3,
        alertness: 4,
        dexterity: 7,
        initiative: 9,
        enters: None,
        actions: &[Action {
            decl: 12,
            what: "arco curto, mirando 1 Tick",
            target: None,
            windup: 5,
            recovery: 1,
            debt: None,
        }],
        mark: "A",
        spot: (10, 78),
    },
    Token {
        name: "Feiticeira",
        game_master: false,
        wits: 6,
        alertness: 5,
        dexterity: 3,
        initiative: 14,
        enters: None,
        actions: &[
            Action {
                decl: 9,
                what: "Arte",
                target: None,
                windup: 3,
                recovery: 1,
                debt: Some(Debt {
                    at: 13,
                    ticks: 2,
                    why: "pagou uma ação fora de hora: interpôs-se entre a Fera e o Arqueiro, a 2 m (a distância em metros, no mínimo 2)",
                }),
            },
            Action {
                decl: 16,
                what: "Arte",
                target: None,
                windup: 3,
                recovery: 1,
                debt: None,
            },
        ],
        mark: "Ft",
        spot: (12, 24),
    },
    Token {
        name: "Fera",
        game_master: true,
        wits: 2,
        alertness: 4,
        dexterity: 6,
        initiative: 8,
        enters: None,
        actions: &[
            Action {
                decl: 12,
                what: "mordida",
                target: Some("Arqueiro"),
                windup: 1,
                recovery: 3,
                debt: None,
            },
            Action {
                decl: 17,
                what: "mordida",
                target: Some("Arqueiro"),
                windup: 1,
                recovery: 3,
                debt: None,
            },
        ],
        mark: "Fe",
        spot: (42, 76),
    },
    Token {
        name: "Bandido",
        game_master: true,
        wits: 4,
        alertness: 4,
        dexterity: 5,
        initiative: 10,
        enters: Some(15),
        actions: &[Action {
            decl: 15,
            what: "adaga",
            target: Some("Arqueiro"),
            windup: 1,
            recovery: 3,
            debt: None,
        }],
        mark: "B",
        spot: (80, 70),
    },
];

/// O que se sabe da peça no Tick `t`, olhando do Tick `now`: a parte do tempo, a ação (índice) e se é o que
/// ela acabou de declarar agora (a prévia, em tracejado). O que ela ainda não declarou aparece como livre.
pub fn phase_at(p: &Token, t: i32, now: i32) -> (TimingPhase, Option<usize>, bool) {
    if let Some(tick) = p.enters
        && t < tick
    {
        return (TimingPhase::OutOfCombat, None, false);
    }
    for (i, a) in p.actions.iter().enumerate() {
        if a.decl > now || t < a.decl {
            continue;
        }
        let ghost = a.decl == now;
        if t < a.blow() {
            return (TimingPhase::Windup, Some(i), ghost);
        }
        if t == a.blow() {
            return (TimingPhase::Blow, Some(i), ghost);
        }
        if t <= a.end() {
            return (TimingPhase::Recovery, Some(i), ghost);
        }
        if let Some(d) = &a.debt
            && d.at <= now
            && t <= a.end() + d.ticks
        {
            return (TimingPhase::Debt, Some(i), ghost);
        }
    }
    (TimingPhase::Idle, None, false)
}

/// O Tick em que a peça fica livre de novo, olhando do Tick `now` (`None` se já está livre ou fora).
fn free_at(p: &Token, now: i32) -> Option<i32> {
    let (ph, act, _) = phase_at(p, now, now);
    let a = &p.actions[act?];
    match ph {
        TimingPhase::OutOfCombat | TimingPhase::Idle => None,
        _ => Some(
            a.end()
                + a.debt
                    .as_ref()
                    .filter(|d| d.at <= now)
                    .map_or(0, |d| d.ticks)
                + 1,
        ),
    }
}

/// A ordem de declarar de quem já está na briga, do livro: Raciocínio + Prontidão, e no empate o Raciocínio,
/// depois a Destreza, depois a iniciativa (sempre do menor para o maior), depois sorteio. O ensaio não sorteia:
/// os dados inventados não empatam até a iniciativa.
pub fn declare_key(t: &Token) -> (i32, i32, i32, i32) {
    (t.wits + t.alertness, t.wits, t.dexterity, t.initiative)
}

/// Quem declara no Tick `now`, na ordem: quem está entrando antes, em bloco, pela iniciativa; depois quem está
/// livre, do menor Raciocínio + Prontidão para o maior.
pub fn declarers(now: i32) -> Vec<&'static Token> {
    let declares = |p: &Token| p.actions.iter().any(|a| a.decl == now);
    let mut entering: Vec<&Token> = TOKENS
        .iter()
        .filter(|p| p.enters == Some(now) && declares(p))
        .collect();
    entering.sort_by_key(|p| p.initiative);
    let mut rest: Vec<&Token> = TOKENS
        .iter()
        .filter(|p| p.enters != Some(now) && declares(p))
        .collect();
    // a chave e a cadeia de desempate do livro: R+P, Raciocínio, Destreza, iniciativa
    rest.sort_by_key(|p| declare_key(p));
    entering.extend(rest);
    entering
}

fn act_text(a: &Action) -> String {
    match a.target {
        Some(t) => format!("{} contra {}", a.what, with_article(t)),
        None => format!("{}, alvo escondido até resolver", a.what),
    }
}

fn with_article(name: &str) -> String {
    let fem = matches!(name, "Guerreira" | "Feiticeira" | "Fera");
    format!("{} {name}", if fem { "a" } else { "o" })
}

fn side(p: &Token) -> &'static str {
    if p.game_master { "mestre" } else { "jogador" }
}

/// A nota embaixo do nome, na fita por peça: o lado e a chave de declarar que vale no Tick.
fn who_note(p: &Token, now: i32) -> String {
    match p.enters {
        Some(t) if now <= t => format!("{} · entra no {t} (iniciativa {})", side(p), p.initiative),
        _ => format!("{} · R+P {}", side(p), p.wits + p.alertness),
    }
}

fn join_names(list: &[&Token]) -> String {
    let names: Vec<&str> = list.iter().map(|p| p.name).collect();
    match names.len() {
        0 => String::new(),
        1 => names[0].to_string(),
        n => format!("{} e {}", names[..n - 1].join(", "), names[n - 1]),
    }
}

fn in_phase(now: i32, ph: TimingPhase) -> Vec<&'static Token> {
    TOKENS
        .iter()
        .filter(|p| {
            let (x, _, ghost) = phase_at(p, now, now);
            x == ph && !ghost
        })
        .collect()
}

/// A fila do Tick `now`: quem declara e em que ordem, e o resto do Tick.
fn queue(now: i32) -> impl IntoView {
    let order = declarers(now);
    let items = order
        .iter()
        .enumerate()
        .filter_map(|(i, p)| {
            let a = p.actions.iter().find(|a| a.decl == now)?;
            let key = match p.enters {
                Some(t) if t == now => format!("entrando, iniciativa {}", p.initiative),
                _ => format!("R+P {}", p.wits + p.alertness),
            };
            let entering = p.enters == Some(now);
            Some(view! {
                <li>
                    <span class="fita-ordem">{format!("{}º", i + 1)}</span>
                    " "<strong>{p.name}</strong>
                    {format!(" ({}) · ", side(p))}
                    {entering.then(|| view! { <span class="fita-entrando">"entrando"</span>" · " })}
                    {key}" · "{act_text(a)}
                </li>
            })
        })
        .collect_view();
    let blows = in_phase(now, TimingPhase::Blow);
    let windup = in_phase(now, TimingPhase::Windup);
    let recovery = in_phase(now, TimingPhase::Recovery);
    let debt = in_phase(now, TimingPhase::Debt);
    let blow_text = match blows.len() {
        0 => "nenhum".to_string(),
        1 => blows[0].name.to_string(),
        _ => format!("{} (no mesmo Tick, resolvem juntos)", join_names(&blows)),
    };
    view! {
        <section class="fita-fila" aria-label=format!("A fila do Tick {now}")>
            <h3>{format!("Tick {now}: quem declara, nesta ordem")}</h3>
            <ol class="fita-declara">{items}</ol>
            <p class="fita-regra">
                <strong>"Tudo começa junto; resolve na ordem inversa da declaração, mas todos com o retrato do fim das declarações: o ferimento, a condição, a queda, a posição e a Guarda sob pressão que nascem neste Tick só valem do próximo em diante (N6), fora a interposição e o desvio de área, que valem no Tick do Golpe."</strong>
            </p>
            <p class="fita-regra muted">
                "A declaração é aberta: quem declara depois vê o que já foi declarado. O alvo de tiro, arremesso e Arte fica escondido até resolver."
            </p>
            <ul class="fita-resto">
                <li><span class="fita-chip fita-golpe">"Golpe neste Tick"</span>" "{blow_text}</li>
                {(!windup.is_empty()).then(|| view! {
                    <li><span class="fita-chip fita-preparo">"Preparo"</span>" "{join_names(&windup)}": não reage; pode desistir, e pode ser interrompido."</li>
                })}
                {(!recovery.is_empty()).then(|| view! {
                    <li><span class="fita-chip fita-recuperacao">"Recuperação"</span>" "{join_names(&recovery)}": não pode desistir; pode pagar uma ação fora de hora, que vira dívida."</li>
                })}
                {(!debt.is_empty()).then(|| {
                    let why: Vec<String> = debt
                        .iter()
                        .filter_map(|p| p.actions.iter().find_map(|a| a.debt.as_ref()).map(|d| format!("{} {} ({} Ticks)", p.name, d.why, d.ticks)))
                        .collect();
                    view! { <li><span class="fita-chip fita-divida">"dívida"</span>" "{why.join("; ")}"."</li> }
                })}
            </ul>
        </section>
    }
}

/// Os Ticks da fita, em volta do atual.
fn window(now: i32) -> std::ops::RangeInclusive<i32> {
    (now - PAST)..=(now + AHEAD)
}

/// Variação A: uma linha por peça, os Ticks na horizontal, um bloco por trecho (nunca uma célula por Tick).
fn by_piece(now: i32) -> impl IntoView {
    let ticks: Vec<i32> = window(now).collect();
    let head = ticks
        .iter()
        .enumerate()
        .map(|(i, t)| {
            let class = match t.cmp(&now) {
                std::cmp::Ordering::Less => "fita-n fita-passado",
                std::cmp::Ordering::Equal => "fita-n fita-agora-n",
                std::cmp::Ordering::Greater => "fita-n",
            };
            view! { <span class=class style=format!("grid-column: {}", i + 2)>{t.to_string()}</span> }
        })
        .collect_view();
    let rows = TOKENS
        .iter()
        .map(|p| {
            let mut runs: Vec<(TimingPhase, Option<usize>, bool, bool, usize, usize)> = Vec::new();
            for (i, t) in ticks.iter().enumerate() {
                let (ph, act, ghost) = phase_at(p, *t, now);
                let past = *t < now;
                match runs.last_mut() {
                    Some(r) if r.0 == ph && r.1 == act && r.2 == ghost && r.3 == past && ph != TimingPhase::Blow => r.5 += 1,
                    _ => runs.push((ph, act, ghost, past, i, 1)),
                }
            }
            let blocks = runs
                .into_iter()
                .map(|(ph, _, ghost, past, start, len)| {
                    let mut class = format!("fita-bloco fita-{}", ph.class());
                    if ghost {
                        class.push_str(" fita-previa");
                    }
                    if past {
                        class.push_str(" fita-passado");
                    }
                    let text = match ph {
                        TimingPhase::OutOfCombat => "fora".to_string(),
                        TimingPhase::Idle => "livre".to_string(),
                        TimingPhase::Blow => "⚔".to_string(),
                        _ if len >= 2 => format!("{} {len}", ph.name()),
                        _ => ph.letter().to_string(),
                    };
                    let title = if ghost { format!("{} (declarado agora)", ph.name()) } else { ph.name().to_string() };
                    view! {
                        <span class=class style=format!("grid-column: {} / span {len}", start + 2) title=title>{text}</span>
                    }
                })
                .collect_view();
            let now_col = usize::try_from(now - ticks[0]).unwrap_or(0) + 2;
            view! {
                <div class="fita-linha">
                    <span class="fita-quem">
                        <strong>{p.name}</strong>
                        <small>{who_note(p, now)}</small>
                    </span>
                    <span class="fita-agora" style=format!("grid-column: {now_col}") aria-hidden="true"></span>
                    {blocks}
                </div>
            }
        })
        .collect_view();
    view! {
        <div class="fita-rolagem">
            <div class="fita-pecas" role="img" aria-label=format!("A fita por peça, do Tick {} ao {}", ticks[0], ticks[ticks.len() - 1])>
                <div class="fita-linha fita-cabeca">
                    <span class="fita-quem">"Tick"</span>
                    {head}
                </div>
                {rows}
            </div>
        </div>
    }
}

/// Variação B: uma coluna por Tick, com o que acontece nele.
fn by_tick(now: i32) -> impl IntoView {
    let cols = (now..=now + 5)
        .map(|t| {
            let mut events: Vec<(&'static str, String)> = Vec::new();
            if t == now {
                for (i, p) in declarers(now).iter().enumerate() {
                    events.push(("livre", format!("{}º declara: {}", i + 1, p.name)));
                }
            }
            for p in TOKENS {
                if t > now && p.enters == Some(t) {
                    events.push(("fora", format!("entra: {}", p.name)));
                }
                let (ph, act, _) = phase_at(p, t, now);
                if let (TimingPhase::Blow, Some(i)) = (ph, act) {
                    let a = &p.actions[i];
                    let target = a.target.map_or_else(|| "alvo escondido".to_string(), |x| format!("em {x}"));
                    events.push(("golpe", format!("Golpe: {} ({target})", p.name)));
                }
                if t > now && ph == TimingPhase::Idle && phase_at(p, t - 1, now).0 != TimingPhase::Idle {
                    events.push(("livre", format!("fica livre: {}", p.name)));
                }
            }
            let busy = |want: TimingPhase| {
                TOKENS
                    .iter()
                    .filter(|p| phase_at(p, t, now).0 == want)
                    .map(|p| p.name)
                    .collect::<Vec<_>>()
                    .join(", ")
            };
            let rest = [TimingPhase::Windup, TimingPhase::Recovery, TimingPhase::Debt]
                .into_iter()
                .filter_map(|ph| {
                    let who = busy(ph);
                    (!who.is_empty()).then(|| format!("{}: {who}", ph.name()))
                })
                .collect::<Vec<_>>()
                .join(" · ");
            let empty = events.is_empty();
            let class = if t == now { "fita-coluna fita-coluna-agora" } else { "fita-coluna" };
            view! {
                <div class=class>
                    <h4>{if t == now { format!("Tick {t} (agora)") } else { format!("Tick {t}") }}</h4>
                    <ul>
                        {events
                            .into_iter()
                            .map(|(cls, text)| view! { <li class=format!("fita-ev fita-{cls}")>{text}</li> })
                            .collect_view()}
                        {empty.then(|| view! { <li class="fita-ev muted">"nada começa nem bate"</li> })}
                    </ul>
                    <p class="fita-ocupados muted">{rest}</p>
                </div>
            }
        })
        .collect_view();
    view! { <div class="fita-rolagem"><div class="fita-colunas">{cols}</div></div> }
}

/// Variação C: a fila compacta sobre o tabuleiro: cada peça com a marca do que faz agora.
fn on_board(now: i32) -> impl IntoView {
    let order = declarers(now);
    let lines = order
        .iter()
        .filter_map(|p| {
            let a = p.actions.iter().find(|a| a.decl == now)?;
            let target = TOKENS.iter().find(|q| Some(q.name) == a.target)?;
            Some(view! {
                <line
                    x1=p.spot.0.to_string()
                    y1=p.spot.1.to_string()
                    x2=target.spot.0.to_string()
                    y2=target.spot.1.to_string()
                    class="fita-rastro"
                ></line>
            })
        })
        .collect_view();
    let tokens = TOKENS
        .iter()
        .map(|p| {
            let (ph, act, ghost) = phase_at(p, now, now);
            let place = order.iter().position(|q| q.name == p.name);
            let mark = match (ph, place) {
                (TimingPhase::OutOfCombat, _) => format!("entra no {}", p.enters.unwrap_or(0)),
                (_, Some(i)) => format!("{}º a declarar", i + 1),
                (TimingPhase::Idle, None) => "livre".to_string(),
                (TimingPhase::Windup, _) => {
                    format!(
                        "Preparo · golpe no {}",
                        act.map_or(0, |i| p.actions[i].blow())
                    )
                }
                (TimingPhase::Blow, _) => "Golpe agora".to_string(),
                (TimingPhase::Recovery | TimingPhase::Debt, _) => {
                    format!(
                        "{} · livre no {}",
                        ph.name(),
                        free_at(p, now).unwrap_or(now)
                    )
                }
            };
            let class = format!(
                "fita-peca fita-{}{}{}",
                if place.is_some() { "livre" } else { ph.class() },
                if ghost { " fita-previa" } else { "" },
                if p.game_master { " fita-mestre" } else { "" }
            );
            view! {
                <div class=class style=format!("left: {}%; top: {}%", p.spot.0, p.spot.1)>
                    <span class="fita-ficha" aria-hidden="true">{p.mark}</span>
                    <span class="fita-nome">{p.name}</span>
                    <span class="fita-marca">{mark}</span>
                </div>
            }
        })
        .collect_view();
    let strip = if order.is_empty() {
        "ninguém declara".to_string()
    } else {
        order
            .iter()
            .enumerate()
            .map(|(i, p)| format!("{}º {}", i + 1, p.name))
            .collect::<Vec<_>>()
            .join(" → ")
    };
    view! {
        <p class="fita-faixa">
            <strong>{format!("Tick {now} · declaram: ")}</strong>{strip}
            " · tudo começa junto; o que nasce neste Tick (ferimento, queda, posição, Guarda) só vale no próximo"
        </p>
        <div class="fita-rolagem">
            <div class="fita-tabuleiro" role="img" aria-label=format!("O tabuleiro no Tick {now}, com a marca de cada peça")>
                <svg class="fita-rastros" viewBox="0 0 100 100" preserveAspectRatio="none" aria-hidden="true">{lines}</svg>
                {tokens}
            </div>
        </div>
    }
}

/// Um quadro pronto: a fila e as três variações no Tick `now`.
fn frame(now: i32) -> impl IntoView {
    view! {
        <div class="fita-quadro" data-t=now.to_string()>
            {queue(now)}
            <section class="fita-variacao" data-variacao="a">
                <h3>"Variação A: fita por peça"</h3>
                <p class="muted">"Uma linha por peça; os Ticks na horizontal; a coluna com contorno é o agora, e os dois Ticks à esquerda já passaram."</p>
                {by_piece(now)}
            </section>
            <section class="fita-variacao" data-variacao="b">
                <h3>"Variação B: fita por Tick"</h3>
                <p class="muted">"Uma coluna por Tick, com o que começa e o que bate nele; embaixo, quem está ocupado."</p>
                {by_tick(now)}
            </section>
            <section class="fita-variacao" data-variacao="c">
                <h3>"Variação C: fila sobre o tabuleiro"</h3>
                <p class="muted">"A fila numa faixa só, e cada peça com a marca do que faz agora; a linha fina é o alvo declarado de corpo a corpo (o rastro)."</p>
                {on_board(now)}
            </section>
        </div>
    }
}

/// `grid/fita/`.
#[component]
pub fn FitaPage() -> impl IntoView {
    let steps = TICKS
        .iter()
        .enumerate()
        .map(|(i, t)| {
            let id = format!("fita-t{t}");
            view! {
                <input type="radio" name="fita-tick" class="fita-radio" id=id.clone() checked={i == 0}/>
                <label for=id class="btn fita-passo">{format!("Tick {t}")}</label>
            }
        })
        .collect_view();
    let frames = TICKS.iter().map(|t| frame(*t)).collect_view();
    view! {
        <h1>{TITLE}</h1>
        <p class="grid-aviso" role="note">
            <strong>"Versão de teste."</strong>
            " Um ensaio de papel: os dados são inventados e fixos, e nada aqui roda o motor."
        </p>
        <p class="lead">"Seis peças num combate pelo Tick simultâneo. A pergunta é uma só: olhando a fita, dá para dizer quem age no próximo Tick? Passe os Ticks pelos botões e compare as três maneiras de desenhar."</p>
        <section class="fita-legenda" aria-label="Legenda">
            <h2>"Legenda"</h2>
            <ul>
                <li><span class="fita-chip fita-preparo">"Preparo"</span>" listrado: a ação está carregando; quem está nele não reage, pode desistir e pode ser interrompido."</li>
                <li><span class="fita-chip fita-golpe">"⚔ Golpe"</span>" cheio: o Tick em que a ação bate (sempre 1 Tick)."</li>
                <li><span class="fita-chip fita-recuperacao">"Recuperação"</span>" lisa: depois do Golpe; não dá para desistir."</li>
                <li><span class="fita-chip fita-divida">"dívida"</span>" contorno vermelho: o tempo que uma ação fora de hora, paga na Recuperação, empurrou para depois."</li>
                <li><span class="fita-chip fita-livre">"livre"</span>": sem ação; quem está livre declara no Tick."</li>
                <li><span class="fita-chip fita-previa">"tracejado"</span>": o que a peça acabou de declarar neste Tick (a ação começa nele mesmo)."</li>
            </ul>
            <p class="muted">"A ordem de declarar: quem ainda está entrando declara antes, em bloco, pela iniciativa rolada; depois quem está livre, do menor Raciocínio + Prontidão (R+P) para o maior; no empate, o menor Raciocínio, depois a menor Destreza, depois a menor iniciativa, depois sorteio. Os tempos são os da tabela do livro: espada leve e adaga 1/1/3 (Leve), machado pesado 3/1/3, arco curto 4/1/1 (mirar 1 Tick soma 1 ao Preparo), Arte 3/1/1. A Fera não tem ficha: a mordida dela é inventada, com o tempo de uma arma Leve (1/1/3). A iniciativa de cada peça cabe no 1d6 + R + P do livro."</p>
        </section>
        <div class="fita">
            {steps}
            <div class="fita-quadros">{frames}</div>
        </div>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn token(name: &str) -> &'static Token {
        TOKENS.iter().find(|p| p.name == name).expect("peça")
    }

    #[test]
    fn the_phases_follow_the_table() {
        // a Guerreira declara no 14 (N1): Preparo no 14, Golpe no 15, Recuperação do 16 ao 18, livre no 19
        let g = token("Guerreira");
        assert_eq!(phase_at(g, 14, 14), (TimingPhase::Windup, Some(1), true));
        assert_eq!(phase_at(g, 15, 15).0, TimingPhase::Blow);
        assert_eq!(phase_at(g, 18, 15).0, TimingPhase::Recovery);
        assert_eq!(phase_at(g, 19, 15).0, TimingPhase::Idle);
        // a Feiticeira: Golpe no 12, Recuperação no 13, dívida no 14 e no 15
        let f = token("Feiticeira");
        assert_eq!(phase_at(f, 13, 14).0, TimingPhase::Recovery);
        assert_eq!(phase_at(f, 15, 14).0, TimingPhase::Debt);
        assert_eq!(free_at(f, 14), Some(16));
        // o que ainda não foi declarado aparece como livre
        assert_eq!(phase_at(f, 17, 15).0, TimingPhase::Idle);
        assert_eq!(phase_at(f, 17, 16).0, TimingPhase::Windup);
        // quem está entrando fica fora até entrar
        assert_eq!(
            phase_at(token("Bandido"), 14, 14).0,
            TimingPhase::OutOfCombat
        );
    }

    #[test]
    fn who_declares_goes_by_entry_then_reasoning_and_readiness() {
        let names = |t| declarers(t).iter().map(|p| p.name).collect::<Vec<_>>();
        assert_eq!(names(14), ["Ogro", "Guerreira"], "R+P 4 antes de 9");
        assert_eq!(names(15), ["Bandido"]);
        assert_eq!(names(16), ["Feiticeira"]);
        assert_eq!(names(17), ["Fera"]);
        // cada peça livre num quadro declara nele (nenhuma fica livre sem declarar)
        for t in TICKS {
            for p in TOKENS {
                let (ph, _, ghost) = phase_at(p, t, t);
                assert!(
                    ph != TimingPhase::Idle,
                    "{} livre no {t} sem declarar",
                    p.name
                );
                if ghost {
                    assert!(declarers(t).iter().any(|q| q.name == p.name));
                }
            }
        }
    }

    #[test]
    fn the_tie_goes_by_wits_then_dexterity_then_initiative() {
        let base = token("Guerreira");
        let with = |wits, alertness, dexterity, initiative| Token {
            wits,
            alertness,
            dexterity,
            initiative,
            ..*base
        };
        // R+P igual (9): decide o Raciocínio; depois a Destreza; depois a iniciativa
        assert!(declare_key(&with(3, 6, 9, 9)) < declare_key(&with(4, 5, 1, 1)));
        assert!(declare_key(&with(4, 5, 2, 9)) < declare_key(&with(4, 5, 3, 1)));
        assert!(declare_key(&with(4, 5, 3, 1)) < declare_key(&with(4, 5, 3, 2)));
    }

    #[test]
    fn the_invented_data_never_needs_the_draw() {
        let mut keys: Vec<_> = TOKENS.iter().map(declare_key).collect();
        keys.sort_unstable();
        keys.dedup();
        assert_eq!(
            keys.len(),
            TOKENS.len(),
            "duas peças empatam até a iniciativa"
        );
    }

    #[test]
    fn the_initiative_fits_one_d6_plus_wits_and_alertness() {
        // combate.md: Iniciativa = 1d6 + Raciocínio + Prontidão
        for t in TOKENS {
            let rp = t.wits + t.alertness;
            assert!(
                (rp + 1..=rp + 6).contains(&t.initiative),
                "{}: {} fora de {}..={}",
                t.name,
                t.initiative,
                rp + 1,
                rp + 6
            );
        }
    }

    #[test]
    fn two_blows_in_the_same_tick() {
        let blows: Vec<&str> = TOKENS
            .iter()
            .filter(|p| phase_at(p, 17, 17).0 == TimingPhase::Blow)
            .map(|p| p.name)
            .collect();
        assert_eq!(blows, ["Ogro", "Arqueiro"]);
    }
}
