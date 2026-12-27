//! A sessão do Supabase, como o site atual a guarda e a renova (`supabase-js`
//! 2.112, `auth-js`, o fluxo implícito).
//!
//! O site atual guarda a sessão no `localStorage`, na chave `sb-<projeto>-auth-token`
//! (a primeira parte do endereço do projeto: [`storage_key`]), como o texto JSON
//! do objeto `{ access_token, token_type, expires_in, expires_at, refresh_token,
//! user }`. O site novo na mesma origem **lê a mesma chave e escreve do mesmo
//! jeito** (R26): quem entrou num dos dois sites já está no outro. Este módulo
//! faz o que o `auth-js` faz com ela:
//!
//! - **ler** ([`parse_stored`]): o texto vira uma sessão se for um objeto com
//!   `access_token`, `refresh_token` e `expires_at`; vazio, JSON quebrado ou
//!   `null` é "sem sessão" e **não se mexe**; qualquer outra coisa é inválida e
//!   **se apaga**;
//! - **conferir a validade**: a sessão vale até 90 segundos antes do `expires_at`
//!   (`EXPIRY_MARGIN_MS`); dentro dessa margem, renova;
//! - **renovar** (`POST /auth/v1/token?grant_type=refresh_token` com o
//!   `refresh_token`): a sessão nova é o corpo da resposta, na ordem do servidor,
//!   com `expires_at` acrescentado se faltar, guardada como texto JSON;
//! - **recusa**: se a renovação é recusada e o token de acesso já venceu, a
//!   sessão é apagada e **não há sessão** (R22: nunca um acesso parcial); se o
//!   token ainda vale, a sessão fica e segue valendo até vencer; se a rede ou
//!   o servidor falham, a sessão fica no armazenamento (a próxima vez tenta de
//!   novo) e, vencida, **não há sessão** agora. Depois de uma falha, o mesmo
//!   token de renovação não é tentado de novo por 60 segundos;
//! - **o retorno pela URL** (`#access_token=...` no fluxo implícito): confere o
//!   usuário (`GET /auth/v1/user`), guarda a sessão e pede para limpar a `#`;
//! - **sair** (`POST /auth/v1/logout?scope=global`): apaga a sessão aconteça o
//!   que acontecer com o pedido.
//!
//! Nenhum pedido sai sem IO do chamador: os pedidos são dados ([`Request`]), e o
//! envio é o [`Transport`] do [`Client`]. O armazenamento é o
//! [`SessionStorage`] que quem usa entrega (o `localStorage` no navegador, o
//! [`MemoryStorage`] nos testes). O relógio também chega de fora (`now_ms`).
//!
//! O que difere do `auth-js`, de propósito: **uma tentativa só** por renovação
//! (o `auth-js` repete por até 30 segundos quando a rede cai; quem chama decide
//! quando tentar de novo, e o cooldown de 60 segundos impede o laço), nenhum
//! `X-Client-Info`, nada de PKCE (o site usa o fluxo implícito), nenhuma
//! renovação por relógio (a renovação é por pedido: [`Auth::session`]), e a
//! sessão guardada sem o campo `user` não é completada com `GET /user`.
//!
//! **Uma renovação por vez** entre as abas e entre os pedidos da página
//! ([`Transport::lock`]): quem chega à vez relê a sessão guardada antes de pedir.
//! A renovação, com a espera pela vez, tem o prazo [`RENEW_MS`]; a que passa dele
//! se abandona sem o intervalo de 60 segundos, e a tentativa seguinte relê a
//! sessão guardada.

use std::cell::RefCell;
use std::collections::BTreeMap;

use serde_json::{Map, Value};

use crate::config::Session;
use crate::http::{Method, Request, Response, Transport, within};
use crate::write::js_json;
use crate::{Client, Config, Error};

mod link;
mod password;
mod signup;

pub use link::{
    AuthError, AuthErrorKind, LoginCodeProblem, LoginLinkProblem, classify_login_code_error,
    classify_login_link_error, code_is_plausible, login_code_message, login_link_message,
    login_link_sent_message, login_link_url_error, sign_in_with_otp_request, verify_otp_request,
};
pub use password::{
    PASSWORD_MIN_LENGTH, PasswordProblem, classify_password_error, password_sign_in_message,
    set_password_message, sign_in_with_password_request, update_password_request,
};
pub use signup::{
    SIGN_UP_REGISTERED_TEXT, SignUp, SignUpProblem, classify_sign_up_error, sign_up_message,
    sign_up_request, sign_up_sent_message,
};

