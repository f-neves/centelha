//! Entrar por link no e-mail (R41): o Rust não tem senha. O cliente pede o link
//! (`signInWithOtp` do `auth-js` 2.112.3, fluxo implícito, `shouldCreateUser`
//! falso: as contas são as que já existem) e o retorno do link é lido por
//! [`Auth::accept_url`], que grava a sessão como o `auth-js` a grava.
//!
//! O texto em português que a tela mostra é novo do Rust (o site atual não tem
//! entrada por link): [`login_link_message`], [`login_link_sent_message`] e
//! [`login_link_url_error`]. Eles dizem as coisas que o servidor diz em inglês e
//! as que o e-mail embutido do Supabase obriga a explicar: ele só entrega
//! para a equipe do projeto e manda poucos por hora.
//!
//! O que difere do `auth-js`, de propósito: o texto da mensagem de um corpo que
//! não é JSON (o `SyntaxError` do V8) é outro; o tipo e o `status` são os mesmos.

use std::fmt;

use serde_json::{Value, json};

use super::{NETWORK_ERROR_CODES, api_version_from_2024, auth_headers, parse_url_params};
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
    /// `AuthUnknownError`: recusa cujo corpo não era JSON.
    Unknown,
    /// `AuthWeakPasswordError`: a senha não passou na regra do projeto.
    WeakPassword,
    /// `AuthSessionMissingError`: o servidor diz que a sessão não existe (`session_not_found`).
    SessionMissing,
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
        }
    }
}

/// O erro do servidor de contas, com os mesmos campos do erro do `auth-js`.
/// `message` é o texto em inglês do GoTrue; [`login_link_message`] o põe em
/// português para a tela.
#[derive(Debug, Clone, PartialEq)]
pub struct AuthError {
    pub kind: AuthErrorKind,
    pub message: String,
    /// A situação HTTP (0 quando a rede caiu); `None` no `Unknown`.
    pub status: Option<u16>,
    /// O código do erro (`over_email_send_rate_limit`, `otp_disabled`...), quando há.
    pub code: Option<String>,
    /// Só no `WeakPassword`: o que o servidor listou.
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
}

impl fmt::Display for AuthError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.kind.name(), self.message)
    }
}

impl std::error::Error for AuthError {}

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
                .filter(|v| super::js_truthy(v))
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
        Some("session_not_found") => {
            return AuthError::new(
                AuthErrorKind::SessionMissing,
                "Auth session missing!",
                Some(400),
            );
        }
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

// ------------------------------------------------------------ o pedido do link

/// O pedido do link de entrada por e-mail (`POST /auth/v1/otp`), como o
/// `signInWithOtp` do `auth-js` o monta com `shouldCreateUser: false`: o corpo
/// leva `create_user: false` e nenhum `code_challenge` (fluxo implícito), e o
/// endereço da página que o link abre vai em `redirect_to` na consulta.
pub fn sign_in_with_otp_request(
    config: &Config,
    email: &str,
    redirect_to: Option<&str>,
) -> Request {
    let body = json!({
        "email": email,
        "data": {},
        "create_user": false,
        "gotrue_meta_security": {},
        "code_challenge": null,
        "code_challenge_method": null,
    });
    let mut url = format!("{}/auth/v1/otp", config.url());
    if let Some(to) = redirect_to.filter(|t| !t.is_empty()) {
        url.push_str("?redirect_to=");
        url.push_str(&form_encode(to));
    }
    Request {
        method: Method::Post,
        url,
        headers: auth_headers(config, config.anon_key(), true),
        body: Some(js_json(&body)),
    }
}

impl<T: Transport> Client<T> {
    /// Pede o link de entrada por e-mail (`signInWithOtp`, sem criar conta). A
    /// chamada não guarda nada: a sessão só nasce quando o link volta à página
    /// ([`Auth::accept_url`](super::Auth::accept_url)). Não se repete.
    pub async fn send_login_link(
        &self,
        email: &str,
        redirect_to: Option<&str>,
    ) -> Result<(), AuthError> {
        let r = self
            .transport()
            .send(sign_in_with_otp_request(self.config(), email, redirect_to))
            .await
            .map_err(|e| transport_error(&e))?;
        if !r.ok() {
            return Err(auth_error_of(&r));
        }
        // o corpo que não é JSON o `auth-js` trata como falha de rede
        serde_json::from_str::<Value>(&r.body).map_err(|_| {
            AuthError::new(
                AuthErrorKind::RetryableFetch,
                "a resposta não é JSON",
                Some(0),
            )
        })?;
        Ok(())
    }
}

// ------------------------------------------------------------ o texto da tela

