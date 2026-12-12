//! As telas de `conta/` e `admin/` (tarefa 106) com uma página e uma API de mentira: as duas confirmações, a
//! recusa do banco, o admin, o não admin, o `eh_admin` que falha, sem sessão e sem rede.
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "arquivo de teste: a falha do teste é o aviso"
)]

use std::cell::{Cell, RefCell};
use std::future::Future;
use std::pin::pin;
use std::task::{Context, Poll, Waker};

use centelha_supabase::{
    Account, AccountApi, AccountRead, AdminApi, AdminRead, DELETE_MY_AGAIN_TITLE, DELETE_MY_TITLE,
    Deleted, OTHER_ACCOUNT_TEXT,
};
use centelha_telas::{UNREACHABLE_TEXT, admin, conta, login_url};

const BASE: &str = "/centelha/";

fn run<F: Future>(f: F) -> F::Output {
    let mut f = pin!(f);
    let mut cx = Context::from_waker(Waker::noop());
    match f.as_mut().poll(&mut cx) {
        Poll::Ready(v) => v,
        Poll::Pending => panic!("o futuro esperou"),
    }
}

/// A página de mentira das duas telas: anota cada pedido e responde às confirmações na ordem dada.
#[derive(Default)]
struct FakePage {
    log: RefCell<Vec<String>>,
    answers: RefCell<Vec<bool>>,
}

impl FakePage {
    fn answering(answers: &[bool]) -> Self {
        Self {
            answers: RefCell::new(answers.iter().rev().copied().collect()),
            ..Self::default()
        }
    }
    fn note(&self, s: String) {
        self.log.borrow_mut().push(s);
    }
    fn log(&self) -> Vec<String> {
        self.log.borrow().clone()
    }
    fn answer(&self, title: &str, text: &str, ok: &str) -> bool {
        self.note(format!("confirma {title} | {text} | {ok}"));
        self.answers
            .borrow_mut()
            .pop()
            .expect("uma confirmação a mais")
    }
}

impl conta::Page for FakePage {
    fn show_content(&self, email: &str, admin: bool) {
        self.note(format!("conta {email} admin={admin}"));
    }
    fn loading_failed(&self, text: &str) {
        self.note(format!("falhou {text}"));
    }
    fn say(&self, text: &str, error: bool) {
        self.note(format!("diz {text} erro={error}"));
    }
    fn set_busy(&self, busy: bool) {
        self.note(format!("ocupado={busy}"));
    }
    async fn confirm(&self, title: &str, text: &str, ok: &str) -> bool {
        self.answer(title, text, ok)
    }
    async fn error(&self, text: &str) {
        self.note(format!("erro {text}"));
    }
    fn reload(&self) {
        self.note("recarrega".to_owned());
    }
    fn go(&self, url: &str) {
        self.note(format!("vai {url}"));
    }
    fn replace(&self, url: &str) {
        self.note(format!("troca {url}"));
    }
    fn here(&self) -> String {
        "/centelha/conta/".to_owned()
    }
}

impl admin::Page for FakePage {
    fn go(&self, url: &str) {
        self.note(format!("vai {url}"));
    }
    fn show_denied(&self) {
        self.note("negado".to_owned());
    }
    fn show_content(&self) {
        self.note("lista".to_owned());
    }
    fn loading_failed(&self, text: &str) {
        self.note(format!("falhou {text}"));
    }
    fn set_table(&self, html: &str) {
        self.note(format!("tabela {html}"));
    }
    fn set_busy(&self, busy: bool) {
        self.note(format!("excluir ocupados={busy}"));
    }
    async fn confirm(&self, title: &str, text: &str, ok: &str) -> bool {
        self.answer(title, text, ok)
    }
    async fn error(&self, text: &str) {
        self.note(format!("erro {text}"));
    }
    fn date(&self, iso: &str) -> String {
        iso.get(..10).unwrap_or_default().to_owned()
    }
    fn replace(&self, url: &str) {
        self.note(format!("troca {url}"));
    }
    fn here(&self) -> String {
        "/centelha/admin/".to_owned()
    }
}

