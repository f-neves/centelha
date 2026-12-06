//! Os dados do combate: a leitura de uma expressão (`2d6 +3`, `1d6 −2 (I)`)
//! e a rolagem pelo Mulberry32 (port de `rolarExpr`, `d6` e das leituras de
//! `rolagem.ts`).
//!
//! A leitura segue as expressões regulares do TypeScript: os três traços
//! (U+2212, U+2013, U+2014) viram hífen, o que está entre parênteses sai, cada
//! `Nd6` (com `d` maiúsculo ou minúsculo; `d6` sem número vale 1) conta dados,
//! e o fixo é a soma dos `+N` e `-N` que sobram.

use crate::js;
use crate::rng::Mulberry32;
use crate::sheet::value::is_js_space;

/// Uma expressão de dados lida: quantos d6 ela pede e o fixo.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DiceExpr {
    pub dice: f64,
    pub flat: f64,
}

/// Uma rolagem (`Rolada`): os dados depois do ajuste, o fixo, as faces e o
/// total.
#[derive(Debug, Clone, PartialEq)]
pub struct Roll {
    pub dice: f64,
    pub flat: f64,
    pub rolls: Vec<f64>,
    pub total: f64,
}

/// `String(expr).replace(/[\u2212\u2013\u2014]/g, '-').replace(/\([^)]*\)/g, ' ')`.
fn clean(expr: &str) -> Vec<char> {
    let dashed: Vec<char> = expr
        .chars()
        .map(|c| match c {
            '\u{2212}' | '\u{2013}' | '\u{2014}' => '-',
            c => c,
        })
        .collect();
    let mut out = Vec::with_capacity(dashed.len());
    let mut i = 0;
    while i < dashed.len() {
        if dashed[i] == '('
            && let Some(close) = dashed[i + 1..].iter().position(|c| *c == ')')
        {
            out.push(' ');
            i += close + 2;
            continue;
        }
        out.push(dashed[i]);
        i += 1;
    }
    out
}

/// O valor de uma sequência de dígitos ASCII (`parseInt(n, 10)`, `Number(n)`),
/// somado dígito a dígito, **sem** o `parse::<f64>` da biblioteca padrão (o
/// `dec2flt`, uns 19 KB no WebAssembly). Os dígitos se juntam num inteiro de 128
/// bits e viram `f64` numa conta só, que arredonda para o par como o JavaScript.
///
/// **Paridade com o `Number()`:** exata até 3,4e38 (o maior `u128`: 38 dígitos, e
/// 39 quando cabem). **Acima disso** os dígitos que sobram entram como potência
/// de dez (1e1 a 1e22, exatas), são duas ou mais contas arredondadas em vez de
/// uma, e o resultado **pode diferir do Node em alguns bits**: medido contra o
/// `Number()` em 96 mil números de 1 a 320 dígitos, a primeira diferença
/// aparece com 39 dígitos (18% a 28% dos números de 39 a 45 dígitos diferem) e o
/// pior caso foi de 5 ulps, com 262 dígitos. De uns 309 dígitos em diante dá
/// infinito, como o JavaScript. São valores absurdos, muito além do `MAX_DICE`
/// (o `num` do rolador cabe em 2^63); nenhuma conta de regra chega aqui.
#[expect(
    clippy::cast_precision_loss,
    reason = "o JavaScript também arredonda o inteiro lido para f64; a doc da função mede onde a conta difere do `Number()`"
)]
#[expect(
    clippy::cast_sign_loss,
    reason = "`step` fica entre 1 e 22 (o menor entre 22 e um `rest` positivo)"
)]
fn decimal_value(digits: impl Iterator<Item = u8>) -> f64 {
    let mut value: u128 = 0;
    let mut rest = 0_i32;
    for d in digits {
        if rest == 0 && value <= (u128::MAX - u128::from(d)) / 10 {
            value = value * 10 + u128::from(d);
        } else {
            rest += 1;
        }
    }
    let mut x = value as f64;
    while rest > 0 && x.is_finite() && x != 0.0 {
        let step = rest.min(22);
        x *= POWERS_OF_TEN[step as usize];
        rest -= step;
    }
    x
}

/// As potências de dez que o `f64` guarda sem erro (1e0 a 1e22).
const POWERS_OF_TEN: [f64; 23] = [
    1e0, 1e1, 1e2, 1e3, 1e4, 1e5, 1e6, 1e7, 1e8, 1e9, 1e10, 1e11, 1e12, 1e13, 1e14, 1e15, 1e16,
    1e17, 1e18, 1e19, 1e20, 1e21, 1e22,
];

