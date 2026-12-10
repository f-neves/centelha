//! A página `mesas/` (Mesas / Fichas): as fichas do leitor de um lado e as mesas em que ele está do outro.
//!
//! Port do HTML fixo de `src/pages/mesas.astro` do site atual (fase 3, adiantado antes da tarefa formal). O
//! gerador escreve o título, o aviso de contas não configuradas, o "Carregando…", as duas abas do telefone, as
//! duas colunas com os títulos, o botão de novo personagem, os dois formulários e a linha de mensagem. As
//! listas, as contagens, as ações e a escolha da aba são da tela `centelha_telas::mesas`, que vem no pacote
//! da conta (`centelha-conta`, ADR 0009): o módulo desta página ([`mount_script`]) o carrega na abertura e
//! chama `conta_montar_mesas`. Nada disso entra no pacote comum.
//!
//! O site atual decide no navegador se as contas estão configuradas; aqui o módulo decide do mesmo jeito (pelos
//! `<meta>` do `<head>`), e o gerador já escreve o estado certo para quem está sem JavaScript: com as duas
//! variáveis de build que levam o endereço e a chave pública ao `<head>`, o "Carregando…"; sem elas, o aviso.

use leptos::prelude::*;

use super::{CONTA_PKG_NAME, FICHA_CARD_PKG_NAME};

/// O caminho da página.
pub const PATH: &str = "mesas";
/// O título.
pub const TITLE: &str = "Mesas / Fichas";
/// A descrição.
pub const DESCRIPTION: &str = "Suas mesas como mestre e como jogador, e suas fichas de personagem.";
/// O `id` do bloco que a ilha mostra depois de ler a sessão (as duas colunas e as abas).
pub const CONTENT_ID: &str = "mesas-conteudo";
/// A chave do navegador com a aba escolhida no telefone (`pers` ou `mesas`), a mesma do site atual (R26).
pub const TAB_KEY: &str = "centelha:mesas:aba";

/// O texto que troca o "Carregando…" quando o pacote da conta não carrega (rede, arquivo que falta): o site
/// atual ficava em "Carregando…" para sempre (regra 9).
pub const PACKAGE_FAILED_TEXT: &str =
    "Não deu para abrir a página. Recarregue para tentar de novo.";

/// O nome da função global que carrega o pacote da ficha resumida (`centelha-ficha-card`) e devolve o módulo
/// pronto. O módulo da página a define (o endereço do pacote é do gerador); a tela de `mesas/` a chama no
/// clique em "Ver ficha resumida", junto com a leitura da ficha. A mesma do `centelha_telas::mesas::CARD_LOADER`.
pub const CARD_LOADER: &str = "centelhaFichaCard";

