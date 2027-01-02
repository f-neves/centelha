//! O Storage do Supabase, só as operações que o site atual usa nos três baldes
//! (`personagens`, `mesa` e `itens`), como o `storage-js` 2.112.3 as faz:
//! a URL assinada ([`Client::create_signed_url`], [`Client::create_signed_urls`]),
//! o envio de um arquivo ([`Client::upload_file`]), a remoção
//! ([`Client::remove_files`]) e a URL pública ([`public_url`], sem rede).
//!
//! O pedido sai como dado (ADR 0007). O envio leva o corpo em bytes
//! (`multipart/form-data`, [`Request::bytes`]), como o `FormData` do navegador o
//! escreve: o campo `cacheControl` e depois o arquivo no campo de nome vazio.
//!
//! A segurança é do banco (ADR 0007): as policies de `storage.objects` decidem.
//! Toda escrita pede `Session` no tipo e não se repete.
//!
//! | operação | bucket | quem pode (policy, arquivo e linha) |
//! |---|---|---|
//! | ler (URL assinada) | `personagens` | o dono do personagem da pasta e o mestre da mesa (`st_pers_select`, `migracao.sql:276`); o membro da mesa só os `retrato-*` (`migracao-14.sql:257`) |
//! | enviar, trocar e remover | `personagens` | o dono do personagem da pasta (`st_pers_insert`, `st_pers_update`, `st_pers_delete`, `migracao.sql:283-293`) |
//! | ler (URL assinada) | `mesa` | o mestre da mesa da pasta, e o jogador se o arquivo for visível (`st_mesa_select`, `migracao.sql:300`) |
//! | enviar, trocar e remover | `mesa` | só o mestre da mesa da pasta (`st_mesa_insert`, `st_mesa_update`, `st_mesa_delete`, `migracao.sql:307-315`) |
//! | ler (URL pública) | `itens` | qualquer um (balde público, `itens_leitura`, `migracao-10.sql:28`) |
//! | enviar, trocar e remover | `itens` | quem tem sessão e a primeira pasta é o próprio `id` (`itens_envio`, `itens_troca`, `itens_remocao`, `migracao-10.sql:32-43`); balde de 2 MB, só `image/jpeg`, `png`, `webp`, `gif` e `avif` |
//!
//! As chamadas do site atual que isto cobre (balde, página e linha): `personagens`
//! em `personagem.astro:458, 468, 475, 488, 532, 538` e `mesas.astro:182`; `mesa` em
//! `mesa/arquivos.astro:89, 152, 169`, `mesa/mapas.astro:173, 251`, `mesa-mapas.ts:148,
//! 157, 164, 200` e `mesa/grid.astro:3748` (a URL assinada por 6 horas) e `12676` (o
//! envio, que é do Grid, fase 5); `itens` em `mesa-core.ts:405, 407` e `imagens-item.ts:46,
//! 52, 68`; e `mesa-core.ts:364, 384`, com o balde que a página escolhe.
//!
//! **O caminho é conferido** pelos métodos do [`Client`] ([`validate_path`]): o `storage-js`
//! não escapa o caminho, e o analisador de URL do `fetch` resolveria `..` e cortaria no
//! `#`, saindo da pasta do balde. As funções `*_request` e [`public_url_unchecked`] **não
//! conferem** (existem para a paridade com os caminhos especiais): use os métodos do
//! [`Client`] e [`public_url`].
//!
//! Diferenças de propósito: uma resposta sem `signedURL` é erro (o `storage-js` devolveria
//! `<url>undefined`); no lote, um `signedURL` que não é texto (um número, por exemplo) vira
//! `None` (o `storage-js` escreveria `<url>5`).
//!
//! O caminho é `<id da pasta>/<arquivo>`: `<personagem_id>/...` em `personagens`,
//! `<mesa_id>/...` em `mesa`, `<user.id>/...` em `itens`.

use serde_json::{Value, json};

