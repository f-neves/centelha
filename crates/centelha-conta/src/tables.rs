//! As mesas e as fichas da pessoa (a página `mesas/`, tarefa 084): quem lê as duas listas, cria o personagem em
//! branco, cria a mesa e entra por código, **dentro do pacote da conta** (ADR 0009, sem terceiro pacote).
//!
//! A tela (os cartões, as abas, os formulários) é de quem a monta e não fala com o Supabase: ela escreve contra o
//! trait [`MesasApi`] (`centelha-supabase`), e este módulo o implementa com a sessão do navegador
//! ([`SessionApi`]). Os pedidos, a ordem, os cartões e os textos são do `centelha-supabase` (`tables_page`, com
//! paridade contra o script do `mesas.astro`); aqui estão só a sessão e o `Promise.all` das duas leituras.
//!
//! Sem sessão não há dado (R22): [`Loaded::NoSession`] e [`ActionResult::NoSession`] pedem a entrada. Nada de
//! tempo real (R38).

use std::future::{Future, poll_fn};
use std::pin::Pin;
use std::task::Poll;

use centelha_supabase::{
    ActionResult, Auth, CHARACTER_PAGE, Client, FichaApi, Lists, Loaded, MesasApi, NoSession,
    Opened, Session, SessionStorage, SheetApi, SheetRead, TABLE_PAGE, Target, Transport,
    characters_error_text, create_character_error_text, create_table_error_text,
    join_table_error_text, sheet_error_text, tables_error_text,
};

/// A sessão que as chamadas pedem: o token e o `id` de quem é.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Access {
    /// Há sessão (renovada, se faltavam menos de 90 s).
    Ready { session: Session, user_id: String },
    /// Não há sessão (ou o servidor recusou renová-la): a página pede a entrada.
    NoSession,
    /// A sessão guardada venceu e a rede não deixou renová-la (ela fica guardada, para tentar de novo).
    Unreachable,
}

/// A sessão de agora (`Auth::session`).
pub async fn access<T: Transport, S: SessionStorage>(
    auth: &Auth<S>,
    client: &Client<T>,
    now_ms: i64,
) -> Access {
    match auth.session(client, now_ms).await {
        Ok(stored) => match (stored.session(), stored.user_id()) {
            (Some(session), Some(user_id)) => Access::Ready {
                session,
                user_id: user_id.to_owned(),
            },
            // a sessão guardada sem usuário não serve para a lista de ninguém
            _ => Access::NoSession,
        },
        Err(NoSession::Unreachable) => Access::Unreachable,
        Err(_) => Access::NoSession,
    }
}

/// Lê as duas listas **ao mesmo tempo** (o `Promise.all` da página) e assina os retratos.
pub async fn load<T: Transport, S: SessionStorage>(
    auth: &Auth<S>,
    client: &Client<T>,
    now_ms: i64,
) -> Loaded {
    match access(auth, client, now_ms).await {
        Access::NoSession => Loaded::NoSession,
        Access::Unreachable => Loaded::Unreachable,
        Access::Ready { session, user_id } => {
            let Some((characters, tables)) = both(
                client.my_characters(&session, &user_id),
                client.my_tables(&session, &user_id),
            )
            .await
            else {
                return Loaded::Unreachable;
            };
            Loaded::Ready(Lists {
                characters: characters.map_err(|e| characters_error_text(&e)),
                tables: tables.map_err(|e| tables_error_text(&e)),
            })
        }
    }
}

/// "+ Novo Personagem": cria a ficha em branco (sem mesa) e vai para ela.
pub async fn create_character<T: Transport, S: SessionStorage>(
    auth: &Auth<S>,
    client: &Client<T>,
    now_ms: i64,
) -> ActionResult {
    let (session, user_id) = match access(auth, client, now_ms).await {
        Access::Ready { session, user_id } => (session, user_id),
        Access::NoSession => return ActionResult::NoSession,
        Access::Unreachable => return ActionResult::Unreachable,
    };
    match client.create_blank_character(&session, &user_id).await {
        Ok(id) => ActionResult::Done {
            page: CHARACTER_PAGE,
            id,
        },
        Err(e) => ActionResult::Failed(create_character_error_text(&e)),
    }
}

/// "Criar": a mesa nova (o nome e a descrição como a pessoa os escreveu) e o Escudo dela.
pub async fn create_table<T: Transport, S: SessionStorage>(
    auth: &Auth<S>,
    client: &Client<T>,
    now_ms: i64,
    name: &str,
    description: &str,
) -> ActionResult {
    let session = match access(auth, client, now_ms).await {
        Access::Ready { session, .. } => session,
        Access::NoSession => return ActionResult::NoSession,
        Access::Unreachable => return ActionResult::Unreachable,
    };
    match client.create_table(&session, name, description).await {
        Ok(t) => ActionResult::Done {
            page: TABLE_PAGE,
            id: t.id,
        },
        Err(e) => ActionResult::Failed(create_table_error_text(&e)),
    }
}

