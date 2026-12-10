//! Os arquivos da mesa (`mesa/arquivos.astro` do site atual, tarefa 096, F9): a lista de handouts e links do
//! mestre, o que o jogador vê, e as escritas que a página faz, em dados (a tela é de quem a desenha).
//!
//! O que a página lê e escreve (fonte `05ec83bc`):
//!
//! | o quê | chamada do site atual | aqui |
//! |---|---|---|
//! | a lista | `from('arquivos').select('*').eq('mesa_id', id).eq('bucket', 'mesa').order('criado_em', { ascending: false })` | [`table_files_query`], [`table_files_view`] |
//! | os jogadores (só o mestre) | `from('mesa_membros').select('user_id, papel').eq('mesa_id', id).eq('papel', 'jogador')` | [`players_query`] |
//! | os nomes deles | `from('profiles').select('id, nome').in('id', ids)` (o `nomesDe`) | [`names_query`], [`players_view`] |
//! | enviar arquivo | `storage.from('mesa').upload(\`${id}/${Date.now()}-${nomeSeguro}\`, file, { contentType })` e `insert` em `arquivos` | [`table_file_path`], [`register_file_mutation`], [`Client::upload_table_file`] |
//! | adicionar link | `insert` em `arquivos` com `url`, `tipo: 'link'` | [`register_link_mutation`], [`Client::add_table_link`] |
//! | abrir | o `url` do link, ou `storage.from('mesa').createSignedUrl(path, 3600)` | [`Client::open_table_file`] |
//! | liberar para todos | `update({ visivel_jogadores }).eq('id', id)` | [`file_visible_mutation`] |
//! | liberar por jogador | `update({ visivel_para: ids }).eq('id', id)` | [`file_targets_mutation`] |
//! | remover | `storage.from('mesa').remove([path])` (só arquivo) e `delete().eq('id', id)` | [`TableFileEdit::Remove`] |
//!
//! Como na página, o que falha ao **editar** (liberar, remover) não avisa ninguém: o `error` nunca é lido. Só o
//! envio, o registro e o link mostram o erro.
//!
//! Diferença de propósito (segurança): o site atual grava o link **como a pessoa o escreveu** (só sem as bordas) e o
//! abre com `window.open`, sem conferir o esquema, e `javascript:` ou `data:` passam. Aqui a camada de dados confere
//! com o mesmo [`crate::safe_link`] da ficha salva: ao gravar, o link que não começa com `http://` ou `https://` é
//! recusado ([`LinkResult::Invalid`], com [`crate::INVALID_LINK_TEXT`]); ao abrir, o link antigo que não passa não
//! é aberto ([`OpenTarget::Refused`]).
//!
//! Paridade: `tests/parity/table-files-page.json`, de `tools/parity/table-files-page.mjs`, que executa o
//! `<script>` do `arquivos.astro` de verdade contra o `postgrest-js` e o `storage-js` reais.

use serde::Deserialize;
use serde_json::json;

use crate::character_files::{safe_file_name, safe_link};
use crate::client::Client;
use crate::config::Session;
use crate::group_text::message;
use crate::http::Transport;
use crate::mutation::Mutation;
use crate::query::{Direction, Relation, Select};
use crate::storage::{Bucket, FileUpload};
use crate::tables_page::js_trim;
use crate::{Error, Remote};

/// Quem abriu os arquivos da mesa.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TableFilesContext {
    pub table_id: String,
    pub user_id: String,
    pub is_master: bool,
}

/// A linha de `arquivos` (`select('*')`), tolerante a campo nulo ou ausente.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct TableFileRow {
    #[serde(default)]
    pub id: String,
    #[serde(rename = "nome", default)]
    pub name: Option<String>,
    #[serde(default)]
    pub storage_path: Option<String>,
    #[serde(default)]
    pub url: Option<String>,
    #[serde(rename = "tipo", default)]
    pub kind: Option<String>,
    #[serde(rename = "categoria", default)]
    pub category: Option<String>,
    #[serde(rename = "visivel_jogadores", default)]
    pub visible_to_players: Option<bool>,
    #[serde(rename = "visivel_para", default)]
    pub visible_to: Option<Vec<String>>,
}