/// A margem antes do vencimento em que a sessão já se renova (`EXPIRY_MARGIN_MS`).
pub const EXPIRY_MARGIN_MS: f64 = 90_000.0;
/// Quanto tempo o mesmo token de renovação, depois de falhar, não é tentado de novo.
pub const REFRESH_FAILURE_COOLDOWN_MS: i64 = 60_000;

/// O prazo da renovação, contando a espera pela vez, em milissegundos. O servidor aceita o mesmo token de renovação de novo
/// por 10 segundos (o "reuse interval" padrão do Supabase, em `docs/guides/auth/sessions`): a tentativa logo depois do prazo
/// ainda cai neles. Passados os 10, ele aceita o token cuja renovação ninguém usou, e devolve a sessão dela.
pub const RENEW_MS: f64 = 8_000.0;
const API_VERSION: &str = "2024-01-01";

// ------------------------------------------------------------ o armazenamento

/// Onde a sessão mora: o `localStorage` do navegador. Quem usa o crate o
/// implementa (a mesma chave e o mesmo texto que o `supabase-js`).
pub trait SessionStorage {
    fn get(&self, key: &str) -> Option<String>;
    fn set(&self, key: &str, value: &str);
    fn remove(&self, key: &str);
}

/// Um armazenamento em memória (testes e programas nativos).
#[derive(Default)]
pub struct MemoryStorage {
    items: RefCell<BTreeMap<String, String>>,
}

/// O `Debug` só conta as chaves: os valores guardados são os tokens.
impl std::fmt::Debug for MemoryStorage {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("MemoryStorage")
            .field("keys", &self.items.borrow().len())
            .finish()
    }
}

impl MemoryStorage {
    pub fn new() -> Self {
        Self::default()
    }

    /// Tudo o que está guardado, em ordem de chave.
    pub fn snapshot(&self) -> BTreeMap<String, String> {
        self.items.borrow().clone()
    }
}

impl SessionStorage for MemoryStorage {
    fn get(&self, key: &str) -> Option<String> {
        self.items.borrow().get(key).cloned()
    }
    fn set(&self, key: &str, value: &str) {
        self.items
            .borrow_mut()
            .insert(key.to_owned(), value.to_owned());
    }
    fn remove(&self, key: &str) {
        self.items.borrow_mut().remove(key);
    }
}

/// A chave do `localStorage` onde o `supabase-js` guarda a sessão:
/// `sb-<primeira parte do nome do servidor>-auth-token` (`https://abcd.supabase.co`
/// dá `sb-abcd-auth-token`).
pub fn storage_key(config: &Config) -> String {
    let url = config.url();
    let rest = url.split_once("://").map_or(url, |(_, r)| r);
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    let host = authority.rsplit_once('@').map_or(authority, |(_, h)| h);
    // sem a porta (o endereço IPv6 entre colchetes não tem o que tirar aqui)
    let host = if host.starts_with('[') {
        host
    } else {
        host.split_once(':').map_or(host, |(h, _)| h)
    };
    let first = host.to_lowercase();
    let first = first.split('.').next().unwrap_or("");
    format!("sb-{first}-auth-token")
}

// ------------------------------------------------------------ a sessão guardada

/// A sessão como o `supabase-js` a guarda: o objeto JSON inteiro, com as chaves
/// que ele escreveu (o que se guarda de volta é este mesmo objeto).
#[derive(Clone, PartialEq)]
pub struct StoredSession {
    raw: Map<String, Value>,
}

impl StoredSession {
    pub fn access_token(&self) -> Option<&str> {
        self.raw.get("access_token").and_then(Value::as_str)
    }

    pub fn refresh_token(&self) -> Option<&str> {
        self.raw.get("refresh_token").and_then(Value::as_str)
    }

    /// O instante em que o token de acesso vence, em segundos (como o JavaScript
    /// lê o campo: número, ou texto de número).
    pub fn expires_at(&self) -> Option<f64> {
        self.raw
            .get("expires_at")
            .map(js_number)
            .filter(|n| !n.is_nan())
    }

    /// O usuário que o servidor devolveu junto da sessão.
    pub fn user(&self) -> Option<&Value> {
        self.raw.get("user").filter(|u| !u.is_null())
    }

    pub fn user_id(&self) -> Option<&str> {
        self.user()?.get("id")?.as_str()
    }

    pub fn email(&self) -> Option<&str> {
        self.user()?.get("email")?.as_str()
    }

    /// A sessão para as leituras e escritas do crate (só o token de acesso).
    pub fn session(&self) -> Option<Session> {
        self.access_token().map(Session::new)
    }

