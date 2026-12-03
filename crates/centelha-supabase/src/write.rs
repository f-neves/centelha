//! Gravar a ficha do jogador na tabela `personagens`, como o site atual faz
//! (`src/pages/ficha.astro`, "Salvar ficha").
//!
//! O pedido sai como dado (ADR 0007), com o corpo e os cabeçalhos que o
//! `supabase-js` (`postgrest-js` 2.112) monta para as mesmas chamadas:
//!
//! - **criar** (`ficha.astro:90-92`): `from('personagens').insert({ dono_id,
//!   mesa_id, nome, conceito, ficha }).select('id').single()`: `POST
//!   /rest/v1/personagens?select=id`, `Prefer: missing=default,
//!   return=representation` (o `insert` acrescenta o primeiro, o `select` o
//!   segundo), `Accept: application/vnd.pgrst.object+json` (o `single`),
//!   `Content-Type: application/json`;
//! - **atualizar** (`ficha.astro:83`): `from('personagens').update({ nome,
//!   conceito, ficha, atualizado_em }).eq('id', id)`: `PATCH
//!   /rest/v1/personagens?id=eq.<id>`, sem `Prefer` (a resposta é 204 vazia),
//!   `Content-Type: application/json`.
//!
//! A ficha vai **como a tela a guarda** (a forma gravada, `for_saving` do
//! motor, que este crate não importa). O corpo é escrito como o
//! `JSON.stringify` escreve: as chaves na ordem, e os números como o
//! JavaScript os escreve (`1` e não `1.0`).
//!
//! A segurança é do banco (ADR 0007): a policy `pers_insert` pede
//! `dono_id = auth.uid()`; a `pers_update`, que o dono esteja em `rascunho` (ou
//! seja o mestre da mesa). Nada aqui decide quem pode gravar. Uma atualização
//! que a policy esconde **não dá erro**: o PostgREST responde 204 e não muda
//! linha nenhuma, e o site atual também não confere.

use serde_json::{Map, Value};

use crate::client::Client;
use crate::http::{Method, Request, Transport, form_encode};
use crate::query::auth_headers;
use crate::{Config, Error, Session};

/// O nome do personagem como o site o tira da ficha: `ficha.nome ?? ficha.id?.nome`,
/// sem as bordas em branco, e `Personagem` quando não há nada. Valor que não é
/// texto vale vazio (o site atual quebraria no `trim`).
pub fn character_name(sheet: &Value) -> String {
    let name = text_field(sheet, "nome");
    if name.is_empty() {
        "Personagem".to_owned()
    } else {
        name
    }
}

/// O conceito, pelo mesmo caminho (`ficha.conceito ?? ficha.id?.conceito`); vazio
/// quando não há.
pub fn character_concept(sheet: &Value) -> String {
    text_field(sheet, "conceito")
}

/// `((ficha.k ?? ficha.id?.k) || '').trim()`.
fn text_field(sheet: &Value, key: &str) -> String {
    let own = sheet.get(key).filter(|v| !v.is_null());
    let chosen = own.or_else(|| sheet.get("id").and_then(|i| i.get(key)));
    match chosen {
        Some(Value::String(s)) => s.trim_matches(is_js_space).to_owned(),
        _ => String::new(),
    }
}

/// O espaço do `trim` do JavaScript.
fn is_js_space(c: char) -> bool {
    matches!(
        c,
        '\t' | '\n' | '\u{0b}' | '\u{0c}' | '\r' | ' ' | '\u{a0}' | '\u{1680}' | '\u{2000}'
            ..='\u{200a}'
                | '\u{2028}'
                | '\u{2029}'
                | '\u{202f}'
                | '\u{205f}'
                | '\u{3000}'
                | '\u{feff}'
    )
}

/// O valor como o `JSON.stringify` o escreve: o mesmo que o `serde_json`, menos
/// os números, que saem como o JavaScript os escreve (um número inteiro sem a
/// parte fracionária, `1` e não `1.0`).
pub fn js_json(v: &Value) -> String {
    let mut out = String::new();
    write_js_json(v, &mut out);
    out
}

