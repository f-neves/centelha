//! O painel da ação na tela do Mestre (tarefa 145, F7a): quem está livre no Tick, a situação da peça escolhida, o
//! formulário da declaração com a prévia (a frase e a linha tracejada na fita) e desistir. As contas e as frases são do
//! [`crate::mesa`].

use wasm_bindgen::JsCast;
use wasm_bindgen::closure::Closure;
use web_sys::{
    Document, Element, HtmlButtonElement, HtmlElement, HtmlInputElement, HtmlSelectElement,
};

use centelha_grid::board::Intent;
use centelha_grid::clock::{Action, Clock};

use super::petition::go_to;
use super::{Mesa, by_id, click, ids, listen, with};
use crate::fita::{Declaration, Weapon, action_label};
use crate::mesa::{
    Choice, Declared, Form, attack_form, complete_intent, declare_intent, give_up_intent,
    redo_one_intent, undo_one_intent,
};
use crate::web::drawer;

/// Os campos do formulário: qualquer um que mude refaz a prévia.
const FIELDS: [&str; 8] = [
    ids::ACT_WHAT,
    ids::ACT_WINDUP,
    ids::ACT_BLOWS,
    ids::ACT_RECOVERY,
    ids::ACT_RANGED,
    ids::ACT_FLURRY,
    ids::ACT_AIM,
    ids::ACT_CHARGE,
];

/// O botão, o que ele faz e o gesto.
type Offer = (&'static str, &'static str, fn(u32) -> Intent);

/// Os botões que só aparecem quando o motor aceita o gesto da peça escolhida.
const OFFERS: [Offer; 3] = [
    (ids::ACT_COMPLETE, ids::ACT_COMPLETE_TEXT, complete_intent),
    (ids::PIECE_UNDO, ids::PIECE_UNDO_TEXT, undo_one_intent),
    (ids::PIECE_REDO, ids::PIECE_REDO_TEXT, redo_one_intent),
];

pub(super) struct Acts {
    /// As armas do livro, na ordem da lista da página.
    pub(super) weapons: Vec<Weapon>,
    /// O último formulário de cada peça.
    forms: Vec<(u32, Form)>,
    /// A peça cujo formulário está na página.
    shown: Option<u32>,
    /// A declaração que saiu com um ataque de nome conhecido, para a linha do registro.
    pub(super) sent: Option<Declared>,
    /// Os ataques da peça que a lista de ações mostra.
    own: Vec<Weapon>,
    /// As armas do livro estão atrás de um item só na lista.
    folded: bool,
    /// As peças livres que a lista mostra, com o rótulo.
    free: Vec<(u32, String)>,
    /// Conta as prévias: a que espera para ser dita só vale se nenhuma outra veio depois.
    turn: u32,
}

/// Quanto a prévia espera, em ms, antes de ir para a região viva: quem digita não ouve uma frase por tecla.
const SPEAK_MS: i32 = 400;

/// O elemento com o foco, se está dentro de `id`.
fn focused(doc: &Document, id: &str) -> Option<Element> {
    doc.active_element()
        .filter(|e| e.closest(&format!("#{id}")).ok().flatten().is_some())
}

fn focus(e: Option<Element>) {
    if let Some(e) = e.and_then(|e| e.dyn_into::<HtmlElement>().ok()) {
        let _ = e.focus();
    }
}

fn show(doc: &Document, id: &str, on: bool) {
    if let Some(e) = by_id(doc, id) {
        let _ = e.toggle_attribute_with_force("hidden", !on);
    }
}

fn write(doc: &Document, id: &str, text: &str) {
    // só o que muda: a região de estado não repete o que já disse
    if let Some(e) = by_id(doc, id).filter(|e| e.text_content().as_deref() != Some(text)) {
        e.set_text_content(Some(text));
    }
}

fn input(doc: &Document, id: &str) -> Option<HtmlInputElement> {
    by_id(doc, id)?.dyn_into().ok()
}

