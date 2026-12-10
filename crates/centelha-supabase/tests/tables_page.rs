//! A página "Mesas / Fichas" contra o site atual (tests/parity/tables-page.json, de
//! tools/parity/tables-page.mjs): o `<script>` do `mesas.astro` rodando de verdade contra o `postgrest-js` e
//! o `storage-js` reais. Para cada cenário o Rust recebe as mesmas respostas e tem de pedir o mesmo (método,
//! endereço, cabeçalhos e corpo de cada rota), montar os mesmos cartões e dizer o mesmo em cada caso (vazio,
//! erro, ação). Sem rede.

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
    CHARACTER_PAGE, CREATING_CHARACTER_TEXT, CREATING_TABLE_TEXT, CharacterCard, Client, Config,
    EMPTY_CHARACTERS, EMPTY_TABLES, Error, JOINING_TABLE_TEXT, Request, Response, Session,
    TableCard, TableRole, Transport, characters_error_text, create_character_error_text,
    create_table_error_text, join_table_error_text, tab_count, tables_error_text,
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
        if method == "GET" && url.contains("/rest/v1/personagens?select=ficha&") {
            "sheet"
        } else if method == "GET" && url.contains("/rest/v1/personagens?") {
            "chars"
        } else if method == "GET" && url.contains("/rest/v1/mesa_membros?") {
            "members"
        } else if method == "POST" && url.contains("/rest/v1/personagens") {
            "insert"
        } else if method == "POST" && url.contains("/rest/v1/rpc/criar_mesa") {
            "criar"
        } else if method == "POST" && url.contains("/rest/v1/rpc/entrar_na_mesa") {
            "entrar"
        } else if method == "POST" && url.contains("/storage/v1/object/sign/personagens") {
            "sign"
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
        .join("../../tests/parity/tables-page.json");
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

fn character_json(c: &CharacterCard) -> Value {
    json!({
        "href": format!("{BASE}{CHARACTER_PAGE}?id={}", c.id),
        "nome": c.name,
        "conceito": c.concept,
        "onde": c.place,
        "retrato": c.portrait,
        "estilo": c.portrait.as_ref().map(|_| c.portrait_style.clone()),
        "vazio": c.portrait.is_none(),
        "mesaNome": c.table_name.clone().unwrap_or_default(),
        "temMesa": c.table_name.is_some(),
        "pos": c.portrait_pos.clone().unwrap_or_else(|| json!({})),
    })
}

fn table_json(t: &TableCard) -> Value {
    json!({
        "href": format!("{BASE}{}?id={}", t.destination(), t.id),
        "papel": t.role.label(),
        "classePapel": if t.role == TableRole::GameMaster { "p-mestre" } else { "p-jogador" },
        "nome": t.name,
        "descricao": t.description,
        "convite": t.invite_code,
    })
}

fn empty_characters_text() -> String {
    EMPTY_CHARACTERS.iter().map(|(t, _)| *t).collect()
}

#[test]
fn the_page_asks_for_and_writes_what_the_site_does_for_every_answer() {
    let r = reference();
    let cases = r["cases"].as_array().unwrap();
    assert_eq!(cases.len() as u64, r["counts"]["cases"].as_u64().unwrap());
    assert!(cases.len() >= 45, "só {} cenários", cases.len());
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
        // as duas listas, como a página as lê
        let chars = block_on(client.my_characters(&session, user));
        let tables = block_on(client.my_tables(&session, user));

        let want = &out["facts"];
        let got_chars = match &chars {
            Ok(list) if list.is_empty() => json!({"vazio": empty_characters_text()}),
            Ok(list) => json!({"cards": list.iter().map(character_json).collect::<Vec<_>>()}),
            Err(e) => json!({"erro": characters_error_text(e)}),
        };
        let got_tables = match &tables {
            Ok(list) if list.is_empty() => json!({"vazio": EMPTY_TABLES}),
            Ok(list) => json!({"cards": list.iter().map(table_json).collect::<Vec<_>>()}),
            Err(e) => json!({"erro": tables_error_text(e)}),
        };
        // o texto de erro das mesas é o do Rust (diferença de propósito: o site atual diz "Erro ao carregar: ")
        let mut want_tables = want["mesas"].clone();
        if let Some(e) = want_tables.get("erro").and_then(Value::as_str) {
            want_tables =
                json!({"erro": e.replacen("Erro ao carregar: ", "Erro ao carregar mesas: ", 1)});
        }
        if got_chars != want["personagens"] {
            diffs.push(format!(
                "{name}: as fichas\n  Rust {got_chars}\n  site {}",
                want["personagens"]
            ));
        }
        if got_tables != want_tables {
            diffs.push(format!(
                "{name}: as mesas\n  Rust {got_tables}\n  site {want_tables}"
            ));
        }
        // as contagens das abas e a classe da lista de mesas
        let count_chars = chars.as_ref().map_or(String::new(), |l| tab_count(l.len()));
        let count_tables = tables
            .as_ref()
            .map_or(String::new(), |l| tab_count(l.len()));
        if count_chars != out["dom"]["contPers"] || count_tables != out["dom"]["contMesas"] {
            diffs.push(format!(
                "{name}: contagens {count_chars:?}/{count_tables:?}, site {}/{}",
                out["dom"]["contPers"], out["dom"]["contMesas"]
            ));
        }

        // as ações, em ordem
        for (i, a) in scenario["actions"]
            .as_array()
            .cloned()
            .unwrap_or_default()
            .iter()
            .enumerate()
        {
            let want = &out["actions"][i];
            if a["do"] == "resumo" {
                // "Ver ficha resumida": o clique lê a ficha e abre o card, ou diz o erro
                let n = a["n"].as_u64().unwrap() as usize;
                let button = &scenario["resumos"][n];
                let id = button["id"].as_str().unwrap();
                let (msg, card) = match block_on(client.character_sheet(&session, id)) {
                    Ok(sheet) => (
                        json!({"text": "", "erro": false}),
                        json!([{"ficha": sheet, "ctx": {
                            "nome": button["nome"],
                            "mesa": button["mesa"],
                            "retrato": button["img"],
                        }}]),
                    ),
                    Err(e) => (
                        json!({"text": centelha_supabase::sheet_error_text(&e), "erro": true}),
                        json!([]),
                    ),
                };
                // o que o card recebe: a ficha e o contexto (o `pos` é o JSON do botão, ou nulo se não for JSON)
                let got_card: Vec<Value> = card
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|c| {
                        let mut ctx = c["ctx"].clone();
                        ctx["retrato"] = match button["img"].as_str() {
                            Some("") | None => Value::Null,
                            Some(s) => json!(s),
                        };
                        ctx["mesa"] = json!(button["mesa"].as_str().unwrap_or(""));
                        ctx["pos"] = serde_json::from_str(button["pos"].as_str().unwrap_or("{}"))
                            .unwrap_or(Value::Null);
                        json!({"ficha": c["ficha"], "ctx": ctx})
                    })
                    .collect();
                if msg != want["msg"]
                    || json!(got_card) != want["card"]
                    || want["botao"]["texto"] != "ver ficha resumida"
                    || want["botao"]["desligado"] != false
                {
                    diffs.push(format!(
                        "{name}: ação {i} (resumo)
  Rust {msg} {got_card:?}
  site {} {} {}",
                        want["msg"], want["card"], want["botao"]
                    ));
                }
                continue;
            }
            let (msg, href): (Value, Option<String>) = match a["do"].as_str().unwrap() {
                "novo" => match block_on(client.create_blank_character(&session, user)) {
                    Ok(id) => (
                        json!({"text": CREATING_CHARACTER_TEXT, "erro": false}),
                        Some(format!("{BASE}{CHARACTER_PAGE}?id={id}")),
                    ),
                    Err(e) => (
                        json!({"text": create_character_error_text(&e), "erro": true}),
                        None,
                    ),
                },
                "criar" => match block_on(client.create_table(
                    &session,
                    a["nome"].as_str().unwrap(),
                    a["descricao"].as_str().unwrap(),
                )) {
                    Ok(t) => (
                        json!({"text": CREATING_TABLE_TEXT, "erro": false}),
                        Some(format!("{BASE}mesa?id={}", t.id)),
                    ),
                    Err(e) => (
                        json!({"text": create_table_error_text(&e), "erro": true}),
                        None,
                    ),
                },
                _ => match block_on(client.join_table(&session, a["codigo"].as_str().unwrap())) {
                    Ok(t) => (
                        json!({"text": JOINING_TABLE_TEXT, "erro": false}),
                        Some(format!("{BASE}mesa?id={}", t.id)),
                    ),
                    Err(e) => (
                        json!({"text": join_table_error_text(&e), "erro": true}),
                        None,
                    ),
                },
            };
            if msg != want["msg"] || href.as_deref() != want["href"].as_str() {
                diffs.push(format!(
                    "{name}: ação {i}\n  Rust {msg} {href:?}\n  site {} {}",
                    want["msg"], want["href"]
                ));
            }
        }

        // os pedidos, rota por rota
        let sent = client.transport().requests.borrow();
        for (key, wanted) in out["requests"].as_object().unwrap() {
            let wanted = wanted.as_array().unwrap();
            let got: Vec<Value> = sent
                .get(key.as_str())
                .map(|v| v.iter().map(request_json).collect())
                .unwrap_or_default();
            if &got != wanted {
                diffs.push(format!(
                    "{name}: pedidos de {key}\n  Rust {got:?}\n  site {wanted:?}"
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
    assert_eq!(
        empty_characters_text(),
        "Nenhum personagem ainda. Crie um em Novo Personagem, ou monte a ficha em Ferramentas › Ficha de Personagem e use Salvar ficha."
    );
    let bold: Vec<&str> = EMPTY_CHARACTERS
        .iter()
        .filter(|(_, b)| *b)
        .map(|(t, _)| *t)
        .collect();
    assert_eq!(bold, ["Novo Personagem", "Salvar ficha"]);
}
