//! O salvar da tela de `personagem/` (F4b) contra o site atual (`tests/parity/character-save.json`, de
//! `tools/parity/character-save.mjs`): o `<script>` do `personagem.astro` rodando de verdade, com a digitação nos
//! textos e o `salvar` do painel da ficha disparados, contra o `postgrest-js` real. Para cada cenário `texto/*` e
//! `ficha/*`, as respostas passam pelo cliente do `centelha-supabase` e por esta tela, e o que ela grava (método,
//! endereço, cabeçalhos e corpo de cada `PATCH`) e escreve depois de cada ação (o nome do cabeçalho e o último
//! degrau da trilha) tem de ser o que o site atual grava e escreve. Os nomes dos cabeçalhos HTTP são comparados
//! em minúsculas (o `fetch` do navegador os guarda assim).
//!
//! O resumo do banco é o de mentira do gerador (`{ banco: { res: S.marca ?? null } }`, e nenhum quando a ficha tem
//! `quebra`): no navegador quem o calcula é a ilha da ficha, e aqui ele chega pronto no `detail`, como lá.
//! Os cenários `botoes/*`, `xp/*` e `fluxo/*` são da F4c.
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
    Client, Config, Error, FichaApi, FlowOutcome, Opened, Remote, Request, Response, SaveApi,
    Session, SheetAction, Target, TextField, Transport, XpSave,
};
use centelha_telas::personagem::{Page, ids, load, save_sheet, save_text, text_field};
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
        if key == "atualiza" {
            self.writes.borrow_mut().push(json!({
                "method": request.method.as_str(),
                "url": request.url,
                "headers": request.headers.iter().map(|(k, v)| json!([k.to_ascii_lowercase(), v])).collect::<Vec<_>>(),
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
    async fn save_xp(&self, _: &str, _: &str) -> Remote<XpSave> {
        panic!("a F4b não salva o XP")
    }
    async fn run_flow(&self, _: &str, _: SheetAction<'_>) -> Remote<FlowOutcome> {
        panic!("a F4b não roda o fluxo")
    }
}

/// A página: o nome do cabeçalho e o último degrau da trilha.
#[derive(Default)]
struct Recorded {
    query: HashMap<String, String>,
    name: RefCell<Option<String>>,
    last_crumb: RefCell<Option<String>>,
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
    fn hidden(&self, _: &str, _: bool) {}
    fn link(&self, _: &str, _: &str, _: &str) {}
    fn field(&self, _: &str, _: &str, _: bool) {}
    fn crumbs(&self, _: &str) {}
    fn sheet(&self, _: &str, _: Option<i64>, _: bool) {}
    fn last_crumb(&self, label: &str) {
        *self.last_crumb.borrow_mut() = Some(label.to_owned());
    }
    fn saved(&self) {}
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
    let (mut texts, mut sheets) = (0, 0);
    for c in r["cases"].as_array().unwrap() {
        let name = c["name"].as_str().unwrap();
        if !(name.starts_with("texto/") || name.starts_with("ficha/")) {
            continue;
        }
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
        let page = Recorded {
            query: scenario["query"]
                .as_object()
                .unwrap()
                .iter()
                .map(|(k, v)| (k.clone(), v.as_str().unwrap().to_owned()))
                .collect(),
            ..Recorded::default()
        };
        let editing = block_on(load(&page, &api, BASE));
        let mut after = Vec::new();
        for a in scenario["actions"].as_array().unwrap() {
            if let Some(editing) = &editing {
                match a["do"].as_str().unwrap() {
                    "texto" => {
                        texts += 1;
                        let field = text_field(a["campo"].as_str().unwrap()).unwrap();
                        let value = a["valor"].as_str().unwrap();
                        block_on(save_text(&page, &api, editing, field, value));
                    }
                    "ficha" => {
                        sheets += 1;
                        block_on(save_sheet(&page, &api, editing, &detail(&a["sheet"])));
                    }
                    other => panic!("{name}: ação {other} não é da F4b"),
                }
            }
            after.push(json!({
                "cabecalho": page.name.borrow().clone(),
                "ultimoDegrau": page.last_crumb.borrow().clone(),
            }));
        }
        let got = json!({ "atualiza": *api.client.transport().writes.borrow(), "acoes": after });
        let want = json!({
            "atualiza": c["out"]["requests"]["atualiza"],
            "acoes": c["out"]["actions"].as_array().unwrap().iter().map(|a| json!({
                "cabecalho": a["cabecalho"],
                "ultimoDegrau": a["ultimoDegrau"],
            })).collect::<Vec<_>>(),
        });
        if got != want {
            diffs.push(format!("{name}:\n  Rust {got}\n  site {want}"));
        }
    }
    assert!(
        texts >= 10 && sheets >= 20,
        "só {texts} textos e {sheets} fichas"
    );
    assert!(
        diffs.is_empty(),
        "{} diferenças:\n{}",
        diffs.len(),
        diffs.join("\n")
    );
}
