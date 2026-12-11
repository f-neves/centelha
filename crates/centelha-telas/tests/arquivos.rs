//! A tela dos arquivos da mesa (F9) contra o site atual (`tests/parity/table-files-page.json`, de
//! `tools/parity/table-files-page.mjs`): o `<script>` do `arquivos.astro` rodando de verdade, com o envio, o link,
//! o abrir, o liberar e o remover de cada cenário, contra o `postgrest-js` e o `storage-js` reais. Para cada
//! cenário, as respostas passam pelo cliente do `centelha-supabase` e por esta tela, e tem de ser o que o site atual
//! faz: os pedidos de cada rota (o multipart do envio também), a dica e os botões do mestre, os diálogos, as abas
//! abertas, os títulos dos seletores por jogador e a lista depois de cada ação.
//!
//! A lista é comparada pelo HTML: o da página de mentira tem de ser o que a tela escreve para os fatos do site
//! atual. Os moldes têm testes próprios no fim. Os cinco cenários do link sem `http://`/`https://` são a diferença
//! de propósito do `centelha-supabase` (não grava, não abre) e são conferidos à parte.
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
    Client, Config, Error, FileUpload, INVALID_LINK_TEXT, INVALID_LINK_TITLE, LinkResult,
    OpenTarget, Remote, Request, Response, Session, TableFileEdit, TableFileItem, TableFilesApi,
    TableFilesContext, TableFilesRead, TablePlayer, Transport, UploadResult, js_trim,
};
use centelha_telas::arquivos::{
    ACTIONS_HTML, Files, LinkForm, Page, ids, link, list_html, open, open_item, read_failed,
    remove, set_targets, set_visible, upload,
};
use centelha_telas::personagem::files::READ_FAILED_REASON;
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

/// Cada byte como o caractere de mesmo valor (o `latin1` do gerador).
fn latin1(bytes: &[u8]) -> String {
    bytes.iter().map(|b| char::from(*b)).collect()
}

