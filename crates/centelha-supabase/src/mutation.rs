//! Escrever numa tabela do PostgREST como o `postgrest-js` 2.112.3 do site
//! atual: `insert`, `upsert`, `update` e `delete`, com os filtros, o retorno
//! (`select`) e a forma da resposta (`single`, `maybeSingle`).
//!
//! O pedido sai como dado (ADR 0007). A ordem em que as chamadas são feitas é
//! a ordem da consulta, como no `postgrest-js` (`id=eq.1&select=id` quando o
//! `.select('id')` vem depois do `.eq`), e o corpo é escrito como o
//! `JSON.stringify` o escreve ([`js_json`]). Os cabeçalhos são os que ele
//! monta: `Accept` só no `single`, `Prefer` com o que foi pedido (a resolução
//! do `upsert`, a contagem, `missing=default`, `return=representation`), e
//! `Content-Type: application/json` em toda escrita, inclusive no `delete`.
//!
//! A segurança é do banco (RLS e funções, ADR 0007): nada aqui decide quem
//! pode escrever. Uma escrita que a policy esconde **não dá erro**: o
//! PostgREST responde 204 (ou uma lista vazia com `return=representation`) e
//! não muda linha nenhuma; quem chama confere o que voltou se isso importar.
//!
//! A resposta segue o `processResponse` do `postgrest-js`: corpo vazio é
//! `null`; 404 com uma lista vira lista vazia (sem erro); 404 sem corpo vira
//! 204; o erro é o corpo JSON do PostgREST.

use serde_json::Value;

use crate::Error;
use crate::config::Config;
use crate::config::Session;
use crate::http::{Method, Request, Response, form_encode};
use crate::query::{auth_headers, clean_columns, in_list};
use crate::write::js_json;

/// O que o servidor conta junto (`count` do `postgrest-js`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Count {
    Exact,
    Planned,
    Estimated,
}

impl Count {
    fn as_str(self) -> &'static str {
        match self {
            Count::Exact => "exact",
            Count::Planned => "planned",
            Count::Estimated => "estimated",
        }
    }
}

