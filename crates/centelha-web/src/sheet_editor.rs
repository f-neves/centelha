//! A ficha interativa, fatia 1: a barra de XP (orçamento, gasto, o que resta
//! e as parcelas), o Perfil (nome, conceito, jogador e a Raça), Exportar,
//! Importar, Resetar e guardar.
//!
//! Port do que `src/lib/ficha-engine.ts` (`montarFicha`) e
//! `src/pages/ficha.astro` do site atual fazem nessa parte. Toda conta é do
//! motor (`centelha_engine::sheet`: `normalize_sheet`, `fresh_sheet`,
//! `spent_xp`, `change_ancestry`, `set_identity_field`, `set_budget`,
//! `trait_cap`, `for_saving`); a ilha só escreve o HTML. As tabelas do motor
//! saem dos catálogos que o gerador põe na página (`crate::site::sheet_page`).
//!
//! Guardar segue o site atual (R26): `localStorage`, chave `centelha:ficha`,
//! com o `JSON.stringify` da ficha na forma gravada (`for_saving`); a ficha do
//! link `#p=<base64>` ganha da guardada; Resetar apaga a chave e limpa o
//! endereço.

use leptos::prelude::*;

/// Liga a ficha. Não desenha nada no gerador.
#[island]
pub fn SheetEditor() -> impl IntoView {
    Effect::new(move |_| browser::start());
}

#[cfg(feature = "hydrate")]
mod browser {
    use std::cell::RefCell;
    use std::rc::Rc;

    use centelha_engine::js::number_to_string as num;
    use centelha_engine::sheet::{
        Catalog, EditorCatalogs, EditorTables, SheetTables, change_ancestry, for_saving,
        fresh_sheet, normalize_sheet, set_budget, set_identity_field, spent_xp, trait_cap,
    };
    use leptos::serde_json::{self, Value};
    use wasm_bindgen::closure::Closure;
    use wasm_bindgen::{JsCast, JsValue};
    use web_sys::{Document, Element, HtmlElement, HtmlInputElement, HtmlSelectElement};

    const KEY: &str = "centelha:ficha";

    struct Editor {
        document: Document,
        tables: EditorTables,
        /// As Raças como estão no arquivo: a ordem do seletor e a dos
        /// modificadores (o `centelha-data` guarda as Raças num mapa e os
        /// Atributos de cada uma em ordem alfabética).
        races: Value,
        /// Os nomes dos Atributos por id.
        attr_names: Vec<(String, String)>,
        sheet: RefCell<Value>,
        mass_chosen: RefCell<bool>,
    }

    fn data(document: &Document, id: &str) -> String {
        document
            .get_element_by_id(id)
            .and_then(|e| e.text_content())
            .unwrap_or_default()
    }

    /// As tabelas do motor, as Raças cruas e os nomes dos Atributos.
    type Loaded = (EditorTables, Value, Vec<(String, String)>);

    fn tables(document: &Document) -> Option<Loaded> {
        let d = |id: &str| data(document, id);
        let raw = |id: &str| serde_json::from_str::<Value>(&d(id)).ok();
        let sheet = SheetTables::new(
            centelha_data::parse_rules(&d("ficha-regras")).ok()?,
            centelha_data::parse_ancestries(&d("ficha-racas")).ok()?,
            Catalog::from_json(
                &d("ficha-armas"),
                &d("ficha-armaduras"),
                &d("ficha-escudos"),
            )
            .ok()?,
        );
        let attributes = raw("ficha-atributos")?;
        let attr_names = attributes
            .as_array()
            .map(|a| {
                a.iter()
                    .filter_map(|x| {
                        let id = x.get("id")?.as_str()?;
                        let name = x.get("nome").and_then(Value::as_str).unwrap_or(id);
                        Some((id.to_owned(), name.to_owned()))
                    })
                    .collect()
            })
            .unwrap_or_default();
        let t = EditorTables::new(
            sheet,
            EditorCatalogs {
                attributes: &attributes,
                skills: &raw("ficha-habilidades")?,
                secondary: &raw("ficha-secundarias")?,
                virtues: &raw("ficha-virtudes")?,
                backgrounds: &raw("ficha-antecedentes")?,
                techniques: centelha_data::parse_techniques(&d("ficha-tecnicas")).ok()?,
                arts: centelha_data::parse_arts(&d("ficha-artes")).ok()?,
                effects: centelha_data::parse_effects(&d("ficha-efeitos")).ok()?,
            },
        );
        Some((t, raw("ficha-racas")?, attr_names))
    }

