//! O endereço do projeto do Supabase como as páginas do combate o usam: o PostgREST, a função `mesa-intencao` e o
//! WebSocket do Realtime. Tudo são dados: quem envia é o `Transport` do cliente do Supabase.

use std::fmt;

use centelha_supabase::{Method, Request};
use serde_json::Value;

/// O endereço do projeto (sem a barra do fim) e a chave publicável, que chegam dos `<meta>` da página.
#[derive(Clone, PartialEq, Eq)]
pub struct Endpoint {
    url: String,
    anon: String,
}

impl Endpoint {
    #[must_use]
    pub fn new(url: &str, anon: &str) -> Self {
        Self {
            url: url.trim().trim_end_matches('/').to_owned(),
            anon: anon.trim().to_owned(),
        }
    }

    #[must_use]
    pub fn url(&self) -> &str {
        &self.url
    }

    /// O endereço do canal de tempo real (o WebSocket do projeto), com a chave na consulta como o `supabase-js`.
    #[must_use]
    pub fn socket_url(&self) -> String {
        let rest = self
            .url
            .split_once("://")
            .map_or(self.url.as_str(), |(_, r)| r);
        let scheme = if self.url.starts_with("https://") {
            "wss"
        } else {
            "ws"
        };
        format!(
            "{scheme}://{rest}/realtime/v1/websocket?apikey={}&vsn=1.0.0",
            percent(&self.anon)
        )
    }

    /// Os cabeçalhos de um pedido, com o tipo do corpo se ele tem um.
    #[must_use]
    pub fn headers(&self, token: &str, body: Option<&str>) -> Vec<(String, String)> {
        let mut h = Vec::new();
        if let Some(kind) = body {
            h.push(("Content-Type".to_owned(), format!("{kind};charset=UTF-8")));
        }
        h.push(("Authorization".to_owned(), format!("Bearer {token}")));
        h.push(("apikey".to_owned(), self.anon.clone()));
        h.push(("Accept".to_owned(), "application/json".to_owned()));
        h
    }
}

// À mão: o derive mostraria a chave publicável num log.
impl fmt::Debug for Endpoint {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Endpoint")
            .field("url", &self.url)
            .field("anon", &"<oculta>")
            .finish()
    }
}

/// O texto na consulta de um endereço: só as letras, os números e `-._~` passam como estão.
fn percent(t: &str) -> String {
    let mut out = String::with_capacity(t.len());
    for b in t.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_' | b'~') {
            out.push(char::from(b));
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// O tipo do corpo JSON.
pub const JSON: Option<&str> = Some("application/json");

/// A chamada de uma função do banco pelo PostgREST.
#[must_use]
pub fn rpc(ep: &Endpoint, token: &str, name: &str, args: &Value) -> Request {
    Request {
        method: Method::Post,
        url: format!("{}/rest/v1/rpc/{name}", ep.url),
        headers: ep.headers(token, JSON),
        body: Some(args.to_string()),
        bytes: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ep() -> Endpoint {
        Endpoint::new(" https://abc.supabase.co/ ", "chave-publica")
    }

    #[test]
    fn the_socket_address_is_secure_for_https_and_plain_for_the_local_server() {
        assert_eq!(
            ep().socket_url(),
            "wss://abc.supabase.co/realtime/v1/websocket?apikey=chave-publica&vsn=1.0.0"
        );
        let local = Endpoint::new("http://127.0.0.1:8123", "a b/c");
        assert_eq!(
            local.socket_url(),
            "ws://127.0.0.1:8123/realtime/v1/websocket?apikey=a%20b%2Fc&vsn=1.0.0"
        );
        assert!(!format!("{:?}", ep()).contains("chave-publica"));
    }
}