fn write_js_json(v: &Value, out: &mut String) {
    match v {
        Value::Number(n) => out.push_str(&js_number(n)),
        Value::Array(a) => {
            out.push('[');
            for (i, x) in a.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                write_js_json(x, out);
            }
            out.push(']');
        }
        Value::Object(m) => {
            out.push('{');
            for (i, (k, x)) in m.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                out.push_str(&Value::String(k.clone()).to_string());
                out.push(':');
                write_js_json(x, out);
            }
            out.push('}');
        }
        other => out.push_str(&other.to_string()),
    }
}

/// O número como o JavaScript o escreve. O `-0` vira `0`; o inteiro grande e o
/// fracionário comum saem pela forma mais curta que volta ao mesmo número.
fn js_number(n: &serde_json::Number) -> String {
    if let Some(i) = n.as_i64() {
        return i.to_string();
    }
    if let Some(u) = n.as_u64() {
        return u.to_string();
    }
    let x = n.as_f64().unwrap_or(0.0);
    if x == 0.0 {
        return "0".into();
    }
    let a = x.abs();
    if (1e-6..1e21).contains(&a) {
        // o `Display` do Rust é a forma mais curta, sem expoente
        return format!("{x}");
    }
    // fora da faixa o JavaScript usa o expoente (`1e-7`, `1e+21`)
    let s = format!("{x:e}");
    match s.split_once('e') {
        Some((m, e)) if !e.starts_with('-') => format!("{m}e+{e}"),
        _ => s,
    }
}

/// O personagem novo: `dono_id`, a mesa (ou nenhuma, o personagem avulso) e a
/// ficha na forma gravada.
#[derive(Debug, Clone, Copy)]
pub struct NewCharacter<'a> {
    /// O id do usuário (`user.id` do GoTrue).
    pub owner_id: &'a str,
    /// A mesa para onde a ficha vai; `None` é o personagem avulso.
    pub table_id: Option<&'a str>,
    pub sheet: &'a Value,
}

/// A ficha que atualiza um personagem que já existe.
#[derive(Debug, Clone, Copy)]
pub struct CharacterUpdate<'a> {
    pub id: &'a str,
    pub sheet: &'a Value,
    /// `atualizado_em`, em ISO 8601 (`new Date().toISOString()` do site).
    pub updated_at: &'a str,
}

fn write_headers(
    config: &Config,
    session: &Session,
    accept: &str,
    prefer: Option<&str>,
) -> Vec<(String, String)> {
    let mut headers = auth_headers(config, session.access_token());
    headers.push(("Accept".into(), accept.into()));
    if let Some(p) = prefer {
        headers.push(("Prefer".into(), p.into()));
    }
    headers.push(("Content-Type".into(), "application/json".into()));
    headers
}

/// O corpo de um objeto, as chaves na ordem dada.
fn body(fields: Vec<(&str, Value)>) -> String {
    let mut m = Map::new();
    for (k, v) in fields {
        m.insert(k.to_owned(), v);
    }
    js_json(&Value::Object(m))
}

/// O pedido que cria o personagem.
pub(crate) fn insert_request(config: &Config, session: &Session, c: &NewCharacter<'_>) -> Request {
    let b = body(vec![
        ("dono_id", Value::String(c.owner_id.to_owned())),
        (
            "mesa_id",
            c.table_id
                .map_or(Value::Null, |t| Value::String(t.to_owned())),
        ),
        ("nome", Value::String(character_name(c.sheet))),
        ("conceito", Value::String(character_concept(c.sheet))),
        ("ficha", c.sheet.clone()),
    ]);
    Request {
        method: Method::Post,
        url: format!("{}?select=id", config.rest("personagens")),
        headers: write_headers(
            config,
            session,
            "application/vnd.pgrst.object+json",
            Some("missing=default, return=representation"),
        ),
        body: Some(b),
    }
}

