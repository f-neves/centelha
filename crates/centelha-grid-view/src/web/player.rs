//! A tela do combate do lado do jogador, `mesa/jogador/` (tarefa 145): o palco comum com o combate que a vista do grupo
//! descreve (`crate::player`). Só o pacote `centelha-mesa-jogador` a liga (feature `jogador`).
//!
//! A tela abre ([`open`]) e se refaz a cada novidade ([`show`]): a cena, as marcas do que foi visto por último, a fita e
//! de quem é cada peça. A peça cujo caminho se sabe anda por ele; as outras aparecem no lugar novo.
//! `window.centelhaJogador` (`estado()` e `peca(id)`) é para a P2; o pacote de prova tem também
//! `hashDaVista()`.

use std::cell::RefCell;

use js_sys::{Object, Reflect};
use wasm_bindgen::JsCast;
use wasm_bindgen::prelude::*;
use web_sys::{
    Element, HtmlCanvasElement, HtmlElement, PointerEvent, ResizeObserver, WheelEvent, Window,
};

use super::stage::{Stage, StageIds, Walk, on_frame};
use super::{by_id, listen};
use crate::combat::{fita_columns, json_quoted};
use crate::ids::player as ids;
use crate::num::fixed;
use crate::pick::Hit;
use crate::player::{Draw, Seat};

/// Quantos Ticks a fita mostra, do de agora em diante.
const FITA_TICKS: u32 = 12;

struct Player {
    stage: Stage,
    seat: Seat,
    /// O que chegou com peças andando na tela: entra quando elas param.
    next: Option<Seat>,
    /// Os rótulos das marcas, na ordem de [`Seat::marks`].
    marks: Vec<HtmlElement>,
    fita_el: Option<Element>,
    selected_el: Option<Element>,
    tick_el: Option<Element>,
    seat_el: Option<Element>,
}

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

