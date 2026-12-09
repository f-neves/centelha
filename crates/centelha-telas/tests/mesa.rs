//! O cabeçalho da mesa com uma página e um `TableApi` de mentira: o que cada abertura mostra, para onde leva, e
//! o que cada botão pergunta, chama e muda (o que a paridade do `centelha-supabase` não vê: a ordem dos passos da
//! tela e o caminho sem sessão ou sem rede).
#![allow(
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
    Link, OpenTableRow, OpenedTable, Remote, TableApi, TableOpened, opened_table,
};
use centelha_telas::mesa::{
    Confirm, Header, LEAVE_CONFIRM, Page, REGENERATE_CONFIRM, crumbs_html, edit, leave, open,
    regenerate,
};
use centelha_telas::{UNREACHABLE_TEXT, login_url};
use serde_json::{Value, json};

const BASE: &str = "/centelha/";
const ID: &str = "m1";

/// Roda um futuro que não espera nada (as respostas de mentira já estão prontas).
fn run<F: Future>(f: F) -> F::Output {
    let mut f = pin!(f);
    let mut cx = Context::from_waker(Waker::noop());
    match f.as_mut().poll(&mut cx) {
        Poll::Ready(v) => v,
        Poll::Pending => panic!("o futuro esperou"),
    }
}

/// A página de mentira: anota cada pedido, na ordem, e responde os diálogos com o que o teste pôs na fila.
#[derive(Default)]
struct FakePage {
    log: RefCell<Vec<String>>,
    confirms: RefCell<VecDeque<bool>>,
    forms: RefCell<VecDeque<Option<(String, String)>>>,
}

impl FakePage {
    fn answering(confirms: &[bool], forms: Vec<Option<(&str, &str)>>) -> Self {
        Self {
            confirms: RefCell::new(confirms.iter().copied().collect()),
            forms: RefCell::new(
                forms
                    .into_iter()
                    .map(|f| f.map(|(a, b)| (a.to_owned(), b.to_owned())))
                    .collect(),
            ),
            ..Self::default()
        }
    }
    fn note(&self, s: String) {
        self.log.borrow_mut().push(s);
    }
    fn log(&self) -> Vec<String> {
        self.log.borrow().clone()
    }
}

impl Page for FakePage {
    fn failed(&self, text: &str) {
        self.note(format!("failed {text}"));
    }
    fn show(&self, table: &OpenedTable, crumbs_html: &str) {
        self.note(format!(
            "show {} {} {crumbs_html}",
            table.name,
            table.role_text()
        ));
    }
    fn set_code(&self, code: &str) {
        self.note(format!("code {code}"));
    }
    fn set_header(&self, name: &str, description: &str) {
        self.note(format!("header {name} | {description}"));
    }
    async fn confirm(&self, q: Confirm) -> bool {
        self.note(format!("confirm {}", q.title));
        self.confirms.borrow_mut().pop_front().unwrap_or(false)
    }
    async fn edit_form(&self, name: &str, description: &str) -> Option<(String, String)> {
        self.note(format!("form {name} | {description}"));
        self.forms.borrow_mut().pop_front().flatten()
    }
    async fn alert(&self, text: &str) {
        self.note(format!("alert {text}"));
    }
    async fn copy(&self, text: &str) {
        self.note(format!("copy {text}"));
    }
    fn go(&self, url: &str) {
        self.note(format!("go {url}"));
    }
    fn replace(&self, url: &str) {
        self.note(format!("replace {url}"));
    }
    fn here(&self) -> String {
        "/centelha/mesa?id=m1".into()
    }
}

/// O `TableApi` de mentira: devolve o que o teste mandou e anota cada chamada.
struct FakeApi {
    opened: TableOpened,
    code: Remote<Result<String, String>>,
    edited: Remote<Result<(), String>>,
    left: Remote<()>,
    calls: RefCell<Vec<String>>,
}

impl FakeApi {
    fn opening(opened: TableOpened) -> Self {
        Self {
            opened,
            code: Remote::Ready(Ok("NOVO42".into())),
            edited: Remote::Ready(Ok(())),
            left: Remote::Ready(()),
            calls: RefCell::default(),
        }
    }
    fn calls(&self) -> Vec<String> {
        self.calls.borrow().clone()
    }
}

