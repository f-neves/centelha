//! O leitor e o escritor de JSON do crate, sem dependência: só aceitam inteiros, que é tudo o que o mapa e a
//! mesa usam. A leitura é estrita: número com fração ou expoente, número fora do `i64`, chave repetida, mais de
//! 16 chaves num objeto, mais de 16 níveis de aninhamento e texto acima do teto de quem chama são recusados. Um
//! BOM no começo do texto é pulado.

use std::fmt;

/// O aninhamento máximo de objetos e listas.
const MAX_DEPTH: u32 = 16;

/// O máximo de chaves num objeto do mapa: a conferência da chave repetida é quadrática, e o formato tem no máximo 12.
const MAX_FIELDS: usize = 16;

/// O da leitura estrita, da mesa: a peça do grupo que é enxame, ferida e com condição tem 21 na vista.
const MAX_FIELDS_STRICT: usize = 21;

/// O que está errado no texto, antes de olhar o formato.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum JsonError {
    /// O texto não é JSON, ou tem algo depois do fim; `at` é o byte em que a leitura parou.
    Syntax {
        /// O byte.
        at: u32,
    },
    /// Acima do teto de quem chama.
    TooLarge,
    /// Mais de 16 níveis de aninhamento.
    TooDeep,
    /// Número com fração ou expoente.
    NotInteger,
    /// Número fora do `i64`.
    OutOfRange,
    /// A mesma chave duas vezes no mesmo objeto.
    DuplicateField,
    /// Mais de 16 chaves num objeto (21 na leitura estrita).
    TooManyFields,
}

impl fmt::Display for JsonError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Syntax { at } => write!(f, "JSON malformado no byte {at}"),
            Self::TooLarge => f.write_str("texto grande demais"),
            Self::TooDeep => f.write_str("aninhamento fundo demais"),
            Self::NotInteger => f.write_str("número que não é inteiro"),
            Self::OutOfRange => f.write_str("número fora da faixa"),
            Self::DuplicateField => f.write_str("campo repetido"),
            Self::TooManyFields => f.write_str("campos demais num objeto"),
        }
    }
}

/// Um valor de JSON, só com inteiros no lugar de números.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Json {
    Null,
    Bool(bool),
    Int(i64),
    Str(String),
    List(Vec<Json>),
    Object(Vec<(String, Json)>),
}

struct Reader<'a> {
    text: &'a str,
    bytes: &'a [u8],
    at: usize,
    /// A leitura da mesa: recusa o `-0`, o `\/` e o `\u` de caractere que não precisa de escape ([`parse_strict`]).
    strict: bool,
}

