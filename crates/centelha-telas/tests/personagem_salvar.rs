//! O salvar e o fluxo da tela de `personagem/` (F4b e F4c) contra o site atual (`tests/parity/character-save.json`, de
//! `tools/parity/character-save.mjs`): o `<script>` do `personagem.astro` rodando de verdade, com a digitação nos
//! textos, o `salvar` do painel da ficha, o "Salvar XP" e os botões do fluxo disparados, contra o `postgrest-js`
//! real. Para cada cenário, as respostas passam pelo cliente do `centelha-supabase` e por esta tela, e tem de ser
//! o que o site atual faz: o que a página mostra ao abrir (os botões, a caixa do XP do mestre e o valor nela), o
//! que ela grava (método, endereço, cabeçalhos e corpo de cada `PATCH` e `POST`) e o que escreve depois de cada
//! ação (os avisos, as recargas, o nome do cabeçalho, o último degrau da trilha e a linha do XP). Os nomes dos cabeçalhos HTTP são comparados
//! em minúsculas e em ordem (o `Headers` do `fetch` do navegador os devolve assim).
//!
//! O resumo do banco é o de mentira do gerador (`{ banco: { res: S.marca ?? null } }`, e nenhum quando a ficha tem
//! `quebra`): no navegador quem o calcula é a ilha da ficha, e aqui ele chega pronto no `detail`, como lá.
//! O `#xpRem` (o XP que sobra, que a ilha escreve) é o texto do cenário; as respostas das perguntas e das
//! confirmações também.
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
    Client, Config, Error, FichaApi, FlowButton, FlowOutcome, Opened, Remote, Request, Response,
    SaveApi, Session, SheetAction, Target, TextField, Transport, XpSave,
};
use centelha_telas::personagem::{
    Page, Question, ids, load, run_action, save_sheet, save_text, save_xp, text_field,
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
    Some(match method {
        "GET" if url.contains("/rest/v1/personagens?") => "pers",
        "GET" if url.contains("/rest/v1/mesas?") => "mesa",
        "GET" if url.contains("/rest/v1/personagem_xp?") => "xp",
        "PATCH" if url.contains("/rest/v1/personagens?") => "atualiza",
        "POST" if url.contains("/rest/v1/personagem_xp?") => "xpup",
        "POST" if url.contains("/rest/v1/rpc/") => "rpc",
        _ => return None,
    })
}

/// As respostas do cenário, por rota (a fila anda enquanto tem mais de uma, e a última se repete), e os pedidos
/// de gravar que a tela fez.
struct Routed {
    queues: RefCell<HashMap<String, VecDeque<Value>>>,
    writes: RefCell<Vec<Value>>,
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
        if matches!(key, "atualiza" | "xpup" | "rpc") {
            // o `Headers` do `fetch` devolve os nomes em minúsculas e em ordem
            let mut headers: Vec<(String, String)> = request
                .headers
                .iter()
                .map(|(k, v)| (k.to_ascii_lowercase(), v.clone()))
                .collect();
            headers.sort();
            self.writes.borrow_mut().push(json!({
                "key": key,
                "method": request.method.as_str(),
                "url": request.url,
                "headers": headers,
                "body": request.body,
            }));
        }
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

/// O `FichaApi` e o `SaveApi` da página de verdade, sobre o cliente com as respostas do cenário.
struct Api<'a> {
    client: Client<Routed>,
    session: &'a Session,
    user: &'a str,
    now: i64,
}

impl FichaApi for Api<'_> {
    fn open(&self, target: &Target) -> impl Future<Output = Opened> {
        self.client.open_character(self.session, self.user, target)
    }
}

impl SaveApi for Api<'_> {
    async fn save_text(&self, id: &str, field: TextField, value: &str) -> Remote<()> {
        self.client.save_text(self.session, id, field, value).await;
        Remote::Ready(())
    }
    async fn save_sheet(
        &self,
        id: &str,
        sheet: &Value,
        summary: Option<&Value>,
        fallback: Option<&str>,
    ) -> Remote<String> {
        Remote::Ready(
            self.client
                .save_sheet(self.session, id, sheet, summary, fallback, self.now)
                .await,
        )
    }
    async fn save_xp(&self, id: &str, input: &str) -> Remote<XpSave> {
        Remote::Ready(
            self.client
                .save_xp(self.session, self.user, id, input, self.now)
                .await,
        )
    }
    async fn run_flow(&self, id: &str, action: SheetAction<'_>) -> Remote<FlowOutcome> {
        Remote::Ready(self.client.run_flow(self.session, id, action).await)
    }
}

