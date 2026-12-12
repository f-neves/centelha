//! Abrir a mesa pelo pacote da conta (tarefa 130): sem o `?id=`, o aviso "Mesa não informada" vem antes da
//! sessão, com ou sem ela, como no `abrirMesa` do site atual; com o `?id=` e sem sessão, a entrada. Sem rede: o
//! transporte falha o teste se for chamado.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "arquivo de teste: a falha do teste é o aviso"
)]

use std::cell::RefCell;
use std::future::Future;
use std::pin::pin;
use std::task::{Context, Poll, Waker};

use centelha_conta_api::table::TableSessionApi;
use centelha_supabase::{
    Auth, Client, Config, Error, MemoryStorage, NO_TABLE_TEXT, NameCache, Request, Response,
    SessionStorage, TableApi, TableOpened, Transport, storage_key,
};
use serde_json::json;

const NOW: i64 = 1_800_000_000_000;

fn block_on<F: Future>(f: F) -> F::Output {
    let mut f = pin!(f);
    let mut cx = Context::from_waker(Waker::noop());
    loop {
        if let Poll::Ready(v) = f.as_mut().poll(&mut cx) {
            return v;
        }
    }
}

/// Nenhum pedido pode sair.
struct NoNetwork;

impl Transport for NoNetwork {
    async fn send(&self, request: Request) -> Result<Response, Error> {
        panic!("pedido inesperado: {:?} {}", request.method, request.url)
    }
}

fn config() -> Config {
    Config::new("https://abcd.exemplo.invalid", "anon-de-teste")
}

fn open(session: bool, id: Option<&str>) -> TableOpened {
    let storage = MemoryStorage::new();
    if session {
        let stored = json!({
            "access_token": "acesso-de-teste",
            "token_type": "bearer",
            "expires_in": 3600,
            "expires_at": NOW / 1000 + 3600,
            "refresh_token": "renovacao-de-teste",
            "user": {"id": "u1", "email": "ana@exemplo.invalid"},
        });
        storage.set(&storage_key(&config()), &stored.to_string());
    }
    let auth = Auth::new(storage);
    let client = Client::new(config(), NoNetwork);
    let names = RefCell::new(NameCache::default());
    let api = TableSessionApi::new(&auth, &client, || NOW, &names);
    block_on(api.open_table(id, "escudo"))
}

#[test]
fn without_id_the_notice_comes_before_the_session() {
    for session in [false, true] {
        for id in [None, Some("")] {
            match open(session, id) {
                TableOpened::Failed(text) => {
                    assert_eq!(text, NO_TABLE_TEXT, "sessão {session}, id {id:?}")
                }
                other => panic!("sessão {session}, id {id:?}: {other:?}"),
            }
        }
    }
}

#[test]
fn with_id_and_no_session_goes_to_sign_in() {
    assert!(matches!(open(false, Some("m1")), TableOpened::NoSession));
}
