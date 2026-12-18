//! A página `grid/` (tarefa G003): o Grid local que o autor acompanha, numa versão de teste. Fica fora do menu e
//! da busca, com `noindex`, e nenhuma página leva a ela. Ela leva só ao ensaio da fita do tempo (`grid/fita/`,
//! tarefa G006).
//!
//! Tudo roda no navegador, sem servidor e sem conta: a sala de teste (o `mapa.json` do motor, lido pelo `Map`,
//! tarefas G008 e G009, com a altura do chão) e o desenho em WebGL2 do `centelha-grid-view`. As ilustrações das peças são as do próprio
//! bestiário (`bestiario/<id>_criatura.webp`), inteiras. A cena de carga (`?cena=carga`, a da medida) usa a imagem
//! gerada para o teste (`tools/grid/mapa-teste.py`); a sala não tem imagem.

use std::path::Path;

use centelha_grid_view::ids;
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

/// O bloco de dados da página: o endereço do mapa e as primeiras [`ARTS`] ilustrações do bestiário, em ordem
/// de nome de arquivo, com o tamanho original e o nome da criatura.
pub fn data_json(content_dir: &Path, base: &str, cards: &[CardTop]) -> Result<String, SiteError> {
    let dir = content_dir.join("public").join("bestiario");
    let mut files: Vec<String> = std::fs::read_dir(&dir)
        .map_err(io_error(&dir))?
        .filter_map(Result::ok)
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|f| f.ends_with("_criatura.webp"))
        .collect();
    files.sort();
    let mut arts = Vec::with_capacity(ARTS);
    for file in files.into_iter().take(ARTS) {
        let path = dir.join(&file);
        let bytes = std::fs::read(&path).map_err(io_error(&path))?;
        let Some((w, h)) = webp_size(&bytes) else {
            continue;
        };
        let id = file.trim_end_matches("_criatura.webp");
        let name = cards
            .iter()
            .find(|c| c.id == id)
            .map_or_else(|| id.replace('-', " "), |c| c.name.clone());
        arts.push(
            json!({ "nome": name, "src": format!("{base}bestiario/{file}"), "w": w, "h": h }),
        );
    }
    let data = json!({ "mapa": format!("{base}{MAP_FILE}"), "artes": Value::Array(arts) });
    // Dentro de <script>, `</` fecharia a etiqueta.
    Ok(data.to_string().replace("</", "<\\/"))
}