/// A página: o que o gerador anota (a página à mostra, os botões, a caixa do XP, o nome do cabeçalho, o último
/// degrau, a linha do XP, os avisos e as recargas), com o `#xpRem` e as respostas dos diálogos do cenário.
#[derive(Default)]
struct Recorded {
    query: HashMap<String, String>,
    shown: RefCell<bool>,
    buttons: RefCell<Vec<Value>>,
    xp_editor: RefCell<Option<String>>,
    name: RefCell<Option<String>>,
    last_crumb: RefCell<Option<String>>,
    xp_line: RefCell<(String, Option<String>)>,
    notices: RefCell<Vec<Value>>,
    reloads: RefCell<u32>,
    remaining: RefCell<Option<String>>,
    confirms: RefCell<VecDeque<bool>>,
    answers: RefCell<VecDeque<Option<String>>>,
}

impl Page for Recorded {
    fn query(&self, key: &str) -> Option<String> {
        self.query.get(key).cloned()
    }
    fn text(&self, id: &str, text: &str) {
        if id == ids::NAME {
            *self.name.borrow_mut() = Some(text.to_owned());
        }
    }
    fn html(&self, _: &str, _: &str) {}
    fn hidden(&self, id: &str, hidden: bool) {
        if id == ids::PAGE {
            *self.shown.borrow_mut() = !hidden;
        }
    }
    fn link(&self, _: &str, _: &str, _: &str) {}
    fn field(&self, _: &str, _: &str, _: bool) {}
    fn crumbs(&self, _: &str) {}
    fn sheet(&self, _: &str, _: Option<i64>, _: bool, _: Option<&Value>) {}
    fn last_crumb(&self, label: &str) {
        *self.last_crumb.borrow_mut() = Some(label.to_owned());
    }
    fn saved(&self) {}
    fn xp_editor(&self, value: &str) {
        *self.xp_editor.borrow_mut() = Some(value.to_owned());
    }
    fn xp_status(&self, text: &str, error: bool) {
        let color = if error { "var(--perigo)" } else { "" };
        *self.xp_line.borrow_mut() = (text.to_owned(), Some(color.to_owned()));
    }
    fn buttons(&self, buttons: &[FlowButton]) {
        self.buttons.borrow_mut().extend(buttons.iter().map(|b| {
            json!({ "texto": b.label, "classe": if b.primary { "btn primary" } else { "btn " } })
        }));
    }
    fn remaining_xp(&self) -> Option<String> {
        self.remaining.borrow().clone()
    }
    async fn confirm(&self, message: &str, title: &str, ok: &str) -> bool {
        self.notices
            .borrow_mut()
            .push(json!(["confirma", message, title, ok]));
        self.confirms
            .borrow_mut()
            .pop_front()
            .expect("confirmação que o cenário não deu")
    }
    async fn ask(&self, q: &Question) -> Option<String> {
        self.notices.borrow_mut().push(json!([
            "pergunta",
            q.label,
            q.value,
            q.title,
            q.message,
            q.placeholder,
            q.long,
            q.ok
        ]));
        self.answers
            .borrow_mut()
            .pop_front()
            .expect("resposta que o cenário não deu")
    }
    fn error(&self, message: &str) {
        self.notices.borrow_mut().push(json!(["erro", message]));
    }
    fn reload(&self, _: u32) {
        *self.reloads.borrow_mut() += 1;
    }
    fn replace(&self, url: &str) {
        panic!("a página saiu para {url}");
    }
    fn here(&self) -> String {
        format!("{BASE}personagem/")
    }
}

/// O `detail` que a ilha manda: a ficha e o resumo de mentira do gerador.
fn detail(sheet: &Value) -> String {
    let mut body = json!({ "ficha": sheet });
    if sheet
        .get("quebra")
        .is_none_or(|q| !q.as_bool().unwrap_or(false))
    {
        let mark = sheet.get("marca").cloned().unwrap_or(Value::Null);
        body["resumo"] = json!({ "banco": { "res": mark } });
    }
    body.to_string()
}

