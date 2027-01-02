//! A página `grid/` (tarefa G003): o Grid local que o autor acompanha, numa versão de teste. Fica fora do menu e
//! da busca, com `noindex`, e nenhuma página leva a ela. Ela leva só ao ensaio da fita do tempo (`grid/fita/`,
//! tarefa G006).
//!
//! Tudo roda no navegador, sem servidor e sem conta: a sala de teste (o `mapa.json` do motor, lido pelo `Map`,
//! tarefas G008 e G009, com a altura do chão) e o desenho em WebGL2 do `centelha-grid-view`. As ilustrações das peças são as do próprio
//! bestiário (a antiga de cada criatura, a mesma da peça no combate da mesa), inteiras. A cena de carga (`?cena=carga`, a da medida) usa a imagem
//! gerada para o teste (`tools/grid/mapa-teste.py`); a sala não tem imagem.

use std::path::Path;

use centelha_grid_view::{fita, ids};
use leptos::prelude::*;
use leptos::serde_json::{Value, json};

use super::bestiary::{CardTop, webp_size};
use super::{SiteError, io_error};
use crate::grid_screen::GridScreen;

/// O caminho da página, sem o caminho base.
pub const PATH: &str = "grid";

pub const TITLE: &str = "Grid: versão de teste";

pub const DESCRIPTION: &str = "Versão de teste do Grid, o tabuleiro meio 3D do Centelha: a cena de exemplo, desenhada no navegador.";

/// O mapa de teste, gravado em `dist/` byte a byte.
pub const MAP_FILE: &str = "assets/grid/mapa-teste.webp";
pub const MAP_BYTES: &[u8] = include_bytes!("../../art/grid/mapa-teste.webp");

/// Quantas ilustrações a página oferece (a cena maior tem 60 peças).
pub const ARTS: usize = 60;

/// O que o gerador entrega à página: o bloco de dados e os rótulos das ações da fita, na ordem do bloco.
#[derive(Debug, Clone, Default)]
pub struct GridData {
    pub json: String,
    pub actions: Vec<String>,
    /// Só na página do combate: as condições que o Mestre marca.
    pub conditions: Vec<ConditionGroup>,
}

/// Um grupo do catálogo das condições, com o `id`, o nome e o lembrete de cada uma.
#[derive(Debug, Clone, Default)]
pub struct ConditionGroup {
    pub name: String,
    pub marks: Vec<[String; 3]>,
}

/// As armas do catálogo, com a linha do livro tirada pelo motor de regras (`weapon_line`, a mesma da ficha) e o teto da
/// Rajada da classe. O pacote só monta a régua com elas. A página do combate usa a mesma lista.
pub fn weapons(content_dir: &Path) -> Result<Vec<fita::Weapon>, SiteError> {
    let path = content_dir.join("data").join("regras.json");
    let text = std::fs::read_to_string(&path).map_err(io_error(&path))?;
    let rules = centelha_data::parse_sheet_rules(&text)?;
    let weapons = centelha_data::load_weapons(content_dir)?;
    let path = content_dir.join("data").join("armas-extras.json");
    let text = std::fs::read_to_string(&path).map_err(io_error(&path))?;
    let extras: Value = leptos::serde_json::from_str(&text)
        .map_err(|e| SiteError::Page(format!("armas-extras.json: {e}")))?;
    Ok(fita::catalog(&rules, &weapons, &extras))
}

/// As armas no bloco de dados: o nome, a linha `[P, G, R]` ou o motivo da recusa, o teto da Rajada e, com a linha,
/// `distancia` e `recarga`; na de longe, a `efetiva`, em cm.
pub fn weapons_json(list: &[fita::Weapon]) -> Value {
    list.iter()
        .map(|w| match &w.line {
            Ok((p, g, r)) => {
                let mut one = json!({
                    "nome": w.name,
                    "linha": [p, g, r],
                    "teto": w.flurry_cap,
                    "distancia": w.ranged,
                    "recarga": w.reload,
                });
                if let Some(cm) = w.effective {
                    one["efetiva"] = json!(cm);
                }
                one
            }
            Err(why) => json!({ "nome": w.name, "recusa": why, "teto": w.flurry_cap }),
        })
        .collect()
}

/// O texto de um bloco de dados: dentro de `<script>`, `</` fecharia a etiqueta.
pub fn script_text(data: &Value) -> String {
    data.to_string().replace("</", "<\\/")
}

