//! A imagem que o Mestre põe por baixo do mapa que desenha (ADR 0023, parte 6), no balde privado `mapas-guia`. Só o Mestre da
//! mesa a lê e a envia, e quem confere é o banco (`supabase/migracoes/grid-guia.sql`).
//!
//! O envio tem dois passos: `grid_reservar_guia(p_mesa, p_arquivo, p_bytes)` guarda o lugar, e o arquivo vai a
//! `<mesa>/<arquivo>.webp`. Repetir os dois com o mesmo `arquivo` é seguro: a reserva devolve o mesmo lugar, e o arquivo que já
//! chegou ([`DUPLICATE`]) conta como enviado. Apagar também se repete sem medo: o banco só apaga a que nenhum mapa da mesa usa.
//!
//! **Sigilo:** o nome do balde está só aqui, e não na lista dos baldes ([`crate::Bucket`]), para o pacote do jogador não o levar.
//! Ninguém pede endereço assinado, que valeria para quem o recebesse: a imagem chega em bytes, com a sessão.

use serde_json::{Value, json};

use crate::client::Client;
use crate::config::{Config, Session};
use crate::error::Error;
use crate::http::{Method, Request, Transport};
use crate::mutation::Mutation;
use crate::query::auth_headers;
use crate::storage::{
    FileUpload, StorageError, StorageErrorKind, api_error, api_url, remove_request, send,
    transport_error, upload_request, validate_path,
};

const BUCKET: &str = "mapas-guia";

/// O maior arquivo, em bytes: 3 MB.
pub const GUIDE_BYTES_MAX: usize = 3_145_728;

/// O `statusCode` do arquivo que já está lá.
const DUPLICATE: &str = "409";

/// A recusa de `grid_reservar_guia` ao pedido sem arquivo.
const NO_FILE: &str = "guia_invalida";

/// Por que um pedido da imagem não deu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GuideFault {
    /// Sem resposta que se leia: pode ter chegado. Repetir o mesmo pedido é seguro.
    Unsure,
    /// O site ainda não tem onde guardar as imagens.
    NotYet,
    /// Não está lá, ou não é desta pessoa.
    Gone,
    /// Outra recusa.
    Refused,
}

/// A falha, com a frase para quem lê.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GuideError {
    pub fault: GuideFault,
    pub text: String,
}

impl GuideError {
    /// A falha com a frase dada.
    pub fn new(fault: GuideFault, text: &str) -> Self {
        Self {
            fault,
            text: text.to_owned(),
        }
    }

    fn not_yet() -> Self {
        Self::new(
            GuideFault::NotYet,
            "As imagens de fundo ainda não estão ligadas no site.",
        )
    }

    /// A rede ou o servidor falhou no meio do caminho.
    fn unsure() -> Self {
        Self::new(
            GuideFault::Unsure,
            "O servidor não respondeu. Confira a rede e tente de novo.",
        )
    }

    fn refused(message: &str) -> Self {
        Self {
            fault: GuideFault::Refused,
            text: format!("O servidor não aceitou: {message}"),
        }
    }
}

/// A recusa da reserva.
impl From<&Error> for GuideError {
    fn from(e: &Error) -> Self {
        let Error::Http {
            status,
            code,
            message,
        } = e
        else {
            return Self::unsure();
        };
        let text = match message.as_str() {
            "mesa_inexistente" => "Só o Mestre da mesa põe imagens nos mapas dela.",
            "guia_grande" => "A imagem ficou grande demais: o máximo é 3 MB.",
            "guias_demais" => {
                "Esta mesa já tem 20 imagens de fundo, que é o máximo. Apague as sem uso, na lista dos mapas."
            }
            "mesa_cheia" => {
                "As imagens de fundo desta mesa já ocupam todo o espaço dela, de 40 MB. Apague as sem uso, na lista dos mapas."
            }
            "conta_cheia" => {
                "As suas imagens de fundo já ocupam todo o seu espaço, de 100 MB. Apague as sem uso, na lista dos mapas de cada mesa."
            }
            // a função ou a tabela que o PostgREST não conhece
            _ if matches!(code.as_deref(), Some("PGRST202" | "PGRST205")) => {
                return Self::not_yet();
            }
            _ if *status >= 500 => return Self::unsure(),
            other => return Self::refused(other),
        };
        Self::new(GuideFault::Refused, text)
    }
}

