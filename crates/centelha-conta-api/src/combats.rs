//! O [`CombatsApi`] com a sessão da conta (tarefa 145, F6a).

use centelha_supabase::{
    CombatsApi, Error, NotOpened, Remote, SessionStorage, SharedCombat, SharedCombatsApi,
    TableCombat, Transport, combats_error_text, within,
};

use crate::files::with_session;
use crate::tables::SessionApi;

/// Quanto se espera cada resposta do banco, em milissegundos: um botão por vez, e sem prazo o que não responde travaria todos.
pub const ANSWER_MS: f64 = 10_000.0;
/// O prazo de abrir um combate, que são até três pedidos.
pub const OPEN_MS: f64 = 20_000.0;
/// A frase da leitura que passou do prazo.
pub const LIST_LATE: &str =
    "O servidor demorou a responder. Recarregue a página para tentar de novo.";
/// A de quem grava (encerrar, reabrir, mostrar): o banco pode ter gravado.
pub const WRITE_LATE: &str =
    "O servidor demorou a responder. Confira na lista se deu certo antes de tentar de novo.";

/// Um pedido ao banco, com o prazo. Só ele: a renovação da sessão, abandonada no meio, perderia o token novo.
async fn asked<T: Transport, R>(
    transport: &T,
    late: &str,
    work: impl Future<Output = Result<R, Error>>,
) -> Result<R, String> {
    match within(work, transport.sleep(ANSWER_MS)).await {
        Some(r) => r.map_err(|e| combats_error_text(&e)),
        None => Err(late.to_owned()),
    }
}

impl<T: Transport, S: SessionStorage> CombatsApi for SessionApi<'_, T, S> {
    async fn combats(&self, table_id: &str) -> Remote<Result<Vec<TableCombat>, String>> {
        with_session(self.auth(), self.client(), self.now(), async |s, _| {
            let c = self.client();
            asked(c.transport(), LIST_LATE, c.table_combats(&s, table_id)).await
        })
        .await
    }

    async fn end_combat(&self, combat_id: &str, end: bool) -> Remote<Result<(), String>> {
        with_session(self.auth(), self.client(), self.now(), async |s, _| {
            let c = self.client();
            asked(c.transport(), WRITE_LATE, c.end_combat(&s, combat_id, end)).await
        })
        .await
    }

    async fn show_combat(&self, combat_id: &str, name: Option<&str>) -> Remote<Result<(), String>> {
        with_session(self.auth(), self.client(), self.now(), async |s, _| {
            let c = self.client();
            asked(
                c.transport(),
                WRITE_LATE,
                c.show_combat(&s, combat_id, name),
            )
            .await
        })
        .await
    }

    async fn new_combat(
        &self,
        table_id: &str,
        name: &str,
        text: &str,
    ) -> Remote<Result<String, NotOpened>> {
        with_session(self.auth(), self.client(), self.now(), async |s, user| {
            let c = self.client();
            let work = c.new_combat(&s, &user, table_id, name, text);
            // o prazo pode acabar com o último pedido no ar: quem diz se abriu é a lista
            within(work, c.transport().sleep(OPEN_MS))
                .await
                .unwrap_or_else(|| Err(NotOpened::unsure()))
        })
        .await
    }
}

impl<T: Transport, S: SessionStorage> SharedCombatsApi for SessionApi<'_, T, S> {
    async fn shared_combats(&self, table_id: &str) -> Remote<Result<Vec<SharedCombat>, String>> {
        with_session(self.auth(), self.client(), self.now(), async |s, _| {
            let c = self.client();
            asked(c.transport(), LIST_LATE, c.shared_combats(&s, table_id)).await
        })
        .await
    }
}
