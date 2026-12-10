//! As páginas da mesa (`mesa`, `mesa/grupo`, `mesa/criaturas`, `mesa/diario` e `mesa/arquivos`; F5, F7, F10 e F9): o cabeçalho da mesa e a barra de abas,
//! com o corpo de cada aba vazio até a fatia dela (o Grupo na F6, o Escudo na F8). As Criaturas (F7), o Diário (F10) e os Arquivos (F9) já
//! têm o seu.
//!
//! Port do HTML fixo do `MesaCab.astro` do site atual: o aviso de contas não configuradas, o "Carregando a mesa…",
//! a linha do erro, a barra (voltar, nome, papel, descrição, convite, editar, sair) e as abas. Quem preenche é a
//! tela `centelha_telas::mesa`, que vem no pacote da conta (`centelha-conta`, ADR 0009) ou, na aba Criaturas, no
//! pacote dela (`centelha-criaturas`, ADR 0010): o módulo da página ([`mount_script`]) carrega o pacote da aba na
//! abertura e chama a entrada dele com a aba. Nada disso entra no pacote comum.
//!
//! A barra só mostra as abas que já têm página no site em Rust ([`PAGES`]); as outras entram com as fatias
//! delas. As páginas respondem em `mesa?id=`, `mesa/grupo?id=`, `mesa/criaturas?id=`, `mesa/diario?id=` e `mesa/arquivos?id=`, sem barra final, que são os endereços que
//! `mesas/` escreve.

use leptos::prelude::*;

use super::{CONTA_PKG_NAME, CRIATURAS_PKG_NAME};

/// As abas que já têm página, na ordem do site atual (`mesa-abas.ts`; o teste confere contra a referência de
/// paridade, `tests/parity/table-open.json`). A tela recebe todas do `centelha-supabase` e preenche as que achar
/// na barra.
pub const PAGES: [TablePage; 5] = [
    TablePage {
        tab: "escudo",
        path: "mesa",
        title: "Mesa",
        description: "Escudo do Mestre: o painel da campanha.",
        name: "Escudo",
        icon: "◈",
        hint: "Painel rápido da campanha",
        master_only: true,
    },
    TablePage {
        tab: "grupo",
        path: "mesa/grupo",
        title: "Grupo",
        description: "Os personagens da mesa: fichas, passivos e aprovação.",
        name: "Grupo",
        icon: "☗",
        hint: "Personagens, membros e aprovação de fichas",
        master_only: false,
    },
    TablePage {
        tab: "criaturas",
        path: "mesa/criaturas",
        title: "Criaturas",
        description: "O bestiário desta campanha.",
        name: "Criaturas",
        icon: "☠",
        hint: "O bestiário desta campanha",
        master_only: false,
    },
    TablePage {
        tab: "diario",
        path: "mesa/diario",
        title: "Diário",
        description: "Sessões e anotações da campanha.",
        name: "Diário",
        icon: "✎",
        hint: "Sessões e anotações",
        master_only: false,
    },
    TablePage {
        tab: "arquivos",
        path: "mesa/arquivos",
        title: "Arquivos",
        description: "Handouts, documentos e links da mesa.",
        name: "Arquivos",
        icon: "⛁",
        hint: "Handouts e documentos",
        master_only: false,
    },
];

/// Uma página da mesa e a aba dela.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TablePage {
    /// O nome interno da aba (o que a página passa ao abrir).
    pub tab: &'static str,
    /// O caminho (o `slug` da aba).
    pub path: &'static str,
    pub title: &'static str,
    pub description: &'static str,
    /// O nome, o ícone e a dica do botão da aba.
    pub name: &'static str,
    pub icon: &'static str,
    pub hint: &'static str,
    /// Só o mestre abre (o botão nasce escondido).
    pub master_only: bool,
}

/// O texto que troca o "Carregando a mesa…" quando o pacote da conta não carrega (rede, arquivo que falta): o site
/// atual ficava carregando para sempre (regra 9).
pub const PACKAGE_FAILED_TEXT: &str =
    "Não deu para abrir a página. Recarregue para tentar de novo.";

