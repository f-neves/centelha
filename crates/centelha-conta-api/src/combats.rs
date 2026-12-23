//! O [`CombatsApi`] com a sessão da conta (tarefa 145, F6a).

use centelha_supabase::{
    CombatsApi, Remote, SessionStorage, TableCombat, Transport, combats_error_text,
};

use crate::files::with_session;
use crate::tables::SessionApi;

impl<T: Transport, S: SessionStorage> CombatsApi for SessionApi<'_, T, S> {
    async fn combats(&self, table_id: &str) -> Remote<Result<Vec<TableCombat>, String>> {
        with_session(self.auth(), self.client(), self.now(), async |s, _| {
            self.client()
                .table_combats(&s, table_id)
                .await
                .map_err(|e| combats_error_text(&e))
        })
        .await
    }

    async fn end_combat(&self, combat_id: &str, end: bool) -> Remote<Result<(), String>> {
        with_session(self.auth(), self.client(), self.now(), async |s, _| {
            self.client()
                .end_combat(&s, combat_id, end)
                .await
                .map_err(|e| combats_error_text(&e))
        })
        .await
    }
}
