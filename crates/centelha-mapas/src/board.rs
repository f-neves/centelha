//! O quadro do editor: a ferramenta na mão, o que ela está fazendo e o que está escolhido. Não sabe de tela: recebe o ponteiro
//! em pixels e devolve o que se desenha.
//!
//! O gesto pela metade se mostra numa cópia do desenho ([`Board::shown`]) feita pela mesma conta que o grava no fim. Por isso o
//! que se vê enquanto se arrasta é o que fica.

use centelha_grid::Point;
use centelha_grid::ground::Slope;
use centelha_grid::map::{Object, ObjectKind, OpeningKind, RegionKind};

use crate::drawing::{Drawing, Gap, Part};
use crate::edit::{self, Chosen, Refusal, WallLook};
use crate::editor::Editor;
use crate::guide::{Guide, whole};
use crate::snap::{GRID, Snapped};
use crate::view::View;
use crate::{Opened, hit, objects, snap};

/// Até quantos pixels o ponteiro encaixa, escolhe ou pega uma ponta.
const REACH: f64 = 10.0;
/// Quantos pixels o ponteiro anda até o clique virar arrasto.
const SLACK: f64 = 4.0;
/// O passo da abertura no muro, em cm.
const SLIDE: i32 = 10;

/// A ferramenta na mão.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tool {
    Choose,
    /// Arrastar um retângulo: o piso e os quatro muros.
    Room,
    /// Clique a clique.
    Wall,
    Door,
    Window,
    /// Arrastar dá o retângulo; clicar dá o polígono, ponto a ponto.
    Floor,
    Difficult,
    /// O piso com altura própria, como o Piso.
    Level,
    /// Arrastar de baixo para o alto.
    Ramp,
    /// Clique a clique, como o muro.
    Edge,
    /// Um objeto do tipo, a cada clique.
    Object(ObjectKind),
    /// Arrastar a imagem por baixo do desenho, sem encaixe.
    MoveGuide,
    /// Dois cliques na imagem. A distância entre eles vem depois ([`Board::scale_guide`]).
    ScaleGuide,
}

impl Tool {
    /// Se ela traça uma linha aberta, e não um polígono.
    fn open_line(self) -> bool {
        matches!(self, Self::Wall | Self::Edge)
    }

    /// Se o clique sem arrasto começa um polígono.
    fn polygon(self) -> bool {
        matches!(self, Self::Floor | Self::Difficult | Self::Level)
    }

    /// Se ela mexe na imagem, e não no desenho.
    pub fn on_guide(self) -> bool {
        matches!(self, Self::MoveGuide | Self::ScaleGuide)
    }
}

/// O que se arrasta.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Drag {
    /// Um retângulo novo, a partir deste canto.
    New(Point),
    /// O retângulo que escolhe.
    Box,
    /// O que está escolhido. `anchor` é o ponto que encaixa; `click`, o que se escolhe sozinho se o ponteiro não andar.
    Move {
        anchor: Point,
        click: Option<Part>,
    },
    Vertex(Part, usize),
    /// A abertura pelo muro dela, pega a tantos cm do começo.
    Slide {
        wall: usize,
        gap: usize,
        hold: i32,
    },
    /// A imagem por baixo do desenho.
    Guide,
}

/// O quadro como está agora, com o gesto pela metade.
#[derive(Debug, Clone, PartialEq)]
pub struct Shown {
    pub drawing: Drawing,
    pub chosen: Chosen,
    /// A linha do muro ou do polígono que se está traçando, com o ponto sob o ponteiro no fim.
    pub line: Vec<Point>,
    /// O retângulo que escolhe, em cm.
    pub frame: Option<[(f64, f64); 2]>,
    /// Onde o ponteiro encaixou, com uma ferramenta que desenha.
    pub mark: Option<Snapped>,
    /// O tamanho do que se desenha, para ler ao lado do ponteiro.
    pub size: Option<String>,
    /// Por que o gesto, se acabasse aqui, não faria nada.
    pub refused: Option<Refusal>,
}

