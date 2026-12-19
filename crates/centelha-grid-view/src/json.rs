//! O texto do estado da P2 (`centelhaGrid.estado()`), montado aos pedaços, sem `format!` (G022): cada `format!` com
//! muitos argumentos custa no WebAssembly do Grid, e o estado tem dezenas de campos. As funções escrevem no fim do
//! texto dado; quem chama põe as chaves, as vírgulas e as aspas, na mesma ordem de antes.

use core::fmt::{Display, Write as _};

/// Escreve o valor como o `Display` dele (o mesmo texto do `{}` do `format!`).
pub fn put(s: &mut String, v: impl Display) {
    let _ = write!(s, "{v}");
}

/// Escreve o valor, ou `null`.
pub fn opt(s: &mut String, v: Option<impl Display>) {
    match v {
        Some(v) => put(s, v),
        None => s.push_str("null"),
    }
}

/// Escreve o texto entre aspas, como estava (sem escapar: quem chama já tirou as aspas de dentro).
pub fn quoted(s: &mut String, v: &str) {
    s.push('"');
    s.push_str(v);
    s.push('"');
}

/// Escreve `[a,b]`.
pub fn pair(s: &mut String, a: impl Display, b: impl Display) {
    s.push('[');
    put(s, a);
    s.push(',');
    put(s, b);
    s.push(']');
}

/// Escreve os itens separados por vírgula, cada um por `each` (sem os colchetes).
pub fn list<T>(
    s: &mut String,
    items: impl IntoIterator<Item = T>,
    mut each: impl FnMut(&mut String, T),
) {
    for (k, x) in items.into_iter().enumerate() {
        if k > 0 {
            s.push(',');
        }
        each(s, x);
    }
}

/// Escreve `"chave":` (com a vírgula antes, se não for a primeira do objeto).
pub fn key(s: &mut String, k: &str) {
    if !s.ends_with('{') {
        s.push(',');
    }
    quoted(s, k);
    s.push(':');
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_pieces_write_what_format_wrote() {
        let mut s = String::from("{");
        key(&mut s, "a");
        put(&mut s, 3);
        key(&mut s, "b");
        opt(&mut s, None::<i32>);
        key(&mut s, "c");
        pair(&mut s, -1, 2.5);
        key(&mut s, "d");
        s.push('[');
        list(&mut s, ["x", "y"], quoted);
        s.push(']');
        key(&mut s, "e");
        opt(&mut s, Some(true));
        s.push('}');
        assert_eq!(
            s,
            format!(
                "{{\"a\":{},\"b\":null,\"c\":[{},{}],\"d\":[\"x\",\"y\"],\"e\":{}}}",
                3, -1, 2.5, true
            )
        );
    }
}
