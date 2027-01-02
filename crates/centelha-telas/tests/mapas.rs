//! "Meus mapas" (ADR 0023): a lista, quem a vê, cada botão e cada resposta do banco, com uma página e um banco de mentira.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "arquivo de teste: a falha do teste é o aviso"
)]

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::future::Future;
use std::pin::pin;
use std::task::{Context, Poll, Waker};

use centelha_mapas::Drawing;
use centelha_mapas::file::{MAX_BYTES, read, write};
use centelha_mapas::make::from_map_text;
use centelha_supabase::{
    DrawingError, DrawingFault, DrawingSaved, DrawingsApi, GuideApi, GuideError, GuideFault,
    GuideFile, NotOpened, Remote, TableDrawing, WholeDrawing,
};
use centelha_telas::UNREACHABLE_TEXT;
use centelha_telas::mapas::spare::Spares;
use centelha_telas::mapas::{Act, Desk, FILE_MAX, Page, Table, file_drawing, list_html, refuse};

const TAVERN: &str = include_str!("../../centelha-web/art/grid/mapas/taverna.json");
const LOGIN: &str = "/centelha/entrar/?proximo=%2Fcentelha%2Fmesa%2Fmapas%3Fid%3Dm1";

fn block_on<F: Future>(f: F) -> F::Output {
    let mut f = pin!(f);
    let mut cx = Context::from_waker(Waker::noop());
    loop {
        if let Poll::Ready(v) = f.as_mut().poll(&mut cx) {
            return v;
        }
    }
}

fn row(id: &str, name: &str, text: &str) -> TableDrawing {
    TableDrawing {
        id: id.to_owned(),
        name: name.to_owned(),
        version: 1,
        created: "c".to_owned(),
        changed: "m".to_owned(),
        size: text.len() as u64,
    }
}

/// Como o pedido que grava termina: o banco faz ou não faz, e responde ou não.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Fate {
    Done,
    /// Faz (ou já estava feito), e quem pediu recebe esta falha.
    Late(DrawingFault),
    Fails(DrawingFault),
    Unreachable,
    NoSession,
}

/// O banco de mentira: os mapas de agora e como cada pedido termina (na falta, dá certo).
#[derive(Default)]
struct Bank {
    maps: RefCell<Vec<(TableDrawing, String)>>,
    lists: RefCell<VecDeque<Fate>>,
    reads: RefCell<VecDeque<Fate>>,
    writes: RefCell<VecDeque<Fate>>,
    fight: RefCell<Option<Remote<Result<String, NotOpened>>>>,
    /// As imagens do balde, e como cada pedido a ele termina.
    images: RefCell<Vec<GuideFile>>,
    guides: RefCell<VecDeque<Fate>>,
    asked: RefCell<Vec<String>>,
}

impl Bank {
    fn with(maps: &[(&str, &str, &str)]) -> Self {
        let maps = maps
            .iter()
            .map(|(id, name, text)| (row(id, name, text), (*text).to_owned()));
        Self {
            maps: RefCell::new(maps.collect()),
            ..Self::default()
        }
    }

    fn rows(&self) -> Vec<TableDrawing> {
        self.maps.borrow().iter().map(|(d, _)| d.clone()).collect()
    }

    fn ask(&self, what: &str) {
        self.asked.borrow_mut().push(what.to_owned());
    }

    fn end<T>(
        queue: &RefCell<VecDeque<Fate>>,
        work: impl FnOnce() -> T,
    ) -> Remote<Result<T, DrawingError>> {
        let fail = |f| Remote::Ready(Err(DrawingError::new(f, "a frase do banco.")));
        match queue.borrow_mut().pop_front().unwrap_or(Fate::Done) {
            Fate::Done => Remote::Ready(Ok(work())),
            Fate::Late(f) => {
                work();
                fail(f)
            }
            Fate::Fails(f) => fail(f),
            Fate::Unreachable => Remote::Unreachable,
            Fate::NoSession => Remote::NoSession,
        }
    }
}

impl DrawingsApi for Bank {
    async fn drawings(&self, t: &str) -> Remote<Result<Vec<TableDrawing>, DrawingError>> {
        self.ask(&format!("lista {t}"));
        Self::end(&self.lists, || self.rows())
    }

    async fn drawing(&self, id: &str) -> Remote<Result<WholeDrawing, DrawingError>> {
        self.ask(&format!("ler {id}"));
        Self::end(&self.reads, || {
            let maps = self.maps.borrow();
            let (row, text) = maps.iter().find(|(d, _)| d.id == id).unwrap();
            WholeDrawing {
                row: row.clone(),
                table_id: "m1".to_owned(),
                text: text.clone(),
            }
        })
    }

    async fn create_drawing(
        &self,
        t: &str,
        id: &str,
        name: &str,
        text: &str,
    ) -> Remote<Result<TableDrawing, DrawingError>> {
        self.ask(&format!("criar {t} {id} {name}"));
        Self::end(&self.writes, || {
            let new = row(id, name, text);
            self.maps
                .borrow_mut()
                .insert(0, (new.clone(), text.to_owned()));
            new
        })
    }