/// "Entrar": entra na mesa pelo código de convite (o banco o põe em maiúsculas e tira as bordas) e abre
/// `mesa?id=`, como o site atual (a página decide para onde o papel leva).
pub async fn join_table<T: Transport, S: SessionStorage>(
    auth: &Auth<S>,
    client: &Client<T>,
    now_ms: i64,
    code: &str,
) -> ActionResult {
    let session = match access(auth, client, now_ms).await {
        Access::Ready { session, .. } => session,
        Access::NoSession => return ActionResult::NoSession,
        Access::Unreachable => return ActionResult::Unreachable,
    };
    match client.join_table(&session, code).await {
        Ok(t) => ActionResult::Done {
            page: TABLE_PAGE,
            id: t.id,
        },
        Err(e) => ActionResult::Failed(join_table_error_text(&e)),
    }
}

/// "Ver ficha resumida": lê a ficha do personagem no clique (a sessão e depois [`Client::character_sheet`]).
pub async fn character_sheet<T: Transport, S: SessionStorage>(
    auth: &Auth<S>,
    client: &Client<T>,
    now_ms: i64,
    character_id: &str,
) -> SheetRead {
    let session = match access(auth, client, now_ms).await {
        Access::Ready { session, .. } => session,
        Access::NoSession => return SheetRead::NoSession,
        Access::Unreachable => return SheetRead::Unreachable,
    };
    match client.character_sheet(&session, character_id).await {
        Ok(sheet) => SheetRead::Ready(sheet),
        Err(e) => SheetRead::Failed(sheet_error_text(&e)),
    }
}

/// Abre a página da ficha (`personagem/?id=` ou `?novo=1`): a sessão e depois o que o cliente lê ou cria
/// (tarefa 085). Sem sessão a página pede a entrada.
pub async fn open_character<T: Transport, S: SessionStorage>(
    auth: &Auth<S>,
    client: &Client<T>,
    now_ms: i64,
    target: &Target,
) -> Opened {
    match access(auth, client, now_ms).await {
        Access::Ready { session, user_id } => {
            client.open_character(&session, &user_id, target).await
        }
        Access::NoSession => Opened::NoSession,
        Access::Unreachable => Opened::Unreachable,
    }
}

/// O [`MesasApi`] com a sessão do navegador: o que a tela de `mesas/` recebe. `now_ms` dá o relógio (o
/// `Date.now()` no navegador, um valor fixo no teste).
#[derive(Debug)]
pub struct SessionApi<'a, T: Transport, S: SessionStorage> {
    auth: &'a Auth<S>,
    client: &'a Client<T>,
    now_ms: fn() -> i64,
}

impl<'a, T: Transport, S: SessionStorage> SessionApi<'a, T, S> {
    pub(crate) fn auth(&self) -> &'a Auth<S> {
        self.auth
    }

    pub(crate) fn client(&self) -> &'a Client<T> {
        self.client
    }

    /// O relógio (`Date.now()`).
    pub(crate) fn now(&self) -> i64 {
        (self.now_ms)()
    }

    pub fn new(auth: &'a Auth<S>, client: &'a Client<T>, now_ms: fn() -> i64) -> Self {
        SessionApi {
            auth,
            client,
            now_ms,
        }
    }
}

impl<T: Transport, S: SessionStorage> MesasApi for SessionApi<'_, T, S> {
    fn load(&self) -> impl Future<Output = Loaded> {
        load(self.auth, self.client, (self.now_ms)())
    }

    fn create_character(&self) -> impl Future<Output = ActionResult> {
        create_character(self.auth, self.client, (self.now_ms)())
    }

    fn create_table(&self, name: &str, description: &str) -> impl Future<Output = ActionResult> {
        create_table(self.auth, self.client, (self.now_ms)(), name, description)
    }

    fn join_table(&self, code: &str) -> impl Future<Output = ActionResult> {
        join_table(self.auth, self.client, (self.now_ms)(), code)
    }
}

impl<T: Transport, S: SessionStorage> SheetApi for SessionApi<'_, T, S> {
    fn character_sheet(&self, character_id: &str) -> impl Future<Output = SheetRead> {
        character_sheet(self.auth, self.client, (self.now_ms)(), character_id)
    }
}

impl<T: Transport, S: SessionStorage> FichaApi for SessionApi<'_, T, S> {
    fn open(&self, target: &Target) -> impl Future<Output = Opened> {
        open_character(self.auth, self.client, (self.now_ms)(), target)
    }
}

// ------------------------------------------------------------ as duas leituras juntas

/// As duas leituras ao mesmo tempo (o `Promise.all` da página): cada uma anda quando a outra espera a rede.
/// Só devolve `None` se o motor chamar de novo depois de terminar (não acontece: o `poll_fn` termina uma vez).
async fn both<A: Future, B: Future>(a: A, b: B) -> Option<(A::Output, B::Output)> {
    let mut a: Pin<Box<A>> = Box::pin(a);
    let mut b: Pin<Box<B>> = Box::pin(b);
    let (mut out_a, mut out_b) = (None, None);
    poll_fn(|cx| {
        if out_a.is_none()
            && let Poll::Ready(v) = a.as_mut().poll(cx)
        {
            out_a = Some(v);
        }
        if out_b.is_none()
            && let Poll::Ready(v) = b.as_mut().poll(cx)
        {
            out_b = Some(v);
        }
        if out_a.is_some() && out_b.is_some() {
            Poll::Ready(out_a.take().zip(out_b.take()))
        } else {
            Poll::Pending
        }
    })
    .await
}
