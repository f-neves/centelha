//! O retrato e os arquivos da ficha salva (F4d, tarefa 103): o retrato (mostrar, enviar, enquadrar, excluir e
//! ampliar) e a lista de arquivos e links (listar, enviar, colar um link, abrir, remover), como no
//! `personagem.astro` do site atual.
//!
//! Os pedidos, os caminhos, os textos dos erros e o que cada resposta vira são do `centelha-supabase`
//! (`character_files`, com paridade contra o script da página); aqui está o HTML da lista, o que cada resposta
//! mostra e a ordem das coisas. A ligação ao navegador (`browser`) só acha os elementos e repassa os eventos.
//!
//! Quem pode o quê vem da ficha aberta e só esconde o que não serve: quem decide é o banco. O retrato se troca,
//! enquadra e exclui pelo dono enquanto a ficha é rascunho (`podeRetrato`); a lista se gerencia pelo dono
//! (`ehDono`), e quem mais pode ler a ficha (o mestre) vê e abre.
//!
//! Como no site atual, o que falha depois do envio (gravar o caminho, assinar a URL, gravar o enquadramento,
//! apagar o arquivo do item) não avisa. Diferenças de propósito (regra 9):
//! - o "Enviar imagem" e o "Enviar arquivo" são botões que abrem o seletor escondido (no site atual eram
//!   `<label>`, que o teclado não alcança);
//! - a exclusão do retrato que falhou guarda o caminho: o site atual o esquecia, e o "Excluir imagem" seguinte não
//!   fazia nada com a imagem ainda no quadro;
//! - o link guardado que não começa com `http://` ou `https://` sai sem `href` (no site atual, `href=""` abria a
//!   própria página numa aba nova), e o `id` do item é escapado como o resto;
//! - o "✕" tem nome acessível ("Remover"), além do `title`.

#[cfg(target_arch = "wasm32")]
pub(super) mod browser;

use std::cell::RefCell;

use centelha_supabase::{
    AttachmentUpload, EMPTY_FILES_TEXT, FileItem, FileKind, FileList, FileUpload, FilesApi,
    INVALID_LINK_TEXT, INVALID_LINK_TITLE, LINK_LABEL, LinkAdd, PortraitPosition, PortraitStyle,
    PortraitUpload, Remote,
};
use serde_json::json;

use crate::{UNREACHABLE_TEXT, escape, login_url};

/// Os `id` dos elementos do retrato e dos arquivos.
pub mod ids {
    /// O quadro do retrato, a imagem e a faixa de ações sobre ela.
    pub const FRAME: &str = "retrato-frame";
    pub const IMAGE: &str = "retrato-img";
    pub const BAR: &str = "retrato-barra";
    /// Os dois botões da faixa, a barra de zoom e o "Concluir".
    pub const ADJUST: &str = "retrato-ajustar";
    pub const DELETE: &str = "retrato-del";
    pub const RANGE: &str = "retrato-range";
    pub const DONE: &str = "retrato-concluir";
    /// O par de botões de baixo do quadro (o celular).
    pub const OUTSIDE: &str = "retrato-fora";
    pub const ADJUST_OUTSIDE: &str = "retrato-ajustar-fora";
    pub const DELETE_OUTSIDE: &str = "retrato-del-fora";
    /// A caixa do "Enviar imagem", o botão e o seletor.
    pub const ACTIONS: &str = "retrato-acoes";
    pub const UPLOAD: &str = "retrato-enviar";
    pub const FILE: &str = "retrato-file";
    /// A ampliação e a imagem dela.
    pub const ZOOMED: &str = "retrato-lb";
    pub const ZOOMED_IMAGE: &str = "retrato-lb-img";
    /// As ferramentas do dono: enviar um arquivo, colar um link.
    pub const TOOLS: &str = "arq-tools";
    pub const FILES_UPLOAD: &str = "arq-enviar";
    pub const FILES_FILE: &str = "arq-file";
    pub const LINK_URL: &str = "arq-link-url";
    pub const LINK_NAME: &str = "arq-link-nome";
    pub const LINK_ADD: &str = "arq-link-add";
    /// A lista.
    pub const LIST: &str = "arqs";
}

/// A pergunta antes de excluir o retrato.
pub const DELETE_PORTRAIT_TEXT: &str = "Excluir a imagem do personagem? Você poderá enviar outra.";
pub const DELETE_PORTRAIT_TITLE: &str = "Excluir imagem";
pub const DELETE_PORTRAIT_OK: &str = "Excluir";
/// A pergunta antes de remover um item da lista.
pub const REMOVE_TEXT: &str = "Remover este item?";
pub const REMOVE_TITLE: &str = "Remover";
pub const REMOVE_OK: &str = "Remover";
/// A espera depois do último arrasto ou zoom antes de gravar o enquadramento, em milissegundos.
pub const POSITION_DEBOUNCE_MS: u32 = 500;