/// O desenho aberto, com a mão de quem o edita.
#[derive(Debug, Clone)]
pub struct Board {
    editor: Editor,
    pub view: View,
    tool: Tool,
    chosen: Chosen,
    line: Vec<Point>,
    /// Os pontos da escala da imagem: até dois.
    span: Vec<Point>,
    drag: Option<Drag>,
    /// O ponteiro: onde desceu, e onde está, em pixels.
    down: (f64, f64),
    at: Option<(f64, f64)>,
    /// O ponteiro andou o bastante para ser arrasto.
    moved: bool,
    /// O encaixe desligado (Alt).
    off: bool,
    /// O objeto novo nasce com um quarto de volta.
    turned: bool,
    /// O mapa como chega ao grupo, enquanto se olha para ele. Aí nada se muda.
    group: Option<Drawing>,
}

type Done<T = ()> = Result<T, Refusal>;

/// Metros, com vírgula: `4,5 m`.
pub fn metres(cm: f64) -> String {
    let text = format!("{:.2}", cm / 100.0);
    let text = text.trim_end_matches('0').trim_end_matches('.');
    format!("{} m", text.replace('.', ","))
}

/// A distância entre dois pontos, em cm.
fn apart(a: Point, b: Point) -> f64 {
    f64::from(a.x() - b.x()).hypot(f64::from(a.y() - b.y()))
}

impl Board {
    /// Abre um desenho, inteiro na tela de `screen` pixels.
    pub fn open(opened: Opened, screen: (f64, f64)) -> Self {
        let size = (opened.drawing.width, opened.drawing.height);
        Self {
            view: View::fit(size, screen),
            editor: Editor::open(opened),
            tool: Tool::Choose,
            chosen: Chosen::new(),
            line: Vec::new(),
            span: Vec::new(),
            drag: None,
            down: (0.0, 0.0),
            at: None,
            moved: false,
            off: false,
            turned: false,
            group: None,
        }
    }

    pub fn editor(&self) -> &Editor {
        &self.editor
    }

    /// O banco guardou este texto ([`Editor::stored`]).
    pub fn stored(&mut self, text: &str) {
        self.editor.stored(text);
    }

    pub fn tool(&self) -> Tool {
        self.tool
    }

    pub fn chosen(&self) -> &Chosen {
        &self.chosen
    }

    /// Os pontos já postos da escala da imagem.
    pub fn span(&self) -> &[Point] {
        &self.span
    }

    /// Se há um gesto ou uma linha pela metade.
    pub fn busy(&self) -> bool {
        self.drag.is_some() || !self.line.is_empty()
    }

    /// Se o que está na tela é o mapa do grupo.
    pub fn as_group(&self) -> bool {
        self.group.is_some()
    }

    /// Mostra o mapa do grupo, ou volta ao desenho. A escolha e a linha pela metade se soltam, para nenhuma tecla mexer no que não se vê.
    pub fn show_group(&mut self, group: Option<Drawing>) {
        self.drag = None;
        if group.is_some() {
            self.line.clear();
            self.chosen.clear();
        }
        self.group = group;
    }

    /// Troca a ferramenta. A linha pela metade acaba antes, como no Esc.
    ///
    /// # Errors
    ///
    /// A recusa da linha que acabou. A ferramenta se troca mesmo assim.
    pub fn take(&mut self, tool: Tool) -> Done {
        let end = self.finish();
        self.show_group(None);
        // o quadro ao lado é o do objeto novo, e não o do que estava escolhido
        if matches!(tool, Tool::Object(_)) || tool.on_guide() {
            self.chosen.clear();
        }
        self.span.clear();
        self.tool = tool;
        end
    }

    fn reach(&self) -> f64 {
        self.view.reach(REACH)
    }

    /// O ponteiro encaixado. O que está em `skip` não puxa.
    fn snapped(&self, p: (f64, f64), skip: &Chosen) -> Option<Snapped> {
        snap::snap(self.editor.drawing(), p, self.reach(), self.off, skip)
    }

