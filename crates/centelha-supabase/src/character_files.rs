//! O retrato e os arquivos da ficha salva (`personagem.astro` do site atual, tarefa 086, a parte de dados da F4d):
//! mostrar o retrato, enviar, enquadrar e excluir; listar, enviar, abrir e remover os arquivos e os links. A tela
//! (o quadro do retrato, a lista) é de quem desenha a página; aqui estão os pedidos, os caminhos, os textos e
//! o que cada resposta vira.
//!
//! O que a página lê e escreve (`src/pages/personagem.astro`, fonte fixada em `5ab1339a`):
//!
//! | o quê | chamada do site atual | aqui |
//! |---|---|---|
//! | mostrar o retrato | `storage.from('personagens').createSignedUrl(caminho, 3600)` | [`Client::portrait_url`] |
//! | enviar o retrato | `upload('<id>/retrato-<agora>.<ext>', arquivo, { upsert: true, contentType })` e `update({ imagem_path })` | [`Client::upload_portrait`], [`portrait_path`] |
//! | enquadrar | `update({ imagem_pos: { x, y, z } }).eq('id', id)` | [`Client::save_position`], [`PortraitPosition`] |
//! | excluir o retrato | `remove([caminho])` e `update({ imagem_path: null })` | [`Client::remove_portrait`] |
//! | listar os arquivos | `from('arquivos').select('*').eq('personagem_id', id).order('criado_em', { ascending: false })` | [`Client::list_files`], [`file_items`] |
//! | enviar um anexo | `upload('<id>/anexo-<agora>-<nome>', arquivo, { contentType })` e `insert` em `arquivos` | [`Client::upload_attachment`], [`attachment_path`] |
//! | adicionar um link | `insert` em `arquivos` com `url` | [`Client::add_link`], [`safe_link`] |
//! | abrir um anexo | `storage.from(bucket).createSignedUrl(caminho, 3600)` | [`Client::open_file`] |
//! | remover | `storage...remove([caminho])` (menos o link) e `from('arquivos').delete().eq('id', id)` | [`Client::remove_file`] |
//!
//! Como na página, o que falha **depois** do envio (gravar `imagem_path`, assinar o retrato, apagar a linha de
//! `arquivos`) não aparece para a pessoa: o `error` desses passos nunca é lido.
//!
//! Diferenças de propósito: o caminho do arquivo e o balde passam pela conferência do cliente do Storage (um `..`
//! ou um balde que não é dos três do site não sai), e o nome do arquivo com caractere de controle no tipo não é
//! enviado (o site o mandaria).
//!
//! Paridade: `tests/parity/character-files.json`, de `tools/parity/character-files.mjs`, que roda o código da
//! página de verdade (o `main()` e as funções do retrato e dos arquivos, cortados e executados) contra o
//! `postgrest-js` e o `storage-js` reais com o `fetch` trocado.

use serde::Deserialize;
use serde_json::{Value, json};

use crate::client::Client;
use crate::config::Session;
use crate::group_text::message;
use crate::http::Transport;
use crate::mutation::Mutation;
use crate::query::{Direction, Relation, Select};
use crate::session::js_number;
use crate::storage::{Bucket, FileUpload};
use crate::tables_page::{js_text, js_trim};

/// O balde dos retratos e dos anexos (`BUCKET = 'personagens'`).
pub const FILES_BUCKET: Bucket = Bucket::Characters;
/// Por quantos segundos a URL assinada vale (`createSignedUrl(..., 3600)`).
pub const SIGNED_SECONDS: u64 = 3600;
/// A lista de arquivos vazia.
pub const EMPTY_FILES_TEXT: &str = "Nenhum arquivo ainda.";
/// O aviso do link que não serve (`uiAviso`) e o título dele.
pub const INVALID_LINK_TEXT: &str = "Cole um link válido começando com http:// ou https://";
pub const INVALID_LINK_TITLE: &str = "Link inválido";
/// O rótulo do item que é um link.
pub const LINK_LABEL: &str = "link";
/// A categoria do que a pessoa envia e do link que ela cola.
const ATTACHMENT_CATEGORY: &str = "anexo-jogador";
const LINK_CATEGORY: &str = "link-jogador";

// ------------------------------------------------------------ o que a sessão deu

/// O que uma chamada que precisa de sessão deu.
#[derive(Debug, Clone, PartialEq)]
pub enum Remote<T> {
    /// Havia sessão (renovada, se precisou) e a chamada correu.
    Ready(T),
    /// Não há sessão (ou o servidor recusou renová-la): a página pede a entrada.
    NoSession,
    /// A sessão guardada venceu e a rede não deixou renová-la.
    Unreachable,
}