impl Reader<'_> {
    fn syntax(&self) -> JsonError {
        JsonError::Syntax {
            at: u32::try_from(self.at).unwrap_or(u32::MAX),
        }
    }

    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.at).copied()
    }

    fn skip_space(&mut self) {
        while matches!(self.peek(), Some(b' ' | b'\t' | b'\n' | b'\r')) {
            self.at += 1;
        }
    }

    fn expect(&mut self, b: u8) -> Result<(), JsonError> {
        if self.peek() == Some(b) {
            self.at += 1;
            Ok(())
        } else {
            Err(self.syntax())
        }
    }

    fn value(&mut self, depth: u32) -> Result<Json, JsonError> {
        self.skip_space();
        match self.peek() {
            Some(b'{') => self.object(depth + 1),
            Some(b'[') => self.list(depth + 1),
            Some(b'"') => Ok(Json::Str(self.string()?)),
            Some(b't') => self.word("true", Json::Bool(true)),
            Some(b'f') => self.word("false", Json::Bool(false)),
            Some(b'n') => self.word("null", Json::Null),
            Some(b'-' | b'0'..=b'9') => self.number(),
            _ => Err(self.syntax()),
        }
    }

    fn word(&mut self, w: &str, v: Json) -> Result<Json, JsonError> {
        if self.bytes.get(self.at..self.at + w.len()) == Some(w.as_bytes()) {
            self.at += w.len();
            Ok(v)
        } else {
            Err(self.syntax())
        }
    }

    fn digits(&mut self) -> usize {
        let start = self.at;
        while matches!(self.peek(), Some(b'0'..=b'9')) {
            self.at += 1;
        }
        self.at - start
    }

    /// Um inteiro do JSON: `-?(0|[1-9][0-9]*)`. Fração ou expoente dão `NotInteger`; fora do `i64`, `OutOfRange`.
    fn number(&mut self) -> Result<Json, JsonError> {
        let start = self.at;
        if self.peek() == Some(b'-') {
            self.at += 1;
        }
        let first = self.peek();
        let n = self.digits();
        if n == 0 || (first == Some(b'0') && n > 1) {
            return Err(self.syntax());
        }
        // na leitura estrita, o zero não tem sinal: `-0` daria outro texto para o mesmo número
        if self.strict && self.at - start == 2 && first == Some(b'0') {
            self.at = start;
            return Err(self.syntax());
        }
        if matches!(self.peek(), Some(b'.' | b'e' | b'E')) {
            return Err(JsonError::NotInteger);
        }
        let slice = self.text.get(start..self.at).ok_or_else(|| self.syntax())?;
        slice
            .parse::<i64>()
            .map(Json::Int)
            .map_err(|_| JsonError::OutOfRange)
    }

    fn hex4(&mut self) -> Result<u32, JsonError> {
        let slice = self
            .text
            .get(self.at..self.at + 4)
            .ok_or_else(|| self.syntax())?;
        if !slice.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err(self.syntax());
        }
        let v = u32::from_str_radix(slice, 16).map_err(|_| self.syntax())?;
        self.at += 4;
        Ok(v)
    }

    fn string(&mut self) -> Result<String, JsonError> {
        self.expect(b'"')?;
        let mut out = String::new();
        loop {
            // o trecho sem aspas, barra invertida nem controle vai inteiro (o texto já é UTF-8 válido)
            let start = self.at;
            while matches!(self.peek(), Some(b) if b != b'"' && b != b'\\' && b >= 0x20) {
                self.at += 1;
            }
            out.push_str(self.text.get(start..self.at).ok_or_else(|| self.syntax())?);
            match self.peek() {
                Some(b'"') => {
                    self.at += 1;
                    return Ok(out);
                }
                Some(b'\\') => {
                    self.at += 1;
                    let c = match self.peek() {
                        Some(b'"') => '"',
                        Some(b'\\') => '\\',
                        Some(b'/') if !self.strict => '/',
                        Some(b'b') => '\u{8}',
                        Some(b'f') => '\u{c}',
                        Some(b'n') => '\n',
                        Some(b'r') => '\r',
                        Some(b't') => '\t',
                        Some(b'u') => {
                            self.at += 1;
                            let hi = self.hex4()?;
                            // na leitura estrita, o `\u` só escreve um caractere de controle
                            if self.strict && hi >= 0x20 {
                                self.at -= 6;
                                return Err(self.syntax());
                            }
                            let code = if (0xD800..0xDC00).contains(&hi) {
                                // metade alta: a baixa vem logo depois, também escapada
                                self.expect(b'\\')?;
                                self.expect(b'u')?;
                                let lo = self.hex4()?;
                                if !(0xDC00..0xE000).contains(&lo) {
                                    return Err(self.syntax());
                                }
                                0x10000 + ((hi - 0xD800) << 10) + (lo - 0xDC00)
                            } else {
                                hi
                            };
                            out.push(char::from_u32(code).ok_or_else(|| self.syntax())?);
                            continue;
                        }
                        _ => return Err(self.syntax()),
                    };
                    self.at += 1;
                    out.push(c);
                }
                _ => return Err(self.syntax()),
            }
        }
    }

    fn list(&mut self, depth: u32) -> Result<Json, JsonError> {
        if depth > MAX_DEPTH {
            return Err(JsonError::TooDeep);
        }
        self.expect(b'[')?;
        let mut items = Vec::new();
        self.skip_space();
        if self.peek() == Some(b']') {
            self.at += 1;
            return Ok(Json::List(items));
        }
        loop {
            items.push(self.value(depth)?);
            self.skip_space();
            match self.peek() {
                Some(b',') => self.at += 1,
                Some(b']') => {
                    self.at += 1;
                    return Ok(Json::List(items));
                }
                _ => return Err(self.syntax()),
            }
        }
    }

    fn object(&mut self, depth: u32) -> Result<Json, JsonError> {
        if depth > MAX_DEPTH {
            return Err(JsonError::TooDeep);
        }
        self.expect(b'{')?;
        let mut fields: Vec<(String, Json)> = Vec::new();
        self.skip_space();
        if self.peek() == Some(b'}') {
            self.at += 1;
            return Ok(Json::Object(fields));
        }
        loop {
            self.skip_space();
            let most = if self.strict {
                MAX_FIELDS_STRICT
            } else {
                MAX_FIELDS
            };
            if fields.len() == most {
                return Err(JsonError::TooManyFields);
            }
            let key = self.string()?;
            self.skip_space();
            self.expect(b':')?;
            let v = self.value(depth)?;
            if fields.iter().any(|(k, _)| *k == key) {
                return Err(JsonError::DuplicateField);
            }
            fields.push((key, v));
            self.skip_space();
            match self.peek() {
                Some(b',') => self.at += 1,
                Some(b'}') => {
                    self.at += 1;
                    return Ok(Json::Object(fields));
                }
                _ => return Err(self.syntax()),
            }
        }
    }
}

