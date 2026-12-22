//! O transporte de verdade da mesa do Mestre: a função `mesa-intencao` para as intenções, e as leituras do banco
//! (o estado de agora, o mapa e os eventos que faltam). A sessão é a do site (a mesma chave do `localStorage`, renovada
//! como no resto das páginas), o envio é o `Transport` do cliente do Supabase.

use std::future::Future;
use std::rc::Rc;

use centelha_grid_view::mesa::{Batch, Pending, Transport as MesaTransport};
use centelha_mesa_rede::session::Session;
use centelha_supabase::{SessionStorage, Transport};

use super::request::{
    Opened, events_request, intention_request, map_request, note_request, notes_request,
    open_request, read_answer, read_map, read_opened, read_page,
};
use super::sync::Source;

/// O teto de páginas numa leitura dos eventos (200 por página: 100 mil eventos é o teto do combate).
const MAX_PAGES: u32 = 600;

/// Quem fala com o servidor pelo combate, do lado do Mestre: a sessão no combate e o que só ele pede.
#[derive(Debug)]
pub struct Remote<T: Transport, S: SessionStorage> {
    session: Session<T, S>,
}

impl<T: Transport, S: SessionStorage> Remote<T, S> {
    /// O servidor do combate, com as condições de [`Session::new`].
    pub fn new(
        url: &str,
        anon: &str,
        combat: &str,
        transport: T,
        storage: S,
        now: fn() -> i64,
    ) -> Option<Self> {
        Session::new(url, anon, combat, transport, storage, now).map(|session| Self { session })
    }

    #[must_use]
    pub fn session(&self) -> &Session<T, S> {
        &self.session
    }

    /// Espera `ms` milissegundos (o relógio do `Transport`).
    pub async fn wait(&self, ms: f64) {
        self.session.wait(ms).await;
    }

    /// O combate como o banco o tem agora.
    ///
    /// # Errors
    ///
    /// A frase do que impediu.
    pub async fn open(&self) -> Result<Opened, String> {
        let token = self.session.token().await?;
        read_opened(
            &self
                .session
                .send(open_request(
                    self.session.endpoint(),
                    &token,
                    self.session.combat(),
                ))
                .await?,
        )
    }

    /// O texto do mapa do combate.
    ///
    /// # Errors
    ///
    /// A frase do que impediu.
    pub async fn map_text(&self, map: &str) -> Result<String, String> {
        let token = self.session.token().await?;
        let request = map_request(self.session.endpoint(), &token, map)
            .ok_or("o mapa do combate não tem um id válido")?;
        read_map(&self.session.send(request).await?)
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
            let token = self.session.token().await?;
            let page = read_page(
                &self
                    .session
                    .send(events_request(
                        self.session.endpoint(),
                        &token,
                        self.session.combat(),
                        since,
                    ))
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
        let token = self.session.token().await?;
        let request = intention_request(
            self.session.endpoint(),
            &token,
            self.session.combat(),
            id,
            text,
        )
        .ok_or("o pedido não tem um id válido")?;
        self.session.ask(request, read_answer, uncertain).await
    }

    /// As anotações do Mestre: com `write`, grava a da peça (vazia, apaga); sem ele, lê todas, no texto do banco.
    /// Repetir não muda nada: a rede que cai manda o pedido de novo.
    ///
    /// # Errors
    ///
    /// A frase do que impediu, ou a da recusa.
    pub async fn notes(&self, write: Option<(u32, &str)>) -> Result<String, String> {
        let token = self.session.token().await?;
        let request = match write {
            Some((piece, text)) => note_request(
                self.session.endpoint(),
                &token,
                self.session.combat(),
                piece,
                text,
            ),
            None => notes_request(self.session.endpoint(), &token, self.session.combat()),
        };
        self.session.ask(request, read_answer, &|| {}).await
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