    /// O ponteiro encaixado, para desenhar.
    fn mark(&self) -> Option<Snapped> {
        if self.tool.on_guide() {
            return None;
        }
        let p = self.view.map(self.at?);
        if matches!(self.tool, Tool::Object(_)) {
            return snap::step(self.editor.drawing(), p, self.off);
        }
        self.snapped(p, &Chosen::new())
    }

    /// O botão do ponteiro desceu em `at`. `more` (Shift) junta à escolha, ou tira dela; `off` (Alt) desliga o encaixe.
    ///
    /// # Errors
    ///
    /// A recusa do que o clique fez.
    pub fn press(&mut self, at: (f64, f64), more: bool, off: bool) -> Done {
        (self.at, self.down, self.moved, self.off) = (Some(at), at, false, off);
        if self.as_group() {
            return Ok(());
        }
        if self.tool == Tool::Choose {
            self.grab(more);
            return Ok(());
        }
        if self.editor.locked() {
            return Err(Refusal::Locked);
        }
        if self.tool.on_guide() {
            return self.press_guide(at);
        }
        let Some(mark) = self.mark() else {
            return Ok(());
        };
        match self.tool {
            Tool::Choose | Tool::MoveGuide | Tool::ScaleGuide => {}
            Tool::Room | Tool::Ramp => self.drag = Some(Drag::New(mark.at)),
            tool if tool.polygon() && self.line.is_empty() => {
                self.drag = Some(Drag::New(mark.at));
            }
            Tool::Wall | Tool::Edge | Tool::Floor | Tool::Difficult | Tool::Level => {
                return self.corner(mark.at);
            }
            Tool::Door | Tool::Window => {
                let (wall, cm) = self.on_wall().ok_or(Refusal::NoWall)?;
                let kind = self.opening();
                let made = self.editor.edit(|d| edit::opening(d, wall, kind, cm))?;
                self.chosen = Chosen::from([made]);
            }
            Tool::Object(kind) => {
                // o novo não fica escolhido: o quadro ao lado segue com o tipo do próximo
                let turned = self.turned;
                self.editor
                    .edit(|d| objects::put(d, kind, turned, mark.at))?;
                self.chosen.clear();
            }
        }
        Ok(())
    }

    /// O clique na imagem: começa a movê-la, ou põe um ponto da escala. O terceiro ponto recomeça.
    fn press_guide(&mut self, at: (f64, f64)) -> Done {
        if self.editor.drawing().guide.is_none() {
            return Err(Refusal::Missing);
        }
        if self.tool == Tool::MoveGuide {
            self.drag = Some(Drag::Guide);
            return Ok(());
        }
        let p = self.free(at).ok_or(Refusal::OffMap)?;
        if self.span.len() > 1 {
            self.span.clear();
        }
        self.span.push(p);
        Ok(())
    }

    /// O centímetro sob o ponteiro, dentro do mapa ou fora: a imagem pode passar dele.
    fn free(&self, at: (f64, f64)) -> Option<Point> {
        let (x, y) = self.view.map(at);
        Point::new(whole(x), whole(y)).ok()
    }

    fn opening(&self) -> OpeningKind {
        if self.tool == Tool::Door {
            OpeningKind::Door
        } else {
            OpeningKind::Window
        }
    }

    /// O muro sob o ponteiro, e o lugar nele, no passo da abertura.
    fn on_wall(&self) -> Option<(usize, i32)> {
        let p = self.view.map(self.at?);
        let (wall, cm) = hit::wall(self.editor.drawing(), p, self.reach())?;
        Some((wall, self.slid(cm)))
    }

    fn slid(&self, cm: i32) -> i32 {
        if self.off {
            cm
        } else {
            (cm + SLIDE / 2).div_euclid(SLIDE) * SLIDE
        }
    }

    /// Mais um ponto na linha. O clique no primeiro a fecha.
    fn corner(&mut self, at: Point) -> Done {
        if self.line.last() == Some(&at) {
            return Ok(());
        }
        let start = self.line.first() == Some(&at);
        let close = start && self.line.len() > 2;
        // com dois pontos ainda não há o que fechar
        if start && !close && !self.tool.open_line() {
            return Ok(());
        }
        // o muro fechado volta ao começo; o polígono se fecha sozinho
        if !close || self.tool.open_line() {
            self.line.push(at);
        }
        if close { self.finish() } else { Ok(()) }
    }

