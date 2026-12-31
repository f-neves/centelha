//! "Outra coisa…" na tela de quem joga: a caixa de escrever, que abre no lugar do menu, e os pedidos embaixo do tabuleiro, com
//! o preço, o Confirmar e o Desistir. Nenhum dos dois botões recebe o foco sozinho, e o Confirmar tem o lugar dele guardado
//! desde o começo: o preço que chega não muda o que está debaixo do dedo.

use wasm_bindgen::JsCast;
use wasm_bindgen_futures::spawn_local;
use web_sys::{
    Document, Element, HtmlButtonElement, HtmlCanvasElement, HtmlElement, HtmlTextAreaElement,
    KeyboardEvent,
};

use super::{AskMaster, Player, ids, with};
use crate::combat::refusal_line;
use crate::menu::who_line;
use crate::petition::{Desk, Gesture, MOVED, Petition, Reply, State, count_letters, unread};
use crate::web::drawer;
use crate::web::menu::beside;
use crate::web::petition::{Click, Panel, button, child, keep_reading, put, rest_on, words};
use crate::web::stay_still;
use crate::web::{by_id, listen, request_id};

/// De quanto em quanto tempo se lê, com um pedido aberto.
const READ_MS: i32 = 5_000;
const CONFIRM: &str = "confirmar";
const CANCEL: &str = "desistir";
const SEND: &str = "pedir";
const BACK: &str = "voltar";
/// O que se diz do gesto que encontrou outro no ar.
const WAIT: &str = "A mesa ainda está respondendo: espere um instante e faça de novo.";

/// Um pedido que saiu: repetir o mesmo leva o mesmo id, e o servidor não faz outro.
#[derive(PartialEq, Eq)]
struct Draft {
    piece: u32,
    at: (i32, i32),
    text: String,
}

struct Row {
    shown: Option<Petition>,
    faint: bool,
    el: HtmlElement,
    who: HtmlElement,
    state: HtmlElement,
    answer: HtmlElement,
    words: HtmlElement,
    confirm: HtmlButtonElement,
    cancel: HtmlButtonElement,
}

/// A caixa de escrever.
struct Paper {
    el: HtmlElement,
    title: HtmlElement,
    text: HtmlTextAreaElement,
    count: HtmlElement,
    said: HtmlElement,
    send: HtmlButtonElement,
    /// A peça e o ponto de quem escreve.
    about: (u32, (i32, i32)),
}

pub(super) struct Asks {
    pub(super) desk: Desk,
    panel: Option<Panel>,
    section: Option<Element>,
    rows: Vec<Row>,
    paper: Option<Paper>,
    /// O último pedido que saiu, com o id dele.
    sent: Option<(Draft, String)>,
    ask: AskMaster,
    /// Os pedidos já foram lidos uma vez: antes disso não se sabe se há um aberto.
    read: bool,
}

impl Asks {
    pub(super) fn new(doc: &Document, canvas: &HtmlCanvasElement, ask: AskMaster) -> Self {
        let act = |c: Click| {
            with(|a| a.petition_click(&c));
        };
        Self {
            desk: Desk::default(),
            panel: Panel::new(doc, ids::ASKS_LIST, ids::ASKS_SAID, act),
            section: by_id(doc, ids::ASKS),
            rows: Vec::new(),
            paper: Paper::mount(doc, canvas),
            sent: None,
            ask,
            read: false,
        }
    }

    fn say(&self, text: &str) {
        if let Some(p) = &self.panel {
            p.say(text);
        }
    }
}

/// Lê ao abrir, até conseguir, e, com um pedido aberto, de tempo em tempo.
pub(super) fn start(doc: &Document) {
    keep_reading(doc, READ_MS, || {
        with(|a| {
            if a.asks.desk.has_open() || !a.asks.read {
                a.read_petitions();
            }
        });
    });
    with(Player::read_petitions);
}