/// A recusa do balde.
impl From<&StorageError> for GuideError {
    fn from(e: &StorageError) -> Self {
        match e.kind {
            StorageErrorKind::Unknown => Self::unsure(),
            _ if e.status.is_some_and(|s| s >= 500) => Self::unsure(),
            _ if e.message == "Bucket not found" => Self::not_yet(),
            _ if e.status_code.as_deref() == Some("404") => {
                Self::new(GuideFault::Gone, "Ela não está mais guardada.")
            }
            _ => Self::refused(&e.message),
        }
    }
}

/// `rpc('grid_reservar_guia', { p_mesa, p_arquivo, p_bytes })`.
pub fn reserve_guide_mutation(table_id: &str, file: &str, bytes: usize) -> Mutation {
    Mutation::rpc(
        "grid_reservar_guia",
        Some(json!({ "p_mesa": table_id, "p_arquivo": file, "p_bytes": bytes })),
    )
}

/// Uma imagem do balde.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GuideFile {
    /// O uuid dela.
    pub file: String,
    /// Quando foi enviada (a hora do banco, em ISO).
    pub created: String,
    pub size: u64,
}

/// As imagens da resposta. O que não tem nome de imagem não é desta tela.
fn guide_files(body: &str) -> Option<Vec<GuideFile>> {
    let all: Vec<Value> = serde_json::from_str(body).ok()?;
    let one = |v: &Value| {
        let file = v.get("name")?.as_str()?.strip_suffix(".webp")?;
        let plain = |c: char| matches!(c, '0'..='9' | 'a'..='f' | '-');
        (file.len() == 36 && file.chars().all(plain)).then(|| GuideFile {
            file: file.to_owned(),
            created: v
                .get("created_at")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned(),
            size: v
                .pointer("/metadata/size")
                .and_then(Value::as_u64)
                .unwrap_or_default(),
        })
    };
    Some(all.iter().filter_map(one).collect())
}

/// `list(pasta)`: `POST /storage/v1/object/list/<balde>`, da mais antiga à mais nova. A mesa tem no máximo 20.
fn list_request(config: &Config, session: &Session, table_id: &str) -> Request {
    let mut headers = auth_headers(config, session.access_token());
    headers.push(("content-type".to_owned(), "application/json".to_owned()));
    let body = json!({
        "prefix": format!("{}/", table_id.to_ascii_lowercase()),
        "limit": 100,
        "offset": 0,
        "sortBy": { "column": "created_at", "order": "asc" },
    });
    Request {
        method: Method::Post,
        url: api_url(config, &format!("/object/list/{BUCKET}")),
        headers,
        body: Some(body.to_string()),
        bytes: None,
    }
}

/// O lugar no balde, em minúsculas, como a política do banco o pede.
fn guide_path(table_id: &str, file: &str) -> Result<String, GuideError> {
    let path = format!("{table_id}/{file}.webp").to_ascii_lowercase();
    validate_path(&path).map_err(|e| GuideError::from(&e))?;
    Ok(path)
}

/// `download(caminho)`: `GET /storage/v1/object/<balde>/<caminho>`, com a sessão.
fn download_request(config: &Config, session: &Session, path: &str) -> Request {
    Request {
        method: Method::Get,
        url: api_url(config, &format!("/object/{BUCKET}/{path}")),
        headers: auth_headers(config, session.access_token()),
        body: None,
        bytes: None,
    }
}