use crate::client::Client;
use crate::config::{Config, Session};
use crate::error::Error;
use crate::http::{Method, Request, Transport};
use crate::query::auth_headers;
use crate::write::js_json;

// ------------------------------------------------------------ o erro

/// O que deu errado no Storage, como o `storage-js`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StorageErrorKind {
    /// `StorageApiError`: o servidor recusou.
    Api,
    /// `StorageUnknownError`: a rede caiu, ou a resposta boa não era o esperado.
    Unknown,
    /// O caminho, o balde ou o tipo do arquivo não passou na conferência do
    /// cliente: nada foi enviado. Não existe no `storage-js`.
    InvalidInput,
}

impl StorageErrorKind {
    /// O `name` da classe do `storage-js`.
    pub fn name(self) -> &'static str {
        match self {
            StorageErrorKind::Api => "StorageApiError",
            StorageErrorKind::Unknown => "StorageUnknownError",
            StorageErrorKind::InvalidInput => "StorageInvalidInput",
        }
    }
}

/// O erro do Storage, com os campos do `storage-js`.
#[derive(Debug, Clone, PartialEq)]
pub struct StorageError {
    pub kind: StorageErrorKind,
    pub message: String,
    /// A situação HTTP; só no `Api`.
    pub status: Option<u16>,
    /// `err.statusCode || err.code || status` em texto; só no `Api`.
    pub status_code: Option<String>,
    /// O `code` do corpo do erro, quando é texto; só no `Api`.
    pub code: Option<String>,
}

impl std::fmt::Display for StorageError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}: {}", self.kind.name(), self.message)
    }
}

impl std::error::Error for StorageError {}

fn unknown(message: impl Into<String>) -> StorageError {
    StorageError {
        kind: StorageErrorKind::Unknown,
        message: message.into(),
        status: None,
        status_code: None,
        code: None,
    }
}

/// `_getErrorMessage` do `storage-js`.
fn error_message(err: &Value) -> String {
    if let Value::Object(m) = err {
        for k in ["msg", "message", "error_description"] {
            if let Some(Value::String(s)) = m.get(k) {
                return s.clone();
            }
        }
        match m.get("error") {
            Some(Value::String(s)) => return s.clone(),
            Some(Value::Object(e)) => {
                if let Some(Value::String(s)) = e.get("message") {
                    return s.clone();
                }
            }
            _ => {}
        }
    }
    js_json(err)
}

/// O texto de um valor como o JavaScript o põe numa string (`${valor}`).
fn js_text(v: Option<&Value>) -> String {
    match v {
        None => "undefined".into(),
        Some(Value::Null) => "null".into(),
        Some(Value::String(s)) => s.clone(),
        Some(Value::Array(a)) => a
            .iter()
            .map(|x| {
                if x.is_null() {
                    String::new()
                } else {
                    js_text(Some(x))
                }
            })
            .collect::<Vec<_>>()
            .join(","),
        Some(Value::Object(_)) => "[object Object]".into(),
        Some(other) => js_json(other),
    }
}

/// O valor, se o JavaScript o tem por verdadeiro (o `||` do `storage-js`).
fn only_truthy(v: Option<&Value>) -> Option<&Value> {
    v.filter(|x| match x {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64().is_some_and(|f| f != 0.0 && !f.is_nan()),
        Value::String(s) => !s.is_empty(),
        _ => true,
    })
}

/// A recusa do servidor (`handleError` do `storage-js`): o corpo, se for JSON, dá a
/// mensagem, o `statusCode` e o `code`; senão, a situação.
pub(crate) fn api_error(status: u16, body: &str) -> StorageError {
    let Ok(err) = serde_json::from_str::<Value>(body) else {
        return StorageError {
            kind: StorageErrorKind::Api,
            message: format!("HTTP {status} error"),
            status: Some(status),
            status_code: Some(status.to_string()),
            code: None,
        };
    };
    let status_code = only_truthy(err.get("statusCode"))
        .or_else(|| only_truthy(err.get("code")))
        .map_or_else(|| status.to_string(), |v| js_text(Some(v)));
    StorageError {
        kind: StorageErrorKind::Api,
        message: error_message(&err),
        status: Some(status),
        status_code: Some(status_code),
        code: err.get("code").and_then(Value::as_str).map(str::to_owned),
    }
}

