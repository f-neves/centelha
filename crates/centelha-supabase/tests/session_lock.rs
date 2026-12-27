//! A renovação da sessão uma por vez entre as abas, e o prazo da que fica pendurada. Sem rede e sem relógio.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "arquivo de teste: a falha do teste é o aviso"
)]

use std::cell::{Cell, RefCell};
use std::future::{Future, poll_fn};
use std::pin::pin;
use std::rc::Rc;
use std::task::{Context, Poll, Waker};

use centelha_supabase::{
    Auth, Client, Config, Error, Lock, MemoryStorage, NoSession, RENEW_MS, Request, Response,
    SessionStorage, SignOutError, StoredSession, Transport,
};
use serde_json::{Value, json};

const KEY: &str = "sb-abcd-auth-token";
const NOW: i64 = 1_800_000_000_000;

/// O armazenamento que as abas dividem.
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

/// O navegador e o servidor de duas abas.
struct Site {
    storage: Shared,
    /// O navegador tem `navigator.locks`?
    locks: bool,
    taken: Rc<Cell<bool>>,
    /// Quantas das próximas renovações ficam sem resposta.
    hangs: Cell<usize>,
    /// Os tokens de renovação que chegaram ao servidor.
    asked: RefCell<Vec<String>>,
    waits: RefCell<Vec<f64>>,
}

/// Cede a vez `n` vezes.
async fn turns(n: u32) {
    let mut left = n;
    poll_fn(|_| {
        if left == 0 {
            return Poll::Ready(());
        }
        left -= 1;
        Poll::Pending
    })
    .await;
}

impl Transport for &Site {
    async fn send(&self, request: Request) -> Result<Response, Error> {
        if request.url.contains("/logout") {
            turns(3).await;
            return Ok(Response {
                status: 204,
                headers: Vec::new(),
                body: String::new(),
            });
        }
        let body: Value = serde_json::from_str(&request.body.unwrap()).unwrap();
        let token = body["refresh_token"].as_str().unwrap().to_owned();
        self.asked.borrow_mut().push(token);
        if self.hangs.get() > 0 {
            self.hangs.set(self.hangs.get() - 1);
            std::future::pending::<()>().await;
        }
        turns(3).await;
        Ok(Response {
            status: 200,
            headers: Vec::new(),
            body: json!({"access_token": "novo", "refresh_token": "r2", "expires_in": 3600, "token_type": "bearer", "user": {"id": "u1"}}).to_string(),
        })
    }

    async fn sleep(&self, ms: f64) {
        self.waits.borrow_mut().push(ms);
        turns(50).await;
    }

    async fn lock(&self, name: &str) -> Lock {
        assert_eq!(name, "lock:sb-abcd-auth-token");
        if !self.locks {
            return Lock::default();
        }
        poll_fn(|_| {
            if self.taken.replace(true) {
                Poll::Pending
            } else {
                Poll::Ready(())
            }
        })
        .await;
        let taken = Rc::clone(&self.taken);
        Lock::new(move || taken.set(false))
    }
}

/// O site com uma sessão guardada que vence em `secs` segundos.
fn site(locks: bool, secs: i64) -> Site {
    let storage = Shared(Rc::new(MemoryStorage::new()));
    store(&storage, "r1", secs);
    Site {
        storage,
        locks,
        taken: Rc::default(),
        hangs: Cell::new(0),
        asked: RefCell::default(),
        waits: RefCell::default(),
    }
}

fn store(storage: &Shared, refresh_token: &str, secs: i64) {
    store_of(storage, "u1", refresh_token, secs);
}

fn store_of(storage: &Shared, user: &str, refresh_token: &str, secs: i64) {
    let session = json!({"access_token": "velho", "refresh_token": refresh_token, "expires_at": NOW / 1000 + secs, "token_type": "bearer", "user": {"id": user}});
    storage.set(KEY, &session.to_string());
}

type Got = Result<String, NoSession>;

/// Uma aba: a sessão que ela obtém, pelo token de renovação.
async fn tab(site: &Site) -> Got {
    let client = Client::new(
        Config::new("https://abcd.exemplo.invalid", "anon-de-teste"),
        site,
    );
    let auth = Auth::new(site.storage.clone());
    let session: StoredSession = auth.session(&client, NOW).await?;
    Ok(session.refresh_token().unwrap().to_owned())
}

/// Duas abas ao mesmo tempo.
fn both(site: &Site) -> [Got; 2] {
    let (mut a, mut b) = (pin!(tab(site)), pin!(tab(site)));
    let mut got = [None, None];
    let mut cx = Context::from_waker(Waker::noop());
    for _ in 0..1_000 {
        if got[0].is_none()
            && let Poll::Ready(v) = a.as_mut().poll(&mut cx)
        {
            got[0] = Some(v);
        }
        if got[1].is_none()
            && let Poll::Ready(v) = b.as_mut().poll(&mut cx)
        {
            got[1] = Some(v);
        }
    }
    got.map(|g| g.expect("uma aba ficou pendurada"))
}

fn one(site: &Site) -> Got {
    let mut f = pin!(tab(site));
    let mut cx = Context::from_waker(Waker::noop());
    for _ in 0..1_000 {
        if let Poll::Ready(v) = f.as_mut().poll(&mut cx) {
            return v;
        }
    }
    panic!("a aba ficou pendurada");
}

