//! O pedido e a resposta como dados, e o envio atrás de um trait.
//!
//! O crate monta o [`Request`] e interpreta o [`Response`]; quem envia é um
//! [`Transport`]: o `fetch` do navegador no WebAssembly, o `reqwest` no
//! nativo, ou respostas gravadas nos testes.

use std::fmt;
use std::future::{Future, poll_fn};
use std::pin::pin;
use std::task::Poll;

use crate::Error;

/// O método HTTP.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Method {
    Get,
    Head,
    Post,
    Patch,
    Put,
    Delete,
}

impl Method {
    pub fn as_str(self) -> &'static str {
        match self {
            Method::Get => "GET",
            Method::Head => "HEAD",
            Method::Post => "POST",
            Method::Patch => "PATCH",
            Method::Put => "PUT",
            Method::Delete => "DELETE",
        }
    }
}

/// Um pedido pronto: o endereço inteiro (com a consulta), os cabeçalhos e o
/// corpo. O `Debug` não mostra os cabeçalhos `apikey` e `Authorization`.
#[derive(Clone, PartialEq, Eq)]
pub struct Request {
    pub method: Method,
    pub url: String,
    pub headers: Vec<(String, String)>,
    pub body: Option<String>,
    /// O corpo em bytes (o envio de um arquivo, `multipart/form-data`). Quando
    /// existe, vale no lugar de `body`.
    pub bytes: Option<Vec<u8>>,
}

impl Request {
    /// O valor de um cabeçalho (o nome sem diferença de caixa).
    pub fn header(&self, name: &str) -> Option<&str> {
        find_header(&self.headers, name)
    }
}

impl fmt::Debug for Request {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let headers: Vec<(&str, &str)> = self
            .headers
            .iter()
            .map(|(k, v)| {
                let secret =
                    k.eq_ignore_ascii_case("apikey") || k.eq_ignore_ascii_case("authorization");
                (k.as_str(), if secret { "<oculta>" } else { v.as_str() })
            })
            .collect();
        f.debug_struct("Request")
            .field("method", &self.method)
            .field("url", &self.url)
            .field("headers", &headers)
            // o corpo pode levar um token (a renovação) ou a ficha inteira: só o tamanho
            .field(
                "body",
                &self.body.as_ref().map(|b| format!("<{} bytes>", b.len())),
            )
            .field(
                "bytes",
                &self.bytes.as_ref().map(|b| format!("<{} bytes>", b.len())),
            )
            .finish()
    }
}

/// A resposta: a situação, os cabeçalhos (nomes em minúsculas) e o corpo.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Response {
    pub status: u16,
    pub headers: Vec<(String, String)>,
    pub body: String,
}

impl Response {
    /// O valor de um cabeçalho (o nome sem diferença de caixa).
    pub fn header(&self, name: &str) -> Option<&str> {
        find_header(&self.headers, name)
    }

    /// A situação é de sucesso (2xx)?
    pub fn ok(&self) -> bool {
        (200..300).contains(&self.status)
    }
}

fn find_header<'a>(headers: &'a [(String, String)], name: &str) -> Option<&'a str> {
    headers
        .iter()
        .find(|(k, _)| k.eq_ignore_ascii_case(name))
        .map(|(_, v)| v.as_str())
}

/// A vez de quem pediu [`Transport::lock`]: solta ao sair de cena.
#[derive(Default)]
pub struct Lock(Option<Box<dyn FnOnce()>>);

impl Lock {
    /// A vez que se solta com `release`.
    pub fn new(release: impl FnOnce() + 'static) -> Self {
        Lock(Some(Box::new(release)))
    }
}

impl Drop for Lock {
    fn drop(&mut self) {
        if let Some(release) = self.0.take() {
            release();
        }
    }
}

impl fmt::Debug for Lock {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Lock").finish_non_exhaustive()
    }
}

/// Quem envia o pedido e devolve a resposta.
pub trait Transport {
    fn send(&self, request: Request) -> impl Future<Output = Result<Response, Error>>;

    /// Como [`Transport::send`], com a situação e o corpo em bytes: o arquivo que não é texto. O padrão dá os bytes do texto, e
    /// serve ao teste que só grava respostas; os transportes de verdade não passam pelo texto.
    fn send_for_bytes(
        &self,
        request: Request,
    ) -> impl Future<Output = Result<(u16, Vec<u8>), Error>> {
        async {
            let r = self.send(request).await?;
            Ok((r.status, r.body.into_bytes()))
        }
    }

    /// Espera `ms` milissegundos: a pausa entre as repetições de uma leitura. Os transportes de verdade
    /// (`FetchTransport` e `ReqwestTransport`) esperam de fato; o padrão não espera, para o teste de quem
    /// só grava respostas não ficar parado 7 s (um teste da repetição troca esta função por uma que anota).
    fn sleep(&self, ms: f64) -> impl Future<Output = ()> {
        let _ = ms;
        async {}
    }

    /// Espera a vez em `name`, uma por vez entre as abas do site. Abandonar a espera desiste da vez. O padrão, e o
    /// navegador sem `navigator.locks`, não esperam ninguém.
    fn lock(&self, name: &str) -> impl Future<Output = Lock> {
        let _ = name;
        async { Lock::default() }
    }
}

/// O que `work` dá, ou nada se `alarm` acabar antes. O que passou do prazo é abandonado: só para pedidos que se podem
/// repetir ou perder.
pub async fn within<F: Future>(work: F, alarm: impl Future<Output = ()>) -> Option<F::Output> {
    let mut work = pin!(work);
    let mut alarm = pin!(alarm);
    poll_fn(|cx| match work.as_mut().poll(cx) {
        Poll::Ready(v) => Poll::Ready(Some(v)),
        Poll::Pending => alarm.as_mut().poll(cx).map(|()| None),
    })
    .await
}

/// A codificação de um valor da consulta, como o `URLSearchParams` do
/// navegador: letras, dígitos e `*-._` ficam, o espaço vira `+`, o resto vira
/// `%XX` dos bytes em UTF-8.
pub(crate) fn form_encode(s: &str) -> String {
    use std::fmt::Write as _;
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'*' | b'-' | b'.' | b'_' => {
                out.push(b as char);
            }
            b' ' => out.push('+'),
            _ => {
                let _ = write!(out, "%{b:02X}");
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encodes_like_url_search_params() {
        assert_eq!(form_encode("in.(a,b)"), "in.%28a%2Cb%29");
        assert_eq!(form_encode("eq.Ana Lú"), "eq.Ana+L%C3%BA");
        assert_eq!(form_encode("id,nome"), "id%2Cnome");
    }

    #[test]
    fn debug_hides_the_auth_headers() {
        let r = Request {
            method: Method::Get,
            url: "https://exemplo.invalid/rest/v1/mesas".into(),
            headers: vec![
                ("apikey".into(), "chave-de-teste".into()),
                ("Authorization".into(), "Bearer token-de-teste".into()),
                ("Accept".into(), "application/json".into()),
            ],
            body: None,
            bytes: None,
        };
        let shown = format!("{r:?}");
        assert!(
            !shown.contains("chave-de-teste") && !shown.contains("token-de-teste"),
            "{shown}"
        );
        assert!(shown.contains("application/json"));
        assert_eq!(r.header("authorization"), Some("Bearer token-de-teste"));
    }
}