/// `grid/`.
#[component]
pub fn GridPage(base: String, data: String) -> impl IntoView {
    let fita = base + "grid/fita/";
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
                    <button type="button" class="btn" id=ids::REVEAL>"Revelar a porta secreta"</button>
                    <span class="grid-grupo" role="group" aria-label="Áreas">
                        <button type="button" class="btn" id=ids::TOOLS[0] aria-pressed="false">"Explosão"</button>
                        <button type="button" class="btn" id=ids::TOOLS[1] aria-pressed="false">"Leque"</button>
                        <button type="button" class="btn" id=ids::TOOLS[2] aria-pressed="false">"Linha"</button>
                    </span>
                    <span class="grid-nota">"(o leque e a linha começam na frente de quem lança)"</span>
                    <button type="button" class="btn grid-tick" id=ids::TICK>"Tick"</button>
                    <span class="grid-tick-n" id=ids::TICK_N role="status">"Tick 0"</span>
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
                <p class="grid-erro" id=ids::ERROR role="alert" hidden></p>
            </div>
        </div>
        <p class="lead">"Esta página mostra o desenho do Grid enquanto ele é construído. A cena é a sala de teste: um mapa de 20 × 15 metros lido pelo motor, com muros (um trecho deixa ver através), uma mureta de 1 metro, uma viga a 2 metros do chão, um palco de 1 metro com rampa e escada, uma plataforma de 3 metros, beiras, terreno difícil, peças com as ilustrações do bestiário e as ferramentas de área."</p>
        <p class="muted">"Arraste para girar a câmera; com o botão direito (ou com Shift), arraste o mapa; a roda do mouse aproxima e afasta. Clique numa peça para escolhê-la (clique de novo, ou Esc, para soltar). Com uma peça escolhida, o caminho até o ponteiro aparece no chão com a régua: quanto anda, quanto gasta (o terreno difícil conta em dobro, e cada metro subido conta 2, ou 1,5 para o quadrúpede) e quanto sobra do passo de teste de 9 metros. O degrau alto, a rampa íngreme demais (o paredão) e a descida de mais de 2 metros não se andam: a régua diz por quê. Com Saltar para baixo ligado, a descida vira salto: a peça anda até a beira, pousa logo embaixo e para ali, e a régua e o registro do Tick mostram a altura da queda. A régua mostra também a queda pela regra de Quedas, com o Tamanho de quem salta: a Dificuldade do Aterrissar para chegar de pé, o dano em dados de quem chega de pé no limite e o total que chega sem dano; a Centelha fica de fora. Antes vêm os Ticks no ar e, para quem Aterrissa, a Recuperação e se a ação em curso é interrompida, pelo Tamanho e pela altura do corpo. Quem não pode agir Despenca: não testa, toma o dano inteiro e fica sempre Caído. O botão Não pode agir é só de teste e vale para quem salta. Clique no chão para dar a ordem de ir até lá; com Encontro ou Seguir ligado, clique em outra peça para ir de encontro a ela (para no alcance) ou segui-la. Cada peça guarda uma ordem (Delete tira a da escolhida). O botão Tick manda todas as ordens juntas ao motor, que resolve quem passa, quem para e quem fica com o lugar, e as peças andam o que ele decidiu. Cada Tick anda o passo de teste (9 m) pelo caminho, dobrando as curvas; o que falta fica para o próximo. Sobre outra peça, a régua mostra de que lado vem o ataque, e o anel dela acende esse lado. As áreas (Explosão de 3 m no ponteiro; Leque de 6 m e Linha de 10 m a partir da peça escolhida) pintam cada peça pela faixa: inteiro, metade ou leve. O muro que tapa corta a área: cada peça conta só a parte da base que a origem da área vê, e a régua mostra esse milésimo. O Leque e a Linha começam na frente de quem lança, que nunca fica na própria área. Metade das peças é do jogador e metade do mestre (a primeira é do jogador); uma está caída e não barra ninguém; as do mestre fora da visão não contam na régua. A visão olha do topo de cada peça: a mureta esconde quem está caído atrás dela, mas não quem está de pé, e o palco esconde quem está rente embaixo da beira. Duas peças do mestre voam paradas, cada uma com a etiqueta da faixa de voo (Rente ou No ar). Quem voa fica sempre a pelo menos 50 centímetros do chão sob ela, ao ser posta e ao andar. Sobre a peça apontada, a régua marca \"terreno alto\" quando a escolhida está acima dela o bastante pela altura do alvo (a penalidade na Defesa ainda não entra). A régua diz também se o corpo a corpo da escolhida alcança a peça apontada, contado em 3D de borda a borda (o alcance é o de teste das peças, 1 metro, a distância de combate do livro; uma peça do mestre tem 2 metros), e a cobertura dela vista da escolhida: nenhuma, parcial, pesada ou total, com \"limítrofe\" perto dos limites. A cobertura conta os muros, o chão e as outras peças no caminho; uma criatura no caminho dá no máximo cobertura parcial, e a peça caída não cobre. A sala tem uma porta, uma janela e uma porta secreta. A porta fechada barra o caminho e tapa a visão; aberta, não barra nada. A janela barra o caminho e deixa ver. Clique numa porta para abri-la ou fechá-la: a de madeira escura está fechada, e a aberta aparece girada no batente. A tela abre como o Mestre, que abre qualquer porta e vê a porta secreta marcada em listras. Com Ver como jogador ligado, a tela usa o mapa dos jogadores: a porta secreta é um muro como os outros, e só abre a porta que todos podem abrir. Revelar a porta secreta, no modo do Mestre, a mostra aos jogadores, e daí em diante ela é uma porta comum."</p>
        <p class="muted grid-ensaio">
            <a href=fita>"Ensaio da fita do tempo"</a>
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
