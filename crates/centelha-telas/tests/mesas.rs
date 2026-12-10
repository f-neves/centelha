//! A tela de `mesas/` com uma página e um `MesasApi` de mentira: o que cada resposta desenha, para onde cada
//! ação leva e o que acontece sem sessão ou sem rede.
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "arquivo de teste: a falha do teste é o aviso"
)]

use std::cell::RefCell;
use std::future::Future;
use std::pin::pin;
use std::task::{Context, Poll, Waker};

use centelha_supabase::{
    ActionResult, CharacterCard, Lists, Loaded, MesasApi, NO_NAME_TEXT, STANDALONE_TEXT, TableCard,
    TableRole,
};
use centelha_telas::mesas::{
    Action, Page, Tab, characters_html, create_table, join_table, load, new_character, tab_key,
    tables_html,
};
use centelha_telas::{UNREACHABLE_TEXT, encode_component, login_url};

const BASE: &str = "/centelha/";

/// Roda um futuro que não espera nada (as respostas de mentira já estão prontas).
fn run<F: Future>(f: F) -> F::Output {
    let mut f = pin!(f);
    let mut cx = Context::from_waker(Waker::noop());
    match f.as_mut().poll(&mut cx) {
        Poll::Ready(v) => v,
        Poll::Pending => panic!("o futuro esperou"),
    }
}

/// A página de mentira: anota cada pedido, na ordem.
#[derive(Default)]
struct FakePage {
    log: RefCell<Vec<String>>,
    stored: Option<String>,
}

impl FakePage {
    fn with_tab(tab: &str) -> Self {
        Self {
            stored: Some(tab.to_owned()),
            ..Self::default()
        }
    }
    fn note(&self, s: String) {
        self.log.borrow_mut().push(s);
    }
    fn log(&self) -> Vec<String> {
        self.log.borrow().clone()
    }
    fn has(&self, prefix: &str) -> bool {
        self.log.borrow().iter().any(|l| l.starts_with(prefix))
    }
}

impl Page for FakePage {
    fn show_content(&self) {
        self.note("show_content".into());
    }
    fn loading_failed(&self, text: &str) {
        self.note(format!("loading_failed {text}"));
    }
    fn set_characters(&self, html: &str) {
        self.note(format!("characters {html}"));
    }
    fn set_tables(&self, html: &str, any: bool) {
        self.note(format!("tables {any} {html}"));
    }
    fn set_count(&self, tab: Tab, text: &str) {
        self.note(format!("count {tab:?} {text}"));
    }
    fn say(&self, text: &str, error: bool) {
        self.note(format!("say {error} {text}"));
    }
    fn set_busy(&self, action: Action, busy: bool) {
        self.note(format!("busy {action:?} {busy}"));
    }
    fn show_tab(&self, tab: Tab) {
        self.note(format!("show_tab {tab:?}"));
    }
    fn focus_tab(&self, tab: Tab) {
        self.note(format!("focus_tab {tab:?}"));
    }
    fn stored_tab(&self) -> Option<String> {
        self.stored.clone()
    }
    fn store_tab(&self, key: &str) {
        self.note(format!("store_tab {key}"));
    }
    fn go(&self, url: &str) {
        self.note(format!("go {url}"));
    }
    fn replace(&self, url: &str) {
        self.note(format!("replace {url}"));
    }
    fn here(&self) -> String {
        "/centelha/mesas".into()
    }
    fn summary_busy(&self, id: &str, busy: bool) {
        self.note(format!("summary_busy {id} {busy}"));
    }
}

/// O `MesasApi` de mentira: devolve o que o teste mandou e anota o que recebeu.
struct FakeApi {
    loaded: RefCell<Option<Loaded>>,
    result: RefCell<Option<ActionResult>>,
    calls: RefCell<Vec<String>>,
}