// ------------------------------------------------------------ o enquadramento do retrato

/// O enquadramento do retrato na ficha (`pos = { x, y, z }`): a posição (em porcento) e o zoom, do jeito que a
/// ficha os gravou (um valor de `imagem_pos` pode ser texto), com o padrão do site onde falta.
#[derive(Debug, Clone, PartialEq)]
pub struct PortraitPosition {
    pub x: Value,
    pub y: Value,
    pub z: Value,
}

/// Os estilos que o enquadramento escreve na imagem (`aplicarPos`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PortraitStyle {
    /// `object-position`.
    pub object_position: String,
    /// `transform-origin`.
    pub transform_origin: String,
    /// `transform`.
    pub transform: String,
    /// O valor da barra de zoom (`String(pos.z)`).
    pub zoom: String,
}

impl PortraitPosition {
    /// O padrão (`{ x: 50, y: 50, z: 1 }`).
    pub fn standard() -> Self {
        PortraitPosition {
            x: json!(50),
            y: json!(50),
            z: json!(1),
        }
    }

    /// `pers.imagem_pos && typeof pers.imagem_pos === 'object' ? { x: x ?? 50, y: y ?? 50, z: z ?? 1 } : padrão`.
    pub fn from_row(value: Option<&Value>) -> Self {
        let (Some(Value::Object(_) | Value::Array(_)), Some(v)) = (value, value) else {
            return Self::standard();
        };
        let field = |key: &str, default: i64| match v.get(key) {
            Some(x) if !x.is_null() => x.clone(),
            _ => json!(default),
        };
        PortraitPosition {
            x: field("x", 50),
            y: field("y", 50),
            z: field("z", 1),
        }
    }

    /// O que `aplicarPos` escreve na imagem e na barra de zoom.
    pub fn style(&self) -> PortraitStyle {
        let (x, y, z) = (js_text(&self.x), js_text(&self.y), js_text(&self.z));
        PortraitStyle {
            object_position: format!("{x}% {y}%"),
            transform_origin: format!("{x}% {y}%"),
            transform: format!("scale({z})"),
            zoom: z,
        }
    }

    /// Os três como número (o `Number()` do JavaScript), para a conta do arrasto.
    pub fn numbers(&self) -> (f64, f64, f64) {
        (js_number(&self.x), js_number(&self.y), js_number(&self.z))
    }
}

// ------------------------------------------------------------ os nomes e os caminhos

/// `linkSeguro(u)`: o link sem as bordas em branco se começa com `http://` ou `https://` (sem diferença de
/// caixa), senão nada.
pub fn safe_link(url: &str) -> String {
    let t = js_trim(url);
    let head: String = t.chars().take(8).collect::<String>().to_ascii_lowercase();
    if head.starts_with("http://") || head.starts_with("https://") {
        t.to_owned()
    } else {
        String::new()
    }
}

/// O que sobra de `file.name.split('.').pop() || 'jpg'` em minúsculas: depois do último ponto (o nome inteiro, se
/// não tem ponto) e `jpg` quando fica vazio.
fn extension(file_name: &str) -> String {
    let last = file_name.rsplit('.').next().unwrap_or_default();
    if last.is_empty() {
        "jpg".to_owned()
    } else {
        last.to_lowercase()
    }
}

/// O caminho do retrato novo: `<id>/retrato-<agora em ms>.<extensão>`.
pub fn portrait_path(character_id: &str, file_name: &str, now_ms: i64) -> String {
    format!("{character_id}/retrato-{now_ms}.{}", extension(file_name))
}

/// `file.name.replace(/[^\w.\-]+/g, '_')`: cada sequência do que não é letra ASCII, número, `_`, `.` ou `-`
/// vira um `_` só.
pub(crate) fn safe_file_name(name: &str) -> String {
    let mut out = String::with_capacity(name.len());
    let mut in_run = false;
    for c in name.chars() {
        if c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | '-') {
            out.push(c);
            in_run = false;
        } else if !in_run {
            out.push('_');
            in_run = true;
        }
    }
    out
}

/// O caminho do anexo: `<id>/anexo-<agora em ms>-<nome seguro>`.
pub fn attachment_path(character_id: &str, file_name: &str, now_ms: i64) -> String {
    format!(
        "{character_id}/anexo-{now_ms}-{}",
        safe_file_name(file_name)
    )
}

// ------------------------------------------------------------ a lista de arquivos

