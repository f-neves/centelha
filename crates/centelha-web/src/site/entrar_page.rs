//! A página `entrar/` (tarefa 081): a entrada **por link no e-mail** (R41) ou **com e-mail e senha**
//! (pedido do autor de 15/12/2026, com o "Esqueci a senha" e o Mostrar/Ocultar de cada senha), e, para
//! quem já entrou, o formulário que define a senha. Quem não tem conta a cria ali mesmo (tarefa 134: nome, e-mail
//! e senha duas vezes; o cadastro é aberto, R65). O
//! formulário do código do mesmo e-mail fica no HTML, escondido: volta quando houver SMTP próprio
//! (sem ele o Supabase não deixa pôr o código no modelo do e-mail).
//!
//! O gerador desenha a casca inteira (o aviso de configuração, o formulário e o quadro de quem já entrou); o
//! pacote da conta (`centelha-conta`, sem Leptos) é carregado por um `<script type="module">` desta
//! página e a liga: lê o retorno do link, mostra quem já entrou ou deixa o formulário pedir o link.
//! O pacote comum, que todas as páginas baixam, não leva o cliente do Supabase.
//!
//! Como no atual, o HTML sai com o aviso de configuração escondido e o formulário à vista; o módulo os
//! troca quando falta a configuração. Um teste confere que os `id` de `centelha_conta_api::ids` existem
//! no HTML pronto.

use leptos::prelude::*;

use super::CONTA_PKG_NAME;
use super::nav;

/// O caminho da página, sem o caminho base.
pub const PATH: &str = "entrar";

/// O título da página.
pub const TITLE: &str = "Entrar";

/// O `id` de cada peça da página, na ordem em que aparecem.
pub mod ids {
    pub const ROOT: &str = "entrar";
    pub const FORM: &str = "entrar-form";
    pub const EMAIL: &str = "entrar-email";
    pub const SEND: &str = "entrar-enviar";
    pub const PASSWORD_FORM: &str = "entrar-senha-form";
    pub const PASSWORD_EMAIL: &str = "entrar-senha-email";
    pub const PASSWORD: &str = "entrar-senha";
    pub const PASSWORD_SEND: &str = "entrar-senha-enviar";
    pub const FORGOT: &str = "entrar-esqueci";
    pub const SIGN_UP_FORM: &str = "entrar-cadastro-form";
    pub const SIGN_UP_NAME: &str = "entrar-cadastro-nome";
    pub const SIGN_UP_NAME_ERROR: &str = "entrar-cadastro-nome-erro";
    pub const SIGN_UP_EMAIL: &str = "entrar-cadastro-email";
    pub const SIGN_UP_EMAIL_ERROR: &str = "entrar-cadastro-email-erro";
    pub const SIGN_UP_PASSWORD: &str = "entrar-cadastro-senha";
    pub const SIGN_UP_PASSWORD_TOGGLE: &str = "entrar-cadastro-senha-mostrar";
    pub const SIGN_UP_PASSWORD_ERROR: &str = "entrar-cadastro-senha-erro";
    pub const SIGN_UP_CONFIRM: &str = "entrar-cadastro-confirma";
    pub const SIGN_UP_CONFIRM_TOGGLE: &str = "entrar-cadastro-confirma-mostrar";
    pub const SIGN_UP_CONFIRM_ERROR: &str = "entrar-cadastro-confirma-erro";
    pub const SIGN_UP_SEND: &str = "entrar-cadastro-enviar";
    pub const SIGN_UP_NOTICE: &str = "entrar-cadastro-aviso";
    pub const SIGN_UP_REGISTERED: &str = "entrar-cadastro-ja-tem";
    pub const SIGN_UP_TO_SIGN_IN: &str = "entrar-cadastro-ir-entrar";
    pub const SIGN_UP_TO_FORGOT: &str = "entrar-cadastro-ir-esqueci";
    pub const PASSWORD_TOGGLE: &str = "entrar-senha-mostrar";
    pub const CODE_FORM: &str = "entrar-codigo-form";
    pub const CODE: &str = "entrar-codigo";
    pub const CODE_SEND: &str = "entrar-codigo-enviar";
    pub const NOTICE: &str = "entrar-aviso";
    pub const LOGGED: &str = "entrar-logado";
    pub const LOGGED_EMAIL: &str = "entrar-logado-email";
    pub const SIGN_OUT: &str = "entrar-sair";
    pub const SET_PASSWORD_FORM: &str = "entrar-nova-senha-form";
    pub const SET_PASSWORD_USERNAME: &str = "entrar-nova-senha-email";
    pub const NEW_PASSWORD: &str = "entrar-nova-senha";
    pub const NEW_PASSWORD_TOGGLE: &str = "entrar-nova-senha-mostrar";
    pub const NEW_PASSWORD_CONFIRM: &str = "entrar-nova-senha-confirma";
    pub const NEW_PASSWORD_CONFIRM_TOGGLE: &str = "entrar-nova-senha-confirma-mostrar";
    pub const SET_PASSWORD_SEND: &str = "entrar-nova-senha-salvar";
    pub const SET_PASSWORD_NOTICE: &str = "entrar-nova-senha-aviso";
}

