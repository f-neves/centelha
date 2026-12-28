//! `conta/` e `admin/` (tarefa 106) pelo pacote da conta, com transporte de mentira: os pedidos de cada passo, o
//! `eh_admin` que falha ou não responde `true` (não admin, R22), a recusa do banco e o sair depois de excluir.
//! Nada aqui fala com o banco de verdade.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "arquivo de teste: a falha do teste é o aviso"
)]

use std::cell::RefCell;
use std::collections::HashMap;
use std::future::Future;
use std::pin::pin;
use std::rc::Rc;
use std::task::{Context, Poll, Waker};

use centelha_conta_api::tables::SessionApi;
use centelha_supabase::{
    AccountApi, AccountRead, AdminApi, AdminRead, AdminSet, Auth, Client, Config, Deleted, Error,
    MemoryStorage, Request, Response, SessionStorage, Transport, storage_key,
};
use serde_json::{Value, json};

const URL: &str = "https://abcd.exemplo.invalid";
const NOW: i64 = 1_800_000_000_000;
const USER: &str = "00000000-0000-4000-8000-000000000106";

fn block_on<F: Future>(f: F) -> F::Output {
    let mut f = pin!(f);
    let mut cx = Context::from_waker(Waker::noop());
    loop {
        if let Poll::Ready(v) = f.as_mut().poll(&mut cx) {
            return v;
        }
    }
}

#[derive(Clone)]
struct Shared(Rc<MemoryStorage>);

impl SessionStorage for Shared {
    fn get(&self, key: &str) -> Option<String> {
        self.0.get(key)
    }
    fn set(&self, key: &str, value: &str) {
        self.0.set(key, value);
    }
    fn remove(&self, key: &str) {
        self.0.remove(key);
    }
}

fn route(r: &Request) -> String {
    let u = r.url.as_str();
    if let Some(rest) = u.strip_prefix(&format!("{URL}/rest/v1/rpc/")) {
        return rest.to_owned();
    }
    if u.contains("/auth/v1/logout") {
        return "logout".to_owned();
    }
    if u.contains("/auth/v1/token") {
        return "token".to_owned();
    }
    panic!("pedido desconhecido: {} {u}", r.method.as_str())
}

/// As respostas de cada rota (`{"status", "json"}` ou `{"network": true}`) e os pedidos feitos.
struct Script {
    replies: HashMap<&'static str, Value>,
    requests: RefCell<Vec<Request>>,
    session_during_delete: Option<(Shared, String)>,
}

