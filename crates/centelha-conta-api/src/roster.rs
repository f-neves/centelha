//! As criaturas da mesa (a página `mesa/criaturas`, tarefa 098) pelo pacote da conta: a sessão e depois o que o
//! cliente do Supabase faz. Os pedidos, os textos e o que cada resposta vira são do `centelha-supabase`
//! (`creatures_page`, com paridade contra o script do `criaturas.astro`); aqui está só a sessão.
//!
//! Sem sessão não há chamada (R22): [`Remote::NoSession`] pede a entrada. Nada de tempo real (R38).

use centelha_supabase::{
    Remote, RosterApi, RosterContext, RosterEdit, RosterRead, RosterWrite, SessionStorage,
    Transport, VariantFields,
};
use serde_json::{Map, Value};

use crate::files::with_session;
use crate::tables::SessionApi;

impl<T: Transport, S: SessionStorage> RosterApi for SessionApi<'_, T, S> {
    async fn roster_read(&self, ctx: &RosterContext) -> Remote<RosterRead> {
        with_session(self.auth(), self.client(), self.now(), async |s, _| {
            self.client().read_roster(&s, ctx).await
        })
        .await
    }

    async fn roster_add(&self, ctx: &RosterContext, creature_id: &str) -> Remote<RosterWrite> {
        with_session(self.auth(), self.client(), self.now(), async |s, _| {
            self.client()
                .add_creature_to_table(&s, ctx, creature_id)
                .await
        })
        .await
    }

    async fn roster_toggle_visible(&self, row_id: &str, current: bool) -> Remote<RosterWrite> {
        with_session(self.auth(), self.client(), self.now(), async |s, _| {
            self.client()
                .toggle_creature_visible(&s, row_id, current)
                .await
        })
        .await
    }

    async fn roster_save_variant(
        &self,
        row_id: &str,
        fields: &VariantFields,
        base_soak: Option<&Map<String, Value>>,
    ) -> Remote<RosterWrite> {
        with_session(self.auth(), self.client(), self.now(), async |s, _| {
            self.client()
                .save_variant(&s, row_id, fields, base_soak)
                .await
        })
        .await
    }

    async fn roster_edit(&self, edit: &RosterEdit) -> Remote<()> {
        with_session(self.auth(), self.client(), self.now(), async |s, _| {
            self.client()
                .write_roster_quietly(&s, &edit.mutation())
                .await;
        })
        .await
    }
}
