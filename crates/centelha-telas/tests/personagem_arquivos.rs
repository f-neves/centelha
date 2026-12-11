//! O retrato e os arquivos da ficha salva (F4d, tarefa 103): a tela contra uma página e um servidor de mentira.

#![allow(
    clippy::unwrap_used,
    reason = "arquivo de teste: a falha do teste é o aviso"
)]

use std::cell::RefCell;
use std::pin::pin;
use std::task::{Context, Poll, Waker};

use centelha_supabase::{
    AttachmentUpload, FileItem, FileKind, FileList, FileUpload, FilesApi, LinkAdd,
    PortraitPosition, PortraitStyle, PortraitUpload, Remote,
};
use serde_json::json;

use centelha_telas::personagem::files::*;

/// A página de mentira: anota tudo, em ordem.
#[derive(Default)]
struct Fake {
    log: RefCell<Vec<String>>,
    confirm: bool,
    link: (String, String),
}

impl Fake {
    fn say(&self, s: String) {
        self.log.borrow_mut().push(s);
    }
    fn log(&self) -> Vec<String> {
        self.log.borrow().clone()
    }
    fn has(&self, s: &str) -> bool {
        self.log.borrow().iter().any(|l| l == s)
    }
}

impl Page for Fake {
    fn hidden(&self, id: &str, hidden: bool) {
        self.say(format!("hidden {id} {hidden}"));
    }
    fn html(&self, id: &str, html: &str) {
        self.say(format!("html {id} {html}"));
    }
    fn portrait(&self, url: &str) {
        self.say(format!("portrait {url}"));
    }
    fn plain_frame(&self) {
        self.say("plain".into());
    }
    fn adjusting(&self, on: bool) {
        self.say(format!("adjusting {on}"));
    }
    fn position(&self, s: &PortraitStyle) {
        self.say(format!(
            "position {} {} {}",
            s.object_position, s.transform, s.zoom
        ));
    }
    fn clear_file(&self) {
        self.say("clear file".into());
    }
    fn link_fields(&self) -> (String, String) {
        self.link.clone()
    }
    fn clear_link_fields(&self) {
        self.say("clear link".into());
    }
    async fn confirm(&self, text: &str, title: &str, ok: &str) -> bool {
        self.say(format!("confirm {title}|{text}|{ok}"));
        self.confirm
    }
    fn notice(&self, title: &str, text: &str) {
        self.say(format!("notice {title}|{text}"));
    }
    fn error(&self, text: &str) {
        self.say(format!("error {text}"));
    }
    fn open_url(&self, url: &str) {
        self.say(format!("open {url}"));
    }
    fn replace(&self, url: &str) {
        self.say(format!("replace {url}"));
    }
    fn here(&self) -> String {
        "/c/personagem/?id=p1".into()
    }
}

/// O servidor de mentira: uma resposta por chamada, e o que foi pedido.
#[derive(Default)]
struct Api {
    calls: RefCell<Vec<String>>,
    url: Option<Remote<Option<String>>>,
    list: Option<Remote<FileList>>,
    portrait: Option<Remote<PortraitUpload>>,
    removed: Option<Remote<Result<(), String>>>,
    attachment: Option<Remote<AttachmentUpload>>,
    link: Option<Remote<LinkAdd>>,
    session: bool,
}

impl Api {
    fn call(&self, s: String) {
        self.calls.borrow_mut().push(s);
    }
    fn gone<T>(&self) -> Option<Remote<T>> {
        (!self.session).then_some(Remote::NoSession)
    }
}

