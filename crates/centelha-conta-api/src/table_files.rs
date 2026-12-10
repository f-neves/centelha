//! Os arquivos da mesa (a página `mesa/arquivos`, tarefa 096) pelo pacote da conta: a sessão e depois o que o
//! cliente do Supabase faz. Os pedidos, os caminhos, os textos e o que cada resposta vira são do
//! `centelha-supabase` (`table_files_page`, com paridade contra o script do `arquivos.astro`); aqui está só a
//! sessão.
//!
//! Sem sessão não há chamada (R22): [`Remote::NoSession`] pede a entrada. Nada de tempo real (R38).

use centelha_supabase::{
    FileUpload, LinkResult, OpenTarget, Remote, SessionStorage, TableFileEdit, TableFileItem,
    TableFilesApi, TableFilesContext, TableFilesRead, TablePlayer, Transport, UploadResult,
};

use crate::files::with_session;
use crate::tables::SessionApi;

impl<T: Transport, S: SessionStorage> TableFilesApi for SessionApi<'_, T, S> {
    async fn table_files(&self, ctx: &TableFilesContext) -> Remote<TableFilesRead> {
        with_session(self.auth(), self.client(), self.now(), async |s, _| {
            self.client().read_table_files(&s, ctx).await
        })
        .await
    }

    async fn table_players(&self, ctx: &TableFilesContext) -> Remote<Vec<TablePlayer>> {
        with_session(self.auth(), self.client(), self.now(), async |s, _| {
            self.client().read_table_players(&s, ctx).await
        })
        .await
    }

    async fn upload_table_file(
        &self,
        ctx: &TableFilesContext,
        file: &FileUpload<'_>,
        now_ms: i64,
    ) -> Remote<UploadResult> {
        with_session(self.auth(), self.client(), self.now(), async |s, _| {
            self.client().upload_table_file(&s, ctx, file, now_ms).await
        })
        .await
    }

    async fn add_table_link(
        &self,
        ctx: &TableFilesContext,
        url: &str,
        name: &str,
        visible: bool,
    ) -> Remote<LinkResult> {
        with_session(self.auth(), self.client(), self.now(), async |s, _| {
            self.client()
                .add_table_link(&s, ctx, url, name, visible)
                .await
        })
        .await
    }

    async fn open_table_file(&self, item: &TableFileItem) -> Remote<OpenTarget> {
        with_session(self.auth(), self.client(), self.now(), async |s, _| {
            self.client().open_table_file(&s, item).await
        })
        .await
    }

    async fn edit_table_file(&self, edit: &TableFileEdit) -> Remote<()> {
        with_session(self.auth(), self.client(), self.now(), async |s, _| {
            self.client().edit_table_file(&s, edit).await;
        })
        .await
    }
}
