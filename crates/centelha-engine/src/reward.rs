//! A conta da bolsa de um trabalho pontual (`src/lib/recompensa.ts` do site atual) e os textos que a
//! calculadora escreve com ela (o recibo passo a passo, a linha da bolsa, a estimativa de um confronto).
//!
//! `Bolsa = Valor por pessoa × Semanas × Tarefa × Risco × Pessoas`, com o Valor por pessoa, por semana, do
//! desafio do trabalho (o do pior confronto que o grupo precisa vencer), da Dificuldade dos testes
//! decisivos, ou do maior dos dois. É um guia para o Mestre, e não regra de mundo. Nenhum número da regra
//! mora aqui: a tabela de desafio, a de Habilidade, os multiplicadores e a régua de arredondamento vêm de
//! `recompensas.json` ([`centelha_data::RewardParams`]).
//!
//! A conta é exata e repete a do JavaScript conta por conta (a ordem dos produtos, o `Math.round`, o `**`,
//! o `Math.log2`), e as mensagens de erro são as do `Error` da fonte (a calculadora as mostra).
//! TOLERÂNCIA da fonte: a tabela de desafio do 4 em diante vale até existir onde gastar o topo dela
//! (G73); a conta por equivalentes vale até a bancada medir o bando com a Regra de Horda (B18).

use std::fmt::Write as _;

use centelha_data::{ChallengeRow, Job, Multiplier, RewardParams, Rounding, SkillRow};

use crate::js;
use crate::pt_number::pt_number;

/// O erro da conta, com o texto que a calculadora mostra ("Sem bolsa: ...").
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RewardError(pub String);

impl std::fmt::Display for RewardError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for RewardError {}

fn n(x: f64) -> String {
    js::number_to_string(x)
}

/// `arred`: a régua de arredondamento: o meio sobe, no passo da faixa (mínimo 1 na primeira).
pub fn round_purse(pc: f64, rounding: &[Rounding]) -> Result<f64, RewardError> {
    for r in rounding {
        if r.below.is_none_or(|b| pc < b) {
            let v = (pc / r.step + 0.5).floor() * r.step;
            #[expect(clippy::float_cmp, reason = "repete o `passo === 1` da fonte")]
            let unit = r.step == 1.0;
            return Ok(if unit { js::max(1.0, v) } else { v });
        }
    }
    Err(RewardError(
        "régua de arredondamento sem faixa final".into(),
    ))
}

/// `desafioMaximo`: o maior desafio da tabela. Acima dele não há valor.
pub fn max_challenge(p: &RewardParams) -> f64 {
    p.challenges
        .iter()
        .fold(f64::NEG_INFINITY, |m, c| js::max(m, c.challenge))
}

fn find_challenge(rows: &[ChallengeRow], challenge: f64) -> Option<&ChallengeRow> {
    #[expect(
        clippy::float_cmp,
        reason = "repete o `===` da fonte: só há degraus exatos"
    )]
    rows.iter().find(|r| r.challenge == challenge)
}

/// `valorDoDesafio`: o valor, por pessoa e por semana, de um desafio inteiro ou de meio degrau, pela
/// tabela; fora dela (acima do último, meio degrau sem vizinho, negativo, outra fração), erro.
pub fn challenge_value(challenge: f64, p: &RewardParams) -> Result<f64, RewardError> {
    find_challenge(&p.challenges, challenge)
        .or_else(|| find_challenge(&p.halves, challenge))
        .map(|r| r.price.pc)
        .ok_or_else(|| {
            RewardError(format!(
                "a tabela de desafio vai de 0 a {}: desafio {} não tem valor",
                n(max_challenge(p)),
                n(challenge)
            ))
        })
}

/// Como a Dificuldade achou o valor: abaixo do primeiro degrau (o piso), num degrau, ou entre dois
/// (interpolação geométrica dos vizinhos, arredondada).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SkillHow {
    Floor,
    Step,
    Between,
}

/// `valorDaPericia`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SkillValue {
    pub pc: f64,
    pub challenge: Option<f64>,
    pub how: SkillHow,
    pub from: SkillRow,
    pub to: SkillRow,
}