    /// O clique de quem escolhe.
    fn grab(&mut self, more: bool) {
        let p = self.view.map(self.down);
        let (d, reach) = (self.editor.drawing(), self.reach());
        // a ponta da única parte escolhida vem antes do que está por cima dela
        if let (Some(&only), 1, false) = (self.chosen.first(), self.chosen.len(), more)
            && let Some(i) = hit::handle(d, only, p, reach)
        {
            self.drag = Some(Drag::Vertex(only, i));
            return;
        }
        // o muro se pega pela espessura; fora dela, com folga menor que a do encaixe
        let Some(part) = hit::part(d, p, reach / 2.0) else {
            if !more {
                self.chosen.clear();
            }
            self.drag = Some(Drag::Box);
            return;
        };
        if more {
            if !self.chosen.remove(&part) {
                self.chosen.insert(part);
            }
            return;
        }
        let was = self.chosen.contains(&part);
        if !was {
            self.chosen = Chosen::from([part]);
        }
        if let Part::Gap(wall, gap) = part {
            self.chosen = Chosen::from([part]);
            if let Some(w) = d.walls.get(wall)
                && let Some(g) = w.gaps.get(gap)
            {
                let hold = hit::along(w, p) - g.from;
                self.drag = Some(Drag::Slide { wall, gap, hold });
            }
            return;
        }
        self.drag = hit::anchor(d, &self.chosen, p).map(|anchor| Drag::Move {
            anchor,
            click: was.then_some(part),
        });
    }

    /// O ponteiro andou até `at`.
    pub fn point(&mut self, at: (f64, f64), off: bool) {
        (self.at, self.off) = (Some(at), off);
        if self.drag.is_some() && (at.0 - self.down.0).hypot(at.1 - self.down.1) > SLACK {
            self.moved = true;
        }
    }

    /// O ponteiro saiu do quadro.
    pub fn leave(&mut self) {
        if self.drag.is_none() {
            self.at = None;
        }
    }

    /// Larga o arrasto sem fazer nada: o navegador tomou o ponteiro.
    pub fn drop_drag(&mut self) {
        self.drag = None;
    }

    /// O que o arrasto faz no desenho, e o que fica escolhido. É a mesma conta no meio do gesto e no fim dele.
    fn gesture(&self, drag: Drag, d: &mut Drawing) -> Done<Chosen> {
        if self.editor.locked() && drag != Drag::Box {
            return Err(Refusal::Locked);
        }
        let Some(at) = self.at else {
            return Ok(self.chosen.clone());
        };
        let p = self.view.map(at);
        match drag {
            Drag::New(from) => {
                let to = self.mark().ok_or(Refusal::OffMap)?.at;
                match self.tool {
                    Tool::Room => edit::room(d, from, to).map(|made| made.into_iter().collect()),
                    Tool::Level => edit::level(d, from, to).map(|made| Chosen::from([made])),
                    Tool::Ramp => edit::ramp(d, from, to).map(|made| Chosen::from([made])),
                    tool => edit::rect(d, kind_of(tool), from, to).map(|made| Chosen::from([made])),
                }
            }
            Drag::Box => {
                let mut all = hit::boxed(d, self.view.map(self.down), p);
                all.extend(&self.chosen);
                Ok(all)
            }
            Drag::Move { anchor, .. } => {
                let start = self.view.map(self.down);
                let to = (
                    f64::from(anchor.x()) + p.0 - start.0,
                    f64::from(anchor.y()) + p.1 - start.1,
                );
                // fora do mapa o encaixe pararia na borda, e o resto do que se move passaria dela
                let things = self.chosen.iter().all(|p| matches!(p, Part::Object(_)));
                let to = if things {
                    snap::step(d, to, self.off)
                } else {
                    self.snapped(to, &self.chosen)
                };
                let to = to.ok_or(Refusal::OffMap)?.at;
                edit::shift(d, &self.chosen, to.x() - anchor.x(), to.y() - anchor.y())?;
                Ok(self.chosen.clone())
            }
            Drag::Guide => {
                let start = self.view.map(self.down);
                let g = d.guide.ok_or(Refusal::Missing)?;
                d.guide = Some(g.moved(whole(p.0 - start.0), whole(p.1 - start.1))?);
                Ok(self.chosen.clone())
            }
            Drag::Vertex(part, i) => {
                let skip = Chosen::from([part]);
                let to = self.snapped(p, &skip).ok_or(Refusal::OffMap)?.at;
                edit::vertex(d, part, i, to)?;
                Ok(self.chosen.clone())
            }
            Drag::Slide { wall, gap, hold } => {
                let w = d.walls.get(wall).ok_or(Refusal::Missing)?;
                let g = *w.gaps.get(gap).ok_or(Refusal::Missing)?;
                // perto da ponta, a abertura encosta nela
                #[allow(clippy::cast_possible_truncation, reason = "cabe no mapa")]
                let last = (w.length().round() as i32 - g.width).max(0);
                let from = self.slid(hit::along(w, p) - hold).clamp(0, last);
                let made = edit::set_opening(d, wall, gap, Gap { from, ..g })?;
                Ok(Chosen::from([made]))
            }
        }
    }

