//! A tela do combate do lado do jogador, `mesa/jogador/` (tarefa 145): o palco comum com o combate que a vista do grupo
//! descreve (`crate::player`). Só o pacote `centelha-mesa-jogador` a liga (feature `jogador`).
//!
//! A tela abre ([`open`]) e se refaz a cada novidade ([`show`]): a cena, as marcas do que foi visto por último, a fita e
//! de quem é cada peça. A peça cujo caminho se sabe anda por ele; as outras aparecem no lugar novo.
//! O gesto com uma peça de quem olha vira intenção e vai a quem abriu a tela ([`open`]). Nada anda antes de a mudança
//! chegar: a tela só diz que espera a mesa.
//! `window.centelhaJogador` (`estado()`, `peca(id)`, `tela(x, y)` e `muro(i)`) é para a P2; o pacote de prova tem também
//! `hashDaVista()` e `apoio(peca, numeros)`.

use std::cell::RefCell;
use std::rc::Rc;

use centelha_grid::board::Intent;
use js_sys::{Object, Reflect};
use wasm_bindgen::JsCast;
use wasm_bindgen::prelude::*;
use wasm_bindgen_futures::spawn_local;
use web_sys::{
    Element, HtmlCanvasElement, HtmlElement, PointerEvent, ResizeObserver, WheelEvent, Window,
};

use super::card::CardBox;
use super::form::FormBox;
use super::menu::{MenuBox, asks_menu, long_press};
use super::orders::{Act, Orders};
use super::pictures::Came;
use super::stage::{At, Key, Stage, StageIds, Walk, floor_hit, on_frame};
use super::{by_id, listen, request_id};
use crate::combat::{fita_columns, intent_text, json_quoted, mark_faint, refusal_line};
use crate::ids::player as ids;
use crate::num::fixed;
use crate::orders::{shift_hint, use_door};
use crate::petition::{Answering, Gesture};
use crate::pick::Hit;
use crate::player::{Draw, STOPPED, Seat, Trip};
use crate::way;

mod card;
mod menu;
mod petition;

/// Quantos Ticks a fita mostra, do de agora em diante.
const FITA_TICKS: u32 = 12;

struct Player {
    stage: Stage,
    seat: Seat,
    /// O último gesto que saiu, para dizer a recusa com o nome do que ele mexe.
    asked: Option<Intent>,
    /// O que chegou com peças andando na tela: entra quando elas param.
    next: Option<Seat>,
    orders: Orders,
    /// Os rótulos das marcas, na ordem de [`Seat::marks`].
    marks: Vec<HtmlElement>,
    fita_el: Option<Element>,
    selected_el: Option<Element>,
    tick_el: Option<Element>,
    seat_el: Option<Element>,
    said_el: Option<Element>,
    /// Virar está armado: o próximo clique no chão diz para onde.
    turning: bool,
    /// O menu do que está sob o ponteiro ([`menu`]).
    menu: Option<MenuBox>,
    /// A caixa de números que uma linha do menu abre.
    form: Option<FormBox>,
    /// O Mestre encerrou o combate: nenhum gesto vale.
    closed: bool,
    /// Um gesto está com a mesa.
    waiting: bool,
    /// O que o último Tick deixou dito, até o próximo ou até o gesto seguinte de quem olha.
    news: String,
    /// A caminhada fora da luta que ainda não se sabe onde acabou.
    walk: Option<Trip>,
    /// O que se disse do gesto que ficou sem resposta, até a tela conferir com a mesa.
    doubt: Option<String>,
    /// Como se escolhe o caminho já foi dito.
    told: bool,
    /// Manda a jogada: o id do pedido e a intenção.
    play: Play,
    /// Os pedidos de "Outra coisa…" ([`petition`]).
    asks: petition::Asks,
    /// A caixa com a ficha de uma peça ([`card`]).
    card: CardBox,
    ask_sheet: AskSheet,
}

/// Quem manda a jogada ao servidor: recebe o id do pedido e o texto da intenção.
pub type Play = Rc<dyn Fn(String, String)>;

/// Quem leva ao servidor os pedidos de "Outra coisa…".
pub type AskMaster = Rc<dyn Fn(Gesture) -> Answering>;

/// Quem pede ao servidor a ficha da peça, pelo número dela na vista: a lista com ela, ou a vazia.
pub type AskSheet = Rc<dyn Fn(u32) -> Answering>;

thread_local! {
    static PLAYER: RefCell<Option<Player>> = const { RefCell::new(None) };
}

fn with<R>(f: impl FnOnce(&mut Player) -> R) -> Option<R> {
    PLAYER.with(|a| a.try_borrow_mut().ok()?.as_mut().map(f))
}

/// O aviso da página (abrindo, o que impede de abrir): a frase, à vista.
pub fn show_notice(text: &str) {
    if let Some(e) = web_sys::window()
        .and_then(|w| w.document())
        .and_then(|d| by_id(&d, ids::NOTICE))
    {
        e.set_text_content(Some(text));
        let _ = e.remove_attribute("hidden");
    }
}

/// A mesa mandou o que esta página não conhece (o aviso, com o botão de recarregar), ou a tela voltou a ler tudo.
pub fn old_page(old: bool) {
    let Some(doc) = web_sys::window().and_then(|w| w.document()) else {
        return;
    };
    if old {
        super::tell_reload(&doc, ids::NOTICE, crate::unread::OLD_PAGE);
    } else if let Some(e) = by_id(&doc, ids::NOTICE).filter(|e| e.has_attribute("data-antiga")) {
        let _ = e.remove_attribute("data-antiga");
        let _ = e.set_attribute("hidden", "");
    }
}

