//! A ficha, fatia 10: as abas do celular, os vitais sempre à vista e a barra
//! fixa de baixo.
//!
//! Port do script do `FichaSkeleton.astro` (as abas, a fita, o teclado, a
//! rolagem da barra, os vitais e a `.fx-bar`). Nada aqui é conta de regra: os
//! vitais leem o texto do `#derived`, e a barra lê o `#xpRem`.
//!
//! Diferença de propósito: o site atual espelha os vitais e o XP por
//! `MutationObserver`; aqui o `recompute` (que redesenha os dois) chama a
//! cópia logo depois, com o mesmo resultado.

// Código novo: o pedantic vale aqui, por cima do `allow` do `sheet_editor`.
#![deny(clippy::pedantic)]

use std::cell::RefCell;
use std::fmt::Write as _;
use std::rc::Rc;

use wasm_bindgen::JsCast;
use web_sys::{Element, HtmlElement, MediaQueryList};

use super::arsenal::elements;
use super::{Editor, listen};

/// O estado das abas: a barra, os botões, os painéis e a aba em uso.
struct Tabs {
    bar: HtmlElement,
    buttons: Vec<HtmlElement>,
    panels: Vec<HtmlElement>,
    sheets: Vec<HtmlElement>,
    ribbon: HtmlElement,
    mq: MediaQueryList,
    active: RefCell<String>,
}

fn tab_of(e: &Element) -> String {
    e.get_attribute("data-ftab").unwrap_or_default()
}

fn media(q: &str) -> Option<MediaQueryList> {
    web_sys::window()?.match_media(q).ok().flatten()
}

impl Tabs {
    fn current(&self) -> Option<&HtmlElement> {
        let a = self.active.borrow();
        self.buttons.iter().find(|b| tab_of(b) == *a)
    }

    /// `moverFita`: a fita sobre a aba em uso, medida dentro da trilha.
    fn move_ribbon(&self) {
        let Some(b) = self.current().filter(|_| self.mq.matches()) else {
            self.ribbon.set_hidden(true);
            return;
        };
        self.ribbon.set_hidden(false);
        let s = self.ribbon.style();
        let _ = s.set_property("width", &format!("{}px", b.offset_width()));
        let _ = s.set_property("height", &format!("{}px", b.offset_height()));
        let _ = s.set_property(
            "transform",
            &format!("translate({}px, {}px)", b.offset_left(), b.offset_top()),
        );
    }

    /// `centrar`: a aba escolhida no meio da trilha.
    fn center(&self, smooth: bool) {
        let Some(b) = self.current() else { return };
        let max = self.bar.scroll_width() - self.bar.client_width();
        let x = (b.offset_left() - (self.bar.client_width() - b.offset_width()) / 2)
            .clamp(0, max.max(0));
        let animate =
            smooth && !media("(prefers-reduced-motion: reduce)").is_some_and(|m| m.matches());
        let o = web_sys::ScrollToOptions::new();
        o.set_left(f64::from(x));
        o.set_behavior(if animate {
            web_sys::ScrollBehavior::Smooth
        } else {
            web_sys::ScrollBehavior::Auto
        });
        self.bar.scroll_to_with_scroll_to_options(&o);
    }

    /// `marcarPontas`: desbota a ponta do lado em que ainda sobra trilha.
    fn mark_ends(&self) {
        let max = self.bar.scroll_width() - self.bar.client_width();
        let c = self.bar.class_list();
        let _ = c.toggle_with_force("mais-esq", self.bar.scroll_left() > 4);
        let _ = c.toggle_with_force("mais-dir", self.bar.scroll_left() < max - 4);
    }

    /// `aplicar`.
    fn apply(&self, body: Option<&HtmlElement>) {
        let mob = self.mq.matches();
        if let Some(b) = body {
            let _ = b.class_list().toggle_with_force("ficha-abas", mob);
            if !mob {
                let _ = b.class_list().remove_1("fx-aberto");
            }
        }
        let active = self.active.borrow().clone();
        for t in &self.panels {
            let _ = t
                .class_list()
                .toggle_with_force("on", !mob || tab_of(t) == active);
        }
        for f in &self.sheets {
            let empty = mob && f.query_selector(".ftab.on").ok().flatten().is_none();
            let _ = f.class_list().toggle_with_force("moldura-vazia", empty);
        }
        for b in &self.buttons {
            let on = tab_of(b) == active;
            let _ = b.set_attribute("aria-selected", if on { "true" } else { "false" });
            // tabIndex itinerante: o Tab entra na barra uma vez só
            b.set_tab_index(if on { 0 } else { -1 });
        }
        self.move_ribbon();
        if mob {
            self.center(true);
            self.mark_ends();
        }
    }

