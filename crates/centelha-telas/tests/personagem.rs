//! A tela de `personagem/` com uma página e um `FichaApi` de mentira: o que cada resposta escreve, a ordem, a
//! trilha, o recado e a ficha que vai para o painel.
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "arquivo de teste: a falha do teste é o aviso"
)]

use std::cell::RefCell;
use std::collections::HashMap;
use std::future::Future;
use std::pin::pin;
use std::task::{Context, Poll, Waker};

use centelha_supabase::{
    FichaApi, NOT_FOUND_TEXT, Opened, PageCharacter, PageTable, PageXp, Target, character_view,
};
use centelha_telas::personagem::{Page, crumbs_html, load, review_html, sheet_json};
use centelha_telas::{UNREACHABLE_TEXT, login_url};
use serde_json::{Value, json};

const BASE: &str = "/centelha/";
const ME: &str = "u1";

fn run<F: Future>(f: F) -> F::Output {
    let mut f = pin!(f);
    let mut cx = Context::from_waker(Waker::noop());
    match f.as_mut().poll(&mut cx) {
        Poll::Ready(v) => v,
        Poll::Pending => panic!("o futuro esperou"),
    }
}

#[derive(Default)]
struct FakePage {
    query: HashMap<&'static str, &'static str>,
    log: RefCell<Vec<String>>,
}

impl FakePage {
    fn at(query: &[(&'static str, &'static str)]) -> Self {
        Self {
            query: query.iter().copied().collect(),
            ..Self::default()
        }
    }
    fn note(&self, s: String) {
        self.log.borrow_mut().push(s);
    }
    fn log(&self) -> Vec<String> {
        self.log.borrow().clone()
    }
    fn index(&self, prefix: &str) -> usize {
        self.log
            .borrow()
            .iter()
            .position(|l| l.starts_with(prefix))
            .unwrap_or_else(|| panic!("faltou {prefix}: {:?}", self.log()))
    }
    fn has(&self, prefix: &str) -> bool {
        self.log.borrow().iter().any(|l| l.starts_with(prefix))
    }
}

impl Page for FakePage {
    fn query(&self, key: &str) -> Option<String> {
        self.query.get(key).map(|v| (*v).to_owned())
    }
    fn text(&self, id: &str, text: &str) {
        self.note(format!("text {id} {text}"));
    }
    fn html(&self, id: &str, html: &str) {
        self.note(format!("html {id} {html}"));
    }
    fn hidden(&self, id: &str, hidden: bool) {
        self.note(format!("hidden {id} {hidden}"));
    }
    fn link(&self, id: &str, href: &str, text: &str) {
        self.note(format!("link {id} {href} {text}"));
    }
    fn field(&self, campo: &str, value: &str) {
        self.note(format!("field {campo} {value}"));
    }
    fn crumbs(&self, html: &str) {
        self.note(format!("crumbs {html}"));
    }
    fn sheet(&self, json: &str, budget: Option<i64>) {
        match budget {
            Some(b) => self.note(format!("sheet {json} orcamento {b}")),
            None => self.note(format!("sheet {json}")),
        }
    }
    fn replace(&self, url: &str) {
        self.note(format!("replace {url}"));
    }
    fn here(&self) -> String {
        "/centelha/personagem?id=p1".to_owned()
    }
}

/// O `FichaApi` de mentira: anota o alvo e devolve a resposta pronta.
struct FakeApi {
    answer: RefCell<Option<Opened>>,
    asked: RefCell<Option<Target>>,
}

impl FakeApi {
    fn new(answer: Opened) -> Self {
        Self {
            answer: RefCell::new(Some(answer)),
            asked: RefCell::new(None),
        }
    }
}

impl FichaApi for FakeApi {
    fn open(&self, target: &Target) -> impl Future<Output = Opened> {
        *self.asked.borrow_mut() = Some(target.clone());
        let a = self.answer.borrow_mut().take().expect("uma resposta só");
        async move { a }
    }
}

fn character(v: &Value) -> PageCharacter {
    serde_json::from_value(v.clone()).expect("personagem")
}

fn ready(c: &Value, table: Option<&Value>, xp: Option<i64>) -> Opened {
    let table: Option<PageTable> = table.map(|t| serde_json::from_value(t.clone()).expect("mesa"));
    let xp = xp.map(|x| serde_json::from_value::<PageXp>(json!({ "xp": x })).expect("xp"));
    Opened::Ready(Box::new(character_view(
        ME,
        &character(c),
        table.as_ref(),
        xp.as_ref(),
    )))
}

