//! O HTML das duas listas contra o que o site atual escreve (`tests/parity/tables-page.json`, gerado pelo
//! `<script>` do `mesas.astro` com o `fetch` de mentira): para cada cenário, as respostas passam pelo cliente
//! do `centelha-supabase` (como a página as lê) e pelos cartões desta tela, e o resultado tem de ser o HTML
//! do site atual.
//!
//! Antes de comparar, os dois lados perdem o espaço entre as etiquetas (o site atual monta o HTML num modelo
//! com recuos). Do lado do site atual sai, de propósito, o começo do erro das mesas, `Erro ao carregar: `, que
//! aqui diz o quê (`Erro ao carregar mesas: `, regra 9).
//!
//! E do lado do Rust o `style` do retrato volta a ficar sem escape: o site atual escreve o enquadramento cru
//! dentro do atributo (um `"` gravado no banco fecharia o atributo), e aqui ele é escapado como todo texto
//! (regra 9).
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "arquivo de teste: a falha do teste é o aviso"
)]

use std::cell::RefCell;
use std::collections::{HashMap, VecDeque};
use std::future::Future;
use std::pin::pin;
use std::task::{Context, Poll, Waker};

use centelha_supabase::{
    Client, Config, Error, Request, Response, Session, Transport, characters_error_text,
    tables_error_text,
};
use centelha_telas::mesas::{characters_html, tables_html};
use serde_json::{Value, json};

const BASE: &str = "/centelha/";

fn block_on<F: Future>(f: F) -> F::Output {
    let mut f = pin!(f);
    let mut cx = Context::from_waker(Waker::noop());
    loop {
        if let Poll::Ready(v) = f.as_mut().poll(&mut cx) {
            return v;
        }
    }
}

/// A rota de um pedido, como o gerador da referência a separa.
fn route(method: &str, url: &str) -> Option<&'static str> {
    Some(
        if method == "GET" && url.contains("/rest/v1/personagens?") {
            "chars"
        } else if method == "GET" && url.contains("/rest/v1/mesa_membros?") {
            "members"
        } else if method == "POST" && url.contains("/storage/v1/object/sign/personagens") {
            "sign"
        } else {
            return None;
        },
    )
}

/// As respostas do cenário, por rota; a última de cada fila se repete.
struct Routed {
    queues: RefCell<HashMap<String, VecDeque<Value>>>,
}

impl Transport for Routed {
    async fn send(&self, request: Request) -> Result<Response, Error> {
        let key = route(request.method.as_str(), &request.url)
            .unwrap_or_else(|| panic!("pedido desconhecido: {}", request.url));
        let r = {
            let mut queues = self.queues.borrow_mut();
            match queues.get_mut(key) {
                Some(q) if q.len() > 1 => q.pop_front().unwrap(),
                Some(q) if q.len() == 1 => q[0].clone(),
                _ => json!({"status": 599, "json": {"message": "resposta que o cenário não deu"}}),
            }
        };
        if r["network"] == json!(true) {
            return Err(Error::Transport {
                name: "TypeError".into(),
                message: "Failed to fetch".into(),
            });
        }
        let status = u16::try_from(r["status"].as_u64().unwrap()).unwrap();
        let body = match r.get("text") {
            Some(t) => t.as_str().unwrap().to_owned(),
            None if status == 204 => String::new(),
            None => r["json"].to_string(),
        };
        Ok(Response {
            status,
            headers: Vec::new(),
            body,
        })
    }
}

/// Sem o espaço entre as etiquetas.
fn tight(html: &str) -> String {
    let mut out = String::with_capacity(html.len());
    let mut rest = html;
    while let Some(i) = rest.find('>') {
        out.push_str(&rest[..=i]);
        rest = &rest[i + 1..];
        let trimmed = rest.trim_start();
        if trimmed.starts_with('<') {
            rest = trimmed;
        }
    }
    out.push_str(rest);
    out
}

/// Dentro de cada etiqueta, cada sequência de espaços e quebras vira um espaço só (o botão do site atual
/// quebra os atributos em linhas). Só o espaço ASCII: um U+0085 gravado no nome é texto.
fn one_line_tags(html: &str) -> String {
    let mut out = String::with_capacity(html.len());
    let (mut inside, mut space) = (false, false);
    for c in html.chars() {
        if inside && c.is_ascii_whitespace() {
            space = true;
            continue;
        }
        if space {
            out.push(' ');
            space = false;
        }
        match c {
            '<' => inside = true,
            '>' => inside = false,
            _ => {}
        }
        out.push(c);
    }
    out
}

/// O `style` dos retratos sem o escape (o site atual não escapa).
fn raw_styles(html: &str) -> String {
    let mut out = String::new();
    let mut rest = html;
    while let Some(i) = rest.find(" style=\"") {
        let start = i + " style=\"".len();
        let end = rest[start..].find('"').unwrap() + start;
        out.push_str(&rest[..start]);
        out.push_str(
            &rest[start..end]
                .replace("&lt;", "<")
                .replace("&gt;", ">")
                .replace("&amp;", "&"),
        );
        rest = &rest[end..];
    }
    out.push_str(rest);
    out
}

#[test]
fn both_lists_write_the_html_of_the_current_site() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/parity/tables-page.json");
    let r: Value = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    let cases = r["cases"].as_array().unwrap();
    assert!(cases.len() >= 45, "só {} cenários", cases.len());
    let session = Session::new(r["token"].as_str().unwrap());
    let user = r["uid"].as_str().unwrap();
    let mut diffs = Vec::new();
    let mut compared = 0;
    for c in cases {
        let name = c["name"].as_str().unwrap();
        let mut queues = HashMap::new();
        for (k, v) in c["scenario"]["responses"].as_object().unwrap() {
            let list: VecDeque<Value> = match v {
                Value::Array(a) => a.iter().cloned().collect(),
                other => VecDeque::from([other.clone()]),
            };
            queues.insert(k.clone(), list);
        }
        let client = Client::new(
            Config::new(r["url"].as_str().unwrap(), r["anon"].as_str().unwrap()),
            Routed {
                queues: RefCell::new(queues),
            },
        );
        let chars =
            block_on(client.my_characters(&session, user)).map_err(|e| characters_error_text(&e));
        let tables = block_on(client.my_tables(&session, user)).map_err(|e| tables_error_text(&e));
        let dom = &c["out"]["dom"];

        let got = raw_styles(&tight(&characters_html(&chars, BASE)));
        let want = one_line_tags(&tight(dom["listaPers"].as_str().unwrap()));
        if got != want {
            diffs.push(format!("{name}: as fichas\n  Rust {got}\n  site {want}"));
        }
        let got = tight(&tables_html(&tables, BASE));
        let want = tight(dom["lista"].as_str().unwrap()).replacen(
            "<p class=\"erro\">Erro ao carregar: ",
            "<p class=\"erro\">Erro ao carregar mesas: ",
            1,
        );
        if got != want {
            diffs.push(format!("{name}: as mesas\n  Rust {got}\n  site {want}"));
        }
        let any = tables.as_ref().is_ok_and(|t| !t.is_empty());
        if json!(any) != dom["listaTemMesas"] {
            diffs.push(format!(
                "{name}: tem-mesas {any}, site {}",
                dom["listaTemMesas"]
            ));
        }
        compared += 1;
    }
    assert!(
        diffs.is_empty(),
        "{} diferenças:\n{}",
        diffs.len(),
        diffs.join("\n")
    );
    assert_eq!(compared, cases.len());
}
