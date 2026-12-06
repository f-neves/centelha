//! Os erros do cliente.

use std::fmt;

use serde::Deserialize;

use crate::transport::js_error_text;

/// O que pode dar errado numa leitura.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    /// O pedido não chegou ou a resposta não voltou (rede, navegador). `name` e
    /// `message` são o nome e a mensagem do erro do JavaScript, separados, porque
    /// as bibliotecas do site escrevem de jeitos diferentes: o `postgrest-js` põe
    /// `nome: mensagem` (`TypeError: Failed to fetch`; é o [`js_error_text`]), e o
    /// Storage e a sessão põem só a mensagem (`Failed to fetch`). Um erro que não
    /// vem do JavaScript (o do nativo) leva o texto inteiro em `message` e `name` vazio.
    Transport { name: String, message: String },
    /// O servidor respondeu com erro. `code` e `message` vêm do corpo do
    /// PostgREST quando ele é o JSON de erro (`PGRST116`, `42501`...); senão
    /// `code` é `None` e `message` é o corpo.
    Http {
        status: u16,
        code: Option<String>,
        message: String,
    },
    /// A resposta veio, mas não no formato esperado.
    Decode(String),
}

impl Error {
    /// Um erro de rede que não vem de um erro do JavaScript: o texto inteiro é a
    /// mensagem, e o nome fica vazio.
    pub fn transport(message: impl Into<String>) -> Error {
        Error::Transport {
            name: String::new(),
            message: message.into(),
        }
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Transport { name, message } => {
                write!(f, "falha no envio: {}", js_error_text(name, message))
            }
            Error::Http {
                status,
                code: Some(c),
                message,
            } => write!(f, "HTTP {status} ({c}): {message}"),
            Error::Http {
                status,
                code: None,
                message,
            } => write!(f, "HTTP {status}: {message}"),
            Error::Decode(m) => write!(f, "resposta fora do formato: {m}"),
        }
    }
}

impl std::error::Error for Error {}

/// O corpo de erro do PostgREST.
#[derive(Deserialize)]
struct PostgrestError {
    code: Option<String>,
    message: Option<String>,
}

impl Error {
    /// O erro de uma resposta com situação de falha.
    pub(crate) fn from_response(status: u16, body: &str) -> Error {
        match serde_json::from_str::<PostgrestError>(body) {
            Ok(e) => Error::Http {
                status,
                code: e.code,
                message: e.message.unwrap_or_default(),
            },
            Err(_) => Error::Http {
                status,
                code: None,
                message: body.to_owned(),
            },
        }
    }
}
