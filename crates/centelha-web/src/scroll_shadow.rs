//! A sombra de rolagem dos contêineres que rolam na horizontal (tabelas largas, a árvore), tarefa 112.
//!
//! Port do script de `src/layouts/Base.astro` do site atual (linhas 335-348): cada `.table-wrap`, `.tab-wrap`,
//! `.tabela-wrap` e `.arv-wrap` ganha `.tem-rolagem` quando o conteúdo passa da largura em mais de 2 px, e as
//! variáveis `--sx` (o `scrollLeft`, porque um `::after` absoluto dentro do contêiner rolaria junto), `--s-esq` e
//! `--s-dir` (há conteúdo à esquerda ou à direita). Atualiza na rolagem (ouvinte passivo) e quando o tamanho muda
//! (`ResizeObserver`). O CSS da sombra é o de `global.css` (linhas 415-428), em `site.css`.
//!
//! Vale para os contêineres que já estão na página quando o pacote liga, como no site atual (que roda uma vez, no
//! carregamento): os que as telas da mesa escrevem depois ficam sem a sombra lá e aqui.

/// Os contêineres que rolam na horizontal.
pub const SELECTOR: &str = ".table-wrap, .tab-wrap, .tabela-wrap, .arv-wrap";

/// A marca de quem rola.
pub const CLASS: &str = "tem-rolagem";

/// Rola quando o que passa da largura é mais de 2 px (`max > 2` no site atual).
#[must_use]
pub fn scrolls(scroll_width: i32, client_width: i32) -> bool {
    scroll_width - client_width > 2
}

/// As três variáveis do contêiner: `--sx`, `--s-esq` e `--s-dir`.
#[must_use]
pub fn vars(scroll_left: i32, scroll_width: i32, client_width: i32) -> [(&'static str, String); 3] {
    let max = scroll_width - client_width;
    let flag = |on: bool| if on { "1" } else { "0" }.to_owned();
    [
        ("--sx", format!("{scroll_left}px")),
        ("--s-esq", flag(scroll_left > 2)),
        ("--s-dir", flag(scroll_left < max - 2)),
    ]
}

/// Liga a sombra em todos os contêineres da página. Fora do navegador não faz nada.
#[cfg(feature = "hydrate")]
pub fn start() {
    use wasm_bindgen::JsCast;
    use wasm_bindgen::closure::Closure;
    use web_sys::{AddEventListenerOptions, HtmlElement, ResizeObserver};

    let Some(doc) = web_sys::window().and_then(|w| w.document()) else {
        return;
    };
    let Ok(list) = doc.query_selector_all(SELECTOR) else {
        return;
    };
    for i in 0..list.length() {
        let Some(el) = list.item(i).and_then(|n| n.dyn_into::<HtmlElement>().ok()) else {
            continue;
        };
        let update = {
            let el = el.clone();
            move || {
                let (sw, cw) = (el.scroll_width(), el.client_width());
                let _ = el.class_list().toggle_with_force(CLASS, scrolls(sw, cw));
                let style = el.style();
                for (name, value) in vars(el.scroll_left(), sw, cw) {
                    let _ = style.set_property(name, &value);
                }
            }
        };
        update();
        let on_scroll = Closure::<dyn Fn()>::new(update.clone());
        let options = AddEventListenerOptions::new();
        options.set_passive(true);
        let _ = el.add_event_listener_with_callback_and_add_event_listener_options(
            "scroll",
            on_scroll.as_ref().unchecked_ref(),
            &options,
        );
        on_scroll.forget();
        let on_resize = Closure::<dyn Fn()>::new(update);
        if let Ok(observer) = ResizeObserver::new(on_resize.as_ref().unchecked_ref()) {
            observer.observe(&el);
        }
        on_resize.forget();
    }
}

#[cfg(test)]
mod tests {
    use super::{scrolls, vars};

    #[test]
    fn only_more_than_two_pixels_counts_as_scrolling() {
        assert!(!scrolls(343, 343));
        assert!(!scrolls(345, 343));
        assert!(scrolls(346, 343));
    }

    #[test]
    fn the_shadow_follows_the_scroll() {
        let get = |l, sw, cw| vars(l, sw, cw).map(|(_, v)| v);
        assert_eq!(get(0, 985, 341), ["0px", "0", "1"]);
        assert_eq!(get(300, 985, 341), ["300px", "1", "1"]);
        assert_eq!(get(644, 985, 341), ["644px", "1", "0"]);
        assert_eq!(get(0, 341, 341), ["0px", "0", "0"]);
    }
}