    async fn save_drawing(
        &self,
        _: &str,
        _: i64,
        _: &str,
    ) -> Remote<Result<DrawingSaved, DrawingError>> {
        panic!("a lista não salva por cima de nada")
    }

    async fn rename_drawing(&self, id: &str, name: &str) -> Remote<Result<(), DrawingError>> {
        self.ask(&format!("renomear {id} {name}"));
        Self::end(&self.writes, || {
            for (d, _) in self
                .maps
                .borrow_mut()
                .iter_mut()
                .filter(|(d, _)| d.id == id)
            {
                name.clone_into(&mut d.name);
            }
        })
    }

    async fn delete_drawing(&self, id: &str) -> Remote<Result<(), DrawingError>> {
        self.ask(&format!("apagar {id}"));
        Self::end(&self.writes, || {
            self.maps.borrow_mut().retain(|(d, _)| d.id != id);
        })
    }

    async fn new_drawn_combat(
        &self,
        t: &str,
        name: &str,
        text: &str,
    ) -> Remote<Result<String, NotOpened>> {
        self.ask(&format!("combate {t} {name}"));
        self.ask(text);
        let set = self.fight.borrow_mut().take();
        set.unwrap_or_else(|| Remote::Ready(Ok("c9".to_owned())))
    }
}

impl Bank {
    fn end_guide<T>(&self, work: impl FnOnce() -> T) -> Remote<Result<T, GuideError>> {
        let fail = || {
            Remote::Ready(Err(GuideError::new(
                GuideFault::Unsure,
                "a frase do balde.",
            )))
        };
        match self.guides.borrow_mut().pop_front().unwrap_or(Fate::Done) {
            Fate::Done => Remote::Ready(Ok(work())),
            Fate::Late(_) => {
                work();
                fail()
            }
            Fate::Fails(_) => fail(),
            Fate::Unreachable => Remote::Unreachable,
            Fate::NoSession => Remote::NoSession,
        }
    }
}

impl GuideApi for Bank {
    async fn send_guide(&self, _: &str, _: &str, _: &[u8]) -> Remote<Result<(), GuideError>> {
        panic!("a lista não envia imagem")
    }

    async fn read_guide(&self, t: &str, f: &str) -> Remote<Result<Vec<u8>, GuideError>> {
        self.ask(&format!("imagem {t} {f}"));
        self.end_guide(|| vec![7])
    }

    async fn guides(&self, t: &str) -> Remote<Result<Vec<GuideFile>, GuideError>> {
        self.ask(&format!("imagens {t}"));
        self.end_guide(|| self.images.borrow().clone())
    }

    /// Como o banco: a que um mapa usa fica, sem aviso.
    async fn delete_guide(&self, t: &str, f: &str) -> Remote<Result<(), GuideError>> {
        self.ask(&format!("apagar imagem {t} {f}"));
        self.end_guide(|| {
            let used = self.maps.borrow().iter().any(|(_, text)| text.contains(f));
            self.images.borrow_mut().retain(|g| used || g.file != f);
        })
    }
}

/// Uma fala, com o link que veio com ela (o endereço e o texto).
type Said = (String, Option<(String, String)>);

/// A página de mentira.
#[derive(Default)]
struct Paper {
    html: RefCell<String>,
    tools: Cell<Option<bool>>,
    said: RefCell<Vec<Said>>,
    focus: RefCell<Vec<String>>,
    sent: RefCell<Vec<String>>,
    files: RefCell<Vec<(String, String)>>,
    sure: bool,
    typed: Option<&'static str>,
    asked: RefCell<Vec<String>>,
    site: Option<&'static str>,
    blocked: bool,
    spares: RefCell<String>,
    shown: RefCell<Vec<String>>,
}

impl Paper {
    fn last(&self) -> String {
        self.said
            .borrow()
            .last()
            .map(|s| s.0.clone())
            .unwrap_or_default()
    }
}

impl Page for Paper {
    fn html(&self, html: &str) {
        html.clone_into(&mut self.html.borrow_mut());
    }
    fn tools(&self, on: bool) {
        self.tools.set(Some(on));
    }
    fn say(&self, text: &str, link: Option<(&str, &str)>) {
        let link = link.map(|(h, t)| (h.to_owned(), t.to_owned()));
        self.said.borrow_mut().push((text.to_owned(), link));
    }
    fn date(&self, iso: &str) -> String {
        format!("<{iso}>")
    }
    async fn confirm(&self, title: &str, message: &str, ok: &str) -> bool {
        self.asked
            .borrow_mut()
            .push(format!("{title}|{message}|{ok}"));
        self.sure
    }
    async fn ask(&self, title: &str, label: &str, value: &str, ok: &str) -> Option<String> {
        self.asked
            .borrow_mut()
            .push(format!("{title}|{label}|{value}|{ok}"));
        self.typed.map(str::to_owned)
    }
    fn focus(&self, drawing: &str) {
        self.focus.borrow_mut().push(drawing.to_owned());
    }
    async fn file_text(&self, url: &str) -> Option<String> {
        self.asked.borrow_mut().push(url.to_owned());
        self.site.map(str::to_owned)
    }
    fn download(&self, name: &str, text: &str) -> bool {
        self.files
            .borrow_mut()
            .push((name.to_owned(), text.to_owned()));
        !self.blocked
    }
    fn new_id(&self) -> String {
        "novo".to_owned()
    }
    fn spare_said(&self, text: &str) {
        self.say(text, None);
    }
    fn spares(&self, html: &str) {
        html.clone_into(&mut self.spares.borrow_mut());
    }
    fn picture(&self, file: &str, bytes: &[u8]) {
        self.shown.borrow_mut().push(format!("{file} {bytes:?}"));
    }
    fn day_old(&self, iso: &str) -> bool {
        iso == "velha"
    }
    fn replace(&self, url: &str) {
        self.sent.borrow_mut().push(url.to_owned());
    }
    fn here(&self) -> String {
        "/centelha/mesa/mapas?id=m1".to_owned()
    }
}