    /// O botão do ponteiro subiu: o gesto vale, ou não muda nada.
    ///
    /// # Errors
    ///
    /// Por que o gesto não valeu.
    pub fn release(&mut self, at: (f64, f64), off: bool) -> Done {
        self.point(at, off);
        let Some(drag) = self.drag.take() else {
            return Ok(());
        };
        if !self.moved {
            match drag {
                // o clique no chão começa o polígono; o da sala não faz nada
                Drag::New(from) if self.tool.polygon() => self.line = vec![from],
                Drag::Move {
                    click: Some(part), ..
                } => self.chosen = Chosen::from([part]),
                _ => {}
            }
            return Ok(());
        }
        if drag == Drag::Box {
            let mut d = self.editor.drawing().clone();
            self.chosen = self.gesture(drag, &mut d)?;
            return Ok(());
        }
        let mut editor = self.editor.clone();
        self.chosen = editor.edit(|d| self.gesture(drag, d))?;
        self.editor = editor;
        Ok(())
    }

    /// Acaba a linha: o muro com os pontos postos, ou o polígono. Com pontos de menos, ela some.
    ///
    /// # Errors
    ///
    /// A recusa da ferramenta. A linha some.
    pub fn finish(&mut self) -> Done {
        let line = std::mem::take(&mut self.line);
        let need = if self.tool.open_line() { 2 } else { 3 };
        if line.len() < need {
            return Ok(());
        }
        let tool = self.tool;
        self.chosen = self.editor.edit(|d| match tool {
            Tool::Wall => edit::wall(d, &line).map(|made| made.into_iter().collect()),
            Tool::Edge => edit::edge(d, &line).map(|made| made.into_iter().collect()),
            Tool::Level => {
                let made = edit::region(d, RegionKind::Floor, &line)?;
                edit::set_slope(d, made, Some(Slope::Flat(edit::LEVEL)))?;
                Ok(Chosen::from([made]))
            }
            tool => edit::region(d, kind_of(tool), &line).map(|made| Chosen::from([made])),
        })?;
        Ok(())
    }

    /// O Esc: larga o que se arrasta; senão, acaba a linha; senão, volta a escolher; senão, solta a escolha.
    ///
    /// # Errors
    ///
    /// As de [`Board::finish`].
    pub fn escape(&mut self) -> Done {
        if self.as_group() {
            self.show_group(None);
            return Ok(());
        }
        if self.drag.take().is_some() {
            return Ok(());
        }
        if !self.line.is_empty() {
            return self.finish();
        }
        if self.tool == Tool::Choose {
            self.chosen.clear();
        }
        self.span.clear();
        self.tool = Tool::Choose;
        Ok(())
    }