impl FilesApi for Api {
    async fn portrait_url(&self, path: &str) -> Remote<Option<String>> {
        self.call(format!("url {path}"));
        self.url.clone().unwrap_or(Remote::Ready(None))
    }
    async fn upload_portrait(&self, id: &str, file: &FileUpload<'_>) -> Remote<PortraitUpload> {
        self.call(format!("upload portrait {id} {}", file.file_name));
        self.gone().or_else(|| self.portrait.clone()).unwrap()
    }
    async fn remove_portrait(&self, id: &str, path: &str) -> Remote<Result<(), String>> {
        self.call(format!("remove portrait {id} {path}"));
        self.gone().or_else(|| self.removed.clone()).unwrap()
    }
    async fn save_position(&self, id: &str, p: (f64, f64, f64)) -> Remote<()> {
        self.call(format!("position {id} {p:?}"));
        Remote::Ready(())
    }
    async fn list_files(&self, id: &str) -> Remote<FileList> {
        self.call(format!("list {id}"));
        self.list.clone().unwrap_or(Remote::Ready(FileList::Empty))
    }
    async fn upload_attachment(
        &self,
        id: &str,
        table: Option<&str>,
        file: &FileUpload<'_>,
    ) -> Remote<AttachmentUpload> {
        self.call(format!("attach {id} {table:?} {}", file.file_name));
        self.gone().or_else(|| self.attachment.clone()).unwrap()
    }
    async fn add_link(
        &self,
        id: &str,
        table: Option<&str>,
        url: &str,
        name: &str,
    ) -> Remote<LinkAdd> {
        self.call(format!("link {id} {table:?} {url}|{name}"));
        self.gone().or_else(|| self.link.clone()).unwrap()
    }
    async fn open_file(&self, bucket: &str, path: &str) -> Remote<Option<String>> {
        self.call(format!("open {bucket} {path}"));
        Remote::Ready(Some(format!("https://s/{path}")))
    }
    async fn remove_file(&self, item: &FileItem) -> Remote<()> {
        self.call(format!("remove {}", item.id));
        Remote::Ready(())
    }
}

fn run<F: Future>(f: F) -> F::Output {
    let mut f = pin!(f);
    let mut cx = Context::from_waker(Waker::noop());
    loop {
        if let Poll::Ready(v) = f.as_mut().poll(&mut cx) {
            return v;
        }
    }
}

fn character(owner: bool, path: Option<&str>) -> Character {
    Character {
        id: "p1".into(),
        table_id: Some("m1".into()),
        owner,
        can_portrait: owner,
        portrait_path: path.map(Into::into),
        portrait_position: PortraitPosition::from_row(Some(&json!({"x": "30", "y": 20}))),
    }
}

fn items() -> FileList {
    FileList::Items(vec![
        FileItem {
            id: "a\"1".into(),
            name: "<b>mapa</b>".into(),
            kind: FileKind::Stored {
                path: "p1/anexo-1-mapa.png".into(),
                bucket: "personagens".into(),
                type_label: "png".into(),
            },
        },
        FileItem {
            id: "l1".into(),
            name: "site".into(),
            kind: FileKind::Link {
                href: "https://a.b/?x=1&y=2".into(),
            },
        },
        FileItem {
            id: "l2".into(),
            name: "ruim".into(),
            kind: FileKind::Link {
                href: String::new(),
            },
        },
    ])
}

const UPLOAD: FileUpload<'static> = FileUpload {
    file_name: "foto.png",
    content_type: "image/png",
    bytes: b"x",
};

fn ok_api() -> Api {
    Api {
        session: true,
        ..Api::default()
    }
}

#[test]
fn the_list_is_escaped_and_only_the_owner_gets_the_remove_button() {
    let html = list_html(&items(), true);
    assert!(html.contains("<li data-arq=\"a&quot;1\" data-path=\"p1/anexo-1-mapa.png\" data-bucket=\"personagens\"><a href=\"#\" class=\"arq-abrir\">&lt;b&gt;mapa&lt;/b&gt;</a><span class=\"muted arq-tipo\">png</span><button class=\"btn arq-rm\" title=\"Remover\" aria-label=\"Remover\">✕</button></li>"));
    assert!(html.contains("<a href=\"https://a.b/?x=1&amp;y=2\" class=\"arq-link\" target=\"_blank\" rel=\"noopener noreferrer\">site</a><span class=\"muted arq-tipo\">link</span>"));
    // o link que não serve fica sem endereço
    assert!(html.contains("<li data-arq=\"l2\" data-link=\"1\"><a class=\"arq-link\""));
    assert!(!list_html(&items(), false).contains("arq-rm"));
    assert_eq!(
        list_html(&FileList::Empty, true),
        "<li class=\"muted\">Nenhum arquivo ainda.</li>"
    );
    assert_eq!(
        list_html(&FileList::Failed("<x>".into()), true),
        "<li class=\"erro\">&lt;x&gt;</li>"
    );
}