/// Abre a tela com o combate que o servidor deu.
pub fn open(seat: Seat, play: Play, ask: AskMaster, ask_sheet: AskSheet) {
    let Some(win) = web_sys::window() else { return };
    let Some(doc) = win.document() else { return };
    let Some(canvas) =
        by_id(&doc, ids::CANVAS).and_then(|e| e.dyn_into::<HtmlCanvasElement>().ok())
    else {
        return;
    };
    let stage = Stage::new(
        &win,
        canvas.clone(),
        &StageIds {
            labels: &ids::LABELS,
            ruler: ids::RULER,
            error: ids::ERROR,
        },
        seat.scene(&[]),
    );
    let app = Player {
        orders: Orders::new(&stage, |act| {
            with(|a| match act {
                Act::Stop(id) => a.stop(id),
                Act::Left(to) => a.stage.left_button(to),
                Act::Focus => a.stage.request(),
            });
        }),
        stage,
        seat,
        next: None,
        marks: Vec::new(),
        fita_el: by_id(&doc, ids::FITA),
        selected_el: by_id(&doc, ids::SELECTED),
        tick_el: by_id(&doc, ids::TICK_N),
        seat_el: by_id(&doc, ids::SEAT),
        said_el: by_id(&doc, ids::SAID),
        turning: false,
        menu: MenuBox::mount(&canvas, |act| {
            with(|a| a.menu_act(act));
        }),
        form: FormBox::mount(&canvas, |sends| {
            with(|a| a.form_act(sends));
        }),
        closed: false,
        waiting: false,
        asked: None,
        walk: None,
        doubt: None,
        news: String::new(),
        told: false,
        play,
        asks: petition::Asks::new(&doc, &canvas, ask),
        card: CardBox::default(),
        ask_sheet,
    };
    PLAYER.with(|a| *a.borrow_mut() = Some(app));
    on_frame(|ts| {
        with(|a| a.frame(ts));
    });
    wire(&canvas);
    wire_buttons(&win, &doc);
    card::wire(&doc);
    super::keep_pinch(&canvas);
    super::full::mount(&doc, ids::STAGE);
    super::drawer::mount(&doc);
    expose(&win);
    with(|a| {
        a.stage.read_size();
        let seat = &a.seat;
        a.stage
            .look(|scene, ids, aspect| seat.first_look(scene, ids, aspect));
        a.draw_marks();
        a.refresh_panels();
        a.stage.request();
    });
    if let Some(e) = by_id(&doc, ids::NOTICE) {
        let _ = e.set_attribute("hidden", "");
    }
    if let Some(e) = by_id(&doc, ids::STAGE) {
        let _ = e.set_attribute("data-pronto", "");
    }
    petition::start(&doc);
}

/// Mostra o que mudou no combate.
pub fn show(draw: Draw) {
    with(|a| {
        a.tell(draw.said.as_deref());
        if let Some(stopped) = a.walk.as_ref().and_then(|w| w.stopped(&draw.seat)) {
            a.walked(stopped);
        }
        if a.stage.moving() {
            a.next = Some(draw.seat);
        } else {
            a.replace(draw);
        }
    });
}

/// A resposta da mesa ao último gesto chegou, ou a espera acabou: a tela aceita outro. `said` é o que dizer.
pub fn settle(said: Option<&str>) {
    with(|a| {
        a.waiting = false;
        // o gesto que não valeu, ou não se sabe
        if said.is_some() {
            a.walk = None;
        }
        a.say(said);
        a.stage.route_dirty = true;
        a.refresh_panels();
        a.stage.request();
    });
}

/// A mesa não respondeu ao último gesto, por `why`. A frase sai quando a tela voltar a estar em dia.
pub fn unsure(why: &str) {
    let said = format!("Sem resposta da mesa: {why}. A tela vai conferir.");
    settle(Some(&said));
    with(|a| a.doubt = Some(said));
}

/// A conferência deu certo: o que se vê é o que a mesa tem.
const BACK: &str =
    "A mesa voltou a responder, e a tela está em dia. Se o gesto não valeu, faça de novo.";

/// A tela está em dia com o banco: a peça que saiu para andar e não mudou de lugar parou onde estava.
pub fn in_step() {
    with(|a| {
        if !a.waiting && a.walk.is_some() {
            a.walked(true);
        }
    });
}

/// A conferência com o banco deu certo: a frase de quem ficou sem resposta dá lugar à de que ela voltou.
pub fn back() {
    with(|a| {
        if let Some(said) = a.doubt.take() {
            a.replace_said(&said, BACK);
        }
    });
}

/// O que se diz ao encerrar e ao reabrir. O aviso da página só aparece e some, e nem todo leitor de tela conta isso; a fala é
/// uma região que está sempre na página.
const ENDED: &str = "O Mestre encerrou este combate: nenhum gesto vale.";
const REOPENED: &str = "O Mestre reabriu este combate.";

/// O combate está encerrado, ou aberto: o aviso, a fala (que troca a do gesto recusado), e os gestos que deixam ou voltam a
/// valer.
pub fn closed(closed: bool) {
    with(|a| {
        if a.closed == closed {
            return;
        }
        a.closed = closed;
        a.turning = false;
        a.close_menu();
        a.close_paper();
        if let Some(f) = &mut a.form {
            f.close();
        }
        a.refresh_petitions();
        // encerrar cancela os abertos
        a.read_petitions();
        if let Some(e) = a.stage.win.document().and_then(|d| by_id(&d, ids::CLOSED)) {
            let _ = e.toggle_attribute_with_force("hidden", !closed);
        }
        a.say(Some(if closed { ENDED } else { REOPENED }));
        a.changed();
    });
}

