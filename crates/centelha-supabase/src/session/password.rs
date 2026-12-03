//! Entrar com senha, cadastrar, pedir o e-mail de redefinição e trocar a senha:
//! o que o `lib/auth.ts` e o `redefinir-senha.astro` do site atual fazem pelo
//! `auth-js` 2.112.3. A sessão que nasce daqui é a mesma que [`Auth`] lê, renova
//! e apaga, no mesmo texto e na mesma chave do `supabase-js` (R26).
//!
//! Nada aqui fala com a rede por conta própria: cada chamada monta o pedido,
//! manda pelo [`Transport`] do [`Client`] e guarda a sessão no
//! [`SessionStorage`], como o `auth-js` guarda no `localStorage`.
//!
//! O que difere do `auth-js`, de propósito:
//! - o texto da mensagem de um corpo que não é JSON (o `SyntaxError` do V8) é
//!   outro (o tipo e o `status` são os mesmos);
//! - um corpo `null` na resposta o `auth-js` lança como `TypeError`; aqui vira
//!   um erro do tipo [`AuthErrorKind::Unknown`];
//! - trocar a senha com a sessão vencida e recusada devolve só o motivo
//!   ([`NoSession`]), sem a mensagem do servidor.

use std::fmt;

use serde_json::{Map, Value, json};

use super::{
    Auth, NETWORK_ERROR_CODES, NoSession, SessionStorage, StoredSession, auth_headers, js_round,
    js_truthy, number, storage_key,
};
use crate::Client;
use crate::config::Config;
use crate::error::Error;
use crate::http::{Method, Request, Response, Transport, form_encode};
use crate::write::js_json;

// ------------------------------------------------------------ os erros

/// O `name` do erro do `auth-js`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AuthErrorKind {
    /// `AuthApiError`: o servidor recusou, com o código do erro quando ele traz.
    Api,
    /// `AuthRetryableFetchError`: a rede caiu, o servidor está fora (500 a 504,
    /// 520 a 530) ou a resposta boa não era JSON.
    RetryableFetch,
    /// `AuthUnknownError`: recusa cujo corpo não era JSON, ou um corpo `null`.
    Unknown,
    /// `AuthWeakPasswordError`: a senha não passou na regra do projeto.
    WeakPassword,
    /// `AuthSessionMissingError`: não há sessão guardada.
    SessionMissing,
    /// `AuthInvalidTokenResponseError`: o servidor respondeu 200 sem sessão ou sem usuário.
    InvalidTokenResponse,
}

impl AuthErrorKind {
    /// O nome que o `auth-js` dá à classe.
    pub fn name(self) -> &'static str {
        match self {
            AuthErrorKind::Api => "AuthApiError",
            AuthErrorKind::RetryableFetch => "AuthRetryableFetchError",
            AuthErrorKind::Unknown => "AuthUnknownError",
            AuthErrorKind::WeakPassword => "AuthWeakPasswordError",
            AuthErrorKind::SessionMissing => "AuthSessionMissingError",
            AuthErrorKind::InvalidTokenResponse => "AuthInvalidTokenResponseError",
        }
    }
}

/// O erro do servidor de contas, com os mesmos campos do erro do `auth-js`.
/// `message` é o texto que o `traduzErro` do site recebe (em inglês, do GoTrue):
/// [`translate_error`] o põe em português.
#[derive(Debug, Clone, PartialEq)]
pub struct AuthError {
    pub kind: AuthErrorKind,
    pub message: String,
    /// A situação HTTP (0 quando a rede caiu); `None` no `Unknown`.
    pub status: Option<u16>,
    /// O código do erro (`invalid_credentials`, `weak_password`...), quando há.
    pub code: Option<String>,
    /// Só no `WeakPassword`: o que o servidor listou (em geral, uma lista de textos).
    pub reasons: Option<Box<Value>>,
}

impl AuthError {
    fn new(kind: AuthErrorKind, message: impl Into<String>, status: Option<u16>) -> Self {
        AuthError {
            kind,
            message: message.into(),
            status,
            code: None,
            reasons: None,
        }
    }

    fn session_missing() -> Self {
        AuthError::new(
            AuthErrorKind::SessionMissing,
            "Auth session missing!",
            Some(400),
        )
    }

