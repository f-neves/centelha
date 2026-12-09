//! A tela do editor do bestiário, na página própria `bestiario/editor/` (tarefa 059).
//!
//! No site atual o editor é uma janela sobre a lista (`src/components/BestiaEditor.astro`, fonte
//! fixada em 0f0c6e3e), aberta pelos botões "Editar" e "✚ Nova criatura", que só o administrador
//! vê. Aqui é uma página, e nenhum link leva a ela ainda (os botões e a conferência do
//! administrador são da fase 3). O gerador desenha a casca (`site::editor_page`) e os nove blocos
//! de dados; esta ilha a liga:
//! - `?id=<id>` abre a criatura: o rascunho guardado neste navegador
//!   (`centelha:bestiario:edicoes-v3`, o mesmo formato do site atual), ou, sem ele, o campo
//!   `edicao` de `dados/criatura/<id>.json`, com `revisao: []`. Sem `id`, a criatura nova;
//! - a cada mudança na fonte, `validate(fonte, true)` e depois `preview` ([`recalc`]); os
//!   problemas saem em lista, cada um com o caminho e a mensagem;
//! - "Formatar", "Salvar rascunho neste navegador", "Apagar rascunho", "Copiar JSON",
//!   "Importar JSON" e o "JSON para exportar", com os textos do site atual.
//!
//! Diferenças de propósito (regra 9):
//! - o recálculo não trava a digitação: se o último levou mais que um quadro
//!   ([`SLOW_RECALC_MS`]), o próximo espera uma pausa na digitação ([`TYPING_PAUSE_MS`]); se não,
//!   vai no quadro seguinte. A duração do último fica em `data-recalculo-ms` na raiz, para a P2;
//! - o erro de JSON diz linha e coluna, e "Ir para o erro" põe o cursor do campo nesse ponto
//!   ([`json_error_at`]);
//! - sair com a fonte diferente da guardada avisa (`beforeunload`); no site atual, "Fechar" e o
//!   `Esc` jogavam fora sem aviso. O texto importado não conta como guardado ([`Fill`]);
//! - "Apagar rascunho" pede confirmação e depois volta à fonte publicada; no site atual apagava na
//!   hora e deixava o texto velho no campo;
//! - o estado do último gesto (salvar, apagar, copiar, importar) vai para a linha `role="status"`,
//!   anunciada; o estado da fonte, que muda a cada tecla, fica numa linha que não é anunciada;
//! - a mensagem de erro sai sem o `Error: ` que o `String(e)` do site atual punha na frente.

use leptos::prelude::*;
use leptos::serde_json::{self, Value};

use crate::bestiary_editor::Editor;

/// O elemento raiz da tela, com o caminho base em `data-base`.
pub const ROOT_ID: &str = "ed";

/// Os `id` dos blocos de dados, na ordem de `Editor::load` (os mesmos do
/// `site::editor_data::EDITOR_DATA_IDS`; um teste confere).
pub const DATA_IDS: [&str; 9] = [
    "editor-regras",
    "editor-armas",
    "editor-armaduras",
    "editor-escudos",
    "editor-habilidades",
    "editor-tecnicas",
    "editor-artes",
    "editor-efeitos",
    "editor-elementos",
];

/// Os textos da tela, como os do site atual.
pub const VALID_TEXT: &str = "Fonte válida.";
pub const SAVED_TEXT: &str = "Rascunho salvo neste navegador.";
pub const REMOVED_TEXT: &str = "Rascunho removido.";
pub const COPIED_TEXT: &str = "JSON copiado.";
pub const OPEN_FAILED_TEXT: &str = "Não foi possível abrir a fonte.";
pub const NOT_EDITABLE_TEXT: &str = "Esta criatura não tem fonte editável.";

/// O recálculo mais longo que ainda cabe num quadro de 60 Hz.
pub const SLOW_RECALC_MS: f64 = 16.0;
/// A pausa na digitação que o recálculo lento espera.
pub const TYPING_PAUSE_MS: i32 = 150;

