//! A ficha, fatia 7: o arsenal (as armas e os escudos do personagem).
//!
//! Port de `renderArsenal`, `cardCatalogo`, `campoMod`, `painelMod`,
//! `ativarArrasto` e dos ouvintes de `#eq-arsenal` em
//! `src/lib/ficha-engine.ts`, mais o `uiEscolher` de `lib/ui-dialog.ts` (o
//! catálogo de adicionar). Toda conta é do motor (`centelha_engine::sheet`:
//! `hand_item`, `piece_name`, `piece_role`, `is_two_handed_item`,
//! `weapon_blocks`, `shield_blocks`, `item_options`, `item_fields`,
//! `differs_from_origin`, `edit_field_base`, `show_field`, `same_field`,
//! `add_to_arsenal`, `remove_from_arsenal`, `rename_arsenal_piece`,
//! `reorder`, `edit_piece_field`, `reset_piece` e o `mark_hand_use` do
//! catálogo); aqui ficam o HTML e os eventos.
//!
//! O quadro da peça (a foto do jogador com o enquadramento, ou a arte do
//! sistema inteira, sem corte, R31 e R32) e o bloco de enquadramento do painel
//! vêm do `photo.rs`. Falta em relação ao site atual: o envio e a remoção do
//! arquivo da foto, da fase 3.

// Código novo: o pedantic vale aqui, por cima do `allow` do `sheet_editor`.
#![deny(clippy::pedantic)]

use std::cell::{Cell, RefCell};
use std::collections::HashSet;
use std::fmt::Write as _;
use std::rc::Rc;

use centelha_engine::js::number_to_string as num;
use centelha_engine::sheet::{
    EditField, FieldKind, HandItem, HandKind, HandRole, WeaponLast, add_to_arsenal,
    custom_piece_note, differs_from_origin, edit_field_base, edit_piece_field, hand_item,
    is_custom_piece, is_custom_ref, is_two_handed_item, item_fields, piece_name, piece_role,
    remove_from_arsenal, rename_arsenal_piece, reorder, reset_piece, same_field, shield_blocks,
    show_field, signed_number, weapon_blocks,
};
use leptos::serde_json::{Value, json};
use wasm_bindgen::closure::Closure;
use wasm_bindgen::{JsCast, JsValue};
use web_sys::{Document, Element, HtmlElement, HtmlInputElement, HtmlSelectElement};

use super::{Editor, dialog, escape, listen, new_uid};

/// O estado de tela do arsenal que não vai para a ficha: os painéis de
/// ajuste abertos (`modAberto`), pela chave `ars:<uid>`.
pub(super) type OpenPanels = RefCell<HashSet<String>>;

/// Uma lista de cards que se reordena (`ativarArrasto`): o atributo que leva
/// o `uid` de cada card e o que grava a ordem nova.
#[derive(Clone, Copy)]
pub(super) struct Order {
    /// `data-ars` (arsenal) ou `data-arm-peca` (armaduras).
    pub attr: &'static str,
    /// O seletor do card (`[data-ars]`).
    pub sel: &'static str,
    /// Grava a ordem dos `uid` e redesenha.
    pub apply: fn(&Editor, &[String]),
}

/// A ordem do arsenal.
const ARSENAL_ORDER: Order = Order {
    attr: "data-ars",
    sel: "[data-ars]",
    apply: Editor::apply_order,
};

/// Os `uid` dos cards de uma lista, na ordem da tela.
fn order_uids(cont: &Element, order: Order) -> Vec<String> {
    elements(cont, order.sel)
        .iter()
        .filter(|c| {
            c.parent_element()
                .is_some_and(|p| p.is_same_node(Some(cont)))
        })
        .filter_map(|c| c.get_attribute(order.attr))
        .collect()
}

/// O valor como o `${v}` do navegador.
pub(super) fn js_text(v: &Value) -> String {
    match v {
        Value::Null => "null".to_owned(),
        Value::Bool(b) => b.to_string(),
        Value::Number(n) => num(n.as_f64().unwrap_or(f64::NAN)),
        Value::String(s) => s.clone(),
        Value::Array(a) => a
            .iter()
            .map(|x| {
                if x.is_null() {
                    String::new()
                } else {
                    js_text(x)
                }
            })
            .collect::<Vec<_>>()
            .join(","),
        Value::Object(_) => "[object Object]".to_owned(),
    }
}

/// O texto de busca do catálogo (`normaliza`): minúsculo e sem acento.
fn fold(s: &str) -> String {
    let lower = js_sys::JsString::from(s).to_lower_case();
    String::from(lower.normalize("NFD"))
        .chars()
        .filter(|c| !('\u{300}'..='\u{36f}').contains(c))
        .collect()
}

/// A primeira descendente de `root` com `attr` igual a `value`, sem pôr o
/// valor num seletor (ele vem da ficha e pode ter aspas).
pub(super) fn by_attr(root: &Element, attr: &str, value: &str) -> Option<Element> {
    let list = root.query_selector_all(&format!("[{attr}]")).ok()?;
    (0..list.length())
        .filter_map(|i| list.item(i).and_then(|n| n.dyn_into::<Element>().ok()))
        .find(|e| e.get_attribute(attr).as_deref() == Some(value))
}

/// Uma coordenada da tela, em pixels CSS, no `f32` do `elementFromPoint`.
#[expect(clippy::cast_possible_truncation, reason = "pixels CSS cabem no f32")]
fn css_px(v: f64) -> f32 {
    v as f32
}

/// Uma duração em milissegundos para o `setTimeout`.
#[expect(
    clippy::cast_possible_truncation,
    reason = "as durações das animações, em milissegundos, cabem no i32"
)]
fn ms_i32(ms: f64) -> i32 {
    ms as i32
}

fn role_id(role: HandRole) -> &'static str {
    match role {
        HandRole::None => "nada",
        HandRole::Main => "habil",
        HandRole::Off => "inabil",
    }
}

/// `statsBlocos`: os quatro números da arma. Na arma de longe o último é a
/// Efetiva; na arma livre antiga com `distMax`, a Distância; senão, a Defesa.
fn weapon_blocks_html(w: &Value) -> String {
    let b = weapon_blocks(w);
    let last = match b.last {
        WeaponLast::Effective(m) => {
            format!("<span class=\"eq-n\"><b>Efetiva</b>{} m</span>", num(m))
        }
        WeaponLast::MaxRange(m) => {
            format!("<span class=\"eq-n\"><b>Distância</b>{} m</span>", num(m))
        }
        WeaponLast::Defense(d) => format!(
            "<span class=\"eq-n def\"><b>Defesa</b>{}</span>",
            signed_number(d)
        ),
    };
    let speed = if b.speed.is_nan() {
        "undefined".to_owned()
    } else {
        num(b.speed)
    };
    format!(
        "<div class=\"eq-nums\"><span class=\"eq-n\"><b>Veloc.</b>{speed}</span><span class=\"eq-n\"><b>Acerto</b>{}</span><span class=\"eq-n\"><b>Dano</b>{}</span>{last}</div>",
        signed_number(b.accuracy),
        // o dano é o `dado` da peça escrito como texto, e a peça de
        // catálogo guardada na ficha (importada ou `#p=`) pode trazer
        // qualquer texto: escapado (o site atual o interpola cru)
        escape(b.damage.as_deref().unwrap_or("não causa dano"))
    )
}

