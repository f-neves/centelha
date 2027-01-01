//! A ficha, fatia 8: as armaduras, a Absorção combinada e o painel de Combate.
//!
//! Port de `renderArmaduras`, `renderAbsorcao`, `refreshArm`, `renderCombate`,
//! `linhaPGR` e dos ouvintes de `#eq-armaduras` em `src/lib/ficha-engine.ts`.
//! Toda conta é do motor (`centelha_engine::sheet`: `add_armor`,
//! `rename_armor`, `toggle_armor_worn`, `remove_armor`, `armor_piece`,
//! `armor_blocks`, `armor_stats`, `penalty_text`, `absorption_panel`,
//! `combat_panel_from_catalog`, o ajuste de peça); aqui ficam o HTML, as frases de regra
//! do Combate (copiadas do site atual) e os eventos.
//!
//! O quadro da peça e o enquadramento da foto vêm do `photo.rs`, como no
//! arsenal. Faltas em relação ao site atual: o envio e a remoção do arquivo
//! da foto (fase 3) e os Conjuntos escondidos (`#eq-conj-bloco`).

// Código novo: o pedantic vale aqui, por cima do `allow` do `sheet_editor`.
#![deny(clippy::pedantic)]

use std::cell::OnceCell;
use std::fmt::Write as _;
use std::rc::Rc;

use centelha_engine::js::number_to_string as num;
use centelha_engine::sheet::{
    ARMOR_EDIT_FIELDS, Damage, FastProjectile, absorption_panel, add_armor, armor_blocks,
    armor_piece, armor_stats, combat_panel_from_catalog, edit_field_base, edit_piece_field,
    penalty_text, remove_armor, rename_armor, reorder, reset_piece, same_field, toggle_armor_worn,
};
use leptos::serde_json::Value;
use wasm_bindgen::JsCast;
use web_sys::{Document, Element, HtmlElement, HtmlInputElement, HtmlSelectElement};

use super::arsenal::{
    Choice, Order, bind_drag, bind_keyboard, by_attr, catalog_card, choose, field_html, js_text,
};
use super::{Editor, dialog, escape, js_truthy, listen, new_uid};

/// A armadura personalizada (`ID_ARMADURA_LIVRE`).
const CUSTOM: &str = "c";

/// O que o Combate e o catálogo de armaduras leem da página, uma vez só.
struct Data {
    /// O `armas-extras.json`, cru (as linhas "Com ..." do No tempo).
    extras: Value,
    /// Os ids das armaduras na ordem do arquivo (o catálogo de adicionar).
    armor_ids: Vec<String>,
}

thread_local! {
    static DATA: OnceCell<Option<Data>> = const { OnceCell::new() };
}

fn script_text(document: &Document, id: &str) -> Option<String> {
    document.get_element_by_id(id)?.text_content()
}

fn load(document: &Document) -> Option<Data> {
    let extras: Value =
        leptos::serde_json::from_str(&script_text(document, "ficha-armas-extras")?).ok()?;
    let armors: Value =
        leptos::serde_json::from_str(&script_text(document, "ficha-armaduras")?).ok()?;
    let armor_ids = armors.as_array().map_or_default(|a| {
        a.iter()
            .filter_map(|x| x.get("id").and_then(Value::as_str).map(str::to_owned))
            .collect()
    });
    Some(Data { extras, armor_ids })
}

fn with_data<R>(document: &Document, f: impl FnOnce(&Data) -> R) -> Option<R> {
    DATA.with(|c| c.get_or_init(|| load(document)).as_ref().map(f))
}

/// A ordem das armaduras.
const ARMOR_ORDER: Order = Order {
    attr: "data-arm-peca",
    sel: "[data-arm-peca]",
    apply: Editor::apply_armor_order,
};

/// `idDeArte` da armadura: o id do catálogo em `base`; a personalizada não
/// tem arte.
fn art_id(p: &Value) -> &str {
    match p.get("base").and_then(Value::as_str) {
        Some(CUSTOM) | None => "",
        Some(b) => b,
    }
}

