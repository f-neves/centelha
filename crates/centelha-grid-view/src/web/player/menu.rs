//! O menu do tabuleiro na tela de quem joga: o botão da direita, o toque longo, a tecla de menu e, na luta, o clique na peça de
//! outro o abrem. As linhas são as do `Seat::menu`, que só sabe o que o grupo vê.

use super::Player;
use crate::board;
use crate::menu::{Does, Menu, Under, who_line};
use crate::pick::Hit;
use crate::scene::ThingLook;
use crate::way;
use crate::web::menu::{Act, MenuBox, Picked, STALE};

impl Player {
    pub(super) fn menu_open(&self) -> bool {
        self.menu.as_ref().is_some_and(MenuBox::is_open)
    }

    /// Fecha o menu. Diz se ele estava aberto.
    pub(super) fn close_menu(&mut self) -> bool {
        let was = self.menu.as_mut().is_some_and(MenuBox::close);
        if was {
            self.stage.point_nowhere();
        }
        was
    }

    /// O dedo `id` ficou parado em `at`: o menu abre, e o levantar dele já não é clique.
    pub(super) fn long_press(&mut self, id: i32, at: (f64, f64)) {
        if self.stage.held_still(id) && self.menu_at(at) {
            self.stage.drop_drag();
        }
    }

    /// Abre o menu do que está no ponto `at` da janela. Diz se há um: com virar armado, ou sem o que fazer ali, não.
    pub(super) fn menu_at(&mut self, at: (f64, f64)) -> bool {
        let on = self.stage.inside(at);
        let Some(hit) = self.stage.pick_at(on, false) else {
            return false;
        };
        let open = self.open_menu(hit, at, false);
        if open {
            self.stage.point_at(on, Some(hit));
        }
        open
    }

    /// O menu do que o teclado aponta.
    pub(super) fn menu_by_key(&mut self) {
        if let Some((hit, at)) = self.stage.aimed() {
            self.open_menu(hit, at, true);
        }
    }

    /// `by_key`: quem abriu foi o teclado.
    fn open_menu(&mut self, hit: Hit, at: (f64, f64), by_key: bool) -> bool {
        if self.closed || self.turning {
            return false;
        }
        let chosen = self.stage.scene.selected.zip(self.mine());
        let ways = match hit {
            Hit::Floor { x_cm, z_cm, .. } => board::point((x_cm, z_cm)).map(|to| {
                let (stop, pass) = self.stage.both_ways(to);
                (to, stop, pass)
            }),
            _ => None,
        };
        // no lugar do lembrado, a peça pode tentar ir: o clique dali abre este menu, e não anda
        let memory = match hit {
            Hit::Thing(i) => self.stage.scene.things.get(i),
            _ => None,
        };
        let memory = memory.filter(|t| t.look == ThingLook::Remembered);
        let memory = memory.map(|t| t.id).zip(self.point_of(hit));
        let memory = memory.map(|(id, at)| {
            let to = board::point(at);
            (id, to.and_then(|to| self.stage.both_ways(to).0))
        });
        let under = match (hit, &ways) {
            (Hit::Piece(i), _) => self.stage.ids.get(i).map(|&id| Under::Piece(id)),
            (Hit::Wall(w), _) => Some(Under::Wall(w)),
            (Hit::Thing(_), _) if memory.is_some() => {
                memory.as_ref().map(|(id, stop)| Under::Remembered {
                    id: *id,
                    stop: stop.as_ref(),
                })
            }
            (Hit::Thing(i), _) => self.stage.scene.things.get(i).map(|t| Under::Thing(t.id)),
            (Hit::Floor { .. }, ways) => ways.as_ref().map(|(at, stop, pass)| Under::Floor {
                at: *at,
                stop: stop.as_ref(),
                pass: pass.as_ref(),
            }),
        };
        let ground = (&self.stage.board, &self.stage.scene);
        let mut menu = under.and_then(|u| self.seat.menu(ground, chosen, u));
        if let Some((i, me)) = chosen {
            // na própria peça só há a linha de "Outra coisa…"
            if hit == Hit::Piece(i) {
                menu = menu.or_else(|| {
                    Some(Menu {
                        title: self.seat.label(me),
                        lines: Vec::new(),
                    })
                });
            }
            if let (Some(menu), Some(point)) = (&mut menu, self.point_of(hit)) {
                menu.lines
                    .push(self.asks.desk.line(me, point, self.seat.is_faint(me)));
            }
        }
        let Some(menu) = menu.filter(|m| !m.lines.is_empty()) else {
            return false;
        };
        let who = chosen.map_or_else(String::new, |(i, id)| {
            let name = (hit != Hit::Piece(i)).then(|| self.seat.label(id));
            let phase = self.seat.board().clock().phase(id);
            who_line(name.as_deref(), phase, self.seat.posture(id))
        });
        let Some(shown) = &mut self.menu else {
            return false;
        };
        shown.show(&menu, &who, at, by_key);
        true
    }