/// Lê o texto inteiro como um valor só de JSON, com até `max` bytes (a leitura do mapa).
pub(crate) fn parse(text: &str, max: usize) -> Result<Json, JsonError> {
    read(text, max, false)
}

/// Como [`parse`], na leitura estrita da mesa (ADR 0017, item 5): além do JSON, recusa o BOM, o `-0`, o `\/` e o
/// `\u` de caractere que não é de controle. Aceita a ordem dos campos, o espaço entre os tokens e os escapes
/// precisos: `\"`, `\\`, os curtos de controle (`\n`, `\t`, `\r`, `\b`, `\f`) e o `\u00XX` de controle.
pub(crate) fn parse_strict(text: &str, max: usize) -> Result<Json, JsonError> {
    read(text, max, true)
}

fn reader(text: &str, strict: bool) -> Reader<'_> {
    // o BOM do começo (alguns editores gravam) é pulado na leitura do mapa; as posições dos erros contam com ele
    let at = if !strict && text.starts_with('\u{feff}') {
        3
    } else {
        0
    };
    Reader {
        text,
        bytes: text.as_bytes(),
        at,
        strict,
    }
}

fn read(text: &str, max: usize, strict: bool) -> Result<Json, JsonError> {
    if text.len() > max {
        return Err(JsonError::TooLarge);
    }
    let mut r = reader(text, strict);
    let v = r.value(0)?;
    r.skip_space();
    if r.at == r.bytes.len() {
        Ok(v)
    } else {
        Err(r.syntax())
    }
}

/// Lê o texto como uma lista de JSON, item por item, com até `max` bytes, na leitura estrita ([`parse_strict`]):
/// `f` recebe cada item e o tamanho dele em bytes, e o item sai da memória antes de o seguinte ser lido. Nada é
/// reservado pela contagem de itens.
pub(crate) fn each<E: From<JsonError>>(
    text: &str,
    max: usize,
    mut f: impl FnMut(Json, usize) -> Result<(), E>,
) -> Result<(), E> {
    if text.len() > max {
        return Err(JsonError::TooLarge.into());
    }
    let mut r = reader(text, true);
    r.skip_space();
    r.expect(b'[')?;
    r.skip_space();
    if r.peek() == Some(b']') {
        r.at += 1;
    } else {
        loop {
            r.skip_space();
            let start = r.at;
            let v = r.value(1)?;
            f(v, r.at - start)?;
            r.skip_space();
            match r.peek() {
                Some(b',') => r.at += 1,
                Some(b']') => {
                    r.at += 1;
                    break;
                }
                _ => return Err(r.syntax().into()),
            }
        }
    }
    r.skip_space();
    if r.at == r.bytes.len() {
        Ok(())
    } else {
        Err(r.syntax().into())
    }
}

