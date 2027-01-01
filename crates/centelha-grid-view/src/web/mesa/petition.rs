//! Os pedidos dos jogadores ("Outra coisa…") na tela do Mestre: a lista dos abertos, com o ponto de cada um marcado no
//! tabuleiro, e as respostas. Todo gesto leva a proposta que a linha mostrava, e quem acerta a tela é a resposta do servidor.

use wasm_bindgen::JsCast;
use web_sys::{Document, Element, HtmlButtonElement, HtmlElement, HtmlInputElement};

use super::{Line, LineKind, Mesa, by_id, click, ids, with};
use crate::mesa::{self as m, Aside};
use crate::petition::{
    Desk, LETTERS, MOVED, Petition, Reply, SUGGESTED, State, Verdict, read_list, read_reply,
    typed_ruler, unread,
};
use crate::web::drawer;
use crate::web::petition::{Click, Panel, button, child, keep_reading, put, rest_on, words};

/// De quanto em quanto tempo se lê.
const READ_MS: i32 = 10_000;
const REFUSE: &str = "recusar";
const FREE: &str = "de-graca";
const PRICE: &str = "preco";
const WITHDRAW: &str = "retirar";
/// O que se diz do gesto que encontrou outro no ar.
const WAIT: &str = "A mesa ainda está respondendo: espere um instante e faça de novo.";

struct Row {
    shown: Option<Petition>,
    el: HtmlElement,
    who: HtmlElement,
    words: HtmlElement,
    state: HtmlElement,
    answer: HtmlInputElement,
    windup: HtmlInputElement,
    recovery: HtmlInputElement,
    /// Os botões, cada um com o estado do pedido em que ele vale.
    buttons: Vec<(HtmlButtonElement, &'static [State])>,
    /// A marca do ponto no tabuleiro.
    mark: Option<HtmlElement>,
}

pub(super) struct Asks {
    pub(super) desk: Desk,
    panel: Option<Panel>,
    rows: Vec<Row>,
    /// Quantos há, no botão que leva até eles.
    count: Option<Element>,
    /// A fala da lista é da leitura: a que ainda não chegou, ou a que falhou.
    unread: bool,
    /// O gesto acabou de dizer algo, que a leitura logo depois dele não apaga ao falhar.
    fresh: bool,
}

impl Asks {
    pub(super) fn new(doc: &Document) -> Self {
        let act = |c: Click| {
            with(|a| a.petition_click(&c));
        };
        Self {
            desk: Desk::default(),
            panel: Panel::new(doc, ids::ASKS_LIST, ids::ASKS_SAID, act),
            rows: Vec::new(),
            count: by_id(doc, ids::ASKS_COUNT),
            unread: true,
            fresh: false,
        }
    }

    fn say(&self, text: &str) {
        if let Some(p) = &self.panel {
            p.say(text);
        }
    }
}

pub(super) fn wire(doc: &Document) {
    keep_reading(doc, READ_MS, || {
        with(Mesa::read_petitions);
    });
    click(doc, ids::ASKS_GO, |a| {
        if let Some(doc) = a.stage.win.document() {
            go_to(&doc, ids::ASKS_TITLE);
        }
    });
}

/// Leva a tela e o foco ao título `title` dos painéis, na página ou na gaveta da tela cheia.
pub(super) fn go_to(doc: &Document, title: &str) {
    if let Some(t) = by_id(doc, title).and_then(|t| t.dyn_into().ok()) {
        let t: HtmlElement = t;
        if !drawer::show(doc, title) {
            t.scroll_into_view();
        }
        rest_on(&t);
    }
}

impl Row {
    fn new(p: &Panel, id: &str) -> Option<Self> {
        let doc = &p.doc;
        let el = p.row(id)?;
        let what = child(doc, &el, "p", "pedido-texto")?;
        let who = child(doc, &what, "b", "")?;
        let said = words(doc, &what, "")?;
        let field = |at: &Element, text: &str, class: &str| -> Option<HtmlInputElement> {
            let label = child(doc, at, "label", class)?;
            child(doc, &label, "span", "")?.set_text_content(Some(text));
            let input: HtmlInputElement = child(doc, &label, "input", "")?.dyn_into().ok()?;
            input.set_autocomplete("off");
            Some(input)
        };
        let answer = field(&el, "Resposta, se quiser", "pedido-campo")?;
        let foot = child(doc, &el, "div", "pedido-pe")?;
        let ticks = |text: &str, n: u32, min: &str| {
            let input = field(&foot, text, "pedido-ticks")?;
            input.set_type("number");
            input.set_min(min);
            input.set_max("60");
            input.set_value(&n.to_string());
            Some(input)
        };
        let [windup, _, recovery] = SUGGESTED;
        let windup = ticks("Preparo", windup, "1")?;
        child(doc, &foot, "span", "pedido-ticks")?.set_text_content(Some("Ação 1"));
        let recovery = ticks("Recuperação", recovery, "0")?;
        let price = button(doc, &foot, "Pôr preço", PRICE)?;
        let foot = child(doc, &el, "div", "pedido-pe")?;
        let free = button(doc, &foot, "De graça", FREE)?;
        let refuse = button(doc, &foot, "Recusar", REFUSE)?;
        let withdraw = button(doc, &foot, "Retirar o preço", WITHDRAW)?;
        let state = child(doc, &el, "p", "pedido-estado")?;
        let _ = state.set_attribute("role", "status");
        Some(Self {
            shown: None,
            el,
            who,
            words: said,
            state,
            answer,
            windup,
            recovery,
            buttons: vec![
                (price, &[State::Waiting, State::Offered]),
                (free, &[State::Waiting]),
                (refuse, &[State::Waiting]),
                (withdraw, &[State::Offered]),
            ],
            mark: None,
        })
    }