fn table() -> Table {
    Table {
        base: "/centelha/".to_owned(),
        id: "m1".to_owned(),
    }
}

fn click(page: &Paper, bank: &Bank, act: Act) -> Option<Vec<TableDrawing>> {
    let first = bank.rows().remove(0);
    let table = table();
    let desk = Desk {
        page,
        api: bank,
        table: &table,
    };
    block_on(desk.act(&first, act))
}

fn open(page: &Paper, bank: &Bank) -> Option<Vec<TableDrawing>> {
    let table = table();
    let desk = Desk {
        page,
        api: bank,
        table: &table,
    };
    block_on(desk.open())
}

fn create(page: &Paper, bank: &Bank, name: &str, from: &str) -> Option<Vec<TableDrawing>> {
    let table = table();
    let desk = Desk {
        page,
        api: bank,
        table: &table,
    };
    block_on(desk.create(name, from))
}

fn open_file(
    page: &Paper,
    bank: &Bank,
    file: &str,
    text: Option<&str>,
) -> Option<Vec<TableDrawing>> {
    let table = table();
    let desk = Desk {
        page,
        api: bank,
        table: &table,
    };
    block_on(desk.open_file(file, text))
}

fn tavern() -> String {
    write(&from_map_text(TAVERN).unwrap().1, None)
}

/// Um desenho de uma versão que este editor não conhece.
fn newer() -> String {
    tavern().replacen("\"desenho\":1", "\"desenho\":2,\"luzes\":[1]", 1)
}

/// Um desenho com `n` erros: a última abertura de `n` muros passa da ponta deles.
fn broken_in(n: usize) -> String {
    let mut d = from_map_text(TAVERN).unwrap().1;
    let gaps = d.walls.iter_mut().filter_map(|w| w.gaps.last_mut());
    assert_eq!(gaps.take(n).map(|g| g.width = 90_000).count(), n);
    write(&d, None)
}

fn broken() -> String {
    broken_in(1)
}

#[test]
fn the_list_shows_each_map_escaped_with_its_five_buttons() {
    let mut d = row("a\"", "A <b>torre</b>", "");
    d.size = 1025;
    let html = list_html(&[d], &|iso| format!("<{iso}>"), &table());
    assert!(html.contains("data-mapa=\"a&quot;\""));
    assert!(html.contains("<b>A &lt;b&gt;torre&lt;/b&gt;</b>"));
    assert!(html.contains("mudado em &lt;m&gt;, 2 KB<"));
    for act in ["combate", "baixar", "duplicar", "renomear", "apagar"] {
        assert!(html.contains(&format!("data-ato=\"{act}\"")), "{act}");
        assert!(Act::read(act).is_some());
    }
    assert!(html.contains("href=\"/centelha/mesa/mapas?id=m1&amp;desenho=a%22\""));
    assert!(html.contains("aria-label=\"Apagar: A &lt;b&gt;torre&lt;/b&gt;\""));
    assert_eq!(Act::read("outro"), None);
    assert!(list_html(&[], &str::to_owned, &table()).contains("ainda não tem mapas"));
}

#[test]
fn who_is_not_the_master_reads_a_phrase_and_nothing_is_offered() {
    let page = Paper::default();
    refuse(&page);
    assert_eq!(page.tools.get(), Some(false));
    assert!(
        page.html
            .borrow()
            .contains("Só o Mestre da mesa vê os mapas dela.")
    );
}

#[test]
fn the_page_opens_with_the_list_or_says_why_not() {
    let (page, bank) = (Paper::default(), Bank::with(&[("a", "Torre", "x")]));
    assert_eq!(open(&page, &bank).unwrap().len(), 1);
    assert_eq!(page.tools.get(), Some(true));
    assert!(page.html.borrow().contains("Torre"));

    for (fate, class, text) in [
        (
            Fate::Fails(DrawingFault::NotMaster),
            "vazio",
            "a frase do banco.",
        ),
        (
            Fate::Fails(DrawingFault::NotYet),
            "vazio",
            "a frase do banco.",
        ),
        (
            Fate::Fails(DrawingFault::Unsure),
            "erro",
            "a frase do banco.",
        ),
        (Fate::Unreachable, "erro", UNREACHABLE_TEXT),
    ] {
        let page = Paper::default();
        bank.lists.borrow_mut().push_back(fate);
        assert_eq!(open(&page, &bank), None, "{fate:?}");
        let want = format!("<p class=\"{class}\">{text}</p>");
        assert_eq!(*page.html.borrow(), want, "{fate:?}");
        assert_eq!(page.tools.get(), None);
        assert!(page.sent.borrow().is_empty());
    }
    let page = Paper::default();
    bank.lists.borrow_mut().push_back(Fate::NoSession);
    assert_eq!(open(&page, &bank), None);
    assert_eq!(*page.sent.borrow(), [LOGIN]);
}