/// As ações da fita (G016): a de teste e as armas do catálogo.
fn actions(content_dir: &Path) -> Result<Vec<fita::Weapon>, SiteError> {
    let mut list = vec![fita::test_action()];
    list.extend(weapons(content_dir)?);
    Ok(list)
}

/// O bloco de dados da página: o endereço do mapa, a ilustração das primeiras [`ARTS`] criaturas de
/// `bestiario/<id>_criatura.webp`, em ordem de nome de arquivo (a cena de teste é sempre a mesma), com o tamanho original, o nome da criatura e a `chave` da ordem de declaração da fita
/// (G019: o Raciocínio, a Prontidão e a Destreza da criatura), e as ações da fita (`armas`: o nome, a linha
/// `[P, G, R]` ou o motivo da recusa, o teto da Rajada e, com a linha, `distancia` e `recarga`).
pub fn data_json(content_dir: &Path, base: &str, cards: &[CardTop]) -> Result<GridData, SiteError> {
    let public = content_dir.join("public");
    let dir = public.join("bestiario");
    let mut files: Vec<String> = std::fs::read_dir(&dir)
        .map_err(io_error(&dir))?
        .filter_map(Result::ok)
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|f| f.ends_with("_criatura.webp"))
        .collect();
    files.sort();
    let creatures = centelha_data::load_bestiary(content_dir)?;
    let mut arts = Vec::with_capacity(ARTS);
    for file in files.into_iter().take(ARTS) {
        let id = file.trim_end_matches("_criatura.webp");
        // a mesma imagem que a peça da criatura tem no combate da mesa
        let src = format!("bestiario/{file}");
        let path = public.join(&src);
        let bytes = std::fs::read(&path).map_err(io_error(&path))?;
        let Some((w, h)) = webp_size(&bytes) else {
            continue;
        };
        let name = cards
            .iter()
            .find(|c| c.id == id)
            .map_or_else(|| id.replace('-', " "), |c| c.name.clone());
        let mut art = json!({ "nome": name, "src": format!("{base}{src}"), "w": w, "h": h });
        if let Some(c) = creatures.iter().find(|c| c.id == id) {
            let alertness = c.skills.get("prontidao").copied().unwrap_or(0);
            art["chave"] = json!([c.attributes.wits, alertness, c.attributes.dexterity]);
        }
        arts.push(art);
    }
    let list = actions(content_dir)?;
    let data = json!({
        "mapa": format!("{base}{MAP_FILE}"),
        "artes": Value::Array(arts),
        "armas": weapons_json(&list),
    });
    Ok(GridData {
        json: script_text(&data),
        actions: list.iter().map(fita::action_label).collect(),
        conditions: Vec::new(),
    })
}