    /// Mostra `p`. O que o Mestre está digitando fica. Diz se algo mudou.
    fn show(
        &mut self,
        panel: &Panel,
        p: &Petition,
        (who, faint): (&str, bool),
        closed: bool,
    ) -> bool {
        put(&self.who, &format!("{who}: "));
        let mut lost = false;
        for (b, when) in &self.buttons {
            let on = !closed && when.contains(&p.state);
            lost |= !on && panel.focused(b);
            // o lugar de cada um fica guardado: nenhum entra embaixo do ponteiro no lugar de outro
            let _ = b
                .style()
                .set_property("visibility", if on { "visible" } else { "hidden" });
        }
        if lost {
            rest_on(&self.state);
        }
        put(&self.state, &p.with_faint(faint, p.to_master()));
        if self.shown.as_ref() == Some(p) {
            return false;
        }
        put(&self.words, &p.text);
        self.shown = Some(p.clone());
        true
    }

    fn is(&self, id: &str) -> bool {
        self.shown.as_ref().is_some_and(|s| s.id == id)
    }
}

/// O que a lista diz quando não há nada a dizer dela.
fn calm(some: bool) -> &'static str {
    if some { "" } else { "Nenhum pedido aberto." }
}

impl Mesa {
    pub(super) fn read_petitions(&mut self) {
        if let Some(turn) = self.asks.desk.start_reading() {
            self.ask_in(Aside::Petitions, turn);
        }
    }

    /// A lista chegou. Sem ela, fica o que já se sabia, e a próxima leitura tenta de novo.
    pub(super) fn petitions_came(&mut self, got: Result<String, String>, turn: u32) {
        let fresh = std::mem::take(&mut self.asks.fresh);
        let list = match got.map(|body| read_list(&body)) {
            Ok(Some(list)) => list,
            other => {
                if self.asks.desk.end_reading(turn) && !fresh {
                    self.asks.unread = true;
                    self.asks.say(&unread(&other.err().unwrap_or_default()));
                }
                return;
            }
        };
        let known: Vec<String> = self.asks.desk.list().iter().map(|p| p.id.clone()).collect();
        let Some(changed) = self.asks.desk.read(turn, list) else {
            return;
        };
        for p in changed {
            let old = known.contains(&p.id);
            if p.is_open() && !old {
                let text = format!("Pedido de {}: {}", self.petitioner(&p), p.text);
                self.lines.push(Line::new(text, LineKind::Notice));
            } else if !p.is_open() && old {
                self.tell_end(&p);
            }
        }
        self.asks.desk.keep_open();
        self.refresh_petitions();
        if std::mem::take(&mut self.asks.unread) {
            self.asks.say(calm(self.asks.desk.has_open()));
        }
        self.refresh_panels();
    }

    /// O pedido saiu da lista: como ele acabou fica no registro.
    fn tell_end(&mut self, p: &Petition) {
        let text = format!("O pedido de {}: {}", self.petitioner(p), p.to_master());
        self.say(text);
    }

    /// A peça de quem pediu. Fora do mapa, ou já de outro, quem diz é o nome do jogador.
    fn petitioner(&self, p: &Petition) -> String {
        let player = p.by.and_then(|n| self.table.people().player(n));
        match player.filter(|_| p.away) {
            Some(name) => crate::combat::shown_name(name),
            None => self.table.label(p.piece),
        }
    }