/// A linha de `arquivos` que a lista lê (`select('*')`): só o que a página usa.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct PageFile {
    #[serde(default)]
    pub id: String,
    #[serde(rename = "nome", default)]
    pub name: Option<String>,
    #[serde(default)]
    pub url: Option<String>,
    #[serde(default)]
    pub storage_path: Option<String>,
    #[serde(default)]
    pub bucket: Option<String>,
    #[serde(rename = "tipo", default)]
    pub kind: Option<String>,
}

impl Relation for PageFile {
    const NAME: &'static str = "arquivos";
}

/// O que um item da lista é.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FileKind {
    /// Um link: `href` já passou por [`safe_link`] (vazio se o link guardado não serve).
    Link { href: String },
    /// Um arquivo do Storage.
    Stored {
        path: String,
        /// O balde (`a.bucket || 'personagens'`).
        bucket: String,
        /// A parte depois da barra do tipo (`image/png` é `png`).
        type_label: String,
    },
}

/// Um item da lista de arquivos.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileItem {
    pub id: String,
    pub name: String,
    pub kind: FileKind,
}

/// A lista de arquivos da ficha.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FileList {
    Items(Vec<FileItem>),
    /// Nenhum arquivo ainda ([`EMPTY_FILES_TEXT`]).
    Empty,
    /// A leitura falhou: a mensagem do erro.
    Failed(String),
}

/// Os pedidos: os arquivos da ficha, do mais novo ao mais antigo.
pub fn files_query(character_id: &str) -> Select<PageFile> {
    Select::new()
        .eq("personagem_id", character_id)
        .order("criado_em", Direction::Descending)
}

/// Os itens da lista, na ordem em que vieram.
pub fn file_items(rows: &[PageFile]) -> Vec<FileItem> {
    rows.iter()
        .map(|a| {
            let name = a.name.clone().unwrap_or_default();
            let kind = match a.url.as_deref().filter(|u| !u.is_empty()) {
                Some(url) => FileKind::Link {
                    href: safe_link(url),
                },
                None => FileKind::Stored {
                    path: a.storage_path.clone().unwrap_or_default(),
                    bucket: a
                        .bucket
                        .clone()
                        .filter(|b| !b.is_empty())
                        .unwrap_or_else(|| FILES_BUCKET.as_str().to_owned()),
                    type_label: a
                        .kind
                        .as_deref()
                        .unwrap_or_default()
                        .split('/')
                        .nth(1)
                        .unwrap_or_default()
                        .to_owned(),
                },
            };
            FileItem {
                id: a.id.clone(),
                name,
                kind,
            }
        })
        .collect()
}

// ------------------------------------------------------------ as chamadas

/// O retrato que acabou de ser enviado.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PortraitUpload {
    /// Enviado e gravado em `imagem_path`; `url` é a URL assinada para mostrar (`None` quando não saiu).
    Done { path: String, url: Option<String> },
    /// O envio falhou: o texto do aviso.
    Failed(String),
}

/// O anexo que a pessoa enviou.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AttachmentUpload {
    Done,
    /// O texto do aviso (o envio falhou, ou o arquivo foi mas o registro não).
    Failed(String),
}

/// O link que a pessoa colou.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LinkAdd {
    Done,
    /// Não começa com `http://` nem `https://`: o aviso ([`INVALID_LINK_TEXT`]).
    Invalid,
    /// O texto do aviso (`Erro ao adicionar link: ...`).
    Failed(String),
}

impl<T: Transport> Client<T> {
    /// A URL assinada de um arquivo do balde dos personagens (`createSignedUrl(..., 3600)`); nada quando não saiu
    /// (o `error` não é lido).
    pub async fn portrait_url(&self, session: &Session, path: &str) -> Option<String> {
        self.create_signed_url(session, FILES_BUCKET, path, SIGNED_SECONDS)
            .await
            .ok()
    }

    /// A URL para abrir um anexo (o balde é o da linha).
    pub async fn open_file(&self, session: &Session, bucket: &str, path: &str) -> Option<String> {
        let bucket = Bucket::from_name(bucket)?;
        self.create_signed_url(session, bucket, path, SIGNED_SECONDS)
            .await
            .ok()
    }

    /// Envia o retrato (troca o que houver), grava o `imagem_path` e assina a URL. `now_ms` é o `Date.now()`.
    pub async fn upload_portrait(
        &self,
        session: &Session,
        character_id: &str,
        file: &FileUpload<'_>,
        now_ms: i64,
    ) -> PortraitUpload {
        let path = portrait_path(character_id, file.file_name, now_ms);
        if let Err(e) = self
            .upload_file(session, FILES_BUCKET, &path, file, true)
            .await
        {
            return PortraitUpload::Failed(format!("Erro ao enviar imagem: {}", e.message));
        }
        let _ = self
            .write(
                session,
                &Mutation::update("personagens", json!({ "imagem_path": path }))
                    .eq("id", character_id),
            )
            .await;
        let url = self.portrait_url(session, &path).await;
        PortraitUpload::Done { path, url }
    }

