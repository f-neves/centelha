//! A página `personagem/` (a ficha salva, F4a, tarefa 071): abrir `?id=` só para ler, ou criar o personagem
//! novo de `?novo=1[&mesa=]`.
//!
//! Port do HTML fixo de `src/pages/personagem.astro` do site atual. O gerador escreve o aviso de contas não
//! configuradas, o "Carregando…", a caixa de erro, o cabeçalho (o "voltar", a linha da mesa, o nome, os oito
//! campos de identidade já no cabeçalho, a linha do XP), a caixa do recado e o esqueleto da ficha com a aba
//! História (os quatro textos). O que vem do banco é da tela `centelha_telas::personagem`, no pacote da conta
//! (ADR 0009), que o módulo desta página ([`mount_script`]) carrega na abertura.
//!
//! O painel é a ilha da ficha, no pacote da ficha, a mesma de `ficha/`: com `data-ficha="salva"` ela não lê nem
//! grava o `localStorage` da `ficha/` e espera a ficha que a tela da conta deixa em `#ficha-salva`. Os dois
//! pacotes são pedidos juntos na abertura; a ponte entre eles é só o DOM.
//!
//! O retrato (o quadro, a faixa de ações, a barra de zoom e a ampliação) e os arquivos (a lista e as ferramentas do
//! dono) também saem daqui, escondidos (F4d, tarefa 103): a tela os mostra a quem serve e os liga. Os dois
//! seletores de arquivo ficam atrás de botões, que o teclado alcança (no site atual eram `<label>`).

use leptos::prelude::*;

use super::CONTA_PKG_NAME;
use super::sheet_page::SheetSkeleton;

/// O caminho da página.
pub const PATH: &str = "personagem";
/// O título.
pub const TITLE: &str = "Personagem";
/// A descrição.
pub const DESCRIPTION: &str = "Ficha do personagem ligada à sua conta.";

/// O texto que troca o "Carregando…" quando o pacote da conta não carrega (regra 9, como em `mesas/`).
pub const PACKAGE_FAILED_TEXT: &str = super::mesas_page::PACKAGE_FAILED_TEXT;

