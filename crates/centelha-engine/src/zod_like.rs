//! O núcleo de conferência que o contrato da fonte da criatura precisa, com o
//! comportamento do Zod 3 (3.25) que o site atual usa em
//! `scripts/criatura-schema.mjs`: os mesmos problemas, nos mesmos caminhos, com
//! as mesmas mensagens e na mesma ordem, e o valor de saída com as chaves na
//! ordem do contrato.
//!
//! O que o Zod faz e este núcleo repete:
//! - cada tipo confere o seu e **junta todos os problemas** (não para no
//!   primeiro); um tipo errado **aborta** o valor (o pai também), e uma regra
//!   que falha (tamanho, expressão, `refine`) só o **suja**: o pai segue, e os
//!   `refine` dos pais ainda rodam sobre o valor sujo;
//! - o objeto estrito confere os campos na ordem do contrato e, depois deles,
//!   as chaves que sobram (uma frase só, com a lista);
//! - o objeto de saída tem as chaves do contrato na ordem do contrato (a chave
//!   que não veio e é opcional some), o mapa (`record`) as tem na ordem do
//!   JavaScript (os índices primeiro);
//! - a união devolve a primeira opção sem problema; senão a primeira que só
//!   ficou suja (com os problemas dela); senão um problema só, "Invalid
//!   input", com os problemas de cada opção que reclamou;
//! - `trim` muda o valor de saída.

use serde_json::{Map, Value};

use crate::js;
use crate::sheet::value::is_js_space;

/// Um passo do caminho de um problema: a chave de um objeto ou o índice de uma lista.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PathKey {
    Key(String),
    Index(usize),
}

/// Um problema achado na fonte: o código do Zod (`invalid_type`, `too_small`,
/// `custom`...), o caminho, a mensagem (a do Zod em inglês para a forma, a
/// escrita no contrato em português para as regras) e, na união que não
/// aceitou nenhuma opção, os problemas de cada opção.
#[derive(Debug, Clone, PartialEq)]
pub struct Issue {
    pub code: &'static str,
    pub path: Vec<PathKey>,
    pub message: String,
    pub union_errors: Vec<Vec<Issue>>,
}

impl Issue {
    /// O caminho em texto, com ponto: `habilidadesEspeciais.0.categoria` (vazio
    /// na raiz).
    pub fn path_text(&self) -> String {
        self.path
            .iter()
            .map(|k| match k {
                PathKey::Key(s) => s.clone(),
                PathKey::Index(i) => i.to_string(),
            })
            .collect::<Vec<_>>()
            .join(".")
    }
}

/// Uma regra de texto por expressão: aceita o texto?
pub(crate) type TextCheck = fn(&str) -> bool;

/// Uma regra que o texto confere, na ordem em que o contrato a escreveu.
#[derive(Clone)]
pub(crate) enum StrCheck {
    /// `.trim()`: o valor de saída perde os espaços das pontas.
    Trim,
    /// `.min(n)`.
    Min(usize),
    /// `.regex(...)`: a expressão (como função) aceita o texto.
    Regex(TextCheck),
}

/// Uma regra de número, na ordem do contrato.
#[derive(Clone, Copy)]
pub(crate) enum NumCheck {
    Int,
    Finite,
    /// `.min(n)` ou `.nonnegative()` (inclusivo) e `.positive()` (exclusivo).
    Min(f64, bool),
    Max(f64),
}

/// O que um `refine` ou `superRefine` pode fazer: dar um problema (`custom`) num
/// caminho relativo ao do valor que ele confere.
pub(crate) struct RefineCtx<'a> {
    path: &'a [PathKey],
    issues: &'a mut Vec<Issue>,
    added: bool,
}

impl RefineCtx<'_> {
    pub(crate) fn add(&mut self, relative: &[PathKey], message: impl Into<String>) {
        let mut path = self.path.to_vec();
        path.extend_from_slice(relative);
        self.issues.push(Issue {
            code: "custom",
            path,
            message: message.into(),
            union_errors: Vec::new(),
        });
        self.added = true;
    }
}

