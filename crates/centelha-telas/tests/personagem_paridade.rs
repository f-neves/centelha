//! A tela de `personagem/` contra o site atual (`tests/parity/character-page.json`, de
//! `tools/parity/character-page.mjs`): o `<script>` do `personagem.astro` rodando de verdade contra o
//! `postgrest-js` real. Para cada cenário as respostas passam pelo cliente do `centelha-supabase` (como a página
//! as lê) e por esta tela, e o que a tela escreve na página tem de ser o que o site atual escreve: o erro, o
//! destino, o nome, a mesa, o "voltar", a trilha (já no desenho do `definirCrumbs`), o XP, os textos, a ficha e
//! o XP da mesa que vão para o painel, e o recado do mestre.
//!
//! O teste do `centelha-supabase` confere o modelo (`CharacterView`) e os pedidos; este confere a escrita.
//! Ficam de fora, de propósito:
//! - `areaDoMestre`: a área do mestre não é desta fase;
//! - `novo/corpo-sem-id`: o insert sem `id` vira o erro de criar (a mesma diferença de `centelha-supabase/tests/character_page.rs`).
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
    Client, Config, Error, FichaApi, FlowButton, Opened, Request, Response, Session, Target,
    Transport,
};
use centelha_telas::personagem::{Page, Question, ids, load};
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
        if method == "GET" && url.contains("/rest/v1/personagens?") {
            "pers"
        } else if method == "GET" && url.contains("/rest/v1/mesas?") {
            "mesa"
        } else if method == "GET" && url.contains("/rest/v1/personagem_xp?") {
            "xp"
        } else if method == "POST" && url.contains("/rest/v1/personagens") {
            "insert"
        } else {
            return None;
        },
    )
}

/// As respostas do cenário, por rota: a fila anda enquanto tem mais de uma, e a última se repete (como o
/// `fetch` de mentira do gerador).
struct Routed {
    queues: RefCell<HashMap<String, VecDeque<Value>>>,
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

/// O `FichaApi` da página de verdade, sobre o cliente com as respostas do cenário.
struct Api<'a> {
    client: Client<Routed>,
    session: &'a Session,
    user: &'a str,
}

impl FichaApi for Api<'_> {
    fn open(&self, target: &Target) -> impl Future<Output = Opened> {
        self.client.open_character(self.session, self.user, target)
    }
}

/// A página: guarda o último estado de cada coisa que a tela escreve.
#[derive(Default)]
struct Recorded {
    query: HashMap<String, String>,
    text: RefCell<HashMap<String, String>>,
    html: RefCell<HashMap<String, String>>,
    hidden: RefCell<HashMap<String, bool>>,
    link: RefCell<HashMap<String, (String, String)>>,
    field: RefCell<HashMap<String, (String, bool)>>,
    crumbs: RefCell<Option<String>>,
    sheets: RefCell<Vec<(String, Option<i64>, bool)>>,
    replace: RefCell<Option<String>>,
}

