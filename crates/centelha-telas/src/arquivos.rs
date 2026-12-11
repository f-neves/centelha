//! Os arquivos da mesa (F9, `mesa/arquivos.astro` do site atual): os handouts, os documentos e os links. O mestre
//! envia arquivos, cola links, libera para todos ou por jogador e remove; o jogador vê e abre o que foi liberado.
//!
//! Os pedidos, os caminhos, os textos e o que cada resposta vira são do `centelha-supabase` (`table_files_page`, com
//! paridade contra o script do `arquivos.astro`); aqui está o HTML da lista (o molde do site atual, com tudo
//! escapado, os `id` também) e a ordem das coisas. Quem abre a mesa (o cabeçalho, o papel, quem é a pessoa) é a
//! casca da mesa; esta tela recebe o [`TableFilesContext`].
//!
//! Como no site atual, o que falha ao editar (liberar, remover) não avisa. O envio, o registro e o link mostram o
//! erro. Diferenças de propósito: o link que não começa com `http://` ou `https://` não é gravado (o aviso do link
//! inválido) nem aberto; o "Enviar arquivo" é um botão que abre o seletor de arquivo (no site atual era um
//! `<label>`, que o teclado não alcança).

#[cfg(target_arch = "wasm32")]
mod browser;
#[cfg(target_arch = "wasm32")]
pub use browser::montar;

use centelha_supabase::{
    FileUpload, INVALID_LINK_TEXT, INVALID_LINK_TITLE, LinkResult, OpenTarget, REMOVE_OK,
    REMOVE_TEXT, REMOVE_TITLE, Remote, TableFileEdit, TableFileItem, TableFilesApi,
    TableFilesContext, TableFilesRead, TablePlayer, UploadResult, per_player_label,
};

use crate::{UNREACHABLE_TEXT, escape, login_url};

/// Os `id` dos elementos da página.
pub mod ids {
    /// A dica do mestre sobre liberar.
    pub const TIP: &str = "aq-dica";
    pub const ACTIONS: &str = "aq-acoes";
    pub const LIST: &str = "aq-lista";
    /// Os botões que o mestre ganha, e o seletor de arquivo escondido.
    pub const UPLOAD: &str = "aq-enviar";
    pub const FILE: &str = "aq-file";
    pub const LINK: &str = "aq-link";
    /// O diálogo do link e os campos dele.
    pub const LINK_DIALOG: &str = "link-dlg";
    pub const LINK_NAME: &str = "lk-nome";
    pub const LINK_URL: &str = "lk-url";
    pub const LINK_VISIBLE: &str = "lk-vis";
    pub const LINK_CANCEL: &str = "lk-cancelar";
    pub const LINK_SAVE: &str = "lk-salvar";
}

/// O que a pessoa escreveu no diálogo do link.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LinkForm {
    pub name: String,
    pub url: String,
    pub visible: bool,
}

/// O que a tela faz na página. A de verdade é o DOM; o teste usa uma de mentira.
pub trait Page {
    /// O HTML de um elemento (só com texto escapado). Depois de escrever a lista, a página liga os itens.
    fn html(&self, id: &str, html: &str);
    fn hidden(&self, id: &str, hidden: bool);
    /// `uiConfirmar` com `perigo`.
    fn confirm(&self, text: &str, title: &str, ok: &str) -> impl Future<Output = bool>;
    /// `uiErro`.
    fn error(&self, text: &str);
    /// Um aviso com título (o do link inválido).
    fn notice(&self, title: &str, text: &str);
    /// O diálogo do link: `None` em "Cancelar" ou Esc. O endereço em branco não fecha o diálogo (como no site).
    fn link_form(&self) -> impl Future<Output = Option<LinkForm>>;
    /// `window.open(url, '_blank', 'noopener')`.
    fn open_url(&self, url: &str);
    /// O título do seletor por jogador do item `id`, depois de marcar.
    fn summary(&self, id: &str, label: &str);
    /// `location.replace`.
    fn replace(&self, url: &str);
    /// O endereço da página com a busca (o `proximo=` da entrada).
    fn here(&self) -> String;
}

/// Os arquivos abertos: quem abriu e os jogadores da mesa (só o mestre os lê).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Files {
    pub ctx: TableFilesContext,
    pub players: Vec<TablePlayer>,
}