/// O que dizer sem acabar a espera.
pub fn say(text: &str) {
    with(|a| a.say(Some(text)));
}

/// A linha da recusa que o servidor deu ao último gesto.
pub fn refusal(phrase: &str) -> String {
    let named = with(|a| Some(a.seat.refusal(a.asked.as_ref()?, phrase))).flatten();
    refusal_line(named.as_deref().unwrap_or(phrase))
}

/// O aviso discreto da rede: o texto, ou nada para tirá-lo.
pub fn net_note(text: Option<&str>) {
    if let Some(e) = web_sys::window()
        .and_then(|w| w.document())
        .and_then(|d| by_id(&d, ids::NET_NOTE))
    {
        e.set_text_content(text);
        let _ = e.toggle_attribute_with_force("hidden", text.is_none());
    }
}

fn client(e: &PointerEvent) -> (f64, f64) {
    (f64::from(e.client_x()), f64::from(e.client_y()))
}

fn wire(canvas: &HtmlCanvasElement) {
    let target: &web_sys::EventTarget = canvas.as_ref();
    listen(target, "pointerdown", true, |e: PointerEvent| {
        with(|a| a.stage.pointer_down(&e));
        long_press(&e, |id, at| {
            with(|a| a.long_press(id, at));
        });
    });
    listen(target, "pointermove", true, |e: PointerEvent| {
        with(|a| {
            if !a.stage.drag_to(&e) && !a.menu_open() {
                let at = (&e).into();
                let hit = a.under(at);
                a.stage.point_at(at, hit);
            }
        });
    });
    listen(target, "pointerup", true, |e: PointerEvent| {
        with(|a| a.pointer_up(&e));
    });
    listen(target, "pointercancel", true, |_: PointerEvent| {
        with(|a| a.stage.drop_drag());
    });
    // o navegador tirou o ponteiro do tabuleiro no meio do arrasto
    listen(target, "lostpointercapture", true, |_: PointerEvent| {
        with(|a| a.stage.let_go_stop());
    });
    listen(target, "pointerleave", true, |e: PointerEvent| {
        with(|a| {
            if !a.menu_open() {
                a.stage.pointer_left(&e);
            }
        });
    });
    listen(target, "wheel", false, |e: WheelEvent| {
        e.prevent_default();
        with(|a| a.stage.zoom(&e));
    });
    listen(target, "keydown", false, |e: web_sys::KeyboardEvent| {
        with(|a| a.key(&e));
    });
    listen(target, "contextmenu", false, |e: web_sys::Event| {
        e.prevent_default();
    });
    let resized = Closure::<dyn FnMut(JsValue)>::new(|_: JsValue| {
        with(|a| {
            a.stage.refit();
        });
    });
    super::on_fonts(canvas, || {
        with(|a| a.stage.refit());
    });
    if let Ok(obs) = ResizeObserver::new(resized.as_ref().unchecked_ref()) {
        obs.observe(canvas);
    }
    resized.forget();
}

/// Os botões dos gestos e o Esc.
fn wire_buttons(win: &Window, doc: &web_sys::Document) {
    let click = |id: &str, f: fn(&mut Player)| {
        if let Some(b) = by_id(doc, id) {
            listen(b.as_ref(), "click", true, move |_: web_sys::Event| {
                with(f);
            });
        }
    };
    click(ids::TURN, |a| {
        a.turning = !a.turning;
        a.stage.way().clear();
        a.changed();
    });
    super::trace::wire(doc, ids::WAY, |act| {
        with(|a| a.trace(act));
    });
    click(ids::RELEASE, |a| {
        a.stage.set_tracing(false);
        a.stage.set_jumping(false);
        a.stage.set_up(None, None, a.seat.map());
        a.stage.way().clear();
        a.cancel();
    });
    listen(
        win.as_ref(),
        "keydown",
        true,
        |e: web_sys::KeyboardEvent| {
            if e.key() == "Escape" && !super::typing(&e) && with(Player::cancel) == Some(false) {
                super::full::escape();
            }
        },
    );
    for (name, on) in [("keydown", true), ("keyup", false)] {
        listen(
            win.as_ref(),
            name,
            true,
            move |e: web_sys::KeyboardEvent| {
                if e.key() == "Shift" {
                    with(|a| a.turn_shift(on));
                }
            },
        );
    }
}

/// `window.centelhaJogador`.
fn expose(win: &Window) {
    let obj = Object::new();
    let set = |name: &str, v: &JsValue| {
        let _ = Reflect::set(&obj, &JsValue::from_str(name), v);
    };
    let estado = Closure::<dyn Fn() -> String>::new(|| with(|a| a.state()).unwrap_or_default());
    set("estado", estado.as_ref());
    estado.forget();
    let peca = Closure::<dyn Fn(u32) -> String>::new(|id: u32| {
        with(|a| {
            a.stage.middle(id).map_or_else(
                || "null".to_owned(),
                |(x, y)| format!("[{},{}]", fixed(x, 0), fixed(y, 0)),
            )
        })
        .unwrap_or_default()
    });
    set("peca", peca.as_ref());
    peca.forget();
    let tela = Closure::<dyn Fn(i32, i32) -> String>::new(|x: i32, y: i32| {
        with(|a| a.stage.screen_json(a.stage.scene.foot((x, y)))).unwrap_or_default()
    });
    set("tela", tela.as_ref());
    tela.forget();
    let muro = Closure::<dyn Fn(usize) -> String>::new(|i: usize| {
        with(|a| a.stage.wall_json(i)).unwrap_or_default()
    });
    set("muro", muro.as_ref());
    muro.forget();
    #[cfg(feature = "prova")]
    expose_proof(&obj);
    let _ = Reflect::set(win, &JsValue::from_str("centelhaJogador"), &obj);
}

