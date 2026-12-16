//! Números em texto, com as casas fixas: o JSON do estado e as linhas da medida, sem a formatação de ponto
//! flutuante do `core::fmt`.

/// `v` com `decimals` casas (até 6) e ponto decimal; fora do finito, "0". Arredonda para inteiro e escreve as
/// casas à mão: a formatação de ponto flutuante do `core::fmt` soma uns 20 KB ao WebAssembly.
pub fn fixed(v: f64, decimals: u32) -> String {
    if !v.is_finite() {
        return "0".to_owned();
    }
    let scale = 10_u64.pow(decimals.min(6));
    let n = libm::round(v * scale as f64) as i64;
    let a = n.unsigned_abs();
    let mut s = String::new();
    if n < 0 {
        s.push('-');
    }
    s.push_str(&(a / scale).to_string());
    if scale > 1 {
        let frac = (a % scale).to_string();
        s.push('.');
        for _ in frac.len()..decimals.min(6) as usize {
            s.push('0');
        }
        s.push_str(&frac);
    }
    s
}

/// Igual a [`fixed`], com vírgula decimal (o texto em português).
pub fn comma(v: f64, decimals: u32) -> String {
    fixed(v, decimals).replace('.', ",")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writes_fixed_decimals() {
        assert_eq!(fixed(1.26, 1), "1.3");
        assert_eq!(fixed(-1.26, 1), "-1.3");
        assert_eq!(fixed(0.04, 1), "0.0");
        assert_eq!(fixed(12.0, 2), "12.00");
        assert_eq!(fixed(4.567, 2), "4.57");
        assert_eq!(fixed(0.05, 2), "0.05");
        assert_eq!(fixed(719.6, 0), "720");
        assert_eq!(fixed(f64::NAN, 1), "0");
        assert_eq!(comma(70.48, 1), "70,5");
    }
}
