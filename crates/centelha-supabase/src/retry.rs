//! A repetição da leitura, como o `postgrest-js` do site atual (2.112.3) a faz sem o site pedir.
//!
//! O `postgrest-js` repete sozinho a leitura (`GET`, `HEAD` ou `OPTIONS`) que falha na rede ou volta `503`
//! ou `520`, até três vezes (quatro pedidos), com espera de 1 s, 2 s e 4 s (a conta é `min(1000 * 2^n, 30000)`
//! ms); a repetição leva o cabeçalho `X-Retry-Count` com o número da tentativa. Num `503` ou `520` com
//! `Retry-After`, a espera é esse número de segundos (`parseInt(valor, 10) || 0`, nunca negativa) no lugar da
//! conta. A escrita não se repete. A tela do site não liga nem desliga isso: é o padrão da versão.
//!
//! Paridade: `tests/parity/read-retry.json`, gerado por `tools/parity/read-retry.mjs`, que roda o
//! `postgrest-js` de verdade com o `setTimeout` trocado por um que só anota a espera.

use crate::write::is_js_space;

/// Quantas repetições, depois do pedido primeiro (`DEFAULT_MAX_RETRIES`).
pub(crate) const MAX_RETRIES: u32 = 3;

/// A espera antes da repetição de número `attempt + 1` (`getRetryDelay`), em milissegundos.
pub(crate) fn retry_delay_ms(attempt: u32) -> f64 {
    (1000.0 * 2f64.powi(i32::try_from(attempt).unwrap_or(i32::MAX))).min(30_000.0)
}

/// Os códigos que se repetem (`RETRYABLE_STATUS_CODES`): `520` (o erro de conexão da Cloudflare) e `503`.
pub(crate) fn is_retryable_status(status: u16) -> bool {
    status == 520 || status == 503
}

/// A espera do `Retry-After` em milissegundos: `Math.max(0, parseInt(valor, 10) || 0) * 1e3`.
pub(crate) fn retry_after_ms(value: &str) -> f64 {
    js_parse_int(value).max(0.0) * 1000.0
}

/// `parseInt(texto, 10) || 0`: o número do começo do texto (com sinal), depois dos espaços; sem número
/// (ou `NaN`), zero. Vai a `f64`, como o número do JavaScript.
fn js_parse_int(text: &str) -> f64 {
    let t = text.trim_start_matches(is_js_space);
    let (negative, digits) = match t.as_bytes().first() {
        Some(b'-') => (true, &t[1..]),
        Some(b'+') => (false, &t[1..]),
        _ => (false, t),
    };
    let end = digits
        .bytes()
        .position(|b| !b.is_ascii_digit())
        .unwrap_or(digits.len());
    if end == 0 {
        return 0.0;
    }
    let n: f64 = digits[..end].parse().unwrap_or(0.0);
    // `-0` e `NaN` dão `0` no `|| 0`
    if n == 0.0 {
        0.0
    } else if negative {
        -n
    } else {
        n
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_delay_doubles_and_stops_at_thirty_seconds() {
        let got: Vec<f64> = (0..7).map(retry_delay_ms).collect();
        assert_eq!(
            got,
            [1000.0, 2000.0, 4000.0, 8000.0, 16_000.0, 30_000.0, 30_000.0]
        );
    }

    #[test]
    fn only_503_and_520_repeat() {
        for s in [503, 520] {
            assert!(is_retryable_status(s));
        }
        for s in [200, 400, 401, 429, 500, 502, 504, 521] {
            assert!(!is_retryable_status(s));
        }
    }

    #[test]
    fn retry_after_reads_the_number_at_the_start_like_parse_int() {
        let ms = |t: &str| retry_after_ms(t);
        assert_eq!(ms("5"), 5000.0);
        assert_eq!(ms(" 7 "), 7000.0);
        assert_eq!(ms("+4"), 4000.0);
        assert_eq!(ms("7s"), 7000.0);
        assert_eq!(ms("1.9"), 1000.0);
        assert_eq!(ms("-3"), 0.0);
        assert_eq!(ms("abc"), 0.0);
        assert_eq!(ms(""), 0.0);
        assert_eq!(ms("Wed, 21 Oct 2026 07:28:00 GMT"), 0.0);
    }
}