/// `statsBlocosEscudo`: a Defesa, a Penalidade e o projétil rápido.
fn shield_blocks_html(s: &Value) -> String {
    let b = shield_blocks(s);
    let penalty = if b.penalty == 0.0 {
        "0".to_owned()
    } else {
        format!("\u{2212}{}", num(b.penalty))
    };
    let fast = b.fast_projectile_bonus.map_or_default(|x| {
        let bonus = if x == 0.0 {
            String::new()
        } else {
            format!(" +{}", num(x))
        };
        format!("<span class=\"eq-n\"><b>Projétil</b>hábil{bonus}</span>")
    });
    format!(
        "<div class=\"eq-nums\"><span class=\"eq-n def\"><b>Defesa</b>{}</span><span class=\"eq-n pen\"><b>Penalid.</b>{penalty}</span>{fast}</div>",
        signed_number(b.defense)
    )
}

fn tags_html(w: Option<&Value>, tag: &str) -> String {
    let tags: Vec<String> = w
        .and_then(|w| w.get("tags"))
        .and_then(Value::as_array)
        .map_or_default(|a| {
            a.iter()
                .map(|t| format!("<span class=\"eq-tag\">{}</span>", escape(&js_text(t))))
                .collect()
        });
    if tags.is_empty() {
        String::new()
    } else {
        format!("<{tag} class=\"eq-tags\">{}</{tag}>", tags.concat())
    }
}

/// `idDeArte`: o id de catálogo que dá nome à classe da arte. A peça
/// personalizada não tem arte. (A armadura, que guarda o id em `base`, é da
/// fatia 8.)
fn art_id(p: &Value) -> &str {
    let r = p.get("ref").and_then(Value::as_str).unwrap_or("");
    if r.starts_with("a:") || r.starts_with("e:") {
        &r[2..]
    } else {
        ""
    }
}

/// `campoMod`: um campo do painel de ajuste. A dica traz o valor do livro; a
/// marca `dif` diz que o valor da peça é outro. `ro`: desligado (a ficha salva).
pub(super) fn field_html(
    key: &str,
    f: &EditField,
    item: Option<&Value>,
    origin: Option<&Value>,
    ro: bool,
) -> String {
    let dis = if ro { " disabled" } else { "" };
    let v = edit_field_base(item, f);
    let orig = if origin.is_some() {
        edit_field_base(origin, f)
    } else {
        v.clone()
    };
    let dif = if same_field(v.as_ref(), orig.as_ref()) {
        ""
    } else {
        " dif"
    };
    let hint = match orig.as_ref() {
        None | Some(Value::Null) => "nenhum".to_owned(),
        Some(Value::String(s)) if s.is_empty() => "nenhum".to_owned(),
        Some(o) if f.kind == FieldKind::List => js_text(&show_field(f, Some(o))),
        Some(o) if f.signed => signed_number(o.as_f64().unwrap_or(f64::NAN)),
        Some(o) => js_text(o),
    };
    let tip = escape(&format!("catálogo: {hint}"));
    let k = escape(&format!("{key}:{}", f.key));
    let label = f.label;
    match f.kind {
        FieldKind::Choice => {
            let current = v.as_ref().and_then(Value::as_str);
            let mut ops = String::new();
            if f.optional {
                let none = v.as_ref().is_none_or(Value::is_null);
                let _ = write!(
                    ops,
                    "<option value=\"\"{}>nenhum</option>",
                    if none { " selected" } else { "" }
                );
            }
            for (value, text) in f.options {
                let _ = write!(
                    ops,
                    "<option value=\"{value}\"{}>{}</option>",
                    if current == Some(*value) {
                        " selected"
                    } else {
                        ""
                    },
                    escape(text)
                );
            }
            format!(
                "<label class=\"eqm-c{dif}\" data-eqm-c=\"{k}\"><span>{label}</span><select data-eqm=\"{k}\"{dis} title=\"{tip}\">{ops}</select></label>"
            )
        }
        FieldKind::List => format!(
            "<label class=\"eqm-c eqm-lista{dif}\" data-eqm-c=\"{k}\"><span>{label}</span><input type=\"text\" data-eqm=\"{k}\" value=\"{}\"{dis} title=\"{tip}\" placeholder=\"separadas por vírgula\" /></label>",
            escape(&js_text(&show_field(f, v.as_ref())))
        ),
        FieldKind::Number => format!(
            "<label class=\"eqm-c{dif}\" data-eqm-c=\"{k}\"><span>{label}</span><input type=\"number\" data-eqm=\"{k}\" value=\"{}\" min=\"{}\" max=\"{}\" step=\"{}\"{dis} title=\"{tip}\" /></label>",
            // o valor vem da ficha e pode ser texto: escapado (o site
            // atual o interpola cru)
            escape(&v.as_ref().filter(|x| !x.is_null()).map_or_default(js_text)),
            num(f.min),
            num(f.max),
            num(f.step.unwrap_or(1.0))
        ),
    }
}

/// Uma opção do catálogo de adicionar (`Opcao` do `uiEscolher`).
pub(super) struct Choice {
    pub value: String,
    pub label: String,
    pub note: String,
    /// O cabeçalho; a opção sem grupo é uma ação ("criar o seu") e vem antes.
    pub group: Option<&'static str>,
    pub search: String,
    pub html: String,
}

/// `cardCatalogo`: o card da peça no catálogo, sem os controles.
pub(super) fn catalog_card(
    id: &str,
    name: &str,
    class: &str,
    nums: &str,
    notes: &str,
    w: Option<&Value>,
) -> String {
    let art = if id.is_empty() {
        format!(
            "<span class=\"eq-img {class} eqp-arte eqp-sem-arte\"><span class=\"eq-img-ph\"><b>\u{ff0b}</b>seu item</span></span>"
        )
    } else if let Some((mini, _, _)) = super::armorium::image(id, None) {
        format!(
            "<span class=\"eq-img {class} arte eqp-arte armorium\"><img class=\"eq-arte-img\" src=\"{}\" alt=\"\" loading=\"lazy\" decoding=\"async\" /></span>",
            escape(&mini)
        )
    } else {
        format!(
            "<span class=\"eq-img {class} arte eqp-arte\"><span class=\"eq-arte arte-{}\"></span></span>",
            escape(id)
        )
    };
    let notes = if notes.is_empty() {
        String::new()
    } else {
        format!("<span class=\"eqp-nota\">{}</span>", escape(notes))
    };
    format!(
        "{art}<span class=\"eqp-corpo\"><span class=\"eq-peca-cab\"><span class=\"eq-peca-nome\">{}</span>{}</span>{nums}{notes}</span>",
        escape(name),
        tags_html(w, "span")
    )
}

/// `opcoesHTML`: os botões, com um cabeçalho a cada troca de grupo; as
/// opções sem grupo juntas num bloco antes do catálogo.
fn options_html(options: &[Choice]) -> String {
    let loose = options.iter().filter(|o| o.group.is_none()).count();
    let mut out = String::new();
    if loose > 1 {
        out.push_str("<div class=\"ui-dlg-soltas\">");
    }
    let mut closed = loose <= 1;
    let mut current: Option<&str> = None;
    for o in options {
        if !closed && o.group.is_some() {
            out.push_str("</div>");
            closed = true;
        }
        if o.group != current {
            current = o.group;
            if let Some(g) = current {
                let _ = write!(out, "<h3 class=\"ui-dlg-grupo\">{}</h3>", escape(g));
            }
        }
        let name = fold(&o.label);
        let rest = fold(&format!(
            "{} {} {}",
            o.note,
            o.search,
            o.group.unwrap_or("")
        ));
        let _ = write!(
            out,
            "<button type=\"button\" class=\"btn ui-dlg-op{}\" data-v=\"{}\" data-nome=\"{}\" data-busca=\"{}\">{}</button>",
            if o.group.is_some() {
                ""
            } else {
                " ui-dlg-op-solta"
            },
            escape(&o.value),
            escape(&name),
            escape(&format!("{name} {rest}")),
            o.html
        );
    }
    if !closed {
        out.push_str("</div>");
    }
    out
}

