//! O transporte de verdade da mesa do Mestre: a função `mesa-intencao` para as intenções, e as leituras do banco
//! (o estado de agora, o mapa e os eventos que faltam). A sessão é a do site (a mesma chave do `localStorage`, renovada
//! como no resto das páginas), o envio é o `Transport` do cliente do Supabase.

use std::cell::{Cell, RefCell};
use std::future::Future;
use std::rc::Rc;

use centelha_grid_view::mesa::{Aside, Batch, Pending, Transport as MesaTransport};
use centelha_mesa_rede::session::Session;
use centelha_supabase::{SessionStorage, Transport};
use serde_json::Value;

use super::request::{
    Opened, accounts_request, end_request, events_request, harm_request, harms_list, harms_request,
    intention_request, looks_request, map_request, name_request, names_list, note_request,
    notes_request, open_request, own_request, petitions_request, placing_request, players_list,
    players_request, portrait_of, read_answer, read_end, read_harm, read_map, read_opened,
    read_page, read_placing, read_verdict, sheet_request, sheets_list, sheets_request,
    verdict_request,
};
use super::sync::Source;

/// O teto de páginas numa leitura dos eventos (200 por página: 100 mil eventos é o teto do combate).
const MAX_PAGES: u32 = 600;

/// Quem fala com o servidor pelo combate, do lado do Mestre: a sessão no combate e o que só ele pede.
#[derive(Debug)]
pub struct Remote<T: Transport, S: SessionStorage> {
    session: Session<T, S>,
    /// A mesa do combate, que a abertura diz.
    table: RefCell<String>,
    /// O combate está encerrado, pela última leitura que o disse.
    closed: Cell<Option<bool>>,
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
        Session::new(url, anon, combat, transport, storage, now).map(|session| Self {
            session,
            table: RefCell::default(),
            closed: Cell::new(None),
        })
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
        let opened = read_opened(
            &self
                .session
                .send(open_request(
                    self.session.endpoint(),
                    &token,
                    self.session.combat(),
                ))
                .await?,
        )?;
        self.table.borrow_mut().clone_from(&opened.table);
        self.told(opened.closed);
        Ok(opened)
    }

    /// O combate está encerrado. Sem saber, não.
    pub fn closed(&self) -> bool {
        self.closed.get() == Some(true)
    }

    fn told(&self, closed: Option<bool>) {
        if closed.is_some() {
            self.closed.set(closed);
        }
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
            self.told(page.closed);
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

    /// Pede a peça nova e devolve o corpo da resposta, como [`Self::intend`].
    ///
    /// # Errors
    ///
    /// A frase do que impediu: nada ficou aplicado na tela.
    pub async fn place(
        &self,
        text: &str,
        id: &str,
        uncertain: &dyn Fn(),
    ) -> Result<String, String> {
        let s = &self.session;
        let token = s.token().await?;
        let request = placing_request(s.endpoint(), &token, s.combat(), id, text)
            .ok_or("o pedido não tem um id válido")?;
        s.ask(request, read_placing, uncertain).await
    }

    /// O que o Mestre lê e grava ao lado do combate, no texto que a tela espera. Repetir não muda nada: a rede que cai
    /// manda o pedido de novo. `uncertain` é chamado se uma gravação pode ter valido sem a resposta chegar, ou se o combate está
    /// encerrado e a tela pode não saber.
    ///
    /// # Errors
    ///
    /// A frase do que impediu, ou a da recusa.
    pub async fn aside(&self, what: Aside, uncertain: &dyn Fn()) -> Result<String, String> {
        let s = &self.session;
        let (ep, combat) = (s.endpoint(), s.combat());
        let token = s.token().await?;
        let ask = |r| s.ask(r, read_answer, &|| {});
        let write = |r| s.ask(r, read_answer, uncertain);
        match what {
            Aside::Notes => ask(notes_request(ep, &token, combat)).await,
            Aside::Own => ask(own_request(ep, &token, combat)).await,
            Aside::Sheet(id) => {
                let r = sheet_request(ep, &token, &id).ok_or("a ficha não tem um id válido")?;
                let text = ask(r).await?;
                let Ok(mut sheet) = serde_json::from_str::<Value>(&text) else {
                    return Ok(text);
                };
                let url = match portrait_of(&sheet) {
                    Some(path) => s.portrait(path).await,
                    None => None,
                };
                // sem o endereço, a ficha abre com a inicial no lugar do retrato
                let Some(url) = url else { return Ok(text) };
                sheet[0]["retrato"] = Value::String(url);
                Ok(sheet.to_string())
            }
            Aside::Note(piece, text) => write(note_request(ep, &token, combat, piece, &text)).await,
            Aside::Names => {
                let looks = ask(looks_request(ep, &token, combat)).await?;
                names_list(&looks).ok_or_else(|| "a resposta do banco não abre".to_owned())
            }
            Aside::Name(piece, name) => {
                let looks = ask(looks_request(ep, &token, combat)).await?;
                write(name_request(ep, &token, combat, piece, &name, &looks)).await
            }
            Aside::Petitions => ask(petitions_request(ep, &token, combat)).await,
            Aside::Verdict {
                id,
                offer,
                verdict,
                text,
            } => {
                let r = verdict_request(ep, &token, combat, (&id, offer), verdict, text.as_deref());
                s.ask(r, read_verdict, &|| {}).await
            }
            Aside::End(end) => {
                s.ask(end_request(ep, &token, combat, end), read_end, uncertain)
                    .await
            }
            Aside::Players => {
                let table = self.table.borrow().clone();
                let read = |t: String| serde_json::from_str::<Value>(&t).unwrap_or(Value::Null);
                let players = read(ask(players_request(ep, &token, &table)).await?);
                let ids: Vec<&str> = players
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|p| p["usuario"].as_str())
                    .collect();
                // sem os nomes das contas a lista ainda serve, com os números
                let accounts = ask(accounts_request(ep, &token, &ids)).await;
                Ok(players_list(&players, &read(accounts.unwrap_or_default())).to_string())
            }
            Aside::Harms => {
                let read = |t: String| serde_json::from_str::<Value>(&t).unwrap_or(Value::Null);
                let own = read(ask(own_request(ep, &token, combat)).await?);
                let harms = match harms_request(ep, &token, &own) {
                    Some(r) => read(s.ask(r, read_harm, &|| {}).await?),
                    None => Value::Array(Vec::new()),
                };
                harms_list(&own, &harms)
                    .map(|l| l.to_string())
                    .ok_or_else(|| "a resposta do banco não abre".to_owned())
            }
            Aside::PassHarm(row) => {
                let r = harm_request(ep, &token, &row.sheet, row.now);
                s.ask(r, read_harm, &|| {}).await
            }
            Aside::Sheets => {
                let table = self.table.borrow().clone();
                let read = |t: String| serde_json::from_str::<Value>(&t).unwrap_or(Value::Null);
                let request =
                    sheets_request(ep, &token, &table).ok_or("a mesa não tem um id válido")?;
                let sheets = read(ask(request).await?);
                // sem os jogadores a ficha de um deles passaria por peça do Mestre: aí a lista não vale
                let players = read(ask(players_request(ep, &token, &table)).await?);
                sheets_list(&sheets, &players)
                    .map(|l| l.to_string())
                    .ok_or_else(|| "a resposta do banco não abre".to_owned())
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

    fn place(&self, request: String, id: String) -> Pending {
        let remote = Rc::clone(&self.remote);
        let uncertain = Rc::clone(&self.uncertain);
        Box::pin(async move { remote.place(&request, &id, &*uncertain).await })
    }

    fn aside(&self, what: Aside) -> Pending {
        let remote = Rc::clone(&self.remote);
        let uncertain = Rc::clone(&self.uncertain);
        Box::pin(async move { remote.aside(what, &*uncertain).await })
    }
}
