//! A página `entrar/` (tarefa 081): a entrada **por link no e-mail** (R41), sem senha, ou pelo
//! código que vem no mesmo e-mail, para quem não abre o link no aparelho onde quer entrar.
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
    pub const CODE_FORM: &str = "entrar-codigo-form";
    pub const CODE: &str = "entrar-codigo";
    pub const CODE_SEND: &str = "entrar-codigo-enviar";
    pub const NOTICE: &str = "entrar-aviso";
    pub const LOGGED: &str = "entrar-logado";
    pub const LOGGED_EMAIL: &str = "entrar-logado-email";
    pub const SIGN_OUT: &str = "entrar-sair";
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
            </div>
            <div id="auth-forms">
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
                    <p class="muted">
                        "A entrada por link vale só para contas que já existem; ela não cria conta."
                    </p>
                </form>
                <form class="entrar-form" id=ids::CODE_FORM novalidate>
                    <p>
                        <label for=ids::CODE>"Ou digite o código que veio no mesmo e-mail"</label>
                        <input
                            type="text"
                            id=ids::CODE
                            name="codigo"
                            autocomplete="one-time-code"
                            inputmode="numeric"
                            pattern="[0-9 -]*"
                            maxlength="14"
                            spellcheck="false"
                        />
                    </p>
                    <p class="muted">
                        "Serve para entrar quando o e-mail está em outro aparelho: escreva o seu e-mail acima e o código aqui."
                    </p>
                    <p><button type="submit" class="btn" id=ids::CODE_SEND>"Entrar com o código"</button></p>
                </form>
                <p class="entrar-aviso" id=ids::NOTICE role="status"></p>
            </div>
        </div>
        <script type="module" inner_html=script></script>
    }
}
