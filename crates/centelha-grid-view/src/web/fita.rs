//! A fita do tempo na página (G016, G017 e G019): os controles de declarar, os eventos da mesa, a entrada na luta
//! pela Iniciativa, o botão do sistema de tempo, a tabela da fita e a ordem de declaração. A conta é toda do [`crate::fita`] (o relógio do motor); aqui só se lê a página e se
//! escreve o HTML.
//!
//! A fita tem o próprio estado, fora do desenho: o relógio não depende do tabuleiro, então sem WebGL2 ela segue
//! funcionando (declarar, os eventos, o Tick sem ordens de movimento e o sistema de tempo).

use std::cell::RefCell;

use js_sys::{Array, Reflect};
use wasm_bindgen::JsCast;
use wasm_bindgen::prelude::*;
use web_sys::{
    Document, Element, FocusOptions, HtmlElement, HtmlInputElement, HtmlSelectElement,
    KeyboardEvent,
};

use centelha_grid::clock::{ById, DeclareKey, Mode};

use super::{by_id, listen, stay_still, with};
use crate::fita::{self as tape, Declaration, Fita, Movement, TableEvent, Weapon};
use crate::ids;
use crate::json;

thread_local! {
    static FITA: RefCell<Option<FitaUi>> = const { RefCell::new(None) };
}

/// Mexe na fita. Nenhuma função chamada daqui chama `with_fita` de novo; o desenho (`with`) pode chamar esta.
pub(super) fn with_fita<R>(f: impl FnOnce(&mut FitaUi) -> R) -> Option<R> {
    FITA.with(|a| a.try_borrow_mut().ok()?.as_mut().map(f))
}

/// A célula da linha `p` no Tick `t`.
fn cell_of(grid: &Element, (p, t): (usize, u32)) -> Option<HtmlElement> {
    grid.query_selector(&format!("td[data-p=\"{p}\"][data-t=\"{t}\"]"))
        .ok()
        .flatten()?
        .dyn_into::<HtmlElement>()
        .ok()
}

/// Refaz a fita de uma tela do combate, com a célula que `html` põe no Tab. Se o foco estava numa célula, ele volta para a
/// mesma (ou para a do Tick de agora, se ela saiu da janela), e a página não anda.
#[cfg(any(feature = "mestre", feature = "jogador"))]
pub(super) fn redraw(
    grid: &Element,
    rows: usize,
    cols: &[tape::Column],
    now: u32,
    html: impl FnOnce((usize, u32)) -> String,
) {
    let held = web_sys::window()
        .and_then(|w| w.document())
        .and_then(|d| d.active_element())
        .filter(|a| grid.contains(Some(a)))
        .and_then(|a| {
            let int = |k: &str| a.get_attribute(k)?.parse::<u32>().ok();
            Some((int("data-p")? as usize, int("data-t")?))
        });
    let at = held.map_or((0, now), |(p, t)| {
        let inside = cols.iter().any(|c| c.tick == t);
        (p.min(rows.saturating_sub(1)), if inside { t } else { now })
    });
    grid.set_inner_html(&html(at));
    if held.is_some()
        && let Some(c) = cell_of(grid, at)
    {
        let _ = c.focus_with_options(&stay_still());
    }
}

/// O que se digita na entrada de teste para uma peça: a Iniciativa (vazia, a peça já está na luta) e as chaves da
/// ordem de declaração. Os atributos começam pelos do bestiário, quando a peça tem criatura.
#[derive(Debug, Clone, Copy, Default)]
struct PieceKey {
    initiative: Option<i32>,
    wits: i32,
    alertness: i32,
    dexterity: i32,
    roll: u8,
}

impl PieceKey {
    fn declare_key(self) -> DeclareKey {
        DeclareKey {
            initiative: self.initiative.unwrap_or(0),
            wits: self.wits,
            alertness: self.alertness,
            dexterity: self.dexterity,
            roll: self.roll,
        }
    }
}

/// Os campos da entrada de teste, na ordem: Iniciativa, Raciocínio, Prontidão, Destreza e o 1d6.
struct KeyInputs([Option<HtmlInputElement>; 5]);

/// Os elementos da fita e o que a tela guarda dela.
pub(super) struct FitaUi {
    pub(super) fita: Fita,
    names: Vec<String>,
    keys: Vec<PieceKey>,
    key_inputs: KeyInputs,
    base: Option<HtmlInputElement>,
    order: Option<Element>,
    /// A entrada em vigor (o Tick base e as Iniciativas), que o botão do tempo mantém ao recomeçar.
    entry: Option<(u32, Vec<(usize, i32)>)>,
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
                effective: get(&o, "efetiva")
                    .and_then(|v| v.as_f64())
                    .map(|v| v as i32),
            }
        })
        .collect()
}