/// Por que o link não saiu, no que a tela precisa distinguir.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LoginLinkProblem {
    /// Pediu de novo cedo demais (limite por endereço, em geral 60 segundos).
    TooSoon { seconds: Option<u64> },
    /// O projeto chegou ao limite de e-mails por hora (o e-mail embutido manda poucos).
    ProjectLimit,
    /// O servidor recusou o endereço (escrito errado, ou fora da equipe do projeto no e-mail embutido).
    AddressRefused,
    /// Não há conta com esse e-mail, e a entrada por link não cria conta.
    UnknownAccount,
    /// A rede caiu ou o servidor está fora.
    Unreachable,
    /// Qualquer outra recusa.
    Other,
}

/// O número de segundos de "you can only request this after N seconds".
fn seconds_in(message: &str) -> Option<u64> {
    let rest = message.split("after ").nth(1)?;
    let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
    digits.parse().ok()
}

/// Classifica o erro do pedido do link. Vale o código do erro; sem ele, o texto.
pub fn classify_login_link_error(e: &AuthError) -> LoginLinkProblem {
    // a rede caiu (status 0): o servidor fora do ar (500 a 504) cai em `Other`
    if e.kind == AuthErrorKind::RetryableFetch && e.status == Some(0) {
        return LoginLinkProblem::Unreachable;
    }
    let msg = e.message.to_lowercase();
    let code = e.code.as_deref().unwrap_or("");
    if code == "over_email_send_rate_limit" || e.status == Some(429) {
        // "you can only request this after N seconds" é o limite por endereço;
        // "email rate limit exceeded" é o do projeto
        return if msg.contains("only request this") {
            LoginLinkProblem::TooSoon {
                seconds: seconds_in(&e.message),
            }
        } else {
            LoginLinkProblem::ProjectLimit
        };
    }
    if code == "otp_disabled"
        || code == "user_not_found"
        || msg.contains("not allowed for otp")
        || msg.contains("user not found")
    {
        return LoginLinkProblem::UnknownAccount;
    }
    if code == "email_address_invalid"
        || code == "email_address_not_authorized"
        || msg.contains("email address")
        || msg.contains("invalid format")
    {
        return LoginLinkProblem::AddressRefused;
    }
    LoginLinkProblem::Other
}

/// O texto que a tela mostra quando o link não saiu.
pub fn login_link_message(e: &AuthError) -> String {
    match classify_login_link_error(e) {
        LoginLinkProblem::TooSoon { seconds } => format!(
            "Um link foi pedido há pouco. Espere {} segundos e peça de novo.",
            seconds.unwrap_or(60)
        ),
        LoginLinkProblem::ProjectLimit => "O site chegou ao limite de e-mails por hora (o envio \
            embutido manda poucos). Tente de novo mais tarde."
            .into(),
        LoginLinkProblem::AddressRefused => "Este endereço não pode receber o link. Confira se \
            está escrito certo; enquanto o site usa o envio embutido, só a equipe do projeto \
            recebe."
            .into(),
        LoginLinkProblem::UnknownAccount => {
            "Não existe conta com este e-mail. A entrada por link não cria conta.".into()
        }
        LoginLinkProblem::Unreachable => {
            "Não deu para falar com o servidor. Confira a conexão e tente de novo.".into()
        }
        LoginLinkProblem::Other => {
            "Não foi possível enviar o link agora. Tente de novo em alguns minutos.".into()
        }
    }
}

/// O texto que a tela mostra quando o link saiu.
pub fn login_link_sent_message(email: &str) -> String {
    format!(
        "Enviamos um link para {email}. Abra o e-mail neste aparelho e clique nele para entrar. \
         O link vale uma vez só."
    )
}

/// Se a URL da página que o link abriu traz um erro (`#error=access_denied&error_code=otp_expired&...`),
/// o texto que a tela mostra; `None` quando a URL não é um erro.
pub fn login_link_url_error(href: &str) -> Option<String> {
    let params = parse_url_params(href);
    let get = |k: &str| params.get(k).filter(|v| !v.is_empty());
    if get("error").is_none() && get("error_code").is_none() && get("error_description").is_none() {
        return None;
    }
    let code = get("error_code").map_or("", String::as_str);
    let text = get("error_description")
        .map_or("", |s| s.as_str())
        .to_lowercase();
    Some(
        if code == "otp_expired" || text.contains("expired") || text.contains("invalid") {
            "Este link venceu ou já foi usado. Peça um novo link de entrada.".to_owned()
        } else {
            "Não foi possível entrar por este link. Peça um novo link de entrada.".to_owned()
        },
    )
}