    /// Desfaz: o último ponto da linha ou da escala, se há um; senão, o último passo.
    pub fn undo(&mut self) -> bool {
        self.show_group(None);
        if self.line.pop().is_some() || self.span.pop().is_some() {
            return true;
        }
        let done = self.editor.undo();
        self.prune();
        done
    }

    /// Refaz.
    pub fn redo(&mut self) -> bool {
        self.show_group(None);
        self.span.clear();
        let done = self.line.is_empty() && self.editor.redo();
        self.prune();
        done
    }

    /// Tira da escolha o que não existe mais, e da mão a ferramenta da imagem, se ela se foi.
    fn prune(&mut self) {
        let d = self.editor.drawing();
        self.chosen.retain(|p| d.has(*p));
        if self.tool.on_guide() && d.guide.is_none() {
            self.leave_guide();
        }
    }

    /// Larga a ferramenta da imagem, com os pontos da escala. Quem escolhe uma parte passa a mexer nela, e não na imagem.
    fn leave_guide(&mut self) {
        if self.tool.on_guide() {
            self.span.clear();
            self.tool = Tool::Choose;
        }
    }

    /// Uma mudança no que está escolhido, feita de uma vez. O que ela devolve passa a ser a escolha.
    fn change(&mut self, work: impl FnOnce(&mut Drawing, &Chosen) -> Done<Chosen>) -> Done {
        self.show_group(None);
        let chosen = self.chosen.clone();
        self.chosen = self.editor.edit(|d| work(d, &chosen))?;
        Ok(())
    }

    /// Apaga o que está escolhido.
    ///
    /// # Errors
    ///
    /// As de [`edit::remove`].
    pub fn remove(&mut self) -> Done {
        self.change(|d, chosen| edit::remove(d, chosen).map(|()| Chosen::new()))
    }

    /// Gira o que está escolhido um quarto de volta, em torno do meio. Com um objeto na mão e nada escolhido, gira o próximo.
    ///
    /// # Errors
    ///
    /// As de [`edit::turn`].
    pub fn turn(&mut self) -> Done {
        if matches!(self.tool, Tool::Object(_)) && self.chosen.is_empty() {
            self.turned = !self.turned;
            return Ok(());
        }
        self.change(|d, chosen| {
            if let Some(pivot) = edit::middle(d, chosen) {
                edit::turn(d, chosen, pivot)?;
            }
            Ok(chosen.clone())
        })
    }

    /// Copia o que está escolhido para o lado, e escolhe a cópia. Na borda, a cópia vai para o outro lado.
    ///
    /// # Errors
    ///
    /// As de [`edit::copy`].
    pub fn copy(&mut self) -> Done {
        self.change(|d, chosen| {
            let mut out = Err(Refusal::OffMap);
            for (dx, dy) in [(GRID, GRID), (-GRID, GRID), (GRID, -GRID), (-GRID, -GRID)] {
                let mut next = d.clone();
                out = edit::copy(&mut next, chosen, dx, dy);
                if out.is_ok() {
                    *d = next;
                }
                if out != Err(Refusal::OffMap) {
                    break;
                }
            }
            out
        })
    }

    /// Empurra o que está escolhido, em cm. A abertura sozinha anda pelo muro dela. Com a ferramenta que move a imagem, é ela
    /// que anda.
    ///
    /// # Errors
    ///
    /// As de [`edit::shift`], de [`edit::set_opening`] e de [`Guide::moved`].
    pub fn nudge(&mut self, dx: i32, dy: i32) -> Done {
        if let (Tool::MoveGuide, Some(g)) = (self.tool, self.editor.drawing().guide) {
            return self.set_guide(Some(g.moved(dx, dy)?));
        }
        self.change(|d, chosen| {
            let (Some(&Part::Gap(wall, gap)), 1) = (chosen.first(), chosen.len()) else {
                edit::shift(d, chosen, dx, dy)?;
                return Ok(chosen.clone());
            };
            let w = d.walls.get(wall).ok_or(Refusal::Missing)?;
            let g = *w.gaps.get(gap).ok_or(Refusal::Missing)?;
            // a seta anda no sentido do muro que mais se parece com ela
            let (wx, wy) = (w.b.x() - w.a.x(), w.b.y() - w.a.y());
            let ahead = i64::from(dx) * i64::from(wx) + i64::from(dy) * i64::from(wy);
            let step = (dx.abs() + dy.abs()) * i32::from(ahead.signum() as i8);
            let to = Gap {
                from: g.from + step,
                ..g
            };
            edit::set_opening(d, wall, gap, to).map(|made| Chosen::from([made]))
        })
    }