/// `{ user_id }` de `mesa_membros`.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct PlayerRow {
    #[serde(default)]
    pub user_id: Option<String>,
}

/// `{ id, nome }` de `profiles`.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct NameRow {
    #[serde(default)]
    pub id: String,
    #[serde(rename = "nome", default)]
    pub name: Option<String>,
}

impl Relation for TableFileRow {
    const NAME: &'static str = "arquivos";
}
impl Relation for PlayerRow {
    const NAME: &'static str = "mesa_membros";
}
impl Relation for NameRow {
    const NAME: &'static str = "profiles";
}

// ------------------------------------------------------------ os pedidos

/// A lista de arquivos da mesa, do mais novo ao mais antigo.
pub fn table_files_query(table_id: &str) -> Select<TableFileRow> {
    Select::new()
        .eq("mesa_id", table_id)
        .eq("bucket", Bucket::Table.as_str())
        .order("criado_em", Direction::Descending)
}

/// Os jogadores da mesa (o mestre os lista para liberar por jogador).
pub fn players_query(table_id: &str) -> Select<PlayerRow> {
    Select::new()
        .columns("user_id, papel")
        .eq("mesa_id", table_id)
        .eq("papel", "jogador")
}

/// Os nomes de quem está na lista (`nomesDe`): cada `id` uma vez, na ordem em que aparece.
pub fn names_query(ids: &[&str]) -> Select<NameRow> {
    Select::new()
        .columns("id, nome")
        .is_in("id", ids.iter().copied())
}

/// `${id}/${Date.now()}-${nomeSeguro}`: o caminho do arquivo no balde `mesa`.
pub fn table_file_path(table_id: &str, file_name: &str, now_ms: i64) -> String {
    format!("{table_id}/{now_ms}-{}", safe_file_name(file_name))
}

/// A categoria do que o mestre envia.
pub const HANDOUT_CATEGORY: &str = "handout-mestre";

/// A linha do arquivo enviado (`visivel_jogadores: false`: o mestre libera depois).
pub fn register_file_mutation(
    ctx: &TableFilesContext,
    file_name: &str,
    path: &str,
    content_type: &str,
) -> Mutation {
    Mutation::insert(
        "arquivos",
        json!({
            "mesa_id": ctx.table_id, "dono_id": ctx.user_id, "nome": file_name, "storage_path": path,
            "bucket": Bucket::Table.as_str(), "tipo": content_type, "categoria": HANDOUT_CATEGORY,
            "visivel_jogadores": false,
        }),
    )
}

/// A linha do link: `name` já é o nome escolhido (o que a pessoa escreveu, ou o endereço).
pub fn register_link_mutation(
    ctx: &TableFilesContext,
    name: &str,
    url: &str,
    visible: bool,
) -> Mutation {
    Mutation::insert(
        "arquivos",
        json!({
            "mesa_id": ctx.table_id, "dono_id": ctx.user_id, "nome": name, "url": url,
            "bucket": Bucket::Table.as_str(), "tipo": "link", "categoria": HANDOUT_CATEGORY,
            "visivel_jogadores": visible,
        }),
    )
}

/// "todos": libera ou esconde para todos os jogadores.
pub fn file_visible_mutation(file_id: &str, on: bool) -> Mutation {
    Mutation::update("arquivos", json!({ "visivel_jogadores": on })).eq("id", file_id)
}

/// "por jogador": a lista dos que veem (na ordem dos jogadores na tela).
pub fn file_targets_mutation(file_id: &str, ids: &[&str]) -> Mutation {
    Mutation::update("arquivos", json!({ "visivel_para": ids })).eq("id", file_id)
}

/// Apaga a linha do arquivo ou do link.
pub fn delete_file_mutation(file_id: &str) -> Mutation {
    Mutation::delete("arquivos").eq("id", file_id)
}

// ------------------------------------------------------------ os textos

pub const EMPTY_FILES_MASTER: &str =
    "Nenhum arquivo ainda. Envie handouts, cartas, documentos, ou cole um link.";