    /// As linhas e as marcas como a lista está agora.
    pub(super) fn refresh_petitions(&mut self) {
        let names: Vec<String> = self
            .asks
            .desk
            .list()
            .iter()
            .map(|p| self.petitioner(p))
            .collect();
        let asks = &mut self.asks;
        let list = asks.desk.list();
        if let Some(e) = &asks.count {
            put(e, &list.len().to_string());
        }
        let Some(panel) = &mut asks.panel else { return };
        let mut stirred = false;
        asks.rows.retain(|r| {
            let stays = list.iter().any(|p| r.is(&p.id));
            if !stays {
                panel.drop_row(&r.el);
                if let Some(e) = &r.mark {
                    e.remove();
                }
                stirred = true;
            }
            stays
        });
        for (p, who) in list.iter().zip(&names) {
            let at = asks.rows.iter().position(|r| r.is(&p.id)).or_else(|| {
                asks.rows.push(Row::new(panel, &p.id)?);
                asks.rows.len().checked_sub(1)
            });
            let Some(r) = at.and_then(|i| asks.rows.get_mut(i)) else {
                continue;
            };
            stirred |= r.show(panel, p, (who, self.table.is_faint(p.piece)), self.closed);
            let text = format!("Pedido de {who}");
            let same = |e: &HtmlElement| e.get_attribute("data-nome").as_deref() == Some(&text);
            if !r.mark.as_ref().is_some_and(same) {
                if let Some(e) = r.mark.take() {
                    e.remove();
                }
                r.mark = self.stage.new_label("grid-rotulo grid-pedido", &text);
                self.stage.request();
            }
        }
        if stirred {
            panel.stirred();
            panel.say(calm(!list.is_empty()));
            self.stage.request();
        }
    }

    /// Leva a marca de cada pedido ao ponto dele.
    pub(super) fn place_petitions(&mut self) {
        for r in &self.asks.rows {
            if let (Some(e), Some(p)) = (&r.mark, &r.shown) {
                self.stage.place_mark(e, p.at);
            }
        }
    }

    fn petition_click(&mut self, c: &Click) {
        let held = m::held(self.stuck, self.closed, false);
        let asks = &mut self.asks;
        let Some(panel) = &asks.panel else { return };
        if panel.too_early(c) {
            return panel.say(MOVED);
        }
        if let Some(why) = held {
            return panel.say(why);
        }
        let Some(r) = asks.rows.iter().find(|r| r.is(&c.id)) else {
            return;
        };
        let Some(shown) = &r.shown else { return };
        let verdict = match c.does.as_str() {
            REFUSE => Verdict::Refuse,
            FREE => Verdict::Free,
            WITHDRAW => Verdict::Withdraw,
            PRICE => match typed_ruler(&r.windup.value(), &r.recovery.value()) {
                Ok(ruler) => Verdict::Price(ruler),
                Err(why) => return panel.say(why),
            },
            _ => return,
        };
        let text = r.answer.value().trim().to_owned();
        if text.chars().count() > LETTERS {
            return panel.say("A resposta é de até 300 letras.");
        }
        let text = Some(text).filter(|t| !t.is_empty() && verdict != Verdict::Withdraw);
        let what = Aside::Verdict {
            id: shown.id.clone(),
            offer: shown.offer,
            verdict,
            text,
        };
        if !asks.desk.start() {
            return panel.say(WAIT);
        }
        panel.say("Esperando a mesa…");
        self.ask(what);
    }

    /// O servidor respondeu ao gesto: a tela fica com o pedido como ele está lá.
    pub(super) fn judged(&mut self, verdict: Verdict, offer: u64, got: Result<String, String>) {
        let mut now = None;
        let said = match got.map(|body| read_reply(&body)) {
            Ok(Some(Reply::Now { petition, .. })) => {
                let done = verdict.did(&petition, offer);
                now = Some(petition);
                if done {
                    ""
                } else {
                    "O pedido já tinha mudado, e o gesto não valeu: confira como ele está."
                }
                .to_owned()
            }
            Ok(Some(Reply::Refused(phrase))) => crate::combat::refusal_line(&phrase),
            Ok(None) => "O gesto não valeu: a resposta da mesa não se lê.".to_owned(),
            Err(why) => format!("A resposta não foi: {why}."),
        };
        let ended = now.as_ref().filter(|p| !p.is_open()).cloned();
        self.asks.desk.finish(now);
        if let Some(p) = ended {
            self.tell_end(&p);
        }
        self.asks.desk.keep_open();
        self.refresh_petitions();
        if !said.is_empty() || self.asks.desk.has_open() {
            self.asks.say(&said);
        }
        self.asks.unread = false;
        self.asks.fresh = !said.is_empty();
        self.refresh_panels();
        self.read_petitions();
    }
}
