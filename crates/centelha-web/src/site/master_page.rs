//! A página `mestre/` (Área do Mestre): as probabilidades das jogadas, o mapa
//! de sucesso, a régua da Dificuldade, os degraus em palavras e as tarefas de
//! exemplo.
//!
//! Port de `src/pages/mestre.astro` do site atual. Nenhuma conta mora aqui:
//! as linhas vêm prontas de `centelha_engine::probabilities` (que soma na
//! ordem da página do site atual e arredonda como o `Math.round`), e os
//! degraus, de `regras.dificuldade`.
//!
//! Diferenças de propósito (tarefa 060):
//! - as tabelas têm cabeçalho de verdade: `th scope="col"` no topo e
//!   `th scope="row"` na Soma de cada linha, e cada tabela tem o nome do
//!   título que a abre (`aria-labelledby`), sem repetir o texto;
//! - o mapa de calor traz o número em cada célula (a cor é só reforço), e a
//!   barra de cores da legenda fica fora da leitura de tela;
//! - no celular, a tabela larga rola dentro do próprio quadro, com a Soma (e
//!   os Dados, no mapa) presos à esquerda.

use centelha_data::DifficultyStep;
use centelha_engine::probabilities::{
    self, DIFFICULTIES, PHYSICAL_EXAMPLES, ProbabilityRow, RulerCell, SOCIAL_EXAMPLES, Target,
};
use leptos::prelude::*;

use super::heading_ids::slug;
use super::nav;

/// O caminho da página.
pub const PATH: &str = "mestre";
/// O título.
pub const TITLE: &str = "Área do Mestre";
/// A descrição.
pub const DESCRIPTION: &str = "Ferramentas do Mestre: probabilidades das jogadas, escolha de Dificuldade e exemplos de tarefas.";

/// O que a página lê do dado: os degraus de `regras.dificuldade`.
#[derive(Debug, Clone, PartialEq)]
pub struct Master {
    pub steps: Vec<DifficultyStep>,
}

const H_PROB: &str = "Probabilidades das jogadas";
const H_HEAT: &str = "Mapa de sucesso";
const H_HEAT_SUB: &str = "· Soma × Dificuldade";
const H_RULER: &str = "Escolhendo a Dificuldade";
const H_STEPS: &str = "Os degraus, em palavras";
const H_PHYS: &str = "Tarefas físicas e de Habilidade";
const H_SOCIAL: &str = "Situações sociais comuns";