/// Um `refine` ou `superRefine`: lê o valor de saída e dá os problemas dele.
pub(crate) type Refine = fn(&Value, &mut RefineCtx<'_>);

/// O contrato, como árvore.
#[derive(Clone)]
pub(crate) enum Schema {
    Str(Vec<StrCheck>),
    Num(Vec<NumCheck>),
    Bool,
    /// `z.literal(v)`.
    Lit(Value),
    Enum(Vec<String>),
    Arr {
        item: Box<Schema>,
        min: usize,
    },
    Tuple(Vec<Schema>),
    /// Objeto estrito: a lista é a ordem do contrato.
    Obj(Vec<(String, Schema)>),
    Record {
        key: Box<Schema>,
        value: Box<Schema>,
    },
    Union(Vec<Schema>),
    Optional(Box<Schema>),
    Nullable(Box<Schema>),
    Refined(Box<Schema>, Refine),
}

enum Res {
    Valid(Option<Value>),
    Dirty(Option<Value>),
    Aborted,
}

struct State {
    path: Vec<PathKey>,
    issues: Vec<Issue>,
}

impl State {
    fn add(&mut self, code: &'static str, message: String) {
        self.issues.push(Issue {
            code,
            path: self.path.clone(),
            message,
            union_errors: Vec::new(),
        });
    }
}

fn parsed_type(v: Option<&Value>) -> &'static str {
    match v {
        None => "undefined",
        Some(Value::Null) => "null",
        Some(Value::Bool(_)) => "boolean",
        Some(Value::Number(_)) => "number",
        Some(Value::String(_)) => "string",
        Some(Value::Array(_)) => "array",
        Some(Value::Object(_)) => "object",
    }
}

fn joined(values: &[String], separator: &str) -> String {
    values
        .iter()
        .map(|v| format!("'{v}'"))
        .collect::<Vec<_>>()
        .join(separator)
}

/// As chaves de um objeto na ordem das propriedades do JavaScript: os índices
/// (`"0"`, `"12"`) em ordem crescente, depois as outras como vieram.
pub(crate) fn js_key_order(map: &Map<String, Value>) -> Vec<&String> {
    let index = |k: &str| -> Option<u64> {
        let canonical = k == "0" || (!k.starts_with('0') && !k.is_empty());
        (canonical && k.bytes().all(|b| b.is_ascii_digit()))
            .then(|| k.parse::<u64>().ok())
            .flatten()
            .filter(|n| *n < 4_294_967_295)
    };
    let mut numeric: Vec<(&String, u64)> = Vec::new();
    let mut named: Vec<&String> = Vec::new();
    for k in map.keys() {
        match index(k) {
            Some(n) => numeric.push((k, n)),
            None => named.push(k),
        }
    }
    numeric.sort_by_key(|(_, n)| *n);
    numeric.into_iter().map(|(k, _)| k).chain(named).collect()
}

fn utf16_len(s: &str) -> usize {
    s.encode_utf16().count()
}

impl Schema {
    /// `schema.safeParse(data)`: o valor de saída, ou todos os problemas.
    pub(crate) fn safe_parse(&self, data: &Value) -> Result<Value, Vec<Issue>> {
        let mut st = State {
            path: Vec::new(),
            issues: Vec::new(),
        };
        match self.parse(Some(data), &mut st) {
            Res::Valid(v) => Ok(v.unwrap_or(Value::Null)),
            Res::Dirty(_) | Res::Aborted => Err(st.issues),
        }
    }

    fn type_issue(expected: &str, data: Option<&Value>, st: &mut State) {
        let received = parsed_type(data);
        let message = if received == "undefined" {
            "Required".to_owned()
        } else {
            format!("Expected {expected}, received {received}")
        };
        st.add("invalid_type", message);
    }

