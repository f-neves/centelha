//! A página `mesa/mapas/` (ADR 0023): os mapas que o Mestre desenhou nesta mesa. Ela tem a casca das páginas da mesa
//! ([`super::table_page::TablePageView`]) e o pacote próprio (`centelha-meus-mapas`), mas ainda não está na barra de abas, e
//! nenhuma página leva a ela: o link entra quando o editor e o banco estiverem prontos. O endereço é `mesa/mapas?id=<mesa>`.

use leptos::prelude::*;

use super::table_page::{READY_MAPS, TablePage};

/// A página. Fica fora de [`super::table_page::PAGES`], que são as abas.
pub const PAGE: TablePage = TablePage {
    tab: "mapas",
    path: "mesa/mapas",
    title: "Meus mapas",
    description: "Os mapas que o Mestre desenhou para a mesa.",
    name: "Mapas",
    icon: "⛰",
    hint: "Mapas e cenas, com pinos",
    master_only: true,
};

/// O corpo: o formulário do mapa novo (escondido até a lista chegar), a lista e a fala dos botões. Os `id` são os de
/// `centelha_telas::mapas`.
pub(super) fn body() -> impl IntoView {
    view! {
        <section class="bloco">
            <div class="bloco-cab"><h2>"Meus mapas " <small>"· só o Mestre vê"</small></h2></div>
            <form id="mapas-novo" class="cb-novo" autocomplete="off" hidden>
                <label for="mapas-nome">"Nome"</label>
                <input type="text" id="mapas-nome" maxlength="120" required/>
                <label for="mapas-origem">"Partir de"</label>
                <select id="mapas-origem">
                    <option value="">"Em branco: 20 × 15 m"</option>
                    {READY_MAPS
                        .iter()
                        .map(|m| view! { <option value=m.id>{format!("{}: {}", m.name, m.about)}</option> })
                        .collect_view()}
                </select>
                <button class="btn mini" type="submit">"Criar mapa"</button>
                <button id="mapas-abrir" class="btn mini" type="button">"Abrir arquivo…"</button>
                <input type="file" id="mapas-arquivo" accept=".json,application/json" aria-label="Arquivo do mapa" hidden/>
            </form>
            <p class="nota-mini"><span id="mapas-fala" role="status"></span>" "<a id="mapas-link" href="#" hidden></a></p>
            <div id="mapas-lista"><p class="vazio">"Carregando os mapas…"</p></div>
        </section>
    }
}
