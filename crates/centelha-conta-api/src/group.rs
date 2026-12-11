//! O corpo da aba Grupo (a página `mesa/grupo`, tarefa 092) pelo pacote da conta: a sessão e os nomes e retratos já
//! lidos, que ficam guardados enquanto a página vive (o `CACHE_NOMES` e o `CACHE_URL` do site atual). Os pedidos,
//! a ordem, os cartões e os textos são do `centelha-supabase` (`group_page`, com paridade contra o `grupo.astro`).

use std::cell::RefCell;

use centelha_supabase::{
    Auth, ChangeError, Client, GroupApi, GroupChange, GroupContext, GroupRead, ImageCache,
    MembersRead, NameCache, Remote, SessionStorage, Transport,
};

use serde_json::Value;

use crate::files::with_session;

/// O [`GroupApi`] com a sessão do navegador.
#[derive(Debug)]
pub struct GroupSessionApi<'a, T: Transport, S: SessionStorage> {
    auth: &'a Auth<S>,
    client: &'a Client<T>,
    now_ms: fn() -> i64,
    names: &'a RefCell<NameCache>,
    images: &'a RefCell<ImageCache>,
}

impl<'a, T: Transport, S: SessionStorage> GroupSessionApi<'a, T, S> {
    pub fn new(
        auth: &'a Auth<S>,
        client: &'a Client<T>,
        now_ms: fn() -> i64,
        names: &'a RefCell<NameCache>,
        images: &'a RefCell<ImageCache>,
    ) -> Self {
        GroupSessionApi {
            auth,
            client,
            now_ms,
            names,
            images,
        }
    }
}

impl<T: Transport, S: SessionStorage> GroupApi for GroupSessionApi<'_, T, S> {
    async fn read(&self, ctx: &GroupContext) -> Remote<GroupRead> {
        // os guardados só se tocam fora da espera da rede: uma cópia vai, e o que ela aprendeu volta
        let mut names = self.names.borrow().clone();
        let mut images = self.images.borrow().clone();
        let read = with_session(self.auth, self.client, (self.now_ms)(), async |s, _| {
            self.client
                .read_group(&s, ctx, &mut names, &mut images, locale_compare)
                .await
        })
        .await;
        if matches!(read, Remote::Ready(_)) {
            *self.names.borrow_mut() = names;
            *self.images.borrow_mut() = images;
        }
        read
    }

    async fn members(&self, ctx: &GroupContext) -> Remote<MembersRead> {
        let mut names = self.names.borrow().clone();
        let read = with_session(self.auth, self.client, (self.now_ms)(), async |s, _| {
            self.client.read_members(&s, ctx, &mut names).await
        })
        .await;
        if matches!(read, Remote::Ready(_)) {
            *self.names.borrow_mut() = names;
        }
        read
    }

    async fn change(
        &self,
        ctx: &GroupContext,
        change: GroupChange,
    ) -> Remote<Result<(), ChangeError>> {
        with_session(self.auth, self.client, (self.now_ms)(), async |s, _| {
            self.client.change_group(&s, ctx, &change).await
        })
        .await
    }

    async fn create_slot(
        &self,
        ctx: &GroupContext,
        name: &str,
        concept: &str,
        label: &str,
    ) -> Remote<Result<Option<String>, String>> {
        with_session(self.auth, self.client, (self.now_ms)(), async |s, _| {
            self.client
                .create_group_slot(&s, ctx, name, concept, label)
                .await
        })
        .await
    }

    async fn claim(&self, _ctx: &GroupContext, code: &str) -> Remote<Result<String, String>> {
        with_session(self.auth, self.client, (self.now_ms)(), async |s, _| {
            self.client.claim_group_slot(&s, code).await
        })
        .await
    }

    async fn save_summary(
        &self,
        _ctx: &GroupContext,
        character_id: &str,
        summary: &Value,
    ) -> Remote<()> {
        with_session(self.auth, self.client, (self.now_ms)(), async |s, _| {
            self.client
                .save_group_summary(&s, character_id, summary)
                .await;
        })
        .await
    }
}

/// `String(a).localeCompare(String(b))`: no navegador, o do próprio navegador (o mesmo do site atual, sem o
/// motor no pacote da conta); no nativo, a ordem dos textos.
pub(crate) fn locale_compare(a: &str, b: &str) -> std::cmp::Ordering {
    #[cfg(target_arch = "wasm32")]
    {
        js_sys::JsString::from(a)
            .locale_compare(b, &js_sys::Array::new(), &js_sys::Object::new())
            .cmp(&0)
    }
    // só para compilar fora do wasm: no nativo ninguém chama o `GroupSessionApi` (os testes da ordem são os do
    // `centelha-supabase`, com o comparador do motor, e a Prova 2, com o do navegador)
    #[cfg(not(target_arch = "wasm32"))]
    {
        a.cmp(b)
    }
}
