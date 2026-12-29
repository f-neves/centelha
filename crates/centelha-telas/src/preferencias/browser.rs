//! A ligação de `configuracoes/` ao navegador: acha os controles, repassa os eventos e pinta. O que pinta o
//! documento é a função do `account.js` (`window.centelhaAplicarConfig`), a mesma da sincronização das outras
//! páginas.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

use centelha_supabase::{AccountConfig, ConfigSaved, PreferencesApi};
use wasm_bindgen::{JsCast, JsValue};
use wasm_bindgen_futures::{JsFuture, spawn_local};
use web_sys::{Document, Element, FocusOptions, HtmlElement, HtmlInputElement, Storage, Window};

use super::picker::Picker;
use super::{
    CONFIG_KEY, COPIED_MS, COPIED_TEXT, Config, NO_ACCOUNT_TEXT, SAVE_DEBOUNCE_MS,
    SAVED_ACCOUNT_TEXT, SAVED_HERE_TEXT, SAVED_MS, THEME_KEY, THEME_TOUCHED_KEY, Touched,
    after_account_read, all_colors, button_value, change, colors_html, contrast_html, effective,
    full_json, get_color, js_number, js_text, lit, no_account_html, number, output_text,
    read_cache, reset, reset_all_colors, reset_theme_colors, set_color, theme_name, to_hex,
    write_cache,
};
use crate::dom::{Debounce, listen};

/// O tema do site quando o `<html>` não diz outro.
const DEFAULT_THEME: &str = "escuro";

/// A cor que o seletor está mudando, e o que volta se o leitor cancela.
struct Picking {
    theme: String,
    var: String,
    /// A cor guardada antes de abrir; nada quando valia o padrão.
    prior: Option<String>,
    touched: Touched,
    save_waiting: bool,
}

struct Screen<A> {
    doc: Document,
    window: Window,
    base: String,
    api: Option<A>,
    cfg: RefCell<Config>,
    /// O que o leitor mexeu nesta visita (o `mexeu`, por caminho: tarefa 121).
    touched: RefCell<Touched>,
    /// A leitura da conta já voltou: antes dela nada sobe (tarefa 121).
    read_done: Cell<bool>,
    /// O leitor mexeu antes de a leitura voltar: a gravação sai depois dela.
    save_waiting: Cell<bool>,
    /// A conta que a leitura achou: só ela recebe a gravação (tarefa 123). Nada quando não há conta, quando a
    /// leitura falhou ou quando a sessão passou a ser de outra conta: aí a config fica neste aparelho.
    owner: RefCell<Option<String>>,
    /// Um `PATCH` em voo: o próximo espera por ele (tarefa 123).
    in_flight: Cell<bool>,
    /// O leitor mexeu com um `PATCH` em voo: outro sai quando ele voltar, com a config mais nova.
    again: Cell<bool>,
    save: Rc<Debounce>,
    /// O padrão de cada tema, lido da folha de estilo pela sonda (`coresPadrao`).
    defaults: RefCell<HashMap<String, HashMap<String, String>>>,
    /// O seletor de cor, feito na primeira vez que se abre.
    picker: RefCell<Option<Rc<Picker>>>,
    picking: RefCell<Option<Picking>>,
}

fn storage(window: &Window) -> Option<Storage> {
    window.local_storage().ok().flatten()
}

fn all(root: &Document, selector: &str) -> Vec<Element> {
    let Ok(list) = root.query_selector_all(selector) else {
        return Vec::new();
    };
    (0..list.length())
        .filter_map(|i| list.item(i)?.dyn_into::<Element>().ok())
        .collect()
}

pub(super) fn closest(target: Option<web_sys::EventTarget>, selector: &str) -> Option<Element> {
    target?.dyn_into::<Element>().ok()?.closest(selector).ok()?
}