    /// `irPara`: o painel entra pelo lado de onde veio.
    fn go(&self, body: Option<&HtmlElement>, i: usize, focus: bool) {
        let from = self
            .buttons
            .iter()
            .position(|b| tab_of(b) == *self.active.borrow());
        if let Some(b) = body {
            let _ = b
                .class_list()
                .toggle_with_force("volta", from.is_some_and(|f| i < f));
        }
        let Some(b) = self.buttons.get(i) else { return };
        *self.active.borrow_mut() = tab_of(b);
        self.apply(body);
        if focus {
            let _ = b.focus();
        }
    }
}

fn setup(ed: &Editor) -> Option<Rc<Tabs>> {
    let doc = &ed.document;
    let bar: HtmlElement = doc.query_selector(".ftab-bar").ok()??.dyn_into().ok()?;
    let mq = media("(max-width: 900px)")?;
    let panels: Vec<HtmlElement> = elements(&doc.document_element()?, ".ftab")
        .into_iter()
        .filter_map(|e| e.dyn_into().ok())
        .collect();
    // O botão sem painel (a História, que só o personagem salvo tem) sai.
    let have: Vec<String> = panels.iter().map(|p| tab_of(p)).collect();
    for b in elements(&bar, "button[data-ftab]") {
        if !have.contains(&tab_of(&b)) {
            b.remove();
        }
    }
    let buttons: Vec<HtmlElement> = elements(&bar, "button[data-ftab]")
        .into_iter()
        .filter_map(|e| e.dyn_into().ok())
        .collect();
    let active = buttons
        .first()
        .map_or_else(|| "atrib".to_owned(), |b| tab_of(b));
    // O ARIA de tablist: botão e painéis ligados (o Perfil tem dois blocos).
    for (i, b) in buttons.iter().enumerate() {
        let name = tab_of(b);
        if b.id().is_empty() {
            b.set_id(&format!("ftab-bt-{name}"));
        }
        let mut ids = String::new();
        for (j, t) in panels.iter().filter(|t| tab_of(t) == name).enumerate() {
            if t.id().is_empty() {
                t.set_id(&if j == 0 {
                    format!("ftab-p-{name}")
                } else {
                    format!("ftab-p-{name}-{j}")
                });
            }
            let _ = t.set_attribute("role", "tabpanel");
            let _ = t.set_attribute("aria-labelledby", &b.id());
            if !ids.is_empty() {
                ids.push(' ');
            }
            ids.push_str(&t.id());
        }
        if !ids.is_empty() {
            let _ = b.set_attribute("aria-controls", &ids);
        }
        b.set_tab_index(if i == 0 { 0 } else { -1 });
    }
    // a fita nasce aqui: sem script ela não teria o que marcar
    let ribbon: HtmlElement = doc.create_element("span").ok()?.dyn_into().ok()?;
    ribbon.set_class_name("ftab-fita");
    ribbon.set_hidden(true);
    let _ = bar.prepend_with_node_1(&ribbon);
    let sheets = elements(&doc.document_element()?, ".sheet-frame");
    Some(Rc::new(Tabs {
        bar,
        buttons,
        panels,
        sheets,
        ribbon,
        mq,
        active: RefCell::new(active),
    }))
}

impl Editor {
    /// Os vitais (PV, Def, En, Mana) espelhados do `#derived`.
    pub(super) fn update_vitals(&self) {
        let (Some(vit), Some(derived)) = (self.el("fvitais"), self.el("derived")) else {
            return;
        };
        let rows = elements(&derived, ".derv");
        let pick = |test: &dyn Fn(&str) -> bool| {
            rows.iter()
                .find(|d| {
                    let l = d
                        .query_selector(".dl")
                        .ok()
                        .flatten()
                        .and_then(|l| l.text_content())
                        .unwrap_or_default()
                        .to_lowercase();
                    test(&l)
                })
                .map_or_else(
                    || "\u{2014}".to_owned(),
                    |d| {
                        d.query_selector(".dv")
                            .ok()
                            .flatten()
                            .and_then(|v| v.text_content())
                            .unwrap_or_else(|| "\u{2014}".to_owned())
                    },
                )
        };
        let refs = self.root_refs("fvitais");
        let mut html = String::new();
        for (k, v) in [
            ("PV", pick(&|l| l.contains("pontos de vida"))),
            ("Def", pick(&|l| l.contains("defesa (esquiva)"))),
            ("En", pick(&|l| l.starts_with("energia"))),
            ("Mana", pick(&|l| l.starts_with("mana"))),
        ] {
            let _ = write!(
                html,
                "<span><b>{}</b>{}</span>",
                refs.link(k),
                super::escape(&v)
            );
        }
        vit.set_inner_html(&html);
    }

