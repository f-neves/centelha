//! A página `mesa/combate/` (tarefas 135 e 136): a mesa de verdade do lado do Mestre. Pede login (a marca
//! `centelha-exige-login`: sem sessão, `account.js` manda para `entrar/?proximo=`), fica fora do menu e da busca,
//! com `noindex`, e nenhuma página leva a ela por enquanto.
//!
//! A tela vem no pacote próprio da página (`centelha-mesa-combate`): o desenho do Grid com o `Board` do motor. O
//! módulo da página ([`mount_script`]) o carrega na abertura. `?id=<uuid>` abre o combate da mesa: o estado e o mapa
//! pelo banco, cada gesto como intenção para a função `mesa-intencao`, e os eventos de outras telas pelo canal do
//! combate. O pacote de prova, que nunca é publicado, abre também `&fixture=passo-NN`: um combate de teste, o das
//! fixtures da mesa do motor (`crates/centelha-grid/tests/fixtures/mesa/`), com um servidor de mentira no navegador. O
//! gerador grava os arquivos dele fora do site ([`write_fixtures`]).

use centelha_grid_view::fita;
use centelha_grid_view::ids::{card as card_ids, mesa as ids};
use centelha_grid_view::mesa::wound::{Button, CURES, FOES_OFF, HARMS, MEASURED};
use centelha_grid_view::mesa::{ALLY_TELLS, step_log};
use leptos::prelude::*;
use leptos::serde_json::{self, Value, json};

use super::creature_art::PIECE_ART_FILE;
use super::drawer::{Drawer, DrawerButton};
use super::grid_page::{self, ConditionGroup, GridData};
use super::{
    CRIATURAS_PKG_NAME, FICHA_CARD_PKG_NAME, MESA_COMBATE_PKG_NAME, PKG_VERSION_MARK, SiteError,
    io_error,
};

/// O caminho da página.
pub const PATH: &str = "mesa/combate";
/// O título.
pub const TITLE: &str = "Combate";
/// A descrição.
pub const DESCRIPTION: &str =
    "O combate da mesa do lado do Mestre: o tabuleiro, a fita do tempo e as ações.";

/// A pasta das fixtures no `dist-prova/`, sem o caminho base.
pub const FIXTURES_DIR: &str = "mesa/combate/fixtures";

/// O texto do aviso quando o pacote não carrega.
pub const PACKAGE_FAILED_TEXT: &str = super::mesas_page::PACKAGE_FAILED_TEXT;

/// O mapa do Mestre das fixtures, byte a byte.
pub const MAP_JSON: &str = include_str!("../../../centelha-grid/tests/fixtures/mesa/mapa.json");

/// Os pedidos de pôr uma peça e as respostas, gravados da conta do servidor: o servidor de mentira responde por eles.
pub const PLACINGS_JSON: &str =
    include_str!("../../../centelha-fichas-wasm/tests/fixtures/por-peca.json");

/// A pasta dos passos do cenário das fixtures (`cenario/NN-*.json`), lida pelo gerador na hora de gravar: um passo
/// novo no motor entra sozinho.
pub const STEPS_DIR: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../centelha-grid/tests/fixtures/mesa/cenario"
);

/// Os textos dos passos do cenário, em ordem de nome.
///
/// # Errors
///
/// A pasta ou um arquivo que não se lê.
pub fn steps() -> Result<Vec<String>, String> {
    let mut names: Vec<std::path::PathBuf> = std::fs::read_dir(STEPS_DIR)
        .map_err(|e| format!("{STEPS_DIR}: {e}"))?
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "json"))
        .collect();
    names.sort();
    names
        .iter()
        .map(|p| std::fs::read_to_string(p).map_err(|e| format!("{}: {e}", p.display())))
        .collect()
}

/// Os arquivos que o gerador grava em [`FIXTURES_DIR`]: o mapa e, para cada passo do cenário, os eventos até ele.
///
/// # Errors
///
/// Um passo do cenário que não se lê (as fixtures são do motor e um teste do motor as confere).
pub fn fixture_files() -> Result<Vec<(String, String)>, String> {
    let texts = steps()?;
    let steps: Vec<&str> = texts.iter().map(String::as_str).collect();
    let mut files = vec![
        ("mapa.json".to_owned(), MAP_JSON.to_owned()),
        ("por-peca.json".to_owned(), PLACINGS_JSON.to_owned()),
    ];
    for n in 0..steps.len() {
        files.push((format!("passo-{n:02}.json"), step_log(&steps, n)?));
    }
    Ok(files)
}

/// Grava os combates de teste em `<dir>/mesa/combate/fixtures/`. `dir` é a pasta de prova, nunca a do site.
///
/// # Errors
///
/// Um passo do cenário que não se lê, ou um arquivo que não se grava.
pub fn write_fixtures(dir: &std::path::Path) -> Result<(), String> {
    let dir = dir.join(FIXTURES_DIR);
    std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    for (name, text) in fixture_files()? {
        let path = dir.join(name);
        std::fs::write(&path, text).map_err(|e| format!("{}: {e}", path.display()))?;
    }
    Ok(())
}

