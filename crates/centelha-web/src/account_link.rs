//! O link da conta no menu do site (tarefa 081, ADR 0009): "Entrar" para quem não tem sessão e, com
//! sessão, "Sair · nome". O gerador escreve o link; o que o transforma é `site/account.js`, que só
//! é um arquivo à parte (`assets/account.js`) que toda página carrega com `defer`; sem o Supabase
//! configurado na página (os `<meta>`), ele não faz nada.
//!
//! **Sem o cliente do Supabase no pacote comum.** O código da barra só lê o que a sessão deixou no
//! `localStorage` (a chave e o texto do `supabase-js` do site atual, R26) e não renova nem pergunta
//! ao servidor. Foi escrito em JavaScript depois da medida: a mesma lógica numa ilha do pacote comum
//! somava uns 3.400 B com gzip em todos os pacotes, o que passava do teto (relatório 081). O cliente
//! vive no pacote da conta (`centelha-conta`), que só é baixado no clique em "Sair" ou na página
//! `entrar/` (o estudo 077b: segundo pacote sob demanda).
//!
//! A guarda de rota (`exigirLogin` do site atual): a página que leva `<meta name="centelha-exige-login">`
//! manda quem não tem sessão para `entrar/?proximo=<a página>`. As páginas protegidas estão em
//! `site::LOGIN_REQUIRED` (nenhuma ainda: as da fase 3 entram ali).

use leptos::prelude::*;

/// O `id` do link da conta no menu.
pub const LINK_ID: &str = "auth-link";
/// O `<meta name>` que marca a página que exige login (`exigirLogin` do site atual).
pub const REQUIRE_LOGIN_META: &str = "centelha-exige-login";
/// A marca do link da conta (`data-conta="barra"`): a prova de hidratação o tira da comparação do texto
/// com e sem JavaScript e o confere à parte (com sessão o script acrescenta `data-sessao`).
pub const BAR_MARK: &str = "barra";
/// O `<meta name>` com o endereço do pacote da conta (o gerador o escreve junto com as do Supabase).
pub const CONTA_META: &str = "centelha-conta-pkg";
/// O texto do link sem sessão.
pub const SIGN_IN_LABEL: &str = "Entrar";

/// O link "Entrar" do menu, como o gerador o escreve: o endereço de `entrar/` em `href` e o caminho
/// base em `data-base` (que o script usa para voltar ao início depois de sair).
#[component]
pub fn AuthLink(base: String, href: String) -> impl IntoView {
    view! {
        <a id=LINK_ID href=href data-base=base data-conta=BAR_MARK>
            <span class="num">"◆"</span>
            <span class="auth-label">{SIGN_IN_LABEL}</span>
        </a>
    }
}