impl<A: PreferencesApi + 'static> Screen<A> {
    fn html(&self) -> Option<Element> {
        self.doc.document_element()
    }

    fn theme(&self) -> String {
        self.html()
            .and_then(|h| h.get_attribute("data-theme"))
            .filter(|t| !t.is_empty())
            .unwrap_or_else(|| DEFAULT_THEME.to_owned())
    }

    fn by_id(&self, id: &str) -> Option<Element> {
        self.doc.get_element_by_id(id)
    }

    /// A paleta em uso.
    fn palette(&self) -> String {
        js_text(&effective(&self.cfg.borrow(), "paleta"))
    }

    /// `gravarCache`.
    fn store(&self) {
        let Some(s) = storage(&self.window) else {
            return;
        };
        match write_cache(&self.cfg.borrow()) {
            Some(text) => {
                let _ = s.set_item(CONFIG_KEY, &text);
            }
            None => {
                let _ = s.remove_item(CONFIG_KEY);
            }
        }
    }

    /// `aplicarConfig`, pela função do `account.js`.
    fn apply(&self) {
        let Ok(f) = js_sys::Reflect::get(&self.window, &JsValue::from_str("centelhaAplicarConfig"))
        else {
            return;
        };
        let Ok(f) = f.dyn_into::<js_sys::Function>() else {
            return;
        };
        let text = serde_json::to_string(&serde_json::Value::Object(self.cfg.borrow().clone()))
            .unwrap_or_default();
        if let Ok(v) = js_sys::JSON::parse(&text) {
            let _ = f.call1(&JsValue::NULL, &v);
        }
    }

    /// `pinta`: aplica e acende os controles.
    fn paint(&self) {
        self.apply();
        let cfg = self.cfg.borrow().clone();
        for group in all(&self.doc, "[data-presets]") {
            let key = group.get_attribute("data-presets").unwrap_or_default();
            for b in all_in(&group, "button[data-v]") {
                let on = lit(&cfg, &key, &b.get_attribute("data-v").unwrap_or_default());
                let _ = b.class_list().toggle_with_force("primary", on);
                let _ = b.set_attribute("aria-pressed", if on { "true" } else { "false" });
            }
        }
        for i in all(&self.doc, "input[data-cfg]") {
            if let (Some(key), Ok(input)) = (
                i.get_attribute("data-cfg"),
                i.dyn_into::<HtmlInputElement>(),
            ) {
                input.set_value(&js_text(&effective(&cfg, &key)));
            }
        }
        for o in all(&self.doc, "output[data-out]") {
            let key = o.get_attribute("data-out").unwrap_or_default();
            o.set_text_content(Some(&output_text(&cfg, &key)));
        }
        let theme = self.theme();
        for b in all(&self.doc, "#cfg-tema .btn") {
            let on = b.get_attribute("data-tema").as_deref() == Some(theme.as_str());
            let _ = b.class_list().toggle_with_force("primary", on);
            let _ = b.set_attribute("aria-pressed", if on { "true" } else { "false" });
        }
        self.paint_colors();
    }

    /// `coresPadrao`: a sonda (uma `<div data-theme>`) casa com o bloco do tema na folha de estilo, mas não com a
    /// folha das cores editadas (`html[data-theme=...]`), e devolve sempre o padrão.
    /// Cada paleta tem os padrões dela.
    fn theme_defaults(&self, theme: &str) -> HashMap<String, String> {
        let chosen = self.palette();
        let key = format!("{chosen}/{theme}");
        if let Some(m) = self.defaults.borrow().get(&key) {
            return m.clone();
        }
        let mut out = HashMap::new();
        if let (Ok(probe), Some(body)) = (self.doc.create_element("div"), self.doc.body()) {
            let _ = probe.set_attribute("data-theme", theme);
            let _ = probe.set_attribute("data-paleta", &chosen);
            let _ = probe.set_attribute("style", "position:absolute;left:-9999px;width:0;height:0");
            let _ = body.append_child(&probe);
            if let Ok(Some(cs)) = self.window.get_computed_style(&probe) {
                for c in all_colors() {
                    let hex = to_hex(
                        &cs.get_property_value(&format!("--{}", c.var))
                            .unwrap_or_default(),
                    );
                    out.insert(
                        c.var.to_owned(),
                        if hex.is_empty() {
                            "#000000".to_owned()
                        } else {
                            hex
                        },
                    );
                }
            }
            probe.remove();
        }
        self.defaults.borrow_mut().insert(key, out.clone());
        out
    }

    /// `pintaCores`: as linhas (desenhadas de novo só quando o tema ou a paleta muda), o hex, a marca de "mexida" e o contraste.
    fn paint_colors(&self) {
        let theme = self.theme();
        if let Some(l) = self.by_id("cor-tema-atual") {
            l.set_text_content(Some(theme_name(&theme)));
        }
        let defaults = self.theme_defaults(&theme);
        let Some(palette) = self.by_id("cfg-paleta") else {
            return;
        };
        let chosen = self.palette();
        if palette.get_attribute("data-tema").as_deref() != Some(theme.as_str())
            || palette.get_attribute("data-das").as_deref() != Some(chosen.as_str())
        {
            let _ = palette.set_attribute("data-tema", &theme);
            let _ = palette.set_attribute("data-das", &chosen);
            palette.set_inner_html(&colors_html(|v| {
                defaults.get(v).cloned().unwrap_or_default()
            }));
        }
        let Some(cs) = self
            .html()
            .and_then(|h| self.window.get_computed_style(&h).ok().flatten())
        else {
            return;
        };
        // o valor em vigor de cada token, lido do documento: alguns são apelidos de outros (`--link`)
        let value_of = |v: &str| {
            let hex = to_hex(&cs.get_property_value(&format!("--{v}")).unwrap_or_default());
            if hex.is_empty() {
                "#000000".to_owned()
            } else {
                hex
            }
        };
        for line in all_in(&palette, ".cor-linha") {
            let v = line.get_attribute("data-cor").unwrap_or_default();
            let val = value_of(&v);
            let _ = line
                .class_list()
                .toggle_with_force("mexida", defaults.get(&v).is_some_and(|d| *d != val));
            if let Ok(Some(hex)) = line.query_selector(".cor-hex") {
                hex.set_text_content(Some(&val));
            }
            if let Ok(Some(b)) = line.query_selector(".cor-abre") {
                let _ = b.set_attribute("style", &format!("background:{val}"));
            }
        }
        if let Some(c) = self.by_id("cfg-contraste") {
            c.set_inner_html(&contrast_html(value_of));
        }
    }

    fn status(self: &Rc<Self>, text: &str, ms: u32) {
        if let Some(s) = self.by_id("cfg-status") {
            s.set_text_content(Some(text));
        }
        // o setTimeout do site atual: cada aviso apaga a linha depois do seu tempo
        let me = Rc::clone(self);
        let clear = wasm_bindgen::closure::Closure::once_into_js(move || {
            if let Some(s) = me.by_id("cfg-status") {
                s.set_text_content(Some(""));
            }
        });
        let _ = self
            .window
            .set_timeout_with_callback_and_timeout_and_arguments_0(
                clear.unchecked_ref(),
                crate::dom::ms(ms),
            );
    }

    /// `sobe`: grava na conta depois da espera; sem conta, "Salvo neste aparelho.".
    fn schedule_save(self: &Rc<Self>) {
        if !self.read_done.get() {
            self.save_waiting.set(true);
            return;
        }
        let me = Rc::clone(self);
        self.save.call(move || me.flush());
    }

    /// Manda a config para a conta lida, um `PATCH` de cada vez: dois ao mesmo tempo podiam chegar fora de ordem, e
    /// o velho desfaria o novo (tarefa 123). O que o leitor mexe com um em voo sai quando ele volta, sempre com a
    /// config inteira mais nova.
    fn flush(self: &Rc<Self>) {
        if self.in_flight.get() {
            self.again.set(true);
            return;
        }
        if self.api.is_none() || self.owner.borrow().is_none() {
            self.status(SAVED_HERE_TEXT, SAVED_MS);
            return;
        }
        self.in_flight.set(true);
        let me = Rc::clone(self);
        spawn_local(async move {
            loop {
                me.again.set(false);
                let cfg = me.cfg.borrow().clone();
                let owner = me.owner.borrow().clone();
                let saved = match (&me.api, owner) {
                    (Some(api), Some(owner)) => api.save_config(&owner, &cfg).await,
                    _ => ConfigSaved::Failed,
                };
                match saved {
                    ConfigSaved::Done => {
                        // o tema da barra subiu junto
                        if let Some(s) = storage(&me.window) {
                            let _ = s.remove_item(THEME_TOUCHED_KEY);
                        }
                    }
                    // a sessão é de outra conta: a config desta não vai para ela, nem agora nem depois
                    ConfigSaved::OtherAccount => *me.owner.borrow_mut() = None,
                    ConfigSaved::Failed => {}
                }
                me.status(
                    if saved == ConfigSaved::Done {
                        SAVED_ACCOUNT_TEXT
                    } else {
                        SAVED_HERE_TEXT
                    },
                    SAVED_MS,
                );
                if !me.again.get() {
                    break;
                }
                if me.owner.borrow().is_none() {
                    me.status(SAVED_HERE_TEXT, SAVED_MS);
                    break;
                }
            }
            me.in_flight.set(false);
        });
    }

    /// `muda`.
    fn change(self: &Rc<Self>, key: &str, value: Option<serde_json::Value>) {
        if key != "tema" {
            self.follow_theme();
        }
        self.touched.borrow_mut().key(key);
        change(&mut self.cfg.borrow_mut(), key, value);
        self.changed();
    }

    /// O tema da config segue o do `<html>`: a barra lateral troca o tema sem passar por aqui (tarefa 121), e o
    /// `aplicarConfig` da próxima mudança voltaria ao tema velho da config.
    fn follow_theme(&self) {
        let theme = self.theme();
        let stale = matches!(self.cfg.borrow().get("tema"), Some(serde_json::Value::String(t)) if *t != theme);
        if stale {
            self.touched.borrow_mut().key("tema");
            change(
                &mut self.cfg.borrow_mut(),
                "tema",
                Some(serde_json::Value::String(theme)),
            );
        }
    }

    /// O tema trocado pelos botões da barra com a página aberta (tarefa 123): a config segue, e o nome do tema e
    /// as amostras da paleta também, para a próxima cor mexida ir para o tema que está na tela.
    fn theme_changed(self: &Rc<Self>) {
        let theme = self.theme();
        let differs = match self.cfg.borrow().get("tema") {
            Some(serde_json::Value::String(t)) => *t != theme,
            _ => theme != DEFAULT_THEME,
        };
        if differs {
            self.change("tema", Some(serde_json::Value::String(theme)));
        } else {
            self.paint_colors();
            for b in all(&self.doc, "#cfg-tema .btn") {
                let on = b.get_attribute("data-tema").as_deref() == Some(theme.as_str());
                let _ = b.class_list().toggle_with_force("primary", on);
                let _ = b.set_attribute("aria-pressed", if on { "true" } else { "false" });
            }
        }
    }

    fn watch_theme(self: &Rc<Self>) {
        let Some(html) = self.html() else {
            return;
        };
        let me = Rc::clone(self);
        let callback =
            wasm_bindgen::closure::Closure::<dyn FnMut()>::new(move || me.theme_changed());
        if let Ok(observer) = web_sys::MutationObserver::new(callback.as_ref().unchecked_ref()) {
            let init = web_sys::MutationObserverInit::new();
            init.set_attributes(true);
            init.set_attribute_filter(&js_sys::Array::of1(&JsValue::from_str("data-theme")));
            let _ = observer.observe_with_options(&html, &init);
        }
        // o observador vive com a página
        callback.forget();
    }

    /// Abre o seletor na cor do botão.
    fn pick_color(self: &Rc<Self>, button: &Element) {
        if self.picker.borrow().is_none() {
            let (on, end) = (Rc::clone(self), Rc::clone(self));
            *self.picker.borrow_mut() = Picker::new(
                &self.doc,
                move |hex| on.color_picked(hex),
                move |keep| end.picking_ended(keep),
            );
        }
        let Some(picker) = self.picker.borrow().clone() else {
            return;
        };
        // a vez de antes pode ainda esperar o `close` do navegador
        picker.finish(false);
        let var = button.get_attribute("data-cor-abre").unwrap_or_default();
        let label = all_colors().find(|c| c.var == var).map_or("", |c| c.label);
        self.follow_theme();
        let theme = self.theme();
        let prior = get_color(&self.cfg.borrow(), &theme, &var);
        let hex = self.color_or_default(prior.as_deref(), &theme, &var);
        *self.picking.borrow_mut() = Some(Picking {
            theme,
            var,
            prior,
            touched: self.touched.borrow().clone(),
            save_waiting: self.save_waiting.get(),
        });
        picker.open(button, label, &hex);
    }

    fn color_or_default(&self, saved: Option<&str>, theme: &str, var: &str) -> String {
        saved
            .map(to_hex)
            .filter(|h| !h.is_empty())
            .unwrap_or_else(|| {
                self.theme_defaults(theme)
                    .get(var)
                    .cloned()
                    .unwrap_or_default()
            })
    }

    /// Cada cor por que o seletor passa: a página muda na hora, e a conta espera como em qualquer mudança.
    fn color_picked(self: &Rc<Self>, hex: &str) {
        {
            let picking = self.picking.borrow();
            let Some(p) = picking.as_ref() else {
                return;
            };
            self.touched.borrow_mut().path(&["cores", &p.theme, &p.var]);
            set_color(&mut self.cfg.borrow_mut(), &p.theme, &p.var, Some(hex));
        }
        self.changed();
    }

    /// O seletor fechou. Cancelado, a cor guardada volta ao que era (ou ao padrão do tema), e o que o leitor não mudou não
    /// passa por cima do que a conta ainda vai trazer. O foco volta para a linha.
    fn picking_ended(self: &Rc<Self>, keep: bool) {
        let Some(p) = self.picking.take() else {
            return;
        };
        let now = get_color(&self.cfg.borrow(), &p.theme, &p.var);
        if !keep && now != p.prior {
            set_color(
                &mut self.cfg.borrow_mut(),
                &p.theme,
                &p.var,
                p.prior.as_deref(),
            );
            self.changed();
            if !self.read_done.get() {
                *self.touched.borrow_mut() = p.touched;
                self.save_waiting.set(p.save_waiting);
            }
        }
        if let Ok(Some(b)) = self
            .doc
            .query_selector(&format!("button[data-cor-abre=\"{}\"]", p.var))
            && let Ok(b) = b.dyn_into::<HtmlElement>()
        {
            let still = FocusOptions::new();
            still.set_prevent_scroll(true);
            let _ = b.focus_with_options(&still);
        }
    }

    /// A leitura da conta voltou com o seletor aberto: "antes" passa a ser a cor da conta. `local` é a config desta página,
    /// com a cor do seletor já dentro.
    fn picker_meets_account(&self, read: &AccountConfig, local: &Config) {
        let mut picking = self.picking.borrow_mut();
        let Some(p) = picking.as_mut() else {
            return;
        };
        let mut without = local.clone();
        set_color(&mut without, &p.theme, &p.var, p.prior.as_deref());
        if let (_, Some(cfg)) = after_account_read(read.clone(), &without, &p.touched) {
            p.prior = get_color(&cfg, &p.theme, &p.var);
        }
    }

    /// A caixa em dia com a config que a conta trouxe. Com outro tema, a linha é de outra paleta, e ela fecha.
    fn refresh_picker(&self) {
        let Some(picker) = self.picker.borrow().clone() else {
            return;
        };
        let Some((same, now, before)) = self.picking.borrow().as_ref().map(|p| {
            let saved = get_color(&self.cfg.borrow(), &p.theme, &p.var);
            (
                p.theme == self.theme(),
                self.color_or_default(saved.as_deref(), &p.theme, &p.var),
                self.color_or_default(p.prior.as_deref(), &p.theme, &p.var),
            )
        }) else {
            return;
        };
        if same {
            picker.meet(&now, &before);
        } else {
            picker.finish(true);
        }
    }

    fn changed(self: &Rc<Self>) {
        self.store();
        self.paint();
        self.schedule_save();
    }

    fn bind(self: &Rc<Self>) {
        for b in all(&self.doc, "[data-presets] button[data-v]") {
            let me = Rc::clone(self);
            let target = b.clone();
            listen(&b, "click", move |_| {
                let key = target
                    .closest("[data-presets]")
                    .ok()
                    .flatten()
                    .and_then(|g| g.get_attribute("data-presets"))
                    .unwrap_or_default();
                let raw = target.get_attribute("data-v").unwrap_or_default();
                me.change(&key, Some(button_value(&key, &raw)));
            });
        }
        for i in all(&self.doc, "input[data-cfg]") {
            let me = Rc::clone(self);
            let Ok(input) = i.clone().dyn_into::<HtmlInputElement>() else {
                continue;
            };
            listen(&i, "input", move |_| {
                let key = input.get_attribute("data-cfg").unwrap_or_default();
                me.change(&key, Some(number(js_number(&input.value()))));
            });
        }
        for b in all(&self.doc, "#cfg-tema .btn") {
            let me = Rc::clone(self);
            let target = b.clone();
            listen(&b, "click", move |_| {
                let theme = target.get_attribute("data-tema").unwrap_or_default();
                me.change("tema", Some(serde_json::Value::String(theme)));
            });
        }
        if let Some(palette) = self.by_id("cfg-paleta") {
            let me = Rc::clone(self);
            listen(&palette, "click", move |e| {
                if let Some(b) = closest(e.target(), "button[data-cor-abre]") {
                    me.pick_color(&b);
                }
            });
            let me = Rc::clone(self);
            listen(&palette, "click", move |e| {
                if let Some(b) = closest(e.target(), "button[data-cor-zerar]") {
                    let var = b.get_attribute("data-cor-zerar").unwrap_or_default();
                    me.follow_theme();
                    let theme = me.theme();
                    me.touched.borrow_mut().path(&["cores", &theme, &var]);
                    set_color(&mut me.cfg.borrow_mut(), &theme, &var, None);
                    me.changed();
                }
            });
        }
        if let Some(b) = self.by_id("cor-reset-tema") {
            let me = Rc::clone(self);
            listen(&b, "click", move |_| {
                me.follow_theme();
                let theme = me.theme();
                me.touched.borrow_mut().path(&["cores", &theme]);
                reset_theme_colors(&mut me.cfg.borrow_mut(), &theme);
                me.changed();
            });
        }
        if let Some(b) = self.by_id("cor-reset-todas") {
            let me = Rc::clone(self);
            listen(&b, "click", move |_| {
                me.follow_theme();
                me.touched.borrow_mut().key("cores");
                reset_all_colors(&mut me.cfg.borrow_mut());
                me.changed();
            });
        }
        if let Some(b) = self.by_id("cfg-reset") {
            let me = Rc::clone(self);
            listen(&b, "click", move |_| {
                // tudo volta ao padrão do site, o tema junto
                reset(&mut me.cfg.borrow_mut());
                me.touched.borrow_mut().everything();
                if let Some(s) = storage(&me.window) {
                    let _ = s.remove_item(THEME_KEY);
                }
                if let Some(h) = me.html() {
                    let _ = h.set_attribute("data-theme", DEFAULT_THEME);
                }
                me.store();
                me.paint();
                me.schedule_save();
            });
        }
        if let Some(b) = self.by_id("cfg-json") {
            let me = Rc::clone(self);
            listen(&b, "click", move |_| {
                let theme = me.html().and_then(|h| h.get_attribute("data-theme"));
                let text = full_json(&me.cfg.borrow(), theme.as_deref());
                // `navigator.clipboard?.writeText(...)` sem esperar, como o site atual: o aviso sai na hora
                let navigator = me.window.navigator();
                let has_clipboard =
                    js_sys::Reflect::get(&navigator, &JsValue::from_str("clipboard"))
                        .is_ok_and(|c| !c.is_undefined() && !c.is_null());
                if has_clipboard {
                    let promise = navigator.clipboard().write_text(&text);
                    spawn_local(async move {
                        let _ = JsFuture::from(promise).await;
                    });
                }
                me.status(COPIED_TEXT, COPIED_MS);
            });
        }
    }
}