/// `valorDaPericia`: o valor de uma Dificuldade pela tabela de Habilidade: no degrau, o dele; entre dois
/// degraus, a interpolação geométrica dos vizinhos, arredondada pela régua; abaixo do primeiro, o piso;
/// acima do último (o desafio 9), erro, sem extrapolar.
pub fn skill_value(difficulty: f64, p: &RewardParams) -> Result<SkillValue, RewardError> {
    let rows = &p.skill;
    if !difficulty.is_finite() || difficulty < 0.0 {
        return Err(RewardError(format!(
            "Dificuldade {} não tem valor",
            n(difficulty)
        )));
    }
    let first = rows[0];
    if difficulty < first.from {
        return Ok(SkillValue {
            pc: first.price.pc,
            challenge: first.challenge,
            how: SkillHow::Floor,
            from: first,
            to: first,
        });
    }
    if let Some(inside) = rows
        .iter()
        .find(|r| difficulty >= r.from && difficulty <= r.to)
    {
        return Ok(SkillValue {
            pc: inside.price.pc,
            challenge: inside.challenge,
            how: SkillHow::Step,
            from: *inside,
            to: *inside,
        });
    }
    let Some(next) = rows.iter().position(|r| r.from > difficulty) else {
        let last = rows[rows.len() - 1];
        return Err(RewardError(format!(
            "a tabela de perícia vai até a Dificuldade {} (desafio {}): {} não tem valor",
            n(last.to),
            last.challenge.map_or_else(|| "null".to_owned(), n),
            n(difficulty)
        )));
    };
    let (lower, upper) = (rows[next - 1], rows[next]);
    let frac = (difficulty - lower.to) / (upper.from - lower.to);
    let pc = round_purse(
        lower.price.pc * js::pow(upper.price.pc / lower.price.pc, frac),
        &p.rounding,
    )?;
    Ok(SkillValue {
        pc,
        challenge: None,
        how: SkillHow::Between,
        from: lower,
        to: upper,
    })
}

/// Uma linha do confronto, como o Mestre a digita: quantas criaturas de um desafio.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EncounterLine {
    pub challenge: f64,
    pub quantity: f64,
}

/// `desafioDoEncontro`: a estimativa do desafio de um confronto com várias criaturas.
#[derive(Debug, Clone, PartialEq)]
pub struct Encounter {
    /// As linhas com criatura, com os equivalentes de cada criatura e da linha.
    pub lines: Vec<(EncounterLine, f64, f64)>,
    pub strongest: f64,
    pub equivalents: f64,
    pub magnitude: f64,
    pub challenge: f64,
    pub exact: f64,
}

/// `desafioDoEncontro`: a criatura no desafio da mais forte conta 1 equivalente, e cada desafio abaixo
/// divide por `divisor_por_desafio`, sem piso. O confronto sobe `desafio_por_dobra` a cada dobra dos
/// equivalentes, para baixo, nos degraus da Magnitude da Regra de Horda (1: +0; 2 a 3: +1/2; 4 a 7: +1...).
pub fn encounter_challenge(
    creatures: &[EncounterLine],
    p: &RewardParams,
) -> Result<Encounter, RewardError> {
    let lines: Vec<EncounterLine> = creatures
        .iter()
        .copied()
        .filter(|l| l.quantity > 0.0)
        .collect();
    if lines.is_empty() {
        return Err(RewardError("o confronto não tem criatura nenhuma".into()));
    }
    let strongest = lines
        .iter()
        .fold(f64::NEG_INFINITY, |m, l| js::max(m, l.challenge));
    let with_eq: Vec<(EncounterLine, f64, f64)> = lines
        .iter()
        .map(|l| {
            let each = js::pow(p.divisor_per_challenge, -(strongest - l.challenge));
            (*l, each, each * l.quantity)
        })
        .collect();
    let equivalents = with_eq.iter().fold(0.0, |s, l| s + l.2);
    // os equivalentes são somas de potências de 1/4, exatas em ponto flutuante; a folga só protege o log. O
    // `libm::log2` é o mesmo código no nativo e no WebAssembly (o `f64::log2` do std não é)
    let magnitude = (libm::log2(equivalents) + 1e-9).floor();
    Ok(Encounter {
        lines: with_eq,
        strongest,
        equivalents,
        magnitude,
        challenge: strongest + magnitude * p.challenge_per_doubling,
        exact: strongest + libm::log2(equivalents) * p.challenge_per_doubling,
    })
}

/// A entrada da conta (`EntradaRecompensa`).
#[derive(Debug, Clone, PartialEq)]
pub struct RewardEntry {
    /// O desafio do trabalho (de 0 a 9, inteiro ou meio degrau); sem confronto, `None`.
    pub challenge: Option<f64>,
    /// A Dificuldade dos testes decisivos; sem Habilidade, `None`. Com os dois, vale o maior.
    pub difficulty: Option<f64>,
    pub job: String,
    pub task: String,
    pub weeks: f64,
    pub travel_days: f64,
    pub risk: String,
    pub tone: String,
    /// "Outro ×": `None` vale 1.
    pub other: Option<f64>,
    /// Quantas o contratante decide pagar; `None` vale `pessoas_padrao`.
    pub people: Option<f64>,
    /// Quantas vão de fato: só divide a bolsa na Parte por pessoa.
    pub group: f64,
}

