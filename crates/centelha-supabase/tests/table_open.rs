//! Abrir a mesa contra o site atual (tests/parity/table-open.json, de tools/parity/table-open.mjs): o
//! `abrirMesa`, o `ligarCabecalho` e o `nomesDe` do `mesa-core.ts` rodando de verdade contra o `postgrest-js`
//! real. Para cada cenário o Rust recebe as mesmas respostas e tem de pedir o mesmo (método, endereço,
//! cabeçalhos e corpo de cada rota) e dizer o mesmo: o erro, para onde vai, o cabeçalho, cada aba, a trilha, o
//! título, o convite, os botões, o que cada botão mostra e faz, e os nomes. Os passos da tela (o diálogo antes
//! de cada ação, o que fica no cabeçalho depois) são os que a tela do Rust faz com as respostas do cliente.
//! Sem rede.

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
    Client, Config, Error, NameCache, OpenedTable, Request, Response, Session, TABLE_TABS,
    TableOpened, Transport, edited_name, table_dialogs as d, table_id_from_query,
};
use serde_json::{Map, Value, json};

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
    Some(match method {
        "GET" if url.contains("/rest/v1/mesas?") => "mesa",
        "GET" if url.contains("/rest/v1/mesa_membros?") => "papel",
        "POST" if url.contains("/rest/v1/rpc/regenerar_codigo") => "codigo",
        "PATCH" if url.contains("/rest/v1/mesas?") => "editar",
        "DELETE" if url.contains("/rest/v1/mesa_membros?") => "sair",
        "GET" if url.contains("/rest/v1/profiles?") => "nomes",
        _ => return None,
    })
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
    let path =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/parity/table-open.json");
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

/// O verdadeiro do JavaScript, para a resposta de um diálogo.
fn truthy(v: &Value) -> bool {
    match v {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64().is_some_and(|f| f != 0.0),
        Value::String(s) => !s.is_empty(),
        _ => true,
    }
}

/// O que a abertura escreveu, dito do que o Rust entrega.
fn open_facts(opened: &TableOpened) -> Value {
    match opened {
        TableOpened::Failed(text) => {
            json!({"devolveu": false, "erro": text, "setup": false, "replace": null})
        }
        TableOpened::PlayerTab(link) => {
            json!({"devolveu": false, "erro": null, "setup": false, "replace": link.href(BASE)})
        }
        TableOpened::Ready(t) => header_facts(t),
        TableOpened::NoSession | TableOpened::Unreachable => panic!("sem sessão no teste"),
    }
}

fn header_facts(t: &OpenedTable) -> Value {
    json!({
        "devolveu": true,
        "erro": null,
        "setup": false,
        "replace": null,
        "topo": true,
        "corpo": true,
        "classesDoCorpo": ["area-mesa", t.body_class()],
        "nome": t.name,
        "descricao": t.description,
        "papel": t.role_text(),
        "classesDoPapel": [t.role_class()],
        "abas": t.tabs.iter().map(|a| json!({
            "slug": a.tab.slug,
            "href": a.link.href(BASE),
            "aparece": a.visible,
        })).collect::<Vec<_>>(),
        "voltar": t.back.href(BASE),
        "trilha": t.crumbs.iter().map(|c| match &c.link {
            Some(l) => json!({"label": c.label, "href": l.href(BASE)}),
            None => json!({"label": c.label}),
        }).collect::<Vec<_>>(),
        "chamadasDaTrilha": 1,
        "titulo": t.title,
        "convite": t.is_master,
        "codigo": if t.is_master { t.invite_code.as_str() } else { "" },
        "editar": t.is_master,
        "sair": !t.is_master,
    })
}

/// Um botão do cabeçalho, como a tela do Rust o trata: o diálogo, a chamada e o que fica na tela.
struct Screen<'a> {
    client: &'a Client<Routed>,
    session: &'a Session,
    user: &'a str,
    table: OpenedTable,
    code: String,
    href: &'static str,
}