/// O módulo da página. Sem os `<meta>` do Supabase, mostra o aviso e esconde o formulário.
/// Com a configuração, mostra o formulário e liga o pacote da conta (do mesmo domínio).
#[must_use]
pub fn mount_script(base: &str) -> String {
    let url = format!("{base}pkg/{CONTA_PKG_NAME}.js");
    format!(
        "const configured = !!document.querySelector('meta[name=\"centelha-supabase-url\"]');
document.getElementById(\"auth-setup\").hidden = configured;
document.getElementById(\"auth-forms\").hidden = !configured;
if (configured) {{
  const {{ default: init, conta_montar_entrada }} = await import(\"{url}\");
  await init();
  await conta_montar_entrada();
}}"
    )
}

#[component]
pub fn EntrarPage(base: String) -> impl IntoView {
    let to_tables = nav::url(&base, "mesas");
    let script = mount_script(&base);
    view! {
        <div class="entrar" id=ids::ROOT data-base=base>
            <h1>{TITLE}</h1>
            <div id="auth-setup" class="aviso" hidden>
                <strong>"Área de contas ainda não configurada."</strong>
                <p class="muted">"Falta ligar o Supabase (banco + login). Veja " <code>"supabase/README.md"</code> " no projeto."</p>
            </div>
            <div class="entrar-logado" id=ids::LOGGED hidden>
                <p>"Você já entrou como " <b id=ids::LOGGED_EMAIL></b>"."</p>
                <p>
                    <button type="button" class="btn" id=ids::SIGN_OUT>"Sair"</button>
                    " "
                    <a href=to_tables>"Ir para Mesas / Fichas"</a>
                </p>
                <SetPasswordForm/>
            </div>
            <div id="auth-forms">
                <form class="entrar-form" id=ids::FORM novalidate>
                    <p>
                        "Escreva o e-mail da sua conta. Enviamos um link que entra direto: "
                        "abra o e-mail neste aparelho e clique nele. O link vale uma vez só."
                    </p>
                    <p>
                        <label for=ids::EMAIL>"E-mail"</label>
                        <input
                            type="email"
                            id=ids::EMAIL
                            name="email"
                            autocomplete="email"
                            inputmode="email"
                            spellcheck="false"
                            required
                        />
                    </p>
                    <p><button type="submit" class="btn" id=ids::SEND>"Enviar o link"</button></p>
                    <p class="muted">
                        "A entrada por link vale só para contas que já existem; ela não cria conta."
                    </p>
                </form>
                <PasswordForm/>
                <SignUpForm/>
                <CodeForm/>
                <p class="entrar-aviso" id=ids::NOTICE role="status"></p>
            </div>
        </div>
        <script type="module" inner_html=script></script>
    }
}

/// A seção "Senha" do quadro de quem já entrou: a senha nova, duas vezes.
#[component]
fn SetPasswordForm() -> impl IntoView {
    view! {
        <form class="entrar-form" id=ids::SET_PASSWORD_FORM novalidate>
            <h2>"Senha"</h2>
            <p>"Com a senha, você entra em qualquer aparelho sem precisar do link."</p>
            // o e-mail da conta, para o gerenciador de senhas guardar a senha nova com ele (o módulo o preenche)
            <input
                type="email"
                id=ids::SET_PASSWORD_USERNAME
                name="email"
                autocomplete="username"
                hidden
                readonly
            />
            <p>
                <label for=ids::NEW_PASSWORD>"Senha nova"</label>
                <span class="senha-campo">
                    <input
                        type="password"
                        id=ids::NEW_PASSWORD
                        name="nova-senha"
                        autocomplete="new-password"
                        minlength="6"
                    />
                    <ShowPassword id=ids::NEW_PASSWORD_TOGGLE field=ids::NEW_PASSWORD/>
                </span>
            </p>
            <p>
                <label for=ids::NEW_PASSWORD_CONFIRM>"Repita a senha nova"</label>
                <span class="senha-campo">
                    <input
                        type="password"
                        id=ids::NEW_PASSWORD_CONFIRM
                        name="nova-senha-confirma"
                        autocomplete="new-password"
                        minlength="6"
                    />
                    <ShowPassword
                        id=ids::NEW_PASSWORD_CONFIRM_TOGGLE
                        field=ids::NEW_PASSWORD_CONFIRM
                    />
                </span>
            </p>
            <p><button type="submit" class="btn" id=ids::SET_PASSWORD_SEND>"Salvar senha"</button></p>
            <p class="entrar-aviso" id=ids::SET_PASSWORD_NOTICE role="status"></p>
        </form>
    }
}

/// O botão que mostra ou oculta a senha do campo `field` (o módulo da conta troca o `type` do campo).
#[component]
fn ShowPassword(id: &'static str, field: &'static str) -> impl IntoView {
    view! {
        <button
            type="button"
            class="btn senha-mostrar"
            id=id
            aria-controls=field
            aria-pressed="false"
            aria-label="Mostrar a senha"
        >
            "Mostrar"
        </button>
    }
}

/// Entrar com e-mail e senha.
#[component]
fn PasswordForm() -> impl IntoView {
    view! {
        <form class="entrar-form" id=ids::PASSWORD_FORM novalidate>
            <h2>"Entrar com senha"</h2>
            <p class="muted">
                "Para quem já definiu uma senha. A senha se define nesta página, depois de entrar pelo link."
            </p>
            <p>
                <label for=ids::PASSWORD_EMAIL>"E-mail"</label>
                <input
                    type="email"
                    id=ids::PASSWORD_EMAIL
                    name="email"
                    autocomplete="username"
                    inputmode="email"
                    spellcheck="false"
                />
            </p>
            <p>
                <label for=ids::PASSWORD>"Senha"</label>
                <span class="senha-campo">
                    <input
                        type="password"
                        id=ids::PASSWORD
                        name="senha"
                        autocomplete="current-password"
                    />
                    <ShowPassword id=ids::PASSWORD_TOGGLE field=ids::PASSWORD/>
                </span>
            </p>
            <p>
                <button type="submit" class="btn" id=ids::PASSWORD_SEND>"Entrar"</button>
                " "
                <button type="button" class="btn" id=ids::FORGOT>"Esqueci a senha"</button>
            </p>
            <p class="muted">
                "Esqueceu a senha? Escreva o e-mail acima e toque em Esqueci a senha: enviamos o link de "
                "entrada, e, já logado, você define a senha nova nesta página."
            </p>
        </form>
    }
}

/// Criar conta (tarefa 134): nome, e-mail, a senha duas vezes. Com a confirmação de e-mail do projeto ligada, a
/// conta espera o link; desligada, já entra. O e-mail que já tem conta mostra os dois caminhos (Entrar com senha
/// e Esqueci a senha).
#[component]
fn SignUpForm() -> impl IntoView {
    view! {
        <form class="entrar-form" id=ids::SIGN_UP_FORM novalidate>
            <h2>"Criar conta"</h2>
            <p class="muted">
                "Para quem ainda não tem conta. O nome é o que aparece para a mesa; dá para trocar depois."
            </p>
            <p>
                <label for=ids::SIGN_UP_NAME>"Nome"</label>
                <input
                    type="text"
                    id=ids::SIGN_UP_NAME
                    name="nome"
                    autocomplete="name"
                    spellcheck="false"
                    aria-describedby=ids::SIGN_UP_NAME_ERROR
                />
                <span class="entrar-erro" id=ids::SIGN_UP_NAME_ERROR hidden></span>
            </p>
            <p>
                <label for=ids::SIGN_UP_EMAIL>"E-mail"</label>
                <input
                    type="email"
                    id=ids::SIGN_UP_EMAIL
                    name="email"
                    autocomplete="email"
                    spellcheck="false"
                    aria-describedby=ids::SIGN_UP_EMAIL_ERROR
                />
                <span class="entrar-erro" id=ids::SIGN_UP_EMAIL_ERROR hidden></span>
            </p>
            <p>
                <label for=ids::SIGN_UP_PASSWORD>"Senha (pelo menos 6 caracteres)"</label>
                <span class="senha-campo">
                    <input
                        type="password"
                        id=ids::SIGN_UP_PASSWORD
                        name="senha-nova"
                        autocomplete="new-password"
                        spellcheck="false"
                        aria-describedby=ids::SIGN_UP_PASSWORD_ERROR
                    />
                    <ShowPassword id=ids::SIGN_UP_PASSWORD_TOGGLE field=ids::SIGN_UP_PASSWORD/>
                </span>
                <span class="entrar-erro" id=ids::SIGN_UP_PASSWORD_ERROR hidden></span>
            </p>
            <p>
                <label for=ids::SIGN_UP_CONFIRM>"Repita a senha"</label>
                <span class="senha-campo">
                    <input
                        type="password"
                        id=ids::SIGN_UP_CONFIRM
                        name="senha-nova-confirma"
                        autocomplete="new-password"
                        spellcheck="false"
                        aria-describedby=ids::SIGN_UP_CONFIRM_ERROR
                    />
                    <ShowPassword id=ids::SIGN_UP_CONFIRM_TOGGLE field=ids::SIGN_UP_CONFIRM/>
                </span>
                <span class="entrar-erro" id=ids::SIGN_UP_CONFIRM_ERROR hidden></span>
            </p>
            <p><button type="submit" class="btn" id=ids::SIGN_UP_SEND>"Criar conta"</button></p>
            <p class="entrar-aviso" id=ids::SIGN_UP_NOTICE role="status"></p>
            <p id=ids::SIGN_UP_REGISTERED hidden>
                <button type="button" class="btn" id=ids::SIGN_UP_TO_SIGN_IN>"Entrar com senha"</button>
                " "
                <button type="button" class="btn" id=ids::SIGN_UP_TO_FORGOT>"Esqueci a senha"</button>
            </p>
        </form>
    }
}

/// O código do mesmo e-mail do link, escondido: volta quando houver SMTP próprio (sem ele, o modelo do
/// e-mail não traz o código).
#[component]
fn CodeForm() -> impl IntoView {
    view! {
        <form class="entrar-form" id=ids::CODE_FORM novalidate hidden>
            <p>
                <label for=ids::CODE>"Ou digite o código que veio no mesmo e-mail"</label>
                <input
                    type="text"
                    id=ids::CODE
                    name="codigo"
                    autocomplete="one-time-code"
                    inputmode="numeric"
                    maxlength="14"
                    spellcheck="false"
                />
            </p>
            <p class="muted">
                "Serve para entrar quando o e-mail está em outro aparelho: escreva o seu e-mail acima e o código aqui."
            </p>
            <p><button type="submit" class="btn" id=ids::CODE_SEND>"Entrar com o código"</button></p>
        </form>
    }
}
