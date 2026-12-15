//! O navegador: liga os passos de [`crate::login`] aos elementos da página `entrar/`
//! e exporta as funções que o JavaScript chama.
//!
//! - `conta_montar_entrada()`: a página `entrar/` a chama depois de carregar o pacote. Lê o retorno do
//!   link, mostra quem já entrou (com o formulário que define a senha) ou liga os formulários (o do
//!   link, o da senha, com o "Esqueci a senha" e o Mostrar/Ocultar, e o do código do mesmo e-mail, que fica
//!   escondido sem SMTP próprio). Na volta do "Esqueci a senha" (`?senha=nova`), o foco vai à senha nova.
//! - `conta_sair()`: a barra do site a chama no clique em "Sair", depois de carregar o pacote.
//! - `conta_montar_mesas(base)`: a página `mesas/` a chama depois de carregar o pacote; a tela é a de
//!   `centelha_telas::mesas`, com o `MesasApi` desta sessão.
//! - `conta_montar_mesa(base, aba)`: as páginas da mesa (`mesa/diario`, `mesa/arquivos`) a chamam depois de
//!   carregar o pacote; a tela é a de `centelha_telas::mesa`, com o `TableApi` desta sessão (F5). O Escudo
//!   (`mesa`), as Criaturas (`mesa/criaturas`) e o Grupo (`mesa/grupo`) têm o seu pacote, `centelha-escudo`,
//!   `centelha-criaturas` e `centelha-grupo` (ADR 0010).
//! - `conta_montar_personagem(base)`: a página `personagem/`.
//!
//! Só existe no alvo `wasm32`. Nenhum pedido sai antes de a pessoa abrir a página `entrar/` ou clicar
//! em "Sair". A senha que a pessoa escreve vai só ao servidor de contas, no pedido de entrar ou de
//! salvar; nada a guarda, e nenhuma chave é digitada aqui (R34).

use std::cell::Cell;
use std::rc::Rc;

