//! O cabeçalho da mesa (fatia F5 da fase 3): abrir a mesa, mostrar quem é quem, a barra de abas,
//! a trilha e o título, e os botões do cabeçalho (copiar e trocar o código de convite, editar a mesa, sair dela).
//! Toda página da mesa (`mesa`, `mesa/grupo` e as que vierem) entra por aqui.
//!
//! Port do `abrirMesa` e do `ligarCabecalho` de `src/lib/mesa-core.ts` e do `MesaCab.astro` do site atual. O que
//! a página pede e o que cada resposta vira é do `centelha-supabase` (`table_open`, com paridade contra o
//! `mesa-core.ts`); aqui estão o desenho e a ordem dos passos. Os elementos são os do HTML fixo que o gerador
//! escreve (`centelha-web`, `site/table_page.rs`); os `id` estão em [`ids`], os mesmos do site atual.
//!
//! Defeitos do site atual que não vêm junto (regra 9):
//! - a sessão que não dá para renovar por falta de rede deixava "Carregando a mesa…" para sempre: aqui a página
//!   diz que não deu para falar com o servidor;
//! - o novo código, a edição e o sair, sem rede, mostram o aviso de conexão em vez de um erro cru.

#[cfg(target_arch = "wasm32")]
mod browser;
pub mod group;
#[cfg(target_arch = "wasm32")]
pub use browser::{montar, montar_grupo};

use std::cell::RefCell;
use std::future::Future;

use centelha_supabase::{
    Crumb, OpenedTable, Remote, TableApi, TableOpened, edited_name, table_dialogs, text_content,
};

use crate::{UNREACHABLE_TEXT, escape, login_url};

/// Os `id` dos elementos da página, os do `MesaCab.astro` do site atual.
pub mod ids {
    pub const SETUP: &str = "mesa-setup";
    pub const LOADING: &str = "mesa-carregando";
    pub const ERROR: &str = "mesa-erro";
    pub const TOP: &str = "mesa-topo";
    pub const BODY: &str = "mesa-corpo";
    pub const BACK: &str = "mesa-voltar";
    pub const NAME: &str = "mesa-nome";
    pub const ROLE: &str = "mesa-papel";
    pub const DESCRIPTION: &str = "mesa-desc";
    pub const INVITE: &str = "mesa-convite";
    pub const CODE: &str = "mesa-codigo";
    pub const COPY: &str = "mesa-copiar";
    pub const REGENERATE: &str = "mesa-regen";
    pub const EDIT: &str = "mesa-editar";
    pub const LEAVE: &str = "mesa-sair";
    /// A barra de abas (`<nav class="mesa-abas">`): cada `<a data-slug>` recebe o endereço.
    pub const TABS: &str = "mesa-abas";
}

/// Uma pergunta de sim ou não (o `uiConfirmar` do site atual).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Confirm {
    pub title: &'static str,
    pub text: &'static str,
    pub ok: &'static str,
    /// O botão de confirmar pinta de perigo.
    pub danger: bool,
}

/// "Novo código de convite".
pub const REGENERATE_CONFIRM: Confirm = Confirm {
    title: table_dialogs::REGENERATE_TITLE,
    text: table_dialogs::REGENERATE_TEXT,
    ok: table_dialogs::REGENERATE_OK,
    danger: false,
};

/// "Sair da mesa".
pub const LEAVE_CONFIRM: Confirm = Confirm {
    title: table_dialogs::LEAVE_TITLE,
    text: table_dialogs::LEAVE_TEXT,
    ok: table_dialogs::LEAVE_OK,
    danger: true,
};

/// O que a tela pede à página. O navegador implementa com os elementos de [`ids`]; o teste, com uma lista do
/// que foi pedido e respostas prontas para os diálogos.
pub trait Page {
    /// Troca o "Carregando a mesa…" pelo erro (a mesa não abriu).
    fn failed(&self, text: &str);
    /// Mostra o cabeçalho da mesa aberta: o nome, o papel, a descrição, as abas, o "voltar", a trilha, o
    /// título, o convite e os botões de quem é.
    fn show(&self, table: &OpenedTable, crumbs_html: &str);
    /// O código de convite no cabeçalho.
    fn set_code(&self, code: &str);
    /// O nome e a descrição no cabeçalho, depois de editar.
    fn set_header(&self, name: &str, description: &str);
    /// Pergunta sim ou não.
    fn confirm(&self, question: Confirm) -> impl Future<Output = bool>;
    /// O formulário "Editar mesa", com o nome e a descrição de agora; `None` se a pessoa fechou.
    fn edit_form(
        &self,
        name: &str,
        description: &str,
    ) -> impl Future<Output = Option<(String, String)>>;
    /// Mostra um erro num diálogo (o `uiErro`).
    fn alert(&self, text: &str) -> impl Future<Output = ()>;
    /// Copia o texto (o botão e o próprio código).
    fn copy(&self, text: &str) -> impl Future<Output = ()>;
    /// Vai para outra página (`location.href`).
    fn go(&self, url: &str);
    /// Vai para outra página sem deixar esta no histórico (`location.replace`).
    fn replace(&self, url: &str);
    /// O caminho desta página com a consulta (`location.pathname + location.search`).
    fn here(&self) -> String;
}

