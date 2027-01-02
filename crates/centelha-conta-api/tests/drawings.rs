//! Os desenhos de mapa pela sessão da conta (ADR 0023): o banco que não responde não prende a tela, e a falha diz que pode ter
//! gravado.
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

use centelha_conta_api::combats::{ANSWER_MS, OPEN_MS};
use centelha_conta_api::drawings::{IMAGE_MS, TEXT_MS};
use centelha_conta_api::tables::SessionApi;
use centelha_supabase::{
    Auth, Client, Config, DrawingError, DrawingFault, DrawingsApi, Error, GuideApi, GuideError,
    GuideFault, MemoryStorage, Remote, Request, Response, SessionStorage, Transport, storage_key,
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

/// A falha de um pedido que o banco nunca respondeu.
fn late<R>(out: (Remote<Result<R, DrawingError>>, Vec<f64>)) -> (DrawingFault, Vec<f64>) {
    match out.0 {
        Remote::Ready(Err(e)) => (e.fault, out.1),
        _ => panic!("o pedido não devia ter resposta"),
    }
}

#[test]
fn a_bank_that_never_answers_lets_go_and_may_have_kept_it() {
    let short = (DrawingFault::Unsure, vec![ANSWER_MS]);
    let long = (DrawingFault::Unsure, vec![TEXT_MS]);
    assert_eq!(late(with(None, async |a| a.drawings("m1").await)), short);
    assert_eq!(late(with(None, async |a| a.drawing("d1").await)), long);
    assert_eq!(
        late(with(None, async |a| a
            .create_drawing("m1", "d1", "Ponte", "{}")
            .await)),
        long
    );
    assert_eq!(
        late(with(None, async |a| a.save_drawing("d1", 1, "{}").await)),
        long
    );
    assert_eq!(
        late(with(None, async |a| a.rename_drawing("d1", "Torre").await)),
        short
    );
    assert_eq!(
        late(with(None, async |a| a.delete_drawing("d1").await)),
        short
    );
    let (new, waits) = with(None, async |a| {
        a.new_drawn_combat("m1", "Ponte", "{}").await
    });
    assert!(matches!(new, Remote::Ready(Err(no)) if no.maybe));
    assert_eq!(waits, [OPEN_MS]);
}

#[test]
fn an_answer_in_time_is_the_answer() {
    let (list, _) = with(Some("[]"), async |a| a.drawings("m1").await);
    assert!(matches!(list, Remote::Ready(Ok(rows)) if rows.is_empty()));
}

#[test]
fn the_image_has_its_own_time_and_may_have_arrived() {
    let fault = |out: Result<(), GuideError>| out.unwrap_err().fault;
    let (sent, waits) = with(None, async |a| a.send_guide("m1", "f1", b"x").await);
    let (read, more) = with(None, async |a| a.read_guide("m1", "f1").await);
    let (Remote::Ready(sent), Remote::Ready(read)) = (sent, read) else {
        panic!("havia sessão");
    };
    assert_eq!(fault(sent), GuideFault::Unsure);
    assert_eq!(fault(read.map(|_| ())), GuideFault::Unsure);
    assert_eq!((waits, more), (vec![IMAGE_MS], vec![IMAGE_MS]));
    let (_, list) = with(None, async |a| a.guides("m1").await);
    let (_, gone) = with(None, async |a| a.delete_guide("m1", "f1").await);
    assert_eq!((list, gone), (vec![TEXT_MS], vec![TEXT_MS]));
}
