//! O corpo da aba Grupo contra o site atual (`tests/parity/group-page.json`, de `tools/parity/group-page.mjs`): o
//! `grupo.astro` rodando de verdade, com o motor. Para cada cenário o Rust recebe as mesmas respostas, lê pelo
//! cliente do `centelha-supabase` (`read_group`, `read_members`), calcula o resumo de cada ficha com o motor e
//! escreve o HTML; cada caixa tem de sair igual à do site, com o espaço em branco entre as tags normalizado (o
//! modelo do site deixa quebras de linha e recuo que o navegador não desenha). Os cenários com cliques (corte b)
//! passam pelo fluxo da tela ([`act`]) com o mesmo cliente: os diálogos, os pedidos de mudança, o endereço e as
//! caixas no fim têm de ser os do site. Sem rede.
//!
//! Diferença temporária: o botão "Ver a ficha por dentro" sai do HTML do site antes da comparação; ele só volta
//! quando o card de leitura da ficha for ligado nesta aba.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "arquivo de teste: a falha do teste é o aviso"
)]

use std::cell::RefCell;
use std::collections::{HashMap, VecDeque};
use std::future::Future;
use std::path::{Path, PathBuf};
use std::pin::pin;
use std::task::{Context, Poll, Waker};

use centelha_engine::sheet::{Catalog, SheetTables};
use centelha_supabase::{
    ChangeError, Client, Config, Error, GroupApi, GroupChange, GroupContext, GroupRead,
    GroupSummary, ImageCache, MembersRead, NameCache, OpenedTable, Remote, Request, Response,
    Session, Transport,
};
use centelha_telas::mesa::group::{
    GroupClick, GroupConfirm, GroupPage, GroupState, GroupView, SlotForm, act, click_of,
    group_view, load_group, members_html, parse_summaries, sheets_json, starting_xp_text,
};
use centelha_telas::mesa::{Confirm, Page};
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

fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn load_tables() -> SheetTables {
    let content = repo().join("content");
    let read = |name: &str| std::fs::read_to_string(content.join("data").join(name)).unwrap();
    SheetTables::new(
        centelha_data::load_rules(&content).unwrap(),
        centelha_data::load_ancestries(&content).unwrap(),
        Catalog::from_json(
            &read("armas.json"),
            &read("armaduras.json"),
            &read("escudos.json"),
        )
        .unwrap(),
    )
}

/// As tabelas, lidas uma vez.
fn tables() -> &'static SheetTables {
    static T: std::sync::OnceLock<SheetTables> = std::sync::OnceLock::new();
    T.get_or_init(load_tables)
}

/// O que o pacote da ficha resumida devolve à página (`ficha_card_resumos`), com as tabelas do conteúdo.
fn package_summaries(sheets: &str) -> String {
    let sheets: Value = serde_json::from_str(sheets).unwrap();
    centelha_ficha_card::group_summaries(tables(), &sheets).to_string()
}

/// O resumo de cada ficha da leitura, pelo mesmo caminho da página.
fn summaries(read: &GroupRead) -> HashMap<String, GroupSummary> {
    parse_summaries(&package_summaries(&sheets_json(read)))
        .into_iter()
        .map(|(id, r)| (id, r.group))
        .collect()
}

/// A rota de um pedido, como o gerador a separa.
fn route(method: &str, url: &str) -> Option<&'static str> {
    Some(match method {
        "POST" if url.contains("/rest/v1/rpc/aprovar_ficha") => "approve",
        "POST" if url.contains("/rest/v1/rpc/devolver_ficha") => "return",
        "POST" if url.contains("/rest/v1/rpc/reabrir_ficha") => "reopen",
        "POST" if url.contains("/rest/v1/rpc/regerar_codigo_vaga") => "newcode",
        "POST" if url.contains("/rest/v1/rpc/liberar_ficha") => "release",
        "POST" if url.contains("/rest/v1/rpc/atribuir_ficha") => "assign",
        "POST" if url.contains("/rest/v1/rpc/criar_vaga") => "createslot",
        "POST" if url.contains("/rest/v1/rpc/reivindicar_ficha") => "claim",
        "DELETE" if url.contains("/rest/v1/personagens?") => "delete",
        "PATCH" if url.contains("/rest/v1/mesa_membros?") => "role",
        "DELETE" if url.contains("/rest/v1/mesa_membros?") => "remove",
        "PATCH" if url.contains("/rest/v1/mesas?") => "table",
        "GET" if url.contains("/rest/v1/personagens?select=dono_id") => "counts",
        "GET" if url.contains("/rest/v1/personagens?") => "chars",
        "PATCH" if url.contains("/rest/v1/personagens?") => "cache",
        "POST" if url.contains("/rest/v1/rpc/grupo_visivel") => "group",
        "GET" if url.contains("/rest/v1/mesa_membros?") => "members",
        "GET" if url.contains("/rest/v1/profiles?") => "names",
        "POST" if url.contains("/storage/v1/object/sign/personagens") => "sign",
        _ => return None,
    })
}