/// O trecho do módulo da página que deixa em [`card_ids::LOADER`] como desenhar o cartão de uma peça: cada pacote só se baixa no
/// primeiro clique, com a versão do da página, `wasm`. `creatures`: também o do bestiário, que é só do Mestre.
#[must_use]
pub fn card_loader(base: &str, wasm: &str, creatures: bool) -> String {
    let cards = card_ids::LOADER;
    let creature = if creatures {
        format!(
            "
    criatura: async (id, imagem) => (await pacote(\"{CRIATURAS_PKG_NAME}\")).criatura_card_html(\"{base}\", id, imagem),"
        )
    } else {
        String::new()
    };
    format!(
        "const wasm = \"{wasm}\";
  const pacotes = {{}};
  const pacote = (nome) => (pacotes[nome] ||= import(`{base}pkg/${{nome}}.js${{wasm.slice(wasm.indexOf(\"?\"))}}`).then(async (m) => {{
    await m.default({{ module_or_path: `{base}pkg/${{nome}}_bg.wasm${{wasm.slice(wasm.indexOf(\"?\"))}}` }});
    return m;
  }}).catch((e) => {{ delete pacotes[nome]; throw e; }}));
  globalThis.{cards} = {{
    ficha: async (ficha, opcoes) => (await pacote(\"{FICHA_CARD_PKG_NAME}\")).ficha_card_html(\"{base}\", ficha, opcoes),{creature}
  }};"
    )
}

/// O módulo da página: carrega o pacote e monta a tela.
#[must_use]
pub fn mount_script(base: &str) -> String {
    let url = format!("{base}pkg/{MESA_COMBATE_PKG_NAME}.js?v={PKG_VERSION_MARK}");
    let wasm = format!("{base}pkg/{MESA_COMBATE_PKG_NAME}_bg.wasm?v={PKG_VERSION_MARK}");
    let notice = ids::NOTICE;
    let cards = card_loader(base, &wasm, true);
    format!(
        "try {{
  const {{ default: init, mesa_combate_montar }} = await import(\"{url}\");
  {cards}
  await init({{ module_or_path: wasm }});
  await mesa_combate_montar(\"{base}\");
}} catch (e) {{
  const s = document.getElementById(\"{notice}\");
  s.textContent = \"{PACKAGE_FAILED_TEXT}\";
  s.hidden = false;
}}"
    )
}

/// O bloco de dados da página: as armas do livro que têm régua, para declarar.
///
/// # Errors
///
/// As regras ou o catálogo de armas que não se leem.
pub fn data(content_dir: &std::path::Path) -> Result<GridData, SiteError> {
    let mut list = grid_page::weapons(content_dir)?;
    list.retain(|w| w.line.is_ok());
    Ok(GridData {
        json: grid_page::script_text(&json!({
            "armas": grid_page::weapons_json(&list),
        })),
        actions: list.iter().map(fita::action_label).collect(),
        conditions: conditions(content_dir)?,
    })
}

/// As condições que o Mestre marca à mão, por grupo, na ordem do catálogo: todas, menos as que o tabuleiro já sabe ou mede.
fn conditions(content_dir: &std::path::Path) -> Result<Vec<ConditionGroup>, SiteError> {
    let path = content_dir.join("data").join("condicoes.json");
    let text = std::fs::read_to_string(&path).map_err(io_error(&path))?;
    let all: Value =
        serde_json::from_str(&text).map_err(|e| SiteError::Page(format!("condicoes.json: {e}")))?;
    let list = |k: &str| all[k].as_array().cloned().unwrap_or_default();
    let word = |v: &Value, k: &str| v[k].as_str().unwrap_or_default().to_owned();
    let marks = list("lista");
    Ok(list("grupos")
        .iter()
        .map(|g| ConditionGroup {
            name: word(g, "nome"),
            marks: marks
                .iter()
                .filter(|c| c["grupo"] == g["id"])
                .map(|c| [word(c, "id"), word(c, "nome"), word(c, "nota")])
                .filter(|c| !MEASURED.contains(&c[0].as_str()))
                .collect(),
        })
        .collect())
}

/// A ajuda da página (tarefa 146): os gestos e a legenda das cores do desenho.
#[component]
fn HowToUse() -> impl IntoView {
    view! {
        <details class="mesa-ajuda">
            <summary>"Como usar"</summary>
            <ul>
                <li><b>"Escolher uma peça: "</b>"clique nela. Para soltar, aperte Esc, clique fora do tabuleiro ou use o botão “Soltar a peça”."</li>
                <li><b>"O menu: "</b>"clique com o botão da direita numa peça, numa porta ou no chão, ou segure o dedo ali, e o menu mostra o que dá para fazer e quanto custa. O que não dá agora fica apagado, com o motivo. Em verde-água fica o que o Mestre faz na hora, sem gastar Tick."</li>
                <li><b>"Andar: "</b>"com uma peça escolhida, clique no chão. Fora da luta ela anda na hora. Na luta, o clique dá a ordem, e ela anda quando você fecha o Tick."</li>
                <li><b>"Perseguir: "</b>"na luta, com uma peça escolhida, abra o menu da outra peça e escolha “Seguir” ou “Ir ao encontro”."</li>
                <li><b>"Escolher por onde a peça passa: "</b>"O botão “Traçar caminho”, no canto do tabuleiro, faz cada clique no chão pôr um ponto. “Ir” manda a peça por todos eles, e “Limpar caminho” os tira. Arraste um ponto para mudá-lo de lugar, ou clique nele, com o botão ligado, para tirá-lo. Sem o botão, Shift e clique no chão põe um ponto. Com um ponto posto, Shift também o põe sobre uma porta. O clique comum fecha o caminho, e a peça anda por todos. Esc tira o último ponto."</li>
                <li><b>"Saltar para baixo: "</b>"na luta, num mapa com alturas, aperte o botão, no canto do tabuleiro, e clique no chão abaixo da beira. Até 2 m, a peça desce andando, sem o botão. A régua e o registro dizem a altura, o teste do Aterrissar e o dano, para um corpo Médio e antes da Centelha: quem rola e anota é você."</li>
                <li><b>"A ordem continua: "</b>"se a peça não chegou, ela segue no Tick seguinte, até chegar, parar ou receber outra ordem. A régua diz quanto o caminho custa e quanto ela gasta por Tick."</li>
                <li><b>"Peça que ainda não entrou na luta: "</b>"o rótulo diz em que Tick ela entra. Feche o Tick até chegar lá."</li>
                <li><b>"Declarar: "</b>"com uma peça da luta escolhida, o painel “Ação”, abaixo do tabuleiro, declara o ataque, a Corrida ou o Salto dela. Os ataques da ficha ou do bestiário vêm primeiro na lista. A linha “Livres neste Tick” lembra quem falta, mas você pode fechar o Tick mesmo assim."</li>
                <li><b>"Desfazer só desta peça: "</b>"no painel “Ação”, a peça escolhida volta a como estava antes da última mudança dela. As outras peças e as portas ficam como estão. O “Refazer só desta peça” devolve a mudança, enquanto nada novo mexer nela."</li>
                <li><b>"Os nomes: "</b>"cada peça tem o nome em cima, e as de nome igual ganham um número. Com muita gente junta, parte dos nomes só aparece ao apontar a peça. O nome da escolhida tem a borda dourada. A peça que os jogadores não veem fica esmaecida, com o anel e o nome tracejados. O ponteiro sobre a peça mostra o rótulo inteiro."</li>
                <li><b>"A Vida e as condições: "</b>"com uma peça escolhida, o quadro dela, abaixo do tabuleiro, tem um campo de número e os botões de dano e de cura. O dano é o que já passou da Absorção. Em 0 ou menos, a peça desmaia e cai sozinha, e perde a ação e o caminho. A cura que a deixa com 1 ou mais a acorda no chão. “Não desmaia” a mantém de pé. As condições são só marcas, com um clique para pôr e outro para tirar, e o efeito é você quem aplica. A morte também é uma marca sua: o quadro avisa quando a Vida chega ao limite. Nada disso gasta Tick, e o Desfazer devolve cada um."</li>
                <li><b>"O dano vai para a ficha: "</b>"quando você encerra o combate, a tela lista os personagens com dano diferente do da ficha. Marque quem leva o dano. Nada passa sem a sua marca. O botão “Passar o dano para a ficha”, ao lado do “Reabrir o combate”, abre a lista de novo."</li>
                <li><b>"Cair e se levantar: "</b>"no menu da peça, “Cair” a derruba na hora. A caída tem “Levantar-se”, que na luta gasta 3 Ticks, e “Levantar-se agora”, que é seu e não gasta nada. Se há alguém em cima dela, ela fica de pé no lugar livre mais perto."</li>
                <li><b>"Completar já: "</b>"no painel “Ação”, faz a peça escolhida terminar agora a ação e o caminho dela, sem fechar o Tick. As outras peças não andam. A linha ao lado do botão diz o que ela completa."</li>
                <li><b>"Os pedidos dos jogadores: "</b>"quando um jogador escolhe “Outra coisa…”, o pedido aparece no registro, no ponto do tabuleiro e na lista “Pedidos dos jogadores”, aonde o botão “Pedidos” leva. Responda recusando, deixando de graça ou pondo um preço em Ticks: com preço, a ação só vale quando o jogador confirma."</li>
                <li><b>"Portas: "</b>"clique na porta para abrir ou fechar. Com uma peça escolhida, quem abre é ela. Na luta, ela vai até a porta e gasta 2 Ticks. Fechar depressa, com Shift e clique (sem caminho começado) ou pelo menu da porta, gasta 1 Tick e faz barulho. Fora da luta ela age na hora, e precisa alcançar a porta. O botão “Porta pelo Mestre” abre ou fecha de qualquer lugar, na hora."</li>
                <li><b>"Pôr uma peça: "</b>"escolha a criatura, a ficha ou os três números da improvisada, e clique no tabuleiro. Pelo teclado, as setas levam o ponto e Enter põe. A criatura e a improvisada entram escondidas, a não ser que você desmarque."</li>
                <li><b>"Reposicionar, Revelar uma porta e Porta pelo Mestre "</b>"armam o próximo clique no tabuleiro."</li>
                <li><b>"Modo livre: "</b>"ligado, arraste uma peça para pô-la noutro lugar, ou clique no chão com ela escolhida, e clique nas portas de onde quiser. Nada disso gasta Tick. Ele fica ligado até você desligar. A peça continua sem caber em cima de outra ou dentro de um muro."</li>
                <li><b>"Medir um ataque: "</b>"com uma peça escolhida, aponte outra. A régua diz se o ataque vem pela frente, pelo flanco ou pelas costas, se alcança e quanto a outra está coberta. Os objetos do mapa ainda não entram na cobertura."</li>
                <li><b>"Medir uma área: "</b>"Explosão, Leque e Linha desenham a área no chão e dizem quem ela pega. O Leque e a Linha saem da peça escolhida. É só uma régua: nada se grava, ninguém mais vê, e o clique no chão não manda a peça. Esc, ou o mesmo botão, desliga."</li>
                <li><b>"Desfazer: "</b>"desfaz o último acontecimento, um por vez. O Tick sai inteiro, com os esbarrões dele."</li>
                <li><b>"Refazer: "</b>"traz de volta o que você acabou de desfazer, um gesto por vez. Depois de um acontecimento novo, não há mais o que refazer."</li>
                <li><b>"Nome e anotação: "</b>"o nome é o que os jogadores veem. A anotação só você lê: se a peça de um jogador esbarrar nesta, o texto volta no registro e as duas ficam em destaque."</li>
                <li><b>"Câmera: "</b>"arraste para girar, com Shift para mover, e use a roda do mouse para aproximar. No toque, dois dedos movem e aproximam. O botão Tela cheia, no canto do tabuleiro, faz ele ocupar a tela toda, e o mesmo botão sai. Nela, o botão Painel abre a Ação, a fita do tempo e a Iniciativa ao lado do tabuleiro."</li>
                <li><b>"Pelo teclado, com o foco no tabuleiro: "</b>"N escolhe a próxima peça, e Shift e N, a anterior. As setas levam o ponto de chegada pelo chão, e com Shift ele anda mais. Enter fecha o caminho, e Shift e Enter põe um ponto de passagem. A tecla de menu, ou Shift e F10, abre o menu do que o ponto alcançou, ou da peça escolhida; nele, as setas andam, Enter escolhe e Esc fecha."</li>
            </ul>
            <p class="mesa-legenda"><span class="mesa-cor-porta">"porta fechada"</span><span class="mesa-cor-aberta">"porta aberta (a folha fica virada)"</span><span class="mesa-cor-janela">"janela"</span><span class="mesa-cor-secreta">"porta secreta, que os jogadores não veem"</span></p>
        </details>
    }
}

/// Os pedidos de "Outra coisa…". Fica logo depois da ação: quem pediu está à espera.
#[component]
fn PetitionPanel() -> impl IntoView {
    view! {
        <section class="pedidos" aria-labelledby=ids::ASKS_TITLE>
            <h2 id=ids::ASKS_TITLE>"Pedidos dos jogadores"</h2>
            <p class="muted">"O que cada um quer tentar além do que o menu oferece. Com preço, a ação só vale quando o jogador confirma."</p>
            <p class="muted pedidos-fala" id=ids::ASKS_SAID role="status">"Lendo os pedidos…"</p>
            <div class="pedidos-lista" id=ids::ASKS_LIST></div>
        </section>
    }
}

/// O painel da ação, abaixo do tabuleiro: quem está livre no Tick, a peça escolhida, o formulário da declaração e desistir.
#[component]
fn ActionPanel(actions: Vec<String>) -> impl IntoView {
    let options = actions
        .iter()
        .enumerate()
        .map(|(i, label)| view! { <option value=i.to_string()>{label.clone()}</option> })
        .collect_view();
    view! {
        <section class="grid-fita mesa-acao" aria-labelledby="mesa-acao-titulo">
            <h2 id="mesa-acao-titulo">"Ação"</h2>
            <p class="mesa-livres" id=ids::FREE hidden></p>
            <p id=ids::ACT_STATE role="status" tabindex="-1">"Escolha uma peça para declarar a ação dela."</p>
            <div id=ids::ACT_FORM role="group" aria-label="Declarar uma ação" hidden>
                <div class="grid-fita-barra">
                    <label>"Ação " <select id=ids::ACT_WHAT>
                        <option value="">"escolha"</option>
                        <option value="corrida">"Corrida"</option>
                        <option value="salto">"Salto"</option>
                        <option value="outra">"Outro ataque, com a régua digitada"</option>
                        // na criatura, este item abre as armas, que ficam fechadas
                        <option value="livro" hidden disabled>"Abrir as armas do livro…"</option>
                        <optgroup id=ids::ACT_BOOK label="Armas do livro">{options}</optgroup>
                    </select></label>
                    <span class="grid-grupo" id=ids::ACT_TYPED role="group" aria-label="A régua do ataque, em Ticks" hidden>
                        <label>"Preparo " <input type="number" id=ids::ACT_WINDUP min="1" max="99" inputmode="numeric"/></label>
                        <label>"Golpes " <input type="number" id=ids::ACT_BLOWS min="1" max="9" inputmode="numeric"/></label>
                        <label>"Recuperação " <input type="number" id=ids::ACT_RECOVERY min="0" max="99" inputmode="numeric"/></label>
                        <label><input type="checkbox" id=ids::ACT_RANGED/>" a distância"</label>
                    </span>
                    <span id=ids::ACT_FLURRY_ROW hidden>
                        <label>"Rajada " <input type="number" id=ids::ACT_FLURRY min="1" max="9" inputmode="numeric"/></label>
                    </span>
                    <span class="grid-grupo" id=ids::ACT_STRIKE role="group" aria-label="O golpe" hidden>
                        <label>"Mirar " <input type="number" id=ids::ACT_AIM min="0" max="3" inputmode="numeric"/></label>
                        <label><input type="checkbox" id=ids::ACT_CHARGE/>" Investida"</label>
                    </span>
                    <button type="button" class="btn" id=ids::ACT_DECLARE disabled>"Declarar"</button>
                </div>
                <ul class="mesa-rolagens" id=ids::ACT_ROLLS aria-label="O que rolar em cada ataque desta peça" hidden></ul>
                <p class="grid-fita-aviso" id=ids::ACT_PREVIEW role="status"></p>
            </div>
            <button type="button" class="btn" id=ids::ACT_ENTER hidden>"Dar a Iniciativa"</button>
            <button type="button" class="btn" id=ids::ACT_GIVE_UP hidden>"Desistir da ação"</button>
            <button type="button" class="btn" id=ids::ACT_COMPLETE aria-describedby=ids::ACT_COMPLETE_TEXT hidden>"Completar já"</button>
            <p class="grid-fita-aviso" id=ids::ACT_COMPLETE_TEXT></p>
            <button type="button" class="btn" id=ids::PIECE_UNDO aria-describedby=ids::PIECE_UNDO_TEXT hidden>"Desfazer só desta peça"</button>
            <p class="grid-fita-aviso" id=ids::PIECE_UNDO_TEXT></p>
            <button type="button" class="btn" id=ids::PIECE_REDO aria-describedby=ids::PIECE_REDO_TEXT hidden>"Refazer só desta peça"</button>
            <p class="grid-fita-aviso" id=ids::PIECE_REDO_TEXT></p>
            <p class="muted">"O tabuleiro cuida só do tempo: em quem é o golpe, o acerto e o dano se resolvem na mesa. O grupo não vê a ação das suas peças, a não ser a do aliado com as intenções à mostra."</p>
        </section>
    }
}

/// O painel de pôr uma peça, com as três origens. Os textos sobre a escolha ficam ao lado dela.
#[component]
fn PlacePanel(base: String) -> impl IntoView {
    let [creature, sheet, improvised] = ids::PLACE_FROM;
    let [creature_part, sheet_part, improvised_part] = ids::PLACE_PART;
    view! {
        <div class="mesa-por" id=ids::PLACE_PANEL role="group" aria-label="Pôr uma peça" data-bestiario=format!("{base}{}", super::table_bestiary::TABLE_BESTIARY_FILE) hidden>
            <div class="mesa-por-pe" role="radiogroup" aria-label="De onde ela vem">
                <label><input type="radio" name="mesa-por-de" id=creature checked/>" Criatura do bestiário"</label>
                <label><input type="radio" name="mesa-por-de" id=sheet/>" Ficha da mesa"</label>
                <label><input type="radio" name="mesa-por-de" id=improvised/>" Improvisada"</label>
            </div>
            <div class="mesa-por-lista" id=creature_part>
                <label>"Procurar " <input type="search" id=ids::PLACE_SEARCH autocomplete="off"/></label>
                <select id=ids::PLACE_FOUND size="6" aria-label="Criaturas achadas"></select>
            </div>
            <div class="mesa-por-lista" id=sheet_part hidden>
                <label>"Ficha " <select id=ids::PLACE_SHEET><option value="">"escolha"</option></select></label>
            </div>
            <div class="mesa-por-pe" id=improvised_part hidden>
                <label>"Raciocínio " <input type="number" id=ids::PLACE_WITS min="0" max="6" value="1" inputmode="numeric"/></label>
                <label>"Prontidão " <input type="number" id=ids::PLACE_ALERTNESS min="0" max="6" value="0" inputmode="numeric"/></label>
                <label>"Destreza " <input type="number" id=ids::PLACE_DEXTERITY min="1" max="7" value="1" inputmode="numeric"/></label>
            </div>
            <div class="mesa-por-pe">
                <label>"Nome que só você vê " <input type="text" id=ids::PLACE_NAME size="24" autocomplete="off"/></label>
                <label>"Lado " <select id=ids::PLACE_SIDE>
                    <option value="0">"jogadores"</option>
                    <option value="1" selected>"inimigos"</option>
                </select></label>
                <label>"Dono " <select id=ids::PLACE_OWNER>
                    <option value="">"Mestre"</option>
                </select></label>
                <label><input type="checkbox" id=ids::PLACE_HIDDEN checked/>" entra escondida"</label>
            </div>
            <div class="mesa-por-pe" id=ids::PLACE_REACH_ROW hidden>
                <label>"Alcance, em centímetros " <input type="number" id=ids::PLACE_REACH min="1" max="100000" inputmode="numeric"/></label>
            </div>
            <div class="mesa-por-pe" id=ids::PLACE_CLIMB_ROW role="group" aria-label="A escalada da criatura" hidden>
                <label><input type="checkbox" id=ids::PLACE_CLIMBS/>" anda em paredes"</label>
                <label>"Passo na parede, em centímetros " <input type="number" id=ids::PLACE_CLIMB_STEP min="1" max="100000" inputmode="numeric"/></label>
                <label><input type="checkbox" id=ids::PLACE_CLIMB_CEILING/>" vai ao teto"</label>
            </div>
            <div class="mesa-por-pe">
                <button type="button" class="btn" id=ids::PLACE_ARM>"Clique no tabuleiro para pôr"</button>
                <label><input type="checkbox" id=ids::PLACE_MANY/>" pôr várias seguidas"</label>
                <span class="grid-tick-n" id=ids::PLACE_SAID role="status"></span>
            </div>
        </div>
        <p class="mesa-por-linha" id=ids::PLACE_LINE hidden>
            <span id=ids::PLACE_LINE_TEXT role="status"></span>
            <button type="button" class="btn mini" id=ids::PLACE_STOP>"Desistir"</button>
        </p>
    }
}

/// O quadro da peça escolhida: o que o banco guarda de quem veio do painel de pôr.
#[component]
fn OwnPanel(conditions: Vec<ConditionGroup>) -> impl IntoView {
    let buttons = |list: &'static [Button]| {
        list.iter()
            .map(|b| view! { <button type="button" class="btn" data-gesto=b.key title=b.hint>{b.text}</button> })
            .collect_view()
    };
    let fields = ["Vida máxima", "Não letal", "Letal", "Agravado"]
        .into_iter()
        .zip(ids::LIFE_FIELDS)
        .map(|(name, id)| view! { <label>{name}" "<input type="number" id=id min="0" step="1" inputmode="numeric" autocomplete="off"/></label> })
        .collect_view();
    let groups = conditions
        .into_iter()
        .map(|g| {
            let name = g.name.clone();
            let marks = g
                .marks
                .into_iter()
                .map(|[id, name, note]| view! { <button type="button" class="btn mini" data-gesto="marcar" data-condicao=id aria-pressed="false" title=note>{name}</button> })
                .collect_view();
            view! { <div class="mesa-vida-linha" role="group" aria-label=name><b>{g.name}</b>{marks}</div> }
        })
        .collect_view();
    view! {
        <section class="mesa-peca" id=ids::OWN_PANEL aria-labelledby="mesa-peca-titulo" hidden>
            <h2 id="mesa-peca-titulo">"A peça escolhida"</h2>
            <p class="muted">"Só você vê este quadro."</p>
            <dl id=ids::OWN_LIST></dl>
            <button type="button" class="btn" id=ids::CARD_SEE aria-haspopup="dialog" hidden></button>
            // aqui, e não ao lado da caixa: na barra de cima a frase empurraria o tabuleiro com o ponteiro nele
            <p id=ids::ALLY_TELLS role="status" hidden>{ALLY_TELLS}</p>
            <p class="mesa-linha-aviso" id=ids::LIFE_DEATH role="status" hidden>"A Vida chegou ao limite da morte. Se a peça morreu, ponha nela a marca “Morto”."</p>
            <div class="mesa-vida" id=ids::LIFE_GESTURES>
                <h3>"Dano e cura"</h3>
                <div class="mesa-vida-linha" id=ids::LIFE_ROW role="group" aria-label="Dano e cura">
                    <label>"Quanto "<input type="number" id=ids::LIFE_AMOUNT min="1" step="1" inputmode="numeric" autocomplete="off"/></label>
                    <span class="mesa-vida-linha" role="group" aria-label="Dano, já sem a Absorção">"Dano: "{buttons(&HARMS)}</span>
                    <span class="mesa-vida-linha" role="group" aria-label="Cura">"Cura: "{buttons(&CURES)}</span>
                </div>
                <div class="mesa-vida-linha">
                    <button type="button" class="btn" id=ids::LIFE_STAYS_UP data-gesto="nao-desmaia" aria-pressed="false" title="Em 0 ou menos, ela segue de pé e age. Fica ligado até você desligar">"Não desmaia"</button>
                </div>
                <details id=ids::LIFE_ADJUST>
                    <summary id=ids::LIFE_ADJUST_TITLE>"Ajustar a Vida"</summary>
                    <div class="mesa-vida-linha">
                        {fields}
                        <button type="button" class="btn" data-gesto="ajustar">"Gravar"</button>
                        <button type="button" class="btn" id=ids::LIFE_TAKE data-gesto="tirar-vida" title="A peça fica sem Vida anotada">"Tirar a Vida"</button>
                    </div>
                </details>
                <p class="mesa-vida-fala" id=ids::LIFE_SAID role="status"></p>
            </div>
            <h3 id=ids::MARKS_TITLE tabindex="-1">"Condições"</h3>
            <ul class="mesa-condicoes" id=ids::MARKS_LIST></ul>
            <div class="mesa-vida" id=ids::MARKS_ADD>
                <p class="mesa-vida-fala" id=ids::MARKS_SAID role="status"></p>
                <details>
                    <summary>"Pôr ou tirar uma condição"</summary>
                    <label><input type="checkbox" id=ids::MARKS_SHOWN checked/>" o grupo vê a que eu puser"</label>
                    {groups}
                </details>
            </div>
        </section>
        <p class="muted mesa-rede" id=ids::OWN_FAILED role="status" hidden>"Não deu para ler os nomes e os números das peças. A tela tenta de novo quando você escolher outra."</p>
    }
}

/// A Vida dos inimigos à vista do grupo: vale para o combate todo, e não para a peça escolhida.
#[component]
fn FoesPanel() -> impl IntoView {
    view! {
        <section class="mesa-peca" aria-labelledby="mesa-inimigos-titulo">
            <h2 id="mesa-inimigos-titulo">"A Vida dos inimigos"</h2>
            <p id=ids::FOES_TEXT role="status">{FOES_OFF}</p>
            <button type="button" class="btn" id=ids::FOES aria-pressed="false" aria-describedby=ids::FOES_TEXT>"Mostrar a Vida dos inimigos aos jogadores"</button>
            <p class="mesa-vida-fala" id=ids::FOES_SAID role="status"></p>
        </section>
    }
}

/// O tabuleiro, com o que fica por cima dele.
#[component]
fn Board(base: String) -> impl IntoView {
    view! {
        <div class="grid-palco" id=ids::STAGE>
            <canvas id=ids::CANVAS class="grid-tela" data-ilustracoes=format!("{base}{PIECE_ART_FILE}") tabindex="0" role="application" aria-label="O tabuleiro do combate, desenhado em 3D"></canvas>
            <p class="mesa-livre-selo" id=ids::FREE_NOTE role="status"></p>
            <p class="mesa-aviso" id=ids::CLOSED role="status" hidden>"Este combate está encerrado. Dá para olhar, mas nada se grava nele."</p>
            <div class="grid-rotulos" aria-hidden="true">
                <span class="grid-rotulo grid-nome grid-escolhida" id=ids::LABELS[0] hidden></span>
                <span class="grid-rotulo grid-nome" id=ids::LABELS[1] hidden></span>
                <span class="grid-rotulo grid-regua" id=ids::RULER hidden></span>
            </div>
            <p class="grid-erro" id=ids::ERROR role="alert" hidden>"Este navegador não abriu o WebGL2: o tabuleiro não pode ser desenhado aqui."</p>
            <div class="grid-caminho" id=ids::WAY[0] role="group" aria-label="Caminho da peça" hidden>
                <button type="button" class="btn" id=ids::WAY[1] aria-pressed="false" title="Cada clique no chão põe um ponto por onde a peça passa">"Traçar caminho"</button>
                <button type="button" class="btn" id=ids::WAY[2] aria-disabled="true" title="Manda a peça até o último ponto">"Ir"</button>
                <button type="button" class="btn" id=ids::WAY[3] aria-disabled="true">"Limpar caminho"</button>
                <button type="button" class="btn" id=ids::WAY[4] aria-pressed="false" title="O próximo clique no chão é um salto da beira" hidden>"Saltar para baixo"</button>
                <button type="button" class="btn" id=ids::WAY[5] aria-pressed="false" title="O clique escolhe um lugar na parede: os muros sem topo sobem até o teto" hidden>"Na parede"</button>
                <button type="button" class="btn" id=ids::WAY[6] aria-pressed="false" title="O clique no chão escolhe o teto em cima dele" hidden>"No teto"</button>
            </div>
            <button type="button" class="btn grid-cheia" disabled>{centelha_grid_view::ids::FULL_ENTER}</button>
            <DrawerButton label=centelha_grid_view::ids::DRAWER_LABEL/>
        </div>
    }
}

/// A pergunta antes de encerrar.
#[component]
fn EndBox() -> impl IntoView {
    view! {
        <dialog class="ui-dlg perigo" id=ids::END_ASK aria-labelledby="mesa-encerrar-titulo">
            <div class="ui-dlg-head"><h2 class="ui-dlg-tit" id="mesa-encerrar-titulo">"Encerrar o combate"</h2></div>
            <div class="ui-dlg-corpo"><p class="ui-dlg-msg">"Ninguém mais age neste combate até você reabrir. Nada se apaga."</p></div>
            <div class="ui-dlg-pe">
                <button type="button" class="btn" id=ids::END_NO>"Cancelar"</button>
                <button type="button" class="btn perigo" id=ids::END_YES>"Encerrar"</button>
            </div>
        </dialog>
    }
}

/// A caixa que passa o dano do combate encerrado para a ficha de quem o Mestre marca.
#[component]
fn CarryBox() -> impl IntoView {
    view! {
        <dialog class="ui-dlg" id=ids::CARRY_ASK aria-labelledby=ids::CARRY_TITLE>
            <div class="ui-dlg-head"><h2 class="ui-dlg-tit" id=ids::CARRY_TITLE tabindex="-1" autofocus>"Passar o dano para a ficha"</h2></div>
            <div class="ui-dlg-corpo">
                <p class="ui-dlg-msg">"Marque quem leva para a ficha o dano deste combate. Ele entra no lugar do que a ficha tem, e as condições não passam. Dá para voltar aqui depois."</p>
                <ul class="mesa-passar" id=ids::CARRY_LIST></ul>
                <p class="ui-dlg-msg mesa-passar-fala" id=ids::CARRY_SAID role="status"></p>
            </div>
            <div class="ui-dlg-pe">
                <button type="button" class="btn" id=ids::CARRY_NO>"Fechar"</button>
                <button type="button" class="btn" id=ids::CARRY_YES>"Passar os marcados"</button>
            </div>
        </dialog>
    }
}

/// A caixa com a ficha resumida da peça, ou com o cartão do bestiário, que só o Mestre abre (ADR 0022).
#[component]
pub(super) fn PieceCardBox(base: String) -> impl IntoView {
    view! {
        <dialog class="ui-dlg mesa-cartao" id=card_ids::BOX aria-labelledby=card_ids::TITLE>
            <div class="ui-dlg-head">
                <h2 class="ui-dlg-tit" id=card_ids::TITLE></h2>
                <button type="button" class="ui-dlg-x" id=card_ids::SHUT aria-label="Fechar">"✕"</button>
            </div>
            <div class="ui-dlg-corpo">
                <p class="ui-dlg-msg"><span id=card_ids::NOTE></span>" "<a id=card_ids::PAGE data-base=base target="_blank" rel="noopener"></a></p>
                <p class="mesa-cartao-fala" id=card_ids::SAID role="status"></p>
                <div class="card-modal" id=card_ids::BODY tabindex="0" role="group" aria-labelledby=card_ids::TITLE></div>
            </div>
        </dialog>
    }
}

/// `mesa/combate/`.
#[component]
pub fn CombatPage(base: String, data: GridData) -> impl IntoView {
    let script = mount_script(&base);
    let card_base = base.clone();
    let (actions, conditions, data) = (data.actions, data.conditions, data.json);
    view! {
        <div class="grid-jogo mesa-combate">
            <div class="grid-topo">
                <h1>{TITLE}</h1>
                <p class="grid-aviso" id=ids::MODE_NOTE role="note" hidden></p>
                <HowToUse/>
                <button type="button" class="btn mini" id=ids::END>"Encerrar o combate"</button>
                <button type="button" class="btn mini" id=ids::CARRY hidden>"Passar o dano para a ficha"</button>
                <button type="button" class="btn mini mesa-livre" id=ids::FREE_MODE aria-pressed="false" title="Mudar o mapa sem gastar Tick">"Modo livre"</button>
                <span class="grid-grupo mesa-areas" role="group" aria-label="Medir uma área">
                    <button type="button" class="btn mini" id=ids::TOOLS[0] aria-pressed="false" title="Mede 3 m em volta do ponto. Nada se grava">"Explosão"</button>
                    <button type="button" class="btn mini" id=ids::TOOLS[1] aria-pressed="false" title="Mede 6 m da frente da peça escolhida. Nada se grava">"Leque"</button>
                    <button type="button" class="btn mini" id=ids::TOOLS[2] aria-pressed="false" title="Mede 10 m da frente da peça escolhida. Nada se grava">"Linha"</button>
                </span>
                <p class="muted mesa-rede" id=ids::NET_NOTE role="status" hidden></p>
                <p class="mesa-aviso" id=ids::NOTICE role="status">"Abrindo o combate…"</p>
                <div class="grid-ordens" role="group" aria-label="Ações do Mestre">
                    <button type="button" class="btn" id=ids::PLACE aria-expanded="false" aria-controls=ids::PLACE_PANEL>"Pôr uma peça"</button>
                    <button type="button" class="btn" id=ids::REVEAL aria-pressed="false">"Revelar uma porta"</button>
                    <button type="button" class="btn" id=ids::MASTER_DOOR aria-pressed="false">"Porta pelo Mestre"</button>
                    <button type="button" class="btn grid-tick" id=ids::TICK>"Fechar o Tick"</button>
                    <span class="grid-tick-n" role="status">"Tick " <span id=ids::TICK_N></span></span>
                    <button type="button" class="btn" id=ids::UNDO aria-describedby=ids::UNDO_PREVIEW>"Desfazer"</button>
                    <button type="button" class="btn" id=ids::REDO aria-describedby=ids::REDO_PREVIEW aria-disabled="true">"Refazer"</button>
                    <span class="grid-tick-n" id=ids::UNDO_PREVIEW role="status"></span>
                    <span class="grid-tick-n" id=ids::REDO_PREVIEW></span>
                    <button type="button" class="btn" id=ids::ASKS_GO title="Os pedidos de “Outra coisa…” dos jogadores">"Pedidos: " <span id=ids::ASKS_COUNT>"0"</span></button>
                    // sem peça escolhida, os botões somem e o lugar deles fica: o tabuleiro não pula
                    <span class="mesa-quebra"></span>
                    <div class="mesa-quem" id=ids::CHOSEN_BAR role="group" aria-label="A peça escolhida" data-vazia="">
                        <span class="grid-tick-n" id=ids::SELECTED role="status"></span>
                        <button type="button" class="btn" id=ids::RELEASE title="Ou aperte Esc, ou clique fora do tabuleiro" hidden>"Soltar a peça"</button>
                        <button type="button" class="btn" id=ids::REMOVE>"Tirar"</button>
                        <button type="button" class="btn" id=ids::REPOSITION aria-pressed="false">"Reposicionar"</button>
                        <button type="button" class="btn" id=ids::NOTE_OPEN aria-expanded="false" aria-controls=ids::NOTE_PANEL disabled>"Nome e anotação"</button>
                        <span class="grid-grupo" role="group" aria-label="Esconder e mostrar">
                            <button type="button" class="btn" id=ids::HIDE>"Esconder"</button>
                            <label><input type="checkbox" id=ids::MARK checked/>" com a marca"</label>
                            <button type="button" class="btn" id=ids::SHOW>"Mostrar"</button>
                        </span>
                        <span class="grid-grupo" role="group" aria-label="Aliado do grupo">
                            <button type="button" class="btn" id=ids::ALLY>"Aliar"</button>
                            <label><input type="checkbox" id=ids::ALLY_INTENTS/>" o grupo vê as intenções"</label>
                            <button type="button" class="btn" id=ids::UNALLY>"Desaliar"</button>
                        </span>
                    </div>
                    <span class="grid-tick-n grid-registro" id=ids::LOG role="log"></span>
                </div>
                <PlacePanel base=base.clone()/>
                <p class="muted mesa-rede" id=ids::NOTICES_NOTE role="status" hidden>"Não deu para ler os avisos agora. A tela tenta de novo sozinha."</p>
                <div class="mesa-anotacao" id=ids::NOTE_PANEL role="group" aria-labelledby=ids::NOTE_TITLE hidden>
                    <p class="mesa-anotacao-pe" id=ids::NAME_ROW hidden>
                        <label for=ids::NAME_TEXT>"Nome que o grupo inteiro vê"</label>
                        <input type="text" id=ids::NAME_TEXT size="24" autocomplete="off" placeholder="sem nome"/>
                        <button type="button" class="btn" id=ids::NAME_SAVE disabled>"Gravar o nome"</button>
                    </p>
                    <label id=ids::NOTE_TITLE for=ids::NOTE_TEXT>"Anotação da peça"</label>
                    <textarea id=ids::NOTE_TEXT rows="3" aria-describedby=ids::NOTE_COUNT placeholder="Volta como aviso quando a peça de um jogador esbarrar nesta."></textarea>
                    <div class="mesa-anotacao-pe">
                        <button type="button" class="btn" id=ids::NOTE_SAVE disabled>"Gravar"</button>
                        <button type="button" class="btn" id=ids::NOTE_ERASE disabled>"Apagar"</button>
                        <span class="grid-tick-n" id=ids::NOTE_COUNT></span>
                        <span class="grid-tick-n" id=ids::NOTE_STATUS role="status"></span>
                    </div>
                </div>
            </div>
            <Board base=base/>
        </div>
        <EndBox/>
        <CarryBox/>
        <PieceCardBox base=card_base/>
        <Drawer name="Painéis do Mestre" goes=vec![("mesa-acao-titulo", "Ação"), (ids::ASKS_TITLE, "Pedidos"), ("mesa-fita-titulo", "Fita"), (ids::INITIATIVE_TITLE, "Iniciativa")]>
            <OwnPanel conditions=conditions/>
            <ActionPanel actions=actions/>
            <PetitionPanel/>
            <section class="grid-fita" id=ids::FITA_PANEL aria-labelledby="mesa-fita-titulo">
                <h2 id="mesa-fita-titulo">"A fita do tempo"</h2>
                <p class="muted">"Os Ticks depois do de agora mostram o que acontece se ninguém der ordem nova. A borda tracejada é a ação que você está escolhendo e ainda não declarou."</p>
                <grid_page::FitaLetters/>
                <div class="fita-rolagem" id=ids::FITA></div>
            </section>
            <section class="grid-fita" id=ids::INITIATIVE_PANEL aria-labelledby=ids::INITIATIVE_TITLE>
                <h2 id=ids::INITIATIVE_TITLE tabindex="-1">"Iniciativa"</h2>
                <p class="muted">"As peças fora da luta. Digite a Iniciativa rolada de cada uma que entra (e o 1d6 do desempate, se houver) e mande. O botão de rolar soma o dado aos números da ficha ou do bestiário, só em quem está em branco."</p>
                <div id=ids::INITIATIVE_LIST></div>
                <button type="button" class="btn" id=ids::INITIATIVE_ROLL hidden>"Rolar quem falta"</button>
                <button type="button" class="btn" id=ids::INITIATIVE>"Entrar na luta"</button>
            </section>
            <section class="grid-fita" aria-labelledby="mesa-jogadores-titulo">
                <h2 id="mesa-jogadores-titulo">"Jogadores"</h2>
                <p class="muted">"Cada jogador vê o combate pelo link dele: é o mesmo para todos, e pede a conta de quem está na mesa."</p>
                <button type="button" class="btn" id=ids::PLAYER_LINK>"Copiar o link do jogador"</button>
            </section>
            <FoesPanel/>
        </Drawer>
        <script type="application/json" id=ids::DATA inner_html=data></script>
        <script type="module" inner_html=script></script>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_module_mounts_the_screen_from_its_own_package() {
        let s = mount_script("/centelha/");
        assert!(
            s.contains("import(\"/centelha/pkg/centelha_mesa_combate.js?v=versao-do-pacote\")")
        );
        assert!(s.contains("pkg/centelha_mesa_combate_bg.wasm?v=versao-do-pacote\""));
        assert!(s.contains("mesa_combate_montar(\"/centelha/\")"));
        assert!(s.contains(PACKAGE_FAILED_TEXT));
        // o cartão da peça vem dos pacotes dele, só quando alguém o pede, e a versão da página está uma vez em cada endereço
        assert!(s.contains("globalThis.centelhaCartaoDaPeca = {"));
        assert!(s.contains(
            "pacote(\"centelha_ficha_card\")).ficha_card_html(\"/centelha/\", ficha, opcoes)"
        ));
        assert!(s.contains(
            "pacote(\"centelha_criaturas\")).criatura_card_html(\"/centelha/\", id, imagem)"
        ));
        assert_eq!(s.matches(PKG_VERSION_MARK).count(), 2);
        assert!(!s.contains("fixture"));
    }

    #[test]
    fn the_conditions_are_the_ones_the_board_does_not_know() {
        let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../../content");
        let groups = conditions(std::path::Path::new(dir)).unwrap();
        assert_eq!(groups.len(), 6);
        assert!(groups.iter().all(|g| !g.name.is_empty()));
        let all: Vec<&str> = groups
            .iter()
            .flat_map(|g| &g.marks)
            .map(|m| m[0].as_str())
            .collect();
        assert_eq!(all.len(), 59 - MEASURED.len());
        assert!(all.contains(&"morto") && !all.contains(&"caido"));
    }

    #[test]
    fn the_fixture_files_are_the_map_and_one_log_per_step() {
        let files = fixture_files().unwrap();
        let count = std::fs::read_dir(STEPS_DIR).unwrap().count();
        assert!(count >= 40);
        assert_eq!(files.len(), 2 + count);
        assert_eq!(files[0], ("mapa.json".to_owned(), MAP_JSON.to_owned()));
        assert_eq!(
            files[1],
            ("por-peca.json".to_owned(), PLACINGS_JSON.to_owned())
        );
        assert_eq!(files[2], ("passo-00.json".to_owned(), "[]".to_owned()));
        assert!(files[3].1.starts_with(r#"[{"v":1,"seq":1,"tipo":"porta""#));
        assert_eq!(files[41].0, "passo-39.json");
        assert_eq!(files[count + 1].0, format!("passo-{:02}.json", count - 1));
        // o passo 20 (refazer) e o 21 (aplicar) não acrescentam eventos
        assert_eq!(files[21].1, files[23].1);
    }
}