    /// O ponto do chão de `hit`, em centímetros: o da peça, ou o meio da porta.
    fn point_of(&self, hit: Hit) -> Option<(i32, i32)> {
        match hit {
            Hit::Piece(i) => self.stage.scene.pieces.get(i).map(|p| p.cm),
            Hit::Floor { x_cm, z_cm, .. } => Some((x_cm, z_cm)),
            Hit::Thing(i) => {
                let (x, z) = self.stage.scene.things.get(i)?.middle();
                Some(((x * 100.0) as i32, (z * 100.0) as i32))
            }
            Hit::Wall(w) => {
                let w = self.stage.scene.drawn_wall(w)?;
                let mid = |a: f32, b: f32| ((a + b) * 50.0) as i32;
                Some((mid(w.a.0, w.b.0), mid(w.a.1, w.b.1)))
            }
        }
    }

    pub(super) fn menu_act(&mut self, act: Act) {
        let picked = match act {
            Act::Close => {
                self.close_menu();
                return;
            }
            Act::Pick(row, ms) => {
                self.stage.acts(ms);
                self.menu.as_mut().and_then(|m| m.pick(row))
            }
        };
        let does = match picked {
            None => return,
            Some(Picked::Stale) => {
                self.say(Some(STALE));
                self.stage.point_nowhere();
                return;
            }
            Some(Picked::Does(does)) => does,
        };
        self.stage.point_nowhere();
        match does {
            Does::Ask(intent) if !way::fits(&intent) => self.say(Some(way::TOO_LONG)),
            Does::Ask(intent) => {
                if !self.busy() {
                    self.stage.way().clear();
                    self.send(Some(intent));
                }
            }
            Does::Sure(intent, warning) => {
                let (menu, what) = crate::window::sure(intent, warning);
                if let Some(m) = &mut self.menu {
                    m.ask(&menu, what, true);
                }
            }
            Does::Menu(menu) => {
                if let Some(m) = &mut self.menu {
                    m.ask(&menu, "", false);
                }
            }
            Does::Form(form) => {
                let who = self.mine().map(|id| self.seat.label(id));
                let spot = self.menu.as_ref().map_or((0.0, 0.0), |m| m.spot);
                if let Some(f) = &mut self.form {
                    f.show(form, &who.unwrap_or_default(), spot);
                }
            }
            Does::Stay => {}
            // estas linhas são só do Mestre
            #[cfg(feature = "mestre")]
            Does::Carry(_) | Does::See(_) | Does::Attack { .. } => {}
            Does::Choose(id) => {
                self.stage.scene.selected = self.stage.index_of(id);
                self.tell_how();
                self.changed();
            }
            Does::Other { piece, at } => {
                let spot = self.menu.as_ref().map_or((0.0, 0.0), |m| m.spot);
                self.open_paper(piece, at, spot);
            }
            Does::WayPoint(at) => {
                let said = self.stage.add_way_point(at);
                self.say(said.err());
                self.changed();
            }
        }
    }

    /// A caixa de números: manda o que ela pede, ou volta. O que a mesa recusaria, pelo que o grupo vê, se diz nela.
    pub(super) fn form_act(&mut self, sends: bool) {
        if sends && self.busy() {
            return;
        }
        let Some(f) = &mut self.form else { return };
        if !sends {
            return f.close();
        }
        let Some(intent) = f.intent() else { return };
        let (why, fits) = self.seat.tell(&intent, None);
        if !fits {
            return f.say(&why);
        }
        f.close();
        self.stage.way().clear();
        self.send(Some(intent));
    }
}