    /// O objeto inteiro, como está guardado.
    pub fn as_value(&self) -> Value {
        Value::Object(self.raw.clone())
    }

    /// O texto que vai para o `localStorage` (`JSON.stringify`).
    pub fn to_storage_text(&self) -> String {
        js_json(&Value::Object(self.raw.clone()))
    }
}

impl std::fmt::Debug for StoredSession {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("StoredSession")
            .field("tokens", &"<ocultos>")
            .field("expires_at", &self.expires_at())
            .finish()
    }
}

/// O que o armazenamento tem na chave da sessão.
#[derive(Debug, Clone, PartialEq)]
pub enum Stored {
    /// Nada, texto vazio, JSON quebrado ou `null`: sem sessão, e não se mexe.
    Absent,
    /// Outra coisa que não uma sessão (faltam `access_token`, `refresh_token` ou
    /// `expires_at`, ou nem é um objeto): se apaga.
    Invalid,
    Valid(StoredSession),
}

/// Lê o texto guardado (`getItemAsync` e `_isValidSession` do `auth-js`).
pub fn parse_stored(text: Option<&str>) -> Stored {
    let Some(text) = text.filter(|t| !t.is_empty()) else {
        return Stored::Absent;
    };
    match serde_json::from_str::<Value>(text) {
        Err(_) | Ok(Value::Null) => Stored::Absent,
        Ok(Value::Object(m))
            if ["access_token", "refresh_token", "expires_at"]
                .iter()
                .all(|k| m.contains_key(*k)) =>
        {
            Stored::Valid(StoredSession { raw: m })
        }
        Ok(_) => Stored::Invalid,
    }
}

/// `Number(valor)` do JavaScript para os valores de um JSON.
pub(crate) fn js_number(v: &Value) -> f64 {
    match v {
        Value::Number(n) => n.as_f64().unwrap_or(f64::NAN),
        Value::Bool(b) => f64::from(u8::from(*b)),
        Value::Null => 0.0,
        Value::String(s) => string_to_number(s),
        Value::Array(a) if a.is_empty() => 0.0,
        _ => f64::NAN,
    }
}

fn string_to_number(s: &str) -> f64 {
    let t = s.trim_matches(|c: char| c.is_whitespace() || c == '\u{feff}');
    if t.is_empty() {
        return 0.0;
    }
    let (sign, body) = match t.as_bytes()[0] {
        b'-' => (-1.0, &t[1..]),
        b'+' => (1.0, &t[1..]),
        _ => (1.0, t),
    };
    if body == "Infinity" {
        return sign * f64::INFINITY;
    }
    let ok = !body.is_empty()
        && body
            .bytes()
            .all(|b| b.is_ascii_digit() || matches!(b, b'.' | b'e' | b'E' | b'+' | b'-'))
        && body
            .bytes()
            .next()
            .is_some_and(|b| b.is_ascii_digit() || b == b'.');
    if ok {
        body.parse::<f64>().map_or(f64::NAN, |x| sign * x)
    } else {
        f64::NAN
    }
}

pub(crate) fn js_truthy(v: &Value) -> bool {
    match v {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64().is_some_and(|x| x != 0.0 && !x.is_nan()),
        Value::String(s) => !s.is_empty(),
        _ => true,
    }
}

/// A sessão já passou da margem (`expires_at ? expires_at * 1000 - agora < 90 s : false`).
#[expect(
    clippy::cast_precision_loss,
    reason = "o instante em milissegundos fica muito abaixo de 2^53, como o Date.now() do JavaScript, que já é f64"
)]
pub fn has_expired(session: &StoredSession, now_ms: i64) -> bool {
    let Some(v) = session.raw.get("expires_at").filter(|v| js_truthy(v)) else {
        return false;
    };
    js_number(v) * 1000.0 - (now_ms as f64) < EXPIRY_MARGIN_MS
}

/// O token de acesso ainda vale agora (`expires_at && expires_at * 1000 > agora`).
#[expect(
    clippy::cast_precision_loss,
    reason = "o instante em milissegundos fica muito abaixo de 2^53, como o Date.now() do JavaScript, que já é f64"
)]
fn access_token_still_valid(session: &StoredSession, now_ms: i64) -> bool {
    session
        .raw
        .get("expires_at")
        .filter(|v| js_truthy(v))
        .is_some_and(|v| js_number(v) * 1000.0 > now_ms as f64)
}

// ------------------------------------------------------------ os pedidos

