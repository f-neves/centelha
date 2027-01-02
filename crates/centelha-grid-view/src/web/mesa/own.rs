//! O quadro da peça escolhida (F7d): o que o banco guarda de quem veio do painel, debaixo do tabuleiro, e nele o aviso de
//! "o grupo vê as intenções".

use centelha_grid::board::{Intent, Vitals};
use wasm_bindgen::JsCast;
use web_sys::{Document, Element, HtmlElement, HtmlInputElement};

use super::super::fill_list;
use super::{Mesa, by_id, click, ids, listen, with};
use crate::life;
use crate::mesa::wound::{self, FOES_OFF, FOES_ON};
use crate::mesa::{Aside, read_own};

/// A leitura das peças: só vale a resposta do último pedido.
#[derive(Debug, Default)]
pub(super) struct Reading {
    turn: u32,
    /// A última não deu certo: a próxima escolha de peça a repete.
    failed: bool,
    /// O que os gestos da Vida mostram agora: a peça, o que se anota dela, e se o combate está encerrado.
    drawn: Option<(u32, Vitals, bool)>,
    /// O gesto da Vida que espera a resposta: onde se diz a recusa dele.
    asked: Option<&'static str>,
}

impl Reading {
    /// Um pedido novo saiu: o número dele.
    pub(super) fn asked(&mut self) -> u32 {
        self.turn = self.turn.wrapping_add(1);
        self.turn
    }
}

pub(super) fn wire(doc: &Document) {
    if let Some(shows) = by_id(doc, ids::ALLY_INTENTS) {
        listen(shows.as_ref(), "change", true, |_: web_sys::Event| {
            with(|a| a.refresh_own());
        });
    }
    // um ouvinte só para os botões do quadro: os das condições da peça se refazem a cada mudança
    if let Some(panel) = by_id(doc, ids::OWN_PANEL) {
        listen(panel.as_ref(), "click", true, |e: web_sys::Event| {
            let on = e.target().and_then(|t| t.dyn_into::<Element>().ok());
            let Some(b) = on.and_then(|t| t.closest("[data-gesto]").ok()?) else {
                return;
            };
            let read = |k| b.get_attribute(k).unwrap_or_default();
            let (key, id) = (read("data-gesto"), read("data-condicao"));
            with(|a| a.life_gesture(&key, &id));
        });
    }
    click(doc, ids::FOES, |a| {
        let on = !a.table.board().shows_foes();
        a.ask_life(ids::FOES_SAID, Ok(Intent::ShowFoes { on }));
    });
}

/// Um botão de uma condição da peça.
fn mark_button(doc: &Document, key: &str, id: &str, text: &str, name: &str) -> Option<Element> {
    let b = doc.create_element("button").ok()?;
    for (k, v) in [
        ("type", "button"),
        ("class", "btn mini"),
        ("data-gesto", key),
        ("data-condicao", id),
        ("aria-label", &format!("{text}: {name}")),
    ] {
        b.set_attribute(k, v).ok()?;
    }
    b.set_text_content(Some(text));
    Some(b)
}

impl Mesa {
    /// A resposta do pedido `turn`. Sem ela, fica o que já se sabia.
    pub(super) fn own_came(&mut self, got: Option<&str>, turn: u32) {
        if turn != self.own.turn {
            return;
        }
        let list = got.and_then(read_own);
        self.own.failed = list.is_none();
        if let Some(list) = list {
            self.learn_climbs(&list);
            self.table.read_own(list);
            self.relabel();
        }
        self.refresh_own();
    }

    /// A leitura que falhou, das peças ou dos nomes públicos, se repete quando o Mestre escolhe outra peça.
    pub(super) fn read_own_again(&mut self) {
        if self.stage.selected_id().is_none() {
            return;
        }
        if self.own.failed {
            self.own.failed = false;
            self.ask(Aside::Own);
        }
        if self.notes.names_failed {
            self.ask_names();
        }
    }