impl FakeApi {
    fn loading(loaded: Loaded) -> Self {
        Self {
            loaded: RefCell::new(Some(loaded)),
            result: RefCell::new(None),
            calls: RefCell::default(),
        }
    }
    fn acting(result: ActionResult) -> Self {
        Self {
            loaded: RefCell::new(None),
            result: RefCell::new(Some(result)),
            calls: RefCell::default(),
        }
    }
    fn take_result(&self) -> ActionResult {
        self.result.borrow_mut().take().expect("uma resposta só")
    }
}

impl MesasApi for FakeApi {
    async fn load(&self) -> Loaded {
        self.loaded.borrow_mut().take().expect("uma leitura só")
    }
    async fn create_character(&self) -> ActionResult {
        self.calls.borrow_mut().push("create_character".into());
        self.take_result()
    }
    async fn create_table(&self, name: &str, description: &str) -> ActionResult {
        self.calls
            .borrow_mut()
            .push(format!("create_table [{name}] [{description}]"));
        self.take_result()
    }
    async fn join_table(&self, code: &str) -> ActionResult {
        self.calls.borrow_mut().push(format!("join_table [{code}]"));
        self.take_result()
    }
}

fn character(id: &str, name: &str) -> CharacterCard {
    CharacterCard {
        id: id.into(),
        name: name.into(),
        concept: None,
        place: STANDALONE_TEXT.into(),
        portrait: None,
        portrait_style: String::new(),
        portrait_pos: None,
        table_name: None,
    }
}

fn table(id: &str, role: TableRole) -> TableCard {
    TableCard {
        id: id.into(),
        name: format!("Mesa {id}"),
        description: None,
        role,
        invite_code: (role == TableRole::GameMaster).then(|| "ABC123".into()),
    }
}

fn ready(
    characters: Result<Vec<CharacterCard>, String>,
    tables: Result<Vec<TableCard>, String>,
) -> Loaded {
    Loaded::Ready(Lists { characters, tables })
}

// ------------------------------------------------------------ abrir

#[test]
fn ready_shows_the_content_with_counts_and_both_lists() {
    let page = FakePage::default();
    let api = FakeApi::loading(ready(
        Ok(vec![character("p1", "Ayla"), character("p2", NO_NAME_TEXT)]),
        Ok(vec![table("m1", TableRole::GameMaster)]),
    ));
    assert!(run(load(&page, &api, BASE)));
    let log = page.log();
    assert_eq!(log[0], "show_content");
    assert_eq!(log[1], "show_tab Characters", "a aba padrão é a das fichas");
    assert_eq!(log[2], "store_tab pers");
    assert!(page.has("count Characters 2"));
    assert!(page.has("count Tables 1"));
    assert!(page.has("tables true <div class=\"mesa-grid\">"));
    assert!(page.has("characters <div class=\"pers-grid\">"));
}

#[test]
fn the_stored_tab_comes_back() {
    let page = FakePage::with_tab("mesas");
    let api = FakeApi::loading(ready(Ok(vec![]), Ok(vec![])));
    assert!(run(load(&page, &api, BASE)));
    assert!(page.has("show_tab Tables"));
    // um valor estranho guardado cai nas fichas
    let page = FakePage::with_tab("x");
    let api = FakeApi::loading(ready(Ok(vec![]), Ok(vec![])));
    run(load(&page, &api, BASE));
    assert!(page.has("show_tab Characters"));
}

#[test]
fn empty_lists_show_the_empty_texts_and_no_count() {
    let page = FakePage::default();
    let api = FakeApi::loading(ready(Ok(vec![]), Ok(vec![])));
    run(load(&page, &api, BASE));
    assert!(page.log().contains(&"count Characters ".to_string()));
    assert!(page.log().contains(&"count Tables ".to_string()));
    assert!(page.has(
        "characters <p class=\"muted\">Nenhum personagem ainda. Crie um em <strong>Novo Personagem</strong>, ou monte a ficha em Ferramentas › Ficha de Personagem e use <strong>Salvar ficha</strong>.</p>"
    ));
    assert!(page.has(
        "tables false <p class=\"muted\">Você ainda não está em nenhuma mesa. Crie uma ou entre com um código abaixo.</p>"
    ));
}