/// O que a tela faz na página. A página de verdade é o DOM; o teste usa uma de mentira que anota tudo.
pub trait Page {
    /// Esconde ou mostra um elemento.
    fn hidden(&self, id: &str, hidden: bool);
    /// O HTML de um elemento (só com texto escapado).
    fn html(&self, id: &str, html: &str);
    /// A URL do retrato no quadro e na ampliação (vazia tira a imagem).
    fn portrait(&self, url: &str);
    /// Sem foto: a coluna volta à moldura clássica (sai a razão da foto).
    fn plain_frame(&self);
    /// Entra ou sai do enquadramento.
    fn adjusting(&self, on: bool);
    /// Os estilos do enquadramento na imagem e o valor na barra de zoom.
    fn position(&self, style: &PortraitStyle);
    /// Esvazia o seletor do retrato.
    fn clear_file(&self);
    /// O endereço e o nome que a pessoa escreveu para o link.
    fn link_fields(&self) -> (String, String);
    /// Esvazia os dois campos do link.
    fn clear_link_fields(&self);
    /// `uiConfirmar` com `perigo`: verdadeiro só se a pessoa confirmar.
    fn confirm(&self, text: &str, title: &str, ok: &str) -> impl Future<Output = bool>;
    /// `uiAviso`: o aviso com título (não espera fechar).
    fn notice(&self, title: &str, text: &str);
    /// `uiErro`: o aviso de erro (não espera fechar).
    fn error(&self, text: &str);
    /// `window.open(url, '_blank')`.
    fn open_url(&self, url: &str);
    /// `location.replace`.
    fn replace(&self, url: &str);
    /// O endereço da página com a busca (o `proximo=` da entrada).
    fn here(&self) -> String;
}

/// A ficha aberta, no que o retrato e os arquivos precisam.
#[derive(Debug, Clone, PartialEq)]
pub struct Character {
    pub id: String,
    /// O `mesa_id` da ficha, do jeito que veio (os anexos e os links levam o mesmo).
    pub table_id: Option<String>,
    /// Quem abriu é o dono: gerencia os arquivos.
    pub owner: bool,
    /// Quem abriu pode trocar, enquadrar e excluir o retrato.
    pub can_portrait: bool,
    /// O retrato e o enquadramento ao abrir.
    pub portrait_path: Option<String>,
    pub portrait_position: PortraitPosition,
}

/// O estado da tela depois de aberta: o retrato de agora, o enquadramento e os itens da lista.
#[derive(Debug)]
pub struct Files {
    pub character: Character,
    path: RefCell<Option<String>>,
    position: RefCell<PortraitPosition>,
    items: RefCell<Vec<FileItem>>,
}

impl Files {
    /// O retrato de agora.
    pub fn path(&self) -> Option<String> {
        self.path.borrow().clone()
    }

    /// O enquadramento como número (`Number()`), para a conta do arrasto e para gravar.
    pub fn numbers(&self) -> (f64, f64, f64) {
        self.position.borrow().numbers()
    }

    /// Um item da lista que está na página.
    pub fn item(&self, id: &str) -> Option<FileItem> {
        self.items.borrow().iter().find(|i| i.id == id).cloned()
    }

    /// Troca o enquadramento e o escreve na imagem.
    pub fn set_position(&self, page: &impl Page, x: f64, y: f64, z: f64) {
        *self.position.borrow_mut() = PortraitPosition {
            x: json!(x),
            y: json!(y),
            z: json!(z),
        };
        page.position(&self.position.borrow().style());
    }
}

/// `Math.max(a, Math.min(b, v))`.
fn clamp(v: f64, a: f64, b: f64) -> f64 {
    if v.is_nan() { v } else { v.min(b).max(a) }
}

/// O arrasto no enquadramento: a posição nova depois de o ponteiro andar `dx` e `dy` num quadro de `w` por `h`
/// (medido na hora), no zoom `z`. Presa entre 0 e 100.
#[must_use]
pub fn dragged(position: (f64, f64, f64), dx: f64, dy: f64, w: f64, h: f64) -> (f64, f64) {
    let (x, y, z) = position;
    (
        clamp(x - (dx / (w * z)) * 100.0, 0.0, 100.0),
        clamp(y - (dy / (h * z)) * 100.0, 0.0, 100.0),
    )
}

/// O zoom da barra (`parseFloat(valor) || 1`).
#[must_use]
pub fn zoom(value: &str) -> f64 {
    let v = value.trim_start();
    // o maior começo que é número, como o `parseFloat`
    let end = (1..=v.len())
        .rev()
        .find(|&i| v.is_char_boundary(i) && v[..i].parse::<f64>().is_ok_and(f64::is_finite));
    match end.and_then(|i| v[..i].parse::<f64>().ok()) {
        Some(z) if z != 0.0 => z,
        _ => 1.0,
    }
}