/// Os números de uma sequência de dígitos ASCII (`parseInt(n, 10)`).
#[expect(
    clippy::cast_possible_truncation,
    reason = "um dígito decimal (0 a 9) cabe em u8"
)]
fn digits_value(d: &[char]) -> f64 {
    decimal_value(d.iter().map(|c| c.to_digit(10).unwrap_or(0) as u8))
}

/// `/(\d*)d6/gi` sobre o texto limpo: devolve o total de dados e o texto com
/// cada `Nd6` trocado por um espaço.
fn take_dice(t: &[char]) -> (f64, Vec<char>) {
    let mut dice = 0.0;
    let mut rest = Vec::with_capacity(t.len());
    let mut i = 0;
    while i < t.len() {
        let mut j = i;
        while j < t.len() && t[j].is_ascii_digit() {
            j += 1;
        }
        if j + 1 < t.len() && matches!(t[j], 'd' | 'D') && t[j + 1] == '6' {
            dice += if j == i { 1.0 } else { digits_value(&t[i..j]) };
            rest.push(' ');
            i = j + 2;
        } else {
            rest.push(t[i]);
            i += 1;
        }
    }
    (dice, rest)
}

/// `/[+-]\s*\d+/g`, cada um pelo `parseInt` sem os espaços.
fn sum_flat(t: &[char]) -> f64 {
    let mut flat = 0.0;
    let mut i = 0;
    while i < t.len() {
        if matches!(t[i], '+' | '-') {
            let mut j = i + 1;
            while j < t.len() && is_js_space(t[j]) {
                j += 1;
            }
            let start = j;
            while j < t.len() && t[j].is_ascii_digit() {
                j += 1;
            }
            if j > start {
                let v = digits_value(&t[start..j]);
                flat += if t[i] == '-' { -v } else { v };
                i = j;
                continue;
            }
        }
        i += 1;
    }
    flat
}

impl DiceExpr {
    /// Lê a expressão (`baseDadosDeExpr` e `flatDeExpr`).
    pub fn parse(expr: &str) -> DiceExpr {
        let (dice, rest) = take_dice(&clean(expr));
        DiceExpr {
            dice,
            flat: sum_flat(&rest),
        }
    }
}

/// `dadosAjustados`: com dado na base, o ajuste nunca leva abaixo de 1; sem
/// dado, o ajuste não cria dado.
pub fn adjusted_dice(base: f64, extra: f64) -> f64 {
    if base > 0.0 {
        js::max(1.0, base + extra)
    } else {
        js::max(0.0, base + extra)
    }
}

/// `d6`: `1 + floor(acaso() × 6)`.
pub fn d6(rng: &mut Mulberry32) -> f64 {
    1.0 + (rng.next_f64() * 6.0).floor()
}

/// A soma das faces mais o fixo, nessa ordem (`reduce` a partir de 0).
pub(crate) fn sum_total(rolls: &[f64], flat: f64) -> f64 {
    rolls.iter().fold(0.0, |a, b| a + b) + flat
}

/// `rolarExpr`: rola a expressão com o ajuste de dados e de fixo, um d6 por
/// vez, na ordem.
pub fn roll_expr(expr: &str, extra_dice: f64, extra_flat: f64, rng: &mut Mulberry32) -> Roll {
    let e = DiceExpr::parse(expr);
    let dice = adjusted_dice(e.dice, extra_dice);
    let flat = e.flat + extra_flat;
    let rolls: Vec<f64> = (0..js::array_length(dice)).map(|_| d6(rng)).collect();
    let total = sum_total(&rolls, flat);
    Roll {
        dice,
        flat,
        rolls,
        total,
    }
}

// ------------------------------------------------------------ o rolador

/// O pool de dados de uma jogada (`pool` de `motor.ts`): `[(Atributo +
/// Habilidade) ÷ 2]` dados, mais 2 se a soma for ímpar.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Pool {
    pub dice: f64,
    /// 0 ou 2.
    pub bonus: f64,
    /// O Atributo mais a Habilidade.
    pub sum: f64,
}

/// `pool(atributo, habilidade)`. O `+2` vem só quando o resto da soma por 2 é
/// exatamente 1 (`soma % 2 === 1`, como o `motor.ts`), então uma soma negativa
/// não o recebe.
#[expect(
    clippy::float_cmp,
    reason = "repete o `===` ou `!==` do TypeScript sobre números do JavaScript"
)]
pub fn pool(attribute: f64, skill: f64) -> Pool {
    let sum = attribute + skill;
    Pool {
        dice: (sum / 2.0).floor(),
        bonus: if sum % 2.0 == 1.0 { 2.0 } else { 0.0 },
        sum,
    }
}

