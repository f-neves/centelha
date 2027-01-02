//! O painel de pôr uma peça na tela do Mestre (F7d): de onde ela vem, os campos, o clique armado e o que fazer com a
//! resposta. As contas e as frases são do [`crate::mesa::place`].

use wasm_bindgen::JsCast;
use wasm_bindgen_futures::spawn_local;
use web_sys::{Document, Event, HtmlElement, HtmlInputElement, HtmlSelectElement};

use centelha_grid::Point;
use centelha_grid::board::Owner;

use super::super::fetch_text;
use super::{Armed, Line, LineKind, Mesa, by_id, click, ids, listen, with};
use crate::mesa::place::{
    Climb, Creature, MEDIUM_CM, Origin, Placed, Placing, REACH_MISSING, Sheet, next_name,
    read_creatures, read_sheets, search,
};
use crate::mesa::{Aside, OwnPiece, snap};

/// De onde a peça vem, na ordem dos `id` da página.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum From {
    #[default]
    Creature,
    Sheet,
    Improvised,
}

const FROM: [From; 3] = [From::Creature, From::Sheet, From::Improvised];

/// O nome que a improvisada recebe se o Mestre não escreve outro.
const IMPROVISED_NAME: &str = "Improvisada";
const NO_SHEETS: &str =
    "As fichas da mesa não vieram. A tela pede de novo quando você abre esta aba ou o painel.";
/// Os lados, como nas opções da página.
const PLAYERS_SIDE: &str = "0";
const ENEMIES_SIDE: &str = "1";

/// O que o painel guarda.
#[derive(Debug, Default)]
pub(super) struct Places {
    /// O painel está em uso: à vista, ou recolhido na linha com o clique armado.
    open: bool,
    from: From,
    /// A peça preparada, com o clique armado.
    ready: Option<Placing>,
    /// O nome no campo é do Mestre: a escolha seguinte não o troca.
    typed: bool,
    /// Os nomes que esta tela já deu.
    used: Vec<String>,
    /// O bestiário, e se ele já foi pedido.
    creatures: Vec<Creature>,
    asked: bool,
    sheets: Vec<Sheet>,
    /// As fichas não vieram: a aba Ficha diz e pede de novo.
    sheets_failed: bool,
    /// O Mestre mexeu no dono ou em "entra escondida" depois da última origem: a lista que chega não os troca.
    by_hand: bool,
    /// Como cada criatura escala, pelo que o servidor já disse neste combate.
    climbs: Vec<(String, Climb)>,
    /// A criatura cuja escalada está nos campos.
    climb_of: Option<String>,
}

fn input(doc: &Document, id: &str) -> Option<HtmlInputElement> {
    by_id(doc, id)?.dyn_into().ok()
}

fn list(doc: &Document, id: &str) -> Option<HtmlSelectElement> {
    by_id(doc, id)?.dyn_into().ok()
}

fn chosen(doc: &Document, id: &str) -> String {
    list(doc, id).map(|l| l.value()).unwrap_or_default()
}

fn show(doc: &Document, id: &str, on: bool) {
    if let Some(e) = by_id(doc, id) {
        let _ = e.toggle_attribute_with_force("hidden", !on);
    }
}

fn say(doc: &Document, id: &str, text: &str) {
    if let Some(e) = by_id(doc, id) {
        e.set_text_content(Some(text));
    }
}

/// O alcance digitado é de uma criatura só: a linha some, e o valor sai.
fn forget_reach(doc: &Document) {
    show(doc, ids::PLACE_REACH_ROW, false);
    if let Some(i) = input(doc, ids::PLACE_REACH) {
        i.set_value("");
    }
}

fn focus(doc: &Document, id: &str) {
    if let Some(e) = by_id(doc, id).and_then(|e| e.dyn_into::<HtmlElement>().ok()) {
        let _ = e.focus();
    }
}

fn on(doc: &Document, id: &str, event: &str, f: fn(&mut Mesa, &Document)) {
    if let Some(e) = by_id(doc, id) {
        let doc = doc.clone();
        listen(e.as_ref(), event, true, move |_: Event| {
            with(|a| f(a, &doc));
        });
    }
}

