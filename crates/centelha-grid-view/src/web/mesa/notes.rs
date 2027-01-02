//! A anotação da peça e o aviso do esbarrão na tela do Mestre (tarefa 143). O caderno ([`Notebook`]) diz o que mostrar;
//! aqui ficam o painel, os pedidos ao transporte, o destaque das duas peças no mapa (o miolo do anel e um rótulo) e o
//! aviso de que os avisos não se leram.

use wasm_bindgen::JsCast;
use wasm_bindgen_futures::spawn_local;
use web_sys::{
    Document, Element, HtmlButtonElement, HtmlElement, HtmlInputElement, HtmlSelectElement,
    HtmlTextAreaElement,
};

use super::{Line, LineKind, Mesa, by_id, click, ids, listen, with};
use crate::combat::capital;
use crate::mesa::{self as m, Aside, Notebook, Notice};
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
    /// A dos nomes não deu certo: a próxima escolha de peça a repete.
    pub(super) names_failed: bool,
    open_btn: Option<Element>,
    panel: Option<Element>,
    title: Option<Element>,
    text: Option<HtmlTextAreaElement>,
    count: Option<Element>,
    save_btn: Option<HtmlButtonElement>,
    erase_btn: Option<HtmlButtonElement>,
    status_el: Option<Element>,
    name_row: Option<Element>,
    name_text: Option<HtmlInputElement>,
    name_btn: Option<HtmlButtonElement>,
    /// A peça e o nome que o campo mostra enquanto o Mestre não escreve.
    name_shown: (u32, String),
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
            names_failed: false,
            open_btn: by_id(doc, ids::NOTE_OPEN),
            panel: by_id(doc, ids::NOTE_PANEL),
            title: by_id(doc, ids::NOTE_TITLE),
            text: by_id(doc, ids::NOTE_TEXT).and_then(|e| e.dyn_into().ok()),
            count: by_id(doc, ids::NOTE_COUNT),
            save_btn: button(ids::NOTE_SAVE),
            erase_btn: button(ids::NOTE_ERASE),
            status_el: by_id(doc, ids::NOTE_STATUS),
            name_row: by_id(doc, ids::NAME_ROW),
            name_text: by_id(doc, ids::NAME_TEXT).and_then(|e| e.dyn_into().ok()),
            name_btn: button(ids::NAME_SAVE),
            name_shown: (0, String::new()),
            owed_el: by_id(doc, ids::NOTICES_NOTE),
        }
    }

    /// Outra peça vai ser a escolhida: o painel fecha, e o recado da de antes não fica para ela.
    pub(super) fn leave(&mut self) {
        self.open = false;
        self.status.clear();
    }

    /// O encerramento mudou: a frase que dizia que nada se grava já não vale, ou ainda não foi dita.
    pub(super) fn reopened(&mut self) {
        if self.status == super::CLOSED {
            self.status.clear();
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
        if let Some(id) = a.stage.selected_id() {
            let text = a.notes.book.text(id).to_owned();
            a.annotate(id, text);
        }
    });
    click(doc, ids::NOTE_ERASE, |a| {
        if let Some(id) = a.stage.selected_id() {
            a.annotate(id, String::new());
        }
    });
    click(doc, ids::NAME_SAVE, |a| {
        if let (Some(id), Some(field)) = (a.stage.selected_id(), &a.notes.name_text) {
            let name = m::clean_name(&field.value()).0.to_owned();
            a.write_aside(Aside::Name(id, name));
        }
    });
    if let Some(field) = by_id(doc, ids::NAME_TEXT) {
        listen(field.as_ref(), "input", true, |_: web_sys::Event| {
            with(|a| a.refresh_note());
        });
    }
    // quem entrou na mesa depois de a tela abrir aparece ao abrir a lista
    if let Some(list) = by_id(doc, ids::PLACE_OWNER) {
        listen(list.as_ref(), "focus", true, |_: web_sys::Event| {
            with(|a| a.ask(Aside::Players));
        });
    }
    if let Some(field) = by_id(doc, ids::NOTE_TEXT) {
        listen(field.as_ref(), "input", true, |_: web_sys::Event| {
            with(|a| {
                if let (Some(id), Some(field)) = (a.stage.selected_id(), &a.notes.text) {
                    let text = field.value();
                    a.notes.book.write(id, text);
                    a.refresh_note();
                }
            });
        });
    }
}

impl Mesa {
    /// Lê as anotações e os nomes de novo (ao abrir a tela, e a cada vez que o painel mostra uma peça: outra tela do
    /// Mestre pode ter mudado um, e isso não avisa ninguém).
    pub(super) fn read_notes(&mut self) {
        self.ask(Aside::Notes);
        self.ask_names();
    }

