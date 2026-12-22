//! O transporte de verdade da mesa do Mestre: a função `mesa-intencao` para as intenções, e as leituras do banco
//! (o estado de agora, o mapa e os eventos que faltam). A sessão é a do site (a mesma chave do `localStorage`, renovada
//! como no resto das páginas), o envio é o `Transport` do cliente do Supabase.

use std::future::Future;
use std::rc::Rc;

use centelha_grid_view::mesa::{Batch, Pending, Transport as MesaTransport, is_uuid};
use centelha_supabase::{
    Auth, Client, Config, NoSession, Request, Response, SessionStorage, Transport,
};

use super::request::{
    Answer, Endpoint, NO_CONNECTION, Opened, SESSION_OVER, events_request, intention_request,
    map_request, note_request, notes_request, open_request, read_answer, read_map, read_opened,
    read_page,
};
use super::sync::Source;

/// Quantas vezes um pedido sem resposta de verdade (a rede caiu, o banco não respondeu) vai de novo, com o mesmo id.
pub const RETRIES: u8 = 1;
/// A espera antes de mandar de novo, em milissegundos.
pub const RETRY_WAIT_MS: f64 = 400.0;
/// O teto de páginas numa leitura dos eventos (200 por página: 100 mil eventos é o teto do combate).
const MAX_PAGES: u32 = 600;

/// Quem fala com o servidor pelo combate `combat`: o endereço, o cliente (com o `Transport`) e a sessão.
#[derive(Debug)]
pub struct Remote<T: Transport, S: SessionStorage> {
    ep: Endpoint,
    combat: String,
    client: Client<T>,
    auth: Auth<S>,
    now: fn() -> i64,
}

impl<T: Transport, S: SessionStorage> Remote<T, S> {
    /// O servidor do combate. Nada sem o endereço do projeto (`https://`, ou `http://127.0.0.1` no servidor local)
    /// e a chave, nem com um id de combate que não é UUID.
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

    async fn send(&self, request: Request) -> Result<Response, String> {
        self.client
            .transport()
            .send(request)
            .await
            .map_err(|_| NO_CONNECTION.to_owned())
    }

    /// Espera `ms` milissegundos (o relógio do `Transport`).
    pub async fn wait(&self, ms: f64) {
        self.client.transport().sleep(ms).await;
    }

    /// O combate como o banco o tem agora.
    ///
    /// # Errors
    ///
    /// A frase do que impediu.
    pub async fn open(&self) -> Result<Opened, String> {
        let token = self.token().await?;
        read_opened(
            &self
                .send(open_request(&self.ep, &token, &self.combat))
                .await?,
        )
    }

    /// O texto do mapa do combate.
    ///
    /// # Errors
    ///
    /// A frase do que impediu.
    pub async fn map_text(&self, map: &str) -> Result<String, String> {
        let token = self.token().await?;
        let request =
            map_request(&self.ep, &token, map).ok_or("o mapa do combate não tem um id válido")?;
        read_map(&self.send(request).await?)
    }

    /// Os eventos depois de `seq`, todos, de página em página: o texto de cada um, em ordem, e os avisos deles.
    ///
    /// # Errors
    ///
    /// A frase do que impediu (e o banco que não avança).
    pub async fn events_since(&self, seq: u64) -> Result<Batch, String> {
        let mut since = seq;
        let mut out = Batch {
            events: Vec::new(),
            notices: Some(Vec::new()),
        };
        for _ in 0..MAX_PAGES {
            let token = self.token().await?;
            let page = read_page(
                &self
                    .send(events_request(&self.ep, &token, &self.combat, since))
                    .await?,
            )?;
            out.events.extend(page.events);
            match (&mut out.notices, page.notices) {
                (Some(all), Some(new)) => all.extend(new),
                (all, _) => *all = None,
            }
            if !page.more {
                return Ok(out);
            }
            if page.until <= since {
                return Err("o banco não avançou na leitura dos eventos".to_owned());
            }
            since = page.until;
        }
        Err("o combate tem eventos demais para abrir".to_owned())
    }

    /// Manda a intenção e devolve o corpo da resposta da função. A rede que cai e o banco que não responde repetem o
    /// pedido uma vez, com o mesmo id (o servidor devolve o mesmo resultado a um id repetido). Se o servidor pode ter
    /// gravado o pedido sem a resposta chegar, `uncertain` é chamado: a tela confere os eventos dela com os dele.
    ///
    /// # Errors
    ///
    /// A frase do que impediu: nada ficou aplicado na tela.
    pub async fn intend(
        &self,
        text: &str,
        id: &str,
        uncertain: &dyn Fn(),
    ) -> Result<String, String> {
        let token = self.token().await?;
        let request = intention_request(&self.ep, &token, &self.combat, id, text)
            .ok_or("o pedido não tem um id válido")?;
        self.ask(request, uncertain).await
    }

    /// As anotações do Mestre: com `write`, grava a da peça (vazia, apaga); sem ele, lê todas, no texto do banco.
    /// Repetir não muda nada: a rede que cai manda o pedido de novo.
    ///
    /// # Errors
    ///
    /// A frase do que impediu, ou a da recusa.
    pub async fn notes(&self, write: Option<(u32, &str)>) -> Result<String, String> {
        let token = self.token().await?;
        let request = match write {
            Some((piece, text)) => note_request(&self.ep, &token, &self.combat, piece, text),
            None => notes_request(&self.ep, &token, &self.combat),
        };
        self.ask(request, &|| {}).await
    }

    /// Manda um pedido à função, de novo uma vez se vale repetir.
    async fn ask(&self, request: Request, uncertain: &dyn Fn()) -> Result<String, String> {
        let mut tries = 0u8;
        loop {
            let answer = match self.client.transport().send(request.clone()).await {
                Ok(r) => read_answer(&r),
                Err(_) => Answer::Fail {
                    message: NO_CONNECTION.to_owned(),
                    retry: true,
                    uncertain: true,
                },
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

impl<T: Transport, S: SessionStorage> Source for Remote<T, S> {
    fn since(&self, seq: u64) -> impl Future<Output = Result<Batch, String>> {
        self.events_since(seq)
    }

    fn pause(&self, ms: u32) -> impl Future<Output = ()> {
        self.wait(f64::from(ms))
    }
}

/// O transporte da tela: cada gesto vira uma chamada à função `mesa-intencao`.
pub struct RealTransport<T: Transport, S: SessionStorage> {
    remote: Rc<Remote<T, S>>,
    uncertain: Rc<dyn Fn()>,
}

impl<T: Transport, S: SessionStorage> RealTransport<T, S> {
    /// `uncertain`: chamado quando o servidor pode ter gravado um pedido sem a resposta chegar.
    pub fn new(remote: Rc<Remote<T, S>>, uncertain: Rc<dyn Fn()>) -> Self {
        Self { remote, uncertain }
    }
}

impl<T: Transport, S: SessionStorage> std::fmt::Debug for RealTransport<T, S> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RealTransport").finish_non_exhaustive()
    }
}

impl<T: Transport + 'static, S: SessionStorage + 'static> MesaTransport for RealTransport<T, S> {
    fn send(&self, intent: String, id: String) -> Pending {
        let remote = Rc::clone(&self.remote);
        let uncertain = Rc::clone(&self.uncertain);
        Box::pin(async move { remote.intend(&intent, &id, &*uncertain).await })
    }

    fn notes(&self, write: Option<(u32, String)>) -> Pending {
        let remote = Rc::clone(&self.remote);
        Box::pin(async move {
            remote
                .notes(write.as_ref().map(|(piece, text)| (*piece, text.as_str())))
                .await
        })
    }
}