/// Abre a tela com o combate que o servidor deu.
pub fn open(seat: Seat) {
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
        Vec::new(),
    );
    let app = Player {
        stage,
        seat,
        next: None,
        marks: Vec::new(),
        fita_el: by_id(&doc, ids::FITA),
        selected_el: by_id(&doc, ids::SELECTED),
        tick_el: by_id(&doc, ids::TICK_N),
        seat_el: by_id(&doc, ids::SEAT),
    };
    PLAYER.with(|a| *a.borrow_mut() = Some(app));
    on_frame(|ts| {
        with(|a| a.frame(ts));
    });
    wire(&canvas);
    expose(&win);
    with(|a| {
        a.stage.read_size();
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
}

/// Mostra o que mudou no combate.
pub fn show(draw: Draw) {
    with(|a| {
        if a.stage.moving() {
            a.next = Some(draw.seat);
        } else {
            a.replace(draw);
        }
    });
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

fn wire(canvas: &HtmlCanvasElement) {
    let target: &web_sys::EventTarget = canvas.as_ref();
    listen(target, "pointerdown", true, |e: PointerEvent| {
        with(|a| a.stage.pointer_down(&e));
    });
    listen(target, "pointermove", true, |e: PointerEvent| {
        with(|a| a.stage.pointer_move(&e, false));
    });
    listen(target, "pointerup", true, |e: PointerEvent| {
        with(|a| a.pointer_up(&e));
    });
    listen(target, "pointercancel", true, |_: PointerEvent| {
        with(|a| a.stage.drop_drag());
    });
    listen(target, "pointerleave", true, |_: PointerEvent| {
        with(|a| a.stage.hover(None));
    });
    listen(target, "wheel", false, |e: WheelEvent| {
        e.prevent_default();
        with(|a| a.stage.zoom(&e));
    });
    listen(target, "contextmenu", false, |e: web_sys::Event| {
        e.prevent_default();
    });
    let resized = Closure::<dyn FnMut(JsValue)>::new(|_: JsValue| {
        with(|a| {
            a.stage.read_size();
            a.stage.request();
        });
    });
    if let Ok(obs) = ResizeObserver::new(resized.as_ref().unchecked_ref()) {
        obs.observe(canvas);
    }
    resized.forget();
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
    #[cfg(feature = "prova")]
    expose_hash(&obj);
    let _ = Reflect::set(win, &JsValue::from_str("centelhaJogador"), &obj);
}

/// O hash da vista à mostra, só no pacote de prova: a página publicada não o dá a ninguém.
#[cfg(feature = "prova")]
fn expose_hash(obj: &Object) {
    let hash =
        Closure::<dyn Fn() -> String>::new(|| with(|a| a.seat.hash_text()).unwrap_or_default());
    let _ = Reflect::set(obj, &JsValue::from_str("hashDaVista"), hash.as_ref());
    hash.forget();
}

impl Player {
    /// Troca o combate à mostra, mantendo a escolha e a câmera.
    fn replace(&mut self, draw: Draw) {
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
                })
            })
            .collect();
        let walls = self.seat.walls_differ(&draw.seat);
        self.seat = draw.seat;
        self.stage.replace(scene, ids, walks, walls);
        self.draw_marks();
        self.refresh_panels();
        self.stage.request();
    }

    fn frame(&mut self, ts: f64) {
        if !self.stage.begin(ts) {
            return;
        }
        if !self.stage.moving()
            && let Some(seat) = self.next.take()
        {
            self.replace(Draw {
                seat,
                trails: Vec::new(),
            });
        }
        self.stage.draw(&[]);
        self.place_marks();
    }

    /// O clique na peça a escolhe, ou solta.
    fn pointer_up(&mut self, e: &PointerEvent) {
        if self.stage.clicked(e) != Some(0) {
            return;
        }
        let Some(Hit::Piece(i)) = self.stage.pick_at(e, false) else {
            return;
        };
        self.stage.scene.selected = (self.stage.scene.selected != Some(i)).then_some(i);
        self.stage.dirty_inst = true;
        self.refresh_panels();
        self.stage.request();
    }

    /// Os rótulos das marcas, por cima do canvas.
    fn draw_marks(&mut self) {
        for l in self.marks.drain(..) {
            l.remove();
        }
        let (Some(layer), Some(doc)) = (self.stage.labels_layer(), self.stage.win.document())
        else {
            return;
        };
        for (_, text, _) in self.seat.marks() {
            let Some(el) = doc
                .create_element("span")
                .ok()
                .and_then(|e| e.dyn_into::<HtmlElement>().ok())
            else {
                continue;
            };
            let _ = el.set_attribute("class", "grid-rotulo jogador-marca");
            let _ = el.set_attribute("data-nome", &text);
            let _ = layer.append_child(&el);
            self.marks.push(el);
        }
    }

    fn place_marks(&self) {
        for (el, (_, _, at)) in self.marks.iter().zip(self.seat.marks()) {
            let at = self.stage.floor((at.x(), at.y()));
            el.set_hidden(at.is_none());
            if let Some((x, y)) = at {
                let _ = el.style().set_property(
                    "transform",
                    &format!("translate({}px, {}px)", fixed(x, 0), fixed(y, 0)),
                );
            }
        }
    }

    /// Os painéis fora do canvas: quem olha, a escolhida, o Tick e a fita.
    fn refresh_panels(&self) {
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
                "Você ainda não tem peça neste combate."
            },
        );
        let chosen = self.stage.selected_id();
        write(
            &self.selected_el,
            &chosen.map_or_else(
                || "Nenhuma peça escolhida.".to_owned(),
                |id| format!("Escolhida: {}.", self.seat.label(id)),
            ),
        );
        let clock = self.seat.board().clock();
        write(&self.tick_el, &clock.tick().to_string());
        if let Some(el) = &self.fita_el {
            let rows = self.seat.timed();
            let names: Vec<String> = rows.iter().map(|&id| self.seat.label(id)).collect();
            let cols = fita_columns(clock, &rows, FITA_TICKS);
            el.set_inner_html(&crate::fita::html(
                &names,
                &cols,
                clock.tick(),
                (0, clock.tick()),
            ));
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
                    "{{\"id\":{id},\"pos\":[{},{}],\"nome\":{},\"minha\":{}}}",
                    p.cm.0,
                    p.cm.1,
                    json_quoted(&p.name),
                    self.seat.is_mine(id)
                )
            })
            .collect();
        let marks: Vec<String> = self
            .seat
            .marks()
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
            "{{\"desenho\":{},\"andando\":{},\"tick\":{},\"pecas\":[{}],\"marcas\":[{}],\"portas\":[{}],\"escolhida\":{},\"assistindo\":{}}}",
            self.stage.drawing(),
            self.stage.moving(),
            self.seat.board().clock().tick(),
            pieces.join(","),
            marks.join(","),
            doors.join(","),
            self.stage
                .selected_id()
                .map_or_else(|| "null".to_owned(), |v| v.to_string()),
            self.seat.watching(),
        )
    }
}
