//! Criar conta com e-mail e senha (tarefa 134, pedido do autor de 20/12/2026; o cadastro é aberto, R65).
//!
//! O pedido é o do `signUp` do `auth-js` 2.112.3 com e-mail, no fluxo implícito (sem `code_challenge`, como o
//! link): `POST /auth/v1/signup`, corpo `{ email, password, data: { nome }, gotrue_meta_security,
//! code_challenge: null, code_challenge_method: null }`, e o endereço da página que o e-mail de confirmação
//! abre em `redirect_to`, na consulta. O nome vai em `data` (o `user_metadata`); o gatilho do banco do site
//! (`handle_new_user`) o copia para o `nome` do perfil.
//!
//! A resposta depende da confirmação de e-mail do projeto:
//!
//! - **desligada**: vem a sessão, que se guarda como a do retorno do link ([`SignUp::SignedIn`]);
//! - **ligada**: vem só o usuário, e a conta espera o link do e-mail ([`SignUp::AwaitingConfirmation`]). Com o
//!   e-mail já cadastrado e confirmado, o servidor devolve um usuário de mentira, sem identidades, e não manda
//!   e-mail; [`SignUp::looks_registered`] o reconhece.
//!
//! Com a confirmação desligada, o e-mail já cadastrado é recusado (`user_already_exists`, 422). O texto em
//! português é novo do Rust.

use serde_json::{Value, json};

use super::link::{auth_error_of, transport_error};
use super::{
    Auth, AuthError, AuthErrorKind, SessionStorage, StoredSession, auth_headers,
    session_from_token_response, storage_key,
};
use crate::Client;
use crate::config::Config;
use crate::http::{Method, Request, Response, Transport, form_encode};
use crate::write::js_json;

/// O pedido que cria a conta (`POST /auth/v1/signup`), como o `signUp` do `auth-js` o monta no fluxo implícito.
pub fn sign_up_request(
    config: &Config,
    email: &str,
    password: &str,
    nome: &str,
    redirect_to: Option<&str>,
) -> Request {
    let body = json!({
        "email": email,
        "password": password,
        "data": { "nome": nome },
        "gotrue_meta_security": {},
        "code_challenge": null,
        "code_challenge_method": null,
    });
    let mut url = format!("{}/auth/v1/signup", config.url());
    if let Some(to) = redirect_to.filter(|t| !t.is_empty()) {
        url.push_str("?redirect_to=");
        url.push_str(&form_encode(to));
    }
    Request {
        method: Method::Post,
        url,
        headers: auth_headers(config, config.anon_key(), true),
        body: Some(js_json(&body)),
        bytes: None,
    }
}

/// O que a criação da conta deu.
#[derive(Debug, Clone, PartialEq)]
pub enum SignUp {
    /// Veio a sessão (a confirmação de e-mail do projeto está desligada): a conta já entrou, e a sessão está
    /// guardada.
    SignedIn(StoredSession),
    /// Veio só o usuário (ou nada): a conta espera a confirmação pelo link do e-mail. `user` é o usuário que o
    /// servidor devolveu, quando devolveu.
    AwaitingConfirmation { user: Option<Value> },
}

impl SignUp {
    /// O usuário que o servidor devolveu (o da sessão, quando ela veio).
    pub fn user(&self) -> Option<&Value> {
        match self {
            SignUp::SignedIn(s) => s.user(),
            SignUp::AwaitingConfirmation { user } => user.as_ref(),
        }
    }

    /// A resposta é a do e-mail já cadastrado com a confirmação ligada? O servidor devolve um usuário com a
    /// lista de identidades vazia, sem sessão e sem mandar e-mail.
    pub fn looks_registered(&self) -> bool {
        matches!(self, SignUp::AwaitingConfirmation { .. })
            && self
                .user()
                .and_then(|u| u.get("identities"))
                .and_then(Value::as_array)
                .is_some_and(Vec::is_empty)
    }
}

/// O usuário de uma resposta sem sessão (`_sessionResponse`): o `user` do corpo, ou o próprio corpo quando ele
/// tem um `id` de texto.
fn user_of(data: &Value) -> Option<Value> {
    match data.get("user") {
        Some(u) if !u.is_null() => Some(u.clone()),
        _ => data
            .get("id")
            .is_some_and(Value::is_string)
            .then(|| data.clone()),
    }
}

fn not_json() -> AuthError {
    AuthError::new(
        AuthErrorKind::RetryableFetch,
        "a resposta não é JSON",
        Some(0),
    )
}

/// A resposta boa do servidor: a sessão, se veio, ou o usuário.
fn sign_up_of(r: Response, now_ms: i64) -> Result<SignUp, AuthError> {
    let Ok(data) = serde_json::from_str::<Value>(&r.body) else {
        return Err(not_json());
    };
    let user = user_of(&data);
    match session_from_token_response(Ok(r), now_ms) {
        Ok(session) => Ok(SignUp::SignedIn(session)),
        Err(_) => Ok(SignUp::AwaitingConfirmation { user }),
    }
}

