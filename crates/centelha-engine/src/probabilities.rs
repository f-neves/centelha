//! As probabilidades da Área do Mestre (`src/pages/mestre.astro` do site atual): as chances das jogadas,
//! a régua da Dificuldade e o mapa de sucesso.
//!
//! São contas exatas, sem simulação: a distribuição da soma de `n` dados de seis faces por convolução, em
//! ponto flutuante de 64 bits e somando na ordem do laço da fonte (a paridade é exata), e as chances de
//! `>= X` e de `> D` como soma das massas. A página arredonda com `Math.round` (o meio sobe,
//! [`js::round`]). A Soma da jogada é Atributo mais Habilidade: de 2 (um dado) a 16 (oito dados), e os dados
//! saem de `⌊soma / 2⌋` com +2 fixo se a soma é ímpar.
//!
//! O site atual calcula tudo no build, e o Rust também: nada disto precisa ir ao WebAssembly (o motor só
//! entra num pacote pelo que a ilha chama).

use centelha_data::DifficultyStep;

use crate::js;

/// As Somas da página: de 2 a 16.
pub const SUMS: std::ops::RangeInclusive<u32> = 2..=16;
/// As Dificuldades do mapa: de 2 a 30.
pub const DIFFICULTIES: std::ops::RangeInclusive<u32> = 2..=30;
/// Os degraus da legenda do mapa: de 0% a 100%, de 5 em 5 (21 cores).
pub const LEGEND_STEPS: u32 = 21;

/// `distN`: a chance de cada total de `n` dados de seis faces (índice = total).
pub fn distribution(n: u32) -> Vec<f64> {
    let mut d = vec![1.0];
    for _ in 0..n {
        let mut next = vec![0.0; d.len() + 6];
        for (a, &mass) in d.iter().enumerate() {
            for face in 1..=6 {
                next[a + face] += mass / 6.0;
            }
        }
        d = next;
    }
    d
}

/// `totais`: os totais possíveis da jogada de Soma `sum` com a chance de cada um, em ordem (os de
/// chance zero ficam fora).
pub fn totals(sum: u32) -> Vec<(u32, f64)> {
    let n = sum / 2;
    let flat = if sum % 2 == 1 { 2 } else { 0 };
    distribution(n)
        .into_iter()
        .enumerate()
        .filter(|(_, p)| *p > 0.0)
        .map(|(s, p)| (u32::try_from(s).unwrap_or(u32::MAX) + flat, p))
        .collect()
}

/// `pGE`: a chance de tirar `x` ou mais.
pub fn at_least(sum: u32, x: i64) -> f64 {
    totals(sum).iter().fold(0.0, |p, &(v, pr)| {
        p + if i64::from(v) >= x { pr } else { 0.0 }
    })
}

/// `pSucesso`: a chance de passar da Dificuldade (total maior que ela).
pub fn success(sum: u32, difficulty: i64) -> f64 {
    totals(sum).iter().fold(0.0, |p, &(v, pr)| {
        p + if i64::from(v) > difficulty { pr } else { 0.0 }
    })
}

/// `dadosStr`: "3d6", ou "3d6 +2" com a soma ímpar.
pub fn dice_text(sum: u32) -> String {
    let n = sum / 2;
    if sum % 2 == 1 {
        format!("{n}d6 +2")
    } else {
        format!("{n}d6")
    }
}

/// A chance em porcentagem inteira (`Math.round(p * 100)`): de 0 a 100.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "a chance é de 0 a 1: a porcentagem arredondada cabe em u32"
)]
fn percent(p: f64) -> u32 {
    js::round(p * 100.0) as u32
}

/// O número da "Regra A": o `X` cuja chance de `>= X`, em porcentagem inteira, fica mais perto do alvo.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Target {
    pub x: u32,
    pub percent: u32,
    pub diff: f64,
}

/// `alvo`: o `X` entre o menor e o maior total cuja porcentagem arredondada fica mais perto de
/// `100 * chance`; no empate, o menor `X` (a maior chance).
pub fn target(sum: u32, chance: f64) -> Target {
    let t = totals(sum);
    let (lo, hi) = (t.first().map_or(0, |v| v.0), t.last().map_or(0, |v| v.0));
    let at = |x: u32| {
        let p = percent(at_least(sum, i64::from(x)));
        Target {
            x,
            percent: p,
            diff: (f64::from(p) - chance * 100.0).abs(),
        }
    };
    let mut best = at(lo);
    for x in lo + 1..=hi {
        let candidate = at(x);
        if candidate.diff < best.diff {
            best = candidate;
        }
    }
    best
}

/// Uma linha da tabela de probabilidades: a Soma, os dados e os números de 80%, 50% e 25%.
#[derive(Debug, Clone, PartialEq)]
pub struct ProbabilityRow {
    pub sum: u32,
    pub dice: String,
    pub p80: Target,
    pub p50: Target,
    pub p25: Target,
}

