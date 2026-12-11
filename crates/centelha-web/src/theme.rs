//! O seletor de tema, a primeira ilha do site.
//!
//! O tema vale antes de a ilha existir: um script curto no `<head>` lê a chave
//! `tema` do `localStorage` e põe o valor em `<html data-theme>` antes da
//! primeira pintura (como no site atual). A ilha só troca e grava.

use leptos::prelude::*;

/// Um tema do site. O valor gravado (no `localStorage` e no `data-theme`)
/// continua o português do site atual.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Theme {
    Classic,
    Dark,
    Readable,
}

impl Theme {
    /// Os três temas, na ordem em que aparecem no seletor.
    pub const ALL: [Theme; 3] = [Theme::Classic, Theme::Dark, Theme::Readable];

    /// O tema de quem nunca escolheu.
    pub const DEFAULT: Theme = Theme::Dark;

    /// O valor gravado.
    pub fn key(self) -> &'static str {
        match self {
            Theme::Classic => "classico",
            Theme::Dark => "escuro",
            Theme::Readable => "legivel",
        }
    }

    /// O nome no botão.
    pub fn label(self) -> &'static str {
        match self {
            Theme::Classic => "Clássico",
            Theme::Dark => "Escuro",
            Theme::Readable => "Legível",
        }
    }

    /// O tema de um valor gravado; `None` para um valor que não é tema.
    pub fn from_key(key: &str) -> Option<Theme> {
        Theme::ALL.into_iter().find(|t| t.key() == key)
    }
}

/// Três botões, um por tema. O gerador desenha o padrão marcado; no
/// navegador a ilha lê o tema que o script do `<head>` já aplicou.
#[island]
pub fn ThemeSwitcher() -> impl IntoView {
    let current = RwSignal::new(Theme::DEFAULT);

    // Efeitos só rodam no navegador, depois da hidratação.
    Effect::new(move |_| {
        browser::watch_theme(move |theme| current.set(theme));
        browser::mark_hydrated();
    });

    let buttons = Theme::ALL
        .into_iter()
        .map(|theme| {
            view! {
                <button
                    type="button"
                    class="btn"
                    data-theme-key=theme.key()
                    aria-pressed=move || (current.get() == theme).to_string()
                    on:click=move |_| browser::apply_theme(theme)
                >
                    {theme.label()}
                </button>
            }
        })
        .collect_view();

    view! {
        <div class="theme-switcher" role="group" aria-label="Tema">
            {buttons}
        </div>
    }
}

/// O que a ilha faz no documento. Fora do navegador não faz nada.
#[cfg(feature = "hydrate")]
mod browser {
    use super::Theme;
    use wasm_bindgen::JsCast;
    use web_sys::HtmlElement;

    fn root() -> Option<HtmlElement> {
        web_sys::window()?
            .document()?
            .document_element()?
            .dyn_into::<HtmlElement>()
            .ok()
    }

    /// A marcação acompanha o tema inicial e cada troca no documento.
    pub(super) fn watch_theme(set: impl Fn(Theme) + 'static) {
        let Some(html) = root() else { return };
        let target = html.clone();
        let sync = move || {
            if let Some(theme) = target
                .dataset()
                .get("theme")
                .and_then(|k| Theme::from_key(&k))
            {
                set(theme);
            }
        };
        sync();
        let callback = wasm_bindgen::closure::Closure::<dyn FnMut()>::new(sync);
        if let Ok(observer) = web_sys::MutationObserver::new(callback.as_ref().unchecked_ref()) {
            let init = web_sys::MutationObserverInit::new();
            init.set_attribute_filter(&js_sys::Array::of1(&"data-theme".into()));
            if observer.observe_with_options(&html, &init).is_ok() {
                callback.forget();
            }
        }
    }

    /// Aplica o tema e grava a escolha (sem `localStorage`, só aplica).
    ///
    /// O tema vai também para as preferências (`centelha:config`, tarefa 123): sem isso, a próxima visita a
    /// `configuracoes/` repintaria o tema que estava lá. A marca `rs:config-tema` diz que o tema foi mexido aqui:
    /// a página das preferências o leva para a conta na próxima gravação, e a leitura da conta das outras páginas
    /// não o desfaz. O site atual não tem os botões de tema fora de `configuracoes/`.
    pub(super) fn apply_theme(theme: Theme) {
        if let Some(root) = root() {
            let _ = root.dataset().set("theme", theme.key());
        }
        if let Some(storage) = web_sys::window().and_then(|w| w.local_storage().ok().flatten()) {
            let _ = storage.set_item("tema", theme.key());
            let cfg = storage
                .get_item("centelha:config")
                .ok()
                .flatten()
                .and_then(|t| js_sys::JSON::parse(&t).ok())
                .filter(|v| v.is_object() && !js_sys::Array::is_array(v))
                .unwrap_or_else(|| js_sys::Object::new().into());
            let _ = js_sys::Reflect::set(&cfg, &"tema".into(), &theme.key().into());
            if let Some(text) = js_sys::JSON::stringify(&cfg)
                .ok()
                .and_then(|t| t.as_string())
            {
                let _ = storage.set_item("centelha:config", &text);
            }
            let _ = storage.set_item("rs:config-tema", "1");
        }
    }

    /// Marca no documento que as ilhas hidrataram: `<html data-islands>` e a
    /// marca de desempenho `island-hydrated` (as provas e a medida de abertura
    /// leem as duas).
    pub(super) fn mark_hydrated() {
        if let Some(root) = root() {
            let _ = root.dataset().set("islands", "hydrated");
        }
        if let Some(performance) = web_sys::window().and_then(|w| w.performance()) {
            let _ = performance.mark("island-hydrated");
        }
    }
}

#[cfg(not(feature = "hydrate"))]
mod browser {
    use super::Theme;

    pub(super) fn watch_theme(_set: impl Fn(Theme) + 'static) {}

    pub(super) fn apply_theme(_theme: Theme) {}

    pub(super) fn mark_hydrated() {}
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_round_trip() {
        for theme in Theme::ALL {
            assert_eq!(Theme::from_key(theme.key()), Some(theme));
        }
        assert_eq!(Theme::from_key("sepia"), None);
        assert_eq!(Theme::DEFAULT.key(), "escuro");
    }
}
