//! A fita do tempo na página (G016 e G017): os controles de declarar, os eventos da mesa, o botão do sistema de
//! tempo e a tabela da fita. A conta é toda do [`crate::fita`] (o relógio do motor); aqui só se lê a página e se
//! escreve o HTML.
//!
//! A fita tem o próprio estado, fora do desenho: o relógio não depende do tabuleiro, então sem WebGL2 ela segue
//! funcionando (declarar, os eventos, o Tick sem ordens de movimento e o sistema de tempo).

use std::cell::RefCell;

use js_sys::{Array, Reflect};
use wasm_bindgen::JsCast;
use wasm_bindgen::prelude::*;
use web_sys::{Document, Element, HtmlElement, HtmlInputElement, HtmlSelectElement, KeyboardEvent};

use centelha_grid::clock::Mode;

use super::{by_id, listen, with};
use crate::fita::{self as tape, Declaration, Fita, Movement, TableEvent, Weapon};
use crate::ids;

thread_local! {
    static FITA: RefCell<Option<FitaUi>> = const { RefCell::new(None) };
}

/// Mexe na fita. Nenhuma função chamada daqui chama `with_fita` de novo; o desenho (`with`) pode chamar esta.
pub(super) fn with_fita<R>(f: impl FnOnce(&mut FitaUi) -> R) -> Option<R> {
    FITA.with(|a| a.try_borrow_mut().ok()?.as_mut().map(f))
}

/// Os elementos da fita e o que a tela guarda dela.
pub(super) struct FitaUi {
    pub(super) fita: Fita,
    names: Vec<String>,
    weapons: Vec<Weapon>,
    /// A célula que entra na ordem do Tab: (peça, Tick).
    focus: (usize, u32),
    grid: Option<Element>,
    piece: Option<HtmlSelectElement>,
    action: Option<HtmlSelectElement>,
    flurry: Option<HtmlInputElement>,
    aim: Option<HtmlInputElement>,
    charge: Option<HtmlInputElement>,
    event: Option<HtmlSelectElement>,
    amount: Option<HtmlInputElement>,
    mode: Option<Element>,
    msg: Option<Element>,
    guard: Option<Element>,
    tick_el: Option<Element>,
    log_el: Option<Element>,
    /// O último aviso escrito (o motivo da recusa, ou o que o relógio aceitou).
    said: String,
}

/// As ações do bloco de dados (`armas`): o nome, a linha `[P, G, R]` ou a recusa, o teto da Rajada, a distância
/// e a recarga.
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

/// O número de um campo pelo navegador (`valueAsNumber`): o pacote não leva o parse de número do Rust.
fn number(i: Option<&HtmlInputElement>) -> Option<f64> {
    i.map(HtmlInputElement::value_as_number)
        .filter(|v| v.is_finite() && *v >= 0.0)
}

/// O evento escolhido na lista, com o número do campo: metros para mover e desviar, Ticks para o resto. A ordem
/// é a das opções da página (`grid_page.rs`).
fn table_event(index: i32, n: f64) -> Option<TableEvent> {
    let cm = (n * 100.0).round() as i32;
    let ticks = n.round() as u32;
    Some(match index {
        0 => TableEvent::OffBeatMove { cm },
        1 => TableEvent::AreaDodge { cm },
        2 => TableEvent::OffBeatOther { ticks },
        3 => TableEvent::Delay { ticks },
        4 => TableEvent::Dropped,
        5 => TableEvent::GiveUp,
        6 => TableEvent::NoTarget,
        7 => TableEvent::Fall { rest: ticks },
        _ => return None,
    })
}

