//! O Grupo da mesa com uma página e um `GroupApi` de mentira: o que a tela faz sem sessão, sem rede e com cada
//! leitura (o HTML de cada leitura é a paridade, em `group_page.rs`).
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
    GroupApi, GroupBody, GroupContext, GroupRead, MemberItem, MembersRead, OpenedTable, Remote,
};
use centelha_telas::mesa::group::{
    GroupPage, GroupView, avatar_html, load_group, new_character_href,
};
use centelha_telas::mesa::{Confirm, Page};
use centelha_telas::{UNREACHABLE_TEXT, login_url};
use serde_json::Value;

const BASE: &str = "/centelha/";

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
    log: RefCell<Vec<String>>,
}

impl FakePage {
    fn log(&self) -> Vec<String> {
        self.log.borrow().clone()
    }
    fn note(&self, s: String) {
        self.log.borrow_mut().push(s);
    }
}

impl Page for FakePage {
    fn failed(&self, text: &str) {
        self.note(format!("failed {text}"));
    }
    fn show(&self, _table: &OpenedTable, _crumbs_html: &str) {}
    fn set_code(&self, _code: &str) {}
    fn set_header(&self, _name: &str, _description: &str) {}
    async fn confirm(&self, _q: Confirm) -> bool {
        false
    }
    async fn edit_form(&self, _name: &str, _description: &str) -> Option<(String, String)> {
        None
    }
    async fn alert(&self, text: &str) {
        self.note(format!("alert {text}"));
    }
    async fn copy(&self, _text: &str) {}
    fn go(&self, url: &str) {
        self.note(format!("go {url}"));
    }
    fn replace(&self, url: &str) {
        self.note(format!("replace {url}"));
    }
    fn here(&self) -> String {
        "/centelha/mesa/grupo/?id=m1".into()
    }
}

impl GroupPage for FakePage {
    fn show_group(&self, view: &GroupView) {
        self.note(format!(
            "group {} | {} | {:?} | {:?}",
            view.notice, view.grid, view.passives, view.overview
        ));
    }
    fn show_members(&self, html: &str) {
        self.note(format!("members {html}"));
    }
}

struct FakeApi {
    read: Remote<GroupRead>,
    members: Remote<MembersRead>,
    calls: RefCell<Vec<&'static str>>,
}

impl GroupApi for FakeApi {
    async fn read(&self, _ctx: &GroupContext) -> Remote<GroupRead> {
        self.calls.borrow_mut().push("read");
        self.read.clone()
    }
    async fn members(&self, _ctx: &GroupContext) -> Remote<MembersRead> {
        self.calls.borrow_mut().push("members");
        self.members.clone()
    }
}

fn ctx(master: bool) -> GroupContext {
    GroupContext {
        table_id: "m1".into(),
        is_master: master,
        user_id: "u1".into(),
        owner_id: Value::String("u1".into()),
        record_strikes: false,
        starting_xp: Value::Null,
        base: BASE.into(),
    }
}

fn read(body: GroupBody) -> GroupRead {
    GroupRead {
        body,
        hide_slot_buttons: false,
        characters: Vec::new(),
        outside: Vec::new(),
        names: HashMap::new(),
        images: HashMap::new(),
        waiting: None,
    }
}

fn api(read: Remote<GroupRead>, members: Remote<MembersRead>) -> FakeApi {
    FakeApi {
        read,
        members,
        calls: RefCell::default(),
    }
}

#[test]
fn without_session_the_group_goes_to_the_login() {
    let page = FakePage::default();
    let a = api(Remote::NoSession, Remote::NoSession);
    run(load_group(&page, &a, None, &ctx(true)));
    assert_eq!(
        page.log(),
        [format!(
            "replace {}",
            login_url(BASE, "/centelha/mesa/grupo/?id=m1")
        )]
    );
    assert_eq!(*a.calls.borrow(), ["read"]);
}

#[test]
fn without_network_both_boxes_say_so() {
    let page = FakePage::default();
    let a = api(Remote::Unreachable, Remote::Unreachable);
    run(load_group(&page, &a, None, &ctx(true)));
    assert_eq!(
        page.log(),
        [format!(
            "group  | <p class=\"erro\">{UNREACHABLE_TEXT}</p> | None | None"
        )]
    );
    let page = FakePage::default();
    let a = api(
        Remote::Ready(read(GroupBody::Empty("vazio".into()))),
        Remote::Unreachable,
    );
    run(load_group(&page, &a, None, &ctx(true)));
    assert_eq!(
        page.log()[1],
        format!("members <li class=\"erro\">{UNREACHABLE_TEXT}</li>")
    );
}

#[test]
fn the_reading_and_the_members_are_drawn_in_order() {
    let page = FakePage::default();
    let a = api(
        Remote::Ready(read(GroupBody::Failed("deu <ruim>".into()))),
        Remote::Ready(MembersRead::List(vec![MemberItem {
            id: "u2".into(),
            name: "Bia".into(),
            role: Some("jogador".into()),
            is_master_label: false,
            is_me: false,
            sheets: None,
            can_act: false,
        }])),
    );
    run(load_group(&page, &a, None, &ctx(false)));
    assert_eq!(
        page.log(),
        [
            "group  | <p class=\"erro\">deu &lt;ruim&gt;</p> | None | None".to_owned(),
            "members <li><span class=\"papel p-jogador\">Jogador</span><span class=\"membro-nome\">Bia</span></li>".to_owned(),
        ]
    );
}

#[test]
fn the_new_character_keeps_the_id_raw() {
    assert_eq!(
        new_character_href(BASE, "a&b"),
        "/centelha/personagem?novo=1&mesa=a&b"
    );
}

#[test]
fn the_avatar_is_the_one_of_the_site() {
    // os valores do `avatarHTML` do site atual (mesa-core.ts), rodado no Node
    assert_eq!(
        avatar_html("Ana", None),
        "<span class=\"av av-vazio \" style=\"--av-h:189\"><span class=\"av-i cinzel\">A</span></span>"
    );
    assert_eq!(
        avatar_html("", None),
        "<span class=\"av av-vazio \" style=\"--av-h:7\"><span class=\"av-i cinzel\">?</span></span>"
    );
    assert_eq!(
        avatar_html("x", Some("a\"b")),
        "<span class=\"av \"><img src=\"a&quot;b\" alt=\"\" loading=\"lazy\" /></span>"
    );
}
