//! A página `arcano/` (O Arcano): o panorama da feitiçaria, as seis
//! Tradições, as Escolas e o resumo de uma linha de cada Arte.
//!
//! Port de `src/pages/arcano.astro` do site atual, na cópia do `content/`
//! (`content/ORIGEM.txt`). A prosa e os resumos são texto da página no site
//! atual, e aqui também: uma troca lá entra à mão aqui (a conferência do
//! texto das páginas, no CI, avisa). Do dado vêm a nota da fronteira
//! (`regras.arcano.efeitos.fronteira`) e as Artes, com a categoria.
//!
//! Diferença de propósito (tarefa 060): uma Arte sem resumo, ou um resumo de
//! Arte que não existe, para a geração dizendo qual (no site atual, a Arte
//! sem resumo caía nos nomes dos níveis, sem aviso).

use leptos::prelude::*;

use super::arts::{ArtCard, Arts};
use super::nav;

/// O caminho da página.
pub const PATH: &str = "arcano";
/// O título.
pub const TITLE: &str = "O Arcano";
/// A descrição.
pub const DESCRIPTION: &str =
    "O que é a feitiçaria, os nomes que recebe, as Tradições de ensino e um resumo das 24 Artes.";

/// O resumo de uma linha de cada Arte (`RESUMO` da página do site atual; a
/// descrição completa mora em As Artes).
pub const SUMMARIES: [(&str, &str); 24] = [
    (
        "fogo",
        "Chama e calor, do dardo flamejante à tempestade ígnea.",
    ),
    (
        "gelo",
        "Frio que fere e prende, da lasca de gelo à era glacial.",
    ),
    ("raio", "Relâmpago e trovão: choque, velocidade e faísca."),
    ("agua", "A onda e a corrente: moldar, empurrar, afogar."),
    ("vento", "O ar que empurra, corta e ergue do chão."),
    (
        "terra",
        "Pedra e solo: muralha, moldar a rocha, abrir o tremor.",
    ),
    (
        "luz",
        "Clarão que cega, revela o oculto e queima, inteiro em quem teme a luz.",
    ),
    ("sombra", "Treva com peso: esconde, agarra, abafa e engole."),
    ("cura", "Fechar feridas e estancar o mal do corpo."),
    ("vida", "Vigor e crescimento, o sopro que anima."),
    ("morte", "Definhar e necrose: o toque que apaga a vida."),
    (
        "fascinacao",
        "Encantar a mente: seduzir, acalmar, comandar o olhar.",
    ),
    (
        "adivinhacao",
        "Ler o oculto, o distante e o que ainda virá.",
    ),
    ("fortuna", "Torcer a sorte, semear o azar e o acaso."),
    (
        "conjuracao",
        "Deslocar e chamar: trazer à mão o que está à vista ou longe, passar de um lugar a outro.",
    ),
    (
        "forcas",
        "Telecinesia e gravidade: mover e prender à distância.",
    ),
    ("materia", "Transmutar e moldar a substância das coisas."),
    ("tempo", "Apressar, retardar e roubar instantes."),
    (
        "espirito",
        "Tocar a alma, os mortos e o mundo dos espíritos.",
    ),
    ("protecao", "Escudos e selos: aparar o golpe e a magia."),
    ("ofuscacao", "Ilusão e ocultamento: enganar os sentidos."),
    (
        "natureza",
        "O ermo: passar sem rastro e sem ser sentido, chamar o bicho, falar com a mata.",
    ),
    ("metamorfose", "Mudar a forma, do próprio corpo ao alheio."),
    (
        "manipulacao-mana",
        "A própria reserva mágica: mais Mana no tanque e recuperação mais rápida.",
    ),
];

/// Uma Arte no resumo: o id, o nome e a linha.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SummaryLine {
    pub id: String,
    pub name: String,
    pub summary: &'static str,
}

/// O que a página lê do dado.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Arcane {
    /// A nota "A fronteira é a vantagem" (`regras.arcano.efeitos.fronteira`).
    pub frontier: String,
    pub elemental: Vec<SummaryLine>,
    pub universal: Vec<SummaryLine>,
}