/// A API de mentira: respostas prontas e a conta dos pedidos.
struct FakeApi {
    account: AccountRead,
    admin: RefCell<Vec<AdminRead>>,
    deleted: Deleted,
    deletes: RefCell<Vec<String>>,
    signed_out: Cell<bool>,
}

impl FakeApi {
    fn new(account: AccountRead, deleted: Deleted) -> Self {
        Self {
            account,
            admin: RefCell::new(Vec::new()),
            deleted,
            deletes: RefCell::new(Vec::new()),
            signed_out: Cell::new(false),
        }
    }
    fn admin(reads: Vec<AdminRead>, deleted: Deleted) -> Self {
        let api = Self::new(AccountRead::NoSession, deleted);
        *api.admin.borrow_mut() = reads.into_iter().rev().collect();
        api
    }
}

impl AccountApi for FakeApi {
    async fn read_account(&self) -> AccountRead {
        self.account.clone()
    }
    async fn delete_my_account(&self, user_id: &str) -> Deleted {
        self.deletes.borrow_mut().push(format!("eu {user_id}"));
        self.deleted.clone()
    }
    async fn sign_out_if_current(&self, user_id: &str) {
        assert_eq!(user_id, "u1");
        self.signed_out.set(true);
    }
}

impl AdminApi for FakeApi {
    async fn read_admin(&self) -> AdminRead {
        self.admin.borrow_mut().pop().expect("uma leitura a mais")
    }
    async fn delete_account(&self, user_id: &str) -> Deleted {
        self.deletes.borrow_mut().push(user_id.to_owned());
        self.deleted.clone()
    }
}

fn ready(admin: bool) -> AccountRead {
    AccountRead::Ready {
        user_id: "u1".to_owned(),
        email: "ana@exemplo.com".to_owned(),
        is_admin: admin,
    }
}

fn account(id: &str, name: &str, email: &str, admin: bool) -> Account {
    serde_json::from_value(serde_json::json!({
        "id": id, "nome": name, "email": email, "is_admin": admin, "criado_em": "2026-12-01T13:00:00+00:00"
    }))
    .expect("a conta se lê")
}

// ------------------------------------------------------------ conta/

#[test]
fn the_account_page_shows_the_email_and_the_admin_link_only_for_admins() {
    for admin in [false, true] {
        let page = FakePage::default();
        let api = FakeApi::new(ready(admin), Deleted::Done("u1".to_owned()));
        assert_eq!(run(conta::load(&page, &api, BASE)).as_deref(), Some("u1"));
        assert_eq!(page.log(), [format!("conta ana@exemplo.com admin={admin}")]);
    }
}

#[test]
fn the_account_page_without_session_or_network() {
    let page = FakePage::default();
    let api = FakeApi::new(AccountRead::NoSession, Deleted::Done("u1".to_owned()));
    assert_eq!(run(conta::load(&page, &api, BASE)), None);
    assert_eq!(
        page.log(),
        [format!("troca {}", login_url(BASE, "/centelha/conta/"))]
    );

    let page = FakePage::default();
    let api = FakeApi::new(AccountRead::Unreachable, Deleted::Done("u1".to_owned()));
    assert_eq!(run(conta::load(&page, &api, BASE)), None);
    assert_eq!(page.log(), [format!("falhou {UNREACHABLE_TEXT}")]);
}

#[test]
fn deleting_my_account_asks_twice_then_signs_out_and_goes_home() {
    let page = FakePage::answering(&[true, true]);
    let api = FakeApi::new(ready(false), Deleted::Done("u1".to_owned()));
    run(conta::delete(&page, &api, BASE, "u1"));
    assert_eq!(
        page.log(),
        [
            // o botão desliga no clique, antes das perguntas (o segundo clique enquanto o diálogo fecha não pede de novo)
            "ocupado=true",
            "confirma Excluir conta | Tem certeza que quer excluir sua conta? Não dá para desfazer. | Quero excluir",
            "confirma Última confirmação | Confirme mais uma vez: excluir definitivamente sua conta e seus dados? | Excluir definitivamente",
            "vai /centelha/",
        ]
    );
    assert_eq!(*api.deletes.borrow(), ["eu u1"]);
    assert!(api.signed_out.get());
}