pub(crate) fn transport_error(e: &Error) -> StorageError {
    unknown(match e {
        // o storage-js escreve só a mensagem do erro de rede (`Failed to fetch`)
        Error::Transport { message, .. } => message.clone(),
        other => other.to_string(),
    })
}

// ------------------------------------------------------------ o balde e o caminho

/// Os três baldes do site (R10 do mapa: `personagens`, `mesa` e `itens`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Bucket {
    /// `personagens` (privado): retratos e anexos das fichas.
    Characters,
    /// `mesa` (privado): handouts e mapas da mesa.
    Table,
    /// `itens` (público): imagens das peças.
    Items,
}

impl Bucket {
    /// O nome no banco.
    pub fn as_str(self) -> &'static str {
        match self {
            Bucket::Characters => "personagens",
            Bucket::Table => "mesa",
            Bucket::Items => "itens",
        }
    }

    /// O balde que tem esse nome no banco, se for um dos três.
    pub fn from_name(name: &str) -> Option<Bucket> {
        [Bucket::Characters, Bucket::Table, Bucket::Items]
            .into_iter()
            .find(|b| b.as_str() == name)
    }
}

fn invalid(message: impl Into<String>) -> StorageError {
    StorageError {
        kind: StorageErrorKind::InvalidInput,
        message: message.into(),
        status: None,
        status_code: None,
        code: None,
    }
}

/// Confere o caminho de um arquivo **antes** de montar o pedido: o analisador de
/// URL do `fetch` resolve `.` e `..` e corta no `#`, então um caminho com eles
/// sairia da pasta do balde (ou até do balde). Recusa o vazio, a barra no
/// começo, o segmento vazio (barra dupla ou no fim), `.` e `..` (também como
/// `%2e`), a barra invertida, a barra codificada (`%2f`, `%5c`), o caractere de
/// controle e o `#` e o `?`.
///
/// # Errors
/// `StorageErrorKind::InvalidInput` com o motivo.
pub fn validate_path(path: &str) -> Result<(), StorageError> {
    if path.is_empty() {
        return Err(invalid("o caminho do arquivo está vazio"));
    }
    if path.starts_with('/') {
        return Err(invalid("o caminho não começa com barra"));
    }
    if path.chars().any(char::is_control) {
        return Err(invalid("o caminho tem caractere de controle"));
    }
    if path.contains(['\\', '#', '?']) {
        return Err(invalid("o caminho tem barra invertida, # ou ?"));
    }
    for seg in path.split('/') {
        if seg.is_empty() {
            return Err(invalid(
                "o caminho tem segmento vazio (barra dupla ou no fim)",
            ));
        }
        if dot_segment(seg).is_some() {
            return Err(invalid("o caminho tem . ou .. (o URL o resolveria)"));
        }
        let low = seg.to_ascii_lowercase();
        if low.contains("%2f") || low.contains("%5c") {
            return Err(invalid("o caminho tem barra codificada"));
        }
    }
    Ok(())
}

/// O tipo do conteúdo vai num cabeçalho do multipart: sem caractere de controle (CR e LF abririam outro cabeçalho).
fn validate_content_type(content_type: &str) -> Result<(), StorageError> {
    if content_type.chars().any(char::is_control) {
        return Err(invalid("o tipo do arquivo tem caractere de controle"));
    }
    Ok(())
}

// ------------------------------------------------------------ os caminhos

/// `_removeEmptyFolders`: tira a barra do começo e a do fim e junta as repetidas.
fn clean_path(path: &str) -> String {
    let t = path.strip_prefix('/').unwrap_or(path);
    let t = t.strip_suffix('/').unwrap_or(t);
    let mut out = String::with_capacity(t.len());
    let mut last_slash = false;
    for c in t.chars() {
        if c == '/' {
            if !last_slash {
                out.push(c);
            }
            last_slash = true;
        } else {
            out.push(c);
            last_slash = false;
        }
    }
    out
}