pub(super) fn elements(root: &Element, sel: &str) -> Vec<HtmlElement> {
    root.query_selector_all(sel).map_or_default(|l| {
        (0..l.length())
            .filter_map(|i| l.item(i).and_then(|n| n.dyn_into::<HtmlElement>().ok()))
            .collect()
    })
}

/// `uiEscolher` com filtro: a lista de opções em botões; `on_pick` recebe o
/// valor escolhido (fechar, cancelar ou o Esc não chamam nada).
pub(super) fn choose(
    document: &Document,
    title: &str,
    options: &[Choice],
    filter: &str,
    class: &str,
    on_pick: impl FnOnce(String) + 'static,
) {
    let Ok(dlg) = document.create_element("dialog") else {
        return;
    };
    dlg.set_class_name(&format!("ui-dlg {class}"));
    dlg.set_inner_html(&format!(
        "<form method=\"dialog\" class=\"ui-dlg-form\"><div class=\"ui-dlg-head\"><h2 class=\"ui-dlg-tit\">{}</h2><button type=\"button\" class=\"ui-dlg-x\" aria-label=\"Fechar\">✕</button></div><div class=\"ui-dlg-corpo\"><input type=\"search\" class=\"ui-dlg-filtro\" placeholder=\"{f}\" aria-label=\"{f}\" /><p class=\"ui-dlg-aviso\" hidden></p><div class=\"ui-dlg-ops\">{}</div><p class=\"ui-dlg-nada\" hidden>Nada com esse nome.</p></div><div class=\"ui-dlg-pe\"><button type=\"button\" class=\"btn ui-dlg-cancelar\">Cancelar</button></div></form>",
        escape(title),
        options_html(options),
        f = escape(filter)
    ));
    if let Some(body) = document.body() {
        let _ = body.append_child(&dlg);
    }
    let Ok(dlg) = dlg.dyn_into::<web_sys::HtmlDialogElement>() else {
        return;
    };
    let picked: Rc<RefCell<Option<String>>> = Rc::new(RefCell::new(None));
    for sel in [".ui-dlg-x", ".ui-dlg-cancelar"] {
        if let Ok(Some(b)) = dlg.query_selector(sel) {
            let d = dlg.clone();
            listen(&b, "click", move |_| d.close());
        }
    }
    let ops = elements(&dlg, ".ui-dlg-op");
    for b in &ops {
        let (d, p, v) = (
            dlg.clone(),
            picked.clone(),
            b.get_attribute("data-v").unwrap_or_default(),
        );
        listen(b, "click", move |_| {
            *p.borrow_mut() = Some(v.clone());
            d.close();
        });
    }
    if let Ok(Some(input)) = dlg.query_selector(".ui-dlg-filtro")
        && let Ok(input) = input.dyn_into::<HtmlInputElement>()
    {
        bind_filter(&dlg, &input, ops);
    }
    super::close_on_backdrop(&dlg);
    let d = dlg.clone();
    let on_pick = RefCell::new(Some(on_pick));
    listen(&dlg, "close", move |_| {
        d.remove();
        let choice = picked.borrow_mut().take();
        if let (Some(v), Some(f)) = (choice, on_pick.borrow_mut().take()) {
            f(v);
        }
    });
    let _ = dlg.show_modal();
    if let Ok(Some(first)) =
        dlg.query_selector(".ui-dlg-corpo input, .ui-dlg-corpo textarea, .ui-dlg-op")
        && let Ok(first) = first.dyn_into::<HtmlElement>()
    {
        let _ = first.focus();
    }
}

/// O filtro do catálogo, como o do `montar`: o nome manda (a descrição só
/// entra quando nome nenhum casa, e a lista avisa); cada palavra conta
/// separada; o grupo vazio some; a ação de criar o seu item sempre fica.
fn bind_filter(dlg: &web_sys::HtmlDialogElement, input: &HtmlInputElement, ops: Vec<HtmlElement>) {
    let nothing = dlg
        .query_selector(".ui-dlg-nada")
        .ok()
        .flatten()
        .and_then(|e| e.dyn_into::<HtmlElement>().ok());
    let warning = dlg
        .query_selector(".ui-dlg-aviso")
        .ok()
        .flatten()
        .and_then(|e| e.dyn_into::<HtmlElement>().ok());
    let items: Vec<HtmlElement> = elements(dlg, ".ui-dlg-ops > *")
        .into_iter()
        .filter(|i| !i.class_list().contains("ui-dlg-soltas"))
        .collect();
    let (loose, catalog): (Vec<HtmlElement>, Vec<HtmlElement>) = ops
        .iter()
        .cloned()
        .partition(|o| o.class_list().contains("ui-dlg-op-solta"));
    let catalog = Rc::new(catalog);
    let ops = Rc::new(ops);
    {
        let (inp, catalog) = (input.clone(), catalog.clone());
        listen(input, "input", move |_| {
            let terms: Vec<String> = fold(&inp.value())
                .split_whitespace()
                .map(str::to_owned)
                .collect();
            let all = |o: &HtmlElement, attr: &str| {
                let field = o.get_attribute(attr).unwrap_or_default();
                terms.iter().all(|t| field.contains(t.as_str()))
            };
            let by_name: Vec<&HtmlElement> =
                catalog.iter().filter(|o| all(o, "data-nome")).collect();
            let matched: Vec<&HtmlElement> = if !by_name.is_empty() || terms.is_empty() {
                by_name.clone()
            } else {
                catalog.iter().filter(|o| all(o, "data-busca")).collect()
            };
            let only_desc = !terms.is_empty() && by_name.is_empty() && !matched.is_empty();
            let found = |it: &HtmlElement| {
                loose
                    .iter()
                    .chain(matched.iter().copied())
                    .any(|o| o.is_same_node(Some(it)))
            };
            let mut group: Option<&HtmlElement> = None;
            let mut in_group = 0;
            for it in &items {
                if it.class_list().contains("ui-dlg-grupo") {
                    if let Some(g) = group {
                        g.set_hidden(in_group == 0);
                    }
                    group = Some(it);
                    in_group = 0;
                    continue;
                }
                it.set_hidden(!found(it));
                if !it.hidden() {
                    in_group += 1;
                }
            }
            if let Some(g) = group {
                g.set_hidden(in_group == 0);
            }
            if let Some(n) = &nothing {
                n.set_hidden(!matched.is_empty() || terms.is_empty());
            }
            if let Some(w) = &warning {
                w.set_hidden(!only_desc);
                w.set_text_content(Some(if only_desc {
                    "Nenhum nome com isso. Estes citam na descrição:"
                } else {
                    ""
                }));
            }
        });
    }
    let inp = input.clone();
    listen(input, "keydown", move |ev| {
        let Some(k) = ev.dyn_ref::<web_sys::KeyboardEvent>() else {
            return;
        };
        match k.key().as_str() {
            // a primeira do catálogo, e só com busca escrita (o Enter fecharia
            // o formulário sem escolher nada)
            "Enter" => {
                ev.prevent_default();
                if !inp.value().trim().is_empty()
                    && let Some(o) = catalog.iter().find(|o| !o.hidden())
                {
                    o.click();
                }
            }
            "ArrowDown" => {
                ev.prevent_default();
                if let Some(o) = ops.iter().find(|o| !o.hidden()) {
                    let _ = o.focus();
                }
            }
            _ => {}
        }
    });
}

