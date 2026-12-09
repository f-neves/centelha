//! Salvar e agir na ficha salva contra o site atual (tests/parity/character-save.json, de
//! tools/parity/character-save.mjs): o `<script>` do `personagem.astro` rodando de verdade (o `main()`, as funções
//! do retrato e dos arquivos e os ouvintes da lista e da barra de zoom) contra o `postgrest-js` e o `storage-js`
//! reais. Para cada cenário o Rust recebe as mesmas respostas e tem de pedir o mesmo (método, endereço,
//! cabeçalhos, corpo e multipart de cada rota) e dizer o mesmo (o retrato, o enquadramento, a lista, os avisos, o
//! que se abre). Sem rede e sem Storage de verdade.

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
    Client, Config, Error, FlowKind, FlowOutcome, OVER_BUDGET_OK, OVER_BUDGET_TITLE, Opened,
    RETURN_PROMPT_LABEL, RETURN_PROMPT_MESSAGE, RETURN_PROMPT_OK, RETURN_PROMPT_PLACEHOLDER,
    RETURN_PROMPT_TITLE, Request, Response, Session, SheetAction, Target, TextField, Transport,
    XP_SAVED_TEXT, XpSave, flow_buttons, over_budget, over_budget_text,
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
        } else if method == "PATCH" && url.contains("/rest/v1/personagens?") {
            "atualiza"
        } else if method == "POST" && url.contains("/rest/v1/personagem_xp") {
            "xpup"
        } else if method == "POST" && url.contains("/rest/v1/rpc/") {
            "rpc"
        } else if method == "GET" && url.contains("/rest/v1/arquivos?") {
            "lista"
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
                _ if key == "lista" => json!({"status": 200, "json": []}),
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
        .join("../../tests/parity/character-save.json");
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

fn text_field(name: &str) -> TextField {
    match name {
        "descricao" => TextField::Description,
        "historia" => TextField::History,
        "background" => TextField::Background,
        "anotacoes" => TextField::Notes,
        other => panic!("campo {other}"),
    }
}

/// O resumo de mentira do gerador: `{ banco: { res: S.marca ?? null } }`, ou nada quando `S.quebra`.
fn summary_of(sheet: &Value) -> Option<Value> {
    if sheet
        .get("quebra")
        .is_some_and(|q| !q.is_null() && *q != json!(false))
    {
        return None;
    }
    Some(json!({"banco": {"res": sheet.get("marca").cloned().unwrap_or(Value::Null)}}))
}

#[test]
fn saving_and_the_flow_do_what_the_site_does_for_every_answer() {
    let r = reference();
    let cases = r["cases"].as_array().unwrap();
    assert_eq!(cases.len() as u64, r["counts"]["cases"].as_u64().unwrap());
    assert!(cases.len() >= 80, "só {} cenários", cases.len());
    let session = Session::new(r["token"].as_str().unwrap());
    let user = r["uid"].as_str().unwrap();
    let now = r["now"].as_i64().unwrap();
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
        let id = scenario["query"]["id"].as_str().unwrap();
        let opened = block_on(client.open_character(&session, user, &Target::Existing(id.into())));
        let Opened::Ready(view) = opened else {
            diffs.push(format!("{name}: a ficha não abriu: {opened:?}"));
            continue;
        };
        let buttons = flow_buttons(&view);
        let got_open = json!({
            "pagina": true,
            "botoes": buttons.iter().map(|b| json!({
                "texto": b.label,
                "classe": if b.primary { "btn primary" } else { "btn " },
            })).collect::<Vec<_>>(),
            "areaDoMestre": view.is_game_master,
            "xpInicial": if view.is_game_master { view.budget_value.unwrap_or(0).to_string() } else { String::new() },
        });
        if got_open != out["open"] {
            diffs.push(format!(
                "{name}: ao abrir\n  Rust {got_open}\n  site {}",
                out["open"]
            ));
        }

        let mut confirms: VecDeque<bool> = scenario["confirm"]
            .as_array()
            .map(|a| a.iter().map(|b| b.as_bool().unwrap()).collect())
            .unwrap_or_default();
        let mut asks: VecDeque<Option<String>> = scenario["ask"]
            .as_array()
            .map(|a| a.iter().map(|b| b.as_str().map(str::to_owned)).collect())
            .unwrap_or_default();
        let mut heading = view.name.clone();
        let mut last_crumb: Option<String> = None;
        let mut xp_line = (String::new(), Value::Null);
        for (i, a) in scenario["actions"].as_array().unwrap().iter().enumerate() {
            let mut notices: Vec<Value> = Vec::new();
            let mut reloads = 0;
            match a["do"].as_str().unwrap() {
                "texto" => {
                    block_on(client.save_text(
                        &session,
                        id,
                        text_field(a["campo"].as_str().unwrap()),
                        a["valor"].as_str().unwrap(),
                    ));
                }
                "ficha" => {
                    let sheet = &a["sheet"];
                    let summary = summary_of(sheet);
                    let saved = block_on(client.save_sheet(
                        &session,
                        id,
                        sheet,
                        summary.as_ref(),
                        Some(&view.name),
                        now,
                    ));
                    heading = saved.clone();
                    last_crumb = Some(saved);
                }
                "xp" => {
                    match block_on(client.save_xp(
                        &session,
                        user,
                        id,
                        a["valor"].as_str().unwrap(),
                        now,
                    )) {
                        XpSave::Saved => {
                            xp_line = (XP_SAVED_TEXT.to_owned(), json!(""));
                            reloads = 1;
                        }
                        XpSave::Failed(text) => xp_line = (text, json!("var(--perigo)")),
                    }
                }
                "botao" => {
                    let button = &buttons[a["index"].as_u64().unwrap() as usize];
                    let mut note = String::new();
                    let go = match button.kind {
                        FlowKind::Approve => match over_budget(a["xpRem"].as_str().unwrap_or("")) {
                            Some(rem) => {
                                notices.push(json!([
                                    "confirma",
                                    over_budget_text(rem),
                                    OVER_BUDGET_TITLE,
                                    OVER_BUDGET_OK
                                ]));
                                confirms.pop_front().unwrap_or(true)
                            }
                            None => true,
                        },
                        FlowKind::ReturnToDraft => {
                            notices.push(json!([
                                "pergunta",
                                RETURN_PROMPT_LABEL,
                                "",
                                RETURN_PROMPT_TITLE,
                                RETURN_PROMPT_MESSAGE,
                                RETURN_PROMPT_PLACEHOLDER,
                                true,
                                RETURN_PROMPT_OK
                            ]));
                            match asks.pop_front().unwrap_or(Some(String::new())) {
                                Some(n) => {
                                    note = n;
                                    true
                                }
                                None => false,
                            }
                        }
                        _ => true,
                    };
                    if go {
                        let action = match button.kind {
                            FlowKind::Submit => SheetAction::Submit,
                            FlowKind::CancelSubmission => SheetAction::CancelSubmission,
                            FlowKind::Approve => SheetAction::Approve,
                            FlowKind::ReturnToDraft => SheetAction::ReturnToDraft { note: &note },
                            FlowKind::Reopen => SheetAction::Reopen,
                        };
                        match block_on(client.run_flow(&session, id, action)) {
                            FlowOutcome::Reload => reloads = 1,
                            FlowOutcome::Failed(t) => notices.push(json!(["erro", t])),
                        }
                    }
                }
                other => panic!("ação {other}"),
            }
            let got = json!({
                "do": a["do"],
                "avisos": notices,
                "recarregou": reloads,
                "cabecalho": heading,
                "ultimoDegrau": last_crumb,
                "xpLinha": {"texto": xp_line.0, "cor": xp_line.1},
                "thrown": null,
            });
            let mut want = out["actions"][i].clone();
            want.as_object_mut().unwrap().shift_remove("salvo");
            if got != want {
                diffs.push(format!("{name}: ação {i}\n  Rust {got}\n  site {want}"));
            }
        }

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
