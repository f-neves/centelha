//! A tela de entrar, sem tela: o que cada passo decide e o texto que a página mostra.
//!
//! Tudo aqui é genérico sobre o [`Transport`] e o [`SessionStorage`], então os
//! testes rodam com transporte de mentira e sem navegador. A camada do
//! navegador (`browser`, só no alvo wasm32) só liga estes passos aos elementos
//! da página.
//!
//! Os passos: pedir o link (`send_link`, e o mesmo link pelo "Esqueci a senha", `send_forgot_link`), receber o retorno do link
//! (`read_return`), entrar com o código do mesmo e-mail (`verify_code`), entrar com e-mail e senha
//! (`sign_in_with_password`), criar conta (`sign_up`, tarefa 134), definir a senha de quem já entrou
//! (`set_password`), saber se já há sessão (`who`) e sair (`sign_out`). O servidor
//! decide quem entra (R22); aqui só se escolhe o texto e o destino.

use centelha_supabase::{
    Auth, Client, LoginLinkProblem, NoSession, PASSWORD_MIN_LENGTH, SIGN_UP_REGISTERED_TEXT,
    SessionStorage, SignOutError, SignUp, SignUpProblem, Transport, UrlOutcome,
    classify_login_link_error, classify_sign_up_error, code_is_plausible, login_code_message,
    login_link_message, login_link_sent_message, login_link_url_error, password_sign_in_message,
    set_password_message, sign_up_message, sign_up_sent_message,
};

use crate::next;

/// A espera entre dois pedidos de link para o mesmo endereço: o servidor só
/// aceita um por minuto (`over_email_send_rate_limit`, 60 segundos).
pub const RESEND_WAIT_SECONDS: u64 = 60;

/// O texto de um endereço que não parece e-mail.
pub const EMAIL_INVALID_TEXT: &str = "Escreva o e-mail da sua conta, no formato nome@exemplo.com.";

/// O texto de uma saída que não deu para fazer (a rede caiu antes de pedir o fim da sessão).
pub const SIGN_OUT_UNREACHABLE_TEXT: &str =
    "Não deu para falar com o servidor, e a sessão continua neste aparelho. Tente sair de novo.";

/// O texto de um retorno de link que não trouxe a sessão e não disse por quê.
pub const RETURN_FAILED_TEXT: &str =
    "Não foi possível entrar por este link. Peça um novo link de entrada.";

/// O texto de uma página montada sem o endereço do projeto (o site foi gerado sem as variáveis).
pub const NOT_AVAILABLE_TEXT: &str = "A entrada não está disponível neste site.";

/// O texto de um código que não tem o formato do código do e-mail.
pub const CODE_INVALID_TEXT: &str = "Digite o código que veio no e-mail (de 6 a 10 números).";

/// O texto de uma senha em branco na entrada.
pub const PASSWORD_EMPTY_TEXT: &str = "Escreva a sua senha.";

/// O texto de uma senha nova curta demais.
pub const PASSWORD_SHORT_TEXT: &str = "A senha precisa ter pelo menos 6 caracteres.";

/// O texto de duas senhas novas diferentes.
pub const PASSWORD_MISMATCH_TEXT: &str =
    "As duas senhas não são iguais. Escreva a mesma nos dois campos.";

/// O texto da senha nova salva.
pub const PASSWORD_SAVED_TEXT: &str =
    "Senha salva. Agora você entra em qualquer aparelho com o e-mail e a senha.";

/// O texto do botão enquanto a espera entre dois pedidos corre.
#[must_use]
pub fn wait_label(seconds_left: u64) -> String {
    format!("Pedir outro link em {seconds_left} s")
}

/// O endereço parece um e-mail? Só o formato (um `@` com algo dos dois lados e
/// um ponto no domínio); quem decide se a conta existe é o servidor.
#[must_use]
pub fn email_is_plausible(email: &str) -> bool {
    let email = email.trim();
    if email.is_empty() || email.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return false;
    }
    let Some((local, domain)) = email.split_once('@') else {
        return false;
    };
    !local.is_empty()
        && !domain.contains('@')
        && domain.contains('.')
        && !domain.starts_with('.')
        && !domain.ends_with('.')
}