/// "Rascunho incompleto: faltam ...", como o site atual.
pub fn incomplete_text(gaps: &[&str]) -> String {
    format!(
        "Rascunho incompleto: faltam {}. Preencha para salvar ou exportar.",
        gaps.join(", ")
    )
}

/// O título da tela: "Editar <nome>", ou "Editar criatura" sem nome.
pub fn title_text(name: Option<&str>) -> String {
    match name.map(str::trim) {
        Some(n) if !n.is_empty() => format!("Editar {n}"),
        _ => "Editar criatura".to_string(),
    }
}

/// O `id` do endereço vale se tem só os caracteres de um id de criatura (letras minúsculas sem
/// acento, algarismos e hífen), até 80. Só um id assim vira endereço de arquivo.
pub fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 80
        && id
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

/// Onde o JSON da fonte quebra: a linha e a coluna (em caracteres, como a frase do erro) e a
/// posição no campo, em unidades UTF-16 (a do `setSelectionRange`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ErrorAt {
    pub line: usize,
    pub column: usize,
    pub offset: u32,
}

/// O lugar do erro de JSON da fonte, ou `None` se o JSON se lê (o problema, então, é do contrato).
pub fn json_error_at(text: &str) -> Option<ErrorAt> {
    let e = serde_json::from_str::<Value>(text).err()?;
    let line = e.line().max(1);
    let line_text = text.split('\n').nth(line - 1).unwrap_or("");
    // a coluna do `serde_json` conta bytes, a partir de 1, e aponta o caractere do erro
    let mut byte = e.column().saturating_sub(1).min(line_text.len());
    while !line_text.is_char_boundary(byte) {
        byte -= 1;
    }
    let prefix = &line_text[..byte];
    let before: usize = text
        .split('\n')
        .take(line - 1)
        .map(|l| l.encode_utf16().count() + 1)
        .sum();
    Some(ErrorAt {
        line,
        column: prefix.chars().count() + 1,
        offset: u32::try_from(before + prefix.encode_utf16().count()).unwrap_or(u32::MAX),
    })
}

/// O que a tela mostra para uma fonte.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Outcome {
    /// Os valores calculados (`preview`), em JSON; vazio com problema.
    pub preview: String,
    /// O "JSON para exportar"; vazio no rascunho incompleto e com problema.
    pub export: String,
    /// A linha do estado da fonte: válida, ou incompleta; vazia com problema.
    pub line: String,
    /// Os problemas, cada um "caminho: mensagem".
    pub problems: Vec<String>,
    /// O lugar do erro, quando o JSON não se lê.
    pub error_at: Option<ErrorAt>,
}

/// O recálculo do site atual (`recalcular`), na ordem do contrato da 077a: `validate(fonte,
/// true)`, `preview` da fonte conferida, e o JSON para exportar só sem textos faltando.
pub fn recalc(editor: &Editor, source: &str) -> Outcome {
    let fail = |problems: Vec<String>| Outcome {
        problems,
        error_at: json_error_at(source),
        ..Outcome::default()
    };
    let valid = match editor.validate(source, true) {
        Ok(v) => v,
        Err(p) => return fail(p.iter().map(ToString::to_string).collect()),
    };
    let preview = match editor.preview(&valid) {
        Ok(p) => p,
        Err(e) => return fail(vec![e]),
    };
    let gaps = Editor::gaps(&valid).unwrap_or_default();
    if !gaps.is_empty() {
        return Outcome {
            preview,
            line: incomplete_text(&gaps),
            ..Outcome::default()
        };
    }
    match editor.export(&valid) {
        Ok(export) => Outcome {
            preview,
            export,
            line: VALID_TEXT.to_string(),
            ..Outcome::default()
        },
        Err(p) => fail(p.iter().map(ToString::to_string).collect()),
    }
}

/// O texto de um campo da fonte (`id`, `nome`), se ela se lê.
pub fn field_of(source: &str, key: &str) -> Option<String> {
    serde_json::from_str::<Value>(source)
        .ok()?
        .get(key)?
        .as_str()
        .map(str::to_string)
}

