//! O modo livre do Mestre: ligado, arrastar a peça a põe noutro lugar, e a porta abre e fecha pela mão do Mestre, uma
//! mudança atrás da outra, sem gastar Tick. Fica ligado até ele desligar. O lugar ocupado e o muro continuam recusados
//! pelo motor.

use web_sys::PointerEvent;

use super::{Mesa, by_id, ids};
use crate::mesa::free_move;
use crate::pick::Hit;
use centelha_grid::Point;

/// O que o selo por cima do tabuleiro diz com o modo ligado.
const ON: &str = "Modo livre: arraste as peças e clique nas portas. Nada disto gasta Tick.";

impl Mesa {
    /// Liga ou desliga. Ligar solta a ferramenta armada: o clique seguinte é do modo.
    pub(super) fn toggle_free(&mut self) {
        self.free = !self.free;
        self.chaser = None;
        self.stage.drop_piece();
        if self.free {
            self.arm(None);
        } else {
            self.stage.way().clear();
        }
        if let Some(doc) = self.stage.win.document() {
            if let Some(b) = by_id(&doc, ids::FREE_MODE) {
                let _ = b.set_attribute("aria-pressed", if self.free { "true" } else { "false" });
            }
            if let Some(b) = by_id(&doc, ids::FREE_NOTE) {
                b.set_text_content(self.free.then_some(ON));
            }
            if let Some(b) = by_id(&doc, ids::STAGE) {
                let _ = b.toggle_attribute_with_force("data-livre", self.free);
            }
        }
        self.stage.route_dirty = true;
        self.refresh_panels();
        self.stage.request();
    }

    /// O botão do ponteiro desceu: no modo livre, em cima de uma peça, é ela que ele leva, e não a câmera.
    pub(super) fn pointer_down(&mut self, e: &PointerEvent) {
        self.stage.pointer_down(e);
        let takes = self.free && !self.closed && self.stuck.is_none() && self.armed.is_none();
        if !takes || e.button() != 0 || e.shift_key() {
            return;
        }
        if let Some(Hit::Piece(i)) = self.stage.pick_at(e.into(), false)
            && let Some(&id) = self.stage.ids.get(i)
        {
            self.stage.take_piece(e, id);
        }
    }

    /// Soltou a peça que levava, se levava uma. Fora do chão ou do tabuleiro, ela fica onde estava.
    pub(super) fn drop_at(&mut self, e: &PointerEvent) -> bool {
        let Some(id) = self.stage.dropped(e) else {
            return false;
        };
        if let Some(at) = self.stage.floor_at(e.into()) {
            self.put_free(id, at);
        }
        self.stage.route_dirty = true;
        self.stage.request();
        true
    }

    /// Põe a peça `id` em `at`, sem caminho e sem Tick.
    pub(super) fn put_free(&mut self, id: u32, at: Point) {
        if let Some(i) = free_move(&self.table, id, at) {
            self.send(i, None);
        }
    }

    /// A peça que o modo livre poria sob o ponteiro: a que ele leva, ou a escolhida.
    pub(super) fn free_piece(&self) -> Option<u32> {
        let free = self.free && self.armed.is_none();
        let id = self.stage.carried().or_else(|| self.stage.selected_id());
        id.filter(|_| free)
    }

    /// A prévia dela em `at`: a base no chão e o que o motor diria.
    pub(super) fn free_trial(&mut self, id: u32, at: Point) -> Option<(String, bool)> {
        let radius = self.table.piece(id)?.radius;
        let i = free_move(&self.table, id, at)?;
        let said = self.table.preview_text(&self.table.preview(&i));
        self.stage.base = crate::mesa::snap(at).map(|to| (to, radius, said.1));
        Some(said)
    }
}