pub(super) fn all_in(root: &Element, selector: &str) -> Vec<Element> {
    let Ok(list) = root.query_selector_all(selector) else {
        return Vec::new();
    };
    (0..list.length())
        .filter_map(|i| list.item(i)?.dyn_into::<Element>().ok())
        .collect()
}

/// Monta `configuracoes/`: lê o cache, liga os controles, pinta e, com conta, lê o `config` dela. `api` é nada
/// quando o site foi montado sem o Supabase: as preferências ficam só neste aparelho.
pub async fn montar<A: PreferencesApi + 'static>(doc: &Document, base: &str, api: Option<A>) {
    let Some(window) = web_sys::window() else {
        return;
    };
    let cached = storage(&window).and_then(|s| s.get_item(CONFIG_KEY).ok().flatten());
    let screen = Rc::new(Screen {
        doc: doc.clone(),
        window: window.clone(),
        base: base.to_owned(),
        api,
        cfg: RefCell::new(read_cache(cached.as_deref())),
        touched: RefCell::new(Touched::default()),
        read_done: Cell::new(false),
        save_waiting: Cell::new(false),
        owner: RefCell::new(None),
        in_flight: Cell::new(false),
        again: Cell::new(false),
        save: Debounce::new(&window, SAVE_DEBOUNCE_MS),
        defaults: RefCell::new(HashMap::new()),
        picker: RefCell::new(None),
        picking: RefCell::new(None),
    });
    // o tema trocado pela barra noutra página ainda não subiu: conta como mexido nesta visita (tarefa 123)
    if storage(&window)
        .and_then(|s| s.get_item(THEME_TOUCHED_KEY).ok().flatten())
        .is_some()
    {
        screen.touched.borrow_mut().key("tema");
    }
    screen.bind();
    screen.paint();
    screen.watch_theme();
    let read = match &screen.api {
        Some(api) => api.read_config().await,
        None => centelha_supabase::ConfigRead {
            config: AccountConfig::NoAccount,
            owner: None,
        },
    };
    // só a conta lida recebe a gravação; a leitura que falhou não libera `PATCH` nesta visita (tarefa 123)
    *screen.owner.borrow_mut() = read.owner;
    let read = read.config;
    let local = screen.cfg.borrow().clone();
    let touched = screen.touched.borrow().clone();
    screen.picker_meets_account(&read, &local);
    let (text, merged) = after_account_read(read, &local, &touched);
    if let Some(line) = screen.by_id("cfg-conta") {
        if text == NO_ACCOUNT_TEXT {
            line.set_inner_html(&no_account_html(&screen.base));
        } else {
            line.set_text_content(Some(text));
        }
    }
    if let Some(cfg) = merged {
        *screen.cfg.borrow_mut() = cfg;
        // o cache fica com o que a página mostra (no site atual ficava o da conta, sem a mudança desta visita)
        screen.store();
    }
    screen.paint();
    screen.refresh_picker();
    // o que o leitor mexeu durante a leitura sobe agora, já com a conta mesclada
    screen.read_done.set(true);
    if screen.save_waiting.get() {
        screen.schedule_save();
    }
}
