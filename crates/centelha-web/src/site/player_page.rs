//! A página `mesa/jogador/` (tarefa 145): o combate da mesa do lado do jogador. Pede login (a marca
//! `centelha-exige-login`), fica fora do menu e da busca, com `noindex`; o jogador entra pelo link que o Mestre manda,
//! `mesa/jogador/?id=<uuid>`.
//!
//! A tela vem no pacote próprio da página (`centelha-mesa-jogador`), que não leva nada do que é só do Mestre. O módulo da
//! página ([`mount_script`]) o carrega na abertura.

use centelha_grid_view::ids::player as ids;
use leptos::prelude::*;

use super::combat_page::{PieceCardBox, card_loader};
use super::creature_art::PIECE_ART_FILE;
use super::drawer::{Drawer, DrawerButton};
use super::{MESA_JOGADOR_PKG_NAME, PKG_VERSION_MARK};

/// O caminho da página.
pub const PATH: &str = "mesa/jogador";
/// O título.
pub const TITLE: &str = "Combate do grupo";
/// A descrição.
pub const DESCRIPTION: &str =
    "O combate da mesa do lado do jogador: o que o grupo vê no tabuleiro e a fita do tempo.";

/// O texto do aviso quando o pacote não carrega.
pub const PACKAGE_FAILED_TEXT: &str = super::mesas_page::PACKAGE_FAILED_TEXT;

/// O módulo da página: carrega o pacote e monta a tela. O da ficha resumida só se baixa no primeiro clique em "Ver a ficha".
#[must_use]
pub fn mount_script(base: &str) -> String {
    let url = format!("{base}pkg/{MESA_JOGADOR_PKG_NAME}.js?v={PKG_VERSION_MARK}");
    let wasm = format!("{base}pkg/{MESA_JOGADOR_PKG_NAME}_bg.wasm?v={PKG_VERSION_MARK}");
    let notice = ids::NOTICE;
    let cards = card_loader(base, &wasm, false);
    format!(
        "try {{
  const {{ default: init, mesa_jogador_montar }} = await import(\"{url}\");
  {cards}
  await init({{ module_or_path: wasm }});
  mesa_jogador_montar();
}} catch (e) {{
  const s = document.getElementById(\"{notice}\");
  s.textContent = \"{PACKAGE_FAILED_TEXT}\";
  s.hidden = false;
}}"
    )
}

/// A ajuda da página, fechada até quem joga a abrir.
#[component]
fn HowToUse() -> impl IntoView {
    view! {
        <details class="mesa-ajuda">
            <summary>"Como usar"</summary>
            <ul>
                <li>"Clique na sua peça para escolhê-la. Depois, clique no chão para andar, ou numa porta para abrir ou fechar. Fora da luta, a peça precisa alcançar a porta."</li>
                <li>"Na luta, a peça vai até a porta e gasta 2 Ticks para abrir ou fechar. Fechar depressa, com Shift e clique (sem caminho começado) ou pelo menu da porta, gasta 1 Tick e faz barulho."</li>
                <li>"Fora da luta, a peça anda na hora. Na luta, o clique dá a ordem, e ela anda quando o Mestre fecha o Tick. Se não chegou, segue no Tick seguinte. Uma ordem nova troca a anterior. O caminho dela fica tracejado no tabuleiro, e o botão Parar, na peça escolhida ou sob o ponteiro, a cancela."</li>
                <li>"Para escolher por onde a peça passa: o botão “Traçar caminho”, no canto do tabuleiro, faz cada clique no chão pôr um ponto. “Ir” manda a peça por todos eles, e “Limpar caminho” os tira. Arraste um ponto para mudá-lo de lugar, ou clique nele, com o botão ligado, para tirá-lo. Sem o botão, Shift e clique no chão põe um ponto. Com um ponto posto, Shift também o põe sobre uma porta. O clique comum fecha o caminho, e a peça anda por todos. Esc tira o último ponto."</li>
                <li>"Para saltar de uma beira de mais de 2 m, na luta: o botão “Saltar para baixo”, no canto do tabuleiro, e um clique no chão lá embaixo. A régua diz a altura, o teste e o dano para um corpo Médio, antes da Centelha. Até 2 m, a peça desce andando."</li>
                <li>"Clique com o botão da direita numa peça, numa porta ou no chão, ou segure o dedo ali, e o menu mostra o que a sua peça pode fazer e quanto custa. O que não dá agora fica apagado, com o motivo. Na luta, o clique comum na peça de outro também abre o menu, para segui-la ou ir ao encontro dela."</li>
                <li>"Para tentar o que o menu não tem, escolha nele “Outra coisa…” e escreva ao Mestre. Ele pode recusar, deixar de graça ou pôr um preço em Ticks. O preço só se gasta quando você confirma, embaixo do tabuleiro."</li>
                <li>"Para ver a ficha da sua peça, clique nela com o botão da direita e escolha “Ver a ficha”. A Vida que vale no combate é a do tabuleiro."</li>
                <li>"A régua conta só o que o grupo vê: a peça pode parar antes."</li>
                <li>"Arraste para girar o tabuleiro, com a tecla Shift para mover, e use a roda do mouse para aproximar. No toque, dois dedos movem e aproximam. O botão Tela cheia, no canto do tabuleiro, faz ele ocupar a tela toda, e o mesmo botão sai. Nela, o botão Fita mostra a fita do tempo."</li>
                <li>"Pelo teclado, com o foco no tabuleiro: N escolhe a sua peça, as setas levam o ponto de chegada pelo chão (com Shift, ele anda mais), Enter fecha o caminho, e Shift e Enter põe um ponto de passagem. A tecla de menu, ou Shift e F10, abre o menu do que o ponto alcançou, ou da sua peça; nele, as setas andam, Enter escolhe e Esc fecha."</li>
            </ul>
        </details>
    }
}