impl FitaUi {
    fn new(doc: &Document, weapons: Vec<Weapon>, names: Vec<String>) -> Self {
        let select = |id: &str| by_id(doc, id).and_then(|e| e.dyn_into::<HtmlSelectElement>().ok());
        let input = |id: &str| by_id(doc, id).and_then(|e| e.dyn_into::<HtmlInputElement>().ok());
        let piece = select(ids::FITA_PIECE);
        if let Some(sel) = &piece {
            for (i, name) in names.iter().enumerate() {
                if let Ok(opt) = doc.create_element("option") {
                    let _ = opt.set_attribute("value", &i.to_string());
                    opt.set_text_content(Some(name));
                    let _ = sel.append_child(&opt);
                }
            }
        }
        Self {
            fita: Fita::new(Mode::Pgr, names.len()),
            names,
            weapons,
            focus: (0, 1),
            grid: by_id(doc, ids::FITA_GRID),
            piece,
            action: select(ids::FITA_ACTION),
            flurry: input(ids::FITA_FLURRY),
            aim: input(ids::FITA_AIM),
            charge: input(ids::FITA_CHARGE),
            event: select(ids::FITA_EVENT),
            amount: input(ids::FITA_AMOUNT),
            mode: by_id(doc, ids::FITA_MODE),
            msg: by_id(doc, ids::FITA_MSG),
            guard: by_id(doc, ids::FITA_GUARD),
            tick_el: by_id(doc, ids::TICK_N),
            log_el: by_id(doc, ids::LOG),
            said: String::new(),
        }
    }

    /// A peça escolhida no tabuleiro vira a peça da lista.
    pub(super) fn pick(&self, piece: usize) {
        if let Some(sel) = &self.piece {
            sel.set_value(&piece.to_string());
        }
    }

    fn chosen(&self) -> Option<usize> {
        self.piece
            .as_ref()
            .and_then(|s| usize::try_from(s.selected_index()).ok())
    }

    fn say(&mut self, text: String) {
        if let Some(el) = &self.msg {
            el.set_text_content(Some(&text));
        }
        self.said = text;
    }