/// Os títulos de coluna de uma tabela, com `scope`.
fn heads(names: &[&'static str]) -> impl IntoView + use<> {
    let cells = names
        .iter()
        .map(|n| view! { <th scope="col">{*n}</th> })
        .collect_view();
    view! { <thead><tr>{cells}</tr></thead> }
}

fn target(t: Target) -> impl IntoView {
    view! { <td class="c"><b>{t.x}</b> " " <span class="pc">{format!("({}%)", t.percent)}</span></td> }
}

fn ruler(c: RulerCell) -> impl IntoView {
    view! { <td class="c">"Dif " <b>{c.difficulty}</b> " " <span class="pc">{format!("({}%)", c.percent)}</span></td> }
}

fn prob_row(r: ProbabilityRow) -> impl IntoView {
    view! {
        <tr>
            <th scope="row" class="c">{r.sum}</th>
            <td class="c dados">{r.dice}</td>
            {target(r.p80)}
            {target(r.p50)}
            {target(r.p25)}
        </tr>
    }
}

/// `mestre/`.
#[component]
#[expect(
    clippy::needless_pass_by_value,
    reason = "componente do Leptos: as props chegam por valor"
)]
#[expect(
    clippy::too_many_lines,
    reason = "as cinco tabelas e a prosa da página, na ordem do site atual"
)]
pub fn MasterPage(base: String, master: Master) -> impl IntoView {
    let u = |p: &str| nav::url(&base, p);
    let id_prob = slug(H_PROB);
    let id_heat = slug(&format!("{H_HEAT} {H_HEAT_SUB}"));
    let id_ruler = slug(H_RULER);
    let id_steps = slug(H_STEPS);
    let id_phys = slug(H_PHYS);
    let id_social = slug(H_SOCIAL);
    let prob = probabilities::probability_rows()
        .into_iter()
        .map(prob_row)
        .collect_view();
    let legend = probabilities::legend()
        .into_iter()
        .map(|c| view! { <span style=format!("background:{c}")></span> })
        .collect_view();
    let heat_heads = DIFFICULTIES
        .map(|d| view! { <th scope="col">{d}</th> })
        .collect_view();
    let heat = probabilities::heat_rows()
        .into_iter()
        .map(|r| {
            let cells = r
                .cells
                .into_iter()
                .map(|c| view! { <td style=format!("background:{}", c.color)>{c.percent}</td> })
                .collect_view();
            view! {
                <tr>
                    <th scope="row" class="lbl">{r.sum}</th>
                    <th scope="row" class="lbl d">{r.dice}</th>
                    {cells}
                </tr>
            }
        })
        .collect_view();
    let rulers = probabilities::ruler_rows()
        .into_iter()
        .map(|r| {
            view! {
                <tr>
                    <th scope="row" class="c">{r.sum}</th>
                    <td class="c dados">{r.dice}</td>
                    {ruler(r.easy)}
                    {ruler(r.medium)}
                    {ruler(r.hard)}
                </tr>
            }
        })
        .collect_view();
    let steps = probabilities::difficulty_rows(&master.steps)
        .into_iter()
        .map(|g| {
            view! {
                <tr>
                    <th scope="row" class="c"><b>{g.difficulty}</b></th>
                    <td class="nome">{g.name}</td>
                    <td class="c">{g.sum}</td>
                    <td>{g.description}</td>
                </tr>
            }
        })
        .collect_view();
    let physical = PHYSICAL_EXAMPLES
        .iter()
        .map(|(task, skill, dif, note, height)| {
            view! {
                <tr>
                    <th scope="row">{*task}</th>
                    <td class="per">{*skill}</td>
                    <td class="c dif">{*dif}</td>
                    <td class="obs">{*note}</td>
                    <td class="c">{*height}</td>
                </tr>
            }
        })
        .collect_view();
    let social = SOCIAL_EXAMPLES
        .iter()
        .map(|(task, skill, dif, note)| {
            view! {
                <tr>
                    <th scope="row">{*task}</th>
                    <td class="per">{*skill}</td>
                    <td class="c dif">{*dif}</td>
                    <td class="obs">{*note}</td>
                </tr>
            }
        })
        .collect_view();
    view! {
        <h1>{TITLE}</h1>
        <p class="lead mestre-lead">
            "Ferramentas de arbitragem: as " <strong>"probabilidades"</strong> " reais das jogadas, como "
            <strong>"escolher a Dificuldade"</strong> " de forma consciente e uma lista de "
            <strong>"tarefas de exemplo"</strong> " já tabeladas. Tudo segue a regra do jogo: o pool é "
            <strong>"[(Atributo + Habilidade) ÷ 2]d6"</strong> " (+2 se a soma for ímpar), e há "
            <strong>"sucesso quando o total supera"</strong> " o alvo (total > Dificuldade; empate perde)."
        </p>

        <h2 class="barh" id=id_prob.clone()>{H_PROB}</h2>
        <p>
            "Para cada " <strong>"Soma"</strong> " (Atributo + Habilidade), o valor que você atinge "
            <strong>"com cerca de 80%, 50% e 25%"</strong>
            " de chance, e a porcentagem real. Leia como \"tenho X% de tirar " <em>"pelo menos"</em>
            " este número\"."
        </p>
        <div class="tab-wrap">
            <table class="prob fixa" aria-labelledby=id_prob>
                {heads(&["Soma", "Dados", "≈80%", "≈50%", "≈25%"])}
                <tbody>{prob}</tbody>
            </table>
        </div>

        <h2 class="barh" id=id_heat.clone()>{H_HEAT} " " <small>{H_HEAT_SUB}</small></h2>
        <p>
            "A chance de " <strong>"ter sucesso"</strong>
            " (total > Dificuldade) cruzando quem rola (linha) com a Dificuldade (coluna). "
            <span class="verde">"Verde"</span> " = provável, " <span class="vermelho">"vermelho"</span>
            " = improvável."
        </p>
        <div class="legend">
            <span class="cap">"0%"</span>
            <span class="grad" aria-hidden="true">{legend}</span>
            <span class="cap">"100%"</span>
        </div>
        <div class="tab-wrap heat-wrap">
            <table class="heat" aria-labelledby=id_heat>
                <thead>
                    <tr>
                        <th scope="col" class="lbl">"Soma"</th>
                        <th scope="col" class="lbl d">"Dados"</th>
                        {heat_heads}
                    </tr>
                </thead>
                <tbody>{heat}</tbody>
            </table>
        </div>

        <h2 class="barh" id=id_ruler.clone()>{H_RULER}</h2>
        <p>
            "Regra de bolso: uma jogada é " <strong>"cara-ou-coroa (~50%)"</strong>
            " quando a Dificuldade vale cerca de " <strong>"Soma × 5/3"</strong>
            " (ou Soma ≈ 0,6 × Dif). Daí saem três degraus a partir da Soma que você julga \"à altura\" da tarefa:"
        </p>
        <ul class="mult">
            <li><b>"Fácil"</b> " (~75%): Dif ≈ Soma × " <b>"4/3"</b></li>
            <li><b>"Média"</b> " (~50%): Dif ≈ Soma × " <b>"5/3"</b></li>
            <li><b>"Difícil"</b> " (~25%): Dif = Soma × " <b>"2"</b></li>
        </ul>
        <p class="muted">
            "Este \"Fácil/Média/Difícil\" é uma " <strong>"razão relativa à Soma de quem tenta"</strong>
            ", para calibrar uma Dificuldade nova na hora. É outro instrumento do \"Fácil/Média/Difícil\" "
            <strong>"absoluto"</strong>
            " da tabela abaixo (o mesmo nome que os capítulos usam para os degraus fixos 5/10/15): os dois concordam no número (a soma à altura de cada degrau (Atributo + Habilidade) é a Dificuldade × 3/5), só nomeiam a régua de lados diferentes."
        </p>
        <div class="tab-wrap">
            <table class="prob fixa" aria-labelledby=id_ruler>
                {heads(&["Soma", "Dados", "Fácil (×4/3)", "Média (×5/3)", "Difícil (×2)"])}
                <tbody>{rulers}</tbody>
            </table>
        </div>
        <p class="muted">
            "Cada " <b>"+5"</b> " na Dificuldade sobe um degrau inteiro da tabela abaixo (3 de Soma); cada "
            <b>"+3"</b> ", pouco mais de meio degrau. Circunstâncias entram como " <b>"±2/±4"</b>
            " na Dificuldade (ferramenta certa, apoio, terreno e tempo abaixam; pressa, distração e condições ruins sobem)."
        </p>

        <h3 class="sub" id=id_steps.clone()>{H_STEPS}</h3>
        <div class="tab-wrap">
            <table class="deg fixa" aria-labelledby=id_steps>
                {heads(&["Dif", "Nome", "Cara-ou-coroa p/ Soma", "O que significa"])}
                <tbody>{steps}</tbody>
            </table>
        </div>

        <h2 class="barh">"Dificuldades de exemplo"</h2>
        <h3 class="sub" id=id_phys.clone()>{H_PHYS}</h3>
        <div class="tab-wrap">
            <table class="ex" aria-labelledby=id_phys>
                {heads(&["Tarefa", "Habilidade", "Dif", "Observação", "Altura de referência"])}
                <tbody>{physical}</tbody>
            </table>
        </div>
        <p class="muted">
            "Escalar na Direta: Dificuldade da superfície (Cap. VIII) + altura em metros − 1. Para outra altura, refaça a conta."
        </p>
        <p class="muted">
            "Pular um muro comum não tem jogada nem Dificuldade: confira o Salto Vertical da ficha contra a altura do muro (o muro de 1,4 m pede 140 cm), como em "
            <a href=u("regras/acoes-corpo-e-movimento")>"Corpo e Movimento"</a>
            ". Em situação difícil ou de perigo, o Mestre pode pedir uma jogada."
        </p>

        <h3 class="sub" id=id_social.clone()>{H_SOCIAL}</h3>
        <div class="tab-wrap">
            <table class="ex" aria-labelledby=id_social>
                {heads(&["Situação", "Habilidade", "Dif", "Observação"])}
                <tbody>{social}</tbody>
            </table>
        </div>
        <p class="muted">
            "As Dificuldades sociais são o " <b>"atalho rápido"</b> " (uma jogada resolve). Para vínculos que "
            <b>"persistem"</b> " (virar aliado, apaixonar, quebrar um inimigo), roteie pela "
            <a href=u("regras/relacoes-sociais")>"Régua de Relação / Combate Social"</a>
            ": a Dif vira a Defesa Social do alvo e o resultado compra " <b>"alcance"</b>
            " do pedido, só naquela cena. Quem move a régua são os atos e o cortejo com calma (e o Coração nas Mãos, da Voz de Mel)."
        </p>
        <p class="muted">
            "A " <b>"Aparência"</b> " modifica seduzir/impressionar/intimidar, e cada " <b>"Margem"</b>
            " (6 acima do alvo) melhora o efeito. Veja também "
            <a href=u("regras/coracao-do-sistema")>"O Coração do Sistema"</a> "."
        </p>
        <p class="muted">
            "A Dificuldade fixa da tabela vale para o NPC sem ficha. Quando o alvo tem Defesa Social (o guarda do Cap. X tem 6), usa-se o número da ficha mais o termo da história; as duas escalas não se somam nem se convertem."
        </p>
    }
}