impl Acts {
    pub(super) fn new(weapons: Vec<Weapon>) -> Self {
        Self {
            weapons,
            forms: Vec::new(),
            shown: None,
            sent: None,
            own: Vec::new(),
            folded: false,
            free: Vec::new(),
            turn: 0,
        }
    }

    pub(super) fn form(&self, piece: u32) -> Form {
        self.forms
            .iter()
            .find(|(p, _)| *p == piece)
            .map(|(_, f)| *f)
            .unwrap_or_default()
    }

    fn keep(&mut self, piece: u32, form: Form) {
        self.forms.retain(|(p, _)| *p != piece);
        self.forms.push((piece, form));
    }
}

/// O formulário como está na página.
fn read(doc: &Document) -> Form {
    let number = |id| {
        input(doc, id)
            .and_then(|i| i.value().trim().parse::<u32>().ok())
            .unwrap_or(0)
    };
    let on = |id| input(doc, id).is_some_and(|i| i.checked());
    let what = by_id(doc, ids::ACT_WHAT)
        .and_then(|e| e.dyn_into::<HtmlSelectElement>().ok())
        .map(|s| s.value())
        .unwrap_or_default();
    Form {
        choice: Choice::read(&what),
        typed: (
            number(ids::ACT_WINDUP),
            number(ids::ACT_BLOWS),
            number(ids::ACT_RECOVERY),
        ),
        ranged: on(ids::ACT_RANGED),
        with: Declaration {
            flurry: number(ids::ACT_FLURRY),
            aim: number(ids::ACT_AIM),
            charge: on(ids::ACT_CHARGE),
        },
        book: false,
    }
}

/// Põe o formulário na página.
fn fill(doc: &Document, f: &Form) {
    let number = |id, n: u32| {
        if let Some(i) = input(doc, id) {
            i.set_value(&n.to_string());
        }
    };
    let on = |id, v| {
        if let Some(i) = input(doc, id) {
            i.set_checked(v);
        }
    };
    if let Some(s) = by_id(doc, ids::ACT_WHAT).and_then(|e| e.dyn_into::<HtmlSelectElement>().ok())
    {
        s.set_value(&f.choice.value());
    }
    number(ids::ACT_WINDUP, f.typed.0);
    number(ids::ACT_BLOWS, f.typed.1);
    number(ids::ACT_RECOVERY, f.typed.2);
    on(ids::ACT_RANGED, f.ranged);
    number(ids::ACT_FLURRY, f.with.flurry);
    number(ids::ACT_AIM, f.with.aim);
    on(ids::ACT_CHARGE, f.with.charge);
}

/// Os ataques da peça na lista de ações, logo depois de "escolha". Os nomes são de quem escreveu a ficha: vão como texto.
fn offer(doc: &Document, own: &[Weapon]) {
    if let Some(old) = by_id(doc, ids::ACT_OWN) {
        old.remove();
    }
    let Some(list) = by_id(doc, ids::ACT_WHAT).filter(|_| !own.is_empty()) else {
        return;
    };
    let Ok(group) = doc.create_element("optgroup") else {
        return;
    };
    group.set_id(ids::ACT_OWN);
    let _ = group.set_attribute("label", "Desta peça");
    for (i, w) in own.iter().enumerate() {
        if let Ok(o) = doc.create_element("option") {
            let _ = o.set_attribute("value", &Choice::Own(i).value());
            o.set_text_content(Some(&action_label(w)));
            let _ = group.append_child(&o);
        }
    }
    let second = list.first_element_child().and_then(|e| e.next_sibling());
    let _ = list.insert_before(&group, second.as_ref());
}

