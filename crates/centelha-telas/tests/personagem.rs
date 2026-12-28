//! A tela de `personagem/` com uma página e um `FichaApi` de mentira: o que cada resposta escreve, a ordem, a
//! trilha, o recado e a ficha que vai para o painel; e o salvar (F4b) com um `SaveApi` de mentira.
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
    FichaApi, FlowButton, FlowKind, FlowOutcome, NOT_FOUND_TEXT, Opened, PageCharacter, PageTable,
    PageXp, Remote, SaveApi, SheetAction, Target, TextField, XpSave, character_view,
};
use centelha_telas::personagem::{
    Editing, Page, Question, SHEET_DEBOUNCE_MS, TEXT_DEBOUNCE_MS, crumbs_html, load, review_html,
    run_action, save_sheet, save_text, save_xp, sheet_json, text_field,
};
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
    remaining: Option<String>,
    yes: bool,
    answer: Option<&'static str>,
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
    fn field(&self, campo: &str, value: &str, editable: bool) {
        let mark = if editable { " (editável)" } else { "" };
        self.note(format!("field {campo} {value}{mark}"));
    }
    fn crumbs(&self, html: &str) {
        self.note(format!("crumbs {html}"));
    }
    fn sheet(&self, json: &str, budget: Option<i64>, editable: bool, limits: Option<&Value>) {
        let mark = if editable { " (editável)" } else { "" };
        let limits = limits.map_or_else(String::new, |v| format!(" limites {v}"));
        let mark = format!("{mark}{limits}");
        match budget {
            Some(b) => self.note(format!("sheet {json} orcamento {b}{mark}")),
            None => self.note(format!("sheet {json}{mark}")),
        }
    }
    fn last_crumb(&self, label: &str) {
        self.note(format!("last_crumb {label}"));
    }
    fn saved(&self) {
        self.note("saved".to_owned());
    }
    fn xp_editor(&self, value: &str) {
        self.note(format!("xp_editor {value}"));
    }
    fn xp_status(&self, text: &str, error: bool) {
        self.note(format!("xp_status {text} {error}"));
    }
    fn buttons(&self, buttons: &[FlowButton]) {
        let labels: Vec<_> = buttons.iter().map(|b| b.label).collect();
        self.note(format!("buttons {}", labels.join(" | ")));
    }
    fn remaining_xp(&self) -> Option<String> {
        self.remaining.clone()
    }
    async fn confirm(&self, message: &str, _: &str, _: &str) -> bool {
        self.note(format!("confirm {message}"));
        self.yes
    }
    async fn ask(&self, q: &Question) -> Option<String> {
        self.note(format!("ask {}", q.label));
        self.answer.map(str::to_owned)
    }
    fn error(&self, message: &str) {
        self.note(format!("error {message}"));
    }
    fn reload(&self, ms: u32) {
        self.note(format!("reload {ms}"));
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
            "field descricao alta (editável)",
            "field historia veio do sul (editável)",
            "field background  (editável)",
            "field anotacoes nota (editável)",
        ]
    );
    assert_eq!(log[11], "hidden ficha-wrap false");
    assert_eq!(log[12], r#"sheet {"id":{"nome":"Aria"}} (editável)"#);
    assert_eq!(log[13], "buttons Enviar para aprovação");
    assert_eq!(log.len(), 14, "sem recado: {log:?}");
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
fn the_limits_reach_the_sheet_only_when_the_master_set_one() {
    let c = json!({ "id": "p1", "dono_id": ME, "mesa_id": "m1", "nome": "Aria" });
    for (limits, want) in [
        (None, "sheet null orcamento 0 (editável)"),
        (Some(Value::Null), "sheet null orcamento 0 (editável)"),
        (Some(json!({})), "sheet null orcamento 0 (editável)"),
        (
            Some(json!({ "atributo": 4 })),
            "sheet null orcamento 0 (editável) limites {\"atributo\":4}",
        ),
    ] {
        let page = FakePage::at(&[("id", "p1")]);
        let mut table = json!({ "nome": "A Torre", "mestre_id": "outro", "xp_inicial": 0 });
        if let Some(v) = limits {
            table["limites_criacao"] = v;
        }
        let api = FakeApi::new(ready(&c, Some(&table), None));
        run(load(&page, &api, BASE));
        assert!(page.has(want), "{want}: {table}");
    }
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

/// O `SaveApi` de mentira: anota cada gravação e responde com `answer` (o nome salvo vem da ficha).
struct FakeSave {
    answer: &'static str,
    calls: RefCell<Vec<String>>,
}

impl FakeSave {
    fn new(answer: &'static str) -> Self {
        Self {
            answer,
            calls: RefCell::new(Vec::new()),
        }
    }
    fn remote<T>(&self, v: T) -> Remote<T> {
        match self.answer {
            "rede" => Remote::Unreachable,
            "sessao" => Remote::NoSession,
            _ => Remote::Ready(v),
        }
    }
}

impl SaveApi for FakeSave {
    async fn save_text(&self, id: &str, field: TextField, value: &str) -> Remote<()> {
        self.calls
            .borrow_mut()
            .push(format!("texto {id} {} {value}", field.column()));
        self.remote(())
    }
    async fn save_sheet(
        &self,
        id: &str,
        sheet: &Value,
        summary: Option<&Value>,
        fallback: Option<&str>,
    ) -> Remote<String> {
        let summary = summary.map_or_else(|| "-".to_owned(), ToString::to_string);
        self.calls.borrow_mut().push(format!(
            "ficha {id} {sheet} {summary} {}",
            fallback.unwrap_or("-")
        ));
        let name = sheet["nome"]
            .as_str()
            .or(fallback)
            .unwrap_or("Personagem")
            .to_owned();
        self.remote(name)
    }
    async fn save_xp(&self, id: &str, input: &str) -> Remote<XpSave> {
        self.calls.borrow_mut().push(format!("xp {id} {input}"));
        self.remote(if self.answer == "recusa" {
            XpSave::Failed("Erro: recusado".to_owned())
        } else {
            XpSave::Saved
        })
    }
    async fn run_flow(&self, id: &str, action: SheetAction<'_>) -> Remote<FlowOutcome> {
        self.calls
            .borrow_mut()
            .push(format!("fluxo {id} {action:?}"));
        self.remote(if self.answer == "recusa" {
            FlowOutcome::Failed("Erro: recusado".to_owned())
        } else {
            FlowOutcome::Reload
        })
    }
}

fn editing() -> Editing {
    Editing {
        id: "p1".to_owned(),
        name: "Aria".to_owned(),
    }
}

#[test]
fn only_who_can_edit_gets_the_saving() {
    let draft = json!({ "id": "p1", "dono_id": ME, "nome": "Aria", "status": "rascunho" });
    let page = FakePage::at(&[("id", "p1")]);
    assert_eq!(
        run(load(&page, &FakeApi::new(ready(&draft, None, None)), BASE)).and_then(|s| s.editing()),
        Some(editing())
    );
    for status in ["enviado", "aprovado"] {
        let c = json!({ "id": "p1", "dono_id": ME, "nome": "Aria", "status": status });
        let page = FakePage::at(&[("id", "p1")]);
        assert_eq!(
            run(load(&page, &FakeApi::new(ready(&c, None, None)), BASE)).and_then(|s| s.editing()),
            None,
            "{status}"
        );
        assert!(
            page.has("field descricao ") && !page.has("field descricao  (editável)"),
            "{status}: {:?}",
            page.log()
        );
        assert!(
            page.log().iter().any(|l| l == "sheet null"),
            "{status}: {:?}",
            page.log()
        );
    }
    let other = json!({ "id": "p1", "dono_id": "outro", "nome": "Aria", "status": "rascunho" });
    let page = FakePage::at(&[("id", "p1")]);
    assert_eq!(
        run(load(&page, &FakeApi::new(ready(&other, None, None)), BASE)).and_then(|s| s.editing()),
        None
    );
}

#[test]
fn a_saved_text_says_so_and_a_lost_one_does_not() {
    assert_eq!(text_field("historia"), Some(TextField::History));
    assert_eq!(text_field("outro"), None);
    let page = FakePage::default();
    let api = FakeSave::new("ok");
    run(save_text(
        &page,
        &api,
        &editing(),
        TextField::Notes,
        "linha\n\"aspas\"",
    ));
    assert_eq!(*api.calls.borrow(), ["texto p1 anotacoes linha\n\"aspas\""]);
    assert_eq!(page.log(), ["saved"]);
    for answer in ["rede", "sessao"] {
        let page = FakePage::default();
        run(save_text(
            &page,
            &FakeSave::new(answer),
            &editing(),
            TextField::Notes,
            "x",
        ));
        assert!(page.log().is_empty(), "{answer}: {:?}", page.log());
    }
}

#[test]
fn a_saved_sheet_writes_the_name_in_the_header_and_the_last_crumb() {
    let page = FakePage::default();
    let api = FakeSave::new("ok");
    run(save_sheet(
        &page,
        &api,
        &editing(),
        r#"{"ficha":{"nome":"Kael","b":1,"a":2},"resumo":{"pv":31}}"#,
    ));
    assert_eq!(
        *api.calls.borrow(),
        [r#"ficha p1 {"nome":"Kael","b":1,"a":2} {"pv":31} Aria"#]
    );
    assert_eq!(page.log(), ["text pers-nome Kael", "last_crumb Kael"]);
    // sem resumo, o nome de reserva
    let page = FakePage::default();
    let api = FakeSave::new("ok");
    run(save_sheet(&page, &api, &editing(), r#"{"ficha":{}}"#));
    assert_eq!(*api.calls.borrow(), ["ficha p1 {} - Aria"]);
    assert_eq!(page.log(), ["text pers-nome Aria", "last_crumb Aria"]);
    // o que não é ficha não grava; a rede que cai não troca o cabeçalho
    for detail in [
        "",
        "nada",
        "[]",
        r#"{"ficha":null}"#,
        r#"{"ficha":[1]}"#,
        r#"{"resumo":{}}"#,
    ] {
        let api = FakeSave::new("ok");
        run(save_sheet(&FakePage::default(), &api, &editing(), detail));
        assert!(api.calls.borrow().is_empty(), "{detail}");
    }
    let page = FakePage::default();
    run(save_sheet(
        &page,
        &FakeSave::new("rede"),
        &editing(),
        r#"{"ficha":{"nome":"K"}}"#,
    ));
    assert!(page.log().is_empty());
}

#[test]
fn the_waits_are_the_ones_of_the_current_site() {
    // `debounce(..., 700)` dos textos e `debounce(..., 900)` do `salvarFicha` no `personagem.astro`
    assert_eq!(TEXT_DEBOUNCE_MS, 700);
    assert_eq!(SHEET_DEBOUNCE_MS, 900);
    assert_eq!(centelha_supabase::SAVED_LABEL, "Salvo");
    assert_eq!(centelha_supabase::SAVED_LABEL_MS, 1200);
}

#[test]
fn the_master_gets_the_xp_box_and_the_buttons() {
    let table = json!({ "id": "m1", "nome": "Mesa", "mestre_id": ME, "xp_inicial": 10 });
    let c = json!({ "id": "p1", "dono_id": "outro", "mesa_id": "m1", "nome": "Aria", "status": "enviado" });
    let page = FakePage::at(&[("id", "p1")]);
    let shown = run(load(
        &page,
        &FakeApi::new(ready(&c, Some(&table), Some(12))),
        BASE,
    ))
    .expect("abriu");
    assert!(shown.is_game_master && shown.can_edit);
    assert!(page.has("xp_editor 12"), "{:?}", page.log());
    assert!(
        page.has("buttons Aprovar | Devolver com recado"),
        "{:?}",
        page.log()
    );
    // os botões vêm depois do recado, como no site atual
    assert!(page.index("buttons") > page.index("sheet"));
    let mine = json!({ "id": "p1", "dono_id": ME, "nome": "Aria", "status": "rascunho" });
    let page = FakePage::at(&[("id", "p1")]);
    run(load(&page, &FakeApi::new(ready(&mine, None, None)), BASE));
    assert!(!page.has("xp_editor"), "{:?}", page.log());
    assert!(
        page.has("buttons Enviar para aprovação"),
        "{:?}",
        page.log()
    );
}

#[test]
fn saving_the_xp_says_how_it_went() {
    let page = FakePage::default();
    let api = FakeSave::new("ok");
    run(save_xp(&page, &api, BASE, "p1", " 15 "));
    assert_eq!(*api.calls.borrow(), ["xp p1  15 "]);
    assert_eq!(
        page.log(),
        ["xp_status XP salvo (recarregando…) false", "reload 700"]
    );
    let page = FakePage::default();
    run(save_xp(&page, &FakeSave::new("recusa"), BASE, "p1", "5"));
    assert_eq!(page.log(), ["xp_status Erro: recusado true"]);
    let page = FakePage::default();
    run(save_xp(&page, &FakeSave::new("rede"), BASE, "p1", "5"));
    assert_eq!(page.log(), [format!("xp_status {UNREACHABLE_TEXT} true")]);
    let page = FakePage::default();
    run(save_xp(&page, &FakeSave::new("sessao"), BASE, "p1", "5"));
    assert_eq!(
        page.log(),
        [format!(
            "replace {}",
            login_url(BASE, "/centelha/personagem?id=p1")
        )]
    );
}

#[test]
fn approving_over_budget_asks_first_and_returning_asks_for_the_note() {
    let flow = |page: &FakePage, answer: &'static str, kind| {
        let api = FakeSave::new(answer);
        run(run_action(page, &api, BASE, "p1", kind));
        api.calls.borrow().clone()
    };
    // sem o #xpRem, ou com ele vazio, conta zero: aprova sem perguntar
    for remaining in [None, Some(""), Some("0"), Some("3")] {
        let page = FakePage {
            remaining: remaining.map(str::to_owned),
            ..FakePage::default()
        };
        assert_eq!(flow(&page, "ok", FlowKind::Approve), ["fluxo p1 Approve"]);
        assert_eq!(page.log(), ["reload 0"], "{remaining:?}");
    }
    let page = FakePage {
        remaining: Some("-7 pontos".into()),
        ..FakePage::default()
    };
    assert!(flow(&page, "ok", FlowKind::Approve).is_empty());
    assert_eq!(
        page.log(),
        ["confirm Atenção: XP estourado (restam -7). Aprovar mesmo assim?"]
    );
    let page = FakePage {
        remaining: Some("-2".into()),
        yes: true,
        ..FakePage::default()
    };
    assert_eq!(flow(&page, "ok", FlowKind::Approve), ["fluxo p1 Approve"]);
    let page = FakePage::default();
    assert!(flow(&page, "ok", FlowKind::ReturnToDraft).is_empty());
    assert_eq!(page.log(), ["ask Recado para o jogador"]);
    let page = FakePage {
        answer: Some("a \"b\""),
        ..FakePage::default()
    };
    assert_eq!(
        flow(&page, "ok", FlowKind::ReturnToDraft),
        ["fluxo p1 ReturnToDraft { note: \"a \\\"b\\\"\" }"]
    );
    let page = FakePage::default();
    assert_eq!(flow(&page, "recusa", FlowKind::Submit), ["fluxo p1 Submit"]);
    assert_eq!(page.log(), ["error Erro: recusado"]);
    let page = FakePage::default();
    flow(&page, "rede", FlowKind::Reopen);
    assert_eq!(page.log(), [format!("error {UNREACHABLE_TEXT}")]);
    let page = FakePage::default();
    flow(&page, "sessao", FlowKind::CancelSubmission);
    assert!(page.has("replace "), "{:?}", page.log());
    let _ = Question {
        ..centelha_telas::personagem::RETURN_QUESTION
    };
    let _: Option<FlowButton> = None;
}
