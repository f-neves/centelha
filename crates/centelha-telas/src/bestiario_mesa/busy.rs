//! A trava do "Adicionar à Mesa": enquanto a janela carrega, está aberta ou grava, outro clique não começa outro
//! fluxo. Fica fora do `browser.rs` para ser testada no nativo (I001).

use std::cell::Cell;

thread_local! {
    /// A janela está carregando, aberta ou gravando: outro clique não começa outra.
    static BUSY: Cell<bool> = const { Cell::new(false) };
}

/// Solta a trava quando o fluxo acaba, por qualquer caminho.
pub(super) struct Busy;

impl Busy {
    /// Toma a trava, ou `None` se ela já está presa. O `Busy` só nasce quando a trava foi tomada: com o
    /// `then_some(Self)`, o valor recusado era descartado na hora, e o `Drop` dele soltava a trava do fluxo
    /// que ainda estava aberto (I001).
    pub(super) fn take() -> Option<Self> {
        (!BUSY.replace(true)).then(|| Self)
    }
}

impl Drop for Busy {
    fn drop(&mut self) {
        BUSY.set(false);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_refused_click_keeps_the_lock() {
        let first = Busy::take();
        assert!(first.is_some(), "o primeiro clique toma a trava");
        assert!(Busy::take().is_none(), "o segundo clique é recusado");
        assert!(BUSY.get(), "a recusa não solta a trava do fluxo aberto");
        assert!(
            Busy::take().is_none(),
            "o terceiro clique também é recusado"
        );
        drop(first);
        assert!(!BUSY.get(), "o fim do fluxo solta a trava");
        assert!(Busy::take().is_some(), "e o clique seguinte a toma de novo");
    }
}