/// O hash da vista à mostra, só no pacote de prova: a página publicada não o dá a ninguém.
#[cfg(feature = "prova")]
fn expose_proof(obj: &Object) {
    let hash =
        Closure::<dyn Fn() -> String>::new(|| with(|a| a.seat.hash_text()).unwrap_or_default());
    let _ = Reflect::set(obj, &JsValue::from_str("hashDaVista"), hash.as_ref());
    hash.forget();
}

/// Chegou a lista das criaturas, ou uma imagem.
fn picture_came(got: Came) {
    with(|a| match got {
        Came::List(list) => {
            a.stage.list_came(list);
            a.wear();
        }
        Came::Image(src, image) => a.stage.image_came(&src, image),
    });
}

/// O clique com a peça ainda andando na tela.
const WAIT: &str = "Espere a peça parar e faça de novo.";

impl Player {
    /// Troca o combate à mostra, mantendo a escolha e a câmera.
    fn replace(&mut self, mut draw: Draw) {
        draw.seat.follow(&self.seat);
        let chosen = self.stage.selected_id();
        let (mut scene, ids) = draw.seat.scene(&[]);
        scene.selected = chosen.and_then(|id| ids.iter().position(|&n| n == id));
        let walks = draw
            .trails
            .into_iter()
            .filter_map(|t| {
                Some(Walk {
                    piece: ids.iter().position(|&n| n == t.piece)?,
                    via: t.via.iter().map(|p| (p.x(), p.y())).collect(),
                    at: Vec::new(),
                })
            })
            .collect();
        let walls = self.seat.walls_differ(&draw.seat);
        if self.seat.renumbered(&draw.seat) {
            // os números dos muros mudaram: o que estava sob o ponteiro era o de antes
            self.stage.wall = None;
        }
        // só o nome que mudou, ou a mesma vista aberta de novo, não envelhece o menu
        let same = self.seat.same_board(&draw.seat);
        self.seat = draw.seat;
        if let Some(m) = self.menu.as_mut().filter(|_| !same) {
            m.outdate();
        }
        self.turning &= scene.selected.is_some();
        let faint = self.mine().is_some_and(|id| self.seat.is_faint(id));
        self.turning &= !faint;
        self.stage.route_dirty = true;
        self.stage.replace(scene, ids, walks, walls);
        self.stage.raise(self.seat.map());
        self.wear();
        self.draw_marks();
        self.refresh_panels();
        self.refresh_petitions();
        self.stage.request();
    }

    fn frame(&mut self, ts: f64) {
        let moving = self.stage.moving();
        if !self.stage.begin(ts) {
            return;
        }
        // a peça parou: o pedido de esperar já não vale
        if moving && !self.stage.moving() {
            self.unsay(WAIT);
        }
        if !self.stage.moving()
            && let Some(seat) = self.next.take()
        {
            self.replace(Draw {
                seat,
                trails: Vec::new(),
                said: None,
            });
        }
        self.find_climb();
        self.look_under();
        self.refresh_route();
        self.stage.draw(&[]);
        self.place_marks();
        self.orders.place(&self.stage);
        self.stage.ask_pictures(picture_came);
        self.stage.told_hunt();
    }

    /// A imagem de cada peça, pelo nome que o grupo vê.
    fn wear(&mut self) {
        let seat = &self.seat;
        self.stage
            .wear(|id, list| seat.picture(id, list).map(str::to_owned));
    }

    /// A peça escolhida, se é de quem olha e o combate está aberto: só ela tem gesto.
    fn mine(&self) -> Option<u32> {
        self.stage
            .selected_id()
            .filter(|&id| !self.closed && self.seat.is_mine(id))
    }

    /// Algo mudou na escolha: a régua e os painéis se refazem.
    fn changed(&mut self) {
        self.stage.route_dirty = true;
        self.stage.dirty_inst = true;
        self.refresh_panels();
        self.stage.request();
    }

    /// Fecha o menu, ou solta o que está armado, o último ponto de passagem, ou a peça, nesta ordem. Diz se havia o que soltar.
    fn cancel(&mut self) -> bool {
        if self.close_menu() || self.stage.drop_piece() {
            return true;
        }
        let mut had = true;
        if self.turning {
            self.turning = false;
        } else if self.stage.leave_climb(self.seat.map()) {
            // só o caminho achado, ou o botão
        } else if self.stage.jumping() {
            self.stage.set_jumping(false);
        } else if self.stage.way().back() {
            // só o último ponto
        } else if self.stage.tracing() {
            self.stage.set_tracing(false);
        } else {
            had = self.stage.scene.selected.take().is_some();
        }
        self.changed();
        had
    }

    /// O clique: na peça, no chão ou numa porta. O da direita abre o menu; onde não há, ele solta, como o de fora do tabuleiro.
    fn pointer_up(&mut self, e: &PointerEvent) {
        if let Some(done) = self.stage.dropped_stop(e) {
            return self.stop_said(done);
        }
        match self.stage.clicked(e) {
            Some(0) => {}
            Some(2) => {
                if !self.menu_at(client(e)) {
                    self.cancel();
                }
                return;
            }
            _ => return,
        }
        if self.stage.tracing()
            && let Some(k) = self.stage.stop_under(e.into(), e.pointer_type() == "touch")
        {
            return self.take_stop(k);
        }
        let hit = self.under(e.into());
        if hit.is_some_and(|h| self.climb_click(h, Some(e.into()))) {
            return;
        }
        match hit {
            None => {
                self.cancel();
            }
            Some(Hit::Piece(i)) => {
                self.pick(i, client(e));
                // no toque não há Shift
                if e.pointer_type() != "touch" {
                    self.tell_how();
                }
            }
            Some(Hit::Floor { x_cm, z_cm, .. }) => {
                if let Some(to) = crate::board::point((x_cm, z_cm)) {
                    self.floor_click(to, e.shift_key());
                }
            }
            Some(Hit::Thing(_)) => {
                self.menu_at(client(e));
            }
            Some(Hit::Wall(w)) => {
                self.use_door(w, e.shift_key());
            }
        }
    }

