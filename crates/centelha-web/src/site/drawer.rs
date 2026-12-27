//! O que a gaveta da tela cheia põe a mais nas duas páginas do combate: o botão que a abre, no pé do tabuleiro, e a faixa do
//! alto dela. Fora da tela cheia o CSS esconde os dois, e os painéis são os da página. Quem os liga é o `web::drawer` do
//! `centelha-grid-view`.

use centelha_grid_view::ids;
use leptos::prelude::*;

/// O botão que abre a gaveta.
#[component]
pub fn DrawerButton(label: &'static str) -> impl IntoView {
    view! { <button type="button" class="btn gaveta-abre" id=ids::DRAWER_OPEN aria-expanded="false" aria-controls=ids::DRAWER>{label}</button> }
}

/// A gaveta: a faixa do alto, com os atalhos (o `id` do título e o nome) e o fechar, e os painéis.
#[component]
pub fn Drawer(
    /// O nome dela, para o leitor de tela.
    name: &'static str,
    /// Os atalhos: o `id` do título e o texto do botão.
    goes: Vec<(&'static str, &'static str)>,
    children: Children,
) -> impl IntoView {
    let goes = goes
        .into_iter()
        .map(|(id, text)| view! { <button type="button" class="btn" data-ir=id>{text}</button> })
        .collect_view();
    view! {
        <div class="grid-gaveta" id=ids::DRAWER role="group" aria-label=name>
            <div class="gaveta-topo">
                {goes}
                <button type="button" class="btn gaveta-fecha" aria-label="Fechar o painel">"✕"</button>
            </div>
            {children()}
        </div>
    }
}
