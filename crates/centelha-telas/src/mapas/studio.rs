//! O editor no navegador: o ponteiro, o teclado, os botões e a pintura. O que cada coisa faz é do [`Board`] e do
//! [`super::editor`].

use std::cell::{Cell, RefCell};
use std::mem::discriminant;
use std::rc::Rc;

use centelha_grid::map::ObjectKind;
use centelha_mapas::check::warnings;
use centelha_mapas::edit::Refusal;
use centelha_mapas::file::read;
use centelha_mapas::guide::FileId;
use centelha_mapas::make::group_view;
use centelha_mapas::view::View;
use centelha_mapas::{Board, Drawing, Guide, Opened, Part, Problem, Tool, check};
use centelha_supabase::{DrawingFault, DrawingsApi, GuideApi, Remote, WholeDrawing};
use wasm_bindgen::JsCast;
use wasm_bindgen::closure::Closure;
use wasm_bindgen_futures::spawn_local;
use web_sys::{
    CanvasRenderingContext2d, Element, File, HtmlAnchorElement, HtmlCanvasElement, HtmlElement,
    HtmlInputElement, HtmlSelectElement, ImageBitmap, KeyboardEvent, PointerEvent, WheelEvent,
};

use crate::dom::listen;
use crate::{UNREACHABLE_TEXT, login_url};

use super::browser::DomPage;
use super::editor::{
    Change, Kept, Sheet, apply, new_object_html, notes_html, panel_html, read_part,
};
use super::guide::{self, CLEAR, CLEAR_MAX, Corner, Picture, corner_html};
use super::paint::{Around, Under, paint};
use super::{Desk, Page, Table, copy_name, edit_href, ids, list_href, picture};

/// O que a tela já mostra, para não escrever de novo o que não mudou.
#[derive(Default)]
struct Written {
    /// O desenho conferido por último, e as partes com erro.
    checked: Option<Drawing>,
    wrong: Vec<Part>,
    panel: String,
    notes: String,
}

/// Uma imagem de fundo que esta aba já buscou ou enviou.
enum Loaded {
    Coming,
    Here(ImageBitmap),
    Missing,
}

/// As imagens de fundo, e como a desta aba aparece. Nada disto se salva.
struct Sight {
    all: RefCell<Vec<(FileId, Loaded)>>,
    shown: Cell<bool>,
    clear: Cell<u32>,
    /// Uma imagem nova está a caminho do banco. Salvar não espera por ela: ela só entra no desenho depois de chegar.
    sending: Cell<bool>,
    /// O segundo ponto da escala acabou de entrar: o foco vai ao campo da distância.
    ask: Cell<bool>,
}

struct Studio<A> {
    page: DomPage,
    api: Rc<A>,
    table: Table,
    board: RefCell<Board>,
    sheet: RefCell<Sheet>,
    canvas: HtmlCanvasElement,
    ctx: CanvasRenderingContext2d,
    pointer: Cell<Option<(f64, f64)>>,
    /// O mapa se arrasta com o botão direito ou o do meio.
    pan: Cell<Option<(f64, f64)>>,
    /// Um quadro já está pedido.
    due: Cell<bool>,
    /// Um pedido ao banco por vez.
    busy: Cell<bool>,
    /// A página sai por um botão daqui: o navegador não pergunta.
    leaving: Cell<bool>,
    written: RefCell<Written>,
    sight: Sight,
}

fn tool_of(key: &str) -> Option<Tool> {
    Some(match key {
        "escolher" => Tool::Choose,
        "sala" => Tool::Room,
        "muro" => Tool::Wall,
        "porta" => Tool::Door,
        "janela" => Tool::Window,
        "piso" => Tool::Floor,
        "terreno" => Tool::Difficult,
        "nivel" => Tool::Level,
        "rampa" => Tool::Ramp,
        "beira" => Tool::Edge,
        "objeto" => Tool::Object(ObjectKind::Table),
        _ => return None,
    })
}

/// A tecla de cada ferramenta, com o foco no desenho.
fn tool_key(key: &str) -> Option<Tool> {
    Some(match key {
        "e" => Tool::Choose,
        "s" => Tool::Room,
        "m" => Tool::Wall,
        "p" => Tool::Door,
        "j" => Tool::Window,
        "i" => Tool::Floor,
        "t" => Tool::Difficult,
        "v" => Tool::Level,
        "r" => Tool::Ramp,
        "b" => Tool::Edge,
        "o" => Tool::Object(ObjectKind::Table),
        _ => return None,
    })
}