/// O que o pedido do link deu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SendResult {
    /// O link saiu. A página espera `wait_seconds` antes de deixar pedir outro.
    Sent { message: String, wait_seconds: u64 },
    /// O servidor recusou ou a rede caiu. `wait_seconds` só vem quando o
    /// motivo é pedir de novo cedo demais.
    Failed {
        message: String,
        wait_seconds: Option<u64>,
    },
    /// O texto escrito não parece um e-mail: nada foi pedido.
    InvalidEmail { message: String },
}

/// Pede o link de entrada por e-mail. `redirect_to` é o endereço que o link abre
/// ([`next::return_url`]).
pub async fn send_link<T: Transport>(
    client: &Client<T>,
    email: &str,
    redirect_to: &str,
) -> SendResult {
    let email = email.trim();
    if !email_is_plausible(email) {
        return SendResult::InvalidEmail {
            message: EMAIL_INVALID_TEXT.to_owned(),
        };
    }
    match client.send_login_link(email, Some(redirect_to)).await {
        Ok(()) => SendResult::Sent {
            message: login_link_sent_message(email),
            wait_seconds: RESEND_WAIT_SECONDS,
        },
        Err(e) => SendResult::Failed {
            message: login_link_message(&e),
            wait_seconds: match classify_login_link_error(&e) {
                LoginLinkProblem::TooSoon { seconds } => {
                    Some(seconds.unwrap_or(RESEND_WAIT_SECONDS))
                }
                _ => None,
            },
        },
    }
}

/// O parâmetro da página `entrar/` que leva a pessoa à seção Senha (`?senha=nova`): o destino do
/// "Esqueci a senha".
pub const NEW_PASSWORD_PARAM: &str = "senha";

/// O valor de [`NEW_PASSWORD_PARAM`] que pede a seção Senha.
pub const NEW_PASSWORD_VALUE: &str = "nova";

/// O destino guardado pelo "Esqueci a senha": a própria página `entrar/`, com `?senha=nova`, para a
/// pessoa voltar já logada direto na seção Senha.
#[must_use]
pub fn forgot_password_next(base: &str) -> String {
    format!(
        "{}entrar/?{NEW_PASSWORD_PARAM}={NEW_PASSWORD_VALUE}",
        next::normalize_base(base)
    )
}

/// O texto do link do "Esqueci a senha" enviado.
#[must_use]
pub fn forgot_link_sent_message(email: &str) -> String {
    format!(
        "Enviamos um link para {email}. Abra o e-mail no aparelho em que quer entrar e toque no \
         link. Você volta a esta página já logado: defina a senha nova na seção Senha."
    )
}

/// "Esqueci a senha": pede o mesmo link de entrada de [`send_link`] (o link entra sem a senha, e a
/// senha nova se define logado), com o texto que explica o caminho até a seção Senha. Não usa a
/// recuperação de senha do servidor, que pediria outro modelo de e-mail.
pub async fn send_forgot_link<T: Transport>(
    client: &Client<T>,
    email: &str,
    redirect_to: &str,
) -> SendResult {
    match send_link(client, email, redirect_to).await {
        SendResult::Sent { wait_seconds, .. } => SendResult::Sent {
            message: forgot_link_sent_message(email.trim()),
            wait_seconds,
        },
        other => other,
    }
}

/// O que a abertura da página com a URL deu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReturnResult {
    /// A URL não é o retorno de um link: a página segue como estava.
    NotAReturn,
    /// A sessão foi conferida e guardada. A página limpa a `#` e vai para `go_to`.
    Entered { go_to: String },
    /// O link voltou com erro (vencido, já usado) ou sem a sessão inteira.
    Failed { message: String },
}

