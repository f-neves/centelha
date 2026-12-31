//! A sessão do site num combate: quem fala com o servidor, o token de agora, o envio e a repetição do pedido que ficou
//! sem resposta. A sessão é a do site (a mesma chave do `localStorage`, renovada como no resto das páginas), e o
//! envio é o `Transport` do cliente do Supabase. O que cada resposta quer dizer é de cada página ([`Session::ask`]
//! recebe o leitor).

use std::cell::{Cell, RefCell};
use std::future::poll_fn;
use std::task::{Poll, Waker};

use centelha_grid_view::combat::is_uuid;
use centelha_supabase::{
    Auth, Client, Config, NoSession, Request, Response, SessionStorage, Transport, within,
};

use crate::endpoint::Endpoint;

/// Quantas vezes um pedido sem resposta de verdade (a rede caiu, o banco não respondeu) vai de novo, com o mesmo id.
pub const RETRIES: u8 = 1;
/// A espera antes de mandar de novo, em milissegundos.
pub const RETRY_WAIT_MS: f64 = 400.0;

/// Quanto se espera a resposta de uma leitura do banco, em milissegundos: um mapa grande numa rede lenta demora.
pub const READ_MS: f64 = 30_000.0;
/// Quanto se espera o endereço de um retrato, em milissegundos: a ficha abre sem ele.
pub const PORTRAIT_MS: f64 = 4_000.0;
/// Quanto se espera a resposta de um gesto, em milissegundos.
pub const GESTURE_MS: f64 = 10_000.0;

/// A frase de quando a sessão não vale mais.
pub use centelha_grid_view::petition::SESSION_OVER;
/// A frase de quando o pedido nem chegou ao servidor.
pub const NO_CONNECTION: &str = "sem conexão com a mesa";

/// A frase de quando a resposta não chegou no prazo.
pub const TOO_LATE: &str = "a mesa demorou a responder";

/// A resposta da função: o corpo, ou o motivo de não ter resposta de verdade.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Answer {
    Body(String),
    Fail {
        /// A frase, sem ponto final.
        message: String,
        /// Vale mandar de novo, com o mesmo id (o servidor devolve o mesmo resultado).
        retry: bool,
        /// O servidor pode ter gravado o pedido: a tela se confere com ele.
        uncertain: bool,
    },
}

impl Answer {
    #[must_use]
    pub fn fail(message: &str, retry: bool, uncertain: bool) -> Self {
        Self::Fail {
            message: message.to_owned(),
            retry,
            uncertain,
        }
    }
}

/// Quem fala com o servidor pelo combate: o endereço, o cliente (com o `Transport`) e a sessão.
#[derive(Debug)]
pub struct Session<T: Transport, S: SessionStorage> {
    ep: Endpoint,
    combat: String,
    client: Client<T>,
    auth: Auth<S>,
    now: fn() -> i64,
    /// Quantas vezes as leituras no ar foram abandonadas, quantas há, e quem acordar na próxima.
    drops: Cell<u32>,
    reading: Cell<u32>,
    wakers: RefCell<Vec<Waker>>,
}

impl<T: Transport, S: SessionStorage> Session<T, S> {
    /// Nada sem o endereço do projeto (`https://`, ou `http://127.0.0.1` no servidor local) e a chave, nem com um id
    /// de combate que não é UUID.
    pub fn new(
        url: &str,
        anon: &str,
        combat: &str,
        transport: T,
        storage: S,
        now: fn() -> i64,
    ) -> Option<Self> {
        let config = Config::from_optional(Some(url), Some(anon))?;
        is_uuid(combat).then(|| Self {
            ep: Endpoint::new(url, anon),
            combat: combat.to_owned(),
            client: Client::new(config, transport),
            auth: Auth::new(storage),
            now,
            drops: Cell::new(0),
            reading: Cell::new(0),
            wakers: RefCell::default(),
        })
    }

    #[must_use]
    pub fn endpoint(&self) -> &Endpoint {
        &self.ep
    }

    #[must_use]
    pub fn combat(&self) -> &str {
        &self.combat
    }

    /// A rede voltou: a renovação que falhou por falta dela pode sair já.
    pub fn network_back(&self) {
        self.auth.network_back();
    }