#[test]
fn opening_shows_the_portrait_with_the_saved_position_then_the_tools_and_the_list() {
    let (page, api) = (
        Fake::default(),
        Api {
            url: Some(Remote::Ready(Some("https://s/r.png".into()))),
            list: Some(Remote::Ready(items())),
            ..ok_api()
        },
    );
    let files = run(open(&page, &api, "/c/", character(true, Some("p1/r.png"))));
    let log = page.log();
    assert_eq!(log[0], "portrait https://s/r.png");
    assert_eq!(
        log[1..7],
        [
            "hidden retrato-frame false",
            "hidden retrato-enviar true",
            "hidden retrato-acoes true",
            "hidden retrato-barra false",
            "hidden retrato-fora false",
            "position 30% 20% scale(1) 1",
        ]
    );
    assert_eq!(log[7], "hidden arq-tools false");
    assert!(log[8].starts_with("html arqs <li data-arq=\"a&quot;1\""));
    assert_eq!(*api.calls.borrow(), ["url p1/r.png", "list p1"]);
    assert!(files.item("l1").is_some());
}

#[test]
fn without_a_portrait_the_owner_gets_the_upload_and_the_reader_gets_nothing() {
    let (page, api) = (Fake::default(), ok_api());
    run(open(&page, &api, "/c/", character(true, None)));
    assert!(page.has("hidden retrato-enviar false") && page.has("plain"));
    assert!(page.has("hidden arq-tools false"));
    let reader = Fake::default();
    run(open(&reader, &api, "/c/", character(false, None)));
    assert!(reader.has("hidden retrato-enviar true") && reader.has("hidden retrato-barra true"));
    assert!(!reader.has("hidden arq-tools false"));
    assert!(reader.has("html arqs <li class=\"muted\">Nenhum arquivo ainda.</li>"));
}

#[test]
fn a_portrait_url_that_did_not_come_keeps_the_frame_hidden() {
    let (page, api) = (Fake::default(), ok_api());
    run(open(&page, &api, "/c/", character(true, Some("p1/r.png"))));
    assert!(!page.has("hidden retrato-frame false"));
}

#[test]
fn uploading_the_portrait_shows_it_and_resets_the_position() {
    let (page, api) = (
        Fake::default(),
        Api {
            portrait: Some(Remote::Ready(PortraitUpload::Done {
                path: "p1/retrato-9.png".into(),
                url: Some("https://s/n.png".into()),
            })),
            ..ok_api()
        },
    );
    let files = run(open(&page, &api, "/c/", character(true, None)));
    assert!(run(upload_portrait(&page, &api, "/c/", &files, &UPLOAD)));
    assert_eq!(files.path().as_deref(), Some("p1/retrato-9.png"));
    let log = page.log();
    let at = log
        .iter()
        .position(|l| l == "portrait https://s/n.png")
        .unwrap();
    assert_eq!(log[at + 1], "hidden retrato-frame false");
    assert_eq!(log.last().unwrap(), "position 50% 50% scale(1) 1");
    assert_eq!(files.numbers(), (50.0, 50.0, 1.0));
}

#[test]
fn a_failed_portrait_upload_shows_the_error_and_no_session_goes_to_the_login() {
    let (page, api) = (
        Fake::default(),
        Api {
            portrait: Some(Remote::Ready(PortraitUpload::Failed(
                "Erro ao enviar imagem: grande".into(),
            ))),
            ..ok_api()
        },
    );
    let files = run(open(&page, &api, "/c/", character(true, None)));
    assert!(!run(upload_portrait(&page, &api, "/c/", &files, &UPLOAD)));
    assert!(page.has("error Erro ao enviar imagem: grande"));
    let gone = Api::default();
    assert!(!run(upload_portrait(&page, &gone, "/c/", &files, &UPLOAD)));
    assert!(page.has("replace /c/entrar/?proximo=%2Fc%2Fpersonagem%2F%3Fid%3Dp1"));
}

#[test]
fn deleting_the_portrait_asks_first_and_keeps_the_path_when_it_fails() {
    let mut page = Fake::default();
    let api = Api {
        url: Some(Remote::Ready(Some("https://s/r.png".into()))),
        removed: Some(Remote::Ready(Err("Erro ao excluir imagem: não".into()))),
        ..ok_api()
    };
    let files = run(open(&page, &api, "/c/", character(true, Some("p1/r.png"))));
    // sem confirmar, nada
    run(remove_portrait(&page, &api, "/c/", &files));
    assert!(page.has(
        "confirm Excluir imagem|Excluir a imagem do personagem? Você poderá enviar outra.|Excluir"
    ));
    assert!(
        !api.calls
            .borrow()
            .iter()
            .any(|c| c.starts_with("remove portrait"))
    );
    page.confirm = true;
    run(remove_portrait(&page, &api, "/c/", &files));
    assert!(page.has("error Erro ao excluir imagem: não"));
    assert_eq!(files.path().as_deref(), Some("p1/r.png"));
    let api = Api {
        removed: Some(Remote::Ready(Ok(()))),
        ..ok_api()
    };
    run(remove_portrait(&page, &api, "/c/", &files));
    assert_eq!(files.path(), None);
    let log = page.log();
    let at = log.iter().rposition(|l| l == "portrait ").unwrap();
    assert_eq!(
        log[at + 1..],
        [
            "clear file",
            "hidden retrato-frame true",
            "hidden retrato-enviar false",
            "hidden retrato-acoes false",
            "hidden retrato-barra true",
            "hidden retrato-fora true",
            "adjusting false",
            "plain",
        ]
    );
}