    /// O quadro e o aviso, para a peça escolhida. Os textos são de quem os escreveu: entram só como texto.
    pub(super) fn refresh_own(&mut self) {
        let Some(doc) = self.stage.win.document() else {
            return;
        };
        let chosen = self.stage.selected_id();
        let lines = chosen.map_or_else(Vec::new, |id| {
            let mut all = self.table.life_lines(id);
            all.extend(self.table.aloft_lines(id));
            all.extend(self.table.sheet_lines(id));
            all
        });
        let show = |id, on: bool| {
            if let Some(e) = by_id(&doc, id) {
                let _ = e.toggle_attribute_with_force("hidden", !on);
            }
        };
        let tells = chosen.is_some_and(|id| self.table.ally_tells(id));
        show(ids::ALLY_TELLS, tells && self.checked(ids::ALLY_INTENTS));
        show(ids::OWN_FAILED, self.own.failed);
        let told = chosen.map(|id| (id, self.table.vitals(id), self.closed));
        let marked = told.as_ref().is_some_and(|t| !t.1.conditions.is_empty());
        let some = !lines.is_empty() || marked;
        show(ids::OWN_PANEL, chosen.is_some() && (some || !self.closed));
        show(
            ids::LIFE_DEATH,
            chosen.is_some_and(|id| self.table.is_dying(id)),
        );
        fill_list(&doc, ids::OWN_LIST, &lines);
        self.refresh_foes(&doc);
        self.refresh_card(&doc);
        if told != self.own.drawn {
            if let Some(now) = &told {
                self.draw_life(&doc, now);
            }
            self.own.drawn = told;
        }
    }

    /// Os gestos da Vida e as condições da peça. O que se escrevia nos campos cai se a peça ou a Vida dela mudou: o ajuste grava
    /// os quatro números, e com os de antes apagaria o dano que acabou de entrar.
    fn draw_life(&self, doc: &Document, now: &(u32, Vitals, bool)) {
        let (piece, v, closed) = now;
        let old = self.own.drawn.as_ref().filter(|d| d.0 == *piece);
        let show = |id, on: bool| {
            if let Some(e) = by_id(doc, id) {
                let _ = e.toggle_attribute_with_force("hidden", !on);
            }
        };
        show(ids::LIFE_GESTURES, !closed);
        show(ids::MARKS_ADD, !closed);
        for id in [ids::LIFE_ROW, ids::LIFE_TAKE] {
            show(id, v.hp.is_some());
        }
        show(ids::LIFE_STAYS_UP, v.hp.is_some() || v.stays_up);
        press(by_id(doc, ids::LIFE_STAYS_UP), v.stays_up);
        if let Some(e) = by_id(doc, ids::LIFE_ADJUST_TITLE) {
            let text = v.hp.map_or("Dar Vida à peça", |_| "Ajustar a Vida");
            e.set_text_content(Some(text));
        }
        if old.is_none() {
            self.life_said(ids::LIFE_SAID, "");
            self.life_said(ids::MARKS_SAID, "");
        }
        if old.is_none_or(|o| o.1.hp != v.hp) {
            self.fill(ids::LIFE_AMOUNT, "");
            for (id, text) in ids::LIFE_FIELDS.iter().zip(wound::adjust_fields(v.hp)) {
                self.fill(id, &text);
            }
        }
        if let Ok(all) = doc.query_selector_all("#mesa-peca [data-gesto=marcar]") {
            for i in 0..all.length() {
                let b = all.get(i).and_then(|b| b.dyn_into::<Element>().ok());
                let id = b.as_ref().and_then(|b| b.get_attribute("data-condicao"));
                press(b, v.conditions.iter().any(|c| Some(&c.id) == id.as_ref()));
            }
        }
        self.draw_marks(doc, v, *closed);
    }