/// A fonte publicada de uma criatura, do arquivo `dados/criatura/<id>.json`: o campo `edicao`
/// com `revisao: []` (o `{...m.edicao, revisao: []}` do site atual), em JSON. Sem `edicao`,
/// [`NOT_EDITABLE_TEXT`]; arquivo que não se lê, [`OPEN_FAILED_TEXT`].
pub fn published_source(file: &str) -> Result<String, &'static str> {
    let mut m: Value = serde_json::from_str(file).map_err(|_| OPEN_FAILED_TEXT)?;
    let edition = m.get_mut("edicao").map(Value::take);
    let Some(Value::Object(mut ed)) = edition else {
        return Err(NOT_EDITABLE_TEXT);
    };
    ed.insert("revisao".to_string(), Value::Array(Vec::new()));
    serde_json::to_string(&Value::Object(ed)).map_err(|_| OPEN_FAILED_TEXT)
}

/// De onde vem o texto que entra no campo da fonte, para o aviso de sair.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fill {
    /// Aberto do que está guardado: o rascunho deste navegador, a fonte publicada ou a criatura
    /// nova. Passa a ser o texto guardado.
    Stored,
    /// Importado de um arquivo: ainda não foi salvo neste navegador, e o guardado continua o de
    /// antes.
    Imported,
}

/// O texto guardado depois de preencher o campo com `text`.
pub fn saved_after(fill: Fill, text: &str, saved: &str) -> String {
    match fill {
        Fill::Stored => text.to_string(),
        Fill::Imported => saved.to_string(),
    }
}

/// Sair avisa quando a fonte do campo difere do texto guardado.
pub fn leave_warns(source: &str, saved: &str) -> bool {
    source != saved
}

/// A ilha da tela. Não desenha nada: liga a casca que o gerador escreveu.
#[island]
pub fn BestiaryEditorScreen() -> impl IntoView {
    Effect::new(move |_| browser::start());
}

#[cfg(feature = "bestiary-editor")]
mod browser {
    use std::cell::{Cell, RefCell};
    use std::rc::Rc;

    use centelha_engine::bestiary_editor::DRAFTS_STORAGE_KEY;
    use js_sys::{JSON, Object, Reflect};
    use wasm_bindgen::closure::Closure;
    use wasm_bindgen::{JsCast, JsValue};
    use wasm_bindgen_futures::{JsFuture, spawn_local};
    use web_sys::{Document, HtmlElement, HtmlInputElement, HtmlTextAreaElement, Window};

    use super::{
        COPIED_TEXT, DATA_IDS, ErrorAt, Fill, OPEN_FAILED_TEXT, REMOVED_TEXT, ROOT_ID, SAVED_TEXT,
        SLOW_RECALC_MS, TYPING_PAUSE_MS, field_of, leave_warns, published_source, recalc,
        saved_after, title_text, valid_id,
    };
    use crate::bestiary_editor::{Editor, EditorData, Problem};

    fn listen(target: &web_sys::EventTarget, event: &str, f: impl FnMut(web_sys::Event) + 'static) {
        let closure = Closure::<dyn FnMut(web_sys::Event)>::new(f);
        let _ = target.add_event_listener_with_callback(event, closure.as_ref().unchecked_ref());
        closure.forget();
    }

    fn lines(problems: &[Problem]) -> String {
        problems
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>()
            .join("\n")
    }

    /// Os rascunhos guardados (`lerEdicoes`, `salvarEdicao`, `apagarEdicao`), pelo `JSON` do
    /// navegador, para a ordem das chaves e o formato ficarem os do site atual.
    mod drafts {
        use super::{DRAFTS_STORAGE_KEY, JSON, JsCast, JsValue, Object, Reflect, Window};

        fn storage(w: &Window) -> Option<web_sys::Storage> {
            w.local_storage().ok().flatten()
        }