#[test]
fn the_attachment_and_the_link_refresh_the_list_or_say_what_went_wrong() {
    let page = Fake {
        link: ("ftp://x".into(), "n".into()),
        ..Fake::default()
    };
    let api = Api {
        attachment: Some(Remote::Ready(AttachmentUpload::Done)),
        link: Some(Remote::Ready(LinkAdd::Invalid)),
        ..ok_api()
    };
    let files = run(open(&page, &api, "/c/", character(true, None)));
    run(upload_attachment(&page, &api, "/c/", &files, &UPLOAD));
    run(add_link(&page, &api, "/c/", &files));
    assert_eq!(
        api.calls.borrow()[1..],
        [
            "attach p1 Some(\"m1\") foto.png",
            "list p1",
            "link p1 Some(\"m1\") ftp://x|n"
        ]
    );
    assert!(page.has("notice Link inválido|Cole um link válido começando com http:// ou https://"));
    assert!(!page.has("clear link"));
    let api = Api {
        attachment: Some(Remote::Ready(AttachmentUpload::Failed(
            "Enviado, mas erro ao registrar: x".into(),
        ))),
        link: Some(Remote::Ready(LinkAdd::Done)),
        ..ok_api()
    };
    run(upload_attachment(&page, &api, "/c/", &files, &UPLOAD));
    run(add_link(&page, &api, "/c/", &files));
    assert!(page.has("error Enviado, mas erro ao registrar: x") && page.has("clear link"));
    assert_eq!(api.calls.borrow().last().unwrap(), "list p1");
}

#[test]
fn opening_and_removing_an_item_use_the_item_on_the_page() {
    let mut page = Fake::default();
    let api = Api {
        list: Some(Remote::Ready(items())),
        ..ok_api()
    };
    let files = run(open(&page, &api, "/c/", character(true, None)));
    run(open_item(&page, &api, "/c/", &files, "a\"1"));
    assert!(page.has("open https://s/p1/anexo-1-mapa.png"));
    // o link não se assina: é o próprio `<a>`
    run(open_item(&page, &api, "/c/", &files, "l1"));
    run(remove_item(&page, &api, "/c/", &files, "l1"));
    assert!(page.has("confirm Remover|Remover este item?|Remover"));
    page.confirm = true;
    run(remove_item(&page, &api, "/c/", &files, "l1"));
    run(remove_item(&page, &api, "/c/", &files, "nao-existe"));
    assert_eq!(
        api.calls.borrow()[1..],
        [
            "open personagens p1/anexo-1-mapa.png",
            "remove l1",
            "list p1"
        ]
    );
}

#[test]
fn the_drag_and_the_zoom_follow_the_page_arithmetic() {
    assert_eq!(
        dragged((50.0, 50.0, 1.0), 10.0, -20.0, 200.0, 100.0),
        (45.0, 70.0)
    );
    assert_eq!(
        dragged((50.0, 50.0, 2.0), 10.0, 0.0, 100.0, 100.0),
        (45.0, 50.0)
    );
    assert_eq!(
        dragged((1.0, 99.0, 1.0), 100.0, -100.0, 100.0, 100.0),
        (0.0, 100.0)
    );
    assert_eq!(zoom("2.35"), 2.35);
    assert_eq!(zoom("0"), 1.0);
    assert_eq!(zoom(""), 1.0);
    assert_eq!(zoom("1.5abc"), 1.5);
}

#[test]
fn a_chosen_file_that_cannot_be_read_says_so_like_a_failed_upload() {
    let page = Fake::default();
    read_failed(&page, true, "NotReadableError");
    read_failed(&page, false, READ_FAILED_REASON);
    assert!(page.has("error Erro ao enviar imagem: NotReadableError"));
    assert!(page.has("error Erro ao enviar arquivo: não foi possível ler o arquivo"));
}