use centelha_conta_api::browser::{
    BrowserStorage, client, document, ficha_api, mesas_api, now_ms, window,
};
use centelha_conta_api::ids;
use centelha_conta_api::login::{
    self, CodeResult, PasswordResult, ReturnResult, SendResult, SetPasswordResult, SignOut, Who,
};
use centelha_conta_api::next;
use centelha_supabase::{
    Auth, Client, DiaryContext, FetchTransport, SessionStorage, TableFilesContext,
};
use wasm_bindgen::JsCast;
use wasm_bindgen::prelude::{Closure, wasm_bindgen};
use wasm_bindgen_futures::spawn_local;
use web_sys::{Document, Element, Event, HtmlButtonElement, HtmlInputElement};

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
    password_form: Element,
    password_email: HtmlInputElement,
    password: HtmlInputElement,
    password_send: HtmlButtonElement,
    password_toggle: HtmlButtonElement,
    forgot: HtmlButtonElement,
    code_form: Element,
    code: HtmlInputElement,
    code_send: HtmlButtonElement,
    notice: Element,
    logged: Element,
    logged_email: Element,
    sign_out: HtmlButtonElement,
    set_password_form: Element,
    set_password_username: HtmlInputElement,
    new_password: HtmlInputElement,
    new_password_toggle: HtmlButtonElement,
    new_password_confirm: HtmlInputElement,
    new_password_confirm_toggle: HtmlButtonElement,
    set_password_send: HtmlButtonElement,
    set_password_notice: Element,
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
            password_form: by(ids::PASSWORD_FORM)?,
            password_email: by(ids::PASSWORD_EMAIL)?.dyn_into().ok()?,
            password: by(ids::PASSWORD)?.dyn_into().ok()?,
            password_send: by(ids::PASSWORD_SEND)?.dyn_into().ok()?,
            password_toggle: by(ids::PASSWORD_TOGGLE)?.dyn_into().ok()?,
            forgot: by(ids::FORGOT)?.dyn_into().ok()?,
            code_form: by(ids::CODE_FORM)?,
            code: by(ids::CODE)?.dyn_into().ok()?,
            code_send: by(ids::CODE_SEND)?.dyn_into().ok()?,
            notice: by(ids::NOTICE)?,
            logged: by(ids::LOGGED)?,
            logged_email: by(ids::LOGGED_EMAIL)?,
            sign_out: by(ids::SIGN_OUT)?.dyn_into().ok()?,
            set_password_form: by(ids::SET_PASSWORD_FORM)?,
            set_password_username: by(ids::SET_PASSWORD_USERNAME)?.dyn_into().ok()?,
            new_password: by(ids::NEW_PASSWORD)?.dyn_into().ok()?,
            new_password_toggle: by(ids::NEW_PASSWORD_TOGGLE)?.dyn_into().ok()?,
            new_password_confirm: by(ids::NEW_PASSWORD_CONFIRM)?.dyn_into().ok()?,
            new_password_confirm_toggle: by(ids::NEW_PASSWORD_CONFIRM_TOGGLE)?.dyn_into().ok()?,
            set_password_send: by(ids::SET_PASSWORD_SEND)?.dyn_into().ok()?,
            set_password_notice: by(ids::SET_PASSWORD_NOTICE)?,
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
        self.code_send.set_disabled(true);
        self.code.set_disabled(true);
        self.password_send.set_disabled(true);
        self.password_email.set_disabled(true);
        self.password.set_disabled(true);
        self.password_toggle.set_disabled(true);
        self.forgot.set_disabled(true);
    }

    fn show_logged(&self, email: Option<&str>) {
        self.logged_email.set_text_content(email);
        self.set_password_username
            .set_value(email.unwrap_or_default());
        let _ = self.logged.remove_attribute("hidden");
        let _ = self.form.set_attribute("hidden", "");
        let _ = self.code_form.set_attribute("hidden", "");
        let _ = self.password_form.set_attribute("hidden", "");
    }

    /// O botão "Enviar o link" espera `seconds` segundos antes de deixar pedir outro link.
    fn start_wait(&self, seconds: u64) {
        wait_on(&self.send, ids::SEND_LABEL, seconds);
    }

    /// As três senhas voltam a ficar ocultas (ao enviar um formulário).
    fn hide_passwords(&self) {
        for (field, toggle) in [
            (&self.password, &self.password_toggle),
            (&self.new_password, &self.new_password_toggle),
            (
                &self.new_password_confirm,
                &self.new_password_confirm_toggle,
            ),
        ] {
            set_password_shown(field, toggle, false);
        }
    }
}

/// Mostra (`shown`) ou oculta a senha do campo e acerta o texto e o estado do botão.
fn set_password_shown(field: &HtmlInputElement, toggle: &HtmlButtonElement, shown: bool) {
    field.set_type(if shown { "text" } else { "password" });
    toggle.set_text_content(Some(if shown {
        ids::HIDE_PASSWORD_LABEL
    } else {
        ids::SHOW_PASSWORD_LABEL
    }));
    let _ = toggle.set_attribute("aria-pressed", if shown { "true" } else { "false" });
    let _ = toggle.set_attribute(
        "aria-label",
        if shown {
            ids::HIDE_PASSWORD_ARIA
        } else {
            ids::SHOW_PASSWORD_ARIA
        },
    );
}

/// Liga o botão Mostrar/Ocultar ao campo. O clique com o mouse não tira o foco do campo (o
/// `mousedown` não o leva ao botão); pelo teclado, o foco fica no botão, como em todo botão.
fn wire_toggle(field: &HtmlInputElement, toggle: &HtmlButtonElement) {
    let keep_focus = Closure::<dyn FnMut(Event)>::new(move |e: Event| e.prevent_default());
    let _ =
        toggle.add_event_listener_with_callback("mousedown", keep_focus.as_ref().unchecked_ref());
    keep_focus.forget();
    let (f, t) = (field.clone(), toggle.clone());
    let on_click = Closure::<dyn FnMut(Event)>::new(move |_: Event| {
        set_password_shown(&f, &t, f.type_() == "password");
    });
    let _ = toggle.add_event_listener_with_callback("click", on_click.as_ref().unchecked_ref());
    on_click.forget();
}