impl Editor {
    /// `renderArsenal`: um card por peça (a arte, o nome, as etiquetas, os
    /// números, a nota da peça personalizada, o marcador de mão, ajustar e
    /// excluir, e o painel de ajuste) e o botão de adicionar.
    #[expect(
        clippy::too_many_lines,
        reason = "um card por peça na ordem do renderArsenal do site atual, com os ramos do readOnly no mesmo lugar"
    )]
    pub(super) fn render_arsenal(&self) {
        let (Some(list_el), Some(add_el)) = (self.el("eq-arsenal"), self.el("eq-arsenal-add"))
        else {
            return;
        };
        let html = {
            let sheet = self.sheet.borrow();
            let t = self.tables.sheet_tables();
            let cat = t.catalog();
            let pieces = sheet
                .get("arsenal")
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default();
            let open = self.open_panels.borrow();
            let ro = self.read_only;
            let mut cards = String::new();
            for p in &pieces {
                let uid = p.get("uid").map_or_else(|| "undefined".to_owned(), js_text);
                let it = hand_item(t, Some(p));
                let key = format!("ars:{uid}");
                let role = role_id(piece_role(&sheet, &uid));
                let fields = (it.kind != HandKind::Nothing).then(|| item_fields(it.kind));
                let adjusted = fields
                    .as_ref()
                    .is_some_and(|f| differs_from_origin(cat, p, f));
                let name = piece_name(&self.tables, p).unwrap_or_default();
                let (u, n, k) = (escape(&uid), escape(&name), escape(&key));
                let mark = |v: &str, label: &str, off: bool| {
                    let on = role == v;
                    format!(
                        "<label class=\"eq-uso-op{}{}\"><input type=\"radio\" name=\"uso-{u}\" data-uso=\"{u}:{v}\"{}{} /><span>{label}</span></label>",
                        if on { " on" } else { "" },
                        if off { " off" } else { "" },
                        if on { " checked" } else { "" },
                        if ro || off { " disabled" } else { "" }
                    )
                };
                let stats = if it.kind == HandKind::Shield {
                    it.shield.as_ref().map_or_default(shield_blocks_html)
                } else {
                    it.weapon.as_ref().map_or_default(weapon_blocks_html)
                };
                let note = if is_custom_piece(Some(p)) {
                    format!(
                        "<span class=\"eq-improv-nota muted\">{}</span>",
                        custom_piece_note(ro)
                    )
                } else {
                    String::new()
                };
                let edit = if fields.is_some() {
                    format!(
                        "<button type=\"button\" class=\"eq-ed\" data-eqm-tog=\"{k}\" title=\"Ajustar nome, valores e imagem desta peça\" aria-expanded=\"{}\">✎ ajustar</button>",
                        open.contains(&key)
                    )
                } else {
                    "<span></span>".to_owned()
                };
                // `ordenavel` e as ações: nada disso na ficha salva
                let sortable = if ro {
                    String::new()
                } else {
                    format!(
                        " tabindex=\"0\" title=\"Arraste para reordenar (ou use as setas com o card em foco)\" aria-label=\"{n}: arraste ou use as setas para mudar a ordem\""
                    )
                };
                let actions = if ro {
                    String::new()
                } else {
                    format!(
                        "<div class=\"eq-acoes\">{edit}<button type=\"button\" class=\"eq-rm\" data-ars-rm=\"{u}\" title=\"Descartar esta peça\" aria-label=\"Excluir {n}\">Excluir</button></div>"
                    )
                };
                let panel = fields.as_ref().map_or_default(|f| {
                    self.panel_html(&key, &uid, p, &it, f, open.contains(&key))
                });
                let class = if it.kind == HandKind::Shield {
                    "escudo"
                } else {
                    "arma"
                };
                let _ = write!(
                    cards,
                    "<div class=\"eq-peca{}{}\" data-ars=\"{u}\"{sortable}>{}<div class=\"eq-peca-corpo\"><div class=\"eq-peca-cab\"><div class=\"eq-peca-nome\">{n}</div>{}</div>{stats}{note}<div class=\"eq-uso\" role=\"radiogroup\" aria-label=\"Como {n} está empunhada\">{}{}{}</div>{actions}</div>{panel}</div>",
                    if role == "nada" { "" } else { " em-uso" },
                    if adjusted { " ajustado" } else { "" },
                    super::photo::piece_slot(
                        &key,
                        p,
                        class,
                        &name,
                        art_id(p),
                        open.contains(&key),
                        ro
                    ),
                    tags_html(it.weapon.as_ref(), "div"),
                    mark("nada", "guardada", false),
                    mark("habil", "mão hábil", false),
                    mark("inabil", "mão inábil", is_two_handed_item(&it)),
                );
            }
            if cards.is_empty() {
                cards.push_str(if ro {
                    "<p class=\"muted eq-vazio\">Sem armas.</p>"
                } else {
                    "<p class=\"muted eq-vazio\">Nenhuma arma ainda: escolha uma no catálogo.</p>"
                });
            }
            cards
        };
        list_el.set_inner_html(&html);
        add_el.set_inner_html(if self.read_only {
            ""
        } else {
            "<div class=\"eq-add\"><button type=\"button\" class=\"btn eq-add-btn\" data-ars-add>\u{ff0b} Adicionar item</button></div>"
        });
        self.frame_all();
    }

    /// `painelMod`: o nome (só da peça personalizada), os campos e o
    /// "restaurar" e, na peça com foto, o bloco de enquadramento.
    fn panel_html(
        &self,
        key: &str,
        uid: &str,
        piece: &Value,
        it: &HandItem,
        fields: &[EditField],
        open: bool,
    ) -> String {
        let cat = self.tables.sheet_tables().catalog();
        let item = cat.piece_item(Some(piece));
        let origin = cat.piece_origin(Some(piece));
        let name = if is_custom_piece(Some(piece)) {
            let placeholder = it
                .base
                .as_ref()
                .and_then(|b| b.get("nome"))
                .filter(|n| !n.is_null())
                .map_or_default(js_text);
            let value = piece
                .get("nome")
                .filter(|n| super::js_truthy(Some(n)))
                .map_or_default(js_text);
            format!(
                "<label class=\"eqm-c eqm-nome\"><span>Nome</span><input type=\"text\" class=\"eq-nome-in\" data-ars-nome=\"{}\" value=\"{}\" placeholder=\"{}\" {} aria-label=\"Nome desta peça\" /></label>",
                escape(uid),
                escape(&value),
                escape(&placeholder),
                if self.read_only { " disabled" } else { "" }
            )
        } else {
            String::new()
        };
        let body: String = fields
            .iter()
            .map(|f| field_html(key, f, item.as_ref(), origin.as_ref(), self.read_only))
            .collect();
        let k = escape(key);
        let reset = if self.read_only {
            String::new()
        } else {
            format!(
                "<button type=\"button\" class=\"eqm-reset\" data-eqm-reset=\"{k}\">restaurar</button>"
            )
        };
        format!(
            "<div class=\"eq-mod\" data-eq-pan=\"{k}\"{}>{name}{body}{reset}{}{}</div>",
            if open { "" } else { " hidden" },
            super::armorium::version_block(key, piece, art_id(piece), self.read_only),
            super::photo::frame_block(key, piece, self.read_only)
        )
    }

    /// `redesenhaArmas`, na parte que já existe: o arsenal, o XP, os
    /// Derivados e guardar.
    fn redraw_arms(&self) {
        self.render_arsenal();
        self.recompute();
    }

    /// Guardar a ordem é guardar a ordem do array: quem lê a ficha recebe as
    /// peças na sequência que o jogador escolheu.
    pub(super) fn apply_order(&self, uids: &[String]) {
        {
            let mut sheet = self.sheet.borrow_mut();
            let list = sheet
                .get("arsenal")
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default();
            sheet["arsenal"] = Value::Array(reorder(&list, uids));
        }
        self.redraw_arms();
    }

    /// O `aoEditar` do painel: grava o campo e redesenha. Diferença de
    /// propósito: o site atual redesenha o arsenal a cada tecla e o foco
    /// cai no corpo da página depois da primeira; aqui o foco volta ao
    /// campo (e, na lista, o texto como foi digitado, com a vírgula).
    fn edit_field(&self, el: &Element, raw: &str) {
        let Some(key) = el.get_attribute("data-eqm") else {
            return;
        };
        let before = self.sheet.borrow().get("arsenal").cloned();
        edit_piece_field(&self.tables, &mut self.sheet.borrow_mut(), &key, raw);
        if self.sheet.borrow().get("arsenal").cloned() == before {
            return;
        }
        let focused = self
            .document
            .active_element()
            .is_some_and(|a| a.is_same_node(Some(el)));
        self.redraw_arms();
        if !focused {
            return;
        }
        let Some(fresh) = self
            .el("eq-arsenal")
            .and_then(|c| by_attr(&c, "data-eqm", &key))
        else {
            return;
        };
        if let Some(inp) = fresh.dyn_ref::<HtmlInputElement>()
            && inp.type_() == "text"
        {
            inp.set_value(raw);
            #[expect(
                clippy::cast_possible_truncation,
                reason = "o texto de um campo não passa de u32 unidades UTF-16"
            )]
            let end = raw.encode_utf16().count() as u32;
            super::focus_quiet(&fresh);
            let _ = inp.set_selection_range(end, end);
        } else {
            super::focus_quiet(&fresh);
        }
    }
}