#[test]
fn the_address_picks_what_to_open() {
    for (query, want) in [
        (vec![("id", "p1")], Target::Existing("p1".into())),
        (
            vec![("novo", "1"), ("mesa", "m1")],
            Target::New {
                table_id: Some("m1".into()),
            },
        ),
        (vec![], Target::Missing),
    ] {
        let page = FakePage::at(&query);
        let api = FakeApi::new(Opened::Failed("x".into()));
        run(load(&page, &api, BASE));
        assert_eq!(api.asked.borrow().clone(), Some(want));
    }
}

#[test]
fn a_new_character_goes_to_its_page() {
    let page = FakePage::at(&[("novo", "1")]);
    run(load(
        &page,
        &FakeApi::new(Opened::Created { id: "n9".into() }),
        BASE,
    ));
    assert_eq!(page.log(), ["replace /centelha/personagem?id=n9"]);
}

#[test]
fn failures_show_the_error_box() {
    let page = FakePage::at(&[("id", "p1")]);
    run(load(
        &page,
        &FakeApi::new(Opened::Failed(NOT_FOUND_TEXT.into())),
        BASE,
    ));
    assert_eq!(
        page.log(),
        [
            "hidden carregando true",
            "hidden erro false",
            &format!("text erro {NOT_FOUND_TEXT}"),
        ]
    );
    let page = FakePage::at(&[("id", "p1")]);
    run(load(&page, &FakeApi::new(Opened::Unreachable), BASE));
    assert!(page.has(&format!("text erro {UNREACHABLE_TEXT}")));
}

#[test]
fn without_a_session_the_page_asks_to_log_in() {
    let page = FakePage::at(&[("id", "p1")]);
    run(load(&page, &FakeApi::new(Opened::NoSession), BASE));
    assert_eq!(
        page.log(),
        [format!(
            "replace {}",
            login_url(BASE, "/centelha/personagem?id=p1")
        )]
    );
}

