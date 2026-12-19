//! A fita do tempo na página (G016): os controles de declarar, o botão do sistema de tempo e a tabela da fita.
//! A conta é toda do [`crate::fita`] (o relógio do motor); aqui só se lê a página e se escreve o HTML.

use js_sys::{Array, Reflect};
use wasm_bindgen::JsCast;
use wasm_bindgen::prelude::*;
use web_sys::{Document, Element, HtmlElement, HtmlInputElement, HtmlSelectElement, KeyboardEvent};

use centelha_grid::clock::Mode;

use super::{App, by_id, listen, with};
use crate::fita::{self as tape, Declaration, Fita, Weapon};
use crate::ids;

/// Os elementos da fita e o que a tela guarda dela.
pub(super) struct FitaUi {
    pub(super) fita: Fita,
    weapons: Vec<Weapon>,
    /// A célula que entra na ordem do Tab: (peça, Tick).
    focus: (usize, u32),
    grid: Option<Element>,
    piece: Option<HtmlSelectElement>,
    action: Option<HtmlSelectElement>,
    flurry: Option<HtmlInputElement>,
    aim: Option<HtmlInputElement>,
    mode: Option<Element>,
    msg: Option<Element>,
    guard: Option<Element>,
    /// O último aviso escrito (o motivo da recusa, ou a ação aceita).
    pub(super) said: String,
}

/// As ações do bloco de dados (`armas`): o nome, a linha `[P, G, R]` ou a recusa, e o teto da Rajada.
pub(super) fn weapons(data: &JsValue) -> Vec<Weapon> {
    let Ok(list) = Reflect::get(data, &JsValue::from_str("armas")) else {
        return Vec::new();
    };
    if !Array::is_array(&list) {
        return Vec::new();
    }
    let get = |o: &JsValue, k: &str| Reflect::get(o, &JsValue::from_str(k)).ok();
    Array::from(&list)
        .iter()
        .map(|o| {
            let name = get(&o, "nome")
                .and_then(|v| v.as_string())
                .unwrap_or_default();
            let line = get(&o, "linha")
                .filter(Array::is_array)
                .map(|v| {
                    let a = Array::from(&v);
                    let n = |i: u32| a.get(i).as_f64().unwrap_or(0.0) as u32;
                    (n(0), n(1), n(2))
                })
                .ok_or_else(|| {
                    get(&o, "recusa")
                        .and_then(|v| v.as_string())
                        .unwrap_or_default()
                });
            let flurry_cap = get(&o, "teto").and_then(|v| v.as_f64()).unwrap_or(1.0) as u32;
            let flag = |k: &str| get(&o, k).and_then(|v| v.as_bool()).unwrap_or(false);
            Weapon {
                name,
                line,
                flurry_cap,
                ranged: flag("distancia"),
                reload: flag("recarga"),
            }
        })
        .collect()
}

impl FitaUi {
    pub(super) fn new(doc: &Document, weapons: Vec<Weapon>, names: &[String]) -> Self {
        let piece =
            by_id(doc, ids::FITA_PIECE).and_then(|e| e.dyn_into::<HtmlSelectElement>().ok());
        if let Some(sel) = &piece {
            for (i, name) in names.iter().enumerate() {
                if let Ok(opt) = doc.create_element("option") {
                    let _ = opt.set_attribute("value", &i.to_string());
                    opt.set_text_content(Some(name));
                    let _ = sel.append_child(&opt);
                }
            }
        }
        let input = |id: &str| by_id(doc, id).and_then(|e| e.dyn_into::<HtmlInputElement>().ok());
        Self {
            fita: Fita::new(Mode::Pgr, names.len()),
            weapons,
            focus: (0, 1),
            grid: by_id(doc, ids::FITA_GRID),
            piece,
            action: by_id(doc, ids::FITA_ACTION)
                .and_then(|e| e.dyn_into::<HtmlSelectElement>().ok()),
            flurry: input(ids::FITA_FLURRY),
            aim: input(ids::FITA_AIM),
            mode: by_id(doc, ids::FITA_MODE),
            msg: by_id(doc, ids::FITA_MSG),
            guard: by_id(doc, ids::FITA_GUARD),
            said: String::new(),
        }
    }

    /// A peça escolhida no tabuleiro vira a peça da lista.
    pub(super) fn pick(&self, piece: usize) {
        if let Some(sel) = &self.piece {
            sel.set_value(&piece.to_string());
        }
    }