/// A fita do tempo, abaixo do tabuleiro (G016, G017 e G019): os controles de declarar, os eventos da mesa e a
/// entrada na luta, o aviso, a tabela que a ilha escreve, a Defesa da célula, a ordem de declaração e a legenda.
#[component]
fn GridFita(actions: Vec<String>) -> impl IntoView {
    let options = actions
        .iter()
        .enumerate()
        .map(|(i, label)| view! { <option value=i.to_string()>{label.clone()}</option> })
        .collect_view();
    view! {
        <section class="grid-fita" id=ids::FITA aria-labelledby="grid-fita-titulo">
            <h2 id="grid-fita-titulo">"A fita do tempo"</h2>
            <div class="grid-fita-barra" role="group" aria-label="Declarar uma ação">
                <label>"Peça " <select id=ids::FITA_PIECE></select></label>
                <label>"Ação " <select id=ids::FITA_ACTION>{options}<option value="corrida">"Corrida"</option><option value="salto">"Salto"</option></select></label>
                <label>"Rajada " <input type="number" id=ids::FITA_FLURRY min="1" max="9" value="1" inputmode="numeric"/></label>
                <label>"Mirar " <input type="number" id=ids::FITA_AIM min="0" max="9" value="0" inputmode="numeric"/></label>
                <label><input type="checkbox" id=ids::FITA_CHARGE/>" Investida"</label>
                <button type="button" class="btn" id=ids::FITA_DECLARE>"Declarar"</button>
                <button type="button" class="btn" id=ids::FITA_MODE aria-pressed="false">"Tempo simplificado"</button>
            </div>
            <div class="grid-fita-barra" role="group" aria-label="Eventos da mesa, de teste">
                <label>"Evento " <select id=ids::FITA_EVENT>
                    <option>"Ação fora de hora: mover (metros)"</option>
                    <option>"Ação fora de hora: desvio de área (metros)"</option>
                    <option>"Ação fora de hora: outra (Ticks)"</option>
                    <option>"Atrasar a ação, o espelho (Ticks)"</option>
                    <option>"A ação caiu, o limiar"</option>
                    <option>"Desistir"</option>
                    <option>"Sem alvo"</option>
                    <option>"Queda (Ticks de Recuperação)"</option>
                </select></label>
                <label>"Quanto " <input type="number" id=ids::FITA_AMOUNT min="0" max="99" step="0.5" value="2"/></label>
                <button type="button" class="btn" id=ids::FITA_EVENT_GO>"Aplicar"</button>
            </div>
            <div class="grid-fita-barra" role="group" aria-label="Entrada na luta pela Iniciativa, de teste">
                <label>"Iniciativa " <input type="number" id=ids::FITA_INIT min="0" max="99" inputmode="numeric"/></label>
                <label>"Raciocínio " <input type="number" id=ids::FITA_WITS min="0" max="20" value="0" inputmode="numeric"/></label>
                <label>"Prontidão " <input type="number" id=ids::FITA_ALERT min="0" max="20" value="0" inputmode="numeric"/></label>
                <label>"Destreza " <input type="number" id=ids::FITA_DEX min="0" max="20" value="0" inputmode="numeric"/></label>
                <label>"1d6 " <input type="number" id=ids::FITA_ROLL min="0" max="6" value="0" inputmode="numeric"/></label>
                <label>"Tick base " <input type="number" id=ids::FITA_BASE min="1" max="99" value="1" inputmode="numeric"/></label>
                <button type="button" class="btn" id=ids::FITA_ENTER>"Entrar na luta"</button>
            </div>
            <p class="grid-fita-aviso" id=ids::FITA_MSG role="status"></p>
            <div class="fita-rolagem" id=ids::FITA_GRID></div>
            <p class="grid-fita-defesa" id=ids::FITA_GUARD role="status"></p>
            <p class="grid-fita-ordem"><span id=ids::FITA_ORDER role="status"></span>
                " A resolução é na ordem inversa e só decide o que se narra primeiro; o motor não recusa quem declara fora da ordem."</p>
            <FitaLegenda/>
        </section>
    }
}

/// O que cada letra da fita quer dizer, nas duas telas do combate.
#[component]
pub(super) fn FitaLetters() -> impl IntoView {
    view! {
        <p class="muted fita-letras">
            <span><span class="fita-chip fita-preparo">"P"</span>" Preparo"</span>
            <span><span class="fita-chip fita-golpe">"G"</span>" Golpe"</span>
            <span><span class="fita-chip fita-golpe">"T"</span>" Tick da Ação"</span>
            <span><span class="fita-chip fita-recuperacao">"R"</span>" Recuperação"</span>
            <span><span class="fita-chip fita-divida">"D"</span>" Dívida"</span>
            <span><span class="fita-chip fita-queda">"Q"</span>" Recuperação da queda"</span>
            <span><span class="fita-chip fita-arranque">"A"</span>" Arranque"</span>
            <span><span class="fita-chip fita-corrida">"C"</span>" Corrida"</span>
            <span><span class="fita-chip fita-salto">"S"</span>" Salto"</span>
            <span><span class="fita-chip fita-entrada">"F"</span>" fora da luta"</span>
            <span><span class="fita-chip fita-fora">"×"</span>" desmaiada"</span>
            <span>"vazia: livre, ou ainda sem Iniciativa"</span>
            <span>"−1, −2: o contrapé do Tick, em dados"</span>
        </p>
    }
}