fn auth_headers(config: &Config, bearer: &str, with_body: bool) -> Vec<(String, String)> {
    let mut h = Vec::new();
    if with_body {
        h.push((
            "Content-Type".to_owned(),
            "application/json;charset=UTF-8".to_owned(),
        ));
    }
    h.push(("Authorization".to_owned(), format!("Bearer {bearer}")));
    h.push(("apikey".to_owned(), config.anon_key().to_owned()));
    h.push(("X-Supabase-Api-Version".to_owned(), API_VERSION.to_owned()));
    h
}

/// O pedido que renova a sessão pelo `refresh_token`.
pub fn refresh_request(config: &Config, refresh_token: &str) -> Request {
    let mut body = Map::new();
    body.insert(
        "refresh_token".into(),
        Value::String(refresh_token.to_owned()),
    );
    Request {
        method: Method::Post,
        url: format!("{}/auth/v1/token?grant_type=refresh_token", config.url()),
        headers: auth_headers(config, config.anon_key(), true),
        body: Some(js_json(&Value::Object(body))),
        bytes: None,
    }
}

/// O pedido que confere o usuário de um token de acesso (`GET /auth/v1/user`).
pub fn user_request(config: &Config, access_token: &str) -> Request {
    Request {
        method: Method::Get,
        url: format!("{}/auth/v1/user", config.url()),
        headers: auth_headers(config, access_token, false),
        body: None,
        bytes: None,
    }
}

/// O pedido que encerra a sessão em todos os aparelhos (`scope=global`).
pub fn sign_out_request(config: &Config, access_token: &str) -> Request {
    Request {
        method: Method::Post,
        url: format!("{}/auth/v1/logout?scope=global", config.url()),
        headers: auth_headers(config, access_token, true),
        body: None,
        bytes: None,
    }
}

// ------------------------------------------------------------ as respostas

/// Por que um pedido ao servidor de contas não deu certo.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Failure {
    /// A rede caiu, o servidor está fora (500 a 504, 520 a 530) ou a resposta
    /// boa não era JSON: vale tentar de novo mais tarde, e a sessão fica.
    Retryable,
    /// O servidor recusou (ou a resposta não tem sessão): a sessão acabou.
    Refused {
        status: u16,
        session_not_found: bool,
    },
}

const NETWORK_ERROR_CODES: [u16; 16] = [
    500, 501, 502, 503, 504, 520, 521, 522, 523, 524, 525, 526, 527, 528, 529, 530,
];

/// O `x-supabase-api-version` da resposta é uma data `AAAA-MM-DD` de `2024-01-01`
/// em diante? O `auth-js` (`parseResponseAPIVersion`) só aceita a data inteira
/// (`^2[0-9]{3}-(0[1-9]|1[0-2])-(0[1-9]|1[0-9]|2[0-9]|3[0-1])$`) e descarta o
/// resto; os espaços das pontas o `fetch` já tirou do valor do cabeçalho.
pub(crate) fn api_version_from_2024(version: Option<&str>) -> bool {
    let Some(v) = version.map(|v| v.trim_matches(['\t', '\n', '\r', ' '])) else {
        return false;
    };
    let b = v.as_bytes();
    let digit = |i: usize| b.get(i).is_some_and(u8::is_ascii_digit);
    let valid = b.len() == 10
        && b[0] == b'2'
        && (1..4).all(digit)
        && b[4] == b'-'
        && matches!((b[5], b[6]), (b'0', b'1'..=b'9') | (b'1', b'0'..=b'2'))
        && b[7] == b'-'
        && matches!(
            (b[8], b[9]),
            (b'0', b'1'..=b'9') | (b'1' | b'2', b'0'..=b'9') | (b'3', b'0' | b'1')
        );
    valid && v >= API_VERSION
}

/// `handleError` do `auth-js` sobre uma resposta que não é 2xx.
fn failure_of(r: &Response) -> Failure {
    let json = serde_json::from_str::<Value>(&r.body).ok();
    if NETWORK_ERROR_CODES.contains(&r.status) {
        return Failure::Retryable;
    }
    let Some(data) = json else {
        return Failure::Refused {
            status: r.status,
            session_not_found: false,
        };
    };
    // o código do erro: `code` quando a versão da resposta é de 2024-01-01 em diante, senão `error_code`
    let new_api = api_version_from_2024(r.header("x-supabase-api-version"));
    let code = if new_api && data.get("code").is_some_and(Value::is_string) {
        data.get("code")
    } else {
        data.get("error_code").filter(|c| c.is_string())
    };
    Failure::Refused {
        status: r.status,
        session_not_found: code.and_then(Value::as_str) == Some("session_not_found"),
    }
}

