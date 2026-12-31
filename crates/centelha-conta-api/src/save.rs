//! Salvar e agir na ficha salva (a página `personagem/`, tarefa 087) pelo pacote da conta: a sessão e depois o
//! que o cliente do Supabase faz. Os textos, a ordem dos campos e o que cada resposta vira são do
//! `centelha-supabase` (`character_save`, com paridade contra o código da página); aqui está só a sessão.

use centelha_supabase::{
    FlowOutcome, HarmRow, Remote, SaveApi, SessionStorage, SheetAction, TextField, Transport,
    XpSave,
};
use serde_json::Value;

use crate::files::with_session;
use crate::tables::SessionApi;

impl<T: Transport, S: SessionStorage> SaveApi for SessionApi<'_, T, S> {
    async fn save_text(&self, character_id: &str, field: TextField, value: &str) -> Remote<()> {
        with_session(self.auth(), self.client(), self.now(), async |s, _| {
            self.client()
                .save_text(&s, character_id, field, value)
                .await;
        })
        .await
    }

    async fn save_sheet(
        &self,
        character_id: &str,
        sheet: &Value,
        summary: Option<&Value>,
        fallback_name: Option<&str>,
    ) -> Remote<String> {
        let now = self.now();
        with_session(self.auth(), self.client(), now, async |s, _| {
            self.client()
                .save_sheet(&s, character_id, sheet, summary, fallback_name, now)
                .await
        })
        .await
    }

    async fn save_xp(&self, character_id: &str, input: &str) -> Remote<XpSave> {
        let now = self.now();
        with_session(self.auth(), self.client(), now, async |s, user| {
            self.client()
                .save_xp(&s, &user, character_id, input, now)
                .await
        })
        .await
    }

    async fn run_flow(&self, character_id: &str, action: SheetAction<'_>) -> Remote<FlowOutcome> {
        with_session(self.auth(), self.client(), self.now(), async |s, _| {
            self.client().run_flow(&s, character_id, action).await
        })
        .await
    }
}

impl<T: Transport, S: SessionStorage> centelha_supabase::StrainApi for SessionApi<'_, T, S> {
    async fn read_strain(&self, character_id: &str) -> Option<u32> {
        let read = with_session(self.auth(), self.client(), self.now(), async |s, _| {
            self.client().strain(&s, character_id).await.ok()
        })
        .await;
        match read {
            Remote::Ready(degree) => degree,
            Remote::NoSession | Remote::Unreachable => None,
        }
    }

    async fn save_strain(&self, character_id: &str, degree: u32) -> Remote<Result<u32, String>> {
        with_session(self.auth(), self.client(), self.now(), async |s, _| {
            self.client()
                .set_strain(&s, character_id, degree)
                .await
                .map_err(|e| centelha_supabase::strain_error_text(&e))
        })
        .await
    }
}

impl<T: Transport, S: SessionStorage> centelha_supabase::HarmApi for SessionApi<'_, T, S> {
    async fn read_harm(&self, character_id: &str) -> Remote<Result<HarmRow, String>> {
        with_session(self.auth(), self.client(), self.now(), async |s, _| {
            self.client()
                .harm(&s, character_id)
                .await
                .map_err(|e| centelha_supabase::harm_error_text(&e))
        })
        .await
    }

    async fn save_harm(
        &self,
        character_id: &str,
        marks: HarmRow,
    ) -> Remote<Result<HarmRow, String>> {
        with_session(self.auth(), self.client(), self.now(), async |s, _| {
            self.client()
                .set_harm(&s, character_id, marks)
                .await
                .map_err(|e| centelha_supabase::harm_error_text(&e))
        })
        .await
    }
}