/// O número como o `${v}` do navegador (`undefined` quando falta).
fn shown(v: f64) -> String {
    if v.is_nan() {
        "undefined".to_owned()
    } else {
        num(v)
    }
}

/// `statsBlocosArmadura`: a Absorção por categoria, o Nível de Perfuração e
/// a Penalidade. Só números: o motor lê o item como número.
fn armor_nums(a: &Value) -> String {
    let b = armor_blocks(a);
    format!(
        "<span class=\"eq-n\"><b>Imp</b>{}</span><span class=\"eq-n\"><b>Cor</b>{}</span><span class=\"eq-n\"><b>Perf</b>{}<i>N{}</i></span><span class=\"eq-n pen\"><b>Pen</b>{}</span>",
        shown(b.impact),
        shown(b.cut),
        shown(b.pierce),
        num(b.pierce_level),
        penalty_text(b.penalty)
    )
}

/// O nome que a peça mostra: o dela, ou o do item (`p.nome || base.nome`).
fn piece_title(p: &Value, item: Option<&Value>) -> String {
    p.get("nome")
        .filter(|n| js_truthy(Some(n)))
        .or_else(|| item.and_then(|i| i.get("nome")))
        .filter(|n| js_truthy(Some(n)))
        .map_or_default(js_text)
}

/// As armaduras da ficha (`S.equip.armaduras`).
fn pieces(sheet: &Value) -> Vec<Value> {
    sheet
        .get("equip")
        .and_then(|e| e.get("armaduras"))
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default()
}