#[test]
fn a_new_map_is_blank_or_comes_from_a_ready_one() {
    let (page, bank) = (Paper::default(), Bank::default());
    let rows = create(&page, &bank, "  Cripta ", "").unwrap();
    assert_eq!(
        (rows[0].id.as_str(), rows[0].name.as_str()),
        ("novo", "Cripta")
    );
    assert_eq!(page.last(), "Mapa criado: Cripta.");
    assert_eq!(*page.focus.borrow(), ["novo"]);
    assert!(page.asked.borrow().is_empty());
    let blank = read(&bank.maps.borrow()[0].1).unwrap();
    assert_eq!(blank.drawing, Drawing::blank(2000, 1500));
    assert!(!blank.locked && blank.name.is_none());
    // o em branco já abre um combate
    click(&page, &bank, Act::Fight);
    assert_eq!(
        page.said.borrow().last().unwrap().1.as_ref().unwrap().0,
        "/centelha/mesa/combate/?id=c9"
    );

    let page = Paper {
        site: Some(TAVERN),
        ..Paper::default()
    };
    create(&page, &bank, "Bar", "taverna").unwrap();
    assert_eq!(
        *page.asked.borrow(),
        ["/centelha/assets/grid/mapas/taverna.json"]
    );
    assert_eq!(bank.maps.borrow()[0].1, tavern());
}

#[test]
fn a_bad_name_or_a_ready_map_that_does_not_come_creates_nothing() {
    let bank = Bank::default();
    for name in ["", "  ", "a\nb", &"n".repeat(121)] {
        let page = Paper::default();
        assert_eq!(create(&page, &bank, name, ""), None);
        assert!(page.last().starts_with("Dê um nome ao mapa"), "{name}");
    }
    let page = Paper::default();
    assert_eq!(create(&page, &bank, "Bar", "taverna"), None);
    assert!(page.last().starts_with("O mapa pronto não chegou"));
    let page = Paper {
        site: Some("{}"),
        ..Paper::default()
    };
    assert_eq!(create(&page, &bank, "Bar", "taverna"), None);
    assert!(page.last().starts_with("Este arquivo não abre como mapa"));
    assert!(bank.asked.borrow().is_empty());
}

#[test]
fn a_file_enters_with_the_name_it_brings_and_loses_nothing() {
    let (page, bank) = (Paper::default(), Bank::default());
    open_file(&page, &bank, "x.json", Some(TAVERN)).unwrap();
    assert_eq!(bank.rows()[0].name, "Taverna");
    assert_eq!(page.last(), "Mapa guardado: Taverna.");
    let drawn = write(&from_map_text(TAVERN).unwrap().1, Some("Bar do Zé"));
    open_file(&page, &bank, "x.json", Some(&drawn)).unwrap();
    assert_eq!(bank.rows()[0].name, "Bar do Zé");
    assert_eq!(bank.maps.borrow()[0].1, tavern());
    // sem nome que sirva, o do arquivo; sem nenhum, um qualquer
    assert_eq!(
        file_drawing("Cripta 2.json", &tavern()).unwrap().0,
        "Cripta 2"
    );
    assert_eq!(file_drawing(".json", &tavern()).unwrap().0, "Mapa");
    let long = write(&Drawing::blank(500, 500), Some(&"n".repeat(300)));
    assert_eq!(file_drawing("a", &long).unwrap().0, "n".repeat(120));
}

#[test]
fn a_file_with_something_unknown_does_not_enter() {
    let (page, bank) = (Paper::default(), Bank::default());
    let extra = TAVERN.replacen('{', "{\"luzes\":[],", 1);
    for (text, want) in [
        (newer().as_str(), "Este arquivo tem algo que esta versão"),
        (extra.as_str(), "Este arquivo não abre como mapa"),
        ("isto não é um mapa", "Este arquivo não abre como mapa"),
    ] {
        assert_eq!(open_file(&page, &bank, "a.json", Some(text)), None);
        assert!(page.last().starts_with(want), "{}", page.last());
    }
    let huge = " ".repeat(FILE_MAX + 1);
    for text in [None, Some(huge.as_str())] {
        assert_eq!(open_file(&page, &bank, "a.json", text), None);
        assert_eq!(page.last(), "O arquivo é grande demais para um mapa.");
    }
    assert!(bank.asked.borrow().is_empty());
}