/// Os botões do mestre: o envio (o botão abre o seletor escondido) e o link.
pub const ACTIONS_HTML: &str = "<button type=\"button\" class=\"btn primary mini\" id=\"aq-enviar\">Enviar arquivo</button><input type=\"file\" id=\"aq-file\" hidden /><button type=\"button\" class=\"btn mini\" id=\"aq-link\">+ link</button>";

fn picker_html(item: &TableFileItem, players: &[TablePlayer]) -> String {
    let boxes: String = players
        .iter()
        .map(|p| {
            let checked = if item.targets.contains(&p.id) {
                " checked"
            } else {
                ""
            };
            format!(
                "<label><input type=\"checkbox\" class=\"aq-alvo-cb\" data-u=\"{}\"{checked}/> {}</label>",
                escape(&p.id),
                escape(&p.name)
            )
        })
        .collect();
    format!(
        "<details class=\"aq-alvo\"><summary>{}</summary>{boxes}</details>",
        escape(&per_player_label(item.targets.len()))
    )
}

fn item_html(item: &TableFileItem, players: &[TablePlayer], is_master: bool) -> String {
    let controls = if is_master {
        let checked = if item.shared { " checked" } else { "" };
        let picker = if players.is_empty() {
            String::new()
        } else {
            picker_html(item, players)
        };
        format!(
            "<label class=\"aq-vis\" title=\"Liberar para todos\"><input type=\"checkbox\" class=\"aq-vis-cb\"{checked}/> todos</label>{picker}<button type=\"button\" class=\"btn-fant perigo aq-rm\" title=\"Remover\" aria-label=\"Remover {name}\">✕</button>",
            name = escape(&item.name)
        )
    } else {
        String::new()
    };
    format!(
        "<li data-aq=\"{id}\" data-path=\"{path}\" data-url=\"{url}\"><span class=\"aq-icone\" aria-hidden=\"true\">{icon}</span><a href=\"#\" class=\"aq-nome\">{name}</a><span class=\"aq-tipo\">{kind}</span>{controls}</li>",
        id = escape(&item.id),
        path = escape(&item.path),
        url = escape(&item.url),
        icon = item.icon,
        name = escape(&item.name),
        kind = escape(&item.kind_label),
    )
}

/// O HTML da lista.
#[must_use]
pub fn list_html(read: &TableFilesRead, players: &[TablePlayer], is_master: bool) -> String {
    match read {
        TableFilesRead::Failed(m) => format!("<li class=\"erro\">{}</li>", escape(m)),
        TableFilesRead::Empty(t) => format!("<li class=\"vazio\">{}</li>", escape(t)),
        TableFilesRead::Items(items) => items
            .iter()
            .map(|i| item_html(i, players, is_master))
            .collect(),
    }
}

fn to_login(page: &impl Page, base: &str) {
    page.replace(&login_url(base, &page.here()));
}

/// Lê e escreve a lista. Devolve falso quando a sessão acabou (a página já foi para a entrada).
pub async fn reload(page: &impl Page, api: &impl TableFilesApi, base: &str, files: &Files) -> bool {
    let html = match api.table_files(&files.ctx).await {
        Remote::Ready(r) => list_html(&r, &files.players, files.ctx.is_master),
        Remote::NoSession => {
            to_login(page, base);
            return false;
        }
        Remote::Unreachable => format!("<li class=\"erro\">{}</li>", escape(UNREACHABLE_TEXT)),
    };
    page.html(ids::LIST, &html);
    true
}

/// Abre os arquivos: o mestre ganha a dica e os botões e lê os jogadores antes da lista. Devolve o que as ações
/// precisam; `None` quando a sessão acabou.
pub async fn open(
    page: &impl Page,
    api: &impl TableFilesApi,
    base: &str,
    ctx: TableFilesContext,
) -> Option<Files> {
    let mut players = Vec::new();
    if ctx.is_master {
        page.hidden(ids::TIP, false);
        page.html(ids::ACTIONS, ACTIONS_HTML);
        match api.table_players(&ctx).await {
            Remote::Ready(p) => players = p,
            Remote::NoSession => {
                to_login(page, base);
                return None;
            }
            Remote::Unreachable => {}
        }
    }
    let files = Files { ctx, players };
    reload(page, api, base, &files).await.then_some(files)
}

