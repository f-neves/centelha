//! Entrar com e-mail e senha, e definir a senha de quem já entrou (pedido do autor de
//! 15/12/2026: o e-mail embutido do Supabase não deixa mudar o modelo do e-mail sem
//! SMTP próprio, então o código do e-mail não chega; com a senha, quem entrou uma vez
//! pelo link entra em qualquer aparelho).
//!
//! Os pedidos são os do `auth-js` 2.112.3:
//!
//! - **entrar** (`signInWithPassword`): `POST /auth/v1/token?grant_type=password`, corpo
//!   `{ email, password, gotrue_meta_security }`; a resposta é a sessão, guardada na chave
//!   do `supabase-js` como a do retorno do link;
//! - **definir a senha** (`updateUser({ password })`): `PUT /auth/v1/user` com o token de
//!   acesso da sessão de agora (renovada se vence) e o corpo `{ password }`; a resposta é o
//!   usuário, que entra no lugar do `user` da sessão guardada.
//!
//! Os erros que a tela distingue vêm dos códigos do servidor (a tabela de erros do
//! Supabase Auth): `invalid_credentials`, `email_not_confirmed`, `weak_password`,
//! `same_password`, `reauthentication_needed` (a troca segura de senha ligada e a sessão
//! com mais de 24 horas) e os limites (`over_*`, 429). O texto em português é novo do Rust.

use serde_json::{Value, json};

use super::link::{auth_error_of, transport_error};
use super::{
    Auth, AuthError, AuthErrorKind, Failure, NoSession, SessionStorage, Stored, StoredSession,
    auth_headers, session_from_token_response, storage_key,
};
use crate::Client;
use crate::config::Config;
use crate::http::{Method, Request, Transport};
use crate::write::js_json;

/// O tamanho mínimo da senha que o servidor aceita por padrão (o `password_min_length`
/// do projeto é 6).
pub const PASSWORD_MIN_LENGTH: usize = 6;

/// O pedido que entra com e-mail e senha (`POST /auth/v1/token?grant_type=password`).
pub fn sign_in_with_password_request(config: &Config, email: &str, password: &str) -> Request {
    let body = json!({
        "email": email,
        "password": password,
        "gotrue_meta_security": {},
    });
    Request {
        method: Method::Post,
        url: format!("{}/auth/v1/token?grant_type=password", config.url()),
        headers: auth_headers(config, config.anon_key(), true),
        body: Some(js_json(&body)),
        bytes: None,
    }
}

/// O pedido que troca a senha de quem já entrou (`PUT /auth/v1/user`).
pub fn update_password_request(config: &Config, access_token: &str, password: &str) -> Request {
    Request {
        method: Method::Put,
        url: format!("{}/auth/v1/user", config.url()),
        headers: auth_headers(config, access_token, true),
        body: Some(js_json(&json!({ "password": password }))),
        bytes: None,
    }
}

impl<S: SessionStorage> Auth<S> {
    /// Entra com e-mail e senha: o servidor confere e devolve a sessão, que se guarda
    /// como a do retorno do link.
    pub async fn sign_in_with_password<T: Transport>(
        &self,
        client: &Client<T>,
        email: &str,
        password: &str,
        now_ms: i64,
    ) -> Result<StoredSession, AuthError> {
        let r = client
            .transport()
            .send(sign_in_with_password_request(
                client.config(),
                email.trim(),
                password,
            ))
            .await
            .map_err(|e| transport_error(&e))?;
        if !r.ok() {
            return Err(auth_error_of(&r));
        }
        let status = r.status;
        let session = session_from_token_response(Ok(r), now_ms).map_err(|f| match f {
            Failure::Retryable => AuthError::new(
                AuthErrorKind::RetryableFetch,
                "a resposta não é JSON",
                Some(0),
            ),
            Failure::Refused { .. } => AuthError::new(
                AuthErrorKind::Api,
                "a resposta não trouxe a sessão",
                Some(status),
            ),
        })?;
        self.storage
            .set(&storage_key(client.config()), &session.to_storage_text());
        Ok(session)
    }

    /// Define a senha de quem já entrou. Usa a sessão de agora (renovada se vence); sem
    /// sessão, o erro é `SessionMissing`, e com a rede caída na renovação, `RetryableFetch`
    /// com situação 0 (a sessão fica guardada). O usuário que o servidor devolve entra na
    /// sessão guardada, se ela ainda é a mesma.
    pub async fn set_password<T: Transport>(
        &self,
        client: &Client<T>,
        password: &str,
        now_ms: i64,
    ) -> Result<(), AuthError> {
        let session = self
            .session(client, now_ms)
            .await
            .map_err(|why| match why {
                // a rede caiu ao renovar a sessão vencida: ela continua guardada, e a tela diz que é a rede
                NoSession::Unreachable => AuthError::new(
                    AuthErrorKind::RetryableFetch,
                    "não deu para renovar a sessão",
                    Some(0),
                ),
                NoSession::Absent
                | NoSession::Invalid
                | NoSession::Refused
                | NoSession::Discarded => AuthError::new(
                    AuthErrorKind::SessionMissing,
                    "Auth session missing!",
                    Some(400),
                ),
            })?;
        let Some(token) = session.access_token().map(str::to_owned) else {
            return Err(AuthError::new(
                AuthErrorKind::SessionMissing,
                "Auth session missing!",
                Some(400),
            ));
        };
        let r = client
            .transport()
            .send(update_password_request(client.config(), &token, password))
            .await
            .map_err(|e| transport_error(&e))?;
        if !r.ok() {
            return Err(auth_error_of(&r));
        }
        let Ok(user) = serde_json::from_str::<Value>(&r.body) else {
            return Err(AuthError::new(
                AuthErrorKind::RetryableFetch,
                "a resposta não é JSON",
                Some(0),
            ));
        };
        // o usuário novo entra na sessão guardada, se outra aba não a trocou enquanto isto
        let key = storage_key(client.config());
        if let (Stored::Valid(mut now), true) = (self.read(&key), user.is_object())
            && now.access_token() == Some(token.as_str())
        {
            now.raw.insert("user".into(), user);
            self.storage.set(&key, &now.to_storage_text());
        }
        Ok(())
    }
}