    /// Exclui o retrato: apaga o arquivo e zera o `imagem_path`. Se o arquivo não saiu, o texto do aviso e
    /// nada mais.
    pub async fn remove_portrait(
        &self,
        session: &Session,
        character_id: &str,
        path: &str,
    ) -> Result<(), String> {
        if let Err(e) = self.remove_files(session, FILES_BUCKET, &[path]).await {
            return Err(format!("Erro ao excluir imagem: {}", e.message));
        }
        let _ = self
            .write(
                session,
                &Mutation::update("personagens", json!({ "imagem_path": null }))
                    .eq("id", character_id),
            )
            .await;
        Ok(())
    }

    /// Grava o enquadramento (`update({ imagem_pos: { x, y, z } })`); a falha não aparece.
    pub async fn save_position(
        &self,
        session: &Session,
        character_id: &str,
        position: (f64, f64, f64),
    ) {
        let (x, y, z) = position;
        let _ = self
            .write(
                session,
                &Mutation::update(
                    "personagens",
                    json!({ "imagem_pos": { "x": x, "y": y, "z": z } }),
                )
                .eq("id", character_id),
            )
            .await;
    }

    /// Os arquivos da ficha.
    pub async fn list_files(&self, session: &Session, character_id: &str) -> FileList {
        match self.select(session, &files_query(character_id)).await {
            Err(e) => FileList::Failed(message(&e).into_owned()),
            Ok(rows) if rows.is_empty() => FileList::Empty,
            Ok(rows) => FileList::Items(file_items(&rows)),
        }
    }

    /// Envia um anexo e o registra em `arquivos`. `table_id` é o `mesa_id` da ficha, do jeito que veio.
    pub async fn upload_attachment(
        &self,
        session: &Session,
        user_id: &str,
        character_id: &str,
        table_id: Option<&str>,
        file: &FileUpload<'_>,
        now_ms: i64,
    ) -> AttachmentUpload {
        let path = attachment_path(character_id, file.file_name, now_ms);
        if let Err(e) = self
            .upload_file(session, FILES_BUCKET, &path, file, false)
            .await
        {
            return AttachmentUpload::Failed(format!("Erro ao enviar arquivo: {}", e.message));
        }
        let row = json!({
            "mesa_id": table_id,
            "personagem_id": character_id,
            "dono_id": user_id,
            "nome": file.file_name,
            "storage_path": path,
            "bucket": FILES_BUCKET.as_str(),
            "tipo": file.content_type,
            "categoria": ATTACHMENT_CATEGORY,
        });
        match self
            .write(session, &Mutation::insert("arquivos", row))
            .await
        {
            Ok(_) => AttachmentUpload::Done,
            Err(e) => {
                AttachmentUpload::Failed(format!("Enviado, mas erro ao registrar: {}", message(&e)))
            }
        }
    }

    /// Adiciona um link. `url` e `name` são os campos como a pessoa os escreveu.
    pub async fn add_link(
        &self,
        session: &Session,
        user_id: &str,
        character_id: &str,
        table_id: Option<&str>,
        url: &str,
        name: &str,
    ) -> LinkAdd {
        let url = safe_link(url);
        if url.is_empty() {
            return LinkAdd::Invalid;
        }
        let name = match js_trim(name) {
            "" => url.as_str(),
            n => n,
        };
        let row = json!({
            "mesa_id": table_id,
            "personagem_id": character_id,
            "dono_id": user_id,
            "nome": name,
            "url": url,
            "tipo": LINK_LABEL,
            "categoria": LINK_CATEGORY,
        });
        match self
            .write(session, &Mutation::insert("arquivos", row))
            .await
        {
            Ok(_) => LinkAdd::Done,
            Err(e) => LinkAdd::Failed(format!("Erro ao adicionar link: {}", message(&e))),
        }
    }

    /// Remove um item: apaga o arquivo do Storage (o link não tem) e a linha. Nenhuma das duas falhas aparece.
    pub async fn remove_file(&self, session: &Session, item: &FileItem) {
        if let FileKind::Stored { path, bucket, .. } = &item.kind
            && let Some(bucket) = Bucket::from_name(bucket)
        {
            let _ = self.remove_files(session, bucket, &[path.as_str()]).await;
        }
        let _ = self
            .write(session, &Mutation::delete("arquivos").eq("id", &item.id))
            .await;
    }
}