pub const EMPTY_FILES_PLAYER: &str = "O mestre ainda não compartilhou arquivos.";
pub const NO_PLAYER_NAME: &str = "(jogador)";
pub const REMOVE_TEXT: &str = "Remover este item? Ele sai da mesa para todo mundo.";
pub const REMOVE_TITLE: &str = "Remover";
pub const REMOVE_OK: &str = "Remover";
pub const LINK_COLUMN_MISSING_TEXT: &str =
    "A coluna \"url\" ainda não existe. Rode supabase/migracao-7.sql.";
/// Por quantos segundos a URL assinada do arquivo vale (`createSignedUrl(path, 3600)`).
pub const OPEN_SECONDS: u64 = 3600;

/// O título do seletor por jogador: "por jogador" e, com algum marcado, o total entre parênteses.
pub fn per_player_label(count: usize) -> String {
    if count == 0 {
        "por jogador".to_owned()
    } else {
        format!("por jogador ({count})")
    }
}

// ------------------------------------------------------------ o que a tela recebe

/// Um item da lista, como a página o escreve.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TableFileItem {
    pub id: String,
    /// O caminho no Storage (vazio no link).
    pub path: String,
    /// O endereço (vazio no arquivo).
    pub url: String,
    /// O ícone: `🔗`, `🖼`, `📕`, `♪`, `▶` ou `📄`.
    pub icon: &'static str,
    pub name: String,
    /// `link`, ou a parte do tipo depois da barra (`png`, `pdf`...), ou vazio.
    pub kind_label: String,
    /// "todos": liberado para todos os jogadores.
    pub shared: bool,
    /// "por jogador": os que veem.
    pub targets: Vec<String>,
}

/// A lista, como a página a mostra.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TableFilesRead {
    /// A leitura falhou: a mensagem crua.
    Failed(String),
    /// Nada para mostrar: o texto do vazio.
    Empty(String),
    Items(Vec<TableFileItem>),
}

/// Um jogador da mesa, para liberar por jogador.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TablePlayer {
    pub id: String,
    pub name: String,
}

/// `ICONE` da página.
fn icon(url: Option<&str>, kind: &str) -> &'static str {
    if url.is_some_and(|u| !u.is_empty()) {
        "🔗"
    } else if kind.starts_with("image/") {
        "🖼"
    } else if kind.contains("pdf") {
        "📕"
    } else if kind.starts_with("audio/") {
        "♪"
    } else if kind.starts_with("video/") {
        "▶"
    } else {
        "📄"
    }
}

/// A leitura da lista, pura: o resultado do `select` e o papel. Os mapas têm aba própria e ficam de fora.
pub fn table_files_view(rows: Result<Vec<TableFileRow>, Error>, is_master: bool) -> TableFilesRead {
    let rows = match rows {
        Ok(rows) => rows,
        Err(e) => return TableFilesRead::Failed(message(&e).into_owned()),
    };
    let items: Vec<TableFileItem> = rows
        .iter()
        .filter(|a| a.category.as_deref() != Some("mapa"))
        .map(|a| {
            let kind = a.kind.as_deref().unwrap_or("");
            let url = a.url.clone().unwrap_or_default();
            TableFileItem {
                id: a.id.clone(),
                path: a.storage_path.clone().unwrap_or_default(),
                icon: icon(a.url.as_deref(), kind),
                name: a.name.clone().unwrap_or_default(),
                kind_label: if url.is_empty() {
                    kind.split('/').nth(1).unwrap_or("").to_owned()
                } else {
                    "link".to_owned()
                },
                url,
                shared: a.visible_to_players == Some(true),
                targets: a.visible_to.clone().unwrap_or_default(),
            }
        })
        .collect();
    if items.is_empty() {
        TableFilesRead::Empty(
            if is_master {
                EMPTY_FILES_MASTER
            } else {
                EMPTY_FILES_PLAYER
            }
            .to_owned(),
        )
    } else {
        TableFilesRead::Items(items)
    }
}

