//! O link da conta no menu do site (tarefa 081, ADR 0009): "Entrar" para quem não tem sessão e, com
//! sessão, "Sair · nome". O gerador escreve o link; o que o transforma é `site/account.js`, que só
//! entra na página quando o site tem o Supabase configurado.
//!
//! **Sem o cliente do Supabase no pacote comum.** O código da barra só lê o que a sessão deixou no
//! `localStorage` (a chave e o texto do `supabase-js` do site atual, R26) e não renova nem pergunta
//! ao servidor. Foi escrito em JavaScript depois da medida: a mesma lógica numa ilha do pacote comum
//! somava uns 3.400 B com gzip em todos os pacotes, o que passava do teto (relatório 081). O cliente
//! vive no pacote da conta (`centelha-conta`), que só é baixado no clique em "Sair" ou na página
//! `entrar/` (o estudo 077b: segundo pacote sob demanda).
//!
//! A guarda de rota (`exigirLogin` do site atual): qualquer elemento com `data-exigir-login` na página
//! manda quem não tem sessão para `entrar/?proximo=<a página>`.

use leptos::prelude::*;

/// O `id` do link da conta no menu.
pub const LINK_ID: &str = "auth-link";
/// O atributo que uma página usa para exigir login (`exigirLogin` do site atual).
pub const REQUIRE_LOGIN_ATTR: &str = "data-exigir-login";
/// O `<meta name>` com o endereço do pacote da conta (o gerador o escreve junto com as do Supabase).
pub const CONTA_META: &str = "centelha-conta-pkg";
/// O texto do link sem sessão.
pub const SIGN_IN_LABEL: &str = "Entrar";

/// O link "Entrar" do menu, como o gerador o escreve: o endereço de `entrar/` em `href` e o caminho
/// base em `data-base` (que o script usa para voltar ao início depois de sair).
#[component]
pub fn AuthLink(base: String, href: String) -> impl IntoView {
    view! {
        <a id=LINK_ID href=href data-base=base>
            <span class="num">"◆"</span>
            <span class="auth-label">{SIGN_IN_LABEL}</span>
        </a>
    }
}
