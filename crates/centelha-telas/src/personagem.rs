//! A tela de `personagem/` (a ficha salva, F4a, tarefa 071, e F4b): abrir `?id=`, ou criar o personagem novo de
//! `?novo=1[&mesa=]` e ir para ele; e, para quem pode editar, salvar os quatro textos e a ficha.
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
//! Quem pode editar (`can_edit`: o dono enquanto é rascunho, ou o mestre) edita os textos e a ficha, como no site
//! atual: cada texto grava 700 ms depois da última tecla ([`TEXT_DEBOUNCE_MS`], [`save_text`]) e mostra "Salvo"
//! por 1,2 s; a ficha grava 900 ms depois da última mudança ([`SHEET_DEBOUNCE_MS`], [`save_sheet`]), com o resumo
//! do banco, e o nome que ficou vai para o cabeçalho e para o último degrau da trilha. A ilha manda cada mudança
//! pelo evento [`SHEET_CHANGED`] (a tela põe [`SHEET_EDIT`] no elemento da ficha para a ilha saber que pode
//! editar). Quem não pode editar vê tudo só para ler. O editor de XP do mestre, as ações de aprovação (F4c), o
//! retrato e os arquivos ficam de fora.
//!
//! Diferença de propósito (regra 9): o "Salvo" só aparece quando o pedido chegou ao banco. O site atual o
//! escrevia também quando a rede caía ou a sessão tinha acabado, sem gravar nada. Do mesmo jeito, o nome do
//! cabeçalho e o último degrau da trilha só mudam quando a ficha chegou ao banco (lá mudavam mesmo sem gravar).

#[cfg(target_arch = "wasm32")]
mod browser;
#[cfg(target_arch = "wasm32")]
pub use browser::montar;

use centelha_supabase::{
    CharacterView, Crumb, FichaApi, Opened, Remote, SaveApi, Target, TextField, character_link,
};
use serde_json::Value;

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
    /// O "Salvo" dos textos.
    pub const TEXT_STATUS: &str = "txt-status";
}

/// O evento que avisa a ilha da ficha que a ficha chegou.
pub const SHEET_EVENT: &str = "centelha:ficha-salva";

/// O atributo do elemento da ficha com o XP que o mestre definiu (`budgetValor`): presente, a ficha é de mesa e o
/// XP não se escolhe (`budgetLocked`).
pub const SHEET_BUDGET: &str = "data-orcamento";

/// O atributo do elemento da ficha que diz à ilha que quem abriu pode editar (`readOnly: !canEdit`).
pub const SHEET_EDIT: &str = "data-editar";

/// O evento da ilha com a ficha mudada: o `detail` é o texto JSON `{ ficha, resumo }`.
pub const SHEET_CHANGED: &str = "centelha:ficha-mudou";

/// A espera depois da última tecla num texto e da última mudança na ficha, em milissegundos (os `debounce` da
/// página do site atual).
pub const TEXT_DEBOUNCE_MS: u32 = 700;
pub const SHEET_DEBOUNCE_MS: u32 = 900;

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
    /// O valor de uma das quatro caixas de texto; `editable` falso a deixa só para ler.
    fn field(&self, campo: &str, value: &str, editable: bool);
    /// Troca a trilha de navegação (`definirCrumbs`).
    fn crumbs(&self, html: &str);
    /// Entrega a ficha ao painel: o XP da mesa (se houver) vai para o atributo [`SHEET_BUDGET`], a permissão de
    /// editar para [`SHEET_EDIT`], o JSON para o `textContent` do elemento, e o evento sai.
    fn sheet(&self, json: &str, budget: Option<i64>, editable: bool);
    /// Troca o texto do último degrau da trilha (`atualizarUltimoCrumb`).
    fn last_crumb(&self, label: &str);
    /// Escreve "Salvo" e o apaga depois de `SAVED_LABEL_MS`.
    fn saved(&self);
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
        page.field(campo, value, view.can_edit);
    }
    page.hidden(ids::SHEET_WRAP, false);
    page.sheet(&sheet_json(view), view.budget_value, view.can_edit);
    if let Some(note) = &view.review_note {
        page.hidden(ids::REVIEW, false);
        page.html(ids::REVIEW, &review_html(note));
    }
}

/// A ficha aberta por quem pode editar: o que salvar precisa.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Editing {
    pub id: String,
    /// O nome que o personagem tinha ao abrir (`pers.nome || 'Personagem'`), o de reserva do nome salvo.
    pub name: String,
}

/// Abre a página: lê o endereço, pede a ficha e escreve o que veio. Devolve o que salvar precisa, quando quem
/// abriu pode editar.
pub async fn load(page: &impl Page, api: &impl FichaApi, base: &str) -> Option<Editing> {
    let target = Target::from_query(
        page.query("id").as_deref(),
        page.query("novo").as_deref(),
        page.query("mesa").as_deref(),
    );
    match api.open(&target).await {
        Opened::Ready(view) => {
            show(page, base, &view);
            return view.can_edit.then(|| Editing {
                id: view.id.clone(),
                name: view.name.clone(),
            });
        }
        Opened::Created { id } => page.replace(&character_link(&id).href(base)),
        Opened::Failed(text) => fail(page, &text),
        Opened::NoSession => page.replace(&login_url(base, &page.here())),
        Opened::Unreachable => fail(page, UNREACHABLE_TEXT),
    }
    None
}

/// O campo do `data-campo` de uma caixa.
#[must_use]
pub fn text_field(campo: &str) -> Option<TextField> {
    Some(match campo {
        "descricao" => TextField::Description,
        "historia" => TextField::History,
        "background" => TextField::Background,
        "anotacoes" => TextField::Notes,
        _ => return None,
    })
}

/// Grava um texto (a tela chama depois da espera de [`TEXT_DEBOUNCE_MS`]) e mostra "Salvo" quando o pedido
/// chegou ao banco. A recusa do banco não aparece, como no site atual.
pub async fn save_text(
    page: &impl Page,
    api: &impl SaveApi,
    editing: &Editing,
    field: TextField,
    value: &str,
) {
    if let Remote::Ready(()) = api.save_text(&editing.id, field, value).await {
        page.saved();
    }
}

/// Grava a ficha que a ilha mandou (o texto do `detail` de [`SHEET_CHANGED`]: `{ ficha, resumo }`) e escreve o
/// nome que ficou no cabeçalho e no último degrau da trilha. Um `detail` que não é uma ficha não grava nada.
pub async fn save_sheet(page: &impl Page, api: &impl SaveApi, editing: &Editing, detail: &str) {
    let Ok(mut body) = serde_json::from_str::<Value>(detail) else {
        return;
    };
    let Some(sheet) = body
        .get_mut("ficha")
        .map(Value::take)
        .filter(Value::is_object)
    else {
        return;
    };
    let summary = body.get("resumo");
    if let Remote::Ready(name) = api
        .save_sheet(&editing.id, &sheet, summary, Some(&editing.name))
        .await
    {
        page.text(ids::NAME, &name);
        page.last_crumb(&name);
    }
}
