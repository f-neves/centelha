//! O que a página `entrar/` e o pacote da conta combinam: os `id` do HTML, os
//! `<meta>` da configuração e a chave do destino guardado.
//!
//! O gerador (`centelha-web`) desenha a página com estes nomes e um teste de lá
//! confere que cada um existe no HTML pronto.

/// O quadro da página; leva `data-base` com o caminho base do site (`/centelha/`).
pub const ROOT: &str = "entrar";
/// O formulário do e-mail.
pub const FORM: &str = "entrar-form";
/// O campo do e-mail.
pub const EMAIL: &str = "entrar-email";
/// O botão que pede o link.
pub const SEND: &str = "entrar-enviar";
/// O formulário do código que veio no mesmo e-mail do link.
pub const CODE_FORM: &str = "entrar-codigo-form";
/// O campo do código.
pub const CODE: &str = "entrar-codigo";
/// O botão que entra com o código.
pub const CODE_SEND: &str = "entrar-codigo-enviar";
/// A linha de aviso (`role="status"`): o link saiu, o erro, a espera.
pub const NOTICE: &str = "entrar-aviso";
/// O quadro de "você já entrou" (escondido até haver sessão).
pub const LOGGED: &str = "entrar-logado";
/// O e-mail da sessão, dentro do quadro de quem já entrou.
pub const LOGGED_EMAIL: &str = "entrar-logado-email";
/// O botão "Sair" do quadro de quem já entrou.
pub const SIGN_OUT: &str = "entrar-sair";

/// Todos, na ordem da página.
pub const ALL: [&str; 11] = [
    ROOT,
    FORM,
    EMAIL,
    SEND,
    CODE_FORM,
    CODE,
    CODE_SEND,
    NOTICE,
    LOGGED,
    LOGGED_EMAIL,
    SIGN_OUT,
];

/// O `<meta name>` do endereço do projeto Supabase (o mesmo que `centelha-web` escreve).
pub const META_URL: &str = "centelha-supabase-url";
/// O `<meta name>` da chave `anon` do projeto.
pub const META_ANON: &str = "centelha-supabase-anon";

/// A chave do `localStorage` onde o destino da entrada espera o link voltar. É
/// nova do Rust, com prefixo próprio (R26): o site atual não tem entrada por
/// link e não a lê.
pub const NEXT_KEY: &str = "centelha:entrar:proximo";

/// O texto do botão que pede o link.
pub const SEND_LABEL: &str = "Enviar o link";

/// O texto do botão que entra com o código.
pub const CODE_SEND_LABEL: &str = "Entrar com o código";