    pub(super) fn ask_names(&mut self) {
        self.notes.names_failed = false;
        self.ask(Aside::Names);
    }

    pub(super) fn read_open_note(&mut self) {
        if self.notes.open && self.stage.selected_id().is_some() {
            self.read_notes();
        }
    }

    fn annotate(&mut self, piece: u32, text: String) {
        self.write_aside(Aside::Note(piece, text));
    }

    /// Grava, uma coisa por vez, e nada com o combate encerrado.
    fn write_aside(&mut self, what: Aside) {
        if self.notes.saving {
            return;
        }
        // com a tela fora do que o servidor tem, o número pode já ser de outra peça
        if let Some(why) = m::held(self.stuck, self.closed, false) {
            why.clone_into(&mut self.notes.status);
            self.refresh_note();
            return;
        }
        self.notes.saving = true;
        self.notes.turn += 1;
        "Gravando…".clone_into(&mut self.notes.status);
        self.refresh_note();
        self.ask(what);
    }

    pub(super) fn ask(&mut self, what: Aside) {
        let turn = match what {
            Aside::Own => self.own.asked(),
            _ => self.notes.turn,
        };
        self.ask_in(what, turn);
    }

    /// `turn` volta com a resposta: quem pediu sabe por ele se ela ainda vale.
    pub(super) fn ask_in(&self, what: Aside, turn: u32) {
        let pending = self.transport.aside(what.clone());
        spawn_local(async move {
            let got = pending.await;
            with(|a| a.answered(what, got, turn));
        });
    }

    fn answered(&mut self, what: Aside, got: Result<String, String>, turn: u32) {
        let about = match what {
            Aside::Note(piece, _) | Aside::Name(piece, _) => Some(piece),
            _ => None,
        };
        // a leitura que saiu antes de uma gravação pode trazer o texto velho
        let old = self.notes.turn != turn || self.notes.saving;
        // com o painel já em outra peça, a recusa vai ao registro
        if let (Some(id), Err(why)) = (about, &got)
            && self.stage.selected_id() != Some(id)
        {
            let text = self.not_written(id, why);
            self.say(text);
        }
        let read = what.clone();
        match what {
            Aside::Note(piece, text) => self.wrote(piece, &text, got.err()),
            Aside::End(end) => self.ended(end, got.err()),
            Aside::Name(piece, name) => {
                self.notes.saving = false;
                self.notes.status = match got {
                    Err(why) => self.not_written(piece, &why),
                    Ok(_) => {
                        self.table.people_mut().named(piece, &name);
                        // o que foi gravado fica no campo sem os espaços das pontas
                        if let Some(f) = &self.notes.name_text
                            && m::clean_name(&f.value()).0 == name
                        {
                            f.set_value(&name);
                        }
                        self.relabel();
                        self.table.name_kept(piece)
                    }
                };
            }
            Aside::Players => {
                if let Some(list) = got.ok().and_then(|t| m::read_players(&t))
                    && self.table.meet(list)
                {
                    self.fill_owners();
                    self.players_came();
                    self.relabel();
                }
            }
            Aside::Harms => self.harms_came(got, turn),
            Aside::PassHarm(row) => self.harm_passed(&row, got.err()),
            Aside::Sheets => self.sheets_came(got.ok().as_deref()),
            Aside::Sheet(_) => self.sheet_came(got, turn),
            Aside::Own => self.own_came(got.ok().as_deref(), turn),
            Aside::Petitions => self.petitions_came(got, turn),
            Aside::Verdict { offer, verdict, .. } => self.judged(verdict, offer, got),
            Aside::Names => {
                let list = got.ok().filter(|_| !old).and_then(|t| m::read_notes(&t));
                self.notes.names_failed = list.is_none();
                if let Some(list) = list {
                    self.table.people_mut().read_names(list);
                    self.relabel();
                }
            }
            Aside::Notes if old => return,
            Aside::Notes => {
                let list = got.ok().and_then(|t| m::read_notes(&t));
                self.notes.failed = list.is_none();
                if let Some(list) = list {
                    self.notes.book.read(list);
                }
            }
        }
        self.past_waits(&read);
        if about.is_some_and(|id| self.stage.selected_id() != Some(id)) {
            self.notes.status.clear();
            self.refresh_log();
        }
        self.refresh_note();
    }

    /// Os rótulos mudaram: os do tabuleiro e os dos painéis.
    pub(super) fn relabel(&mut self) {
        let (ids, pieces) = (&self.stage.ids, &mut self.stage.scene.pieces);
        m::name_pieces(&self.table, &mut self.tags, ids, pieces);
        self.wear();
        self.stage.request();
        self.refresh_panels();
    }

