//! A anotação da peça e o aviso do esbarrão na tela do Mestre (tarefa 143). O caderno ([`Notebook`]) diz o que mostrar;
//! aqui ficam o painel, os pedidos ao transporte, o destaque das duas peças no mapa (o miolo do anel e um rótulo) e o
//! aviso de que os avisos não se leram.

use wasm_bindgen::JsCast;
use wasm_bindgen_futures::spawn_local;
use web_sys::{Document, Element, HtmlButtonElement, HtmlElement, HtmlTextAreaElement};

use super::{Line, LineKind, Mesa, by_id, click, ids, listen, with};
use crate::math::Vec3;
use crate::mesa::{self as m, Notebook, Notice};
use crate::num::fixed;

/// Quanto cada rótulo do destaque sobe a mais que o de antes, em pixels: as peças de um esbarrão estão encostadas, e os
/// rótulos ficariam um por cima do outro.
const LABEL_STEP: f64 = 26.0;

/// O destaque é o miolo pintado do anel (a faixa do meio das áreas, laranja).
const MARK_BAND: u8 = 2;

pub(super) struct Notes {
    pub(super) book: Notebook,
    /// As peças em destaque, e o rótulo de cada uma.
    pub(super) marked: Vec<u32>,
    labels: Vec<HtmlElement>,
    open: bool,
    /// Um pedido de gravar está no ar.
    saving: bool,
    /// Conta os pedidos de gravar: a leitura que saiu antes de um deles não vale.
    turn: u32,
    status: String,
    /// A última leitura das anotações não deu certo.
    failed: bool,
    open_btn: Option<Element>,
    panel: Option<Element>,
    title: Option<Element>,
    text: Option<HtmlTextAreaElement>,
    count: Option<Element>,
    save_btn: Option<HtmlButtonElement>,
    erase_btn: Option<HtmlButtonElement>,
    status_el: Option<Element>,
    owed_el: Option<Element>,
}

/// Mostra ou esconde.
fn show(el: Option<&Element>, on: bool) {
    if let Some(e) = el {
        let _ = e.toggle_attribute_with_force("hidden", !on);
    }
}

fn write(el: Option<&Element>, text: &str) {
    // só o que muda: a região de estado não repete o que já disse
    if let Some(e) = el.filter(|e| e.text_content().as_deref() != Some(text)) {
        e.set_text_content(Some(text));
    }
}

impl Notes {
    pub(super) fn new(doc: &Document) -> Self {
        let button = |id| by_id(doc, id).and_then(|e| e.dyn_into().ok());
        Self {
            book: Notebook::default(),
            marked: Vec::new(),
            labels: Vec::new(),
            open: false,
            saving: false,
            turn: 0,
            status: String::new(),
            failed: false,
            open_btn: by_id(doc, ids::NOTE_OPEN),
            panel: by_id(doc, ids::NOTE_PANEL),
            title: by_id(doc, ids::NOTE_TITLE),
            text: by_id(doc, ids::NOTE_TEXT).and_then(|e| e.dyn_into().ok()),
            count: by_id(doc, ids::NOTE_COUNT),
            save_btn: button(ids::NOTE_SAVE),
            erase_btn: button(ids::NOTE_ERASE),
            status_el: by_id(doc, ids::NOTE_STATUS),
            owed_el: by_id(doc, ids::NOTICES_NOTE),
        }
    }

    /// A faixa do anel de cada peça da cena.
    pub(super) fn bands(&self, ids: &[u32]) -> Vec<u8> {
        ids.iter()
            .map(|id| u8::from(self.marked.contains(id)) * MARK_BAND)
            .collect()
    }
}

pub(super) fn wire(doc: &Document) {
    click(doc, ids::NOTE_OPEN, |a| {
        a.notes.open = !a.notes.open;
        a.refresh_note();
        a.read_open_note();
    });
    click(doc, ids::NOTE_SAVE, |a| {
        if let Some(id) = a.selected_id() {
            let text = a.notes.book.text(id).to_owned();
            a.annotate(id, text);
        }
    });
    click(doc, ids::NOTE_ERASE, |a| {
        if let Some(id) = a.selected_id() {
            a.annotate(id, String::new());
        }
    });
    if let Some(field) = by_id(doc, ids::NOTE_TEXT) {
        listen(field.as_ref(), "input", true, |_: web_sys::Event| {
            with(|a| {
                if let (Some(id), Some(field)) = (a.selected_id(), &a.notes.text) {
                    let text = field.value();
                    a.notes.book.write(id, text);
                    a.refresh_note();
                }
            });
        });
    }
}

impl Mesa {
    /// Lê as anotações do combate de novo (ao abrir a tela, e a cada vez que o painel mostra uma peça: outra tela do
    /// Mestre pode ter mudado uma, e isso não avisa ninguém).
    pub(super) fn read_notes(&mut self) {
        self.ask_notes(None);
    }

    pub(super) fn read_open_note(&mut self) {
        if self.notes.open && self.selected_id().is_some() {
            self.read_notes();
        }
    }

    fn annotate(&mut self, piece: u32, text: String) {
        if self.notes.saving {
            return;
        }
        self.notes.saving = true;
        self.notes.turn += 1;
        "Gravando…".clone_into(&mut self.notes.status);
        self.refresh_note();
        self.ask_notes(Some((piece, text)));
    }