/// O módulo da página: com o Supabase configurado, carrega o pacote da conta e monta a tela; sem ele, mostra o
/// aviso.
#[must_use]
pub fn mount_script(base: &str) -> String {
    let url = format!("{base}pkg/{CONTA_PKG_NAME}.js");
    format!(
        "const setup = document.getElementById(\"setup\"), loading = document.getElementById(\"carregando\");
if (document.querySelector('meta[name=\"centelha-supabase-url\"]')) {{
  setup.hidden = true;
  loading.hidden = false;
  try {{
    const {{ default: init, conta_montar_personagem }} = await import(\"{url}\");
    await init();
    await conta_montar_personagem(\"{base}\");
  }} catch (e) {{
    loading.textContent = \"{PACKAGE_FAILED_TEXT}\";
    loading.classList.add(\"erro\");
  }}
}} else {{
  loading.hidden = true;
  setup.hidden = false;
}}"
    )
}

/// Os oito campos de identidade da ficha da mesa, na ordem clássica (o site atual os reescreve antes de montar a
/// ficha e os sobe para o cabeçalho; aqui já nascem lá).
fn identity_row() -> impl IntoView {
    view! {
        <div class="idrow">
            <label>"Nome"<input class="txt" data-id="nome" placeholder="Seu herói"/></label>
            <label>"Título"<input class="txt" data-id="titulo" placeholder="ex.: o Bravo"/></label>
            <label>"Jogador"<input class="txt" data-id="jogador"/></label>
            <label>"Raça"<select class="racasel" id="raca-sel"></select></label>
            <label>"Altura"<input class="txt" data-id="altura" placeholder="ex.: 1,85 m"/></label>
            <label>"Peso"<input class="txt" data-id="peso" placeholder="ex.: 90 kg"/></label>
            <label>"Idade"<input class="txt" data-id="idade" placeholder="ex.: 24 anos"/></label>
            <label>"Conceito"<input class="txt" data-id="conceito" placeholder="ex.: Paladino"/></label>
        </div>
    }
}

/// `personagem/`. `accounts`: o build tem o endereço e a chave pública do Supabase.
#[component]
#[expect(
    clippy::needless_pass_by_value,
    reason = "componente do Leptos: as props chegam por valor"
)]
pub fn CharacterPage(
    base: String,
    accounts: bool,
    data: Vec<(&'static str, String)>,
    techniques: String,
    strain: centelha_data::StrainRules,
    craft: centelha_data::craft::CraftData,
) -> impl IntoView {
    let script = mount_script(&base);
    view! {
        <div id="setup" class="aviso" hidden=accounts>
            <strong>"Área de contas ainda não configurada."</strong>
            <p class="muted">"Falta ligar o Supabase. Veja " <code>"supabase/README.md"</code> "."</p>
        </div>

        <div id="carregando" class="muted" hidden=!accounts>"Carregando…"</div>
        <div id="erro" class="erro" hidden></div>

        <div id="pg" data-ficha="salva" hidden>
            <p class="voltar"><a id="link-mesa" href="#">"‹ voltar"</a></p>

            <header class="pers-cab">
                <div class="retrato">
                    <div class="retrato-frame" id="retrato-frame" title="Clique para ampliar" hidden>
                        <img id="retrato-img" alt="Retrato do personagem"/>
                        // as ações da imagem ficam sobre ela, no rodapé do quadro; no enquadramento a mesma faixa
                        // vira a barra de zoom, e o quadro não muda de tamanho
                        <div class="retrato-barra" id="retrato-barra" hidden>
                            <div class="retrato-dupla">
                                <button type="button" class="btn retrato-bt" id="retrato-ajustar">"Ajustar enquadramento"</button>
                                <button type="button" class="btn retrato-bt perigo" id="retrato-del">"Excluir imagem"</button>
                            </div>
                            <div class="retrato-ajuste">
                                <input type="range" class="retrato-range" id="retrato-range" min="1" max="3" step="0.05" value="1" aria-label="Zoom da imagem"/>
                                <button type="button" class="btn retrato-bt" id="retrato-concluir">"Concluir"</button>
                            </div>
                        </div>
                    </div>
                    // no celular a faixa sai de cena e as mesmas duas ações viram botões comuns abaixo do quadro
                    <div class="retrato-fora" id="retrato-fora" hidden>
                        <button type="button" class="btn" id="retrato-ajustar-fora">"Ajustar enquadramento"</button>
                        <button type="button" class="btn perigo" id="retrato-del-fora">"Excluir imagem"</button>
                    </div>
                    <div class="retrato-acoes" id="retrato-acoes" hidden>
                        <button type="button" class="btn retrato-btn" id="retrato-enviar" hidden>"Enviar imagem"</button>
                        <input type="file" id="retrato-file" accept="image/*" hidden/>
                    </div>
                </div>
                <div class="pers-ident">
                    <span id="pers-mesa" class="muted pers-mesa"></span>
                    <h1 id="pers-nome" class="cinzel">"Personagem"</h1>
                    <div class="ident-slot" id="ident-slot">{identity_row()}</div>
                    <div class="xp-linha">
                        <span id="xp-nota" class="xp-nota"></span>
                        <div id="mestre-xp" class="mestre-xp" hidden>
                            <label>"XP do personagem "<input type="number" id="xp-input" min="0"/></label>
                            <button class="btn primary" id="xp-salvar">"Salvar XP"</button>
                            <span id="xp-salvo" class="salvo"></span>
                        </div>
                        <span id="status-acoes" class="status-acoes"></span>
                    </div>
                </div>
            </header>

            <div class="retrato-lb" id="retrato-lb" hidden><img id="retrato-lb-img" alt="Retrato ampliado"/></div>

            <div id="revisao-box" class="aviso revisao" hidden></div>

            <div id="ficha-wrap" hidden>
                <SheetSkeleton base=base.clone() data techniques strain craft=craft.clone() saved=true>
                    <div class="ftab" data-ftab="historia">
                        <section class="bloco">
                            <h2 class="barh">"Descrição, História, Background & Anotações"</h2>
                            <div class="textos">
                                <label>"Descrição"<textarea data-campo="descricao" rows="4" placeholder="Aparência, personalidade, traços marcantes…"></textarea></label>
                                <label>"História"<textarea data-campo="historia" rows="6" placeholder="De onde vem, o que viveu…"></textarea></label>
                                <label>"Background"<textarea data-campo="background" rows="5" placeholder="Origem, laços, motivações…"></textarea></label>
                                <label>"Anotações"<textarea data-campo="anotacoes" rows="5" placeholder="Notas livres do jogador…"></textarea></label>
                            </div>
                            <span id="txt-status" class="salvo"></span>
                        </section>
                    </div>
                    // os arquivos também são da aba História no celular
                    <div class="ftab" data-ftab="historia">
                        <section class="bloco">
                            <h2 class="barh">"Arquivos "<small>"(imagens, PDFs, documentos, links)"</small></h2>
                            <div class="arq-tools" id="arq-tools" hidden>
                                <button type="button" class="btn" id="arq-enviar">"Enviar arquivo"</button>
                                <input type="file" id="arq-file" hidden/>
                                <span class="arq-link-row">
                                    <input type="url" id="arq-link-url" placeholder="Colar link (https://…)" aria-label="Endereço do link"/>
                                    <input type="text" id="arq-link-nome" placeholder="Nome (opcional)" aria-label="Nome do link"/>
                                    <button class="btn" id="arq-link-add" type="button">"+ link"</button>
                                </span>
                            </div>
                            <ul id="arqs" class="arqs"></ul>
                        </section>
                    </div>
                </SheetSkeleton>
            </div>
        </div>
        <script type="module" inner_html=script></script>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_module_mounts_the_screen_only_with_the_configuration() {
        let s = mount_script("/centelha/");
        assert!(s.contains("import(\"/centelha/pkg/centelha_conta.js\")"));
        assert!(s.contains("conta_montar_personagem(\"/centelha/\")"));
        assert!(s.contains("centelha-supabase-url"));
        assert!(s.contains(PACKAGE_FAILED_TEXT));
    }
}
