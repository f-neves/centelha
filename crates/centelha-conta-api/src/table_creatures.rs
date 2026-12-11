//! O "Adicionar à Mesa" do bestiário (tarefa 108) pelo pacote das Criaturas: a sessão e depois o que o cliente do
//! Supabase faz. Os pedidos, a ordem, a regra do duplicado e os textos são do `centelha-supabase`
//! (`table_creatures`, com paridade contra o script do `bestiario.astro`); aqui está só a sessão.
//!
//! Sem sessão não há chamada (R22): [`Remote::NoSession`] faz a janela pedir a entrada.

use centelha_supabase::{MasterTables, Remote, SessionStorage, TableCreaturesApi, Transport};

use crate::files::with_session;
use crate::group::locale_compare;
use crate::tables::SessionApi;

impl<T: Transport, S: SessionStorage> TableCreaturesApi for SessionApi<'_, T, S> {
    async fn master_tables(&self, creature_id: &str) -> Remote<MasterTables> {
        with_session(self.auth(), self.client(), self.now(), async |s, user| {
            self.client()
                .read_master_tables(&s, &user, creature_id, locale_compare)
                .await
        })
        .await
    }

    async fn save_creature_tables(
        &self,
        creature_id: &str,
        add: &[&str],
        remove: &[&str],
    ) -> Remote<Result<(), String>> {
        with_session(self.auth(), self.client(), self.now(), async |s, _| {
            self.client()
                .save_creature_tables(&s, creature_id, add, remove)
                .await
        })
        .await
    }
}