/// Troca as opções da lista, cada uma com o valor e o rótulo (sempre como texto), e mantém a escolhida se ela ficou.
fn fill(doc: &Document, id: &str, options: impl Iterator<Item = (String, String)>) {
    let Some(el) = list(doc, id) else { return };
    let was = el.value();
    el.set_text_content(None);
    for (value, label) in options {
        if let Ok(o) = doc.create_element("option") {
            let _ = o.set_attribute("value", &value);
            o.set_text_content(Some(&label));
            let _ = el.append_child(&o);
        }
    }
    el.set_value(&was);
}

pub(super) fn wire(doc: &Document) {
    click(doc, ids::PLACE, Mesa::toggle_places);
    click(doc, ids::PLACE_ARM, Mesa::get_ready);
    click(doc, ids::PLACE_STOP, Mesa::stop_placing);
    for id in ids::PLACE_FROM {
        on(doc, id, "change", Mesa::origin_changed);
    }
    on(doc, ids::PLACE_SEARCH, "input", |a, doc| {
        a.places.fill_creatures(doc);
        a.suggest(doc);
    });
    on(doc, ids::PLACE_FOUND, "change", |a, doc| {
        forget_reach(doc);
        a.suggest(doc);
    });
    on(doc, ids::PLACE_SHEET, "change", Mesa::sheet_chosen);
    on(doc, ids::PLACE_NAME, "input", |a, doc| {
        a.places.typed = input(doc, ids::PLACE_NAME).is_some_and(|i| !i.value().trim().is_empty());
    });
    // peça escondida é sempre do Mestre: quem mudou por último vale, e a tela diz o que mudou junto
    on(doc, ids::PLACE_HIDDEN, "change", |a, doc| {
        a.places.by_hand = true;
        let hidden = input(doc, ids::PLACE_HIDDEN).is_some_and(|i| i.checked());
        if hidden && !chosen(doc, ids::PLACE_OWNER).is_empty() {
            if let Some(l) = list(doc, ids::PLACE_OWNER) {
                l.set_selected_index(0);
            }
            say(
                doc,
                ids::PLACE_SAID,
                "Peça escondida é sempre do Mestre: o dono passou a ser você.",
            );
        }
    });
    on(doc, ids::PLACE_OWNER, "change", |a, doc| {
        a.places.by_hand = true;
        let hidden = input(doc, ids::PLACE_HIDDEN).filter(|i| i.checked());
        if let Some(i) = hidden
            && !chosen(doc, ids::PLACE_OWNER).is_empty()
        {
            i.set_checked(false);
            say(
                doc,
                ids::PLACE_SAID,
                "Peça de jogador não entra escondida: ela vai entrar à vista.",
            );
        }
    });
}

fn settle_owner(doc: &Document, owner: Option<u32>, only_master: bool) {
    if let Some(l) = list(doc, ids::PLACE_OWNER) {
        l.set_value(&owner.map(|n| n.to_string()).unwrap_or_default());
        // o dono da ficha não está na lista: já saiu da mesa, ou os jogadores ainda não vieram
        if l.selected_index() < 0 {
            l.set_selected_index(0);
        }
        l.set_disabled(only_master);
    }
}

fn chosen_owner(doc: &Document) -> Owner {
    chosen(doc, ids::PLACE_OWNER)
        .parse()
        .map_or(Owner::Master, Owner::Player)
}

impl Places {
    /// As criaturas achadas pela procura. Uma fica sempre escolhida; se ela mudou, o alcance digitado era de outra.
    fn fill_creatures(&self, doc: &Document) {
        let was = chosen(doc, ids::PLACE_FOUND);
        let what = input(doc, ids::PLACE_SEARCH)
            .map(|i| i.value())
            .unwrap_or_default();
        let found = search(&self.creatures, &what);
        let none = found.is_empty() && !self.creatures.is_empty();
        fill(
            doc,
            ids::PLACE_FOUND,
            found.iter().map(|c| (c.id.clone(), c.name.clone())),
        );
        if let Some(l) = list(doc, ids::PLACE_FOUND)
            && l.selected_index() < 0
        {
            l.set_selected_index(0);
        }
        if chosen(doc, ids::PLACE_FOUND) != was {
            forget_reach(doc);
        }
        say(
            doc,
            ids::PLACE_SAID,
            if none {
                "Nenhuma criatura com esse nome."
            } else {
                ""
            },
        );
    }

