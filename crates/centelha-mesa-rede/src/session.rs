//! A sessão do site num combate: quem fala com o servidor, o token de agora, o envio e a repetição do pedido que ficou
//! sem resposta. A sessão é a do site (a mesma chave do `localStorage`, renovada como no resto das páginas), e o
//! envio é o `Transport` do cliente do Supabase. O que cada resposta quer dizer é de cada página ([`Session::ask`]
//! recebe o leitor).

use std::future::{Future, poll_fn};
use std::pin::pin;
use std::task::Poll;

use centelha_grid_view::combat::is_uuid;
use centelha_supabase::{
    Auth, Client, Config, NoSession, Request, Response, SessionStorage, Transport,
};

use crate::endpoint::Endpoint;

/// Quantas vezes um pedido sem resposta de verdade (a rede caiu, o banco não respondeu) vai de novo, com o mesmo id.
pub const RETRIES: u8 = 1;
/// A espera antes de mandar de novo, em milissegundos.
pub const RETRY_WAIT_MS: f64 = 400.0;

/// Quanto se espera a resposta de uma leitura do banco, em milissegundos: um mapa grande numa rede lenta demora.
pub const READ_MS: f64 = 30_000.0;
/// Quanto se espera a resposta de um gesto, em milissegundos.
pub const GESTURE_MS: f64 = 10_000.0;

/// A frase de quando a sessão não vale mais.
pub const SESSION_OVER: &str = "a sessão acabou ou não vale mais, entre de novo";
/// A frase de quando o pedido nem chegou ao servidor.
pub const NO_CONNECTION: &str = "sem conexão com a mesa";

/// A frase de quando a resposta não chegou no prazo.
pub const TOO_LATE: &str = "a mesa demorou a responder";

/// O que `work` dá, ou nada se `alarm` acabar antes. O que passou do prazo é abandonado: só para pedidos que se podem
/// repetir ou perder.
pub async fn within<F: Future>(work: F, alarm: impl Future<Output = ()>) -> Option<F::Output> {
    let mut work = pin!(work);
    let mut alarm = pin!(alarm);
    poll_fn(|cx| match work.as_mut().poll(cx) {
        Poll::Ready(v) => Poll::Ready(Some(v)),
        Poll::Pending => alarm.as_mut().poll(cx).map(|()| None),
    })
    .await
}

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

    /// O token de acesso de agora (a sessão guardada, renovada se estiver perto de vencer).
    ///
    /// # Errors
    ///
    /// Sem sessão, ou sem rede para renová-la: a frase.
    pub async fn token(&self) -> Result<String, String> {
        match self.auth.session(&self.client, (self.now)()).await {
            Ok(s) => s
                .access_token()
                .map(str::to_owned)
                .ok_or_else(|| SESSION_OVER.to_owned()),
            Err(NoSession::Unreachable) => Err(NO_CONNECTION.to_owned()),
            Err(_) => Err(SESSION_OVER.to_owned()),
        }
    }

    /// Manda uma leitura, uma vez, com o prazo [`READ_MS`].
    ///
    /// # Errors
    ///
    /// O pedido não chegou ao servidor, ou a resposta não chegou no prazo: a frase.
    pub async fn send(&self, request: Request) -> Result<Response, String> {
        self.send_within(request, READ_MS).await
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