/// Monta o resumo das Artes. Erra, dizendo qual, se uma Arte não tem resumo
/// ou se um resumo não tem Arte; e se a nota da fronteira falta.
pub fn build(arts: &Arts, frontier: Option<&str>) -> Result<Arcane, String> {
    let line = |a: &ArtCard| {
        SUMMARIES
            .iter()
            .find(|(id, _)| *id == a.id)
            .map(|(_, s)| SummaryLine {
                id: a.id.clone(),
                name: a.name.clone(),
                summary: s,
            })
            .ok_or_else(|| {
                format!(
                    "arcano/: a Arte {} ({}) não tem resumo em arcane_page::SUMMARIES",
                    a.name, a.id
                )
            })
    };
    let elemental = arts
        .elemental
        .iter()
        .map(line)
        .collect::<Result<Vec<_>, _>>()?;
    let universal = arts
        .universal
        .iter()
        .map(line)
        .collect::<Result<Vec<_>, _>>()?;
    if let Some((id, _)) = SUMMARIES
        .iter()
        .find(|(id, _)| !elemental.iter().chain(&universal).any(|l| l.id == *id))
    {
        return Err(format!(
            "arcano/: o resumo de {id} em arcane_page::SUMMARIES não tem Arte no artes.json"
        ));
    }
    let frontier = frontier
        .filter(|t| !t.trim().is_empty())
        .ok_or("arcano/: falta a nota regras.arcano.efeitos.fronteira")?
        .to_owned();
    Ok(Arcane {
        frontier,
        elemental,
        universal,
    })
}

const KICKER_STYLE: &str =
    "letter-spacing:.3em;text-transform:uppercase;font-size: var(--fs-micro);margin:0";

/// Um cartão de Tradição: o nome, a etiqueta, o texto e o exemplo.
fn tradition(name: &'static str, tag: &'static str, body: AnyView, example: AnyView) -> AnyView {
    view! {
        <div class="panel trilha">
            <h3>{name} " " <span class="tl-tag">{tag}</span></h3>
            <p>{body}</p>
            <p class="tl-ex"><em>"Exemplo:"</em> " " {example}</p>
        </div>
    }
    .into_any()
}