/// As armas do livro na lista de ações, ou só o item que as abre, logo antes delas.
fn fold_book(doc: &Document, folded: bool) {
    let Some(book) = by_id(doc, ids::ACT_BOOK) else {
        return;
    };
    let item = book.previous_element_sibling();
    for (e, off) in [(Some(book), folded), (item, !folded)] {
        let Some(e) = e else { continue };
        // onde a lista do sistema ignora `hidden`, a opção ao menos não se escolhe
        for a in ["hidden", "disabled"] {
            let _ = e.toggle_attribute_with_force(a, off);
        }
    }
}

pub(super) fn wire(doc: &Document) {
    for id in FIELDS {
        if let Some(e) = by_id(doc, id) {
            let t: &web_sys::EventTarget = e.as_ref();
            listen(t, "input", true, |_: web_sys::Event| {
                with(Mesa::action_changed);
            });
        }
    }
    click(doc, ids::ACT_DECLARE, Mesa::declare);
    click(doc, ids::ACT_ENTER, |a| {
        if let Some(doc) = a.stage.win.document() {
            go_to(&doc, ids::INITIATIVE_TITLE);
        }
    });
    click(doc, ids::ACT_GIVE_UP, |a| {
        if let Some(id) = a.stage.selected_id() {
            a.send(give_up_intent(id), None);
        }
    });
    for (button, _, ask) in OFFERS {
        click(doc, button, move |a| {
            if let Some(id) = a.stage.selected_id() {
                a.send(ask(id), None);
            }
        });
    }
    // os nomes de quem está livre: o clique escolhe a peça
    if let Some(list) = by_id(doc, ids::FREE) {
        let t: &web_sys::EventTarget = list.as_ref();
        listen(t, "click", true, |e: web_sys::Event| {
            let piece = e
                .target()
                .and_then(|t| t.dyn_into::<Element>().ok())
                .and_then(|t| t.get_attribute("data-peca"))
                .and_then(|p| p.parse::<u32>().ok());
            with(|a| {
                let at = piece.and_then(|id| a.stage.index_of(id));
                if at.is_some() {
                    a.select(at);
                }
            });
        });
    }
}

impl Mesa {
    /// A ação do formulário para a peça livre escolhida, ou por que a régua não vale.
    fn planned(&self) -> Option<(u32, Result<Action, String>)> {
        let id = self.stage.selected_id().filter(|_| !self.closed)?;
        let own = self.table.own_weapons(id);
        let act = self.acts.form(id).action(&self.acts.weapons, &own)?;
        self.table.acting(id).free.then_some((id, act))
    }

    /// O relógio com a ação do formulário, para a linha tracejada da fita, e a peça dela.
    pub(super) fn foreseen(&self) -> Option<(u32, Clock)> {
        let (id, act) = self.planned()?;
        Some((id, self.table.if_declared(id, act.ok()?).1?))
    }

    /// O Mestre mexeu no formulário.
    fn action_changed(&mut self) {
        let doc = self.stage.win.document();
        if let (Some(doc), Some(id)) = (doc, self.acts.shown) {
            let form = read(&doc).after(self.acts.form(id));
            self.acts.keep(id, form);
            self.refresh_action(&doc);
            self.refresh_fita();
            // a régua fala da arma do formulário, mesmo com o ponteiro parado sobre o alvo
            self.stage.request();
        }
    }

    /// Escolhe a peça e mostra o painel com o ataque `with` dela posto. O foco vai para a lista de ações, e não para o Declarar.
    pub(super) fn attack_with(&mut self, piece: u32, with: usize) {
        let at = self.stage.index_of(piece);
        if at.is_none() {
            return;
        }
        let form = attack_form(self.acts.form(piece), with);
        self.acts.keep(piece, form);
        // o formulário da peça que já estava escolhida se preenche de novo
        self.acts.shown = None;
        self.select(at);
        self.refresh_panels();
        let Some(doc) = self.stage.win.document() else {
            return;
        };
        drawer::show(&doc, ids::ACT_STATE);
        focus(by_id(&doc, ids::ACT_WHAT));
    }

