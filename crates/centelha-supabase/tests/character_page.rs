//! A página da ficha salva, só a abertura, contra o site atual (tests/parity/character-page.json, de
//! tools/parity/character-page.mjs): o `main()` do `<script>` do `personagem.astro` rodando de verdade contra o
//! `postgrest-js` real. Para cada cenário o Rust recebe as mesmas respostas e tem de pedir o mesmo (método,
//! endereço, cabeçalhos e corpo de cada rota) e dizer o mesmo: o erro, o destino, o nome, a mesa, o "voltar", a
//! trilha, o XP, os textos, o que entrega ao painel da ficha e o recado do mestre. Sem rede.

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
    CharacterView, Client, Config, Error, Opened, Request, Response, Session, Target, Transport,
    character_link,
};
use serde_json::{Value, json};

fn block_on<F: Future>(f: F) -> F::Output {
    let mut f = pin!(f);
    let mut cx = Context::from_waker(Waker::noop());
    loop {
        if let Poll::Ready(v) = f.as_mut().poll(&mut cx) {
            return v;
        }
    }
}

/// A rota de um pedido, como o gerador a separa.
fn route(method: &str, url: &str) -> Option<&'static str> {
    Some(
        if method == "GET" && url.contains("/rest/v1/personagens?") {
            "pers"
        } else if method == "GET" && url.contains("/rest/v1/mesas?") {
            "mesa"
        } else if method == "GET" && url.contains("/rest/v1/personagem_xp?") {
            "xp"
        } else if method == "POST" && url.contains("/rest/v1/personagens") {
            "insert"
        } else {
            return None;
        },
    )
}

struct Routed {
    queues: RefCell<HashMap<String, VecDeque<Value>>>,
    requests: RefCell<HashMap<&'static str, Vec<Request>>>,
}