/// A imagem do Mestre é da mesa: a cópia a leva, e o arquivo não, nem na ida nem na volta. O combate também não.
#[test]
fn the_guide_stays_at_the_table() {
    const ID: &str = "0a1b2c3d-4e5f-4a6b-8c7d-9e8f7a6b5c4d";
    let image = |text: &str| {
        let field = format!(r#"{{"imagem":{{"arquivo":"{ID}","x":0,"y":0,"escala":1000}},"#);
        text.replacen('{', &field, 1)
    };
    for (text, start) in [
        (tavern(), "Mapa baixado: Torre."),
        (broken_in(1), "Mapa baixado como desenho"),
    ] {
        let (page, bank) = (
            Paper::default(),
            Bank::with(&[("a", "Torre", &image(&text))]),
        );
        click(&page, &bank, Act::Download);
        assert!(!page.files.borrow()[0].1.contains(ID));
        let said = page.last();
        assert!(said.starts_with(start), "{said}");
        assert!(
            said.ends_with(" A imagem de fundo não vai no arquivo."),
            "{said}"
        );
        click(&page, &bank, Act::Copy).unwrap();
        assert!(bank.maps.borrow()[0].1.contains(ID));
    }
    // o trancado vai como está, e também sem ela
    let locked = tavern().replacen('{', r#"{"luzes":[1],"#, 1);
    let (page, bank) = (
        Paper::default(),
        Bank::with(&[("a", "Torre", &image(&locked))]),
    );
    click(&page, &bank, Act::Download);
    assert_eq!(page.files.borrow()[0].1, locked);
    assert!(
        page.last()
            .ends_with(" A imagem de fundo não vai no arquivo.")
    );
    let (page, bank) = (Paper::default(), Bank::default());
    open_file(&page, &bank, "x.json", Some(&image(&tavern()))).unwrap();
    assert_eq!(bank.maps.borrow()[0].1, tavern());
    assert_eq!(
        page.last(),
        "Mapa guardado: x. A imagem de fundo não vem no arquivo."
    );
    // o endereço no lugar do uuid: o arquivo não entra
    let strange = image(&tavern()).replace(ID, "https://exemplo.com/a.webp");
    assert_eq!(open_file(&page, &bank, "x.json", Some(&strange)), None);
    assert!(
        page.last()
            .starts_with("Este arquivo tem algo que esta versão")
    );
}

#[test]
fn the_copy_keeps_the_text_as_it_is_even_when_locked() {
    for text in [tavern(), newer()] {
        let (page, bank) = (Paper::default(), Bank::with(&[("a", "Torre", &text)]));
        let rows = click(&page, &bank, Act::Copy).unwrap();
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].name, "Torre (cópia)");
        assert_eq!(bank.maps.borrow()[0].1, text);
        assert_eq!(page.last(), "Mapa duplicado: Torre (cópia).");
    }
    let long = "n".repeat(120);
    let (page, bank) = (Paper::default(), Bank::with(&[("a", &long, &tavern())]));
    let rows = click(&page, &bank, Act::Copy).unwrap();
    assert_eq!(rows[0].name, format!("{} (cópia)", "n".repeat(112)));
    // e o que passa do teto do banco nem se manda
    let big = format!("{}{}", tavern(), " ".repeat(MAX_BYTES));
    let (page, bank) = (Paper::default(), Bank::with(&[("a", "Torre", &big)]));
    assert_eq!(click(&page, &bank, Act::Copy), None);
    assert!(page.last().starts_with("O mapa ficou grande demais"));
    assert_eq!(*bank.asked.borrow(), ["ler a"]);
}

#[test]
fn the_download_gives_the_map_the_drawing_or_the_text_as_it_is() {
    let get = |text: &str, blocked: bool| {
        let (page, bank) = (
            Paper {
                blocked,
                ..Paper::default()
            },
            Bank::with(&[("a", "A torre/2", text)]),
        );
        assert_eq!(click(&page, &bank, Act::Download), None);
        let file = page.files.borrow()[0].clone();
        assert_eq!(file.0, "A torre-2.json");
        (file.1, page.last())
    };
    let (map, said) = get(&tavern(), false);
    assert_eq!(said, "Mapa baixado: A torre/2.");
    let (name, drawing) = from_map_text(&map).unwrap();
    assert_eq!(
        (name.as_str(), write(&drawing, None)),
        ("A torre/2", tavern())
    );
    // com erro, sai o desenho, que volta inteiro
    let (drawn, said) = get(&broken(), false);
    assert!(
        said.contains("ainda não serve") && said.contains("passa da ponta do muro"),
        "{said}"
    );
    let back = read(&drawn).unwrap();
    assert_eq!(back.name.as_deref(), Some("A torre/2"));
    assert_eq!(write(&back.drawing, None), broken());
    // trancado, sai byte a byte
    let (raw, said) = get(&newer(), false);
    assert_eq!(raw, newer());
    assert!(said.contains("como está guardado"));
    assert_eq!(
        get(&tavern(), true).1,
        "O navegador não deixou baixar o arquivo."
    );
}

/// O texto do combate chega ao navegador do jogador: dois mapas que só diferem no nome dão o mesmo, byte a byte.
#[test]
fn the_combat_gets_the_name_apart_and_never_in_the_text() {
    let sent = |name: &str| {
        let (page, bank) = (Paper::default(), Bank::with(&[("a", name, &tavern())]));
        assert_eq!(click(&page, &bank, Act::Fight), None);
        let (said, link) = page.said.borrow().last().unwrap().clone();
        assert_eq!(
            said,
            format!("Combate aberto: {name}. Os jogadores ainda não o veem na lista deles.")
        );
        let (href, _) = link.unwrap();
        assert_eq!(href, "/centelha/mesa/combate/?id=c9");
        let asked = bank.asked.borrow();
        assert_eq!(asked[1], format!("combate m1 {name}"));
        assert!(!asked[2].contains(name) && !asked[2].contains("Taverna"));
        asked[2].clone()
    };
    assert_eq!(sent("Covil do traidor"), sent("Ponte"));
}