/// O catálogo de adicionar: a arma e o escudo personalizados primeiro, sem
/// grupo; depois as armas e os escudos com os números ao lado do nome.
fn open_catalog(ed: &Rc<Editor>) {
    let cat = ed.tables.sheet_tables().catalog();
    let mut options = vec![
        Choice {
            value: "c".into(),
            label: "Arma personalizada".into(),
            note: "nome e números seus".into(),
            group: None,
            search: String::new(),
            html: catalog_card(
                "",
                "Arma personalizada",
                "arma",
                "",
                "Fora do catálogo: você dá o nome e ajusta Velocidade, Acerto, Dano e Defesa.",
                None,
            ),
        },
        Choice {
            value: "ce".into(),
            label: "Escudo personalizado".into(),
            note: "nome e números seus".into(),
            group: None,
            search: String::new(),
            html: catalog_card(
                "",
                "Escudo personalizado",
                "escudo",
                "",
                "Fora do catálogo: você dá o nome e ajusta Defesa e Penalidade.",
                None,
            ),
        },
    ];
    let text = |v: Option<&Value>| {
        v.filter(|x| super::js_truthy(Some(x)))
            .map_or_default(js_text)
    };
    for o in &ed.lists.weapon_options {
        let id = o.value.get(2..).unwrap_or("");
        let Some(w) = cat.weapon(id) else {
            continue;
        };
        let notes = text(w.get("notas"));
        let tags: Vec<String> = w
            .get("tags")
            .and_then(Value::as_array)
            .map_or_default(|a| a.iter().map(js_text).collect());
        options.push(Choice {
            value: o.value.clone(),
            label: o.name.clone(),
            note: o.stats.clone(),
            group: Some("Armas"),
            search: format!("{} {notes}", tags.join(" ")),
            html: catalog_card(id, &o.name, "arma", &weapon_blocks_html(w), &notes, Some(w)),
        });
    }
    for o in &ed.lists.shield_options {
        let id = o.value.get(2..).unwrap_or("");
        let Some(s) = cat.shield(id) else {
            continue;
        };
        let notes = text(s.get("notas"));
        options.push(Choice {
            value: o.value.clone(),
            label: o.name.clone(),
            note: o.stats.clone(),
            group: Some("Escudos"),
            search: notes.clone(),
            html: catalog_card(id, &o.name, "escudo", &shield_blocks_html(s), &notes, None),
        });
    }
    let e = ed.clone();
    choose(
        &ed.document,
        "Adicionar item",
        &options,
        "Procurar arma ou escudo…",
        "eq-catalogo",
        move |choice| {
            let uid = new_uid();
            add_to_arsenal(&mut e.sheet.borrow_mut(), &choice, &uid);
            // a peça personalizada nasce com o ajuste aberto: é lá que estão o
            // nome e os números
            let custom = is_custom_ref(Some(&json!(choice)));
            if custom {
                e.open_panels.borrow_mut().insert(format!("ars:{uid}"));
            }
            e.redraw_arms();
            if custom
                && let Some(inp) = e
                    .el("eq-arsenal")
                    .and_then(|c| by_attr(&c, "data-ars-nome", &uid))
                && let Some(h) = inp.dyn_ref::<HtmlElement>()
            {
                // o nome pode nascer fora da janela: sem rolagem suave
                crate::cards::focus_steady(h);
            }
        },
    );
}