/// A mesa aberta e o código de convite que o cabeçalho mostra agora.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Header {
    pub table: OpenedTable,
    pub code: String,
}

// ------------------------------------------------------------ o desenho

/// A trilha como o `definirCrumbs` do site atual a escreve: "Início" e os degraus, o último sem endereço.
#[must_use]
pub fn crumbs_html(crumbs: &[Crumb], base: &str) -> String {
    let mut out = format!("<a href=\"{}\">Início</a>", escape(base));
    for (i, c) in crumbs.iter().enumerate() {
        out.push_str("<span class=\"crumb-sep\">›</span>");
        match &c.link {
            Some(l) if i + 1 < crumbs.len() => {
                out.push_str(&format!(
                    "<a href=\"{}\">{}</a>",
                    escape(&l.href(base)),
                    escape(&c.label)
                ));
            }
            _ => out.push_str(&format!(
                "<span aria-current=\"page\">{}</span>",
                escape(&c.label)
            )),
        }
    }
    out
}

// ------------------------------------------------------------ o fluxo

/// Abre a mesa do `?id=` para a aba `tab` e mostra o cabeçalho. Devolve o cabeçalho quando a página ficou pronta
/// para os botões; `None` quando foi para outra página ou não deu para abrir.
pub async fn open<P: Page, A: TableApi>(
    page: &P,
    api: &A,
    base: &str,
    table_id: Option<&str>,
    tab: &str,
) -> Option<Header> {
    match api.open_table(table_id, tab).await {
        TableOpened::Ready(table) => {
            page.show(&table, &crumbs_html(&table.crumbs, base));
            let code = if table.is_master {
                table.invite_code.clone()
            } else {
                String::new()
            };
            Some(Header {
                table: *table,
                code,
            })
        }
        TableOpened::PlayerTab(link) => {
            page.replace(&link.href(base));
            None
        }
        TableOpened::Failed(text) => {
            page.failed(&text);
            None
        }
        TableOpened::NoSession => {
            page.replace(&login_url(base, &page.here()));
            None
        }
        TableOpened::Unreachable => {
            page.failed(UNREACHABLE_TEXT);
            None
        }
    }
}

/// O que fazer quando a chamada não teve sessão ou rede. Devolve o valor quando houve.
async fn ready<P: Page, T>(page: &P, base: &str, r: Remote<T>) -> Option<T> {
    match r {
        Remote::Ready(v) => Some(v),
        Remote::NoSession => {
            page.replace(&login_url(base, &page.here()));
            None
        }
        Remote::Unreachable => {
            page.alert(UNREACHABLE_TEXT).await;
            None
        }
    }
}

/// "↻" (mestre): pergunta, troca o código e o mostra.
pub async fn regenerate<P: Page, A: TableApi>(
    page: &P,
    api: &A,
    base: &str,
    header: &RefCell<Header>,
) {
    if !page.confirm(REGENERATE_CONFIRM).await {
        return;
    }
    let id = header.borrow().table.id.clone();
    match ready(page, base, api.regenerate_code(&id).await).await {
        Some(Ok(code)) => {
            page.set_code(&code);
            header.borrow_mut().code = code;
        }
        Some(Err(text)) => page.alert(&text).await,
        None => {}
    }
}

/// "Editar" (mestre): o formulário com o nome e a descrição de agora, a gravação e o cabeçalho novo.
pub async fn edit<P: Page, A: TableApi>(page: &P, api: &A, base: &str, header: &RefCell<Header>) {
    let (id, name_value, description) = {
        let h = header.borrow();
        (
            h.table.id.clone(),
            h.table.name_value.clone(),
            h.table.description.clone(),
        )
    };
    // o formulário abre com `mesa.nome` (o nulo vira vazio) e `mesa.descricao || ''`
    let Some((typed, new_description)) = page
        .edit_form(&text_content(&name_value), &description)
        .await
    else {
        return;
    };
    let name = edited_name(&typed, &name_value);
    match ready(
        page,
        base,
        api.edit_table(&id, &name, &new_description).await,
    )
    .await
    {
        Some(Ok(())) => {
            let mut h = header.borrow_mut();
            h.table.rename(&name, &new_description);
            page.set_header(&h.table.name, &h.table.description);
        }
        Some(Err(text)) => page.alert(&text).await,
        None => {}
    }
}

/// "Sair" (jogador): pergunta, sai da mesa e vai para `mesas`, mesmo se o banco recusou (como no site atual).
pub async fn leave<P: Page, A: TableApi>(page: &P, api: &A, base: &str, header: &RefCell<Header>) {
    if !page.confirm(LEAVE_CONFIRM).await {
        return;
    }
    let (id, back) = {
        let h = header.borrow();
        (h.table.id.clone(), h.table.back.clone())
    };
    if ready(page, base, api.leave_table(&id).await)
        .await
        .is_some()
    {
        page.go(&back.href(base));
    }
}

/// "⧉" e o próprio código (mestre): copia o código de agora.
pub async fn copy_code<P: Page>(page: &P, header: &RefCell<Header>) {
    let code = header.borrow().code.clone();
    page.copy(&code).await;
}