/// O Raciocínio, a Prontidão e a Destreza de uma ilustração do bloco de dados (`chave`), quando a criatura do
/// bestiário os tem.
pub(super) fn art_key(o: &JsValue) -> Option<[i32; 3]> {
    let k = Reflect::get(o, &JsValue::from_str("chave")).ok()?;
    let a = Array::from(&k);
    if !Array::is_array(&k) || a.length() != 3 {
        return None;
    }
    let n = |i: u32| a.get(i).as_f64().map(|v| v as i32);
    Some([n(0)?, n(1)?, n(2)?])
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
    fn new(
        doc: &Document,
        weapons: Vec<Weapon>,
        names: Vec<String>,
        art_keys: &[Option<[i32; 3]>],
    ) -> Self {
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
        let keys = (0..names.len())
            .map(|i| {
                let [wits, alertness, dexterity] =
                    art_keys.get(i).copied().flatten().unwrap_or_default();
                PieceKey {
                    wits,
                    alertness,
                    dexterity,
                    ..PieceKey::default()
                }
            })
            .collect();
        let ui = Self {
            fita: Fita::new(Mode::Pgr, names.len()),
            names,
            keys,
            key_inputs: KeyInputs([
                input(ids::FITA_INIT),
                input(ids::FITA_WITS),
                input(ids::FITA_ALERT),
                input(ids::FITA_DEX),
                input(ids::FITA_ROLL),
            ]),
            base: input(ids::FITA_BASE),
            order: by_id(doc, ids::FITA_ORDER),
            entry: None,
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
        };
        ui.load_key();
        ui
    }

    /// A peça escolhida no tabuleiro vira a peça da lista.
    pub(super) fn pick(&self, piece: usize) {
        if let Some(sel) = &self.piece {
            sel.set_value(&piece.to_string());
        }
        self.load_key();
    }

    /// Os campos da entrada de teste mostram o que está guardado para a peça escolhida.
    fn load_key(&self) {
        let Some(k) = self.chosen().and_then(|p| self.keys.get(p)) else {
            return;
        };
        let values = [
            k.initiative.map(|i| i.to_string()).unwrap_or_default(),
            k.wits.to_string(),
            k.alertness.to_string(),
            k.dexterity.to_string(),
            k.roll.to_string(),
        ];
        for (el, v) in self.key_inputs.0.iter().zip(values) {
            if let Some(el) = el {
                el.set_value(&v);
            }
        }
    }

    /// Guarda o que se digitou na entrada de teste para a peça escolhida, e a ordem de declaração muda junto.
    fn store_key(&mut self) {
        let [init, wits, alert, dex, roll] = &self.key_inputs.0;
        let int = |i: &Option<HtmlInputElement>| number(i.as_ref()).map(|v| v.round() as i32);
        let key = PieceKey {
            initiative: int(init),
            wits: int(wits).unwrap_or(0),
            alertness: int(alert).unwrap_or(0),
            dexterity: int(dex).unwrap_or(0),
            roll: int(roll).map_or(0, |v| v.clamp(0, 6) as u8),
        };
        if let Some(slot) = self.chosen().and_then(|p| self.keys.get_mut(p)) {
            *slot = key;
        }
        self.write_order();
    }

    /// A linha da ordem de declaração do Tick de agora, pelo motor.
    fn write_order(&self) {
        let Some(el) = &self.order else { return };
        let keys: Vec<Option<DeclareKey>> =
            self.keys.iter().map(|k| Some(k.declare_key())).collect();
        let order: Vec<&str> = self
            .fita
            .declaration_order(&keys)
            .into_iter()
            .filter_map(|p| self.names.get(p).map(String::as_str))
            .collect();
        let tick = self.fita.clock().tick();
        el.set_text_content(Some(&tape::order_text(tick, &order)));
    }

    /// Começa a luta pela Iniciativa digitada: o relógio recomeça no Tick 1, e cada peça com Iniciativa entra
    /// no Tick que o motor dá a partir do Tick base. As outras já estão na luta; sem nenhuma Iniciativa, todas.
    fn enter(&mut self) {
        let base = number(self.base.as_ref()).map_or(1, |v| (v.round() as u32).max(1));
        let rolls: Vec<(usize, i32)> = self
            .keys
            .iter()
            .enumerate()
            .filter_map(|(p, k)| Some((p, k.initiative?)))
            .collect();
        let mode = self.fita.clock().mode();
        if rolls.is_empty() {
            self.fita = Fita::new(mode, self.names.len());
            self.entry = None;
            self.say(
                "Nenhuma Iniciativa digitada: o relógio recomeçou no Tick 1, com todas as peças na luta.".into(),
            );
            self.render();
            return;
        }
        self.fita = Fita::entering(mode, self.names.len(), base, &rolls);
        let mut text = String::from("O relógio recomeçou no Tick 1, com a entrada pelo Tick base ");
        text.push_str(&base.to_string());
        let mut sep = ": ";
        for &(p, _) in &rolls {
            let e = u32::try_from(p)
                .ok()
                .and_then(|id| self.fita.clock().entry(id));
            if let (Some(e), Some(name)) = (e, self.names.get(p)) {
                text.push_str(sep);
                text.push_str(&tape::entry_text(name, e.tick, e.steps));
                sep = "; ";
            }
        }
        text.push('.');
        self.entry = Some((base, rolls));
        self.say(text);
        self.render();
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
            // a fita se refez sozinha: a página fica onde a pessoa a deixou
            self.focus_cell(&stay_still());
        }
        self.write_order();
    }

    fn cell(&self, at: (usize, u32)) -> Option<HtmlElement> {
        cell_of(self.grid.as_ref()?, at)
    }

    /// O foco na célula guardada. O `focusin` que ele dispara roda dentro do `with_fita` e não alcança a tela: a
    /// Defesa é escrita aqui mesmo.
    fn focus_cell(&self, how: &FocusOptions) {
        if let Some(c) = self.cell(self.focus) {
            let _ = c.focus_with_options(how);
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
        // a pessoa anda pela fita: a célula nova fica à vista
        self.focus_cell(&FocusOptions::new());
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
        let dice = tape::declared_off_balance(self.fita.off_balance(p), tick);
        // depois das armas vêm a Corrida e o Salto (a ordem das opções da página)
        let movement = action
            .and_then(|a| a.checked_sub(self.weapons.len()))
            .and_then(|k| [Movement::Run, Movement::Jump].get(k).copied());
        if let Some(m) = movement {
            let text = match self.fita.declare_movement(p, m) {
                Ok(()) => format!("{name} declarou {} no Tick {tick}{dice}.", m.name()),
                Err(why) => format!("{name} não declarou {}: {why}.", m.name()),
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
                "{name} declarou {} no Tick {tick}: Preparo {}, Golpe {}, Recuperação {}{dice}.",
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
        self.fita = match &self.entry {
            Some((base, rolls)) => Fita::entering(mode, self.names.len(), *base, rolls),
            None => Fita::new(mode, self.names.len()),
        };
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
        let paces = ById::new();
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
        // aos pedaços, sem `format!` (G022): o mesmo texto de antes
        let mut o = String::from("{\"tick\":");
        json::put(&mut o, self.fita.clock().tick());
        o.push_str(",\"modo\":");
        json::quoted(&mut o, tape::mode_name(self.fita.clock().mode()));
        o.push_str(",\"colunas\":[");
        json::list(&mut o, self.fita.window(), |o, c| {
            o.push_str("{\"tick\":");
            json::put(o, c.tick);
            o.push_str(",\"celulas\":[");
            json::list(o, &c.cells, |o, x| match x {
                None => o.push_str("null"),
                Some(x) => {
                    o.push('[');
                    json::quoted(o, x.letter());
                    o.push(',');
                    json::put(o, x.guard);
                    o.push(',');
                    json::quoted(o, x.name());
                    o.push(',');
                    json::put(o, x.off_balance);
                    o.push(',');
                    json::opt(o, x.action_off_balance);
                    o.push(']');
                }
            });
            o.push_str("]}");
        });
        o.push_str("],\"aviso\":");
        o.push_str(&json_str(&self.said));
        o.push('}');
        o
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
pub(super) fn start(
    doc: &Document,
    weapons: Vec<Weapon>,
    names: Vec<String>,
    art_keys: Vec<Option<[i32; 3]>>,
) {
    let mut ui = FitaUi::new(doc, weapons, names, &art_keys);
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
    click(ids::FITA_ENTER, FitaUi::enter);
    let on = |id: &str, kind: &str, f: fn(&mut FitaUi)| {
        if let Some(el) = by_id(doc, id) {
            let t: &web_sys::EventTarget = el.as_ref();
            listen(t, kind, true, move |_: web_sys::Event| {
                with_fita(f);
            });
        }
    };
    on(ids::FITA_PIECE, "change", |f| f.load_key());
    for id in [
        ids::FITA_INIT,
        ids::FITA_WITS,
        ids::FITA_ALERT,
        ids::FITA_DEX,
        ids::FITA_ROLL,
    ] {
        on(id, "input", FitaUi::store_key);
    }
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

/// Sem WebGL2: o botão Tick anda só o relógio (o aviso, que diz que a fita segue funcionando, vem do HTML).
pub(super) fn without_board(doc: &Document) {
    if let Some(b) = by_id(doc, ids::TICK) {
        let t: &web_sys::EventTarget = b.as_ref();
        listen(t, "click", true, |_: web_sys::Event| {
            with_fita(FitaUi::tick_alone);
        });
    }
}