/// Lê o retorno do link na URL da página (o fluxo implícito: a sessão vem na `#`).
/// `next` é o destino guardado antes de pedir o link (ou o `?proximo=` da
/// própria URL); só vale se for caminho deste site ([`next::safe_next`]).
pub async fn read_return<T: Transport, S: SessionStorage>(
    auth: &Auth<S>,
    client: &Client<T>,
    href: &str,
    now_ms: i64,
    next: Option<&str>,
    base: &str,
) -> ReturnResult {
    match auth.accept_url(client, href, now_ms).await {
        UrlOutcome::NotACallback => ReturnResult::NotAReturn,
        UrlOutcome::Signed { .. } => ReturnResult::Entered {
            go_to: next::destination(next, base),
        },
        UrlOutcome::Failed(_) => ReturnResult::Failed {
            message: login_link_url_error(href).unwrap_or_else(|| RETURN_FAILED_TEXT.to_owned()),
        },
    }
}

/// O que a entrada pelo código deu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CodeResult {
    /// A sessão foi guardada. A página vai para `go_to`, como no retorno do link.
    Entered { go_to: String },
    /// O servidor recusou o código ou a rede caiu.
    Failed { message: String },
    /// O e-mail ou o código escrito não têm o formato: nada foi pedido.
    Invalid { message: String },
}

/// Entra com o código que veio no e-mail do link. `next` é o destino, como em
/// [`read_return`].
pub async fn verify_code<T: Transport, S: SessionStorage>(
    auth: &Auth<S>,
    client: &Client<T>,
    email: &str,
    code: &str,
    now_ms: i64,
    next: Option<&str>,
    base: &str,
) -> CodeResult {
    let email = email.trim();
    if !email_is_plausible(email) {
        return CodeResult::Invalid {
            message: EMAIL_INVALID_TEXT.to_owned(),
        };
    }
    if !code_is_plausible(code) {
        return CodeResult::Invalid {
            message: CODE_INVALID_TEXT.to_owned(),
        };
    }
    match auth.verify_code(client, email, code, now_ms).await {
        Ok(_) => CodeResult::Entered {
            go_to: next::destination(next, base),
        },
        Err(e) => CodeResult::Failed {
            message: login_code_message(&e),
        },
    }
}

/// O que entrar com a senha deu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PasswordResult {
    /// A sessão foi guardada. A página vai para `go_to`.
    Entered { go_to: String },
    /// O servidor recusou (senha errada, conta sem senha) ou a rede caiu.
    Failed { message: String },
    /// O e-mail ou a senha escritos não têm o formato: nada foi pedido.
    Invalid { message: String },
}

/// Entra com e-mail e senha. `next` é o destino, como em [`read_return`].
pub async fn sign_in_with_password<T: Transport, S: SessionStorage>(
    auth: &Auth<S>,
    client: &Client<T>,
    email: &str,
    password: &str,
    now_ms: i64,
    next: Option<&str>,
    base: &str,
) -> PasswordResult {
    let email = email.trim();
    if !email_is_plausible(email) {
        return PasswordResult::Invalid {
            message: EMAIL_INVALID_TEXT.to_owned(),
        };
    }
    if password.is_empty() {
        return PasswordResult::Invalid {
            message: PASSWORD_EMPTY_TEXT.to_owned(),
        };
    }
    match auth
        .sign_in_with_password(client, email, password, now_ms)
        .await
    {
        Ok(_) => PasswordResult::Entered {
            go_to: next::destination(next, base),
        },
        Err(e) => PasswordResult::Failed {
            message: password_sign_in_message(&e),
        },
    }
}

/// O texto de um nome em branco na conta nova.
pub const NAME_EMPTY_TEXT: &str = "Escreva o seu nome, como quer ser chamado na mesa.";

/// O campo do formulário de criar conta a que o erro se liga (a página põe o texto ao lado dele e o foco nele).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SignUpField {
    Name,
    Email,
    Password,
    Confirm,
}