impl Page for Recorded {
    fn query(&self, key: &str) -> Option<String> {
        self.query.get(key).cloned()
    }
    fn text(&self, id: &str, text: &str) {
        self.text
            .borrow_mut()
            .insert(id.to_owned(), text.to_owned());
    }
    fn html(&self, id: &str, html: &str) {
        self.html
            .borrow_mut()
            .insert(id.to_owned(), html.to_owned());
    }
    fn hidden(&self, id: &str, hidden: bool) {
        self.hidden.borrow_mut().insert(id.to_owned(), hidden);
    }
    fn link(&self, id: &str, href: &str, text: &str) {
        self.link
            .borrow_mut()
            .insert(id.to_owned(), (href.to_owned(), text.to_owned()));
    }
    fn field(&self, campo: &str, value: &str, editable: bool) {
        self.field
            .borrow_mut()
            .insert(campo.to_owned(), (value.to_owned(), editable));
    }
    fn crumbs(&self, html: &str) {
        *self.crumbs.borrow_mut() = Some(html.to_owned());
    }
    fn sheet(&self, json: &str, budget: Option<i64>, editable: bool, limits: Option<&Value>) {
        assert_eq!(limits, None, "a referência não tem limites");
        self.sheets
            .borrow_mut()
            .push((json.to_owned(), budget, editable));
    }
    fn last_crumb(&self, _: &str) {
        panic!("abrir não troca o último degrau");
    }
    fn saved(&self) {
        panic!("abrir não salva");
    }
    // a caixa do XP e os botões do fluxo têm a paridade deles em `personagem_salvar.rs`
    fn xp_editor(&self, _: &str) {}
    fn xp_status(&self, _: &str, _: bool) {
        panic!("abrir não salva o XP");
    }
    fn buttons(&self, _: &[FlowButton]) {}
    fn remaining_xp(&self) -> Option<String> {
        panic!("abrir não aprova");
    }
    async fn confirm(&self, _: &str, _: &str, _: &str) -> bool {
        panic!("abrir não pergunta");
    }
    async fn ask(&self, _: &Question) -> Option<String> {
        panic!("abrir não pergunta");
    }
    fn error(&self, _: &str) {
        panic!("abrir não avisa erro");
    }
    fn reload(&self, _: u32) {
        panic!("abrir não recarrega");
    }
    fn replace(&self, url: &str) {
        *self.replace.borrow_mut() = Some(url.to_owned());
    }
    fn here(&self) -> String {
        format!("{BASE}personagem/")
    }
}

/// O texto de um HTML escapado pela tela: sem as etiquetas e com as entidades de volta.
fn text_of(html: &str) -> String {
    let mut out = String::new();
    let mut inside = false;
    for c in html.chars() {
        match c {
            '<' => inside = true,
            '>' if inside => inside = false,
            _ if !inside => out.push(c),
            _ => {}
        }
    }
    out.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&amp;", "&")
}

/// Os degraus da trilha que a tela escreveu: `(texto, endereço)`, o último sem endereço.
fn crumbs_of(html: &str) -> Vec<Value> {
    html.split("<span class=\"crumb-sep\">›</span>")
        .map(|step| {
            if let Some(rest) = step.strip_prefix("<a href=\"") {
                let (href, label) = rest.split_once("\">").unwrap();
                json!([text_of(label), text_of(href)])
            } else {
                json!([text_of(step), null])
            }
        })
        .collect()
}

/// A trilha que o `definirCrumbs` do site atual desenha com a lista que a página lhe passou.
fn define_crumbs(list: &Value) -> Vec<Value> {
    let mut all = vec![json!(["Início", BASE])];
    for c in list.as_array().unwrap() {
        let label = c["label"].as_str().unwrap_or_default();
        if !label.is_empty() {
            all.push(json!([
                label,
                c.get("href").cloned().unwrap_or(Value::Null)
            ]));
        }
    }
    if let Some(last) = all.last_mut() {
        last[1] = Value::Null;
    }
    all
}

