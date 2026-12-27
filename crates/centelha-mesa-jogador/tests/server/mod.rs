//! O servidor de mentira dos testes do jogador: as respostas em fila, com as fixtures da mesa do motor, e a sessão em
//! memória.

#![allow(dead_code, reason = "cada arquivo de teste usa a sua parte")]

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::future::Future;
use std::pin::pin;
use std::rc::Rc;
use std::task::{Context, Poll, Waker};

use centelha_mesa_rede::session::Session;
use centelha_supabase::{
    Config, Error, MemoryStorage, Request, Response, SessionStorage, Transport, storage_key,
};
use serde_json::{Value, json};

pub(crate) const URL: &str = "https://abc.supabase.co";
pub(crate) const ANON: &str = "chave-publica";
pub(crate) const COMBAT: &str = "00000000-0000-4000-8000-000000000145";
pub(crate) const CANARY: &str = "canario-145";

pub(crate) fn block_on<F: Future>(f: F) -> F::Output {
    let mut f = pin!(f);
    let mut cx = Context::from_waker(Waker::noop());
    loop {
        if let Poll::Ready(v) = f.as_mut().poll(&mut cx) {
            return v;
        }
    }
}

pub(crate) fn fixture(path: &str) -> Value {
    let dir = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../centelha-grid/tests/fixtures/mesa"
    );
    serde_json::from_str(&std::fs::read_to_string(format!("{dir}/{path}")).unwrap()).unwrap()
}

/// O que `grid_abrir_do_jogador` devolve no passo dado da partida das fixtures, para o jogador 7.
pub(crate) fn opened(step: &str) -> Value {
    let v = &fixture(&format!("vistas/{step}.json"))["resposta"];
    let map = &fixture("mapa-jogadores/47.json")["resposta"]["mapa"];
    json!({
        "combate": COMBAT,
        "aseq": 12,
        "nseq": 0,
        "vista": v["vista"].to_string(),
        "hash_visao": v["hash_visao"],
        "aparencias": [],
        "mapa": { "m": 1, "a": 0, "t": map.to_string() },
        "eu": 7,
    })
}

/// Uma resposta do servidor: o estado e o corpo, ou nada quando a rede caiu.
pub(crate) type Reply = Option<(u16, String)>;

pub(crate) type Meanwhile = Box<dyn FnOnce()>;

/// O servidor: as respostas em ordem e os pedidos que chegaram.
#[derive(Clone, Default)]
pub(crate) struct Server {
    pub(crate) replies: Rc<RefCell<VecDeque<Reply>>>,
    pub(crate) asked: Rc<RefCell<Vec<Request>>>,
    /// O que acontece enquanto o próximo pedido está no ar.
    pub(crate) meanwhile: Rc<RefCell<Option<Meanwhile>>>,
    /// Quantos dos próximos pedidos ficam sem resposta nenhuma, nem a da rede que caiu.
    pub(crate) hangs: Rc<Cell<usize>>,
    /// As esperas pedidas, em milissegundos.
    pub(crate) waits: Rc<RefCell<Vec<f64>>>,
    /// O relógio parou: nenhum prazo acaba.
    pub(crate) stopped: Rc<Cell<bool>>,
}

impl Transport for Server {
    fn send(&self, r: Request) -> impl Future<Output = Result<Response, Error>> {
        self.asked.borrow_mut().push(r);
        // o laço sem fim morre aqui, e não quando a memória da máquina acaba
        assert!(self.asked.borrow().len() < 100, "pedidos demais");
        if let Some(meanwhile) = self.meanwhile.borrow_mut().take() {
            meanwhile();
        }
        let out = match self.replies.borrow_mut().pop_front().flatten() {
            Some((status, body)) => Ok(Response {
                status,
                headers: Vec::new(),
                body,
            }),
            None => Err(Error::transport("Failed to fetch")),
        };
        let hangs = self.hangs.replace(self.hangs.get().saturating_sub(1)) > 0;
        async move {
            if hangs {
                std::future::pending::<()>().await;
            }
            out
        }
    }

    async fn sleep(&self, ms: f64) {
        self.waits.borrow_mut().push(ms);
        if self.stopped.get() {
            std::future::pending::<()>().await;
        }
    }
}

pub(crate) fn session(s: &Server, logged: bool) -> Session<Server, MemoryStorage> {
    session_until(s, logged.then_some(4_102_444_800))
}

/// A sessão guardada que vence em `until` (em segundos), ou nenhuma.
pub(crate) fn session_until(s: &Server, until: Option<u64>) -> Session<Server, MemoryStorage> {
    let storage = MemoryStorage::new();
    if let Some(until) = until {
        storage.set(
            &storage_key(&Config::new(URL, ANON)),
            &json!({"access_token": "tok", "refresh_token": "r", "expires_at": until, "token_type": "bearer", "user": {"id": "u1"}}).to_string(),
        );
    }
    Session::new(URL, ANON, COMBAT, s.clone(), storage, || 1_800_000_000_000).unwrap()
}

pub(crate) fn ok(v: &Value) -> Reply {
    Some((200, v.to_string()))
}

impl std::fmt::Debug for Server {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Server")
            .field("replies", &self.replies)
            .field("asked", &self.asked)
            .finish_non_exhaustive()
    }
}
