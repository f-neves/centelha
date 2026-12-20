//! A página `mesa/combate/` (tarefa 135): a mesa de verdade do lado do Mestre, ainda sem rede. Pede login (a marca
//! `centelha-exige-login`: sem sessão, `account.js` manda para `entrar/?proximo=`), fica fora do menu e da busca,
//! com `noindex`, e nenhuma página leva a ela por enquanto.
//!
//! A tela vem no pacote próprio da página (`centelha-mesa-combate`): o desenho do Grid com o `Board` do motor. O
//! módulo da página ([`mount_script`]) o carrega na abertura. Ela abre só os combates de teste: o mapa e os eventos
//! das fixtures da mesa do motor (`crates/centelha-grid/tests/fixtures/mesa/`), que o gerador grava em
//! `mesa/combate/fixtures/` (o `mapa.json` e um `passo-NN.json` por passo do cenário, os eventos até ele), e o
//! `?fixture=passo-NN` escolhe qual. Cada gesto vira uma intenção, mandada a um servidor de mentira que roda as
//! chamadas do servidor no navegador; a próxima tarefa troca esse transporte pela função `mesa-intencao`.

use centelha_grid_view::ids::mesa as ids;
use centelha_grid_view::mesa::step_log;
use leptos::prelude::*;

use super::MESA_COMBATE_PKG_NAME;

/// O caminho da página.
pub const PATH: &str = "mesa/combate";
/// O título.
pub const TITLE: &str = "Combate";
/// A descrição.
pub const DESCRIPTION: &str = "O combate da mesa do lado do Mestre: o tabuleiro, a fita do tempo e as ações, numa versão de teste.";

/// A pasta das fixtures em `dist/`, sem o caminho base.
pub const FIXTURES_DIR: &str = "mesa/combate/fixtures";

/// O texto do aviso quando o pacote não carrega.
pub const PACKAGE_FAILED_TEXT: &str = super::mesas_page::PACKAGE_FAILED_TEXT;

/// O mapa do Mestre das fixtures, byte a byte.
pub const MAP_JSON: &str = include_str!("../../../centelha-grid/tests/fixtures/mesa/mapa.json");

/// Os passos do cenário das fixtures, em ordem (`cenario/NN-*.json`). Um passo novo no motor entra aqui: o teste
/// `the_fixture_files_are_the_map_and_one_log_per_step` conta os arquivos da pasta.
pub const STEPS: &[&str] = &[
    include_str!("../../../centelha-grid/tests/fixtures/mesa/cenario/00-novo-combate.json"),
    include_str!(
        "../../../centelha-grid/tests/fixtures/mesa/cenario/01-mestre-abre-a-secreta.json"
    ),
    include_str!("../../../centelha-grid/tests/fixtures/mesa/cenario/02-por-a-peca-1.json"),
    include_str!("../../../centelha-grid/tests/fixtures/mesa/cenario/03-por-a-peca-2.json"),
    include_str!("../../../centelha-grid/tests/fixtures/mesa/cenario/04-por-a-peca-3.json"),
    include_str!("../../../centelha-grid/tests/fixtures/mesa/cenario/05-porta-longe.json"),
    include_str!("../../../centelha-grid/tests/fixtures/mesa/cenario/06-mover.json"),
    include_str!("../../../centelha-grid/tests/fixtures/mesa/cenario/07-porta-perto.json"),
    include_str!("../../../centelha-grid/tests/fixtures/mesa/cenario/08-peca-de-outro.json"),
    include_str!("../../../centelha-grid/tests/fixtures/mesa/cenario/09-peca-que-nao-existe.json"),
    include_str!("../../../centelha-grid/tests/fixtures/mesa/cenario/10-porta-na-secreta.json"),
    include_str!("../../../centelha-grid/tests/fixtures/mesa/cenario/11-porta-no-muro.json"),
    include_str!("../../../centelha-grid/tests/fixtures/mesa/cenario/12-rota-pela-secreta.json"),
    include_str!("../../../centelha-grid/tests/fixtures/mesa/cenario/13-rota-pelo-muro.json"),
    include_str!("../../../centelha-grid/tests/fixtures/mesa/cenario/14-iniciativa.json"),
    include_str!("../../../centelha-grid/tests/fixtures/mesa/cenario/15-ordem-do-jogador.json"),
    include_str!("../../../centelha-grid/tests/fixtures/mesa/cenario/16-ordem-do-mestre.json"),
    include_str!("../../../centelha-grid/tests/fixtures/mesa/cenario/17-fechar-o-tick.json"),
    include_str!(
        "../../../centelha-grid/tests/fixtures/mesa/cenario/18-desfazer-o-fechamento.json"
    ),
    include_str!("../../../centelha-grid/tests/fixtures/mesa/cenario/19-fechar-de-novo.json"),
    include_str!("../../../centelha-grid/tests/fixtures/mesa/cenario/20-refazer-do-comeco.json"),
    include_str!("../../../centelha-grid/tests/fixtures/mesa/cenario/21-aplicar.json"),
    include_str!("../../../centelha-grid/tests/fixtures/mesa/cenario/22-esconder-com-marca.json"),
    include_str!("../../../centelha-grid/tests/fixtures/mesa/cenario/23-esconder-de-novo.json"),
    include_str!("../../../centelha-grid/tests/fixtures/mesa/cenario/24-mostrar.json"),
    include_str!("../../../centelha-grid/tests/fixtures/mesa/cenario/25-esconder-sem-marca.json"),
    include_str!("../../../centelha-grid/tests/fixtures/mesa/cenario/26-esconder-de-jogador.json"),
    include_str!(
        "../../../centelha-grid/tests/fixtures/mesa/cenario/27-esconder-peca-de-jogador.json"
    ),
    include_str!(
        "../../../centelha-grid/tests/fixtures/mesa/cenario/28-mostrar-a-que-esta-a-mostra.json"
    ),
    include_str!(
        "../../../centelha-grid/tests/fixtures/mesa/cenario/29-por-escondida-de-jogador.json"
    ),
    include_str!("../../../centelha-grid/tests/fixtures/mesa/cenario/30-por-escondida.json"),
    include_str!("../../../centelha-grid/tests/fixtures/mesa/cenario/31-desfazer-a-escondida.json"),
    include_str!("../../../centelha-grid/tests/fixtures/mesa/cenario/32-aliar-com-intencoes.json"),
    include_str!("../../../centelha-grid/tests/fixtures/mesa/cenario/33-aliar-de-novo.json"),
    include_str!("../../../centelha-grid/tests/fixtures/mesa/cenario/34-aliar-sem-intencoes.json"),
    include_str!("../../../centelha-grid/tests/fixtures/mesa/cenario/35-aliar-de-jogador.json"),
    include_str!(
        "../../../centelha-grid/tests/fixtures/mesa/cenario/36-aliar-peca-de-jogador.json"
    ),
    include_str!("../../../centelha-grid/tests/fixtures/mesa/cenario/37-esconder-o-aliado.json"),
    include_str!("../../../centelha-grid/tests/fixtures/mesa/cenario/38-desaliar.json"),
    include_str!("../../../centelha-grid/tests/fixtures/mesa/cenario/39-desaliar-de-novo.json"),
];

