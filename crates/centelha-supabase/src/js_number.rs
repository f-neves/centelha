//! `String(numero)` do JavaScript sem a formatação de `f64` do Rust (ADR 0010, decisão 2): o `Display` e o
//! `LowerExp` de `f64` puxam o `flt2dec` para o WebAssembly. Os dígitos saem do `serde_json` (o `zmij`, que já vai
//! no pacote para escrever o JSON), que dá a forma mais curta que volta ao mesmo número, como o JavaScript; daqui
//! sai só a posição da vírgula e do expoente, pelas regras do `Number.prototype.toString`.

/// `String(numero)`: sem expoente de `1e-6` a `1e21` (exclusive), com expoente fora disso; `NaN`, `Infinity` e
/// `-Infinity` como no JavaScript, e o `-0` como `0`.
#[must_use]
pub fn js_number_text(value: f64) -> String {
    if value.is_nan() {
        return "NaN".to_owned();
    }
    if value.is_infinite() {
        return if value > 0.0 { "Infinity" } else { "-Infinity" }.to_owned();
    }
    if value == 0.0 {
        return "0".to_owned();
    }
    let shortest = serde_json::Number::from_f64(value).map_or_else(String::new, |n| n.to_string());
    let (negative, digits, point) = decompose(&shortest);
    let mut out = String::with_capacity(digits.len() + 8);
    if negative {
        out.push('-');
    }
    place(&mut out, &digits, point);
    out
}

/// Separa o texto do `zmij` (`-1.5e-7`, `12.5`, `50.0`, `1e21`) em sinal, dígitos significativos e a posição
/// `n` da vírgula: o número é `0.d1d2…dk × 10^n`.
fn decompose(text: &str) -> (bool, String, i32) {
    let (negative, text) = text
        .strip_prefix('-')
        .map_or((false, text), |rest| (true, rest));
    let (mantissa, exponent) = text
        .split_once(['e', 'E'])
        .map_or((text, 0), |(m, e)| (m, e.parse::<i32>().unwrap_or(0)));
    let (int, frac) = mantissa.split_once('.').unwrap_or((mantissa, ""));
    let all: String = int.chars().chain(frac.chars()).collect();
    let leading = all.chars().take_while(|&c| c == '0').count();
    let digits = all[leading..].trim_end_matches('0').to_owned();
    let point =
        i32::try_from(int.len()).unwrap_or(0) - i32::try_from(leading).unwrap_or(0) + exponent;
    (negative, digits, point)
}

/// Escreve `0.digits × 10^point` como o JavaScript (ECMA-262, `Number::toString`, passos 6 a 10).
fn place(out: &mut String, digits: &str, point: i32) {
    let k = i32::try_from(digits.len()).unwrap_or(0);
    let zeros = |out: &mut String, n: i32| {
        for _ in 0..n {
            out.push('0');
        }
    };
    if k <= point && point <= 21 {
        out.push_str(digits);
        zeros(out, point - k);
    } else if 0 < point && point <= 21 {
        let at = usize::try_from(point).unwrap_or(0);
        out.push_str(&digits[..at]);
        out.push('.');
        out.push_str(&digits[at..]);
    } else if -6 < point && point <= 0 {
        out.push_str("0.");
        zeros(out, -point);
        out.push_str(digits);
    } else {
        out.push_str(&digits[..1]);
        if k > 1 {
            out.push('.');
            out.push_str(&digits[1..]);
        }
        out.push('e');
        let e = point - 1;
        out.push(if e < 0 { '-' } else { '+' });
        out.push_str(&e.unsigned_abs().to_string());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn javascript_number_text() {
        for (x, want) in [
            (50.0, "50"),
            (12.5, "12.5"),
            (-3.0, "-3"),
            (-2.5, "-2.5"),
            (0.0, "0"),
            (-0.0, "0"),
            (0.1 + 0.2, "0.30000000000000004"),
            (1e21, "1e+21"),
            (1.5e21, "1.5e+21"),
            (1e-7, "1e-7"),
            (-1.5e-7, "-1.5e-7"),
            (-1e21, "-1e+21"),
            (-123_456_789_012_345_680_000.0, "-123456789012345680000"),
            (1e-6, "0.000001"),
            (0.000_001_234, "0.000001234"),
            (0.000_012_5, "0.0000125"),
            (1e16, "10000000000000000"),
            (1e20, "100000000000000000000"),
            (9_007_199_254_740_992.0, "9007199254740992"),
            (123_456_789_012_345_680_000.0, "123456789012345680000"),
            (1e300, "1e+300"),
            (5e-324, "5e-324"),
            (f64::MAX, "1.7976931348623157e+308"),
            (f64::NAN, "NaN"),
            (f64::INFINITY, "Infinity"),
            (f64::NEG_INFINITY, "-Infinity"),
        ] {
            assert_eq!(js_number_text(x), want, "{x}");
        }
    }
}