impl Editor {
    /// `renderArmaduras`: um card por peça (a arte, o nome, os números,
    /// vestir, ajustar e excluir, e o painel de ajuste), o botão de
    /// adicionar e a Absorção combinada.
    pub(super) fn render_armor(&self) {
        let (Some(list_el), Some(add_el)) = (self.el("eq-armaduras"), self.el("eq-armaduras-add"))
        else {
            return;
        };
        let html = {
            let sheet = self.sheet.borrow();
            let cat = self.tables.sheet_tables().catalog();
            let open = self.open_panels.borrow();
            let ro = self.read_only;
            let mut cards = String::new();
            for p in pieces(&sheet) {
                let Some(item) = cat.piece_item(Some(&p)) else {
                    continue;
                };
                let origin = cat.piece_origin(Some(&p));
                let uid = p.get("uid").map_or_else(|| "undefined".to_owned(), js_text);
                let key = format!("arm:{uid}");
                let name = piece_title(&p, Some(&item));
                let worn = js_truthy(p.get("vestida"));
                let adjusted =
                    centelha_engine::sheet::differs_from_origin(cat, &p, &ARMOR_EDIT_FIELDS);
                let (u, n, k) = (escape(&uid), escape(&name), escape(&key));
                let own_name = p
                    .get("nome")
                    .filter(|x| js_truthy(Some(x)))
                    .map_or_default(js_text);
                let book_name = item.get("nome").map_or_default(js_text);
                let fields: String = ARMOR_EDIT_FIELDS
                    .iter()
                    .map(|f| field_html(&key, f, Some(&item), origin.as_ref(), ro))
                    .collect();
                // a ficha salva (`readOnly`): sem `ordenavel`, "Vestir" desligado, sem as ações e
                // sem o "restaurar"; o nome do painel desligado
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
                        "<div class=\"eq-acoes\"><button type=\"button\" class=\"eq-ed\" data-eqm-tog=\"{k}\" title=\"Ajustar nome, valores e imagem desta peça\" aria-expanded=\"{}\">✎ ajustar</button><button type=\"button\" class=\"eq-rm\" data-arm-rm=\"{u}\" title=\"Descartar esta peça\" aria-label=\"Excluir {n}\">Excluir</button></div>",
                        open.contains(&key)
                    )
                };
                let reset = if ro {
                    String::new()
                } else {
                    format!(
                        "<button type=\"button\" class=\"eqm-reset\" data-eqm-reset=\"{k}\">restaurar</button>"
                    )
                };
                let dis = if ro { " disabled" } else { "" };
                let _ = write!(
                    cards,
                    "<div class=\"eq-peca arm{}{}\" data-arm-peca=\"{u}\"{sortable}>{}<div class=\"eq-peca-corpo\"><div class=\"eq-peca-nome\">{n}</div><div class=\"eq-nums\" data-arm-nums=\"{u}\">{}</div><button type=\"button\" class=\"eq-vestir{}\" data-arm-vestir=\"{u}\"{dis}>{}</button>{actions}</div><div class=\"eq-mod\" data-eq-pan=\"{k}\"{}><label class=\"eqm-c eqm-nome\"><span>Nome</span><input type=\"text\" class=\"eq-nome-in\" data-arm-nome=\"{u}\" value=\"{}\" placeholder=\"{}\"{dis} aria-label=\"Nome desta peça\" /></label>{fields}{reset}{}{}</div></div>",
                    if worn { " vestida" } else { "" },
                    if adjusted { " ajustado" } else { "" },
                    super::photo::piece_slot(
                        &key,
                        &p,
                        "armadura",
                        &name,
                        art_id(&p),
                        open.contains(&key),
                        ro
                    ),
                    armor_nums(&item),
                    if worn { " on" } else { "" },
                    if worn { "✓ Vestida" } else { "Vestir" },
                    if open.contains(&key) { "" } else { " hidden" },
                    escape(&own_name),
                    escape(&book_name),
                    super::armorium::version_block(&key, &p, art_id(&p), ro),
                    super::photo::frame_block(&key, &p, ro),
                );
            }
            if cards.is_empty() {
                cards.push_str(if ro {
                    "<p class=\"muted eq-vazio\">Sem armaduras.</p>"
                } else {
                    "<p class=\"muted eq-vazio\">Nenhuma armadura ainda: escolha uma no catálogo.</p>"
                });
            }
            cards
        };
        list_el.set_inner_html(&html);
        add_el.set_inner_html(if self.read_only {
            ""
        } else {
            "<div class=\"eq-add\"><button type=\"button\" class=\"btn eq-add-btn\" data-arm-add>\u{ff0b} Adicionar item</button></div>"
        });
        self.render_absorption();
        self.frame_all();
    }

    /// `renderAbsorcao`: o que está vestido, junto (`absorption_panel`).
    fn render_absorption(&self) {
        let Some(box_el) = self.el("eq-absorcao") else {
            return;
        };
        let a = absorption_panel(&self.tables, &self.sheet.borrow());
        let row = |label: &str, value: &str, sub: &str, class: &str| {
            format!(
                "<div class=\"abs-t{}\"><span class=\"abs-l\">{label}{}</span><span class=\"abs-v\">{value}</span></div>",
                if class.is_empty() {
                    String::new()
                } else {
                    format!(" {class}")
                },
                if sub.is_empty() {
                    String::new()
                } else {
                    format!("<i>{sub}</i>")
                }
            )
        };
        let level = if a.pierce_level == 0.0 {
            String::new()
        } else {
            format!("Nível N{}", num(a.pierce_level))
        };
        box_el.set_inner_html(&format!(
            "<h4>Absorção combinada</h4>{}{}{}{}<p class=\"abs-nota muted\">{}</p>",
            row("Impacto", &num(a.impact), "", ""),
            row("Corte", &num(a.cut), "", ""),
            row("Perfuração", &num(a.pierce), &level, ""),
            row("Penalidade", &escape(&a.penalty), "", "pen"),
            // a "Absorção" da nota vira marca, como o auto-link do site atual
            self.root_refs("eq-absorcao").link(&a.note)
        ));
    }

    /// `refreshArm`: só os números da peça, a marca de ajustada e a
    /// Absorção, sem refazer o card (o foco fica no campo).
    fn refresh_armor(&self, uid: &str) {
        let Some(list) = self.el("eq-armaduras") else {
            return;
        };
        let (nums, adjusted) = {
            let sheet = self.sheet.borrow();
            let cat = self.tables.sheet_tables().catalog();
            let Some(p) = armor_piece(&sheet, uid) else {
                return;
            };
            let Some(item) = cat.piece_item(Some(p)) else {
                return;
            };
            (
                armor_nums(&item),
                centelha_engine::sheet::differs_from_origin(cat, p, &ARMOR_EDIT_FIELDS),
            )
        };
        if let Some(n) = by_attr(&list, "data-arm-nums", uid) {
            n.set_inner_html(&nums);
        }
        if let Some(card) = by_attr(&list, "data-arm-peca", uid) {
            let _ = card.class_list().toggle_with_force("ajustado", adjusted);
        }
        self.render_absorption();
    }

    /// A ordem nova das armaduras: redesenha e guarda (a ordem não muda
    /// conta nenhuma).
    pub(super) fn apply_armor_order(&self, uids: &[String]) {
        {
            let mut sheet = self.sheet.borrow_mut();
            let list = pieces(&sheet);
            if let Some(e) = sheet.get_mut("equip") {
                e["armaduras"] = Value::Array(reorder(&list, uids));
            }
        }
        self.render_armor();
        self.save();
    }

    /// O `aoEditar` do painel da armadura: grava o campo, marca a diferença
    /// do livro no campo e atualiza os números (sem redesenhar o card).
    fn edit_armor_field(&self, el: &Element, raw: &str) {
        let Some(key) = el.get_attribute("data-eqm") else {
            return;
        };
        let mut parts = key.splitn(3, ':');
        let (Some("arm"), Some(uid), Some(field)) = (parts.next(), parts.next(), parts.next())
        else {
            return;
        };
        let uid = uid.to_owned();
        edit_piece_field(&self.tables, &mut self.sheet.borrow_mut(), &key, raw);
        if let Some(f) = ARMOR_EDIT_FIELDS.iter().find(|f| f.key == field) {
            let dif = {
                let sheet = self.sheet.borrow();
                let cat = self.tables.sheet_tables().catalog();
                armor_piece(&sheet, &uid).is_some_and(|p| {
                    cat.piece_origin(Some(p)).is_some_and(|o| {
                        let item = cat.piece_item(Some(p));
                        !same_field(
                            edit_field_base(item.as_ref(), f).as_ref(),
                            edit_field_base(Some(&o), f).as_ref(),
                        )
                    })
                })
            };
            if let Ok(Some(label)) = el.closest(".eqm-c") {
                let _ = label.class_list().toggle_with_force("dif", dif);
            }
        }
        self.refresh_armor(&uid);
        self.recompute();
    }

    /// `renderCombate`: o conjunto em uso, o Ataque, os Modos, No tempo, a
    /// Defesa por Bloqueio, o projétil rápido, as notas da arma e a armadura
    /// vestida. Os números e os nomes vêm do `combat_panel_from_catalog`.
    pub(super) fn render_combat(&self) {
        let Some(box_el) = self.el("combate") else {
            return;
        };
        let Some(html) = with_data(&self.document, |d| {
            let c = combat_panel_from_catalog(self.tables.sheet_tables(), &d.extras, &self.lit());
            combat_html(&c)
        }) else {
            return;
        };
        box_el.set_inner_html(&html);
    }
}