impl TableApi for FakeApi {
    async fn open_table(&self, table_id: Option<&str>, tab: &str) -> TableOpened {
        self.calls
            .borrow_mut()
            .push(format!("open {table_id:?} {tab}"));
        self.opened.clone()
    }
    async fn regenerate_code(&self, table_id: &str) -> Remote<Result<String, String>> {
        self.calls.borrow_mut().push(format!("code {table_id}"));
        self.code.clone()
    }
    async fn edit_table(
        &self,
        table_id: &str,
        name: &Value,
        description: &str,
    ) -> Remote<Result<(), String>> {
        self.calls
            .borrow_mut()
            .push(format!("edit {table_id} {name} {description}"));
        self.edited.clone()
    }
    async fn leave_table(&self, table_id: &str) -> Remote<()> {
        self.calls.borrow_mut().push(format!("leave {table_id}"));
        self.left.clone()
    }
    async fn names(&self, _ids: &[String]) -> Remote<HashMap<String, String>> {
        Remote::Ready(HashMap::new())
    }
}

fn table(master: bool, tab: &str) -> OpenedTable {
    let row: OpenTableRow = serde_json::from_value(json!({
        "nome": "Mesa do Norte", "descricao": "Montanhas", "mestre_id": "x", "codigo_convite": "ABC123",
    }))
    .expect("linha");
    opened_table(ID, "u1", &row, master, tab)
}

fn header(master: bool) -> RefCell<Header> {
    let t = table(master, "grupo");
    let code = if master {
        t.invite_code.clone()
    } else {
        String::new()
    };
    RefCell::new(Header { table: t, code })
}

#[test]
fn opening_shows_the_header_or_goes_away() {
    // o mestre no Escudo: o cabeçalho e o código
    let page = FakePage::default();
    let api = FakeApi::opening(TableOpened::Ready(Box::new(table(true, "escudo"))));
    let h = run(open(&page, &api, BASE, Some(ID), "escudo")).expect("abriu");
    assert_eq!(h.code, "ABC123");
    assert_eq!(api.calls(), ["open Some(\"m1\") escudo"]);
    assert_eq!(
        page.log(),
        [format!(
            "show Mesa do Norte Mestre {}",
            "<a href=\"/centelha/\">Início</a><span class=\"crumb-sep\">›</span><a href=\"/centelha/mesas\">Mesas / Fichas</a><span class=\"crumb-sep\">›</span><span aria-current=\"page\">Mesa do Norte</span>"
        )]
    );

    // o jogador não guarda código
    let page = FakePage::default();
    let api = FakeApi::opening(TableOpened::Ready(Box::new(table(false, "grupo"))));
    assert_eq!(
        run(open(&page, &api, BASE, Some(ID), "grupo"))
            .expect("abriu")
            .code,
        ""
    );

    // o jogador no Escudo vai para o Grupo, sem desenhar
    let page = FakePage::default();
    let api = FakeApi::opening(TableOpened::PlayerTab(Link {
        page: "mesa/grupo",
        id: Some(ID.into()),
    }));
    assert!(run(open(&page, &api, BASE, Some(ID), "escudo")).is_none());
    assert_eq!(page.log(), ["replace /centelha/mesa/grupo?id=m1"]);

    // o erro, a falta de sessão e a falta de rede
    for (opened, want) in [
        (
            TableOpened::Failed("Erro: x".into()),
            "failed Erro: x".to_owned(),
        ),
        (
            TableOpened::NoSession,
            format!("replace {}", login_url(BASE, "/centelha/mesa?id=m1")),
        ),
        (
            TableOpened::Unreachable,
            format!("failed {UNREACHABLE_TEXT}"),
        ),
    ] {
        let page = FakePage::default();
        let api = FakeApi::opening(opened);
        assert!(run(open(&page, &api, BASE, None, "grupo")).is_none());
        assert_eq!(page.log(), [want]);
    }
}