/// A legenda da fita, abaixo da tabela.
#[component]
fn FitaLegenda() -> impl IntoView {
    view! {
        <p class="muted grid-fita-legenda">
            "Cada linha é uma peça e cada coluna um Tick; a coluna marcada é o Tick de agora. "
            <span class="fita-chip fita-preparo">"P"</span>" Preparo, "
            <span class="fita-chip fita-golpe">"G"</span>" Golpe, "
            <span class="fita-chip fita-recuperacao">"R"</span>" Recuperação, "
            <span class="fita-chip fita-divida">"D"</span>" Dívida (o preço da ação fora de hora), "
            <span class="fita-chip fita-queda">"Q"</span>" Recuperação da queda, "
            <span class="fita-chip fita-arranque">"A"</span>" Arranque, "
            <span class="fita-chip fita-corrida">"C"</span>" Corrida, "
            <span class="fita-chip fita-salto">"S"</span>" Salto, "
            <span class="fita-chip fita-entrada">"F"</span>" fora da luta (antes da entrada); a célula vazia é livre. "
            "O número pequeno na célula é o contrapé daquele Tick, em dados (−2 é −2d6), que o motor dá. "
            "Tudo vem do relógio do motor: a fase de cada Tick e a Defesa que ela cobra. "
            "Passe o ponteiro ou o foco numa célula para ler a Defesa da peça naquele Tick; com o foco na fita, as setas andam pelas células. "
            "Declarar põe a ação na peça a partir do Tick de agora; o motor recusa quem não está livre e a arma sem linha no livro, e diz por quê. "
            "Os eventos da mesa são controles de teste: numa mesa de verdade eles chegam pela rede, de quem age fora de hora, de quem perde o alvo ou de quem cai. Cada um vale para a peça escolhida, no Tick de agora, e o motor recusa o que a fase não permite, com o motivo. "
            "A Investida gasta o Preparo correndo e é só corpo a corpo. A Corrida e o Salto são ações de 3 Ticks: a Corrida anda no Arranque nos 3 primeiros Ticks seguidos correndo e na Corrida depois, e para a qualquer Tick; o Salto não se interrompe. "
            "O botão Tick anda o relógio com as ordens de movimento: no Golpe e na Recuperação a peça não anda, e o registro diz por quê. "
            "O botão do tempo troca entre P/G/R e o tempo simplificado e recomeça o relógio no Tick 1. "
            "A entrada na luta é de teste: digite a Iniciativa de cada peça (na mesa de verdade, a rolagem vem da mesa) e entre na luta. "
            "A maior entra no Tick base, que é 1 e muda para o caso da surpresa; as outras entram um Tick depois por degrau de 6 pontos de atraso, com 1d6 de contrapé por degrau, que cai 1d6 por Tick. "
            "A peça sem Iniciativa já está na luta. Antes de entrar, a peça não declara nem anda, e o motor diz por quê. "
            "A ação leva o contrapé do Tick em que foi declarada, nos dois sistemas. "
            "A ordem de declaração do Tick sai do motor: primeiro quem está entrando, pela menor Iniciativa (no empate, o menor Raciocínio e o 1d6), depois quem já está na luta, pelo menor Raciocínio + Prontidão, Raciocínio, Destreza e, por fim, o 1d6 de desempate. "
            "Os atributos começam pelos do bestiário quando a peça é uma criatura dele."
        </p>
    }
}