/// Os ouvintes do arsenal: adicionar, excluir (com a confirmação da
/// página), ajustar, restaurar, o marcador de mão, o nome, os campos do
/// ajuste e a ordem.
#[expect(
    clippy::too_many_lines,
    reason = "um ouvinte por gesto, na ordem do site atual; partir espalharia os clones do Editor"
)]
pub(super) fn bind(ed: &Rc<Editor>) {
    let document = ed.document.clone();
    {
        let e = ed.clone();
        listen(&document, "click", move |ev| {
            let Some(t) = ev.target().and_then(|t| t.dyn_into::<Element>().ok()) else {
                return;
            };
            let inside = |sel: &str| {
                t.closest(sel).ok().flatten().filter(|x| {
                    x.closest("#eq-arsenal, #eq-arsenal-add")
                        .ok()
                        .flatten()
                        .is_some()
                })
            };
            // o "abrir o ajuste" vale também na ficha salva (`ligarAjustes`); o resto do clique, não
            if e.read_only && inside("[data-eqm-tog]").is_none() {
                return;
            }
            if inside("[data-ars-add]").is_some() {
                open_catalog(&e);
                return;
            }
            if let Some(b) = inside("[data-ars-rm]") {
                let uid = b.get_attribute("data-ars-rm").unwrap_or_default();
                let (name, held) = {
                    let sheet = e.sheet.borrow();
                    let Some(p) = sheet
                        .get("arsenal")
                        .and_then(Value::as_array)
                        .and_then(|a| {
                            a.iter().find(|p| {
                                p.get("uid").and_then(Value::as_str) == Some(uid.as_str())
                            })
                        })
                    else {
                        return;
                    };
                    (
                        piece_name(&e.tables, p).unwrap_or_default(),
                        piece_role(&sheet, &uid) != HandRole::None,
                    )
                };
                let msg = format!(
                    "Descartar {name}?{}",
                    if held {
                        " Ela está empunhada, e a mão fica livre."
                    } else {
                        ""
                    }
                );
                let e2 = e.clone();
                dialog(
                    &e.document,
                    "Descartar peça",
                    &msg,
                    "Descartar",
                    Some("Cancelar"),
                    true,
                    move || {
                        remove_from_arsenal(&e2.tables, &mut e2.sheet.borrow_mut(), &uid);
                        e2.redraw_arms();
                    },
                );
                return;
            }
            if let Some(b) = inside("[data-eqm-tog]") {
                let key = b.get_attribute("data-eqm-tog").unwrap_or_default();
                let open = !e.open_panels.borrow().contains(&key);
                if open {
                    e.open_panels.borrow_mut().insert(key.clone());
                } else {
                    e.open_panels.borrow_mut().remove(&key);
                }
                if let Some(pan) = e
                    .el("eq-arsenal")
                    .and_then(|c| by_attr(&c, "data-eq-pan", &key))
                    .and_then(|p| p.dyn_into::<HtmlElement>().ok())
                {
                    pan.set_hidden(!open);
                }
                let _ = b.set_attribute("aria-expanded", if open { "true" } else { "false" });
                if let Some(c) = e.el("eq-arsenal") {
                    super::photo::toggle_frame_mode(&c, &key, open && !e.read_only);
                }
                return;
            }
            if let Some(b) = inside("[data-eqm-reset]") {
                let key = b.get_attribute("data-eqm-reset").unwrap_or_default();
                reset_piece(&e.tables, &mut e.sheet.borrow_mut(), &key);
                e.redraw_arms();
            }
        });
    }
    {
        let e = ed.clone();
        listen(&document, "change", move |ev| {
            let Some(t) = ev.target().and_then(|t| t.dyn_into::<Element>().ok()) else {
                return;
            };
            if e.read_only || t.closest("#eq-arsenal").ok().flatten().is_none() {
                return;
            }
            if let Some(v) = t.get_attribute("data-uso") {
                let Some((uid, role)) = v.rsplit_once(':') else {
                    return;
                };
                let role = match role {
                    "habil" => HandRole::Main,
                    "inabil" => HandRole::Off,
                    _ => HandRole::None,
                };
                e.tables.sheet_tables().catalog().mark_hand_use(
                    &mut e.sheet.borrow_mut(),
                    uid,
                    role,
                );
                e.redraw_arms();
                return;
            }
            if let Some(sel) = t.dyn_ref::<HtmlSelectElement>()
                && t.has_attribute("data-eqm")
            {
                e.edit_field(&t, &sel.value());
            }
        });
    }
    {
        let e = ed.clone();
        listen(&document, "input", move |ev| {
            let Some(inp) = ev
                .target()
                .and_then(|t| t.dyn_into::<HtmlInputElement>().ok())
            else {
                return;
            };
            if e.read_only || inp.closest("#eq-arsenal").ok().flatten().is_none() {
                return;
            }
            if let Some(uid) = inp.get_attribute("data-ars-nome") {
                let value = inp.value();
                rename_arsenal_piece(&e.tables, &mut e.sheet.borrow_mut(), &uid, &value);
                // o nome na face do card, como texto
                let name = {
                    let sheet = e.sheet.borrow();
                    sheet
                        .get("arsenal")
                        .and_then(Value::as_array)
                        .and_then(|a| {
                            a.iter().find(|p| {
                                p.get("uid").and_then(Value::as_str) == Some(uid.as_str())
                            })
                        })
                        .and_then(|p| piece_name(&e.tables, p))
                };
                if let (Some(name), Ok(Some(card))) = (name, inp.closest(".eq-peca"))
                    && let Ok(Some(title)) = card.query_selector(".eq-peca-nome")
                {
                    title.set_text_content(Some(&name));
                }
                e.save();
                return;
            }
            if inp.has_attribute("data-eqm") {
                e.edit_field(&inp, &inp.value());
            }
        });
    }
    if let Some(cont) = ed.el("eq-arsenal") {
        bind_keyboard(ed, &cont, ARSENAL_ORDER);
        bind_drag(ed, &cont, ARSENAL_ORDER);
    }
}

/// O teclado: com o card em foco, as setas o movem uma casa.
pub(super) fn bind_keyboard(ed: &Rc<Editor>, cont: &Element, order: Order) {
    let e = ed.clone();
    let list = cont.clone();
    listen(cont, "keydown", move |ev| {
        if e.read_only {
            return;
        }
        let Some(k) = ev.dyn_ref::<web_sys::KeyboardEvent>() else {
            return;
        };
        let Some(card) = ev.target().and_then(|t| t.dyn_into::<Element>().ok()) else {
            return;
        };
        let Some(uid) = card.get_attribute(order.attr) else {
            return;
        };
        let step: isize = match k.key().as_str() {
            "ArrowLeft" | "ArrowUp" => -1,
            "ArrowRight" | "ArrowDown" => 1,
            _ => return,
        };
        ev.prevent_default();
        let mut uids = order_uids(&list, order);
        let Some(i) = uids.iter().position(|u| *u == uid) else {
            return;
        };
        let Some(j) = i.checked_add_signed(step).filter(|j| *j < uids.len()) else {
            return;
        };
        uids.swap(i, j);
        (order.apply)(&e, &uids);
        // o card foi redesenhado: o foco volta à mesma peça, que pode ter
        // saído da janela ao trocar de lugar
        if let Some(c) = by_attr(&list, order.attr, &uid)
            && let Some(h) = c.dyn_ref::<HtmlElement>()
        {
            crate::cards::focus_steady(h);
        }
    });
}

/// Um arrasto em curso (`ativarArrasto`): o card que vira vaga, o clone que
/// voa sob o ponteiro e o que o laço de quadros precisa.
struct Drag {
    card: HtmlElement,
    x0: f64,
    y0: f64,
    x: f64,
    y: f64,
    touch: bool,
    dragging: bool,
    ghost: Option<HtmlElement>,
    dx: f64,
    dy: f64,
    wait: Option<i32>,
    frame: Option<i32>,
}

/// Um ouvinte guardado para sair depois (`removeEventListener`).
type EventSlot = RefCell<Option<Closure<dyn FnMut(web_sys::Event)>>>;

/// O que o arrasto guarda entre um evento e outro.
struct DragState {
    ed: Rc<Editor>,
    cont: Element,
    order: Order,
    now: RefCell<Option<Drag>>,
    /// A trava do FLIP: enquanto os cards voam, ninguém mede nada.
    lock_until: Cell<f64>,
    /// O clique que cai logo depois de soltar não aperta o botão de baixo.
    swallow_until: Cell<f64>,
    smooth: bool,
    on_move: EventSlot,
    on_up: EventSlot,
    on_touch: EventSlot,
    on_frame: RefCell<Option<Closure<dyn FnMut()>>>,
    on_wait: RefCell<Option<Closure<dyn FnMut()>>>,
}

const FLIP_MS: f64 = 150.0;

fn now_ms() -> f64 {
    web_sys::window()
        .and_then(|w| w.performance())
        .map_or(0.0, |p| p.now())
}

/// `el.animate(keyframes, { duration, easing })`, pelo JavaScript.
fn animate(el: &Element, from: &str, to: &str, duration: f64, fade: bool) -> Option<JsValue> {
    let frame = |t: &str, o: &str| {
        let f = js_sys::Object::new();
        let _ = js_sys::Reflect::set(&f, &"transform".into(), &t.into());
        if fade {
            let _ = js_sys::Reflect::set(&f, &"opacity".into(), &o.into());
        }
        f
    };
    let frames = js_sys::Array::of2(&frame(from, "1"), &frame(to, "0"));
    let opts = js_sys::Object::new();
    let _ = js_sys::Reflect::set(&opts, &"duration".into(), &duration.into());
    let _ = js_sys::Reflect::set(&opts, &"easing".into(), &"ease-out".into());
    let f = js_sys::Reflect::get(el, &"animate".into()).ok()?;
    let f = f.dyn_ref::<js_sys::Function>()?;
    f.call2(el, &frames, &opts).ok()
}

impl DragState {
    fn cards(&self) -> Vec<HtmlElement> {
        elements(&self.cont, self.order.sel)
            .into_iter()
            .filter(|c| {
                c.parent_element()
                    .is_some_and(|p| p.is_same_node(Some(&self.cont)))
            })
            .collect()
    }

