//! O Grupo da mesa com uma página e um `GroupApi` de mentira: o que a tela faz sem sessão, sem rede, com cada
//! leitura e com cada clique (o HTML de cada leitura é a paridade, em `group_page.rs`).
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
    ChangeError, GroupApi, GroupBody, GroupChange, GroupContext, GroupRead, MemberItem,
    MembersRead, OpenedTable, Remote,
};
use centelha_telas::mesa::group::{
    GroupClick, GroupConfirm, GroupPage, GroupState, GroupView, SlotForm, act, assign_list_html,
    avatar_html, claim_error_text, click_of, load_group, new_character_href, texts,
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

/// A página: anota o que mostrou e responde às perguntas pela fila `answers` (sim/não, texto, formulário, escolha,
/// código), na ordem em que a tela pergunta.
#[derive(Default)]
struct FakePage {
    log: RefCell<Vec<String>>,
    yes: RefCell<VecDeque<bool>>,
    texts: RefCell<VecDeque<Option<String>>>,
    slot: RefCell<Option<SlotForm>>,
    /// O que o pacote da ficha resumida devolve (`None`: o pacote não carregou).
    summaries: Option<String>,
}

impl FakePage {
    fn log(&self) -> Vec<String> {
        self.log.borrow().clone()
    }
    fn note(&self, s: String) {
        self.log.borrow_mut().push(s);
    }
    fn answers(yes: &[bool], texts: &[Option<&str>]) -> Self {
        Self {
            yes: RefCell::new(yes.iter().copied().collect()),
            texts: RefCell::new(texts.iter().map(|t| t.map(str::to_owned)).collect()),
            ..Self::default()
        }
    }
    fn text(&self) -> Option<String> {
        self.texts
            .borrow_mut()
            .pop_front()
            .expect("a tela perguntou um texto a mais")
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
    async fn sheet_summaries(&self, _sheets: &str) -> Option<String> {
        self.summaries.clone()
    }
    fn show_group(&self, view: &GroupView) {
        self.note(format!(
            "group {} | {} | {:?} | {:?}",
            view.notice, view.grid, view.passives, view.overview
        ));
    }
    fn show_members(&self, html: &str) {
        self.note(format!("members {html}"));
    }
    fn show_new_slot(&self) {
        self.note("show new slot".into());
    }
    fn hide_slot_buttons(&self) {
        self.note("hide slot buttons".into());
    }
    async fn confirm_group(&self, q: &GroupConfirm) -> bool {
        self.note(format!(
            "confirm {} | {} | {} | {}",
            q.title, q.text, q.ok, q.danger
        ));
        self.yes
            .borrow_mut()
            .pop_front()
            .expect("a tela perguntou sim ou não a mais")
    }
    async fn ask(&self, title: &str, label: &str, ok: &str) -> Option<String> {
        self.note(format!("ask {title} | {label} | {ok}"));
        self.text()
    }
    async fn notice(&self, title: &str, text: &str) {
        self.note(format!("notice {title} | {text}"));
    }
    async fn slot_form(&self) -> Option<SlotForm> {
        self.note("slot form".into());
        self.slot.borrow_mut().take()
    }
    async fn choose_member(&self, title: &str, hint: &str, list_html: &str) -> Option<String> {
        self.note(format!("choose {title} | {hint} | {list_html}"));
        self.text()
    }
    fn open_code(&self) {
        self.note("open code".into());
    }
    async fn next_code(&self, error: Option<&str>) -> Option<String> {
        self.note(format!("next code {error:?}"));
        self.text()
    }
    fn close_code(&self) {
        self.note("close code".into());
    }
    fn show_limits(&self, values: &[String; 3]) {
        self.note(format!("limits {values:?}"));
    }
    fn show_master_settings(&self, xp: &str, record_strikes: bool) {
        self.note(format!("settings {xp} {record_strikes}"));
    }
    fn set_record_strikes(&self, on: bool) {
        self.note(format!("strikes {on}"));
    }
    fn flash(&self, id: &str, text: &str, ms: u32) {
        self.note(format!("flash {id} {text} {ms}"));
    }
}

/// A resposta de criar uma vaga.
type SlotAnswer = Remote<Result<Option<String>, String>>;

/// A API: leitura e membros fixos, e as respostas das mudanças em fila; anota cada chamada.
struct FakeApi {
    read: Remote<GroupRead>,
    members: Remote<MembersRead>,
    changes: RefCell<VecDeque<Remote<Result<(), ChangeError>>>>,
    slots: RefCell<VecDeque<SlotAnswer>>,
    claims: RefCell<VecDeque<Remote<Result<String, String>>>>,
    calls: RefCell<Vec<String>>,
}

impl GroupApi for FakeApi {
    async fn read(&self, _ctx: &GroupContext) -> Remote<GroupRead> {
        self.calls.borrow_mut().push("read".into());
        self.read.clone()
    }
    async fn members(&self, _ctx: &GroupContext) -> Remote<MembersRead> {
        self.calls.borrow_mut().push("members".into());
        self.members.clone()
    }
    async fn change(&self, _ctx: &GroupContext, c: GroupChange) -> Remote<Result<(), ChangeError>> {
        self.calls.borrow_mut().push(format!("change {c:?}"));
        self.changes
            .borrow_mut()
            .pop_front()
            .unwrap_or(Remote::Ready(Ok(())))
    }
    async fn create_slot(
        &self,
        _ctx: &GroupContext,
        name: &str,
        concept: &str,
        label: &str,
    ) -> Remote<Result<Option<String>, String>> {
        self.calls
            .borrow_mut()
            .push(format!("create {name:?} {concept:?} {label:?}"));
        self.slots
            .borrow_mut()
            .pop_front()
            .unwrap_or(Remote::Ready(Ok(None)))
    }
    async fn save_summary(&self, _ctx: &GroupContext, id: &str, summary: &Value) -> Remote<()> {
        self.calls
            .borrow_mut()
            .push(format!("save_summary {id} {summary}"));
        Remote::Ready(())
    }

    async fn claim(&self, _ctx: &GroupContext, code: &str) -> Remote<Result<String, String>> {
        self.calls.borrow_mut().push(format!("claim {code}"));
        self.claims
            .borrow_mut()
            .pop_front()
            .unwrap_or(Remote::Ready(Ok("novo".into())))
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
        creation_limits: None,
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

fn member(id: &str, name: &str, role: &str, me: bool, sheets: usize) -> MemberItem {
    MemberItem {
        id: id.into(),
        name: name.into(),
        role: Some(role.into()),
        is_master_label: role == "mestre",
        is_me: me,
        sheets: Some(sheets),
        can_act: false,
    }
}

fn api(read: Remote<GroupRead>, members: Remote<MembersRead>) -> FakeApi {
    FakeApi {
        read,
        members,
        changes: RefCell::default(),
        slots: RefCell::default(),
        claims: RefCell::default(),
        calls: RefCell::default(),
    }
}

/// Uma API que lê "vazio" e uma lista de membros.
fn ready_api(members: Vec<MemberItem>) -> FakeApi {
    api(
        Remote::Ready(read(GroupBody::Empty("vazio".into()))),
        Remote::Ready(MembersRead::List(members)),
    )
}

const EMPTY_GROUP: &str = "group  | <p class=\"vazio\">vazio</p> | None | None";

fn calls(a: &FakeApi) -> Vec<String> {
    a.calls.borrow().clone()
}

#[test]
fn without_session_the_group_goes_to_the_login() {
    let page = FakePage::default();
    let a = api(Remote::NoSession, Remote::NoSession);
    let state = GroupState::new(ctx(false));
    run(load_group(&page, &a, &state));
    let login = format!("replace {}", login_url(BASE, "/centelha/mesa/grupo/?id=m1"));
    assert_eq!(page.log(), [login.clone(), login]);
}

#[test]
fn without_network_both_boxes_say_so() {
    let page = FakePage::default();
    let a = api(Remote::Unreachable, Remote::Unreachable);
    run(load_group(&page, &a, &GroupState::new(ctx(false))));
    assert_eq!(
        page.log(),
        [
            format!("group  | <p class=\"erro\">{UNREACHABLE_TEXT}</p> | None | None"),
            format!("members <li class=\"erro\">{UNREACHABLE_TEXT}</li>"),
        ]
    );
}

#[test]
fn the_master_gets_the_slot_button_and_the_old_bank_hides_both() {
    let page = FakePage::default();
    let mut r = read(GroupBody::Failed("deu <ruim>".into()));
    r.hide_slot_buttons = true;
    let a = api(
        Remote::Ready(r),
        Remote::Ready(MembersRead::List(vec![MemberItem {
            can_act: false,
            sheets: None,
            ..member("u2", "Bia", "jogador", false, 0)
        }])),
    );
    run(load_group(&page, &a, &GroupState::new(ctx(true))));
    assert_eq!(
        page.log(),
        [
            "show new slot".to_owned(),
            "settings 0 false".to_owned(),
            "hide slot buttons".to_owned(),
            "group  | <p class=\"erro\">deu &lt;ruim&gt;</p> | None | None".to_owned(),
            "members <li><span class=\"papel p-jogador\">Jogador</span><span class=\"membro-nome\">Bia</span></li>".to_owned(),
        ]
    );
    assert_eq!(calls(&a), ["read", "members"]);
}

#[test]
fn the_clicks_are_read_from_the_buttons() {
    let of = |pairs: &[(&str, &str)]| {
        let map: HashMap<String, String> = pairs
            .iter()
            .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
            .collect();
        click_of(|n| map.get(n).cloned())
    };
    assert_eq!(
        of(&[("data-ap", "c1")]),
        Some(GroupClick::Approve { id: "c1".into() })
    );
    assert_eq!(
        of(&[("data-dev", "c1")]),
        Some(GroupClick::Return { id: "c1".into() })
    );
    assert_eq!(
        of(&[("data-reab", "c1")]),
        Some(GroupClick::Reopen { id: "c1".into() })
    );
    assert_eq!(
        of(&[("data-rm", "c1"), ("data-nome", "Ana")]),
        Some(GroupClick::Delete {
            id: "c1".into(),
            name: "Ana".into()
        })
    );
    assert_eq!(
        of(&[("data-novocod", "c1")]),
        Some(GroupClick::NewCode { id: "c1".into() })
    );
    // o título do atribuir cai em "a ficha" com o nome vazio; o "virar vaga" escreve o que vier
    assert_eq!(
        of(&[("data-atrib", "c1"), ("data-nome", "")]),
        Some(GroupClick::Assign {
            id: "c1".into(),
            name: "a ficha".into()
        })
    );
    assert_eq!(
        of(&[("data-liberar", "c1")]),
        Some(GroupClick::Release {
            id: "c1".into(),
            name: "undefined".into()
        })
    );
    assert_eq!(
        of(&[("data-assumir", "c1"), ("data-cod", "A1B2C3")]),
        Some(GroupClick::Claim {
            code: "A1B2C3".into()
        })
    );
    assert_eq!(
        of(&[
            ("data-act", "papel"),
            ("data-u", "u2"),
            ("data-p", "mestre")
        ]),
        Some(GroupClick::Role {
            user: "u2".into(),
            role: "mestre".into()
        })
    );
    assert_eq!(
        of(&[("data-act", "remover"), ("data-u", "u2")]),
        Some(GroupClick::Remove { user: "u2".into() })
    );
    assert_eq!(of(&[("data-copcod", "A1")]), None);
    assert_eq!(of(&[]), None);
}

#[test]
fn approving_repaints_the_characters_only() {
    let page = FakePage::default();
    let a = ready_api(Vec::new());
    let state = GroupState::new(ctx(true));
    run(act(
        &page,
        &a,
        &state,
        GroupClick::Approve { id: "c1".into() },
    ));
    assert_eq!(calls(&a), ["change Approve { id: \"c1\" }", "read"]);
    assert_eq!(page.log(), [EMPTY_GROUP]);
}

#[test]
fn the_errors_become_the_error_dialog() {
    let a = ready_api(Vec::new());
    a.changes.borrow_mut().extend([
        Remote::Ready(Err(ChangeError::Db("permission denied".into()))),
        Remote::Ready(Err(ChangeError::DeleteRefused)),
        Remote::Unreachable,
        Remote::NoSession,
    ]);
    let state = GroupState::new(ctx(true));
    let page = FakePage::answers(&[true, true], &[]);
    run(act(
        &page,
        &a,
        &state,
        GroupClick::Approve { id: "c1".into() },
    ));
    run(act(
        &page,
        &a,
        &state,
        GroupClick::Delete {
            id: "c1".into(),
            name: "Ana".into(),
        },
    ));
    run(act(
        &page,
        &a,
        &state,
        GroupClick::Role {
            user: "u2".into(),
            role: "jogador".into(),
        },
    ));
    run(act(
        &page,
        &a,
        &state,
        GroupClick::Reopen { id: "c1".into() },
    ));
    assert_eq!(
        page.log(),
        [
            "alert Erro: permission denied".to_owned(),
            "confirm Excluir personagem | Excluir Ana? A ficha do jogador some junto, e isto não pode ser desfeito. | Excluir | true".to_owned(),
            format!("alert {}", texts::DELETE_REFUSED),
            format!("alert {UNREACHABLE_TEXT}"),
            "confirm Reabrir ficha | Reabrir esta ficha para o jogador editar? | Reabrir | false".to_owned(),
            format!("replace {}", login_url(BASE, "/centelha/mesa/grupo/?id=m1")),
        ]
    );
    // nenhuma repintura depois de erro
    assert!(!calls(&a).iter().any(|c| c == "read" || c == "members"));
    assert_eq!(
        calls(&a)[2],
        "change SetRole { user: \"u2\", role: \"mestre\" }"
    );
}

#[test]
fn saying_no_changes_nothing() {
    let a = ready_api(Vec::new());
    let state = GroupState::new(ctx(true));
    let page = FakePage::answers(&[false, false, false, false, false, false], &[None, None]);
    for c in [
        GroupClick::Reopen { id: "c".into() },
        GroupClick::Delete {
            id: "c".into(),
            name: "n".into(),
        },
        GroupClick::NewCode { id: "c".into() },
        GroupClick::Release {
            id: "c".into(),
            name: "n".into(),
        },
        GroupClick::Claim { code: "X".into() },
        GroupClick::Remove { user: "u".into() },
        GroupClick::Return { id: "c".into() },
        GroupClick::Assign {
            id: "c".into(),
            name: "n".into(),
        },
        GroupClick::NewSlot,
    ] {
        run(act(&page, &a, &state, c));
    }
    assert!(calls(&a).is_empty(), "{:?}", calls(&a));
}

#[test]
fn returning_sends_the_note_as_typed() {
    let a = ready_api(Vec::new());
    let page = FakePage::answers(&[], &[Some("  arrume a raça ")]);
    run(act(
        &page,
        &a,
        &GroupState::new(ctx(true)),
        GroupClick::Return { id: "c1".into() },
    ));
    assert_eq!(
        page.log()[0],
        "ask Devolver ficha | O que precisa mudar? | Devolver"
    );
    assert_eq!(
        calls(&a),
        [
            "change Return { id: \"c1\", note: \"  arrume a raça \" }",
            "read"
        ]
    );
}

#[test]
fn removing_a_member_and_changing_the_role_repaint_the_members() {
    let a = ready_api(vec![member("u2", "Bia", "jogador", false, 1)]);
    let page = FakePage::answers(&[true], &[]);
    let state = GroupState::new(ctx(true));
    run(act(
        &page,
        &a,
        &state,
        GroupClick::Remove { user: "u2".into() },
    ));
    run(act(
        &page,
        &a,
        &state,
        GroupClick::Role {
            user: "u2".into(),
            role: "mestre".into(),
        },
    ));
    assert_eq!(
        calls(&a),
        [
            "change RemoveMember { user: \"u2\" }",
            "members",
            "change SetRole { user: \"u2\", role: \"jogador\" }",
            "members"
        ]
    );
    assert_eq!(
        page.log()[0],
        "confirm Remover membro | Remover este membro da mesa? | Remover | true"
    );
}

#[test]
fn assigning_uses_the_last_members_and_repaints_both() {
    let a = ready_api(vec![
        member("u1", "Ana <A>", "mestre", true, 0),
        member("u2", "Bia", "jogador", false, 2),
    ]);
    let state = GroupState::new(ctx(true));
    // antes de ler os membros: ninguém na lista
    let page = FakePage::answers(&[], &[None]);
    run(act(
        &page,
        &a,
        &state,
        GroupClick::Assign {
            id: "c1".into(),
            name: "Kael".into(),
        },
    ));
    assert_eq!(
        page.log(),
        [format!(
            "choose Entregar “Kael” | {} | <p class=\"vazio\" style=\"padding:.4rem\">sem membros</p>",
            texts::ASSIGN_NOBODY
        )]
    );
    run(load_group(&FakePage::default(), &a, &state));
    let page = FakePage::answers(&[], &[Some("u2")]);
    run(act(
        &page,
        &a,
        &state,
        GroupClick::Assign {
            id: "c1".into(),
            name: "Kael".into(),
        },
    ));
    let list = assign_list_html(&[
        member("u1", "Ana <A>", "mestre", true, 0),
        member("u2", "Bia", "jogador", false, 2),
    ]);
    assert_eq!(
        page.log()[0],
        format!("choose Entregar “Kael” | {} | {list}", texts::ASSIGN_HINT)
    );
    assert_eq!(
        &calls(&a)[2..],
        [
            "change Assign { id: \"c1\", user: \"u2\" }",
            "read",
            "members"
        ]
    );
}

#[test]
fn the_assign_list_is_the_one_of_the_site() {
    assert_eq!(
        assign_list_html(&[
            member("u1", "Ana <A>", "mestre", true, 0),
            member("u2", "Bia", "jogador", false, 2)
        ]),
        "<div class=\"at-item\" data-u=\"u1\"><span class=\"av av-vazio av-p\" style=\"--av-h:198\"><span class=\"av-i cinzel\">A</span></span><span class=\"ai-n\">Ana &lt;A&gt; (você)</span><span class=\"ai-m\">mestre · 0 ficha(s)</span></div><div class=\"at-item\" data-u=\"u2\"><span class=\"av av-vazio av-p\" style=\"--av-h:275\"><span class=\"av-i cinzel\">B</span></span><span class=\"ai-n\">Bia</span><span class=\"ai-m\">jogador · 2 ficha(s)</span></div>"
    );
}

#[test]
fn a_new_slot_trims_names_the_label_and_tells_the_code() {
    let a = ready_api(Vec::new());
    a.slots.borrow_mut().extend([
        Remote::Ready(Ok(Some("A1B2C3".into()))),
        Remote::Ready(Ok(None)),
        Remote::Ready(Err("Could not find the function public.criar_vaga".into())),
        Remote::Ready(Err("duplicate".into())),
    ]);
    let state = GroupState::new(ctx(true));
    let page = FakePage::default();
    let form = |label: &str| SlotForm {
        label: label.into(),
        name: " Kael ".into(),
        concept: "\u{feff}Batedor".into(),
    };
    *page.slot.borrow_mut() = Some(form("  "));
    run(act(&page, &a, &state, GroupClick::NewSlot));
    assert_eq!(
        page.log(),
        [
            "slot form".to_owned(),
            EMPTY_GROUP.to_owned(),
            "notice Vaga criada | Vaga criada. O código para o jogador assumir é A1B2C3. Ele também aparece no card, com botão de copiar."
            .to_owned(),
        ]
    );
    assert_eq!(calls(&a), ["create \"Kael\" \"Batedor\" \"Vaga\"", "read"]);
    for label in ["Arqueiro", "x", "y"] {
        *page.slot.borrow_mut() = Some(form(label));
        run(act(&page, &a, &state, GroupClick::NewSlot));
    }
    let log = page.log();
    assert_eq!(&log[3..5], ["slot form".to_owned(), EMPTY_GROUP.to_owned()]);
    assert_eq!(log[6], format!("alert {}", texts::SLOT_MIGRATION));
    assert_eq!(log[8], "alert Erro: duplicate");
    assert_eq!(calls(&a)[2], "create \"Kael\" \"Batedor\" \"Arqueiro\"");
}

#[test]
fn claiming_from_the_card_asks_and_goes_to_the_sheet() {
    let a = ready_api(Vec::new());
    a.claims.borrow_mut().extend([
        Remote::Ready(Ok("c9".into())),
        Remote::Ready(Err("codigo invalido".into())),
    ]);
    let state = GroupState::new(ctx(false));
    let page = FakePage::answers(&[true, true], &[]);
    run(act(
        &page,
        &a,
        &state,
        GroupClick::Claim {
            code: "A1B2C3".into(),
        },
    ));
    run(act(
        &page,
        &a,
        &state,
        GroupClick::Claim {
            code: "A1B2C3".into(),
        },
    ));
    assert_eq!(
        page.log(),
        [
            format!("confirm Assumir ficha | {} | Assumir | false", texts::CLAIM),
            "go /centelha/personagem?id=c9".to_owned(),
            format!("confirm Assumir ficha | {} | Assumir | false", texts::CLAIM),
            // no cartão o erro vai cru, só com o "Erro: " (a tradução é do diálogo do código)
            "alert Erro: codigo invalido".to_owned(),
        ]
    );
}

#[test]
fn the_code_dialog_stays_open_until_it_works() {
    let a = ready_api(Vec::new());
    a.claims.borrow_mut().extend([
        Remote::Ready(Err("ERRO: Codigo invalido ou ja assumida".into())),
        Remote::Unreachable,
        Remote::Ready(Ok("c9".into())),
    ]);
    let state = GroupState::new(ctx(false));
    let page = FakePage::answers(&[], &[Some("  "), Some(" a1b2c3 "), Some("zz"), Some("q1")]);
    run(act(&page, &a, &state, GroupClick::ClaimByCode));
    assert_eq!(
        page.log(),
        [
            "open code".to_owned(),
            "next code None".to_owned(),
            // o campo vazio não pede nada e o diálogo continua
            "next code None".to_owned(),
            format!("next code Some({:?})", texts::CODE_NOT_FOUND),
            format!("next code Some({UNREACHABLE_TEXT:?})"),
            "close code".to_owned(),
            "go /centelha/personagem?id=c9".to_owned(),
        ]
    );
    assert_eq!(calls(&a), ["claim A1B2C3", "claim ZZ", "claim Q1"]);
    // fechar o diálogo não pede nada
    let page = FakePage::answers(&[], &[None]);
    run(act(&page, &a, &state, GroupClick::ClaimByCode));
    assert_eq!(page.log(), ["open code", "next code None"]);
}

#[test]
fn the_code_errors_are_the_ones_of_the_site() {
    assert_eq!(
        claim_error_text("Could not find the FUNCTION x"),
        texts::CODE_MIGRATION
    );
    assert_eq!(
        claim_error_text("reivindicar_ficha failed"),
        texts::CODE_MIGRATION
    );
    assert_eq!(claim_error_text("codigo invalido"), texts::CODE_NOT_FOUND);
    assert_eq!(claim_error_text("Ficha JA ASSUMIDA"), texts::CODE_NOT_FOUND);
    assert_eq!(
        claim_error_text("Entre na mesa antes"),
        texts::CODE_JOIN_FIRST
    );
    // `/i` do JavaScript sem `u`: o "ı" sem pingo não casa com o "i" (e não há dois pontos: fica como veio)
    assert_eq!(claim_error_text("codıgo invalido"), "codıgo invalido");
    assert_eq!(claim_error_text("ENTRE NA MESA"), texts::CODE_JOIN_FIRST);
    assert_eq!(
        claim_error_text("P0001: algo:  deu errado"),
        "algo:  deu errado"
    );
    assert_eq!(claim_error_text("sem dois pontos"), "sem dois pontos");
    assert_eq!(claim_error_text("linha um\nP: dois"), "linha um\nP: dois");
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

#[test]
fn the_starting_xp_is_written_and_read_like_the_site() {
    use centelha_telas::mesa::group::{starting_xp_text, xp_to_save};
    use serde_json::json;
    for (v, want) in [
        (json!(null), "0"),
        (json!(120), "120"),
        (json!(12.5), "12.5"),
        (json!(1e21), "1e+21"),
        (json!(0.0000001), "1e-7"),
        (json!("45"), "45"),
        (json!(true), "true"),
        (json!({}), "[object Object]"),
    ] {
        assert_eq!(starting_xp_text(&v), want, "{v}");
    }
    for (raw, want) in [
        ("", 0.0),
        (" 35 ", 35.0),
        ("-20", 0.0),
        ("12.5", 12.5),
        ("1e2", 100.0),
        ("abc", 0.0),
        ("inf", 0.0),
        ("Infinity", f64::INFINITY),
        ("-0", 0.0),
    ] {
        assert_eq!(xp_to_save(raw).to_bits(), want.to_bits(), "{raw:?}");
    }
}

#[test]
fn the_limits_keep_only_what_is_filled() {
    use centelha_telas::mesa::group::{limit_texts, limits_to_save};
    use serde_json::json;
    let save = |a: &str, h: &str, c: &str| limits_to_save(&[a.into(), h.into(), c.into()]);
    assert_eq!(save("", " ", ""), Some(Value::Null));
    assert_eq!(save("4", "", ""), Some(json!({ "atributo": 4 })));
    assert_eq!(
        save("0", " 5 ", "12"),
        Some(json!({ "atributo": 0, "habilidade": 5, "centelha": 12 }))
    );
    // inteiro mesmo: `4.0` o banco recusa
    assert_eq!(save("4", "", "").unwrap().to_string(), r#"{"atributo":4}"#);
    for bad in ["13", "-1", "4.5", "4.0", "1e1", "?"] {
        assert_eq!(save("", bad, ""), None, "{bad}");
    }
    assert_eq!(limit_texts(&Value::Null), ["", "", ""]);
    assert_eq!(
        limit_texts(&json!({ "centelha": 0, "atributo": 5 })),
        ["5", "", "0"]
    );
}

#[test]
fn the_limits_are_saved_or_say_why() {
    use serde_json::json;
    let a = ready_api(Vec::new());
    a.changes.borrow_mut().extend([
        Remote::Ready(Ok(())),
        Remote::Ready(Err(ChangeError::LimitsRefused)),
        Remote::Ready(Err(ChangeError::Db(
            "Could not find the 'limites_criacao' column".into(),
        ))),
        Remote::Ready(Err(ChangeError::Db(
            "violates check constraint \"mesas_limites_criacao_check\"".into(),
        ))),
    ]);
    let state = GroupState::new(ctx(true));
    let page = FakePage::default();
    let save = |text: &str| GroupClick::SaveLimits {
        raw: [text.into(), String::new(), String::new()],
    };
    for text in ["4", "", "5", "6", "treze"] {
        run(act(&page, &a, &state, save(text)));
    }
    assert_eq!(
        page.log(),
        [
            "flash limites-salvo Salvo 1400".to_owned(),
            format!("alert {}", texts::LIMITS_REFUSED),
            format!("alert {}", texts::LIMITS_MIGRATION),
            "alert Erro: violates check constraint \"mesas_limites_criacao_check\"".to_owned(),
            format!("alert {}", texts::LIMITS_NUMBER),
        ]
    );
    let sent = |limits: Value| format!("change {:?}", GroupChange::SetCreationLimits { limits });
    assert_eq!(
        calls(&a),
        [
            sent(json!({ "atributo": 4 })),
            sent(Value::Null),
            sent(json!({ "atributo": 5 })),
            sent(json!({ "atributo": 6 })),
        ]
    );
}

#[test]
fn only_the_master_sees_the_limits_and_only_with_the_column() {
    use serde_json::json;
    for (master, limits, want) in [
        (true, None, None),
        (false, Some(json!({ "atributo": 4 })), None),
        (true, Some(Value::Null), Some(r#"limits ["", "", ""]"#)),
        (
            true,
            Some(json!({ "atributo": 4 })),
            Some(r#"limits ["4", "", ""]"#),
        ),
    ] {
        let page = FakePage::default();
        let mut c = ctx(master);
        c.creation_limits = limits;
        run(load_group(
            &page,
            &ready_api(Vec::new()),
            &GroupState::new(c),
        ));
        let log = page.log();
        let shown = log.iter().find(|l| l.starts_with("limits "));
        assert_eq!(shown.map(String::as_str), want, "{log:?}");
    }
}

#[test]
fn the_record_box_goes_back_on_error() {
    let a = ready_api(Vec::new());
    a.changes.borrow_mut().extend([
        Remote::Ready(Ok(())),
        Remote::Ready(Err(ChangeError::Db(
            "column mesas.gravar_lances does not exist".into(),
        ))),
        Remote::Ready(Err(ChangeError::Db(
            "Could not find the 'xp_inicial' column".into(),
        ))),
        Remote::Ready(Ok(())),
    ]);
    let state = GroupState::new(ctx(true));
    let page = FakePage::default();
    run(act(
        &page,
        &a,
        &state,
        GroupClick::RecordStrikes { on: true },
    ));
    run(act(
        &page,
        &a,
        &state,
        GroupClick::RecordStrikes { on: false },
    ));
    run(act(
        &page,
        &a,
        &state,
        GroupClick::SaveXp { raw: "40".into() },
    ));
    run(act(
        &page,
        &a,
        &state,
        GroupClick::SaveXp { raw: " 7 ".into() },
    ));
    assert_eq!(
        page.log(),
        [
            "flash gravar-salvo Gravando 1800".to_owned(),
            "strikes true".to_owned(),
            format!("alert {}", texts::STRIKES_MIGRATION),
            format!("alert {}", texts::XP_MIGRATION),
            "flash xp-salvo Salvo 1400".to_owned(),
        ]
    );
    assert_eq!(
        calls(&a),
        [
            "change SetRecordStrikes { on: true }",
            "change SetRecordStrikes { on: false }",
            "change SetStartingXp { xp: 40.0 }",
            "change SetStartingXp { xp: 7.0 }",
        ]
    );
}

#[test]
fn the_cache_writes_only_what_changed_and_never_the_outside_sheet() {
    use serde_json::json;
    let character = |id: &str, summary: Value, from_party: bool| {
        let mut c: centelha_supabase::GroupCharacter = serde_json::from_value(json!({
            "id": id, "nome": id, "conceito": null, "dono_id": "u2", "status": "rascunho",
            "imagem_path": null, "imagem_pos": null, "ficha": { "attrs": {} }, "revisao_nota": null,
            "vaga": null, "codigo_vaga": null, "resumo": summary,
        }))
        .unwrap();
        c.from_party = from_party;
        c
    };
    let mut r = read(GroupBody::Cards);
    r.characters = vec![
        // o gravado igual ao calculado: não escreve
        character("igual", json!({ "pv": 1, "iniciativa": "1d6 + 2" }), false),
        // o gravado diferente (aqui, nenhum): escreve
        character("mudou", Value::Null, false),
        // a ficha de fora: nunca escreve, nem com o gravado diferente
        character("fora", Value::Null, true),
    ];
    let a = api(
        Remote::Ready(r),
        Remote::Ready(MembersRead::List(Vec::new())),
    );
    let resume = |pv: u32| json!({ "grupo": {}, "banco": { "pv": pv, "iniciativa": "1d6 + 2" } });
    let page = FakePage {
        summaries: Some(
            json!({ "igual": resume(1), "mudou": resume(2), "fora": resume(3) }).to_string(),
        ),
        ..FakePage::default()
    };
    run(load_group(&page, &a, &GroupState::new(ctx(true))));
    let saved: Vec<String> = calls(&a)
        .into_iter()
        .filter(|c| c.starts_with("save_summary"))
        .collect();
    assert_eq!(
        saved,
        ["save_summary mudou {\"pv\":2,\"iniciativa\":\"1d6 + 2\"}"]
    );
}
