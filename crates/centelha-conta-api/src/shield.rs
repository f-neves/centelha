//! O Escudo do mestre (a aba `escudo` da mesa, F8) pelo pacote da conta: a sessão e depois o que o cliente do
//! Supabase faz. Os pedidos, os textos e o que cada resposta vira são do `centelha-supabase` (`shield_page`, com
//! paridade contra o script do `mesa.astro` e do `mesa-revelacao.ts`); aqui está só a sessão.
//!
//! Sem sessão não há chamada (R22): [`Remote::NoSession`] pede a entrada. Nada de tempo real (R38).

use centelha_supabase::{
    HooksRead, ImageCache, NameCache, QuickNotesRead, ReleasedRead, Remote, SessionStorage,
    ShieldApi, ShieldContext, ShieldGroupRead, Transport, set_reveal_error_text,
};
use serde_json::Value;

use crate::files::with_session;
use crate::tables::SessionApi;

impl<T: Transport, S: SessionStorage> ShieldApi for SessionApi<'_, T, S> {
    async fn group(&self, ctx: &ShieldContext) -> Remote<ShieldGroupRead> {
        with_session(self.auth(), self.client(), self.now(), async |s, _| {
            // a página lê o grupo uma vez: os nomes e os retratos não precisam durar além disso
            let (mut names, mut images) = (NameCache::new(), ImageCache::new());
            self.client()
                .read_shield_group(&s, ctx, &mut names, &mut images)
                .await
        })
        .await
    }

    async fn hooks(&self, ctx: &ShieldContext) -> Remote<HooksRead> {
        with_session(self.auth(), self.client(), self.now(), async |s, _| {
            self.client().read_shield_hooks(&s, ctx).await
        })
        .await
    }

    async fn quick_notes(&self, ctx: &ShieldContext) -> Remote<QuickNotesRead> {
        with_session(self.auth(), self.client(), self.now(), async |s, _| {
            self.client().read_quick_notes(&s, ctx).await
        })
        .await
    }

    async fn released(&self, ctx: &ShieldContext) -> Remote<ReleasedRead> {
        with_session(self.auth(), self.client(), self.now(), async |s, _| {
            self.client().read_released(&s, ctx).await
        })
        .await
    }

    async fn save_reveal(&self, ctx: &ShieldContext, reveal: &Value) -> Remote<Result<(), String>> {
        with_session(self.auth(), self.client(), self.now(), async |s, _| {
            self.client()
                .set_reveal(&s, &ctx.table_id, reveal)
                .await
                .map_err(|e| set_reveal_error_text(&e))
        })
        .await
    }
}