/// `arcano/`.
#[component]
#[expect(
    clippy::needless_pass_by_value,
    reason = "componente do Leptos: as props chegam por valor"
)]
#[expect(
    clippy::too_many_lines,
    reason = "a prosa da página, parágrafo a parágrafo, na ordem do site atual"
)]
pub fn ArcanePage(base: String, arcane: Arcane) -> impl IntoView {
    let numeral = nav::NAV
        .iter()
        .find(|n| n.slug == PATH)
        .map_or("", |n| n.numeral);
    let artes = nav::url(&base, "artes");
    let mana = format!("{}#mana-volta", nav::url(&base, "artes/regras"));
    let total = arcane.elemental.len() + arcane.universal.len();
    let (n_elem, n_univ) = (arcane.elemental.len(), arcane.universal.len());
    let block = |title: &'static str, list: Vec<SummaryLine>| {
        let items = list
            .into_iter()
            .map(|a| {
                let href = format!("{}#{}", nav::url(&base, "artes/catalogo"), a.id);
                view! {
                    <li>
                        <a href=href class="ra-nome">{a.name}</a>
                        " "
                        <span class="muted">{a.summary}</span>
                    </li>
                }
            })
            .collect_view();
        view! {
            <div class="resumo-bloco">
                <h3>{title}</h3>
                <ul class="resumo-artes">{items}</ul>
            </div>
        }
    };
    let elem = block("Elementais", arcane.elemental);
    let univ = block("Universais", arcane.universal);
    view! {
        <p class="muted cinzel" style=KICKER_STYLE>"Capítulo " {numeral}</p>
        <h1>{TITLE}</h1>
        <p class="lead">
            "A feitiçaria é a única trilha do extraordinário que de fato " <em>"quebra"</em>
            " as regras do mundo, e a única que o mortal também alcança. Ela se pratica em "
            <strong>"Artes"</strong>
            ": domínios mágicos comprados e evoluídos um a um. Este capítulo é o panorama; as regras completas, os efeitos e a descrição de cada Arte estão em "
            <a href=artes.clone()>"As Artes"</a> "."
        </p>

        <section class="arcano-regras">
            <h2>"O que a feitiçaria é"</h2>
            <p>
                "A " <strong>"Proeza vem de dentro"</strong>
                ": é o corpo, a voz e a mente do indivíduo levados além do que a espécie alcança. O "
                <strong>"Arcano vem de fora"</strong> ": é o ambiente obedecendo a quem sabe pedir na língua certa."
            </p>
            <p>
                "A Centelha é o que dá ao feiticeiro autoridade sobre o ambiente, mas sozinha não faz nada: é ferramenta, não instrução. O que transforma Centelha em fogo é o "
                <strong>"conhecimento"</strong>
                ", as técnicas e fórmulas que descrevem como o mundo se dobra para produzir aquele efeito. O feiticeiro não impõe a vontade ao mundo: ele conhece o caminho pelo qual o mundo já pode ir, e o percorre. Por isso a feitiçaria se aprende, se anota, se ensina e se rouba."
            </p>
            <ul class="nomes">
                <li>
                    <strong>"Grimório é tesouro."</strong>
                    " Achar um livro de feitiçaria vale tanto quanto achar ouro, porque o XP paga o treino, não o acesso."
                </li>
                <li>
                    <strong>"O mesmo efeito por caminhos diferentes."</strong>
                    " O nevoeiro do colégio e o nevoeiro que a xamã aprendeu com a avó produzem a mesma neblina por fórmulas distintas, e nenhum dos dois está errado."
                </li>
            </ul>
        </section>

        <section class="arcano-regras">
            <h2>"Os muitos nomes"</h2>
            <p>
                "O que aqui se chama " <strong>"feitiçaria"</strong>
                " tem muitos nomes, e a maioria não é gentil. Num mundo que aprendeu a temer a magia, dar-lhe um nome já é tomar partido."
            </p>
            <ul class="nomes">
                <li><strong>"Feitiçaria"</strong> " é o termo comum, quase sempre dito baixo."</li>
                <li><strong>"O Arcano"</strong> " é como a chamam os que a estudam: fria, formal, coisa de gabinete e biblioteca."</li>
                <li><strong>"Magia"</strong> " é a palavra larga, que cobre também as forças, os artefatos, os itens encantados e a velha taumaturgia."</li>
                <li><strong>"As Artes"</strong> " é como os próprios praticantes chamam seus domínios: não se diz \"lanço magia\", e sim \"conheço o Fogo\", \"sigo a Cura\"."</li>
                <li><strong>"Os nomes do medo"</strong> ": bruxaria, malefício, o dom amaldiçoado, o pacto. As ortodoxias que pregam contra a magia acusam-na de conluio com o baixo, e um feiticeiro descoberto raramente é chamado de sábio."</li>
            </ul>
        </section>

        <section class="arcano-regras" id="trilhas">
            <h2>"As Tradições de Feitiçaria"</h2>
            <p>
                "Qualquer um pode " <strong>"tocar"</strong>
                " a magia, com ou sem fagulha (Centelha), mas ninguém nasce sabendo "
                <strong>"moldá-la"</strong> ". Toda Arte que um personagem tem "
                <strong>"veio por uma Tradição"</strong>
                ", e ele declara qual, do mesmo jeito que declara um antecedente: quem ensinou, e em que método. A mesma Arte (comandar a pedra, digamos) chega por Tradições bem diferentes, e um druida e um monge chegam a ela por estradas distintas. Aprender uma Arte nova exige "
                <strong>"achar um método"</strong> ", e não só gastar XP em silêncio."
            </p>
            <p class="muted">
                "São as seis Tradições abaixo. " <strong>"Nenhuma delas muda número nenhum"</strong>
                ": Cura no nível 3 por Erudição, por Iniciação ou por Pacto dá exatamente o mesmo resultado. O que a Tradição decide é "
                <strong>"como a Arte é ensinada ou como se manifesta"</strong>
                ": a Cura aprendida numa fé sai com a cara daquela fé; aprendida no estudo, com a cara do estudo. E nem toda Tradição é escolha: a de Sangue é hereditária, e a coerência do personagem pode barrar as que se opõem a ele."
            </p>
            <div class="trilhas-grid">
                {tradition(
                    "Erudição",
                    "o estudo",
                    view! {
                        "A magia tratada como " <strong>"ciência"</strong>
                        ", aprendida em universidades e centros de pesquisa escondidos: por livros, fórmulas e experimentos. O erudito encara uma labareda como um fenômeno a dissecar, não como uma fúria a sentir. É a via mais lenta de começar (costuma passar por Ocultismo, saberes largos, tempo e um mestre ou biblioteca), mas a mais ampla: em tese, aprende qualquer Arte, porque tudo é conhecível."
                    }.into_any(),
                    view! {
                        "um magus de academia de Centelha mínima que se destaca pela "
                        <strong>"amplitude"</strong>
                        ": muitas Artes, rituais e preparo para cada ocasião. A pouca Centelha segura o nível de cada Arte (o teto é Centelha + 2: Centelha 0 chega ao nível 2, Centelha 1 ao 3), e não o quanto ele sabe."
                    }.into_any(),
                )}
                {tradition(
                    "Sangue / Antecedente",
                    "a herança",
                    view! {
                        "A fagulha desperta cedo e a Arte vem quase " <strong>"de dentro"</strong>
                        ", carregada no sangue ou na origem. Em seres pensantes ainda exige treino, mas do corpo e da alma (resistir, se manter inteiro, dominar-se), não de livros: você aprende a "
                        <strong>"ser"</strong>
                        " a Arte antes de lançá-la. Em bestas mágicas é puro instinto, sem treino. É a via mais comum das criaturas mágicas."
                    }.into_any(),
                    view! {
                        "uma moça de linhagem antiga que, desde criança, acalma tempestades sem nunca abrir um grimório."
                    }.into_any(),
                )}
                {tradition(
                    "Pacto",
                    "o poder emprestado",
                    view! {
                        "Você não " <strong>"aprende"</strong> " a Arte: você a "
                        <strong>"toma emprestada"</strong>
                        " de uma entidade (um deus menor, um espírito, um ser de outro plano). É a via que menos pede de treino (basta alcançar a entidade e selar a barganha), mas vem com uma "
                        <strong>"coleira"</strong>
                        ": deveres, tributos, favores cobrados e o risco de o patrono negar o poder na hora pior."
                    }.into_any(),
                    view! {
                        "um soldado que barganha com um espírito do fogo pela força de queimar, e agora deve uma oferenda antes de cada batalha."
                    }.into_any(),
                )}
                {tradition(
                    "Iniciação",
                    "os graus",
                    view! {
                        "Ligada a uma " <strong>"fé, um patrono ou uma ordem"</strong>
                        ". A Arte vem em graus guardados que a ordem libera à medida que você prova devoção. Pouco treino bruto, mas muito voto, obediência e abdicação: você sobe pelos degraus de um templo ou ordem secreta, e cada grau destrava uma Arte mais funda. Quem controla o acesso é a ordem, não você."
                    }.into_any(),
                    view! {
                        "um acólito da Ordem da Lua que só recebe o dom de prever o amanhã após anos de serviço e renúncias juradas."
                    }.into_any(),
                )}
                {tradition(
                    "Marcial",
                    "a disciplina",
                    view! {
                        "A Arte alcançada por " <strong>"treino árduo, estudo e elevação espiritual"</strong>
                        ", ao modo dos monastérios (mas não só por monges). O corpo e a vontade são lapidados até a magia fluir do domínio de si. Tende a Artes de combate ou do cotidiano."
                    }.into_any(),
                    view! {
                        "um monge que, após décadas de disciplina, move a pedra com um gesto: a mesma Arte de um druida, alcançada por dominar a si mesmo."
                    }.into_any(),
                )}
                {tradition(
                    "Xamânica / Totêmica",
                    "a comunhão",
                    view! {
                        "Comunhão com " <strong>"espíritos difusos"</strong>
                        ": ancestrais, totens, forças da natureza. A via de orcs, goblins e muitos povos selvagens. Diferente do Pacto, não há patrono único nem ordem organizada: você comunga com uma teia de espíritos, honrando ritos e tabus, e eles emprestam sua força."
                    }.into_any(),
                    view! {
                        "um xamã goblin que fala com o totem da montanha e guarda os tabus dos ancestrais, nunca desferindo o primeiro golpe num bosque sagrado."
                    }.into_any(),
                )}
            </div>
            <p class="muted">"O que está dito de cada Tradição é cor de quem a pratica: a regra só cobra XP."</p>
        </section>

        <section class="arcano-regras" id="escolas">
            <h2>"As Escolas"</h2>
            <p>
                "A Tradição diz " <strong>"como"</strong> " se ensina. A " <strong>"Escola"</strong>
                " é a casa concreta onde se ensina: um mosteiro, uma academia, um círculo de anciãos, a corte de um senhor. Ela nasce dentro de uma das seis Tradições e herda o método dela, mas o "
                <strong>"repertório"</strong>
                " que ela passa não sai do método: sai do que existe em volta."
            </p>
            <p>
                "Escolas de magia, templos e círculos de druidas costumam ficar em "
                <strong>"lugares de fluxo"</strong>
                ", onde a energia corre mais forte e a Mana volta mais depressa: +1 por hora no fluxo mediano, +2 no muito alto, +3 no enorme e preocupante (ver "
                <a href=mana>"Regras das Artes, Quando o Mana volta"</a>
                "). Quais lugares têm fluxo, e quanto, é assunto do mapa das Escolas."
            </p>
            <p>
                "Onde o inverno é o ano inteiro, ensina-se " <strong>"Gelo"</strong>
                ", e quase ninguém aprende Água. No deserto ensina-se " <strong>"Areia"</strong>
                ", e rocha viva é lenda de viajante. Isso não é gosto do mestre: é a régua da fonte funcionando. Conjurar a partir do elemento abundante vale desconto, e ninguém funda escola de pedra onde não há pedra."
            </p>
            <div class="callout regra">
                <span class="lbl">"Por que Artes parecidas existem separadas"</span>
                " Gelo e Água fazem coisas próximas, e uma vira a outra na frente dos seus olhos. Elas são Artes distintas porque foram "
                <strong>"ensinadas distintas"</strong>
                ", por gente que morava em lugares distintos. O que um feiticeiro do norte sabe fazer com a água do rio é o que a escola dele achou que valia a pena ensinar, e não tudo o que a água permite."
            </div>
            <h3>"A fronteira é a vantagem"</h3>
            <p>
                "Uma Escola costuma morar numa " <strong>"divisa entre duas Artes"</strong>
                ", e é isso que ela entrega de concreto. A escola da " <strong>"Areia"</strong>
                " é a de Terra que faz divisa com o " <strong>"Vento"</strong>
                ": areia voa, cega, sobe em nuvem e se assenta. Quem estudou nela alcança coisas que a Terra pura, a do talhador de rocha, nunca alcançaria, e em troca não ergue muralha nenhuma."
            </p>
            <p class="muted">{arcane.frontier}</p>
            <p>
                "Isso também aparece no tamanho do que se move. Areia é " <strong>"granular"</strong>
                " na tabela de estado da matéria: escorre, então cobre mais chão que a rocha pelo mesmo esforço, e em troca não dobra o dado como a Terra dobra. "
                <strong>"A escola da Areia troca dano por alcance, e a da Pedra troca alcance por dano"</strong>
                ", sem que nenhuma regra de Escola precise dizer isso. Sai da tabela sozinho."
            </p>
            <p class="muted">
                "O mapa das Escolas do mundo, com os lugares e o que cada uma abre, fica para um próximo passo. "
                <strong>"Não há mapa de qual Arte sai de qual Tradição"</strong>
                ": qualquer Arte pode vir por qualquer Tradição que esteja aberta ao personagem, e nenhuma delas cobra treino em número."
            </p>
        </section>

        <section class="arcano-regras">
            <h2>"As Artes, em resumo"</h2>
            <p>
                {format!("São {total} linhas de feitiçaria: {n_elem} ")} <strong>"elementais"</strong>
                {format!(" (os elementos crus do mundo) e {n_univ} ")} <strong>"universais"</strong>
                " (tudo o mais que a magia toca). Aqui vai o que cada uma faz em uma linha. A descrição completa, os efeitos por nível, as tabelas e as regras estão em "
                <a href=artes>"As Artes"</a> "."
            </p>
            {elem}
            {univ}
        </section>
    }
}