/// Qual dos dois caminhos deu o valor.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RewardPath {
    Challenge,
    Skill,
}

/// O que a conta devolve, com cada passo.
#[derive(Debug, Clone, PartialEq)]
pub struct Reward {
    pub challenge: Option<f64>,
    pub difficulty: Option<f64>,
    pub skill: Option<SkillValue>,
    pub challenge_value: Option<f64>,
    pub skill_value: Option<f64>,
    pub path: RewardPath,
    /// O valor por pessoa, por semana.
    pub value: f64,
    /// O desafio que conta para as frases de pagamento.
    pub challenge_used: Option<f64>,
    pub provisional: bool,
    pub weeks: f64,
    pub job: Job,
    pub task: Multiplier,
    pub risk: Multiplier,
    pub tone: Multiplier,
    pub other: f64,
    pub people: f64,
    pub exact: f64,
    pub purse: f64,
    pub per_person: f64,
    pub leftover: f64,
}

fn find<'a, T>(
    list: &'a [T],
    id: &str,
    of: impl Fn(&T) -> &str,
    what: &str,
) -> Result<&'a T, RewardError> {
    list.iter()
        .find(|x| of(x) == id)
        .ok_or_else(|| RewardError(format!("{what} desconhecido: {id}")))
}

/// `calcularRecompensa`.
pub fn calculate(e: &RewardEntry, p: &RewardParams) -> Result<Reward, RewardError> {
    let job = find(&p.jobs, &e.job, |j| &j.id, "tipo de trabalho")?;
    let task = find(
        &job.tasks,
        &e.task,
        |t| &t.id,
        &format!("tarefa de {}", job.name),
    )?;
    let risk = find(&p.risks, &e.risk, |r| &r.id, "risco")?;
    let tone = find(&p.tones, &e.tone, |t| &t.id, "tom")?;
    let other = e.other.unwrap_or(1.0);
    if e.challenge.is_none() && e.difficulty.is_none() {
        return Err(RewardError(
            "o trabalho precisa de um desafio, de uma Dificuldade, ou dos dois".into(),
        ));
    }
    // o confronto vale o da tabela no desafio (meio degrau pela média geométrica dos vizinhos); a
    // Habilidade, o do degrau da Dificuldade; com os dois, vale o maior
    let challenge_value = e.challenge.map(|c| challenge_value(c, p)).transpose()?;
    let skill = e.difficulty.map(|d| skill_value(d, p)).transpose()?;
    let skill_pc = skill.map(|s| s.pc);
    let path = if skill_pc.is_some_and(|s| challenge_value.is_none_or(|c| s > c)) {
        RewardPath::Skill
    } else {
        RewardPath::Challenge
    };
    let value = match path {
        RewardPath::Skill => skill_pc.unwrap_or(f64::NAN),
        RewardPath::Challenge => challenge_value.unwrap_or(f64::NAN),
    };
    let challenge_used = match path {
        RewardPath::Skill => skill.and_then(|s| s.challenge),
        RewardPath::Challenge => e.challenge,
    };
    // a semana tem `dias_semana` dias, e conta metade da viagem de ida e volta
    let weeks = js::max(1.0, e.weeks) + js::max(0.0, e.travel_days) / 2.0 / p.days_per_week;
    let people = e.people.unwrap_or(p.default_people);
    let exact = value * tone.mult * weeks * task.mult * risk.mult * other * people;
    let purse = round_purse(exact, &p.rounding)?;
    // a Parte por pessoa arredonda para baixo, e o que sobra fica explícito: as partes nunca somam mais que a bolsa
    let group = js::max(1.0, e.group);
    let per_person = (purse / group).floor();
    let leftover = purse - per_person * group;
    let provisional = challenge_used.is_some_and(|c| c >= p.provisional_from);
    Ok(Reward {
        challenge: e.challenge,
        difficulty: e.difficulty,
        skill,
        challenge_value,
        skill_value: skill_pc,
        path,
        value,
        challenge_used,
        provisional,
        weeks,
        job: job.clone(),
        task: task.clone(),
        risk: risk.clone(),
        tone: tone.clone(),
        other,
        people,
        exact,
        purse,
        per_person,
        leftover,
    })
}

// ------------------------------------------------------------ os textos da calculadora