    /// O token de acesso de agora (a sessão guardada, renovada se estiver perto de vencer).
    ///
    /// # Errors
    ///
    /// Sem sessão, ou sem rede para renová-la: a frase.
    pub async fn token(&self) -> Result<String, String> {
        let mut got = self.auth.session(&self.client, (self.now)()).await;
        // outro pedido ou outra aba renovou primeiro: vale a sessão guardada agora, sem gastar outro token de renovação
        if matches!(got, Err(NoSession::Discarded | NoSession::Refused)) {
            got = self.auth.session(&self.client, (self.now)()).await;
        }
        match got {
            Ok(s) => s
                .access_token()
                .map(str::to_owned)
                .ok_or_else(|| SESSION_OVER.to_owned()),
            Err(NoSession::Unreachable) => Err(NO_CONNECTION.to_owned()),
            Err(_) => Err(SESSION_OVER.to_owned()),
        }
    }

    /// O endereço assinado do retrato de um personagem, pelo caminho dele no balde. Nada, se não veio no prazo
    /// [`PORTRAIT_MS`].
    pub async fn portrait(&self, path: &str) -> Option<String> {
        let stored = self.auth.session(&self.client, (self.now)()).await.ok()?;
        let session = stored.session()?;
        let alarm = self.client.transport().sleep(PORTRAIT_MS);
        within(self.client.portrait_url(&session, path), alarm).await?
    }

    /// Manda uma leitura, uma vez, com o prazo [`READ_MS`]. [`Self::drop_reads`] a abandona no ar.
    ///
    /// # Errors
    ///
    /// O pedido não chegou ao servidor, ou a resposta não chegou no prazo: a frase.
    pub async fn send(&self, request: Request) -> Result<Response, String> {
        let start = self.drops.get();
        self.reading.set(self.reading.get() + 1);
        let dropped = poll_fn(|cx| {
            if self.drops.get() != start {
                return Poll::Ready(());
            }
            let mut wakers = self.wakers.borrow_mut();
            if !wakers.iter().any(|w| w.will_wake(cx.waker())) {
                wakers.push(cx.waker().clone());
            }
            Poll::Pending
        });
        let sent = within(self.send_within(request, READ_MS), dropped).await;
        self.reading.set(self.reading.get() - 1);
        if self.reading.get() == 0 {
            self.wakers.borrow_mut().clear();
        }
        sent.unwrap_or_else(|| Err(NO_CONNECTION.to_owned()))
    }

    /// Abandona as leituras no ar: a rede voltou, e a resposta delas pode não vir. Os gestos seguem. Quem lia recebe
    /// [`NO_CONNECTION`], e a resposta atrasada não chega a ninguém.
    pub fn drop_reads(&self) {
        self.drops.set(self.drops.get().wrapping_add(1));
        let wakers = self.wakers.take();
        for w in wakers {
            w.wake();
        }
    }

    /// Manda um pedido, uma vez, e espera a resposta por até `ms` milissegundos. O servidor pode ter atendido o que passou
    /// do prazo.
    ///
    /// # Errors
    ///
    /// [`NO_CONNECTION`] ou [`TOO_LATE`].
    pub async fn send_within(&self, request: Request, ms: f64) -> Result<Response, String> {
        let transport = self.client.transport();
        match within(transport.send(request), transport.sleep(ms)).await {
            Some(sent) => sent.map_err(|_| NO_CONNECTION.to_owned()),
            None => Err(TOO_LATE.to_owned()),
        }
    }

    /// Espera `ms` milissegundos (o relógio do `Transport`).
    pub async fn wait(&self, ms: f64) {
        self.client.transport().sleep(ms).await;
    }

    /// Manda um pedido à função, de novo uma vez se vale repetir (com o mesmo id: o servidor devolve o mesmo
    /// resultado). `read` diz o que a resposta quer dizer; `uncertain` é chamado se o servidor pode ter gravado o
    /// pedido sem a resposta chegar.
    ///
    /// # Errors
    ///
    /// A frase do que impediu.
    pub async fn ask(
        &self,
        request: Request,
        read: fn(&Response) -> Answer,
        uncertain: &dyn Fn(),
    ) -> Result<String, String> {
        let mut tries = 0u8;
        loop {
            let answer = match self.send_within(request.clone(), GESTURE_MS).await {
                Ok(r) => read(&r),
                Err(why) => Answer::fail(&why, true, true),
            };
            match answer {
                Answer::Body(body) => return Ok(body),
                Answer::Fail {
                    message,
                    retry,
                    uncertain: unsure,
                } => {
                    if retry && tries < RETRIES {
                        tries += 1;
                        self.wait(RETRY_WAIT_MS).await;
                        continue;
                    }
                    if unsure {
                        uncertain();
                    }
                    return Err(message);
                }
            }
        }
    }
}