impl Paper {
    fn mount(doc: &Document, canvas: &HtmlCanvasElement) -> Option<Self> {
        let block = canvas.closest(".grid-jogo").ok()??;
        let el = child(doc, &block, "div", "grid-pedir")?;
        el.set_hidden(true);
        let _ = el.set_attribute("role", "dialog");
        let _ = el.set_attribute("aria-label", "Outra coisa");
        let head = child(doc, &el, "div", "grid-menu-topo")?;
        child(doc, &head, "div", "grid-menu-nome")?.set_text_content(Some("Outra coisa"));
        let title = child(doc, &head, "div", "grid-menu-quem")?;
        let label = child(doc, &el, "label", "")?;
        child(doc, &label, "span", "")?
            .set_text_content(Some("Diga ao Mestre o que a sua peça tenta fazer:"));
        let text: HtmlTextAreaElement = child(doc, &label, "textarea", "")?.dyn_into().ok()?;
        text.set_rows(4);
        let foot = child(doc, &el, "div", "grid-pedir-pe")?;
        let send = button(doc, &foot, "Pedir ao Mestre", SEND)?;
        let back = button(doc, &foot, "Voltar", BACK)?;
        let count = child(doc, &foot, "span", "grid-menu-quem")?;
        let said = child(doc, &el, "p", "grid-pedir-fala")?;
        let _ = said.set_attribute("role", "status");
        listen(text.as_ref(), "input", true, |_: web_sys::Event| {
            with(|a| a.paper_changed());
        });
        listen(send.as_ref(), "click", true, |_: web_sys::Event| {
            with(Player::ask_master);
        });
        listen(back.as_ref(), "click", true, |_: web_sys::Event| {
            with(Player::close_paper);
        });
        listen(el.as_ref(), "keydown", false, |e: KeyboardEvent| {
            if e.key() == "Escape" {
                // o Esc da página soltaria a peça escolhida
                e.prevent_default();
                e.stop_propagation();
                with(Player::close_paper);
            }
        });
        Some(Self {
            el,
            title,
            text,
            count,
            said,
            send,
            about: (0, (0, 0)),
        })
    }

    fn is_open(&self) -> bool {
        !self.el.hidden()
    }

    /// Ainda tem o que saiu em `d`, e não outro texto, nem o de outra peça.
    fn holds(&self, d: &Draft) -> bool {
        self.about.0 == d.piece && self.text.value() == d.text
    }
}

impl Row {
    fn new(p: &Panel, id: &str) -> Option<Self> {
        let doc = &p.doc;
        let el = p.row(id)?;
        let what = child(doc, &el, "p", "pedido-texto")?;
        let who = child(doc, &what, "b", "")?;
        let words_el = words(doc, &what, "")?;
        let foot = child(doc, &el, "div", "pedido-pe")?;
        let cancel = button(doc, &foot, "Desistir", CANCEL)?;
        let confirm = button(doc, &foot, "Confirmar", CONFIRM)?;
        let state = child(doc, &el, "p", "pedido-estado")?;
        let _ = state.set_attribute("role", "status");
        let answer = child(doc, &el, "p", "pedido-resposta")?;
        child(doc, &answer, "b", "")?.set_text_content(Some("O Mestre escreveu: "));
        let said = words(doc, &answer, "")?;
        Some(Self {
            shown: None,
            faint: false,
            el,
            who,
            state,
            answer: said,
            words: words_el,
            confirm,
            cancel,
        })
    }

    /// Mostra `p`. Diz se algo mudou.
    fn show(
        &mut self,
        panel: &Panel,
        p: &Petition,
        (who, faint): (&str, bool),
        closed: bool,
    ) -> bool {
        put(&self.who, &format!("{who}: "));
        // a mesa recusa a ação da desmaiada
        let can = p.can_confirm() && !closed && !faint;
        let open = p.is_open() && !closed;
        // com o preço trocado, um Enter no Confirmar aceitaria o que a pessoa ainda não leu
        let moved = self.shown.as_ref().is_some_and(|s| s.offer != p.offer);
        let lost = ((!can || moved) && panel.focused(&self.confirm))
            || (!open && panel.focused(&self.cancel));
        // o lugar do Confirmar fica guardado enquanto o pedido está aberto
        let _ = self
            .confirm
            .style()
            .set_property("visibility", if can { "visible" } else { "hidden" });
        self.confirm.set_hidden(!open);
        self.cancel.set_hidden(!open);
        if lost {
            rest_on(&self.state);
        }
        put(&self.state, &p.with_faint(faint, p.to_player()));
        let woke = std::mem::replace(&mut self.faint, faint) != faint;
        if self.shown.as_ref() == Some(p) {
            return woke;
        }
        put(&self.words, &p.text);
        put(&self.answer, p.answer.as_deref().unwrap_or_default());
        if let Some(line) = self.answer.parent_element() {
            let _ = line.toggle_attribute_with_force("hidden", p.answer.is_none());
        }
        self.shown = Some(p.clone());
        true
    }
}

impl Player {
    pub(super) fn read_petitions(&mut self) {
        let Some(turn) = self.asks.desk.start_reading() else {
            return;
        };
        let pending = (self.asks.ask)(Gesture::Read);
        spawn_local(async move {
            let got = pending.await;
            with(|a| a.petitions_came(turn, got));
        });
    }