/// `pc`: o número sem casas e " pc".
fn pc(x: f64) -> String {
    format!("{} pc", pt_number(x, 0, 0))
}

/// `m` e `des`: até duas casas.
fn two(x: f64) -> String {
    pt_number(x, 0, 2)
}

/// `faixa`: "13" num degrau de uma Dificuldade, "13-15" num de várias.
fn range_text(s: &SkillRow) -> String {
    #[expect(clippy::float_cmp, reason = "repete o `===` da fonte")]
    let one = s.from == s.to;
    if one {
        n(s.from)
    } else {
        format!("{}-{}", n(s.from), n(s.to))
    }
}

/// `x % 1` verdadeiro no JavaScript: com parte fracionária (e não `NaN`).
fn has_fraction(x: f64) -> bool {
    let r = x % 1.0;
    r != 0.0 && !r.is_nan()
}

/// O que a calculadora escreve sobre a bolsa: "Bolsa: 1.200 pc · Parte por pessoa (vão 4): 300 pc".
pub fn purse_line(r: &Reward, group: f64) -> String {
    let leftover = leftover_text(r);
    format!(
        "Bolsa: {} · Parte por pessoa (vão {}): {}{leftover}",
        pc(r.purse),
        n(js::max(1.0, group)),
        pc(r.per_person)
    )
}

fn leftover_text(r: &Reward) -> String {
    if r.leftover > 0.0 {
        format!(" (sobram {}, divida como quiser)", pc(r.leftover))
    } else {
        String::new()
    }
}

/// "Confronto: desafio 1, 95 pc" (com " (meio degrau)" nos meios degraus).
fn challenge_line(r: &Reward) -> Option<String> {
    r.challenge_value.map(|v| {
        let c = r.challenge.unwrap_or(f64::NAN);
        format!(
            "Confronto: desafio {}{}, {}",
            two(c),
            if has_fraction(c) {
                " (meio degrau)"
            } else {
                ""
            },
            pc(v)
        )
    })
}

/// "Habilidade: Dificuldade 15, degrau 15 (desafio 2), 95 pc".
fn skill_line(r: &Reward) -> Option<String> {
    r.skill.map(|s| {
        let how = match s.how {
            SkillHow::Step => format!(
                "degrau {}{}",
                range_text(&s.from),
                s.challenge
                    .map_or_else(String::new, |c| format!(" (desafio {})", two(c)))
            ),
            SkillHow::Floor => "abaixo do primeiro degrau, o piso".to_owned(),
            SkillHow::Between => format!(
                "entre os degraus {} ({}) e {} ({}), interpolada e arredondada",
                range_text(&s.from),
                pc(s.from.price.pc),
                range_text(&s.to),
                pc(s.to.price.pc)
            ),
        };
        format!(
            "Habilidade: Dificuldade {}, {how}, {}",
            two(r.difficulty.unwrap_or(f64::NAN)),
            pc(s.pc)
        )
    })
}

/// O recibo passo a passo (as linhas da lista), com `group` o "Quantos vão de fato" da entrada.
pub fn receipt(r: &Reward, entry: &RewardEntry, p: &RewardParams) -> Vec<String> {
    let group = js::max(1.0, entry.group);
    let leftover = leftover_text(r);
    let challenge_line = challenge_line(r);
    let skill_line = skill_line(r);
    let both = challenge_line.is_some() && skill_line.is_some();
    let mut items: Vec<String> = [challenge_line, skill_line].into_iter().flatten().collect();
    items.push(format!(
        "Valor por pessoa, por semana: {}{}",
        pc(r.value),
        if both {
            format!(
                ", o maior dos dois ({})",
                if r.path == RewardPath::Skill {
                    "a Habilidade"
                } else {
                    "o confronto"
                }
            )
        } else {
            String::new()
        }
    ));
    items.push(format!(
        "Semanas = trabalho {} + metade da viagem ({} dias ÷ 2 ÷ {}) = {}",
        pt_number(js::max(1.0, entry.weeks), 1, 1),
        pt_number(entry.travel_days, 0, 0),
        n(p.days_per_week),
        pt_number(r.weeks, 1, 1)
    ));
    items.push(format!(
        "Tom: {} ×{} · Tarefa: {}, {} ×{} · Risco: {} ×{} · Outro ×{}",
        r.tone.name,
        two(r.tone.mult),
        r.job.name,
        r.task.name,
        two(r.task.mult),
        r.risk.name,
        two(r.risk.mult),
        two(r.other)
    ));
    let exact_digits = usize::from(has_fraction(r.exact));
    items.push(format!(
        "Bolsa = {} × {} × {} × {} × {} × {} × {} pessoas = {} pc, arredondada: {}",
        pc(r.value),
        two(r.tone.mult),
        pt_number(r.weeks, 1, 1),
        two(r.task.mult),
        two(r.risk.mult),
        two(r.other),
        n(r.people),
        pt_number(r.exact, exact_digits, exact_digits),
        pc(r.purse)
    ));
    items.push(format!(
        "Parte por pessoa = {} ÷ {}, para baixo = {}{leftover}. O grupo que vai com mais ou menos gente divide o mesmo valor.",
        pc(r.purse),
        n(group),
        pc(r.per_person)
    ));
    items.push(
        "A bolsa paga o trabalho cumprido. Cumprir parte do trabalho não paga parte, a não ser que o Mestre decida."
            .to_owned(),
    );
    if r.provisional {
        items.push(format!(
            "O valor do desafio {} é provisório. Do desafio {} em diante a tabela é provisória até a revisão do valor das recompensas.",
            two(r.challenge_used.unwrap_or(f64::NAN)),
            n(p.provisional_from)
        ));
    }
    match r.challenge_used {
        Some(c) if c >= 5.0 => items.push(
            "A partir do desafio 5, a bolsa é paga em terra, título, direito ou favor, no valor da tabela."
                .to_owned(),
        ),
        Some(c) if c > 3.0 => items.push(
            "Acima do desafio 3, o Mestre pode pagar parte em favor, acesso ou objeto.".to_owned(),
        ),
        _ => {}
    }
    items
}