#[test]
fn a_failed_list_shows_its_error_and_keeps_the_other() {
    let page = FakePage::default();
    let api = FakeApi::loading(ready(
        Err("Erro ao carregar personagens: <falhou>".into()),
        Ok(vec![table("m1", TableRole::Player)]),
    ));
    assert!(run(load(&page, &api, BASE)));
    assert!(
        page.has("characters <p class=\"erro\">Erro ao carregar personagens: &lt;falhou&gt;</p>")
    );
    assert!(!page.has("count Characters"), "sem leitura, sem número");
    assert!(page.has("count Tables 1"));
}

#[test]
fn without_a_session_it_goes_to_the_login_and_comes_back() {
    let page = FakePage::default();
    let api = FakeApi::loading(Loaded::NoSession);
    assert!(!run(load(&page, &api, BASE)));
    assert_eq!(
        page.log(),
        ["replace /centelha/entrar/?proximo=%2Fcentelha%2Fmesas"]
    );
}

#[test]
fn without_the_network_it_says_so_instead_of_loading_forever() {
    let page = FakePage::default();
    let api = FakeApi::loading(Loaded::Unreachable);
    assert!(!run(load(&page, &api, BASE)));
    assert_eq!(page.log(), [format!("loading_failed {UNREACHABLE_TEXT}")]);
}

// ------------------------------------------------------------ as ações

#[test]
fn a_new_character_opens_its_sheet_with_the_button_off() {
    let page = FakePage::default();
    let api = FakeApi::acting(ActionResult::Done {
        page: "personagem",
        id: "p9".into(),
    });
    run(new_character(&page, &api, BASE));
    assert_eq!(
        page.log(),
        [
            "busy NewCharacter true",
            "say false Criando personagem…",
            "go /centelha/personagem?id=p9",
        ]
    );
}

#[test]
fn a_failed_action_says_why_and_turns_the_button_back_on() {
    let page = FakePage::default();
    let api = FakeApi::acting(ActionResult::Failed(
        "Não deu para criar: nome vazio".into(),
    ));
    run(create_table(&page, &api, BASE, " Mesa ", ""));
    assert_eq!(
        api.calls.borrow().as_slice(),
        ["create_table [ Mesa ] []"],
        "o texto vai como foi escrito"
    );
    assert_eq!(
        page.log(),
        [
            "busy CreateTable true",
            "say false Criando…",
            "say true Não deu para criar: nome vazio",
            "busy CreateTable false",
        ]
    );
}

#[test]
fn joining_goes_to_the_table() {
    let page = FakePage::default();
    let api = FakeApi::acting(ActionResult::Done {
        page: "mesa",
        id: "m7".into(),
    });
    run(join_table(&page, &api, BASE, "abc123"));
    assert_eq!(api.calls.borrow().as_slice(), ["join_table [abc123]"]);
    assert!(page.has("say false Entrando…"));
    assert!(page.has("go /centelha/mesa?id=m7"));
}

#[test]
fn an_action_without_session_or_network() {
    let page = FakePage::default();
    let api = FakeApi::acting(ActionResult::NoSession);
    run(join_table(&page, &api, BASE, "x"));
    assert!(page.has("replace /centelha/entrar/?proximo=%2Fcentelha%2Fmesas"));
    let page = FakePage::default();
    let api = FakeApi::acting(ActionResult::Unreachable);
    run(new_character(&page, &api, BASE));
    assert!(page.has(&format!("say true {UNREACHABLE_TEXT}")));
    assert_eq!(
        page.log().last().map(String::as_str),
        Some("busy NewCharacter false")
    );
}

// ------------------------------------------------------------ as abas e o desenho

#[test]
fn the_arrow_keys_move_between_the_tabs() {
    let page = FakePage::default();
    assert!(tab_key(&page, Tab::Characters, "ArrowRight"));
    assert_eq!(
        page.log(),
        ["show_tab Tables", "store_tab mesas", "focus_tab Tables"]
    );
    let page = FakePage::default();
    assert!(tab_key(&page, Tab::Tables, "Home"));
    assert!(page.has("show_tab Characters"));
    let page = FakePage::default();
    assert!(!tab_key(&page, Tab::Tables, "a"));
    assert!(page.log().is_empty());
}