/// O que o corpo mostra enquanto a aba não tem a sua fatia.
pub const SOON_TEXT: &str = "O conteúdo desta aba chega numa próxima etapa.";

/// O pacote que a aba carrega e a entrada que ele exporta: as Criaturas têm o seu (ADR 0010); as outras abas, o da
/// conta.
#[must_use]
pub fn package_of(tab: &str) -> (&'static str, &'static str) {
    if tab == "criaturas" {
        (CRIATURAS_PKG_NAME, "criaturas_montar_mesa")
    } else {
        (CONTA_PKG_NAME, "conta_montar_mesa")
    }
}

/// O módulo da página. Com o Supabase configurado (os `<meta>` do `<head>`), esconde o aviso, mostra o
/// "Carregando a mesa…", carrega o pacote da aba ([`package_of`], do mesmo domínio) e monta o cabeçalho com o
/// caminho base e a aba; sem ele, mostra o aviso e não carrega nada.
#[must_use]
pub fn mount_script(base: &str, tab: &str) -> String {
    let (pkg, entry) = package_of(tab);
    let url = format!("{base}pkg/{pkg}.js");
    format!(
        "const setup = document.getElementById(\"mesa-setup\"), loading = document.getElementById(\"mesa-carregando\");
if (document.querySelector('meta[name=\"centelha-supabase-url\"]')) {{
  setup.hidden = true;
  loading.hidden = false;
  try {{
    const {{ default: init, {entry} }} = await import(\"{url}\");
    await init();
    await {entry}(\"{base}\", \"{tab}\");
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

/// O corpo das Criaturas (port do criaturas.astro): a busca, os filtros, a grade e o diálogo da variante da casa.
fn creatures_body(base: &str) -> AnyView {
    let bestiary = format!("{base}bestiario");
    view! {
        <section class="bloco">
            <div class="bloco-cab">
                <h2>"Bestiário da campanha"</h2>
                <div class="bloco-acoes">
                    <a class="btn mini" id="ir-bestiario" href=bestiary target="_blank" rel="noopener">"Bestiário completo ↗"</a>
                </div>
            </div>
            <p class="muted nota-mini" id="cri-dica" hidden>"Uma criatura só aparece para os jogadores depois que você marca "<strong>"👁 liberada"</strong>". Suas anotações nunca vão junto: elas ficam do seu lado do escudo."</p>
            <div id="busca-wrap" class="cri-busca" hidden>
                <input type="search" id="cri-busca" placeholder="Buscar no bestiário para separar para esta campanha…" autocomplete="off" aria-label="Buscar no bestiário"/>
                <ul id="cri-result" class="cri-result" hidden></ul>
            </div>
            <div class="cri-filtros" id="cri-filtros" hidden>
                <input type="search" id="filtro-txt" placeholder="filtrar as separadas…" aria-label="Filtrar as criaturas separadas"/>
                <select id="filtro-grupo" aria-label="Grupo"><option value="">"todos os grupos"</option></select>
                <select id="filtro-ordem" aria-label="Ordem">
                    <option value="nome">"ordenar por nome"</option>
                    <option value="ameaca">"por ameaça"</option>
                    <option value="pv">"por Vida"</option>
                    <option value="grupo">"por grupo"</option>
                </select>
                <button type="button" class="btn mini" id="filtro-vis" hidden>"Todas as criaturas"</button>
                <span class="espaco"></span>
                <span class="muted" id="cri-conta" aria-live="polite"></span>
            </div>
            <div id="cri-grade" class="cri-grade"><p class="vazio">"Carregando…"</p></div>
        </section>
        <dialog id="cri-dlg" class="mesa-dlg dlg-larga" aria-labelledby="cri-dlg-t">
            <form method="dialog">
                <h3 id="cri-dlg-t">"Variante da casa"</h3>
                <p class="muted dlg-txt">"O que você escrever aqui vale só nesta mesa. Em branco, o valor do bestiário continua valendo."</p>
                <div class="grade2">
                    <label>"Apelido "<input type="text" id="cv-apelido" placeholder="Grald, o Quebra-Ossos"/></label>
                    <label>"Grupo / pasta "<input type="text" id="cv-grupo" placeholder="Emboscada da estrada"/></label>
                </div>
                <div class="grade3">
                    <label>"Vida "<input type="number" id="cv-pv" min="0"/></label>
                    <label>"Defesa "<input type="number" id="cv-def"/></label>
                    <label>"Velocidade "<input type="number" id="cv-vel" min="0"/></label>
                </div>
                <div class="grade2">
                    <label>"Ataque "<input type="text" id="cv-atq" placeholder="3d6 +2"/></label>
                    <label>"Dano "<input type="text" id="cv-dano" placeholder="2d6 +3 (C)"/></label>
                </div>
                <div class="grade3">
                    <label>"Abs. Impacto "<input type="number" id="cv-abs-i" min="0"/></label>
                    <label>"Abs. Corte "<input type="number" id="cv-abs-c" min="0"/></label>
                    <label>"Abs. Perfuração "<input type="number" id="cv-abs-p" min="0"/></label>
                </div>
                <label>"Notas do mestre "<textarea id="cv-notas" rows="3"></textarea></label>
                <div class="dlg-btns">
                    <button type="button" class="btn mini esq" id="cv-limpar">"Voltar ao original"</button>
                    <button type="button" class="btn" id="cv-cancelar">"Cancelar"</button>
                    <button type="button" class="btn primary" id="cv-salvar">"Salvar"</button>
                </div>
            </form>
        </dialog>
        // o card da criatura (F7b): nasce vazio e a tela o preenche (o modal do MesaCab.astro)
        <div id="card-modal" class="card-modal" hidden role="dialog" aria-modal="true">
            <div class="card-modal-back" data-fechar=""></div>
            <div class="card-modal-box">
                <button class="card-modal-x" data-fechar="" aria-label="Fechar">"✕"</button>
                <div id="card-modal-body"></div>
            </div>
        </div>
    }
    .into_any()
}

/// O corpo de cada aba: o HTML fixo da que já tem a sua fatia (a tela do pacote da aba preenche), o aviso nas
/// outras.
fn body(tab: &str, base: &str) -> AnyView {
    match tab {
        "criaturas" => creatures_body(base),
        "diario" => view! {
            <section class="bloco">
                <div class="bloco-cab">
                    <h2>"Sessões"</h2>
                    <div class="bloco-acoes" id="ss-acoes"></div>
                </div>
                <p class="muted nota-mini" id="ss-dica" hidden>"O "<strong>"resumo"</strong>" é a versão que o grupo lê quando você libera a sessão. As "<strong>"notas"</strong>" ficam sempre atrás do escudo, liberada ou não."</p>
                <div id="ss-lista" class="ss-lista"><p class="vazio">"Carregando…"</p></div>
            </section>
            <section class="bloco">
                <div class="bloco-cab">
                    <h2>"Anotações avulsas"</h2>
                    <div class="bloco-acoes" id="nt-acoes"></div>
                </div>
                <div id="nt-lista" class="nt-lista"></div>
            </section>
        }
        .into_any(),
        "arquivos" => view! {
            <section class="bloco">
                <div class="bloco-cab">
                    <h2>"Handouts & documentos"</h2>
                    <div class="bloco-acoes" id="aq-acoes"></div>
                </div>
                <p class="muted nota-mini" id="aq-dica" hidden>"Marque "<strong>"todos"</strong>" para liberar o arquivo à mesa inteira, ou abra "<strong>"por jogador"</strong>" para entregar a carta só a quem ela é endereçada. Mapas ficam na aba Mapas."</p>
                <ul id="aq-lista" class="aq-lista"><li class="vazio">"Carregando…"</li></ul>
            </section>
            <dialog id="link-dlg" class="mesa-dlg" aria-labelledby="lk-titulo">
                <form method="dialog">
                    <h3 id="lk-titulo">"Adicionar um link"</h3>
                    <label>"Nome "<input type="text" id="lk-nome" placeholder="Playlist da campanha"/></label>
                    <label>"Endereço "<input type="text" id="lk-url" placeholder="https://…"/></label>
                    <label class="chk"><input type="checkbox" id="lk-vis"/>" visível para todos os jogadores"</label>
                    <div class="dlg-btns">
                        <button type="button" class="btn" id="lk-cancelar">"Cancelar"</button>
                        <button type="button" class="btn primary" id="lk-salvar">"Adicionar"</button>
                    </div>
                </form>
            </dialog>
        }
        .into_any(),
        _ => view! { <p class="muted">{SOON_TEXT}</p> }.into_any(),
    }
}

/// Uma página da mesa. `accounts`: o build tem o endereço e a chave pública do Supabase.
#[component]
pub fn TablePageView(base: String, accounts: bool, page: TablePage) -> impl IntoView {
    let script = mount_script(&base, page.tab);
    let corpo = body(page.tab, &base);
    let tabs = PAGES
        .iter()
        .map(|t| {
            let current = t.tab == page.tab;
            view! {
                <a data-slug=t.path data-mestre=t.master_only.then_some("1") hidden=t.master_only
                   href="#" title=t.hint class=current.then_some("atual")
                   aria-current=current.then_some("page")>
                    <span class="ab-i" aria-hidden="true">{t.icon}</span><span class="ab-n">{t.name}</span>
                </a>
            }
        })
        .collect_view();
    view! {
        <div id="mesa-setup" class="aviso" hidden=accounts>
            <strong>"Área de contas ainda não configurada."</strong>
            <p class="muted">"Falta ligar o Supabase. Veja " <code>"supabase/README.md"</code> "."</p>
        </div>

        <div id="mesa-carregando" class="mesa-carregando" hidden=!accounts>
            <span class="girando" aria-hidden="true">"◈"</span> " Carregando a mesa…"
        </div>
        <div id="mesa-erro" class="erro" role="alert" hidden></div>

        <div id="mesa-topo" data-base=base hidden>
            <div class="mesa-barra" id="mesa-barra">
                <div class="mb-linha">
                    <a class="mb-icone" id="mesa-voltar" href="#" aria-label="Voltar para Mesas / Fichas" title="Voltar para Mesas / Fichas">"‹"</a>
                    <h1 id="mesa-nome" class="cinzel mb-nome"></h1>
                    <span id="mesa-papel" class="papel"></span>
                    <p id="mesa-desc" class="mb-desc muted"></p>
                    <span class="mb-espaco"></span>
                    <span id="mesa-convite" class="mb-convite" hidden>
                        <span class="mb-rot">"convite"</span>
                        <code id="mesa-codigo" title="Quem tiver este código entra na mesa por Mesas / Fichas › Entrar numa mesa"></code>
                        <button type="button" class="mb-icone" id="mesa-copiar" title="Copiar o código de convite">"⧉"</button>
                        <button type="button" class="mb-icone" id="mesa-regen" title="Gerar um novo código (invalida o atual)">"↻"</button>
                    </span>
                    <button type="button" class="btn mini" id="mesa-editar" hidden>"Editar"</button>
                    <button type="button" class="btn mini" id="mesa-sair" hidden>"Sair"</button>
                </div>
                <div class="mb-baixo">
                    <nav class="mesa-abas" aria-label="Seções da mesa">{tabs}</nav>
                </div>
            </div>
        </div>

        <div id="mesa-corpo" hidden>{corpo}</div>
        <script type="module" inner_html=script></script>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn page(tab: &str) -> TablePage {
        *PAGES.iter().find(|p| p.tab == tab).unwrap()
    }

    fn html(page: TablePage, accounts: bool) -> String {
        let owner = Owner::new();
        owner.with(|| {
            view! { <TablePageView base="/centelha/".to_string() accounts page/> }.to_html()
        })
    }

    #[test]
    fn the_master_tab_is_born_hidden_and_the_current_one_is_marked() {
        let h = html(PAGES[1], true);
        assert!(h.contains("data-slug=\"mesa\" data-mestre=\"1\" hidden"));
        assert!(h.contains("data-slug=\"mesa/grupo\""));
        let grupo = &h[h.find("data-slug=\"mesa/grupo\"").unwrap()..];
        let grupo = &grupo[..grupo.find('>').unwrap()];
        assert!(
            grupo.contains("class=\"atual\"") && grupo.contains("aria-current=\"page\""),
            "{grupo}"
        );
        assert!(!h.contains("mesa/combate"), "aba sem página");
        assert!(
            h.contains("conta_montar_mesa(&quot;/centelha/&quot;, &quot;grupo&quot;)")
                || h.contains("conta_montar_mesa(\"/centelha/\", \"grupo\")")
        );
    }

    #[test]
    fn the_creatures_tab_loads_its_own_package() {
        let h = html(page("criaturas"), true);
        assert!(h.contains("/centelha/pkg/centelha_criaturas.js"), "{h}");
        assert!(h.contains("criaturas_montar_mesa"));
        assert!(!h.contains("centelha_conta.js"));
        let d = html(page("diario"), true);
        assert!(d.contains("/centelha/pkg/centelha_conta.js") && d.contains("conta_montar_mesa"));
    }

    #[test]
    fn without_accounts_the_notice_shows() {
        let h = html(PAGES[0], false);
        let setup = &h[h.find("id=\"mesa-setup\"").unwrap()..];
        assert!(!setup[..setup.find('>').unwrap()].contains("hidden"));
    }

    #[test]
    fn the_diary_has_its_two_lists_and_the_others_wait() {
        let h = html(page("diario"), true);
        for id in [
            "ss-acoes",
            "ss-dica\" hidden",
            "ss-lista",
            "nt-acoes",
            "nt-lista",
        ] {
            assert!(h.contains(&format!("id=\"{id}")), "{id}");
        }
        assert!(!h.contains(SOON_TEXT));
        assert!(html(PAGES[1], true).contains(SOON_TEXT));
        let files = html(page("arquivos"), true);
        for id in [
            "aq-acoes",
            "aq-dica\" hidden",
            "aq-lista",
            "link-dlg",
            "lk-url",
            "lk-salvar",
        ] {
            assert!(files.contains(&format!("id=\"{id}")), "{id}");
        }
        assert!(!files.contains(SOON_TEXT));
        let creatures = html(page("criaturas"), true);
        for id in [
            "cri-dica\" hidden",
            "busca-wrap\" class=\"cri-busca\" hidden",
            "cri-result",
            "cri-filtros",
            "filtro-vis",
            "cri-grade",
            "cri-dlg",
            "cv-abs-p",
            "cv-limpar",
            "cv-salvar",
            "card-modal\" hidden role=\"dialog\" aria-modal=\"true\" class=\"card-modal",
            "card-modal-body",
        ] {
            assert!(creatures.contains(&format!("id=\"{id}")), "{id}");
        }
        assert_eq!(creatures.matches("data-fechar").count(), 2);
        assert!(creatures.contains("href=\"/centelha/bestiario\""));
        assert!(!creatures.contains(SOON_TEXT));
    }

    #[test]
    fn the_pages_are_the_tabs_of_the_site() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../tests/parity/table-open.json");
        let reference = std::fs::read_to_string(path).unwrap();
        for p in PAGES {
            let master = if p.master_only {
                ",\"soMestre\":true"
            } else {
                ""
            };
            let tab = format!(
                "{{\"id\":\"{}\",\"slug\":\"{}\",\"nome\":\"{}\",\"icone\":\"{}\",\"dica\":\"{}\"{master}}}",
                p.tab, p.path, p.name, p.icon, p.hint
            );
            assert!(reference.contains(&tab), "{tab}");
        }
    }
}