    /// A lista de donos do botão Pôr: o Mestre e quem está na mesa. O nome é de quem o escreveu: vai como texto.
    fn fill_owners(&self) {
        let Some(doc) = self.stage.win.document() else {
            return;
        };
        let Some(list) =
            by_id(&doc, ids::PLACE_OWNER).and_then(|e| e.dyn_into::<HtmlSelectElement>().ok())
        else {
            return;
        };
        let chosen = list.value();
        while list.length() > 1 {
            list.remove_with_index(1);
        }
        for p in self.table.people().present() {
            if let Ok(o) = doc.create_element("option") {
                let _ = o.set_attribute("value", &p.number.to_string());
                o.set_text_content(Some(&crate::combat::shown_name(&p.name)));
                let _ = list.append_child(&o);
            }
        }
        list.set_value(&chosen);
        // quem estava escolhido saiu da mesa: volta ao Mestre
        if list.selected_index() < 0 {
            list.set_selected_index(0);
        }
    }

    fn not_written(&self, piece: u32, why: &str) -> String {
        let who = capital(&self.table.who(piece));
        format!("{who}: a mesa não gravou: {why}.")
    }

    /// O servidor respondeu à gravação: `why` é a recusa.
    fn wrote(&mut self, piece: u32, text: &str, why: Option<String>) {
        self.notes.saving = false;
        self.notes.status = if let Some(why) = why {
            self.not_written(piece, &why)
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
            format!("{}: anotação {done}.", capital(&self.table.who(piece)))
        };
    }

    /// O botão e o painel da anotação da peça escolhida, e o aviso do que não se leu.
    pub(super) fn refresh_note(&mut self) {
        let chosen = self.stage.selected_id();
        let n = &self.notes;
        show(n.owed_el.as_ref(), n.book.owes());
        let id = chosen.unwrap_or_default();
        let (saved, text) = (n.book.saved(id), n.book.text(id));
        if let Some(b) = &n.open_btn {
            write(
                Some(b),
                if chosen.is_some() && text != saved {
                    "Nome e anotação (por gravar)"
                } else if chosen.is_some() && !saved.is_empty() {
                    "Nome e anotação (tem)"
                } else {
                    "Nome e anotação"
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
            &format!("Anotação {} (só você lê)", self.table.of(id)),
        );
        // o nome vale para toda peça, também a de um jogador: só o Mestre o dá
        show(n.name_row.as_ref(), true);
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
        // o nome: o campo segue o que o servidor tem até o Mestre escrever nele
        let name = self.table.people().name(id).to_owned();
        if let Some(field) = n.name_text.clone() {
            let shown = &self.notes.name_shown;
            if shown.0 != id || field.value() == shown.1 {
                if field.value() != name {
                    field.set_value(&name);
                }
                self.notes.name_shown = (id, name.clone());
            }
            let value = field.value();
            let (typed, fits) = m::clean_name(&value);
            if let Some(b) = &self.notes.name_btn {
                b.set_disabled(self.notes.saving || !fits || typed == name);
            }
        }
        let n = &self.notes;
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

    /// O aviso vai ao registro, e as peças dele entram em `marks`. O que repete o do Tick de antes só as destaca.
    pub(super) fn notice(&mut self, n: &Notice, marks: &mut Vec<u32>) {
        if let Some((text, pieces)) = m::notice_line(&self.table, n) {
            let before = self.table.same_before(n.seq);
            if !self.notes.book.repeats(n, before) {
                self.lines.push(Line::new(text, LineKind::Notice));
            }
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
        let layer = self.stage.labels_layer();
        if let (Some(layer), Some(doc)) = (layer, self.stage.win.document()) {
            for id in &pieces {
                let Some(el) = doc
                    .create_element("span")
                    .ok()
                    .and_then(|e| e.dyn_into::<HtmlElement>().ok())
                else {
                    continue;
                };
                let _ = el.set_attribute("class", "grid-rotulo grid-faixa mesa-alvo");
                let _ = el.set_attribute("data-nome", &format!("Aviso: {}", self.table.who(*id)));
                let _ = layer.append_child(&el);
                self.notes.labels.push(el);
            }
        }
        self.notes.marked = pieces;
        self.stage.dirty_inst = true;
        self.stage.request();
    }

    pub(super) fn place_marks(&self) {
        let mut up = 0.0;
        for (el, &id) in self.notes.labels.iter().zip(&self.notes.marked) {
            let at = self.stage.above(id);
            el.set_hidden(at.is_none());
            if let Some((px, py)) = at {
                let _ = el.style().set_property(
                    "transform",
                    &format!("translate({}px, {}px)", fixed(px, 0), fixed(py - up, 0)),
                );
                up += LABEL_STEP;
            }
        }
    }
}