impl<T: Transport> Client<T> {
    /// Guarda o lugar e envia a imagem, em webp. `file` é o uuid dela, de quem pede.
    pub async fn send_guide(
        &self,
        session: &Session,
        table_id: &str,
        file: &str,
        bytes: &[u8],
    ) -> Result<(), GuideError> {
        let path = guide_path(table_id, file)?;
        let place = reserve_guide_mutation(table_id, file, bytes.len());
        self.write(session, &place)
            .await
            .map_err(|e| GuideError::from(&e))?;
        let upload = FileUpload {
            // o nome do arquivo no computador não sai dele
            file_name: "guia.webp",
            content_type: "image/webp",
            bytes,
        };
        let (request, _) = upload_request(self.config(), session, BUCKET, &path, &upload, false);
        match send(self, request).await {
            Err(e) if e.status_code.as_deref() != Some(DUPLICATE) => Err(GuideError::from(&e)),
            _ => Ok(()),
        }
    }

    /// Os bytes da imagem.
    pub async fn read_guide(
        &self,
        session: &Session,
        table_id: &str,
        file: &str,
    ) -> Result<Vec<u8>, GuideError> {
        let path = guide_path(table_id, file)?;
        let request = download_request(self.config(), session, &path);
        let (status, bytes) = self
            .transport()
            .send_for_bytes(request)
            .await
            .map_err(|e| GuideError::from(&transport_error(&e)))?;
        if (200..300).contains(&status) {
            return Ok(bytes);
        }
        let text = String::from_utf8_lossy(&bytes);
        Err(GuideError::from(&api_error(status, &text)))
    }

    /// As imagens da mesa. A lista de um balde que não existe também chega vazia: aí se pergunta ao banco se ele já tem a função
    /// das imagens, com um pedido sem arquivo, que não guarda nada.
    pub async fn guides(
        &self,
        session: &Session,
        table_id: &str,
    ) -> Result<Vec<GuideFile>, GuideError> {
        let request = list_request(self.config(), session, table_id);
        let r = send(self, request)
            .await
            .map_err(|e| GuideError::from(&e))?;
        let found = guide_files(&r.body).ok_or_else(GuideError::unsure)?;
        if found.is_empty() {
            let bare = json!({ "p_mesa": table_id, "p_arquivo": null, "p_bytes": null });
            let ask = Mutation::rpc("grid_reservar_guia", Some(bare));
            match self.write(session, &ask).await {
                // ligado: a resposta ao pedido sem arquivo
                Err(Error::Http { message, .. }) if message == NO_FILE => {}
                Err(e) => return Err(GuideError::from(&e)),
                Ok(_) => {}
            }
        }
        Ok(found)
    }

    /// Pede ao banco que apague a imagem. Ele deixa no lugar, calado, a que um mapa usa: quem diz se ela se foi é
    /// [`Client::guides`].
    pub async fn delete_guide(
        &self,
        session: &Session,
        table_id: &str,
        file: &str,
    ) -> Result<(), GuideError> {
        let path = guide_path(table_id, file)?;
        let request = remove_request(self.config(), session, BUCKET, &[&path]);
        send(self, request)
            .await
            .map(|_| ())
            .map_err(|e| GuideError::from(&e))
    }
}

/// O que o editor e a lista dos mapas pedem à sessão para as imagens de fundo.
pub trait GuideApi {
    fn send_guide(
        &self,
        table_id: &str,
        file: &str,
        bytes: &[u8],
    ) -> impl Future<Output = crate::Remote<Result<(), GuideError>>>;
    fn read_guide(
        &self,
        table_id: &str,
        file: &str,
    ) -> impl Future<Output = crate::Remote<Result<Vec<u8>, GuideError>>>;
    fn guides(
        &self,
        table_id: &str,
    ) -> impl Future<Output = crate::Remote<Result<Vec<GuideFile>, GuideError>>>;
    fn delete_guide(
        &self,
        table_id: &str,
        file: &str,
    ) -> impl Future<Output = crate::Remote<Result<(), GuideError>>>;
}
