//! O topo da página do bestiário (fatia 4): o `.lead`, os sete avisos e o painel
//! de filtros, como o `bestiario.astro` do site atual (fonte fixada em 30d35272).
//!
//! Sem a ilha, os controles do painel ficam inertes, como no site atual antes de o
//! script da página rodar, e o contador fica vazio, que é o texto inicial da fonte.

use centelha_engine::bestiary_page::FilterOptions;
use leptos::prelude::*;

/// As opções do filtro de Centelha. A fonte fixada as escreve à mão, de 0 a 9,
/// e o Tarrasque (Centelha 10) não pode ser filtrado, como no site atual. Vale
/// até a cópia do `content/` subir: a fonte nova colhe as opções do dado
/// (`centelhasUsadas`), e aí a opção troca para o `FilterOptions::sparks`.
const SPARK_OPTIONS: [u8; 10] = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9];

/// As opções da ordem: o valor e o rótulo, como na fonte.
const SORT_OPTIONS: [(&str, &str); 6] = [
    ("nome", "Nome (A→Z)"),
    ("en", "Nome em inglês"),
    ("pv", "PV"),
    ("defesa", "Defesa"),
    ("centelha", "Centelha"),
    ("ameaca", "Ameaça"),
];

/// O que o topo conta e lista, colhido das criaturas.
#[derive(Debug, Clone, Default)]
pub struct PageTop {
    /// As criaturas com Fraqueza ou Resistência (sem contar as imunidades).
    pub weak: usize,
    /// Todas as criaturas.
    pub total: usize,
    pub options: FilterOptions,
}

/// O `.lead` e os sete avisos.
pub fn intro_view(base: &str, weak: usize, total: usize) -> AnyView {
    view! {
        <p class="lead"> "Adversários prontos para a mesa, do camponês ao dragão ancião. Defesa, Iniciativa e pools de ataque seguem as fórmulas dos personagens, já calculados; a Vida vem da massa, e a Absorção soma a Couraça (ver " <a href={format!("{base}regras/vida-ferimentos-cura")}> "Vida, Ferimentos & Cura" </a> " e " <a href={format!("{base}regras/combate")}> "Combate Físico" </a> "). Os poderes especiais aparecem como " <strong> "poderes naturais" </strong> " (com usos por dia, por cena ou à vontade) ou como " <strong> "Artes" </strong> " de verdade, quando a criatura conjura como um personagem conjuraria." </p>
        <div class="callout regra"> <span class="lbl"> "Informações" </span> "O bloco traz o " <strong> "Ataque" </strong> " (o pool, já com o Acerto) e o " <strong> "Dano" </strong> " prontos para rolar. O tipo de dano vem em sigla: " <strong> "Impacto (I)" </strong> ", " <strong> "Corte (C)" </strong> ", " <strong> "Perfuração (P)" </strong> ". " <strong> "Ameaça" </strong> " (◆) é o desafio publicado até hoje; está em recalibração, e os losangos continuam mostrando o valor antigo até a bancada medir de novo. O botão " <strong> "Poderes" </strong> " mostra os poderes da criatura (o efeito, os usos e o que o alvo resiste), e o botão " <strong> "Habilidades" </strong> ", as Habilidades de treino dela (Armas, Esquiva, Furtividade...), com o valor que se soma ao Atributo na jogada, como no livro. Toque na arte para ampliar." </div>
        <div class="callout"> <span class="lbl"> "Poderes" </span> "Os poderes que uma criatura tem além das Artes e das Proezas se dividem em cinco categorias (substâncias produzidas, poderes inatos, ações sobrenaturais, efeito similar à magia e milagres), cada uma com o seu jeito de pagar os usos. A regra, com o alcance, a Velocidade e a Resistência à magia, está em " <a href={format!("{base}regras/poderes-das-criaturas")}> "Os Poderes das Criaturas" </a> "; os estados que eles causam, em " <a href={format!("{base}regras/condicoes")}> "Condições" </a> "." </div>
        <div class="callout"> <span class="lbl"> "Dano" </span> "O golpe comum de uma criatura soma a " <strong> "Força uma vez" </strong> " ao dano (um só membro: garra, presa, braço ou tentáculo), e isso vale também para a marrada, o pisão e o mergulho. A Força só entra " <strong> "em dobro" </strong> " em dois casos: quando se empunha uma " <strong> "arma" </strong> " com mais de um membro (as duas mãos num montante, por exemplo), e na " <strong> "cauda que varre com o giro do corpo inteiro" </strong> ", que o card já mostra com a Força em dobro. Na " <strong> "ação de " <a href={format!("{base}regras/combate#investida")}> "Investida" </a> </strong> ", como o personagem, o golpe que fecha a corrida soma a Força " <strong> "mais uma vez" </strong> ", sem dado a mais: de × 1 para × 2 com um membro, de × 2 para × 3 com a arma de duas mãos; o card diz o dano investindo de quem tem Investida. Uma criatura com muitos membros só ataca " <strong> "várias vezes" </strong> " com Multiataque escrito na ficha, que funciona como uma " <a href={format!("{base}regras/combate#rajada-golpes-extras-com-a-mesma-arma")}> "Rajada" </a> ": ter mais membros dá opções de ataque, e não ataques a mais nem mais Força por golpe." </div>
        <div class="callout"> <span class="lbl"> "Sopro e área" </span> "O sopro de uma criatura (fogo, gelo, ácido, raio, gás) é " <strong> "área" </strong> ", como qualquer outra: não se esquiva nem se bloqueia. Quem está nela " <strong> "sai" </strong> ", pela regra do livro (" <a href={format!("{base}regras/combate#contra-area")}> "Contra área, a saída é sair" </a> "): Destreza + Esquiva contra 5 + 5 × os metros que faltam para ficar fora, e leva metade; contra o dobro disso, não leva nada." </div>
        <div class="callout"> <span class="lbl"> "Valores médios" </span> "Atributos, Habilidades, Proezas e dimensões (tamanho e peso) são a " <strong> "média da espécie" </strong> ": um indivíduo pode ser maior, mais forte ou mais fraco. Ajuste à vontade para dar cara a um chefe nomeado ou a um espécime fora da curva. Os números derivados seguem as fórmulas dos personagens, salvo a Vida, que vem da massa, e a Absorção, que soma a Couraça." </div>
        <div class="callout"> <span class="lbl"> "Fraqueza & Resistência" </span> "Poucas criaturas têm (" {weak} " das " {total} "), e quando têm, muda a luta. " <strong> "Fraqueza" </strong> ": o dano daquele tipo " <strong> "não é absorvido por nada" </strong> " (nem armadura, nem Absorção natural, nem Centelha) e é " <strong> "agravado" </strong> ", ou seja, não fecha com descanso nem com a Habilidade Cura (salvo quando o tipo é a fraqueza da Regeneração da criatura: aí vale a regeneração). " <strong> "Resistência" </strong> ": o dano cai " <strong> "pela metade" </strong> ", arredondando para cima, e nunca fica agravado; ela entra " <strong> "entre" </strong> " a armadura e a Absorção natural. As duas se anulam quando a mesma criatura tem as duas para o mesmo tipo. É por isso que se leva fogo para o treant e para o golem de gelo." </div>
        <div class="callout"> <span class="lbl"> "Regra de Horda" </span> "Muitos capangas iguais lutam como um " <strong> "esquadrão único" </strong> ": o tamanho vira " <strong> "Magnitude" </strong> " (2–3 = +1d6, 4–7 = +2d6, 8–15 = +3d6…), somada ao " <strong> "acerto e ao dano" </strong> "; a Defesa cai " <strong> "−2" </strong> " (aglomerado). " <a href={format!("{base}regras/combate#regra-de-horda")}> "Regra completa →" </a> </div>
    }
    .into_any()
}