    fn ask_notes(&mut self, write: Option<(u32, String)>) {
        let turn = self.notes.turn;
        let pending = self.transport.notes(write.clone());
        spawn_local(async move {
            let got = pending.await;
            with(|a| {
                match write {
                    Some((piece, text)) => a.wrote(piece, &text, got.err()),
                    // a leitura que saiu antes de uma gravação pode trazer o texto velho
                    None if a.notes.turn == turn && !a.notes.saving => {
                        let list = got.ok().and_then(|t| m::read_notes(&t));
                        a.notes.failed = list.is_none();
                        if let Some(list) = list {
                            a.notes.book.read(list);
                        }
                    }
                    None => {}
                }
                a.refresh_note();
            });
        });
    }

    /// O servidor respondeu à gravação: `why` é a recusa.
    fn wrote(&mut self, piece: u32, text: &str, why: Option<String>) {
        self.notes.saving = false;
        self.notes.status = if let Some(why) = why {
            format!("Peça {piece}: a mesa não gravou: {why}.")
        } else {
            // o que o Mestre apagou sai também do campo
            if text.is_empty() {
                self.notes.book.write(piece, String::new());
            }
            self.notes.book.wrote(piece, text);
            let done = if text.trim().is_empty() {
                "apagada"
            } else {
                "gravada"
            };
            format!("Peça {piece}: anotação {done}.")
        };
    }

    /// O botão e o painel da anotação da peça escolhida, e o aviso do que não se leu.
    pub(super) fn refresh_note(&mut self) {
        let chosen = self.selected_id();
        let n = &self.notes;
        show(n.owed_el.as_ref(), n.book.owes());
        let id = chosen.unwrap_or_default();
        let (saved, text) = (n.book.saved(id), n.book.text(id));
        if let Some(b) = &n.open_btn {
            write(
                Some(b),
                if chosen.is_some() && !saved.is_empty() {
                    "Ver a anotação"
                } else {
                    "Anotar"
                },
            );
            let _ = b.toggle_attribute_with_force("disabled", chosen.is_none());
            let on = if n.open && chosen.is_some() {
                "true"
            } else {
                "false"
            };
            let _ = b.set_attribute("aria-expanded", on);
        }
        show(n.panel.as_ref(), n.open && chosen.is_some());
        write(
            n.title.as_ref(),
            &format!("Anotação da peça {id} (só você lê)"),
        );
        let read = n.book.is_read();
        if let Some(field) = &n.text {
            // escrever o mesmo valor levaria o cursor para o fim
            if field.value() != text {
                field.set_value(text);
            }
            field.set_disabled(!read);
        }
        let (count, fits) = m::count_text(text);
        write(n.count.as_ref(), &count);
        if let Some(c) = &n.count {
            let _ = c.set_attribute("data-ok", if fits { "1" } else { "0" });
        }
        let free = read && !n.saving;
        if let Some(b) = &n.save_btn {
            b.set_disabled(!free || !fits || text == saved);
        }
        if let Some(b) = &n.erase_btn {
            b.set_disabled(!free || saved.is_empty());
        }
        write(
            n.status_el.as_ref(),
            if read {
                &n.status
            } else if !n.failed {
                "Lendo as anotações…"
            } else {
                "Não deu para ler as anotações agora. Feche e abra este painel para tentar de novo."
            },
        );
    }

    /// O aviso vai ao registro, e as peças dele entram em `marks`.
    pub(super) fn notice(&mut self, n: &Notice, marks: &mut Vec<u32>) {
        if let Some((text, pieces)) = m::notice_line(&self.table, n) {
            self.lines.push(Line {
                text,
                kind: LineKind::Notice,
            });
            for p in pieces {
                if !marks.contains(&p) {
                    marks.push(p);
                }
            }
        }
    }

    /// Destaca as peças no mapa, até a próxima ação do Mestre (ou Esc).
    pub(super) fn mark(&mut self, pieces: Vec<u32>) {
        if pieces == self.notes.marked {
            return;
        }
        for l in self.notes.labels.drain(..) {
            l.remove();
        }
        let layer = self.labels.first().and_then(|l| l.parent_element());
        if let (Some(layer), Some(doc)) = (layer, self.win.document()) {
            for id in &pieces {
                let Some(el) = doc
                    .create_element("span")
                    .ok()
                    .and_then(|e| e.dyn_into::<HtmlElement>().ok())
                else {
                    continue;
                };
                let _ = el.set_attribute("class", "grid-rotulo grid-faixa mesa-alvo");
                let _ = el.set_attribute("data-nome", &format!("Aviso: peça {id}"));
                let _ = layer.append_child(&el);
                self.notes.labels.push(el);
            }
        }
        self.notes.marked = pieces;
        self.dirty_inst = true;
        self.request();
    }

    pub(super) fn place_marks(&self) {
        let mut up = 0.0;
        for (el, &id) in self.notes.labels.iter().zip(&self.notes.marked) {
            let at = self
                .index_of(id)
                .and_then(|i| self.scene.pieces.get(i))
                .and_then(|p| {
                    self.cam
                        .project(p.pos + Vec3::new(0.0, p.height + 0.12, 0.0))
                });
            el.set_hidden(at.is_none());
            if let Some((x, y)) = at {
                let (px, py) = self.px(x, y);
                let _ = el.style().set_property(
                    "transform",
                    &format!("translate({}px, {}px)", fixed(px, 0), fixed(py - up, 0)),
                );
                up += LABEL_STEP;
            }
        }
    }
}
