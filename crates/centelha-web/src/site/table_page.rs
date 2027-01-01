//! As páginas da mesa (`mesa`, `mesa/grupo`, `mesa/criaturas`, `mesa/diario` e `mesa/arquivos`; F5 a F10): o cabeçalho
//! da mesa, a barra de abas e o corpo de cada aba (o Escudo na F8, o Grupo na F6, as Criaturas na F7, o Diário na F10
//! e os Arquivos na F9).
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

use super::mesas_page::CARD_LOADER;
use super::roller::RollerPanel;
use super::{
    CONTA_PKG_NAME, CRIATURAS_PKG_NAME, ESCUDO_PKG_NAME, FICHA_CARD_PKG_NAME, GRUPO_PKG_NAME,
    MAPAS_PKG_NAME,
};
use crate::roller::DiceRoller;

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

/// O pacote que a aba carrega e a entrada que ele exporta: o Escudo, as Criaturas, o Grupo e os Mapas têm o seu (ADR 0010);
/// as outras abas, o da conta.
#[must_use]
pub fn package_of(tab: &str) -> (&'static str, &'static str) {
    match tab {
        "criaturas" => (CRIATURAS_PKG_NAME, "criaturas_montar_mesa"),
        "grupo" => (GRUPO_PKG_NAME, "grupo_montar_mesa"),
        "escudo" => (ESCUDO_PKG_NAME, "escudo_montar_mesa"),
        "mapas" => (MAPAS_PKG_NAME, "mapas_montar_mesa"),
        _ => (CONTA_PKG_NAME, "conta_montar_mesa"),
    }
}