/// `_getFinalPath`: `<balde>/<caminho sem as barras do começo>`.
fn final_path(bucket: &str, path: &str) -> String {
    format!("{bucket}/{}", path.trim_start_matches('/'))
}

/// O byte como `%XX` (maiúsculas), no fim do texto.
fn push_percent(out: &mut String, b: u8) {
    use std::fmt::Write as _;
    // escrever num `String` não falha
    let _ = write!(out, "%{b:02X}");
}

/// `encodeURI` do JavaScript.
pub(crate) fn encode_uri(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || b"-_.!~*'();/?:@&=+$,#".contains(&b) {
            out.push(char::from(b));
        } else {
            push_percent(&mut out, b);
        }
    }
    out
}

/// O segmento é `.` ou `..` (com o `%2e` do analisador de URL)?
fn dot_segment(seg: &str) -> Option<bool> {
    let low = seg.to_ascii_lowercase();
    match low.as_str() {
        "." | "%2e" => Some(false),
        ".." | ".%2e" | "%2e." | "%2e%2e" => Some(true),
        _ => None,
    }
}

/// O caminho como o analisador de URL do `fetch` o escreve: `\` vira `/`, os
/// segmentos `.` e `..` somem (e o `..` leva o de antes), e o que o conjunto de
/// caracteres do caminho pede vira `%XX`.
fn wire_path(path: &str) -> String {
    let path = path.replace('\\', "/");
    let mut out: Vec<String> = Vec::new();
    let segments: Vec<&str> = path.split('/').collect();
    let last = segments.len().saturating_sub(1);
    for (i, seg) in segments.iter().enumerate().skip(1) {
        if let Some(up) = dot_segment(seg) {
            if up && !out.is_empty() {
                out.pop();
            }
            if i == last {
                out.push(String::new());
            }
        } else {
            let mut e = String::new();
            for b in seg.bytes() {
                if b <= 0x20 || b >= 0x7f || b"\"<>^`{}".contains(&b) {
                    push_percent(&mut e, b);
                } else {
                    e.push(char::from(b));
                }
            }
            out.push(e);
        }
    }
    format!("/{}", out.join("/"))
}

/// A consulta como o analisador de URL a escreve (o apóstrofo também vira `%27`).
fn wire_query(query: &str) -> String {
    let mut e = String::new();
    for b in query.bytes() {
        if b <= 0x20 || b >= 0x7f || b"\"'<>".contains(&b) {
            push_percent(&mut e, b);
        } else {
            e.push(char::from(b));
        }
    }
    e
}

/// O que o `fetch` manda de um caminho de URL que o `storage-js` montou sem
/// escapar: tira tabulação e quebras de linha, corta no `#` (o fragmento não
/// vai), e escreve o caminho e a consulta como o analisador de URL.
fn wire_suffix(suffix: &str) -> String {
    let s: String = suffix
        .chars()
        .filter(|c| !matches!(c, '\t' | '\n' | '\r'))
        .collect();
    let s = s.split('#').next().unwrap_or("");
    match s.split_once('?') {
        Some((path, query)) => format!("{}?{}", wire_path(path), wire_query(query)),
        None => wire_path(s),
    }
}

/// O endereço de uma operação do Storage como o `fetch` o manda.
pub(crate) fn api_url(config: &Config, path: &str) -> String {
    format!(
        "{}{}",
        config.url(),
        wire_suffix(&format!("/storage/v1{path}"))
    )
}

fn storage_url(config: &Config) -> String {
    format!("{}/storage/v1", config.url())
}

/// A URL pública de um arquivo de balde público (`getPublicUrl`): sem rede.
/// **Sem conferir o balde nem o caminho** (a paridade com o `storage-js` precisa
/// dos caminhos especiais): use [`public_url`].
pub fn public_url_unchecked(config: &Config, bucket: &str, path: &str) -> String {
    encode_uri(&format!(
        "{}/object/public/{}",
        storage_url(config),
        final_path(bucket, path)
    ))
}

