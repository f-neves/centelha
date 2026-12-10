//! "Ver ficha resumida" contra o site atual (os cenários `resumo/*` de `tests/parity/tables-page.json`, em
//! que o gerador clica de verdade no botão do `mesas.astro`): para cada clique, a leitura passa pelo cliente
//! do `centelha-supabase` e pela tela ([`open_summary`]), e o que a tela faz tem de ser o que o site atual
//! faz: a mensagem (texto e erro), o que vai para o card (a ficha e o contexto) e o botão de volta ao normal.
//!
//! O pacote do card é de mentira aqui (anota o que recebe); o card em si tem a referência dele
//! (`centelha-ficha-card`, `tests/parity.rs`). O caso em que o pacote não carrega não existe no site atual
//! (lá o clique morria): tem o teste dele no fim.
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
    Client, Config, Error, Request, Response, Session, SheetApi, SheetRead, Transport,
    sheet_error_text,
};
use centelha_telas::mesas::{
    Action, OPENING_TEXT, Page, SUMMARY_FAILED_TEXT, Summary, SummaryCard, Tab, open_summary,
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

/// A rota de um pedido, como o gerador da referência a separa.
fn route(method: &str, url: &str) -> Option<&'static str> {
    Some(
        if method == "GET" && url.contains("/rest/v1/personagens?select=ficha&") {
            "sheet"
        } else if method == "GET" && url.contains("/rest/v1/personagens?") {
            "chars"
        } else if method == "GET" && url.contains("/rest/v1/mesa_membros?") {
            "members"
        } else {
            return None;
        },
    )
}

/// As respostas do cenário, por rota; a última de cada fila se repete.
struct Routed {
    queues: RefCell<HashMap<String, VecDeque<Value>>>,
}