    #[expect(
        clippy::too_many_lines,
        reason = "port de função grande do TypeScript: a mesma forma da fonte deixa a paridade legível"
    )]
    fn parse(&self, data: Option<&Value>, st: &mut State) -> Res {
        match self {
            Schema::Str(checks) => {
                let Some(Value::String(s)) = data else {
                    Self::type_issue("string", data, st);
                    return Res::Aborted;
                };
                let mut v = s.clone();
                let mut dirty = false;
                for check in checks {
                    match check {
                        StrCheck::Trim => v = v.trim_matches(is_js_space).into(),
                        StrCheck::Min(n) => {
                            if utf16_len(&v) < *n {
                                st.add(
                                    "too_small",
                                    format!("String must contain at least {n} character(s)"),
                                );
                                dirty = true;
                            }
                        }
                        StrCheck::Regex(f) => {
                            if !f(&v) {
                                st.add("invalid_string", "Invalid".to_owned());
                                dirty = true;
                            }
                        }
                    }
                }
                finish(dirty, Some(Value::String(v)))
            }
            Schema::Num(checks) => {
                let Some(Value::Number(n)) = data else {
                    Self::type_issue("number", data, st);
                    return Res::Aborted;
                };
                let x = n.as_f64().unwrap_or(f64::NAN);
                let mut dirty = false;
                for check in checks {
                    match *check {
                        NumCheck::Int => {
                            if !(x.is_finite() && x.fract() == 0.0) {
                                st.add("invalid_type", "Expected integer, received float".into());
                                dirty = true;
                            }
                        }
                        NumCheck::Finite => {
                            if !x.is_finite() {
                                st.add("not_finite", "Number must be finite".into());
                                dirty = true;
                            }
                        }
                        NumCheck::Min(v, inclusive) => {
                            if if inclusive { x < v } else { x <= v } {
                                let how = if inclusive {
                                    "greater than or equal to "
                                } else {
                                    "greater than "
                                };
                                st.add(
                                    "too_small",
                                    format!("Number must be {how}{}", js::number_to_string(v)),
                                );
                                dirty = true;
                            }
                        }
                        NumCheck::Max(v) => {
                            if x > v {
                                st.add(
                                    "too_big",
                                    format!(
                                        "Number must be less than or equal to {}",
                                        js::number_to_string(v)
                                    ),
                                );
                                dirty = true;
                            }
                        }
                    }
                }
                finish(dirty, data.cloned())
            }
            Schema::Bool => {
                if let Some(Value::Bool(_)) = data {
                    Res::Valid(data.cloned())
                } else {
                    Self::type_issue("boolean", data, st);
                    Res::Aborted
                }
            }
            Schema::Lit(want) => {
                if data.is_some_and(|d| literal_equal(d, want)) {
                    Res::Valid(data.cloned())
                } else {
                    st.add(
                        "invalid_literal",
                        format!("Invalid literal value, expected {want}"),
                    );
                    Res::Aborted
                }
            }
            Schema::Enum(values) => {
                let Some(Value::String(s)) = data else {
                    Self::type_issue(&joined(values, " | "), data, st);
                    return Res::Aborted;
                };
                if values.contains(s) {
                    Res::Valid(data.cloned())
                } else {
                    st.add(
                        "invalid_enum_value",
                        format!(
                            "Invalid enum value. Expected {}, received '{s}'",
                            joined(values, " | ")
                        ),
                    );
                    Res::Aborted
                }
            }
            Schema::Arr { item, min } => {
                let Some(Value::Array(list)) = data else {
                    Self::type_issue("array", data, st);
                    return Res::Aborted;
                };
                let mut dirty = false;
                if list.len() < *min {
                    st.add(
                        "too_small",
                        format!("Array must contain at least {min} element(s)"),
                    );
                    dirty = true;
                }
                let mut out = Vec::with_capacity(list.len());
                let mut aborted = false;
                for (i, x) in list.iter().enumerate() {
                    st.path.push(PathKey::Index(i));
                    match item.parse(Some(x), st) {
                        Res::Aborted => aborted = true,
                        Res::Dirty(v) => {
                            dirty = true;
                            out.push(v.unwrap_or(Value::Null));
                        }
                        Res::Valid(v) => out.push(v.unwrap_or(Value::Null)),
                    }
                    st.path.pop();
                }
                if aborted {
                    Res::Aborted
                } else {
                    finish(dirty, Some(Value::Array(out)))
                }
            }
            Schema::Tuple(items) => {
                let Some(Value::Array(list)) = data else {
                    Self::type_issue("array", data, st);
                    return Res::Aborted;
                };
                if list.len() < items.len() {
                    st.add(
                        "too_small",
                        format!("Array must contain at least {} element(s)", items.len()),
                    );
                    return Res::Aborted;
                }
                let mut dirty = false;
                if list.len() > items.len() {
                    st.add(
                        "too_big",
                        format!("Array must contain at most {} element(s)", items.len()),
                    );
                    dirty = true;
                }
                let mut out = Vec::new();
                let mut aborted = false;
                for (i, schema) in items.iter().enumerate() {
                    st.path.push(PathKey::Index(i));
                    match schema.parse(Some(&list[i]), st) {
                        Res::Aborted => aborted = true,
                        Res::Dirty(v) => {
                            dirty = true;
                            out.push(v.unwrap_or(Value::Null));
                        }
                        Res::Valid(v) => out.push(v.unwrap_or(Value::Null)),
                    }
                    st.path.pop();
                }
                if aborted {
                    Res::Aborted
                } else {
                    finish(dirty, Some(Value::Array(out)))
                }
            }
            Schema::Obj(shape) => {
                let Some(Value::Object(map)) = data else {
                    Self::type_issue("object", data, st);
                    return Res::Aborted;
                };
                let extra: Vec<&String> = js_key_order(map)
                    .into_iter()
                    .filter(|k| !shape.iter().any(|(name, _)| name == *k))
                    .collect();
                let mut results = Vec::with_capacity(shape.len());
                for (name, schema) in shape {
                    st.path.push(PathKey::Key(name.clone()));
                    results.push(schema.parse(map.get(name), st));
                    st.path.pop();
                }
                let mut dirty = false;
                if !extra.is_empty() {
                    let keys: Vec<String> = extra.iter().map(|k| (*k).clone()).collect();
                    st.add(
                        "unrecognized_keys",
                        format!("Unrecognized key(s) in object: {}", joined(&keys, ", ")),
                    );
                    dirty = true;
                }
                let mut out = Map::new();
                let mut aborted = false;
                for ((name, _), r) in shape.iter().zip(results) {
                    match r {
                        Res::Aborted => aborted = true,
                        Res::Dirty(v) => {
                            dirty = true;
                            if let Some(v) = v {
                                out.insert(name.clone(), v);
                            }
                        }
                        Res::Valid(v) => {
                            if let Some(v) = v {
                                out.insert(name.clone(), v);
                            }
                        }
                    }
                }
                if aborted {
                    Res::Aborted
                } else {
                    finish(dirty, Some(Value::Object(out)))
                }
            }
            Schema::Record { key, value } => {
                let Some(Value::Object(map)) = data else {
                    Self::type_issue("object", data, st);
                    return Res::Aborted;
                };
                let mut out = Map::new();
                let (mut dirty, mut aborted) = (false, false);
                for k in js_key_order(map) {
                    st.path.push(PathKey::Key(k.clone()));
                    let key_result = key.parse(Some(&Value::String(k.clone())), st);
                    let value_result = value.parse(map.get(k), st);
                    st.path.pop();
                    match (key_result, value_result) {
                        (Res::Aborted, _) | (_, Res::Aborted) => aborted = true,
                        (a, b) => {
                            dirty |= matches!(a, Res::Dirty(_)) || matches!(b, Res::Dirty(_));
                            if let Res::Valid(Some(v)) | Res::Dirty(Some(v)) = b {
                                out.insert(k.clone(), v);
                            }
                        }
                    }
                }
                if aborted {
                    Res::Aborted
                } else {
                    finish(dirty, Some(Value::Object(out)))
                }
            }
            Schema::Union(options) => {
                let outer = std::mem::take(&mut st.issues);
                let mut dirty: Option<(Res, Vec<Issue>)> = None;
                let mut reported: Vec<Vec<Issue>> = Vec::new();
                for option in options {
                    let r = option.parse(data, st);
                    let child = std::mem::take(&mut st.issues);
                    match r {
                        Res::Valid(_) => {
                            st.issues = outer;
                            return r;
                        }
                        Res::Dirty(_) if dirty.is_none() => {
                            if !child.is_empty() {
                                reported.push(child.clone());
                            }
                            dirty = Some((r, child));
                        }
                        _ => {
                            if !child.is_empty() {
                                reported.push(child);
                            }
                        }
                    }
                }
                st.issues = outer;
                if let Some((r, issues)) = dirty {
                    st.issues.extend(issues);
                    return r;
                }
                st.issues.push(Issue {
                    code: "invalid_union",
                    path: st.path.clone(),
                    message: "Invalid input".into(),
                    union_errors: reported,
                });
                Res::Aborted
            }
            Schema::Optional(inner) => {
                if data.is_none() {
                    Res::Valid(None)
                } else {
                    inner.parse(data, st)
                }
            }
            Schema::Nullable(inner) => {
                if matches!(data, Some(Value::Null)) {
                    Res::Valid(data.cloned())
                } else {
                    inner.parse(data, st)
                }
            }
            Schema::Refined(inner, check) => {
                let (mut dirty, value) = match inner.parse(data, st) {
                    Res::Aborted => return Res::Aborted,
                    Res::Dirty(v) => (true, v),
                    Res::Valid(v) => (false, v),
                };
                let path = st.path.clone();
                let mut ctx = RefineCtx {
                    path: &path,
                    issues: &mut st.issues,
                    added: false,
                };
                check(value.as_ref().unwrap_or(&Value::Null), &mut ctx);
                dirty |= ctx.added;
                finish(dirty, value)
            }
        }
    }
}

fn finish(dirty: bool, v: Option<Value>) -> Res {
    if dirty { Res::Dirty(v) } else { Res::Valid(v) }
}

/// `data !== literal` do JavaScript, para os literais do contrato (texto,
/// booleano e número).
fn literal_equal(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => x.as_f64() == y.as_f64(),
        _ => a == b,
    }
}