    /// Escolhe a parte seguinte do desenho, na ordem das listas; no fim, volta ao começo.
    pub fn next(&mut self) {
        let d = self.editor.drawing();
        let walls = d.walls.iter().enumerate().flat_map(|(i, w)| {
            let gaps = (0..w.gaps.len()).map(move |g| Part::Gap(i, g));
            std::iter::once(Part::Wall(i)).chain(gaps)
        });
        let all: Vec<Part> = (0..d.regions.len())
            .map(Part::Region)
            .chain(walls)
            .chain((0..d.edges.len()).map(Part::Edge))
            .chain((0..d.objects.len()).map(Part::Object))
            .collect();
        let now = self.chosen.last();
        let at = all.iter().position(|p| Some(p) == now);
        let next = at.and_then(|i| all.get(i + 1)).or_else(|| all.first());
        self.chosen = next.copied().into_iter().collect();
        self.leave_guide();
    }

    /// Escolhe só esta parte, se ela existe.
    pub fn choose(&mut self, part: Part) {
        self.chosen = Chosen::from([part]);
        self.leave_guide();
        self.prune();
    }

    /// Dá ao piso escolhido uma altura, uma rampa, ou nada.
    ///
    /// # Errors
    ///
    /// As de [`edit::set_slope`].
    pub fn set_slope(&mut self, part: Part, slope: Option<Slope>) -> Done {
        self.change(|d, chosen| edit::set_slope(d, part, slope).map(|()| chosen.clone()))
    }

    /// Dá um teto aos pisos escolhidos, ou nenhum.
    ///
    /// # Errors
    ///
    /// As de [`edit::set_ceiling`].
    pub fn set_ceiling(&mut self, to: Option<i32>) -> Done {
        self.change(|d, chosen| edit::set_ceiling(d, chosen, to).map(|()| chosen.clone()))
    }

    /// Põe o piso por cima dos outros.
    ///
    /// # Errors
    ///
    /// As de [`edit::raise`].
    pub fn raise(&mut self, part: Part) -> Done {
        self.change(|d, _| edit::raise(d, part).map(|made| Chosen::from([made])))
    }

    /// Troca o objeto escolhido por outro.
    ///
    /// # Errors
    ///
    /// As de [`objects::set`].
    pub fn set_object(&mut self, at: usize, to: Object) -> Done {
        self.change(|d, chosen| objects::set(d, at, to).map(|()| chosen.clone()))
    }

    /// Troca a abertura escolhida.
    ///
    /// # Errors
    ///
    /// As de [`edit::set_opening`].
    pub fn set_opening(&mut self, wall: usize, gap: usize, to: Gap) -> Done {
        self.change(|d, _| edit::set_opening(d, wall, gap, to).map(|made| Chosen::from([made])))
    }

    /// Troca o quadro de um muro.
    ///
    /// # Errors
    ///
    /// As de [`edit::set_wall`].
    pub fn set_wall(&mut self, wall: usize, look: WallLook) -> Done {
        self.change(|d, chosen| edit::set_wall(d, wall, look).map(|()| chosen.clone()))
    }

    /// Põe, troca ou tira a imagem por baixo do desenho.
    ///
    /// # Errors
    ///
    /// O desenho trancado.
    pub fn set_guide(&mut self, guide: Option<Guide>) -> Done {
        self.change(|d, chosen| {
            d.guide = guide;
            Ok(chosen.clone())
        })?;
        // os pontos eram da imagem como ela estava
        self.span.clear();
        self.prune();
        Ok(())
    }