/// O que mostrar do retrato (`estadoRetrato`): o quadro só com foto; o "Enviar imagem" só para pôr a primeira
/// (com uma no lugar, quem quiser outra exclui esta); a faixa e o par de baixo, com foto e para quem pode.
pub fn portrait_state(page: &impl Page, has_image: bool, can: bool) {
    page.hidden(ids::FRAME, !has_image);
    let send = can && !has_image;
    page.hidden(ids::UPLOAD, !send);
    page.hidden(ids::ACTIONS, !send);
    let tools = can && has_image;
    page.hidden(ids::BAR, !tools);
    page.hidden(ids::OUTSIDE, !tools);
    if !tools {
        page.adjusting(false);
    }
    if !has_image {
        page.plain_frame();
    }
}

/// `mostrarRetrato`: assina e mostra. Sem URL, nada muda.
async fn show_portrait(page: &impl Page, api: &impl FilesApi, path: &str, can: bool) {
    if let Remote::Ready(Some(url)) = api.portrait_url(path).await {
        page.portrait(&url);
        portrait_state(page, true, can);
    }
}

/// A resposta de uma ação de quem está na página: sem sessão, a entrada; sem rede, o aviso.
fn ready<T>(page: &impl Page, base: &str, r: Remote<T>) -> Option<T> {
    match r {
        Remote::Ready(v) => Some(v),
        Remote::NoSession => {
            page.replace(&login_url(base, &page.here()));
            None
        }
        Remote::Unreachable => {
            page.error(UNREACHABLE_TEXT);
            None
        }
    }
}

/// O HTML de um item da lista; `owner` põe o "✕".
fn item_html(item: &FileItem, owner: bool) -> String {
    let rm = if owner {
        "<button class=\"btn arq-rm\" title=\"Remover\" aria-label=\"Remover\">✕</button>"
    } else {
        ""
    };
    let (id, name) = (escape(&item.id), escape(&item.name));
    match &item.kind {
        FileKind::Link { href } => {
            let href = if href.is_empty() {
                String::new()
            } else {
                format!(" href=\"{}\"", escape(href))
            };
            format!(
                "<li data-arq=\"{id}\" data-link=\"1\"><a{href} class=\"arq-link\" target=\"_blank\" rel=\"noopener noreferrer\">{name}</a><span class=\"muted arq-tipo\">{LINK_LABEL}</span>{rm}</li>"
            )
        }
        FileKind::Stored {
            path,
            bucket,
            type_label,
        } => format!(
            "<li data-arq=\"{id}\" data-path=\"{}\" data-bucket=\"{}\"><a href=\"#\" class=\"arq-abrir\">{name}</a><span class=\"muted arq-tipo\">{}</span>{rm}</li>",
            escape(path),
            escape(bucket),
            escape(type_label)
        ),
    }
}

/// O HTML da lista: os itens, o "Nenhum arquivo ainda." ou o erro.
#[must_use]
pub fn list_html(list: &FileList, owner: bool) -> String {
    match list {
        FileList::Items(items) => items.iter().map(|i| item_html(i, owner)).collect(),
        FileList::Empty => format!("<li class=\"muted\">{EMPTY_FILES_TEXT}</li>"),
        FileList::Failed(text) => format!("<li class=\"erro\">{}</li>", escape(text)),
    }
}

/// `listarArquivos`: lê e escreve a lista. A página liga os itens quando o HTML entra.
pub async fn list(page: &impl Page, api: &impl FilesApi, base: &str, files: &Files) {
    let list = match api.list_files(&files.character.id).await {
        Remote::Ready(l) => l,
        Remote::NoSession => {
            page.replace(&login_url(base, &page.here()));
            return;
        }
        Remote::Unreachable => FileList::Failed(UNREACHABLE_TEXT.to_owned()),
    };
    *files.items.borrow_mut() = match &list {
        FileList::Items(items) => items.clone(),
        _ => Vec::new(),
    };
    page.html(ids::LIST, &list_html(&list, files.character.owner));
}

/// Abre o retrato e a lista, na ordem da página do site atual: o retrato (com o enquadramento), as ferramentas do
/// dono e a lista.
pub async fn open(
    page: &impl Page,
    api: &impl FilesApi,
    base: &str,
    character: Character,
) -> Files {
    let can = character.can_portrait;
    let files = Files {
        path: RefCell::new(character.portrait_path.clone()),
        position: RefCell::new(character.portrait_position.clone()),
        items: RefCell::new(Vec::new()),
        character,
    };
    match files.path() {
        Some(path) => {
            show_portrait(page, api, &path, can).await;
            page.position(&files.position.borrow().style());
        }
        None => portrait_state(page, false, can),
    }
    if files.character.owner {
        page.hidden(ids::TOOLS, false);
    }
    list(page, api, base, &files).await;
    files
}