    /// O clique no chão: virar, se está armado; andar; ou, com `shift`, um ponto de passagem do caminho.
    fn floor_click(&mut self, to: centelha_grid::Point, shift: bool) {
        let Some(id) = self.mine() else {
            return;
        };
        if (shift || self.stage.tracing()) && !self.turning {
            let said = self.stage.add_way_point(to);
            self.say(said.err());
            return self.changed();
        }
        if self.busy() {
            return;
        }
        if self.turning {
            self.turning = false;
            let intent = self.seat.face(id, to);
            return self.send(intent);
        }
        // a rota se acha agora, até onde se clicou: a da régua pode ser a de antes
        let route = self.stage.scene.selected;
        let route = route.and_then(|i| self.stage.route_by_way(i, to, true));
        if self.stage.jumping() {
            return match self.seat.jump(id, route.as_ref()) {
                Ok(intent) => {
                    self.stage.set_jumping(false);
                    self.walk_way(Some(intent));
                }
                Err(why) => self.say(Some(why)),
            };
        }
        let walk = route.and_then(|r| Some((self.seat.go(id, &r.points)?, r)));
        // o que a prévia recusou, o clique não manda
        if let Some(why) = walk.as_ref().and_then(|(i, r)| way::barred(i, r)) {
            return self.say(Some(why));
        }
        self.walk_way(walk.map(|(i, _)| i));
    }

    /// Manda a peça pelo caminho posto, que sai do tabuleiro.
    fn walk_way(&mut self, intent: Option<Intent>) {
        if intent.as_ref().is_some_and(|i| !way::fits(i)) {
            return self.say(Some(way::TOO_LONG));
        }
        if intent.is_some() {
            self.stage.way().clear();
        }
        self.send(intent);
    }

    /// O que está sob o ponteiro, para o gesto de agora. Armado para virar, só o chão. Com Shift e a peça própria escolhida, o
    /// chão do ponto de passagem (o cartão de uma peça na frente não tapa o lugar), ou a porta que ela pode usar.
    fn under(&mut self, at: At) -> Option<Hit> {
        if self.stage.tracing() {
            return self.stage.traced_at(at);
        }
        if self.stage.up().is_some() {
            return self.stage.upward(at);
        }
        let mine = self.mine().filter(|_| at.shift && !self.turning);
        let Some(id) = mine else {
            return self.stage.pick_at(at, self.turning);
        };
        if let Some(Hit::Wall(w)) = self.stage.shifted_wall(at)
            && let Some(intent) = self.door(id, w, true)
            && self.seat.preview(&intent).is_ok()
        {
            return Some(Hit::Wall(w));
        }
        self.stage.pick_at(at, true)
    }

    /// O que está sob o ponteiro parado se procura de novo a cada quadro: a roda, a câmera e os eventos o mudam sem que ele
    /// se mexa, e a moldura, a régua e a prévia têm de falar do que o clique acharia.
    fn look_under(&mut self) {
        if let Some(at) = self.stage.at_rest() {
            let hit = self.under(at);
            self.stage.point_at(at, hit);
        }
    }

    /// O Shift desceu ou subiu: com o ponteiro parado no tabuleiro, o que está embaixo dele muda.
    fn turn_shift(&mut self, on: bool) {
        let Some(at) = self.stage.resting(on) else {
            return self.stage.set_shift(on);
        };
        let hit = self.under(at);
        self.stage.point_at(at, hit);
    }

    /// A tecla com o foco no tabuleiro.
    fn key(&mut self, e: &web_sys::KeyboardEvent) {
        if asks_menu(e) {
            e.prevent_default();
            return self.menu_by_key();
        }
        match self.stage.key(e) {
            Some(Key::Click(at)) => match self.stage.stop_at(at) {
                Some(k) if self.stage.tracing() => self.take_stop(k),
                _ if self.climb_click(floor_hit(at), None) => {}
                _ => self.floor_click(at, e.shift_key()),
            },
            Some(Key::Next(on)) => {
                let seat = &self.seat;
                if let Some(i) = self.stage.next_piece(on, |id| seat.is_mine(id)) {
                    self.stage.scene.selected = Some(i);
                    self.tell_how();
                    self.changed();
                }
            }
            Some(Key::Aim) | None => {}
        }
    }

    /// Diz uma vez como se escolhe o caminho, quando a peça escolhida é de quem olha.
    fn tell_how(&mut self) {
        if self.mine().is_some() && !std::mem::replace(&mut self.told, true) {
            self.say(Some(way::HOW));
        }
    }

    /// O clique na porta do muro `wall`.
    fn use_door(&mut self, wall: usize, hurry: bool) {
        let intent = self.mine().and_then(|id| self.door(id, wall, hurry));
        if let Some(i) = intent
            && !self.busy()
        {
            // o gesto que vale leva o caminho que estava começado
            if self.seat.preview(&i).is_ok() {
                self.stage.way().clear();
            }
            self.send(Some(i));
        }
    }