/// O dano do Ataque no painel de Combate. A arma sem dano também não raspa
/// (resposta 185).
fn damage_html(damage: &Damage) -> String {
    match damage {
        Damage::None => "<b>não causa dano nem raspão</b>".to_owned(),
        Damage::Lines(lines) => {
            let text = lines
                .iter()
                .map(centelha_engine::sheet::DamageLine::text)
                .collect::<Vec<_>>()
                .join(" · ");
            format!("dano <b>{}</b>", escape(&text))
        }
    }
}

/// As outras linhas da arma no tempo: o outro uso dela e as dos itens extras.
fn other_lines_html(
    h: &mut String,
    t: &centelha_engine::sheet::CombatTiming,
    attack: Option<&centelha_engine::sheet::OtherUseAttack>,
) {
    if let Some(o) = &t.other_use {
        let _ = write!(
            h,
            "<div class=\"cmb\"><b>{}</b>{}: Preparo <b>{}</b> · Golpe <b>{}</b> · Recuperação <b>{}</b>{} <span class=\"muted\">(a mesma arma, na mesma Velocidade)</span></div>",
            if o.thrown { "Arremessada" } else { "Na mão" },
            o.effective
                .map_or(String::new(), |m| format!(" (Efetiva {} m)", num(m))),
            num(o.windup),
            num(o.blows),
            num(o.recovery),
            attack.map_or(String::new(), |a| {
                let damage = if a.damage.is_empty() {
                    "não causa dano".to_owned()
                } else {
                    format!("dano <b>{}</b>", escape(&a.damage))
                };
                format!(" · rola <b>{}</b> · {damage}", escape(&a.roll))
            })
        );
    }
    for e in &t.extras {
        let _ = write!(
            h,
            "<div class=\"cmb\"><b>Com {}</b> (Velocidade {}): Preparo <b>{}</b> · Golpe <b>{}</b> · Recuperação <b>{}</b> <span class=\"muted\">(item extra: o jogador escolhe a linha que vale, com ou sem ele)</span></div>",
            escape(&e.name),
            num(e.cycle),
            num(e.windup),
            num(e.blows),
            num(e.recovery)
        );
    }
}