    /// Reescreve a tabela com a janela de agora e o número do Tick na barra. Se o foco estava numa célula, ele
    /// volta para a mesma (ou para a do Tick de agora, se ela saiu da janela).
    pub(super) fn render(&mut self) {
        let now = self.fita.clock().tick();
        if let Some(el) = &self.tick_el {
            el.set_text_content(Some(&format!("Tick {now}")));
        }
        let Some(grid) = &self.grid else { return };
        let cols = self.fita.window();
        let (p, t) = self.focus;
        let inside = cols.iter().any(|c| c.tick == t);
        self.focus = (
            p.min(self.names.len().saturating_sub(1)),
            if inside { t } else { now },
        );
        let had_focus = web_sys::window()
            .and_then(|w| w.document())
            .and_then(|d| d.active_element())
            .is_some_and(|a| grid.contains(Some(&a)));
        grid.set_inner_html(&tape::html(&self.names, &cols, now, self.focus));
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

    /// O foco na célula guardada. O `focusin` que ele dispara roda dentro do `with_fita` e não alcança a tela: a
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
    fn key(&mut self, e: &KeyboardEvent) {
        let cols = self.fita.window();
        let (Some(first), Some(last)) = (cols.first().map(|c| c.tick), cols.last().map(|c| c.tick))
        else {
            return;
        };
        let rows = self.names.len();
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
    fn declare(&mut self) {
        let action = self
            .action
            .as_ref()
            .and_then(|s| usize::try_from(s.selected_index()).ok());
        let d = Declaration {
            flurry: number(self.flurry.as_ref()).map_or(1, |v| (v as u32).max(1)),
            aim: number(self.aim.as_ref()).map_or(0, |v| v as u32),
            charge: self.charge.as_ref().is_some_and(HtmlInputElement::checked),
        };
        let Some(p) = self.chosen() else {
            self.say("Escolha a peça e a ação.".into());
            return;
        };
        let name = self.names.get(p).cloned().unwrap_or_default();
        let tick = self.fita.clock().tick();
        // depois das armas vêm a Corrida e o Salto (a ordem das opções da página)
        let movement = action
            .and_then(|a| a.checked_sub(self.weapons.len()))
            .and_then(|k| [Movement::Run, Movement::Jump].get(k).copied());
        if let Some(m) = movement {
            let text = match self.fita.declare_movement(p, m) {
                Ok(()) => format!("{name} declarou a {} no Tick {tick}.", m.name()),
                Err(why) => format!("{name} não declarou a {}: {why}.", m.name()),
            };
            self.say(text);
            self.render();
            return;
        }
        let Some(w) = action.and_then(|a| self.weapons.get(a).cloned()) else {
            self.say("Escolha a peça e a ação.".into());
            return;
        };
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
        self.render();
    }

    /// Aplica o evento da mesa escolhido na peça escolhida, no Tick de agora.
    fn event(&mut self) {
        let e = self.event.as_ref().map(HtmlSelectElement::selected_index);
        let n = number(self.amount.as_ref()).unwrap_or(0.0);
        let (Some(p), Some(e)) = (self.chosen(), e.and_then(|i| table_event(i, n))) else {
            self.say("Escolha a peça e o evento.".into());
            return;
        };
        let name = self.names.get(p).cloned().unwrap_or_default();
        let tick = self.fita.clock().tick();
        let text = match self.fita.event(p, e) {
            Ok(()) => format!("{name}: o relógio aceitou {} no Tick {tick}.", e.name()),
            Err(why) => format!("{name}: o relógio recusou {}: {why}.", e.name()),
        };
        self.say(text);
        self.render();
    }

    /// Troca o sistema de tempo e recomeça o relógio no Tick 1, com todas as peças livres.
    fn toggle(&mut self) {
        let mode = match self.fita.clock().mode() {
            Mode::Pgr => Mode::Simplified,
            Mode::Simplified => Mode::Pgr,
        };
        self.fita = Fita::new(mode, self.names.len());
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
        self.render();
    }

    /// O Tick sem o tabuleiro (sem WebGL2): o relógio anda sem ordens de movimento.
    fn tick_alone(&mut self) {
        let none = std::collections::BTreeMap::new();
        let paces = std::collections::BTreeMap::new();
        self.fita.step(
            &none,
            &std::collections::BTreeMap::new(),
            centelha_grid::tick::Field::default(),
            &paces,
        );
        if let Some(el) = &self.log_el {
            el.set_text_content(Some(""));
        }
        self.render();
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
                            |x| format!("[\"{}\",{},\"{}\"]", x.letter(), x.guard, x.name()),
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

/// Liga a fita: monta o estado com as peças da cena, escreve a tabela e liga os botões e o teclado. Roda antes do
/// desenho, então a fita funciona também sem WebGL2.
pub(super) fn start(doc: &Document, weapons: Vec<Weapon>, names: Vec<String>) {
    let mut ui = FitaUi::new(doc, weapons, names);
    ui.render();
    FITA.with(|a| *a.borrow_mut() = Some(ui));
    let click = |id: &str, f: fn(&mut FitaUi)| {
        if let Some(b) = by_id(doc, id) {
            let t: &web_sys::EventTarget = b.as_ref();
            listen(t, "click", true, move |_: web_sys::Event| {
                // durante a animação do Tick, o relógio fica como está
                if with(|a| a.anim.is_some()) == Some(true) {
                    return;
                }
                with_fita(f);
            });
        }
    };
    click(ids::FITA_DECLARE, FitaUi::declare);
    click(ids::FITA_EVENT_GO, FitaUi::event);
    click(ids::FITA_MODE, FitaUi::toggle);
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
            with_fita(|f| f.show(&c));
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
            with_fita(|f| {
                if let (Some(p), Some(k)) = (p, k) {
                    f.focus = (p, k);
                }
                f.show(&c);
            });
        }
    });
    listen(t, "keydown", false, |e: KeyboardEvent| {
        with_fita(|f| f.key(&e));
    });
}

/// Sem WebGL2: o botão Tick anda só o relógio, e o aviso diz que a fita segue funcionando.
pub(super) fn without_board(doc: &Document, error: Option<&HtmlElement>) {
    if let Some(e) = error {
        let text = e.text_content().unwrap_or_default();
        e.set_text_content(Some(&format!(
            "{text} A fita do tempo, abaixo, funciona sem ele: o botão Tick anda o relógio sem ordens de movimento."
        )));
    }
    if let Some(b) = by_id(doc, ids::TICK) {
        let t: &web_sys::EventTarget = b.as_ref();
        listen(t, "click", true, |_: web_sys::Event| {
            with_fita(FitaUi::tick_alone);
        });
    }
}