/// O mais de dados que o rolador rola numa lista (os do pool, os da Especialidade
/// ou os do Bônus). O site atual não tem limite: um número enorme trava a aba
/// (ou dá `RangeError` acima de 2^32 - 1); aqui vira [`RollError::TooManyDice`].
pub const MAX_DICE: f64 = 100_000.0;

/// Por que o rolador não rolou.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum RollError {
    /// Uma lista de dados passaria de [`MAX_DICE`].
    TooManyDice(f64),
}

/// `parseInt(texto)` do JavaScript (base 10, ou 16 com o prefixo `0x`): os
/// espaços do começo caem, o sinal vale, e para no primeiro caractere que não é
/// algarismo. Sem algarismo nenhum dá `NaN`.
#[expect(
    clippy::cast_possible_truncation,
    reason = "um dígito decimal (0 a 9) cabe em u8"
)]
fn parse_int(text: &str) -> f64 {
    let t = text.trim_start_matches(is_js_space);
    let (negative, t) = match t.as_bytes().first() {
        Some(b'-') => (true, &t[1..]),
        Some(b'+') => (false, &t[1..]),
        _ => (false, t),
    };
    let (radix, t) = match t.get(..2) {
        Some("0x" | "0X") => (16, &t[2..]),
        _ => (10, t),
    };
    let digits: String = t.chars().take_while(|c| c.is_digit(radix)).collect();
    if digits.is_empty() {
        return f64::NAN;
    }
    let v = if radix == 10 {
        decimal_value(digits.chars().map(|c| c.to_digit(10).unwrap_or(0) as u8))
    } else {
        digits.chars().fold(0.0, |a, c| {
            a * 16.0 + f64::from(c.to_digit(16).unwrap_or(0))
        })
    };
    if negative { -v } else { v }
}

/// O número de um campo do rolador (`num` de `RoladorDados.astro`):
/// `Math.max(0, parseInt(texto || '0') || 0)`. O que não é número vale 0, e
/// o negativo também; a fração cai (`3.7` vale 3).
pub fn field_number(text: &str) -> f64 {
    let v = parse_int(if text.is_empty() { "0" } else { text });
    js::max(0.0, js::or_zero(v))
}

/// O Alvo do rolador: sem Alvo quando o campo está vazio, e `num` do texto
/// quando não está (um `0` escrito é o Alvo 0).
pub fn target_field(text: &str) -> Option<f64> {
    if text.is_empty() {
        None
    } else {
        Some(field_number(text))
    }
}

/// O campo Bônus do rolador lido: quantos d6 e o fixo.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RollBonus {
    pub dice: f64,
    pub flat: f64,
}

/// `parseBonus` de `RoladorDados.astro`: sem os espaços e em minúsculas, cada
/// `([+-]?)(\d*)d6?` conta dados (o número antes do `d`, ou 1; o sinal do dado
/// é ignorado, então `-1d6` soma um dado; `d`, `2d` e `d6` valem todos), e o
/// fixo é a soma dos `[+-]?\d+` que sobram. Não é o [`DiceExpr::parse`], que
/// exige o `6` e lê o sinal.
#[expect(
    clippy::many_single_char_names,
    reason = "os nomes de uma letra (a, b, c...) são os da fonte TypeScript, para a paridade ler lado a lado"
)]
pub fn parse_roll_bonus(text: &str) -> RollBonus {
    if text.is_empty() {
        return RollBonus {
            dice: 0.0,
            flat: 0.0,
        };
    }
    // só o `D` importa na minúscula; o `\s` do JavaScript sai antes de tudo
    let s: Vec<char> = text
        .chars()
        .filter(|c| !is_js_space(*c))
        .map(|c| if c == 'D' { 'd' } else { c })
        .collect();
    let mut dice = 0.0;
    let mut rest = String::with_capacity(s.len());
    let mut i = 0;
    while i < s.len() {
        let start = i + usize::from(matches!(s[i], '+' | '-'));
        let mut j = start;
        while j < s.len() && s[j].is_ascii_digit() {
            j += 1;
        }
        if j < s.len() && s[j] == 'd' {
            dice += if j == start {
                1.0
            } else {
                digits_value(&s[start..j])
            };
            rest.push('+');
            i = j + 1 + usize::from(j + 1 < s.len() && s[j + 1] == '6');
        } else {
            rest.push(s[i]);
            i += 1;
        }
    }
    let t: Vec<char> = rest.chars().collect();
    let mut flat = 0.0;
    let mut i = 0;
    while i < t.len() {
        let start = i + usize::from(matches!(t[i], '+' | '-'));
        let mut j = start;
        while j < t.len() && t[j].is_ascii_digit() {
            j += 1;
        }
        if j > start {
            let v = digits_value(&t[start..j]);
            flat += if t[i] == '-' { -v } else { v };
            i = j;
        } else {
            i += 1;
        }
    }
    RollBonus { dice, flat }
}