    fn creature(&self, doc: &Document) -> Option<&Creature> {
        let id = chosen(doc, ids::PLACE_FOUND);
        self.creatures.iter().find(|c| c.id == id)
    }

    /// A escalada conhecida da criatura escolhida.
    fn known_climb(&self, doc: &Document) -> Option<(&str, Climb)> {
        let id = &self
            .creature(doc)
            .filter(|_| self.from == From::Creature)?
            .id;
        let (id, climb) = self.climbs.iter().find(|c| c.0 == *id)?;
        Some((id, *climb))
    }

    /// Os campos da escalada: à vista só na criatura de que o servidor já a mandou, com a dela até o Mestre mexer.
    fn fill_climb(&mut self, doc: &Document) {
        let known = self.known_climb(doc).map(|(id, c)| (id.to_owned(), c));
        show(doc, ids::PLACE_CLIMB_ROW, known.is_some());
        if let Some((id, climb)) = &known
            && self.climb_of.as_ref() != Some(id)
        {
            for (id, on) in [
                (ids::PLACE_CLIMBS, true),
                (ids::PLACE_CLIMB_CEILING, climb.ceiling),
            ] {
                if let Some(i) = input(doc, id) {
                    i.set_checked(on);
                }
            }
            if let Some(i) = input(doc, ids::PLACE_CLIMB_STEP) {
                i.set_value(&climb.battle.to_string());
            }
        }
        self.climb_of = known.map(|k| k.0);
    }

    fn sheet(&self, doc: &Document) -> Option<&Sheet> {
        let id = chosen(doc, ids::PLACE_SHEET);
        self.sheets.iter().find(|s| s.id == id)
    }
}

impl Mesa {
    fn page(&self) -> Option<Document> {
        self.stage.win.document()
    }

    /// O botão "Pôr uma peça": abre o painel ou o fecha. Com o clique armado, desiste dele.
    fn toggle_places(&mut self) {
        if self.armed == Some(Armed::Place) {
            self.stop_placing();
            return;
        }
        self.places.open = !self.places.open;
        self.arm(None);
        if self.places.open {
            self.ask(Aside::Players);
            self.ask(Aside::Sheets);
            self.load_creatures();
            if let Some(doc) = self.page() {
                self.suggest(&doc);
            }
        }
    }

    /// O painel, a linha e o botão, como o estado manda.
    pub(super) fn show_places(&mut self) {
        let armed = self.armed == Some(Armed::Place);
        if !armed {
            self.places.ready = None;
        }
        let Some(doc) = self.page() else { return };
        show(&doc, ids::PLACE_PANEL, self.places.open && !armed);
        show(&doc, ids::PLACE_LINE, armed);
        if let Some(b) = by_id(&doc, ids::PLACE) {
            let flag = |on: bool| if on { "true" } else { "false" };
            let _ = b.set_attribute("aria-expanded", flag(self.places.open && !armed));
        }
        let name = self.places.ready.as_ref().map(|p| p.name.as_str());
        let text = name.map_or_else(String::new, |n| {
            format!(
                "Pondo {}. Clique no tabuleiro. Pelo teclado: as setas levam o ponto, e Enter põe. Esc desiste.",
                crate::combat::shown_name(n)
            )
        });
        say(&doc, ids::PLACE_LINE_TEXT, &text);
    }

    /// Desiste do clique armado: o painel volta como estava.
    pub(super) fn stop_placing(&mut self) {
        self.arm(None);
        if let Some(doc) = self.page() {
            focus(&doc, ids::PLACE_ARM);
        }
    }

