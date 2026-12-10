//! A tela do Diário da mesa (F10) contra o site atual (`tests/parity/diary-page.json`, de
//! `tools/parity/diary-page.mjs`): o `<script>` do `diario.astro` rodando de verdade, com os cliques e a digitação
//! de cada cenário, contra o `postgrest-js` real. Para cada cenário, as respostas passam pelo cliente do
//! `centelha-supabase` e por esta tela, e tem de ser o que o site atual faz: os pedidos de cada rota (método,
//! endereço, cabeçalhos e corpo), os botões do mestre, os diálogos de cada ação e o que cada lista mostra no fim.
//!
//! O que cada lista mostra é comparado pelo HTML: o da página de mentira tem de ser o que a tela escreve para os
//! fatos do site atual. Os moldes do HTML têm testes próprios no fim do arquivo.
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
    Client, Config, Created, DIARY_DEBOUNCE_MS, DIARY_SAVED_MS, DiaryApi, DiaryContext, DiaryEdit,
    Error, MasterNote, MasterSession, NotesRead, PlayerNote, PlayerSession, Remote, Request,
    Response, Session, SessionsRead, Transport, iso_from_ms,
};
use centelha_telas::diario::{
    List, NEW_NOTE_HTML, NEW_SESSION_HTML, Page, create, delete, edit, ids, migration_html,
    notes_html, open, sessions_html,
};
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

