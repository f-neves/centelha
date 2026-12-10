//! Os arquivos da mesa contra o site atual (tests/parity/table-files-page.json, de
//! tools/parity/table-files-page.mjs): o `<script>` do `arquivos.astro` rodando de verdade contra o `postgrest-js` e
//! o `storage-js` reais. Para cada cenário o Rust recebe as mesmas respostas e tem de pedir o mesmo (método,
//! endereço, cabeçalhos e corpo de cada rota, com o multipart do envio), mostrar a mesma lista e dizer o mesmo em
//! cada ação (diálogos, URLs abertas, o diálogo do link). Sem rede.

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
    Client, Config, Error, FileUpload, LinkResult, OpenTarget, REMOVE_OK, REMOVE_TEXT,
    REMOVE_TITLE, Request, Response, Session, TableFileEdit, TableFileItem, TableFilesContext,
    TableFilesRead, TablePlayer, Transport, UploadResult, per_player_label,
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
        if method == "POST" && url.contains("/storage/v1/object/sign/") {
            "assina"
        } else if method == "DELETE" && url.contains("/storage/v1/object/") {
            "remove"
        } else if method == "POST" && url.contains("/storage/v1/object/") {
            "envia"
        } else if method == "GET" && url.contains("/rest/v1/arquivos?") {
            "lista"
        } else if method == "GET" && url.contains("/rest/v1/mesa_membros?") {
            "membros"
        } else if method == "GET" && url.contains("/rest/v1/profiles?") {
            "nomes"
        } else if method == "POST" && url.contains("/rest/v1/arquivos") {
            "registra"
        } else if method == "PATCH" && url.contains("/rest/v1/arquivos?") {
            "atualiza"
        } else if method == "DELETE" && url.contains("/rest/v1/arquivos?") {
            "apaga"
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
        let r = {
            let mut queues = self.queues.borrow_mut();
            match queues.get_mut(key) {
                Some(q) if q.len() > 1 => q.pop_front().unwrap(),
                Some(q) if q.len() == 1 => q[0].clone(),
                _ if matches!(key, "lista" | "membros" | "nomes") => {
                    json!({"status": 200, "json": []})
                }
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
        .join("../../tests/parity/table-files-page.json");
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

/// Cada byte como o caractere de mesmo valor (o `latin1` do gerador).
fn latin1(bytes: &[u8]) -> String {
    bytes.iter().map(|b| char::from(*b)).collect()
}

fn request_json(req: &Request) -> Value {
    let mut headers: Vec<(String, String)> = req
        .headers
        .iter()
        .map(|(k, v)| (k.to_lowercase(), v.clone()))
        .filter(|(k, _)| k != "x-client-info")
        .collect();
    headers.sort();
    let mut v = json!({"method": req.method.as_str(), "url": req.url});
    if let Some(bytes) = &req.bytes {
        // o envio: o Content-Type leva a fronteira (o `fetch` do navegador a põe; o gerador não a vê)
        let at = headers
            .iter()
            .position(|(k, _)| k == "content-type")
            .unwrap();
        let ct = headers.remove(at).1;
        let boundary = ct
            .strip_prefix("multipart/form-data; boundary=")
            .unwrap()
            .to_owned();
        v["body"] = Value::Null;
        v["multipart"] = json!(latin1(bytes).replace(&boundary, "BOUNDARY"));
    } else {
        v["body"] = json!(req.body);
    }
    v["headers"] = json!(
        headers
            .iter()
            .map(|(k, v)| json!([k, v]))
            .collect::<Vec<_>>()
    );
    v
}

fn want_request(rq: &Value) -> Value {
    let mut v = json!({"method": rq["method"], "url": rq["url"], "headers": rq["headers"], "body": rq["body"]});
    if let Some(m) = rq.get("multipart") {
        v["multipart"] = m.clone();
    }
    v
}

/// Cenários em que o site atual grava o link e o Rust o recusa (diferença de propósito, segurança).
const REFUSED: [&str; 3] = [
    "link/esquema-estranho",
    "link/sem-esquema",
    "link/esquema-data",
];
/// Cenários em que o site atual abre o link antigo e o Rust não (idem).
const UNSAFE_OPEN: [&str; 2] = ["abrir/link-antigo-javascript", "abrir/link-antigo-data"];

fn list_facts(read: &TableFilesRead, players: &[TablePlayer], master: bool) -> Value {
    match read {
        TableFilesRead::Failed(m) => json!({"erro": m}),
        TableFilesRead::Empty(t) => json!({"vazio": t}),
        TableFilesRead::Items(items) => json!({"itens": items.iter().map(|i| json!({
            "id": i.id,
            "caminho": i.path,
            "url": i.url,
            "icone": i.icon,
            "nome": i.name,
            "tipo": i.kind_label,
            "mestre": master,
            "todos": if master { json!(i.shared) } else { Value::Null },
            "seletor": if master && !players.is_empty() {
                json!({
                    "titulo": per_player_label(i.targets.len()),
                    "jogadores": players.iter().map(|p| json!({
                        "id": p.id, "nome": p.name, "marcado": i.targets.contains(&p.id),
                    })).collect::<Vec<_>>(),
                })
            } else { Value::Null },
        })).collect::<Vec<_>>()}),
    }
}

fn items_of(read: &TableFilesRead) -> Vec<TableFileItem> {
    match read {
        TableFilesRead::Items(items) => items.clone(),
        _ => Vec::new(),
    }
}

/// Os títulos dos seletores por jogador, com o que a página escreveu depois de cada marcação.
fn pickers(
    read: &TableFilesRead,
    players: &[TablePlayer],
    master: bool,
    overrides: &HashMap<usize, String>,
) -> Vec<String> {
    if !master || players.is_empty() {
        return Vec::new();
    }
    items_of(read)
        .iter()
        .enumerate()
        .map(|(i, it)| {
            overrides
                .get(&i)
                .cloned()
                .unwrap_or_else(|| per_player_label(it.targets.len()))
        })
        .collect()
}

#[test]
fn the_files_ask_for_and_write_what_the_site_does_for_every_answer() {
    let r = reference();
    let cases = r["cases"].as_array().unwrap();
    assert_eq!(cases.len() as u64, r["counts"]["cases"].as_u64().unwrap());
    assert!(cases.len() >= 80, "só {} cenários", cases.len());
    let session = Session::new(r["token"].as_str().unwrap());
    let now = r["now"].as_i64().unwrap();
    let mut diffs: Vec<String> = Vec::new();
    let mut refused = 0;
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
        let client = Client::new(
            Config::new(r["url"].as_str().unwrap(), r["anon"].as_str().unwrap()),
            Routed {
                queues: RefCell::new(queues),
                requests: RefCell::new(HashMap::new()),
            },
        );
        let master = scenario["master"] == json!(true);
        let ctx = TableFilesContext {
            table_id: r["mesa"].as_str().unwrap().to_owned(),
            user_id: r["uid"].as_str().unwrap().to_owned(),
            is_master: master,
        };

        // diferença de propósito (segurança): o site atual grava e abre o link sem conferir o esquema; o Rust não
        if REFUSED.contains(&name) {
            let (url, nome) = (
                scenario["actions"][0]["url"].as_str().unwrap(),
                scenario["actions"][0]["nome"].as_str().unwrap(),
            );
            let result = block_on(client.add_table_link(&session, &ctx, url, nome, false));
            assert_eq!(result, LinkResult::Invalid, "{name}");
            assert!(
                client.transport().requests.borrow().is_empty(),
                "{name}: o link recusado não pode ser gravado"
            );
            refused += 1;
            continue;
        }
        if UNSAFE_OPEN.contains(&name) {
            let read = block_on(client.read_table_files(&session, &ctx));
            let TableFilesRead::Items(items) = read else {
                panic!("{name}: esperava a lista")
            };
            assert_eq!(
                block_on(client.open_table_file(&session, &items[0])),
                OpenTarget::Refused,
                "{name}"
            );
            assert!(
                client.transport().requests.borrow().get("assina").is_none(),
                "{name}"
            );
            refused += 1;
            continue;
        }

        // a abertura: o mestre lê os jogadores (e os nomes) antes da lista
        let players = if master {
            block_on(client.read_table_players(&session, &ctx))
        } else {
            Vec::new()
        };
        let mut read = block_on(client.read_table_files(&session, &ctx));
        let mut overrides: HashMap<usize, String> = HashMap::new();
        let mut fields = (String::new(), String::new());
        let confirms: Vec<bool> = scenario["confirm"]
            .as_array()
            .map(|a| a.iter().map(|v| v == &json!(true)).collect())
            .unwrap_or_default();
        let mut confirm_at = 0;

        let got_open = list_facts(&read, &players, master);
        if got_open != out["open"]["lista"] {
            diffs.push(format!(
                "{name}: a lista ao abrir\n  Rust {got_open}\n  site {}",
                out["open"]["lista"]
            ));
        }

        for (i, a) in scenario["actions"]
            .as_array()
            .cloned()
            .unwrap_or_default()
            .iter()
            .enumerate()
        {
            let want = &out["actions"][i];
            let mut dialogs: Vec<Value> = Vec::new();
            let mut opened: Vec<Value> = Vec::new();
            let (mut shown, mut closed) = (0, 0);
            let items = items_of(&read);
            match a["do"].as_str().unwrap() {
                "subir" => {
                    if let Some(f) = a.get("file").filter(|f| !f.is_null()) {
                        let bytes: Vec<u8> = f["bytes"]
                            .as_array()
                            .unwrap()
                            .iter()
                            .map(|b| b.as_u64().unwrap() as u8)
                            .collect();
                        let file = FileUpload {
                            file_name: f["name"].as_str().unwrap(),
                            content_type: f["type"].as_str().unwrap(),
                            bytes: &bytes,
                        };
                        match block_on(client.upload_table_file(&session, &ctx, &file, now)) {
                            UploadResult::Done => {
                                read = block_on(client.read_table_files(&session, &ctx));
                                overrides.clear();
                            }
                            UploadResult::Failed(t) => dialogs.push(json!({"erro": t})),
                        }
                    }
                }
                "link" | "link-cancelar" => {
                    shown = 1;
                    fields = (String::new(), String::new());
                    if a["do"] == "link-cancelar" {
                        closed = 1;
                    } else {
                        let (url, nome) = (a["url"].as_str().unwrap(), a["nome"].as_str().unwrap());
                        fields = (nome.to_owned(), url.to_owned());
                        let result = block_on(client.add_table_link(
                            &session,
                            &ctx,
                            url,
                            nome,
                            a["vis"] == json!(true),
                        ));
                        if result != LinkResult::Skipped {
                            closed = 1;
                        }
                        match result {
                            LinkResult::Done => {
                                read = block_on(client.read_table_files(&session, &ctx));
                                overrides.clear();
                            }
                            LinkResult::Failed(t) => dialogs.push(json!({"erro": t})),
                            LinkResult::Skipped | LinkResult::Invalid => {}
                        }
                    }
                }
                "abrir" => {
                    let item = &items[a["i"].as_u64().unwrap() as usize];
                    match block_on(client.open_table_file(&session, item)) {
                        OpenTarget::Link(u) | OpenTarget::Signed(u) => {
                            opened.push(json!([u, "_blank", "noopener"]))
                        }
                        OpenTarget::Nothing | OpenTarget::Refused => {}
                    }
                }
                "liberar" => {
                    let item = &items[a["i"].as_u64().unwrap() as usize];
                    block_on(client.edit_table_file(
                        &session,
                        &TableFileEdit::Visible {
                            id: item.id.clone(),
                            on: a["on"] == json!(true),
                        },
                    ));
                }
                "alvo" => {
                    let idx = a["i"].as_u64().unwrap() as usize;
                    let marked: Vec<usize> = a["marcados"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .map(|v| v.as_u64().unwrap() as usize)
                        .collect();
                    let ids: Vec<String> = players
                        .iter()
                        .enumerate()
                        .filter(|(k, _)| marked.contains(k))
                        .map(|(_, p)| p.id.clone())
                        .collect();
                    overrides.insert(idx, per_player_label(ids.len()));
                    block_on(client.edit_table_file(
                        &session,
                        &TableFileEdit::Targets {
                            id: items[idx].id.clone(),
                            ids,
                        },
                    ));
                }
                _ => {
                    let idx = a["i"].as_u64().unwrap() as usize;
                    dialogs.push(json!({"confirmar": REMOVE_TEXT, "opts": {"titulo": REMOVE_TITLE, "ok": REMOVE_OK, "perigo": true}}));
                    let yes = confirms.get(confirm_at).copied().unwrap_or(true);
                    confirm_at += 1;
                    if yes {
                        let edit = TableFileEdit::Remove {
                            id: items[idx].id.clone(),
                            path: items[idx].path.clone(),
                        };
                        block_on(client.edit_table_file(&session, &edit));
                        read = block_on(client.read_table_files(&session, &ctx));
                        overrides.clear();
                    }
                }
            }
            let got = json!({
                "dialogos": dialogs,
                "abertas": opened,
                "modal": {"abriu": shown, "fechou": closed},
                "campos": {"nome": fields.0, "url": fields.1},
                "lista": list_facts(&read, &players, master),
                "seletores": pickers(&read, &players, master, &overrides),
            });
            // diferença de propósito: sem `signedURL` na resposta o `storage-js` abre `<storage>undefined`, e o Rust
            // não abre nada (o erro é dele, como no `create_signed_url`)
            let site_opened: Vec<Value> = want["abertas"]
                .as_array()
                .unwrap()
                .iter()
                .filter(|o| !o[0].as_str().unwrap().ends_with("undefined"))
                .cloned()
                .collect();
            let wanted = json!({
                "dialogos": want["dialogos"], "abertas": site_opened, "modal": want["modal"],
                "campos": want["campos"], "lista": want["lista"], "seletores": want["seletores"],
            });
            if got != wanted {
                diffs.push(format!("{name}: ação {i}\n  Rust {got}\n  site {wanted}"));
            }
        }

        // os pedidos, rota por rota
        let sent = client.transport().requests.borrow();
        for (key, wanted) in out["requests"].as_object().unwrap() {
            let wanted: Vec<Value> = wanted
                .as_array()
                .unwrap()
                .iter()
                .map(want_request)
                .collect();
            let got: Vec<Value> = sent
                .get(key.as_str())
                .map(|v| v.iter().map(request_json).collect())
                .unwrap_or_default();
            if got != wanted {
                diffs.push(format!(
                    "{name}: pedidos de {key}\n  Rust {got:?}\n  site {wanted:?}"
                ));
            }
        }
    }
    assert_eq!(
        refused,
        REFUSED.len() + UNSAFE_OPEN.len(),
        "cada cenário recusado conta uma vez"
    );
    assert!(
        diffs.is_empty(),
        "{} diferenças:\n{}",
        diffs.len(),
        diffs.join("\n")
    );
}