    fn say(&mut self, text: String) {
        if let Some(el) = &self.msg {
            el.set_text_content(Some(&text));
        }
        self.said = text;
    }

    /// Reescreve a tabela com a janela de agora. Se o foco estava numa célula, ele volta para a mesma (ou para a
    /// do Tick de agora, se ela saiu da janela).
    pub(super) fn render(&mut self, names: &[String]) {
        let Some(grid) = &self.grid else { return };
        let cols = self.fita.window();
        let now = self.fita.clock().tick();
        let (p, t) = self.focus;
        let inside = cols.iter().any(|c| c.tick == t);
        self.focus = (
            p.min(names.len().saturating_sub(1)),
            if inside { t } else { now },
        );
        let had_focus = web_sys::window()
            .and_then(|w| w.document())
            .and_then(|d| d.active_element())
            .is_some_and(|a| grid.contains(Some(&a)));
        grid.set_inner_html(&tape::html(names, &cols, now, self.focus));
        if had_focus {
            self.focus_cell();
        }
    }

    fn cell(&self, (p, t): (usize, u32)) -> Option<HtmlElement> {
        self.grid
            .as_ref()?
            .query_selector(&format!("td[data-p=\"{p}\"][data-t=\"{t}\"]"))
            .ok()
            .flatten()?
            .dyn_into::<HtmlElement>()
            .ok()
    }

    /// O foco na célula guardada. O `focusin` que ele dispara roda dentro do `with` e não alcança a tela: a
    /// Defesa é escrita aqui mesmo.
    fn focus_cell(&self) {
        if let Some(c) = self.cell(self.focus) {
            let _ = c.focus();
            self.show(&c);
        }
    }

    /// A Defesa da célula sob o ponteiro ou em foco, no texto da própria célula (que sai do relógio).
    fn show(&self, cell: &Element) {
        if let Some(g) = &self.guard {
            g.set_text_content(cell.get_attribute("aria-label").as_deref());
        }
    }

    /// As setas, Home e End movem o foco pela tabela (a célula em foco é a única no Tab).
    fn key(&mut self, e: &KeyboardEvent, rows: usize) {
        let cols = self.fita.window();
        let (Some(first), Some(last)) = (cols.first().map(|c| c.tick), cols.last().map(|c| c.tick))
        else {
            return;
        };
        let (p, t) = self.focus;
        let next = match e.key().as_str() {
            "ArrowRight" => (p, (t + 1).min(last)),
            "ArrowLeft" => (p, t.saturating_sub(1).max(first)),
            "ArrowDown" => ((p + 1).min(rows.saturating_sub(1)), t),
            "ArrowUp" => (p.saturating_sub(1), t),
            "Home" => (p, first),
            "End" => (p, last),
            _ => return,
        };
        e.prevent_default();
        if let Some(old) = self.cell(self.focus) {
            let _ = old.set_attribute("tabindex", "-1");
        }
        self.focus = next;
        if let Some(c) = self.cell(next) {
            let _ = c.set_attribute("tabindex", "0");
        }
        self.focus_cell();
    }

    /// Declara a ação escolhida na peça escolhida, no Tick de agora.
    fn declare(&mut self, names: &[String]) {
        let piece = self
            .piece
            .as_ref()
            .and_then(|s| usize::try_from(s.selected_index()).ok());
        let action = self
            .action
            .as_ref()
            .and_then(|s| usize::try_from(s.selected_index()).ok());
        // os números pelo navegador (`valueAsNumber`, `parseInt`): o pacote não leva o parse de inteiro do Rust
        let num = |i: &Option<HtmlInputElement>, none: u32| {
            i.as_ref()
                .map(HtmlInputElement::value_as_number)
                .filter(|v| v.is_finite() && *v >= 0.0)
                .map(|v| v as u32)
                .unwrap_or(none)
        };
        let d = Declaration {
            flurry: num(&self.flurry, 1).max(1),
            aim: num(&self.aim, 0),
        };
        let (Some(p), Some(w)) = (piece, action.and_then(|a| self.weapons.get(a).cloned())) else {
            self.say("Escolha a peça e a ação.".into());
            return;
        };
        let name = names.get(p).cloned().unwrap_or_default();
        let tick = self.fita.clock().tick();
        let text = match self.fita.declare(p, &w, d) {
            Ok(t) => format!(
                "{name} declarou {} no Tick {tick}: Preparo {}, Golpe {}, Recuperação {}.",
                w.name,
                t.windup(),
                t.blows(),
                t.recovery()
            ),
            Err(why) => format!("{name} não declarou {}: {why}.", w.name),
        };
        self.say(text);
        self.render(names);
    }