/// `subirRetrato`: envia, mostra e volta o enquadramento ao padrão. Devolve verdadeiro quando o enquadramento
/// novo deve ser gravado (a página o grava depois da espera, como o arrasto).
pub async fn upload_portrait(
    page: &impl Page,
    api: &impl FilesApi,
    base: &str,
    files: &Files,
    file: &FileUpload<'_>,
) -> bool {
    let Some(done) = ready(
        page,
        base,
        api.upload_portrait(&files.character.id, file).await,
    ) else {
        return false;
    };
    match done {
        PortraitUpload::Failed(text) => {
            page.error(&text);
            false
        }
        PortraitUpload::Done { path, url } => {
            if let Some(url) = url {
                page.portrait(&url);
                portrait_state(page, true, true);
            }
            *files.path.borrow_mut() = Some(path);
            files.set_position(page, 50.0, 50.0, 1.0);
            true
        }
    }
}

/// "Excluir imagem": pergunta, apaga o arquivo e zera o caminho. O erro avisa e o retrato fica.
pub async fn remove_portrait(page: &impl Page, api: &impl FilesApi, base: &str, files: &Files) {
    let Some(path) = files.path() else {
        return;
    };
    if !page
        .confirm(
            DELETE_PORTRAIT_TEXT,
            DELETE_PORTRAIT_TITLE,
            DELETE_PORTRAIT_OK,
        )
        .await
    {
        return;
    }
    let Some(done) = ready(
        page,
        base,
        api.remove_portrait(&files.character.id, &path).await,
    ) else {
        return;
    };
    match done {
        Err(text) => page.error(&text),
        Ok(()) => {
            *files.path.borrow_mut() = None;
            page.portrait("");
            page.clear_file();
            portrait_state(page, false, files.character.can_portrait);
        }
    }
}

/// O motivo quando o navegador não diz por que o arquivo escolhido não se deixou ler.
pub const READ_FAILED_REASON: &str = "não foi possível ler o arquivo";

/// O arquivo escolhido que não se deixou ler (o `arrayBuffer` falhou): o mesmo aviso do envio que falha, com o motivo.
/// No site atual essa falha some sem aviso.
pub fn read_failed(page: &impl Page, portrait: bool, reason: &str) {
    let what = if portrait { "imagem" } else { "arquivo" };
    page.error(&format!("Erro ao enviar {what}: {reason}"));
}

/// `subirArquivo`: envia e registra o anexo, e refaz a lista.
pub async fn upload_attachment(
    page: &impl Page,
    api: &impl FilesApi,
    base: &str,
    files: &Files,
    file: &FileUpload<'_>,
) {
    let c = &files.character;
    let Some(done) = ready(
        page,
        base,
        api.upload_attachment(&c.id, c.table_id.as_deref(), file)
            .await,
    ) else {
        return;
    };
    match done {
        AttachmentUpload::Failed(text) => page.error(&text),
        AttachmentUpload::Done => list(page, api, base, files).await,
    }
}

/// `subirLink`: grava o link dos dois campos, esvazia os campos e refaz a lista.
pub async fn add_link(page: &impl Page, api: &impl FilesApi, base: &str, files: &Files) {
    let c = &files.character;
    let (url, name) = page.link_fields();
    let Some(done) = ready(
        page,
        base,
        api.add_link(&c.id, c.table_id.as_deref(), &url, &name)
            .await,
    ) else {
        return;
    };
    match done {
        LinkAdd::Invalid => page.notice(INVALID_LINK_TITLE, INVALID_LINK_TEXT),
        LinkAdd::Failed(text) => page.error(&text),
        LinkAdd::Done => {
            page.clear_link_fields();
            list(page, api, base, files).await;
        }
    }
}

/// O clique no nome de um anexo: assina e abre numa aba nova. Sem URL, nada.
pub async fn open_item(page: &impl Page, api: &impl FilesApi, base: &str, files: &Files, id: &str) {
    let Some(FileKind::Stored { path, bucket, .. }) = files.item(id).map(|i| i.kind) else {
        return;
    };
    if let Some(Some(url)) = ready(page, base, api.open_file(&bucket, &path).await) {
        page.open_url(&url);
    }
}

/// O "✕": pergunta, remove e refaz a lista.
pub async fn remove_item(
    page: &impl Page,
    api: &impl FilesApi,
    base: &str,
    files: &Files,
    id: &str,
) {
    let Some(item) = files.item(id) else {
        return;
    };
    if !page.confirm(REMOVE_TEXT, REMOVE_TITLE, REMOVE_OK).await {
        return;
    }
    if ready(page, base, api.remove_file(&item).await).is_some() {
        list(page, api, base, files).await;
    }
}