/// `probRows`.
pub fn probability_rows() -> Vec<ProbabilityRow> {
    SUMS.map(|s| ProbabilityRow {
        sum: s,
        dice: dice_text(s),
        p80: target(s, 0.8),
        p50: target(s, 0.5),
        p25: target(s, 0.25),
    })
    .collect()
}

/// Uma Dificuldade da régua com a chance de sucesso em porcentagem inteira.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RulerCell {
    pub difficulty: i64,
    pub percent: u32,
}

/// Uma linha da régua Fácil (×4/3), Média (×5/3) e Difícil (×2).
#[derive(Debug, Clone, PartialEq)]
pub struct RulerRow {
    pub sum: u32,
    pub dice: String,
    pub easy: RulerCell,
    pub medium: RulerCell,
    pub hard: RulerCell,
}

/// `reguaRows`.
#[expect(
    clippy::cast_possible_truncation,
    reason = "a Soma vai de 2 a 16: a Dificuldade arredondada é pequena"
)]
pub fn ruler_rows() -> Vec<RulerRow> {
    SUMS.map(|s| {
        let f = f64::from(s);
        let cell = |d: i64| RulerCell {
            difficulty: d,
            percent: percent(success(s, d)),
        };
        RulerRow {
            sum: s,
            dice: dice_text(s),
            easy: cell(js::round(f * 4.0 / 3.0) as i64),
            medium: cell(js::round(f * 5.0 / 3.0) as i64),
            hard: cell(i64::from(s) * 2),
        }
    })
    .collect()
}

/// `cor`: a cor de uma chance em porcentagem inteira, do vermelho (0) ao verde (120).
pub fn heat_color(percent: u32) -> String {
    format!(
        "hsl({} 82% 56%)",
        js::number_to_string(js::round(f64::from(percent) * 1.2))
    )
}

/// Uma célula do mapa: a chance de sucesso e a cor.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HeatCell {
    pub percent: u32,
    pub color: String,
}

/// Uma linha do mapa de sucesso (Soma por Dificuldade de 2 a 30).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HeatRow {
    pub sum: u32,
    pub dice: String,
    pub cells: Vec<HeatCell>,
}

/// `heatRows`.
pub fn heat_rows() -> Vec<HeatRow> {
    SUMS.map(|s| HeatRow {
        sum: s,
        dice: dice_text(s),
        cells: DIFFICULTIES
            .map(|d| {
                let p = percent(success(s, i64::from(d)));
                HeatCell {
                    percent: p,
                    color: heat_color(p),
                }
            })
            .collect(),
    })
    .collect()
}

/// `legenda`: as 21 cores da barra de 0% a 100%.
pub fn legend() -> Vec<String> {
    (0..LEGEND_STEPS).map(|i| heat_color(i * 5)).collect()
}

/// Um degrau da régua em palavras.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DifficultyRow {
    /// A Dificuldade, com `+` no último degrau.
    pub difficulty: String,
    pub name: String,
    /// A Soma de cara-ou-coroa.
    pub sum: String,
    pub description: &'static str,
}

/// `degraus`: os degraus de `regras.dificuldade` com a descrição de cada um (vazia se o degrau não tem).
#[expect(
    clippy::float_cmp,
    reason = "repete o `DESC_DIF[d.dif]` da fonte: a Dificuldade do degrau é um inteiro escrito no dado"
)]
pub fn difficulty_rows(steps: &[DifficultyStep]) -> Vec<DifficultyRow> {
    let last = steps.len().saturating_sub(1);
    steps
        .iter()
        .enumerate()
        .map(|(i, s)| DifficultyRow {
            difficulty: if i == last {
                format!("{}+", js::number_to_string(s.dif))
            } else {
                js::number_to_string(s.dif)
            },
            name: s.name.clone(),
            sum: s.height.split(" · ").next().unwrap_or_default().to_owned(),
            description: STEP_DESCRIPTIONS
                .iter()
                .find(|(d, _)| f64::from(*d) == s.dif)
                .map_or("", |(_, t)| t),
        })
        .collect()
}