    /// `novoUid`: `'p' + aleatório em base 36 + o fim do relógio`.
    fn new_uid() -> String {
        js_sys::Function::new_no_args(
            "return 'p' + Math.random().toString(36).slice(2, 9) + Date.now().toString(36).slice(-3)",
        )
        .call0(&JsValue::NULL)
        .ok()
        .and_then(|v| v.as_string())
        .unwrap_or_else(|| "p0".to_owned())
    }

    /// O texto como o `JSON.stringify` do navegador o escreve (números sem
    /// `.0`, a mesma ordem de chaves).
    fn js_stringify(v: &Value, indent: bool) -> String {
        let text = serde_json::to_string(v).unwrap_or_default();
        js_sys::JSON::parse(&text)
            .ok()
            .and_then(|parsed| {
                if indent {
                    js_sys::JSON::stringify_with_replacer_and_space(
                        &parsed,
                        &JsValue::NULL,
                        &JsValue::from(2),
                    )
                    .ok()
                } else {
                    js_sys::JSON::stringify(&parsed).ok()
                }
            })
            .and_then(|s| s.as_string())
            .unwrap_or(text)
    }

    fn escape(s: &str) -> String {
        s.replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;")
            .replace('"', "&quot;")
            .replace('\'', "&#39;")
    }

    /// A ficha guardada: a do link `#p=` primeiro, depois a do `localStorage`.
    fn load() -> Option<Value> {
        let window = web_sys::window()?;
        let hash = window.location().hash().unwrap_or_default();
        if let Some(i) = hash.find("p=") {
            let b64: String = hash[i + 2..].chars().take_while(|c| *c != '&').collect();
            let text = window
                .atob(&b64)
                .ok()
                .map(|bin| js_sys::escape(&bin))
                .and_then(|esc| js_sys::decode_uri_component(&String::from(esc)).ok())
                .and_then(|s| s.as_string());
            if let Some(v) = text.and_then(|t| serde_json::from_str::<Value>(&t).ok()) {
                return Some(v);
            }
        }
        let raw = window
            .local_storage()
            .ok()
            .flatten()?
            .get_item(KEY)
            .ok()
            .flatten()?;
        serde_json::from_str(&raw).ok()
    }

    impl Editor {
        fn el(&self, id: &str) -> Option<Element> {
            self.document.get_element_by_id(id)
        }

        fn open(&self, loaded: Option<Value>) -> Vec<(String, String, f64)> {
            match loaded.filter(Value::is_object) {
                Some(v) => {
                    let n = normalize_sheet(&self.tables, &v, &mut new_uid);
                    *self.sheet.borrow_mut() = n.sheet;
                    *self.mass_chosen.borrow_mut() = n.mass_chosen;
                    n.raised
                        .into_iter()
                        .map(|r| (r.name, js_stringify(&r.from, false), r.to))
                        .collect()
                }
                None => {
                    *self.sheet.borrow_mut() = fresh_sheet(&self.tables);
                    *self.mass_chosen.borrow_mut() = false;
                    Vec::new()
                }
            }
        }

        fn save(&self) {
            let saved = for_saving(self.tables.sheet_tables().catalog(), &self.sheet.borrow());
            if let Some(storage) = web_sys::window().and_then(|w| w.local_storage().ok().flatten())
            {
                let _ = storage.set_item(KEY, &js_stringify(&saved, false));
            }
        }

        fn sync_inputs(&self) {
            let sheet = self.sheet.borrow();
            if let Ok(list) = self.document.query_selector_all(".idrow .txt") {
                for i in 0..list.length() {
                    let Some(inp) = list
                        .item(i)
                        .and_then(|n| n.dyn_into::<HtmlInputElement>().ok())
                    else {
                        continue;
                    };
                    let key = inp.dataset().get("id").unwrap_or_default();
                    let value = sheet
                        .get("id")
                        .and_then(|g| g.get(&key))
                        .and_then(Value::as_str)
                        .unwrap_or("");
                    inp.set_value(value);
                }
            }
            if let Some(b) = self
                .el("xpBudget")
                .and_then(|e| e.dyn_into::<HtmlInputElement>().ok())
            {
                let budget = sheet
                    .get("budget")
                    .and_then(Value::as_f64)
                    .unwrap_or(1400.0);
                b.set_value(&num(budget));
            }
        }