impl Transport for Routed {
    async fn send(&self, request: Request) -> Result<Response, Error> {
        let key = route(request.method.as_str(), &request.url).unwrap_or_else(|| {
            panic!(
                "pedido desconhecido: {} {}",
                request.method.as_str(),
                request.url
            )
        });
        self.requests
            .borrow_mut()
            .entry(key)
            .or_default()
            .push(request);
        // a fila anda enquanto tem mais de uma resposta; a última se repete (como o `fetch` de mentira do gerador)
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
        let status = r["status"].as_u64().unwrap() as u16;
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

fn reference() -> Value {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/parity/character-page.json");
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

fn request_json(req: &Request) -> Value {
    let mut headers: Vec<(String, String)> = req
        .headers
        .iter()
        .map(|(k, v)| (k.to_lowercase(), v.clone()))
        .filter(|(k, _)| k != "x-client-info")
        .collect();
    headers.sort();
    json!({
        "method": req.method.as_str(),
        "url": req.url,
        "headers": headers.iter().map(|(k, v)| json!([k, v])).collect::<Vec<_>>(),
        "body": req.body,
    })
}

const BASE: &str = "/centelha/";

/// O que a página escreveu, dito do que o Rust entrega.
fn facts_of(opened: &Opened) -> Value {
    match opened {
        Opened::Failed(text) => json!({"erro": text, "pagina": false, "replace": null}),
        Opened::Created { id } => json!({
            "erro": null,
            "pagina": false,
            "replace": character_link(id).href(BASE),
        }),
        Opened::Ready(v) => view_facts(v),
        Opened::NoSession | Opened::Unreachable => panic!("sem sessão no teste"),
    }
}

fn view_facts(v: &CharacterView) -> Value {
    let crumbs: Vec<Value> = v.crumbs.as_ref().map_or_else(Vec::new, |list| {
        vec![Value::Array(
            list.iter()
                .map(|c| match &c.link {
                    Some(l) => json!({"label": c.label, "href": l.href(BASE)}),
                    None => json!({"label": c.label}),
                })
                .collect(),
        )]
    });
    let field = |text: &str| json!({"valor": text, "somenteLeitura": !v.can_edit});
    json!({
        "erro": null,
        "pagina": true,
        "replace": null,
        "nome": v.name,
        "mesaTexto": v.table_text,
        "voltar": {"href": v.back.href(BASE), "texto": v.back_text},
        "trilha": crumbs,
        "areaDoMestre": v.is_game_master,
        "xpNota": v.xp_note,
        "textos": {
            "descricao": field(&v.texts.description),
            "historia": field(&v.texts.history),
            "background": field(&v.texts.background),
            "anotacoes": field(&v.texts.notes),
        },
        "painel": {
            "carregada": v.sheet.clone().unwrap_or(Value::Null),
            "readOnly": !v.can_edit,
            "budgetLocked": v.budget_locked(),
            "budgetValor": v.budget_value,
        },
        "painelChamadas": 1,
        "recado": v.review_note.as_ref().map(|n| format!("O mestre pediu ajustes: {n}")),
    })
}

#[test]
fn the_page_asks_for_and_writes_what_the_site_does_for_every_answer() {
    let r = reference();
    let cases = r["cases"].as_array().unwrap();
    assert_eq!(cases.len() as u64, r["counts"]["cases"].as_u64().unwrap());
    assert!(cases.len() >= 90, "só {} cenários", cases.len());
    let session = Session::new(r["token"].as_str().unwrap());
    let user = r["uid"].as_str().unwrap();
    let mut diffs: Vec<String> = Vec::new();
    for c in cases {
        let name = c["name"].as_str().unwrap();
        let scenario = &c["scenario"];
        let out = &c["out"];
        let mut queues: HashMap<String, VecDeque<Value>> = HashMap::new();
        for (k, v) in scenario["responses"].as_object().unwrap() {
            let list: VecDeque<Value> = match v {
                Value::Array(a) => a.iter().cloned().collect(),
                other => VecDeque::from([other.clone()]),
            };
            queues.insert(k.clone(), list);
        }
        let transport = Routed {
            queues: RefCell::new(queues),
            requests: RefCell::new(HashMap::new()),
        };
        let client = Client::new(
            Config::new(r["url"].as_str().unwrap(), r["anon"].as_str().unwrap()),
            transport,
        );
        let q = &scenario["query"];
        let target = Target::from_query(q["id"].as_str(), q["novo"].as_str(), q["mesa"].as_str());
        let opened = block_on(client.open_character(&session, user, &target));

        // o que a página escreveu
        let mut got = facts_of(&opened);
        let mut want = out["facts"].clone();
        // diferença de propósito: a resposta do insert sem `id` (o PostgREST nunca a dá) o site segue como
        // `?id=undefined`; aqui vira o erro de criar, em vez de levar a pessoa a uma página sem ficha
        if name == "novo/corpo-sem-id" {
            want = json!({"erro": got["erro"], "pagina": false, "replace": null});
        }
        // a parte do painel só vale com a página aberta; o resto é igual nos dois
        if want["pagina"] == json!(false) {
            got = json!({"erro": got["erro"], "pagina": false, "replace": got["replace"]});
            want = json!({"erro": want["erro"], "pagina": false, "replace": want["replace"]});
        }
        if got != want {
            diffs.push(format!("{name}: a página\n  Rust {got}\n  site {want}"));
        }

        // os pedidos, rota por rota
        let sent = client.transport().requests.borrow();
        for (key, wanted) in out["requests"].as_object().unwrap() {
            let wanted = wanted.as_array().unwrap();
            let seen: Vec<Value> = sent
                .get(key.as_str())
                .map(|v| v.iter().map(request_json).collect())
                .unwrap_or_default();
            if &seen != wanted {
                diffs.push(format!(
                    "{name}: pedidos de {key}\n  Rust {seen:?}\n  site {wanted:?}"
                ));
            }
        }
    }
    assert!(
        diffs.is_empty(),
        "{} diferenças:\n{}",
        diffs.len(),
        diffs.join("\n")
    );
}

#[test]
fn the_texts_are_the_ones_of_the_page() {
    use centelha_supabase::{
        BACK_TO_LIST_TEXT, BACK_TO_TABLE_TEXT, DEFAULT_NAME, NO_CHARACTER_TEXT, NOT_FOUND_TEXT,
        STANDALONE_TABLE_TEXT, WAITING_XP_TEXT, create_error_text, load_error_text,
    };
    assert_eq!(NO_CHARACTER_TEXT, "Personagem não informado.");
    assert_eq!(
        NOT_FOUND_TEXT,
        "Personagem não encontrado ou você não tem acesso a ele."
    );
    assert_eq!(DEFAULT_NAME, "Personagem");
    assert_eq!(STANDALONE_TABLE_TEXT, "Sem mesa (personagem avulso)");
    assert_eq!(BACK_TO_TABLE_TEXT, "‹ voltar à mesa");
    assert_eq!(BACK_TO_LIST_TEXT, "‹ mesas / fichas");
    assert_eq!(WAITING_XP_TEXT, "Aguardando o mestre definir seu XP.");
    let e = Error::Http {
        status: 400,
        code: None,
        message: "m".into(),
    };
    assert_eq!(load_error_text(&e), "Erro: m");
    assert_eq!(create_error_text(&e), "Não deu para criar o personagem: m");
}
