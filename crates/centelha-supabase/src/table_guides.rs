//! A imagem que o Mestre põe por baixo do mapa que desenha (ADR 0023, parte 6), no balde privado `mapas-guia`. Só o Mestre da
//! mesa a lê e a envia, e quem confere é o banco (`supabase/migracoes/grid-guia.sql`).
//!
//! O envio tem dois passos: `grid_reservar_guia(p_mesa, p_arquivo, p_bytes)` guarda o lugar, e o arquivo vai a
//! `<mesa>/<arquivo>.webp`. Repetir os dois com o mesmo `arquivo` é seguro: a reserva devolve o mesmo lugar, e o arquivo que já
//! chegou ([`DUPLICATE`]) conta como enviado.
//!
//! **Sigilo:** o nome do balde está só aqui, e não na lista dos baldes ([`crate::Bucket`]), para o pacote do jogador não o levar.
//! Ninguém pede endereço assinado, que valeria para quem o recebesse: a imagem chega em bytes, com a sessão.

use serde_json::json;

use crate::client::Client;
use crate::config::{Config, Session};
use crate::error::Error;
use crate::http::{Method, Request, Transport};
use crate::mutation::Mutation;
use crate::query::auth_headers;
use crate::storage::{
    FileUpload, StorageError, StorageErrorKind, api_error, api_url, send, transport_error,
    upload_request, validate_path,
};

const BUCKET: &str = "mapas-guia";

/// O maior arquivo, em bytes: 3 MB.
pub const GUIDE_BYTES_MAX: usize = 3_145_728;

/// O `statusCode` do arquivo que já está lá.
const DUPLICATE: &str = "409";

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
            "guias_demais" => "Esta mesa já tem 20 imagens de fundo, que é o máximo.",
            "mesa_cheia" => {
                "As imagens de fundo desta mesa já ocupam todo o espaço dela, de 40 MB."
            }
            "conta_cheia" => "As suas imagens de fundo já ocupam todo o seu espaço, de 100 MB.",
            // a função que o PostgREST não conhece
            _ if code.as_deref() == Some("PGRST202") => return Self::not_yet(),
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
}

/// O que o editor pede à sessão para a imagem de fundo.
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
}
