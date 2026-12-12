//! A tela de `admin/` (Administração, F11, tarefa 106): as contas do site e o "Excluir" de cada uma.
//!
//! Port do `<script>` de `src/pages/admin.astro` do site atual (05ec83bc). Os elementos são os do HTML fixo que o
//! gerador escreve (`centelha-web`, `site/account_pages.rs`); os `id` estão em [`ids`].
//!
//! A página só abre quando o `eh_admin` responde `true`; qualquer falha dele é "Acesso restrito." (R22). É um
//! portão de interface: o banco confere de novo dentro de `admin_listar_contas` e de `admin_excluir_conta`.
//!
//! Diferenças de propósito: sem o "Definir senha" (R41) e sem promover admin (R40).
//!
//! Defeitos do site atual que não vêm junto (regra 9):
//! - a data que não se lê (`criado_em` vazio ou torto) aparecia como "Invalid Date": aqui fica vazia;
//! - o `id` da conta ia sem escape no `data-uid`;
//! - o duplo clique em "Excluir" podia pedir a exclusão duas vezes: o botão fica desligado enquanto o pedido
//!   corre;
//! - a sessão que não dá para renovar por falta de rede deixava "Carregando…" para sempre;
//! - depois de excluir, uma releitura lenta que chegava por último recolocava a linha excluída: todos os
//!   "Excluir" ficam desligados até a releitura terminar (tarefa 125);
//! - a releitura que dava "Acesso restrito." deixava a tabela velha à vista, e a que falhava por rede deixava o
//!   botão desligado sem aviso.
//!
//! Diferença de propósito: depois de excluir, a releitura pergunta o `eh_admin` de novo antes da lista (passa pelo
//! `read_admin`, como o [`load`]). O atual relê só a lista (`render`, `admin.astro:40-41`).
//!
//! Diferenças de propósito da tarefa 128:
//! - o admin que exclui a própria conta sai (só se a sessão guardada ainda for dela) e volta ao início;
//! - a linha excluída sai antes da releitura, para uma releitura sem rede não religar o botão dela;
//! - a pergunta usa o e-mail, o nome ou o id (o atual deixava o espaço vazio sem e-mail);
//! - a troca de sessão noutra aba esconde a tabela e confere o `eh_admin` de novo (o atual a deixava à vista).

#[cfg(target_arch = "wasm32")]
mod browser;
#[cfg(target_arch = "wasm32")]
pub use browser::montar;

use std::fmt::Write as _;
use std::future::Future;

use centelha_supabase::{
    Account, AccountApi, AdminApi, AdminRead, DELETE_ACCOUNT_OK, DELETE_ACCOUNT_TITLE, Deleted,
    delete_account_text,
};

use crate::{UNREACHABLE_TEXT, escape, login_url};

/// Os `id` dos elementos da página.
pub mod ids {
    pub const LOADING: &str = "carregando";
    pub const DENIED: &str = "negado";
    pub const CONTENT: &str = "pg";
    pub const TABLE: &str = "contas-tab";
}

/// O que a tela pede à página (o DOM no navegador; uma página de mentira no teste).
pub trait Page {
    /// Esconde o "Carregando…" e a lista, e mostra "Acesso restrito.".
    fn show_denied(&self);
    /// Esconde o "Carregando…" e mostra a lista.
    fn show_content(&self);
    /// Troca o "Carregando…" por um aviso de erro.
    fn loading_failed(&self, text: &str);
    /// O HTML de dentro da tabela das contas.
    fn set_table(&self, html: &str);
    /// Liga ou desliga todos os "Excluir" da tabela.
    fn set_busy(&self, busy: bool);
    /// O `uiConfirmar` com `perigo`.
    fn confirm(&self, title: &str, text: &str, ok: &str) -> impl Future<Output = bool>;
    /// O `uiErro`.
    fn error(&self, text: &str) -> impl Future<Output = ()>;
    /// `new Date(iso).toLocaleDateString('pt-BR')`, ou vazio quando a data não se lê.
    fn date(&self, iso: &str) -> String;
    fn go(&self, url: &str);
    /// Vai para a entrada sem deixar esta página no histórico.
    fn replace(&self, url: &str);
    /// O caminho desta página com a consulta.
    fn here(&self) -> String;
}