fn reference() -> Value {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/parity/character-save.json");
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

#[test]
fn the_screen_saves_what_the_site_saves() {
    let r = reference();
    let session = Session::new(r["token"].as_str().unwrap());
    let user = r["uid"].as_str().unwrap();
    let mut diffs: Vec<String> = Vec::new();
    // um corte calado na referência reprova: são 85 cenários (12 botoes, 16 xp, 23 fluxo, 11 texto, 23 ficha)
    assert_eq!(
        r["cases"].as_array().unwrap().len(),
        85,
        "o total de cenários da referência"
    );
    let mut count: HashMap<&str, usize> = HashMap::new();
    for c in r["cases"].as_array().unwrap() {
        let name = c["name"].as_str().unwrap();
        let scenario = &c["scenario"];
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
                    writes: RefCell::new(Vec::new()),
                },
            ),
            session: &session,
            user,
            now: r["now"].as_i64().unwrap(),
        };
        let list = |k: &str| {
            scenario
                .get(k)
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default()
        };
        let page = Recorded {
            query: scenario["query"]
                .as_object()
                .unwrap()
                .iter()
                .map(|(k, v)| (k.clone(), v.as_str().unwrap().to_owned()))
                .collect(),
            confirms: RefCell::new(
                list("confirm")
                    .iter()
                    .map(|v| v.as_bool().unwrap())
                    .collect(),
            ),
            answers: RefCell::new(
                list("ask")
                    .iter()
                    .map(|v| v.as_str().map(str::to_owned))
                    .collect(),
            ),
            ..Recorded::default()
        };
        let shown = block_on(load(&page, &api, BASE));
        let editing = shown.as_ref().and_then(|s| s.editing());
        let open = json!({
            "pagina": *page.shown.borrow(),
            "botoes": *page.buttons.borrow(),
            "areaDoMestre": page.xp_editor.borrow().is_some(),
            "xpInicial": page.xp_editor.borrow().clone().unwrap_or_default(),
        });
        let mut after = Vec::new();
        for a in scenario["actions"].as_array().unwrap() {
            let what = a["do"].as_str().unwrap();
            *count
                .entry(match what {
                    "botao" => "botao",
                    "xp" => "xp",
                    "texto" => "texto",
                    _ => "ficha",
                })
                .or_default() += 1;
            page.notices.borrow_mut().clear();
            match (what, &shown, &editing) {
                ("texto", _, Some(editing)) => {
                    let field = text_field(a["campo"].as_str().unwrap()).unwrap();
                    let value = a["valor"].as_str().unwrap();
                    block_on(save_text(&page, &api, editing, field, value));
                }
                ("ficha", _, Some(editing)) => {
                    block_on(save_sheet(&page, &api, editing, &detail(&a["sheet"])));
                }
                ("xp", Some(shown), _) if shown.is_game_master => {
                    block_on(save_xp(
                        &page,
                        &api,
                        BASE,
                        &shown.id,
                        a["valor"].as_str().unwrap(),
                    ));
                }
                ("botao", Some(shown), _) => {
                    *page.remaining.borrow_mut() =
                        a.get("xpRem").and_then(Value::as_str).map(str::to_owned);
                    let i = usize::try_from(a["index"].as_u64().unwrap()).unwrap();
                    let kind = shown
                        .buttons
                        .get(i)
                        .unwrap_or_else(|| panic!("{name}: sem o botão {i}"))
                        .kind;
                    block_on(run_action(&page, &api, BASE, &shown.id, kind));
                }
                _ => {}
            }
            let (text, color) = page.xp_line.borrow().clone();
            after.push(json!({
                "do": what,
                "avisos": *page.notices.borrow(),
                "recarregou": *page.reloads.borrow(),
                "cabecalho": page.name.borrow().clone(),
                "ultimoDegrau": page.last_crumb.borrow().clone(),
                "xpLinha": { "texto": text, "cor": color },
                "thrown": null,
            }));
        }
        let writes = api.client.transport().writes.borrow().clone();
        let of = |k: &str| {
            writes
                .iter()
                .filter(|w| w["key"] == k)
                .map(|w| {
                    let mut w = w.clone();
                    w.as_object_mut().unwrap().shift_remove("key");
                    w
                })
                .collect::<Vec<_>>()
        };
        let req = &c["out"]["requests"];
        let got = json!({
            "abre": open,
            "atualiza": of("atualiza"),
            "xpup": of("xpup"),
            "rpc": of("rpc"),
            "acoes": after,
        });
        let want = json!({
            "abre": c["out"]["open"],
            "atualiza": req.get("atualiza").cloned().unwrap_or(json!([])),
            "xpup": req.get("xpup").cloned().unwrap_or(json!([])),
            "rpc": req.get("rpc").cloned().unwrap_or(json!([])),
            "acoes": c["out"]["actions"],
        });
        if got != want {
            diffs.push(format!("{name}:\n  Rust {got}\n  site {want}"));
        }
    }
    let at_least = |k: &str| count.get(k).copied().unwrap_or(0);
    assert!(
        at_least("texto") >= 10
            && at_least("ficha") >= 20
            && at_least("xp") >= 16
            && at_least("botao") >= 20,
        "poucas ações: {count:?}"
    );
    assert!(
        diffs.is_empty(),
        "{} diferenças:\n{}",
        diffs.len(),
        diffs.join("\n")
    );
}