/// A URL pública de um arquivo, depois de conferir o caminho ([`validate_path`]).
///
/// # Errors
/// `StorageErrorKind::InvalidInput` se o caminho não passa.
pub fn public_url(config: &Config, bucket: Bucket, path: &str) -> Result<String, StorageError> {
    validate_path(path)?;
    Ok(public_url_unchecked(config, bucket.as_str(), path))
}

// ------------------------------------------------------------ os pedidos

fn json_headers(config: &Config, session: &Session) -> Vec<(String, String)> {
    let mut h = auth_headers(config, session.access_token());
    h.push(("Content-Type".into(), "application/json".into()));
    h
}

/// **Sem validação** do balde nem do caminho (a paridade com o `storage-js` precisa
/// dos caminhos especiais): use os métodos do [`Client`].
///
/// `createSignedUrl(caminho, expiresIn)`: `POST /storage/v1/object/sign/<balde>/<caminho>`.
pub fn signed_url_request(
    config: &Config,
    session: &Session,
    bucket: &str,
    path: &str,
    expires_in: u64,
) -> Request {
    let url = api_url(
        config,
        &format!("/object/sign/{}", final_path(bucket, path)),
    );
    Request {
        method: Method::Post,
        url,
        headers: json_headers(config, session),
        body: Some(js_json(&json!({ "expiresIn": expires_in }))),
        bytes: None,
    }
}

/// **Sem validação**; use os métodos do [`Client`].
///
/// `createSignedUrls(caminhos, expiresIn)`: `POST /storage/v1/object/sign/<balde>`.
pub fn signed_urls_request(
    config: &Config,
    session: &Session,
    bucket: &str,
    paths: &[&str],
    expires_in: u64,
) -> Request {
    let url = api_url(config, &format!("/object/sign/{bucket}"));
    Request {
        method: Method::Post,
        url,
        headers: json_headers(config, session),
        body: Some(js_json(&json!({ "expiresIn": expires_in, "paths": paths }))),
        bytes: None,
    }
}

/// **Sem validação**; use os métodos do [`Client`].
///
/// `remove(caminhos)`: `DELETE /storage/v1/object/<balde>` com `{ prefixes }`.
pub fn remove_request(config: &Config, session: &Session, bucket: &str, paths: &[&str]) -> Request {
    let url = api_url(config, &format!("/object/{bucket}"));
    Request {
        method: Method::Delete,
        url,
        headers: json_headers(config, session),
        body: Some(js_json(&json!({ "prefixes": paths }))),
        bytes: None,
    }
}

/// Um arquivo para enviar: o que o navegador tem de um `File` ou `Blob`.
#[derive(Debug, Clone, Copy)]
pub struct FileUpload<'a> {
    /// O nome do arquivo (`File.name`); um `Blob` sem nome vai como `blob`.
    pub file_name: &'a str,
    /// O tipo do conteúdo (`File.type`); vazio vira `application/octet-stream`.
    pub content_type: &'a str,
    pub bytes: &'a [u8],
}

/// Uma fronteira que não aparece no conteúdo.
fn boundary_for(parts: &[&[u8]]) -> String {
    let mut n: u64 = 0;
    loop {
        let b = format!("----centelha-form-{n:08x}");
        if !parts
            .iter()
            .any(|p| p.windows(b.len()).any(|w| w == b.as_bytes()))
        {
            return b;
        }
        n += 1;
    }
}

/// O nome do arquivo como o `FormData` o escreve: `"`, CR e LF viram `%22`, `%0D` e `%0A`.
fn form_escape(s: &str) -> String {
    s.replace('\n', "%0A")
        .replace('\r', "%0D")
        .replace('"', "%22")
}