/// Os jogadores com o nome (`nomes[id] || '(jogador)'`); `names` é o resultado de [`names_query`] (o erro dele
/// não é lido: sem nomes, todos viram `(jogador)`).
pub fn players_view(players: &[PlayerRow], names: &[NameRow]) -> Vec<TablePlayer> {
    players
        .iter()
        .map(|p| {
            let id = p.user_id.clone().unwrap_or_default();
            let name = names
                .iter()
                .rev()
                .find(|n| n.id == id)
                .and_then(|n| n.name.clone())
                .filter(|n| !n.is_empty())
                .unwrap_or_else(|| NO_PLAYER_NAME.to_owned());
            TablePlayer { id, name }
        })
        .collect()
}

/// O que o envio de um arquivo deu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UploadResult {
    Done,
    /// `Erro ao enviar: ...` ou `Enviado, mas erro ao registrar: ...`.
    Failed(String),
}

/// O que o "+ link" deu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LinkResult {
    /// O endereço veio vazio: a página não faz nada.
    Skipped,
    /// O endereço não começa com `http://` nem `https://` (diferença de propósito, segurança): nada foi gravado; o
    /// aviso é [`crate::INVALID_LINK_TEXT`] com [`crate::INVALID_LINK_TITLE`].
    Invalid,
    Done,
    /// O texto do aviso.
    Failed(String),
}

/// Onde o clique no nome do item leva.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OpenTarget {
    /// O endereço do link, aberto como está.
    Link(String),
    /// A URL assinada do arquivo.
    Signed(String),
    /// Não abre nada (a assinatura falhou).
    Nothing,
    /// Link antigo que não começa com `http://` nem `https://`: não é aberto (diferença de propósito, segurança).
    Refused,
}

/// Uma edição que a página grava sem avisar.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TableFileEdit {
    Visible {
        id: String,
        on: bool,
    },
    Targets {
        id: String,
        ids: Vec<String>,
    },
    /// Remove o item (depois do aviso): o arquivo do Storage, se tem caminho, e a linha.
    Remove {
        id: String,
        path: String,
    },
}

impl<T: Transport> Client<T> {
    /// A lista, pronta para a tela.
    pub async fn read_table_files(
        &self,
        session: &Session,
        ctx: &TableFilesContext,
    ) -> TableFilesRead {
        table_files_view(
            self.select(session, &table_files_query(&ctx.table_id))
                .await,
            ctx.is_master,
        )
    }

    /// Os jogadores com o nome (só o mestre os lê).
    pub async fn read_table_players(
        &self,
        session: &Session,
        ctx: &TableFilesContext,
    ) -> Vec<TablePlayer> {
        let players = self
            .select(session, &players_query(&ctx.table_id))
            .await
            .unwrap_or_default();
        let mut ids: Vec<&str> = Vec::new();
        for id in players.iter().filter_map(|p| p.user_id.as_deref()) {
            if !id.is_empty() && !ids.contains(&id) {
                ids.push(id);
            }
        }
        let names = if ids.is_empty() {
            Vec::new()
        } else {
            self.select(session, &names_query(&ids))
                .await
                .unwrap_or_default()
        };
        players_view(&players, &names)
    }

    /// "Enviar arquivo": o Storage e depois a linha. `now_ms` é o `Date.now()`.
    pub async fn upload_table_file(
        &self,
        session: &Session,
        ctx: &TableFilesContext,
        file: &FileUpload<'_>,
        now_ms: i64,
    ) -> UploadResult {
        let path = table_file_path(&ctx.table_id, file.file_name, now_ms);
        if let Err(e) = self
            .upload_file(session, Bucket::Table, &path, file, false)
            .await
        {
            return UploadResult::Failed(format!("Erro ao enviar: {}", e.message));
        }
        let m = register_file_mutation(ctx, file.file_name, &path, file.content_type);
        match self.write(session, &m).await {
            Ok(_) => UploadResult::Done,
            Err(e) => {
                UploadResult::Failed(format!("Enviado, mas erro ao registrar: {}", message(&e)))
            }
        }
    }