        /// A barra de XP (`recompute`): o gasto, o que resta e as parcelas.
        fn render_xp(&self) {
            let sheet = self.sheet.borrow();
            let x = spent_xp(&self.tables, &sheet);
            let budget = sheet.get("budget").and_then(Value::as_f64).unwrap_or(0.0);
            if let Some(e) = self.el("xpSpent") {
                e.set_text_content(Some(&num(x.total)));
            }
            let rem = budget - x.total;
            if let Some(e) = self.el("xpRem") {
                e.set_text_content(Some(&num(rem)));
                e.set_class_name(if rem < 0.0 { "rem neg" } else { "rem ok" });
            }
            let mut text = format!(
                "Atrib {} \u{b7} Habilidades {} \u{b7} Virtudes {} \u{b7} Vontade {} \u{b7} Aparência {}",
                num(x.attributes),
                num(x.skills + x.specialties),
                num(x.virtues),
                num(x.willpower),
                num(x.appearance)
            );
            for (label, v) in [
                ("Centelha", x.spark),
                ("Secund.", x.secondary),
                ("Proezas", x.techniques),
                ("Artes", x.arts),
                ("Efeitos", x.effects),
                ("Antecedentes", x.backgrounds),
                ("Raça", x.ancestry),
            ] {
                if v != 0.0 {
                    text.push_str(&format!(" \u{b7} {label} {}", num(v)));
                }
            }
            if let Some(e) = self.el("xpBreak") {
                e.set_inner_html(&text);
            }
        }

        /// O seletor e a linha da Raça (`renderRaca`).
        fn render_race(&self) {
            let sheet = self.sheet.borrow();
            let current = sheet
                .get("raca")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_owned();
            let races = self.races.as_array().cloned().unwrap_or_default();
            if let Some(sel) = self
                .el("raca-sel")
                .and_then(|e| e.dyn_into::<HtmlSelectElement>().ok())
            {
                if sel.length() == 0 {
                    let options: String = races
                        .iter()
                        .map(|r| {
                            let id = r.get("id").and_then(Value::as_str).unwrap_or("");
                            let name = r.get("nome").and_then(Value::as_str).unwrap_or(id);
                            format!("<option value=\"{id}\">{name}</option>")
                        })
                        .collect();
                    sel.set_inner_html(&options);
                }
                sel.set_value(&current);
            }
            let r = races
                .iter()
                .find(|r| r.get("id").and_then(Value::as_str) == Some(current.as_str()));
            // A descrição e os traços vêm do motor (`Ancestry`); a ordem dos
            // modificadores, do arquivo (o `Ancestry` guarda os Atributos em
            // ordem alfabética, e o site atual mostra na do arquivo).
            let ancestry = self
                .tables
                .sheet_tables()
                .ancestry_of(&Value::String(current.clone()));
            let html = r
                .zip(ancestry)
                .and_then(|(r, a)| {
                    let description = a.description.as_deref().filter(|d| !d.is_empty())?;
                    let mut mods: Vec<String> = r
                        .get("atributos")
                        .and_then(Value::as_object)
                        .map(|m| {
                            m.iter()
                                .filter_map(|(k, v)| {
                                    let v = v.as_f64()?;
                                    let name = self
                                        .attr_names
                                        .iter()
                                        .find(|(id, _)| id == k)
                                        .map(|(_, n)| n.clone())
                                        .unwrap_or_else(|| k.clone());
                                    let cap = trait_cap(&self.tables, &sheet, "attr", Some(k));
                                    Some(format!(
                                        "{}{} {name} <small>(máx {})</small>",
                                        if v > 0.0 { "+" } else { "" },
                                        num(v),
                                        num(cap)
                                    ))
                                })
                                .collect()
                        })
                        .unwrap_or_default();
                    if let Some(a) = r.get("aparenciaMod").and_then(Value::as_f64).filter(|a| *a != 0.0) {
                        mods.push(format!("Aparência {}{}", if a > 0.0 { "+" } else { "" }, num(a)));
                    }
                    let cost = r
                        .get("custo")
                        .and_then(Value::as_f64)
                        .filter(|c| *c != 0.0)
                        .map(|c| format!("<b>{} XP</b> \u{b7} ", num(c)))
                        .unwrap_or_default();
                    let mod_text = if mods.is_empty() {
                        String::new()
                    } else {
                        format!("<span class=\"mods\">{}</span>. ", mods.join(" \u{b7} "))
                    };
                    let traits = if a.traits.is_empty() {
                        String::new()
                    } else {
                        format!(" <em>{}</em>", a.traits.join(" "))
                    };
                    let bonuses: Vec<String> = r
                        .get("bonusCondicional")
                        .and_then(Value::as_array)
                        .map(|a| {
                            a.iter()
                                .filter(|b| b.get("escopo").and_then(Value::as_str) != Some("sempre"))
                                .map(|b| {
                                    format!(
                                        "<span class=\"rb-item\">{} <span class=\"muted\">({})</span></span>",
                                        escape(b.get("bonus").and_then(Value::as_str).unwrap_or("")),
                                        escape(b.get("escopo").and_then(Value::as_str).unwrap_or(""))
                                    )
                                })
                                .collect()
                        })
                        .unwrap_or_default();
                    let bonus = if bonuses.is_empty() {
                        String::new()
                    } else {
                        format!(
                            "<div class=\"raca-bonus\"><b>Bônus condicionais</b> (some quando o escopo se aplica): {}</div>",
                            bonuses.join(" \u{b7} ")
                        )
                    };
                    Some(format!("{cost}{mod_text}{description}{traits}{bonus}"))
                })
                .unwrap_or_default();
            if let Some(e) = self.el("raca-info") {
                e.set_inner_html(&html);
            }
        }