impl Screen<'_> {
    fn press(&mut self, action: &str, answers: &mut VecDeque<Value>) -> Value {
        let master = self.table.is_master;
        let mut dialogs = Vec::new();
        let mut errors: Vec<String> = Vec::new();
        let wired = match action {
            "codigo" if master => {
                dialogs.push(json!({"tipo": "confirmar", "texto": d::REGENERATE_TEXT,
                    "opts": {"titulo": d::REGENERATE_TITLE, "ok": d::REGENERATE_OK}}));
                if truthy(&answers.pop_front().unwrap_or(Value::Null)) {
                    match block_on(
                        self.client
                            .regenerate_table_code(self.session, &self.table.id),
                    ) {
                        Ok(code) => self.code = code,
                        Err(text) => errors.push(text),
                    }
                }
                true
            }
            "editar" if master => {
                dialogs.push(json!({"tipo": "formulario", "titulo": d::EDIT_TITLE, "campos": [
                    {"nome": "nome", "rotulo": d::EDIT_NAME_LABEL, "valor": self.table.name_value, "obrigatorio": true},
                    {"nome": "descricao", "rotulo": d::EDIT_DESCRIPTION_LABEL, "valor": self.table.description,
                     "tipo": "longo", "placeholder": d::EDIT_DESCRIPTION_PLACEHOLDER},
                ]}));
                let answer = answers.pop_front().unwrap_or(Value::Null);
                if let Value::Object(form) = answer {
                    let typed = form["nome"].as_str().unwrap();
                    let description = form["descricao"].as_str().unwrap();
                    let name = edited_name(typed, &self.table.name_value);
                    match block_on(self.client.edit_table(
                        self.session,
                        &self.table.id,
                        &name,
                        description,
                    )) {
                        Ok(()) => self.table.rename(&name, description),
                        Err(text) => errors.push(text),
                    }
                }
                true
            }
            "sair" if !master => {
                dialogs.push(json!({"tipo": "confirmar", "texto": d::LEAVE_TEXT,
                    "opts": {"titulo": d::LEAVE_TITLE, "ok": d::LEAVE_OK, "perigo": true}}));
                if truthy(&answers.pop_front().unwrap_or(Value::Null)) {
                    block_on(
                        self.client
                            .leave_table(self.session, &self.table.id, self.user),
                    );
                    self.href = "/centelha/mesas";
                }
                true
            }
            _ => false,
        };
        json!({
            "acao": action,
            "ligado": wired,
            "dialogos": dialogs,
            "erros": errors,
            "codigo": self.code,
            "nome": self.table.name,
            "descricao": self.table.description,
            "href": self.href,
            "lancou": null,
        })
    }
}

