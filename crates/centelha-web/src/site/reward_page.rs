//! A página `recompensa/` (Calculadora de Recompensa): a regra da bolsa, a calculadora e a tabela
//! "Quanto quem paga consegue juntar".
//!
//! Port de `src/pages/recompensa.astro` e `src/components/CalculadoraRecompensa.astro` do site atual. O
//! texto, os números e a ordem são os de lá; as contas são do motor (`centelha_engine::reward`). A tabela
//! sai pronta no build (cada faixa de `renda.json` por cada urgência de `recompensas.json`), e a
//! calculadora é a ilha `crate::reward_calc`, no pacote próprio da página.
//!
//! Diferenças de propósito (tarefa 067):
//! - o resultado dos valores iniciais (a bolsa, o recibo, a estimativa do confronto) já vem no HTML: a
//!   página não salta quando a ilha chega, e quem lê sem WebAssembly vê um exemplo inteiro;
//! - o campo que o Caminho esconde já sai escondido, e a lista de variações já vem com as do primeiro
//!   tipo de trabalho;
//! - a linha da bolsa avisa o leitor de tela quando muda (`aria-live`);
//! - a tabela tem `caption`, `th scope="col"` no topo e `th scope="row"` na faixa; no celular ela rola
//!   dentro do próprio quadro, que recebe o foco do teclado.

use centelha_data::{IncomeBand, RewardParams};
use centelha_engine::reward::{EncounterLine, estimate, gather_text};
use leptos::prelude::*;

use super::nav;
use crate::reward_calc::{
    DATA_ID, INITIAL_TONE, Output, RewardCalculator, initial_fields, mult_text, task_label, update,
};

/// O caminho da página.
pub const PATH: &str = "recompensa";
/// O título.
pub const TITLE: &str = "Calculadora de Recompensa";
/// A descrição.
pub const DESCRIPTION: &str = "Quanto vale um trabalho pontual: a bolsa pelo desafio ou pela Dificuldade, as semanas, a tarefa, o risco e as pessoas, com a conta passo a passo.";

const H_GATHER: &str = "Quanto quem paga consegue juntar";

/// O que a página lê do dado: `recompensas.json` (o texto vai inteiro para a ilha) e as faixas de
/// `renda.json`.
#[derive(Debug, Clone, PartialEq)]
pub struct Reward {
    pub params: RewardParams,
    pub income: Vec<IncomeBand>,
    /// O texto de `recompensas.json`, pronto para ir dentro de um `<script>`.
    pub json: String,
}

/// Lê os dois arquivos de `content/data/`.
pub fn load(content_dir: &std::path::Path) -> Result<Reward, super::SiteError> {
    let path = content_dir.join("data").join("recompensas.json");
    let json = std::fs::read_to_string(&path).map_err(|e| super::SiteError::Io {
        path: path.clone(),
        source: e,
    })?;
    Ok(Reward {
        params: centelha_data::parse_reward_params(&json)?,
        income: centelha_data::load_income(content_dir)?,
        json: json.replace("</", r"<\/"),
    })
}

/// A tabela "Quanto quem paga consegue juntar".
fn gather_table(r: &Reward) -> AnyView {
    let urgencies = &r.params.urgencies;
    let head = urgencies
        .iter()
        .map(|u| view! { <th scope="col">{format!("{} ×{}", u.name, mult_text(u.mult))}</th> })
        .collect_view();
    let rows = r
        .income
        .iter()
        .map(|band| {
            let year = band.free_per_year;
            let cells = urgencies
                .iter()
                .map(|u| view! { <td>{gather_text(year * u.mult)}</td> })
                .collect_view();
            view! {
                <tr>
                    <th scope="row">{band.name.clone()}</th>
                    <td>{gather_text(year)}</td>
                    {cells}
                </tr>
            }
        })
        .collect_view();
    view! {
        <div class="table-wrap rc-tabela" role="region" tabindex="0" aria-labelledby="rc-juntar-legenda">
            <table>
                <caption id="rc-juntar-legenda" class="sr-only">"O Livre por ano de cada faixa de renda, vezes cada urgência, em pc"</caption>
                <thead><tr><th scope="col">"Faixa"</th><th scope="col">"Livre/Ano"</th>{head}</tr></thead>
                <tbody>{rows}</tbody>
            </table>
        </div>
    }
    .into_any()
}