struct Routed {
    queues: RefCell<HashMap<String, VecDeque<Value>>>,
    /// Os pedidos de mudança (rota, endereço, corpo), na ordem.
    sent: RefCell<Vec<(String, String, Value)>>,
}

/// As rotas que mudam alguma coisa (as de leitura repetem a cada repintura e se agrupam diferente do site).
const CHANGE_ROUTES: [&str; 13] = [
    "table",
    "cache",
    "approve",
    "return",
    "reopen",
    "newcode",
    "release",
    "assign",
    "createslot",
    "claim",
    "delete",
    "role",
    "remove",
];

impl Transport for Routed {
    async fn send(&self, request: Request) -> Result<Response, Error> {
        let key = route(request.method.as_str(), &request.url).unwrap_or_else(|| {
            panic!(
                "pedido desconhecido: {} {}",
                request.method.as_str(),
                request.url
            )
        });
        if CHANGE_ROUTES.contains(&key) {
            let body = request.body.as_deref().map_or(Value::Null, |b| {
                serde_json::from_str(b).unwrap_or(Value::String(b.to_owned()))
            });
            self.sent
                .borrow_mut()
                .push((key.to_owned(), request.url.clone(), body));
        }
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

/// O HTML sem o espaço em branco que o modelo do site deixa entre as tags e dentro delas, e sem o botão "Ver a
/// ficha por dentro" (diferença temporária: ele só volta quando o card de leitura for ligado nesta aba).
fn normalize(html: &str) -> String {
    let html = &without_detail(html);
    let mut out = String::with_capacity(html.len());
    let mut space = false;
    for c in html.chars() {
        if c.is_whitespace() {
            space = true;
            continue;
        }
        if space {
            let last = out.chars().last();
            if !(c == '<' && last == Some('>')) && c != '>' && last != Some('>') && !out.is_empty()
            {
                out.push(' ');
            }
            space = false;
        }
        out.push(c);
    }
    out
}

/// O HTML sem os `<button class="pc-detalhe" ...>...</button>`.
fn without_detail(html: &str) -> String {
    let mut out = String::new();
    let mut rest = html;
    while let Some(i) = rest.find("<button class=\"pc-detalhe\"") {
        out.push_str(&rest[..i]);
        let end = rest[i..].find("</button>").unwrap() + i + "</button>".len();
        rest = &rest[end..];
    }
    out.push_str(rest);
    out
}

fn reference() -> Value {
    let path = repo().join("tests/parity/group-page.json");
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

#[test]
fn the_normalization_keeps_the_text() {
    assert_eq!(
        normalize("<p>\n  <b>a  b</b> <i>c</i>\n</p><span class=\"x\" >d</span>"),
        "<p><b>a b</b><i>c</i></p><span class=\"x\">d</span>"
    );
}

#[test]
fn the_group_writes_what_the_site_does() {
    let r = reference();
    let cases = r["cases"].as_array().unwrap();
    assert!(cases.len() >= 13, "só {} cenários", cases.len());
    let session = Session::new(r["token"].as_str().unwrap());
    let user = r["uid"].as_str().unwrap();
    let mut diffs: Vec<String> = Vec::new();
    for c in cases {
        let name = c["name"].as_str().unwrap();
        let scenario = &c["scenario"];
        // os cenários com cliques são do teste dos cliques, abaixo
        if scenario["steps"].as_array().is_some_and(|s| !s.is_empty()) {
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
                sent: RefCell::default(),
            },
        );
        let mesa = &scenario["ctx"]["mesa"];
        let ctx = GroupContext {
            table_id: mesa["id"].as_str().unwrap().to_owned(),
            is_master: scenario["ctx"]["mestre"] == json!(true),
            user_id: user.to_owned(),
            owner_id: mesa.get("mestre_id").cloned().unwrap_or(Value::Null),
            record_strikes: mesa.get("gravar_lances") == Some(&json!(true)),
            starting_xp: mesa.get("xp_inicial").cloned().unwrap_or(Value::Null),
            creation_limits: None,
            base: "/centelha/".to_owned(),
        };
        let mut names = NameCache::default();
        let mut images = ImageCache::new();
        let read = block_on(client.read_group(
            &session,
            &ctx,
            &mut names,
            &mut images,
            centelha_engine::collate::compare,
        ));
        let members = block_on(client.read_members(&session, &ctx, &mut names));
        let view = group_view(&read, &summaries(&read), &ctx);
        let dom = &c["out"]["dom"];
        let check = |diffs: &mut Vec<String>, what: &str, got: &str, want: &Value| {
            let (g, w) = (normalize(got), normalize(want.as_str().unwrap_or("")));
            if g != w {
                let at = g.chars().zip(w.chars()).take_while(|(a, b)| a == b).count();
                let from = at.saturating_sub(60);
                diffs.push(format!(
                    "{name} {what}: a partir de {at}\n  rust: {}\n  site: {}",
                    g.chars().skip(from).take(220).collect::<String>(),
                    w.chars().skip(from).take(220).collect::<String>()
                ));
            }
        };
        check(&mut diffs, "grade", &view.grid, &dom["grade"]);
        check(&mut diffs, "aviso", &view.notice, &dom["aviso"]);
        // as tabelas do mestre: a caixa só é escrita quando a seção aparece
        if dom["hidden"]["sec-passivos"] == json!(false) {
            check(
                &mut diffs,
                "passivos",
                view.passives.as_deref().unwrap_or(""),
                &dom["passivos"],
            );
        } else if view.passives.is_some() {
            diffs.push(format!("{name}: a seção de passivos devia ficar escondida"));
        }
        if dom["hidden"]["sec-visao"] == json!(false) {
            check(
                &mut diffs,
                "visao",
                view.overview.as_deref().unwrap_or(""),
                &dom["visao"],
            );
        } else if view.overview.is_some() {
            diffs.push(format!("{name}: a visão geral devia ficar escondida"));
        }
        check(
            &mut diffs,
            "membros",
            &members_html(&members),
            &dom["membros"],
        );
        // o XP inicial e a caixa de gravar: só o mestre os vê
        let master = ctx.is_master;
        let (xp, strikes) = if master {
            (starting_xp_text(&ctx.starting_xp), ctx.record_strikes)
        } else {
            (String::new(), false)
        };
        if dom["xp"] != json!(xp)
            || dom["gravar"] != json!(strikes)
            || dom["hidden"]["sec-xp"] != json!(!master)
            || dom["hidden"]["sec-gravar"] != json!(!master)
        {
            diffs.push(format!(
                "{name}: o XP inicial ou a caixa de gravar: rust {xp:?} {strikes} | site {} {} {}",
                dom["xp"], dom["gravar"], dom["hidden"]
            ));
        }
        let hidden_slots = dom["hidden"]["assumir-cod"] == json!(true);
        if read.hide_slot_buttons != hidden_slots {
            diffs.push(format!("{name}: os botões de vaga escondidos"));
        }
    }
    assert!(diffs.is_empty(), "{}", diffs.join("\n"));
}

// ------------------------------------------------------------ os cliques (corte b)

/// O `GroupApi` sobre o cliente de verdade, com o transporte do cenário (o que o pacote da conta faz com a sessão).
struct ClientApi {
    client: Client<Routed>,
    session: Session,
    names: RefCell<NameCache>,
    images: RefCell<ImageCache>,
}

impl GroupApi for ClientApi {
    async fn read(&self, ctx: &GroupContext) -> Remote<GroupRead> {
        // os caches saem da célula durante a leitura (nada de empréstimo atravessando o `await`)
        let mut n = self.names.take();
        let mut i = self.images.replace(ImageCache::new());
        let read = self
            .client
            .read_group(
                &self.session,
                ctx,
                &mut n,
                &mut i,
                centelha_engine::collate::compare,
            )
            .await;
        self.names.replace(n);
        self.images.replace(i);
        Remote::Ready(read)
    }
    async fn members(&self, ctx: &GroupContext) -> Remote<MembersRead> {
        let mut n = self.names.take();
        let m = self.client.read_members(&self.session, ctx, &mut n).await;
        self.names.replace(n);
        Remote::Ready(m)
    }
    async fn change(&self, ctx: &GroupContext, c: GroupChange) -> Remote<Result<(), ChangeError>> {
        Remote::Ready(self.client.change_group(&self.session, ctx, &c).await)
    }
    async fn create_slot(
        &self,
        ctx: &GroupContext,
        name: &str,
        concept: &str,
        label: &str,
    ) -> Remote<Result<Option<String>, String>> {
        Remote::Ready(
            self.client
                .create_group_slot(&self.session, ctx, name, concept, label)
                .await,
        )
    }
    async fn save_summary(&self, _ctx: &GroupContext, id: &str, summary: &Value) -> Remote<()> {
        self.client
            .save_group_summary(&self.session, id, summary)
            .await;
        Remote::Ready(())
    }

    async fn claim(&self, _ctx: &GroupContext, code: &str) -> Remote<Result<String, String>> {
        Remote::Ready(self.client.claim_group_slot(&self.session, code).await)
    }
}

/// Os atributos das tags de um HTML (sem as entidades), na ordem.
fn tags(html: &str) -> Vec<HashMap<String, String>> {
    let unescape = |t: &str| {
        t.replace("&quot;", "\"")
            .replace("&#39;", "'")
            .replace("&lt;", "<")
            .replace("&gt;", ">")
            .replace("&amp;", "&")
    };
    let mut out = Vec::new();
    let mut rest = html;
    while let Some(at) = rest.find('<') {
        rest = &rest[at + 1..];
        let end = rest.find('>').unwrap_or(rest.len());
        let tag = &rest[..end];
        let mut attrs = HashMap::new();
        let mut t = tag;
        while let Some(eq) = t.find("=\"") {
            let name = t[..eq]
                .rsplit(|c: char| c.is_whitespace())
                .next()
                .unwrap_or("")
                .to_owned();
            let after = &t[eq + 2..];
            let close = after.find('"').unwrap_or(after.len());
            attrs.insert(name, unescape(&after[..close]));
            t = &after[(close + 1).min(after.len())..];
        }
        out.push(attrs);
        rest = &rest[end..];
    }
    out
}

/// O seletor do `grupo.astro` (`[data-x]`, `[data-x="v"]`) casa com a tag?
fn matches(sel: &str, t: &HashMap<String, String>) -> bool {
    let inner = sel.trim_start_matches('[').trim_end_matches(']');
    match inner.split_once("=\"") {
        Some((k, v)) => t.get(k).map(String::as_str) == Some(v.trim_end_matches('"')),
        None => t.contains_key(inner),
    }
}

/// A página dos cliques: guarda as caixas, anota os diálogos no formato do gerador e responde pelos passos e pelas
/// respostas do cenário (os diálogos fixos consomem os passos que vêm depois do clique que os abriu).
#[derive(Default)]
struct ClickPage {
    grid: RefCell<String>,
    members: RefCell<String>,
    dialogs: RefCell<Vec<Value>>,
    answers: RefCell<VecDeque<Value>>,
    steps: RefCell<VecDeque<Value>>,
    href: RefCell<String>,
    code_error: RefCell<Option<String>>,
    code_value: RefCell<String>,
    /// O corte (c): o campo do XP, a caixa de gravar, os dois avisos e se as seções apareceram.
    xp: RefCell<String>,
    strikes: RefCell<bool>,
    xp_saved: RefCell<String>,
    strikes_saved: RefCell<String>,
    settings: RefCell<bool>,
}

impl ClickPage {
    fn say(&self, kind: &str, text: &str, title: Option<&str>, ok: Option<&str>, danger: bool) {
        self.dialogs
            .borrow_mut()
            .push(json!([kind, text, title, ok, danger]));
    }
    fn step(&self) -> Option<Value> {
        self.steps.borrow_mut().pop_front()
    }
}

impl Page for ClickPage {
    fn failed(&self, _text: &str) {}
    fn show(&self, _table: &OpenedTable, _crumbs_html: &str) {}
    fn set_code(&self, _code: &str) {}
    fn set_header(&self, _name: &str, _description: &str) {}
    async fn confirm(&self, _q: Confirm) -> bool {
        false
    }
    async fn edit_form(&self, _name: &str, _description: &str) -> Option<(String, String)> {
        None
    }
    async fn alert(&self, text: &str) {
        self.say("erro", text, None, None, false);
    }
    async fn copy(&self, _text: &str) {}
    fn go(&self, url: &str) {
        *self.href.borrow_mut() = url.to_owned();
    }
    fn replace(&self, url: &str) {
        *self.href.borrow_mut() = url.to_owned();
    }
    fn here(&self) -> String {
        String::new()
    }
}

impl GroupPage for ClickPage {
    async fn sheet_summaries(&self, sheets: &str) -> Option<String> {
        Some(package_summaries(sheets))
    }
    fn show_group(&self, view: &GroupView) {
        *self.grid.borrow_mut() = view.grid.clone();
    }
    fn show_members(&self, html: &str) {
        *self.members.borrow_mut() = html.to_owned();
    }
    fn show_new_slot(&self) {}
    fn hide_slot_buttons(&self) {}
    async fn confirm_group(&self, q: &GroupConfirm) -> bool {
        self.say("confirmar", &q.text, Some(q.title), Some(q.ok), q.danger);
        self.answers.borrow_mut().pop_front() == Some(json!(true))
    }
    async fn ask(&self, title: &str, label: &str, ok: &str) -> Option<String> {
        self.say("perguntar", label, Some(title), Some(ok), false);
        self.answers
            .borrow_mut()
            .pop_front()
            .and_then(|v| v.as_str().map(str::to_owned))
    }
    async fn notice(&self, title: &str, text: &str) {
        self.say("aviso", text, Some(title), None, false);
    }
    async fn slot_form(&self) -> Option<SlotForm> {
        let mut form = SlotForm::default();
        while let Some(st) = self.step() {
            if let Some(fill) = st["fill"].as_object() {
                for (id, v) in fill {
                    let v = v.as_str().unwrap().to_owned();
                    match id.as_str() {
                        "vg-rotulo" => form.label = v,
                        "vg-nome" => form.name = v,
                        "vg-conceito" => form.concept = v,
                        other => panic!("campo da vaga desconhecido: {other}"),
                    }
                }
            } else if st["press"] == json!("vg-criar") {
                return Some(form);
            } else if st["press"] == json!("vg-cancelar") {
                return None;
            } else {
                panic!("passo dentro do diálogo da vaga: {st}");
            }
        }
        None
    }
    async fn choose_member(&self, _title: &str, _hint: &str, list_html: &str) -> Option<String> {
        let ids: Vec<String> = tags(list_html)
            .into_iter()
            .filter_map(|t| t.get("data-u").cloned())
            .collect();
        let mut chosen: Option<String> = None;
        while let Some(st) = self.step() {
            if let Some(n) = st["pick"].as_u64() {
                chosen = Some(ids[usize::try_from(n).unwrap()].clone());
            } else if st["press"] == json!("at-ok") {
                // o botão fica desligado até a escolha
                if chosen.is_some() {
                    return chosen;
                }
            } else if st["press"] == json!("at-cancelar") {
                return None;
            } else {
                panic!("passo dentro do atribuir: {st}");
            }
        }
        None
    }
    fn open_code(&self) {
        *self.code_error.borrow_mut() = None;
        self.code_value.borrow_mut().clear();
    }
    async fn next_code(&self, error: Option<&str>) -> Option<String> {
        if let Some(e) = error {
            *self.code_error.borrow_mut() = Some(e.to_owned());
        }
        while let Some(st) = self.step() {
            if let Some(fill) = st["fill"].as_object() {
                *self.code_value.borrow_mut() = fill["cd-codigo"].as_str().unwrap().to_owned();
            } else if st["press"] == json!("cd-ok") || st["enter"] == json!("cd-codigo") {
                return Some(self.code_value.borrow().clone());
            } else if st["press"] == json!("cd-cancelar") {
                return None;
            } else {
                panic!("passo dentro do diálogo do código: {st}");
            }
        }
        None
    }
    fn close_code(&self) {}
    fn show_limits(&self, _: &[String; 3]) {}
    fn show_master_settings(&self, xp: &str, record_strikes: bool) {
        *self.settings.borrow_mut() = true;
        *self.xp.borrow_mut() = xp.to_owned();
        *self.strikes.borrow_mut() = record_strikes;
    }
    fn set_record_strikes(&self, on: bool) {
        *self.strikes.borrow_mut() = on;
    }
    // o `setTimeout` que apaga o aviso não corre no gerador: o texto fica
    fn flash(&self, id: &str, text: &str, _ms: u32) {
        match id {
            "xp-salvo" => *self.xp_saved.borrow_mut() = text.to_owned(),
            "gravar-salvo" => *self.strikes_saved.borrow_mut() = text.to_owned(),
            other => panic!("aviso desconhecido: {other}"),
        }
    }
}

/// Os diálogos do site no formato da página dos cliques: `[tipo, texto, título, ok, perigo]`.
fn site_dialogs(out: &Value) -> Vec<Value> {
    out["dialogs"]
        .as_array()
        .unwrap()
        .iter()
        .map(|d| {
            let args = d["args"].as_array().unwrap();
            let kind = d["kind"].as_str().unwrap();
            let opts = match kind {
                "perguntar" => args.get(2),
                _ => args.get(1),
            };
            let get = |k: &str| opts.and_then(|o| o.get(k)).cloned().unwrap_or(Value::Null);
            json!([
                kind,
                args[0],
                get("titulo"),
                get("ok"),
                get("perigo") == json!(true)
            ])
        })
        .collect()
}

#[test]
fn the_clicks_do_what_the_site_does() {
    let r = reference();
    let user = r["uid"].as_str().unwrap();
    let mut diffs: Vec<String> = Vec::new();
    let mut ran = 0;
    for c in r["cases"].as_array().unwrap() {
        let name = c["name"].as_str().unwrap();
        let scenario = &c["scenario"];
        let Some(steps) = scenario["steps"].as_array().filter(|s| !s.is_empty()) else {
            continue;
        };
        ran += 1;
        let mut queues: HashMap<String, VecDeque<Value>> = HashMap::new();
        for (k, v) in scenario["responses"].as_object().into_iter().flatten() {
            let list: VecDeque<Value> = match v {
                Value::Array(a) => a.iter().cloned().collect(),
                other => VecDeque::from([other.clone()]),
            };
            queues.insert(k.clone(), list);
        }
        let api = ClientApi {
            client: Client::new(
                Config::new(r["url"].as_str().unwrap(), r["anon"].as_str().unwrap()),
                Routed {
                    queues: RefCell::new(queues),
                    sent: RefCell::default(),
                },
            ),
            session: Session::new(r["token"].as_str().unwrap()),
            names: RefCell::default(),
            images: RefCell::new(ImageCache::new()),
        };
        let mesa = &scenario["ctx"]["mesa"];
        let ctx = GroupContext {
            table_id: mesa["id"].as_str().unwrap().to_owned(),
            is_master: scenario["ctx"]["mestre"] == json!(true),
            user_id: user.to_owned(),
            owner_id: mesa.get("mestre_id").cloned().unwrap_or(Value::Null),
            record_strikes: mesa.get("gravar_lances") == Some(&json!(true)),
            starting_xp: mesa.get("xp_inicial").cloned().unwrap_or(Value::Null),
            creation_limits: None,
            base: "/centelha/".to_owned(),
        };
        let page = ClickPage {
            answers: RefCell::new(
                scenario["answers"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .cloned()
                    .collect(),
            ),
            steps: RefCell::new(steps.iter().cloned().collect()),
            ..ClickPage::default()
        };
        let state = GroupState::new(ctx);
        block_on(load_group(&page, &api, &state));
        while let Some(st) = page.step() {
            let click = if let Some(sel) = st["click"].as_str() {
                let html = if st["in"] == json!("membros") {
                    page.members.borrow().clone()
                } else {
                    page.grid.borrow().clone()
                };
                let nth = usize::try_from(st["nth"].as_u64().unwrap_or(0)).unwrap();
                let found: Vec<HashMap<String, String>> = tags(&html)
                    .into_iter()
                    .filter(|t| matches(sel, t))
                    .collect();
                let Some(b) = found.get(nth) else {
                    diffs.push(format!("{name}: não achei o botão {sel} ({nth})"));
                    break;
                };
                click_of(|n| b.get(n).cloned())
            } else if st["press"] == json!("nova-vaga") {
                Some(GroupClick::NewSlot)
            } else if st["press"] == json!("assumir-cod") {
                Some(GroupClick::ClaimByCode)
            } else if let Some(v) = st["fill"].get("xp-inicial") {
                *page.xp.borrow_mut() = v.as_str().unwrap().to_owned();
                continue;
            } else if st["press"] == json!("xp-salvar") {
                Some(GroupClick::SaveXp {
                    raw: page.xp.borrow().clone(),
                })
            } else if let Some(on) = st["check"].as_bool() {
                *page.strikes.borrow_mut() = on;
                Some(GroupClick::RecordStrikes { on })
            } else {
                panic!("{name}: passo fora de um diálogo: {st}");
            };
            let Some(click) = click else {
                diffs.push(format!("{name}: o botão não virou clique"));
                break;
            };
            block_on(act(&page, &api, &state, click));
        }
        let out = &c["out"];
        let mine: Vec<Value> = page.dialogs.borrow().clone();
        let site = site_dialogs(out);
        if mine != site {
            diffs.push(format!(
                "{name} diálogos:\n  rust: {mine:?}\n  site: {site:?}"
            ));
        }
        // os pedidos de mudança: a rota, o endereço e o corpo, na ordem
        let mut want: Vec<(String, String, Value)> = Vec::new();
        for (route, list) in out["requests"].as_object().unwrap() {
            if !CHANGE_ROUTES.contains(&route.as_str()) {
                continue;
            }
            for q in list.as_array().unwrap() {
                let body = q["body"].as_str().map_or(Value::Null, |b| {
                    serde_json::from_str(b).unwrap_or(Value::String(b.to_owned()))
                });
                want.push((route.clone(), q["url"].as_str().unwrap().to_owned(), body));
            }
        }
        let mut got = api.client.transport().sent.borrow().clone();
        // o site anota por rota; a ordem entre rotas não conta (um cenário só mexe numa)
        got.sort_by(|a, b| a.0.cmp(&b.0));
        want.sort_by(|a, b| a.0.cmp(&b.0));
        if got != want {
            diffs.push(format!(
                "{name} pedidos:\n  rust: {got:?}\n  site: {want:?}"
            ));
        }
        if *page.href.borrow() != out["modal"]["href"].as_str().unwrap() {
            diffs.push(format!(
                "{name} endereço: {} | {}",
                page.href.borrow(),
                out["modal"]["href"]
            ));
        }
        let error = page.code_error.borrow().clone();
        if error.as_deref() != out["modal"]["cdErro"].as_str() {
            diffs.push(format!(
                "{name} erro do código: {error:?} | {}",
                out["modal"]["cdErro"]
            ));
        }
        let dom = &out["dom"];
        let mine = json!([
            *page.xp.borrow(),
            *page.strikes.borrow(),
            *page.xp_saved.borrow(),
            *page.strikes_saved.borrow(),
            !*page.settings.borrow()
        ]);
        let site = json!([
            dom["xp"],
            dom["gravar"],
            dom["xpSalvo"],
            dom["gravarSalvo"],
            dom["hidden"]["sec-xp"]
        ]);
        if mine != site {
            diffs.push(format!("{name} XP e gravar: rust {mine} | site {site}"));
        }
        for (what, mine, site) in [
            ("grade", page.grid.borrow().clone(), &out["dom"]["grade"]),
            (
                "membros",
                page.members.borrow().clone(),
                &out["dom"]["membros"],
            ),
        ] {
            if normalize(&mine) != normalize(site.as_str().unwrap_or("")) {
                diffs.push(format!("{name} {what} depois dos cliques"));
            }
        }
    }
    assert!(ran >= 25, "só {ran} cenários de clique");
    assert!(diffs.is_empty(), "{}", diffs.join("\n"));
}