/// Os exemplos de tarefas físicas e de Habilidade: a tarefa, a Habilidade, a Dificuldade, a observação e a altura de referência.
pub const PHYSICAL_EXAMPLES: [(&str, &str, u32, &str, &str); 13] = [
    (
        "Escalar parede rústica (muitos apoios)",
        "Atletismo",
        8,
        "",
        "5 m",
    ),
    (
        "Escalar parede de pedra comum",
        "Atletismo",
        12,
        "Juntas e saliências",
        "6 m",
    ),
    (
        "Escalar muralha bem-feita",
        "Atletismo",
        18,
        "Poucas fendas",
        "8 m",
    ),
    (
        "Escalar superfície lisa/molhada",
        "Atletismo",
        24,
        "Quase sem apoio; a superfície é de perito (14), e os 11 m de uma vez são para Herói",
        "11 m",
    ),
    (
        "Cavalgar tranquilo numa estrada",
        "Cavalgar",
        5,
        "Normalmente sem rolagem",
        "",
    ),
    (
        "Galopar em terreno difícil / saltar obstáculo",
        "Cavalgar",
        10,
        "",
        "",
    ),
    (
        "Cavalgar em combate / montaria assustada",
        "Cavalgar",
        15,
        "",
        "",
    ),
    (
        "Disfarce: não ser reconhecido de relance",
        "Disfarce",
        8,
        "Na multidão",
        "",
    ),
    (
        "Disfarce: enganar quem te conhece de vista",
        "Disfarce",
        14,
        "",
        "",
    ),
    (
        "Disfarce: passar-se por pessoa específica",
        "Disfarce",
        20,
        "Diante de quem convive com ela",
        "",
    ),
    (
        "Bater carteira de alvo distraído ou bêbado",
        "Prestidigitação",
        8,
        "Ou vs Percepção passiva",
        "",
    ),
    (
        "Bater carteira de transeunte atento",
        "Prestidigitação",
        12,
        "",
        "",
    ),
    (
        "Bater carteira de guarda alerta",
        "Prestidigitação",
        16,
        "",
        "",
    ),
];

/// Os exemplos de situações sociais comuns: a situação, a Habilidade, a Dificuldade e a observação.
pub const SOCIAL_EXAMPLES: [(&str, &str, u32, &str); 17] = [
    (
        "Convencer guarda entediado a deixar entrar",
        "Persuasão/Lábia",
        10,
        "Sem ordem específica",
    ),
    (
        "Convencer guarda cumpridor",
        "Persuasão",
        15,
        "Tem instrução",
    ),
    (
        "Convencer guarda leal (ordem de barrar)",
        "Persuasão",
        20,
        "Ou sobe a Combate Social",
    ),
    (
        "Pedir pequeno desconto",
        "Negociação",
        8,
        "Comerciante simpático",
    ),
    ("Pedir desconto considerável", "Negociação", 14, ""),
    (
        "Negociar estadia (quarto por favor/história)",
        "Negociação/Lábia",
        10,
        "",
    ),
    ("Estadia de graça por uns dias", "Lábia", 15, ""),
    (
        "Intimidar capanga isolado e hesitante",
        "Intimidação",
        8,
        "",
    ),
    ("Intimidar soldado comum", "Intimidação", 12, ""),
    ("Intimidar veterano endurecido", "Intimidação", 16, ""),
    ("Intimidar fanático/sem medo", "Intimidação", 20, ""),
    (
        "Seduzir alguém já receptivo",
        "Sedução",
        5,
        "Aparência entra na jogada",
    ),
    ("Seduzir um estranho neutro", "Sedução", 12, ""),
    (
        "Seduzir alguém comprometido/desinteressado",
        "Sedução",
        18,
        "",
    ),
    (
        "Cantar sem desafinar numa taverna",
        "Canto/Performance",
        5,
        "",
    ),
    ("Emocionar a plateia de um salão", "Performance", 12, ""),
    ("Recital que silencia uma corte", "Performance", 18, ""),
];

/// O que significa cada degrau da régua (`DESC_DIF`), pela Dificuldade do degrau.
pub const STEP_DESCRIPTIONS: [(u32, &str); 9] = [
    (
        5,
        "Rotina para quem tem algum jeito; cara-ou-coroa para o destreinado. Rola-se sob risco ou plateia.",
    ),
    (
        10,
        "O padrão do \"incerto e importa\". Cara-ou-coroa para o praticante; o perito resolve com folga; o leigo não alcança.",
    ),
    (
        15,
        "Exige Habilidade de verdade. Cara-ou-coroa para o perito; o praticante quase nunca; a referência domina.",
    ),
    (
        20,
        "Limite humano: a façanha que vira causo. Cara-ou-coroa para o grande mestre; a referência arrisca.",
    ),
    (
        25,
        "Pouquíssimos alcançam, e mesmo eles falham mais que acertam. Pede Margem acumulada, Virtude canalizada ou Centelha.",
    ),
    (
        30,
        "Fora do que o corpo ou a mente comuns fazem. Requer Centelha, Proezas ou Arcano.",
    ),
    (
        35,
        "Acima do teto do jogador (Centelha 6). Feito de quem já entra no bestiário, Proeza de nível 6 no limite.",
    ),
    (
        40,
        "Régua de mito vivo: dragão ancestral, senhor demoníaco. Nenhum jogador alcança sem um efeito extraordinário emprestado.",
    ),
    (
        45,
        "Régua do divino. Serve para medir o que a ficção descreve, não o que se rola contra um personagem comum.",
    ),
];
