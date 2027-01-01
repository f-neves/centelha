//! O desenho aberto: desfazer, refazer, o que falta salvar e a tranca.

use crate::drawing::Drawing;
use crate::edit::Refusal;
use crate::file::{self, Opened};

/// Quantos passos se desfazem.
pub const STEPS: usize = 100;

/// Um desenho aberto no editor.
#[derive(Debug, Clone)]
pub struct Editor {
    now: Drawing,
    saved: Drawing,
    past: Vec<Drawing>,
    future: Vec<Drawing>,
    locked: bool,
}

impl Editor {
    /// Abre um desenho lido. O trancado só se vê.
    pub fn open(opened: Opened) -> Self {
        Self {
            saved: opened.drawing.clone(),
            now: opened.drawing,
            past: Vec::new(),
            future: Vec::new(),
            locked: opened.locked,
        }
    }

    /// O desenho de agora.
    pub fn drawing(&self) -> &Drawing {
        &self.now
    }

    /// Abriu só para ver.
    pub fn locked(&self) -> bool {
        self.locked
    }

    /// Uma ferramenta: faz inteira, e vira um passo, ou não muda nada. A que dá o mesmo desenho não é passo.
    ///
    /// # Errors
    ///
    /// [`Refusal::Locked`], ou a recusa da ferramenta.
    pub fn edit<T>(
        &mut self,
        tool: impl FnOnce(&mut Drawing) -> Result<T, Refusal>,
    ) -> Result<T, Refusal> {
        if self.locked {
            return Err(Refusal::Locked);
        }
        let mut next = self.now.clone();
        let out = tool(&mut next)?;
        if next != self.now {
            self.past.push(std::mem::replace(&mut self.now, next));
            if self.past.len() > STEPS {
                self.past.remove(0);
            }
            self.future.clear();
        }
        Ok(out)
    }

    /// Desfaz um passo; diz se havia.
    pub fn undo(&mut self) -> bool {
        let Some(was) = self.past.pop() else {
            return false;
        };
        self.future.push(std::mem::replace(&mut self.now, was));
        true
    }

    /// Refaz um passo; diz se havia.
    pub fn redo(&mut self) -> bool {
        let Some(next) = self.future.pop() else {
            return false;
        };
        self.past.push(std::mem::replace(&mut self.now, next));
        true
    }

    /// Se há o que desfazer e o que refazer.
    pub fn steps(&self) -> (bool, bool) {
        (!self.past.is_empty(), !self.future.is_empty())
    }

    /// Se há mudança sem salvar. Desfazer até o que se salvou volta a dizer que não.
    pub fn dirty(&self) -> bool {
        self.now != self.saved
    }

    /// O texto para o banco. O desenho trancado não tem: gravá-lo perderia o que este editor não conhece.
    ///
    /// # Errors
    ///
    /// [`Refusal::Locked`].
    pub fn text(&self) -> Result<String, Refusal> {
        if self.locked {
            return Err(Refusal::Locked);
        }
        Ok(file::write(&self.now, None))
    }

    /// O banco guardou `text`, que saiu de [`Editor::text`]. O que mudou enquanto ele gravava segue por salvar.
    pub fn stored(&mut self, text: &str) {
        if let Ok(o) = file::read(text)
            && !o.locked
        {
            self.saved = o.drawing;
        }
    }
}