/// Os arquivos que o gerador grava em [`FIXTURES_DIR`]: o mapa e, para cada passo do cenário, os eventos até ele.
///
/// # Errors
///
/// Um passo do cenário que não se lê (as fixtures são do motor e um teste do motor as confere).
pub fn fixture_files() -> Result<Vec<(String, String)>, String> {
    let mut files = vec![("mapa.json".to_owned(), MAP_JSON.to_owned())];
    for n in 0..STEPS.len() {
        files.push((format!("passo-{n:02}.json"), step_log(STEPS, n)?));
    }
    Ok(files)
}

/// O módulo da página: carrega o pacote e monta a tela.
#[must_use]
pub fn mount_script(base: &str) -> String {
    let url = format!("{base}pkg/{MESA_COMBATE_PKG_NAME}.js");
    let notice = ids::NOTICE;
    format!(
        "try {{
  const {{ default: init, mesa_combate_montar }} = await import(\"{url}\");
  await init();
  await mesa_combate_montar(\"{base}\");
}} catch (e) {{
  const s = document.getElementById(\"{notice}\");
  s.textContent = \"{PACKAGE_FAILED_TEXT}\";
  s.hidden = false;
}}"
    )
}

/// O bloco de dados da página: onde estão as fixtures. As ilustrações das peças ficam para a tarefa das fichas.
#[must_use]
pub fn data_json(base: &str) -> String {
    format!("{{\"fixtures\":\"{base}{FIXTURES_DIR}/\",\"artes\":[]}}")
}

/// `mesa/combate/`.
#[component]
#[expect(
    clippy::needless_pass_by_value,
    reason = "componente do Leptos: as props chegam por valor"
)]
pub fn CombatPage(base: String) -> impl IntoView {
    let script = mount_script(&base);
    let data = data_json(&base);
    view! {
        <div class="grid-jogo mesa-combate">
            <div class="grid-topo">
                <h1>{TITLE}</h1>
                <p class="grid-aviso" role="note">
                    <strong>"Versão de teste."</strong>
                    " O combate é um dos combates de teste e roda só neste navegador: nada vai para a mesa."
                </p>
                <p class="mesa-aviso" id=ids::NOTICE role="status">"Abrindo o combate…"</p>
                <div class="grid-ordens" role="group" aria-label="Ações do Mestre">
                    <span class="grid-grupo" role="group" aria-label="Pôr uma peça">
                        <button type="button" class="btn" id=ids::PLACE aria-pressed="false">"Pôr"</button>
                        <label>"Lado " <select id=ids::PLACE_SIDE>
                            <option value="0">"jogadores"</option>
                            <option value="1" selected>"inimigos"</option>
                        </select></label>
                        <label>"Jogador " <input type="number" id=ids::PLACE_OWNER min="1" inputmode="numeric" placeholder="Mestre" size="5"/></label>
                        <label><input type="checkbox" id=ids::PLACE_HIDDEN/>" já escondida"</label>
                    </span>
                    <button type="button" class="btn" id=ids::REMOVE>"Tirar"</button>
                    <button type="button" class="btn" id=ids::REPOSITION aria-pressed="false">"Reposicionar"</button>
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
                    <button type="button" class="btn" id=ids::REVEAL aria-pressed="false">"Revelar uma porta"</button>
                    <button type="button" class="btn grid-tick" id=ids::TICK>"Fechar o Tick"</button>
                    <span class="grid-tick-n" role="status">"Tick " <span id=ids::TICK_N></span></span>
                    <button type="button" class="btn" id=ids::UNDO>"Desfazer"</button>
                    <span class="grid-tick-n" id=ids::SELECTED role="status"></span>
                    <span class="grid-tick-n grid-registro" id=ids::LOG role="log"></span>
                </div>
            </div>
            <div class="grid-palco" id=ids::STAGE>
                <canvas id=ids::CANVAS class="grid-tela" aria-label="O tabuleiro do combate, desenhado em 3D"></canvas>
                <div class="grid-rotulos" aria-hidden="true">
                    <span class="grid-rotulo" id=ids::LABELS[0] hidden></span>
                    <span class="grid-rotulo" id=ids::LABELS[1] hidden></span>
                    <span class="grid-rotulo grid-regua" id=ids::RULER hidden></span>
                </div>
                <p class="grid-erro" id=ids::ERROR role="alert" hidden>"Este navegador não abriu o WebGL2: o tabuleiro não pode ser desenhado aqui."</p>
            </div>
        </div>
        <section class="grid-fita" aria-labelledby="mesa-fita-titulo">
            <h2 id="mesa-fita-titulo">"A fita do tempo"</h2>
            <div class="fita-rolagem" id=ids::FITA></div>
            <h3>"Iniciativa"</h3>
            <p class="muted">"As peças fora da luta. Digite a Iniciativa rolada de cada uma que entra (e o 1d6 do desempate, se houver) e mande."</p>
            <div id=ids::INITIATIVE_LIST></div>
            <button type="button" class="btn" id=ids::INITIATIVE>"Entrar na luta"</button>
        </section>
        <p class="muted">"Clique numa peça para escolhê-la (de novo, ou Esc, para soltar). Com uma peça escolhida, o caminho até o ponteiro aparece no chão, e a régua diz o que o motor responderia: fora da luta, a peça anda o caminho; na luta, o clique dá a ordem para o Tick. Clique numa porta para abri-la ou fechá-la (age a peça escolhida, ou o Mestre sem peça). Pôr, Reposicionar e Revelar armam o próximo clique no tabuleiro. Cada ação vai para a mesa, e a tela só muda com a resposta; a recusa aparece no registro com o motivo."</p>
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
        assert!(s.contains("import(\"/centelha/pkg/centelha_mesa_combate.js\")"));
        assert!(s.contains("mesa_combate_montar(\"/centelha/\")"));
        assert!(s.contains(PACKAGE_FAILED_TEXT));
        assert_eq!(
            data_json("/c/"),
            r#"{"fixtures":"/c/mesa/combate/fixtures/","artes":[]}"#
        );
    }

    #[test]
    fn the_fixture_files_are_the_map_and_one_log_per_step() {
        let files = fixture_files().unwrap();
        assert_eq!(files.len(), 1 + STEPS.len());
        // um passo novo nas fixtures do motor entra na lista acima (o teste conta os arquivos da pasta)
        let dir = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../centelha-grid/tests/fixtures/mesa/cenario"
        );
        assert_eq!(STEPS.len(), std::fs::read_dir(dir).unwrap().count());
        assert_eq!(files[0], ("mapa.json".to_owned(), MAP_JSON.to_owned()));
        assert_eq!(files[1], ("passo-00.json".to_owned(), "[]".to_owned()));
        assert!(files[2].1.starts_with(r#"[{"v":1,"seq":1,"tipo":"porta""#));
        assert_eq!(files[40].0, "passo-39.json");
        // o passo 20 (refazer) e o 21 (aplicar) não acrescentam eventos
        assert_eq!(files[20].1, files[22].1);
    }
}
