//! A ficha interativa, fatias 1 e 2: a barra de XP (orçamento, gasto, o que
//! resta e as parcelas), o Perfil (nome, conceito, jogador e a Raça),
//! Exportar, Importar, Resetar e guardar; as bolinhas dos Atributos, da
//! Centelha, das Virtudes, da Vontade e da Aparência (clique e setas do
//! teclado), o botão de rolar de cada Atributo e os números dos Derivados.
//!
//! Port do que `src/lib/ficha-engine.ts` (`montarFicha`) e
//! `src/pages/ficha.astro` do site atual fazem nessa parte. Toda conta é do
//! motor (`centelha_engine::sheet`: `normalize_sheet`, `fresh_sheet`,
//! `spent_xp`, `change_ancestry`, `set_identity_field`, `set_budget`,
//! `trait_cap`, `trait_floor`, `trait_value`, `click_dot`, `step_trait`,
//! `effective_appearance`, `sheet_numbers`, `movement`, `penalized_movement`,
//! `for_saving`; `character::appearance_mod`); a ilha só escreve o HTML. As tabelas do motor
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
    use std::fmt::Write as _;
    mod armor;
    mod arsenal;
    mod photo;
    mod strength;
    mod tabs;

    use std::cell::RefCell;
    use std::rc::Rc;

    use centelha_data::Technique;
    use centelha_engine::arts_fmt::Form;
    use centelha_engine::character::appearance_mod;
    use centelha_engine::js::number_to_string as num;
    use centelha_engine::sheet::{
        Catalog, EditorCatalogs, EditorTables, FREE_SECONDARY, SheetTables, SpecialtyScope,
        TraitKind, add_specialty, change_ancestry, click_dot, close_specialties,
        effective_appearance, for_saving, free_secondary_name, fresh_sheet, movement,
        normalize_sheet, open_specialties, penalized_movement, remove_specialty, rename_specialty,
        set_budget, set_free_secondary_name, set_identity_field, set_specialty_level,
        sheet_numbers, specialty_cap, specialty_count, specialty_skill_level, spent_xp, step_trait,
        technique_status, toggle_technique, trait_cap, trait_floor, trait_value,
    };
    use centelha_engine::sheet::{
        EffectsBody, art_level, art_popup, art_print_lines, effect_card, effect_groups,
        effect_popup, effects_body, effects_in_reach, toggle_effect,
    };
    use centelha_engine::sheet::{
        add_named_background, named_instance, remove_named_background, rename_named_background,
    };
    use leptos::serde_json::{self, Value};
    use wasm_bindgen::closure::Closure;
    use wasm_bindgen::{JsCast, JsValue};
    use web_sys::{Document, Element, HtmlElement, HtmlInputElement, HtmlSelectElement};

    const KEY: &str = "centelha:ficha";

    /// Um item de catálogo: o id, o nome e o grupo (`fisico`, `social` ou
    /// `mental` nos Atributos; vazio nas Virtudes).
    struct Named {
        id: String,
        name: String,
        group: String,
    }

    struct Editor {
        document: Document,
        tables: EditorTables,
        /// Os catálogos que a tela escreve: Atributos, Virtudes, Habilidades
        /// primárias e Secundárias, na ordem dos arquivos.
        lists: Lists,
        sheet: RefCell<Value>,
        mass_chosen: RefCell<bool>,
        /// O modal de especialidades (`specPop`), criado na primeira vez.
        spec_pop: RefCell<Option<HtmlElement>>,
        /// De quem é o modal aberto (`specPopFor`): a trilha, a chave e o nome
        /// que vai no título.
        spec_for: RefCell<Option<(SpecialtyScope, String, String)>>,
        /// O estado de tela dos Efeitos (`EF` e `OPEN.ef` do site atual): o
        /// filtro "só os comprados", o padrão do "Expandir todos" e a escolha
        /// de cada grupo. Não vai para a ficha gravada.
        only_bought: RefCell<bool>,
        all_open: RefCell<bool>,
        group_open: RefCell<std::collections::HashMap<String, bool>>,
        /// O cartão flutuante da Arte ou do Efeito (`pop`).
        pop: RefCell<Option<Pop>>,
        pop_timer: RefCell<Option<i32>>,
        /// Os painéis de ajuste abertos do arsenal.
        open_panels: arsenal::OpenPanels,
    }

    /// O cartão aberto: o elemento, a chave (`arte:id` ou `efeito:id`), o
    /// seletor da âncora (para reencontrá-la depois de redesenhar) e se o
    /// toque o prendeu.
    struct Pop {
        el: HtmlElement,
        key: String,
        anchor: String,
        pinned: bool,
    }

    struct Lists {
        attributes: Vec<Named>,
        virtues: Vec<Named>,
        skills: Vec<Named>,
        secondary: Vec<Named>,
        /// As Técnicas (`tecnicas.json`), para o estado das pílulas.
        techniques: Vec<Technique>,
        /// Os Antecedentes Únicos e os Nomeados (`formato` no
        /// `antecedentes.json`), na ordem do catálogo.
        backgrounds_unique: Vec<Named>,
        backgrounds_named: Vec<Named>,
        /// O seletor de adicionar ao arsenal (`item_options_from_catalog`): as armas e
        /// os escudos do catálogo com os números ao lado do nome.
        weapon_options: Vec<centelha_engine::sheet::ItemOption>,
        shield_options: Vec<centelha_engine::sheet::ItemOption>,
    }

    fn data(document: &Document, id: &str) -> String {
        document
            .get_element_by_id(id)
            .and_then(|e| e.text_content())
            .unwrap_or_default()
    }

    /// As tabelas do motor e os catálogos da tela.
    type Loaded = (EditorTables, Lists);

    /// Os itens de um `formato` (os Antecedentes `unico` e `nomeado`).
    fn named_where(list: &Value, format: &str) -> Vec<Named> {
        let only = Value::Array(list.as_array().map_or_default(|a| {
            a.iter()
                .filter(|x| x.get("formato").and_then(Value::as_str) == Some(format))
                .cloned()
                .collect()
        }));
        named(&only)
    }

    fn named(list: &Value) -> Vec<Named> {
        list.as_array().map_or_default(|a| {
            a.iter()
                .filter_map(|x| {
                    let id = x.get("id")?.as_str()?;
                    let text = |k: &str| x.get(k).and_then(Value::as_str);
                    Some(Named {
                        id: id.to_owned(),
                        name: text("nome").unwrap_or(id).to_owned(),
                        group: text("grupo").unwrap_or("").to_owned(),
                    })
                })
                .collect()
        })
    }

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
        let virtues = raw("ficha-virtudes")?;
        let skills = raw("ficha-habilidades")?;
        let secondary = raw("ficha-secundarias")?;
        let techniques = centelha_data::parse_techniques(&d("ficha-tecnicas")).ok()?;
        let backgrounds = raw("ficha-antecedentes")?;
        let t = EditorTables::new(
            sheet,
            EditorCatalogs {
                attributes: &attributes,
                skills: &skills,
                secondary: &secondary,
                virtues: &virtues,
                backgrounds: &backgrounds,
                techniques: techniques.clone(),
                arts: centelha_data::parse_arts(&d("ficha-artes")).ok()?,
                effects: centelha_data::parse_effects(&d("ficha-efeitos")).ok()?,
            },
        );
        // As Habilidades primárias: o catálogo sem as marcadas `secundaria`.
        let primary = Value::Array(
            skills
                .as_array()
                .map_or_default(|a| {
                    a.iter()
                        .filter(|h| {
                            !matches!(h.get("secundaria"), Some(v) if !v.is_null() && *v != Value::Bool(false))
                        })
                        .cloned()
                        .collect()
                }),
        );
        let (weapon_options, shield_options) =
            centelha_engine::sheet::item_options_from_catalog(t.sheet_tables().catalog());
        let lists = Lists {
            attributes: named(&attributes),
            virtues: named(&virtues),
            skills: named(&primary),
            secondary: named(&secondary),
            techniques,
            backgrounds_unique: named_where(&backgrounds, "unico"),
            backgrounds_named: named_where(&backgrounds, "nomeado"),
            weapon_options,
            shield_options,
        };
        Some((t, lists))
    }

    /// Um número em base 36, como o `toString(36)` do navegador.
    fn base36(n: f64) -> String {
        js_sys::Number::from(n)
            .to_string_with_radix(36)
            .ok()
            .and_then(|s| s.as_string())
            .unwrap_or_default()
    }

    /// `novoUid`: `'p' + Math.random().toString(36).slice(2, 9) +
    /// Date.now().toString(36).slice(-3)`.
    fn new_uid() -> String {
        let random: String = base36(js_sys::Math::random())
            .chars()
            .skip(2)
            .take(7)
            .collect();
        let clock = base36(js_sys::Date::now());
        let tail: String = clock
            .chars()
            .skip(clock.chars().count().saturating_sub(3))
            .collect();
        format!("p{random}{tail}")
    }

    /// O `kind` das bolinhas desta fatia.
    fn kind_of(kind: &str) -> Option<TraitKind> {
        Some(match kind {
            "attr" => TraitKind::Attribute,
            "skill" => TraitKind::Skill,
            "skill2" => TraitKind::Secondary,
            "virtue" => TraitKind::Virtue,
            "centelha" => TraitKind::Spark,
            "willpower" => TraitKind::Willpower,
            "aparencia" => TraitKind::Appearance,
            "arte2" => TraitKind::Art,
            "ante" => TraitKind::Background,
            "anten" => TraitKind::NamedBackground,
            _ => return None,
        })
    }

    /// `trow`: o nome à esquerda, as bolinhas à direita.
    fn trow(name: &str, right: &str) -> String {
        format!(
            "<div class=\"trow\"><span class=\"nm\">{name}</span><span class=\"tr-r\">{right}</span></div>"
        )
    }

    /// `grupoHTML`: o título do grupo e a grade de três colunas que desce
    /// cada coluna em ordem alfabética (`--l3` e `--l2`: as linhas em três e
    /// em duas colunas).
    fn group_html(title: &str, rows: &[String]) -> String {
        let n = rows.len().max(1);
        format!(
            "<section class=\"hgrupo\"><h3>{title}</h3><div class=\"hgrid\" style=\"--l3:{};--l2:{}\">{}</div></section>",
            n.div_ceil(3),
            n.div_ceil(2),
            rows.concat()
        )
    }

    /// A ordem do `localeCompare(b, 'pt', {sensitivity: 'base'})`.
    fn sort_pt(list: &mut [&Named]) {
        let locales = js_sys::Array::of1(&JsValue::from("pt"));
        let options = js_sys::Object::new();
        let _ = js_sys::Reflect::set(&options, &"sensitivity".into(), &"base".into());
        list.sort_by(|a, b| {
            js_sys::JsString::from(a.name.as_str())
                .locale_compare(&b.name, &locales, &options)
                .cmp(&0)
        });
    }

    /// A letra da trilha da especialidade no `data-specbtn` (`p` ou `s`).
    fn scope_letter(scope: SpecialtyScope) -> &'static str {
        match scope {
            SpecialtyScope::Primary => "p",
            SpecialtyScope::Secondary => "s",
        }
    }

    fn scope_of(letter: &str) -> Option<SpecialtyScope> {
        match letter {
            "p" => Some(SpecialtyScope::Primary),
            "s" => Some(SpecialtyScope::Secondary),
            _ => None,
        }
    }

    /// Um número do `data-*` (`+texto`).
    fn int_attr(e: &Element, name: &str) -> Option<usize> {
        e.get_attribute(name)?.parse().ok()
    }

    fn focus_quiet(e: &Element) {
        if let Some(h) = e.dyn_ref::<HtmlElement>() {
            let options = web_sys::FocusOptions::new();
            options.set_prevent_scroll(true);
            let _ = h.focus_with_options(&options);
        }
    }

    /// O `!!valor` do JavaScript: falso para `undefined`, `null`, `false`,
    /// `0`, `NaN` e `""`.
    fn js_truthy(v: Option<&Value>) -> bool {
        match v {
            None | Some(Value::Null) => false,
            Some(Value::Bool(b)) => *b,
            Some(Value::Number(n)) => n.as_f64().is_some_and(|f| f != 0.0 && !f.is_nan()),
            Some(Value::String(t)) => !t.is_empty(),
            Some(_) => true,
        }
    }

    fn signed(n: f64) -> String {
        format!("{}{}", if n >= 0.0 { "+" } else { "" }, num(n))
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
            if let Some(v) = loaded.filter(Value::is_object) {
                let n = normalize_sheet(&self.tables, &v, &mut new_uid);
                *self.sheet.borrow_mut() = n.sheet;
                *self.mass_chosen.borrow_mut() = n.mass_chosen;
                n.raised
                    .into_iter()
                    .map(|r| (r.name, js_stringify(&r.from, false), r.to))
                    .collect()
            } else {
                *self.sheet.borrow_mut() = fresh_sheet(&self.tables);
                *self.mass_chosen.borrow_mut() = false;
                Vec::new()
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
                    let _ = write!(text, " \u{b7} {label} {}", num(v));
                }
            }
            if let Some(e) = self.el("xpBreak") {
                e.set_inner_html(&text);
            }
        }

        /// O seletor e a linha da Raça (`renderRaca`).
        #[expect(
            clippy::format_collect,
            reason = "o HTML da ficha é montado com map e collect, como no script do site atual; a troca por fold não muda a saída e só alonga o código"
        )]
        fn render_race(&self) {
            let sheet = self.sheet.borrow();
            let current = sheet
                .get("raca")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_owned();
            let races = self.tables.sheet_tables();
            if let Some(sel) = self
                .el("raca-sel")
                .and_then(|e| e.dyn_into::<HtmlSelectElement>().ok())
            {
                if sel.length() == 0 {
                    let options: String = races
                        .ancestries()
                        .map(|r| format!("<option value=\"{}\">{}</option>", r.id, r.name))
                        .collect();
                    sel.set_inner_html(&options);
                }
                sel.set_value(&current);
            }
            let html = races
                .ancestry_of(&Value::String(current.clone()))
                .and_then(|a| {
                    let description = a.description.as_deref().filter(|d| !d.is_empty())?;
                    let mut mods: Vec<String> = a
                        .attributes
                        .iter()
                        .map(|(k, v)| {
                            let name = self
                                .lists
                                .attributes
                                .iter()
                                .find(|a| &a.id == k)
                                .map_or(k.as_str(), |a| a.name.as_str());
                            let cap = trait_cap(&self.tables, &sheet, "attr", Some(k));
                            format!(
                                "{}{} {name} <small>(máx {})</small>",
                                if *v > 0.0 { "+" } else { "" },
                                num(*v),
                                num(cap)
                            )
                        })
                        .collect();
                    if let Some(m) = a.appearance_mod.filter(|m| *m != 0.0) {
                        mods.push(format!("Aparência {}{}", if m > 0.0 { "+" } else { "" }, num(m)));
                    }
                    let cost = a
                        .cost
                        .filter(|c| *c != 0.0)
                        .map_or_default(|c| format!("<b>{} XP</b> \u{b7} ", num(c)));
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
                    let bonuses: Vec<String> = a
                        .conditional_bonuses
                        .iter()
                        .filter(|b| b.scope.as_deref() != Some("sempre"))
                        .map(|b| {
                            format!(
                                "<span class=\"rb-item\">{} <span class=\"muted\">({})</span></span>",
                                escape(b.bonus.as_deref().unwrap_or("")),
                                escape(b.scope.as_deref().unwrap_or(""))
                            )
                        })
                        .collect();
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

        /// `dotsHTML`: as bolinhas de uma trilha, de 1 a `max`. O teto e o
        /// piso são os do motor (o piso do Atributo já com o ponto da Raça).
        /// Diferença de propósito: o `dotsHTML` do site atual desenha o
        /// Atributo com piso 1 fixo e só mostra o piso da Raça depois do
        /// primeiro `refreshDots`; aqui o piso certo já vem na primeira tela.
        fn dots_html(&self, sheet: &Value, kind_name: &str, key: &str, max: u32) -> String {
            let Some(kind) = kind_of(kind_name) else {
                return String::new();
            };
            let cap = trait_cap(&self.tables, sheet, kind_name, Some(key));
            let floor = trait_floor(&self.tables, sheet, kind, key);
            let value = trait_value(sheet, kind, key);
            // A chave vai escapada: nos Antecedentes Nomeados ela é `id~uid`, e o
            // `uid` vem da ficha (arquivo ou `#p=`). Diferença de propósito: o
            // `dotsHTML` do site atual a escreve crua, e um `uid` com aspas
            // injeta atributo e código na página.
            let mut h = format!(
                "<span class=\"dots\" data-kind=\"{kind_name}\" data-key=\"{}\" tabindex=\"0\" role=\"slider\" aria-valuemin=\"{}\" aria-valuemax=\"{}\" aria-valuenow=\"{}\" aria-label=\"{} (use as setas)\">",
                escape(key),
                num(floor),
                num(cap),
                num(value),
                escape(&key.replace('-', " "))
            );
            for d in 1..=max {
                let d = f64::from(d);
                let capped = d > cap;
                let tip = if capped {
                    " title=\"Limite de criação: ative 'Evolução' na barra de XP para passar daqui\""
                } else {
                    ""
                };
                let spark = if kind_name == "centelha" {
                    crate::spark::spark_svg(d <= value)
                } else {
                    String::new()
                };
                let _ = write!(
                    h,
                    "<span class=\"dot{}{}{}\" data-d=\"{}\"{tip}>{spark}</span>",
                    if d <= value { " on" } else { "" },
                    if d <= floor { " free" } else { "" },
                    if capped { " cap" } else { "" },
                    num(d)
                );
            }
            h.push_str("</span>");
            h
        }

        /// `renderAttrs`: três colunas (Físicos, Sociais, Mentais), cada
        /// Atributo com as bolinhas de 1 a 7 e o botão de rolar.
        #[expect(
            clippy::format_collect,
            reason = "o HTML da ficha é montado com map e collect, como no script do site atual; a troca por fold não muda a saída e só alonga o código"
        )]
        fn render_attrs(&self) {
            let sheet = self.sheet.borrow();
            let html: String = [("fisico", "Físicos"), ("social", "Sociais"), ("mental", "Mentais")]
                .iter()
                .map(|(group, title)| {
                    let rows: String = self
                        .lists
                        .attributes
                        .iter()
                        .filter(|a| a.group == *group)
                        .map(|a| {
                            let roll = format!(
                                "<button class=\"rollv\" data-roll=\"attr:{}\" title=\"Enviar ao rolador\" aria-label=\"Rolar\">🎲</button>",
                                a.id
                            );
                            trow(
                                &a.name,
                                &(self.dots_html(&sheet, "attr", &a.id, 7) + &roll),
                            )
                        })
                        .collect();
                    format!("<div><h3>{title}</h3>{rows}</div>")
                })
                .collect();
            if let Some(e) = self.el("attrs") {
                e.set_inner_html(&html);
            }
        }

        /// O modificador da Aparência com a Raça (`aparenciaMod(apEfetiva)`).
        fn appearance_text(&self, sheet: &Value) -> String {
            let level = effective_appearance(
                &self.tables,
                sheet,
                trait_value(sheet, TraitKind::Appearance, "aparencia"),
            );
            signed(appearance_mod(
                self.tables.sheet_tables().rules(),
                level,
                None,
            ))
        }

        /// `renderPower`: a Centelha, as Virtudes, a Vontade e a Aparência.
        fn render_power(&self) {
            let sheet = self.sheet.borrow();
            let mut h = trow(
                "<b>Centelha</b> <small>(0\u{2013}6)</small>",
                &self.dots_html(&sheet, "centelha", "centelha", 6),
            );
            h.push_str("<h3>Virtudes</h3>");
            for v in &self.lists.virtues {
                h.push_str(&trow(&v.name, &self.dots_html(&sheet, "virtue", &v.id, 6)));
            }
            h.push_str("<h3>Força de Vontade <small>(0\u{2013}12 \u{b7} piso 0 \u{b7} \u{d7}2)</small></h3>");
            h.push_str(&trow(
                "Vontade",
                &self.dots_html(&sheet, "willpower", "willpower", 12),
            ));
            h.push_str(
                "<h3>Aparência <small>(0\u{2013}12 \u{b7} piso 0 \u{b7} \u{d7}2)</small></h3>",
            );
            h.push_str(&trow(
                &format!(
                    "Aparência <span class=\"apmod\" title=\"Bônus/Penalidade na jogada social alinhada\">{}</span>",
                    self.appearance_text(&sheet)
                ),
                &self.dots_html(&sheet, "aparencia", "aparencia", 12),
            ));
            if let Some(e) = self.el("power") {
                e.set_inner_html(&h);
            }
        }

        /// O botão ✦ das especialidades (`specBtn`): desligado enquanto a
        /// metade do nível não chega a 1.
        #[expect(
            clippy::unused_self,
            reason = "método do Editor como os vizinhos que desenham botões; tirar o self mudaria os chamadores"
        )]
        fn spec_btn(&self, sheet: &Value, scope: SpecialtyScope, key: &str) -> String {
            let level = specialty_skill_level(sheet, scope, key);
            let spec = match scope {
                SpecialtyScope::Primary => "spec",
                SpecialtyScope::Secondary => "spec2",
            };
            let count = specialty_count(
                sheet
                    .get(spec)
                    .and_then(|g| g.get(key))
                    .unwrap_or(&Value::Null),
            );
            let off = specialty_cap(level) <= 0.0;
            let title = if off {
                "Especialidades (requer nível 2+)".to_owned()
            } else if count != 0.0 {
                format!("Especialidades ({})", num(count))
            } else {
                "Especialidades".to_owned()
            };
            format!(
                "<button class=\"specbtn{}\" data-specbtn=\"{}:{key}\"{} title=\"{title}\" aria-label=\"Especialidades\">\u{2726}</button>",
                if count == 0.0 { "" } else { " has" },
                scope_letter(scope),
                if off { " disabled" } else { "" }
            )
        }

        /// `renderSkills`: as Habilidades primárias em grupos, em ordem
        /// alfabética, com as bolinhas de 0 a 6 e o ✦.
        fn render_skills(&self) {
            let sheet = self.sheet.borrow();
            let mut html = String::new();
            for (group, title) in [
                ("combate", "Combate"),
                ("fisica", "Físicas"),
                ("social", "Sociais"),
                ("saber", "Saber"),
                ("tecnica", "Técnicas"),
            ] {
                let mut list: Vec<&Named> = self
                    .lists
                    .skills
                    .iter()
                    .filter(|s| s.group == group)
                    .collect();
                if list.is_empty() {
                    continue;
                }
                sort_pt(&mut list);
                let rows: Vec<String> = list
                    .iter()
                    .map(|s| {
                        trow(
                            &s.name,
                            &(self.dots_html(&sheet, "skill", &s.id, 6)
                                + &self.spec_btn(&sheet, SpecialtyScope::Primary, &s.id)),
                        )
                    })
                    .collect();
                html.push_str(&group_html(title, &rows));
            }
            if let Some(e) = self.el("skills") {
                e.set_inner_html(&html);
            }
        }

        /// `renderSecondary`: as Secundárias do livro em grupos e as três
        /// livres no fim, com o nome num campo de texto.
        fn render_secondary(&self) {
            let sheet = self.sheet.borrow();
            let mut html = String::new();
            let row = |key: &str, name: &str| {
                trow(
                    name,
                    &(self.dots_html(&sheet, "skill2", key, 6)
                        + &self.spec_btn(&sheet, SpecialtyScope::Secondary, key)),
                )
            };
            for (group, title) in [
                ("corpo", "Corpo"),
                ("sociais", "Sociais"),
                ("conhecimento", "Conhecimento"),
                ("oficio", "Ofício"),
                ("expressao", "Expressão"),
                ("subterfugio", "Subterfúgio"),
                ("interior", "Interior"),
            ] {
                let mut list: Vec<&Named> = self
                    .lists
                    .secondary
                    .iter()
                    .filter(|s| s.group == group)
                    .collect();
                if list.is_empty() {
                    continue;
                }
                sort_pt(&mut list);
                let rows: Vec<String> = list.iter().map(|s| row(&s.id, &s.name)).collect();
                html.push_str(&group_html(title, &rows));
            }
            let free: Vec<String> = FREE_SECONDARY
                .iter()
                .map(|k| {
                    let input = format!(
                        "<input class=\"livre-nm\" type=\"text\" data-livre=\"{k}\" value=\"{}\" aria-label=\"Nome da secundária livre\">",
                        escape(&free_secondary_name(&sheet, k))
                    );
                    row(k, &input)
                })
                .collect();
            html.push_str(&group_html("Livres", &free));
            if let Some(e) = self.el("secondary") {
                e.set_inner_html(&html);
            }
        }

        /// O modal de especialidades (`openSpecPop`), embaixo do ✦: um campo
        /// de nome, três quadradinhos e o ✕ por especialidade, o "+ Nova" e o
        /// Fechar. O foco vai ao primeiro nome.
        fn open_spec(self: &Rc<Self>, scope: SpecialtyScope, key: &str) {
            if !open_specialties(&mut self.sheet.borrow_mut(), scope, key) {
                return;
            }
            let Ok(Some(anchor)) = self
                .document
                .query_selector(&format!("[data-specbtn=\"{}:{key}\"]", scope_letter(scope)))
            else {
                return;
            };
            // Na Secundária livre o nome está num campo.
            let target = anchor
                .closest(".trow")
                .ok()
                .flatten()
                .and_then(|r| r.query_selector(".nm").ok().flatten());
            let typed = target
                .as_ref()
                .and_then(|t| t.query_selector("input").ok().flatten())
                .and_then(|i| i.dyn_into::<HtmlInputElement>().ok())
                .map(|i| i.value().trim().to_owned())
                .filter(|v| !v.is_empty());
            let name = typed
                .or_else(|| {
                    target
                        .and_then(|t| t.text_content())
                        .map(|t| t.trim().to_owned())
                        .filter(|t| !t.is_empty())
                })
                .unwrap_or_else(|| "Habilidade".to_owned());
            let pop = self.spec_pop_element();
            let _ = pop.style().set_property("display", "block");
            let _ = pop.set_attribute("aria-label", &format!("Especialidades de {name}"));
            *self.spec_for.borrow_mut() = Some((scope, key.to_owned(), name));
            // A posição antes de pintar (senão o foco rola até o modal sem
            // lugar ainda).
            let r = anchor.get_bounding_client_rect();
            if let Some(w) = web_sys::window() {
                let sx = w.scroll_x().unwrap_or(0.0);
                let sy = w.scroll_y().unwrap_or(0.0);
                let width = self
                    .document
                    .document_element()
                    .map_or(0.0, |d| f64::from(d.client_width()));
                let left = (sx + r.left()).min(sx + width - 260.0 - 8.0).max(8.0);
                let _ = pop
                    .style()
                    .set_property("left", &format!("{}px", num(left)));
                let _ = pop
                    .style()
                    .set_property("top", &format!("{}px", num(sy + r.bottom() + 6.0)));
            }
            self.paint_spec(Some(0));
        }

        /// O elemento do modal; na primeira vez nasce no `body` com os
        /// ouvintes (o clique dentro não sobe ao documento).
        #[expect(
            clippy::expect_used,
            reason = "createElement(\"div\") só falha com nome de etiqueta inválido"
        )]
        #[expect(
            clippy::many_single_char_names,
            reason = "atalhos curtos de um ouvinte pequeno, no estilo do resto do arquivo"
        )]
        #[expect(
            clippy::cast_precision_loss,
            reason = "o nível da especialidade é um índice de poucos pontos: a conversão é exata"
        )]
        fn spec_pop_element(self: &Rc<Self>) -> HtmlElement {
            if let Some(p) = self.spec_pop.borrow().as_ref() {
                return p.clone();
            }
            let pop: HtmlElement = self
                .document
                .create_element("div")
                .expect("div")
                .unchecked_into();
            pop.set_class_name("specpop");
            let _ = pop.set_attribute("role", "dialog");
            if let Some(body) = self.document.body() {
                let _ = body.append_child(&pop);
            }
            let e = self.clone();
            listen(&pop, "click", move |ev| {
                ev.stop_propagation();
                let Some(t) = ev.target().and_then(|t| t.dyn_into::<Element>().ok()) else {
                    return;
                };
                let Some((scope, key, _)) = e.spec_for.borrow().clone() else {
                    return;
                };
                let hit = |sel: &str| t.closest(sel).ok().flatten();
                if hit("[data-specpop-close]").is_some() {
                    e.close_spec(true);
                } else if let Some(sq) = hit("[data-spsq]") {
                    if sq.class_list().contains("dis") {
                        return;
                    }
                    let v = sq.get_attribute("data-spsq").unwrap_or_default();
                    let mut parts = v.split(':').map(|p| p.parse::<usize>().unwrap_or(0));
                    let (i, d) = (parts.next().unwrap_or(0), parts.next().unwrap_or(0));
                    set_specialty_level(&mut e.sheet.borrow_mut(), scope, &key, i, d as f64);
                    e.paint_spec(None);
                    e.recompute();
                } else if let Some(b) = hit("[data-sprm]") {
                    let i = int_attr(&b, "data-sprm").unwrap_or(usize::MAX);
                    remove_specialty(&mut e.sheet.borrow_mut(), scope, &key, i);
                    e.paint_spec(Some(usize::MAX));
                    e.recompute();
                } else if hit("[data-spadd]").is_some() {
                    add_specialty(&mut e.sheet.borrow_mut(), scope, &key);
                    e.paint_spec(Some(usize::MAX));
                }
            });
            let e = self.clone();
            listen(&pop, "input", move |ev| {
                let Some(inp) = ev
                    .target()
                    .and_then(|t| t.dyn_into::<HtmlInputElement>().ok())
                else {
                    return;
                };
                let (Some(i), Some((scope, key, _))) =
                    (int_attr(&inp, "data-spname"), e.spec_for.borrow().clone())
                else {
                    return;
                };
                rename_specialty(&mut e.sheet.borrow_mut(), scope, &key, i, &inp.value());
                e.save();
            });
            *self.spec_pop.borrow_mut() = Some(pop.clone());
            pop
        }

        /// Pinta o modal; `focus` é o campo de nome que recebe o foco
        /// (`usize::MAX`: o último).
        #[expect(
            clippy::cast_precision_loss,
            reason = "o tamanho da lista é pequeno: a conversão é exata"
        )]
        #[expect(
            clippy::cast_possible_truncation,
            reason = "o índice de um campo da tela é pequeno e cabe em u32"
        )]
        fn paint_spec(&self, focus: Option<usize>) {
            let Some((scope, key, name)) = self.spec_for.borrow().clone() else {
                return;
            };
            let Some(pop) = self.spec_pop.borrow().clone() else {
                return;
            };
            let sheet = self.sheet.borrow();
            let cap = specialty_cap(specialty_skill_level(&sheet, scope, &key));
            let spec = match scope {
                SpecialtyScope::Primary => "spec",
                SpecialtyScope::Secondary => "spec2",
            };
            let list: Vec<Value> = sheet
                .get(spec)
                .and_then(|g| g.get(&key))
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default();
            drop(sheet);
            let mut rows = String::new();
            for (i, e) in list.iter().enumerate() {
                let v = e.get("v").and_then(Value::as_f64).unwrap_or(0.0);
                let s = e.get("s").and_then(Value::as_str).unwrap_or("");
                let mut sq = String::new();
                for d in 1..=3 {
                    let d = f64::from(d);
                    let _ = write!(
                        sq,
                        "<span class=\"sq{}{}\" data-spsq=\"{i}:{}\" title=\"Nível {}\"></span>",
                        if d <= v { " on" } else { "" },
                        if d > cap { " dis" } else { "" },
                        num(d),
                        num(d)
                    );
                }
                let _ = write!(
                    rows,
                    "<div class=\"specpop-row\"><input data-spname=\"{i}\" value=\"{}\" placeholder=\"nome da especialidade\" /><span class=\"specpop-sq\">{sq}</span><button class=\"spec-x\" data-sprm=\"{i}\" title=\"Remover\" aria-label=\"Remover\">×</button></div>",
                    escape(s)
                );
            }
            let add = if (list.len() as f64) < cap {
                "<button class=\"spec-add\" data-spadd type=\"button\">+ Nova Especialidade</button>"
            } else {
                ""
            };
            pop.set_inner_html(&format!(
                "<div class=\"specpop-h\">Especialidades \u{b7} {} <small>(até {} \u{b7} nível até {})</small></div>{rows}{add}<div class=\"specpop-f\"><button class=\"btn\" data-specpop-close type=\"button\">Fechar</button></div>",
                escape(&name),
                num(cap),
                num(cap)
            ));
            if let Some(i) = focus
                && let Ok(inputs) = pop.query_selector_all("input[data-spname]")
                && inputs.length() > 0
            {
                let idx = (i as u32).min(inputs.length() - 1);
                if let Some(inp) = inputs.item(idx).and_then(|n| n.dyn_into::<Element>().ok()) {
                    focus_quiet(&inp);
                }
            }
        }

        /// `closeSpecPop`: esconde o modal, tira as especialidades de nível
        /// zero e redesenha a seção. `refocus`: o foco volta ao ✦ (pelo
        /// Fechar ou pelo Esc; o clique fora deixa o foco onde clicou).
        fn close_spec(&self, refocus: bool) {
            let Some((scope, key, _)) = self.spec_for.borrow_mut().take() else {
                return;
            };
            if let Some(p) = self.spec_pop.borrow().as_ref() {
                let _ = p.style().set_property("display", "none");
            }
            close_specialties(&mut self.sheet.borrow_mut(), scope, &key);
            match scope {
                SpecialtyScope::Primary => self.render_skills(),
                SpecialtyScope::Secondary => self.render_secondary(),
            }
            self.recompute();
            if refocus
                && let Ok(Some(b)) = self
                    .document
                    .query_selector(&format!("[data-specbtn=\"{}:{key}\"]", scope_letter(scope)))
            {
                focus_quiet(&b);
            }
        }

        /// O estado das pílulas das Técnicas (`renderCaminhos`): a classe, o
        /// motivo do bloqueio, o cadeado e o `aria-*`. O gerador escreveu a
        /// grade (com as marcas do cartão); aqui só o que muda com a ficha.
        /// Diferença de propósito: o site atual redesenha a grade inteira a
        /// cada compra e perde as marcas do auto-link; aqui elas ficam.
        fn refresh_techniques(&self) {
            let Ok(pills) = self
                .document
                .query_selector_all("#tecnicas .tpill[data-tech]")
            else {
                return;
            };
            let sheet = self.sheet.borrow();
            let list = &self.lists.techniques;
            let name_of = |id: &str| -> String {
                list.iter()
                    .find(|t| t.id == id)
                    .map_or(id, |t| t.name.as_str())
                    .to_owned()
            };
            let rules = self.tables.sheet_tables().rules();
            for i in 0..pills.length() {
                let Some(pill) = pills.item(i).and_then(|n| n.dyn_into::<Element>().ok()) else {
                    continue;
                };
                let id = pill.get_attribute("data-tech").unwrap_or_default();
                let Some(t) = list.iter().find(|t| t.id == id) else {
                    continue;
                };
                let st = technique_status(&sheet, t);
                let (class, title) = crate::technique_pill::pill_state(&st, t.level, &name_of);
                if pill.class_name() != class {
                    pill.set_class_name(&class);
                }
                match title {
                    Some(title) => {
                        let _ = pill.set_attribute("title", &title);
                    }
                    None => {
                        let _ = pill.remove_attribute("title");
                    }
                }
                let _ = pill.set_attribute("aria-pressed", if st.owned { "true" } else { "false" });
                let _ = pill.set_attribute(
                    "aria-disabled",
                    if !st.owned && !st.ok { "true" } else { "false" },
                );
                let inner = crate::technique_pill::pill_inner(
                    &t.name,
                    t.level,
                    centelha_engine::character::feat_cost(rules, t.level),
                    &st,
                );
                if pill.inner_html() != inner {
                    pill.set_inner_html(&inner);
                }
            }
        }

        /// A pílula clicada: compra ou devolve (`toggle_technique`; a
        /// bloqueada não responde).
        fn click_technique(&self, id: &str) {
            let Some(t) = self.lists.techniques.iter().find(|t| t.id == id) else {
                return;
            };
            if toggle_technique(&mut self.sheet.borrow_mut(), t) {
                self.refresh_techniques();
                self.recompute();
            }
        }

        /// O cabeçalho da Proeza: abre ou recolhe a lista (como o `OPEN.cam`
        /// do site atual, fica só na tela).
        #[expect(
            clippy::unused_self,
            reason = "método do Editor como os vizinhos que mexem na tela; tirar o self mudaria os chamadores"
        )]
        fn set_path_open(&self, head: &Element, open: bool) {
            let _ = head.set_attribute("aria-expanded", if open { "true" } else { "false" });
            if let Ok(Some(chev)) = head.query_selector(".chev") {
                chev.set_text_content(Some(if open { "\u{25be}" } else { "\u{25b8}" }));
            }
            if let Some(body) = head
                .next_element_sibling()
                .and_then(|b| b.dyn_into::<HtmlElement>().ok())
            {
                let _ = body
                    .style()
                    .set_property("display", if open { "block" } else { "none" });
            }
        }

        /// `applySecCol`: as seções recolhidas (`secCol`) escondem o corpo e
        /// viram a seta.
        fn apply_sec_col(&self) {
            let sheet = self.sheet.borrow();
            let Ok(list) = self.document.query_selector_all("h2.barh-tog") else {
                return;
            };
            for i in 0..list.length() {
                let Some(h) = list.item(i).and_then(|n| n.dyn_into::<Element>().ok()) else {
                    continue;
                };
                let sec = h.get_attribute("data-sec").unwrap_or_default();
                let col = sheet
                    .get("secCol")
                    .and_then(|c| c.get(&sec))
                    .is_some_and(|v| js_truthy(Some(v)));
                if let Some(body) = self.el(&format!("sec-{sec}")) {
                    let _ = body.class_list().toggle_with_force("sec-hidden", col);
                }
                if let Ok(Some(c)) = h.query_selector(".sec-caret") {
                    c.set_text_content(Some(if col { "\u{25b8}" } else { "\u{25be}" }));
                }
            }
        }

        /// A régua de uma trilha, achada pelo atributo e não por um seletor
        /// com a chave dentro: a chave pode vir da ficha (`id~uid`) com aspas
        /// ou colchetes, que quebrariam o seletor e calariam a régua.
        fn dots_span(&self, kind_name: &str, key: &str) -> Option<Element> {
            let list = self
                .document
                .query_selector_all(&format!(".dots[data-kind=\"{kind_name}\"]"))
                .ok()?;
            (0..list.length())
                .filter_map(|i| list.item(i).and_then(|n| n.dyn_into::<Element>().ok()))
                .find(|e| e.get_attribute("data-key").as_deref() == Some(key))
        }

        /// `refreshDots`: as bolinhas de uma trilha depois da mudança, sem
        /// redesenhar (o foco do teclado fica onde está).
        #[expect(
            clippy::similar_names,
            reason = "os dois nomes descrevem coisas distintas e ficam claros no contexto"
        )]
        fn refresh_dots(&self, kind_name: &str, key: &str) {
            let Some(kind) = kind_of(kind_name) else {
                return;
            };
            let Some(span) = self.dots_span(kind_name, key) else {
                return;
            };
            let sheet = self.sheet.borrow();
            let floor = trait_floor(&self.tables, &sheet, kind, key);
            let value = trait_value(&sheet, kind, key);
            let _ = span.set_attribute("aria-valuenow", &num(value));
            let Ok(dots) = span.query_selector_all(".dot") else {
                return;
            };
            for i in 0..dots.length() {
                let Some(dot) = dots.item(i).and_then(|n| n.dyn_into::<Element>().ok()) else {
                    continue;
                };
                let d: f64 = dot
                    .get_attribute("data-d")
                    .and_then(|v| v.parse().ok())
                    .unwrap_or(0.0);
                let lit = d <= value;
                let list = dot.class_list();
                let _ = list.toggle_with_force("on", lit);
                let _ = list.toggle_with_force("free", d <= floor);
                // A faísca acesa e a apagada são markup diferente (o SMIL não
                // se desliga por CSS).
                if kind_name == "centelha" {
                    let unlit = dot
                        .query_selector("svg")
                        .ok()
                        .flatten()
                        .is_some_and(|svg| svg.class_list().contains("apagada"));
                    if unlit == lit {
                        dot.set_inner_html(&crate::spark::spark_svg(lit));
                    }
                }
            }
        }

        /// `renderDerived`: os números do motor, sem o balão de conta.
        fn render_derived(&self) {
            let sheet = self.sheet.borrow();
            let t = self.tables.sheet_tables();
            let n = sheet_numbers(t, &sheet);
            let row = |label: &str, value: &str, extra: bool| {
                format!(
                    "<div class=\"derv{}\"><span class=\"dl\">{label}</span><span class=\"dv\">{value}</span></div>",
                    if extra { " derv-extra" } else { "" }
                )
            };
            let soak = format!(
                "{} / {} / {}{}",
                num(n.soak.impact),
                num(n.soak.cut),
                num(n.soak.pierce),
                if n.armor.pierce_level == 0.0 {
                    String::new()
                } else {
                    format!(" \u{b7} Nível {}", num(n.armor.pierce_level))
                }
            );
            let attr = |k: &str| trait_value(&sheet, TraitKind::Attribute, k);
            let skill = |k: &str| trait_value(&sheet, TraitKind::Skill, k);
            let spark = trait_value(&sheet, TraitKind::Spark, "centelha");
            let swimming = trait_value(&sheet, TraitKind::Secondary, "natacao");
            let fraction = t
                .ancestry_of(sheet.get("raca").unwrap_or(&Value::Null))
                .and_then(|a| a.movement_fraction)
                .unwrap_or(1.0);
            let dz = movement(
                t,
                |k| match k {
                    "forca" => Some(attr("forca")),
                    "destreza" => Some(attr("destreza")),
                    "vigor" => Some(attr("vigor")),
                    "atletismo" => Some(skill("atletismo")),
                    "centelha" => Some(spark),
                    "natacao" => Some(swimming),
                    _ => None,
                },
                fraction,
            );
            // A penalidade física: a das armaduras vestidas e a dos escudos.
            let m = penalized_movement(&dz, n.armor.penalty + n.hands.penalty);
            let mut html = String::new();
            for (label, value, extra) in [
                ("Pontos de Vida", num(n.hp), false),
                ("Defesa (Esquiva)", num(n.dodge), false),
                ("Defesa (Bloqueio)", num(n.block), false),
                ("Defesa Social", num(n.social_defense), false),
                ("Defesa Mental", num(n.mental_defense), false),
                ("Absorção Imp/Cor/Perf", soak, false),
                ("Energia", num(n.energy), true),
                ("Mana", num(n.mana), true),
                ("Iniciativa", n.initiative.text.clone(), true),
                (
                    "Desloc. de Batalha",
                    format!("{} m/Tick", num(m.battle)),
                    true,
                ),
                ("Vel. de Arranque", format!("{} m/s", num(m.dash)), true),
                ("Vel. de Corrida", format!("{} m/s", num(m.run)), true),
                ("Vel. de Natação", format!("{} m/s", num(m.swim)), true),
                (
                    "Salto Vertical",
                    format!("{} cm", num(m.vertical_jump)),
                    true,
                ),
                (
                    "Salto Horiz. Parado",
                    format!("{} m", num(m.standing_jump)),
                    true,
                ),
                (
                    "Salto Horiz. Correndo",
                    format!("{} m", num(m.running_jump)),
                    true,
                ),
            ] {
                html.push_str(&row(label, &value, extra));
            }
            if let Some(e) = self.el("derived") {
                e.set_inner_html(&html);
            }
        }

        /// `applyDerivCol`: os Derivados contraídos (`derivCol`, guardado na
        /// ficha) mostram só a primeira parte.
        fn apply_deriv_col(&self) {
            let collapsed = self
                .sheet
                .borrow()
                .get("derivCol")
                .is_some_and(|v| js_truthy(Some(v)));
            if let Some(e) = self.el("derived") {
                let _ = e.class_list().toggle_with_force("collapsed", collapsed);
            }
            if let Some(e) = self.el("deriv-toggle") {
                e.set_text_content(Some(if collapsed { "Expandir" } else { "Contrair" }));
            }
        }

        /// `recompute`: o XP, os Derivados e guardar.
        fn recompute(&self) {
            self.render_xp();
            self.update_fx_xp();
            self.render_derived();
            self.update_vitals();
            self.render_combat();
            self.render_strength();
            self.save();
        }

        /// Depois da mudança de uma trilha: as bolinhas, o modificador da
        /// Aparência e o resto.
        fn changed(&self, kind_name: &str, key: &str) {
            if kind_name == "skill" || kind_name == "skill2" || kind_name == "arte2" {
                // Como o `applyVal`: a seção inteira (o ✦ muda junto), e o
                // foco volta à régua se estava nela.
                let had_focus = self.document.active_element().is_some_and(|a| {
                    self.dots_span(kind_name, key)
                        .is_some_and(|s| s.is_same_node(Some(&a)))
                });
                match kind_name {
                    "skill" => self.render_skills(),
                    "skill2" => self.render_secondary(),
                    _ => self.render_arts(),
                }
                if had_focus && let Some(span) = self.dots_span(kind_name, key) {
                    focus_quiet(&span);
                }
                self.recompute();
                return;
            }
            self.refresh_dots(kind_name, key);
            if kind_name == "centelha" {
                self.refresh_techniques();
                // A Centelha muda o teto das Artes (`porCentelha`).
                self.render_arts();
            }
            if kind_name == "aparencia"
                && let Ok(Some(e)) = self.document.query_selector(".apmod")
            {
                let text = self.appearance_text(&self.sheet.borrow());
                e.set_text_content(Some(&text));
            }
            self.recompute();
        }

        /// O botão de rolar de uma Habilidade (o caminho existe na fonte,
        /// embora a ficha só desenhe o dos Atributos): a Habilidade vai ao
        /// campo `hab`, a Especialidade volta a 0, e a tela rola até o rolador.
        fn roll_skill(&self, key: &str) {
            let value = trait_value(&self.sheet.borrow(), TraitKind::Skill, key);
            let field = |n: &str| {
                self.document
                    .query_selector(&format!("[data-rd=\"{n}\"]"))
                    .ok()
                    .flatten()
                    .and_then(|i| i.dyn_into::<HtmlInputElement>().ok())
            };
            let hab = field("hab");
            if let Some(h) = &hab {
                h.set_value(&num(value));
            }
            if let Some(s) = field("esp") {
                s.set_value("0");
            }
            if let Some(h) = hab
                && let Ok(ev) = web_sys::Event::new("input")
            {
                let _ = h.dispatch_event(&ev);
            }
            self.scroll_to_roller();
        }

        fn scroll_to_roller(&self) {
            if let Ok(Some(r)) = self.document.query_selector(".rolador") {
                let options = web_sys::ScrollIntoViewOptions::new();
                options.set_behavior(web_sys::ScrollBehavior::Smooth);
                options.set_block(web_sys::ScrollLogicalPosition::Center);
                r.scroll_into_view_with_scroll_into_view_options(&options);
            }
        }

        /// O botão de rolar: o valor do Atributo vai ao rolador da ficha, e a
        /// tela rola até ele.
        fn roll(&self, key: &str) {
            let value = trait_value(&self.sheet.borrow(), TraitKind::Attribute, key);
            if let Ok(Some(inp)) = self.document.query_selector("[data-rd=\"atr\"]")
                && let Ok(inp) = inp.dyn_into::<HtmlInputElement>()
            {
                inp.set_value(&num(value));
                if let Ok(ev) = web_sys::Event::new("input") {
                    let _ = inp.dispatch_event(&ev);
                }
            }
            if let Ok(Some(r)) = self.document.query_selector(".rolador") {
                let options = web_sys::ScrollIntoViewOptions::new();
                options.set_behavior(web_sys::ScrollBehavior::Smooth);
                options.set_block(web_sys::ScrollLogicalPosition::Center);
                r.scroll_into_view_with_scroll_into_view_options(&options);
            }
        }

        fn render_all(&self) {
            self.sync_inputs();
            self.render_race();
            self.render_attrs();
            self.render_power();
            self.render_skills();
            self.render_secondary();
            self.refresh_techniques();
            self.render_arts();
            self.render_backgrounds();
            self.render_arsenal();
            self.render_armor();
            self.render_bags();
            self.recompute();
            self.apply_deriv_col();
            self.apply_sec_col();
        }

        /// `renderAntecedentes`: os Únicos numa linha cada, como uma Virtude;
        /// os Nomeados em grupos, cada um com o botão "+ Nome" e as
        /// instâncias (campo de nome, régua e remover), pela chave `id~uid`.
        ///
        /// O nome do Nomeado entra pelo `value` do campo, depois do HTML,
        /// e nunca como HTML.
        ///
        /// Falta em relação ao site atual: o clique no nome da linha não
        /// abre o cartão do traço (`openTraitModal`), aqui nem em nenhum
        /// outro traço da ficha.
        fn render_backgrounds(&self) {
            let Some(target) = self.el("antecedentes") else {
                return;
            };
            let names: Vec<(String, String)> = {
                let sheet = self.sheet.borrow();
                let mut h = String::from(
                    "<div class=\"ante-bloco\"><h3>Únicos <small>(um valor cada)</small></h3>",
                );
                for a in &self.lists.backgrounds_unique {
                    h.push_str(&trow(&a.name, &self.dots_html(&sheet, "ante", &a.id, 6)));
                }
                h.push_str("</div><div class=\"ante-bloco\"><h3>Nomeados <small>(quantos quiser, cada um com o seu nome e a sua régua)</small></h3>");
                let mut names = Vec::new();
                for a in &self.lists.backgrounds_named {
                    let _ = write!(
                        h,
                        "<div class=\"ante-grupo\"><div class=\"ante-cab\"><span class=\"ante-tit\">{name}</span><button class=\"btn ante-add\" data-ante-add=\"{id}\" type=\"button\">+ {name}</button></div>",
                        name = a.name,
                        id = a.id
                    );
                    let list = sheet
                        .get("anteNom")
                        .and_then(|g| g.get(&a.id))
                        .and_then(Value::as_array)
                        .cloned()
                        .unwrap_or_default();
                    if list.is_empty() {
                        h.push_str("<p class=\"muted ante-vazio\">Nenhum comprado.</p>");
                    }
                    for i in &list {
                        let uid = i.get("u").and_then(Value::as_str).unwrap_or_default();
                        let key = format!("{}~{uid}", a.id);
                        let input = format!(
                            "<input class=\"ante-nome\" data-ante-nome=\"{}\" value=\"\" placeholder=\"quem, o quê, onde\" maxlength=\"40\">",
                            escape(&key)
                        );
                        let rm = format!(
                            "<button class=\"ante-rm\" data-ante-rm=\"{}\" title=\"Remover\" aria-label=\"Remover\">\u{2715}</button>",
                            escape(&key)
                        );
                        h.push_str(&trow(
                            &input,
                            &(self.dots_html(&sheet, "anten", &key, 6) + &rm),
                        ));
                        let n = i.get("n").and_then(Value::as_str).unwrap_or_default();
                        names.push((key, n.to_owned()));
                    }
                    h.push_str("</div>");
                }
                h.push_str("</div>");
                target.set_inner_html(&h);
                names
            };
            if let Ok(inputs) = target.query_selector_all("[data-ante-nome]") {
                for (i, (_, n)) in (0..inputs.length()).zip(names.iter()) {
                    if let Some(inp) = inputs
                        .item(i)
                        .and_then(|x| x.dyn_into::<HtmlInputElement>().ok())
                    {
                        // pelo atributo, como o `value="..."` da fonte, mas como texto
                        let _ = inp.set_attribute("value", n);
                    }
                }
            }
        }

        /// `renderArtes`: as Artes em três colunas, cada uma com as bolinhas
        /// (teto pela Centelha) e os níveis alcançados impressos embaixo;
        /// depois os Efeitos.
        #[expect(
            clippy::format_collect,
            reason = "o HTML da ficha é montado com map e collect, como no script do site atual; a troca por fold não muda a saída e só alonga o código"
        )]
        fn render_arts(&self) {
            {
                let sheet = self.sheet.borrow();
                let arts = self.tables.arts();
                let card = |a: &centelha_data::Art| {
                    let lvl = art_level(&sheet, &a.id);
                    let lines = art_print_lines(a, lvl);
                    let print = if lines.is_empty() {
                        String::new()
                    } else {
                        let l: String = lines
                            .iter()
                            .map(|l| {
                                format!(
                                    "<div class=\"fxline hi\">{} \u{b7} <b>{}</b>: {}</div>",
                                    num(l.level),
                                    l.name,
                                    l.effect
                                )
                            })
                            .collect();
                        format!("<div class=\"arte-print\">{l}</div>")
                    };
                    format!(
                        "<div class=\"cam\"><div class=\"cam-head\"><span class=\"cam-nm arte-nm\" data-artepop=\"{}\">{}</span>{}</div>{print}</div>",
                        a.id,
                        a.name,
                        self.dots_html(&sheet, "arte2", &a.id, 6)
                    )
                };
                // `col3`: três fatias seguidas de ceil(n/3).
                let n = arts.len().div_ceil(3);
                let cut = |i: usize| (i * n).min(arts.len());
                let html: String = (0..3)
                    .map(|i| {
                        let col: String = arts[cut(i)..cut(i + 1)].iter().map(card).collect();
                        format!("<div>{col}</div>")
                    })
                    .collect();
                if let Some(e) = self.el("artes") {
                    e.set_inner_html(&html);
                }
            }
            self.relink_pop();
            self.render_effects();
        }

        /// O rótulo de um parâmetro (`rotPar`): Área e Volume abrem o cartão
        /// de formas.
        fn param_label(name: &str, form: Option<Form>) -> String {
            match form {
                Some(f) => format!(
                    "<span data-formas=\"{}\" tabindex=\"0\">{name}</span>",
                    f.id()
                ),
                None => name.to_owned(),
            }
        }

        /// `renderEfeitos`: o cabeçalho (o filtro, o "Expandir todos" e a
        /// conta) e os grupos.
        fn render_effects(&self) {
            let Some(bx) = self.el("efeitos-esp") else {
                return;
            };
            let header = {
                let sheet = self.sheet.borrow();
                let reach = effects_in_reach(&self.tables, &sheet).len();
                let bought = self
                    .tables
                    .effects()
                    .iter()
                    .filter(|e| js_truthy(sheet.get("efeito").and_then(|g| g.get(&e.id))))
                    .count();
                let count = if bought > 0 {
                    format!(
                        "{reach} ao alcance \u{b7} {bought} comprado{} \u{b7} {} XP",
                        if bought > 1 { "s" } else { "" },
                        num(spent_xp(&self.tables, &sheet).effects)
                    )
                } else {
                    format!("{reach} ao alcance \u{b7} nenhum comprado")
                };
                let tools = if reach > 0 {
                    format!(
                        "<label class=\"ef-so\"><input type=\"checkbox\" data-ef-so{} /> só os comprados</label><button type=\"button\" class=\"btn ef-all\" data-ef-all>{}</button>",
                        if *self.only_bought.borrow() {
                            " checked"
                        } else {
                            ""
                        },
                        if *self.all_open.borrow() {
                            "Recolher todos"
                        } else {
                            "Expandir todos"
                        }
                    )
                } else {
                    String::new()
                };
                format!(
                    "<div class=\"ef-esp-head\"><b>Efeitos Especiais</b>{tools}<span class=\"muted\">{count}</span></div>"
                )
            };
            bx.set_inner_html(&format!(
                "{header}<div class=\"ef-gs\">{}</div>",
                self.effects_body_html()
            ));
            self.relink_pop();
        }

        /// `corpoEfeitos`: a mensagem de lista vazia ou um grupo por Arte,
        /// cada um aberto ou recolhido, com os cartões.
        #[expect(
            clippy::format_collect,
            reason = "o HTML da ficha é montado com map e collect, como no script do site atual; a troca por fold não muda a saída e só alonga o código"
        )]
        fn effects_body_html(&self) -> String {
            let sheet = self.sheet.borrow();
            let only = *self.only_bought.borrow();
            let summaries = match effects_body(&self.tables, &sheet, only) {
                EffectsBody::Empty(msg) => {
                    return format!("<div class=\"ef-vazio muted\">{msg}</div>");
                }
                EffectsBody::Groups(g) => g,
            };
            let groups = effect_groups(&self.tables, &sheet, only);
            let all_open = *self.all_open.borrow();
            let open_map = self.group_open.borrow();
            let mut html = String::new();
            for (g, sum) in groups.iter().zip(summaries.iter()) {
                let open = open_map.get(&g.art.id).copied().unwrap_or(all_open);
                let cards: String = g
                    .effects
                    .iter()
                    .map(|e| {
                        let c = effect_card(&self.tables, &sheet, e, &g.art.id);
                        let also = if c.also_in.is_empty() {
                            String::new()
                        } else {
                            format!(
                                "<div class=\"ef-c-ar\">também em {}</div>",
                                c.also_in.join(" \u{b7} ")
                            )
                        };
                        let params: Vec<String> = c
                            .parameters
                            .iter()
                            .map(|p| {
                                let label = Self::param_label(&p.name, p.form);
                                match &p.value {
                                    Some(v) => format!("{label}: {v}"),
                                    None => label,
                                }
                            })
                            .collect();
                        format!(
                            "<div class=\"ef-card{on}\" data-efbuy=\"{id}\" data-efkey=\"{art}:{id}\">\n      <div class=\"ef-c-top\">\n        <input type=\"checkbox\" data-efeito=\"{id}\"{checked} aria-label=\"{name}\" />\n        <span class=\"ef-c-nm\" data-efpop=\"{id}\">{name}</span>\n        <span class=\"ef-i-nv\" title=\"exige a Arte no nível {lvl}\">{lvl}</span>\n        <span class=\"ef-c-xp\">{xp} XP</span>\n      </div>\n      {also}\n      <div class=\"ef-c-tx\">{text}</div>\n      <div class=\"ef-c-par muted\">{params}</div>\n    </div>",
                            on = if c.bought { " on" } else { "" },
                            id = c.id,
                            art = g.art.id,
                            checked = if c.bought { " checked" } else { "" },
                            name = c.name,
                            lvl = num(c.level),
                            xp = num(c.xp),
                            text = c.text,
                            params = params.join(" \u{b7} ")
                        )
                    })
                    .collect();
                let _ = write!(
                    html,
                    "<div class=\"ef-g\">\n        <button type=\"button\" class=\"ef-g-head\" data-eftog=\"{id}\" aria-expanded=\"{open}\">\n          <span class=\"chev\">{chev}</span><span class=\"ef-g-nm\">{name}</span>\n          <span class=\"ef-g-conta\">{count}</span>\n        </button>\n        <div class=\"ef-esp-list\" style=\"display:{display}\">{cards}</div>\n      </div>",
                    id = g.art.id,
                    chev = if open { "\u{25be}" } else { "\u{25b8}" },
                    name = sum.art_name,
                    count = sum.counter(),
                    display = if open { "grid" } else { "none" }
                );
            }
            html
        }

        /// `pintaGruposEfeito`: só os grupos e o texto do botão, sem trocar o
        /// cabeçalho (a caixinha do filtro mora nele).
        fn paint_effect_groups(&self) {
            let Ok(Some(gs)) = self.document.query_selector("#efeitos-esp .ef-gs") else {
                self.render_effects();
                return;
            };
            gs.set_inner_html(&self.effects_body_html());
            if let Ok(Some(b)) = self.document.query_selector("[data-ef-all]") {
                b.set_text_content(Some(if *self.all_open.borrow() {
                    "Recolher todos"
                } else {
                    "Expandir todos"
                }));
            }
            self.relink_pop();
        }

        /// O conteúdo do cartão (`conteudoArtePop` e `conteudoEfeitoPop`).
        #[expect(
            clippy::format_collect,
            reason = "o HTML da ficha é montado com map e collect, como no script do site atual; a troca por fold não muda a saída e só alonga o código"
        )]
        fn pop_html(&self, key: &str) -> Option<String> {
            let sheet = self.sheet.borrow();
            if let Some(id) = key.strip_prefix("arte:") {
                let a = self.tables.arts().iter().find(|a| a.id == id)?;
                let p = art_popup(&sheet, a);
                let lines: String = p
                    .lines
                    .iter()
                    .map(|l| {
                        format!(
                            "<div class=\"fxline{}\">{} \u{b7} <b>{}</b>: {}</div>",
                            if l.reached { " hi" } else { "" },
                            num(l.level),
                            l.name,
                            l.effect
                        )
                    })
                    .collect();
                return Some(format!(
                    "<span class=\"ficha-pop-tit\">{}<small>{}</small></span>{lines}",
                    p.title, p.level_label
                ));
            }
            let id = key.strip_prefix("efeito:")?;
            let e = self.tables.effects().iter().find(|e| e.id == id)?;
            let p = effect_popup(&self.tables, &sheet, e);
            let flavors: String = p
                .flavors
                .iter()
                .map(|f| {
                    format!(
                        "<div class=\"ef-pop-sab\"><b>{}:</b> {}</div>",
                        f.art, f.text
                    )
                })
                .collect();
            let params: String = p
                .parameters
                .iter()
                .map(|q| {
                    // o `${valorPar(...)}` da fonte: sem valor escreve "undefined"
                    format!(
                        "<div class=\"ef-pop-p\"><b>{}:</b> {}{}</div>",
                        Self::param_label(&q.name, q.form),
                        q.value.as_deref().unwrap_or("undefined"),
                        q.note
                            .as_deref()
                            .map_or_default(|n| format!("<small>{n}</small>"))
                    )
                })
                .collect();
            let notes = p
                .notes
                .map_or_default(|n| format!("<div class=\"ef-pop-nota muted\">{n}</div>"));
            Some(format!(
                "<span class=\"ficha-pop-tit\">{}<small>{}</small></span>\n      <div class=\"ef-pop-tx\">{}</div>{flavors}{params}{notes}",
                p.title, p.header, p.text
            ))
        }

        fn close_pop(&self) {
            if let Some(p) = self.pop.borrow_mut().take() {
                p.el.remove();
            }
        }

        fn cancel_pop_close(&self) {
            if let (Some(id), Some(w)) = (self.pop_timer.borrow_mut().take(), web_sys::window()) {
                w.clear_timeout_with_handle(id);
            }
        }

        /// `agendarPop`: fecha em 200 ms, se o cartão não está preso.
        fn schedule_pop_close(self: &Rc<Self>) {
            if self.pop.borrow().as_ref().is_some_and(|p| p.pinned) {
                return;
            }
            self.cancel_pop_close();
            let me = self.clone();
            let cb = Closure::once_into_js(move || {
                *me.pop_timer.borrow_mut() = None;
                me.close_pop();
            });
            if let Some(w) = web_sys::window() {
                *self.pop_timer.borrow_mut() = w
                    .set_timeout_with_callback_and_timeout_and_arguments_0(cb.unchecked_ref(), 200)
                    .ok();
            }
        }

        /// `posicionarPop`: embaixo da âncora, sem sair da tela.
        fn place_pop(&self, pop: &HtmlElement, anchor: &Element) {
            let Some(w) = web_sys::window() else {
                return;
            };
            let r = anchor.get_bounding_client_rect();
            let sx = w.scroll_x().unwrap_or(0.0);
            let sy = w.scroll_y().unwrap_or(0.0);
            let style = pop.style();
            let _ = style.set_property("left", "0px");
            let _ = style.set_property("top", &format!("{}px", num(sy + r.bottom() + 6.0)));
            let width = self
                .document
                .document_element()
                .map_or(0.0, |d| f64::from(d.client_width()));
            let max = sx + width - f64::from(pop.offset_width()) - 10.0;
            let left = (sx + r.left()).min(max).max(8.0);
            let _ = style.set_property("left", &format!("{}px", num(left)));
        }

        /// `abrirPop` pela âncora: o cabeçalho da Arte, ou o nome (ou o
        /// cartão) do Efeito, que ancora no cartão inteiro.
        fn open_pop_for(self: &Rc<Self>, el: &Element) {
            let ds = |k: &str| el.get_attribute(k).filter(|v| !v.is_empty());
            let (key, anchor_el, sel) =
                if let Some(id) = ds("data-efpop").or_else(|| ds("data-efbuy")) {
                    let card = el.closest(".ef-card").ok().flatten();
                    let sel = card
                        .as_ref()
                        .and_then(|c| c.get_attribute("data-efkey"))
                        .map_or_else(
                            || format!(".ef-card[data-efbuy=\"{id}\"]"),
                            |k| format!(".ef-card[data-efkey=\"{k}\"]"),
                        );
                    (
                        format!("efeito:{id}"),
                        card.unwrap_or_else(|| el.clone()),
                        sel,
                    )
                } else if let Some(id) = ds("data-artepop") {
                    (
                        format!("arte:{id}"),
                        el.clone(),
                        format!(".arte-nm[data-artepop=\"{id}\"]"),
                    )
                } else {
                    return;
                };
            if self.pop.borrow().as_ref().is_some_and(|p| p.key == key) {
                return;
            }
            self.close_pop();
            let Some(html) = self.pop_html(&key) else {
                return;
            };
            let Ok(div) = self.document.create_element("div") else {
                return;
            };
            let div: HtmlElement = div.unchecked_into();
            div.set_class_name(if key.starts_with("arte:") {
                "ficha-pop arte-pop"
            } else {
                "ficha-pop efeito-pop"
            });
            div.set_inner_html(&html);
            let me = self.clone();
            listen(&div, "mouseenter", move |_| me.cancel_pop_close());
            let me = self.clone();
            listen(&div, "mouseleave", move |_| me.schedule_pop_close());
            if let Some(body) = self.document.body() {
                let _ = body.append_child(&div);
            }
            self.place_pop(&div, &anchor_el);
            *self.pop.borrow_mut() = Some(Pop {
                el: div,
                key,
                anchor: sel,
                pinned: false,
            });
        }

        /// `religarPop`: depois de redesenhar, o cartão volta à âncora nova
        /// com o conteúdo de agora, ou fecha se ela sumiu.
        fn relink_pop(&self) {
            let Some((key, sel, el)) = self
                .pop
                .borrow()
                .as_ref()
                .map(|p| (p.key.clone(), p.anchor.clone(), p.el.clone()))
            else {
                return;
            };
            let Ok(Some(anchor)) = self.document.query_selector(&sel) else {
                self.close_pop();
                return;
            };
            if let Some(html) = self.pop_html(&key) {
                el.set_inner_html(&html);
            }
            self.place_pop(&el, &anchor);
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
        let cancel_html = cancel.map_or_default(|c| {
            format!(
                "<button type=\"button\" class=\"btn ui-dlg-cancelar\">{}</button>",
                escape(c)
            )
        });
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
        close_on_backdrop(&dlg);
        let _ = dlg.show_modal();
        // O foco no primeiro botão do pé (o Cancelar, quando há), como o
        // `montar` do site atual.
        if let Ok(Some(b)) = dlg.query_selector(".ui-dlg-ok, .ui-dlg-cancelar")
            && let Ok(b) = b.dyn_into::<HtmlElement>()
        {
            let _ = b.focus();
        }
    }

    /// `fecharNoFundo`: o clique no fundo fecha o diálogo, se o botão também
    /// desceu no fundo (arrastar uma seleção de dentro para fora não fecha).
    fn close_on_backdrop(dlg: &web_sys::HtmlDialogElement) {
        let down = Rc::new(RefCell::new(false));
        let d = dlg.clone();
        let flag = down.clone();
        listen(dlg, "pointerdown", move |ev| {
            *flag.borrow_mut() = ev.target().is_some_and(|t| {
                t.dyn_ref::<web_sys::Node>()
                    .is_some_and(|n| n.is_same_node(Some(&d)))
            });
        });
        let d = dlg.clone();
        listen(dlg, "click", move |ev| {
            let on_dialog = ev.target().is_some_and(|t| {
                t.dyn_ref::<web_sys::Node>()
                    .is_some_and(|n| n.is_same_node(Some(&d)))
            });
            if on_dialog && *down.borrow() {
                d.close();
            }
        });
    }

    /// O aviso do piso racial (`uiPainel`), uma vez, depois de desenhar.
    ///
    /// O valor de antes (`from`) vai escapado: é o texto original do
    /// Atributo na ficha (arquivo ou `#p=`), e um texto que não é número fica
    /// abaixo do piso e abre o aviso. Diferença de propósito: o site atual o
    /// escreve cru (`x.de`), e um texto com HTML vira elemento na página.
    #[expect(
        clippy::format_collect,
        reason = "o HTML da ficha é montado com map e collect, como no script do site atual; a troca por fold não muda a saída e só alonga o código"
    )]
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
                    escape(from),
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
        close_on_backdrop(&dlg);
        let _ = dlg.show_modal();
        if let Ok(Some(x)) = dlg.query_selector(".ui-dlg-x")
            && let Ok(x) = x.dyn_into::<HtmlElement>()
        {
            let _ = x.focus();
        }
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

    #[expect(
        clippy::too_many_lines,
        reason = "liga os ouvintes da ficha em sequência, como o script do site atual; quebrar só pela lint espalharia a ordem"
    )]
    pub(super) fn start() {
        let Some(window) = web_sys::window() else {
            return;
        };
        let Some(document) = window.document() else {
            return;
        };
        if document.get_element_by_id("ficha-regras").is_none() {
            return;
        }
        let Some((tables, lists)) = tables(&document) else {
            web_sys::console::error_1(&"Ficha: os catálogos não abriram.".into());
            return;
        };
        let ed = Rc::new(Editor {
            document: document.clone(),
            tables,
            lists,
            sheet: RefCell::new(Value::Null),
            mass_chosen: RefCell::new(false),
            spec_pop: RefCell::new(None),
            spec_for: RefCell::new(None),
            only_bought: RefCell::new(false),
            all_open: RefCell::new(true),
            group_open: RefCell::new(std::collections::HashMap::new()),
            pop: RefCell::new(None),
            pop_timer: RefCell::new(None),
            open_panels: RefCell::new(std::collections::HashSet::new()),
        });
        let raised = ed.open(load());
        ed.render_all();
        arsenal::bind(&ed);
        armor::bind(&ed);
        strength::bind(&ed);
        photo::bind(&ed);
        tabs::bind(&ed);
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
                        if field == "peso" {
                            e.render_strength();
                        }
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
                e.recompute();
            });
        }

        // As bolinhas (o clique e as setas) e o botão de rolar, delegados
        // como no site atual.
        {
            let e = ed.clone();
            listen(&document, "click", move |ev| {
                let Some(t) = ev.target().and_then(|t| t.dyn_into::<Element>().ok()) else {
                    return;
                };
                // O clique fora fecha o modal de especialidades (o de dentro
                // não chega aqui).
                if e.spec_for.borrow().is_some() {
                    e.close_spec(false);
                }
                let inside = |sel: &str| t.closest(sel).ok().flatten();
                // O cartão preso fecha no toque fora dele e fora das âncoras.
                if e.pop.borrow().as_ref().is_some_and(|p| p.pinned)
                    && inside(".arte-nm, [data-efpop], .ficha-pop").is_none()
                {
                    e.close_pop();
                }
                if let Ok(Some(dot)) = t.closest(".dots .dot") {
                    if dot.class_list().contains("cap") {
                        return;
                    }
                    let Some(span) = dot.parent_element() else {
                        return;
                    };
                    let kind_name = span.get_attribute("data-kind").unwrap_or_default();
                    let key = span.get_attribute("data-key").unwrap_or_default();
                    let d: f64 = dot
                        .get_attribute("data-d")
                        .and_then(|v| v.parse().ok())
                        .unwrap_or(0.0);
                    if let Some(kind) = kind_of(&kind_name) {
                        click_dot(&e.tables, &mut e.sheet.borrow_mut(), kind, &key, d);
                        e.changed(&kind_name, &key);
                    }
                    return;
                }
                if let Ok(Some(b)) = t.closest(".rollv") {
                    let roll = b.get_attribute("data-roll").unwrap_or_default();
                    if let Some(key) = roll.strip_prefix("attr:") {
                        e.roll(key);
                    } else if let Some((_, key)) = roll.split_once(':') {
                        e.roll_skill(key);
                    }
                    return;
                }
                // Antecedentes Nomeados: criar (o `uid` sorteado aqui, como a
                // fonte) e remover.
                if let Some(b) = inside("[data-ante-add]") {
                    let id = b.get_attribute("data-ante-add").unwrap_or_default();
                    add_named_background(&mut e.sheet.borrow_mut(), &id, &new_uid());
                    e.render_backgrounds();
                    e.recompute();
                    // o foco vai ao campo de nome recém-criado
                    if let Ok(list) = e
                        .document
                        .query_selector_all(&format!("[data-ante-nome^=\"{id}~\"]"))
                        && let Some(last) = list
                            .item(list.length().saturating_sub(1))
                            .and_then(|n| n.dyn_into::<HtmlElement>().ok())
                    {
                        let _ = last.focus();
                    }
                    return;
                }
                if let Some(b) = inside("[data-ante-rm]") {
                    let key = b.get_attribute("data-ante-rm").unwrap_or_default();
                    remove_named_background(&mut e.sheet.borrow_mut(), &key);
                    e.render_backgrounds();
                    e.recompute();
                    return;
                }
                // Os Efeitos: recolher um grupo, recolher todos, o filtro (que
                // responde no `change`), prender o cartão e comprar, nessa
                // ordem, como no site atual.
                if let Some(g) = inside("[data-eftog]") {
                    let id = g.get_attribute("data-eftog").unwrap_or_default();
                    let all = *e.all_open.borrow();
                    {
                        let mut m = e.group_open.borrow_mut();
                        let now = m.get(&id).copied().unwrap_or(all);
                        m.insert(id, !now);
                    }
                    e.paint_effect_groups();
                    return;
                }
                if inside("[data-ef-all]").is_some() {
                    let now = !*e.all_open.borrow();
                    *e.all_open.borrow_mut() = now;
                    // o botão é de todos: as escolhas grupo a grupo caem junto
                    e.group_open.borrow_mut().clear();
                    e.paint_effect_groups();
                    return;
                }
                if inside("[data-ef-so]").is_some() {
                    return;
                }
                if let Some(anc) = inside(".arte-nm, [data-efpop]") {
                    let ds = |k: &str| anc.get_attribute(k).filter(|v| !v.is_empty());
                    let key = ds("data-efpop")
                        .map(|id| format!("efeito:{id}"))
                        .or_else(|| ds("data-artepop").map(|id| format!("arte:{id}")))
                        .unwrap_or_default();
                    let same = e
                        .pop
                        .borrow()
                        .as_ref()
                        .is_some_and(|p| p.pinned && p.key == key);
                    if same {
                        e.close_pop();
                    } else {
                        e.open_pop_for(&anc);
                        if let Some(p) = e.pop.borrow_mut().as_mut() {
                            p.pinned = true;
                        }
                    }
                    return;
                }
                if let Some(card) = inside("[data-efeito], [data-efbuy]") {
                    let id = card
                        .get_attribute("data-efeito")
                        .or_else(|| card.get_attribute("data-efbuy"))
                        .unwrap_or_default();
                    toggle_effect(&mut e.sheet.borrow_mut(), &id);
                    e.render_effects();
                    e.recompute();
                    return;
                }
                if let Ok(Some(p)) = t.closest(".tpill[data-tech]") {
                    e.click_technique(&p.get_attribute("data-tech").unwrap_or_default());
                    return;
                }
                if let Ok(Some(h)) = t.closest("[data-camtog]") {
                    let open = h.get_attribute("aria-expanded").as_deref() != Some("true");
                    e.set_path_open(&h, open);
                    return;
                }
                if let Ok(Some(b)) = t.closest("[data-specbtn]") {
                    let v = b.get_attribute("data-specbtn").unwrap_or_default();
                    if let Some((scope, key)) = v.split_once(':')
                        && let Some(scope) = scope_of(scope)
                    {
                        e.open_spec(scope, key);
                    }
                }
            });
        }
        {
            let e = ed.clone();
            listen(&document, "keydown", move |ev| {
                let Some(t) = ev.target().and_then(|t| t.dyn_into::<Element>().ok()) else {
                    return;
                };
                let key_name = ev
                    .dyn_ref::<web_sys::KeyboardEvent>()
                    .map_or_default(web_sys::KeyboardEvent::key);
                if key_name == "Escape" {
                    e.close_pop();
                    if e.spec_for.borrow().is_some() {
                        e.close_spec(true);
                        return;
                    }
                }
                // A pílula e o cabeçalho da Proeza também pelo teclado
                // (melhoria: no site atual são só de mouse).
                if (key_name == "Enter" || key_name == " ")
                    && t.matches(".tpill[data-tech], [data-camtog]")
                        .unwrap_or(false)
                {
                    ev.prevent_default();
                    if let Some(h) = t.dyn_ref::<HtmlElement>() {
                        h.click();
                    }
                    return;
                }
                let Ok(Some(span)) = t.closest(".dots") else {
                    return;
                };
                let delta = match key_name.as_str() {
                    "ArrowRight" | "ArrowUp" => 1.0,
                    "ArrowLeft" | "ArrowDown" => -1.0,
                    _ => return,
                };
                let kind_name = span.get_attribute("data-kind").unwrap_or_default();
                let key = span.get_attribute("data-key").unwrap_or_default();
                let Some(kind) = kind_of(&kind_name) else {
                    return;
                };
                ev.prevent_default();
                step_trait(&e.tables, &mut e.sheet.borrow_mut(), kind, &key, delta);
                e.changed(&kind_name, &key);
            });
        }
        if let Some(b) = ed.el("deriv-toggle") {
            let e = ed.clone();
            listen(&b, "click", move |_| {
                {
                    let mut sheet = e.sheet.borrow_mut();
                    let collapsed = sheet.get("derivCol").is_some_and(|v| js_truthy(Some(v)));
                    if let Some(o) = sheet.as_object_mut() {
                        o.insert("derivCol".to_owned(), Value::Bool(!collapsed));
                    }
                }
                e.apply_deriv_col();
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
                e.render_attrs();
                e.render_power();
                e.render_race();
                e.recompute();
            });
        }

        // O nome da Secundária livre: só grava (redesenhar tiraria o foco).
        if let Some(sec) = ed.el("secondary") {
            let e = ed.clone();
            listen(&sec, "input", move |ev| {
                let Some(inp) = ev
                    .target()
                    .and_then(|t| t.dyn_into::<HtmlInputElement>().ok())
                else {
                    return;
                };
                let Some(key) = inp.get_attribute("data-livre") else {
                    return;
                };
                set_free_secondary_name(&mut e.sheet.borrow_mut(), &key, &inp.value());
                e.save();
            });
        }

        // O nome do Nomeado guarda a cada tecla, sem redesenhar (o foco
        // ficaria para trás); o XP não depende do nome.
        {
            let e = ed.clone();
            listen(&document, "input", move |ev| {
                let Some(inp) = ev
                    .target()
                    .and_then(|t| t.dyn_into::<HtmlInputElement>().ok())
                else {
                    return;
                };
                let Some(key) = inp.get_attribute("data-ante-nome") else {
                    return;
                };
                if named_instance(&e.sheet.borrow(), &key).is_none() {
                    return;
                }
                rename_named_background(&mut e.sheet.borrow_mut(), &key, &inp.value());
                e.save();
            });
        }

        // O cartão da Arte e do Efeito: abre no mouse (a âncora é estreita:
        // o cabeçalho da Arte, o nome do Efeito) e no foco (o cartão inteiro).
        for (event, sel, open) in [
            ("mouseover", ".arte-nm, [data-efpop]", true),
            ("mouseout", ".arte-nm, [data-efpop]", false),
            ("focusin", ".arte-nm, .ef-card", true),
            ("focusout", ".arte-nm, .ef-card", false),
        ] {
            let e = ed.clone();
            listen(&document, event, move |ev| {
                let Some(h) = ev
                    .target()
                    .and_then(|t| t.dyn_into::<Element>().ok())
                    .and_then(|t| t.closest(sel).ok().flatten())
                else {
                    return;
                };
                if open {
                    e.cancel_pop_close();
                    e.open_pop_for(&h);
                } else {
                    e.schedule_pop_close();
                }
            });
        }
        // O filtro "só os comprados" responde no `change` (a caixinha mora
        // num `<label>`).
        {
            let e = ed.clone();
            listen(&document, "change", move |ev| {
                let Some(inp) = ev
                    .target()
                    .and_then(|t| t.dyn_into::<HtmlInputElement>().ok())
                    .filter(|i| i.has_attribute("data-ef-so"))
                else {
                    return;
                };
                *e.only_bought.borrow_mut() = inp.checked();
                e.paint_effect_groups();
            });
        }

        // "Expandir todos" / "Recolher todos" das Proezas.
        if let Some(b) = ed.el("cam-all") {
            let e = ed.clone();
            let all_open = Rc::new(RefCell::new(false));
            let button = b.clone();
            listen(&b, "click", move |_| {
                let open = !*all_open.borrow();
                *all_open.borrow_mut() = open;
                if let Ok(heads) = e.document.query_selector_all("#tecnicas [data-camtog]") {
                    for i in 0..heads.length() {
                        if let Some(h) = heads.item(i).and_then(|n| n.dyn_into::<Element>().ok()) {
                            e.set_path_open(&h, open);
                        }
                    }
                }
                button.set_text_content(Some(if open {
                    "Recolher todos"
                } else {
                    "Expandir todos"
                }));
            });
        }

        // As seções recolhíveis (Habilidades, Secundárias e as de baixo).
        if let Ok(list) = document.query_selector_all("h2.barh-tog") {
            for i in 0..list.length() {
                let Some(h) = list.item(i).and_then(|n| n.dyn_into::<Element>().ok()) else {
                    continue;
                };
                let e = ed.clone();
                let sec = h.get_attribute("data-sec").unwrap_or_default();
                listen(&h, "click", move |_| {
                    {
                        let mut sheet = e.sheet.borrow_mut();
                        if let Some(o) = sheet.as_object_mut() {
                            let col = o
                                .entry("secCol")
                                .or_insert_with(|| Value::Object(serde_json::Map::default()));
                            if !col.is_object() {
                                *col = Value::Object(serde_json::Map::default());
                            }
                            if let Some(c) = col.as_object_mut() {
                                let now = c.get(&sec).is_some_and(|v| js_truthy(Some(v)));
                                c.insert(sec.clone(), Value::Bool(!now));
                            }
                        }
                    }
                    e.apply_sec_col();
                    e.save();
                });
            }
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
                    .map_or_else(|| "ficha".to_owned(), file_slug);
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
    pub(super) fn start() {}
}