        fn all(w: &Window) -> Object {
            storage(w)
                .and_then(|s| s.get_item(DRAFTS_STORAGE_KEY).ok().flatten())
                .and_then(|t| JSON::parse(&t).ok())
                .filter(JsValue::is_object)
                .map_or_else(Object::new, JsCast::unchecked_into)
        }

        fn store(w: &Window, o: &Object) {
            if let (Some(s), Some(t)) = (
                storage(w),
                JSON::stringify(o).ok().and_then(|t| t.as_string()),
            ) {
                let _ = s.set_item(DRAFTS_STORAGE_KEY, &t);
            }
        }

        /// O rascunho de `id`, em JSON compacto.
        pub(super) fn get(w: &Window, id: &str) -> Option<String> {
            let v = Reflect::get(&all(w), &id.into()).ok()?;
            if v.is_undefined() || v.is_null() {
                return None;
            }
            JSON::stringify(&v).ok()?.as_string()
        }

        pub(super) fn put(w: &Window, id: &str, source: &str) {
            let o = all(w);
            if let Ok(v) = JSON::parse(source) {
                let _ = Reflect::set(&o, &id.into(), &v);
                store(w, &o);
            }
        }

        pub(super) fn remove(w: &Window, id: &str) {
            let o = all(w);
            let _ = Reflect::delete_property(&o, &id.into());
            store(w, &o);
        }
    }

    struct Screen {
        editor: Editor,
        window: Window,
        document: Document,
        root: HtmlElement,
        title: HtmlElement,
        source: HtmlTextAreaElement,
        export: HtmlTextAreaElement,
        preview: HtmlElement,
        line: HtmlElement,
        problems: HtmlElement,
        go: HtmlElement,
        status: HtmlElement,
        base: String,
        /// O `id` do endereço, se é válido.
        page_id: Option<String>,
        /// O `id` da fonte aberta ou salva por último (o `atualId` do site atual).
        current_id: RefCell<String>,
        /// O texto guardado: o aberto, ou o salvo por último. Sair com outro avisa.
        saved: RefCell<String>,
        error_at: Cell<Option<ErrorAt>>,
        frame_pending: Cell<bool>,
        timer: Cell<i32>,
        last_ms: Cell<f64>,
    }

    fn by_id<T: JsCast>(d: &Document, id: &str) -> Option<T> {
        d.get_element_by_id(id)?.dyn_into::<T>().ok()
    }

    /// O `id` da busca do endereço (`?id=...`), já decodificado.
    fn query_id(w: &Window) -> Option<String> {
        let search = w.location().search().ok()?;
        search
            .trim_start_matches('?')
            .split('&')
            .find_map(|kv| kv.strip_prefix("id="))
            .map(|v| {
                js_sys::decode_uri_component(&v.replace('+', " "))
                    .ok()
                    .and_then(|s| s.as_string())
                    .unwrap_or_default()
            })
    }

