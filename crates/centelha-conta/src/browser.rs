//! O navegador: liga os passos de [`crate::login`] aos elementos da página `entrar/`
//! e exporta as duas funções que o JavaScript chama.
//!
//! - `conta_montar_entrada()`: a página `entrar/` a chama depois de carregar o pacote. Lê o retorno do
//!   link, mostra quem já entrou ou liga o formulário.
//! - `conta_sair()`: a barra do site a chama no clique em "Sair", depois de carregar o pacote.
//!
//! Só existe no alvo `wasm32`. Nenhum pedido sai antes de a pessoa abrir a página `entrar/` ou clicar
//! em "Sair", e nenhuma chave nem senha é digitada ou lida aqui (R34).

use std::cell::Cell;
use std::rc::Rc;

use centelha_supabase::{Auth, Client, Config, FetchTransport, SessionStorage};
use wasm_bindgen::JsCast;
use wasm_bindgen::prelude::{Closure, wasm_bindgen};
use wasm_bindgen_futures::spawn_local;
use web_sys::{Document, Element, Event, HtmlButtonElement, HtmlInputElement, Storage, Window};

use crate::ids;
use crate::login::{self, ReturnResult, SendResult, SignOut, Who};
use crate::next;
use crate::tables;

/// O `localStorage` do navegador como armazenamento da sessão, na chave e no texto do `supabase-js`
/// do site atual (R26). Negado (modo privado, armazenamento bloqueado): ler dá nada e gravar não faz nada.
#[derive(Debug, Clone, Copy, Default)]
struct BrowserStorage;

impl BrowserStorage {
    fn local() -> Option<Storage> {
        web_sys::window()?.local_storage().ok().flatten()
    }
}

impl SessionStorage for BrowserStorage {
    fn get(&self, key: &str) -> Option<String> {
        Self::local()?.get_item(key).ok().flatten()
    }

    fn set(&self, key: &str, value: &str) {
        if let Some(s) = Self::local() {
            let _ = s.set_item(key, value);
        }
    }

    fn remove(&self, key: &str) {
        if let Some(s) = Self::local() {
            let _ = s.remove_item(key);
        }
    }
}

/// O instante de agora em milissegundos (`Date.now()`).
#[expect(
    clippy::cast_possible_truncation,
    reason = "Date.now() é um inteiro em milissegundos, bem dentro do i64"
)]
fn now_ms() -> i64 {
    js_sys::Date::now() as i64
}

fn window() -> Option<Window> {
    web_sys::window()
}

fn document() -> Option<Document> {
    window()?.document()
}

/// O conteúdo de um `<meta name="...">` do `<head>`.
fn meta(name: &str) -> Option<String> {
    document()?
        .query_selector(&format!("meta[name=\"{name}\"]"))
        .ok()
        .flatten()
        .and_then(|e| e.get_attribute("content"))
}

/// A configuração que o gerador gravou no `<head>`; sem as duas `<meta>`, nada.
fn config() -> Option<Config> {
    Config::from_optional(
        meta(ids::META_URL).as_deref(),
        meta(ids::META_ANON).as_deref(),
    )
}

fn client() -> Option<Client<FetchTransport>> {
    Some(Client::new(config()?, FetchTransport))
}

/// O valor de um parâmetro da consulta da página.
fn query_param(name: &str) -> Option<String> {
    let search = window()?.location().search().ok()?;
    web_sys::UrlSearchParams::new_with_str(&search)
        .ok()?
        .get(name)
}

fn stored_next() -> Option<String> {
    BrowserStorage.get(ids::NEXT_KEY)
}

/// Os elementos da página `entrar/`.
#[derive(Debug, Clone)]
struct Page {
    root: Element,
    form: Element,
    email: HtmlInputElement,
    send: HtmlButtonElement,
    notice: Element,
    logged: Element,
    logged_email: Element,
    sign_out: HtmlButtonElement,
    base: String,
}

impl Page {
    fn find(doc: &Document) -> Option<Self> {
        let by = |id: &str| doc.get_element_by_id(id);
        let root = by(ids::ROOT)?;
        Some(Self {
            form: by(ids::FORM)?,
            email: by(ids::EMAIL)?.dyn_into().ok()?,
            send: by(ids::SEND)?.dyn_into().ok()?,
            notice: by(ids::NOTICE)?,
            logged: by(ids::LOGGED)?,
            logged_email: by(ids::LOGGED_EMAIL)?,
            sign_out: by(ids::SIGN_OUT)?.dyn_into().ok()?,
            base: next::normalize_base(&root.get_attribute("data-base").unwrap_or_default()),
            root,
        })
    }

