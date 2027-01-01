//! O menu do tabuleiro na tela do Mestre: o botão da direita, o toque longo e a tecla de menu o abrem, e as linhas são as do
//! `Table::menu`.

use centelha_grid::board::Intent;

use super::{Armed, Mesa};
use crate::board;
use crate::menu::{Does, Menu, Under, who_line};
use crate::pick::Hit;
use crate::way;
use crate::web::menu::{Act, MenuBox, Picked, STALE};

impl Mesa {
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

    /// Abre o menu do que está no ponto `at` da janela. Diz se há um: com uma ferramenta armada, ou sem o que fazer ali, não.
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
        if self.closed || self.stuck.is_some() || self.armed.is_some() {
            return false;
        }
        let chosen = self.stage.scene.selected.zip(self.stage.selected_id());
        let ways = match hit {
            Hit::Floor { x_cm, z_cm, .. } => board::point((x_cm, z_cm)).map(|to| {
                let (stop, pass) = self.stage.both_ways(to);
                (to, stop, pass)
            }),
            _ => None,
        };
        let under = match (hit, &ways) {
            (Hit::Piece(i), _) => self.stage.ids.get(i).map(|&id| Under::Piece(id)),
            (Hit::Wall(w), _) => Some(Under::Wall(w)),
            (Hit::Thing(i), _) => self.stage.scene.things.get(i).map(|t| Under::Thing(t.id)),
            (Hit::Floor { .. }, ways) => ways.as_ref().map(|(at, stop, pass)| Under::Floor {
                at: *at,
                stop: stop.as_ref(),
                pass: pass.as_ref(),
            }),
        };
        let ground = (&self.stage.board, &self.stage.scene);
        let menu = under.and_then(|u| self.table.menu(ground, chosen, u));
        let menu = if self.free {
            menu.and_then(Menu::at_once)
        } else {
            menu
        };
        let Some(menu) = menu else {
            return false;
        };
        let who = chosen.map_or_else(String::new, |(i, id)| {
            let name = (hit != Hit::Piece(i)).then(|| self.table.label(id));
            let phase = self.table.board().clock().phase(id);
            who_line(name.as_deref(), phase, self.table.posture(id))
        });
        let Some(shown) = &mut self.menu else {
            return false;
        };
        shown.show(&menu, &who, at, by_key);
        true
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
                self.say(STALE.to_owned());
                self.stage.point_nowhere();
                return self.refresh_panels();
            }
            Some(Picked::Does(does)) => does,
        };
        self.stage.point_nowhere();
        match does {
            Does::Ask(intent) if !way::fits(&intent) => {
                self.say(way::TOO_LONG.to_owned());
                self.refresh_panels();
            }
            Does::Ask(intent) => self.send_from_menu(intent),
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
                let me = self.stage.scene.selected.zip(self.stage.selected_id());
                let who = me.map_or_else(String::new, |(_, id)| self.table.label(id));
                let spot = self.menu.as_ref().map_or((0.0, 0.0), |m| m.spot);
                if let Some(f) = &mut self.form {
                    f.show(form, &who, spot);
                }
            }
            Does::Stay => {}
            Does::See(id) => self.see_card(id),
            Does::Attack { piece, with } => self.attack_with(piece, with),
            Does::Carry(carry) => {
                self.arm(Some(Armed::Object(carry)));
                self.say(carry.ask().to_owned());
                self.refresh_panels();
            }
            Does::Choose(id) => self.select(self.stage.index_of(id)),
            // esta linha é só de quem joga
            #[cfg(feature = "jogador")]
            Does::Other { .. } => {}
            Does::WayPoint(at) => {
                if let Err(why) = self.stage.add_way_point(at) {
                    self.say(why.to_owned());
                }
                self.refresh_panels();
            }
        }
        self.stage.request();
    }

    /// A caixa de números: manda o que ela pede, ou volta. O que a mesa recusaria se diz nela.
    pub(super) fn form_act(&mut self, sends: bool) {
        let busy = self.held();
        let Some(f) = &mut self.form else { return };
        if sends {
            // antes de fechar: a caixa fechada perderia o que se escreveu
            if let Some(why) = busy {
                return f.say(why);
            }
            if f.renewed(self.table.board(), self.table.map()) {
                return;
            }
            let Some(intent) = f.intent() else { return };
            let (why, fits) = self.table.tell(&intent, None);
            if !fits {
                return f.say(&why);
            }
            f.close();
            self.send(intent, None);
        } else {
            f.close();
        }
        self.stage.request();
    }

    /// O gesto da peça escolhida leva o caminho que estava começado; o do Mestre e o de outra peça o deixam.
    fn send_from_menu(&mut self, intent: Intent) {
        let me = self.stage.scene.selected.zip(self.stage.selected_id());
        let by = match &intent {
            Intent::Move { piece, .. } | Intent::Order { piece, .. } => Some(*piece),
            Intent::Door { piece, .. } => *piece,
            _ => None,
        };
        match me.filter(|&(_, id)| by == Some(id)) {
            Some((i, _)) => self.send_walk(i, intent),
            None => {
                self.send(intent, None);
            }
        }
    }
}