    /// Acerta a escala da imagem: entre os dois pontos postos há `cm`. Depois, volta a escolher.
    ///
    /// # Errors
    ///
    /// Sem imagem ou sem os dois pontos, e as de [`Guide::scaled`]. Os pontos ficam, para tentar outra distância.
    pub fn scale_guide(&mut self, cm: i32) -> Done {
        let g = self.editor.drawing().guide.ok_or(Refusal::Missing)?;
        let &[a, b] = self.span.as_slice() else {
            return Err(Refusal::GuidePoints);
        };
        self.set_guide(Some(g.scaled(a, b, cm)?))?;
        self.tool = Tool::Choose;
        Ok(())
    }

    /// Muda o tamanho do mapa.
    ///
    /// # Errors
    ///
    /// As de [`edit::resize`].
    pub fn resize(&mut self, width: i32, height: i32) -> Done {
        self.change(|d, chosen| edit::resize(d, width, height).map(|()| chosen.clone()))
    }

    /// O quadro de agora, com o gesto pela metade.
    pub fn shown(&self) -> Shown {
        let mut out = Shown {
            drawing: self.editor.drawing().clone(),
            chosen: self.chosen.clone(),
            line: self.line.clone(),
            frame: None,
            mark: None,
            size: None,
            refused: None,
        };
        if let Some(group) = &self.group {
            out.drawing = group.clone();
            return out;
        }
        let now = self.at.map(|at| self.view.map(at));
        if self.tool != Tool::Choose && !self.editor.locked() {
            out.mark = self.mark();
        }
        if let (Some(drag), true) = (self.drag, self.moved) {
            let mut next = out.drawing.clone();
            match self.gesture(drag, &mut next) {
                Ok(chosen) => (out.drawing, out.chosen) = (next, chosen),
                Err(why) => out.refused = Some(why),
            }
            match drag {
                Drag::Box => out.frame = now.map(|p| [self.view.map(self.down), p]),
                Drag::New(from) => {
                    out.size = out.mark.map(|m| {
                        let side = |a: i32, b: i32| metres(f64::from((a - b).abs()));
                        format!(
                            "{} × {}",
                            side(m.at.x(), from.x()),
                            side(m.at.y(), from.y())
                        )
                    });
                }
                Drag::Vertex(part @ (Part::Wall(_) | Part::Edge(_)), _) => {
                    let ends = hit::points(&out.drawing, part);
                    if let [a, b] = ends.as_slice() {
                        out.size = Some(metres(apart(*a, *b)));
                    }
                }
                _ => {}
            }
        } else if let (Tool::Door | Tool::Window, Some((wall, cm)), None) =
            (self.tool, self.on_wall(), self.drag)
            && !self.editor.locked()
        {
            // a porta aparece onde o clique a poria
            let kind = self.opening();
            let mut next = out.drawing.clone();
            match edit::opening(&mut next, wall, kind, cm) {
                Ok(_) => out.drawing = next,
                Err(why) => out.refused = Some(why),
            }
        }
        // o objeto também
        if let (Tool::Object(kind), Some(mark), None) = (self.tool, out.mark, self.drag) {
            let mut next = out.drawing.clone();
            match objects::put(&mut next, kind, self.turned, mark.at) {
                Ok(_) => out.drawing = next,
                Err(why) => out.refused = Some(why),
            }
        }
        if self.tool == Tool::ScaleGuide {
            out.line.clone_from(&self.span);
            if let ([_], Some(at)) = (self.span.as_slice(), self.at) {
                out.line.extend(self.free(at));
            }
        }
        if let (Some(last), Some(mark)) = (self.line.last(), out.mark) {
            out.size = Some(metres(apart(*last, mark.at)));
            out.line.push(mark.at);
        }
        out
    }
}

fn kind_of(tool: Tool) -> RegionKind {
    if tool == Tool::Difficult {
        RegionKind::Difficult
    } else {
        RegionKind::Floor
    }
}