    /// Baixa o bestiário da tela, uma vez, quando o painel abre.
    fn load_creatures(&mut self) {
        if std::mem::replace(&mut self.places.asked, true) {
            return;
        }
        let url = self
            .page()
            .and_then(|d| by_id(&d, ids::PLACE_PANEL)?.get_attribute("data-bestiario"))
            .unwrap_or_default();
        let win = self.stage.win.clone();
        spawn_local(async move {
            let got = fetch_text(&win, &url).await.ok();
            let came = got.as_deref().and_then(read_creatures);
            with(|a| {
                let Some(doc) = a.page() else { return };
                if let Some(creatures) = came {
                    a.places.creatures = creatures;
                    a.places.fill_creatures(&doc);
                    a.suggest(&doc);
                } else {
                    a.places.asked = false;
                    say(
                        &doc,
                        ids::PLACE_SAID,
                        "O bestiário não carregou. Feche o painel e abra de novo.",
                    );
                }
            });
        });
    }

    /// As fichas da mesa chegaram (ou não).
    pub(super) fn sheets_came(&mut self, text: Option<&str>) {
        let Some(doc) = self.page() else { return };
        let on_sheets = self.places.from == From::Sheet;
        let Some(sheets) = text.and_then(read_sheets) else {
            self.places.sheets_failed = true;
            if on_sheets {
                say(&doc, ids::PLACE_SAID, NO_SHEETS);
            }
            return;
        };
        if std::mem::take(&mut self.places.sheets_failed) && on_sheets {
            say(&doc, ids::PLACE_SAID, "");
        }
        self.places.sheets = sheets;
        self.fill_sheets(&doc);
        self.owner_again(&doc);
    }

    /// Os jogadores da mesa chegaram: os rótulos das fichas dizem o nome deles, e o dono da ficha escolhida já pode existir.
    pub(super) fn players_came(&mut self) {
        let Some(doc) = self.page() else { return };
        if !self.places.sheets.is_empty() {
            self.fill_sheets(&doc);
        }
        self.owner_again(&doc);
    }

    /// O dono da ficha escolhida, de novo, se o Mestre não mexeu nele: a ficha pode ter vindo antes dos jogadores. A peça já
    /// preparada leva o mesmo dono.
    fn owner_again(&mut self, doc: &Document) {
        if self.places.from != From::Sheet || self.places.by_hand {
            return;
        }
        let Some(sheet) = self.places.sheet(doc) else {
            return;
        };
        settle_owner(doc, sheet.owner, sheet.opening.is_some());
        if let Some(ready) = &mut self.places.ready {
            ready.owner = chosen_owner(doc);
        }
    }

    fn fill_sheets(&self, doc: &Document) {
        let first = (String::new(), "escolha".to_owned());
        let rows = self.places.sheets.iter().map(|s| {
            let player = s.owner.and_then(|n| self.table.people().player(n));
            (s.id.clone(), s.label(player))
        });
        fill(doc, ids::PLACE_SHEET, std::iter::once(first).chain(rows));
        if chosen(doc, ids::PLACE_SHEET).is_empty()
            && let Some(l) = list(doc, ids::PLACE_SHEET)
        {
            l.set_selected_index(0);
        }
    }

    /// Trocou de onde a peça vem: os campos de cada origem, e o lado, o dono e "entra escondida" que combinam com ela.
    fn origin_changed(&mut self, doc: &Document) {
        let at = ids::PLACE_FROM
            .iter()
            .position(|id| input(doc, id).is_some_and(|i| i.checked()))
            .unwrap_or(0);
        self.places.from = FROM.get(at).copied().unwrap_or_default();
        for (i, id) in ids::PLACE_PART.iter().enumerate() {
            show(doc, id, i == at);
        }
        forget_reach(doc);
        say(doc, ids::PLACE_SAID, "");
        if self.places.from == From::Sheet {
            self.sheet_chosen(doc);
            if self.places.sheets_failed {
                say(doc, ids::PLACE_SAID, NO_SHEETS);
                self.ask(Aside::Sheets);
            }
        } else {
            self.settle_fields(doc, ENEMIES_SIDE, None, true, false);
            self.suggest(doc);
        }
    }