        fn render_all(&self) {
            self.sync_inputs();
            self.render_race();
            self.render_xp();
            self.save();
        }
    }

    fn listen(target: &web_sys::EventTarget, event: &str, f: impl FnMut(web_sys::Event) + 'static) {
        let closure = Closure::<dyn FnMut(web_sys::Event)>::new(f);
        let _ = target.add_event_listener_with_callback(event, closure.as_ref().unchecked_ref());
        closure.forget();
    }

    /// Um diálogo do site atual (`lib/ui-dialog.ts`, o `montar`): título,
    /// mensagem e os botões; `on_ok` roda na confirmação.
    fn dialog(
        document: &Document,
        title: &str,
        msg: &str,
        ok: &str,
        cancel: Option<&str>,
        danger: bool,
        on_ok: impl FnOnce() + 'static,
    ) {
        let Ok(dlg) = document.create_element("dialog") else {
            return;
        };
        dlg.set_class_name(if danger { "ui-dlg perigo" } else { "ui-dlg" });
        let cancel_html = cancel
            .map(|c| {
                format!(
                    "<button type=\"button\" class=\"btn ui-dlg-cancelar\">{}</button>",
                    escape(c)
                )
            })
            .unwrap_or_default();
        dlg.set_inner_html(&format!(
            "<form method=\"dialog\" class=\"ui-dlg-form\"><div class=\"ui-dlg-head\"><h2 class=\"ui-dlg-tit\">{}</h2><button type=\"button\" class=\"ui-dlg-x\" aria-label=\"Fechar\">✕</button></div><div class=\"ui-dlg-corpo\"><p class=\"ui-dlg-msg\">{}</p></div><div class=\"ui-dlg-pe\">{cancel_html}<button type=\"submit\" class=\"btn {} ui-dlg-ok\">{}</button></div></form>",
            escape(title),
            escape(msg).replace('\n', "<br>"),
            if danger { "perigo" } else { "primary" },
            escape(ok)
        ));
        if let Some(body) = document.body() {
            let _ = body.append_child(&dlg);
        }
        let Ok(dlg) = dlg.dyn_into::<web_sys::HtmlDialogElement>() else {
            return;
        };
        let confirmed = Rc::new(RefCell::new(false));
        if let Ok(Some(form)) = dlg.query_selector("form") {
            let c = confirmed.clone();
            listen(&form, "submit", move |_| *c.borrow_mut() = true);
        }
        for sel in [".ui-dlg-x", ".ui-dlg-cancelar"] {
            if let Ok(Some(b)) = dlg.query_selector(sel) {
                let d = dlg.clone();
                listen(&b, "click", move |_| d.close());
            }
        }
        let d = dlg.clone();
        let on_ok = RefCell::new(Some(on_ok));
        listen(&dlg, "close", move |_| {
            if *confirmed.borrow()
                && let Some(f) = on_ok.borrow_mut().take()
            {
                f();
            }
            d.remove();
        });
        let _ = dlg.show_modal();
    }