/// O módulo da página. Com o Supabase configurado (os `<meta>` do `<head>`), esconde o aviso, mostra o
/// "Carregando a mesa…", carrega o pacote da aba ([`package_of`], do mesmo domínio) e monta o cabeçalho com o
/// caminho base e a aba; sem ele, mostra o aviso e não carrega nada.
#[must_use]
pub fn mount_script(base: &str, tab: &str) -> String {
    let (pkg, entry) = package_of(tab);
    let url = format!("{base}pkg/{pkg}.js");
    // o Grupo e o Escudo resumem as fichas com o pacote da ficha resumida, carregado pela mesma função global de
    // `mesas/`
    let card = if tab == "grupo" || tab == "escudo" {
        format!(
            "let fichaCard = null;
globalThis.{CARD_LOADER} = () => (fichaCard ||= import(\"{base}pkg/{FICHA_CARD_PKG_NAME}.js\").then(async (m) => {{ await m.default(); return m; }}).catch((e) => {{ fichaCard = null; throw e; }}));
"
        )
    } else {
        String::new()
    };
    format!(
        "{card}const setup = document.getElementById(\"mesa-setup\"), loading = document.getElementById(\"mesa-carregando\");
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
        <div id="card-modal" class="card-modal" hidden role="dialog" aria-modal="true" aria-label="Card da criatura">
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
fn body(tab: &str, base: &str, reference: String) -> AnyView {
    match tab {
        "escudo" => shield_body(reference).into_any(),
        "criaturas" => creatures_body(base),
        "grupo" => group_body().into_any(),
        "mapas" => super::maps_page::body().into_any(),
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

/// Um mapa pronto da mesa (tarefa 145, F6c): o arquivo sai em `assets/grid/mapas/<id>.json`, byte a byte.
pub(super) struct ReadyMap {
    pub(super) id: &'static str,
    /// O nome do arquivo (`nome`), que o combate usa.
    pub(super) name: &'static str,
    pub(super) about: &'static str,
    pub(super) text: &'static str,
}

/// Os mapas prontos, na ordem da lista. Nascem de `tools/grid/mapas-prontos.mjs`.
pub(super) const READY_MAPS: &[ReadyMap] = &[
    ReadyMap {
        id: "sala-com-porta",
        name: "Sala com porta",
        about: "14 × 10 m, uma porta e duas janelas",
        text: include_str!("../../art/grid/mapas/sala-com-porta.json"),
    },
    ReadyMap {
        id: "corredor-com-duas-salas",
        name: "Corredor com duas salas",
        about: "15 × 11 m, uma porta de cada lado",
        text: include_str!("../../art/grid/mapas/corredor-com-duas-salas.json"),
    },
    ReadyMap {
        id: "terreno-aberto",
        name: "Terreno aberto com cobertura",
        about: "20 × 15 m, muretas, troncos e uma elevação com rampa",
        text: include_str!("../../art/grid/mapas/terreno-aberto.json"),
    },
    ReadyMap {
        id: "taverna",
        name: "Taverna",
        about: "16 × 13 m, salão com palco, depósito e a rua em volta",
        text: include_str!("../../art/grid/mapas/taverna.json"),
    },
    ReadyMap {
        id: "ponte-sobre-o-fosso",
        name: "Ponte sobre o fosso",
        about: "20 × 14 m, um fosso de 3 m que a ponte corta em dois, uma rampa em cada metade e a casa da guarda",
        text: include_str!("../../art/grid/mapas/ponte-sobre-o-fosso.json"),
    },
    ReadyMap {
        id: "salao-com-galeria",
        name: "Salão com galeria",
        about: "20 × 14 m, um andar de cima com duas escadas",
        text: include_str!("../../art/grid/mapas/salao-com-galeria.json"),
    },
];

/// O bloco dos combates: o formulário que abre um novo num dos mapas prontos, a lista e a fala dos botões.
fn combats_block() -> impl IntoView {
    view! {
        <section class="bloco">
            <div class="bloco-cab"><h2>"Combates " <small>"· no tabuleiro"</small></h2></div>
            <form id="combate-novo" class="cb-novo">
                <label for="combate-mapa">"Mapa"</label>
                <select id="combate-mapa">
                    {READY_MAPS
                        .iter()
                        .map(|m| view! { <option value=m.id>{format!("{}: {}", m.name, m.about)}</option> })
                        .collect_view()}
                </select>
                <button id="combate-abrir" class="btn mini" type="submit" disabled>"Abrir combate novo"</button>
            </form>
            <div id="combates"><p class="vazio">"Carregando os combates…"</p></div>
            <p id="combates-fala" class="nota-mini" role="status"></p>
        </section>
    }
}

/// O corpo do Escudo (`mesa.astro`, sem o "Em cena" e sem os relógios): o grupo, o resumo do que os jogadores
/// veem com o painel que o ajusta (o diálogo do `MesaCab.astro`), os ganchos, as notas, o rolador compacto (a ilha
/// do rolador) e a Referência relâmpago (`reference`, o miolo que o gerador monta de `regras.json`). As caixas
/// nascem como no site atual e a tela do pacote da conta as escreve.
fn shield_body(reference: String) -> impl IntoView {
    view! {
        <section class="bloco">
            <div class="bloco-cab">
                <h2>"O grupo " <small>"· quem está em pé e como"</small></h2>
                <div class="bloco-acoes">
                    <a class="btn mini" id="ir-grupo" href="#">"Ver fichas ›"</a>
                </div>
            </div>
            <div id="grupo-faixa" class="grupo-faixa"><p class="vazio">"Carregando o grupo…"</p></div>
        </section>

        {combats_block()}

        <div class="escudo-baixo">
            <div class="eb-col">
                <section class="bloco">
                    <div class="bloco-cab">
                        <h2>"Do outro lado do escudo " <small>"· o que eles veem"</small></h2>
                        <div class="bloco-acoes"><button class="btn mini" id="rev-abrir" type="button">"Ajustar"</button></div>
                    </div>
                    <div id="rev-resumo" class="rev-resumo"></div>
                </section>

                <section class="bloco">
                    <div class="bloco-cab">
                        <h2>"Ganchos & próxima cena"</h2>
                        <div class="bloco-acoes"><a class="btn mini" id="ir-compendio" href="#">"Compêndio ›"</a></div>
                    </div>
                    <div id="ganchos"></div>
                </section>
            </div>
            <div class="eb-col">
                <section class="bloco">
                    <div class="bloco-cab">
                        <h2>"Notas rápidas"</h2>
                        <div class="bloco-acoes"><a class="btn mini" id="ir-diario" href="#">"Diário ›"</a></div>
                    </div>
                    <div id="notas-rapidas"></div>
                </section>

                <section class="bloco" id="sec-rolagem">
                    <div class="bloco-cab"><h2>"Rolagem atrás do escudo"</h2></div>
                    <RollerPanel compact=true/>
                    <DiceRoller/>
                </section>

                <section class="bloco">
                    <div class="bloco-cab">
                        <h2>"Referência relâmpago"</h2>
                        <div class="bloco-acoes"><a class="btn mini" id="ir-referencia" href="#">"Escudo completo ›"</a></div>
                    </div>
                    <div class="ref-rapida" inner_html=reference></div>
                </section>
            </div>
        </div>

        <dialog id="rev-dlg" class="mesa-dlg dlg-larga rev-dlg" aria-labelledby="rev-dlg-t">
            <form method="dialog">
                <h3 id="rev-dlg-t">"O que os jogadores veem"</h3>

                <section class="rev-sec">
                    <h4 class="rev-h">"Dos inimigos " <small>"criaturas e NPCs no rastreador"</small></h4>
                    <p class="rev-nota">"A Vida deles, quando o combate está aberto na tela do jogador."</p>
                    <div id="rev-inimigos"></div>
                    <label class="rev-chk" title="Ataque, dano, defesa e absorção do inimigo. Vale lembrar que criaturas do bestiário são páginas públicas do site: esconder aqui é etiqueta de mesa, não segredo de estado.">
                        <input type="checkbox" id="rv-stats"/>
                        <span><strong>"Números de ataque e defesa"</strong><small>"Atq, Dano, Def e Absorção no card do inimigo"</small></span>
                    </label>
                    <label class="rev-chk" title="Cego, Sangrando, Caído, Amedrontado. Costuma valer a pena deixar à vista: em geral foi o próprio grupo que causou, e esconder faz o jogador jogar no escuro sobre a própria jogada.">
                        <input type="checkbox" id="rv-cond"/>
                        <span><strong>"Condições"</strong><small>"Cego, Sangrando, Caído… normalmente foi o grupo que causou"</small></span>
                    </label>
                </section>

                <section class="rev-sec">
                    <h4 class="rev-h">"De um personagem para o outro " <small>"na aba Grupo"</small></h4>
                    <p class="rev-nota">"A ficha de cada jogador é dele; isto decide quanto dela os companheiros alcançam."</p>
                    <div id="rev-fichas"></div>
                    <label class="rev-chk" title="Ataque, dano, as três defesas, absorção e iniciativa de cada um. É o que um grupo que treina junto sabe: dá para combinar tática sem abrir Habilidades, história e Centelha.">
                        <input type="checkbox" id="rv-status"/>
                        <span><strong>"Status"</strong><small>"ataque, dano, defesas, absorção e iniciativa um do outro"</small></span>
                    </label>
                    <label class="rev-chk" title="Vale na ficha e no rastreador. Desligada, o aliado aparece no combate com a palavra do estado (Ferido, Grave) em vez do número: dá para socorrer sem saber a conta.">
                        <input type="checkbox" id="rv-vida"/>
                        <span><strong>"Vida"</strong><small>"a Vida um do outro, na aba Grupo e na barra do combate"</small></span>
                    </label>
                    <label class="rev-chk" title="Energia e Mana são plano de ação: quantas vezes ainda dá para usar a Arte, quanto ainda dá para conjurar. Por padrão ficam com o dono.">
                        <input type="checkbox" id="rv-energia"/>
                        <span><strong>"Energia e Mana"</strong><small>"as reservas dos companheiros"</small></span>
                    </label>
                    <p class="rev-aviso" id="rv-aviso" hidden>"Com a ficha inteira à mostra, estes três já vão junto."</p>
                </section>

                <section class="rev-sec">
                    <h4 class="rev-h">"O que já está liberado " <small>"clique para ir até lá"</small></h4>
                    <p class="rev-nota">"Cada item destes tem um interruptor próprio na aba dele. Aqui é só o placar."</p>
                    <div id="rev-liberado" class="rev-contas"></div>
                </section>

                <div class="dlg-btns">
                    <button type="button" class="btn" id="rv-cancelar">"Cancelar"</button>
                    <button type="button" class="btn primary" id="rv-salvar">"Salvar"</button>
                </div>
            </form>
        </dialog>
    }
}

/// Os limites da criação, que só o Mestre vê (a tela os mostra).
fn creation_limits_box() -> impl IntoView {
    view! {
        <div class="painel xp-caixa" id="limites-caixa" hidden>
            <label>"Atributo até "<input type="number" id="limite-atributo" min="0" max="12" step="1"/></label>
            <label>"Habilidade até "<input type="number" id="limite-habilidade" min="0" max="12" step="1"/></label>
            <label>"Centelha até "<input type="number" id="limite-centelha" min="0" max="12" step="1"/></label>
            <button class="btn mini" id="limites-salvar" type="button">"Salvar"</button>
            <span class="salvo" id="limites-salvo" role="status"></span>
            <p class="muted nota-mini">"Vazio: sem limite."</p>
        </div>
    }
}

/// O corpo do Grupo (`grupo.astro`): as caixas nascem vazias e a tela as escreve; os botões de vaga e os três
/// diálogos e o XP inicial e a gravação dos vereditos.
fn group_body() -> impl IntoView {
    view! {
        <section class="bloco">
            <div class="bloco-cab">
                <h2>"Personagens"</h2>
                <div class="bloco-acoes">
                    <button class="btn mini" id="assumir-cod" type="button">"Assumir ficha por código"</button>
                    <button class="btn mini" id="nova-vaga" type="button" hidden>"+ ficha de vaga"</button>
                    <button class="btn primary mini" id="novo-pers" type="button">"Novo personagem"</button>
                </div>
            </div>
            <div id="aviso-fichas"></div>
            <div id="pers-grade" class="pers-grade"><p class="vazio">"Carregando…"</p></div>
        </section>

        <section class="bloco">
            <div class="bloco-cab"><h2>"Combates " <small>"· no tabuleiro"</small></h2></div>
            <div id="combates"><p class="vazio">"Carregando os combates…"</p></div>
        </section>

        <section class="bloco" id="sec-passivos" hidden>
            <div class="bloco-cab">
                <h2>"Passivos do grupo " <small>"· para rolar atrás do escudo"</small></h2>
            </div>
            <div class="tab-wrap" id="passivos"></div>
            <p class="muted nota-mini">"O número é o " <strong>"Valor Passivo"</strong> " do livro: (Atributo + Habilidade) × 2 + 2 × mín(Centelha, Habilidade), sem a Especialidade, que só soma quando o escopo dela se aplica. Embaixo, o pool para rolar de verdade."</p>
        </section>

        <section class="bloco" id="sec-visao" hidden>
            <div class="bloco-cab"><h2>"Visão geral"</h2></div>
            <div class="tab-wrap" id="visao"></div>
        </section>

        <section class="bloco">
            <div class="bloco-cab"><h2>"Membros da mesa"</h2></div>
            <ul id="membros" class="membros"></ul>
        </section>

        <section class="bloco" id="sec-xp" hidden>
            <div class="bloco-cab"><h2>"XP inicial das fichas"</h2></div>
            <div class="painel xp-caixa">
                <input type="number" id="xp-inicial" min="0" step="10"/>
                <button class="btn mini" id="xp-salvar" type="button">"Salvar"</button>
                <span class="salvo" id="xp-salvo"></span>
                <p class="muted nota-mini">"Orçamento com que os jogadores montam a ficha nesta mesa. Vale para quem ainda não tem XP próprio; definido o XP de um personagem na página dele, o individual manda."</p>
            </div>
            {creation_limits_box()}
        </section>

        <section class="bloco" id="sec-gravar" hidden>
            <div class="bloco-cab"><h2>"Gravar os vereditos desta mesa"</h2></div>
            <div class="painel">
                <label class="linha-op">
                    <input type="checkbox" id="gravar-lances"/>
                    <span>"Gravar, em cada golpe, o que a régua calculou e o que eu apertei"</span>
                </label>
                <span class="salvo" id="gravar-salvo"></span>
                <p class="muted nota-mini"><strong>"Para que serve."</strong>" A folha do golpe calcula sozinha se foi acerto, raspão ou erro, e você aperta um dos três botões. Saber com que frequência os dois discordam é o que decide se aquele botão pode ser automático ou se ele é decisão sua. Hoje esse número não existe."</p>
                <p class="muted nota-mini"><strong>"O que fica gravado:"</strong>" o total rolado, o ajuste, a Defesa, a margem do Quase-Acerto, o veredito da régua, o botão que você apertou, o encontro, o Tick e a hora. "<strong>"O que NÃO fica:"</strong>" o motivo que você escreve no ajuste, nome de peça ou de personagem, o dano, a Vida, o alvo, e nada do que se fala na mesa."</p>
                <p class="muted nota-mini"><strong>"Quem vê:"</strong>" só você. Nem os jogadores desta mesa, nem outro mestre, nem quem tiver o link."</p>
                <p class="muted nota-mini"><strong>"Por quanto tempo:"</strong>" "<strong>"até alguém apagar"</strong>". Existe uma função de limpeza no banco, mas ela precisa ser chamada à mão e nada a chama sozinha: enquanto isso não acontecer, os dados ficam. Você apaga os seus quando quiser, e desligar aqui faz o banco recusar a próxima gravação na hora."</p>
                <p class="muted nota-mini">"Vale só para esta mesa. Não existe interruptor geral."</p>
            </div>
        </section>

        <dialog id="vaga-dlg" class="mesa-dlg">
            <form method="dialog">
                <h3>"Nova ficha de vaga"</h3>
                <p class="muted dlg-txt">"Uma ficha sem dono, guardada na mesa. Monte agora e entregue quando o jogador chegar: ele assume com o código, ou você atribui pelo nome dele aqui."</p>
                <label>"Rótulo da vaga " <input type="text" id="vg-rotulo" placeholder="Vaga do arqueiro"/></label>
                <div class="grade2">
                    <label>"Nome do personagem " <input type="text" id="vg-nome" placeholder="pode ficar em branco"/></label>
                    <label>"Conceito " <input type="text" id="vg-conceito" placeholder="Batedor élfico"/></label>
                </div>
                <div class="dlg-btns">
                    <button type="button" class="btn" id="vg-cancelar">"Cancelar"</button>
                    <button type="button" class="btn primary" id="vg-criar">"Criar vaga"</button>
                </div>
            </form>
        </dialog>

        <dialog id="atrib-dlg" class="mesa-dlg">
            <form method="dialog">
                <h3 id="at-titulo">"Atribuir a quem?"</h3>
                <p class="muted dlg-txt" id="at-dica"></p>
                <div id="at-lista" class="at-lista"></div>
                <div class="dlg-btns">
                    <button type="button" class="btn" id="at-cancelar">"Cancelar"</button>
                    <button type="button" class="btn primary" id="at-ok" disabled>"Entregar a ficha"</button>
                </div>
            </form>
        </dialog>

        <dialog id="cod-dlg" class="mesa-dlg">
            <form method="dialog">
                <h3>"Assumir uma ficha"</h3>
                <p class="muted dlg-txt">"O mestre entrega um código de seis caracteres junto com o convite da mesa. Você precisa já estar na mesa para assumir."</p>
                <label>"Código da ficha " <input type="text" id="cd-codigo" placeholder="A1B2C3" maxlength="6" autocomplete="off"/></label>
                <p class="erro" id="cd-erro" hidden></p>
                <div class="dlg-btns">
                    <button type="button" class="btn" id="cd-cancelar">"Cancelar"</button>
                    <button type="button" class="btn primary" id="cd-ok">"Assumir"</button>
                </div>
            </form>
        </dialog>
    }
}

/// Uma página da mesa. `accounts`: o build tem o endereço e a chave pública do Supabase.
#[component]
pub fn TablePageView(
    base: String,
    accounts: bool,
    page: TablePage,
    /// O miolo da Referência relâmpago do Escudo (`shield_reference::inner_html`); as outras abas não usam.
    #[prop(optional)]
    reference: String,
) -> impl IntoView {
    let script = mount_script(&base, page.tab);
    let corpo = body(page.tab, &base, reference);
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

    /// A lista diz o nome que o arquivo tem: é o do arquivo que o combate usa.
    #[test]
    fn the_ready_maps_say_their_own_names() {
        for m in READY_MAPS {
            let name = format!("\"nome\":\"{}\"", m.name);
            assert!(m.text.contains(&name), "{}", m.id);
        }
    }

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
            h.contains("grupo_montar_mesa(&quot;/centelha/&quot;, &quot;grupo&quot;)")
                || h.contains("grupo_montar_mesa(\"/centelha/\", \"grupo\")")
        );
    }

    #[test]
    fn the_group_tab_loads_its_own_package_and_the_card_loader() {
        let h = html(page("grupo"), true);
        assert!(h.contains("/centelha/pkg/centelha_grupo.js"), "{h}");
        assert!(h.contains("grupo_montar_mesa"));
        assert!(!h.contains("centelha_conta.js"));
        // o resumo das fichas vem do pacote da ficha resumida, pelo carregador de `mesas/`
        assert!(h.contains(&format!("globalThis.{CARD_LOADER} = ")));
        assert!(h.contains("/centelha/pkg/centelha_ficha_card.js"));
        assert!(!html(page("diario"), true).contains(CARD_LOADER));
    }

    #[test]
    fn the_shield_has_its_boxes_the_roller_and_the_panel() {
        let h = html(page("escudo"), true);
        for id in [
            "grupo-faixa",
            "rev-resumo",
            "rev-abrir",
            "ganchos",
            "notas-rapidas",
            "sec-rolagem",
            "ir-grupo",
            "ir-compendio",
            "ir-diario",
            "ir-referencia",
            "rev-dlg",
            "rev-inimigos",
            "rev-fichas",
            "rv-stats",
            "rv-cond",
            "rv-status",
            "rv-vida",
            "rv-energia",
            "rv-aviso\" hidden",
            "rev-liberado",
            "rv-cancelar",
            "rv-salvar",
        ] {
            assert!(h.contains(&format!("id=\"{id}")), "{id}");
        }
        assert!(!h.contains(SOON_TEXT));
        assert!(h.contains("rolador panel compact") && h.contains("data-rd=\"roll\""));
        // o pacote dele (ADR 0010) e o da ficha resumida, como no Grupo
        assert!(h.contains("/centelha/pkg/centelha_escudo.js") && h.contains("escudo_montar_mesa"));
        assert!(!h.contains("centelha_conta.js"));
        assert!(h.contains(&format!("globalThis.{CARD_LOADER} = ")));
        // sem o "Em cena" e sem os relógios
        assert!(!h.contains("combate-faixa") && !h.contains("relogios"));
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

    /// A página dos mapas tem a casca e o pacote dela, nasce sem o formulário, e nenhuma aba leva a ela.
    #[test]
    fn the_maps_page_has_its_own_package_and_no_tab_leads_to_it() {
        let h = html(super::super::maps_page::PAGE, true);
        assert!(
            h.contains("/centelha/pkg/centelha_meus_mapas.js") && h.contains("mapas_montar_mesa")
        );
        assert!(!h.contains("centelha_conta.js") && !h.contains(SOON_TEXT));
        let form = &h[h.find("id=\"mapas-novo\"").unwrap()..];
        assert!(form[..form.find('>').unwrap()].contains("hidden"));
        for id in [
            "nome", "origem", "abrir", "arquivo", "lista", "fala", "link",
        ] {
            assert!(h.contains(&format!("id=\"mapas-{id}\"")), "{id}");
        }
        for m in READY_MAPS {
            assert!(h.contains(&format!("value=\"{}\"", m.id)), "{}", m.id);
        }
        for p in PAGES {
            assert!(!html(p, true).contains("mesa/mapas"), "{}", p.tab);
        }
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
            "card-modal\" hidden role=\"dialog\" aria-modal=\"true\" aria-label=\"Card da criatura\" class=\"card-modal",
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