    /// FLIP: os cards andam da posição velha para a nova, e a decisão fica
    /// trancada enquanto voam.
    fn with_animation(&self, change: impl FnOnce()) {
        if !self.smooth {
            change();
            return;
        }
        let before: Vec<(HtmlElement, web_sys::DomRect)> = self
            .cards()
            .into_iter()
            .map(|c| {
                let r = c.get_bounding_client_rect();
                (c, r)
            })
            .collect();
        change();
        let mut flew = false;
        for c in self.cards() {
            let Some((_, a)) = before.iter().find(|(b, _)| b.is_same_node(Some(&c))) else {
                continue;
            };
            let d = c.get_bounding_client_rect();
            let (dx, dy) = (a.left() - d.left(), a.top() - d.top());
            if dx == 0.0 && dy == 0.0 {
                continue;
            }
            animate(
                &c,
                &format!("translate({dx}px, {dy}px)"),
                "none",
                FLIP_MS,
                false,
            );
            flew = true;
        }
        if flew {
            self.lock_until.set(now_ms() + FLIP_MS);
        }
    }

    /// Onde a vaga cai, olhando quem está sob o ponteiro.
    fn settle(&self) {
        if now_ms() < self.lock_until.get() {
            return;
        }
        let (card, x, y) = match self.now.borrow().as_ref() {
            Some(d) => (d.card.clone(), d.x, d.y),
            None => return,
        };
        let Some(target) = self
            .ed
            .document
            .element_from_point(css_px(x), css_px(y))
            .and_then(|s| s.closest(self.order.sel).ok().flatten())
        else {
            return;
        };
        if target.is_same_node(Some(&card))
            || !target
                .parent_element()
                .is_some_and(|p| p.is_same_node(Some(&self.cont)))
        {
            return;
        }
        let r = target.get_bounding_client_rect();
        let rc = card.get_bounding_client_rect();
        let list = self.cards();
        let index = |e: &Element| list.iter().position(|c| c.is_same_node(Some(e)));
        let before = index(&target) < index(&card);
        // Um eixo só: dois cards que se sobrepõem na vertical estão lado a
        // lado (compara o X); senão, um sobre o outro (compara o Y). Uma faixa
        // de até 64 px adentro do vizinho basta.
        let together = r.bottom().min(rc.bottom()) - r.top().max(rc.top());
        let same_row = together > r.height().min(rc.height()) / 2.0;
        let (fy, fx) = ((r.height() / 2.0).min(64.0), (r.width() / 2.0).min(64.0));
        let passed = if same_row {
            if before {
                x < r.right() - fx
            } else {
                x > r.left() + fx
            }
        } else if before {
            y < r.bottom() - fy
        } else {
            y > r.top() + fy
        };
        if passed {
            self.with_animation(|| {
                let next = if before {
                    Some(target.clone().unchecked_into::<web_sys::Node>())
                } else {
                    target.next_sibling()
                };
                let _ = self.cont.insert_before(&card, next.as_ref());
            });
        }
    }

    fn start(self: &Rc<Self>) {
        let doc = self.ed.document.clone();
        let mut now = self.now.borrow_mut();
        let Some(d) = now.as_mut() else {
            return;
        };
        d.dragging = true;
        self.lock_until.set(0.0);
        // o mouse já pode ter pintado texto no caminho até o limiar
        if let Some(sel) = web_sys::window().and_then(|w| w.get_selection().ok().flatten()) {
            let _ = sel.remove_all_ranges();
        }
        let r = d.card.get_bounding_client_rect();
        d.dx = d.x - r.left();
        d.dy = d.y - r.top();
        if let Some(ghost) = d
            .card
            .clone_node_with_deep(true)
            .ok()
            .and_then(|n| n.dyn_into::<HtmlElement>().ok())
        {
            copy_values(&d.card, &ghost);
            for n in elements(&ghost, "[id]") {
                n.remove_attribute("id").ok();
            }
            let _ = ghost.set_attribute("aria-hidden", "true");
            let _ = ghost.class_list().add_1("eq-fantasma");
            let style = ghost.style();
            let _ = style.set_property("width", &format!("{}px", r.width()));
            let _ = style.set_property("height", &format!("{}px", r.height()));
            let _ = style.set_property(
                "transform",
                &format!("translate({}px, {}px)", r.left(), r.top()),
            );
            if let Some(body) = doc.body() {
                let _ = body.append_child(&ghost);
            }
            d.ghost = Some(ghost);
        }
        let _ = d.card.class_list().add_1("arrastando");
        // sem isto o card sob o ponteiro seria sempre o próprio
        let _ = d.card.style().set_property("pointer-events", "none");
        if let Some(body) = doc.body() {
            let _ = body.class_list().add_1("eq-arrastando");
        }
        if let Some(f) = self.on_touch.borrow().as_ref() {
            let opts = web_sys::AddEventListenerOptions::new();
            opts.set_passive(false);
            let _ = doc.add_event_listener_with_callback_and_add_event_listener_options(
                "touchmove",
                f.as_ref().unchecked_ref(),
                &opts,
            );
        }
        drop(now);
        self.request_frame();
    }

    fn request_frame(&self) {
        let id = self.on_frame.borrow().as_ref().and_then(|f| {
            web_sys::window()?
                .request_animation_frame(f.as_ref().unchecked_ref())
                .ok()
        });
        if let Some(d) = self.now.borrow_mut().as_mut() {
            d.frame = id;
        }
    }

    /// Um quadro: perto da borda a tela anda sozinha, e a vaga é revista
    /// mesmo com o ponteiro parado (a trava pode ter acabado).
    fn frame(&self) {
        let y = match self.now.borrow().as_ref() {
            Some(d) if d.dragging => d.y,
            _ => return,
        };
        self.request_frame();
        let Some(w) = web_sys::window() else {
            return;
        };
        let h = w
            .inner_height()
            .ok()
            .and_then(|v| v.as_f64())
            .unwrap_or(0.0);
        let (margin, speed) = (80.0, 16.0);
        let dy = if y < margin {
            -speed * (1.0 - y / margin)
        } else if y > h - margin {
            speed * (1.0 - (h - y) / margin)
        } else {
            0.0
        };
        if dy != 0.0 {
            w.scroll_by_with_x_and_y(0.0, dy);
        }
        self.settle();
    }

    fn moved(self: &Rc<Self>, ev: &web_sys::Event) {
        let Some(p) = ev.dyn_ref::<web_sys::MouseEvent>() else {
            return;
        };
        let (x, y) = (f64::from(p.client_x()), f64::from(p.client_y()));
        let (dragging, touch, x0, y0) = {
            let mut now = self.now.borrow_mut();
            let Some(d) = now.as_mut() else {
                return;
            };
            d.x = x;
            d.y = y;
            (d.dragging, d.touch, d.x0, d.y0)
        };
        if !dragging {
            if (x - x0).hypot(y - y0) < if touch { 10.0 } else { 5.0 } {
                return;
            }
            // dedo andando antes da espera acabar: é rolagem, não arrasto
            if touch {
                self.release();
                return;
            }
            self.start();
        }
        ev.prevent_default();
        if let Some(d) = self.now.borrow().as_ref()
            && let Some(g) = &d.ghost
        {
            let _ = g.style().set_property(
                "transform",
                &format!("translate({}px, {}px)", x - d.dx, y - d.dy),
            );
        }
        self.settle();
    }