#[test]
fn a_map_with_errors_or_unknown_parts_opens_no_combat() {
    for (text, want) in [
        (
            broken(),
            "Este mapa ainda não serve para um combate. A abertura passa da ponta do muro.",
        ),
        (
            broken_in(2),
            "Este mapa ainda não serve para um combate. A abertura passa da ponta do muro. Há mais um erro.",
        ),
        (
            broken_in(3),
            "Este mapa ainda não serve para um combate. A abertura passa da ponta do muro. Há mais 2 erros.",
        ),
        (newer(), "Este mapa tem algo que esta versão"),
        ("lixo".to_owned(), "Este mapa tem algo que esta versão"),
    ] {
        let (page, bank) = (Paper::default(), Bank::with(&[("a", "Torre", &text)]));
        assert_eq!(click(&page, &bank, Act::Fight), None);
        assert!(page.last().starts_with(want), "{}", page.last());
        assert_eq!(*bank.asked.borrow(), ["ler a"]);
    }
}

#[test]
fn the_combat_that_did_not_open_says_so_and_the_unsure_one_points_to_the_shield() {
    let no = |maybe| {
        Remote::Ready(Err(NotOpened {
            text: "não abriu.".to_owned(),
            maybe,
        }))
    };
    let shield = Some((
        "/centelha/mesa?id=m1".to_owned(),
        "Ir para o Escudo".to_owned(),
    ));
    for (answer, said, link) in [
        (no(false), "não abriu.", None),
        (no(true), "O servidor não confirmou o combate.", shield),
        (Remote::Unreachable, UNREACHABLE_TEXT, None),
    ] {
        let (page, bank) = (Paper::default(), Bank::with(&[("a", "Torre", &tavern())]));
        *bank.fight.borrow_mut() = Some(answer);
        click(&page, &bank, Act::Fight);
        let last = page.said.borrow().last().unwrap().clone();
        assert!(last.0.starts_with(said), "{}", last.0);
        assert_eq!(last.1, link);
        // abrir não se repete sozinho
        assert_eq!(bank.asked.borrow().len(), 3);
    }
    let (page, bank) = (Paper::default(), Bank::with(&[("a", "Torre", &tavern())]));
    *bank.fight.borrow_mut() = Some(Remote::NoSession);
    click(&page, &bank, Act::Fight);
    assert_eq!(*page.sent.borrow(), [LOGIN]);
}

#[test]
fn renaming_asks_and_giving_up_asks_nothing_of_the_bank() {
    for typed in [None, Some(" Torre "), Some("")] {
        let (page, bank) = (
            Paper {
                typed,
                ..Paper::default()
            },
            Bank::with(&[("a", "Torre", "x")]),
        );
        assert_eq!(click(&page, &bank, Act::Rename), None);
        assert!(bank.asked.borrow().is_empty());
        assert_eq!(
            *page.asked.borrow(),
            ["Renomear o mapa|Nome|Torre|Renomear"]
        );
    }
    let (page, bank) = (
        Paper {
            typed: Some(" Farol "),
            ..Paper::default()
        },
        Bank::with(&[("a", "Torre", "x")]),
    );
    assert_eq!(click(&page, &bank, Act::Rename).unwrap()[0].name, "Farol");
    assert_eq!(*bank.asked.borrow(), ["renomear a Farol", "lista m1"]);
    assert_eq!(page.last(), "Mapa renomeado: Farol.");
}

#[test]
fn deleting_asks_first_and_the_list_says_what_happened() {
    let (page, bank) = (Paper::default(), Bank::with(&[("a", "Torre", "x")]));
    assert_eq!(click(&page, &bank, Act::Delete), None);
    assert!(bank.asked.borrow().is_empty());
    assert!(page.asked.borrow()[0].contains("Apagar o mapa Torre? Não dá para desfazer."));

    // a resposta que se perde, e o mapa que outra aba já apagou: a lista diz que ele saiu
    for (fate, left, said) in [
        (Fate::Done, 0, "Mapa apagado: Torre."),
        (Fate::Late(DrawingFault::Unsure), 0, "Mapa apagado: Torre."),
        (Fate::Late(DrawingFault::Gone), 0, "Mapa apagado: Torre."),
        (Fate::Fails(DrawingFault::Unsure), 1, "a frase do banco."),
        (Fate::Fails(DrawingFault::Refused), 1, "a frase do banco."),
    ] {
        let (page, bank) = (
            Paper {
                sure: true,
                ..Paper::default()
            },
            Bank::with(&[("a", "Torre", "x")]),
        );
        bank.writes.borrow_mut().push_back(fate);
        assert_eq!(click(&page, &bank, Act::Delete).unwrap().len(), left);
        assert_eq!(page.last(), said, "{fate:?}");
        assert_eq!(*page.focus.borrow(), ["a"]);
    }
}

