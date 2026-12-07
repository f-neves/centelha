//! `Number.prototype.toLocaleString('pt-BR', { minimumFractionDigits, maximumFractionDigits })`: o número
//! com ponto de milhar e vírgula decimal, como o site atual escreve a bolsa e os preços.
//!
//! O V8 (o ICU) arredonda o texto **mais curto** que identifica o `f64` (o mesmo do `String(n)`), com o meio
//! para longe do zero: `1.005` com duas casas dá `1,01` (e não `1,00`, que seria o do valor binário exato),
//! e `2.5` sem casas dá `3`. Aqui o texto curto sai do `Display` do Rust, que é o mesmo, e o arredondamento
//! é feito nos dígitos.

/// As casas decimais que o `toLocaleString` usa quando não se pede nenhuma: de 0 a 3.
pub const DEFAULT_MAX_FRACTION: usize = 3;

/// `n.toLocaleString('pt-BR', { minimumFractionDigits: min_fraction, maximumFractionDigits: max_fraction })`.
/// Com `max_fraction` menor que `min_fraction`, vale `min_fraction` (o JavaScript recusa a combinação; a
/// página nunca a pede).
pub fn pt_number(n: f64, min_fraction: usize, max_fraction: usize) -> String {
    if n.is_nan() {
        return "NaN".into();
    }
    let sign = if n.is_sign_negative() { "-" } else { "" };
    if n.is_infinite() {
        return format!("{sign}∞");
    }
    let max_fraction = max_fraction.max(min_fraction);
    // o texto mais curto que identifica o número (sem expoente, como o `Display` do Rust escreve)
    let exact = format!("{}", n.abs());
    let (int_part, frac_part) = exact.split_once('.').unwrap_or((&exact, ""));
    let mut digits: Vec<u8> = int_part
        .bytes()
        .chain(
            frac_part
                .bytes()
                .chain(std::iter::repeat(b'0'))
                .take(max_fraction),
        )
        .map(|b| b - b'0')
        .collect();
    // meio para longe do zero: o primeiro dígito descartado, 5 ou mais, sobe
    let round_up = frac_part
        .as_bytes()
        .get(max_fraction)
        .is_some_and(|b| *b >= b'5');
    if round_up {
        let mut i = digits.len();
        loop {
            if i == 0 {
                digits.insert(0, 1);
                break;
            }
            i -= 1;
            if digits[i] == 9 {
                digits[i] = 0;
            } else {
                digits[i] += 1;
                break;
            }
        }
    }
    let int_len = digits.len() - max_fraction;
    let mut fraction: Vec<u8> = digits.split_off(int_len);
    // sem os zeros que passam do mínimo
    while fraction.len() > min_fraction && fraction.last() == Some(&0) {
        fraction.pop();
    }
    let mut out = String::from(sign);
    for (i, d) in digits.iter().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push('.');
        }
        out.push(char::from(b'0' + d));
    }
    if !fraction.is_empty() {
        out.push(',');
        out.extend(fraction.iter().map(|d| char::from(b'0' + d)));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::pt_number;

    #[test]
    fn groups_rounds_half_away_from_zero_and_trims() {
        let cases = [
            (0.0, 0, 0, "0"),
            (2.5, 0, 0, "3"),
            (0.5, 0, 0, "1"),
            (1.005, 2, 2, "1,01"),
            (1234.5678, 0, 2, "1.234,57"),
            (1_000_000.0, 0, 0, "1.000.000"),
            (999_999.5, 0, 0, "1.000.000"),
            (12.0, 1, 1, "12,0"),
            (12.5, 0, 3, "12,5"),
            (0.0005, 0, 3, "0,001"),
            (-1234.5, 0, 0, "-1.235"),
            (123.0, 0, 3, "123"),
        ];
        for (n, lo, hi, want) in cases {
            assert_eq!(pt_number(n, lo, hi), want, "{n} ({lo}, {hi})");
        }
        assert_eq!(pt_number(f64::NAN, 0, 0), "NaN");
        assert_eq!(pt_number(f64::INFINITY, 0, 0), "∞");
    }
}