    pub(super) fn start() {
        let Some(window) = web_sys::window() else {
            return;
        };
        let Some(document) = window.document() else {
            return;
        };
        let (Some(root), Some(title), Some(source), Some(export)) = (
            by_id::<HtmlElement>(&document, ROOT_ID),
            by_id::<HtmlElement>(&document, "ed-titulo"),
            by_id::<HtmlTextAreaElement>(&document, "ed-fonte"),
            by_id::<HtmlTextAreaElement>(&document, "ed-json"),
        ) else {
            return;
        };
        let (Some(preview), Some(line), Some(problems), Some(go), Some(status)) = (
            by_id::<HtmlElement>(&document, "ed-der"),
            by_id::<HtmlElement>(&document, "ed-validacao"),
            by_id::<HtmlElement>(&document, "ed-problemas"),
            by_id::<HtmlElement>(&document, "ed-ir-erro"),
            by_id::<HtmlElement>(&document, "ed-status"),
        ) else {
            return;
        };
        let texts: Vec<String> = DATA_IDS
            .iter()
            .map(|id| {
                document
                    .get_element_by_id(id)
                    .and_then(|e| e.text_content())
                    .unwrap_or_default()
            })
            .collect();
        let t = |i: usize| texts[i].as_str();
        let editor = match Editor::load(&EditorData {
            rules: t(0),
            weapons: t(1),
            armors: t(2),
            shields: t(3),
            skills: t(4),
            techniques: t(5),
            arts: t(6),
            effects: t(7),
            element_vocab: t(8),
        }) {
            Ok(e) => e,
            Err(e) => {
                status.set_text_content(Some(&e));
                return;
            }
        };
        let base = root.get_attribute("data-base").unwrap_or_default();
        let raw_id = query_id(&window);
        let page_id = raw_id.clone().filter(|id| valid_id(id));
        let s = Rc::new(Screen {
            editor,
            window,
            document,
            root,
            title,
            source,
            export,
            preview,
            line,
            problems,
            go,
            status,
            base,
            page_id,
            current_id: RefCell::new(String::new()),
            saved: RefCell::new(String::new()),
            error_at: Cell::new(None),
            frame_pending: Cell::new(false),
            timer: Cell::new(0),
            last_ms: Cell::new(0.0),
        });
        bind(&s);
        match (&raw_id, &s.page_id) {
            (None, _) => s.fill(&Editor::new_creature(), Fill::Stored),
            (Some(_), None) => s.say(OPEN_FAILED_TEXT),
            (Some(_), Some(id)) => {
                if let Some(back) = by_id::<HtmlElement>(&s.document, "ed-voltar") {
                    let _ = back.set_attribute("href", &format!("{}bestiario/#{id}", s.base));
                }
                if let Some(draft) = drafts::get(&s.window, id) {
                    s.open_text(&draft);
                } else {
                    spawn_local(open_published(s.clone(), None));
                }
            }
        }
        let _ = s.root.set_attribute("data-editor-pronto", "");
    }

    /// Abre a fonte publicada da criatura do endereço; `then` vai para a linha de estado depois.
    async fn open_published(s: Rc<Screen>, then: Option<&'static str>) {
        let Some(id) = s.page_id.clone() else {
            return;
        };
        let url = format!("{}dados/criatura/{id}.json", s.base);
        let file = async {
            let resp: web_sys::Response = JsFuture::from(s.window.fetch_with_str(&url))
                .await
                .ok()?
                .dyn_into()
                .ok()?;
            if !resp.ok() {
                return None;
            }
            JsFuture::from(resp.text().ok()?).await.ok()?.as_string()
        }
        .await;
        match file
            .ok_or(OPEN_FAILED_TEXT)
            .and_then(|f| published_source(&f))
        {
            Ok(text) => {
                s.open_text(&text);
                if let Some(t) = then {
                    s.say(t);
                }
            }
            Err(e) => s.say(e),
        }
    }

    impl Screen {
        fn say(&self, text: &str) {
            self.status.set_text_content(Some(text));
        }

        /// Abre uma fonte guardada ou publicada: conferida (`validarFonte`) e com dois espaços de
        /// recuo. A que não passa no contrato abre assim mesmo, com os problemas à vista (no site
        /// atual o campo ficava vazio).
        fn open_text(&self, text: &str) {
            let shown = self.editor.validate(text, false).unwrap_or_else(|_| {
                leptos::serde_json::from_str::<leptos::serde_json::Value>(text)
                    .ok()
                    .and_then(|v| leptos::serde_json::to_string_pretty(&v).ok())
                    .unwrap_or_else(|| text.to_string())
            });
            self.fill(&shown, Fill::Stored);
        }

        /// O `preencher` do site atual. O texto guardado (o do aviso de sair) muda só quando o
        /// texto vem do que está guardado ([`Fill`]).
        fn fill(&self, text: &str, from: Fill) {
            self.source.set_value(text);
            let saved = saved_after(from, text, &self.saved.borrow());
            *self.saved.borrow_mut() = saved;
            *self.current_id.borrow_mut() = field_of(text, "id").unwrap_or_default();
            let title = title_text(field_of(text, "nome").as_deref());
            self.title.set_text_content(Some(&title));
            self.document.set_title(&format!("{title} · Centelha"));
            self.recalc_now();
            crate::cards::focus_steady(&self.source);
        }

