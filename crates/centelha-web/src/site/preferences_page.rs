//! A página `configuracoes/` (as preferências de leitura, F12, tarefa 105).
//!
//! Port do HTML fixo de `src/pages/configuracoes.astro` do site atual. O gerador escreve as seções, os botões, os
//! controles deslizantes, as caixas vazias da paleta e do contraste e a linha da conta; quem acende, preenche e
//! grava é a tela `centelha_telas::preferencias`, que vem no pacote próprio da página (`centelha-preferencias`): o módulo desta página
//! ([`mount_script`]) o carrega na abertura, com ou sem o Supabase configurado (sem ele, as preferências ficam
//! neste aparelho).
//!
//! Diferenças de propósito (R25):
//! - a página é de todo leitor: sem o portão de administrador ("Verificando o acesso…") e com as seções à vista
//!   desde o HTML;
//! - o texto de abertura e a descrição dizem que os ajustes são de quem lê, e não "o padrão de todos os leitores".

use leptos::prelude::*;

use super::PREFERENCIAS_PKG_NAME;

/// O caminho da página.
pub const PATH: &str = "configuracoes";
/// O título.
pub const TITLE: &str = "Configurações";
/// A descrição.
pub const DESCRIPTION: &str = "Suas preferências de leitura: tema, largura da coluna, colunas, tabelas, fonte, entrelinha e cores. Cada leitor ajusta as suas.";

/// O texto que a linha de estado mostra quando o pacote não carrega.
pub const PACKAGE_FAILED_TEXT: &str = super::mesas_page::PACKAGE_FAILED_TEXT;