/// As opções do `upsert`.
#[derive(Debug, Clone, Copy, Default)]
pub struct UpsertOptions<'a> {
    /// `onConflict`: a coluna (ou colunas, separadas por vírgula) que decide o conflito.
    pub on_conflict: Option<&'a str>,
    /// `ignoreDuplicates`: ignorar a linha repetida em vez de mesclar.
    pub ignore_duplicates: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Verb {
    Insert,
    Upsert {
        ignore_duplicates: bool,
    },
    Update,
    Delete,
    /// `rpc(nome, args)`: uma função do banco que faz efeito (`POST /rpc/<nome>`).
    Rpc,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Shape {
    List,
    Single,
    MaybeSingle,
}

/// Uma escrita numa tabela, como o `from(tabela).insert(...)` do site.
#[derive(Debug, Clone, PartialEq)]
pub struct Mutation {
    table: String,
    verb: Verb,
    body: Option<Value>,
    /// A consulta, na ordem das chamadas.
    params: Vec<(String, String)>,
    count: Option<Count>,
    missing_default: bool,
    returning: bool,
    shape: Shape,
}

impl Mutation {
    fn new(table: &str, verb: Verb, body: Option<Value>) -> Self {
        Mutation {
            table: table.to_owned(),
            verb,
            body,
            params: Vec::new(),
            count: None,
            missing_default: false,
            returning: false,
            shape: Shape::List,
        }
    }

    /// As colunas de um corpo em lista (`columns="a","b"`, sem repetidas, na
    /// ordem em que aparecem).
    fn columns_param(&mut self) {
        let Some(Value::Array(rows)) = &self.body else {
            return;
        };
        let mut columns: Vec<&str> = Vec::new();
        for row in rows {
            if let Value::Object(m) = row {
                for k in m.keys() {
                    if !columns.contains(&k.as_str()) {
                        columns.push(k);
                    }
                }
            }
        }
        if !columns.is_empty() {
            let quoted: Vec<String> = columns.iter().map(|c| format!("\"{c}\"")).collect();
            self.params.push(("columns".into(), quoted.join(",")));
        }
    }

    /// `insert(valores)`: um objeto ou uma lista de objetos.
    pub fn insert(table: &str, values: Value) -> Self {
        let mut m = Mutation::new(table, Verb::Insert, Some(values));
        m.columns_param();
        m
    }

    /// `upsert(valores, { onConflict, ignoreDuplicates })`.
    pub fn upsert(table: &str, values: Value, options: UpsertOptions<'_>) -> Self {
        let mut m = Mutation::new(
            table,
            Verb::Upsert {
                ignore_duplicates: options.ignore_duplicates,
            },
            Some(values),
        );
        if let Some(c) = options.on_conflict {
            m.params.push(("on_conflict".into(), c.to_owned()));
        }
        m.columns_param();
        m
    }

    /// `update(valores)`: um objeto; os filtros dizem quais linhas.
    pub fn update(table: &str, values: Value) -> Self {
        Mutation::new(table, Verb::Update, Some(values))
    }

    /// `delete()`: os filtros dizem quais linhas.
    pub fn delete(table: &str) -> Self {
        Mutation::new(table, Verb::Delete, None)
    }

    /// `rpc(nome, args)`: chama uma função do banco com os argumentos (um
    /// objeto, na ordem em que o site os escreve). Sem argumentos (`None`) vai
    /// `{}`, como o `args = {}` do `postgrest-js`; `Some(Value::Null)` manda
    /// `null`, como o `rpc(nome, null)` dele. A
    /// função que devolve `void` responde sem corpo (`data` é `null`); a que
    /// devolve texto, número ou objeto traz o valor em `data`.
    pub fn rpc(name: &str, args: Option<Value>) -> Self {
        let body = args.unwrap_or_else(|| Value::Object(serde_json::Map::default()));
        Mutation::new(&format!("rpc/{name}"), Verb::Rpc, Some(body))
    }

    /// `{ count }`: o servidor conta as linhas (`Prefer: count=...`).
    pub fn count(mut self, mode: Count) -> Self {
        self.count = Some(mode);
        self
    }

    /// `{ defaultToNull: false }`: a coluna que falta usa o padrão do banco
    /// (`Prefer: missing=default`).
    pub fn missing_default(mut self) -> Self {
        self.missing_default = true;
        self
    }

    /// `coluna = valor`.
    #[expect(
        clippy::needless_pass_by_value,
        reason = "API pública do CONTRACTS.md: o chamador passa o valor (`.eq(\"id\", 5)`) como no postgrest-js"
    )]
    pub fn eq(mut self, column: &str, value: impl ToString) -> Self {
        self.params
            .push((column.to_owned(), format!("eq.{}", value.to_string())));
        self
    }

    /// `coluna <> valor`.
    #[expect(
        clippy::needless_pass_by_value,
        reason = "API pública do CONTRACTS.md: o chamador passa o valor (`.eq(\"id\", 5)`) como no postgrest-js"
    )]
    pub fn neq(mut self, column: &str, value: impl ToString) -> Self {
        self.params
            .push((column.to_owned(), format!("neq.{}", value.to_string())));
        self
    }

    /// `coluna` em uma lista (sem repetidos; o valor com vírgula ou parêntese vai entre aspas).
    pub fn is_in<V: ToString>(mut self, column: &str, values: impl IntoIterator<Item = V>) -> Self {
        self.params
            .push((column.to_owned(), format!("in.({})", in_list(values))));
        self
    }

    /// `.select(colunas)`: devolve as linhas escritas (`Prefer: return=representation`).
    pub fn select(mut self, columns: &str) -> Self {
        self.params.push(("select".into(), clean_columns(columns)));
        self.returning = true;
        self
    }

    /// `.single()`: exatamente uma linha de volta (o PostgREST dá erro se não for uma).
    pub fn single(mut self) -> Self {
        self.shape = Shape::Single;
        self
    }

    /// `.maybeSingle()`: nenhuma ou uma linha de volta.
    pub fn maybe_single(mut self) -> Self {
        self.shape = Shape::MaybeSingle;
        self
    }

    /// O pedido com a sessão do usuário.
    pub fn request(&self, config: &Config, session: &Session) -> Request {
        let mut headers = auth_headers(config, session.access_token());
        if self.shape == Shape::Single {
            headers.push(("Accept".into(), "application/vnd.pgrst.object+json".into()));
        }
        let mut prefer: Vec<String> = Vec::new();
        if let Verb::Upsert { ignore_duplicates } = self.verb {
            let how = if ignore_duplicates { "ignore" } else { "merge" };
            prefer.push(format!("resolution={how}-duplicates"));
        }
        if let Some(c) = self.count {
            prefer.push(format!("count={}", c.as_str()));
        }
        if self.missing_default && matches!(self.verb, Verb::Insert | Verb::Upsert { .. }) {
            prefer.push("missing=default".into());
        }
        if self.returning {
            prefer.push("return=representation".into());
        }
        if !prefer.is_empty() {
            headers.push(("Prefer".into(), prefer.join(", ")));
        }
        headers.push(("Content-Type".into(), "application/json".into()));
        let mut url = config.rest(&self.table);
        for (i, (k, v)) in self.params.iter().enumerate() {
            url.push(if i == 0 { '?' } else { '&' });
            url.push_str(&form_encode(k));
            url.push('=');
            url.push_str(&form_encode(v));
        }
        Request {
            method: match self.verb {
                Verb::Insert | Verb::Upsert { .. } | Verb::Rpc => Method::Post,
                Verb::Update => Method::Patch,
                Verb::Delete => Method::Delete,
            },
            url,
            headers,
            body: self.body.as_ref().map(js_json),
            bytes: None,
        }
    }

    /// A resposta como o `postgrest-js` a entende (`processResponse`).
    pub fn finish(&self, r: &Response) -> Result<Written, Error> {
        if r.ok() {
            let data = if r.body.is_empty() {
                Value::Null
            } else {
                serde_json::from_str::<Value>(&r.body).map_err(|_| Error::Http {
                    status: r.status,
                    code: None,
                    message: r.body.clone(),
                })?
            };
            let count = self.count.and_then(|_| {
                r.header("content-range")
                    .and_then(|h| h.split('/').nth(1))
                    .and_then(js_parse_int)
            });
            let data = match (self.shape, data) {
                (Shape::MaybeSingle, Value::Array(mut rows)) => match rows.len() {
                    0 => Value::Null,
                    1 => rows.swap_remove(0),
                    _ => {
                        return Err(Error::Http {
                            status: 406,
                            code: Some("PGRST116".into()),
                            message: "JSON object requested, multiple (or no) rows returned".into(),
                        });
                    }
                },
                (_, data) => data,
            };
            return Ok(Written {
                status: r.status,
                data,
                count,
            });
        }
        match serde_json::from_str::<Value>(&r.body) {
            Ok(Value::Array(_)) if r.status == 404 => Ok(Written {
                status: 200,
                data: Value::Array(Vec::new()),
                count: None,
            }),
            Ok(Value::Null) => Ok(Written {
                status: r.status,
                data: Value::Null,
                count: None,
            }),
            Ok(Value::Object(m)) => Err(Error::Http {
                status: r.status,
                code: m.get("code").and_then(Value::as_str).map(str::to_owned),
                message: m
                    .get("message")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_owned(),
            }),
            Ok(_) => Err(Error::Http {
                status: r.status,
                code: None,
                message: String::new(),
            }),
            Err(_) if r.status == 404 && r.body.is_empty() => Ok(Written {
                status: 204,
                data: Value::Null,
                count: None,
            }),
            Err(_) => Err(Error::Http {
                status: r.status,
                code: None,
                message: r.body.clone(),
            }),
        }
    }
}

/// O que a escrita devolveu.
#[derive(Debug, Clone, PartialEq)]
pub struct Written {
    /// A situação HTTP (o 404 sem corpo vira 204, e o 404 com lista vira 200, como no `postgrest-js`).
    pub status: u16,
    /// As linhas devolvidas (`return=representation`): uma lista, um objeto
    /// (`single` e `maybeSingle`) ou `null` quando o corpo veio vazio.
    pub data: Value,
    /// O total contado, quando se pediu a contagem e o servidor mandou o `Content-Range`.
    pub count: Option<u64>,
}

/// `parseInt(texto)` (base 10) do JavaScript para o total do `Content-Range`.
fn js_parse_int(text: &str) -> Option<u64> {
    let t = text.trim_start();
    let digits: String = t.chars().take_while(char::is_ascii_digit).collect();
    digits.parse().ok()
}