#[test]
fn the_lost_answer_of_a_new_map_is_read_in_the_list() {
    let (page, bank) = (Paper::default(), Bank::default());
    bank.writes
        .borrow_mut()
        .push_back(Fate::Late(DrawingFault::Unsure));
    assert_eq!(create(&page, &bank, "Cripta", "").unwrap().len(), 1);
    assert_eq!(page.last(), "Mapa criado: Cripta.");
    // e a recusa certa não vira sucesso
    bank.writes
        .borrow_mut()
        .push_back(Fate::Fails(DrawingFault::Full));
    assert_eq!(create(&page, &bank, "Outra", "").unwrap().len(), 1);
    assert_eq!(page.last(), "a frase do banco.");
}

#[test]
fn a_list_that_does_not_refresh_keeps_the_news_and_the_old_rows() {
    for fate in [Fate::Fails(DrawingFault::Unsure), Fate::Unreachable] {
        let (page, bank) = (Paper::default(), Bank::default());
        bank.lists.borrow_mut().push_back(fate);
        assert_eq!(create(&page, &bank, "Cripta", ""), None);
        assert!(
            page.last()
                .starts_with("Mapa criado: Cripta. A lista não se atualizou")
        );
        assert!(page.html.borrow().is_empty());
    }
}

#[test]
fn a_map_that_is_gone_leaves_the_list_and_other_failures_only_speak() {
    for act in [Act::Fight, Act::Download, Act::Copy] {
        let (page, bank) = (Paper::default(), Bank::with(&[("a", "Torre", "x")]));
        bank.reads
            .borrow_mut()
            .push_back(Fate::Fails(DrawingFault::Gone));
        assert!(click(&page, &bank, act).is_some());
        assert_eq!(*bank.asked.borrow(), ["ler a", "lista m1"]);
        assert_eq!(page.last(), "a frase do banco.");

        let (page, bank) = (Paper::default(), Bank::with(&[("a", "Torre", "x")]));
        bank.reads
            .borrow_mut()
            .push_back(Fate::Fails(DrawingFault::Unsure));
        assert_eq!(click(&page, &bank, act), None);
        assert_eq!(*bank.asked.borrow(), ["ler a"]);
        assert_eq!(page.last(), "a frase do banco.");
    }
}

#[test]
fn without_a_session_every_button_goes_to_the_login() {
    for act in [
        Act::Fight,
        Act::Download,
        Act::Copy,
        Act::Rename,
        Act::Delete,
    ] {
        for (fate, said) in [
            (Fate::NoSession, None),
            (Fate::Unreachable, Some(UNREACHABLE_TEXT)),
        ] {
            let (page, bank) = (
                Paper {
                    sure: true,
                    typed: Some("Farol"),
                    ..Paper::default()
                },
                Bank::with(&[("a", "Torre", "x")]),
            );
            bank.reads.borrow_mut().push_back(fate);
            bank.writes.borrow_mut().push_back(fate);
            assert_eq!(click(&page, &bank, act), None, "{act:?}");
            match said {
                Some(said) => assert_eq!(page.last(), said),
                None => assert_eq!(*page.sent.borrow(), [LOGIN], "{act:?}"),
            }
        }
    }
}

const USED: &str = "0a1b2c3d-4e5f-4a6b-8c7d-9e8f7a6b5c4d";
const LEFT: &str = "1a1b2c3d-4e5f-4a6b-8c7d-9e8f7a6b5c4d";
const NEW: &str = "2a1b2c3d-4e5f-4a6b-8c7d-9e8f7a6b5c4d";

/// Uma mesa com uma imagem em uso, por um mapa que o editor nem conhece, uma sem uso e uma que acabou de chegar.
fn shelf() -> Bank {
    let text = format!("{{\"desenho\":9,\"imagem\":{{\"arquivo\":\"{USED}\"}}}}");
    let bank = Bank::with(&[("a", "Torre", BLANK_TEXT), ("b", "Novo demais", &text)]);
    let image = |file: &str, created: &str| GuideFile {
        file: file.to_owned(),
        created: created.to_owned(),
        size: 5000,
    };
    *bank.images.borrow_mut() = vec![image(USED, "velha"), image(LEFT, "velha"), image(NEW, "já")];
    bank
}

const BLANK_TEXT: &str = "{\"desenho\":1}";

