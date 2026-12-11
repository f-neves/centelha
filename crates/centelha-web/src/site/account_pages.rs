//! As páginas `conta/` (Minha Conta, F2) e `admin/` (Administração, F11), tarefa 106.
//!
//! Port do HTML fixo de `src/pages/conta.astro` e `src/pages/admin.astro` do site atual (05ec83bc), sem a parte da
//! senha (R41). O gerador escreve o título, o aviso de contas não configuradas, o "Carregando…" e os blocos que a
//! tela mostra; o que muda com a sessão é das telas `centelha_telas::conta` e `centelha_telas::admin`, no pacote
//! da conta (`centelha-conta`, ADR 0009), que o módulo de cada página carrega na abertura. As duas exigem login
//! (`site::LOGIN_REQUIRED`) e ficam fora da busca.
//!
//! Diferenças de propósito: "Você entrou como" no lugar de "Conectada como"; a descrição de `conta/` sem a troca
//! de senha; o link "Administração" mora em `conta/` e não no menu (o atual chamava o `eh_admin` em toda página
//! para acender o "Admin" do menu, `Base.astro` l. 233 e 373-378).

use leptos::prelude::*;

use super::CONTA_PKG_NAME;

/// O caminho de `conta/`.
pub const ACCOUNT_PATH: &str = "conta";
/// O título de `conta/`.
pub const ACCOUNT_TITLE: &str = "Minha Conta";
/// A descrição de `conta/` (a do atual falava em trocar a senha).
pub const ACCOUNT_DESCRIPTION: &str = "Gerencie sua conta: excluir a conta e os dados dela.";

/// O caminho de `admin/`.
pub const ADMIN_PATH: &str = "admin";
/// O título de `admin/`.
pub const ADMIN_TITLE: &str = "Administração";
/// A descrição de `admin/`.
pub const ADMIN_DESCRIPTION: &str = "Painel do administrador: contas.";

/// O texto que troca o "Carregando…" quando o pacote da conta não carrega (o atual ficava em "Carregando…").
pub const PACKAGE_FAILED_TEXT: &str =
    "Não deu para abrir a página. Recarregue para tentar de novo.";

/// O módulo de uma das duas páginas: com o Supabase configurado (os `<meta>` do `<head>`), esconde o aviso, mostra
/// o "Carregando…", carrega o pacote da conta e chama `entry` com o caminho base; sem ele, mostra o aviso.
fn mount_script(base: &str, entry: &str) -> String {
    let url = format!("{base}pkg/{CONTA_PKG_NAME}.js");
    format!(
        "const setup = document.getElementById(\"setup\"), loading = document.getElementById(\"carregando\");
if (document.querySelector('meta[name=\"centelha-supabase-url\"]')) {{
  setup.hidden = true;
  loading.hidden = false;
  try {{
    const m = await import(\"{url}\");
    await m.default();
    await m.{entry}(\"{base}\");
  }} catch (e) {{
    loading.textContent = \"{PACKAGE_FAILED_TEXT}\";
    loading.classList.add(\"erro\");
  }}
}} else {{
  loading.hidden = true;
  setup.hidden = false;
}}"
    )
}

/// O módulo de `conta/`.
#[must_use]
pub fn account_script(base: &str) -> String {
    mount_script(base, "conta_montar_conta")
}

/// O módulo de `admin/`.
#[must_use]
pub fn admin_script(base: &str) -> String {
    mount_script(base, "conta_montar_admin")
}

/// O aviso de contas não configuradas, igual nas duas páginas.
#[component]
fn Setup(accounts: bool) -> impl IntoView {
    view! {
        <div id="setup" class="aviso" hidden=accounts>
            <strong>"Área de contas ainda não configurada."</strong>
            <p class="muted">"Falta ligar o Supabase. Veja " <code>"supabase/README.md"</code> "."</p>
        </div>
    }
}

/// `conta/`. `base`: o caminho-base do site; `accounts`: o build tem o endereço e a chave pública do Supabase.
#[component]
pub fn AccountPage(base: String, accounts: bool) -> impl IntoView {
    let script = account_script(&base);
    let admin = base + ADMIN_PATH + "/";
    view! {
        <h1>{ACCOUNT_TITLE}</h1>
        <Setup accounts/>
        <div id="carregando" class="muted" hidden=!accounts>"Carregando…"</div>

        <div id="pg" class="conta-pg" hidden>
            <p class="muted">"Você entrou como " <strong id="conta-email"></strong> "."</p>
            <p id="conta-admin" hidden><a href=admin>"Administração"</a></p>

            <section class="painel perigo-painel">
                <h2>"Excluir minha conta"</h2>
                <p class="muted">"Apaga sua conta e tudo ligado a ela (personagens, participação em mesas). Se você for mestre de alguma mesa, ela também é removida. Não dá para desfazer."</p>
                <button type="button" class="btn perigo" id="btn-excluir">"Excluir minha conta"</button>
                <span id="msg-excluir" class="msg" role="status" aria-live="polite"></span>
            </section>
        </div>
        <script type="module" inner_html=script></script>
    }
}

/// `admin/`.
#[component]
#[expect(
    clippy::needless_pass_by_value,
    reason = "componente do Leptos: as props chegam por valor"
)]
pub fn AdminPage(base: String, accounts: bool) -> impl IntoView {
    let script = admin_script(&base);
    view! {
        <h1>{ADMIN_TITLE}</h1>
        <Setup accounts/>
        <div id="carregando" class="muted" hidden=!accounts>"Carregando…"</div>
        <div id="negado" class="aviso" hidden>
            <strong>"Acesso restrito."</strong>
            <p class="muted">"Esta área é só para administradores."</p>
        </div>

        <div id="pg" class="admin-pg" hidden>
            <p class="muted">"Todas as contas do sistema. Cuidado: excluir uma conta apaga os dados dela."</p>
            <div class="tabela-wrap"><table id="contas-tab" class="contas-tab"></table></div>
        </div>
        <script type="module" inner_html=script></script>
    }
}