/// O pedido que atualiza o personagem.
pub(crate) fn update_request(
    config: &Config,
    session: &Session,
    c: &CharacterUpdate<'_>,
) -> Request {
    let b = body(vec![
        ("nome", Value::String(character_name(c.sheet))),
        ("conceito", Value::String(character_concept(c.sheet))),
        ("ficha", c.sheet.clone()),
        ("atualizado_em", Value::String(c.updated_at.to_owned())),
    ]);
    Request {
        method: Method::Patch,
        url: format!(
            "{}?id={}",
            config.rest("personagens"),
            form_encode(&format!("eq.{}", c.id))
        ),
        headers: write_headers(config, session, "application/json", None),
        body: Some(b),
    }
}

impl<T: Transport> Client<T> {
    /// Cria o personagem e devolve o `id` que o banco deu. A escrita não se
    /// repete: uma falha no meio vira o erro, e nada fica guardado.
    pub async fn insert_character(
        &self,
        session: &Session,
        c: &NewCharacter<'_>,
    ) -> Result<String, Error> {
        let r = self
            .transport()
            .send(insert_request(self.config(), session, c))
            .await?;
        if !r.ok() {
            return Err(Error::from_response(r.status, &r.body));
        }
        let v: Value = serde_json::from_str(&r.body).map_err(|e| Error::Decode(e.to_string()))?;
        v.get("id")
            .and_then(Value::as_str)
            .map(str::to_owned)
            .ok_or_else(|| Error::Decode("a resposta não traz o id".into()))
    }

    /// Atualiza o personagem. Como no site, sem conferir se alguma linha mudou:
    /// o PostgREST dá 204 também quando a policy esconde a linha.
    pub async fn update_character(
        &self,
        session: &Session,
        c: &CharacterUpdate<'_>,
    ) -> Result<(), Error> {
        let r = self
            .transport()
            .send(update_request(self.config(), session, c))
            .await?;
        if r.ok() {
            Ok(())
        } else {
            Err(Error::from_response(r.status, &r.body))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn the_name_comes_from_the_sheet_the_way_the_site_takes_it() {
        assert_eq!(character_name(&json!({"nome": "  Kael  "})), "Kael");
        assert_eq!(character_name(&json!({"id": {"nome": "Sora"}})), "Sora");
        // `??` só passa adiante o que é nulo; o texto vazio de `nome` ganha da ficha de `id`
        assert_eq!(
            character_name(&json!({"nome": "", "id": {"nome": "Sora"}})),
            "Personagem"
        );
        assert_eq!(
            character_name(&json!({"nome": null, "id": {"nome": "Sora"}})),
            "Sora"
        );
        assert_eq!(character_name(&json!({})), "Personagem");
        assert_eq!(character_name(&json!({"nome": "   "})), "Personagem");
        assert_eq!(character_name(&json!({"nome": 7})), "Personagem");
        assert_eq!(
            character_concept(&json!({"id": {"conceito": " Ladino "}})),
            "Ladino"
        );
        assert_eq!(character_concept(&json!({})), "");
    }

    #[test]
    fn numbers_are_written_like_javascript() {
        let v = json!({"a": 1, "b": 1.0, "c": 0.5, "d": -0.0, "e": 100, "f": 2.5e-7, "g": 1e21, "h": [3.0, 0.1]});
        assert_eq!(
            js_json(&v),
            r#"{"a":1,"b":1,"c":0.5,"d":0,"e":100,"f":2.5e-7,"g":1e+21,"h":[3,0.1]}"#
        );
    }

    #[test]
    fn strings_and_keys_are_escaped_like_json_stringify() {
        let v = json!({"x\"y": "a\nb\u{1f}c\\é\u{2028}"});
        assert_eq!(js_json(&v), "{\"x\\\"y\":\"a\\nb\\u001fc\\\\é\u{2028}\"}");
    }
}