/// O que criar a conta deu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SignUpResult {
    /// A conta entrou (a confirmação de e-mail do projeto está desligada): a sessão foi guardada, e a página vai
    /// para `go_to`, como depois de entrar com a senha.
    Entered { go_to: String },
    /// A conta espera a confirmação pelo link do e-mail.
    AwaitingConfirmation { message: String },
    /// O e-mail já tem conta (o servidor recusou, ou devolveu o usuário sem identidades): a página leva a
    /// Entrar e ao Esqueci a senha.
    AlreadyRegistered { message: String },
    /// O servidor recusou ou a rede caiu; `field` é o campo do problema, quando há um.
    Failed {
        message: String,
        field: Option<SignUpField>,
    },
    /// Um campo não tem o formato: nada foi pedido.
    Invalid { message: String, field: SignUpField },
}

/// O que a pessoa escreveu no formulário de criar conta.
#[derive(Debug, Clone, Copy)]
pub struct SignUpForm<'a> {
    pub name: &'a str,
    pub email: &'a str,
    pub password: &'a str,
    pub confirm: &'a str,
}

/// O primeiro campo do formulário de criar conta que não tem o formato, com o texto; `None` quando todos têm.
#[must_use]
pub fn sign_up_form_problem(form: &SignUpForm<'_>) -> Option<(SignUpField, &'static str)> {
    if form.name.trim().is_empty() {
        return Some((SignUpField::Name, NAME_EMPTY_TEXT));
    }
    if !email_is_plausible(form.email) {
        return Some((SignUpField::Email, EMAIL_INVALID_TEXT));
    }
    if form.password.chars().count() < PASSWORD_MIN_LENGTH {
        return Some((SignUpField::Password, PASSWORD_SHORT_TEXT));
    }
    if form.password != form.confirm {
        return Some((SignUpField::Confirm, PASSWORD_MISMATCH_TEXT));
    }
    None
}

/// Cria a conta com nome, e-mail e senha (`signUp`; o nome vai ao `user_metadata.nome`, e o gatilho do banco o
/// copia para o perfil). `redirect_to` é a página que o link de confirmação abre ([`next::return_url`]); `next`
/// é o destino, como em [`read_return`].
pub async fn sign_up<T: Transport, S: SessionStorage>(
    auth: &Auth<S>,
    client: &Client<T>,
    form: &SignUpForm<'_>,
    redirect_to: &str,
    now_ms: i64,
    next: Option<&str>,
    base: &str,
) -> SignUpResult {
    if let Some((field, text)) = sign_up_form_problem(form) {
        return SignUpResult::Invalid {
            message: text.to_owned(),
            field,
        };
    }
    let email = form.email.trim();
    match auth
        .sign_up(
            client,
            email,
            form.password,
            form.name.trim(),
            Some(redirect_to),
            now_ms,
        )
        .await
    {
        Ok(SignUp::SignedIn(_)) => SignUpResult::Entered {
            go_to: next::destination(next, base),
        },
        Ok(outcome) if outcome.looks_registered() => SignUpResult::AlreadyRegistered {
            message: SIGN_UP_REGISTERED_TEXT.to_owned(),
        },
        Ok(SignUp::AwaitingConfirmation { .. }) => SignUpResult::AwaitingConfirmation {
            message: sign_up_sent_message(email),
        },
        Err(e) => match classify_sign_up_error(&e) {
            SignUpProblem::AlreadyRegistered => SignUpResult::AlreadyRegistered {
                message: sign_up_message(&e),
            },
            problem => SignUpResult::Failed {
                message: sign_up_message(&e),
                field: match problem {
                    SignUpProblem::WeakPassword => Some(SignUpField::Password),
                    SignUpProblem::InvalidEmail => Some(SignUpField::Email),
                    _ => None,
                },
            },
        },
    }
}

/// O que definir a senha deu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SetPasswordResult {
    /// A senha foi salva.
    Saved { message: String },
    /// O servidor recusou (senha fraca, igual, sessão vencida) ou a rede caiu.
    Failed { message: String },
    /// A senha é curta demais ou as duas não batem: nada foi pedido.
    Invalid { message: String },
}