#[test]
fn a_character_card_escapes_and_links_to_the_sheet() {
    let mut c = character("p1", "Ay<la> & \"Eu\"");
    c.concept = Some("Bardo".into());
    c.place = "Mesa de <Sexta>".into();
    c.portrait = Some("https://x.supabase.co/s/a.webp?token=1&b=2".into());
    c.portrait_style =
        "object-position:30% 40%;transform-origin:30% 40%;transform:scale(1.2)".into();
    c.table_name = Some("Mesa de <Sexta>".into());
    c.portrait_pos = Some(serde_json::json!({"x": 30, "y": "4\"0"}));
    let html = characters_html(&Ok(vec![c]), BASE);
    assert_eq!(
        html,
        "<div class=\"pers-grid\"><article class=\"pers-card\"><a class=\"pc-alvo\" href=\"/centelha/personagem?id=p1\"><span class=\"retrato-frame pc-frame\"><img src=\"https://x.supabase.co/s/a.webp?token=1&amp;b=2\" alt=\"\" style=\"object-position:30% 40%;transform-origin:30% 40%;transform:scale(1.2)\" loading=\"lazy\" /></span><span class=\"pc-nome cinzel\">Ay&lt;la&gt; &amp; &quot;Eu&quot;</span><span class=\"pc-conceito\">Bardo</span><span class=\"pc-onde\">Mesa de &lt;Sexta&gt;</span></a><span class=\"pc-acoes\"><a class=\"pc-b\" href=\"/centelha/personagem?id=p1\">Ver ficha completa</a><button class=\"pc-b pc-resumo\" type=\"button\" data-resumo=\"p1\" data-nome=\"Ay&lt;la&gt; &amp; &quot;Eu&quot;\" data-mesa=\"Mesa de &lt;Sexta&gt;\" data-img=\"https://x.supabase.co/s/a.webp?token=1&amp;b=2\" data-pos=\"{&quot;x&quot;:30,&quot;y&quot;:&quot;4\\&quot;0&quot;}\">Ver ficha resumida</button></span></article></div>"
    );
    let plain = characters_html(&Ok(vec![character("p2", "B")]), BASE);
    assert!(plain.contains("<span class=\"pc-vazio\" aria-hidden=\"true\">◈</span>"));
    assert!(!plain.contains("pc-conceito"));
    // sem mesa, sem retrato e sem enquadramento: os três vazios, como o site atual
    assert!(
        plain.contains("data-mesa=\"\" data-img=\"\" data-pos=\"{}\""),
        "{plain}"
    );
}

#[test]
fn a_table_card_shows_the_code_only_to_the_game_master() {
    let mut master = table("m1", TableRole::GameMaster);
    master.description = Some("Às sextas".into());
    let html = tables_html(&Ok(vec![master, table("m2", TableRole::Player)]), BASE);
    assert_eq!(
        html,
        "<div class=\"mesa-grid\"><a class=\"mesa-card\" href=\"/centelha/mesa?id=m1\"><span class=\"papel p-mestre\">Mestre</span><span class=\"mesa-nome cinzel\">Mesa m1</span><span class=\"mesa-desc\">Às sextas</span><span class=\"mesa-cod\">Convite: <code>ABC123</code></span></a><a class=\"mesa-card\" href=\"/centelha/mesa/grupo?id=m2\"><span class=\"papel p-jogador\">Jogador</span><span class=\"mesa-nome cinzel\">Mesa m2</span></a></div>"
    );
}

#[test]
fn the_login_address_encodes_like_the_browser() {
    assert_eq!(
        encode_component("/a b/ç?x=1&y"),
        "%2Fa%20b%2F%C3%A7%3Fx%3D1%26y"
    );
    assert_eq!(encode_component("-_.!~*'()"), "-_.!~*'()");
    assert_eq!(
        login_url("/", "/mesas?a=1"),
        "/entrar/?proximo=%2Fmesas%3Fa%3D1"
    );
}