    fn declare(&mut self) {
        let Some((id, Ok(action))) = self.planned() else {
            return;
        };
        let own = self.table.own_weapons(id);
        let sent = self
            .acts
            .form(id)
            .weapon(&self.acts.weapons, &own)
            .map(|w| Declared {
                piece: id,
                action,
                weapon: w.to_owned(),
                own: match self.acts.form(id).choice {
                    Choice::Own(i) => Some(i),
                    _ => None,
                },
            });
        if self.send(declare_intent(id, action), None) {
            self.acts.sent = sent;
        }
    }

    /// O painel, com o foco no controle que ficou quando o que o tinha some. "Desistir" e os de [`OFFERS`] não o
    /// recebem: um segundo Enter gastaria a ação, ou desfaria a que se acabou de declarar.
    pub(super) fn refresh_action(&mut self, doc: &Document) {
        let had = [ids::ACT_FORM, ids::ACT_GIVE_UP]
            .into_iter()
            .chain(OFFERS.map(|(button, ..)| button))
            .find_map(|id| focused(doc, id));
        self.refresh_free(doc);
        self.refresh_panel(doc);
        let hidden = |e: &Element| e.closest("[hidden]").ok().flatten().is_some();
        if had.is_some_and(|e| hidden(&e)) {
            focus(
                [ids::ACT_WHAT, ids::ACT_STATE]
                    .into_iter()
                    .filter_map(|id| by_id(doc, id))
                    .find(|e| !hidden(e)),
            );
        }
    }

    /// Diz a prévia, um pouco depois da última tecla; apagar é na hora.
    fn speak(&mut self, doc: &Document, says: String) {
        self.acts.turn = self.acts.turn.wrapping_add(1);
        if says.is_empty() {
            write(doc, ids::ACT_PREVIEW, "");
            return;
        }
        let (turn, doc) = (self.acts.turn, doc.clone());
        let later = Closure::once_into_js(move || {
            if with(|a| a.acts.turn) == Some(turn) {
                write(&doc, ids::ACT_PREVIEW, &says);
            }
        });
        let _ = self
            .stage
            .win
            .set_timeout_with_callback_and_timeout_and_arguments_0(later.unchecked_ref(), SPEAK_MS);
    }

    fn refresh_panel(&mut self, doc: &Document) {
        let chosen = self.stage.selected_id();
        let acting = chosen.map(|id| self.table.acting(id));
        let text = acting
            .as_ref()
            .map_or("Escolha uma peça para declarar a ação dela.", |a| {
                a.text.as_str()
            });
        write(
            doc,
            ids::ACT_STATE,
            if self.closed { super::CLOSED } else { text },
        );
        let free = !self.closed && acting.as_ref().is_some_and(|a| a.free);
        let give_up = !self.closed && acting.as_ref().is_some_and(|a| a.can_give_up);
        show(doc, ids::ACT_GIVE_UP, give_up);
        let out = chosen.is_some_and(|id| !self.table.in_clock(id));
        show(doc, ids::ACT_ENTER, out && !self.closed);
        for (button, text, ask) in OFFERS {
            let does = chosen
                .filter(|_| !self.closed)
                .map(|id| self.table.tell(&ask(id), None))
                .filter(|(_, ok)| *ok);
            show(doc, button, does.is_some());
            write(doc, text, &does.map(|(says, _)| says).unwrap_or_default());
        }
        show(doc, ids::ACT_FORM, free);
        let Some(id) = chosen.filter(|_| free) else {
            self.acts.shown = None;
            self.speak(doc, String::new());
            return;
        };
        let form = self.acts.form(id);
        // a lista das peças do Mestre pode chegar com o formulário já aberto
        let own = self.table.own_weapons(id);
        let folded = self.table.folds_book(id, &form);
        if self.acts.shown != Some(id) || self.acts.own != own || self.acts.folded != folded {
            self.acts.shown = Some(id);
            offer(doc, &own);
            fold_book(doc, folded);
            self.acts.own = own;
            self.acts.folded = folded;
            fill(doc, &form);
        }
        self.refresh_rolls(doc, id, form.choice);
        show(doc, ids::ACT_TYPED, form.choice == Choice::Other);
        show(doc, ids::ACT_FLURRY_ROW, form.choice.named());
        show(doc, ids::ACT_STRIKE, form.choice.strikes());
        let (says, ok) = match self.planned() {
            None => (String::new(), false),
            Some((_, Err(why))) => (format!("{}.", crate::combat::capital(&why)), false),
            Some((id, Ok(action))) => {
                let (text, clock) = self.table.if_declared(id, action);
                (text, clock.is_some())
            }
        };
        self.speak(doc, says);
        if let Some(b) =
            by_id(doc, ids::ACT_DECLARE).and_then(|e| e.dyn_into::<HtmlButtonElement>().ok())
        {
            b.set_disabled(!ok);
        }
    }

