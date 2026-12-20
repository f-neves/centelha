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
/// O formulário de entrar com e-mail e senha.
pub const PASSWORD_FORM: &str = "entrar-senha-form";
/// O campo do e-mail do formulário da senha.
pub const PASSWORD_EMAIL: &str = "entrar-senha-email";
/// O campo da senha.
pub const PASSWORD: &str = "entrar-senha";
/// O botão que entra com a senha.
pub const PASSWORD_SEND: &str = "entrar-senha-enviar";
/// O botão "Esqueci a senha" do formulário da senha: pede o link de entrada com o e-mail dele.
pub const FORGOT: &str = "entrar-esqueci";
/// O botão que mostra ou oculta a senha do formulário de entrar.
pub const PASSWORD_TOGGLE: &str = "entrar-senha-mostrar";
/// O formulário de criar conta (tarefa 134).
pub const SIGN_UP_FORM: &str = "entrar-cadastro-form";
/// O campo do nome da conta nova (vai ao `user_metadata.nome`, e dali ao perfil).
pub const SIGN_UP_NAME: &str = "entrar-cadastro-nome";
/// O erro do campo do nome (`aria-describedby` do campo).
pub const SIGN_UP_NAME_ERROR: &str = "entrar-cadastro-nome-erro";
/// O campo do e-mail da conta nova.
pub const SIGN_UP_EMAIL: &str = "entrar-cadastro-email";
/// O erro do campo do e-mail.
pub const SIGN_UP_EMAIL_ERROR: &str = "entrar-cadastro-email-erro";
/// O campo da senha da conta nova.
pub const SIGN_UP_PASSWORD: &str = "entrar-cadastro-senha";
/// O botão que mostra ou oculta a senha da conta nova.
pub const SIGN_UP_PASSWORD_TOGGLE: &str = "entrar-cadastro-senha-mostrar";
/// O erro do campo da senha.
pub const SIGN_UP_PASSWORD_ERROR: &str = "entrar-cadastro-senha-erro";
/// O campo que repete a senha da conta nova.
pub const SIGN_UP_CONFIRM: &str = "entrar-cadastro-confirma";
/// O botão que mostra ou oculta a repetição da senha.
pub const SIGN_UP_CONFIRM_TOGGLE: &str = "entrar-cadastro-confirma-mostrar";
/// O erro do campo que repete a senha.
pub const SIGN_UP_CONFIRM_ERROR: &str = "entrar-cadastro-confirma-erro";
/// O botão que cria a conta.
pub const SIGN_UP_SEND: &str = "entrar-cadastro-enviar";
/// A linha de aviso do formulário de criar conta (`role="status"`): a espera da confirmação, o erro.
pub const SIGN_UP_NOTICE: &str = "entrar-cadastro-aviso";
/// Os dois caminhos do e-mail que já tem conta (escondidos até lá): Entrar com senha e Esqueci a senha.
pub const SIGN_UP_REGISTERED: &str = "entrar-cadastro-ja-tem";
/// O botão que leva ao formulário de entrar com senha, com o e-mail preenchido.
pub const SIGN_UP_TO_SIGN_IN: &str = "entrar-cadastro-ir-entrar";
/// O botão que pede o link do Esqueci a senha para o mesmo e-mail.
pub const SIGN_UP_TO_FORGOT: &str = "entrar-cadastro-ir-esqueci";
/// O formulário do código que veio no mesmo e-mail do link. Fica escondido enquanto
/// o e-mail do Supabase não traz o código (o modelo só se edita com SMTP próprio).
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
/// O formulário de definir a senha, dentro do quadro de quem já entrou.
pub const SET_PASSWORD_FORM: &str = "entrar-nova-senha-form";
/// O e-mail da conta, escondido no formulário da senha nova (`autocomplete="username"`), para o
/// gerenciador de senhas guardar a senha com ele.
pub const SET_PASSWORD_USERNAME: &str = "entrar-nova-senha-email";
/// O campo da senha nova.
pub const NEW_PASSWORD: &str = "entrar-nova-senha";
/// O botão que mostra ou oculta a senha nova.
pub const NEW_PASSWORD_TOGGLE: &str = "entrar-nova-senha-mostrar";
/// O campo que repete a senha nova.
pub const NEW_PASSWORD_CONFIRM: &str = "entrar-nova-senha-confirma";
/// O botão que mostra ou oculta a repetição da senha nova.
pub const NEW_PASSWORD_CONFIRM_TOGGLE: &str = "entrar-nova-senha-confirma-mostrar";
/// O botão que salva a senha nova.
pub const SET_PASSWORD_SEND: &str = "entrar-nova-senha-salvar";
/// A linha de aviso do formulário da senha nova (`role="status"`).
pub const SET_PASSWORD_NOTICE: &str = "entrar-nova-senha-aviso";

/// Todos, na ordem da página.
pub const ALL: [&str; 41] = [
    ROOT,
    FORM,
    EMAIL,
    SEND,
    PASSWORD_FORM,
    PASSWORD_EMAIL,
    PASSWORD,
    PASSWORD_TOGGLE,
    PASSWORD_SEND,
    FORGOT,
    SIGN_UP_FORM,
    SIGN_UP_NAME,
    SIGN_UP_NAME_ERROR,
    SIGN_UP_EMAIL,
    SIGN_UP_EMAIL_ERROR,
    SIGN_UP_PASSWORD,
    SIGN_UP_PASSWORD_TOGGLE,
    SIGN_UP_PASSWORD_ERROR,
    SIGN_UP_CONFIRM,
    SIGN_UP_CONFIRM_TOGGLE,
    SIGN_UP_CONFIRM_ERROR,
    SIGN_UP_SEND,
    SIGN_UP_NOTICE,
    SIGN_UP_REGISTERED,
    SIGN_UP_TO_SIGN_IN,
    SIGN_UP_TO_FORGOT,
    CODE_FORM,
    CODE,
    CODE_SEND,
    NOTICE,
    LOGGED,
    LOGGED_EMAIL,
    SIGN_OUT,
    SET_PASSWORD_FORM,
    SET_PASSWORD_USERNAME,
    NEW_PASSWORD,
    NEW_PASSWORD_TOGGLE,
    NEW_PASSWORD_CONFIRM,
    NEW_PASSWORD_CONFIRM_TOGGLE,
    SET_PASSWORD_SEND,
    SET_PASSWORD_NOTICE,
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

/// O texto do botão que entra com a senha.
pub const PASSWORD_SEND_LABEL: &str = "Entrar";

/// O texto do botão que mostra a senha (ela está oculta).
pub const SHOW_PASSWORD_LABEL: &str = "Mostrar";
/// O texto do botão que oculta a senha (ela está à vista).
pub const HIDE_PASSWORD_LABEL: &str = "Ocultar";
/// O nome acessível do botão quando a senha está oculta.
pub const SHOW_PASSWORD_ARIA: &str = "Mostrar a senha";
/// O nome acessível do botão quando a senha está à vista.
pub const HIDE_PASSWORD_ARIA: &str = "Ocultar a senha";

/// O texto do botão "Esqueci a senha".
pub const FORGOT_LABEL: &str = "Esqueci a senha";

/// O texto do botão que salva a senha nova.
pub const SET_PASSWORD_LABEL: &str = "Salvar senha";

/// O texto do botão que cria a conta.
pub const SIGN_UP_LABEL: &str = "Criar conta";

/// O texto do botão que entra com o código.
pub const CODE_SEND_LABEL: &str = "Entrar com o código";