/// O HTML do painel de Combate. Todo nome e toda nota vêm escapados (o site
/// atual os interpola crus).
fn combat_html(c: &centelha_engine::sheet::CombatPanel) -> String {
    let mut h = String::new();
    let _ = write!(
        h,
        "<div class=\"cmb\"><b>Conjunto em uso</b>: {}</div>",
        escape(&c.set_name)
    );
    let damage = damage_html(&c.attack.damage);
    let _ = write!(
        h,
        "<div class=\"cmb\"><b>Ataque</b>: {}, {}<b>{}</b> · {damage} · Velocidade {}</div>",
        escape(&c.weapon_name),
        if c.rolls_dice { "rola " } else { "" },
        escape(&c.attack.pool()),
        shown(c.speed)
    );
    if let Some(modes) = &c.modes {
        // Diferença de propósito: um modo que o catálogo não conhece (`mode:
        // None`) sai da linha; o site atual escreve "undefined".
        let text = modes
            .iter()
            .filter(|m| m.mode.is_some())
            .map(centelha_engine::sheet::ModeLine::text)
            .collect::<Vec<_>>()
            .join(" · ");
        let _ = write!(
            h,
            "<div class=\"cmb\"><b>Modos</b>: {}{}</div>",
            escape(&text),
            if c.has_secondary {
                " <span class=\"muted\">(* secundário: −2 acerto e −1d6 de dano)</span>"
            } else {
                ""
            }
        );
    }
    if let Some(t) = &c.timing {
        let _ = write!(
            h,
            "<div class=\"cmb\"><b>No tempo</b>: Preparo <b>{}</b> · Golpe <b>{}</b> · Recuperação <b>{}</b> <span class=\"muted\">(os {} Ticks da Velocidade, repartidos)</span></div><div class=\"cmb muted\">Atacar abre a guarda: −2 no Preparo, −4 no Tick do Golpe, −2 por golpe dado na Recuperação.{} Numa mesa que não usa as três fases, tudo isso vale igual: só o Preparo some.</div>",
            num(t.windup),
            num(t.blows),
            num(t.recovery),
            num(t.cycle),
            if t.flurry_cap > 1.0 {
                format!(
                    " Dá para golpear até <b>{}</b> vezes numa ação só, a −1d6 acumulativo e +2 Ticks por golpe extra.",
                    num(t.flurry_cap)
                )
            } else {
                String::new()
            }
        );
        other_lines_html(&mut h, t, c.other_use.as_ref());
    }
    if let Some(b) = c.block {
        let _ = write!(
            h,
            "<div class=\"cmb\"><b>Defesa por Bloqueio</b>: <b>{}</b> <span class=\"muted\">(inclui a Defesa das armas do conjunto)</span></div>",
            num(b)
        );
    }
    h.push_str(match c.fast_projectile {
        FastProjectile::NoShield => {
            "<div class=\"cmb muted\">Projétil rápido (flecha, virote, bala de funda): sem escudo hábil, só Esquiva.</div>"
        }
        FastProjectile::ShieldBlocks => {
            "<div class=\"cmb muted\">Projétil rápido: você tem escudo hábil, dá para Bloquear se estiver apto (consciente, braço livre, espaço para manobrar).</div>"
        }
        FastProjectile::ShieldTooSmall => {
            "<div class=\"cmb muted\">Projétil rápido: escudo pequeno demais, não bloqueia projétil rápido, só Esquiva.</div>"
        }
    });
    if let Some(n) = &c.weapon_notes {
        let _ = write!(h, "<div class=\"cmb muted\">{}</div>", escape(n));
    }
    if !c.armor_names.is_empty() {
        let _ = write!(
            h,
            "<div class=\"cmb muted\">Armadura: {}.</div>",
            escape(&c.armor_names.join(" + "))
        );
    }
    h
}