    /// A página está ligada (o formulário ou o quadro de quem já entrou responde): a prova no
    /// navegador espera por esta marca.
    fn ready(&self) {
        let _ = self.root.set_attribute("data-pronto", "");
    }

    fn say(&self, text: &str) {
        self.notice.set_text_content(Some(text));
    }

    /// A página sem o projeto configurado: o formulário fica parado.
    fn turn_off(&self) {
        self.say(login::NOT_AVAILABLE_TEXT);
        self.send.set_disabled(true);
        self.email.set_disabled(true);
    }

    fn show_logged(&self, email: Option<&str>) {
        self.logged_email.set_text_content(email);
        let _ = self.logged.remove_attribute("hidden");
        let _ = self.form.set_attribute("hidden", "");
    }

    /// O botão espera `seconds` segundos antes de deixar pedir outro link.
    fn start_wait(&self, seconds: u64) {
        let Some(win) = window() else {
            self.send.set_disabled(false);
            return;
        };
        self.send.set_disabled(true);
        self.send
            .set_text_content(Some(&login::wait_label(seconds)));
        let left = Rc::new(Cell::new(seconds));
        let handle = Rc::new(Cell::new(0_i32));
        let (page, left_in, handle_in) = (self.clone(), left, Rc::clone(&handle));
        let tick = Closure::<dyn FnMut()>::new(move || {
            let remaining = left_in.get().saturating_sub(1);
            left_in.set(remaining);
            if remaining == 0 {
                if let Some(w) = window() {
                    w.clear_interval_with_handle(handle_in.get());
                }
                page.send.set_text_content(Some(ids::SEND_LABEL));
                page.send.set_disabled(false);
            } else {
                page.send
                    .set_text_content(Some(&login::wait_label(remaining)));
            }
        });
        let id = win.set_interval_with_callback_and_timeout_and_arguments_0(
            tick.as_ref().unchecked_ref(),
            1000,
        );
        handle.set(id.unwrap_or(0));
        tick.forget();
    }
}

/// Vai para `url` sem deixar a página atual no histórico.
fn go_to(url: &str) {
    if let Some(w) = window() {
        let _ = w.location().replace(url);
    }
}

/// Tira a `#` do endereço (o token não fica na barra nem no histórico).
fn clear_hash() {
    let Some(w) = window() else { return };
    let location = w.location();
    let (Ok(path), Ok(search)) = (location.pathname(), location.search()) else {
        return;
    };
    if let Ok(history) = w.history() {
        let _ = history.replace_state_with_url(
            &wasm_bindgen::JsValue::NULL,
            "",
            Some(&format!("{path}{search}")),
        );
    }
}

async fn submit(page: &Page, client: &Client<FetchTransport>) {
    if page.send.disabled() {
        return;
    }
    page.send.set_disabled(true);
    page.say("Enviando…");
    // o destino espera o link voltar (pode abrir em outra aba deste navegador)
    match next::safe_next(query_param("proximo").as_deref(), &page.base) {
        Some(n) => BrowserStorage.set(ids::NEXT_KEY, &n),
        None => BrowserStorage.remove(ids::NEXT_KEY),
    }
    let origin = window()
        .and_then(|w| w.location().origin().ok())
        .unwrap_or_default();
    let redirect = next::return_url(&origin, &page.base);
    match login::send_link(client, &page.email.value(), &redirect).await {
        SendResult::Sent {
            message,
            wait_seconds,
        } => {
            page.say(&message);
            page.start_wait(wait_seconds);
        }
        SendResult::Failed {
            message,
            wait_seconds,
        } => {
            page.say(&message);
            match wait_seconds {
                Some(n) => page.start_wait(n),
                None => page.send.set_disabled(false),
            }
        }
        SendResult::InvalidEmail { message } => {
            page.say(&message);
            page.send.set_disabled(false);
            let _ = page.email.focus();
        }
    }
}

fn wire_form(page: &Page, client: &Rc<Client<FetchTransport>>) {
    let (p, c) = (page.clone(), Rc::clone(client));
    let on_submit = Closure::<dyn FnMut(Event)>::new(move |e: Event| {
        e.prevent_default();
        let (p, c) = (p.clone(), Rc::clone(&c));
        spawn_local(async move { submit(&p, &c).await });
    });
    let _ = page
        .form
        .add_event_listener_with_callback("submit", on_submit.as_ref().unchecked_ref());
    on_submit.forget();
}