/// O que a tela escreveu, no vocabulário de `out.facts`.
fn facts_of(page: &Recorded) -> Value {
    let hidden = |id: &str| page.hidden.borrow().get(id).copied();
    let text = |id: &str| page.text.borrow().get(id).cloned();
    if let Some(url) = page.replace.borrow().clone() {
        return json!({"erro": null, "pagina": false, "replace": url});
    }
    if hidden(ids::PAGE) != Some(false) {
        let erro = (hidden(ids::ERROR) == Some(false)).then(|| text(ids::ERROR));
        return json!({"erro": erro.flatten(), "pagina": false, "replace": null});
    }
    let field = |campo: &str| {
        let (value, editable) = page.field.borrow().get(campo).cloned().unwrap_or_default();
        json!({"valor": value, "somenteLeitura": !editable})
    };
    let (href, back) = page
        .link
        .borrow()
        .get(ids::BACK)
        .cloned()
        .unwrap_or_default();
    let sheets = page.sheets.borrow();
    let (json, budget, editable) = sheets.last().cloned().unwrap_or_default();
    let review = (hidden(ids::REVIEW) == Some(false))
        .then(|| page.html.borrow().get(ids::REVIEW).map(|h| text_of(h)))
        .flatten();
    json!({
        "erro": null,
        "pagina": true,
        "replace": null,
        "nome": text(ids::NAME),
        "mesaTexto": text(ids::TABLE),
        "voltar": {"href": href, "texto": back},
        "trilha": page.crumbs.borrow().as_deref().map(crumbs_of),
        "xpNota": text(ids::XP_NOTE),
        "textos": {
            "descricao": field("descricao"),
            "historia": field("historia"),
            "background": field("background"),
            "anotacoes": field("anotacoes"),
        },
        "painel": {
            "carregada": serde_json::from_str::<Value>(&json).unwrap_or(Value::Null),
            "readOnly": !editable,
            "budgetLocked": budget.is_some(),
            "budgetValor": budget,
        },
        "painelChamadas": sheets.len(),
        "recado": review,
    })
}

/// O que o site atual escreveu, só com o que esta tela escreve (veja o começo do arquivo).
fn wanted(facts: &Value) -> Value {
    if facts["pagina"] != json!(true) {
        return json!({"erro": facts["erro"], "pagina": false, "replace": facts["replace"]});
    }
    let texts = &facts["textos"];
    let panel = &facts["painel"];
    // a trilha: a última chamada do `definirCrumbs` (a página chama uma vez só), ou nenhuma
    let crumbs = facts["trilha"]
        .as_array()
        .unwrap()
        .last()
        .map(define_crumbs);
    json!({
        "erro": null,
        "pagina": true,
        "replace": null,
        "nome": facts["nome"],
        "mesaTexto": facts["mesaTexto"],
        "voltar": facts["voltar"],
        "trilha": crumbs,
        "xpNota": facts["xpNota"],
        "textos": {
            "descricao": texts["descricao"],
            "historia": texts["historia"],
            "background": texts["background"],
            "anotacoes": texts["anotacoes"],
        },
        "painel": {
            "carregada": panel["carregada"],
            "readOnly": panel["readOnly"],
            "budgetLocked": panel["budgetLocked"],
            "budgetValor": panel["budgetValor"],
        },
        "painelChamadas": facts["painelChamadas"],
        "recado": facts["recado"],
    })
}

fn reference() -> Value {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/parity/character-page.json");
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

#[test]
fn the_screen_writes_what_the_site_writes_for_every_answer() {
    let r = reference();
    let cases = r["cases"].as_array().unwrap();
    assert!(cases.len() >= 90, "só {} cenários", cases.len());
    let session = Session::new(r["token"].as_str().unwrap());
    let user = r["uid"].as_str().unwrap();
    let mut diffs: Vec<String> = Vec::new();
    let mut pages = 0;
    for c in cases {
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
                },
            ),
            session: &session,
            user,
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
        block_on(load(&page, &api, BASE));
        let got = facts_of(&page);
        let mut want = wanted(&c["out"]["facts"]);
        if name == "novo/corpo-sem-id" {
            want = json!({"erro": got["erro"], "pagina": false, "replace": null});
        }
        if want["pagina"] == json!(true) {
            pages += 1;
        }
        if got != want {
            diffs.push(format!("{name}:\n  Rust {got}\n  site {want}"));
        }
    }
    // a maior parte dos cenários abre a página: é ali que a tela escreve quase tudo
    assert!(pages >= 50, "só {pages} cenários com a página aberta");
    assert!(
        diffs.is_empty(),
        "{} diferenças:\n{}",
        diffs.len(),
        diffs.join("\n")
    );
}