impl Script {
    fn new(replies: &[(&'static str, Value)]) -> Self {
        Script {
            replies: replies.iter().cloned().collect(),
            requests: RefCell::new(Vec::new()),
            session_during_delete: None,
        }
    }
    fn routes(&self) -> Vec<String> {
        self.requests.borrow().iter().map(route).collect()
    }
}

impl Transport for &Script {
    async fn send(&self, request: Request) -> Result<Response, Error> {
        let key = route(&request);
        self.requests.borrow_mut().push(request);
        if key == "excluir_minha_conta"
            && let Some((storage, session)) = &self.session_during_delete
        {
            storage.set(&storage_key(&config()), session);
        }
        let r = self
            .replies
            .get(key.as_str())
            .cloned()
            .unwrap_or_else(|| json!({"status": 599, "json": {"message": "fora do cenário"}}));
        if r["network"] == json!(true) {
            return Err(Error::Transport {
                name: "TypeError".into(),
                message: "Failed to fetch".into(),
            });
        }
        Ok(Response {
            status: u16::try_from(r["status"].as_u64().unwrap()).unwrap(),
            headers: Vec::new(),
            body: r["json"].to_string(),
        })
    }
}

fn config() -> Config {
    Config::new(URL, "anon-de-teste")
}

fn stored() -> String {
    json!({
        "access_token": "acesso-de-teste",
        "token_type": "bearer",
        "expires_in": 3600,
        "expires_at": NOW / 1000 + 3600,
        "refresh_token": "renovacao-de-teste",
        "user": {"id": USER, "email": "ana@exemplo.invalid"},
    })
    .to_string()
}

fn storage(logged: bool) -> Shared {
    let s = Shared(Rc::new(MemoryStorage::new()));
    if logged {
        s.set(&storage_key(&config()), &stored());
    }
    s
}

fn now() -> i64 {
    NOW
}

fn ok(v: Value) -> Value {
    json!({"status": 200, "json": v})
}

fn refused(message: &str) -> Value {
    json!({"status": 400, "json": {"code": "P0001", "message": message}})
}

/// Roda `f` com um `SessionApi` sobre o cenário e o armazenamento dados.
fn with_api<R>(
    script: &Script,
    s: &Shared,
    f: impl AsyncFnOnce(&SessionApi<'_, &Script, Shared>) -> R,
) -> R {
    let auth = Auth::new(s.clone());
    let client = Client::new(config(), script);
    let api = SessionApi::new(&auth, &client, now);
    block_on(f(&api))
}

#[test]
fn the_account_reads_the_email_and_asks_eh_admin_once() {
    for (reply, admin) in [
        (ok(json!(true)), true),
        (ok(json!(false)), false),
        (ok(json!(null)), false),
        (refused("boom"), false),
        (json!({"network": true}), false),
    ] {
        let script = Script::new(&[("eh_admin", reply)]);
        let read = with_api(&script, &storage(true), async |a| a.read_account().await);
        assert_eq!(
            read,
            AccountRead::Ready {
                user_id: USER.to_owned(),
                email: "ana@exemplo.invalid".to_owned(),
                is_admin: admin
            }
        );
        assert_eq!(script.routes(), ["eh_admin"]);
    }
}

#[test]
fn without_a_session_nothing_is_asked() {
    let script = Script::new(&[]);
    let s = storage(false);
    assert_eq!(
        with_api(&script, &s, async |a| a.read_account().await),
        AccountRead::NoSession
    );
    assert_eq!(
        with_api(&script, &s, async |a| a.read_admin().await),
        AdminRead::NoSession
    );
    assert_eq!(
        with_api(&script, &s, async |a| a.delete_my_account(USER).await),
        Deleted::NoSession
    );
    assert!(script.routes().is_empty());
}

#[test]
fn deleting_my_account_then_signing_out_clears_the_session() {
    let script = Script::new(&[
        ("excluir_minha_conta", json!({"status": 204, "json": null})),
        // a conta já não existe: o servidor responde 404 ao sair, e a sessão daqui acaba igual
        (
            "logout",
            json!({"status": 404, "json": {"message": "User not found"}}),
        ),
    ]);
    let s = storage(true);
    let done = with_api(&script, &s, async |a| {
        let d = a.delete_my_account(USER).await;
        a.sign_out_if_current(USER).await;
        d
    });
    assert_eq!(done, Deleted::Done(USER.to_owned()));
    assert_eq!(script.routes(), ["excluir_minha_conta", "logout"]);
    assert_eq!(s.get(&storage_key(&config())), None);
    let r = &script.requests.borrow()[0];
    assert_eq!(r.method.as_str(), "POST");
    // o rpc sem argumentos manda um objeto vazio (`Mutation::rpc` com `None`)
    assert_eq!(r.body.as_deref(), Some("{}"));
}

#[test]
fn a_session_replaced_during_deletion_is_kept() {
    let s = storage(true);
    let mut other: Value = serde_json::from_str(&stored()).unwrap();
    other["user"] = json!({"id": "u2", "email": "bia@exemplo.invalid"});
    other["access_token"] = json!("acesso-bia");
    other["refresh_token"] = json!("renovacao-bia");
    let other = other.to_string();
    let mut script = Script::new(&[("excluir_minha_conta", json!({"status": 204, "json": null}))]);
    script.session_during_delete = Some((s.clone(), other.clone()));
    with_api(&script, &s, async |a| {
        assert_eq!(
            a.delete_my_account(USER).await,
            Deleted::Done(USER.to_owned())
        );
        a.sign_out_if_current(USER).await;
    });
    assert_eq!(script.routes(), ["excluir_minha_conta"]);
    assert_eq!(s.get(&storage_key(&config())), Some(other));
}

#[test]
fn the_bank_refusing_to_delete_is_said_as_the_site_says_it() {
    let script = Script::new(&[("excluir_minha_conta", refused("nao autenticado"))]);
    let s = storage(true);
    assert_eq!(
        with_api(&script, &s, async |a| a.delete_my_account(USER).await),
        Deleted::Failed("Erro: nao autenticado".to_owned())
    );
    // a sessão fica
    assert!(s.get(&storage_key(&config())).is_some());
}

#[test]
fn admin_opens_only_when_eh_admin_says_true() {
    // não admin e `eh_admin` falhando: nem pede a lista
    for reply in [ok(json!(false)), refused("boom"), json!({"network": true})] {
        let script = Script::new(&[("eh_admin", reply)]);
        assert_eq!(
            with_api(&script, &storage(true), async |a| a.read_admin().await),
            AdminRead::NotAdmin
        );
        assert_eq!(script.routes(), ["eh_admin"]);
    }
    let rows = json!([
        {"id": USER, "nome": "Ana", "email": "ana@exemplo.invalid", "is_admin": true, "criado_em": "2026-12-01T13:00:00+00:00"},
        // o `nome` vem com `coalesce(p.nome, '')`: a conta sem nome no perfil chega vazia; o `email` e o `criado_em`
        // podem vir nulos
        {"id": "u2", "nome": "", "email": null, "is_admin": false, "criado_em": null},
    ]);
    let script = Script::new(&[
        ("eh_admin", ok(json!(true))),
        ("admin_listar_contas", ok(rows)),
        ("admin_conta_dona", ok(json!("u-dona"))),
    ]);
    let AdminRead::Ready {
        user_id,
        owner,
        accounts,
    } = with_api(&script, &storage(true), async |a| a.read_admin().await)
    else {
        panic!("admin")
    };
    assert_eq!((user_id.as_str(), owner.as_deref()), (USER, Some("u-dona")));
    let accounts = accounts.unwrap();
    assert_eq!(accounts.len(), 2);
    assert_eq!(
        (accounts[1].email.as_str(), accounts[1].created_at.as_str()),
        ("", "")
    );
    assert_eq!(
        script.routes(),
        ["eh_admin", "admin_listar_contas", "admin_conta_dona"]
    );
}

#[test]
fn without_the_owner_function_the_list_opens_the_same() {
    // o banco sem a função, o nulo, e a rede que cai só nela
    for reply in [
        refused(
            "Could not find the function public.admin_conta_dona without parameters in the schema cache",
        ),
        ok(json!(null)),
        json!({"network": true}),
    ] {
        let script = Script::new(&[
            ("eh_admin", ok(json!(true))),
            ("admin_listar_contas", ok(json!([]))),
            ("admin_conta_dona", reply),
        ]);
        assert_eq!(
            with_api(&script, &storage(true), async |a| a.read_admin().await),
            AdminRead::Ready {
                user_id: USER.to_owned(),
                owner: None,
                accounts: Ok(Vec::new()),
            }
        );
    }
}

#[test]
fn deleting_an_admin_the_bank_keeps_says_why_in_words() {
    for (code, want) in [
        (
            "conta_dona",
            "Esta é a conta dona do site: ninguém tira o admin dela nem a exclui.",
        ),
        (
            "ultimo_admin",
            "Esta é a única conta de admin: promova outra antes.",
        ),
    ] {
        let script = Script::new(&[
            ("admin_excluir_conta", refused(code)),
            ("excluir_minha_conta", refused(code)),
        ]);
        let s = storage(true);
        let said = Deleted::Failed(want.to_owned());
        assert_eq!(
            with_api(&script, &s, async |a| a.delete_account("u2").await),
            said
        );
        assert_eq!(
            with_api(&script, &s, async |a| a.delete_my_account(USER).await),
            said
        );
    }
}

#[test]
fn admin_list_refused_and_delete_refused() {
    let script = Script::new(&[
        ("eh_admin", ok(json!(true))),
        ("admin_listar_contas", refused("permission denied")),
        ("admin_excluir_conta", refused("nao permitido")),
    ]);
    let s = storage(true);
    let read = with_api(&script, &s, async |a| a.read_admin().await);
    assert_eq!(
        read,
        AdminRead::Ready {
            user_id: USER.to_owned(),
            owner: None,
            accounts: Err("permission denied".to_owned())
        }
    );
    assert_eq!(
        with_api(&script, &s, async |a| a.delete_account("u2").await),
        Deleted::Failed("Erro: nao permitido".to_owned())
    );
    let reqs = script.requests.borrow();
    let last = reqs.last().unwrap();
    assert!(last.url.ends_with("/rest/v1/rpc/admin_excluir_conta"));
    let body: Value = serde_json::from_str(last.body.as_deref().unwrap()).unwrap();
    assert_eq!(body, json!({"p_uid": "u2"}));
}

#[test]
fn setting_an_admin_goes_with_both_fields_and_the_refusals_are_in_words() {
    let s = storage(true);
    let script = Script::new(&[("admin_definir_admin", ok(json!(false)))]);
    // `false`: a conta já era assim, e não é erro
    assert_eq!(
        with_api(&script, &s, async |a| a.set_admin(USER, "u2", true).await),
        AdminSet::Done
    );
    let body: Value = serde_json::from_str(
        script
            .requests
            .borrow()
            .last()
            .unwrap()
            .body
            .as_deref()
            .unwrap(),
    )
    .unwrap();
    assert_eq!(body, json!({ "p_uid": "u2", "p_admin": true }));
    for (code, want) in [
        ("sem_permissao", "Só um admin pode fazer isso."),
        (
            "ultimo_admin",
            "Esta é a única conta de admin: promova outra antes.",
        ),
        (
            "a_si_mesmo",
            "Você não pode tirar o próprio admin: peça a outro admin.",
        ),
        (
            "conta_dona",
            "Esta é a conta dona do site: ninguém tira o admin dela nem a exclui.",
        ),
        ("conta_inexistente", "Essa conta não existe mais."),
        ("pedido_invalido", "Erro: pedido_invalido"),
        (
            "Could not find the function public.admin_definir_admin(p_admin, p_uid) in the schema cache",
            "O banco ainda não deixa mudar quem é admin.",
        ),
    ] {
        let script = Script::new(&[("admin_definir_admin", refused(code))]);
        assert_eq!(
            with_api(&script, &s, async |a| a.set_admin(USER, "u2", false).await),
            AdminSet::Failed(want.to_owned())
        );
    }
    // a lista era de outra conta: nada é pedido
    let script = Script::new(&[]);
    assert_eq!(
        with_api(&script, &s, async |a| a
            .set_admin("u-outra", "u2", true)
            .await),
        AdminSet::OtherAccount
    );
    assert!(script.routes().is_empty());
}

#[test]
fn a_session_of_another_account_deletes_nothing() {
    // a página mostrou a conta `u-outra`; a sessão de agora é de `USER` (outra aba entrou noutra conta)
    let script = Script::new(&[]);
    let s = storage(true);
    assert_eq!(
        with_api(&script, &s, async |a| a.delete_my_account("u-outra").await),
        Deleted::OtherAccount
    );
    assert!(script.routes().is_empty());
}

#[test]
fn a_null_id_or_is_admin_is_an_error_not_an_empty_row() {
    for row in [
        json!({"id": null, "nome": "", "email": "x@exemplo.invalid", "is_admin": false, "criado_em": null}),
        json!({"id": "u2", "nome": "", "email": "x@exemplo.invalid", "is_admin": null, "criado_em": null}),
        json!({"id": "u2", "nome": null, "email": "x@exemplo.invalid", "is_admin": false, "criado_em": null}),
    ] {
        let script = Script::new(&[
            ("eh_admin", ok(json!(true))),
            ("admin_listar_contas", ok(json!([row]))),
        ]);
        let AdminRead::Ready { accounts, .. } =
            with_api(&script, &storage(true), async |a| a.read_admin().await)
        else {
            panic!("admin")
        };
        assert!(accounts.is_err(), "{row}");
    }
}