#[test]
fn a_session_replaced_during_deletion_is_kept() {
    use centelha_conta_api::tables::SessionApi;
    use centelha_supabase::{
        Auth, Client, Config, Error, MemoryStorage, Request, Response, SessionStorage, Transport,
        storage_key,
    };

    struct SwitchAccount<'a> {
        storage: &'a MemoryStorage,
        key: &'a str,
        replacement: &'a str,
    }
    impl Transport for SwitchAccount<'_> {
        async fn send(&self, request: Request) -> Result<Response, Error> {
            assert!(request.url.ends_with("/rpc/excluir_minha_conta"));
            self.storage.set(self.key, self.replacement);
            Ok(Response {
                status: 204,
                headers: Vec::new(),
                body: String::new(),
            })
        }
    }

    let config = Config::new("https://teste.exemplo.invalid", "anon");
    let key = storage_key(&config);
    let session = |id| {
        serde_json::json!({
            "user": {"id": id}, "access_token": id, "refresh_token": id, "expires_at": 3600
        })
        .to_string()
    };
    let auth = Auth::new(MemoryStorage::new());
    auth.storage().set(&key, &session("u1"));
    let other = session("u2");
    let client = Client::new(
        config,
        SwitchAccount {
            storage: auth.storage(),
            key: &key,
            replacement: &other,
        },
    );
    let api = SessionApi::new(&auth, &client, || 0);
    let page = FakePage::answering(&[true, true]);
    run(conta::delete(&page, &api, BASE, "u1"));
    assert_eq!(auth.storage().get(&key), Some(other));
    assert_eq!(
        page.log().last().map(String::as_str),
        Some("vai /centelha/")
    );
}

#[test]
fn either_no_stops_before_the_bank() {
    for answers in [&[false][..], &[true, false][..]] {
        let page = FakePage::answering(answers);
        let api = FakeApi::new(ready(false), Deleted::Done("u1".to_owned()));
        run(conta::delete(&page, &api, BASE, "u1"));
        assert!(api.deletes.borrow().is_empty());
        assert!(!api.signed_out.get());
        // o botão desliga, as confirmações, e o botão volta: nenhuma mensagem
        let log = page.log();
        assert_eq!(log.len(), answers.len() + 2);
        assert_eq!(log[0], "ocupado=true");
        assert!(log[1].contains(DELETE_MY_TITLE));
        if answers.len() == 2 {
            assert!(log[2].contains(DELETE_MY_AGAIN_TITLE));
        }
        assert_eq!(log.last().map(String::as_str), Some("ocupado=false"));
    }
}

#[test]
fn the_bank_refusing_keeps_the_account_and_says_why() {
    let page = FakePage::answering(&[true, true]);
    let api = FakeApi::new(
        ready(false),
        Deleted::Failed("Erro: nao autenticado".to_owned()),
    );
    run(conta::delete(&page, &api, BASE, "u1"));
    let log = page.log();
    assert_eq!(log[..1], ["ocupado=true"]);
    assert_eq!(
        log[3..],
        ["diz Erro: nao autenticado erro=true", "ocupado=false"]
    );
    assert!(!api.signed_out.get());

    let page = FakePage::answering(&[true, true]);
    let api = FakeApi::new(ready(false), Deleted::Unreachable);
    run(conta::delete(&page, &api, BASE, "u1"));
    assert!(
        page.log()
            .contains(&format!("diz {UNREACHABLE_TEXT} erro=true"))
    );

    let page = FakePage::answering(&[true, true]);
    let api = FakeApi::new(ready(false), Deleted::NoSession);
    run(conta::delete(&page, &api, BASE, "u1"));
    assert_eq!(
        page.log().last().map(String::as_str),
        Some(format!("troca {}", login_url(BASE, "/centelha/conta/")).as_str())
    );
}

// ------------------------------------------------------------ admin/

#[test]
fn not_admin_and_a_failing_eh_admin_both_get_restricted_access() {
    // a API de verdade devolve `NotAdmin` também quando o `eh_admin` falha (`Client::is_admin`)
    let page = FakePage::default();
    let api = FakeApi::admin(vec![AdminRead::NotAdmin], Deleted::Done("u1".to_owned()));
    assert_eq!(run(admin::load(&page, &api, BASE)), None);
    assert_eq!(page.log(), ["negado"]);
}

