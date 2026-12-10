//! O retrato e os arquivos da ficha salva (a página `personagem/`, tarefa 086) pelo pacote da conta: a sessão e
//! depois o que o cliente do Supabase faz. Os pedidos, os caminhos, os textos e o que cada resposta vira são do
//! `centelha-supabase` (`character_files`, com paridade contra o código da página); aqui está só a sessão.
//!
//! Sem sessão não há chamada (R22): [`Remote::NoSession`] pede a entrada. Nada de tempo real (R38).

use centelha_supabase::{
    AttachmentUpload, Auth, Client, FileItem, FileList, FileUpload, FilesApi, LinkAdd,
    PortraitUpload, Remote, Session, SessionStorage, Transport,
};

use crate::tables::{Access, SessionApi, access};

/// Roda `f` com a sessão de agora (renovada, se faltavam menos de 90 s) e o `id` de quem é.
pub async fn with_session<T, S, R>(
    auth: &Auth<S>,
    client: &Client<T>,
    now_ms: i64,
    f: impl AsyncFnOnce(Session, String) -> R,
) -> Remote<R>
where
    T: Transport,
    S: SessionStorage,
{
    match access(auth, client, now_ms).await {
        Access::Ready { session, user_id } => Remote::Ready(f(session, user_id).await),
        Access::NoSession => Remote::NoSession,
        Access::Unreachable => Remote::Unreachable,
    }
}

impl<T: Transport, S: SessionStorage> FilesApi for SessionApi<'_, T, S> {
    async fn portrait_url(&self, path: &str) -> Remote<Option<String>> {
        with_session(self.auth(), self.client(), self.now(), async |s, _| {
            self.client().portrait_url(&s, path).await
        })
        .await
    }

    async fn upload_portrait(
        &self,
        character_id: &str,
        file: &FileUpload<'_>,
    ) -> Remote<PortraitUpload> {
        let now = self.now();
        with_session(self.auth(), self.client(), now, async |s, _| {
            self.client()
                .upload_portrait(&s, character_id, file, now)
                .await
        })
        .await
    }

    async fn remove_portrait(&self, character_id: &str, path: &str) -> Remote<Result<(), String>> {
        with_session(self.auth(), self.client(), self.now(), async |s, _| {
            self.client().remove_portrait(&s, character_id, path).await
        })
        .await
    }

    async fn save_position(&self, character_id: &str, position: (f64, f64, f64)) -> Remote<()> {
        with_session(self.auth(), self.client(), self.now(), async |s, _| {
            self.client()
                .save_position(&s, character_id, position)
                .await;
        })
        .await
    }

    async fn list_files(&self, character_id: &str) -> Remote<FileList> {
        with_session(self.auth(), self.client(), self.now(), async |s, _| {
            self.client().list_files(&s, character_id).await
        })
        .await
    }

    async fn upload_attachment(
        &self,
        character_id: &str,
        table_id: Option<&str>,
        file: &FileUpload<'_>,
    ) -> Remote<AttachmentUpload> {
        let now = self.now();
        with_session(self.auth(), self.client(), now, async |s, user| {
            self.client()
                .upload_attachment(&s, &user, character_id, table_id, file, now)
                .await
        })
        .await
    }

    async fn add_link(
        &self,
        character_id: &str,
        table_id: Option<&str>,
        url: &str,
        name: &str,
    ) -> Remote<LinkAdd> {
        with_session(self.auth(), self.client(), self.now(), async |s, user| {
            self.client()
                .add_link(&s, &user, character_id, table_id, url, name)
                .await
        })
        .await
    }

    async fn open_file(&self, bucket: &str, path: &str) -> Remote<Option<String>> {
        with_session(self.auth(), self.client(), self.now(), async |s, _| {
            self.client().open_file(&s, bucket, path).await
        })
        .await
    }

    async fn remove_file(&self, item: &FileItem) -> Remote<()> {
        with_session(self.auth(), self.client(), self.now(), async |s, _| {
            self.client().remove_file(&s, item).await;
        })
        .await
    }
}