/// O que a rolagem disse do Alvo.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CheckOutcome {
    pub target: f64,
    /// `total > alvo`.
    pub success: bool,
    /// `floor((total - alvo) / 6)` no sucesso, 0 na falha.
    pub margins: f64,
}

/// Uma rolagem do rolador (o clique em "Rolar" de `RoladorDados.astro`).
#[derive(Debug, Clone, PartialEq)]
pub struct CheckRoll {
    pub pool: Pool,
    /// A Especialidade que vale: a escrita, no máximo o número de dados do pool.
    pub specialty: f64,
    /// As faces dos dados principais, na ordem em que saíram (pool mais Especialidade).
    pub rolls: Vec<f64>,
    /// Os índices de `rolls` descartados (os menores, e no empate o de menor
    /// índice), em ordem crescente.
    pub dropped: Vec<usize>,
    pub bonus: RollBonus,
    /// As faces dos dados do Bônus.
    pub bonus_rolls: Vec<f64>,
    pub total: f64,
    /// Só quando houve Alvo.
    pub outcome: Option<CheckOutcome>,
}

fn roll_list(count: f64, rng: &mut Mulberry32) -> Result<Vec<f64>, RollError> {
    if count > MAX_DICE {
        return Err(RollError::TooManyDice(count));
    }
    Ok((0..js::array_length(count)).map(|_| d6(rng)).collect())
}