    fn release(&self) {
        let Some(w) = web_sys::window() else {
            return;
        };
        let doc = &self.ed.document;
        for (event, f) in [
            ("pointermove", &self.on_move),
            ("pointerup", &self.on_up),
            ("pointercancel", &self.on_up),
        ] {
            if let Some(f) = f.borrow().as_ref() {
                let _ = w.remove_event_listener_with_callback(event, f.as_ref().unchecked_ref());
            }
        }
        if let Some(f) = self.on_touch.borrow().as_ref() {
            let _ =
                doc.remove_event_listener_with_callback("touchmove", f.as_ref().unchecked_ref());
        }
        let Some(d) = self.now.borrow_mut().take() else {
            return;
        };
        if let Some(t) = d.wait {
            w.clear_timeout_with_handle(t);
        }
        if let Some(f) = d.frame {
            let _ = w.cancel_animation_frame(f);
        }
        if !d.dragging {
            return;
        }
        let _ = d.card.class_list().remove_1("arrastando");
        let _ = d.card.style().remove_property("pointer-events");
        if let Some(body) = doc.body() {
            let _ = body.class_list().remove_1("eq-arrastando");
        }
        // o clone pousa na vaga antes de sumir: mostra onde a peça foi parar
        if let Some(g) = d.ghost {
            let end = d.card.get_bounding_client_rect();
            let from = g
                .style()
                .get_property_value("transform")
                .unwrap_or_default();
            let ms = if self.smooth { 170.0 } else { 0.0 };
            animate(
                &g,
                &from,
                &format!("translate({}px, {}px)", end.left(), end.top()),
                ms,
                true,
            );
            let _ = g.style().set_property("opacity", "0");
            let cb = Closure::once_into_js(move || g.remove());
            let _ = w.set_timeout_with_callback_and_timeout_and_arguments_0(
                cb.unchecked_ref(),
                ms_i32(ms),
            );
        }
        let uids = order_uids(&self.cont, self.order);
        (self.order.apply)(&self.ed, &uids);
        // o arrasto que termina em cima de um botão não pode apertá-lo
        self.swallow_until.set(now_ms() + 60.0);
    }
}

/// `copiaValores`: o clone leva o atributo `value`, não o que foi digitado.
fn copy_values(from: &Element, to: &Element) {
    let a = elements(from, "input, select, textarea");
    let b = elements(to, "input, select, textarea");
    for (x, y) in a.iter().zip(b.iter()) {
        if let (Some(x), Some(y)) = (
            x.dyn_ref::<HtmlInputElement>(),
            y.dyn_ref::<HtmlInputElement>(),
        ) {
            y.set_value(&x.value());
            y.set_checked(x.checked());
        } else if let (Some(x), Some(y)) = (
            x.dyn_ref::<HtmlSelectElement>(),
            y.dyn_ref::<HtmlSelectElement>(),
        ) {
            y.set_value(&x.value());
        }
    }
}

/// Reordenar por arrasto, com mouse, caneta e toque (eventos de ponteiro).
/// Pega em qualquer ponto do card, menos nos controles; nasce depois de um
/// limiar (uns pixels no mouse, um segurar parado no toque).
#[expect(
    clippy::too_many_lines,
    clippy::many_single_char_names,
    reason = "o arrasto é uma máquina de estados só; os nomes curtos são os clones do estado para cada fechamento"
)]
pub(super) fn bind_drag(ed: &Rc<Editor>, cont: &Element, order: Order) {
    let smooth = !web_sys::window()
        .and_then(|w| {
            w.match_media("(prefers-reduced-motion: reduce)")
                .ok()
                .flatten()
        })
        .is_some_and(|m| m.matches());
    let st = Rc::new(DragState {
        ed: ed.clone(),
        cont: cont.clone(),
        order,
        now: RefCell::new(None),
        lock_until: Cell::new(0.0),
        swallow_until: Cell::new(0.0),
        smooth,
        on_move: RefCell::new(None),
        on_up: RefCell::new(None),
        on_touch: RefCell::new(None),
        on_frame: RefCell::new(None),
        on_wait: RefCell::new(None),
    });
    // Os fechos guardam um `Weak`: o estado não se prende a si mesmo.
    let weak = Rc::downgrade(&st);
    *st.on_move.borrow_mut() = Some(Closure::new({
        let w = weak.clone();
        move |ev: web_sys::Event| {
            if let Some(s) = w.upgrade() {
                s.moved(&ev);
            }
        }
    }));
    *st.on_up.borrow_mut() = Some(Closure::new({
        let w = weak.clone();
        move |_: web_sys::Event| {
            if let Some(s) = w.upgrade() {
                s.release();
            }
        }
    }));
    *st.on_touch.borrow_mut() = Some(Closure::new(|ev: web_sys::Event| ev.prevent_default()));
    *st.on_frame.borrow_mut() = Some(Closure::new({
        let w = weak.clone();
        move || {
            if let Some(s) = w.upgrade() {
                s.frame();
            }
        }
    }));
    *st.on_wait.borrow_mut() = Some(Closure::new({
        let w = weak.clone();
        move || {
            if let Some(s) = w.upgrade() {
                if let Some(d) = s.now.borrow_mut().as_mut() {
                    d.wait = None;
                }
                s.start();
            }
        }
    }));
    if let Some(w) = web_sys::window() {
        let s = st.clone();
        let swallow = Closure::<dyn FnMut(web_sys::Event)>::new(move |ev: web_sys::Event| {
            if now_ms() < s.swallow_until.get() {
                ev.stop_propagation();
                ev.prevent_default();
            }
        });
        let _ = w.add_event_listener_with_callback_and_bool(
            "click",
            swallow.as_ref().unchecked_ref(),
            true,
        );
        swallow.forget();
    }
    let s = st.clone();
    listen(cont, "pointerdown", move |ev| {
        let Some(p) = ev.dyn_ref::<web_sys::PointerEvent>() else {
            return;
        };
        // a ficha salva não se arrasta (`opts.readOnly`)
        if s.ed.read_only || p.button() > 0 || s.now.borrow().is_some() {
            return;
        }
        let Some(t) = ev.target().and_then(|t| t.dyn_into::<Element>().ok()) else {
            return;
        };
        let Some(card) = t
            .closest(s.order.sel)
            .ok()
            .flatten()
            .and_then(|c| c.dyn_into::<HtmlElement>().ok())
        else {
            return;
        };
        if !card
            .parent_element()
            .is_some_and(|x| x.is_same_node(Some(&s.cont)))
        {
            return;
        }
        if t.closest("input, select, textarea, a, label, [contenteditable], button, .eq-img.enq")
            .ok()
            .flatten()
            .is_some()
        {
            return;
        }
        let touch = p.pointer_type() == "touch";
        let (x, y) = (f64::from(p.client_x()), f64::from(p.client_y()));
        let Some(w) = web_sys::window() else {
            return;
        };
        // No toque, o arrasto pede um segurar parado: é o que separa mover o
        // card de rolar a lista.
        let wait = if touch {
            s.on_wait.borrow().as_ref().and_then(|f| {
                w.set_timeout_with_callback_and_timeout_and_arguments_0(
                    f.as_ref().unchecked_ref(),
                    320,
                )
                .ok()
            })
        } else {
            None
        };
        *s.now.borrow_mut() = Some(Drag {
            card,
            x0: x,
            y0: y,
            x,
            y,
            touch,
            dragging: false,
            ghost: None,
            dx: 0.0,
            dy: 0.0,
            wait,
            frame: None,
        });
        // Na janela, e não no card: o card ganha `pointer-events: none` e
        // deixaria de receber o `pointerup`.
        for (event, f) in [
            ("pointermove", &s.on_move),
            ("pointerup", &s.on_up),
            ("pointercancel", &s.on_up),
        ] {
            if let Some(f) = f.borrow().as_ref() {
                let _ = w.add_event_listener_with_callback(event, f.as_ref().unchecked_ref());
            }
        }
    });
    // o estado vive enquanto a página viver
    std::mem::forget(st);
}