/// O painel da calculadora (`CalculadoraRecompensa.astro`), com o resultado dos valores iniciais.
#[expect(
    clippy::too_many_lines,
    reason = "o painel inteiro, campo por campo, na ordem da fonte"
)]
fn calculator(p: &RewardParams) -> AnyView {
    let max = p
        .challenges
        .last()
        .map_or_else(String::new, |c| c.challenge.to_string());
    let dif_max = p
        .skill
        .last()
        .map_or_else(String::new, |s| s.to.to_string());
    let provisional = p.provisional_from;
    let fields = initial_fields(p);
    let jobs = p
        .jobs
        .iter()
        .map(|j| view! { <option value=j.id.clone()>{j.name.clone()}</option> })
        .collect_view();
    let tasks = p
        .jobs
        .first()
        .map(|j| {
            j.tasks
                .iter()
                .map(|t| {
                    view! {
                        <option value=t.id.clone() selected=t.id == fields.task>{task_label(&t.name, t.mult)}</option>
                    }
                })
                .collect_view()
        });
    let risks = p
        .risks
        .iter()
        .map(|r| view! { <option value=r.id.clone()>{format!("{} (×{})", r.name, mult_text(r.mult))}</option> })
        .collect_view();
    let tones = p
        .tones
        .iter()
        .map(|t| {
            view! {
                <option value=t.id.clone() selected=t.id == INITIAL_TONE>{format!("{} (×{})", t.name, mult_text(t.mult))}</option>
            }
        })
        .collect_view();
    let people = p.default_people.to_string();
    let out = update(&fields, p);
    let headline = out.headline();
    let items = match out {
        Output::Purse { receipt, .. } => receipt,
        Output::Refused(_) => Vec::new(),
    };
    let items = items
        .into_iter()
        .map(|t| view! { <li class="rc-item">{t}</li> })
        .collect_view();
    let first = estimate(
        &[EncounterLine {
            challenge: 0.0,
            quantity: 1.0,
        }],
        p,
    );
    let divisor = p.divisor_per_challenge.to_string();
    view! {
        <div class="recompensa panel">
            <p class="muted rc-aviso">
                <strong>"Guia para o Mestre, e não regra de mundo."</strong>
                " O Valor por pessoa sai do " <strong>"desafio do trabalho"</strong>
                " (o do pior confronto que o grupo precisa vencer), da " <strong>"Dificuldade"</strong>
                " dos testes decisivos, ou do maior dos dois. O desafio do trabalho é absoluto: é o da ameaça, medido contra o grupo de referência (4 personagens de Centelha igual ao desafio), e não muda conforme o grupo que aceita o trabalho. Um grupo veterano que pega uma matilha de worgs recebe o mesmo que um grupo novato receberia. Semanas é a duração prevista no contrato, combinada antes do trabalho. Terminar antes ou depois não muda a bolsa: quem contrata paga pelo resultado, e não pelo tempo gasto. A tabela de desafio vai do 0 ao "
                {max.clone()}
                ", em degraus inteiros e meios degraus entre eles, e a calculadora interpola as Dificuldades entre um degrau e outro. "
                <strong>
                    {format!(
                        "Os desafios 0 a {} da tabela de valor não são provisórios: vêm da escada de capacidade, e não da bancada. Do desafio {} em diante a tabela é provisória até a revisão do valor das recompensas. O desafio de cada criatura segue provisório até a revisão das criaturas.",
                        provisional - 1.0,
                        provisional
                    )}
                </strong>
            </p>
            <div class="rc-campos">
                <label>"Caminho "
                    <select data-rc="caminho">
                        <option value="confronto">"Confronto (desafio)"</option>
                        <option value="pericia">"Habilidade (Dificuldade)"</option>
                        <option value="ambos">"Os dois (vale o maior)"</option>
                    </select>
                </label>
                <label data-rc-so="confronto">"Desafio do trabalho"<input type="number" min="0" max=max.clone() step="0.5" value="1" data-rc="desafio"/></label>
                <label data-rc-so="pericia" hidden>"Dificuldade"<input type="number" min="0" max=dif_max step="1" value="15" data-rc="dificuldade"/></label>
                <label>"Tipo de trabalho "<select data-rc="trabalho">{jobs}</select></label>
                <label>"Variação "<select data-rc="tarefa">{tasks}</select></label>
                <label>"Semanas de trabalho"<input type="number" min="0" step="0.5" value="1" data-rc="semanas"/></label>
                <label>"Dias de viagem (ida e volta)"<input type="number" min="0" value="16" data-rc="viagemDias"/></label>
                <label>"Risco "<select data-rc="risco">{risks}</select></label>
                <label>"Pessoas (pagas no contrato)"<input type="number" min="1" step="1" value=people.clone() data-rc="pessoas"/></label>
                <label>"Outro × (opcional)"<input type="number" min="0" step="0.05" value="1" data-rc="outro"/></label>
                <label>"Tom da campanha "<select data-rc="tom">{tones}</select></label>
                <label>"Quantos vão de fato"<input type="number" min="1" value=people data-rc="grupo"/></label>
            </div>
            <details class="rc-estimar">
                <summary>"Estimar o desafio de um confronto com várias criaturas (ajuda opcional, provisória)"</summary>
                <p class="muted">
                    {format!("A criatura no desafio da mais forte conta 1, cada desafio abaixo dela divide por {divisor}, e o confronto sobe 1/2 desafio a cada vez que esses equivalentes dobram (os degraus da Magnitude da Regra de Horda). O ")}
                    <strong>"+1/2 a cada dobra é provisório"</strong>
                    ": a bancada mediu bandos que sobem mais rápido. É só uma estimativa do desafio: não multiplica nem divide a bolsa."
                </p>
                <div class="rc-encontro" data-rc="encontro">
                    <div class="rc-linha">
                        <label>"Desafio"<input type="number" min="0" max=max step="1" value="0" data-rc-l="desafio"/></label>
                        <label>"Quantidade"<input type="number" min="0" step="1" value="1" data-rc-l="quantidade"/></label>
                    </div>
                </div>
                <p class="rc-botoes">
                    <button type="button" data-rc="mais">"+ outra criatura"</button>
                    " "
                    <button type="button" data-rc="menos">"− última"</button>
                </p>
                <p class="rc-estimativa">
                    <span data-rc="estimativa">{first.text}</span>
                    " "
                    <button type="button" class="rc-usar" data-rc="usar" hidden=first.usable.is_none()>"usar como desafio do trabalho"</button>
                </p>
            </details>
            <div class="rc-saida">
                <p class="rc-bolsa" aria-live="polite"><span data-rc="bolsa">{headline}</span></p>
                <ol class="rc-recibo" data-rc="recibo">{items}</ol>
            </div>
        </div>
    }
    .into_any()
}