    /// Troca o sistema de tempo e recomeça o relógio no Tick 1, com todas as peças livres.
    pub(super) fn toggle(&mut self, names: &[String]) {
        let mode = match self.fita.clock().mode() {
            Mode::Pgr => Mode::Simplified,
            Mode::Simplified => Mode::Pgr,
        };
        self.fita = Fita::new(mode, names.len());
        if let Some(b) = &self.mode {
            let on = if mode == Mode::Simplified {
                "true"
            } else {
                "false"
            };
            let _ = b.set_attribute("aria-pressed", on);
        }
        self.say(format!(
            "O relógio recomeçou no Tick 1, com o tempo {}.",
            tape::mode_name(mode)
        ));
        self.render(names);
    }

    /// O estado para a prova: o Tick, o sistema e, por peça e Tick da janela, a fase e a Defesa do relógio.
    pub(super) fn state(&self) -> String {
        let cols = self.fita.window();
        let cells: Vec<String> = cols
            .iter()
            .map(|c| {
                let row: Vec<String> = c
                    .cells
                    .iter()
                    .map(|x| {
                        x.map_or_else(
                            || "null".to_owned(),
                            |x| format!("[\"{}\",{}]", tape::phase_letter(x.phase), x.guard),
                        )
                    })
                    .collect();
                format!("{{\"tick\":{},\"celulas\":[{}]}}", c.tick, row.join(","))
            })
            .collect();
        format!(
            "{{\"tick\":{},\"modo\":\"{}\",\"colunas\":[{}],\"aviso\":{}}}",
            self.fita.clock().tick(),
            tape::mode_name(self.fita.clock().mode()),
            cells.join(","),
            json_str(&self.said)
        )
    }
}

fn json_str(s: &str) -> String {
    let mut o = String::from("\"");
    for ch in s.chars() {
        match ch {
            '"' => o.push_str("\\\""),
            '\\' => o.push_str("\\\\"),
            c if (c as u32) < 0x20 => o.push_str(&format!("\\u{:04x}", c as u32)),
            c => o.push(c),
        }
    }
    o.push('"');
    o
}

/// Liga os botões e a tabela da fita.
pub(super) fn wire(doc: &Document) {
    let click = |id: &str, f: fn(&mut App)| {
        if let Some(b) = by_id(doc, id) {
            let t: &web_sys::EventTarget = b.as_ref();
            listen(t, "click", true, move |_: web_sys::Event| {
                with(f);
            });
        }
    };
    click(ids::FITA_DECLARE, |a| {
        let names = a.names();
        a.fita.declare(&names);
    });
    click(ids::FITA_MODE, App::toggle_fita);
    let Some(grid) = by_id(doc, ids::FITA_GRID) else {
        return;
    };
    let t: &web_sys::EventTarget = grid.as_ref();
    let at = |e: &web_sys::Event| {
        e.target()
            .and_then(|t| t.dyn_into::<Element>().ok())
            .and_then(|el| el.closest("td[data-p]").ok().flatten())
    };
    listen(t, "mouseover", true, move |e: web_sys::Event| {
        if let Some(c) = at(&e) {
            with(|a| a.fita.show(&c));
        }
    });
    listen(t, "focusin", true, move |e: web_sys::Event| {
        if let Some(c) = at(&e) {
            let int = |k: &str| {
                c.get_attribute(k)
                    .map(|v| js_sys::Number::parse_int(&v, 10))
                    .filter(|v| v.is_finite() && *v >= 0.0)
            };
            let p = int("data-p").map(|v| v as usize);
            let k = int("data-t").map(|v| v as u32);
            with(|a| {
                if let (Some(p), Some(k)) = (p, k) {
                    a.fita.focus = (p, k);
                }
                a.fita.show(&c);
            });
        }
    });
    listen(t, "keydown", false, |e: KeyboardEvent| {
        with(|a| {
            let rows = a.scene.pieces.len();
            a.fita.key(&e, rows);
        });
    });
}