/// O catálogo de adicionar armadura: a personalizada primeiro, sem grupo;
/// depois as do catálogo (menos a `nenhuma`), com os números.
fn open_catalog(ed: &Rc<Editor>) {
    let cat = ed.tables.sheet_tables().catalog();
    let mut options = vec![Choice {
        value: CUSTOM.into(),
        label: "Armadura personalizada".into(),
        note: "nome e números seus".into(),
        group: None,
        search: String::new(),
        html: catalog_card(
            "",
            "Armadura personalizada",
            "armadura",
            "",
            "Peça fora do catálogo: você dá o nome e ajusta os números.",
            None,
        ),
    }];
    let ids = with_data(&ed.document, |d| d.armor_ids.clone()).unwrap_or_default();
    for id in ids.iter().filter(|id| id.as_str() != "nenhuma") {
        let Some(a) = cat.armor(id) else {
            continue;
        };
        let name = a.get("nome").map_or_default(js_text);
        let notes = a
            .get("notas")
            .filter(|x| js_truthy(Some(x)))
            .map_or_default(js_text);
        options.push(Choice {
            value: id.clone(),
            label: name.clone(),
            note: armor_stats(a),
            group: Some("Armaduras"),
            search: notes.clone(),
            html: catalog_card(
                id,
                &name,
                "armadura",
                &format!("<div class=\"eq-nums\">{}</div>", armor_nums(a)),
                &notes,
                None,
            ),
        });
    }
    let e = ed.clone();
    choose(
        &ed.document,
        "Adicionar item",
        &options,
        "Procurar armadura…",
        "eq-catalogo",
        move |choice| {
            let uid = new_uid();
            add_armor(&mut e.sheet.borrow_mut(), &choice, &uid);
            // a peça personalizada já nasce com o ajuste aberto: ela vem zerada
            if choice == CUSTOM {
                e.open_panels.borrow_mut().insert(format!("arm:{uid}"));
            }
            e.render_armor();
            e.recompute();
        },
    );
}

