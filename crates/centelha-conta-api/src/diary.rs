//! O Diário da mesa (a página `mesa/diario`, tarefa 093) pelo pacote da conta: a sessão e depois o que o cliente
//! do Supabase faz. Os pedidos, os textos e o que cada resposta vira são do `centelha-supabase` (`diary_page`,
//! com paridade contra o script do `diario.astro`); aqui está só a sessão.
//!
//! Sem sessão não há chamada (R22): [`Remote::NoSession`] pede a entrada. Nada de tempo real (R38).

use centelha_supabase::{
    Created, DiaryApi, DiaryContext, DiaryEdit, NotesRead, Remote, SessionStorage, SessionsRead,
    Transport,
};

use crate::files::with_session;
use crate::tables::SessionApi;

impl<T: Transport, S: SessionStorage> DiaryApi for SessionApi<'_, T, S> {
    async fn sessions(&self, ctx: &DiaryContext) -> Remote<SessionsRead> {
        with_session(self.auth(), self.client(), self.now(), async |s, _| {
            self.client().read_diary_sessions(&s, ctx).await
        })
        .await
    }

    async fn notes(&self, ctx: &DiaryContext) -> Remote<NotesRead> {
        with_session(self.auth(), self.client(), self.now(), async |s, _| {
            self.client().read_diary_notes(&s, ctx).await
        })
        .await
    }

    async fn new_session(&self, ctx: &DiaryContext, today: &str) -> Remote<Created> {
        with_session(self.auth(), self.client(), self.now(), async |s, _| {
            self.client().new_diary_session(&s, ctx, today).await
        })
        .await
    }

    async fn new_note(&self, ctx: &DiaryContext) -> Remote<Created> {
        with_session(self.auth(), self.client(), self.now(), async |s, _| {
            self.client().new_diary_note(&s, ctx).await
        })
        .await
    }

    async fn edit(&self, change: &DiaryEdit) -> Remote<()> {
        with_session(self.auth(), self.client(), self.now(), async |s, _| {
            self.client().write_quietly(&s, &change.mutation()).await;
        })
        .await
    }
}
