//! A página `arvore/` (Árvores de Técnicas): as Proezas por trilha, num
//! cartão cada, com o Atributo e quantas Técnicas têm.
//!
//! Port de `src/pages/arvore.astro` do site atual. Os grupos e a ordem são os
//! de `caminhos/` (`Paths::index`): por trilha e, dentro dela, por Atributo, na
//! ordem do arquivo. Sem ilha. Diferença de propósito (tarefa 060): os
//! cartões de cada trilha são uma lista (`ul`), e o leitor de tela anuncia
//! quantos há.

use leptos::prelude::*;

use super::nav;
use super::paths_pages::{Paths, track_label};

/// O caminho da página.
pub const PATH: &str = "arvore";
/// O título.
pub const TITLE: &str = "Árvores de Técnicas";
/// A descrição.
pub const DESCRIPTION: &str = "Os grafos de pré-requisitos de cada Proeza.";

/// `arvore/`.
#[component]
#[expect(
    clippy::needless_pass_by_value,
    reason = "componente do Leptos: as props chegam por valor"
)]
pub fn TreePage(base: String, paths: Paths) -> impl IntoView {
    let sections = paths
        .index
        .into_iter()
        .map(|(track, groups)| {
            let cards = groups
                .into_iter()
                .flat_map(|(_, attr_name, cards)| {
                    cards.into_iter().map(move |c| (attr_name.clone(), c))
                })
                .map(|(attr_name, c)| {
                    view! {
                        <li>
                            <a class="panel pa-card" href=nav::url(&base, &format!("caminhos/{}", c.id))>
                                <div class="cinzel" style="color: var(--accent-texto)">{c.name}</div>
                                <div class="muted" style="font-size: var(--fs-micro)">{format!("{attr_name} · {} Técnicas", c.count)}</div>
                            </a>
                        </li>
                    }
                })
                .collect_view();
            view! {
                <section>
                    <h2>{format!("Trilha {}", track_label(track))}</h2>
                    <ul class="grid-cards pa-lista" role="list">{cards}</ul>
                </section>
            }
        })
        .collect_view();
    view! {
        <h1>{TITLE}</h1>
        <p class="lead">
            "Cada Proeza é uma árvore: as Técnicas se destravam por pré-requisitos que ramificam e cruzam entre atributos. Escolha uma Proeza para explorar o grafo interativo e o custo em XP de cada cadeia."
        </p>
        {sections}
    }
}