/// **Sem validação** do balde, do caminho nem do tipo do arquivo; use os métodos do
/// [`Client`].
///
/// `upload(caminho, arquivo, { upsert })` com um `File` ou `Blob`: `POST
/// /storage/v1/object/<balde>/<caminho>`, `x-upsert` com o `upsert`, e o corpo
/// `multipart/form-data` com `cacheControl` (`3600`) e o arquivo no campo de nome
/// vazio. Devolve o pedido e o caminho limpo (o `path` que o `storage-js` devolve).
pub fn upload_request(
    config: &Config,
    session: &Session,
    bucket: &str,
    path: &str,
    file: &FileUpload<'_>,
    upsert: bool,
) -> (Request, String) {
    let clean = clean_path(path);
    let url = api_url(config, &format!("/object/{}", final_path(bucket, &clean)));
    let name = if file.file_name.is_empty() {
        "blob"
    } else {
        file.file_name
    };
    let kind = if file.content_type.is_empty() {
        "application/octet-stream"
    } else {
        file.content_type
    };
    let boundary = boundary_for(&[file.bytes, name.as_bytes(), kind.as_bytes()]);
    let mut body: Vec<u8> = Vec::with_capacity(file.bytes.len() + 400);
    body.extend_from_slice(format!("--{boundary}\r\n").as_bytes());
    body.extend_from_slice(
        b"Content-Disposition: form-data; name=\"cacheControl\"\r\n\r\n3600\r\n",
    );
    body.extend_from_slice(format!("--{boundary}\r\n").as_bytes());
    body.extend_from_slice(
        format!(
            "Content-Disposition: form-data; name=\"\"; filename=\"{}\"\r\nContent-Type: {kind}\r\n\r\n",
            form_escape(name)
        )
        .as_bytes(),
    );
    body.extend_from_slice(file.bytes);
    body.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());
    let mut headers = auth_headers(config, session.access_token());
    headers.push(("x-upsert".into(), upsert.to_string()));
    headers.push((
        "Content-Type".into(),
        format!("multipart/form-data; boundary={boundary}"),
    ));
    (
        Request {
            method: Method::Post,
            url,
            headers,
            body: None,
            bytes: Some(body),
        },
        clean,
    )
}

// ------------------------------------------------------------ as respostas

/// O que o envio devolveu.
#[derive(Debug, Clone, PartialEq)]
pub struct Uploaded {
    /// O caminho limpo (sem as barras do começo e do fim e sem repetidas).
    pub path: String,
    /// O `Id` do objeto, quando o servidor o manda.
    pub id: Option<String>,
    /// O `Key` (`<balde>/<caminho>`), quando o servidor o manda.
    pub full_path: Option<String>,
}

/// Uma URL assinada de um lote (`createSignedUrls`). O `Debug` não mostra a URL
/// (ela leva o token de acesso ao arquivo).
#[derive(Clone, PartialEq)]
pub struct SignedUrl {
    pub path: Option<String>,
    /// A URL inteira, pronta para o `<img>`; `None` quando o servidor não assinou o arquivo.
    pub signed_url: Option<String>,
    /// Por que o servidor não assinou (arquivo que não existe, por exemplo).
    pub error: Option<String>,
}

impl std::fmt::Debug for SignedUrl {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SignedUrl")
            .field("path", &self.path)
            .field("signed_url", &self.signed_url.as_ref().map(|_| "<oculta>"))
            .field("error", &self.error)
            .finish()
    }
}

/// O corpo bom, em JSON (um corpo que não é JSON é erro desconhecido, como no `storage-js`).
fn ok_json(r: &crate::http::Response) -> Result<Value, StorageError> {
    serde_json::from_str(&r.body).map_err(|_| unknown("a resposta não é JSON"))
}

pub(crate) async fn send<T: Transport>(
    client: &Client<T>,
    request: Request,
) -> Result<crate::http::Response, StorageError> {
    let r = client
        .transport()
        .send(request)
        .await
        .map_err(|e| transport_error(&e))?;
    if r.ok() {
        Ok(r)
    } else {
        Err(api_error(r.status, &r.body))
    }
}