fn closest(e: &web_sys::Event, what: &str) -> Option<Element> {
    e.target()?.dyn_into::<Element>().ok()?.closest(what).ok()?
}

impl<A: DrawingsApi + GuideApi + 'static> Studio<A> {
    fn say(&self, text: &str) {
        self.page.say(text, None);
    }

    fn show(&self, id: &str, on: bool) {
        if let Some(e) = self.page.by_id::<HtmlElement>(id) {
            e.set_hidden(!on);
        }
    }

    fn size(&self) -> (f64, f64) {
        (
            f64::from(self.canvas.client_width()),
            f64::from(self.canvas.client_height()),
        )
    }

    /// Mexe no quadro e pede a pintura. A recusa vira fala; o que deu certo a limpa.
    fn hand(self: &Rc<Self>, work: impl FnOnce(&mut Board) -> Result<(), Refusal>) {
        let done = work(&mut self.board.borrow_mut());
        self.say(done.err().map_or("", Refusal::text));
        self.later();
    }

    /// Pinta no próximo quadro do navegador.
    fn later(self: &Rc<Self>) {
        if self.due.replace(true) {
            return;
        }
        let me = Rc::clone(self);
        let work = Closure::once_into_js(move || {
            me.due.set(false);
            me.draw();
        });
        let _ = self
            .page
            .window
            .request_animation_frame(work.unchecked_ref());
    }

    fn draw(self: &Rc<Self>) {
        let board = self.board.borrow();
        let shown = board.shown();
        if let Some(g) = board.editor().drawing().guide {
            self.need(g.file());
        }
        self.write(&board);
        if let Ok(Some(style)) = self.page.window.get_computed_style(&self.canvas) {
            let all = self.sight.all.borrow();
            let image = shown.drawing.guide.and_then(|g| {
                let at = all.iter().find(|(id, _)| *id == g.file());
                match at {
                    Some((_, Loaded::Here(image))) if self.sight.shown.get() => Some(image),
                    _ => None,
                }
            });
            let under = image.map(|image| Under {
                image,
                alpha: 1.0 - f64::from(self.sight.clear.get()) / 100.0,
            });
            let around = Around {
                wrong: &self.written.borrow().wrong,
                under,
                pointer: self.pointer.get(),
            };
            let ratio = self.page.window.device_pixel_ratio();
            paint(&self.ctx, &style, ratio, board.view, &shown, &around);
        }
        let v = board.view;
        let _ = self
            .canvas
            .set_attribute("data-vista", &format!("{} {} {}", v.scale, v.x, v.y));
    }

    /// Escreve o que mudou em volta do desenho: os botões, o quadro ao lado e a lista de erros.
    fn write(&self, board: &Board) {
        let editor = board.editor();
        let d = editor.drawing();
        let mut w = self.written.borrow_mut();
        if w.checked.as_ref() != Some(d) {
            let found = check(d);
            let problems: Vec<Problem> = found.problems;
            let notes = notes_html(&problems, &warnings(d, found.map.as_ref()));
            w.wrong = problems.iter().filter_map(|p| p.part).collect();
            w.checked = Some(d.clone());
            if w.notes != notes {
                if let Some(e) = self.page.doc.get_element_by_id(ids::NOTES) {
                    e.set_inner_html(&notes);
                }
                w.notes = notes;
            }
        }
        let panel = match board.tool() {
            Tool::Object(kind) if board.chosen().is_empty() && !editor.locked() => {
                new_object_html(kind)
            }
            _ => panel_html(d, board.chosen(), editor.locked()),
        } + &self.corner(board);
        if w.panel != panel {
            self.write_panel(&panel);
            w.panel = panel;
        }
        if self.sight.ask.take() {
            self.each("[data-campo=\"guia-distancia\"]", |e| {
                if let Some(e) = e.dyn_ref::<HtmlElement>() {
                    let _ = e.focus();
                }
            });
        }
        let (undo, redo) = editor.steps();
        for (act, on) in [
            ("desfazer", undo || board.busy() || !board.span().is_empty()),
            ("refazer", redo),
            ("salvar", self.unsaved(board)),
        ] {
            self.each(&format!("[data-faz=\"{act}\"]"), |e| {
                let _ = e.set_attribute("aria-disabled", if on { "false" } else { "true" });
            });
        }
        self.each("[data-faz=\"grupo\"]", |e| {
            let on = board.as_group();
            let _ = e.set_attribute("aria-pressed", if on { "true" } else { "false" });
        });
        let tool = board.tool();
        self.each("[data-ferramenta]", |e| {
            let mine = e.get_attribute("data-ferramenta");
            // o objeto na mão é sempre a mesma ferramenta, de qualquer tipo
            let on = mine
                .and_then(|k| tool_of(&k))
                .is_some_and(|t| discriminant(&t) == discriminant(&tool));
            let _ = e.set_attribute("aria-pressed", if on { "true" } else { "false" });
        });
    }

    fn each(&self, what: &str, work: impl Fn(&Element)) {
        let all = self
            .page
            .doc
            .query_selector_all(&format!("#{} {what}", ids::EDITOR));
        if let Ok(all) = all {
            for i in 0..all.length() {
                if let Some(e) = all.get(i).and_then(|n| n.dyn_into::<Element>().ok()) {
                    work(&e);
                }
            }
        }
    }

    /// O quadro novo troca os campos: quem estava num deles continua nele.
    fn write_panel(&self, html: &str) {
        let Some(panel) = self.page.doc.get_element_by_id(ids::PANEL) else {
            return;
        };
        let active = self.page.doc.active_element();
        let inside = active.filter(|a| panel.contains(Some(a)));
        let at = inside.and_then(|a| {
            ["data-campo", "data-faz"].iter().find_map(|k| {
                let v = a.get_attribute(k)?;
                Some(format!("[{k}=\"{v}\"]"))
            })
        });
        panel.set_inner_html(html);
        if let Some(at) = at {
            let same = panel.query_selector(&at).ok().flatten();
            let to = same.and_then(|e| e.dyn_into::<HtmlElement>().ok());
            // o que se apagou deixa o foco no desenho
            let _ = to.map_or_else(|| self.canvas.focus(), |e| e.focus());
        }
    }

    /// A parte da imagem de fundo no quadro. Com algo escolhido, no mapa do grupo ou no desenho trancado, nada.
    fn corner(&self, board: &Board) -> String {
        let editor = board.editor();
        if !board.chosen().is_empty() || board.as_group() || editor.locked() {
            return String::new();
        }
        let all = self.sight.all.borrow();
        let picture = editor.drawing().guide.map_or(Picture::None, |g| {
            match all.iter().find(|(id, _)| *id == g.file()) {
                Some((_, Loaded::Here(_))) => Picture::Here,
                Some((_, Loaded::Missing)) => Picture::Missing,
                _ => Picture::Coming,
            }
        });
        corner_html(&Corner {
            picture,
            sending: self.sight.sending.get(),
            shown: self.sight.shown.get(),
            clear: self.sight.clear.get(),
            tool: board.tool(),
            points: board.span().len(),
        })
    }

    /// Guarda como está uma imagem.
    fn hold(&self, file: FileId, now: Loaded) {
        let mut all = self.sight.all.borrow_mut();
        all.retain(|(id, _)| *id != file);
        all.push((file, now));
    }

    /// Busca a imagem, se esta aba ainda não a pediu.
    fn need(self: &Rc<Self>, file: FileId) {
        if self.sight.all.borrow().iter().any(|(id, _)| *id == file) {
            return;
        }
        self.hold(file, Loaded::Coming);
        let me = Rc::clone(self);
        spawn_local(async move {
            let got = match guide::fetch(&*me.api, &me.table.id, file).await {
                Ok(bytes) => picture::open(&me.page.window, &bytes)
                    .await
                    .ok_or_else(|| guide::UNREAD.to_owned()),
                Err(why) => Err(why),
            };
            match got {
                Ok(image) => me.hold(file, Loaded::Here(image)),
                Err(why) => {
                    me.hold(file, Loaded::Missing);
                    me.say(&why);
                }
            }
            me.later();
        });
    }

    /// Reduz, envia e põe no desenho a imagem escolhida. Ela só entra depois de estar no banco.
    fn put_image(self: &Rc<Self>, file: File) {
        if self.sight.sending.replace(true) {
            return;
        }
        self.say("Preparando a imagem…");
        self.later();
        let me = Rc::clone(self);
        spawn_local(async move {
            let done = me.sent(&file).await;
            me.sight.sending.set(false);
            match done {
                Ok((id, size)) => {
                    me.sight.shown.set(true);
                    me.hand(|b| {
                        let d = b.editor().drawing();
                        let guide = Guide::place(id, size, (d.width, d.height))?;
                        b.set_guide(Some(guide))
                    });
                    if me.board.borrow().editor().drawing().guide.is_some() {
                        me.say("Imagem posta. Acerte a escala dela e salve o mapa.");
                    }
                }
                Err(why) => {
                    me.say(&why);
                    me.later();
                }
            }
        });
    }

    /// Leva a imagem ao banco. Devolve o nome dela e o tamanho em pontos.
    async fn sent(&self, file: &File) -> Result<(FileId, (u32, u32)), String> {
        let ready = picture::prepare(&self.page.window, &self.page.doc, file).await?;
        let id = FileId::read(&self.page.new_id().to_ascii_lowercase()).ok_or(guide::UNREAD)?;
        self.say("Enviando a imagem…");
        guide::send(&*self.api, &self.table.id, id, &ready.bytes).await?;
        let size = (ready.bitmap.width(), ready.bitmap.height());
        self.hold(id, Loaded::Here(ready.bitmap));
        Ok((id, size))
    }

    /// Pega a ferramenta da imagem, ou a larga. A imagem escondida aparece: não se mexe no que não se vê.
    fn take_guide(self: &Rc<Self>, tool: Tool) {
        let held = self.board.borrow().tool() == tool;
        self.sight.shown.set(true);
        self.hand(|b| b.take(if held { Tool::Choose } else { tool }));
    }

    /// Um pedido ao banco por vez.
    fn run<F>(self: &Rc<Self>, work: F)
    where
        F: AsyncFnOnce(&Self) + 'static,
    {
        if self.busy.replace(true) {
            return;
        }
        let me = Rc::clone(self);
        spawn_local(async move {
            work(&me).await;
            me.busy.set(false);
            me.later();
        });
    }

    fn desk(&self) -> Desk<'_, DomPage, A> {
        Desk {
            page: &self.page,
            api: &*self.api,
            table: &self.table,
        }
    }

    fn unsaved(&self, board: &Board) -> bool {
        self.sheet.borrow().unsaved(board.editor().dirty())
    }

    /// Salva, se há o que salvar. Diz se o que está na tela está no banco.
    async fn save(&self) -> bool {
        let text = {
            let board = self.board.borrow();
            if !self.unsaved(&board) && !board.editor().locked() {
                return true;
            }
            board.editor().text()
        };
        let text = match text {
            Ok(text) => text,
            Err(why) => {
                self.say(why.text());
                return false;
            }
        };
        self.say("Salvando…");
        let mut sheet = self.sheet.borrow().clone();
        let kept = sheet.save(&*self.api, &text).await;
        *self.sheet.borrow_mut() = sheet;
        self.kept(kept, &text, "Mapa salvo.")
    }

    /// O que o salvar deu, na tela.
    fn kept(&self, kept: Kept, text: &str, done: &str) -> bool {
        match kept {
            Kept::Saved => {
                self.board.borrow_mut().stored(text);
                self.show(ids::CLASH, false);
                self.say(done);
                return true;
            }
            Kept::Stale => {
                self.say("Outra aba salvou este mapa antes desta. Nada foi gravado por cima.");
                self.show(ids::CLASH, true);
                self.show(ids::REOPEN, true);
            }
            Kept::Gone => {
                self.say("Este mapa foi apagado noutra aba. O desenho ainda está aqui.");
                self.show(ids::CLASH, true);
                self.show(ids::REOPEN, false);
            }
            Kept::NoSession => {
                let href = login_url(&self.table.base, &self.page.here());
                self.page.say(
                    "Sua sessão acabou, e o mapa não foi salvo. Entre de novo na outra aba e volte aqui para salvar.",
                    Some((&href, "Entrar noutra aba")),
                );
            }
            Kept::Failed(why) => self.say(&format!("O mapa não foi salvo. {why}")),
        }
        false
    }

    /// Guarda o que está na tela como outro mapa, e passa a ele.
    async fn save_as(&self) {
        let text = self.board.borrow().editor().text();
        let Ok(text) = text else { return };
        let mut sheet = self.sheet.borrow().clone();
        let (id, name) = (self.page.new_id(), copy_name(&sheet.name));
        let kept = sheet
            .save_as(&*self.api, &self.table.id, &id, &name, &text)
            .await;
        *self.sheet.borrow_mut() = sheet;
        if self.kept(kept, &text, &format!("Guardado como outro mapa: {name}.")) {
            // recarregar a página abre o mapa novo
            let href = edit_href(&self.table, &self.sheet.borrow().id);
            if let Ok(history) = self.page.window.history() {
                let _ =
                    history.replace_state_with_url(&wasm_bindgen::JsValue::NULL, "", Some(&href));
            }
            self.write_name();
        }
    }

    fn write_name(&self) {
        if let Some(e) = self.page.doc.get_element_by_id(ids::TITLE) {
            e.set_text_content(Some(&self.sheet.borrow().name));
        }
    }

    /// Um botão, pelo `data-faz`.
    fn press(self: &Rc<Self>, act: &str) {
        match act {
            "desfazer" => self.hand(|b| {
                b.undo();
                Ok(())
            }),
            "refazer" => self.hand(|b| {
                b.redo();
                Ok(())
            }),
            "ver-tudo" => {
                let size = self.size();
                self.hand(|b| {
                    let d = b.editor().drawing();
                    b.view = View::fit((d.width, d.height), size);
                    Ok(())
                });
            }
            "copiar" => self.hand(Board::copy),
            "grupo" => self.group(),
            "por-cima" => self.hand(|b| match b.chosen().first().copied() {
                Some(part) => b.raise(part),
                None => Ok(()),
            }),
            "guia-por" => {
                if let Some(input) = self.page.by_id::<HtmlInputElement>(ids::IMAGE) {
                    input.click();
                }
            }
            "guia-mover" => self.take_guide(Tool::MoveGuide),
            "guia-escala" => self.take_guide(Tool::ScaleGuide),
            "guia-tirar" => self.hand(|b| b.set_guide(None)),
            "guia-buscar" => {
                let mut all = self.sight.all.borrow_mut();
                all.retain(|(_, l)| !matches!(l, Loaded::Missing));
                drop(all);
                self.say("");
                self.later();
            }
            "girar" => self.hand(Board::turn),
            "apagar" => self.hand(Board::remove),
            "salvar" => {
                self.end_line();
                self.run(async |s: &Self| {
                    s.save().await;
                });
            }
            "combate" => {
                self.end_line();
                self.run(async |s: &Self| {
                    if s.save().await {
                        let text = s.board.borrow().editor().text();
                        if let Ok(text) = text {
                            let name = s.sheet.borrow().name.clone();
                            s.desk().fight(&name, &text).await;
                        }
                    }
                });
            }
            "baixar" => {
                self.end_line();
                let text = self.board.borrow().editor().text();
                match text {
                    Ok(text) => self.desk().hand(&self.sheet.borrow().name, &text),
                    Err(why) => self.say(why.text()),
                }
            }
            "outro" => self.run(async |s: &Self| s.save_as().await),
            "reabrir" => self.run(async |s: &Self| {
                let sure = s
                    .page
                    .confirm(
                        "Abrir o que está guardado",
                        "O que você mudou nesta aba se perde.",
                        "Abrir o guardado",
                    )
                    .await;
                if sure {
                    s.leaving.set(true);
                    let href = edit_href(&s.table, &s.sheet.borrow().id);
                    s.page.replace(&href);
                }
            }),
            _ => {}
        }
    }

    /// Mostra o mapa como chega ao grupo, ou volta ao desenho.
    fn group(self: &Rc<Self>) {
        self.end_line();
        let mut board = self.board.borrow_mut();
        let text = if board.as_group() {
            board.show_group(None);
            ""
        } else if let Some(map) = check(board.editor().drawing()).map {
            board.show_group(Some(group_view(&map)));
            "Assim o mapa chega ao grupo, sem as portas secretas nem os objetos. No jogo, as alturas e os objetos só aparecem onde ele já viu."
        } else {
            "Acerte os erros da conferência primeiro: o combate não abriria neste mapa."
        };
        drop(board);
        self.say(text);
        self.later();
    }

    /// A linha pela metade e o campo que ainda não se largou entram no desenho antes de salvar.
    fn end_line(self: &Rc<Self>) {
        let active = self.page.doc.active_element();
        if let Some(field) = active.filter(|a| a.has_attribute("data-campo"))
            && let Some(field) = field.dyn_ref::<HtmlElement>()
        {
            // largar o campo dispara o `change` dele
            let _ = field.blur();
            let _ = field.focus();
        }
        if self.board.borrow().busy() {
            self.hand(Board::escape);
        }
    }

    fn key(self: &Rc<Self>, e: &KeyboardEvent) {
        let key = e.key();
        let lower = key.to_lowercase();
        if e.ctrl_key() || e.meta_key() {
            match (lower.as_str(), e.shift_key()) {
                ("z", false) => self.press("desfazer"),
                ("z", true) | ("y", _) => self.press("refazer"),
                ("d", _) => self.press("copiar"),
                _ => return,
            }
            e.prevent_default();
            return;
        }
        if e.alt_key() {
            return;
        }
        let far = if e.shift_key() { 100 } else { 10 };
        match key.as_str() {
            "Escape" => self.hand(Board::escape),
            "Enter" => self.hand(Board::finish),
            "Delete" | "Backspace" => self.hand(Board::remove),
            "ArrowLeft" => self.hand(|b| b.nudge(-far, 0)),
            "ArrowRight" => self.hand(|b| b.nudge(far, 0)),
            "ArrowUp" => self.hand(|b| b.nudge(0, -far)),
            "ArrowDown" => self.hand(|b| b.nudge(0, far)),
            "+" | "=" => self.zoom(1.25),
            "-" => self.zoom(0.8),
            "0" => self.press("ver-tudo"),
            _ => match (lower.as_str(), tool_key(&lower)) {
                (_, Some(tool)) => self.take(tool),
                ("n", _) => self.hand(|b| {
                    b.next();
                    Ok(())
                }),
                ("g", _) => self.press("girar"),
                _ => return,
            },
        }
        e.prevent_default();
    }

    /// Troca a ferramenta. Com um objeto já na mão, o tipo dele fica.
    fn take(self: &Rc<Self>, tool: Tool) {
        self.hand(|b| match (b.tool(), tool) {
            (now @ Tool::Object(_), Tool::Object(_)) => b.take(now),
            _ => b.take(tool),
        });
    }

    fn zoom(self: &Rc<Self>, by: f64) {
        let (w, h) = self.size();
        self.board.borrow_mut().view.zoom((w / 2.0, h / 2.0), by);
        self.later();
    }

    fn at(e: &PointerEvent) -> (f64, f64) {
        (f64::from(e.offset_x()), f64::from(e.offset_y()))
    }

    fn wire_pointer(self: &Rc<Self>) {
        let canvas = self.canvas.clone();
        let on = |name: &str, work: fn(&Rc<Self>, &PointerEvent)| {
            let me = Rc::clone(self);
            listen(&canvas, name, move |e| {
                if let Some(e) = e.dyn_ref::<PointerEvent>() {
                    work(&me, e);
                }
            });
        };
        on("pointerdown", |me, e| {
            let _ = me.canvas.focus();
            let _ = me.canvas.set_pointer_capture(e.pointer_id());
            let at = Self::at(e);
            me.pointer.set(Some(at));
            if e.button() == 0 {
                me.hand(|b| b.press(at, e.shift_key(), e.alt_key()));
            } else {
                me.pan.set(Some(at));
            }
        });
        on("pointermove", |me, e| {
            let at = Self::at(e);
            me.pointer.set(Some(at));
            if let Some(was) = me.pan.get() {
                me.pan.set(Some(at));
                me.board.borrow_mut().view.pan(at.0 - was.0, at.1 - was.1);
            } else {
                me.board.borrow_mut().point(at, e.alt_key());
            }
            me.later();
        });
        on("pointerup", |me, e| {
            if me.pan.take().is_some() {
                return;
            }
            let at = Self::at(e);
            // a recusa do clique já foi dita no descer do botão
            if me.board.borrow().busy() {
                me.hand(|b| b.release(at, e.alt_key()));
            }
            if me.board.borrow().span().len() > 1 {
                me.sight.ask.set(true);
                me.later();
            }
        });
        on("pointercancel", |me, _| {
            me.pan.set(None);
            me.board.borrow_mut().drop_drag();
            me.later();
        });
        on("pointerleave", |me, _| {
            me.pointer.set(None);
            me.board.borrow_mut().leave();
            me.later();
        });
        let me = Rc::clone(self);
        listen(&canvas, "dblclick", move |_| {
            if me.board.borrow().busy() {
                me.hand(Board::finish);
            }
        });
        listen(&canvas, "contextmenu", |e| e.prevent_default());
        let me = Rc::clone(self);
        listen(&canvas, "wheel", move |e| {
            e.prevent_default();
            if let Some(w) = e.dyn_ref::<WheelEvent>() {
                let at = (f64::from(w.offset_x()), f64::from(w.offset_y()));
                let by = (-w.delta_y() / 400.0).exp().clamp(0.5, 2.0);
                me.board.borrow_mut().view.zoom(at, by);
                me.later();
            }
        });
    }

    fn wire(self: &Rc<Self>) {
        self.wire_pointer();
        let me = Rc::clone(self);
        listen(&self.canvas, "keydown", move |e| {
            if let Some(e) = e.dyn_ref::<KeyboardEvent>() {
                me.key(e);
            }
        });
        // salvar vale com o foco em qualquer lugar da página
        let me = Rc::clone(self);
        listen(&self.page.doc, "keydown", move |e| {
            let Some(k) = e.dyn_ref::<KeyboardEvent>() else {
                return;
            };
            if (k.ctrl_key() || k.meta_key()) && k.key().eq_ignore_ascii_case("s") {
                k.prevent_default();
                me.press("salvar");
            }
        });
        if let Some(all) = self.page.doc.get_element_by_id(ids::EDITOR) {
            let me = Rc::clone(self);
            listen(&all, "click", move |e| {
                if let Some(key) = closest(&e, "[data-ferramenta]")
                    .and_then(|b| b.get_attribute("data-ferramenta"))
                {
                    if let Some(tool) = tool_of(&key) {
                        me.take(tool);
                    }
                } else if let Some(b) = closest(&e, "[data-faz]") {
                    if b.get_attribute("aria-disabled").as_deref() != Some("true") {
                        me.press(&b.get_attribute("data-faz").unwrap_or_default());
                    }
                } else if let Some(part) = closest(&e, "[data-parte]")
                    .and_then(|b| read_part(&b.get_attribute("data-parte")?))
                {
                    me.hand(|b| {
                        b.choose(part);
                        Ok(())
                    });
                }
            });
            let me = Rc::clone(self);
            listen(&all, "change", move |e| me.changed(&e));
        }
        if let Some(input) = self.page.by_id::<HtmlInputElement>(ids::IMAGE) {
            let me = Rc::clone(self);
            listen(&input.clone(), "change", move |_| {
                let file = input.files().and_then(|l| l.get(0));
                // o mesmo arquivo pode ser escolhido de novo depois
                input.set_value("");
                if let Some(file) = file {
                    me.put_image(file);
                }
            });
        }
        let me = Rc::clone(self);
        listen(&self.page.window, "resize", move |_| me.later());
        let me = Rc::clone(self);
        listen(&self.page.window, "beforeunload", move |e| {
            let board = me.board.borrow();
            // com um pedido no ar, ainda não se sabe o que o banco guarda
            let open =
                me.unsaved(&board) || board.busy() || me.busy.get() || me.sight.sending.get();
            if open && !me.leaving.get() {
                e.prevent_default();
            }
        });
    }

    /// Um campo do quadro mudou.
    fn changed(self: &Rc<Self>, e: &web_sys::Event) {
        let Some(field) = closest(e, "[data-campo]") else {
            return;
        };
        let name = field.get_attribute("data-campo").unwrap_or_default();
        let input = field.dyn_ref::<HtmlInputElement>();
        let value = input
            .map(HtmlInputElement::value)
            .or_else(|| {
                field
                    .dyn_ref::<HtmlSelectElement>()
                    .map(HtmlSelectElement::value)
            })
            .unwrap_or_default();
        let change = Change {
            field: &name,
            value: &value,
            checked: input.is_some_and(HtmlInputElement::checked),
        };
        match name.as_str() {
            "guia-mostrar" => {
                self.sight.shown.set(change.checked);
                return self.later();
            }
            "guia-transparencia" => {
                let clear = value.parse().unwrap_or(CLEAR);
                self.sight.clear.set(clear.min(CLEAR_MAX));
                return self.later();
            }
            _ => {}
        }
        // trocar o quadro ao lado larga o campo que some: aí não há o que mudar
        let Ok(mut board) = self.board.try_borrow_mut() else {
            return;
        };
        let done = apply(&mut board, change);
        drop(board);
        if let Err(why) = done {
            self.say(why);
            // o campo volta ao que vale
            self.written.borrow_mut().panel.clear();
        } else {
            self.say("");
        }
        self.later();
    }
}