/// `grid/`.
#[component]
pub fn GridPage(base: String, data: GridData) -> impl IntoView {
    let essay = base + "grid/fita/";
    let actions = data.actions;
    let data = data.json;
    view! {
        // A tela de jogo: o título, o aviso e a barra numa faixa compacta, e o palco com toda a largura e a altura
        // que sobram ao lado do menu, sem rolar. A explicação fica abaixo.
        <div class="grid-jogo">
            <div class="grid-topo">
                <h1>{TITLE}</h1>
                <p class="grid-aviso" role="note">
                    <strong>"Versão de teste."</strong>
                    " Tudo roda só neste navegador: nada é salvo, e não há outros jogadores."
                </p>
                <div class="grid-ordens" role="group" aria-label="Ordens e áreas">
                    <span class="grid-grupo" role="group" aria-label="O clique em outra peça">
                        <button type="button" class="btn" id=ids::MODES[0] aria-pressed="true">"Ir"</button>
                        <button type="button" class="btn" id=ids::MODES[1] aria-pressed="false">"Encontro"</button>
                        <button type="button" class="btn" id=ids::MODES[2] aria-pressed="false">"Seguir"</button>
                    </span>
                    <button type="button" class="btn" id=ids::JUMP aria-pressed="false">"Saltar para baixo"</button>
                    <button type="button" class="btn" id=ids::PLUMMET aria-pressed="false">"Não pode agir (teste)"</button>
                    <button type="button" class="btn" id=ids::AS_PLAYER aria-pressed="false">"Ver como jogador (teste)"</button>
                    <button type="button" class="btn" id=ids::REVEAL aria-pressed="false">"Revelar uma porta (Mestre)"</button>
                    <span class="grid-grupo" role="group" aria-label="Áreas">
                        <button type="button" class="btn" id=ids::TOOLS[0] aria-pressed="false">"Explosão"</button>
                        <button type="button" class="btn" id=ids::TOOLS[1] aria-pressed="false">"Leque"</button>
                        <button type="button" class="btn" id=ids::TOOLS[2] aria-pressed="false">"Linha"</button>
                    </span>
                    <span class="grid-nota">"(o leque e a linha começam na frente de quem lança)"</span>
                    <button type="button" class="btn grid-tick" id=ids::TICK>"Tick"</button>
                    <span class="grid-tick-n" id=ids::TICK_N role="status">"Tick 1"</span>
                    <span class="grid-tick-n grid-registro" id=ids::LOG role="log"></span>
                </div>
                <div class="grid-barra">
                    <p class="grid-qualidade" id=ids::QUALITY></p>
                    <button type="button" class="btn" id=ids::MEASURE>"Medir"</button>
                    <p class="grid-passo" id=ids::STEP role="status"></p>
                </div>
            </div>
            <div class="grid-palco" id=ids::STAGE>
                <canvas id=ids::CANVAS class="grid-tela" aria-label="O tabuleiro da cena de exemplo, desenhado em 3D"></canvas>
                <div class="grid-rotulos" aria-hidden="true">
                    <span class="grid-rotulo" id=ids::LABELS[0] hidden></span>
                    <span class="grid-rotulo" id=ids::LABELS[1] hidden></span>
                    <span class="grid-rotulo grid-regua" id=ids::RULER hidden></span>
                </div>
                // o aviso de sem WebGL2 vem pronto no HTML, escondido: o wasm só o mostra (G022); outro erro troca o texto
                <p class="grid-erro" id=ids::ERROR role="alert" hidden>"Este navegador não abriu o WebGL2: o tabuleiro não pode ser desenhado aqui. A fita do tempo, abaixo, funciona sem ele: o botão Tick anda o relógio sem ordens de movimento."</p>
                <button type="button" class="btn grid-cheia" disabled>{ids::FULL_ENTER}</button>
            </div>
        </div>
        <GridFita actions=actions/>
        <p class="lead">"Esta página mostra o desenho do Grid enquanto ele é construído. A cena é a sala de teste: um mapa de 20 × 15 metros lido pelo motor, com muros (um trecho deixa ver através), uma mureta de 1 metro, uma viga a 2 metros do chão, um palco de 1 metro com rampa e escada, uma plataforma de 3 metros, beiras, terreno difícil, peças com as ilustrações do bestiário e as ferramentas de área."</p>
        <p class="muted">"Arraste para girar a câmera; com o botão direito (ou com Shift), arraste o mapa; a roda do mouse aproxima e afasta. No toque, dois dedos movem e aproximam. O botão Tela cheia, no canto do tabuleiro, faz ele ocupar a tela toda, e o mesmo botão sai. Clique numa peça para escolhê-la (clique de novo, ou Esc, para soltar). Com uma peça escolhida, o caminho até o ponteiro aparece no chão com a régua: quanto anda, quanto gasta (o terreno difícil conta em dobro, e cada metro subido conta 2, ou 1,5 para o quadrúpede) e quanto sobra do passo de teste de 9 metros. O degrau alto, a rampa íngreme demais (o paredão) e a descida de mais de 2 metros não se andam: a régua diz por quê. Com Saltar para baixo ligado, a descida vira salto: a peça anda até a beira, pousa logo embaixo e para ali, e a régua e o registro do Tick mostram a altura da queda. A régua mostra também a queda pela regra de Quedas, com o Tamanho de quem salta: a Dificuldade do Aterrissar para chegar de pé, o dano em dados de quem chega de pé no limite e o total que chega sem dano; a Centelha fica de fora. Antes vêm os Ticks no ar e, para quem Aterrissa, a Recuperação e se a ação em curso é interrompida, pelo Tamanho e pela altura do corpo. Quem não pode agir Despenca: não testa, toma o dano inteiro e fica sempre Caído. O botão Não pode agir é só de teste e vale para quem salta. Clique no chão para dar a ordem de ir até lá; com Encontro ou Seguir ligado, clique em outra peça para ir de encontro a ela (para no alcance) ou segui-la. Cada peça guarda uma ordem (Delete tira a da escolhida). O botão Tick manda todas as ordens juntas ao motor, que resolve quem passa, quem para e quem fica com o lugar, e as peças andam o que ele decidiu. Cada Tick anda o passo de teste (9 m) pelo caminho, dobrando as curvas; o que falta fica para o próximo. Sobre outra peça, a régua mostra de que lado vem o ataque, e o anel dela acende esse lado. As áreas (Explosão de 3 m no ponteiro; Leque de 6 m e Linha de 10 m a partir da peça escolhida) pintam cada peça pela faixa: inteiro, metade ou leve. O muro que tapa corta a área: cada peça conta só a parte da base que a origem da área vê, e a régua mostra esse milésimo. O Leque e a Linha começam na frente de quem lança, que nunca fica na própria área. Metade das peças é do jogador e metade do mestre (a primeira é do jogador); uma está caída e não barra ninguém; as do mestre fora da visão não contam na régua. A visão olha do topo de cada peça: a mureta esconde quem está caído atrás dela, mas não quem está de pé, e o palco esconde quem está rente embaixo da beira. Duas peças do mestre voam paradas, cada uma com a etiqueta da faixa de voo (Rente ou No ar). Quem voa fica sempre a pelo menos 50 centímetros do chão sob ela, ao ser posta e ao andar. Sobre a peça apontada, a régua marca \"terreno alto\" quando a escolhida está acima dela o bastante pela altura do alvo (a penalidade na Defesa ainda não entra). A régua diz também se o corpo a corpo da escolhida alcança a peça apontada, contado em 3D de borda a borda (o alcance é o de teste das peças, 1 metro, a distância de combate do livro; uma peça do mestre tem 2 metros), e a cobertura dela vista da escolhida: nenhuma, parcial, pesada ou total, com \"limítrofe\" perto dos limites. A cobertura conta os muros, o chão e as outras peças no caminho; uma criatura no caminho dá no máximo cobertura parcial, e a peça caída não cobre. A sala tem uma porta, uma janela e uma porta secreta. A porta fechada barra o caminho e tapa a visão; aberta, não barra nada. A janela barra o caminho e deixa ver. Clique numa porta para abri-la ou fechá-la: a de madeira escura está fechada, e a aberta aparece girada no batente. Quem age é a peça escolhida (a do jogador age como jogador, a do mestre como NPC); sem peça escolhida, age o Mestre, que abre qualquer porta e vê a porta secreta marcada em listras. A peça age só na porta que alcança: a borda da base precisa chegar ao vão dentro do alcance corpo a corpo, contado em 3D, e uma porta bem acima ou abaixo fica fora. No modo jogador, sem peça escolhida não se age na porta. Se a porta secreta se abre pelo Mestre ou por um NPC enquanto uma peça do jogador vê aquele trecho, ela fica revelada aos jogadores; aberta longe da vista, segue secreta. Quando a ação é recusada, o registro diz por quê, com a frase do motor. Com Ver como jogador ligado, a tela usa o mapa dos jogadores e age como jogador: a porta secreta é um muro como os outros, e só abre a porta que todos podem abrir. Revelar uma porta, no modo do Mestre, arma o próximo clique: a porta secreta clicada passa a ser mostrada aos jogadores, e daí em diante ela é uma porta comum. Cada mudança de porta entra no registro do Tick."</p>
        <p class="muted grid-ensaio">
            <a href=essay>"Ensaio da fita do tempo"</a>
            ": um protótipo estático, sem motor, de como mostrar quem age em cada Tick."
        </p>
        <details class="grid-numeros">
            <summary>"Os números da medida"</summary>
            <p class="muted">"O botão Medir gira a câmera, pede 20 cliques e deixa a cena parada por um minuto; depois os números aparecem aqui, para copiar."</p>
            <textarea id=ids::NUMBERS readonly rows="14" aria-label="Os números da medida"></textarea>
        </details>
        <script type="application/json" id=ids::DATA inner_html=data></script>
        <GridScreen/>
    }
}