// ------------------------------------------------------------ o texto da tela

/// Por que a senha não entrou ou não foi salva, no que a tela precisa distinguir.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PasswordProblem {
    /// E-mail ou senha errados, ou a conta ainda não tem senha (`invalid_credentials`).
    WrongCredentials,
    /// O e-mail da conta ainda não foi confirmado (`email_not_confirmed`).
    EmailNotConfirmed,
    /// A senha nova é fraca ou curta demais (`weak_password`).
    Weak,
    /// A senha nova é igual à de agora (`same_password`).
    Same,
    /// O servidor pede que a pessoa tenha entrado há pouco para trocar a senha
    /// (`reauthentication_needed`).
    ReauthenticationNeeded,
    /// Não há sessão (para definir a senha é preciso ter entrado).
    NoSession,
    /// Tentativas demais em pouco tempo (429, `over_*`).
    TooSoon,
    /// A rede caiu ou o servidor está fora.
    Unreachable,
    /// Qualquer outra recusa.
    Other,
}

/// Classifica o erro de entrar com senha ou de definir a senha. Vale o código do erro;
/// sem ele, a situação e o texto.
pub fn classify_password_error(e: &AuthError) -> PasswordProblem {
    if e.kind == AuthErrorKind::RetryableFetch && e.status == Some(0) {
        return PasswordProblem::Unreachable;
    }
    if e.kind == AuthErrorKind::SessionMissing {
        return PasswordProblem::NoSession;
    }
    let msg = e.message.to_lowercase();
    let code = e.code.as_deref().unwrap_or("");
    if e.status == Some(429) || code.starts_with("over_") {
        return PasswordProblem::TooSoon;
    }
    match code {
        "invalid_credentials" => return PasswordProblem::WrongCredentials,
        "email_not_confirmed" => return PasswordProblem::EmailNotConfirmed,
        "weak_password" => return PasswordProblem::Weak,
        "same_password" => return PasswordProblem::Same,
        "reauthentication_needed" => return PasswordProblem::ReauthenticationNeeded,
        _ => {}
    }
    if msg.contains("invalid login credentials") {
        PasswordProblem::WrongCredentials
    } else if msg.contains("email not confirmed") {
        PasswordProblem::EmailNotConfirmed
    } else if msg.contains("password should") || msg.contains("weak") {
        PasswordProblem::Weak
    } else if msg.contains("different from the old password") {
        PasswordProblem::Same
    } else if msg.contains("reauthentication") {
        PasswordProblem::ReauthenticationNeeded
    } else {
        PasswordProblem::Other
    }
}

/// O texto que a tela mostra quando entrar com senha não deu certo.
pub fn password_sign_in_message(e: &AuthError) -> String {
    match classify_password_error(e) {
        PasswordProblem::WrongCredentials => "E-mail ou senha errados. Se você ainda não definiu \
            uma senha, entre pelo link e defina a senha nesta página."
            .into(),
        PasswordProblem::EmailNotConfirmed => {
            "O e-mail desta conta ainda não foi confirmado. Entre pelo link primeiro.".into()
        }
        PasswordProblem::TooSoon => {
            "Muitas tentativas em pouco tempo. Espere um minuto e tente de novo.".into()
        }
        PasswordProblem::Unreachable => {
            "Não deu para falar com o servidor. Confira a conexão e tente de novo.".into()
        }
        _ => "Não foi possível entrar agora. Tente de novo em alguns minutos.".into(),
    }
}

/// O texto que a tela mostra quando a senha nova não foi salva.
pub fn set_password_message(e: &AuthError) -> String {
    match classify_password_error(e) {
        PasswordProblem::Weak => format!(
            "O servidor recusou esta senha por ser fraca. Use pelo menos {PASSWORD_MIN_LENGTH} \
             caracteres, misturando letras e números."
        ),
        PasswordProblem::Same => "Esta já é a sua senha. Escolha outra.".into(),
        PasswordProblem::ReauthenticationNeeded => "Por segurança, a senha só se troca logo \
            depois de entrar. Saia, entre de novo pelo link e defina a senha em seguida."
            .into(),
        PasswordProblem::NoSession => {
            "A sessão acabou. Entre de novo pelo link para definir a senha.".into()
        }
        PasswordProblem::TooSoon => {
            "Muitas tentativas em pouco tempo. Espere um minuto e tente de novo.".into()
        }
        PasswordProblem::Unreachable => {
            "Não deu para falar com o servidor. Confira a conexão e tente de novo.".into()
        }
        _ => "Não foi possível salvar a senha agora. Tente de novo em alguns minutos.".into(),
    }
}
