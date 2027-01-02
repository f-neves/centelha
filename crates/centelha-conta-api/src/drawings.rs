//! O [`DrawingsApi`] e o [`GuideApi`] com a sessão da conta (ADR 0023): os desenhos de mapa do Mestre, e a imagem por baixo
//! deles.

use centelha_supabase::{
    DrawingError, DrawingFault, DrawingSaved, DrawingsApi, Error, GuideApi, GuideError, GuideFault,
    GuideFile, NotOpened, Remote, SessionStorage, TableDrawing, Transport, WholeDrawing, within,
};

use crate::combats::{ANSWER_MS, OPEN_MS};
use crate::files::with_session;
use crate::tables::SessionApi;

/// O prazo do pedido que leva ou traz o texto do desenho, que pode ter 1 MB, em milissegundos.
pub const TEXT_MS: f64 = 30_000.0;

/// O prazo de levar ou trazer a imagem, de até 3 MB, em milissegundos.
pub const IMAGE_MS: f64 = 90_000.0;

/// Um pedido ao banco, com o prazo. Só ele: a renovação da sessão, abandonada no meio, perderia o token novo.
async fn asked<T: Transport, R>(
    transport: &T,
    ms: f64,
    work: impl Future<Output = Result<R, Error>>,
) -> Result<R, DrawingError> {
    match within(work, transport.sleep(ms)).await {
        Some(r) => r.map_err(|e| DrawingError::from(&e)),
        None => Err(DrawingError::new(
            DrawingFault::Unsure,
            "O servidor demorou a responder. Tente de novo.",
        )),
    }
}

impl<T: Transport, S: SessionStorage> DrawingsApi for SessionApi<'_, T, S> {
    async fn drawings(&self, table_id: &str) -> Remote<Result<Vec<TableDrawing>, DrawingError>> {
        with_session(self.auth(), self.client(), self.now(), async |s, _| {
            let c = self.client();
            asked(c.transport(), ANSWER_MS, c.table_drawings(&s, table_id)).await
        })
        .await
    }

    async fn drawing(&self, drawing_id: &str) -> Remote<Result<WholeDrawing, DrawingError>> {
        with_session(self.auth(), self.client(), self.now(), async |s, _| {
            let c = self.client();
            asked(c.transport(), TEXT_MS, c.read_drawing(&s, drawing_id)).await
        })
        .await
    }

    async fn create_drawing(
        &self,
        table_id: &str,
        id: &str,
        name: &str,
        text: &str,
    ) -> Remote<Result<TableDrawing, DrawingError>> {
        with_session(self.auth(), self.client(), self.now(), async |s, _| {
            let c = self.client();
            let work = c.create_drawing(&s, table_id, id, name, text);
            asked(c.transport(), TEXT_MS, work).await
        })
        .await
    }

    async fn save_drawing(
        &self,
        drawing_id: &str,
        version: i64,
        text: &str,
    ) -> Remote<Result<DrawingSaved, DrawingError>> {
        with_session(self.auth(), self.client(), self.now(), async |s, _| {
            let c = self.client();
            let work = c.save_drawing(&s, drawing_id, version, text);
            asked(c.transport(), TEXT_MS, work).await
        })
        .await
    }

    async fn rename_drawing(
        &self,
        drawing_id: &str,
        name: &str,
    ) -> Remote<Result<(), DrawingError>> {
        with_session(self.auth(), self.client(), self.now(), async |s, _| {
            let c = self.client();
            let work = c.rename_drawing(&s, drawing_id, name);
            asked(c.transport(), ANSWER_MS, work).await
        })
        .await
    }

    async fn delete_drawing(&self, drawing_id: &str) -> Remote<Result<(), DrawingError>> {
        with_session(self.auth(), self.client(), self.now(), async |s, _| {
            let c = self.client();
            asked(c.transport(), ANSWER_MS, c.delete_drawing(&s, drawing_id)).await
        })
        .await
    }

    async fn new_drawn_combat(
        &self,
        table_id: &str,
        name: &str,
        text: &str,
    ) -> Remote<Result<String, NotOpened>> {
        with_session(self.auth(), self.client(), self.now(), async |s, _| {
            let c = self.client();
            let work = c.new_drawn_combat(&s, table_id, name, text);
            // o prazo pode acabar com o pedido da função no ar: quem diz se abriu é a lista
            within(work, c.transport().sleep(OPEN_MS))
                .await
                .unwrap_or_else(|| Err(NotOpened::unsure()))
        })
        .await
    }
}

/// Como [`asked`], para a imagem.
async fn carried<T: Transport, R>(
    transport: &T,
    ms: f64,
    work: impl Future<Output = Result<R, GuideError>>,
) -> Result<R, GuideError> {
    within(work, transport.sleep(ms)).await.unwrap_or_else(|| {
        Err(GuideError::new(
            GuideFault::Unsure,
            "O servidor demorou a responder. Tente de novo.",
        ))
    })
}

impl<T: Transport, S: SessionStorage> GuideApi for SessionApi<'_, T, S> {
    async fn send_guide(
        &self,
        table_id: &str,
        file: &str,
        bytes: &[u8],
    ) -> Remote<Result<(), GuideError>> {
        with_session(self.auth(), self.client(), self.now(), async |s, _| {
            let c = self.client();
            carried(
                c.transport(),
                IMAGE_MS,
                c.send_guide(&s, table_id, file, bytes),
            )
            .await
        })
        .await
    }

    async fn read_guide(&self, table_id: &str, file: &str) -> Remote<Result<Vec<u8>, GuideError>> {
        with_session(self.auth(), self.client(), self.now(), async |s, _| {
            let c = self.client();
            carried(c.transport(), IMAGE_MS, c.read_guide(&s, table_id, file)).await
        })
        .await
    }

    async fn guides(&self, table_id: &str) -> Remote<Result<Vec<GuideFile>, GuideError>> {
        with_session(self.auth(), self.client(), self.now(), async |s, _| {
            let c = self.client();
            carried(c.transport(), TEXT_MS, c.guides(&s, table_id)).await
        })
        .await
    }

    async fn delete_guide(&self, table_id: &str, file: &str) -> Remote<Result<(), GuideError>> {
        with_session(self.auth(), self.client(), self.now(), async |s, _| {
            let c = self.client();
            carried(c.transport(), TEXT_MS, c.delete_guide(&s, table_id, file)).await
        })
        .await
    }
}