/// Define a senha de quem já entrou. `confirm` é a mesma senha escrita de novo.
pub async fn set_password<T: Transport, S: SessionStorage>(
    auth: &Auth<S>,
    client: &Client<T>,
    password: &str,
    confirm: &str,
    now_ms: i64,
) -> SetPasswordResult {
    if password.chars().count() < PASSWORD_MIN_LENGTH {
        return SetPasswordResult::Invalid {
            message: PASSWORD_SHORT_TEXT.to_owned(),
        };
    }
    if password != confirm {
        return SetPasswordResult::Invalid {
            message: PASSWORD_MISMATCH_TEXT.to_owned(),
        };
    }
    match auth.set_password(client, password, now_ms).await {
        Ok(()) => SetPasswordResult::Saved {
            message: PASSWORD_SAVED_TEXT.to_owned(),
        },
        Err(e) => SetPasswordResult::Failed {
            message: set_password_message(&e),
        },
    }
}

/// Quem está na página agora.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Who {
    /// Ninguém: a página mostra o formulário.
    Nobody,
    /// Já entrou (a sessão guardada vale, renovada se precisou). `email` pode faltar.
    LoggedIn { email: Option<String> },
    /// Há sessão guardada, mas a rede ou o servidor não deixaram renová-la
    /// agora: a página mostra o formulário e a sessão fica para depois.
    Unreachable,
}

/// A sessão de agora (`Auth::session`: renova se faltam menos de 90 segundos).
pub async fn who<T: Transport, S: SessionStorage>(
    auth: &Auth<S>,
    client: &Client<T>,
    now_ms: i64,
) -> Who {
    match auth.session(client, now_ms).await {
        Ok(s) => Who::LoggedIn {
            email: s.email().map(str::to_owned),
        },
        Err(NoSession::Unreachable) => Who::Unreachable,
        Err(_) => Who::Nobody,
    }
}

/// O que sair deu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SignOut {
    /// A sessão daqui acabou (o servidor confirmou ou já não a tinha).
    Done,
    /// A sessão daqui acabou, mas o servidor não confirmou (a rede caiu na
    /// hora): o aparelho está deslogado, o token antigo vale até vencer.
    DoneUnconfirmed,
    /// A sessão continua guardada: a renovação que sair pede falhou pela rede.
    Kept { message: String },
}

/// Sai (`signOut` global): avisa o servidor e apaga a sessão daqui.
pub async fn sign_out<T: Transport, S: SessionStorage>(
    auth: &Auth<S>,
    client: &Client<T>,
    now_ms: i64,
) -> SignOut {
    match auth.sign_out(client, now_ms).await {
        Ok(()) => SignOut::Done,
        Err(SignOutError::Request(_)) => SignOut::DoneUnconfirmed,
        Err(SignOutError::Session(NoSession::Unreachable)) => SignOut::Kept {
            message: SIGN_OUT_UNREACHABLE_TEXT.to_owned(),
        },
        // a renovação foi recusada ou a sessão guardada mudou: a daqui já não vale
        Err(SignOutError::Session(_)) => SignOut::Done,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_looks_like_an_email() {
        for ok in ["a@b.co", " ana@exemplo.com ", "a.b+c@sub.exemplo.com.br"] {
            assert!(email_is_plausible(ok), "{ok}");
        }
        for bad in [
            "",
            "   ",
            "ana",
            "ana@",
            "@exemplo.com",
            "ana@exemplo",
            "ana@@exemplo.com",
            "ana@exemplo.com@x",
            "ana @exemplo.com",
            "ana@.com",
            "ana@exemplo.",
            "ana@exemplo.com\n",
            "a\tb@exemplo.com",
        ] {
            // o espaço e o fim de linha nas bordas caem no `trim`; os de dentro, não
            let want = bad.trim() != bad && email_is_plausible(bad.trim());
            assert_eq!(email_is_plausible(bad), want, "{bad:?}");
        }
    }
}