/// As respostas do cenário, por rota (a fila anda enquanto tem mais de uma, e a última se repete), e os pedidos.
struct Routed {
    queues: RefCell<HashMap<String, VecDeque<Value>>>,
    requests: RefCell<HashMap<&'static str, Vec<Value>>>,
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
        // o `Headers` do `fetch` devolve os nomes em minúsculas e em ordem
        let mut headers: Vec<(String, String)> = request
            .headers
            .iter()
            .map(|(k, v)| (k.to_ascii_lowercase(), v.clone()))
            .filter(|(k, _)| k != "x-client-info")
            .collect();
        headers.sort();
        self.requests
            .borrow_mut()
            .entry(key)
            .or_default()
            .push(json!({
                "method": request.method.as_str(),
                "url": request.url,
                "headers": headers.iter().map(|(k, v)| json!([k, v])).collect::<Vec<_>>(),
                "body": request.body,
            }));
        let r = {
            let mut queues = self.queues.borrow_mut();
            match queues.get_mut(key) {
                Some(q) if q.len() > 1 => q.pop_front().unwrap(),
                Some(q) if !q.is_empty() => q[0].clone(),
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

/// O `DiaryApi` da página de verdade, sobre o cliente com as respostas do cenário (a sessão sempre válida).
struct Api<'a> {
    client: Client<Routed>,
    session: &'a Session,
}

impl DiaryApi for Api<'_> {
    async fn sessions(&self, ctx: &DiaryContext) -> Remote<SessionsRead> {
        Remote::Ready(self.client.read_diary_sessions(self.session, ctx).await)
    }
    async fn notes(&self, ctx: &DiaryContext) -> Remote<NotesRead> {
        Remote::Ready(self.client.read_diary_notes(self.session, ctx).await)
    }
    async fn new_session(&self, ctx: &DiaryContext, today: &str) -> Remote<Created> {
        Remote::Ready(
            self.client
                .new_diary_session(self.session, ctx, today)
                .await,
        )
    }
    async fn new_note(&self, ctx: &DiaryContext) -> Remote<Created> {
        Remote::Ready(self.client.new_diary_note(self.session, ctx).await)
    }
    async fn edit(&self, change: &DiaryEdit) -> Remote<()> {
        self.client
            .write_quietly(self.session, &change.mutation())
            .await;
        Remote::Ready(())
    }
}

/// A página de mentira: o HTML de cada elemento, o que está escondido e os diálogos.
#[derive(Default)]
struct Fake {
    html: RefCell<HashMap<String, String>>,
    hidden: RefCell<HashMap<String, bool>>,
    dialogs: RefCell<Vec<Value>>,
    replaced: RefCell<Vec<String>>,
    answer: bool,
}

impl Page for Fake {
    fn html(&self, id: &str, html: &str) {
        self.html
            .borrow_mut()
            .insert(id.to_owned(), html.to_owned());
    }
    fn hidden(&self, id: &str, hidden: bool) {
        self.hidden.borrow_mut().insert(id.to_owned(), hidden);
    }
    async fn confirm(&self, text: &str, title: &str, ok: &str) -> bool {
        self.dialogs
            .borrow_mut()
            .push(json!({"confirmar": text, "opts": {"titulo": title, "ok": ok, "perigo": true}}));
        self.answer
    }
    fn error(&self, text: &str) {
        self.dialogs.borrow_mut().push(json!({"erro": text}));
    }
    fn replace(&self, url: &str) {
        self.replaced.borrow_mut().push(url.to_owned());
    }
    fn here(&self) -> String {
        "/centelha/mesa/diario/?id=x".to_owned()
    }
}

fn reference() -> Value {
    let path =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/parity/diary-page.json");
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

fn text(v: &Value) -> String {
    v.as_str().unwrap().to_owned()
}

/// O que o site atual mostra na lista das sessões, de volta na leitura que a tela desenha.
fn sessions_from(facts: &Value) -> SessionsRead {
    if facts.get("migracao").is_some() {
        return SessionsRead::NoMigration;
    }
    if let Some(m) = facts.get("erro") {
        return SessionsRead::Failed(text(m));
    }
    if let Some(m) = facts.get("vazio") {
        return SessionsRead::Empty(text(m));
    }
    if let Some(list) = facts.get("mestre") {
        return SessionsRead::Master(
            list.as_array()
                .unwrap()
                .iter()
                .map(|s| MasterSession {
                    id: text(&s["id"]),
                    number: text(&s["numero"])
                        .strip_prefix("Sessão ")
                        .unwrap()
                        .to_owned(),
                    title: text(&s["titulo"]),
                    date: text(&s["data"]),
                    xp: text(&s["xp"]).parse().unwrap(),
                    summary: text(&s["resumo"]),
                    notes: text(&s["notas"]),
                    hooks: text(&s["ganchos"]),
                    published: s["publicada"] == json!(true),
                })
                .collect(),
        );
    }
    SessionsRead::Player(
        facts["jogador"]
            .as_array()
            .unwrap()
            .iter()
            .map(|s| PlayerSession {
                heading: text(&s["titulo"]),
                date: s["data"].as_str().map(str::to_owned),
                summary: text(&s["resumo"]),
                xp_line: s["xp"].as_str().map(str::to_owned),
            })
            .collect(),
    )
}

/// O mesmo para a lista das anotações.
fn notes_from(facts: &Value) -> NotesRead {
    if let Some(m) = facts.get("erro") {
        return NotesRead::Failed(text(m));
    }
    if let Some(m) = facts.get("vazio") {
        return NotesRead::Empty(text(m));
    }
    if let Some(list) = facts.get("mestre") {
        return NotesRead::Master(
            list.as_array()
                .unwrap()
                .iter()
                .map(|n| MasterNote {
                    id: text(&n["id"]),
                    title: text(&n["titulo"]),
                    body: text(&n["corpo"]),
                    shared: n["compartilhada"] == json!(true),
                })
                .collect(),
        );
    }
    NotesRead::Player(
        facts["jogador"]
            .as_array()
            .unwrap()
            .iter()
            .map(|n| PlayerNote {
                title: text(&n["titulo"]),
                body: text(&n["corpo"]),
            })
            .collect(),
    )
}

/// Os `id` dos cartões que a lista mostra agora (o `data-ss` ou `data-nt` de cada um).
fn card_ids(html: &str, attr: &str) -> Vec<String> {
    let needle = format!("{attr}=\"");
    html.match_indices(&needle)
        .map(|(i, _)| {
            let rest = &html[i + needle.len()..];
            rest[..rest.find('"').unwrap()].to_owned()
        })
        .collect()
}

#[test]
fn the_diary_screen_does_what_the_site_does_for_every_scenario() {
    let r = reference();
    let cases = r["cases"].as_array().unwrap();
    assert_eq!(cases.len() as u64, r["counts"]["cases"].as_u64().unwrap());
    assert_eq!(cases.len(), 84);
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
        let api = Api {
            client: Client::new(
                Config::new(r["url"].as_str().unwrap(), r["anon"].as_str().unwrap()),
                Routed {
                    queues: RefCell::new(queues),
                    requests: RefCell::new(HashMap::new()),
                },
            ),
            session: &session,
        };
        let ctx = DiaryContext {
            table_id: r["mesa"].as_str().unwrap().to_owned(),
            is_master: scenario["master"] == json!(true),
        };
        let page = Fake {
            answer: scenario["confirm"] != json!(false),
            ..Fake::default()
        };

        block_on(open(&page, &api, BASE, &ctx));

        // os botões do mestre e a dica (no gerador, a dica começa à mostra)
        let html = |id: &str| page.html.borrow().get(id).cloned().unwrap_or_default();
        let botoes = json!({"sessao": html(ids::SESSIONS_ACTIONS) == NEW_SESSION_HTML,
                            "nota": html(ids::NOTES_ACTIONS) == NEW_NOTE_HTML});
        if botoes != out["botoes"] {
            diffs.push(format!("{name}: botões {botoes} / site {}", out["botoes"]));
        }
        let dica = page
            .hidden
            .borrow()
            .get(ids::SESSIONS_TIP)
            .copied()
            .unwrap_or(false);
        if json!(dica) != out["dica"] {
            diffs.push(format!("{name}: dica {dica} / site {}", out["dica"]));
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
            let kind = a["kind"].as_str().unwrap();
            let (list, attr, box_id) = if kind == "ss" {
                (List::Sessions, "data-ss", ids::SESSIONS)
            } else {
                (List::Notes, "data-nt", ids::NOTES)
            };
            let id = a["card"]
                .as_u64()
                .map(|n| card_ids(&html(box_id), attr)[usize::try_from(n).unwrap()].clone());
            page.dialogs.borrow_mut().clear();
            let mut delays: Vec<u64> = Vec::new();
            let mut salvo: Vec<&str> = Vec::new();
            let mut private: Option<bool> = None;
            match a["do"].as_str().unwrap() {
                "nova" => block_on(create(&page, &api, BASE, &ctx, list, &today)),
                "campo" => {
                    let (id, key, typed) = (id.unwrap(), text(&a["key"]), text(&a["value"]));
                    let change = if kind == "ss" {
                        DiaryEdit::SessionField { id, key, typed }
                    } else {
                        DiaryEdit::NoteField { id, key, typed }
                    };
                    // o salvar automático: espera, grava e mostra "Salvo" por um tempo
                    delays.push(u64::from(DIARY_DEBOUNCE_MS));
                    if block_on(edit(&page, &api, BASE, &change)) {
                        delays.push(u64::from(DIARY_SAVED_MS));
                        salvo = vec!["Salvo", ""];
                    }
                }
                "publicar" => {
                    let (id, on) = (id.unwrap(), a["on"] == json!(true));
                    let change = if kind == "ss" {
                        DiaryEdit::SessionVisible { id, on }
                    } else {
                        DiaryEdit::NoteVisible { id, on }
                    };
                    if block_on(edit(&page, &api, BASE, &change)) {
                        private = Some(!on);
                    }
                }
                _ => block_on(delete(&page, &api, BASE, &ctx, list, &id.unwrap())),
            }
            let dialogs = Value::Array(page.dialogs.borrow().clone());
            let got =
                json!({"dialogs": dialogs, "delays": delays, "salvo": salvo, "privada": private});
            let site = json!({"dialogs": want["dialogs"], "delays": want["log"]["delays"],
                              "salvo": want["log"]["salvo"], "privada": want["log"]["privada"]});
            if got != site {
                diffs.push(format!("{name}: ação {i}\n  Rust {got}\n  site {site}"));
            }
        }

        // o que as listas mostram no fim
        let want_ss = sessions_html(&sessions_from(&out["facts"]["sessoes"]));
        let want_nt = notes_html(&notes_from(&out["facts"]["notas"]));
        if html(ids::SESSIONS) != want_ss {
            diffs.push(format!(
                "{name}: a lista das sessões\n  Rust {}\n  site {want_ss}",
                html(ids::SESSIONS)
            ));
        }
        if html(ids::NOTES) != want_nt {
            diffs.push(format!(
                "{name}: a lista das notas\n  Rust {}\n  site {want_nt}",
                html(ids::NOTES)
            ));
        }
        if !page.replaced.borrow().is_empty() {
            diffs.push(format!("{name}: foi para {:?}", page.replaced.borrow()));
        }

        // os pedidos, rota por rota
        let sent = api.client.transport().requests.borrow();
        for (key, wanted) in out["requests"].as_object().unwrap() {
            let got: Vec<Value> = sent.get(key.as_str()).cloned().unwrap_or_default();
            if &Value::Array(got.clone()) != wanted {
                diffs.push(format!(
                    "{name}: pedidos de {key}\n  Rust {got:?}\n  site {wanted}"
                ));
            }
        }
        for key in sent.keys() {
            if out["requests"].get(*key).is_none() {
                diffs.push(format!("{name}: pedidos de {key} que o site não fez"));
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

// ------------------------------------------------------------ os moldes do HTML

fn master_session() -> MasterSession {
    MasterSession {
        id: "s1".into(),
        number: "2".into(),
        title: "<b>\"T\"</b>".into(),
        date: "2026-12-02".into(),
        xp: 15,
        summary: "a & b".into(),
        notes: "n".into(),
        hooks: "g".into(),
        published: false,
    }
}

#[test]
fn the_master_session_card_escapes_everything_and_marks_private() {
    let h = sessions_html(&SessionsRead::Master(vec![master_session()]));
    assert!(h.starts_with("<article class=\"ss-card privada\" data-ss=\"s1\">"));
    assert!(h.contains("<span class=\"ss-n\">Sessão 2</span>"));
    assert!(h.contains("value=\"&lt;b&gt;&quot;T&quot;&lt;/b&gt;\""));
    assert!(h.contains("data-k=\"xp\" value=\"15\""));
    assert!(h.contains(">a &amp; b</textarea>"));
    assert!(h.contains("class=\"ss-vis\"  />"));
    let published = sessions_html(&SessionsRead::Master(vec![MasterSession {
        published: true,
        ..master_session()
    }]));
    assert!(published.starts_with("<article class=\"ss-card \" data-ss=\"s1\">"));
    assert!(published.contains("class=\"ss-vis\" checked />"));
}

#[test]
fn the_player_session_shows_date_and_xp_only_when_there_are() {
    let full = sessions_html(&SessionsRead::Player(vec![PlayerSession {
        heading: "Sessão 1 · <i>".into(),
        date: Some("01/12/2026".into()),
        summary: "r".into(),
        xp_line: Some("XP concedido: 10".into()),
    }]));
    assert_eq!(
        full,
        "<article class=\"ss-card\"><div class=\"ss-ro\"><h3>Sessão 1 · &lt;i&gt; <small class=\"muted\">01/12/2026</small></h3><p>r</p><p class=\"muted ss-xp-ro\">XP concedido: 10</p></div></article>"
    );
    let bare = sessions_html(&SessionsRead::Player(vec![PlayerSession {
        heading: "Sessão 1".into(),
        date: None,
        summary: "(sem resumo)".into(),
        xp_line: None,
    }]));
    assert_eq!(
        bare,
        "<article class=\"ss-card\"><div class=\"ss-ro\"><h3>Sessão 1</h3><p>(sem resumo)</p></div></article>"
    );
}

#[test]
fn the_notes_and_the_notices() {
    let master = notes_html(&NotesRead::Master(vec![MasterNote {
        id: "n1".into(),
        title: "<t>".into(),
        body: "<c>".into(),
        shared: true,
    }]));
    assert!(master.starts_with("<div class=\"nt-card \" data-nt=\"n1\">"));
    assert!(master.contains("data-k=\"titulo\" value=\"&lt;t&gt;\""));
    assert!(master.contains(">&lt;c&gt;</textarea>"));
    assert!(master.contains("class=\"nt-vis\" checked />"));
    assert_eq!(
        notes_html(&NotesRead::Player(vec![PlayerNote {
            title: "a\"".into(),
            body: "b".into()
        }])),
        "<div class=\"nt-card nt-ro\"><h3>a&quot;</h3><p>b</p></div>"
    );
    assert_eq!(
        notes_html(&NotesRead::Failed("<x>".into())),
        "<p class=\"erro\">&lt;x&gt;</p>"
    );
    assert_eq!(
        sessions_html(&SessionsRead::Empty("v".into())),
        "<p class=\"vazio\">v</p>"
    );
    assert_eq!(
        sessions_html(&SessionsRead::NoMigration),
        migration_html("O diário de sessões")
    );
    assert!(
        migration_html("A & B").contains("<strong>A &amp; B ainda não existe no banco.</strong>")
    );
}

/// Sem sessão, a tela vai para a entrada com a volta para a página e não lê mais nada.
#[test]
fn without_a_session_the_screen_goes_to_login() {
    struct Gone;
    impl DiaryApi for Gone {
        async fn sessions(&self, _: &DiaryContext) -> Remote<SessionsRead> {
            Remote::NoSession
        }
        async fn notes(&self, _: &DiaryContext) -> Remote<NotesRead> {
            panic!("leu as notas sem sessão")
        }
        async fn new_session(&self, _: &DiaryContext, _: &str) -> Remote<Created> {
            Remote::NoSession
        }
        async fn new_note(&self, _: &DiaryContext) -> Remote<Created> {
            Remote::Unreachable
        }
        async fn edit(&self, _: &DiaryEdit) -> Remote<()> {
            Remote::NoSession
        }
    }
    let page = Fake::default();
    let ctx = DiaryContext {
        table_id: "m".into(),
        is_master: false,
    };
    block_on(open(&page, &Gone, BASE, &ctx));
    assert_eq!(
        *page.replaced.borrow(),
        ["/centelha/entrar/?proximo=%2Fcentelha%2Fmesa%2Fdiario%2F%3Fid%3Dx"]
    );
    assert!(page.html.borrow().get(ids::SESSIONS_ACTIONS).is_none());
    block_on(create(&page, &Gone, BASE, &ctx, List::Notes, "2026-12-10"));
    assert_eq!(
        *page.dialogs.borrow(),
        [json!({"erro": centelha_telas::UNREACHABLE_TEXT})]
    );
    let page = Fake {
        answer: true,
        ..Fake::default()
    };
    block_on(delete(&page, &Gone, BASE, &ctx, List::Sessions, "s1"));
    assert_eq!(page.replaced.borrow().len(), 1);
}