    /// O que o clique na porta pede. Na luta, a peça vai até ela, e com `hurry` a fecha depressa.
    fn door(&self, id: u32, wall: usize, hurry: bool) -> Option<Intent> {
        let order = || {
            let i = self.stage.scene.selected?;
            let (board, map) = (self.seat.board(), self.seat.map());
            use_door(
                (board, map),
                (&self.stage.board, &self.stage.scene),
                (i, id),
                wall,
                hurry,
            )
        };
        order().or_else(|| self.seat.door(id, wall))
    }

    /// O clique na peça `i` da cena, em `at` da janela: com uma peça de quem olha na luta, a de outro abre o menu; senão, a
    /// escolhe ou solta.
    fn pick(&mut self, i: usize, at: (f64, f64)) {
        let clicked = self.stage.ids.get(i).copied();
        let chosen = self.stage.selected_id();
        let fighting = self.mine().is_some_and(|id| self.seat.fights(id));
        let other = clicked.is_some_and(|id| !self.seat.is_mine(id));
        if fighting && other && chosen != clicked && self.menu_at(at) {
            return;
        }
        self.stage.scene.selected = (chosen != clicked).then_some(i);
        self.changed();
    }

    /// Um gesto por vez: com um na mesa, ou com peça andando na tela, o próximo não sai, e a tela diz por quê.
    fn busy(&self) -> bool {
        let why = if self.waiting {
            "A mesa ainda está respondendo: espere um instante e faça de novo."
        } else if self.stage.moving() {
            WAIT
        } else {
            return false;
        };
        self.say(Some(why));
        true
    }

    /// O botão de parar da peça `id`.
    fn stop(&mut self, id: u32) {
        if !self.busy() {
            self.send(crate::orders::stop_intent(self.seat.board(), id));
        }
    }

    /// Manda o gesto. Quem chama já viu que a tela está livre ([`Self::busy`]).
    fn send(&mut self, intent: Option<Intent>) {
        let Some(text) = intent.as_ref().and_then(intent_text) else {
            return self.changed();
        };
        self.waiting = true;
        self.stage.set_tracing(false);
        self.walk = intent.as_ref().and_then(Trip::of);
        self.asked = intent;
        self.news.clear();
        self.say(Some("Esperando a mesa…"));
        self.changed();
        let (play, id) = (Rc::clone(&self.play), request_id(&self.stage.win));
        // depois do clique: a resposta pode vir na hora, e a tela ainda está ocupada com ele
        spawn_local(async move { play(id, text) });
    }

    /// Diz `text`. Sem ele, volta o que o último Tick deixou dito.
    fn say(&self, text: Option<&str>) {
        if let Some(e) = &self.said_el {
            e.set_text_content(text.or(Some(&self.news)));
        }
    }

    /// O que o Tick fez toma o lugar do que se dizia. Sem nada a dizer, só sai a fala do Tick de antes.
    fn tell(&mut self, news: Option<&str>) {
        let Some(news) = news else { return };
        let was = std::mem::replace(&mut self.news, news.to_owned());
        if self.news.is_empty() {
            self.unsay(&was);
        } else {
            self.say(None);
        }
    }

    /// A caminhada acabou. A frase da parada é uma só, seja qual for o motivo. Com o gesto ainda na mesa, quem a mostra é a
    /// resposta dele.
    fn walked(&mut self, stopped: bool) {
        self.walk = None;
        if stopped {
            STOPPED.clone_into(&mut self.news);
            if !self.waiting {
                self.say(None);
            }
        }
    }

    /// Apaga o que a tela disse, se ainda é `text`.
    fn unsay(&self, text: &str) {
        if self.says(text) {
            self.say(None);
        }
    }

    /// Troca por `then` o que a tela disse, se ainda é `text`.
    fn replace_said(&self, text: &str, then: &str) {
        if self.says(text) {
            self.say(Some(then));
        }
    }

    fn says(&self, text: &str) -> bool {
        let said = self.said_el.as_ref().and_then(|e| e.text_content());
        said.as_deref() == Some(text)
    }

    /// O caminho até o ponteiro e a prévia do motor para o clique ali, pelo que o grupo vê.
    fn refresh_route(&mut self) {
        if !self.stage.route_dirty || self.stage.moving() {
            return;
        }
        self.stage.route_dirty = false;
        let mine = self.mine();
        let ground = (self.seat.board(), self.seat.map());
        let asks = mine.is_some() && !self.turning;
        if let Some(told) = self.stage.climb_preview(ground).filter(|_| asks) {
            self.stage.route = None;
            self.stage.preview = Some(told);
            self.stage.show_route(self.seat.map());
            return;
        }
        let piece = self.stage.scene.selected;
        self.stage
            .find_route(piece.filter(|_| mine.is_some() && !self.turning));
        // com o caminho começado, o Shift é sempre ponto de passagem
        let fresh = self.stage.way().path().is_empty();
        let hurry = fresh && self.stage.shift;
        let told = self.stage.stop_told.take();
        self.stage.preview = match &self.stage.route {
            _ if told.is_some() => told,
            Some(r) if self.stage.passing() => Some(way::tell(r)),
            route if self.stage.jumping() && self.stage.goal.is_some() => {
                mine.map(|id| match self.seat.jump(id, route.as_ref()) {
                    Ok(_) => (crate::combat::jump_text(route.as_ref()), true),
                    Err(why) => (why.to_owned(), false),
                })
            }
            route => mine
                .and_then(|id| match (route, self.stage.goal) {
                    (Some(r), _) => self.seat.go(id, &r.points),
                    (None, Some(g)) if self.turning => self.seat.face(id, g),
                    _ => self.stage.wall.and_then(|w| self.door(id, w, hurry)),
                })
                .map(|i| {
                    let (mut text, fits) = match route {
                        Some(r) => self.seat.tell_walk(&i, r),
                        None => self.seat.tell(&i, None),
                    };
                    if fits && fresh {
                        text.push_str(shift_hint(&i));
                    }
                    (text, fits)
                }),
        };
        self.stage.show_route(self.seat.map());
    }