    fn draw_marks(&self, doc: &Document, v: &Vitals, closed: bool) {
        let Some(list) = by_id(doc, ids::MARKS_LIST) else {
            return;
        };
        // o botão com o foco vai sair: o foco fica no título, e não no botão que tomar o lugar dele
        let held = doc
            .active_element()
            .is_some_and(|e| list.contains(Some(&e)));
        list.set_text_content(None);
        for c in &v.conditions {
            let Ok(row) = doc.create_element("li") else {
                continue;
            };
            let name = life::condition_name(&c.id);
            let (said, turn) = if c.shown {
                (name.clone(), "Esconder do grupo")
            } else {
                (format!("{name} (o grupo não vê)"), "Mostrar ao grupo")
            };
            if let Ok(e) = doc.create_element("span") {
                e.set_text_content(Some(&said));
                let _ = row.append_child(&e);
            }
            for (key, text) in [("trocar", turn), ("desmarcar", "Tirar")] {
                if let Some(b) = mark_button(doc, key, &c.id, text, &name).filter(|_| !closed) {
                    let _ = row.append_child(&b);
                }
            }
            let _ = list.append_child(&row);
        }
        if held && let Some(e) = by_id(doc, ids::MARKS_TITLE) {
            let _ = e.dyn_into::<HtmlElement>().map(|e| e.focus());
        }
    }

    fn refresh_foes(&self, doc: &Document) {
        let on = self.table.board().shows_foes();
        press(by_id(doc, ids::FOES), on);
        if let Some(e) = by_id(doc, ids::FOES_TEXT) {
            let text = if on { FOES_ON } else { FOES_OFF };
            // o leitor de tela só diz a mudança
            if e.text_content().as_deref() != Some(text) {
                e.set_text_content(Some(text));
            }
        }
    }

    fn fill(&self, id: &str, text: &str) {
        if let Some(i) = self.input(id) {
            i.set_value(text);
        }
    }

    fn typed(&self, id: &str) -> String {
        self.input(id)
            .as_ref()
            .map(HtmlInputElement::value)
            .unwrap_or_default()
    }

    /// O botão `key` do quadro, na peça escolhida. `id` é a condição dele, se é de uma.
    fn life_gesture(&mut self, key: &str, id: &str) {
        let Some(piece) = self.stage.selected_id() else {
            return;
        };
        let v = self.table.vitals(piece);
        let intent = match key {
            "nao-desmaia" => Ok(Intent::StaysUp {
                piece,
                on: !v.stays_up,
            }),
            "ajustar" => {
                let t = ids::LIFE_FIELDS.map(|id| self.typed(id));
                wound::adjust_intent(piece, [&t[0], &t[1], &t[2], &t[3]])
            }
            "tirar-vida" => Ok(Intent::AdjustHp { piece, hp: None }),
            "marcar" | "desmarcar" => {
                let shown = self.checked(ids::MARKS_SHOWN);
                Ok(self.table.toggle_condition(piece, id, shown))
            }
            "trocar" => match self.table.flip_condition(piece, id) {
                Some(i) => Ok(i),
                None => return,
            },
            _ => wound::hp_intent(piece, key, &self.typed(ids::LIFE_AMOUNT)),
        };
        let at = if id.is_empty() {
            ids::LIFE_SAID
        } else {
            ids::MARKS_SAID
        };
        self.ask_life(at, intent);
    }

    /// Manda o gesto, e diz em `at` por que ele não saiu.
    fn ask_life(&mut self, at: &'static str, intent: Result<Intent, &'static str>) {
        let why = match intent {
            Err(why) => why,
            Ok(intent) => {
                let held = self.held();
                if self.send(intent, None) {
                    self.own.asked = Some(at);
                    ""
                } else {
                    held.unwrap_or_default()
                }
            }
        };
        self.life_said(at, why);
    }

    fn life_said(&self, at: &str, text: &str) {
        let doc = self.stage.win.document();
        if let Some(e) = doc.and_then(|d| by_id(&d, at)) {
            e.set_text_content(Some(text));
        }
    }

    /// A resposta chegou. Se era a um gesto da Vida, onde se diz a recusa.
    pub(super) fn life_asked(&mut self) -> Option<&'static str> {
        self.own.asked.take()
    }

    /// A recusa, também ao lado do botão que a pediu.
    pub(super) fn life_refused(&self, at: Option<&'static str>, line: &str) {
        if let Some(at) = at {
            self.life_said(at, line);
        }
    }
}

fn press(b: Option<Element>, on: bool) {
    if let Some(b) = b {
        let _ = b.set_attribute("aria-pressed", if on { "true" } else { "false" });
    }
}