fn request_json(req: &Request) -> Value {
    let mut headers: Vec<(String, String)> = req
        .headers
        .iter()
        .map(|(k, v)| (k.to_ascii_lowercase(), v.clone()))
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
        self.requests
            .borrow_mut()
            .entry(key)
            .or_default()
            .push(request_json(&request));
        let r = {
            let mut queues = self.queues.borrow_mut();
            match queues.get_mut(key) {
                Some(q) if q.len() > 1 => q.pop_front().unwrap(),
                Some(q) if !q.is_empty() => q[0].clone(),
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

/// O `TableFilesApi` da página de verdade, sobre o cliente com as respostas do cenário (a sessão sempre válida).
struct Api<'a> {
    client: Client<Routed>,
    session: &'a Session,
}

impl TableFilesApi for Api<'_> {
    async fn table_files(&self, ctx: &TableFilesContext) -> Remote<TableFilesRead> {
        Remote::Ready(self.client.read_table_files(self.session, ctx).await)
    }
    async fn table_players(&self, ctx: &TableFilesContext) -> Remote<Vec<TablePlayer>> {
        Remote::Ready(self.client.read_table_players(self.session, ctx).await)
    }
    async fn upload_table_file(
        &self,
        ctx: &TableFilesContext,
        file: &FileUpload<'_>,
        now_ms: i64,
    ) -> Remote<UploadResult> {
        Remote::Ready(
            self.client
                .upload_table_file(self.session, ctx, file, now_ms)
                .await,
        )
    }
    async fn add_table_link(
        &self,
        ctx: &TableFilesContext,
        url: &str,
        name: &str,
        visible: bool,
    ) -> Remote<LinkResult> {
        Remote::Ready(
            self.client
                .add_table_link(self.session, ctx, url, name, visible)
                .await,
        )
    }
    async fn open_table_file(&self, item: &TableFileItem) -> Remote<OpenTarget> {
        Remote::Ready(self.client.open_table_file(self.session, item).await)
    }
    async fn edit_table_file(&self, edit: &TableFileEdit) -> Remote<()> {
        self.client.edit_table_file(self.session, edit).await;
        Remote::Ready(())
    }
}

/// A página de mentira.
#[derive(Default)]
struct Fake {
    html: RefCell<HashMap<String, String>>,
    hidden: RefCell<HashMap<String, bool>>,
    dialogs: RefCell<Vec<Value>>,
    opened: RefCell<Vec<Value>>,
    /// Os títulos que a tela trocou depois de marcar, por item (a lista nova os desfaz).
    summaries: RefCell<HashMap<String, String>>,
    replaced: RefCell<Vec<String>>,
    /// As respostas do confirmar, em ordem (sem resposta: confirma).
    answers: RefCell<VecDeque<bool>>,
    /// O que o diálogo do link devolve na próxima vez.
    form: RefCell<Option<LinkForm>>,
}

impl Page for Fake {
    fn html(&self, id: &str, html: &str) {
        if id == ids::LIST {
            self.summaries.borrow_mut().clear();
        }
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
        self.answers.borrow_mut().pop_front().unwrap_or(true)
    }
    fn error(&self, text: &str) {
        self.dialogs.borrow_mut().push(json!({"erro": text}));
    }
    fn notice(&self, title: &str, text: &str) {
        self.dialogs
            .borrow_mut()
            .push(json!({"aviso": text, "titulo": title}));
    }
    async fn link_form(&self) -> Option<LinkForm> {
        self.form.borrow_mut().take()
    }
    fn open_url(&self, url: &str) {
        self.opened
            .borrow_mut()
            .push(json!([url, "_blank", "noopener"]));
    }
    fn summary(&self, id: &str, label: &str) {
        self.summaries
            .borrow_mut()
            .insert(id.to_owned(), label.to_owned());
    }
    fn replace(&self, url: &str) {
        self.replaced.borrow_mut().push(url.to_owned());
    }
    fn here(&self) -> String {
        "/centelha/mesa/arquivos/?id=x".to_owned()
    }
}

impl Fake {
    fn list(&self) -> String {
        self.html
            .borrow()
            .get(ids::LIST)
            .cloned()
            .unwrap_or_default()
    }
}

/// Um atributo de cada `<li>` da lista, em ordem.
fn attr_of_items(html: &str, attr: &str) -> Vec<String> {
    html.split("<li ")
        .skip(1)
        .filter_map(|li| {
            let needle = format!("{attr}=\"");
            let at = li.find(&needle)? + needle.len();
            Some(li[at..at + li[at..].find('"')?].to_owned())
        })
        .collect()
}

/// Desfaz o escape do HTML (o atributo lido de volta).
fn unescape(s: &str) -> String {
    s.replace("&quot;", "\"")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&amp;", "&")
}

/// Os títulos dos seletores, com os que a tela trocou.
fn summaries(page: &Fake) -> Vec<String> {
    let html = page.list();
    let overrides = page.summaries.borrow();
    html.split("<li ")
        .skip(1)
        .filter_map(|li| {
            let id = attr_of_items(&format!("<li {li}"), "data-aq")
                .first()?
                .clone();
            let at = li.find("<summary>")? + "<summary>".len();
            let label = unescape(&li[at..at + li[at..].find("</summary>")?]);
            Some(overrides.get(&unescape(&id)).cloned().unwrap_or(label))
        })
        .collect()
}

fn text(v: &Value) -> String {
    v.as_str().unwrap().to_owned()
}

/// Quem vê o item: os jogadores marcados e, até o total do título ("por jogador (N)"), os que já saíram da mesa
/// (o site atual conta quem está no `visivel_para`, membro ou não).
fn targets_from(picker: &Value) -> Vec<String> {
    let Some(players) = picker["jogadores"].as_array() else {
        return Vec::new();
    };
    let mut ids: Vec<String> = players
        .iter()
        .filter(|p| p["marcado"] == json!(true))
        .map(|p| text(&p["id"]))
        .collect();
    let total: usize = text(&picker["titulo"])
        .strip_prefix("por jogador (")
        .and_then(|s| s.strip_suffix(')'))
        .map_or(0, |n| n.parse().unwrap());
    for k in ids.len()..total {
        ids.push(format!("saiu-{k}"));
    }
    ids
}

/// Os fatos da lista do site atual, de volta no que a tela desenha.
fn list_from(facts: &Value) -> (TableFilesRead, Vec<TablePlayer>, bool) {
    if let Some(m) = facts.get("erro") {
        return (TableFilesRead::Failed(text(m)), Vec::new(), false);
    }
    if let Some(m) = facts.get("vazio") {
        return (TableFilesRead::Empty(text(m)), Vec::new(), false);
    }
    let list = facts["itens"].as_array().unwrap();
    let master = list.iter().any(|i| i["mestre"] == json!(true));
    let players: Vec<TablePlayer> = list
        .iter()
        .find_map(|i| i["seletor"]["jogadores"].as_array())
        .map(|ps| {
            ps.iter()
                .map(|p| TablePlayer {
                    id: text(&p["id"]),
                    name: text(&p["nome"]),
                })
                .collect()
        })
        .unwrap_or_default();
    let items = list
        .iter()
        .map(|i| TableFileItem {
            id: text(&i["id"]),
            path: text(&i["caminho"]),
            url: text(&i["url"]),
            icon: match i["icone"].as_str().unwrap() {
                "🔗" => "🔗",
                "🖼" => "🖼",
                "📕" => "📕",
                "♪" => "♪",
                "▶" => "▶",
                _ => "📄",
            },
            name: text(&i["nome"]),
            kind_label: text(&i["tipo"]),
            shared: i["todos"] == json!(true),
            targets: targets_from(&i["seletor"]),
        })
        .collect();
    (TableFilesRead::Items(items), players, master)
}

fn reference() -> Value {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/parity/table-files-page.json");
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

/// O site atual grava o link sem conferir o esquema; o Rust avisa e não grava.
const REFUSED: [&str; 3] = [
    "link/esquema-estranho",
    "link/sem-esquema",
    "link/esquema-data",
];
/// O site atual abre o link antigo sem conferir o esquema; o Rust não abre.
const UNSAFE_OPEN: [&str; 2] = ["abrir/link-antigo-javascript", "abrir/link-antigo-data"];

/// O item da lista como o navegador o monta para abrir (só o caminho e o endereço importam).
fn clicked(page: &Fake, i: usize) -> TableFileItem {
    let html = page.list();
    TableFileItem {
        id: unescape(&attr_of_items(&html, "data-aq")[i]),
        path: unescape(&attr_of_items(&html, "data-path")[i]),
        url: unescape(&attr_of_items(&html, "data-url")[i]),
        icon: "",
        name: String::new(),
        kind_label: String::new(),
        shared: false,
        targets: Vec::new(),
    }
}

#[test]
fn the_files_screen_does_what_the_site_does_for_every_scenario() {
    let r = reference();
    let cases = r["cases"].as_array().unwrap();
    assert_eq!(cases.len() as u64, r["counts"]["cases"].as_u64().unwrap());
    assert_eq!(cases.len(), 93);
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
        let master = scenario["master"] == json!(true);
        let ctx = TableFilesContext {
            table_id: r["mesa"].as_str().unwrap().to_owned(),
            user_id: r["uid"].as_str().unwrap().to_owned(),
            is_master: master,
        };
        let page = Fake::default();
        if let Some(a) = scenario["confirm"].as_array() {
            *page.answers.borrow_mut() = a.iter().map(|v| v == &json!(true)).collect();
        }

        let files: Files = block_on(open(&page, &api, BASE, ctx)).expect("abriu");

        // a diferença de propósito (segurança): conferida à parte
        if REFUSED.contains(&name) {
            let a = &scenario["actions"][0];
            *page.form.borrow_mut() = Some(LinkForm {
                name: text(&a["nome"]),
                url: text(&a["url"]),
                visible: false,
            });
            block_on(link(&page, &api, BASE, &files));
            assert_eq!(
                *page.dialogs.borrow(),
                [json!({"aviso": INVALID_LINK_TEXT, "titulo": INVALID_LINK_TITLE})],
                "{name}"
            );
            assert!(
                api.client
                    .transport()
                    .requests
                    .borrow()
                    .get("registra")
                    .is_none(),
                "{name}: o link recusado não pode ser gravado"
            );
            refused += 1;
            continue;
        }
        if UNSAFE_OPEN.contains(&name) {
            block_on(open_item(&page, &api, BASE, &clicked(&page, 0)));
            assert!(page.opened.borrow().is_empty(), "{name}");
            refused += 1;
            continue;
        }

        // a abertura
        let html = |id: &str| page.html.borrow().get(id).cloned().unwrap_or_default();
        let open_out = &out["open"];
        let acoes = html(ids::ACTIONS) == ACTIONS_HTML;
        let dica = page.hidden.borrow().get(ids::TIP).copied().unwrap_or(false);
        if json!(acoes) != open_out["acoes"] {
            diffs.push(format!(
                "{name}: os botões {acoes} / site {}",
                open_out["acoes"]
            ));
        }
        if json!(dica) != open_out["dica"] {
            diffs.push(format!("{name}: a dica {dica} / site {}", open_out["dica"]));
        }
        let check_list = |when: &str, facts: &Value, seletores: &Value, diffs: &mut Vec<String>| {
            let (read, players, m) = list_from(facts);
            let want = list_html(&read, &players, m);
            if page.list() != want {
                diffs.push(format!(
                    "{name}: a lista {when}\n  Rust {}\n  site {want}",
                    page.list()
                ));
            }
            if json!(summaries(&page)) != *seletores {
                diffs.push(format!(
                    "{name}: os seletores {when}\n  Rust {:?}\n  site {seletores}",
                    summaries(&page)
                ));
            }
        };
        check_list(
            "ao abrir",
            &open_out["lista"],
            &open_out["seletores"],
            &mut diffs,
        );

        for (i, a) in scenario["actions"]
            .as_array()
            .cloned()
            .unwrap_or_default()
            .iter()
            .enumerate()
        {
            let want = &out["actions"][i];
            page.dialogs.borrow_mut().clear();
            page.opened.borrow_mut().clear();
            let (mut shown, mut closed) = (0, 0);
            let mut fields = (String::new(), String::new());
            let idx = a["i"].as_u64().map(|n| usize::try_from(n).unwrap());
            match a["do"].as_str().unwrap() {
                "subir" => {
                    if let Some(f) = a.get("file").filter(|f| !f.is_null()) {
                        let bytes: Vec<u8> = f["bytes"]
                            .as_array()
                            .unwrap()
                            .iter()
                            .map(|b| u8::try_from(b.as_u64().unwrap()).unwrap())
                            .collect();
                        let file = FileUpload {
                            file_name: f["name"].as_str().unwrap(),
                            content_type: f["type"].as_str().unwrap(),
                            bytes: &bytes,
                        };
                        block_on(upload(&page, &api, BASE, &files, &file, now));
                    }
                }
                "link-cancelar" => {
                    shown = 1;
                    closed = 1;
                    block_on(link(&page, &api, BASE, &files));
                }
                "link" => {
                    shown = 1;
                    let (nome, url) = (text(&a["nome"]), text(&a["url"]));
                    fields = (nome.clone(), url.clone());
                    // o endereço em branco não fecha o diálogo (o navegador nem devolve o formulário)
                    if !js_trim(&url).is_empty() {
                        closed = 1;
                        *page.form.borrow_mut() = Some(LinkForm {
                            name: nome,
                            url,
                            visible: a["vis"] == json!(true),
                        });
                        block_on(link(&page, &api, BASE, &files));
                    }
                }
                "abrir" => block_on(open_item(&page, &api, BASE, &clicked(&page, idx.unwrap()))),
                "liberar" => {
                    let id = clicked(&page, idx.unwrap()).id;
                    block_on(set_visible(&page, &api, BASE, &id, a["on"] == json!(true)));
                }
                "alvo" => {
                    let id = clicked(&page, idx.unwrap()).id;
                    let marked: Vec<usize> = a["marcados"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .map(|v| usize::try_from(v.as_u64().unwrap()).unwrap())
                        .collect();
                    let ids: Vec<String> = files
                        .players
                        .iter()
                        .enumerate()
                        .filter(|(k, _)| marked.contains(k))
                        .map(|(_, p)| p.id.clone())
                        .collect();
                    block_on(set_targets(&page, &api, BASE, &id, ids));
                }
                _ => {
                    let item = clicked(&page, idx.unwrap());
                    block_on(remove(&page, &api, BASE, &files, &item.id, &item.path));
                }
            }
            // diferença de propósito do cliente: sem `signedURL` o `storage-js` abre `<storage>undefined`
            let site_opened: Vec<Value> = want["abertas"]
                .as_array()
                .unwrap()
                .iter()
                .filter(|o| !o[0].as_str().unwrap().ends_with("undefined"))
                .cloned()
                .collect();
            let got = json!({"dialogos": *page.dialogs.borrow(), "abertas": *page.opened.borrow(),
                             "modal": {"abriu": shown, "fechou": closed},
                             "campos": {"nome": fields.0, "url": fields.1}});
            let wanted = json!({"dialogos": want["dialogos"], "abertas": site_opened,
                                "modal": want["modal"], "campos": want["campos"]});
            if got != wanted {
                diffs.push(format!("{name}: ação {i}\n  Rust {got}\n  site {wanted}"));
            }
            check_list(
                &format!("depois da ação {i}"),
                &want["lista"],
                &want["seletores"],
                &mut diffs,
            );
        }
        if !page.replaced.borrow().is_empty() {
            diffs.push(format!("{name}: foi para {:?}", page.replaced.borrow()));
        }

        // os pedidos, rota por rota
        let sent = api.client.transport().requests.borrow();
        for (key, wanted) in out["requests"].as_object().unwrap() {
            let wanted: Vec<Value> = wanted
                .as_array()
                .unwrap()
                .iter()
                .map(want_request)
                .collect();
            let got: Vec<Value> = sent.get(key.as_str()).cloned().unwrap_or_default();
            if got != wanted {
                diffs.push(format!(
                    "{name}: pedidos de {key}\n  Rust {got:?}\n  site {wanted:?}"
                ));
            }
        }
    }
    assert_eq!(refused, REFUSED.len() + UNSAFE_OPEN.len());
    assert!(
        diffs.is_empty(),
        "{} diferenças:\n{}",
        diffs.len(),
        diffs.join("\n")
    );
}

// ------------------------------------------------------------ os moldes do HTML

fn item() -> TableFileItem {
    TableFileItem {
        id: "a\"1".into(),
        path: "m/1-<x>.png".into(),
        url: String::new(),
        icon: "🖼",
        name: "<b>Carta</b>".into(),
        kind_label: "png".into(),
        shared: true,
        targets: vec!["u2".into()],
    }
}

fn players() -> Vec<TablePlayer> {
    vec![
        TablePlayer {
            id: "u1".into(),
            name: "Ana".into(),
        },
        TablePlayer {
            id: "u2".into(),
            name: "<i>Bia</i>".into(),
        },
    ]
}

#[test]
fn the_master_item_escapes_everything_and_marks_who_sees() {
    let h = list_html(&TableFilesRead::Items(vec![item()]), &players(), true);
    assert!(
        h.starts_with("<li data-aq=\"a&quot;1\" data-path=\"m/1-&lt;x&gt;.png\" data-url=\"\">")
    );
    assert!(h.contains("<a href=\"#\" class=\"aq-nome\">&lt;b&gt;Carta&lt;/b&gt;</a>"));
    assert!(h.contains("class=\"aq-vis-cb\" checked/> todos"));
    assert!(h.contains("<summary>por jogador (1)</summary>"));
    assert!(h.contains("data-u=\"u1\"/> Ana</label>"));
    assert!(h.contains("data-u=\"u2\" checked/> &lt;i&gt;Bia&lt;/i&gt;</label>"));
    assert!(h.contains("aria-label=\"Remover &lt;b&gt;Carta&lt;/b&gt;\""));
    // sem jogadores, sem seletor
    let alone = list_html(&TableFilesRead::Items(vec![item()]), &[], true);
    assert!(!alone.contains("<details"));
}

#[test]
fn the_player_item_has_no_controls() {
    let h = list_html(&TableFilesRead::Items(vec![item()]), &players(), false);
    assert!(!h.contains("aq-vis") && !h.contains("aq-rm") && !h.contains("<details"));
    assert!(h.ends_with("<span class=\"aq-tipo\">png</span></li>"));
}

#[test]
fn the_empty_list_and_the_error() {
    assert_eq!(
        list_html(&TableFilesRead::Empty("v".into()), &[], true),
        "<li class=\"vazio\">v</li>"
    );
    assert_eq!(
        list_html(&TableFilesRead::Failed("<e>".into()), &[], true),
        "<li class=\"erro\">&lt;e&gt;</li>"
    );
}

/// Sem sessão, a tela vai para a entrada com a volta para a página e não lê mais nada.
#[test]
fn without_a_session_the_screen_goes_to_login() {
    struct Gone;
    impl TableFilesApi for Gone {
        async fn table_files(&self, _: &TableFilesContext) -> Remote<TableFilesRead> {
            panic!("leu a lista sem sessão")
        }
        async fn table_players(&self, _: &TableFilesContext) -> Remote<Vec<TablePlayer>> {
            Remote::NoSession
        }
        async fn upload_table_file(
            &self,
            _: &TableFilesContext,
            _: &FileUpload<'_>,
            _: i64,
        ) -> Remote<UploadResult> {
            Remote::Unreachable
        }
        async fn add_table_link(
            &self,
            _: &TableFilesContext,
            _: &str,
            _: &str,
            _: bool,
        ) -> Remote<LinkResult> {
            Remote::NoSession
        }
        async fn open_table_file(&self, _: &TableFileItem) -> Remote<OpenTarget> {
            Remote::NoSession
        }
        async fn edit_table_file(&self, _: &TableFileEdit) -> Remote<()> {
            Remote::NoSession
        }
    }
    let page = Fake::default();
    let ctx = TableFilesContext {
        table_id: "m".into(),
        user_id: "u".into(),
        is_master: true,
    };
    assert!(block_on(open(&page, &Gone, BASE, ctx.clone())).is_none());
    assert_eq!(
        *page.replaced.borrow(),
        ["/centelha/entrar/?proximo=%2Fcentelha%2Fmesa%2Farquivos%2F%3Fid%3Dx"]
    );
    let files = Files {
        ctx,
        players: Vec::new(),
    };
    let file = FileUpload {
        file_name: "a.txt",
        content_type: "text/plain",
        bytes: b"a",
    };
    block_on(upload(&page, &Gone, BASE, &files, &file, 0));
    assert_eq!(
        *page.dialogs.borrow(),
        [json!({"erro": centelha_telas::UNREACHABLE_TEXT})]
    );
    block_on(set_targets(&page, &Gone, BASE, "a", vec!["u1".into()]));
    assert!(
        page.summaries.borrow().is_empty(),
        "sem sessão o título não muda"
    );
    assert_eq!(page.replaced.borrow().len(), 2);
}

#[test]
fn a_chosen_file_that_cannot_be_read_says_so_like_a_failed_upload() {
    let page = Fake::default();
    read_failed(&page, "NotReadableError");
    read_failed(&page, READ_FAILED_REASON);
    assert_eq!(
        *page.dialogs.borrow(),
        vec![
            json!({"erro": "Erro ao enviar: NotReadableError"}),
            json!({"erro": "Erro ao enviar: não foi possível ler o arquivo"}),
        ]
    );
}
