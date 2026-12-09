//! A página `mesas/` (Mesas / Fichas): as fichas do leitor de um lado e as mesas em que ele está do outro.
//!
//! Port do HTML fixo de `src/pages/mesas.astro` do site atual (fase 3, adiantado antes da tarefa formal). O
//! gerador escreve o título, o aviso de contas não configuradas, o "Carregando…", as duas abas do telefone, as
//! duas colunas com os títulos, o botão de novo personagem, os dois formulários e a linha de mensagem. As
//! listas, as contagens, as ações e a escolha da aba são da ilha que vem com a sessão (o pacote da conta,
//! carregado na abertura desta página; nada disso entra no pacote comum).
//!
//! Diferença de propósito: o site atual decide no navegador se as contas estão configuradas; aqui o gerador já
//! sabe (as duas variáveis de build que levam o endereço e a chave pública ao `<head>`), e a página sai com o
//! aviso à vista e o "Carregando…" escondido quando faltam.

use leptos::prelude::*;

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

/// `mesas/`. `accounts`: o build tem o endereço e a chave pública do Supabase.
#[component]
pub fn MesasPage(accounts: bool) -> impl IntoView {
    view! {
        <h1>{TITLE}</h1>

        <div id="setup" class="aviso" hidden=accounts>
            <strong>"Área de contas ainda não configurada."</strong>
            <p class="muted">"Falta ligar o Supabase. Veja " <code>"supabase/README.md"</code> "."</p>
        </div>

        <div id="carregando" class="muted" hidden=!accounts>"Carregando…"</div>

        <div id=CONTENT_ID hidden>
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
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn html(accounts: bool) -> String {
        let owner = Owner::new();
        owner.with(|| view! { <MesasPage accounts/> }.to_html())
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
        ] {
            assert!(h.contains(&format!("id=\"{id}\"")), "{id}");
        }
    }
}