fn with_desk<R>(page: &Paper, bank: &Bank, go: impl AsyncFnOnce(Desk<'_, Paper, Bank>) -> R) -> R {
    let table = table();
    block_on(go(Desk {
        page,
        api: bank,
        table: &table,
    }))
}

fn find(page: &Paper, bank: &Bank) -> Option<Spares> {
    with_desk(page, bank, async |d| d.spares().await)
}

fn remove(page: &Paper, bank: &Bank, file: &str) -> Option<Spares> {
    let all = bank.images.borrow().clone();
    let f = all.into_iter().find(|f| f.file == file).unwrap();
    with_desk(page, bank, async |d| d.delete_spare(&f).await)
}

fn sure() -> Paper {
    Paper {
        sure: true,
        ..Paper::default()
    }
}

#[test]
fn only_the_old_images_no_map_uses_are_offered() {
    let (page, bank) = (Paper::default(), shelf());
    let now = find(&page, &bank).unwrap();
    assert_eq!((now.old.len(), now.fresh, now.all.len()), (1, 1, 3));
    assert_eq!(now.old[0].file, LEFT);
    let html = page.spares.borrow().clone();
    assert!(html.contains(LEFT) && !html.contains(USED) && !html.contains(NEW));
    assert!(
        html.contains("&lt;velha&gt;") && html.contains("5 KB") && html.contains("Há mais uma")
    );
    assert_eq!(page.last(), "");
    assert_eq!(
        *bank.asked.borrow(),
        ["imagens m1", "lista m1", "ler a", "ler b"]
    );

    // sem imagem nenhuma, nenhum mapa se lê
    let bank = Bank::with(&[("a", "Torre", BLANK_TEXT)]);
    assert!(find(&page, &bank).unwrap().all.is_empty());
    assert_eq!(*bank.asked.borrow(), ["imagens m1"]);
    assert!(page.spares.borrow().contains("Nenhuma imagem"));
}

/// Com um mapa que não se leu, não se sabe o que ele usa.
#[test]
fn nothing_is_offered_when_a_map_cannot_be_read() {
    let fails = [Fate::Fails(DrawingFault::Unsure), Fate::Unreachable];
    for fate in fails {
        for (images, lists, reads) in [
            (vec![fate], vec![], vec![]),
            (vec![], vec![fate], vec![]),
            (vec![], vec![], vec![Fate::Done, fate]),
        ] {
            let (page, bank) = (Paper::default(), shelf());
            *page.spares.borrow_mut() = "a lista de antes".to_owned();
            bank.guides.borrow_mut().extend(images);
            bank.lists.borrow_mut().extend(lists);
            bank.reads.borrow_mut().extend(reads);
            assert_eq!(find(&page, &bank), None);
            assert_eq!(*page.spares.borrow(), "");
            assert!(page.last().starts_with("As imagens não se conferiram. "));
        }
    }
    // o mapa apagado no meio não usa mais nada
    let (page, bank) = (Paper::default(), shelf());
    let gone = Fate::Fails(DrawingFault::Gone);
    bank.reads.borrow_mut().extend([gone]);
    assert_eq!(find(&page, &bank).unwrap().old.len(), 1);
    // sem sessão, entrar de novo
    for at in 0..3 {
        let (page, bank) = (Paper::default(), shelf());
        [&bank.guides, &bank.lists, &bank.reads][at]
            .borrow_mut()
            .push_back(Fate::NoSession);
        assert_eq!(find(&page, &bank), None);
        assert_eq!(*page.sent.borrow(), [LOGIN]);
    }
}

#[test]
fn an_image_goes_only_after_the_question() {
    let (page, bank) = (Paper::default(), shelf());
    assert_eq!(remove(&page, &bank, LEFT), None);
    assert!(bank.asked.borrow().is_empty());
    assert_eq!(
        *page.asked.borrow(),
        [
            "Apagar a imagem|Apagar a imagem de <velha> (5 KB)? Não dá para desfazer. Um mapa aberto e ainda não salvo que a use, ou um Desfazer que a traria de volta, fica sem ela.|Apagar"
        ]
    );
    let page = sure();
    let now = remove(&page, &bank, LEFT).unwrap();
    assert_eq!((now.old.len(), now.all.len()), (0, 2));
    assert_eq!(page.last(), "Imagem apagada.");
    assert!(!page.spares.borrow().contains(LEFT));

    // a resposta que se perdeu depois de apagar
    let (page, bank) = (sure(), shelf());
    bank.guides
        .borrow_mut()
        .push_back(Fate::Late(DrawingFault::Unsure));
    remove(&page, &bank, LEFT).unwrap();
    assert_eq!(page.last(), "Imagem apagada.");
    // e a que não apagou
    let (page, bank) = (sure(), shelf());
    bank.guides
        .borrow_mut()
        .push_back(Fate::Fails(DrawingFault::Unsure));
    assert_eq!(remove(&page, &bank, LEFT).unwrap().old.len(), 1);
    assert_eq!(page.last(), "A imagem não foi apagada. a frase do balde.");
    // um mapa passou a usá-la com a lista aberta: o banco a deixa
    let (page, bank) = (sure(), shelf());
    assert_eq!(remove(&page, &bank, USED).unwrap().all.len(), 3);
    assert_eq!(
        page.last(),
        "A imagem não foi apagada. Algum mapa passou a usá-la."
    );
}

#[test]
fn the_image_shows_in_its_row() {
    let (page, bank) = (Paper::default(), shelf());
    let f = bank.images.borrow()[1].clone();
    with_desk(&page, &bank, async |d| d.see_spare(&f).await);
    assert_eq!(*page.shown.borrow(), [format!("{LEFT} [7]")]);
    assert_eq!(page.last(), "");
    bank.guides
        .borrow_mut()
        .push_back(Fate::Fails(DrawingFault::Unsure));
    with_desk(&page, &bank, async |d| d.see_spare(&f).await);
    assert_eq!(page.last(), "A imagem não chegou. a frase do balde.");
    assert_eq!(page.shown.borrow().len(), 1);
}