impl<S: SessionStorage> Auth<S> {
    /// Cria a conta com e-mail, senha e nome. Com a sessão na resposta, ela se guarda como a do retorno do
    /// link; sem ela, nada se guarda. `redirect_to` é a página que o link de confirmação abre.
    pub async fn sign_up<T: Transport>(
        &self,
        client: &Client<T>,
        email: &str,
        password: &str,
        nome: &str,
        redirect_to: Option<&str>,
        now_ms: i64,
    ) -> Result<SignUp, AuthError> {
        let r = client
            .transport()
            .send(sign_up_request(
                client.config(),
                email,
                password,
                nome,
                redirect_to,
            ))
            .await
            .map_err(|e| transport_error(&e))?;
        if !r.ok() {
            return Err(auth_error_of(&r));
        }
        let outcome = sign_up_of(r, now_ms)?;
        if let SignUp::SignedIn(session) = &outcome {
            self.storage
                .set(&storage_key(client.config()), &session.to_storage_text());
        }
        Ok(outcome)
    }
}

// ------------------------------------------------------------ o texto da tela

/// Por que a conta não foi criada, no que a tela precisa distinguir.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SignUpProblem {
    /// A senha é fraca ou curta demais (`weak_password`).
    WeakPassword,
    /// Já existe conta com este e-mail (`user_already_exists`, `email_exists`).
    AlreadyRegistered,
    /// O servidor recusou o endereço (`email_address_invalid`, o formato).
    InvalidEmail,
    /// Tentativas ou e-mails demais em pouco tempo (429, `over_*`).
    TooSoon,
    /// O projeto não aceita contas novas (`signup_disabled`).
    SignupsDisabled,
    /// A rede caiu ou o servidor está fora.
    Unreachable,
    /// Qualquer outra recusa.
    Other,
}

/// Classifica o erro de criar a conta. Vale o código do erro; sem ele, a situação e o texto.
pub fn classify_sign_up_error(e: &AuthError) -> SignUpProblem {
    if e.kind == AuthErrorKind::RetryableFetch && e.status == Some(0) {
        return SignUpProblem::Unreachable;
    }
    let msg = e.message.to_lowercase();
    let code = e.code.as_deref().unwrap_or("");
    if e.status == Some(429) || code.starts_with("over_") {
        return SignUpProblem::TooSoon;
    }
    match code {
        "weak_password" => return SignUpProblem::WeakPassword,
        "user_already_exists" | "email_exists" => return SignUpProblem::AlreadyRegistered,
        "email_address_invalid" => return SignUpProblem::InvalidEmail,
        "signup_disabled" | "email_provider_disabled" => return SignUpProblem::SignupsDisabled,
        _ => {}
    }
    if msg.contains("already registered") || msg.contains("already exists") {
        SignUpProblem::AlreadyRegistered
    } else if msg.contains("password should") || msg.contains("weak") {
        SignUpProblem::WeakPassword
    } else if msg.contains("signups not allowed") || msg.contains("signup is disabled") {
        SignUpProblem::SignupsDisabled
    } else if msg.contains("invalid format") || msg.contains("email address") {
        SignUpProblem::InvalidEmail
    } else if msg.contains("rate limit") {
        SignUpProblem::TooSoon
    } else {
        SignUpProblem::Other
    }
}

/// O texto do e-mail já cadastrado: leva a Entrar e ao Esqueci a senha, sem dizer mais do que o servidor disse.
pub const SIGN_UP_REGISTERED_TEXT: &str = "Este e-mail já tem conta. Entre com a senha, ou use \
    Esqueci a senha para receber o link de entrada.";

/// O texto que a tela mostra quando a conta não foi criada.
pub fn sign_up_message(e: &AuthError) -> String {
    match classify_sign_up_error(e) {
        SignUpProblem::WeakPassword => format!(
            "O servidor recusou esta senha por ser fraca. Use pelo menos {} caracteres, \
             misturando letras e números.",
            super::PASSWORD_MIN_LENGTH
        ),
        SignUpProblem::AlreadyRegistered => SIGN_UP_REGISTERED_TEXT.into(),
        SignUpProblem::InvalidEmail => {
            "Este endereço não pode receber a confirmação. Confira se está escrito certo.".into()
        }
        SignUpProblem::TooSoon => "Muitas tentativas ou e-mails em pouco tempo. Espere alguns \
            minutos e tente de novo."
            .into(),
        SignUpProblem::SignupsDisabled => "O site não está aceitando contas novas agora.".into(),
        SignUpProblem::Unreachable => {
            "Não deu para falar com o servidor. Confira a conexão e tente de novo.".into()
        }
        SignUpProblem::Other => {
            "Não foi possível criar a conta agora. Tente de novo em alguns minutos.".into()
        }
    }
}

/// O texto da conta que espera a confirmação pelo e-mail.
pub fn sign_up_sent_message(email: &str) -> String {
    format!("Enviamos um link para {email}. Abra para confirmar a conta.")
}
