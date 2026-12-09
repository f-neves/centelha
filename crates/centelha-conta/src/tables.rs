//! As mesas e as fichas da pessoa (a página `mesas/`, tarefa 084): quem lê as duas listas, cria o personagem em
//! branco, cria a mesa e entra por código, **dentro do pacote da conta** (ADR 0009, sem terceiro pacote).
//!
//! A ilha da página (`MesasFichas`, do `centelha-web`) não fala com o Supabase: chama as quatro funções do
//! pacote (`conta_mesas_carregar`, `conta_criar_personagem`, `conta_criar_mesa`, `conta_entrar_mesa`, em
//! [`crate::browser`]) e recebe **JSON em texto**, com a forma que [`lists_json`] e [`action_json`] escrevem
//! e que está descrita no relatório da 084. Aqui estão os passos, genéricos sobre o transporte e o
//! armazenamento (o teste usa transporte de mentira); os pedidos, a ordem, os cartões e os textos são do
//! `centelha-supabase` (`tables_page`, com paridade contra o script do `mesas.astro`).
//!
//! Sem sessão não há dado (R22): [`Loaded::NoSession`] e [`ActionResult::NoSession`] pedem a entrada. Nada de
//! tempo real (R38).

use std::future::{Future, poll_fn};
use std::pin::Pin;
use std::task::Poll;

use centelha_supabase::{
    Auth, CHARACTER_PAGE, CREATING_CHARACTER_TEXT, CREATING_TABLE_TEXT, CharacterCard, Client,
    EMPTY_CHARACTERS, EMPTY_TABLES, JOINING_TABLE_TEXT, NoSession, Session, SessionStorage,
    TAB_KEY, TableCard, Transport, characters_error_text, create_character_error_text,
    create_table_error_text, join_table_error_text, tab_count, tables_error_text,
};
use serde_json::{Value, json};

/// A sessão que as chamadas pedem: o token e o `id` de quem é.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Access {
    /// Há sessão (renovada, se faltavam menos de 90 s).
    Ready { session: Session, user_id: String },
    /// Não há sessão (ou o servidor recusou renová-la): a página pede a entrada.
    NoSession,
    /// A sessão guardada venceu e a rede não deixou renová-la: a página diz que não deu para falar com o
    /// servidor (a sessão fica guardada para tentar de novo).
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

/// As duas listas, cada uma com o seu resultado: uma falha não derruba a outra (como no site atual).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Lists {
    /// As fichas, ou o texto do erro da leitura.
    pub characters: Result<Vec<CharacterCard>, String>,
    /// As mesas, ou o texto do erro da leitura.
    pub tables: Result<Vec<TableCard>, String>,
}

/// O que a abertura da página deu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Loaded {
    Ready(Lists),
    NoSession,
    Unreachable,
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

/// O que uma ação deu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ActionResult {
    /// Deu certo: a página vai para `page` com `?id=` (`personagem` ou `mesa`).
    Done { page: &'static str, id: String },
    /// Não deu: o texto que a linha de mensagem mostra.
    Failed(String),
    /// Sem sessão: a página pede a entrada.
    NoSession,
    /// A rede não deixou renovar a sessão.
    Unreachable,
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
            page: centelha_supabase::TABLE_PAGE,
            id: t.id,
        },
        Err(e) => ActionResult::Failed(create_table_error_text(&e)),
    }
}

/// "Entrar": entra na mesa pelo código de convite (o banco o põe em maiúsculas e tira as bordas) e vai ao Escudo.
/// O site atual manda o mestre ao Escudo e o jogador ao Grupo só na lista; depois de entrar por código vai a `mesa?id=`
/// (a página decide para onde o papel leva).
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
            page: centelha_supabase::TABLE_PAGE,
            id: t.id,
        },
        Err(e) => ActionResult::Failed(join_table_error_text(&e)),
    }
}

// ------------------------------------------------------------ o JSON que a ilha recebe

/// Os textos fixos da página que a ilha escreve (os mesmos do site atual, menos onde a 084 registra a diferença).
pub fn texts_json() -> Value {
    json!({
        // a lista de fichas vazia, em pedaços [texto, em negrito]
        "vazio_personagens": EMPTY_CHARACTERS.iter().map(|(t, b)| json!([t, b])).collect::<Vec<_>>(),
        "vazio_mesas": EMPTY_TABLES,
        // o que a linha de mensagem diz enquanto a ação corre
        "criando_personagem": CREATING_CHARACTER_TEXT,
        "criando_mesa": CREATING_TABLE_TEXT,
        "entrando": JOINING_TABLE_TEXT,
        // a chave da aba escolhida (R26)
        "chave_aba": TAB_KEY,
    })
}

fn character_json(c: &CharacterCard) -> Value {
    json!({
        "id": c.id,
        "nome": c.name,
        "conceito": c.concept,
        "onde": c.place,
        "retrato": c.portrait,
        "estilo_retrato": c.portrait_style,
        "pagina": CHARACTER_PAGE,
    })
}

fn table_json(t: &TableCard) -> Value {
    json!({
        "id": t.id,
        "nome": t.name,
        "descricao": t.description,
        "papel": t.role.label(),
        "mestre": t.role == centelha_supabase::TableRole::GameMaster,
        "convite": t.invite_code,
        "pagina": t.destination(),
    })
}

/// Uma lista: `{ "itens": [...], "erro": null, "contagem": "3" }`; com erro, `itens` vazio e o texto em `erro`.
/// `contagem` é o número da aba (texto vazio quando é zero).
fn list_json<T>(list: &Result<Vec<T>, String>, item: impl Fn(&T) -> Value) -> Value {
    match list {
        Ok(items) => json!({
            "itens": items.iter().map(item).collect::<Vec<_>>(),
            "erro": null,
            "contagem": tab_count(items.len()),
        }),
        Err(text) => json!({ "itens": [], "erro": text, "contagem": "" }),
    }
}

/// O JSON do que a abertura da página deu:
///
/// ```json
/// { "estado": "pronto", "personagens": { "itens": [...], "erro": null, "contagem": "2" },
///   "mesas": { "itens": [...], "erro": null, "contagem": "" }, "textos": { ... } }
/// ```
/// `estado` é `"pronto"`, `"sem_sessao"` (a página vai a `entrar/?proximo=`) ou `"sem_rede"` (a sessão guardada
/// venceu e o servidor não respondeu; a página oferece tentar de novo).
pub fn lists_json(loaded: &Loaded) -> Value {
    match loaded {
        Loaded::Ready(lists) => json!({
            "estado": "pronto",
            "personagens": list_json(&lists.characters, character_json),
            "mesas": list_json(&lists.tables, table_json),
            "textos": texts_json(),
        }),
        Loaded::NoSession => json!({ "estado": "sem_sessao", "textos": texts_json() }),
        Loaded::Unreachable => json!({ "estado": "sem_rede", "textos": texts_json() }),
    }
}

/// O JSON do que uma ação deu: `{ "ok": true, "pagina": "mesa", "id": "..." }`, ou `{ "ok": false, "mensagem":
/// "..." }`, ou `{ "ok": false, "estado": "sem_sessao" }` / `"sem_rede"`.
pub fn action_json(result: &ActionResult) -> Value {
    match result {
        ActionResult::Done { page, id } => json!({ "ok": true, "pagina": page, "id": id }),
        ActionResult::Failed(text) => json!({ "ok": false, "mensagem": text }),
        ActionResult::NoSession => json!({ "ok": false, "estado": "sem_sessao" }),
        ActionResult::Unreachable => json!({ "ok": false, "estado": "sem_rede" }),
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