impl Transport for Routed {
    async fn send(&self, request: Request) -> Result<Response, Error> {
        let key = route(request.method.as_str(), &request.url)
            .unwrap_or_else(|| panic!("pedido desconhecido: {}", request.url));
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

/// O `SheetApi` sobre o cliente com as respostas do cenário (o que o pacote da conta faz com a sessão).
struct Api {
    client: Client<Routed>,
    session: Session,
}

impl SheetApi for Api {
    async fn character_sheet(&self, id: &str) -> SheetRead {
        match self.client.character_sheet(&self.session, id).await {
            Ok(v) => SheetRead::Ready(v),
            Err(e) => SheetRead::Failed(sheet_error_text(&e)),
        }
    }
}

/// A página: a última mensagem e o estado de cada botão.
#[derive(Default)]
struct Recorded {
    msg: RefCell<(String, bool)>,
    busy: RefCell<Vec<(String, bool)>>,
    replace: RefCell<Option<String>>,
}

impl Page for Recorded {
    fn show_content(&self) {}
    fn loading_failed(&self, _: &str) {}
    fn set_characters(&self, _: &str) {}
    fn set_tables(&self, _: &str, _: bool) {}
    fn set_count(&self, _: Tab, _: &str) {}
    fn say(&self, text: &str, error: bool) {
        *self.msg.borrow_mut() = (text.to_owned(), error);
    }
    fn set_busy(&self, _: Action, _: bool) {}
    fn show_tab(&self, _: Tab) {}
    fn focus_tab(&self, _: Tab) {}
    fn stored_tab(&self) -> Option<String> {
        None
    }
    fn store_tab(&self, _: &str) {}
    fn go(&self, _: &str) {}
    fn replace(&self, url: &str) {
        *self.replace.borrow_mut() = Some(url.to_owned());
    }
    fn here(&self) -> String {
        "/centelha/mesas/".into()
    }
    fn summary_busy(&self, id: &str, busy: bool) {
        self.busy.borrow_mut().push((id.to_owned(), busy));
    }
}

/// O pacote de mentira: carrega (ou não) e anota cada card aberto.
#[derive(Default)]
struct Card {
    fails: bool,
    opened: RefCell<Vec<Value>>,
}

impl SummaryCard for Card {
    async fn load(&self) -> Result<(), String> {
        if self.fails {
            Err("o pacote não carregou".into())
        } else {
            Ok(())
        }
    }
    async fn open(&self, sheet: &Value, opts: &Value) -> Result<(), String> {
        self.opened
            .borrow_mut()
            .push(json!({"ficha": sheet, "ctx": opts}));
        Ok(())
    }
}

fn summary_of(b: &Value) -> Summary {
    let s = |k: &str| b[k].as_str().unwrap_or_default().to_owned();
    Summary {
        id: s("id"),
        name: s("nome"),
        table: s("mesa"),
        portrait: s("img"),
        pos: s("pos"),
    }
}

#[test]
fn the_summary_does_what_the_site_does_for_every_click() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/parity/tables-page.json");
    let r: Value = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    let cases: Vec<&Value> = r["cases"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|c| c["name"].as_str().unwrap().starts_with("resumo/"))
        .collect();
    assert!(cases.len() >= 15, "só {} cenários", cases.len());
    let mut diffs = Vec::new();
    let mut clicks = 0;
    for c in cases {
        let name = c["name"].as_str().unwrap();
        let scenario = &c["scenario"];
        let mut queues = HashMap::new();
        for (k, v) in scenario["responses"].as_object().unwrap() {
            let list: VecDeque<Value> = match v {
                Value::Array(a) if k != "sheet" => a.iter().cloned().collect(),
                // a resposta da ficha é uma lista de respostas (uma por clique) ou uma resposta só
                Value::Array(a) if a.first().is_some_and(|x| x.get("status").is_some()) => {
                    a.iter().cloned().collect()
                }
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
            session: Session::new(r["token"].as_str().unwrap()),
        };
        let page = Recorded::default();
        for (i, a) in scenario["actions"].as_array().unwrap().iter().enumerate() {
            if a["do"] != "resumo" {
                continue;
            }
            let summary = summary_of(&scenario["resumos"][a["n"].as_u64().unwrap() as usize]);
            let card = Card::default();
            page.busy.borrow_mut().clear();
            block_on(open_summary(&page, &api, &card, BASE, &summary));
            clicks += 1;
            let want = &c["out"]["actions"][i];
            let (text, error) = page.msg.borrow().clone();
            let got = json!({
                "msg": {"text": text, "erro": error},
                "card": *card.opened.borrow(),
                // o botão desligado no começo e de volta no fim
                "busy": *page.busy.borrow() == vec![(summary.id.clone(), true), (summary.id.clone(), false)],
            });
            let site = json!({
                "msg": want["msg"],
                "card": want["card"],
                "busy": want["botao"]["desligado"] == json!(false),
            });
            if got != site {
                diffs.push(format!("{name} clique {i}:\n  Rust {got}\n  site {site}"));
            }
        }
    }
    assert!(clicks >= 17, "só {clicks} cliques");
    assert!(
        diffs.is_empty(),
        "{} diferenças:\n{}",
        diffs.len(),
        diffs.join("\n")
    );
}

/// O pacote que não carrega: a página diz que não deu, o card não abre e o botão volta (no site atual o
/// clique morria sem aviso).
#[test]
fn a_package_that_does_not_load_says_so() {
    struct Ready;
    impl SheetApi for Ready {
        async fn character_sheet(&self, _: &str) -> SheetRead {
            SheetRead::Ready(json!({"id": {"nome": "Lia"}}))
        }
    }
    let page = Recorded::default();
    let card = Card {
        fails: true,
        ..Card::default()
    };
    let summary = Summary {
        id: "p1".into(),
        ..Summary::default()
    };
    block_on(open_summary(&page, &Ready, &card, BASE, &summary));
    assert_eq!(*page.msg.borrow(), (SUMMARY_FAILED_TEXT.to_owned(), true));
    assert!(card.opened.borrow().is_empty());
    assert_eq!(
        *page.busy.borrow(),
        vec![("p1".to_owned(), true), ("p1".to_owned(), false)]
    );
    assert!(!OPENING_TEXT.is_empty());
}

/// Sem sessão, a página vai para a entrada com a volta para cá, e o botão fica como está (a página sai).
#[test]
fn without_a_session_it_goes_to_the_login() {
    struct Gone;
    impl SheetApi for Gone {
        async fn character_sheet(&self, _: &str) -> SheetRead {
            SheetRead::NoSession
        }
    }
    let page = Recorded::default();
    let card = Card::default();
    let summary = Summary {
        id: "p1".into(),
        ..Summary::default()
    };
    block_on(open_summary(&page, &Gone, &card, BASE, &summary));
    assert_eq!(
        page.replace.borrow().as_deref(),
        Some("/centelha/entrar/?proximo=%2Fcentelha%2Fmesas%2F")
    );
    assert!(card.opened.borrow().is_empty());
}