    /// O aviso do piso racial (`uiPainel`), uma vez, depois de desenhar.
    fn floor_notice(document: &Document, raised: &[(String, String, f64)]) {
        let Ok(dlg) = document.create_element("dialog") else {
            return;
        };
        dlg.set_class_name("ui-dlg ui-dlg-painel");
        let items: String = raised
            .iter()
            .map(|(name, from, to)| {
                format!(
                    "<li><strong>{}</strong>: {} \u{2192} {}</li>",
                    escape(name),
                    from,
                    num(*to)
                )
            })
            .collect();
        dlg.set_inner_html(&format!(
            "<div class=\"ui-dlg-form\"><div class=\"ui-dlg-head\"><h2 class=\"ui-dlg-tit\">A sua raça passou a dar estes pontos de graça</h2><button type=\"button\" class=\"ui-dlg-x\" aria-label=\"Fechar\">✕</button></div><div class=\"ui-dlg-corpo\"><p>O <code>+1</code> racial deixou de ser só teto e passou a ser também <strong>piso</strong>: o Atributo que a sua raça bonifica <strong>começa em 2</strong>, e você não paga por esse ponto.</p><p>A sua ficha estava abaixo desse piso e subiu:</p><ul>{items}</ul><p class=\"muted\">O XP foi recalculado junto, e você deve ter sobrado com mais do que tinha. Nada mais mudou.</p></div></div>"
        ));
        if let Some(body) = document.body() {
            let _ = body.append_child(&dlg);
        }
        let Ok(dlg) = dlg.dyn_into::<web_sys::HtmlDialogElement>() else {
            return;
        };
        if let Ok(Some(x)) = dlg.query_selector(".ui-dlg-x") {
            let d = dlg.clone();
            listen(&x, "click", move |_| d.close());
        }
        let d = dlg.clone();
        listen(&dlg, "close", move |_| d.remove());
        let _ = dlg.show_modal();
    }

    /// O nome do arquivo exportado (`slug(nome)`).
    fn file_slug(s: &str) -> String {
        let mut out = String::new();
        let mut dash = false;
        for c in s.to_lowercase().chars() {
            let c = match c {
                'á' | 'à' | 'â' | 'ã' | 'ä' => 'a',
                'é' | 'è' | 'ê' | 'ë' => 'e',
                'í' | 'ì' | 'î' | 'ï' => 'i',
                'ó' | 'ò' | 'ô' | 'õ' | 'ö' => 'o',
                'ú' | 'ù' | 'û' | 'ü' => 'u',
                'ç' => 'c',
                'ñ' => 'n',
                c => c,
            };
            if c.is_ascii_alphanumeric() {
                if dash && !out.is_empty() {
                    out.push('-');
                }
                dash = false;
                out.push(c);
            } else {
                dash = true;
            }
        }
        out
    }