#[test]
fn the_new_code_asks_first_and_shows_what_came() {
    // não confirmou: nada é chamado
    let page = FakePage::answering(&[false], vec![]);
    let api = FakeApi::opening(TableOpened::NoSession);
    let h = header(true);
    run(regenerate(&page, &api, BASE, &h));
    assert_eq!(
        page.log(),
        [format!("confirm {}", REGENERATE_CONFIRM.title)]
    );
    assert!(api.calls().is_empty());

    // confirmou: o código novo fica no cabeçalho e no que o copiar copia
    let page = FakePage::answering(&[true], vec![]);
    run(regenerate(&page, &api, BASE, &h));
    assert_eq!(api.calls(), ["code m1"]);
    assert_eq!(page.log()[1], "code NOVO42");
    assert_eq!(h.borrow().code, "NOVO42");

    // o erro vai num diálogo; sem rede, o aviso de conexão; sem sessão, a entrada
    for (r, want) in [
        (
            Remote::Ready(Err("Erro: nao permitido".into())),
            "alert Erro: nao permitido".to_owned(),
        ),
        (Remote::Unreachable, format!("alert {UNREACHABLE_TEXT}")),
        (
            Remote::NoSession,
            format!("replace {}", login_url(BASE, "/centelha/mesa?id=m1")),
        ),
    ] {
        let page = FakePage::answering(&[true], vec![]);
        let mut api = FakeApi::opening(TableOpened::NoSession);
        api.code = r;
        let h = header(true);
        run(regenerate(&page, &api, BASE, &h));
        assert_eq!(page.log()[1], want);
        assert_eq!(h.borrow().code, "ABC123");
    }
}

#[test]
fn editing_sends_the_typed_name_or_keeps_the_old_one() {
    // fechou o formulário
    let page = FakePage::answering(&[], vec![None]);
    let api = FakeApi::opening(TableOpened::NoSession);
    let h = header(true);
    run(edit(&page, &api, BASE, &h));
    assert_eq!(page.log(), ["form Mesa do Norte | Montanhas"]);
    assert!(api.calls().is_empty());

    // o nome sem as bordas
    let page = FakePage::answering(&[], vec![Some(("  Mesa do Sul ", "Nova"))]);
    run(edit(&page, &api, BASE, &h));
    assert_eq!(api.calls(), ["edit m1 \"Mesa do Sul\" Nova"]);
    assert_eq!(page.log()[1], "header Mesa do Sul | Nova");

    // o nome em branco fica o de antes (o que a mesa tinha agora)
    let page = FakePage::answering(&[], vec![Some(("   ", ""))]);
    run(edit(&page, &api, BASE, &h));
    assert_eq!(api.calls()[1], "edit m1 \"Mesa do Sul\" ");
    assert_eq!(page.log()[1], "header Mesa do Sul | ");

    // recusado: o cabeçalho não muda
    let page = FakePage::answering(&[], vec![Some(("Outra", "d"))]);
    let mut api = FakeApi::opening(TableOpened::NoSession);
    api.edited = Remote::Ready(Err("Erro: x".into()));
    let h = header(true);
    run(edit(&page, &api, BASE, &h));
    assert_eq!(page.log()[1], "alert Erro: x");
    assert_eq!(h.borrow().table.name, "Mesa do Norte");
}

#[test]
fn leaving_asks_and_goes_to_the_list() {
    let page = FakePage::answering(&[false], vec![]);
    let api = FakeApi::opening(TableOpened::NoSession);
    let h = header(false);
    run(leave(&page, &api, BASE, &h));
    assert_eq!(page.log(), [format!("confirm {}", LEAVE_CONFIRM.title)]);
    const { assert!(LEAVE_CONFIRM.danger) };
    assert!(api.calls().is_empty());

    let page = FakePage::answering(&[true], vec![]);
    run(leave(&page, &api, BASE, &h));
    assert_eq!(api.calls(), ["leave m1"]);
    assert_eq!(page.log()[1], "go /centelha/mesas");

    let page = FakePage::answering(&[true], vec![]);
    let mut api = FakeApi::opening(TableOpened::NoSession);
    api.left = Remote::Unreachable;
    run(leave(&page, &api, BASE, &h));
    assert_eq!(page.log()[1], format!("alert {UNREACHABLE_TEXT}"));
}

#[test]
fn the_trail_escapes_and_the_last_step_has_no_link() {
    let t = table(true, "combate");
    let html = crumbs_html(&t.crumbs, BASE);
    assert!(html.ends_with("<span aria-current=\"page\">Combate</span>"));
    assert!(html.contains("<a href=\"/centelha/mesa?id=m1\">Mesa do Norte</a>"));
    let row: OpenTableRow =
        serde_json::from_value(json!({"nome": "<b>&\"x\"</b>", "mestre_id": "x"})).expect("linha");
    let t = opened_table("a&b", "u1", &row, false, "criaturas");
    let html = crumbs_html(&t.crumbs, BASE);
    assert!(html.contains(
        "<a href=\"/centelha/mesa/grupo?id=a&amp;b\">&lt;b&gt;&amp;&quot;x&quot;&lt;/b&gt;</a>"
    ));
}
