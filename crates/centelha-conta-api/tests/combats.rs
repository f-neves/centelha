//! Os combates da mesa pela sessão da conta (tarefa 145, F6a): o banco que não responde não prende a tela.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "arquivo de teste: a falha do teste é o aviso"
)]

use std::cell::RefCell;
use std::future::{Future, pending};
use std::pin::pin;
use std::task::{Context, Poll, Waker};

use centelha_conta_api::combats::{ANSWER_MS, LIST_LATE, OPEN_MS, WRITE_LATE};
use centelha_conta_api::tables::SessionApi;
use centelha_supabase::{
    Auth, Client, CombatsApi, Config, Error, MemoryStorage, Remote, Request, Response,
    SessionStorage, SharedCombatsApi, Transport, storage_key,
};
use serde_json::json;

const NOW: i64 = 1_800_000_000_000;

fn block_on<F: Future>(f: F) -> F::Output {
    let mut f = pin!(f);
    let mut cx = Context::from_waker(Waker::noop());
    for _ in 0..1000 {
        if let Poll::Ready(v) = f.as_mut().poll(&mut cx) {
            return v;
        }
    }
    panic!("o pedido ficou preso")
}

/// O banco: responde com o texto dado, ou nunca. Anota os prazos.
struct Bank {
    body: Option<&'static str>,
    waits: RefCell<Vec<f64>>,
}

impl Transport for Bank {
    async fn send(&self, _: Request) -> Result<Response, Error> {
        match self.body {
            Some(b) => Ok(Response {
                status: 200,
                headers: Vec::new(),
                body: b.to_owned(),
            }),
            None => pending().await,
        }
    }

    async fn sleep(&self, ms: f64) {
        self.waits.borrow_mut().push(ms);
    }
}

fn with<R>(
    body: Option<&'static str>,
    run: impl AsyncFnOnce(&SessionApi<'_, Bank, MemoryStorage>) -> R,
) -> (R, Vec<f64>) {
    let config = Config::new("https://abcd.exemplo.invalid", "anon-de-teste");
    let storage = MemoryStorage::new();
    let stored = json!({
        "access_token": "acesso-de-teste",
        "token_type": "bearer",
        "expires_in": 3600,
        "expires_at": NOW / 1000 + 3600,
        "refresh_token": "renovacao-de-teste",
        "user": {"id": "u1", "email": "ana@exemplo.invalid"},
    });
    storage.set(&storage_key(&config), &stored.to_string());
    let auth = Auth::new(storage);
    let client = Client::new(
        config,
        Bank {
            body,
            waits: RefCell::default(),
        },
    );
    let out = block_on(run(&SessionApi::new(&auth, &client, || NOW)));
    let waits = client.transport().waits.borrow().clone();
    (out, waits)
}

#[test]
fn a_bank_that_never_answers_lets_go_after_the_deadline() {
    let (list, waits) = with(None, async |api| api.combats("m1").await);
    assert!(matches!(list, Remote::Ready(Err(why)) if why == LIST_LATE));
    assert_eq!(waits, [ANSWER_MS]);
    let (end, waits) = with(None, async |api| api.end_combat("a", true).await);
    assert!(matches!(end, Remote::Ready(Err(why)) if why == WRITE_LATE));
    assert_eq!(waits, [ANSWER_MS]);
    let (show, waits) = with(None, async |api| api.show_combat("a", Some("Ponte")).await);
    assert!(matches!(show, Remote::Ready(Err(why)) if why == WRITE_LATE));
    assert_eq!(waits, [ANSWER_MS]);
    let (seen, waits) = with(None, async |api| api.shared_combats("m1").await);
    assert!(matches!(seen, Remote::Ready(Err(why)) if why == LIST_LATE));
    assert_eq!(waits, [ANSWER_MS]);
    let (new, waits) = with(None, async |api| api.new_combat("m1", "Sala", "{}").await);
    assert!(matches!(new, Remote::Ready(Err(no)) if no.maybe));
    assert_eq!(waits, [OPEN_MS]);
}

#[test]
fn an_answer_in_time_is_the_answer() {
    let (list, _) = with(Some("[]"), async |api| api.combats("m1").await);
    assert!(matches!(list, Remote::Ready(Ok(rows)) if rows.is_empty()));
    let (end, _) = with(Some(r#"{"encerrado_em":null}"#), async |api| {
        api.end_combat("a", false).await
    });
    assert!(matches!(end, Remote::Ready(Ok(()))));
}
