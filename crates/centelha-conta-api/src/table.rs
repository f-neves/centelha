//! Abrir a mesa (o cabeçalho de toda página da mesa, F5) pelo pacote da conta: a sessão e depois o que
//! o cliente do Supabase faz. Os pedidos, as abas, a trilha, os textos e o que cada resposta vira são do
//! `centelha-supabase` (`table_open`, com paridade contra o `mesa-core.ts`); aqui estão a sessão e os nomes já
//! lidos, que ficam guardados enquanto a página vive (o `CACHE_NOMES` do site atual).
//!
//! Sem sessão não há chamada (R22): [`TableOpened::NoSession`] e [`Remote::NoSession`] pedem a entrada. Nada de
//! tempo real (R38).

use std::cell::RefCell;
use std::collections::HashMap;

use centelha_supabase::{
    Auth, Client, NO_TABLE_TEXT, NameCache, Remote, SessionStorage, TableApi, TableOpened,
    Transport, profile_names_query,
};
use serde_json::Value;

use crate::files::with_session;
use crate::tables::{Access, access};

/// O [`TableApi`] com a sessão do navegador: o que a tela da mesa recebe. `now_ms` dá o relógio (o `Date.now()`
/// no navegador, um valor fixo no teste); `names` guarda os nomes já lidos.
#[derive(Debug)]
pub struct TableSessionApi<'a, T: Transport, S: SessionStorage> {
    auth: &'a Auth<S>,
    client: &'a Client<T>,
    now_ms: fn() -> i64,
    names: &'a RefCell<NameCache>,
}

impl<'a, T: Transport, S: SessionStorage> TableSessionApi<'a, T, S> {
    pub fn new(
        auth: &'a Auth<S>,
        client: &'a Client<T>,
        now_ms: fn() -> i64,
        names: &'a RefCell<NameCache>,
    ) -> Self {
        TableSessionApi {
            auth,
            client,
            now_ms,
            names,
        }
    }
}

impl<T: Transport, S: SessionStorage> TableApi for TableSessionApi<'_, T, S> {
    async fn open_table(&self, table_id: Option<&str>, tab: &str) -> TableOpened {
        // Sem o `?id=`, o aviso vem antes da sessão, com ou sem ela, como no `abrirMesa` do atual (tarefa 130).
        if table_id.is_none_or(str::is_empty) {
            return TableOpened::Failed(NO_TABLE_TEXT.to_owned());
        }
        match access(self.auth, self.client, (self.now_ms)()).await {
            Access::Ready { session, user_id } => {
                self.client
                    .open_table(&session, &user_id, table_id, tab)
                    .await
            }
            Access::NoSession => TableOpened::NoSession,
            Access::Unreachable => TableOpened::Unreachable,
        }
    }

    async fn regenerate_code(&self, table_id: &str) -> Remote<Result<String, String>> {
        with_session(self.auth, self.client, (self.now_ms)(), async |s, _| {
            self.client.regenerate_table_code(&s, table_id).await
        })
        .await
    }

    async fn edit_table(
        &self,
        table_id: &str,
        name: &Value,
        description: &str,
    ) -> Remote<Result<(), String>> {
        with_session(self.auth, self.client, (self.now_ms)(), async |s, _| {
            self.client
                .edit_table(&s, table_id, name, description)
                .await
        })
        .await
    }

    async fn leave_table(&self, table_id: &str) -> Remote<()> {
        with_session(
            self.auth,
            self.client,
            (self.now_ms)(),
            async |s, user_id| {
                self.client.leave_table(&s, table_id, &user_id).await;
            },
        )
        .await
    }

    async fn names(&self, ids: &[String]) -> Remote<HashMap<String, String>> {
        // o guardado só se toca fora da espera da rede: duas chamadas juntas não brigam por ele
        let missing = self.names.borrow().missing(ids.iter().map(String::as_str));
        if missing.is_empty() {
            return Remote::Ready(self.names.borrow().snapshot());
        }
        let read = with_session(self.auth, self.client, (self.now_ms)(), async |s, _| {
            // o erro desta leitura nunca é lido: sem resposta, o nome fica vazio (e guardado assim)
            self.client
                .select(&s, &profile_names_query(&missing))
                .await
                .unwrap_or_default()
        })
        .await;
        match read {
            Remote::Ready(rows) => {
                let mut cache = self.names.borrow_mut();
                cache.store(&missing, &rows);
                Remote::Ready(cache.snapshot())
            }
            Remote::NoSession => Remote::NoSession,
            Remote::Unreachable => Remote::Unreachable,
        }
    }
}
