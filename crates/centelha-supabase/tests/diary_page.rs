//! O Diário da mesa contra o site atual (tests/parity/diary-page.json, de tools/parity/diary-page.mjs): o
//! `<script>` do `diario.astro` rodando de verdade contra o `postgrest-js` real. Para cada cenário o Rust recebe
//! as mesmas respostas e tem de pedir o mesmo (método, endereço, cabeçalhos e corpo de cada rota), mostrar o
//! mesmo em cada lista e dizer o mesmo em cada ação. Sem rede.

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
    Client, Config, Created, DELETE_NOTE_TEXT, DELETE_NOTE_TITLE, DELETE_OK, DELETE_SESSION_TEXT,
    DELETE_SESSION_TITLE, DIARY_DEBOUNCE_MS, DIARY_SAVED_MS, DiaryContext, DiaryEdit, Error,
    NotesRead, Request, Response, SESSIONS_WHAT, Session, SessionsRead, Transport, iso_from_ms,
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
    let sessions = url.contains("/rest/v1/mesa_sessoes");
    let notes = url.contains("/rest/v1/mesa_notas");
    Some(match (method, sessions, notes) {
        ("GET", true, _) if url.contains("/rest/v1/mesa_sessoes?select=numero") => "ss-ultimo",
        ("GET", true, _) => "ss-lista",
        ("POST", true, _) => "ss-insert",
        ("PATCH", true, _) => "ss-update",
        ("DELETE", true, _) => "ss-delete",
        ("GET", _, true) => "nt-lista",
        ("POST", _, true) => "nt-insert",
        ("PATCH", _, true) => "nt-update",
        ("DELETE", _, true) => "nt-delete",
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
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/parity/diary-page.json");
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

fn sessions_facts(read: &SessionsRead) -> Value {
    match read {
        SessionsRead::NoMigration => json!({"migracao": SESSIONS_WHAT}),
        SessionsRead::Failed(m) => json!({"erro": m}),
        SessionsRead::Empty(t) => json!({"vazio": t}),
        SessionsRead::Master(list) => json!({"mestre": list.iter().map(|s| json!({
            "id": s.id,
            "privada": !s.published,
            "numero": format!("Sessão {}", s.number),
            "titulo": s.title,
            "data": s.date,
            "xp": s.xp.to_string(),
            "resumo": s.summary,
            "notas": s.notes,
            "ganchos": s.hooks,
            "publicada": s.published,
        })).collect::<Vec<_>>()}),
        SessionsRead::Player(list) => json!({"jogador": list.iter().map(|s| json!({
            "titulo": s.heading,
            "data": s.date,
            "resumo": s.summary,
            "xp": s.xp_line,
        })).collect::<Vec<_>>()}),
    }
}

fn notes_facts(read: &NotesRead) -> Value {
    match read {
        NotesRead::Failed(m) => json!({"erro": m}),
        NotesRead::Empty(t) => json!({"vazio": t}),
        NotesRead::Master(list) => json!({"mestre": list.iter().map(|n| json!({
            "id": n.id,
            "privada": !n.shared,
            "titulo": n.title,
            "corpo": n.body,
            "compartilhada": n.shared,
        })).collect::<Vec<_>>()}),
        NotesRead::Player(list) => json!({"jogador": list.iter().map(|n| json!({
            "titulo": n.title,
            "corpo": n.body,
        })).collect::<Vec<_>>()}),
    }
}

fn session_ids(read: &SessionsRead) -> Vec<String> {
    match read {
        SessionsRead::Master(list) => list.iter().map(|s| s.id.clone()).collect(),
        _ => Vec::new(),
    }
}

fn note_ids(read: &NotesRead) -> Vec<String> {
    match read {
        NotesRead::Master(list) => list.iter().map(|n| n.id.clone()).collect(),
        _ => Vec::new(),
    }
}

fn error_dialog(c: &Created) -> Vec<Value> {
    match c {
        Created::Done => Vec::new(),
        Created::Failed(t) => vec![json!({"erro": t})],
    }
}

fn confirm_dialog(text: &str, title: &str) -> Value {
    json!({"confirmar": text, "opts": {"titulo": title, "ok": DELETE_OK, "perigo": true}})
}

#[test]
fn the_diary_asks_for_and_writes_what_the_site_does_for_every_answer() {
    let r = reference();
    let cases = r["cases"].as_array().unwrap();
    assert_eq!(cases.len() as u64, r["counts"]["cases"].as_u64().unwrap());
    assert!(cases.len() >= 70, "só {} cenários", cases.len());
    let session = Session::new(r["token"].as_str().unwrap());
    let today = iso_from_ms(r["now"].as_i64().unwrap())[..10].to_owned();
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
        let ctx = DiaryContext {
            table_id: r["mesa"].as_str().unwrap().to_owned(),
            is_master: scenario["master"] == json!(true),
        };

        // a abertura: as duas leituras
        let mut sessions = block_on(client.read_diary_sessions(&session, &ctx));
        let mut notes = block_on(client.read_diary_notes(&session, &ctx));
        let mut s_ids = session_ids(&sessions);
        let mut n_ids = note_ids(&notes);

        // as ações, em ordem
        let confirm = scenario["confirm"] != json!(false);
        for (i, a) in scenario["actions"]
            .as_array()
            .cloned()
            .unwrap_or_default()
            .iter()
            .enumerate()
        {
            let want = &out["actions"][i];
            let kind = a["kind"].as_str().unwrap();
            let card = a["card"].as_u64().map(|n| n as usize);
            let mut dialogs: Vec<Value> = Vec::new();
            let mut delays: Vec<u64> = Vec::new();
            let mut salvo: Vec<&str> = Vec::new();
            let mut private: Option<bool> = None;
            let write =
                |edit: DiaryEdit| block_on(client.write_quietly(&session, &edit.mutation()));
            match (a["do"].as_str().unwrap(), kind) {
                ("nova", "ss") => {
                    let created = block_on(client.new_diary_session(&session, &ctx, &today));
                    dialogs = error_dialog(&created);
                    if created == Created::Done {
                        sessions = block_on(client.read_diary_sessions(&session, &ctx));
                        s_ids = session_ids(&sessions);
                    }
                }
                ("nova", _) => {
                    let created = block_on(client.new_diary_note(&session, &ctx));
                    dialogs = error_dialog(&created);
                    if created == Created::Done {
                        notes = block_on(client.read_diary_notes(&session, &ctx));
                        n_ids = note_ids(&notes);
                    }
                }
                ("campo", _) => {
                    let id = if kind == "ss" { &s_ids } else { &n_ids }[card.unwrap()].clone();
                    let (key, typed) = (
                        a["key"].as_str().unwrap().to_owned(),
                        a["value"].as_str().unwrap().to_owned(),
                    );
                    write(if kind == "ss" {
                        DiaryEdit::SessionField { id, key, typed }
                    } else {
                        DiaryEdit::NoteField { id, key, typed }
                    });
                    delays = vec![u64::from(DIARY_DEBOUNCE_MS), u64::from(DIARY_SAVED_MS)];
                    salvo = vec!["Salvo", ""];
                }
                ("publicar", _) => {
                    let id = if kind == "ss" { &s_ids } else { &n_ids }[card.unwrap()].clone();
                    let on = a["on"] == json!(true);
                    write(if kind == "ss" {
                        DiaryEdit::SessionVisible { id, on }
                    } else {
                        DiaryEdit::NoteVisible { id, on }
                    });
                    private = Some(!on);
                }
                _ => {
                    let (text, title) = if kind == "ss" {
                        (DELETE_SESSION_TEXT, DELETE_SESSION_TITLE)
                    } else {
                        (DELETE_NOTE_TEXT, DELETE_NOTE_TITLE)
                    };
                    dialogs.push(confirm_dialog(text, title));
                    if confirm {
                        if kind == "ss" {
                            let id = s_ids[card.unwrap()].clone();
                            write(DiaryEdit::DeleteSession { id });
                            sessions = block_on(client.read_diary_sessions(&session, &ctx));
                            s_ids = session_ids(&sessions);
                        } else {
                            let id = n_ids[card.unwrap()].clone();
                            write(DiaryEdit::DeleteNote { id });
                            notes = block_on(client.read_diary_notes(&session, &ctx));
                            n_ids = note_ids(&notes);
                        }
                    }
                }
            }
            let want_delays: Vec<u64> = want["log"]["delays"]
                .as_array()
                .unwrap()
                .iter()
                .map(|v| v.as_u64().unwrap())
                .collect();
            let want_salvo: Vec<&str> = want["log"]["salvo"]
                .as_array()
                .unwrap()
                .iter()
                .map(|v| v.as_str().unwrap())
                .collect();
            let want_private = want["log"]["privada"].as_bool();
            if want["dialogs"] != json!(dialogs)
                || want_delays != delays
                || want_salvo != salvo
                || want_private != private
            {
                diffs.push(format!(
                    "{name}: ação {i}\n  Rust {dialogs:?} {delays:?} {salvo:?} {private:?}\n  site {}",
                    want
                ));
            }
        }

        // o que as listas mostram no fim
        let got = json!({"sessoes": sessions_facts(&sessions), "notas": notes_facts(&notes)});
        if got != out["facts"] {
            diffs.push(format!(
                "{name}: as listas\n  Rust {got}\n  site {}",
                out["facts"]
            ));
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