/// O arquivo escolhido que não se deixou ler (o `arrayBuffer` falhou). No site atual o `File` vai direto ao
/// envio, e a falha chega como a do envio: "Erro ao enviar: <motivo>". O motivo de reserva é o da ficha.
pub fn read_failed(page: &impl Page, reason: &str) {
    page.error(&format!("Erro ao enviar: {reason}"));
}

/// "Enviar arquivo": enviou, a lista é lida de novo; não, abre o erro.
pub async fn upload(
    page: &impl Page,
    api: &impl TableFilesApi,
    base: &str,
    files: &Files,
    file: &FileUpload<'_>,
    now_ms: i64,
) {
    match api.upload_table_file(&files.ctx, file, now_ms).await {
        Remote::Ready(UploadResult::Done) => {
            reload(page, api, base, files).await;
        }
        Remote::Ready(UploadResult::Failed(t)) => page.error(&t),
        Remote::NoSession => to_login(page, base),
        Remote::Unreachable => page.error(UNREACHABLE_TEXT),
    }
}

/// "+ link": o diálogo, a gravação e a lista de novo.
pub async fn link(page: &impl Page, api: &impl TableFilesApi, base: &str, files: &Files) {
    let Some(form) = page.link_form().await else {
        return;
    };
    match api
        .add_table_link(&files.ctx, &form.url, &form.name, form.visible)
        .await
    {
        Remote::Ready(LinkResult::Done) => {
            reload(page, api, base, files).await;
        }
        Remote::Ready(LinkResult::Skipped) => {}
        Remote::Ready(LinkResult::Invalid) => page.notice(INVALID_LINK_TITLE, INVALID_LINK_TEXT),
        Remote::Ready(LinkResult::Failed(t)) => page.error(&t),
        Remote::NoSession => to_login(page, base),
        Remote::Unreachable => page.error(UNREACHABLE_TEXT),
    }
}

/// O clique no nome: o link (só `http://` ou `https://`) ou a URL assinada do arquivo, numa aba nova.
pub async fn open_item(
    page: &impl Page,
    api: &impl TableFilesApi,
    base: &str,
    item: &TableFileItem,
) {
    match api.open_table_file(item).await {
        Remote::Ready(OpenTarget::Link(u) | OpenTarget::Signed(u)) => page.open_url(&u),
        Remote::Ready(OpenTarget::Nothing | OpenTarget::Refused) | Remote::Unreachable => {}
        Remote::NoSession => to_login(page, base),
    }
}

/// Uma edição sem aviso. Devolve verdadeiro quando o pedido saiu.
async fn edit(
    page: &impl Page,
    api: &impl TableFilesApi,
    base: &str,
    change: &TableFileEdit,
) -> bool {
    match api.edit_table_file(change).await {
        Remote::Ready(()) => true,
        Remote::NoSession => {
            to_login(page, base);
            false
        }
        Remote::Unreachable => false,
    }
}

/// "todos": libera ou esconde para a mesa inteira.
pub async fn set_visible(
    page: &impl Page,
    api: &impl TableFilesApi,
    base: &str,
    id: &str,
    on: bool,
) {
    let change = TableFileEdit::Visible {
        id: id.to_owned(),
        on,
    };
    edit(page, api, base, &change).await;
}

/// "por jogador": grava quem vê e troca o título do seletor.
pub async fn set_targets(
    page: &impl Page,
    api: &impl TableFilesApi,
    base: &str,
    id: &str,
    ids: Vec<String>,
) {
    let label = per_player_label(ids.len());
    let change = TableFileEdit::Targets {
        id: id.to_owned(),
        ids,
    };
    if edit(page, api, base, &change).await {
        page.summary(id, &label);
    }
}

/// "✕": pergunta; confirmado, remove o arquivo (e a linha) e lê a lista de novo.
pub async fn remove(
    page: &impl Page,
    api: &impl TableFilesApi,
    base: &str,
    files: &Files,
    id: &str,
    path: &str,
) {
    if !page.confirm(REMOVE_TEXT, REMOVE_TITLE, REMOVE_OK).await {
        return;
    }
    let change = TableFileEdit::Remove {
        id: id.to_owned(),
        path: path.to_owned(),
    };
    if edit(page, api, base, &change).await {
        reload(page, api, base, files).await;
    }
}