    /// Os rótulos das marcas, por cima do canvas.
    fn draw_marks(&mut self) {
        for l in self.marks.drain(..) {
            l.remove();
        }
        for (_, text, _) in self.seat.marks(&self.stage.scene) {
            let el = self.stage.new_label("grid-rotulo jogador-marca", &text);
            self.marks.extend(el);
        }
    }

    fn place_marks(&self) {
        for (el, (_, _, at)) in self.marks.iter().zip(self.seat.marks(&self.stage.scene)) {
            self.stage.place_at(el, at);
        }
    }

    /// Os painéis fora do canvas: quem olha, a escolhida, o Tick e a fita.
    fn refresh_panels(&mut self) {
        let walker = self.walker();
        super::trace::show(
            &mut self.stage,
            ids::WAY,
            walker,
            (self.seat.board(), self.seat.map()),
        );
        let way = self.stage.way().label();
        let seat = &self.seat;
        let all = crate::orders::shown(seat.board(), seat.map(), &|id| seat.label(id), &|id| {
            !self.closed && seat.is_mine(id)
        });
        self.orders
            .show(crate::orders::known(all, seat.board(), seat.map(), &|id| {
                seat.is_mine(id)
            }));
        let write = |el: &Option<Element>, text: &str| {
            if let Some(e) = el {
                e.set_text_content(Some(text));
            }
        };
        write(
            &self.seat_el,
            if self.seat.watching() {
                "Você está só assistindo a este combate."
            } else if self.seat.has_piece() {
                ""
            } else {
                "Você ainda não tem peça neste combate. O Mestre a põe no mapa."
            },
        );
        let chosen = self.stage.selected_id();
        write(
            &self.selected_el,
            &chosen.map_or_else(
                || {
                    let own = self.seat.has_piece() && !self.closed;
                    let text = if own {
                        "Clique na sua peça para escolhê-la."
                    } else {
                        "Nenhuma peça escolhida."
                    };
                    text.to_owned()
                },
                |id| match self.seat.posture(id) {
                    "" => format!("Escolhida: {}.{way}", self.seat.label(id)),
                    how => format!("Escolhida: {}, {how}.{way}", self.seat.label(id)),
                },
            ),
        );
        self.refresh_buttons();
        let clock = self.seat.board().clock();
        write(&self.tick_el, &clock.tick().to_string());
        if let Some(doc) = self.stage.win.document() {
            let lives = self.seat.lives();
            if let Some(e) = by_id(&doc, ids::LIFE) {
                let _ = e.toggle_attribute_with_force("hidden", lives.is_empty());
            }
            super::fill_list(&doc, ids::LIFE_LIST, &lives);
        }
        if let Some(el) = &self.fita_el {
            let rows = self.seat.timed();
            let names: Vec<String> = rows.iter().map(|&id| self.seat.label(id)).collect();
            let mut cols = fita_columns(clock, &rows, FITA_TICKS);
            mark_faint(&mut cols, &rows, &|id| self.seat.is_faint(id));
            let now = clock.tick();
            super::fita::redraw(el, names.len(), &cols, now, |at| {
                crate::fita::html(&names, &cols, now, at)
            });
        }
    }

    /// Os botões que valem agora, e o cursor de quem espera a mesa.
    fn refresh_buttons(&self) {
        let Some(doc) = self.stage.win.document() else {
            return;
        };
        let hide = |id: &str, hidden: bool| {
            if let Some(e) = by_id(&doc, id) {
                let _ = e.toggle_attribute_with_force("hidden", hidden);
            }
        };
        let acts = self.mine().is_some_and(|id| !self.seat.is_faint(id));
        hide(ids::TURN, !acts);
        hide(ids::RELEASE, self.stage.scene.selected.is_none());
        if let Some(e) = by_id(&doc, ids::TURN) {
            let _ = e.set_attribute("aria-pressed", if self.turning { "true" } else { "false" });
        }
        if let Some(e) = by_id(&doc, ids::STAGE) {
            let _ = e.toggle_attribute_with_force("data-esperando", self.waiting);
        }
    }

    /// O estado da tela em JSON, para a P2.
    fn state(&self) -> String {
        let pieces: Vec<String> = self
            .stage
            .ids
            .iter()
            .zip(&self.stage.scene.pieces)
            .map(|(&id, p)| {
                format!(
                    "{{\"id\":{id},\"pos\":[{},{}],\"nome\":{},\"minha\":{},\"imagem\":{}}}",
                    p.cm.0,
                    p.cm.1,
                    json_quoted(&p.name),
                    self.seat.is_mine(id),
                    self.stage.picture_json(id)
                )
            })
            .collect();
        let marks: Vec<String> = self
            .seat
            .marks(&self.stage.scene)
            .iter()
            .map(|(_, text, _)| json_quoted(text))
            .collect();
        let doors: Vec<String> = self
            .seat
            .board()
            .doors()
            .all()
            .iter()
            .map(|d| {
                format!(
                    "{{\"muro\":{},\"aberta\":{}}}",
                    d.wall,
                    d.state == centelha_grid::map::DoorState::Open
                )
            })
            .collect();
        format!(
            "{{\"desenho\":{},\"andando\":{},\"tick\":{},\"pecas\":[{}],\"marcas\":[{}],\"portas\":[{}],\"escolhida\":{},\"sob\":{},\"assistindo\":{},\"esperando\":{},\"virando\":{},\"chao\":{},\"muro\":{},\"ordens\":{},\"previa\":{},\"passagens\":{},\"tracando\":{},\"arrastando\":{},\"destaque\":{},\"escalar\":{}}}",
            self.stage.drawing(),
            self.stage.moving(),
            self.seat.board().clock().tick(),
            pieces.join(","),
            marks.join(","),
            doors.join(","),
            self.stage
                .selected_id()
                .map_or_else(|| "null".to_owned(), |v| v.to_string()),
            self.stage
                .scene
                .hovered
                .and_then(|i| self.stage.ids.get(i))
                .map_or_else(|| "null".to_owned(), u32::to_string),
            self.seat.watching(),
            self.waiting,
            self.turning,
            self.stage.goal.is_some(),
            self.stage
                .wall
                .map_or_else(|| "null".to_owned(), |v| v.to_string()),
            self.orders.pieces(),
            self.stage.preview.as_ref().map_or_else(
                || "null".to_owned(),
                |(t, ok)| format!("{{\"texto\":{},\"ok\":{ok}}}", json_quoted(t))
            ),
            self.stage.way_json(),
            self.stage.tracing(),
            self.stage.carries_stop(),
            self.stage.lit_json(),
            self.stage.climb_json(),
        )
    }
}