#[test]
fn the_admin_page_without_session_or_network() {
    let page = FakePage::default();
    let api = FakeApi::admin(vec![AdminRead::NoSession], Deleted::Done("u1".to_owned()));
    assert_eq!(run(admin::load(&page, &api, BASE)), None);
    assert_eq!(
        page.log(),
        [format!("troca {}", login_url(BASE, "/centelha/admin/"))]
    );
    let page = FakePage::default();
    let api = FakeApi::admin(vec![AdminRead::Unreachable], Deleted::Done("u1".to_owned()));
    assert_eq!(run(admin::load(&page, &api, BASE)), None);
    assert_eq!(page.log(), [format!("falhou {UNREACHABLE_TEXT}")]);
}

#[test]
fn the_table_has_one_row_per_account_with_you_and_the_star() {
    let rows = Ok(vec![
        account("u1", "Ana", "ana@exemplo.com", true),
        account("u2\"x", "<b>Bia</b>", "bia@exemplo.com", false),
    ]);
    let html = admin::table_html(&rows, "u1", |d| d.get(..10).unwrap_or_default().to_owned());
    assert_eq!(
        html,
        "<thead><tr><th>Nome</th><th>E-mail</th><th>Criada</th><th>Admin</th><th>Ações</th></tr></thead><tbody>\
<tr data-uid=\"u1\" data-label=\"ana@exemplo.com\"><td>Ana</td><td>ana@exemplo.com <span class=\"muted\">(você)</span></td><td class=\"muted\">2026-12-01</td><td>★</td><td class=\"acoes\"><button type=\"button\" class=\"btn mini perigo\" data-act=\"excluir\">Excluir</button></td></tr>\
<tr data-uid=\"u2&quot;x\" data-label=\"bia@exemplo.com\"><td>&lt;b&gt;Bia&lt;/b&gt;</td><td>bia@exemplo.com</td><td class=\"muted\">2026-12-01</td><td></td><td class=\"acoes\"><button type=\"button\" class=\"btn mini perigo\" data-act=\"excluir\">Excluir</button></td></tr></tbody>"
    );
    // sem "Definir senha" (R41)
    assert!(!html.contains("senha"));
    assert_eq!(
        admin::table_html(&Err("permission <denied>".to_owned()), "u1", |_| {
            String::new()
        }),
        "<tr><td class=\"erro\">permission &lt;denied&gt;</td></tr>"
    );
}

#[test]
fn admin_deletes_after_confirming_and_reads_the_list_again() {
    let first = AdminRead::Ready {
        user_id: "u1".to_owned(),
        accounts: Ok(vec![account("u2", "Bia", "bia@exemplo.com", false)]),
    };
    let after = AdminRead::Ready {
        user_id: "u1".to_owned(),
        accounts: Ok(Vec::new()),
    };
    let page = FakePage::answering(&[true]);
    let api = FakeApi::admin(vec![first, after], Deleted::Done("u1".to_owned()));
    assert_eq!(run(admin::load(&page, &api, BASE)).as_deref(), Some("u1"));
    assert!(run(admin::delete(
        &page,
        &api,
        BASE,
        "u2",
        "bia@exemplo.com",
        || page.note("remove u2".to_owned()),
    )));
    assert_eq!(*api.deletes.borrow(), ["u2"]);
    let log = page.log();
    assert_eq!(
        log[2..6],
        [
            "excluir ocupados=true",
            "confirma Excluir conta | Excluir a conta bia@exemplo.com e todos os dados dela? | Excluir",
            "remove u2",
            "lista",
        ]
    );
    assert!(log[6].starts_with("tabela <thead>") && !log[6].contains("data-uid"));
}

#[test]
fn deleting_the_admins_own_row_signs_out_and_goes_home() {
    let page = FakePage::answering(&[true]);
    let api = FakeApi::admin(Vec::new(), Deleted::Done("u1".to_owned()));
    assert!(!run(admin::delete(&page, &api, BASE, "u1", "Ana", || {})));
    assert!(api.signed_out.get());
    assert_eq!(
        page.log().last().map(String::as_str),
        Some("vai /centelha/")
    );
}