    /// A ficha escolhida diz de quem a peça é. A vaga não tem jogador: só entra como peça do Mestre.
    fn sheet_chosen(&mut self, doc: &Document) {
        let sheet = self.places.sheet(doc);
        let owner = sheet.and_then(|s| s.owner);
        let vacant = sheet.is_some_and(|s| s.opening.is_some());
        self.settle_fields(doc, PLAYERS_SIDE, owner, false, vacant);
        self.suggest(doc);
    }

    fn settle_fields(
        &mut self,
        doc: &Document,
        side: &str,
        owner: Option<u32>,
        hidden: bool,
        only_master: bool,
    ) {
        self.places.by_hand = false;
        if let Some(l) = list(doc, ids::PLACE_SIDE) {
            l.set_value(side);
        }
        settle_owner(doc, owner, only_master);
        if let Some(i) = input(doc, ids::PLACE_HIDDEN) {
            i.set_checked(hidden);
        }
    }

    /// As peças do Mestre chegaram: a criatura que escala passa a ter a escalada no painel.
    pub(super) fn learn_climbs(&mut self, list: &[OwnPiece]) {
        for p in list {
            if let (Some(id), Some(climb)) = (&p.creature, p.numbers.climb)
                && self.places.climbs.iter().all(|c| c.0 != *id)
            {
                self.places.climbs.push((id.clone(), climb));
            }
        }
        if let Some(doc) = self.page() {
            self.places.fill_climb(&doc);
        }
    }

    /// Sugere o nome pela origem, se o Mestre não escreveu um, e mostra a escalada da criatura.
    fn suggest(&mut self, doc: &Document) {
        self.places.fill_climb(doc);
        if self.places.typed {
            return;
        }
        let name = match self.places.from {
            From::Creature => self.places.creature(doc).map(|c| c.name.as_str()),
            From::Sheet => self.places.sheet(doc).map(Sheet::suggested),
            From::Improvised => Some(IMPROVISED_NAME),
        };
        let name = next_name(name.unwrap_or_default(), &self.places.used);
        if let Some(i) = input(doc, ids::PLACE_NAME) {
            i.set_value(&name);
        }
    }

    /// A peça como está nos campos.
    fn placing(&self, doc: &Document) -> Placing {
        let number = |id| {
            input(doc, id)
                .and_then(|i| i.value().trim().parse::<u32>().ok())
                // o que não é número não passa na conferência
                .unwrap_or(u32::MAX)
        };
        let (origin, radius) = match self.places.from {
            From::Creature => {
                let c = self.places.creature(doc);
                (
                    Origin::Creature(c.map(|c| c.id.clone()).unwrap_or_default()),
                    c.map_or(MEDIUM_CM, |c| c.radius),
                )
            }
            From::Sheet => {
                let s = self.places.sheet(doc);
                (
                    Origin::Sheet(s.map(|s| s.id.clone()).unwrap_or_default()),
                    s.map_or(MEDIUM_CM, |s| s.radius),
                )
            }
            From::Improvised => (
                Origin::Improvised {
                    wits: number(ids::PLACE_WITS),
                    alertness: number(ids::PLACE_ALERTNESS),
                    dexterity: number(ids::PLACE_DEXTERITY),
                },
                MEDIUM_CM,
            ),
        };
        let asks_reach =
            by_id(doc, ids::PLACE_REACH_ROW).is_some_and(|e| !e.has_attribute("hidden"));
        let name = input(doc, ids::PLACE_NAME).map(|i| i.value());
        Placing {
            name: crate::mesa::place::fit_name(&name.unwrap_or_default()),
            side: chosen(doc, ids::PLACE_SIDE).parse().unwrap_or(1),
            owner: chosen_owner(doc),
            hidden: self.checked(ids::PLACE_HIDDEN),
            origin,
            reach: asks_reach.then(|| number(ids::PLACE_REACH)),
            climb: self.places.known_climb(doc).map(|(_, known)| {
                self.checked(ids::PLACE_CLIMBS).then(|| {
                    let ceiling = self.checked(ids::PLACE_CLIMB_CEILING);
                    known.with(number(ids::PLACE_CLIMB_STEP), ceiling)
                })
            }),
            radius,
        }
    }