/// O botão fica parado `seconds` segundos, com a contagem no texto, e volta a `label`.
fn wait_on(button: &HtmlButtonElement, label: &'static str, seconds: u64) {
    let Some(win) = window() else {
        button.set_disabled(false);
        return;
    };
    button.set_disabled(true);
    button.set_text_content(Some(&login::wait_label(seconds)));
    let left = Rc::new(Cell::new(seconds));
    let handle = Rc::new(Cell::new(0_i32));
    let (button_in, left_in, handle_in) = (button.clone(), left, Rc::clone(&handle));
    let tick = Closure::<dyn FnMut()>::new(move || {
        let remaining = left_in.get().saturating_sub(1);
        left_in.set(remaining);
        if remaining == 0 {
            if let Some(w) = window() {
                w.clear_interval_with_handle(handle_in.get());
            }
            button_in.set_text_content(Some(label));
            button_in.set_disabled(false);
        } else {
            button_in.set_text_content(Some(&login::wait_label(remaining)));
        }
    });
    let id = win.set_interval_with_callback_and_timeout_and_arguments_0(
        tick.as_ref().unchecked_ref(),
        1000,
    );
    handle.set(id.unwrap_or(0));
    tick.forget();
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

/// Entra com o código do mesmo e-mail do link: com a sessão guardada, vai para o destino, como o retorno do link.
async fn submit_code(page: &Page, client: &Client<FetchTransport>) {
    if page.code_send.disabled() {
        return;
    }
    page.code_send.set_disabled(true);
    page.say("Conferindo o código…");
    let wanted = query_param("proximo").or_else(stored_next);
    match login::verify_code(
        &Auth::new(BrowserStorage),
        client,
        &page.email.value(),
        &page.code.value(),
        now_ms(),
        wanted.as_deref(),
        &page.base,
    )
    .await
    {
        CodeResult::Entered { go_to: to } => {
            BrowserStorage.remove(ids::NEXT_KEY);
            go_to(&to);
        }
        CodeResult::Failed { message } | CodeResult::Invalid { message } => {
            page.say(&message);
            page.code_send.set_disabled(false);
        }
    }
}

/// Entra com e-mail e senha: com a sessão guardada, vai para o destino, como o retorno do link.
async fn submit_password(page: &Page, client: &Client<FetchTransport>) {
    if page.password_send.disabled() {
        return;
    }
    page.password_send.set_disabled(true);
    page.hide_passwords();
    page.say("Entrando…");
    let wanted = query_param("proximo").or_else(stored_next);
    match login::sign_in_with_password(
        &Auth::new(BrowserStorage),
        client,
        &page.password_email.value(),
        &page.password.value(),
        now_ms(),
        wanted.as_deref(),
        &page.base,
    )
    .await
    {
        PasswordResult::Entered { go_to: to } => {
            BrowserStorage.remove(ids::NEXT_KEY);
            go_to(&to);
        }
        PasswordResult::Failed { message } | PasswordResult::Invalid { message } => {
            page.say(&message);
            page.password_send.set_disabled(false);
        }
    }
}

/// "Esqueci a senha": pede o link de entrada para o e-mail do formulário da senha, com a volta guardada
/// na própria página `entrar/` (`?senha=nova`), que abre já logada na seção Senha.
async fn submit_forgot(page: &Page, client: &Client<FetchTransport>) {
    if page.forgot.disabled() {
        return;
    }
    page.forgot.set_disabled(true);
    page.say("Enviando…");
    let origin = window()
        .and_then(|w| w.location().origin().ok())
        .unwrap_or_default();
    let redirect = next::return_url(&origin, &page.base);
    let wanted = login::forgot_password_next(&page.base);
    match login::send_forgot_link(client, &page.password_email.value(), &redirect).await {
        SendResult::Sent {
            message,
            wait_seconds,
        } => {
            BrowserStorage.set(ids::NEXT_KEY, &wanted);
            page.say(&message);
            wait_on(&page.forgot, ids::FORGOT_LABEL, wait_seconds);
        }
        SendResult::Failed {
            message,
            wait_seconds,
        } => {
            page.say(&message);
            match wait_seconds {
                Some(n) => wait_on(&page.forgot, ids::FORGOT_LABEL, n),
                None => page.forgot.set_disabled(false),
            }
        }
        SendResult::InvalidEmail { message } => {
            page.say(&message);
            page.forgot.set_disabled(false);
            let _ = page.password_email.focus();
        }
    }
}

/// Salva a senha nova de quem já entrou; a página continua onde está.
async fn submit_new_password(page: &Page, client: &Client<FetchTransport>) {
    if page.set_password_send.disabled() {
        return;
    }
    page.set_password_send.set_disabled(true);
    page.hide_passwords();
    page.set_password_notice.set_text_content(Some("Salvando…"));
    let result = login::set_password(
        &Auth::new(BrowserStorage),
        client,
        &page.new_password.value(),
        &page.new_password_confirm.value(),
        now_ms(),
    )
    .await;
    let message = match result {
        SetPasswordResult::Saved { message } => {
            page.new_password.set_value("");
            page.new_password_confirm.set_value("");
            message
        }
        SetPasswordResult::Failed { message } | SetPasswordResult::Invalid { message } => message,
    };
    page.set_password_notice.set_text_content(Some(&message));
    page.set_password_send.set_disabled(false);
}

fn wire_set_password(page: &Page, client: &Rc<Client<FetchTransport>>) {
    wire_toggle(&page.new_password, &page.new_password_toggle);
    wire_toggle(
        &page.new_password_confirm,
        &page.new_password_confirm_toggle,
    );
    let (p, c) = (page.clone(), Rc::clone(client));
    let on_submit = Closure::<dyn FnMut(Event)>::new(move |e: Event| {
        e.prevent_default();
        let (p, c) = (p.clone(), Rc::clone(&c));
        spawn_local(async move { submit_new_password(&p, &c).await });
    });
    let _ = page
        .set_password_form
        .add_event_listener_with_callback("submit", on_submit.as_ref().unchecked_ref());
    on_submit.forget();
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
    let (p, c) = (page.clone(), Rc::clone(client));
    let on_code = Closure::<dyn FnMut(Event)>::new(move |e: Event| {
        e.prevent_default();
        let (p, c) = (p.clone(), Rc::clone(&c));
        spawn_local(async move { submit_code(&p, &c).await });
    });
    let _ = page
        .code_form
        .add_event_listener_with_callback("submit", on_code.as_ref().unchecked_ref());
    on_code.forget();
    let (p, c) = (page.clone(), Rc::clone(client));
    let on_password = Closure::<dyn FnMut(Event)>::new(move |e: Event| {
        e.prevent_default();
        let (p, c) = (p.clone(), Rc::clone(&c));
        spawn_local(async move { submit_password(&p, &c).await });
    });
    let _ = page
        .password_form
        .add_event_listener_with_callback("submit", on_password.as_ref().unchecked_ref());
    on_password.forget();
    wire_toggle(&page.password, &page.password_toggle);
    let (p, c) = (page.clone(), Rc::clone(client));
    let on_forgot = Closure::<dyn FnMut(Event)>::new(move |_: Event| {
        let (p, c) = (p.clone(), Rc::clone(&c));
        spawn_local(async move { submit_forgot(&p, &c).await });
    });
    let _ = page
        .forgot
        .add_event_listener_with_callback("click", on_forgot.as_ref().unchecked_ref());
    on_forgot.forget();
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
        wire_set_password(&page, &client);
        // a volta do "Esqueci a senha" (`?senha=nova`): direto no campo da senha nova
        if query_param(login::NEW_PASSWORD_PARAM).as_deref() == Some(login::NEW_PASSWORD_VALUE) {
            page.new_password.scroll_into_view();
            let _ = page.new_password.focus();
        }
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

// ------------------------------------------------------------ as páginas com sessão

/// Monta a página `mesas/` (tarefa 068): o módulo da página a chama, com o caminho base do site, depois de
/// carregar o pacote. A tela (`centelha_telas::mesas`) desenha e liga; aqui só entra a sessão.
#[wasm_bindgen]
pub async fn conta_montar_mesas(base: String) {
    let (Some(doc), Some(api)) = (document(), mesas_api()) else {
        return;
    };
    centelha_telas::mesas::montar(&doc, &base, api).await;
}

/// Monta a página da mesa (F5): o módulo da página a chama, com o caminho base do site e a aba da página
/// (`diario` em `mesa/diario`, `arquivos` em `mesa/arquivos`), depois de carregar o pacote; `mesa` (o Escudo),
/// `mesa/criaturas` e `mesa/grupo` carregam o pacote delas (ADR 0010). A tela (`centelha_telas::mesa`)
/// desenha e liga; aqui só entra a sessão.
#[wasm_bindgen]
pub async fn conta_montar_mesa(base: String, aba: String) {
    let (Some(doc), Some(api)) = (document(), mesas_api()) else {
        return;
    };
    let api = Rc::new(api);
    let Some(header) = centelha_telas::mesa::montar(&doc, &base, &aba, Rc::clone(&api)).await
    else {
        return;
    };
    // o corpo da aba, quando ela já tem o seu (o Diário, F10; os Arquivos, F9)
    let table = header.table;
    match aba.as_str() {
        "diario" => {
            let ctx = DiaryContext {
                table_id: table.id,
                is_master: table.is_master,
            };
            centelha_telas::diario::montar(&doc, &base, ctx, api).await;
        }
        "arquivos" => {
            let ctx = TableFilesContext {
                table_id: table.id,
                user_id: table.user_id,
                is_master: table.is_master,
            };
            centelha_telas::arquivos::montar(&doc, &base, ctx, api).await;
        }
        _ => {}
    }
}

/// Monta `conta/` (Minha Conta, F2, tarefa 106): o módulo da página a chama, com o caminho base do site, depois de
/// carregar o pacote. A tela (`centelha_telas::conta`) desenha e liga; aqui só entra a sessão.
#[wasm_bindgen]
pub async fn conta_montar_conta(base: String) {
    let (Some(doc), Some(api)) = (document(), mesas_api()) else {
        return;
    };
    centelha_telas::conta::montar(&doc, &base, api).await;
}

/// Monta `admin/` (Administração, F11, tarefa 106): como [`conta_montar_conta`]; a tela só abre quando o `eh_admin`
/// responde `true`.
#[wasm_bindgen]
pub async fn conta_montar_admin(base: String) {
    let (Some(doc), Some(api)) = (document(), mesas_api()) else {
        return;
    };
    let session_key = api.session_key();
    centelha_telas::admin::montar(&doc, &base, api, session_key).await;
}

/// Monta a tela de `personagem/` (a ficha salva, tarefa 071; o salvar dos textos e da ficha, F4b): chamada pelo
/// módulo da página depois de carregar o pacote. A tela (`centelha_telas::personagem`) escreve, entrega a ficha ao
/// painel e grava o que quem pode editar muda; aqui só entra a sessão.
#[wasm_bindgen]
pub async fn conta_montar_personagem(base: String) {
    let (Some(doc), Some(api)) = (document(), ficha_api()) else {
        return;
    };
    centelha_telas::personagem::montar(&doc, &base, api).await;
}
