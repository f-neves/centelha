//! As criaturas da mesa contra o site atual (tests/parity/creatures-page.json, de tools/parity/creatures-page.mjs):
//! o `<script>` do `criaturas.astro` rodando de verdade contra o `postgrest-js` real. Para cada cenário o Rust
//! recebe as mesmas respostas e tem de pedir o mesmo (método, endereço, cabeçalhos e corpo de cada rota), guardar
//! as mesmas linhas e dizer o mesmo em cada ação (diálogos, atrasos). O modelo da criatura, o card e a lista
//! filtrada e ordenada são do bestiário e não entram. Sem rede.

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
    CLEAR_OK, CLEAR_TEXT, CLEAR_TITLE, Client, Config, EMPTY_ROSTER_MASTER, EMPTY_ROSTER_PLAYER,
    Error, NOTES_DEBOUNCE_MS, ROSTER_REMOVE_OK, ROSTER_REMOVE_TEXT, ROSTER_REMOVE_TITLE, Request,
    Response, RosterContext, RosterEdit, RosterRead, RosterRow, RosterWrite, Session, Transport,
    VariantFields,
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
        if method == "GET" && url.contains("/rest/v1/criatura_visao?") {
            "visao"
        } else if method == "GET" && url.contains("/rest/v1/mesa_criaturas?") {
            "lista"
        } else if method == "GET" && url.contains("/rest/v1/encontros?") {
            "enc"
        } else if method == "POST" && url.contains("/rest/v1/mesa_criaturas") {
            "insere"
        } else if method == "PATCH" && url.contains("/rest/v1/mesa_criaturas?") {
            "atualiza"
        } else if method == "DELETE" && url.contains("/rest/v1/mesa_criaturas?") {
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
                _ if key == "enc" => json!({"status": 200, "json": []}),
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
        .join("../../tests/parity/creatures-page.json");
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

fn row_json(r: &RosterRow) -> Value {
    json!({
        "id": r.id,
        "monstro_id": r.creature_id,
        "apelido": r.nickname,
        "notas": r.notes,
        "grupo": r.group,
        "dados": r.data,
        "visivel_jogadores": r.visible_to_players,
    })
}

/// O que a página guarda e mostra da leitura: o erro, o vazio e as linhas.
fn read_facts(read: &RosterRead, master: bool) -> Value {
    match read {
        RosterRead::Failed(m) => json!({"erro": m, "vazio": null, "linhas": []}),
        RosterRead::Rows(rows) if rows.is_empty() => json!({
            "erro": null,
            "vazio": if master { EMPTY_ROSTER_MASTER } else { EMPTY_ROSTER_PLAYER },
            "linhas": [],
        }),
        RosterRead::Rows(rows) => {
            json!({"erro": null, "vazio": null, "linhas": rows.iter().map(row_json).collect::<Vec<_>>()})
        }
    }
}

fn rows_of(read: &RosterRead) -> Vec<RosterRow> {
    match read {
        RosterRead::Rows(rows) => rows.clone(),
        RosterRead::Failed(_) => Vec::new(),
    }
}

fn field(v: &Value, key: &str) -> String {
    v[key].as_str().unwrap_or_default().to_owned()
}

#[test]
fn the_creatures_ask_for_and_write_what_the_site_does_for_every_answer() {
    let r = reference();
    let cases = r["cases"].as_array().unwrap();
    assert_eq!(cases.len() as u64, r["counts"]["cases"].as_u64().unwrap());
    assert!(cases.len() >= 60, "só {} cenários", cases.len());
    let session = Session::new(r["token"].as_str().unwrap());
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
        let client = Client::new(
            Config::new(r["url"].as_str().unwrap(), r["anon"].as_str().unwrap()),
            Routed {
                queues: RefCell::new(queues),
                requests: RefCell::new(HashMap::new()),
            },
        );
        let master = scenario["master"] == json!(true);
        let ctx = RosterContext {
            table_id: r["mesa"].as_str().unwrap().to_owned(),
            is_master: master,
        };
        let mut read = block_on(client.read_roster(&session, &ctx));
        let got_open = read_facts(&read, master);
        if got_open != out["open"] {
            diffs.push(format!(
                "{name}: a leitura ao abrir\n  Rust {got_open}\n  site {}",
                out["open"]
            ));
        }
        let confirms: Vec<bool> = scenario["confirm"]
            .as_array()
            .map(|a| a.iter().map(|v| v == &json!(true)).collect())
            .unwrap_or_default();
        let mut confirm_at = 0;

        for (i, a) in scenario["actions"]
            .as_array()
            .cloned()
            .unwrap_or_default()
            .iter()
            .enumerate()
        {
            let want = &out["actions"][i];
            let id = want["log"]["id"].as_str().unwrap_or_default().to_owned();
            let rows = rows_of(&read);
            let mut dialogs: Vec<Value> = Vec::new();
            let mut delays: Vec<u64> = Vec::new();
            let mut reload = false;
            let mut confirm = || {
                let yes = confirms.get(confirm_at).copied().unwrap_or(true);
                confirm_at += 1;
                yes
            };
            match a["do"].as_str().unwrap() {
                "buscar" => {
                    if a.get("i").is_some() {
                        let picked = want["log"]["resultados"][a["i"].as_u64().unwrap() as usize]
                            .as_str()
                            .unwrap();
                        match block_on(client.add_creature_to_table(&session, &ctx, picked)) {
                            RosterWrite::Done => reload = true,
                            RosterWrite::Failed(t) => dialogs.push(json!({"erro": t})),
                        }
                    }
                }
                "nota" => {
                    let edit = RosterEdit::Notes {
                        id,
                        notes: a["value"].as_str().unwrap().to_owned(),
                    };
                    block_on(client.write_roster_quietly(&session, &edit.mutation()));
                    delays = vec![u64::from(NOTES_DEBOUNCE_MS)];
                }
                "liberar" => {
                    let current = rows
                        .iter()
                        .find(|r| r.id == id)
                        .is_some_and(|r| r.visible_to_players == Some(true));
                    match block_on(client.toggle_creature_visible(&session, &id, current)) {
                        RosterWrite::Done => reload = true,
                        RosterWrite::Failed(t) => dialogs.push(json!({"erro": t})),
                    }
                }
                "remover" => {
                    dialogs.push(json!({"confirmar": ROSTER_REMOVE_TEXT, "opts": {"titulo": ROSTER_REMOVE_TITLE, "ok": ROSTER_REMOVE_OK, "perigo": true}}));
                    if confirm() {
                        block_on(
                            client.write_roster_quietly(
                                &session,
                                &RosterEdit::Remove { id }.mutation(),
                            ),
                        );
                        reload = true;
                    }
                }
                "variante" => {
                    let v = &want["log"]["variante"];
                    let fields = VariantFields {
                        nickname: field(v, "apelido"),
                        group: field(v, "grupo"),
                        hp: field(v, "pv"),
                        defense: field(v, "defesa"),
                        speed: field(v, "velocidade"),
                        attack: field(v, "ataque"),
                        damage: field(v, "dano"),
                        absorb_impact: field(v, "absI"),
                        absorb_cut: field(v, "absC"),
                        absorb_pierce: field(v, "absP"),
                        notes: field(v, "notas"),
                    };
                    let monster = rows
                        .iter()
                        .find(|r| r.id == id)
                        .and_then(|r| r.creature_id.clone())
                        .unwrap_or_default();
                    let base = scenario["models"][monster.as_str()]["combate"]["absorcao"]
                        .as_object()
                        .cloned();
                    match block_on(client.save_variant(&session, &id, &fields, base.as_ref())) {
                        RosterWrite::Done => reload = true,
                        RosterWrite::Failed(t) => dialogs.push(json!({"erro": t})),
                    }
                }
                _ => {
                    dialogs.push(json!({"confirmar": CLEAR_TEXT, "opts": {"titulo": CLEAR_TITLE, "ok": CLEAR_OK}}));
                    if confirm() {
                        block_on(client.write_roster_quietly(
                            &session,
                            &RosterEdit::ClearVariant { id }.mutation(),
                        ));
                        reload = true;
                    }
                }
            }
            if reload {
                read = block_on(client.read_roster(&session, &ctx));
            }
            let want_delays: Vec<u64> = want["log"]["delays"]
                .as_array()
                .unwrap()
                .iter()
                .map(|v| v.as_u64().unwrap())
                .collect();
            let got_facts = read_facts(&read, master);
            let want_facts =
                json!({"erro": want["erro"], "vazio": want["vazio"], "linhas": want["linhas"]});
            if want["dialogos"] != json!(dialogs)
                || want_delays != delays
                || got_facts != want_facts
            {
                diffs.push(format!(
                    "{name}: ação {i}\n  Rust {dialogs:?} {delays:?} {got_facts}\n  site {} {want_delays:?} {want_facts}",
                    want["dialogos"]
                ));
            }
        }

        // os pedidos, rota por rota (a leitura do encontro é do "Mandar para o combate" e não entra)
        let sent = client.transport().requests.borrow();
        for (key, wanted) in out["requests"].as_object().unwrap() {
            if key == "enc" {
                continue;
            }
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
    assert!(
        diffs.is_empty(),
        "{} diferenças:\n{}",
        diffs.len(),
        diffs.join("\n")
    );
}