/// O caminho traçado ponto a ponto.
impl Player {
    /// A peça que pode ter um caminho traçado agora.
    fn walker(&self) -> Option<u32> {
        self.mine().filter(|_| !self.turning)
    }

    fn trace(&mut self, act: super::trace::Act) {
        use super::trace::Act;
        match act {
            Act::Toggle => {
                let on = !self.stage.tracing();
                self.stage.set_up(None, None, self.seat.map());
                self.stage.set_tracing(on);
            }
            Act::Jump => {
                let on = !self.stage.jumping();
                self.stage.set_up(None, None, self.seat.map());
                self.stage.set_jumping(on);
            }
            Act::Up(up) => {
                let who = self.stage.climber((self.seat.board(), self.seat.map()));
                let next = (self.stage.up() != Some(up)).then_some(up);
                self.stage.set_up(who, next, self.seat.map());
                super::trace::focus(&self.stage);
            }
            Act::Go if self.stage.plan().is_some() => {
                if !self.busy()
                    && let Some(plan) = self.stage.take_plan()
                {
                    super::trace::focus(&self.stage);
                    self.send_plan(plan);
                }
                return;
            }
            Act::Go => return self.go_way(),
            Act::Clear => {
                self.stage.forget_climb();
                self.stage.way().clear();
                super::trace::focus(&self.stage);
            }
        }
        self.changed();
    }

    /// O clique da peça que escala: num lugar da parede, do teto ou do chão. Diz se era dele.
    fn climb_click(&mut self, hit: Hit, at: Option<At>) -> bool {
        let Some(id) = self.walker() else {
            return false;
        };
        let ground = (self.seat.board(), self.seat.map());
        let Some(goal) = self.stage.aim_climb(ground, hit, at) else {
            return false;
        };
        if self.busy() {
            return true;
        }
        match self.stage.click_climb(id, goal) {
            Some(plan) => self.send_plan(plan),
            None => {
                self.say(Some(crate::climb::SEEKING));
                self.changed();
            }
        }
        true
    }

    /// A busca que o clique pediu, se o aviso dela já se desenhou.
    fn find_climb(&mut self) {
        use crate::climb::{Answer, HERE, NOWHERE};
        let Some((goal, answer)) = self.stage.hunt((self.seat.board(), self.seat.map())) else {
            return;
        };
        self.unsay(crate::climb::SEEKING);
        match answer {
            Answer::Floor(intent) => return self.walk_way(Some(intent)),
            Answer::Plan(plan) => {
                let text = match self.seat.preview(&plan.intent) {
                    Ok(_) => self.stage.keep_plan(plan),
                    Err(why) => crate::combat::capital(&why.to_string()),
                };
                self.say(Some(&text));
            }
            Answer::Here => self.say(Some(HERE)),
            // a pé, a resposta de sempre diz por que não
            Answer::Nowhere => {
                let who = self.stage.climber((self.seat.board(), self.seat.map()));
                match goal {
                    centelha_grid::board::seek::Goal::Floor(at) if who.is_some_and(|w| !w.up) => {
                        return self.floor_click(at, false);
                    }
                    _ => self.say(Some(NOWHERE)),
                }
            }
        }
        self.changed();
    }

    fn send_plan(&mut self, plan: crate::climb::Plan) {
        self.stage.set_up(None, None, self.seat.map());
        self.send(Some(plan.intent));
    }

    /// Manda a peça pelo caminho posto, até o último ponto. Sem ponto, nada.
    fn go_way(&mut self) {
        let Some(id) = self.walker() else {
            return;
        };
        let Some(route) = self.stage.whole_way() else {
            return;
        };
        super::trace::focus(&self.stage);
        if self.busy() {
            return;
        }
        let intent = match route {
            Ok(r) => self.seat.go(id, &r.points),
            Err(why) => return self.say(Some(why)),
        };
        self.walk_way(intent);
    }

    /// O clique ou o Enter em cima do ponto `k`, com o "Traçar caminho" ligado: ele sai.
    fn take_stop(&mut self, k: usize) {
        if self.stage.just_put() {
            return;
        }
        let done = self.stage.change_stop(k, None);
        self.stop_said(done);
    }

    /// O que se diz do ponto que mudou, ou que ficou onde estava.
    fn stop_said(&mut self, done: Result<(), &'static str>) {
        self.say(done.err());
        self.changed();
    }
}