    /// "Clique no tabuleiro para pôr": confere os campos, arma o clique e recolhe o painel. O foco vai para o tabuleiro, para
    /// as setas e o Enter valerem.
    fn get_ready(&mut self) {
        let Some(doc) = self.page() else { return };
        let placing = self.placing(&doc);
        if let Err(why) = placing.check() {
            say(&doc, ids::PLACE_SAID, why);
            return;
        }
        say(&doc, ids::PLACE_SAID, "");
        self.places.ready = Some(placing);
        self.arm(Some(Armed::Place));
        focus(&doc, ids::CANVAS);
    }

    /// A prévia da peça no ponto: a base no chão e o que o motor diria.
    pub(super) fn trial(&mut self, at: Point) -> Option<(String, bool)> {
        let placing = self.places.ready.as_ref()?;
        let at = snap(at)?;
        let trial = placing.trial(self.table.next_number(), at)?;
        let said = self.table.preview_text(&self.table.preview(&trial));
        self.stage.base = Some((at, placing.radius, said.1));
        Some(said)
    }

    /// O clique com a peça preparada: manda o pedido. Sem "pôr várias seguidas", o clique se desarma.
    pub(super) fn place_at(&mut self, at: Point) {
        let (Some(placing), Some(at)) = (self.places.ready.as_ref(), snap(at)) else {
            return;
        };
        let request = placing.request(self.table.next_number(), at);
        if self.launch(request, None, true) && !self.checked(ids::PLACE_MANY) {
            // o painel espera a resposta fechado: a recusa o traz de volta
            self.places.open = false;
            self.arm(None);
        }
    }

    /// A peça entrou: o nome e os avisos dela no registro, e o nome da próxima.
    pub(super) fn placed(&mut self, piece: Option<Placed>) {
        let Some(doc) = self.page() else { return };
        if let Some(piece) = piece {
            for text in std::iter::once(piece.line()).chain(piece.notes) {
                self.lines.push(Line::new(text, LineKind::Because));
            }
            self.places.used.push(piece.name);
        }
        show(
            &doc,
            ids::PLACE_REACH_ROW,
            self.armed == Some(Armed::Place) && self.reach_said(),
        );
        let Some(field) = input(&doc, ids::PLACE_NAME) else {
            return;
        };
        if let Some(ready) = &mut self.places.ready {
            ready.name = next_name(&ready.name, &self.places.used);
            field.set_value(&ready.name);
            self.show_places();
        } else {
            self.places.typed = false;
            self.suggest(&doc);
        }
    }

    /// A peça preparada leva o alcance que o Mestre digitou.
    fn reach_said(&self) -> bool {
        self.places
            .ready
            .as_ref()
            .is_some_and(|p| p.reach.is_some())
    }

    /// O pedido não deu numa peça: `code` é o da recusa. Vazio, a resposta não veio ou a tela não a lê, e a peça pode ter sido
    /// gravada. O painel volta aberto, com tudo preenchido, e o clique se desarma, para o seguinte não repetir o erro.
    pub(super) fn not_placed(&mut self, code: &str) {
        self.places.open = true;
        self.arm(None);
        let Some(doc) = self.page() else { return };
        if code == REACH_MISSING {
            show(&doc, ids::PLACE_REACH_ROW, true);
            say(
                &doc,
                ids::PLACE_SAID,
                "O bestiário não diz o alcance desta criatura. Escreva o alcance e ponha de novo.",
            );
            focus(&doc, ids::PLACE_REACH);
        } else {
            say(
                &doc,
                ids::PLACE_SAID,
                if code.is_empty() {
                    "Não se sabe se a peça entrou: confira o tabuleiro antes de pôr de novo."
                } else {
                    "A peça não entrou. O motivo está no registro."
                },
            );
            focus(&doc, ids::PLACE_ARM);
        }
    }
}