fn wire_sign_out(page: &Page, client: &Rc<Client<FetchTransport>>) {
    let (p, c) = (page.clone(), Rc::clone(client));
    let on_click = Closure::<dyn FnMut(Event)>::new(move |_: Event| {
        let (p, c) = (p.clone(), Rc::clone(&c));
        spawn_local(async move {
            p.sign_out.set_disabled(true);
            match login::sign_out(&Auth::new(BrowserStorage), &c, now_ms()).await {
                SignOut::Done | SignOut::DoneUnconfirmed => go_to(&p.base),
                SignOut::Kept { message } => {
                    p.say(&message);
                    p.sign_out.set_disabled(false);
                }
            }
        });
    });
    let _ = page
        .sign_out
        .add_event_listener_with_callback("click", on_click.as_ref().unchecked_ref());
    on_click.forget();
}

/// Liga a página `entrar/`: lê o retorno do link, mostra quem já entrou ou liga o formulário.
#[wasm_bindgen]
pub async fn conta_montar_entrada() {
    let Some(page) = document().as_ref().and_then(Page::find) else {
        return;
    };
    let Some(client) = client().map(Rc::new) else {
        page.turn_off();
        page.ready();
        return;
    };
    let auth = Auth::new(BrowserStorage);
    let href = window()
        .and_then(|w| w.location().href().ok())
        .unwrap_or_default();
    // o destino: o `?proximo=` da própria página (a guarda de rota) ou o que ficou guardado ao pedir o link
    let wanted = query_param("proximo").or_else(stored_next);
    match login::read_return(
        &auth,
        &client,
        &href,
        now_ms(),
        wanted.as_deref(),
        &page.base,
    )
    .await
    {
        ReturnResult::Entered { go_to: to } => {
            BrowserStorage.remove(ids::NEXT_KEY);
            clear_hash();
            go_to(&to);
            return;
        }
        ReturnResult::Failed { message } => {
            clear_hash();
            page.say(&message);
        }
        ReturnResult::NotAReturn => {}
    }
    if let Who::LoggedIn { email } = login::who(&auth, &client, now_ms()).await {
        page.show_logged(email.as_deref());
        wire_sign_out(&page, &client);
        page.ready();
        return;
    }
    wire_form(&page, &client);
    page.ready();
}

/// Sai: avisa o servidor e apaga a sessão guardada. Devolve o texto de um problema, ou nada quando saiu.
#[wasm_bindgen]
pub async fn conta_sair() -> String {
    let Some(client) = client() else {
        return String::new();
    };
    match login::sign_out(&Auth::new(BrowserStorage), &client, now_ms()).await {
        SignOut::Done | SignOut::DoneUnconfirmed => String::new(),
        SignOut::Kept { message } => message,
    }
}

// ------------------------------------------------------------ a página mesas/ (tarefa 084)

/// O JSON de uma página sem o projeto configurado.
fn not_configured_json() -> String {
    serde_json::json!({ "estado": "sem_config", "textos": tables::texts_json() }).to_string()
}

/// As duas listas da página `mesas/` (as fichas e as mesas da pessoa), com os retratos assinados, em JSON
/// (a forma está em [`tables::lists_json`]). Sem sessão devolve `"sem_sessao"`: a página vai a `entrar/`.
#[wasm_bindgen]
pub async fn conta_mesas_carregar() -> String {
    let Some(client) = client() else {
        return not_configured_json();
    };
    let loaded = tables::load(&Auth::new(BrowserStorage), &client, now_ms()).await;
    tables::lists_json(&loaded).to_string()
}

/// "+ Novo Personagem": cria a ficha em branco. Devolve `{ ok, pagina, id }` ou `{ ok: false, mensagem }`.
#[wasm_bindgen]
pub async fn conta_criar_personagem() -> String {
    let Some(client) = client() else {
        return not_configured_json();
    };
    let result = tables::create_character(&Auth::new(BrowserStorage), &client, now_ms()).await;
    tables::action_json(&result).to_string()
}

/// "Criar" mesa, com o nome e a descrição como a pessoa os escreveu.
#[wasm_bindgen]
pub async fn conta_criar_mesa(nome: String, descricao: String) -> String {
    let Some(client) = client() else {
        return not_configured_json();
    };
    let result = tables::create_table(
        &Auth::new(BrowserStorage),
        &client,
        now_ms(),
        &nome,
        &descricao,
    )
    .await;
    tables::action_json(&result).to_string()
}

/// "Entrar" numa mesa pelo código de convite.
#[wasm_bindgen]
pub async fn conta_entrar_mesa(codigo: String) -> String {
    let Some(client) = client() else {
        return not_configured_json();
    };
    let result = tables::join_table(&Auth::new(BrowserStorage), &client, now_ms(), &codigo).await;
    tables::action_json(&result).to_string()
}