impl<T: Transport> Client<T> {
    /// Uma URL assinada de um arquivo de balde privado, válida por `expires_in` segundos.
    pub async fn create_signed_url(
        &self,
        session: &Session,
        bucket: Bucket,
        path: &str,
        expires_in: u64,
    ) -> Result<String, StorageError> {
        validate_path(path)?;
        let r = send(
            self,
            signed_url_request(self.config(), session, bucket.as_str(), path, expires_in),
        )
        .await?;
        let data = ok_json(&r)?;
        if data.is_null() {
            // o `data.signedURL` do `storage-js` lança com o corpo `null`
            return Err(unknown("o corpo da resposta é null"));
        }
        // o `storage-js` escreveria `<url>undefined` (ou `<url>`) sem `signedURL`: uma URL
        // que não assina nada. Aqui é erro (diferença de propósito).
        match data.get("signedURL") {
            Some(Value::String(signed)) if !signed.is_empty() => Ok(encode_uri(&format!(
                "{}{signed}",
                storage_url(self.config())
            ))),
            _ => Err(unknown("a resposta não traz a URL assinada (signedURL)")),
        }
    }

    /// As URLs assinadas de vários arquivos do mesmo balde, na ordem pedida.
    pub async fn create_signed_urls(
        &self,
        session: &Session,
        bucket: Bucket,
        paths: &[&str],
        expires_in: u64,
    ) -> Result<Vec<SignedUrl>, StorageError> {
        for path in paths {
            validate_path(path)?;
        }
        let r = send(
            self,
            signed_urls_request(self.config(), session, bucket.as_str(), paths, expires_in),
        )
        .await?;
        let Value::Array(items) = ok_json(&r)? else {
            // o `data.map` do `storage-js` lança: não é um erro dele
            return Err(unknown("a resposta não é uma lista"));
        };
        // o `datum.signedURL` do `storage-js` lança com um item nulo
        if items.iter().any(Value::is_null) {
            return Err(unknown("a lista traz um item nulo"));
        }
        Ok(items
            .iter()
            .map(|d| {
                let signed = only_truthy(d.get("signedURL"));
                SignedUrl {
                    path: d.get("path").and_then(Value::as_str).map(str::to_owned),
                    // só texto vale: o `storage-js` escreveria `<url>5` com um número
                    // (diferença de propósito)
                    signed_url: signed
                        .and_then(Value::as_str)
                        .map(|v| encode_uri(&format!("{}{v}", storage_url(self.config())))),
                    error: d.get("error").and_then(Value::as_str).map(str::to_owned),
                }
            })
            .collect())
    }

    /// Envia um arquivo (`upsert` troca o que já existe). Não se repete.
    pub async fn upload_file(
        &self,
        session: &Session,
        bucket: Bucket,
        path: &str,
        file: &FileUpload<'_>,
        upsert: bool,
    ) -> Result<Uploaded, StorageError> {
        validate_path(path)?;
        validate_content_type(file.content_type)?;
        let (request, clean) =
            upload_request(self.config(), session, bucket.as_str(), path, file, upsert);
        let r = send(self, request).await?;
        let data = ok_json(&r)?;
        if data.is_null() {
            return Err(unknown("o corpo da resposta é null"));
        }
        let text = |k: &str| data.get(k).and_then(Value::as_str).map(str::to_owned);
        Ok(Uploaded {
            path: clean,
            id: text("Id"),
            full_path: text("Key"),
        })
    }

    /// Remove os arquivos de um balde. Devolve o que o servidor respondeu (a lista
    /// de objetos removidos). Não se repete.
    pub async fn remove_files(
        &self,
        session: &Session,
        bucket: Bucket,
        paths: &[&str],
    ) -> Result<Value, StorageError> {
        for path in paths {
            validate_path(path)?;
        }
        let r = send(
            self,
            remove_request(self.config(), session, bucket.as_str(), paths),
        )
        .await?;
        ok_json(&r)
    }
}