/// O clique dentro das armaduras: adicionar, vestir, excluir (com a
/// confirmação da página), abrir o ajuste e restaurar.
fn on_click(e: &Rc<Editor>, t: &Element) {
    let inside = |sel: &str| {
        t.closest(sel).ok().flatten().filter(|x| {
            x.closest("#eq-armaduras, #eq-armaduras-add")
                .ok()
                .flatten()
                .is_some()
        })
    };
    // o "abrir o ajuste" vale também na ficha salva (`ligarAjustes`); o resto do clique, não
    if e.read_only && inside("[data-eqm-tog]").is_none() {
        return;
    }
    if inside("[data-arm-add]").is_some() {
        open_catalog(e);
        return;
    }
    if let Some(b) = inside("[data-arm-vestir]") {
        let uid = b.get_attribute("data-arm-vestir").unwrap_or_default();
        if armor_piece(&e.sheet.borrow(), &uid).is_none() {
            return;
        }
        toggle_armor_worn(&mut e.sheet.borrow_mut(), &uid);
        e.render_armor();
        e.recompute();
        return;
    }
    if let Some(b) = inside("[data-arm-rm]") {
        let uid = b.get_attribute("data-arm-rm").unwrap_or_default();
        let name = {
            let sheet = e.sheet.borrow();
            let Some(p) = armor_piece(&sheet, &uid) else {
                return;
            };
            let item = e.tables.sheet_tables().catalog().piece_item(Some(p));
            let n = piece_title(p, item.as_ref());
            if n.is_empty() {
                "esta armadura".to_owned()
            } else {
                n
            }
        };
        let e2 = e.clone();
        dialog(
            &e.document,
            "Descartar peça",
            &format!("Descartar {name}?"),
            "Descartar",
            Some("Cancelar"),
            true,
            move || {
                remove_armor(&mut e2.sheet.borrow_mut(), &uid);
                e2.render_armor();
                e2.recompute();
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
            .el("eq-armaduras")
            .and_then(|c| by_attr(&c, "data-eq-pan", &key))
            .and_then(|p| p.dyn_into::<HtmlElement>().ok())
        {
            pan.set_hidden(!open);
        }
        let _ = b.set_attribute("aria-expanded", if open { "true" } else { "false" });
        if let Some(c) = e.el("eq-armaduras") {
            super::photo::toggle_frame_mode(&c, &key, open && !e.read_only);
        }
        return;
    }
    if let Some(b) = inside("[data-eqm-reset]") {
        let key = b.get_attribute("data-eqm-reset").unwrap_or_default();
        reset_piece(&e.tables, &mut e.sheet.borrow_mut(), &key);
        // `populateEquip`: o arsenal e as armaduras
        e.render_arsenal();
        e.render_armor();
        e.recompute();
    }
}

/// O que se digita dentro das armaduras: o nome (como texto, sem redesenhar)
/// e os campos do ajuste.
fn on_input(e: &Rc<Editor>, inp: &HtmlInputElement) {
    if let Some(uid) = inp.get_attribute("data-arm-nome") {
        if armor_piece(&e.sheet.borrow(), &uid).is_none() {
            return;
        }
        rename_armor(&mut e.sheet.borrow_mut(), &uid, &inp.value());
        let name = {
            let sheet = e.sheet.borrow();
            armor_piece(&sheet, &uid).map(|p| {
                let item = e.tables.sheet_tables().catalog().piece_item(Some(p));
                piece_title(p, item.as_ref())
            })
        };
        // o nome na face do card, como texto: sem redesenhar, senão o campo
        // perderia o foco a cada tecla
        if let (Some(name), Ok(Some(card))) = (name, inp.closest(".eq-peca"))
            && let Ok(Some(title)) = card.query_selector(".eq-peca-nome")
        {
            title.set_text_content(Some(&name));
        }
        e.save();
        return;
    }
    if inp.has_attribute("data-eqm") {
        e.edit_armor_field(inp, &inp.value());
    }
}

/// Os ouvintes das armaduras e a ordem pelo teclado e pelo arrasto.
pub(super) fn bind(ed: &Rc<Editor>) {
    let document = ed.document.clone();
    {
        let e = ed.clone();
        listen(&document, "click", move |ev| {
            if let Some(t) = ev.target().and_then(|t| t.dyn_into::<Element>().ok()) {
                on_click(&e, &t);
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
            if !e.read_only && inp.closest("#eq-armaduras").ok().flatten().is_some() {
                on_input(&e, &inp);
            }
        });
    }
    {
        let e = ed.clone();
        listen(&document, "change", move |ev| {
            let Some(t) = ev.target().and_then(|t| t.dyn_into::<Element>().ok()) else {
                return;
            };
            if e.read_only || t.closest("#eq-armaduras").ok().flatten().is_none() {
                return;
            }
            if let Some(sel) = t.dyn_ref::<HtmlSelectElement>()
                && t.has_attribute("data-eqm")
            {
                e.edit_armor_field(&t, &sel.value());
            }
        });
    }
    if let Some(cont) = ed.el("eq-armaduras") {
        bind_keyboard(ed, &cont, ARMOR_ORDER);
        bind_drag(ed, &cont, ARMOR_ORDER);
    }
}