/// O mapa, ou a frase de por que ele não abriu.
async fn fetch<A: DrawingsApi>(
    page: &DomPage,
    api: &A,
    table: &Table,
    id: &str,
) -> Result<(WholeDrawing, Opened), String> {
    let whole = match api.drawing(id).await {
        Remote::Ready(Ok(w)) if w.table_id == table.id => w,
        Remote::Ready(Ok(_)) => return Err("Este mapa é de outra mesa.".to_owned()),
        Remote::Ready(Err(e)) => {
            return Err(if e.fault == DrawingFault::NotMaster {
                "Só o Mestre da mesa vê os mapas dela.".to_owned()
            } else {
                e.text
            });
        }
        Remote::Unreachable => return Err(UNREACHABLE_TEXT.to_owned()),
        Remote::NoSession => {
            page.replace(&login_url(&table.base, &page.here()));
            return Err(String::new());
        }
    };
    let opened = read(&whole.text).map_err(|_| {
        "Este mapa foi guardado num formato que esta versão do editor não lê. Ele continua lá: dá para baixá-lo na lista.".to_owned()
    })?;
    Ok((whole, opened))
}

/// Abre o editor no lugar da lista.
pub(super) async fn open<A: DrawingsApi + GuideApi + 'static>(
    page: DomPage,
    api: Rc<A>,
    table: Table,
    id: &str,
) {
    if let Some(a) = page.by_id::<HtmlAnchorElement>(ids::BACK) {
        a.set_href(&list_href(&table));
    }
    for (what, on) in [(ids::LISTING, false), (ids::EDITOR, true)] {
        if let Some(e) = page.by_id::<HtmlElement>(what) {
            e.set_hidden(!on);
        }
    }
    let (whole, opened) = match fetch(&page, &*api, &table, id).await {
        Ok(got) => got,
        Err(why) => {
            page.say(&why, None);
            return;
        }
    };
    let Some(canvas) = page.by_id::<HtmlCanvasElement>(ids::CANVAS) else {
        return;
    };
    if let Some(e) = page.by_id::<HtmlElement>(ids::WORK) {
        e.set_hidden(false);
    }
    let ctx = canvas.get_context("2d").ok().flatten();
    let Some(ctx) = ctx.and_then(|c| c.dyn_into::<CanvasRenderingContext2d>().ok()) else {
        page.say("Este navegador não desenha o editor.", None);
        return;
    };
    let locked = opened.locked;
    let size = (
        f64::from(canvas.client_width()),
        f64::from(canvas.client_height()),
    );
    let studio = Rc::new(Studio {
        board: RefCell::new(Board::open(opened, size)),
        sheet: RefCell::new(Sheet::of(&whole)),
        page,
        api,
        table,
        canvas,
        ctx,
        pointer: Cell::new(None),
        pan: Cell::new(None),
        due: Cell::new(false),
        busy: Cell::new(false),
        leaving: Cell::new(false),
        written: RefCell::default(),
        sight: Sight {
            all: RefCell::default(),
            shown: Cell::new(true),
            clear: Cell::new(CLEAR),
            sending: Cell::new(false),
            ask: Cell::new(false),
        },
    });
    studio.write_name();
    studio.wire();
    if locked {
        studio.say(Refusal::Locked.text());
    } else {
        studio.say("");
    }
    studio.later();
}

/// O `desenho` do endereço da página.
pub(super) fn asked(search: &str) -> Option<String> {
    let params = web_sys::UrlSearchParams::new_with_str(search).ok()?;
    params.get("desenho").filter(|id| !id.is_empty())
}