        fn recalc_now(&self) {
            let now = || self.window.performance().map_or(0.0, |p| p.now());
            let t0 = now();
            let o = recalc(&self.editor, &self.source.value());
            self.preview.set_text_content(Some(&o.preview));
            self.export.set_value(&o.export);
            self.line.set_text_content(Some(&o.line));
            self.problems.set_inner_html("");
            for p in &o.problems {
                if let Ok(li) = self.document.create_element("li") {
                    li.set_text_content(Some(p));
                    let _ = self.problems.append_child(&li);
                }
            }
            self.problems.set_hidden(o.problems.is_empty());
            self.go.set_hidden(o.error_at.is_none());
            self.error_at.set(o.error_at);
            let ms = now() - t0;
            self.last_ms.set(ms);
            let _ = self
                .root
                .set_attribute("data-recalculo-ms", &format!("{ms:.1}"));
        }

        fn go_to_error(&self) {
            let Some(at) = self.error_at.get() else {
                return;
            };
            crate::cards::focus_steady(&self.source);
            let _ = self.source.set_selection_range(at.offset, at.offset);
            // a linha do erro no meio do campo
            let value = self.source.value();
            let total = value.split('\n').count().max(1);
            let height = f64::from(self.source.scroll_height());
            #[expect(
                clippy::cast_precision_loss,
                reason = "linhas de uma fonte: cabem em f64 com folga"
            )]
            let top = height * (at.line - 1) as f64 / total as f64
                - f64::from(self.source.client_height()) / 2.0;
            #[expect(
                clippy::cast_possible_truncation,
                reason = "rolagem de um campo, em px"
            )]
            self.source.set_scroll_top(top.max(0.0) as i32);
        }
    }

    /// O recálculo depois de uma tecla: no quadro seguinte, ou, se o último passou de um quadro,
    /// depois de uma pausa na digitação.
    fn schedule(s: &Rc<Screen>) {
        if s.last_ms.get() > SLOW_RECALC_MS {
            s.window.clear_timeout_with_handle(s.timer.get());
            let s2 = s.clone();
            let f = Closure::once_into_js(move || s2.recalc_now());
            if let Ok(h) = s
                .window
                .set_timeout_with_callback_and_timeout_and_arguments_0(
                    f.unchecked_ref(),
                    TYPING_PAUSE_MS,
                )
            {
                s.timer.set(h);
            }
        } else if !s.frame_pending.replace(true) {
            let s2 = s.clone();
            let f = Closure::once_into_js(move || {
                s2.frame_pending.set(false);
                s2.recalc_now();
            });
            let _ = s.window.request_animation_frame(f.unchecked_ref());
        }
    }

    fn on_click(s: &Rc<Screen>, id: &str, f: impl Fn(&Rc<Screen>) + 'static) {
        if let Some(b) = s.document.get_element_by_id(id) {
            let s = s.clone();
            listen(&b, "click", move |_| f(&s));
        }
    }

    fn bind(s: &Rc<Screen>) {
        let s2 = s.clone();
        listen(&s.source, "input", move |_| schedule(&s2));
        on_click(s, "ed-ir-erro", |s| s.go_to_error());
        on_click(s, "ed-formatar", |s| {
            match s.editor.export(&s.source.value()) {
                Ok(j) => {
                    s.source.set_value(&j);
                    s.recalc_now();
                }
                Err(p) => s.say(&lines(&p)),
            }
        });
        on_click(s, "ed-salvar", |s| {
            let text = s.source.value();
            match s.editor.validate(&text, false) {
                Ok(v) => {
                    let id = field_of(&v, "id").unwrap_or_default();
                    drafts::put(&s.window, &id, &v);
                    *s.current_id.borrow_mut() = id;
                    *s.saved.borrow_mut() = text;
                    s.say(SAVED_TEXT);
                }
                Err(p) => s.say(&lines(&p)),
            }
        });
        on_click(s, "ed-apagar", |s| {
            let msg = if s.page_id.is_some() {
                "O rascunho desta criatura guardado neste navegador será apagado, e o campo volta à fonte publicada."
            } else {
                "O rascunho desta criatura guardado neste navegador será apagado, e o campo volta à criatura nova."
            };
            let s2 = s.clone();
            crate::ui_dialog::dialog(
                &s.document,
                "Apagar rascunho",
                msg,
                "Apagar",
                Some("Cancelar"),
                true,
                move || {
                    drafts::remove(&s2.window, &s2.current_id.borrow());
                    if s2.page_id.is_some() {
                        spawn_local(open_published(s2.clone(), Some(REMOVED_TEXT)));
                    } else {
                        s2.fill(&Editor::new_creature(), Fill::Stored);
                        s2.say(REMOVED_TEXT);
                    }
                },
            );
        });
        on_click(s, "ed-copiar", |s| {
            match s.editor.export(&s.source.value()) {
                Ok(j) => {
                    let s = s.clone();
                    spawn_local(async move {
                        let clip = Reflect::get(&s.window, &"navigator".into())
                            .and_then(|n| Reflect::get(&n, &"clipboard".into()));
                        let write = clip.as_ref().ok().and_then(|c| {
                            Reflect::get(c, &"writeText".into())
                                .ok()?
                                .dyn_into::<js_sys::Function>()
                                .ok()?
                                .call1(c, &JsValue::from_str(&j))
                                .ok()?
                                .dyn_into::<js_sys::Promise>()
                                .ok()
                        });
                        let done = match write {
                            Some(p) => JsFuture::from(p).await,
                            None => Err(JsValue::from_str(
                                "a área de transferência não está disponível",
                            )),
                        };
                        match done {
                            Ok(_) => s.say(COPIED_TEXT),
                            Err(e) => s.say(&error_text(&e)),
                        }
                    });
                }
                Err(p) => s.say(&lines(&p)),
            }
        });
        bind_import(s);
        bind_leave(s);
    }

    /// "Importar JSON": o arquivo conferido (`validarFonte`) abre no campo.
    fn bind_import(s: &Rc<Screen>) {
        if let Some(input) = s.document.get_element_by_id("ed-arquivo") {
            let s = s.clone();
            listen(&input, "change", move |ev| {
                let Some(input) = ev
                    .target()
                    .and_then(|t| t.dyn_into::<HtmlInputElement>().ok())
                else {
                    return;
                };
                let Some(file) = input.files().and_then(|f| f.get(0)) else {
                    return;
                };
                // o mesmo arquivo de novo também dispara
                input.set_value("");
                let s = s.clone();
                spawn_local(async move {
                    let text = JsFuture::from(file.text())
                        .await
                        .ok()
                        .and_then(|t| t.as_string())
                        .unwrap_or_default();
                    match s.editor.validate(&text, false) {
                        Ok(v) => s.fill(&v, Fill::Imported),
                        Err(p) => s.say(&lines(&p)),
                    }
                });
            });
        }
    }

    /// Sair com a fonte diferente da guardada avisa.
    fn bind_leave(s: &Rc<Screen>) {
        let s2 = s.clone();
        listen(&s.window, "beforeunload", move |ev| {
            if leave_warns(&s2.source.value(), &s2.saved.borrow()) {
                ev.prevent_default();
                let _ = Reflect::set(&ev, &"returnValue".into(), &JsValue::from_str(""));
            }
        });
    }

    /// A frase de um erro do navegador, sem o `Error: ` do `String(e)`.
    fn error_text(e: &JsValue) -> String {
        e.dyn_ref::<js_sys::Error>()
            .map(|e| String::from(e.message()))
            .or_else(|| e.as_string())
            .unwrap_or_else(|| "erro desconhecido".to_string())
    }
}

#[cfg(not(feature = "bestiary-editor"))]
mod browser {
    pub(super) fn start() {}
}