#[test]
fn a_standalone_character_is_written_in_the_page_order() {
    let page = FakePage::at(&[("id", "p1")]);
    let c = json!({
        "id": "p1", "dono_id": ME, "nome": "Aria", "status": "rascunho",
        "ficha": { "id": { "nome": "Aria" } },
        "descricao": "alta", "historia": "veio do sul", "background": null, "anotacoes": "nota",
    });
    run(load(&page, &FakeApi::new(ready(&c, None, None)), BASE));
    let log = page.log();
    assert_eq!(log[0], "hidden carregando true");
    assert_eq!(log[1], "hidden pg false");
    assert_eq!(log[2], "link link-mesa /centelha/mesas ‹ mesas / fichas");
    assert_eq!(log[3], "text pers-nome Aria");
    assert_eq!(log[4], "text pers-mesa Sem mesa (personagem avulso)");
    assert!(log[5].starts_with("crumbs "));
    assert_eq!(log[6], "text xp-nota ");
    assert_eq!(
        &log[7..11],
        [
            "field descricao alta",
            "field historia veio do sul",
            "field background ",
            "field anotacoes nota",
        ]
    );
    assert_eq!(log[11], "hidden ficha-wrap false");
    assert_eq!(log[12], r#"sheet {"id":{"nome":"Aria"}}"#);
    assert_eq!(log.len(), 13, "sem recado: {log:?}");
}

#[test]
fn a_table_character_has_the_table_line_the_xp_and_the_review_note() {
    let page = FakePage::at(&[("id", "p1")]);
    let c = json!({
        "id": "p1", "dono_id": ME, "mesa_id": "m1", "nome": "Aria", "status": "rascunho",
        "ficha": {}, "revisao_nota": "Baixe a <Força>",
    });
    let table = json!({ "nome": "A Torre", "mestre_id": "outro", "xp_inicial": 1500 });
    run(load(
        &page,
        &FakeApi::new(ready(&c, Some(&table), Some(1800))),
        BASE,
    ));
    assert!(page.has("link link-mesa /centelha/mesa/grupo?id=m1 ‹ voltar à mesa"));
    assert!(page.has("text pers-mesa Mesa: A Torre"));
    assert!(page.has("text xp-nota XP definido pelo mestre: 1800"));
    // a ficha vazia vai como `null`: o painel abre em branco; o XP do mestre vai junto (`budgetValor`)
    assert!(page.has("sheet null orcamento 1800"));
    // o recado vem depois da ficha, escapado
    assert!(page.index("html revisao-box") > page.index("sheet "));
    assert!(page.has(&format!(
        "html revisao-box {}",
        review_html("Baixe a <Força>")
    )));
    assert!(
        page.has("html revisao-box <strong>O mestre pediu ajustes:</strong> Baixe a &lt;Força&gt;")
    );
}

#[test]
fn the_crumbs_follow_define_crumbs() {
    let page = FakePage::at(&[("id", "p1")]);
    let c = json!({ "id": "p1", "dono_id": ME, "mesa_id": "m1", "nome": "A<b>" });
    let table = json!({ "nome": "Mesa \"1\"", "mestre_id": ME });
    run(load(
        &page,
        &FakeApi::new(ready(&c, Some(&table), None)),
        BASE,
    ));
    assert!(page.has(
        "crumbs <a href=\"/centelha/\">Início</a><span class=\"crumb-sep\">›</span>\
         <a href=\"/centelha/mesas\">Mesas / Fichas</a><span class=\"crumb-sep\">›</span>\
         <a href=\"/centelha/mesa?id=m1\">Mesa &quot;1&quot;</a><span class=\"crumb-sep\">›</span>\
         <span aria-current=\"page\">A&lt;b&gt;</span>"
    ));
    // o mestre volta para a página da mesa
    assert!(page.has("link link-mesa /centelha/mesa?id=m1"));
}

#[test]
fn a_crumb_without_text_drops_out() {
    use centelha_supabase::{Crumb, Link};
    let html = crumbs_html(
        BASE,
        &[
            Crumb {
                label: String::new(),
                link: Some(Link {
                    page: "mesa",
                    id: Some("m".into()),
                }),
            },
            Crumb {
                label: "Fim".into(),
                link: None,
            },
        ],
    );
    assert_eq!(
        html,
        "<a href=\"/centelha/\">Início</a><span class=\"crumb-sep\">›</span><span aria-current=\"page\">Fim</span>"
    );
}

#[test]
fn a_missing_table_keeps_the_page_crumbs() {
    let page = FakePage::at(&[("id", "p1")]);
    let c = json!({ "id": "p1", "dono_id": ME, "mesa_id": "m1" });
    run(load(&page, &FakeApi::new(ready(&c, None, None)), BASE));
    assert!(!page.has("crumbs"));
    assert!(page.has("text pers-mesa "));
    assert!(page.has("text pers-nome Personagem"));
}

#[test]
fn a_name_with_a_closing_script_tag_stays_text_in_the_json() {
    let c = json!({ "id": "p1", "dono_id": ME, "ficha": { "id": { "nome": "</script><b>x" } } });
    let Opened::Ready(view) = ready(&c, None, None) else {
        panic!("pronta");
    };
    let text = sheet_json(&view);
    // o JSON vai pelo `textContent`, e volta igual
    let back: Value = serde_json::from_str(&text).expect("json");
    assert_eq!(back["id"]["nome"], "</script><b>x");
}

#[test]
fn a_table_character_without_its_own_xp_takes_the_table_start() {
    // sem a linha de XP do personagem vale o XP inicial da mesa, e sem esse vale 0 (o `budgetValor` da página)
    for (start, want, note) in [
        (
            json!(1500),
            "sheet null orcamento 1500",
            "text xp-nota XP inicial da mesa: 1500",
        ),
        (
            json!(null),
            "sheet null orcamento 0",
            "text xp-nota Aguardando o mestre definir seu XP.",
        ),
    ] {
        let page = FakePage::at(&[("id", "p1")]);
        let c = json!({ "id": "p1", "dono_id": ME, "mesa_id": "m1", "nome": "Aria" });
        let table = json!({ "nome": "A Torre", "mestre_id": "outro", "xp_inicial": start });
        run(load(
            &page,
            &FakeApi::new(ready(&c, Some(&table), None)),
            BASE,
        ));
        assert!(page.has(want), "{want}: {:?}", page.log());
        assert!(page.has(note), "{note}: {:?}", page.log());
    }
}