/// A sessão que o servidor devolveu à renovação (`_sessionResponse`): o corpo,
/// na ordem do servidor, com `expires_at` se faltar.
fn session_from_token_response(
    result: Result<Response, Error>,
    now_ms: i64,
) -> Result<StoredSession, Failure> {
    let r = result.map_err(|_| Failure::Retryable)?;
    if !r.ok() {
        return Err(failure_of(&r));
    }
    let Ok(data) = serde_json::from_str::<Value>(&r.body) else {
        // 200 com um corpo que não é JSON: o auth-js o trata como falha de rede
        return Err(Failure::Retryable);
    };
    let Value::Object(mut map) = data else {
        return Err(Failure::Refused {
            status: r.status,
            session_not_found: false,
        });
    };
    let has = |k: &str| map.get(k).is_some_and(js_truthy);
    if !(has("access_token") && has("refresh_token") && has("expires_in")) {
        return Err(Failure::Refused {
            status: r.status,
            session_not_found: false,
        });
    }
    if !has("expires_at") {
        let Some(expires_in) = map.get("expires_in").and_then(Value::as_f64) else {
            return Err(Failure::Refused {
                status: r.status,
                session_not_found: false,
            });
        };
        #[expect(
            clippy::cast_precision_loss,
            reason = "o instante em milissegundos fica muito abaixo de 2^53, como o Date.now() do JavaScript, que já é f64"
        )]
        let at = js_round(now_ms as f64 / 1000.0) + expires_in;
        map.insert("expires_at".into(), number(at));
    }
    Ok(StoredSession { raw: map })
}

fn js_round(x: f64) -> f64 {
    (x + 0.5).floor()
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "só chega ao `as i64` o inteiro com módulo abaixo de 2^53: a conversão é exata"
)]
fn number(x: f64) -> Value {
    if x.fract() == 0.0 && x.abs() < 9_007_199_254_740_992.0 {
        Value::from(x as i64)
    } else {
        serde_json::Number::from_f64(x).map_or(Value::Null, Value::Number)
    }
}

// ------------------------------------------------------------ o retorno pela URL

fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            b'+' => out.push(b' '),
            b'%' if i + 2 < b.len()
                && b[i + 1].is_ascii_hexdigit()
                && b[i + 2].is_ascii_hexdigit() =>
            {
                let hex = std::str::from_utf8(&b[i + 1..i + 3]).unwrap_or("00");
                out.push(u8::from_str_radix(hex, 16).unwrap_or(b'?'));
                i += 2;
            }
            c => out.push(c),
        }
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn form_params(s: &str, into: &mut BTreeMap<String, String>) {
    for pair in s.split('&').filter(|p| !p.is_empty()) {
        let (k, v) = pair.split_once('=').unwrap_or((pair, ""));
        into.insert(percent_decode(k), percent_decode(v));
    }
}

/// Os parâmetros da URL como o `auth-js` os lê: os da `#` primeiro, e os da
/// consulta (`?`) por cima (`parseParametersFromURL`).
pub fn parse_url_params(href: &str) -> BTreeMap<String, String> {
    let (before, fragment) = href.split_once('#').map_or((href, ""), |(a, b)| (a, b));
    let query = before.split_once('?').map_or("", |(_, q)| q);
    let mut params = BTreeMap::new();
    form_params(fragment, &mut params);
    form_params(query, &mut params);
    params
}

/// O que a abertura da página com a URL deu.
#[derive(Debug, Clone, PartialEq)]
pub enum UrlOutcome {
    /// A URL não é um retorno do fluxo implícito: nada a fazer com ela.
    NotACallback,
    /// A sessão veio na URL, foi conferida e guardada. `clear_hash`: a página deve
    /// limpar a `#` (para o token não ficar no endereço). `redirect_type` é o
    /// `type` da URL (`recovery` no retorno do e-mail de redefinir a senha).
    Signed {
        session: StoredSession,
        redirect_type: Option<String>,
        clear_hash: bool,
    },
    /// A URL trouxe um erro, não trouxe a sessão inteira, ou o servidor não
    /// confirmou o usuário. A sessão que já estava guardada **fica**.
    Failed(String),
}

// ------------------------------------------------------------ quem manda na sessão

/// Por que não há sessão agora (R22: nenhum acesso parcial).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NoSession {
    /// Não há nada guardado.
    Absent,
    /// O que estava guardado não era uma sessão (e foi apagado).
    Invalid,
    /// A renovação foi recusada e o token de acesso já tinha vencido (a sessão foi apagada).
    Refused,
    /// A rede ou o servidor falharam e o token de acesso já tinha vencido (a
    /// sessão ficou guardada, para tentar de novo).
    Unreachable,
    /// A sessão guardada mudou durante a renovação (outra aba), e a renovada foi descartada; ou, enquanto se esperava a vez, outra
    /// conta entrou. A guardada fica.
    Discarded,
}

