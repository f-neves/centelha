//! A página `entrar/` (tarefa 081): a entrada **por link no e-mail** (R41), sem senha.
//!
//! O gerador desenha a casca inteira (o texto, o formulário, o quadro de quem já entrou, escondido); o
//! pacote da conta (`centelha-conta`, sem Leptos) é carregado por um `<script type="module">` desta
//! página e a liga: lê o retorno do link, mostra quem já entrou ou deixa o formulário pedir o link.
//! O pacote comum, que todas as páginas baixam, não leva o cliente do Supabase.
//!
//! Sem WebAssembly a página tem o texto inteiro e o formulário parado. Os `id` são os de
//! `centelha_conta_api::ids`; um teste confere que todos existem no HTML pronto.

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
    pub const NOTICE: &str = "entrar-aviso";
    pub const LOGGED: &str = "entrar-logado";
    pub const LOGGED_EMAIL: &str = "entrar-logado-email";
    pub const SIGN_OUT: &str = "entrar-sair";
}

/// O módulo da página. Sem o Supabase configurado (os `<meta>` do `<head>`), só impede o envio do
/// formulário e não carrega nada: o texto da página não muda. Com ele, carrega o pacote da conta (do mesmo
/// domínio) e o liga. A prova de hidratação põe a configuração ao servir a página.
#[must_use]
pub fn mount_script(base: &str) -> String {
    let url = format!("{base}pkg/{CONTA_PKG_NAME}.js");
    format!(
        "if (document.querySelector('meta[name=\"centelha-supabase-url\"]')) {{\n  const {{ default: init, conta_montar_entrada }} = await import(\"{url}\");\n  await init();\n  await conta_montar_entrada();\n}} else {{\n  document.getElementById(\"{form}\").addEventListener(\"submit\", (e) => e.preventDefault());\n}}",
        form = ids::FORM
    )
}

#[component]
pub fn EntrarPage(base: String) -> impl IntoView {
    let to_tables = nav::url(&base, "mesas");
    let script = mount_script(&base);
    view! {
        <div class="entrar" id=ids::ROOT data-base=base>
            <h1>{TITLE}</h1>
            <div class="entrar-logado" id=ids::LOGGED hidden>
                <p>"Você já entrou como " <b id=ids::LOGGED_EMAIL></b>"."</p>
                <p>
                    <button type="button" class="btn" id=ids::SIGN_OUT>"Sair"</button>
                    " "
                    <a href=to_tables>"Ir para Mesas / Fichas"</a>
                </p>
            </div>
            <form class="entrar-form" id=ids::FORM novalidate>
                <p>
                    "Escreva o e-mail da sua conta. Enviamos um link que entra direto, sem senha: "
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
            </form>
            <p class="entrar-aviso" id=ids::NOTICE role="status"></p>
            <p class="muted">
                "A entrada por link vale só para contas que já existem; ela não cria conta."
            </p>
        </div>
        <script type="module" inner_html=script></script>
    }
}