/// A recusa do desafio digitado que não está na tabela (a calculadora mostra "Sem bolsa: ..."); `None`
/// quando a tabela tem o valor. Um campo vazio chega como `NaN`.
pub fn challenge_refusal(challenge: f64, p: &RewardParams) -> Option<String> {
    if challenge_value(challenge, p).is_ok() {
        return None;
    }
    Some(format!(
        "a tabela de desafio vai de 0 a {}, em degraus inteiros e meios degraus entre eles, e o desafio {} não tem valor.",
        n(max_challenge(p)),
        if challenge.is_finite() {
            two(challenge)
        } else {
            "(vazio)".to_owned()
        }
    ))
}

/// O resultado da ajuda de estimar um confronto: o texto e, quando o desafio estimado está na tabela, ele
/// (o botão "usar como desafio do trabalho").
#[derive(Debug, Clone, PartialEq)]
pub struct Estimate {
    pub text: String,
    pub usable: Option<f64>,
}

/// A ajuda de estimar (`estimar`): cada linha é o desafio e a quantidade digitados (podem vir quebrados).
pub fn estimate(lines: &[EncounterLine], p: &RewardParams) -> Estimate {
    let max = max_challenge(p);
    let say = |text: String| Estimate { text, usable: None };
    if lines.iter().any(|l| {
        l.challenge.fract() != 0.0
            || !l.challenge.is_finite()
            || l.challenge < 0.0
            || l.challenge > max
    }) {
        return say(format!(
            "Cada criatura vai de desafio 0 a {}, em inteiros.",
            n(max)
        ));
    }
    let creatures: Vec<EncounterLine> = lines
        .iter()
        .map(|l| EncounterLine {
            challenge: l.challenge,
            quantity: if l.quantity.is_finite() {
                js::max(0.0, js::round(l.quantity))
            } else {
                0.0
            },
        })
        .collect();
    let Ok(enc) = encounter_challenge(&creatures, p) else {
        return say("O confronto não tem criatura nenhuma.".to_owned());
    };
    let known = challenge_value(enc.challenge, p).is_ok();
    let mut text = String::new();
    let _ = write!(
        text,
        "Equivalentes {} · Magnitude {} · desafio estimado {} + {} ÷ 2 = {} (exato {}){}",
        pt_number(enc.equivalents, 0, 4),
        n(enc.magnitude),
        n(enc.strongest),
        n(enc.magnitude),
        two(enc.challenge),
        pt_number(enc.exact, 2, 2),
        if known {
            ".".to_owned()
        } else {
            format!(", acima do fim da tabela ({}).", n(max))
        }
    );
    Estimate {
        text,
        usable: known.then_some(enc.challenge),
    }
}

/// A tabela "Quanto quem paga consegue juntar": o Livre por ano de cada faixa vezes cada urgência, em
/// `pc` com o ponto de milhar (o `toLocaleString('pt-BR')` sem opções, até 3 casas).
pub fn gather_text(pc_value: f64) -> String {
    format!(
        "{} pc",
        pt_number(pc_value, 0, crate::pt_number::DEFAULT_MAX_FRACTION)
    )
}