/// O clique em "Rolar": o pool de `attribute` e `skill`, mais `specialty` dados
/// dos quais descarta os menores, mais o campo Bônus (`bonus`, o texto), contra
/// o Alvo (`target`). Os números chegam como o [`field_number`] os dá. Os dados
/// saem na ordem do site: os principais e, depois, os do Bônus.
pub fn roll_check(
    attribute: f64,
    skill: f64,
    specialty: f64,
    bonus: &str,
    target: Option<f64>,
    rng: &mut Mulberry32,
) -> Result<CheckRoll, RollError> {
    let p = pool(attribute, skill);
    let spec = js::min(specialty, p.dice); // não descarta mais que rola
    let rolls = roll_list(p.dice + spec, rng)?;
    // a ordenação estável do JavaScript: no empate, o de menor índice cai primeiro
    let mut order: Vec<usize> = (0..rolls.len()).collect();
    order.sort_by(|a, b| rolls[*a].total_cmp(&rolls[*b]));
    let mut dropped: Vec<usize> = order.into_iter().take(js::array_length(spec)).collect();
    dropped.sort_unstable();
    let mut is_dropped = vec![false; rolls.len()];
    for i in &dropped {
        is_dropped[*i] = true;
    }
    let kept = rolls
        .iter()
        .zip(&is_dropped)
        .filter(|(_, d)| !**d)
        .fold(0.0, |a, (v, _)| a + v);
    let b = parse_roll_bonus(bonus);
    let bonus_rolls = roll_list(b.dice, rng)?;
    let total = kept + p.bonus + bonus_rolls.iter().fold(0.0, |a, v| a + v) + b.flat;
    let outcome = target.map(|t| {
        let success = total > t;
        CheckOutcome {
            target: t,
            success,
            margins: if success {
                ((total - t) / 6.0).floor()
            } else {
                0.0
            },
        }
    });
    Ok(CheckRoll {
        pool: p,
        specialty: spec,
        rolls,
        dropped,
        bonus: b,
        bonus_rolls,
        total,
        outcome,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// O que o `Number(texto)` do Node dá (os bits do `f64`).
    const NODE: [(&str, u64); 21] = [
        ("0", 0x0000_0000_0000_0000),
        ("00", 0x0000_0000_0000_0000),
        ("007", 0x401c_0000_0000_0000),
        ("1", 0x3ff0_0000_0000_0000),
        ("10", 0x4024_0000_0000_0000),
        ("9007199254740991", 0x433f_ffff_ffff_ffff),
        ("9007199254740992", 0x4340_0000_0000_0000),
        ("9007199254740993", 0x4340_0000_0000_0000),
        ("9007199254740994", 0x4340_0000_0000_0001),
        ("9007199254740995", 0x4340_0000_0000_0002),
        ("9007199254740997", 0x4340_0000_0000_0002),
        ("18014398509481985", 0x4350_0000_0000_0000),
        ("18014398509481987", 0x4350_0000_0000_0001),
        ("36028797018963969", 0x4360_0000_0000_0000),
        ("123456789012345678", 0x437b_69b4_ba63_0f35),
        ("123456789012345678901234567890", 0x45f8_ee90_ff6c_373e),
        (
            "340282366920938463463374607431768211455",
            0x47f0_0000_0000_0000,
        ),
        (
            "99999999999999999999999999999999999999",
            0x47d2_ced3_2a16_a1b1,
        ),
        (
            "99999999999999999999999999999999999998",
            0x47d2_ced3_2a16_a1b1,
        ),
        (
            "100000000000000000000000000000000000000",
            0x47d2_ced3_2a16_a1b1,
        ),
        (
            "000000000000000000000000000000000000000000012345",
            0x40c8_1c80_0000_0000,
        ),
    ];

    #[test]
    fn digits_sum_to_the_same_number_as_javascript() {
        for (text, bits) in NODE {
            let chars: Vec<char> = text.chars().collect();
            assert_eq!(digits_value(&chars).to_bits(), bits, "{text}");
            // as duas portas: o fixo do Bônus e o campo do rolador
            assert_eq!(parse_roll_bonus(text).flat.to_bits(), bits, "bônus {text}");
            assert_eq!(parse_int(text).to_bits(), bits, "parseInt {text}");
        }
    }

    #[test]
    fn the_edges_of_the_reading() {
        // texto vazio, só o sinal, zeros à esquerda, sinal e espaço
        assert!(parse_int("").is_nan() && parse_int("-").is_nan() && parse_int("+").is_nan());
        assert_eq!(field_number(""), 0.0);
        assert_eq!(field_number("-"), 0.0);
        assert_eq!(field_number("000"), 0.0);
        assert_eq!(field_number("  +0012abc"), 12.0);
        assert_eq!(
            parse_int("-0009007199254740993").to_bits(),
            (-9_007_199_254_740_992.0_f64).to_bits()
        );
        assert_eq!(parse_roll_bonus("+00012d6-0003").dice, 12.0);
        assert_eq!(parse_roll_bonus("+00012d6-0003").flat, -3.0);
        assert_eq!(parse_roll_bonus("d").dice, 1.0);
        // 2^53 e 2^53 + 1 pelo campo e pelo Bônus
        assert_eq!(field_number("9007199254740992"), 9_007_199_254_740_992.0);
        assert_eq!(field_number("9007199254740993"), 9_007_199_254_740_992.0);
        assert_eq!(
            parse_roll_bonus("-9007199254740993").flat,
            -9_007_199_254_740_992.0
        );
    }

    #[test]
    fn beyond_39_digits_the_value_may_differ_from_node_by_a_few_ulps() {
        // acima de 3,4e38 o resultado pode diferir do Number() do Node: medido, até
        // 5 ulps (262 dígitos); o teste aceita 8
        for (text, node) in [
            (format!("1{}", "0".repeat(50)), 0x4a51_1b0e_c57e_649a_u64),
            ("12345678901234567890".repeat(3), 0x4c33_aaf5_04e4_bc1e_u64),
            (format!("1{}", "0".repeat(259)), 0x75b4_cffe_4e77_08c0_u64),
            ("12345678901234567890".repeat(13), 0x75b9_b1c5_0156_176d_u64),
            ("9".repeat(260), 0x75ea_03fd_e214_caf1_u64),
            ("7".repeat(262), 0x764f_9dbd_6d6b_0bf6_u64),
        ] {
            let got = parse_int(&text).to_bits();
            assert!(
                got.abs_diff(node) <= 8,
                "{} dígitos: {got:x} contra {node:x}",
                text.len()
            );
        }
        // 308 zeros depois do 1 cabe; 309 já passa do maior f64 (infinito, como o JavaScript)
        let big = parse_int(&format!("1{}", "0".repeat(308))).to_bits();
        assert!(big.abs_diff(1e308_f64.to_bits()) <= 4, "{big:x}");
        assert_eq!(parse_int(&format!("1{}", "0".repeat(309))), f64::INFINITY);
        assert_eq!(parse_int(&format!("1{}", "0".repeat(400))), f64::INFINITY);
        assert_eq!(parse_int(&"9".repeat(5000)), f64::INFINITY);
    }
}