/// O módulo da página. Com o Supabase configurado (os `<meta>` do `<head>`), esconde o aviso, mostra o
/// "Carregando…", carrega o pacote da conta (do mesmo domínio) e monta a tela com o caminho base; sem ele,
/// mostra o aviso e não carrega nada. A prova de hidratação põe a configuração ao servir a página.
///
/// O modal da ficha resumida fecha pelo fundo, pelo ✕ e por Esc. Diferença de propósito (acessibilidade,
/// tarefa 072): enquanto ele está aberto, o Tab fica dentro dele; ao fechar, o foco volta ao botão "Ver ficha
/// resumida" que o abriu (o site atual deixava o foco perdido no corpo da página).
#[must_use]
pub fn mount_script(base: &str) -> String {
    let url = format!("{base}pkg/{CONTA_PKG_NAME}.js");
    let card = format!("{base}pkg/{FICHA_CARD_PKG_NAME}.js");
    format!(
        "const modal = document.getElementById(\"fr-modal\");
let abriu = null;
document.addEventListener(\"click\", (e) => {{ const b = e.target.closest?.(\"[data-resumo]\"); if (b) abriu = b; }}, true);
const fechar = () => {{ modal.hidden = true; document.body.style.overflow = \"\"; if (abriu && abriu.isConnected) abriu.focus(); }};
modal.querySelectorAll(\"[data-fr-fechar]\").forEach((el) => el.addEventListener(\"click\", fechar));
document.addEventListener(\"keydown\", (e) => {{
  if (modal.hidden) return;
  if (e.key === \"Escape\") {{ fechar(); return; }}
  if (e.key !== \"Tab\") return;
  const alvos = [...modal.querySelectorAll(\"button, a[href], input, select, textarea, [tabindex]:not([tabindex='-1'])\")].filter((x) => !x.disabled);
  if (!alvos.length) return;
  const i = alvos.indexOf(document.activeElement);
  const proximo = e.shiftKey ? (i <= 0 ? alvos.length - 1 : i - 1) : (i < 0 || i === alvos.length - 1 ? 0 : i + 1);
  e.preventDefault();
  alvos[proximo].focus();
}});
let fichaCard = null;
globalThis.{CARD_LOADER} = () => (fichaCard ||= import(\"{card}\").then(async (m) => {{ await m.default(); return m; }}).catch((e) => {{ fichaCard = null; throw e; }}));
const setup = document.getElementById(\"setup\"), loading = document.getElementById(\"carregando\");
if (document.querySelector('meta[name=\"centelha-supabase-url\"]')) {{
  setup.hidden = true;
  loading.hidden = false;
  try {{
    const {{ default: init, conta_montar_mesas }} = await import(\"{url}\");
    await init();
    await conta_montar_mesas(\"{base}\");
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

/// `mesas/`. `accounts`: o build tem o endereço e a chave pública do Supabase.
#[component]
pub fn MesasPage(base: String, accounts: bool) -> impl IntoView {
    let script = mount_script(&base);
    view! {
        <h1>{TITLE}</h1>

        <div id="setup" class="aviso" hidden=accounts>
            <strong>"Área de contas ainda não configurada."</strong>
            <p class="muted">"Falta ligar o Supabase. Veja " <code>"supabase/README.md"</code> "."</p>
        </div>

        <div id="carregando" class="muted" hidden=!accounts>"Carregando…"</div>

        <div id=CONTENT_ID data-base=base hidden>
            <div class="mf-abas" role="tablist" aria-label="O que mostrar">
                <button type="button" role="tab" data-p="pers" id="mf-t-pers" aria-selected="true" aria-controls="mf-pers">
                    "Fichas " <span class="mf-n" id="mf-n-pers"></span>
                </button>
                <button type="button" role="tab" data-p="mesas" id="mf-t-mesas" aria-selected="false" aria-controls="mf-mesas" tabindex="-1">
                    "Mesas " <span class="mf-n" id="mf-n-mesas"></span>
                </button>
            </div>
            <div class="mesas-colunas">
                <div class="col-pers" id="mf-pers" role="tabpanel" aria-labelledby="mf-t-pers">
                    <section class="secao-fichas">
                        <div class="secao-cab">
                            <h2>"Personagens"</h2>
                            <button class="btn primary" id="novo-pers" type="button">"+ Novo Personagem"</button>
                        </div>
                        <div id="lista-pers"></div>
                    </section>
                </div>

                <div class="col-mesas" id="mf-mesas" role="tabpanel" aria-labelledby="mf-t-mesas">
                    <section class="secao-mesas">
                        <h2>"Mesas"</h2>
                        <div id="lista"></div>
                    </section>

                    <div class="acoes-mesa">
                        <form id="form-criar" class="painel">
                            <h2>"Criar mesa"</h2>
                            <p class="muted">"Você vira o " <strong>"mestre"</strong> " desta mesa."</p>
                            <label>"Nome da mesa"<input name="nome" required maxlength="80"/></label>
                            <label>"Descrição (opcional)"<input name="descricao" maxlength="200"/></label>
                            <button class="btn primary" type="submit">"Criar"</button>
                        </form>

                        <form id="form-entrar" class="painel">
                            <h2>"Entrar em uma mesa"</h2>
                            <p class="muted">"Use o " <strong>"código de convite"</strong> " que o mestre te passou."</p>
                            <label>"Código"<input name="codigo" class="mf-codigo" required maxlength="12"/></label>
                            <button class="btn primary" type="submit">"Entrar"</button>
                        </form>
                    </div>
                </div>
            </div>
            <p id="msg" class="msg" role="status" aria-live="polite"></p>
        </div>

        // O modal da ficha resumida (o FichaResumo.astro do site atual): nasce vazio, e o pacote
        // centelha_ficha_card o preenche no clique em "Ver ficha resumida".
        <div id="fr-modal" class="fr-modal" hidden role="dialog" aria-modal="true" aria-label="Ficha Resumida">
            <div class="fr-back" data-fr-fechar></div>
            <div class="fr-box">
                <button class="fr-x" type="button" data-fr-fechar aria-label="Fechar">"✕"</button>
                <div id="fr-body"></div>
            </div>
        </div>
        <script type="module" inner_html=script></script>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn html(accounts: bool) -> String {
        let owner = Owner::new();
        owner.with(|| view! { <MesasPage base="/centelha/".to_string() accounts/> }.to_html())
    }

    /// A etiqueta de abertura do elemento `id`.
    fn tag<'a>(h: &'a str, id: &str) -> &'a str {
        let a = h.find(&format!("id=\"{id}\"")).unwrap();
        let start = h[..a].rfind('<').unwrap();
        &h[start..a + h[a..].find('>').unwrap()]
    }

    #[test]
    fn without_accounts_the_notice_shows_and_nothing_loads() {
        let h = html(false);
        assert!(!tag(&h, "setup").contains(" hidden"), "{h}");
        assert!(tag(&h, "carregando").contains(" hidden"), "{h}");
    }

    #[test]
    fn with_accounts_it_waits_for_the_island() {
        let h = html(true);
        assert!(tag(&h, "setup").contains(" hidden"), "{h}");
        assert!(!tag(&h, "carregando").contains(" hidden"), "{h}");
    }

    #[test]
    fn the_module_mounts_the_screen_only_with_the_configuration() {
        let s = mount_script("/centelha/");
        assert!(
            s.contains("await import(\"/centelha/pkg/centelha_conta.js\")"),
            "{s}"
        );
        assert!(
            s.contains("await conta_montar_mesas(\"/centelha/\")"),
            "{s}"
        );
        let configured = s.find("centelha-supabase-url").unwrap();
        // a conta só carrega com a configuração (o carregador da ficha resumida, antes, só se define)
        assert!(configured < s.find("await import(").unwrap());
        assert!(s.contains(PACKAGE_FAILED_TEXT));
        assert!(html(true).contains("<script type=\"module\">const modal"));
        // o pacote da ficha resumida só pelo carregador global, no clique
        assert!(
            s.contains("import(\"/centelha/pkg/centelha_ficha_card.js\")"),
            "{s}"
        );
        assert!(s.contains(&format!("globalThis.{CARD_LOADER} = ")), "{s}");
    }

    #[test]
    fn the_content_starts_hidden_with_both_columns() {
        let h = html(false);
        assert!(tag(&h, CONTENT_ID).contains(" hidden"));
        for id in [
            "mf-pers",
            "mf-mesas",
            "lista-pers",
            "lista",
            "form-criar",
            "form-entrar",
            "msg",
            "fr-modal",
            "fr-body",
        ] {
            assert!(h.contains(&format!("id=\"{id}\"")), "{id}");
        }
    }
}
