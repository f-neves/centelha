//! O corpo da aba Grupo (a página `mesa/grupo`, tarefa 092) pelo pacote da conta: a sessão e os nomes e retratos já
//! lidos, que ficam guardados enquanto a página vive (o `CACHE_NOMES` e o `CACHE_URL` do site atual). Os pedidos,
//! a ordem, os cartões e os textos são do `centelha-supabase` (`group_page`, com paridade contra o `grupo.astro`).

use std::cell::RefCell;

use centelha_supabase::{
    Auth, Client, GroupApi, GroupContext, GroupRead, ImageCache, MembersRead, NameCache, Remote,
    SessionStorage, Transport,
};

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
                .read_group(
                    &s,
                    ctx,
                    &mut names,
                    &mut images,
                    centelha_engine::collate::compare,
                )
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
}