    /// "+ link": `url` e `name` como a pessoa os escreveu; `visible` é a caixa "todos".
    pub async fn add_table_link(
        &self,
        session: &Session,
        ctx: &TableFilesContext,
        url: &str,
        name: &str,
        visible: bool,
    ) -> LinkResult {
        let url = js_trim(url);
        if url.is_empty() {
            return LinkResult::Skipped;
        }
        // diferença de propósito (segurança): só `http://` e `https://`
        let url = safe_link(url);
        if url.is_empty() {
            return LinkResult::Invalid;
        }
        let url = url.as_str();
        let name = match js_trim(name) {
            "" => url,
            n => n,
        };
        match self
            .write(session, &register_link_mutation(ctx, name, url, visible))
            .await
        {
            Ok(_) => LinkResult::Done,
            Err(e) => {
                let m = message(&e);
                LinkResult::Failed(if crate::group_text::has(&m, "url") {
                    LINK_COLUMN_MISSING_TEXT.to_owned()
                } else {
                    format!("Erro: {m}")
                })
            }
        }
    }

    /// O clique no nome do item.
    pub async fn open_table_file(&self, session: &Session, item: &TableFileItem) -> OpenTarget {
        if !item.url.is_empty() {
            let url = safe_link(&item.url);
            return if url.is_empty() {
                OpenTarget::Refused
            } else {
                OpenTarget::Link(url)
            };
        }
        match self
            .create_signed_url(session, Bucket::Table, &item.path, OPEN_SECONDS)
            .await
        {
            Ok(url) => OpenTarget::Signed(url),
            Err(_) => OpenTarget::Nothing,
        }
    }

    /// Uma edição: nenhuma falha aparece.
    pub async fn edit_table_file(&self, session: &Session, edit: &TableFileEdit) {
        match edit {
            TableFileEdit::Visible { id, on } => {
                let _ = self.write(session, &file_visible_mutation(id, *on)).await;
            }
            TableFileEdit::Targets { id, ids } => {
                let ids: Vec<&str> = ids.iter().map(String::as_str).collect();
                let _ = self.write(session, &file_targets_mutation(id, &ids)).await;
            }
            TableFileEdit::Remove { id, path } => {
                if !path.is_empty() {
                    let _ = self
                        .remove_files(session, Bucket::Table, &[path.as_str()])
                        .await;
                }
                let _ = self.write(session, &delete_file_mutation(id)).await;
            }
        }
    }
}

/// O que a tela dos arquivos da mesa pede ao pacote da conta (`centelha_conta_api::table_files` o implementa com a
/// sessão e o cliente, e o teste com respostas de mentira). Nenhuma chamada lança.
pub trait TableFilesApi {
    fn table_files(&self, ctx: &TableFilesContext) -> impl Future<Output = Remote<TableFilesRead>>;
    fn table_players(
        &self,
        ctx: &TableFilesContext,
    ) -> impl Future<Output = Remote<Vec<TablePlayer>>>;
    /// `now_ms` é o `Date.now()`.
    fn upload_table_file(
        &self,
        ctx: &TableFilesContext,
        file: &FileUpload<'_>,
        now_ms: i64,
    ) -> impl Future<Output = Remote<UploadResult>>;
    fn add_table_link(
        &self,
        ctx: &TableFilesContext,
        url: &str,
        name: &str,
        visible: bool,
    ) -> impl Future<Output = Remote<LinkResult>>;
    fn open_table_file(&self, item: &TableFileItem) -> impl Future<Output = Remote<OpenTarget>>;
    fn edit_table_file(&self, edit: &TableFileEdit) -> impl Future<Output = Remote<()>>;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_path_is_the_one_of_the_page() {
        assert_eq!(
            table_file_path("m1", "Mapa do Norte (1).PNG", 5),
            "m1/5-Mapa_do_Norte_1_.PNG"
        );
        assert_eq!(table_file_path("m1", "a-b_c.d", 7), "m1/7-a-b_c.d");
    }

    #[test]
    fn the_icons_and_the_labels_follow_the_page() {
        assert_eq!(icon(Some("https://x"), "image/png"), "🔗");
        assert_eq!(icon(None, "image/png"), "🖼");
        assert_eq!(icon(None, "application/pdf"), "📕");
        assert_eq!(icon(None, "audio/mpeg"), "♪");
        assert_eq!(icon(None, "video/mp4"), "▶");
        assert_eq!(icon(None, ""), "📄");
        assert_eq!(per_player_label(0), "por jogador");
        assert_eq!(per_player_label(2), "por jogador (2)");
    }
}