/// O HTML de dentro de `#contas-tab`: o cabeçalho e uma linha por conta, ou a recusa do banco numa célula.
pub fn table_html(
    accounts: &Result<Vec<Account>, String>,
    me: &str,
    date: impl Fn(&str) -> String,
) -> String {
    let rows = match accounts {
        Ok(rows) => rows,
        Err(text) => return format!("<tr><td class=\"erro\">{}</td></tr>", escape(text)),
    };
    let mut out = String::from(
        "<thead><tr><th>Nome</th><th>E-mail</th><th>Criada</th><th>Admin</th><th>Ações</th></tr></thead><tbody>",
    );
    for c in rows {
        let you = if c.id == me {
            " <span class=\"muted\">(você)</span>"
        } else {
            ""
        };
        let _ = write!(
            out,
            "<tr data-uid=\"{id}\" data-label=\"{label}\"><td>{name}</td><td>{email}{you}</td><td class=\"muted\">{created}</td><td>{admin}</td><td class=\"acoes\"><button type=\"button\" class=\"btn mini perigo\" data-act=\"excluir\">Excluir</button></td></tr>",
            label = escape(
                [&c.email, &c.name]
                    .into_iter()
                    .find(|s| !s.is_empty())
                    .unwrap_or(&c.id)
            ),
            id = escape(&c.id),
            email = escape(&c.email),
            name = escape(&c.name),
            created = escape(&date(&c.created_at)),
            admin = if c.is_admin { "★" } else { "" },
        );
    }
    out.push_str("</tbody>");
    out
}

/// Abre a página. Devolve o `id` de quem está quando é admin e a lista foi escrita.
pub async fn load<P: Page, A: AdminApi>(page: &P, api: &A, base: &str) -> Option<String> {
    answer(page, base, api.read_admin().await)
}

fn answer<P: Page>(page: &P, base: &str, read: AdminRead) -> Option<String> {
    match read {
        AdminRead::Superseded => None,
        AdminRead::NoSession => {
            page.replace(&login_url(base, &page.here()));
            None
        }
        AdminRead::Unreachable => {
            page.loading_failed(UNREACHABLE_TEXT);
            None
        }
        AdminRead::NotAdmin => {
            page.show_denied();
            None
        }
        AdminRead::Ready { user_id, accounts } => {
            page.show_content();
            page.set_table(&table_html(&accounts, &user_id, |d| page.date(d)));
            Some(user_id)
        }
    }
}

/// "Excluir" de uma conta: confirma, exclui e, quando deu, lê a lista de novo. Devolve se a lista foi relida. Os
/// "Excluir" ficam desligados desde o clique até a releitura terminar: o diálogo leva um instante para fechar (um
/// segundo clique nesse meio abria outra pergunta), e duas exclusões seguidas faziam duas releituras, das quais a
/// mais velha podia chegar por último e recolocar a linha excluída.
pub async fn delete<P: Page, A: AdminApi + AccountApi>(
    page: &P,
    api: &A,
    base: &str,
    user_id: &str,
    label: &str,
    remove_row: impl FnOnce(),
) -> bool {
    page.set_busy(true);
    if !page
        .confirm(
            DELETE_ACCOUNT_TITLE,
            &delete_account_text(label),
            DELETE_ACCOUNT_OK,
        )
        .await
    {
        page.set_busy(false);
        return false;
    }
    match api.delete_account(user_id).await {
        Deleted::Done(actor) if actor == user_id => {
            api.sign_out_if_current(user_id).await;
            page.go(base);
            false
        }
        Deleted::Done(_) => {
            remove_row();
            reload(page, api, base).await
        }
        Deleted::Failed(text) => {
            page.set_busy(false);
            page.error(&text).await;
            false
        }
        Deleted::NoSession => {
            page.replace(&login_url(base, &page.here()));
            false
        }
        // `OtherAccount` não vem daqui: só a exclusão da própria conta confere de quem é a sessão
        Deleted::Unreachable | Deleted::OtherAccount => {
            page.set_busy(false);
            page.error(UNREACHABLE_TEXT).await;
            false
        }
    }
}

/// A releitura depois de excluir. A tabela nova traz os botões ligados; o "Acesso restrito." esconde a lista; sem
/// rede, a tabela velha volta a ter os botões e o aviso vai pelo diálogo (o "Carregando…" já está escondido).
async fn reload<P: Page, A: AdminApi>(page: &P, api: &A, base: &str) -> bool {
    match api.read_admin().await {
        AdminRead::Unreachable => {
            page.set_busy(false);
            page.error(UNREACHABLE_TEXT).await;
            false
        }
        read => answer(page, base, read).is_some(),
    }
}