    /// "Restam N XP" na barra de baixo, espelhado do `#xpRem`.
    pub(super) fn update_fx_xp(&self) {
        let (Some(fx), Some(rem)) = (self.el("fx-xp"), self.el("xpRem")) else {
            return;
        };
        fx.set_text_content(Some(&format!(
            "Restam {} XP",
            rem.text_content().unwrap_or_default()
        )));
        let _ = fx
            .class_list()
            .toggle_with_force("neg", rem.class_list().contains("neg"));
    }
}

fn bind_fx(ed: &Editor) {
    let doc = ed.document.clone();
    // Salvar só existe com o botão de conta (fase 3): sem ele fica escondido.
    if let Some(s) = ed
        .el("fx-salvar")
        .and_then(|s| s.dyn_into::<HtmlElement>().ok())
    {
        let real = elements(
            &doc.document_element().unwrap_or_else(|| s.clone().into()),
            ".xp-btns .btn",
        )
        .into_iter()
        .find(|b| {
            b.text_content()
                .unwrap_or_default()
                .to_lowercase()
                .contains("salvar")
        });
        s.set_hidden(real.is_none());
        if let Some(r) = real.and_then(|r| r.dyn_into::<HtmlElement>().ok()) {
            listen(&s, "click", move |_| r.click());
        }
    }
    let Some(more) = ed.el("fx-mais") else { return };
    {
        let (d, m) = (doc.clone(), more.clone());
        listen(&more, "click", move |ev| {
            ev.stop_propagation();
            if let Some(b) = d.body() {
                let open = b.class_list().toggle("fx-aberto").unwrap_or(false);
                let _ = m.set_attribute("aria-expanded", if open { "true" } else { "false" });
            }
        });
    }
    let d = doc.clone();
    listen(&doc, "click", move |ev| {
        let Some(b) = d.body() else { return };
        if !b.class_list().contains("fx-aberto") {
            return;
        }
        let inside = d.get_element_by_id("painel").is_some_and(|p| {
            ev.target()
                .and_then(|t| t.dyn_into::<web_sys::Node>().ok())
                .is_some_and(|n| p.contains(Some(&n)))
        });
        if !inside {
            let _ = b.class_list().remove_1("fx-aberto");
            let _ = more.set_attribute("aria-expanded", "false");
        }
    });
}

pub(super) fn bind(ed: &Rc<Editor>) {
    ed.update_vitals();
    ed.update_fx_xp();
    let Some(t) = setup(ed) else { return };
    bind_fx(ed);
    let body = ed.document.body();
    {
        let t2 = t.clone();
        listen(&t.bar, "scroll", move |_| t2.mark_ends());
    }
    if let Some(w) = web_sys::window() {
        let t2 = t.clone();
        listen(&w, "resize", move |_| {
            t2.move_ribbon();
            t2.mark_ends();
        });
    }
    // a fita assenta de novo quando a Cinzel carrega
    if let Ok(fonts) = js_sys::Reflect::get(&ed.document, &"fonts".into())
        && let Ok(ready) = js_sys::Reflect::get(&fonts, &"ready".into())
        && let Ok(p) = ready.dyn_into::<js_sys::Promise>()
    {
        let t2 = t.clone();
        wasm_bindgen_futures::spawn_local(async move {
            let _ = wasm_bindgen_futures::JsFuture::from(p).await;
            t2.move_ribbon();
            t2.mark_ends();
        });
    }
    for (i, b) in t.buttons.iter().enumerate() {
        let (t2, body) = (t.clone(), body.clone());
        listen(b, "click", move |_| t2.go(body.as_ref(), i, false));
    }
    {
        // setas, Home e End percorrem as abas (o padrão de tablist)
        let (t2, body) = (t.clone(), body.clone());
        listen(&t.bar, "keydown", move |ev| {
            let Some(k) = ev.dyn_ref::<web_sys::KeyboardEvent>() else {
                return;
            };
            let n = t2.buttons.len();
            if n == 0 {
                return;
            }
            let i = t2
                .buttons
                .iter()
                .position(|b| tab_of(b) == *t2.active.borrow())
                .unwrap_or(0);
            let target = match k.key().as_str() {
                "ArrowRight" => (i + 1) % n,
                "ArrowLeft" => (i + n - 1) % n,
                "Home" => 0,
                "End" => n - 1,
                _ => return,
            };
            ev.prevent_default();
            t2.go(body.as_ref(), target, true);
        });
    }
    {
        let (t2, body) = (t.clone(), body.clone());
        listen(&t.mq, "change", move |_| t2.apply(body.as_ref()));
    }
    t.apply(body.as_ref());
    // a primeira medida espera o layout existir (a barra nasce com largura 0)
    if let Some(w) = web_sys::window() {
        let t2 = t.clone();
        let cb = wasm_bindgen::closure::Closure::once_into_js(move || {
            t2.move_ribbon();
            if t2.mq.matches() {
                t2.center(false);
                t2.mark_ends();
            }
        });
        let _ = w.request_animation_frame(cb.unchecked_ref());
    }
}