/// `recompensa/`.
#[component]
#[expect(
    clippy::needless_pass_by_value,
    reason = "componente do Leptos: as props chegam por valor"
)]
pub fn RewardPage(base: String, reward: Reward) -> impl IntoView {
    let rule = nav::url(&base, "regras/custo-servicos#trabalhos-e-recompensas");
    let people = reward.params.default_people.to_string();
    view! {
        <h1>{TITLE}</h1>
        <p class="lead">
            "A bolsa de um trabalho pontual, combinada antes: "
            <strong>"Valor por pessoa × Semanas × Tarefa × Risco × Pessoas"</strong>
            {format!(", com Pessoas no padrão {people}. O Valor por pessoa sai do desafio do trabalho (o do pior confronto que o grupo precisa vencer) ou da Dificuldade dos testes decisivos, e com os dois vale o maior. É um guia para o Mestre, e não regra de mundo. A regra inteira está em ")}
            <a href=rule>"Trabalhos e recompensas"</a>
            "."
        </p>
        {calculator(&reward.params)}
        <h2>{H_GATHER}</h2>
        <p class="muted">"Quem paga junta até o seu Livre/Ano × urgência. Uma comunidade soma as casas. Se a bolsa passar disso, não há contrato."</p>
        {gather_table(&reward)}
        <script type="application/json" id=DATA_ID inner_html=reward.json.clone()></script>
        <RewardCalculator/>
    }
}