    /// O que rolar em cada ataque da peça, com o escolhido marcado. Os textos são de quem escreveu a ficha: vão como texto.
    fn refresh_rolls(&self, doc: &Document, id: u32, choice: Choice) {
        let Some(list) = by_id(doc, ids::ACT_ROLLS) else {
            return;
        };
        let lines = self.table.attack_lines(id);
        show(doc, ids::ACT_ROLLS, !lines.is_empty());
        list.set_inner_html("");
        for (i, line) in lines.iter().enumerate() {
            let Ok(row) = doc.create_element("li") else {
                return;
            };
            row.set_text_content(Some(line));
            if choice == Choice::Own(i) {
                let _ = row.set_attribute("aria-current", "true");
            }
            let _ = list.append_child(&row);
        }
    }

    /// Quem ainda pode declarar neste Tick. A lista só se refaz quando muda: o foco fica onde está.
    fn refresh_free(&mut self, doc: &Document) {
        let free: Vec<(u32, String)> = self
            .table
            .free()
            .into_iter()
            .map(|id| (id, self.table.label(id)))
            .collect();
        let fighting = self.stage.ids.iter().any(|&id| self.table.in_clock(id));
        show(doc, ids::FREE, fighting && !self.closed);
        super::initiative::order_panels(doc, fighting);
        // o botão da gaveta conta quem falta
        let count = match free.len() {
            n if n == 0 || !fighting || self.closed => crate::ids::DRAWER_LABEL.to_owned(),
            1 => format!("{} · 1 livre", crate::ids::DRAWER_LABEL),
            n => format!("{} · {n} livres", crate::ids::DRAWER_LABEL),
        };
        write(doc, crate::ids::DRAWER_OPEN, &count);
        let Some(list) = by_id(doc, ids::FREE) else {
            return;
        };
        if free == self.acts.free && list.child_element_count() > 0 {
            return;
        }
        // o foco numa das peças da lista fica na mesma peça, ou vai para a situação da escolhida
        let had = focused(doc, ids::FREE).map(|e| e.get_attribute("data-peca"));
        list.set_inner_html("");
        let add = |tag: &str, text: &str| {
            let e = doc.create_element(tag).ok()?;
            e.set_text_content(Some(text));
            list.append_child(&e).ok()?;
            Some(e)
        };
        add(
            "span",
            if free.is_empty() {
                "Ninguém está livre neste Tick."
            } else {
                "Livres neste Tick:"
            },
        );
        for (id, label) in &free {
            if let Some(b) = add("button", label) {
                let _ = b.set_attribute("type", "button");
                let _ = b.set_attribute("class", "btn");
                let _ = b.set_attribute("data-peca", &id.to_string());
            }
        }
        if let Some(piece) = had {
            let same = piece.and_then(|p| {
                list.query_selector(&format!("[data-peca=\"{p}\"]"))
                    .ok()
                    .flatten()
            });
            focus(same.or_else(|| by_id(doc, ids::ACT_STATE)));
        }
        self.acts.free = free;
    }
}