    fn invalid_token_response() -> Self {
        AuthError::new(
            AuthErrorKind::InvalidTokenResponse,
            "Auth session or user missing",
            Some(500),
        )
    }
}

impl fmt::Display for AuthError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.kind.name(), self.message)
    }
}

impl std::error::Error for AuthError {}

/// Por que trocar a senha não deu certo.
#[derive(Debug, Clone, PartialEq)]
pub enum UpdateUserError {
    /// O servidor recusou, a rede caiu, ou não há sessão guardada
    /// ([`AuthErrorKind::SessionMissing`]).
    Auth(AuthError),
    /// A sessão guardada vencida não pôde ser renovada (o motivo, sem a
    /// mensagem do servidor); nenhum pedido de troca saiu.
    Session(NoSession),
}

// ------------------------------------------------------------ as respostas

/// `_getErrorMessage` do `auth-js`.
fn error_message(data: &Value) -> String {
    if let Value::Object(m) = data {
        for k in ["msg", "message", "error_description", "error"] {
            if let Some(Value::String(s)) = m.get(k) {
                return s.clone();
            }
        }
    }
    js_json(data)
}

/// O `x-supabase-api-version` da resposta vale de `2024-01-01` em diante
/// (`parseResponseAPIVersion`: só a data `AAAA-MM-DD` inteira vale).
pub(super) fn api_version_from_2024(version: Option<&str>) -> bool {
    let Some(v) = version else {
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
    valid && v >= "2024-01-01"
}

/// `handleError` do `auth-js` sobre uma resposta que não é 2xx.
fn auth_error_of(r: &Response) -> AuthError {
    let network = NETWORK_ERROR_CODES.contains(&r.status);
    let Ok(data) = serde_json::from_str::<Value>(&r.body) else {
        return if network {
            AuthError::new(
                AuthErrorKind::RetryableFetch,
                format!("HTTP {}", r.status),
                Some(r.status),
            )
        } else {
            AuthError::new(
                AuthErrorKind::Unknown,
                format!("resposta de erro que não é JSON (HTTP {})", r.status),
                None,
            )
        };
    };
    if network {
        return AuthError::new(
            AuthErrorKind::RetryableFetch,
            error_message(&data),
            Some(r.status),
        );
    }
    let string_of = |k: &str| data.get(k).and_then(Value::as_str);
    let error_code = if api_version_from_2024(r.header("x-supabase-api-version"))
        && string_of("code").is_some()
    {
        string_of("code")
    } else {
        string_of("error_code")
    };
    let message = error_message(&data);
    match error_code {
        None | Some("") => {
            // senha fraca de antes de existir código de erro
            let weak = data.get("weak_password").filter(|w| w.is_object());
            let reasons = weak
                .and_then(|w| w.get("reasons"))
                .and_then(Value::as_array);
            if let Some(list) = reasons
                && !list.is_empty()
                && list.iter().all(Value::is_string)
            {
                return AuthError {
                    kind: AuthErrorKind::WeakPassword,
                    message,
                    status: Some(r.status),
                    code: Some("weak_password".into()),
                    reasons: Some(Box::new(Value::Array(list.clone()))),
                };
            }
        }
        Some("weak_password") => {
            let reasons = data
                .get("weak_password")
                .and_then(|w| w.get("reasons"))
                .filter(|v| js_truthy(v))
                .cloned()
                .unwrap_or_else(|| json!([]));
            return AuthError {
                kind: AuthErrorKind::WeakPassword,
                message,
                status: Some(r.status),
                code: Some("weak_password".into()),
                reasons: Some(Box::new(reasons)),
            };
        }
        Some("session_not_found") => return AuthError::session_missing(),
        Some(_) => {}
    }
    AuthError {
        kind: AuthErrorKind::Api,
        message,
        status: Some(r.status),
        code: error_code.map(str::to_owned),
        reasons: None,
    }
}

fn transport_error(e: &Error) -> AuthError {
    let message = match e {
        Error::Transport(m) => m.clone(),
        other => other.to_string(),
    };
    AuthError::new(AuthErrorKind::RetryableFetch, message, Some(0))
}

/// Manda o pedido e devolve o corpo JSON da resposta boa (`_request` + `result.json()`).
async fn exchange<T: Transport>(client: &Client<T>, request: Request) -> Result<Value, AuthError> {
    let r = client
        .transport()
        .send(request)
        .await
        .map_err(|e| transport_error(&e))?;
    if !r.ok() {
        return Err(auth_error_of(&r));
    }
    serde_json::from_str(&r.body).map_err(|_| {
        AuthError::new(
            AuthErrorKind::RetryableFetch,
            "a resposta não é JSON",
            Some(0),
        )
    })
}

// ------------------------------------------------------------ a sessão da resposta

/// `Number + valor` do JavaScript para o `expires_at` que falta
/// (`expiresAt(expires_in)`): a soma de números, ou a junção de textos.
fn expires_at_for(now_ms: i64, expires_in: &Value) -> Value {
    let now = js_round(now_ms as f64 / 1000.0);
    let now_text = format!("{}", now as i64);
    match expires_in {
        Value::Number(n) => number(now + n.as_f64().unwrap_or(f64::NAN)),
        Value::Bool(b) => number(now + f64::from(u8::from(*b))),
        other => Value::String(format!("{now_text}{}", js_to_string(other))),
    }
}

/// `String(valor)` do JavaScript para um valor de JSON.
fn js_to_string(v: &Value) -> String {
    match v {
        Value::Null => "null".into(),
        Value::Bool(b) => b.to_string(),
        Value::Number(_) => js_json(v),
        Value::String(s) => s.clone(),
        Value::Array(a) => a
            .iter()
            .map(|x| {
                if x.is_null() {
                    String::new()
                } else {
                    js_to_string(x)
                }
            })
            .collect::<Vec<_>>()
            .join(","),
        Value::Object(_) => "[object Object]".into(),
    }
}

/// A sessão da resposta (`hasSession` e `_sessionResponse`): o corpo inteiro,
/// na ordem do servidor, com o `expires_at` que falta posto no fim.
pub(super) fn session_of_data(map: &Map<String, Value>, now_ms: i64) -> Option<StoredSession> {
    let has = |k: &str| map.get(k).is_some_and(js_truthy);
    if !(has("access_token") && has("refresh_token") && has("expires_in")) {
        return None;
    }
    let mut raw = map.clone();
    if !has("expires_at") {
        let at = expires_at_for(now_ms, &map["expires_in"]);
        raw.insert("expires_at".into(), at);
    }
    Some(StoredSession { raw })
}

/// O que `_sessionResponse` tira de um corpo: a sessão (se o corpo a traz) e o usuário.
struct Parsed {
    session: Option<StoredSession>,
    user: Option<Value>,
}

fn parse_session_response(data: &Value, now_ms: i64) -> Result<Parsed, AuthError> {
    let Value::Object(map) = data else {
        if data.is_null() {
            // o `auth-js` lê `data.access_token` de `null` e lança um `TypeError`
            return Err(AuthError::new(
                AuthErrorKind::Unknown,
                "o corpo da resposta é null",
                None,
            ));
        }
        return Ok(Parsed {
            session: None,
            user: None,
        });
    };
    let user = match map.get("user").filter(|u| !u.is_null()) {
        Some(u) => Some(u.clone()),
        None if map.get("id").is_some_and(Value::is_string) => Some(data.clone()),
        None => None,
    };
    Ok(Parsed {
        session: session_of_data(map, now_ms),
        user,
    })
}

/// `_sessionResponsePassword`: o aviso de senha fraca que acompanha uma entrada bem-sucedida.
fn weak_password_notice(data: &Value) -> Option<Value> {
    let w = data.get("weak_password").filter(|w| w.is_object())?;
    let reasons = w.get("reasons")?.as_array()?;
    let message = w.get("message")?.as_str()?;
    (!reasons.is_empty() && !message.is_empty() && reasons.iter().all(Value::is_string))
        .then(|| w.clone())
}

// ------------------------------------------------------------ os pedidos

fn with_redirect(config: &Config, path: &str, redirect_to: Option<&str>) -> String {
    let mut url = format!("{}/auth/v1/{path}", config.url());
    if let Some(to) = redirect_to.filter(|t| !t.is_empty()) {
        url.push_str("?redirect_to=");
        url.push_str(&form_encode(to));
    }
    url
}

fn post(config: &Config, url: String, body: &Value) -> Request {
    Request {
        method: Method::Post,
        url,
        headers: auth_headers(config, config.anon_key(), true),
        body: Some(js_json(body)),
    }
}

/// O pedido de entrar com e-mail e senha (`POST /auth/v1/token?grant_type=password`).
pub fn sign_in_request(config: &Config, email: &str, password: &str) -> Request {
    let body = json!({ "email": email, "password": password, "gotrue_meta_security": {} });
    post(
        config,
        format!("{}/auth/v1/token?grant_type=password", config.url()),
        &body,
    )
}

/// O pedido de cadastro (`POST /auth/v1/signup`). `data` vai em `data` (os
/// metadados do usuário, `{ "nome": ... }` no site); sem ele vai `{}`.
pub fn sign_up_request(
    config: &Config,
    email: &str,
    password: &str,
    data: Option<&Value>,
    email_redirect_to: Option<&str>,
) -> Request {
    let data = data
        .filter(|d| !d.is_null())
        .cloned()
        .unwrap_or_else(|| json!({}));
    let body = json!({
        "email": email,
        "password": password,
        "data": data,
        "gotrue_meta_security": {},
        "code_challenge": null,
        "code_challenge_method": null,
    });
    post(
        config,
        with_redirect(config, "signup", email_redirect_to),
        &body,
    )
}

/// O pedido do e-mail de redefinição (`POST /auth/v1/recover`).
pub fn recover_request(config: &Config, email: &str, redirect_to: Option<&str>) -> Request {
    let body = json!({
        "email": email,
        "code_challenge": null,
        "code_challenge_method": null,
        "gotrue_meta_security": {},
    });
    post(config, with_redirect(config, "recover", redirect_to), &body)
}

/// O pedido de trocar a senha de quem tem a sessão (`PUT /auth/v1/user`).
pub fn update_password_request(config: &Config, access_token: &str, password: &str) -> Request {
    let body = json!({
        "password": password,
        "code_challenge": null,
        "code_challenge_method": null,
    });
    Request {
        method: Method::Put,
        url: format!("{}/auth/v1/user", config.url()),
        headers: auth_headers(config, access_token, true),
        body: Some(js_json(&body)),
    }
}

// ------------------------------------------------------------ as operações

/// A entrada que deu certo.
#[derive(Debug, Clone, PartialEq)]
pub struct SignedIn {
    pub user: Value,
    /// A sessão que ficou guardada.
    pub session: StoredSession,
    /// O aviso de senha fraca que o servidor mandou junto, quando manda.
    pub weak_password: Option<Value>,
}

/// O cadastro que deu certo. Com a confirmação de e-mail ligada não há sessão.
#[derive(Debug, Clone, PartialEq)]
pub struct SignedUp {
    pub user: Option<Value>,
    /// A sessão guardada, quando o servidor já entrou o usuário.
    pub session: Option<StoredSession>,
}

impl<S: SessionStorage> Auth<S> {
    /// Entra com e-mail e senha (`signInWithPassword`) e guarda a sessão.
    pub async fn sign_in_with_password<T: Transport>(
        &self,
        client: &Client<T>,
        email: &str,
        password: &str,
        now_ms: i64,
    ) -> Result<SignedIn, AuthError> {
        let data = exchange(client, sign_in_request(client.config(), email, password)).await?;
        let Parsed { session, user } = parse_session_response(&data, now_ms)?;
        let (Some(session), Some(user)) = (session, user.filter(js_truthy)) else {
            return Err(AuthError::invalid_token_response());
        };
        self.storage
            .set(&storage_key(client.config()), &session.to_storage_text());
        Ok(SignedIn {
            user,
            session,
            weak_password: weak_password_notice(&data),
        })
    }

    /// Cadastra (`signUp`). Com sessão na resposta, a guarda.
    pub async fn sign_up<T: Transport>(
        &self,
        client: &Client<T>,
        email: &str,
        password: &str,
        data: Option<&Value>,
        email_redirect_to: Option<&str>,
        now_ms: i64,
    ) -> Result<SignedUp, AuthError> {
        let request = sign_up_request(client.config(), email, password, data, email_redirect_to);
        let body = exchange(client, request).await?;
        let Parsed { session, user } = parse_session_response(&body, now_ms)?;
        if let Some(s) = &session {
            self.storage
                .set(&storage_key(client.config()), &s.to_storage_text());
        }
        Ok(SignedUp { user, session })
    }

    /// Pede o e-mail de redefinição (`resetPasswordForEmail`). Não mexe na sessão.
    pub async fn reset_password_for_email<T: Transport>(
        &self,
        client: &Client<T>,
        email: &str,
        redirect_to: Option<&str>,
    ) -> Result<(), AuthError> {
        exchange(client, recover_request(client.config(), email, redirect_to)).await?;
        Ok(())
    }

    /// Troca a senha de quem está com a sessão (`updateUser({ password })`):
    /// usa a sessão de agora ([`Auth::session`], renovada se preciso), manda o
    /// novo usuário para o armazenamento e o devolve.
    pub async fn update_password<T: Transport>(
        &self,
        client: &Client<T>,
        password: &str,
        now_ms: i64,
    ) -> Result<Value, UpdateUserError> {
        let mut session = match self.session(client, now_ms).await {
            Ok(s) => s,
            Err(NoSession::Absent | NoSession::Invalid) => {
                return Err(UpdateUserError::Auth(AuthError::session_missing()));
            }
            Err(why) => return Err(UpdateUserError::Session(why)),
        };
        let Some(access) = session.access_token().map(str::to_owned) else {
            return Err(UpdateUserError::Auth(AuthError::session_missing()));
        };
        let body = exchange(
            client,
            update_password_request(client.config(), &access, password),
        )
        .await
        .map_err(UpdateUserError::Auth)?;
        // `data.user ?? data`; um corpo `null` o `auth-js` lê e lança
        let user = match &body {
            Value::Null => {
                return Err(UpdateUserError::Auth(AuthError::new(
                    AuthErrorKind::Unknown,
                    "o corpo da resposta é null",
                    None,
                )));
            }
            Value::Object(m) => m
                .get("user")
                .filter(|u| !u.is_null())
                .cloned()
                .unwrap_or_else(|| body.clone()),
            _ => body.clone(),
        };
        session.raw.insert("user".into(), user.clone());
        self.storage
            .set(&storage_key(client.config()), &session.to_storage_text());
        Ok(user)
    }
}

// ------------------------------------------------------------ o que é puro

/// `traduzErro` do `lib/auth.ts`: a mensagem em inglês do servidor de contas
/// em português; o que não é conhecido passa como veio.
pub fn translate_error(msg: &str) -> String {
    let m = msg.to_lowercase();
    if m.contains("invalid login") {
        "E-mail ou senha incorretos.".into()
    } else if m.contains("already registered") || m.contains("already exists") {
        "Este e-mail já tem conta.".into()
    } else if m.contains("password") && m.contains("at least") {
        "A senha é curta demais (mín. 6 caracteres).".into()
    } else if m.contains("email not confirmed") {
        "Confirme seu e-mail antes de entrar.".into()
    } else if m.contains("rate limit") {
        "Muitas tentativas. Aguarde um pouco.".into()
    } else {
        msg.to_owned()
    }
}

/// O destino depois de entrar (`entrar.astro`): o `?proximo=` só vale quando
/// começa com `/`; o resto é a página Mesas (quem chama decide). Devolve o
/// caminho, que o site cola atrás da origem.
pub fn login_destination(proximo: Option<&str>) -> Option<&str> {
    proximo.filter(|p| p.starts_with('/'))
}

/// `encodeURIComponent`: letras, dígitos e `-_.!~*'()` ficam, o resto vira `%XX` em UTF-8.
fn encode_uri_component(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || b"-_.!~*'()".contains(&b) {
            out.push(char::from(b));
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// O endereço que o `exigirLogin` manda quando não há sessão: a página de entrar
/// da base do site, com a página de agora em `?proximo=`.
pub fn login_url(base_url: &str, pathname: &str, search: &str) -> String {
    format!(
        "{base_url}entrar?proximo={}",
        encode_uri_component(&format!("{pathname}{search}"))
    )
}