/// O que a tela do retrato e dos arquivos pede ao pacote da conta. Quem monta a tela escreve contra este trait; o
/// pacote da conta o implementa com a sessão e o cliente, e o teste com respostas de mentira. Nenhuma chamada
/// se repete por conta própria nem lança: cada uma devolve o que deu ou [`Remote::NoSession`] e
/// [`Remote::Unreachable`].
pub trait FilesApi {
    /// A URL assinada do retrato.
    fn portrait_url(&self, path: &str) -> impl Future<Output = Remote<Option<String>>>;
    /// Envia o retrato novo.
    fn upload_portrait(
        &self,
        character_id: &str,
        file: &FileUpload<'_>,
    ) -> impl Future<Output = Remote<PortraitUpload>>;
    /// Exclui o retrato.
    fn remove_portrait(
        &self,
        character_id: &str,
        path: &str,
    ) -> impl Future<Output = Remote<Result<(), String>>>;
    /// Grava o enquadramento `(x, y, z)`.
    fn save_position(
        &self,
        character_id: &str,
        position: (f64, f64, f64),
    ) -> impl Future<Output = Remote<()>>;
    /// Os arquivos da ficha.
    fn list_files(&self, character_id: &str) -> impl Future<Output = Remote<FileList>>;
    /// Envia um anexo. `table_id` é o `table_id` da `CharacterView`.
    fn upload_attachment(
        &self,
        character_id: &str,
        table_id: Option<&str>,
        file: &FileUpload<'_>,
    ) -> impl Future<Output = Remote<AttachmentUpload>>;
    /// Adiciona um link (`url` e `name` como a pessoa os escreveu).
    fn add_link(
        &self,
        character_id: &str,
        table_id: Option<&str>,
        url: &str,
        name: &str,
    ) -> impl Future<Output = Remote<LinkAdd>>;
    /// A URL para abrir um anexo.
    fn open_file(&self, bucket: &str, path: &str) -> impl Future<Output = Remote<Option<String>>>;
    /// Remove um item da lista.
    fn remove_file(&self, item: &FileItem) -> impl Future<Output = Remote<()>>;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_link_is_safe_only_with_http_or_https() {
        assert_eq!(safe_link(" https://a.b/c "), "https://a.b/c");
        assert_eq!(safe_link("HTTP://A"), "HTTP://A");
        assert_eq!(safe_link("ftp://a"), "");
        assert_eq!(safe_link("javascript:alert(1)"), "");
        assert_eq!(safe_link("https:/a"), "");
        assert_eq!(safe_link(""), "");
        assert_eq!(safe_link("\u{feff}http://a\u{a0}"), "http://a");
    }

    #[test]
    fn the_extension_is_what_follows_the_last_dot_or_the_whole_name() {
        assert_eq!(extension("foto.PNG"), "png");
        assert_eq!(extension("a.b.JPeG"), "jpeg");
        assert_eq!(extension("foto"), "foto");
        assert_eq!(extension("foto."), "jpg");
        assert_eq!(extension(""), "jpg");
        assert_eq!(extension(".gif"), "gif");
    }

    #[test]
    fn the_attachment_name_keeps_only_safe_characters_one_underscore_per_run() {
        assert_eq!(
            safe_file_name("Ficha do Kael (v2).pdf"),
            "Ficha_do_Kael_v2_.pdf"
        );
        assert_eq!(safe_file_name("a/b\\c  d"), "a_b_c_d");
        assert_eq!(safe_file_name("ção.png"), "_o.png");
        assert_eq!(safe_file_name("ok-1_2.x"), "ok-1_2.x");
    }

    #[test]
    fn the_position_falls_back_to_the_standard_where_it_is_missing() {
        let p = PortraitPosition::from_row(Some(&json!({"x": 30, "z": null})));
        assert_eq!((p.x, p.y, p.z), (json!(30), json!(50), json!(1)));
        assert_eq!(
            PortraitPosition::from_row(None),
            PortraitPosition::standard()
        );
        assert_eq!(
            PortraitPosition::from_row(Some(&json!("x"))),
            PortraitPosition::standard()
        );
        assert_eq!(
            PortraitPosition::from_row(Some(&json!([1, 2]))),
            PortraitPosition::standard()
        );
        let s = PortraitPosition::standard().style();
        assert_eq!(s.object_position, "50% 50%");
        assert_eq!(s.transform, "scale(1)");
        assert_eq!(s.zoom, "1");
    }
}