/// O módulo da página: carrega o pacote da conta e monta a tela.
#[must_use]
pub fn mount_script(base: &str) -> String {
    let url = format!("{base}pkg/{PREFERENCIAS_PKG_NAME}.js");
    format!(
        "try {{
  const {{ default: init, preferencias_montar }} = await import(\"{url}\");
  await init();
  await preferencias_montar(\"{base}\");
}} catch (e) {{
  const s = document.getElementById(\"cfg-conta\");
  s.textContent = \"{PACKAGE_FAILED_TEXT}\";
  s.classList.add(\"erro\");
}}"
    )
}

/// Um botão de escolha (`data-v`), com o detalhe miúdo embaixo.
fn choice(v: &'static str, label: &'static str, small: Option<&'static str>) -> impl IntoView {
    view! {
        <button class="btn" data-v=v>
            {label}
            {small.map(|s| view! { " " <small>{s}</small> })}
        </button>
    }
}

/// O botão de uma paleta, com as cinco cores dela.
fn palette(v: &'static str, label: &'static str, colors: [&'static str; 5]) -> impl IntoView {
    view! {
        <button class="btn" data-v=v>
            {label}
            <span class="paleta-cores" aria-hidden="true">
                {colors
                    .into_iter()
                    .map(|c| view! { <i style=format!("background:{c}")></i> })
                    .collect_view()}
            </span>
        </button>
    }
}

/// O controle deslizante do "Ajuste fino" e a saída dele.
fn range(
    label: &'static str,
    key: &'static str,
    min: &'static str,
    max: &'static str,
    step: &'static str,
) -> impl IntoView {
    view! {
        <label class="cfg-range">
            {label}
            <input type="range" data-cfg=key min=min max=max step=step/>
            <output data-out=key></output>
        </label>
    }
}

/// `configuracoes/`.
#[component]
#[expect(
    clippy::needless_pass_by_value,
    clippy::too_many_lines,
    reason = "componente do Leptos: as props chegam por valor, e o HTML da página é um bloco só, na ordem do site atual"
)]
pub fn PreferencesPage(base: String) -> impl IntoView {
    let script = mount_script(&base);
    view! {
        <h1>"Configurações"</h1>

        <div id="cfg-conteudo">
        <p class="lead">
            "Diagramação do livro, do seu jeito. Os ajustes valem na hora, são só seus e ficam guardados "
            <strong>"neste aparelho"</strong>
            "; com a sua conta, acompanham você nos outros. Esta própria página obedece a eles: mexa e veja o texto reagir."
        </p>

        <section class="cfg-sec">
            <h2>"Tema"</h2>
            <div class="btn-row" id="cfg-tema">
                <button class="btn" data-tema="classico" title="Pergaminho e safira">"Clássico"</button>
                <button class="btn" data-tema="escuro" title="Tema escuro">"Escuro"</button>
                <button class="btn" data-tema="legivel" title="Alto contraste">"Legível"</button>
            </div>
        </section>

        <section class="cfg-sec">
            <h2>"Paleta"</h2>
            <p class="muted">"O conjunto de cores do site. Cada paleta tem a versão do Clássico e a do Escuro; o Legível é um só, pelo contraste. As cores que você mudou uma a uma, mais abaixo, continuam por cima da paleta."</p>
            <div class="btn-row" data-presets="paleta" data-tipo="texto">
                {palette("ouro", "Ouro e ameixa", ["#fbb913", "#44334e", "#191b24", "#234a46", "#f3e9d6"])}
                {palette("teal", "Teal", ["#3fc9c2", "#0b3b47", "#15171c", "#d9b85f", "#f3e9d2"])}
            </div>
        </section>

        <section class="cfg-sec">
            <h2>"Fundo do site"</h2>
            <p class="muted">"O " <strong>"Fundo Arcano"</strong> ": brumas de teal e ouro, brasas subindo devagar e o círculo de invocação ao pé da página. É decoração, então o texto vem primeiro: onde ele aparece, a área de leitura ganha uma superfície mais calma por cima. O tema " <strong>"Legível"</strong> " não o mostra em nenhum caso, porque existe para o contraste máximo."</p>
            <div class="btn-row" data-presets="fundo" data-tipo="texto">
                {choice("site", "Site inteiro", None)}
                {choice("ficha", "Apenas na Ficha", None)}
            </div>
            {range("Intensidade", "decoForca", "0", "1.4", "0.05")}
        </section>

        <section class="cfg-sec">
            <h2>"Largura do texto"</h2>
            <p class="muted">"A medida da coluna de leitura. A faixa confortável fica entre 45 e 75 caracteres por linha; acima disso o olho perde a linha ao voltar. No modo de 2 colunas, este valor vale para " <strong>"cada"</strong> " coluna."</p>
            <div class="btn-row" data-presets="largTexto">
                {choice("36", "Estreita", Some("36rem"))}
                {choice("46", "Média", Some("46rem"))}
                {choice("60", "Larga", Some("60rem"))}
                {choice("70", "Clássica", Some("70rem"))}
            </div>
            {range("Ajuste fino", "largTexto", "30", "75", "1")}
        </section>

        <section class="cfg-sec">
            <h2>"Alinhamento da coluna"</h2>
            <p class="muted">"Onde a coluna de leitura se apoia dentro da página. Centrada é o padrão de livro; encostada à esquerda deixa a mancha sempre à mesma distância do menu, o que ajuda quem lê em tela larga e não quer mover os olhos de um lado para o outro ao trocar de página."</p>
            <div class="btn-row" data-presets="alinha" data-tipo="texto">
                {choice("centro", "Centralizada", None)}
                {choice("esquerda", "À esquerda", None)}
            </div>
        </section>

        <section class="cfg-sec">
            <h2>"Margem lateral"</h2>
            <p class="muted">"O respiro entre a coluna e as bordas da área de conteúdo. No celular fica sempre em 1rem, que é o mínimo para o texto não encostar na moldura da tela."</p>
            <div class="btn-row" data-presets="margem">
                {choice("0", "Sem margem", None)}
                {choice("3", "Padrão", Some("3rem"))}
                {choice("6", "Ampla", Some("6rem"))}
            </div>
            {range("Ajuste fino", "margem", "0", "10", "0.5")}
        </section>

        <section class="cfg-sec">
            <h2>"Justificação"</h2>
            <p class="muted">"Texto justificado alinha as duas laterais, com hifenização em português para não abrir buracos entre as palavras. Vale só no desktop: numa coluna de celular a justificação estraga o espacejamento."</p>
            <div class="btn-row" data-presets="justificar" data-tipo="texto">
                {choice("false", "Alinhado à esquerda", None)}
                {choice("true", "Justificado", None)}
            </div>
        </section>

        <section class="cfg-sec">
            <h2>"Colunas de texto"</h2>
            <p class="muted">"Duas colunas lado a lado, como a página de um livro. Só em telas largas (acima de 1100px); no celular é sempre uma. Tabelas, callouts e fórmulas atravessam as duas."</p>
            <div class="btn-row" data-presets="colunas">
                {choice("1", "1 coluna", None)}
                {choice("2", "2 colunas", None)}
            </div>
        </section>

        <section class="cfg-sec">
            <h2>"Largura máxima das tabelas"</h2>
            <p class="muted">"As tabelas dos capítulos podem exceder a coluna de texto, centralizadas sobre ela (o padrão de livro). Aqui se define o teto. As tabelas das ferramentas (Área do Mestre, Equipamentos) não mudam."</p>
            <div class="btn-row" data-presets="largTabela">
                {choice("0", "Igual ao texto", None)}
                {choice("48", "Padrão", Some("48rem"))}
                {choice("60", "Larga", Some("60rem"))}
            </div>
            {range("Ajuste fino", "largTabela", "36", "64", "1")}
            <div class="table-wrap"><table>
                <thead><tr><th>"Arma de exemplo"</th><th>"Velocidade"</th><th>"Dano"</th><th>"Acerto"</th><th>"Defesa"</th><th>"Mãos"</th></tr></thead>
                <tbody>
                    <tr><td>"Espada longa"</td><td>"6"</td><td>"1d6"</td><td>"+1"</td><td>"+1"</td><td>"1"</td></tr>
                    <tr><td>"Montante"</td><td>"7"</td><td>"2d6"</td><td>"0"</td><td>"−1"</td><td>"2"</td></tr>
                </tbody>
            </table></div>
        </section>

        <section class="cfg-sec">
            <h2>"Largura da Ficha de Personagem"</h2>
            <p class="muted">"Vale para a Ficha e para a página do personagem salvo."</p>
            <div class="btn-row" data-presets="largFicha">
                {choice("60", "Padrão", Some("60rem"))}
                {choice("72", "Larga", Some("72rem"))}
                {choice("0", "Tela toda", None)}
            </div>
            {range("Ajuste fino", "largFicha", "54", "90", "1")}
        </section>

        <section class="cfg-sec">
            <h2>"Fonte do corpo"</h2>
            <div class="btn-row" data-presets="fonteCorpo">
                {choice("17", "Pequena", Some("17px"))}
                {choice("18.9", "Padrão", Some("18,9px"))}
                {choice("21", "Grande", Some("21px"))}
            </div>
            {range("Ajuste fino", "fonteCorpo", "16", "22", "0.5")}
        </section>

        <section class="cfg-sec">
            <h2>"Entrelinha"</h2>
            <div class="btn-row" data-presets="entrelinha">
                {choice("1.45", "Compacta", Some("1,45"))}
                {choice("1.62", "Padrão", Some("1,62"))}
                {choice("1.8", "Arejada", Some("1,8"))}
            </div>
            {range("Ajuste fino", "entrelinha", "1.3", "2", "0.05")}
        </section>

        <section class="cfg-sec">
            <h2>"Barra de rolagem"</h2>
            <p class="muted">"Vale para a barra da janela e para a do menu lateral. As cores saem da paleta do tema em uso, então cada estilo acompanha Clássico, Escuro e Legível. Role a caixa abaixo para ver a escolha."</p>
            <div class="btn-row" data-presets="barra" data-tipo="texto">
                {choice("nativa", "Nativa", Some("do sistema"))}
                {choice("fina", "Fina", Some("discreta"))}
                {choice("editorial", "Editorial", Some("trilha marcada"))}
                {choice("dourada", "Dourada", Some("lombada"))}
                {choice("teal", "Teal", Some("cor do site"))}
            </div>
            <div class="cfg-rolagem">
                <p>"Um ataque compara o total de dados do agressor contra a Defesa apropriada: Física, Social ou Mental, escolhida pelo " <em>"como"</em> " da ação."</p>
                <p>"A Centelha entra em toda Defesa com peso um. Não há multiplicador oculto em lugar nenhum da conta."</p>
                <p>"Projéteis rápidos só admitem Esquiva, ou o uso de um escudo hábil que cubra ao menos trinta por cento do corpo."</p>
                <p>"Armas de duas mãos concedem um único ataque. A empunhadura dupla concede um por mão."</p>
            </div>
        </section>

        <section class="cfg-sec">
            <h2>"Cores"</h2>
            <p class="muted">"Cada cor do site é uma variável usada em vários lugares ao mesmo tempo, então mexer numa muda o site inteiro de uma vez: é assim que ele fica coerente. A paleta é " <strong>"por tema"</strong> ", e você está editando o tema em uso agora (" <b id="cor-tema-atual"></b> "): troque de tema acima para editar outro. Cada cor mostra " <strong>"onde aparece"</strong> "; o ↺ do lado devolve só aquela ao padrão."</p>
            <div id="cfg-paleta"></div>

            <h3 class="cor-h3">"Contraste"</h3>
            <p class="muted">"A razão entre a cor da frente e a do fundo em cada par que o site realmente usa. A norma pede " <strong>"4,5:1"</strong> " para texto corrido e " <strong>"3:1"</strong> " para texto grande ou elemento de interface. Abaixo de 3:1 a combinação não é legível, e a página avisa."</p>
            <div id="cfg-contraste" class="cor-contraste"></div>

            <div class="btn-row cor-acoes">
                <button class="btn" id="cor-reset-tema">"Restaurar as cores deste tema"</button>
                <button class="btn" id="cor-reset-todas">"Restaurar as cores dos três temas"</button>
            </div>
        </section>

        <section class="cfg-sec">
            <h2>"Guardar & restaurar"</h2>
            <p id="cfg-conta" class="muted"></p>
            <div class="btn-row">
                <button class="btn" id="cfg-reset">"Restaurar padrão"</button>
                <button class="btn" id="cfg-json" title="Copia os valores atuais em JSON">"Copiar JSON"</button>
                <span id="cfg-status" class="muted" role="status" aria-live="polite"></span>
            </div>
        </section>
        </div>
        <script type="module" inner_html=script></script>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_module_mounts_the_screen_always() {
        let s = mount_script("/centelha/");
        assert!(s.contains("import(\"/centelha/pkg/centelha_preferencias.js\")"));
        assert!(s.contains("preferencias_montar(\"/centelha/\")"));
        assert!(!s.contains("centelha-supabase-url"));
        assert!(s.contains(PACKAGE_FAILED_TEXT));
    }
}