#[test]
fn confirmation_uses_the_name_then_the_id_without_an_email() {
    for (name, label) in [("Ana", "Ana"), ("", "u1")] {
        let rows = Ok(vec![account("u1", name, "", false)]);
        let html = admin::table_html(&rows, "u1", str::to_owned);
        assert!(html.contains(&format!("data-label=\"{label}\"")));
    }
}

#[test]
fn admin_cancelling_or_the_bank_refusing() {
    let page = FakePage::answering(&[false]);
    let api = FakeApi::admin(Vec::new(), Deleted::Done("u1".to_owned()));
    assert!(!run(admin::delete(
        &page,
        &api,
        BASE,
        "u2",
        "bia@exemplo.com",
        || page.note("remove u2".to_owned()),
    )));
    assert!(api.deletes.borrow().is_empty());
    // o "Cancelar" devolve o botão
    assert_eq!(
        page.log().last().map(String::as_str),
        Some("excluir ocupados=false")
    );

    let page = FakePage::answering(&[true]);
    let api = FakeApi::admin(
        Vec::new(),
        Deleted::Failed("Erro: nao permitido".to_owned()),
    );
    assert!(!run(admin::delete(
        &page,
        &api,
        BASE,
        "u2",
        "bia@exemplo.com",
        || page.note("remove u2".to_owned()),
    )));
    assert_eq!(
        page.log(),
        [
            "excluir ocupados=true",
            "confirma Excluir conta | Excluir a conta bia@exemplo.com e todos os dados dela? | Excluir",
            "excluir ocupados=false",
            "erro Erro: nao permitido",
        ]
    );
}

// ------------------------------------------------------------ tarefa 125

#[test]
fn another_account_in_the_session_deletes_nothing_and_reloads() {
    // a API de verdade devolve `OtherAccount` sem pedir nada quando a sessão já não é da conta mostrada
    let page = FakePage::answering(&[true, true]);
    let api = FakeApi::new(ready(false), Deleted::OtherAccount);
    run(conta::delete(&page, &api, BASE, "u1"));
    // o id mostrado é o que vai à API
    assert_eq!(*api.deletes.borrow(), ["eu u1"]);
    assert!(!api.signed_out.get());
    let log = page.log();
    assert_eq!(
        log[3..],
        [format!("erro {OTHER_ACCOUNT_TEXT}"), "recarrega".to_owned()]
    );
}

#[test]
fn the_reread_after_deleting_that_is_denied_or_unreachable() {
    let first = || AdminRead::Ready {
        user_id: "u1".to_owned(),
        accounts: Ok(vec![account("u2", "Bia", "bia@exemplo.com", false)]),
    };
    // o `eh_admin` falhou: "Acesso restrito." (que esconde a lista)
    let page = FakePage::answering(&[true]);
    let api = FakeApi::admin(
        vec![first(), AdminRead::NotAdmin],
        Deleted::Done("u1".to_owned()),
    );
    run(admin::load(&page, &api, BASE));
    assert!(!run(admin::delete(
        &page,
        &api,
        BASE,
        "u2",
        "bia@exemplo.com",
        || page.note("remove u2".to_owned()),
    )));
    assert_eq!(page.log().last().map(String::as_str), Some("negado"));
    // sem rede: os botões voltam e o aviso vai pelo diálogo
    let page = FakePage::answering(&[true]);
    let api = FakeApi::admin(
        vec![first(), AdminRead::Unreachable],
        Deleted::Done("u1".to_owned()),
    );
    run(admin::load(&page, &api, BASE));
    assert!(!run(admin::delete(
        &page,
        &api,
        BASE,
        "u2",
        "bia@exemplo.com",
        || page.note("remove u2".to_owned()),
    )));
    assert_eq!(
        page.log()[2..],
        [
            "excluir ocupados=true".to_owned(),
            "confirma Excluir conta | Excluir a conta bia@exemplo.com e todos os dados dela? | Excluir".to_owned(),
            "remove u2".to_owned(),
            "excluir ocupados=false".to_owned(),
            format!("erro {UNREACHABLE_TEXT}"),
        ]
    );
}