fn r(token: &str) -> Got {
    Ok(token.to_owned())
}

#[test]
fn two_tabs_spend_one_refresh_token() {
    let s = site(true, -10);
    assert_eq!(both(&s), [r("r2"), r("r2")]);
    assert_eq!(*s.asked.borrow(), ["r1"]);
    assert!(!s.taken.get());
}

#[test]
fn without_the_lock_the_second_one_is_discarded_as_before() {
    let s = site(false, -10);
    assert_eq!(both(&s), [r("r2"), Err(NoSession::Discarded)]);
    assert_eq!(*s.asked.borrow(), ["r1", "r1"]);
}

#[test]
fn a_hung_renewal_lets_go_and_the_next_one_reads_again() {
    let s = site(true, -10);
    s.hangs.set(1);
    // a que está com a vez não tem resposta, e a que espera por ela se solta também
    assert_eq!(both(&s)[0], Err(NoSession::Unreachable));
    assert!(s.waits.borrow().iter().all(|ms| *ms == RENEW_MS));
    assert!(!s.taken.get());

    // sem sessão nova guardada, o mesmo token sai de novo, sem os 60 segundos
    let s = site(true, -10);
    s.hangs.set(1);
    assert_eq!(one(&s), Err(NoSession::Unreachable));
    assert_eq!(one(&s), r("r2"));
    assert_eq!(*s.asked.borrow(), ["r1", "r1"]);

    // com a sessão que outra aba guardou, não sai pedido
    let s = site(true, -10);
    s.hangs.set(1);
    assert_eq!(one(&s), Err(NoSession::Unreachable));
    store(&s.storage, "r9", 3_600);
    assert_eq!(one(&s), r("r9"));
    assert_eq!(*s.asked.borrow(), ["r1"]);
}

#[test]
fn a_turn_that_never_comes_spends_nothing() {
    // outra aba está com a vez e não solta
    let s = site(true, -10);
    s.taken.set(true);
    assert_eq!(one(&s), Err(NoSession::Unreachable));
    // na margem dos 90 segundos, a sessão de agora ainda vale
    store(&s.storage, "r1", 60);
    assert_eq!(one(&s), r("r1"));
    // menos a que venceu durante a espera
    store(&s.storage, "r1", 5);
    assert_eq!(one(&s), Err(NoSession::Unreachable));
    assert!(s.asked.borrow().is_empty());
}

/// O que fica guardado depois de `u1` sair, com `meanwhile` gravado enquanto o aviso está no servidor.
fn left_after_sign_out(meanwhile: impl Fn(&Shared)) -> Option<String> {
    let s = site(true, 3_600);
    let client = Client::new(
        Config::new("https://abcd.exemplo.invalid", "anon-de-teste"),
        &s,
    );
    let auth = Auth::new(s.storage.clone());
    let mut f = pin!(auth.sign_out(&client, NOW));
    let mut cx = Context::from_waker(Waker::noop());
    assert!(f.as_mut().poll(&mut cx).is_pending());
    meanwhile(&s.storage);
    for _ in 0..10 {
        if let Poll::Ready(got) = f.as_mut().poll(&mut cx) {
            assert_eq!(got, Ok(()));
            return s.storage.get(KEY);
        }
    }
    panic!("a saída ficou pendurada");
}

#[test]
fn signing_out_keeps_the_account_that_came_in_meanwhile() {
    let left = left_after_sign_out(|s| store_of(s, "u2", "r7", 3_600));
    assert!(left.unwrap().contains("r7"));
    // a mesma conta, também a renovada por outra aba, e o que não se lê saem
    assert_eq!(left_after_sign_out(|_| ()), None);
    assert_eq!(left_after_sign_out(|s| store(s, "r2", 3_600)), None);
    assert_eq!(left_after_sign_out(|s| s.set(KEY, "{")), None);
}

/// Espera a vez com a sessão de `u1`; enquanto isso, outra aba guarda a de `u2` e solta a vez.
fn another_account_comes_in<T>(s: &Site, waiting: impl Future<Output = T>) -> T {
    s.taken.set(true);
    let mut f = pin!(waiting);
    let mut cx = Context::from_waker(Waker::noop());
    assert!(f.as_mut().poll(&mut cx).is_pending());
    store_of(&s.storage, "u2", "r7", 3_600);
    s.taken.set(false);
    for _ in 0..1_000 {
        if let Poll::Ready(v) = f.as_mut().poll(&mut cx) {
            return v;
        }
    }
    panic!("a aba ficou pendurada");
}

#[test]
fn the_session_of_another_account_is_not_taken() {
    let s = site(true, -10);
    let got = another_account_comes_in(&s, tab(&s));
    assert_eq!(got, Err(NoSession::Discarded));
    assert!(s.storage.get(KEY).unwrap().contains("r7"));
    assert!(s.asked.borrow().is_empty());

    // nem para sair: a de `u2` continua no servidor e aqui
    let s = site(true, -10);
    let client = Client::new(
        Config::new("https://abcd.exemplo.invalid", "anon-de-teste"),
        &s,
    );
    let auth = Auth::new(s.storage.clone());
    let got = another_account_comes_in(&s, auth.sign_out(&client, NOW));
    assert_eq!(got, Err(SignOutError::Session(NoSession::Discarded)));
    assert!(s.storage.get(KEY).unwrap().contains("r7"));
    assert!(s.asked.borrow().is_empty());
}