/// `mesa/jogador/`.
#[component]
#[expect(
    clippy::needless_pass_by_value,
    reason = "componente do Leptos: as props chegam por valor"
)]
pub fn PlayerPage(base: String) -> impl IntoView {
    let script = mount_script(&base);
    view! {
        <div class="grid-jogo mesa-jogador">
            <div class="grid-topo">
                <h1>{TITLE}</h1>
                <HowToUse/>
                <p class="mesa-aviso" id=ids::NOTICE role="status">"Abrindo o combate…"</p>
                <p class="muted mesa-rede" id=ids::NET_NOTE role="status" hidden></p>
                <div class="grid-ordens">
                    <span class="grid-tick-n" role="status">"Tick " <span id=ids::TICK_N></span></span>
                    <span class="grid-tick-n" id=ids::SELECTED role="status"></span>
                    <span class="grid-tick-n" id=ids::SEAT role="status"></span>
                    <button type="button" class="btn" id=ids::TURN aria-pressed="false" title="Depois, clique no ponto para onde a peça vai olhar" hidden>"Virar"</button>
                    <button type="button" class="btn" id=ids::RELEASE title="Ou aperte Esc, ou clique fora do tabuleiro" hidden>"Soltar"</button>
                </div>
            </div>
            <p class="muted mesa-fala" id=ids::SAID role="status"></p>
            <div class="grid-palco" id=ids::STAGE>
                <canvas id=ids::CANVAS class="grid-tela" data-ilustracoes=format!("{base}{PIECE_ART_FILE}") tabindex="0" role="application" aria-label="O tabuleiro do combate como o grupo o vê, desenhado em 3D"></canvas>
                <p class="mesa-aviso" id=ids::CLOSED role="status" hidden>"O Mestre encerrou este combate. Dá para olhar, mas nenhum gesto vale."</p>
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
                <DrawerButton label="Fita"/>
            </div>
        </div>
        <Drawer name="A fita do tempo" goes=Vec::new()>
            <section class="pedidos" id=ids::ASKS aria-labelledby="jogador-pedidos-titulo" hidden>
                <h2 id="jogador-pedidos-titulo">"O pedido ao Mestre"</h2>
                <div class="pedidos-lista" id=ids::ASKS_LIST></div>
                <p class="muted pedidos-fala" id=ids::ASKS_SAID role="status"></p>
            </section>
            <section class="mesa-peca" id=ids::LIFE aria-labelledby="jogador-vida-titulo" hidden>
                <h2 id="jogador-vida-titulo">"A Vida e as condições"</h2>
                <dl id=ids::LIFE_LIST></dl>
            </section>
            <section class="grid-fita" aria-labelledby="jogador-fita-titulo">
                <h2 id="jogador-fita-titulo">"A fita do tempo"</h2>
                <p class="muted">"As peças do grupo. Os Ticks depois do de agora mostram o que acontece se ninguém agir de novo. Quem declara o ataque é o Mestre: diga a ele o que a sua peça faz."</p>
                <super::grid_page::FitaLetters/>
                <div class="fita-rolagem" id=ids::FITA></div>
            </section>
        </Drawer>
        <PieceCardBox base=base.clone()/>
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
            s.contains("import(\"/centelha/pkg/centelha_mesa_jogador.js?v=versao-do-pacote\")")
        );
        assert!(s.contains("pkg/centelha_mesa_jogador_bg.wasm?v=versao-do-pacote\""));
        assert!(s.contains("mesa_jogador_montar()"));
        assert!(s.contains(PACKAGE_FAILED_TEXT));
        assert!(!s.contains("mesa_combate"));
        assert!(s.contains(
            "pacote(\"centelha_ficha_card\")).ficha_card_html(\"/centelha/\", ficha, opcoes)"
        ));
        assert!(!s.contains("criatura"), "o cartão do bestiário é do Mestre");
    }
}