#[test]
fn opening_the_table_asks_for_and_writes_what_the_site_does() {
    let r = reference();
    let cases = r["cases"].as_array().unwrap();
    assert_eq!(cases.len() as u64, r["counts"]["cases"].as_u64().unwrap());
    assert!(cases.len() >= 140, "só {} cenários", cases.len());
    let session = Session::new(r["token"].as_str().unwrap());
    let user = r["uid"].as_str().unwrap();
    let mut diffs: Vec<String> = Vec::new();
    for c in cases {
        let name = c["name"].as_str().unwrap();
        let scenario = &c["scenario"];
        let out = &c["out"];
        assert_eq!(out["threw"], Value::Null, "{name}: a página lançou");

        // sem configuração ou sem sessão, quem decide é a tela e o pacote da conta (nada é pedido)
        if scenario["configured"] == json!(false) {
            assert_eq!(out["open"]["setup"], json!(true), "{name}");
            continue;
        }
        if scenario["login"] == json!(false) {
            assert_eq!(out["open"]["devolveu"], json!(false), "{name}");
            assert!(
                out["requests"]
                    .as_object()
                    .unwrap()
                    .values()
                    .all(|v| v == &json!([])),
                "{name}"
            );
            continue;
        }

        let mut queues: HashMap<String, VecDeque<Value>> = HashMap::new();
        for (k, v) in scenario["responses"].as_object().into_iter().flatten() {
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
                requests: RefCell::new(HashMap::new()),
            },
        );
        let id = scenario["query"]["id"].as_str();
        let tab = scenario["tab"].as_str().unwrap();
        let opened = block_on(client.open_table(&session, user, table_id_from_query(id), tab));
        let got = open_facts(&opened);
        if got != out["open"] {
            diffs.push(format!(
                "{name}: a abertura\n  Rust {got}\n  site {}",
                out["open"]
            ));
        }

        // os botões
        if let TableOpened::Ready(table) = opened {
            let code = if table.is_master {
                table.invite_code.clone()
            } else {
                String::new()
            };
            let mut screen = Screen {
                client: &client,
                session: &session,
                user,
                table: *table,
                code,
                href: "(antes)",
            };
            let mut answers: VecDeque<Value> = scenario["answers"]
                .as_array()
                .map(|a| a.iter().cloned().collect())
                .unwrap_or_default();
            let wanted = out["actions"].as_array().unwrap();
            let actions: Vec<Value> = scenario["actions"]
                .as_array()
                .map(|a| {
                    a.iter()
                        .map(|x| screen.press(x.as_str().unwrap(), &mut answers))
                        .collect()
                })
                .unwrap_or_default();
            if &actions != wanted {
                diffs.push(format!(
                    "{name}: os botões\n  Rust {actions:?}\n  site {wanted:?}"
                ));
            }
        } else {
            assert_eq!(out["actions"], json!([]), "{name}");
        }

        // os nomes, com o que fica guardado entre as chamadas
        let mut cache = NameCache::new();
        for call in out["names"].as_array().unwrap() {
            let ids: Vec<&str> = call["ids"]
                .as_array()
                .unwrap()
                .iter()
                .filter_map(Value::as_str)
                .collect();
            let names = block_on(client.table_names(&session, &mut cache, ids));
            let got: Map<String, Value> = names
                .into_iter()
                .map(|(k, v)| (k, Value::String(v)))
                .collect();
            let want: Map<String, Value> = call["nomes"]
                .as_object()
                .unwrap()
                .iter()
                .filter(|(_, v)| !v.is_null())
                // o site guarda o nome como veio (um número fica número); quem o usa escreve o texto dele, e o
                // Rust já guarda o texto
                .map(|(k, v)| match v {
                    Value::Number(n) => (k.clone(), Value::String(n.to_string())),
                    other => (k.clone(), other.clone()),
                })
                .collect();
            let mut g: Vec<_> = got.iter().collect();
            let mut w: Vec<_> = want.iter().collect();
            g.sort_by(|a, b| a.0.cmp(b.0));
            w.sort_by(|a, b| a.0.cmp(b.0));
            if g != w {
                diffs.push(format!("{name}: os nomes\n  Rust {g:?}\n  site {w:?}"));
            }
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
fn the_tabs_are_the_ones_of_the_site() {
    let r = reference();
    let tabs = r["tabs"].as_array().unwrap();
    assert_eq!(tabs.len(), TABLE_TABS.len());
    for (t, want) in TABLE_TABS.iter().zip(tabs) {
        let got = json!({
            "id": t.id, "slug": t.slug, "nome": t.name, "icone": t.icon, "dica": t.hint,
        });
        let mut want = want.clone();
        let master = want
            .as_object_mut()
            .unwrap()
            .shift_remove("soMestre")
            .is_some_and(|v| v == json!(true));
        assert_eq!(got, want);
        assert_eq!(t.master_only, master, "{}", t.id);
    }
    assert_eq!(
        centelha_supabase::PLAYER_TAB,
        r["playerTab"].as_str().unwrap()
    );
}

#[test]
fn the_texts_are_the_ones_of_the_page() {
    use centelha_supabase::{
        MASTER_TEXT, NO_TABLE_TEXT, PLAYER_TEXT, TABLE_NOT_FOUND_TEXT, table_error_text,
    };
    assert_eq!(
        NO_TABLE_TEXT,
        "Mesa não informada. Volte para Mesas / Fichas e escolha uma."
    );
    assert_eq!(
        TABLE_NOT_FOUND_TEXT,
        "Mesa não encontrada ou você não tem acesso a ela."
    );
    assert_eq!((MASTER_TEXT, PLAYER_TEXT), ("Mestre", "Jogador"));
    assert_eq!(table_error_text(&Error::Decode("x".into())), "Erro: x");
    assert_eq!(d::COPY_HINT, "Copiar o código de convite");
}