/// Por que sair não deu certo por inteiro. A sessão guardada **já foi apagada**
/// (menos quando a renovação que sair pede falhou antes: o motivo vem em `Session`).
#[derive(Debug, Clone, PartialEq)]
pub enum SignOutError {
    /// Não deu para obter a sessão (a renovação antes de sair foi recusada, ou a rede caiu).
    Session(NoSession),
    /// O servidor não confirmou o fim da sessão (a daqui foi apagada de qualquer jeito).
    Request(Error),
}

struct Cooldown {
    refresh_token: String,
    until_ms: i64,
    retryable: bool,
    /// O pedido nem chegou ao servidor.
    offline: bool,
}

/// Quem lê, renova, guarda e apaga a sessão, contra um [`SessionStorage`].
pub struct Auth<S> {
    storage: S,
    cooldown: RefCell<Option<Cooldown>>,
}

// À mão: o derive mostraria o token de renovação guardado no intervalo de espera.
impl<S> std::fmt::Debug for Auth<S> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Auth").finish_non_exhaustive()
    }
}

impl<S: SessionStorage> Auth<S> {
    pub fn new(storage: S) -> Self {
        Auth {
            storage,
            cooldown: RefCell::new(None),
        }
    }

    pub fn storage(&self) -> &S {
        &self.storage
    }

    fn read(&self, key: &str) -> Stored {
        parse_stored(self.storage.get(key).as_deref())
    }

    /// `_removeSession`: a sessão e o que anda com ela.
    fn remove(&self, key: &str) {
        *self.cooldown.borrow_mut() = None;
        self.storage.remove(key);
        self.storage.remove(&format!("{key}-code-verifier"));
        self.storage.remove(&format!("{key}-user"));
    }

    /// A rede voltou: a renovação que falhou por não chegar ao servidor pode ser tentada já. A que o servidor recusou, ou a que
    /// ele não atendeu, espera os 60 segundos dela.
    pub fn network_back(&self) {
        let mut cooldown = self.cooldown.borrow_mut();
        if cooldown.as_ref().is_some_and(|c| c.offline) {
            *cooldown = None;
        }
    }

