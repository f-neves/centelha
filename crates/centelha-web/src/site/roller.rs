//! O rolador de dados: a página `rolador/` e o painel que ela usa.
//!
//! Port de `src/pages/rolador.astro` e `src/components/RoladorDados.astro` do
//! site atual. O gerador escreve o painel com os campos; a ilha
//! (`crate::roller`) lê os campos, rola pelo motor e escreve o resultado.

use leptos::prelude::*;

use super::nav;
use crate::roller::DiceRoller;

/// O painel do rolador (`RoladorDados.astro`). `compact` é o da ficha.
#[component]
pub fn RollerPanel(#[prop(optional)] compact: bool) -> impl IntoView {
    let class = if compact {
        "rolador panel compact"
    } else {
        "rolador panel "
    };
    view! {
        <div class=class>
            <div class="rd-fields">
                <label>"Atributo" <input type="number" min="0" max="12" value="3" data-rd="atr"/></label>
                <label>"Habilidade" <input type="number" min="0" max="12" value="3" data-rd="hab"/></label>
                <label>"Especialidade" <input type="number" min="0" max="6" value="0" data-rd="esp"/></label>
                <label>"Bônus" <input type="text" data-rd="bonus" placeholder="+2d6, +4…" size="8"/></label>
                <label>"Alvo (opcional)" <input type="number" min="0" placeholder="Defesa/Dif." data-rd="alvo"/></label>
            </div>
            <div class="rd-actions">
                <span class="muted rd-pool" data-rd="pool"></span>
                <button class="btn primary" data-rd="roll">"Rolar"</button>
            </div>
            <div class="rd-out" data-rd="out" hidden=true></div>
        </div>
    }
}

/// `rolador/`.
#[component]
#[expect(
    clippy::needless_pass_by_value,
    reason = "componente do Leptos: as props chegam por valor"
)]
pub fn RollerPage(base: String) -> impl IntoView {
    let heart = nav::url(&base, "regras/coracao-do-sistema");
    view! {
        <h1>"Rolador de Dados"</h1>
        <p class="lead">
            "Informe Atributo + Habilidade: o pool é " <strong>"[(Atrib + Hab) ÷ 2] dados"</strong> ", com "
            <strong>"+ 2"</strong> " se a soma for ímpar. Cada ponto de " <strong>"Especialidade"</strong>
            " rola +1d6 e descarta o menor. Defina um " <strong>"Alvo"</strong>
            " para ver sucesso e Margens (cada 6 acima = +1d6 de dano)."
        </p>
        <p class="muted">
            "O campo de Especialidade aqui é " <strong>"declarado por você"</strong>
            ": use-o quando o escopo nomeado da sua Especialidade se aplicar à ação, não em toda rolagem."
        </p>
        <RollerPanel/>
        <p class="muted" style="margin-top:1.5rem">
            "Dica: a régua de Dificuldade começa em 5 (fácil); 20 é o limite humano. Veja "
            <a href=heart>"O Coração do Sistema"</a> "."
        </p>
        <DiceRoller/>
    }
}
