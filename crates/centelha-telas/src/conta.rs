//! A tela de `conta/` (Minha Conta, F2, tarefa 106): quem está e "Excluir minha conta".
//!
//! Port do `<script>` de `src/pages/conta.astro` do site atual (05ec83bc). Os elementos são os do HTML fixo que o
//! gerador escreve (`centelha-web`, `site/account_pages.rs`); os `id` estão em [`ids`].
//!
//! Diferenças de propósito:
//! - sem a parte da senha (R41: no Rust a entrada é por link no e-mail, e não há senha para trocar);
//! - "Você entrou como", no lugar do "Conectada como", que dava gênero a toda conta;
//! - o link "Administração" aparece aqui quando o `eh_admin` responde `true` (no atual era o "Admin" do menu, que
//!   chamava o `eh_admin` em toda página).
//!
//! Defeitos do site atual que não vêm junto (regra 9):
//! - o duplo clique em "Excluir minha conta" podia pedir a exclusão duas vezes: o botão fica desligado enquanto o
//!   pedido corre;
//! - a sessão que não dá para renovar por falta de rede deixava "Carregando…" para sempre.

#[cfg(target_arch = "wasm32")]
mod browser;
#[cfg(target_arch = "wasm32")]
pub use browser::montar;

use std::future::Future;

use centelha_supabase::{
    AccountApi, AccountRead, DELETE_MY_AGAIN_OK, DELETE_MY_AGAIN_TEXT, DELETE_MY_AGAIN_TITLE,
    DELETE_MY_OK, DELETE_MY_TEXT, DELETE_MY_TITLE, Deleted,
};

use crate::{UNREACHABLE_TEXT, login_url};

/// Os `id` dos elementos da página.
pub mod ids {
    pub const LOADING: &str = "carregando";
    pub const CONTENT: &str = "pg";
    pub const EMAIL: &str = "conta-email";
    pub const ADMIN_LINK: &str = "conta-admin";
    pub const DELETE: &str = "btn-excluir";
    pub const DELETE_MESSAGE: &str = "msg-excluir";
}

/// O que a tela pede à página (o DOM no navegador; uma página de mentira no teste).
pub trait Page {
    /// Esconde o "Carregando…" e mostra a conta com o e-mail; `admin` mostra o link "Administração".
    fn show_content(&self, email: &str, admin: bool);
    /// Troca o "Carregando…" por um aviso de erro (a página não abriu).
    fn loading_failed(&self, text: &str);
    /// A mensagem ao lado do botão; `error` pinta de erro.
    fn say(&self, text: &str, error: bool);
    /// Liga ou desliga o botão "Excluir minha conta".
    fn set_busy(&self, busy: bool);
    /// O `uiConfirmar` com `perigo`: `true` só quando a pessoa confirma.
    fn confirm(&self, title: &str, text: &str, ok: &str) -> impl Future<Output = bool>;
    /// Vai para outra página (`location.href`).
    fn go(&self, url: &str);
    /// Vai para a entrada sem deixar esta página no histórico (`location.replace`).
    fn replace(&self, url: &str);
    /// O caminho desta página com a consulta.
    fn here(&self) -> String;
}

/// Abre a página: sem sessão, a entrada; sem rede, o aviso; com sessão, a conta. Devolve se abriu.
pub async fn load<P: Page, A: AccountApi>(page: &P, api: &A, base: &str) -> bool {
    match api.read_account().await {
        AccountRead::NoSession => {
            page.replace(&login_url(base, &page.here()));
            false
        }
        AccountRead::Unreachable => {
            page.loading_failed(UNREACHABLE_TEXT);
            false
        }
        AccountRead::Ready { email, is_admin } => {
            page.show_content(&email, is_admin);
            true
        }
    }
}

/// "Excluir minha conta": as duas confirmações do atual, a exclusão e, quando deu, sair e voltar ao início. O
/// botão fica desligado desde o clique: o diálogo leva um instante para fechar, e um segundo clique nesse meio
/// abria outra pergunta e pedia a exclusão de novo.
pub async fn delete<P: Page, A: AccountApi>(page: &P, api: &A, base: &str) {
    page.set_busy(true);
    if !page
        .confirm(DELETE_MY_TITLE, DELETE_MY_TEXT, DELETE_MY_OK)
        .await
        || !page
            .confirm(
                DELETE_MY_AGAIN_TITLE,
                DELETE_MY_AGAIN_TEXT,
                DELETE_MY_AGAIN_OK,
            )
            .await
    {
        page.set_busy(false);
        return;
    }
    match api.delete_my_account().await {
        Deleted::Done => {
            api.sign_out().await;
            page.go(base);
        }
        Deleted::Failed(text) => {
            page.say(&text, true);
            page.set_busy(false);
        }
        Deleted::NoSession => page.replace(&login_url(base, &page.here())),
        Deleted::Unreachable => {
            page.say(UNREACHABLE_TEXT, true);
            page.set_busy(false);
        }
    }
}