    /// A sessão de agora (`getSession` do `auth-js`): a guardada, renovada se
    /// estiver a menos de 90 segundos de vencer. Sem sessão, o motivo.
    pub async fn session<T: Transport>(
        &self,
        client: &Client<T>,
        now_ms: i64,
    ) -> Result<StoredSession, NoSession> {
        let key = storage_key(client.config());
        let current = self.current(&key)?;
        if !has_expired(&current, now_ms) {
            return Ok(current);
        }
        let user = current.user_id().map(str::to_owned);
        let turn = async {
            let _lock = client.transport().lock(&format!("lock:{key}")).await;
            // quem estava com a vez pode ter renovado
            let current = self.current(&key)?;
            // ou outra conta entrou: a sessão dela não é a de quem pediu
            if current.user_id() != user.as_deref() {
                return Err(NoSession::Discarded);
            }
            if !has_expired(&current, now_ms) {
                return Ok(current);
            }
            let Some(refresh_token) = current.refresh_token().map(str::to_owned) else {
                return Err(NoSession::Refused);
            };
            self.refresh(client, &key, &refresh_token, now_ms)
                .await
                .or_else(|why| self.while_it_lasts(&key, current, now_ms, why))
        };
        #[expect(
            clippy::cast_possible_truncation,
            reason = "um prazo de segundos, sem fração de milissegundo"
        )]
        let late = now_ms + RENEW_MS as i64;
        within(turn, client.transport().sleep(RENEW_MS))
            .await
            .unwrap_or_else(|| self.while_it_lasts(&key, current, late, NoSession::Unreachable))
    }

    /// A sessão guardada agora; a que não é uma sessão se apaga.
    fn current(&self, key: &str) -> Result<StoredSession, NoSession> {
        match self.read(key) {
            Stored::Absent => Err(NoSession::Absent),
            Stored::Invalid => {
                self.remove(key);
                Err(NoSession::Invalid)
            }
            Stored::Valid(s) => Ok(s),
        }
    }

    /// Sem a renovação, a sessão `current` segue valendo enquanto o token de acesso vale e ela continua guardada.
    fn while_it_lasts(
        &self,
        key: &str,
        current: StoredSession,
        now_ms: i64,
        why: NoSession,
    ) -> Result<StoredSession, NoSession> {
        let still_stored = matches!(self.read(key), Stored::Valid(s) if s.refresh_token() == current.refresh_token());
        if access_token_still_valid(&current, now_ms) && still_stored {
            Ok(current)
        } else {
            Err(why)
        }
    }

    /// `_callRefreshToken`.
    async fn refresh<T: Transport>(
        &self,
        client: &Client<T>,
        key: &str,
        refresh_token: &str,
        now_ms: i64,
    ) -> Result<StoredSession, NoSession> {
        // o mesmo token que acabou de falhar não é tentado de novo por 60 segundos
        if let Some(c) = self.cooldown.borrow().as_ref()
            && c.refresh_token == refresh_token
            && now_ms < c.until_ms
        {
            return Err(if c.retryable {
                NoSession::Unreachable
            } else {
                NoSession::Refused
            });
        }
        let at_start = self.read(key);
        let result = client
            .transport()
            .send(refresh_request(client.config(), refresh_token))
            .await;
        let offline = result.is_err();
        match session_from_token_response(result, now_ms) {
            Ok(renewed) => {
                // outra aba mexeu na sessão enquanto isto: a renovada não se guarda
                let changed = match (&at_start, self.read(key)) {
                    (Stored::Valid(a), Stored::Valid(b)) => a.refresh_token() != b.refresh_token(),
                    (Stored::Valid(_), _) => true,
                    _ => false,
                };
                if changed {
                    return Err(NoSession::Discarded);
                }
                self.storage.set(key, &renewed.to_storage_text());
                *self.cooldown.borrow_mut() = None;
                Ok(renewed)
            }
            Err(failure) => {
                let retryable = failure == Failure::Retryable;
                // quem decide se a sessão acabou é a que está guardada **agora**
                // (o `storedNow` do `auth-js`): se outra chamada ou outra aba
                // gravou uma sessão nova enquanto este pedido ia e voltava, ela
                // vale, e não se apaga. Sem a trava (navegador sem ela), é isto
                // que impede a recusa mais lenta de apagar a sessão da mais rápida.
                if !retryable {
                    let valid_now = matches!(self.read(key), Stored::Valid(s) if access_token_still_valid(&s, now_ms));
                    if !valid_now {
                        self.remove(key);
                    }
                }
                *self.cooldown.borrow_mut() = Some(Cooldown {
                    refresh_token: refresh_token.to_owned(),
                    until_ms: now_ms + REFRESH_FAILURE_COOLDOWN_MS,
                    retryable,
                    offline,
                });
                Err(if retryable {
                    NoSession::Unreachable
                } else {
                    NoSession::Refused
                })
            }
        }
    }

    /// A página abriu com esta URL: se é o retorno do fluxo implícito, confere o
    /// usuário e guarda a sessão (`_initialize` do `auth-js`). Se não é, nada
    /// acontece e a sessão guardada vale ([`Auth::session`]).
    pub async fn accept_url<T: Transport>(
        &self,
        client: &Client<T>,
        href: &str,
        now_ms: i64,
    ) -> UrlOutcome {
        let params = parse_url_params(href);
        let get = |k: &str| params.get(k).filter(|v| !v.is_empty());
        let is_callback = ["access_token", "error", "error_description", "error_code"]
            .iter()
            .any(|k| get(k).is_some());
        if !is_callback {
            return UrlOutcome::NotACallback;
        }
        if get("error").is_some()
            || get("error_description").is_some()
            || get("error_code").is_some()
        {
            return UrlOutcome::Failed(
                get("error_description").cloned().unwrap_or_else(|| {
                    "Error in URL with unspecified error_description".to_owned()
                }),
            );
        }
        let (Some(access), Some(expires_in), Some(refresh), Some(token_type)) = (
            get("access_token"),
            get("expires_in"),
            get("refresh_token"),
            get("token_type"),
        ) else {
            return UrlOutcome::Failed("No session defined in URL".to_owned());
        };
        #[expect(
            clippy::cast_precision_loss,
            reason = "o instante em milissegundos fica muito abaixo de 2^53, como o Date.now() do JavaScript, que já é f64"
        )]
        let time_now = js_round(now_ms as f64 / 1000.0);
        let expires_in_n = parse_int(expires_in);
        let expires_at_n = get("expires_at").map_or(time_now + expires_in_n, |v| parse_int(v));
        // o usuário que o servidor confirma
        let result = client
            .transport()
            .send(user_request(client.config(), access))
            .await;
        let user = match result {
            Ok(r) if r.ok() => match serde_json::from_str::<Value>(&r.body) {
                // `data.user ?? data`: o corpo pode ser o próprio usuário
                Ok(Value::Object(m)) => match m.get("user").filter(|u| !u.is_null()).cloned() {
                    Some(u) => u,
                    None => Value::Object(m),
                },
                _ => return UrlOutcome::Failed("a resposta do usuário não é um objeto".to_owned()),
            },
            Ok(r) => {
                return UrlOutcome::Failed(format!(
                    "o servidor recusou o usuário (HTTP {})",
                    r.status
                ));
            }
            Err(e) => return UrlOutcome::Failed(e.to_string()),
        };
        let mut raw = Map::new();
        for k in ["provider_token", "provider_refresh_token"] {
            if let Some(v) = params.get(k) {
                raw.insert(k.to_owned(), Value::String(v.clone()));
            }
        }
        raw.insert("access_token".into(), Value::String(access.clone()));
        raw.insert("expires_in".into(), number_or_null(expires_in_n));
        raw.insert("expires_at".into(), number_or_null(expires_at_n));
        raw.insert("refresh_token".into(), Value::String(refresh.clone()));
        raw.insert("token_type".into(), Value::String(token_type.clone()));
        raw.insert("user".into(), user);
        let session = StoredSession { raw };
        let key = storage_key(client.config());
        self.storage.set(&key, &session.to_storage_text());
        UrlOutcome::Signed {
            session,
            redirect_type: params.get("type").cloned(),
            clear_hash: true,
        }
    }

    /// Sai (`signOut` do `auth-js`, `scope=global`): avisa o servidor e apaga a
    /// sessão daqui, aconteça o que acontecer com o aviso, menos a de outra conta que
    /// entrou enquanto isso. Sem sessão, só limpa.
    pub async fn sign_out<T: Transport>(
        &self,
        client: &Client<T>,
        now_ms: i64,
    ) -> Result<(), SignOutError> {
        let key = storage_key(client.config());
        let session = match self.session(client, now_ms).await {
            Ok(s) => s,
            Err(NoSession::Absent | NoSession::Invalid) => {
                self.remove(&key);
                return Ok(());
            }
            Err(why) => return Err(SignOutError::Session(why)),
        };
        let result = Self::notify_sign_out(client, &session).await;
        // outra conta pode ter entrado enquanto o aviso ia e voltava
        if !matches!(self.read(&key), Stored::Valid(s) if s.user_id() != session.user_id()) {
            self.remove(&key);
        }
        result
    }

    /// Usa o token da conta excluída e preserva a sessão que outra aba possa ter aberto.
    pub async fn sign_out_if_current<T: Transport>(&self, client: &Client<T>, user_id: &str) {
        let key = storage_key(client.config());
        if let Stored::Valid(session) = self.read(&key)
            && session.user_id() == Some(user_id)
        {
            let _ = Self::notify_sign_out(client, &session).await;
            if matches!(self.read(&key), Stored::Valid(s) if s.user_id() == Some(user_id)) {
                self.remove(&key);
            }
        }
    }

    async fn notify_sign_out<T: Transport>(
        client: &Client<T>,
        session: &StoredSession,
    ) -> Result<(), SignOutError> {
        let Some(access) = session.access_token() else {
            return Ok(());
        };
        let result = client
            .transport()
            .send(sign_out_request(client.config(), access))
            .await;
        match result {
            Ok(r) if r.ok() => Ok(()),
            Ok(r) => match failure_of(&r) {
                // 404, 401 e 403 (usuário que não existe mais, token vencido) e a sessão que o servidor já não tem
                Failure::Refused {
                    status,
                    session_not_found,
                } if matches!(status, 401 | 403 | 404) || session_not_found => Ok(()),
                _ => Err(SignOutError::Request(Error::from_response(
                    r.status, &r.body,
                ))),
            },
            Err(e) => Err(SignOutError::Request(e)),
        }
    }
}

fn number_or_null(x: f64) -> Value {
    if x.is_nan() { Value::Null } else { number(x) }
}

/// `parseInt(texto)` (base 10) do JavaScript.
fn parse_int(text: &str) -> f64 {
    let t = text.trim_start_matches(|c: char| c.is_whitespace() || c == '\u{feff}');
    let (neg, t) = match t.as_bytes().first() {
        Some(b'-') => (true, &t[1..]),
        Some(b'+') => (false, &t[1..]),
        _ => (false, t),
    };
    let digits: String = t.chars().take_while(char::is_ascii_digit).collect();
    if digits.is_empty() {
        return f64::NAN;
    }
    let v = digits.parse::<f64>().unwrap_or(f64::NAN);
    if neg { -v } else { v }
}