    pub fn start() {
        let Some(window) = web_sys::window() else {
            return;
        };
        let Some(document) = window.document() else {
            return;
        };
        if document.get_element_by_id("ficha-regras").is_none() {
            return;
        }
        let Some((tables, races, attr_names)) = tables(&document) else {
            web_sys::console::error_1(&"Ficha: os catálogos não abriram.".into());
            return;
        };
        let ed = Rc::new(Editor {
            document: document.clone(),
            tables,
            races,
            attr_names,
            sheet: RefCell::new(Value::Null),
            mass_chosen: RefCell::new(false),
        });
        let raised = ed.open(load());
        ed.render_all();
        if !raised.is_empty() {
            floor_notice(&document, &raised);
        }

        // O Perfil e o orçamento.
        if let Ok(list) = document.query_selector_all(".idrow .txt") {
            for i in 0..list.length() {
                let Some(inp) = list
                    .item(i)
                    .and_then(|n| n.dyn_into::<HtmlInputElement>().ok())
                else {
                    continue;
                };
                let e = ed.clone();
                let field = inp.dataset().get("id").unwrap_or_default();
                let input = inp.clone();
                listen(&inp, "input", move |_| {
                    let changed =
                        set_identity_field(&mut e.sheet.borrow_mut(), &field, &input.value());
                    if let Some(chosen) = changed {
                        *e.mass_chosen.borrow_mut() = chosen;
                    }
                    e.save();
                });
            }
        }
        if let Some(b) = ed.el("xpBudget") {
            let e = ed.clone();
            let input = b.clone().unchecked_into::<HtmlInputElement>();
            listen(&b, "input", move |_| {
                set_budget(&mut e.sheet.borrow_mut(), &input.value());
                e.render_xp();
                e.save();
            });
        }
        if let Some(sel) = ed.el("raca-sel") {
            let e = ed.clone();
            let select = sel.clone().unchecked_into::<HtmlSelectElement>();
            listen(&sel, "change", move |_| {
                let chosen = *e.mass_chosen.borrow();
                change_ancestry(
                    &e.tables,
                    &mut e.sheet.borrow_mut(),
                    &select.value(),
                    chosen,
                );
                e.render_race();
                e.render_xp();
                e.save();
            });
        }

        // Exportar: o JSON da ficha gravada, com dois espaços.
        if let Some(b) = ed.el("f-export") {
            let e = ed.clone();
            listen(&b, "click", move |_| {
                let saved = for_saving(e.tables.sheet_tables().catalog(), &e.sheet.borrow());
                let text = js_stringify(&saved, true);
                let name = e
                    .sheet
                    .borrow()
                    .get("id")
                    .and_then(|g| g.get("nome"))
                    .and_then(Value::as_str)
                    .filter(|n| !n.is_empty())
                    .map(file_slug)
                    .unwrap_or_else(|| "ficha".to_owned());
                let parts = js_sys::Array::of1(&JsValue::from(text));
                let options = web_sys::BlobPropertyBag::new();
                options.set_type("application/json");
                let Ok(blob) = web_sys::Blob::new_with_str_sequence_and_options(&parts, &options)
                else {
                    return;
                };
                let Ok(url) = web_sys::Url::create_object_url_with_blob(&blob) else {
                    return;
                };
                if let Ok(a) = e.document.create_element("a") {
                    let _ = a.set_attribute("href", &url);
                    let _ = a.set_attribute("download", &format!("{name}.json"));
                    if let Ok(a) = a.dyn_into::<HtmlElement>() {
                        a.click();
                    }
                }
                let revoke = Closure::once_into_js(move || {
                    let _ = web_sys::Url::revoke_object_url(&url);
                });
                if let Some(w) = web_sys::window() {
                    let _ = w.set_timeout_with_callback_and_timeout_and_arguments_0(
                        revoke.unchecked_ref(),
                        2000,
                    );
                }
            });
        }

        // Importar: o arquivo escolhido, lido e aberto como a ficha guardada.
        if let (Some(b), Some(file)) = (ed.el("f-import"), ed.el("f-file")) {
            let f = file.clone().unchecked_into::<HtmlElement>();
            listen(&b, "click", move |_| f.click());
            let e = ed.clone();
            let input = file.clone().unchecked_into::<HtmlInputElement>();
            listen(&file, "change", move |_| {
                let Some(chosen) = input.files().and_then(|l| l.get(0)) else {
                    return;
                };
                let Ok(reader) = web_sys::FileReader::new() else {
                    return;
                };
                let e2 = e.clone();
                let r = reader.clone();
                let on_load = Closure::once_into_js(move || {
                    let text = r
                        .result()
                        .ok()
                        .and_then(|v| v.as_string())
                        .unwrap_or_default();
                    match serde_json::from_str::<Value>(&text) {
                        Ok(v) if v.is_object() => {
                            let raised = e2.open(Some(v));
                            e2.render_all();
                            if !raised.is_empty() {
                                floor_notice(&e2.document, &raised);
                            }
                        }
                        _ => dialog(
                            &e2.document,
                            "Erro",
                            "Arquivo JSON inválido.",
                            "Fechar",
                            None,
                            true,
                            || {},
                        ),
                    }
                });
                reader.set_onload(Some(on_load.unchecked_ref()));
                let _ = reader.read_as_text(&chosen);
                input.set_value("");
            });
        }

        // Resetar: confirma, apaga a chave e limpa o endereço.
        if let Some(b) = ed.el("f-reset") {
            let e = ed.clone();
            listen(&b, "click", move |_| {
                let e2 = e.clone();
                dialog(
                    &e.document,
                    "Limpar ficha",
                    "Limpar a ficha? Tudo o que está preenchido se perde.",
                    "Limpar",
                    Some("Cancelar"),
                    true,
                    move || {
                        if let Some(w) = web_sys::window() {
                            if let Ok(Some(s)) = w.local_storage() {
                                let _ = s.remove_item(KEY);
                            }
                            let _ = w.location().set_hash("");
                        }
                        e2.open(None);
                        e2.render_all();
                    },
                );
            });
        }
    }
}

#[cfg(not(feature = "hydrate"))]
mod browser {
    pub fn start() {}
}