/// Escreve um texto de JSON: aspas, barra invertida e controles escapados, o resto como está.
pub(crate) fn text(out: &mut String, s: &str) {
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            c if u32::from(c) < 0x20 => out.push_str(&format!("\\u{:04x}", u32::from(c))),
            c => out.push(c),
        }
    }
    out.push('"');
}

#[cfg(test)]
mod tests {
    use super::{Json, JsonError};

    const MAX: usize = 4 * 1024 * 1024;

    fn parse(text: &str) -> Result<Json, JsonError> {
        super::parse(text, MAX)
    }

    #[test]
    fn the_reader_takes_plain_json() {
        assert_eq!(
            parse(" [1, -2, 0, true, false, null] "),
            Ok(Json::List(vec![
                Json::Int(1),
                Json::Int(-2),
                Json::Int(0),
                Json::Bool(true),
                Json::Bool(false),
                Json::Null,
            ]))
        );
        assert_eq!(
            parse(r#""a\"b\\c\/d\n\u00e7\ud83d\ude00é""#),
            Ok(Json::Str("a\"b\\c/d\nç😀é".to_string()))
        );
        assert_eq!(parse("{}"), Ok(Json::Object(Vec::new())));
        assert_eq!(parse("[]"), Ok(Json::List(Vec::new())));
    }

    #[test]
    fn the_reader_refuses_what_is_not_json() {
        for bad in [
            "",
            "[",
            "[1,]",
            "{\"a\":1,}",
            "01",
            "-",
            "--1",
            "+1",
            "[1 2]",
            "{\"a\" 1}",
            "{a:1}",
            "'a'",
            "\"\\x\"",
            "\"\\ud83d\"",
            "\"\\ude00\"",
            "\"\\ud83d\\ud83d\"",
            "\"\\u12g4\"",
            "\"a\u{1}\"",
            "tru",
            "nul",
            "1 2",
            "[1] x",
            "[1]\u{feff}",
            "\u{feff}\u{feff}1",
            "\u{feff}",
        ] {
            assert!(
                matches!(parse(bad), Err(JsonError::Syntax { .. })),
                "{bad:?}"
            );
        }
        assert_eq!(parse("1.5"), Err(JsonError::NotInteger));
        assert_eq!(parse("1e3"), Err(JsonError::NotInteger));
        assert_eq!(parse("-0.0"), Err(JsonError::NotInteger));
        assert_eq!(parse("9223372036854775808"), Err(JsonError::OutOfRange));
        assert_eq!(parse("-9223372036854775808"), Ok(Json::Int(i64::MIN)));
        assert_eq!(parse("{\"a\":1,\"a\":2}"), Err(JsonError::DuplicateField));
        assert_eq!(parse("\u{feff}[1]"), Ok(Json::List(vec![Json::Int(1)])));
    }

    #[test]
    fn the_reader_stops_deep_nesting() {
        let ok = format!("{}{}", "[".repeat(16), "]".repeat(16));
        assert!(parse(&ok).is_ok());
        let deep = format!("{}{}", "[".repeat(17), "]".repeat(17));
        assert_eq!(parse(&deep), Err(JsonError::TooDeep));
        let very = "[".repeat(100_000);
        assert_eq!(parse(&very), Err(JsonError::TooDeep));
    }

    #[test]
    fn the_reader_stops_huge_input() {
        let big = format!("\"{}\"", "a".repeat(MAX));
        assert_eq!(parse(&big), Err(JsonError::TooLarge));
    }

    #[test]
    fn the_list_reader_goes_item_by_item() {
        let read = |text: &str, max: usize| {
            let mut out = Vec::new();
            super::each(text, max, |v, n| {
                out.push((v, n));
                Ok::<(), JsonError>(())
            })
            .map(|()| out)
        };
        assert_eq!(
            read(" [1, {\"a\": [2]} ,\"x\"] ", MAX),
            Ok(vec![
                (Json::Int(1), 1),
                (
                    Json::Object(vec![("a".to_string(), Json::List(vec![Json::Int(2)]))]),
                    10
                ),
                (Json::Str("x".to_string()), 3),
            ])
        );
        assert_eq!(read("[]", MAX), Ok(Vec::new()));
        for bad in [
            "",
            "1",
            "{}",
            "[1,]",
            "[1 2]",
            "[1] 2",
            "[",
            "[1",
            "\u{feff}[ ]",
            "[-0]",
        ] {
            assert!(
                matches!(read(bad, MAX), Err(JsonError::Syntax { .. })),
                "{bad:?}"
            );
        }
        assert_eq!(read("[1.5]", MAX), Err(JsonError::NotInteger));
        assert_eq!(read("[1, 2]", 5), Err(JsonError::TooLarge));
        // o item conta como um nível: a lista e mais 15
        let ok = format!("[{}{}]", "[".repeat(15), "]".repeat(15));
        assert!(read(&ok, MAX).is_ok());
        let deep = format!("[{}{}]", "[".repeat(16), "]".repeat(16));
        assert_eq!(read(&deep, MAX), Err(JsonError::TooDeep));
        // o erro de quem lê para a leitura
        let mut seen = 0;
        let stop = super::each(text_of_three(), MAX, |_, _| {
            seen += 1;
            if seen == 2 {
                Err(JsonError::TooManyFields)
            } else {
                Ok(())
            }
        });
        assert_eq!((stop, seen), (Err(JsonError::TooManyFields), 2));
    }

    /// A leitura estrita: o que a mesa aceita e o que recusa, além do JSON (o mapa continua lendo tudo isso).
    #[test]
    fn the_strict_reading() {
        let strict = |s: &str| super::parse_strict(s, MAX);
        for ok in [
            " { \"b\" :\t[1 ,-2],\n\r\"a\":0 } ",
            r#""a\"b\\c\n\t\r\b\f\u0001\u001F\u001f""#,
            "-1",
            "0",
            "[0,-10]",
        ] {
            assert!(strict(ok).is_ok(), "{ok:?}");
            assert_eq!(strict(ok), parse(ok), "{ok:?}");
        }
        assert_eq!(strict(r#""\n\u000a""#), Ok(Json::Str("\n\n".to_string())));
        for (bad, at) in [
            ("\u{feff}[1]", 0),
            ("-0", 0),
            ("[1,-0]", 3),
            (r#""a\/b""#, 3),
            (r#""\u0074""#, 1),
            (r#""\u0020""#, 1),
            (r#""x\u00e7""#, 2),
            (r#""\ud83d\ude00""#, 1),
            (r#""\u0022""#, 1),
            (r#""\u005c""#, 1),
        ] {
            assert_eq!(strict(bad), Err(JsonError::Syntax { at }), "{bad:?}");
            assert!(parse(bad).is_ok(), "o mapa lê {bad:?}");
        }
        // o objeto da mesa vai até 21 chaves, e o do mapa até 16
        let keys = |n: usize| {
            let list: Vec<String> = (0..n).map(|k| format!("\"k{k}\":0")).collect();
            format!("{{{}}}", list.join(","))
        };
        assert!(strict(&keys(21)).is_ok() && parse(&keys(16)).is_ok());
        assert_eq!(strict(&keys(22)), Err(JsonError::TooManyFields));
        assert_eq!(parse(&keys(17)), Err(JsonError::TooManyFields));
        // o -0 do mapa continua o zero
        assert_eq!(parse("-0"), Ok(Json::Int(0)));
    }

    fn text_of_three() -> &'static str {
        "[1, 2, 3]"
    }
}
