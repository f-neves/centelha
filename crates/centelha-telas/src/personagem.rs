//! A tela de `personagem/` (a ficha salva, F4a, tarefa 071): abrir `?id=` só para ler, ou criar o personagem
//! novo de `?novo=1[&mesa=]` e ir para ele.
//!
//! Port da parte de leitura do `<script>` de `src/pages/personagem.astro` do site atual. Os elementos são os do
//! HTML fixo que o gerador escreve (`centelha-web`, `site/personagem_page.rs`); os `id` estão em [`ids`]. O que
//! a página decide (quem é quem, o "voltar", a trilha, o XP, o recado) vem pronto do `FichaApi` (tarefa 085);
//! aqui só se escreve.
//!
//! O painel da ficha não é desta tela: ele é a ilha da ficha, no pacote da ficha. A ponte é o DOM
//! ([`Page::sheet`]): a tela grava a ficha lida em `<script type="application/json" id="ficha-salva">` pelo
//! `textContent` e dispara `centelha:ficha-salva`; a ilha, que vê `data-ficha="salva"` na página, lê de lá.
//!
//! Diferença temporária (até a F4b): `can_edit` fica ignorado e tudo é só leitura, para todos; o editor de XP do
//! mestre, as ações de aprovação, o retrato e os arquivos ficam de fora.

#[cfg(target_arch = "wasm32")]
mod browser;
#[cfg(target_arch = "wasm32")]
pub use browser::montar;

use centelha_supabase::{CharacterView, Crumb, FichaApi, Opened, Target, character_link};

use crate::{UNREACHABLE_TEXT, escape, login_url};

/// Os `id` dos elementos da página.
pub mod ids {
    pub const LOADING: &str = "carregando";
    pub const ERROR: &str = "erro";
    pub const PAGE: &str = "pg";
    pub const BACK: &str = "link-mesa";
    pub const NAME: &str = "pers-nome";
    pub const TABLE: &str = "pers-mesa";
    pub const XP_NOTE: &str = "xp-nota";
    pub const REVIEW: &str = "revisao-box";
    pub const SHEET_WRAP: &str = "ficha-wrap";
    /// O elemento com a ficha para o painel (o mesmo nome que a ilha da ficha procura).
    pub const SHEET_DATA: &str = "ficha-salva";
}

/// O evento que avisa a ilha da ficha que a ficha chegou.
pub const SHEET_EVENT: &str = "centelha:ficha-salva";

/// O atributo do elemento da ficha com o XP que o mestre definiu (`budgetValor`): presente, a ficha é de mesa e o
/// XP não se escolhe (`budgetLocked`).
pub const SHEET_BUDGET: &str = "data-orcamento";

/// Os quatro textos, pelo `data-campo` de cada caixa.
pub const TEXT_FIELDS: [&str; 4] = ["descricao", "historia", "background", "anotacoes"];

/// O que a tela faz na página. A página de verdade é o DOM; o teste usa uma de mentira que anota tudo.
pub trait Page {
    /// Um parâmetro do endereço, já decodificado (`URLSearchParams.get`).
    fn query(&self, key: &str) -> Option<String>;
    /// O texto de um elemento.
    fn text(&self, id: &str, text: &str);
    /// O HTML de um elemento (só com texto escapado).
    fn html(&self, id: &str, html: &str);
    /// Esconde ou mostra um elemento.
    fn hidden(&self, id: &str, hidden: bool);
    /// O endereço e o texto de um link.
    fn link(&self, id: &str, href: &str, text: &str);
    /// O valor de uma das quatro caixas de texto, só para ler.
    fn field(&self, campo: &str, value: &str);
    /// Troca a trilha de navegação (`definirCrumbs`).
    fn crumbs(&self, html: &str);
    /// Entrega a ficha ao painel: o XP da mesa (se houver) vai para o atributo [`SHEET_BUDGET`], o JSON para o
    /// `textContent` do elemento, e o evento sai.
    fn sheet(&self, json: &str, budget: Option<i64>);
    /// `location.replace`.
    fn replace(&self, url: &str);
    /// O endereço da página com a busca (o `proximo=` da entrada).
    fn here(&self) -> String;
}

/// A trilha, no desenho do `definirCrumbs` do site atual: "Início" primeiro, os degraus sem texto saem, e o
/// último é texto.
#[must_use]
pub fn crumbs_html(base: &str, crumbs: &[Crumb]) -> String {
    let mut all: Vec<(String, Option<String>)> = vec![("Início".to_owned(), Some(base.to_owned()))];
    all.extend(
        crumbs
            .iter()
            .filter(|c| !c.label.is_empty())
            .map(|c| (c.label.clone(), c.link.as_ref().map(|l| l.href(base)))),
    );
    let last = all.len() - 1;
    all.iter()
        .enumerate()
        .map(|(i, (label, href))| {
            let sep = if i > 0 {
                "<span class=\"crumb-sep\">›</span>"
            } else {
                ""
            };
            match href {
                Some(h) if i != last => {
                    format!("{sep}<a href=\"{}\">{}</a>", escape(h), escape(label))
                }
                _ => format!("{sep}<span aria-current=\"page\">{}</span>", escape(label)),
            }
        })
        .collect()
}

/// O recado do mestre, como o site atual o escreve.
#[must_use]
pub fn review_html(note: &str) -> String {
    format!("<strong>O mestre pediu ajustes:</strong> {}", escape(note))
}

/// A ficha que vai para o painel: o JSON dela, ou `null` (a ficha em branco).
#[must_use]
pub fn sheet_json(view: &CharacterView) -> String {
    view.sheet
        .as_ref()
        .map_or_else(|| "null".to_owned(), ToString::to_string)
}

/// O mesmo `mostraErro` do site atual.
fn fail(page: &impl Page, text: &str) {
    page.hidden(ids::LOADING, true);
    page.hidden(ids::ERROR, false);
    page.text(ids::ERROR, text);
}

/// Escreve a ficha aberta, na ordem da página do site atual.
fn show(page: &impl Page, base: &str, view: &CharacterView) {
    page.hidden(ids::LOADING, true);
    page.hidden(ids::PAGE, false);
    page.link(ids::BACK, &view.back.href(base), view.back_text);
    page.text(ids::NAME, &view.name);
    page.text(ids::TABLE, &view.table_text);
    if let Some(c) = &view.crumbs {
        page.crumbs(&crumbs_html(base, c));
    }
    page.text(ids::XP_NOTE, &view.xp_note);
    let texts = [
        &view.texts.description,
        &view.texts.history,
        &view.texts.background,
        &view.texts.notes,
    ];
    for (campo, value) in TEXT_FIELDS.iter().zip(texts) {
        page.field(campo, value);
    }
    page.hidden(ids::SHEET_WRAP, false);
    page.sheet(&sheet_json(view), view.budget_value);
    if let Some(note) = &view.review_note {
        page.hidden(ids::REVIEW, false);
        page.html(ids::REVIEW, &review_html(note));
    }
}

/// Abre a página: lê o endereço, pede a ficha e escreve o que veio.
pub async fn load(page: &impl Page, api: &impl FichaApi, base: &str) {
    let target = Target::from_query(
        page.query("id").as_deref(),
        page.query("novo").as_deref(),
        page.query("mesa").as_deref(),
    );
    match api.open(&target).await {
        Opened::Ready(view) => show(page, base, &view),
        Opened::Created { id } => page.replace(&character_link(&id).href(base)),
        Opened::Failed(text) => fail(page, &text),
        Opened::NoSession => page.replace(&login_url(base, &page.here())),
        Opened::Unreachable => fail(page, UNREACHABLE_TEXT),
    }
}