    fn petitions_came(&mut self, turn: u32, got: Result<String, String>) {
        let list = match got.map(|body| crate::petition::read_list(&body)) {
            Ok(Some(list)) => list,
            other => {
                if self.asks.desk.end_reading(turn) && self.asks.desk.has_open() {
                    self.asks.say(&unread(&other.err().unwrap_or_default()));
                }
                return;
            }
        };
        let first = self.asks.rows.is_empty();
        let Some(changed) = self.asks.desk.read(turn, list) else {
            return;
        };
        self.asks.read = true;
        let answered = changed
            .iter()
            .any(|p| !matches!(p.state, State::Waiting | State::Cancelled));
        self.asks.say("");
        self.refresh_petitions();
        if answered && !first && !self.waiting {
            let at = self.panels_at();
            self.say(Some(&format!(
                "O Mestre respondeu ao seu pedido: a resposta está {at}."
            )));
        }
    }

    fn panels_at(&self) -> &'static str {
        let doc = self.stage.win.document();
        doc.map_or("embaixo do tabuleiro", |d| drawer::place(&d))
    }

    /// As linhas como a lista está agora.
    pub(super) fn refresh_petitions(&mut self) {
        let asks = &mut self.asks;
        let Some(panel) = &mut asks.panel else { return };
        let mut stirred = false;
        let list = asks.desk.list();
        asks.rows.retain(|r| {
            let stays = r
                .shown
                .as_ref()
                .is_some_and(|s| list.iter().any(|p| p.id == s.id));
            if !stays {
                panel.drop_row(&r.el);
                stirred = true;
            }
            stays
        });
        for p in list {
            let at = asks
                .rows
                .iter()
                .position(|r| r.shown.as_ref().is_some_and(|s| s.id == p.id));
            let at = at.or_else(|| {
                asks.rows.push(Row::new(panel, &p.id)?);
                asks.rows.len().checked_sub(1)
            });
            if let Some(r) = at.and_then(|i| asks.rows.get_mut(i)) {
                stirred |= r.show(
                    panel,
                    p,
                    (&self.seat.label(p.piece), self.seat.is_faint(p.piece)),
                    self.closed,
                );
            }
        }
        if stirred {
            panel.stirred();
        }
        if let Some(s) = &asks.section {
            let _ = s.toggle_attribute_with_force("hidden", asks.rows.is_empty());
        }
    }

    /// Abre a caixa no lugar do menu, com o que já se tinha escrito para a mesma peça.
    pub(super) fn open_paper(&mut self, piece: u32, at: (i32, i32), spot: (f64, f64)) {
        let who = who_line(
            Some(&self.seat.label(piece)),
            self.seat.board().clock().phase(piece),
            self.seat.posture(piece),
        );
        let Some(p) = &mut self.asks.paper else {
            return;
        };
        if p.about.0 != piece {
            p.text.set_value("");
        }
        p.about = (piece, at);
        put(&p.title, &who);
        put(&p.said, "");
        p.el.set_hidden(false);
        beside(&p.el, spot);
        self.paper_changed();
        if let Some(p) = &self.asks.paper {
            let _ = p.text.focus_with_options(&stay_still());
        }
    }

    pub(super) fn close_paper(&mut self) {
        if let Some(p) = self.asks.paper.as_ref().filter(|p| p.is_open()) {
            p.el.set_hidden(true);
            let _ = self.stage.canvas().focus_with_options(&stay_still());
        }
    }

    fn paper_changed(&mut self) {
        let busy = self.asks.desk.busy();
        if let Some(p) = &self.asks.paper {
            let (count, fits) = count_letters(&p.text.value());
            put(&p.count, &count);
            // com o pedido no ar o botão segue aceso: apagado, ele perderia o foco
            p.send.set_disabled(!fits && !busy);
        }
    }

    fn ask_master(&mut self) {
        let Some(p) = &self.asks.paper else { return };
        let text = p.text.value();
        if !count_letters(&text).1 {
            return;
        }
        if !self.asks.desk.start() {
            return put(&p.said, WAIT);
        }
        put(&p.said, "Mandando…");
        let (piece, at) = p.about;
        let draft = Draft { piece, at, text };
        let id = match &self.asks.sent {
            Some((d, id)) if *d == draft => id.clone(),
            _ => request_id(&self.stage.win),
        };
        let gesture = Gesture::Ask {
            id: id.clone(),
            piece,
            at,
            text: draft.text.clone(),
        };
        self.asks.sent = Some((draft, id));
        let pending = (self.asks.ask)(gesture);
        spawn_local(async move {
            let got = pending.await;
            with(|a| a.asked(got));
        });
    }

    fn asked(&mut self, got: Result<String, String>) {
        let reply = got.map(|body| crate::petition::read_reply(&body));
        let mut kept = None;
        let why = match reply {
            Ok(Some(Reply::Now { petition, .. })) => {
                kept = Some(petition);
                None
            }
            Ok(Some(Reply::Refused(phrase))) => Some(refusal_line(&phrase)),
            Ok(None) => Some("O pedido não foi: a resposta da mesa não se lê.".to_owned()),
            Err(why) => Some(format!("O pedido não foi: {why}.")),
        };
        let done = kept.is_some();
        self.asks.desk.finish(kept);
        // enquanto o pedido ia, a pessoa pode ter mexido no texto, ou estar escrevendo o de outra peça
        let same = match (&self.asks.paper, &self.asks.sent) {
            (Some(p), Some((d, _))) => p.holds(d),
            _ => false,
        };
        if done {
            self.asks.sent = None;
            if same {
                if let Some(p) = &self.asks.paper {
                    p.text.set_value("");
                }
                self.close_paper();
            } else if let Some(p) = &self.asks.paper {
                put(&p.said, "O pedido de antes já foi. Este texto, não.");
            }
            let at = self.panels_at();
            self.say(Some(&format!(
                "O pedido foi ao Mestre. A resposta aparece {at}."
            )));
        } else {
            match self.asks.paper.as_ref().filter(|p| same && p.is_open()) {
                Some(p) => put(&p.said, why.as_deref().unwrap_or_default()),
                None => {
                    if let Some(p) = &self.asks.paper {
                        put(&p.said, "");
                    }
                    self.say(why.as_deref());
                }
            }
        }
        self.refresh_petitions();
        self.paper_changed();
        self.read_petitions();
    }

    fn petition_click(&mut self, c: &Click) {
        let asks = &mut self.asks;
        let Some(panel) = &asks.panel else { return };
        if panel.too_early(c) {
            return panel.say(MOVED);
        }
        // o preço que vai é o que a linha mostra
        let shown = asks
            .rows
            .iter()
            .find_map(|r| r.shown.as_ref().filter(|s| s.id == c.id));
        let Some(shown) = shown else { return };
        let id = shown.id.clone();
        let gesture = match c.does.as_str() {
            CONFIRM => Gesture::Confirm {
                id,
                offer: shown.offer,
            },
            CANCEL => Gesture::Cancel { id },
            _ => return,
        };
        if !asks.desk.start() {
            return panel.say(WAIT);
        }
        panel.say("Esperando a mesa…");
        let confirming = matches!(gesture, Gesture::Confirm { .. });
        let pending = (asks.ask)(gesture);
        spawn_local(async move {
            let got = pending.await;
            with(|a| a.petition_answered(confirming, got));
        });
    }

    fn petition_answered(&mut self, confirming: bool, got: Result<String, String>) {
        let mut now = None;
        let said = match got.map(|body| crate::petition::read_reply(&body)) {
            Ok(Some(Reply::Now { petition, done })) => {
                let moved = confirming && !done && petition.state == State::Offered;
                now = Some(petition);
                if moved {
                    "O preço mudou, e nada foi declarado: confira antes de confirmar.".to_owned()
                } else {
                    String::new()
                }
            }
            Ok(Some(Reply::Refused(phrase))) => refusal_line(&phrase),
            Ok(None) => "O gesto não valeu: a resposta da mesa não se lê.".to_owned(),
            Err(why) => format!("Sem resposta da mesa: {why}. A tela vai conferir."),
        };
        self.asks.desk.finish(now);
        self.refresh_petitions();
        self.asks.say(&said);
        self.read_petitions_quietly();
    }

    /// A leitura depois de um gesto não apaga o que se acabou de dizer dele.
    fn read_petitions_quietly(&mut self) {
        let Some(turn) = self.asks.desk.start_reading() else {
            return;
        };
        let pending = (self.asks.ask)(Gesture::Read);
        spawn_local(async move {
            let list = pending.await.ok();
            let list = list.and_then(|b| crate::petition::read_list(&b));
            with(|a| {
                let Some(list) = list else {
                    a.asks.desk.end_reading(turn);
                    return;
                };
                if a.asks.desk.read(turn, list).is_some() {
                    a.refresh_petitions();
                }
            });
        });
    }
}