/// Um grupo de caixas do painel: a legenda, a chave do filtro e as opções
/// (valor e rótulo).
fn boxes(legend: &'static str, key: &'static str, options: Vec<(String, String)>) -> impl IntoView {
    let options = options
        .into_iter()
        .map(|(value, label)| view! { <label class="chk"><input type="checkbox" data-bf=key value=value/>{label}</label> })
        .collect_view();
    view! { <fieldset class="cats"><legend>{legend}</legend>{options}</fieldset> }
}

/// O painel de filtros, só o HTML. O "Nova criatura" fica escondido pelo CSS
/// até o editor existir, como o Editar dos cards.
pub fn filters_view(options: FilterOptions) -> AnyView {
    let sort = SORT_OPTIONS
        .iter()
        .map(|(value, label)| view! { <option value=*value>{*label}</option> })
        .collect_view();
    let sparks = SPARK_OPTIONS
        .iter()
        .map(|n| view! { <option value=n.to_string()>{n.to_string()}</option> })
        .collect_view();
    let same = |v: Vec<String>| v.into_iter().map(|x| (x.clone(), x)).collect::<Vec<_>>();
    view! {
        <div class="filtros panel">
            <button type="button" class="btn besta-nova" id="besta-nova">"✚ Nova criatura"</button>
            <label class="busca">"Buscar " <input type="search" data-bf="q" placeholder="nome, conceito, efeito…"/></label>
            <label class="ord">"Ordenar por "
                <span class="ord-row">
                    <select id="ord-key">{sort}</select>
                    <button type="button" id="ord-dir" title="Inverter ordem" aria-label="Inverter ordem"><span class="ord-arw">"↑"</span></button>
                </span>
            </label>
            <label class="ord">"Centelha "
                <select data-bf="centelha"><option value="">"qualquer"</option>{sparks}</select>
            </label>
            {boxes("Tipo de criatura", "tipo", same(options.kinds))}
            {boxes("Tamanho", "porte", same(options.sizes))}
            {boxes("Terreno", "terreno", options.terrains)}
            {boxes("Clima", "clima", options.climates)}
            <p class="muted bf-count"></p>
        </div>
    }
    .into_any()
}
