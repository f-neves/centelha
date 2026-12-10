//! O navegador: liga os passos de [`crate::login`] aos elementos da página `entrar/`
//! e exporta as funções que o JavaScript chama.
//!
//! - `conta_montar_entrada()`: a página `entrar/` a chama depois de carregar o pacote. Lê o retorno do
//!   link, mostra quem já entrou ou liga o formulário.
//! - `conta_sair()`: a barra do site a chama no clique em "Sair", depois de carregar o pacote.
//! - `conta_montar_mesas(base)`: a página `mesas/` a chama depois de carregar o pacote; a tela é a de
//!   `centelha_telas::mesas`, com o [`MesasApi`] desta sessão.
//! - `conta_montar_mesa(base, aba)`: as páginas da mesa (`mesa`, `mesa/grupo`) a chamam depois de carregar o
//!   pacote; a tela é a de `centelha_telas::mesa`, com o [`TableApi`] desta sessão (F5).
//!
//! Só existe no alvo `wasm32`. Nenhum pedido sai antes de a pessoa abrir a página `entrar/` ou clicar
//! em "Sair", e nenhuma chave nem senha é digitada ou lida aqui (R34).

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

use centelha_supabase::{
    ActionResult, AttachmentUpload, Auth, ChangeError, Client, Config, Created, DiaryApi,
    DiaryContext, DiaryEdit, FetchTransport, FichaApi, FileItem, FileList, FileUpload, FilesApi,
    FlowOutcome, GroupApi, GroupChange, GroupContext, GroupRead, ImageCache, LinkAdd, LinkResult,
    Loaded, MembersRead, MesasApi, NameCache, NotesRead, OpenTarget, Opened, PortraitUpload,
    Remote, RosterApi, RosterContext, RosterEdit, RosterRead, RosterWrite, SaveApi, SessionStorage,
    SessionsRead, SheetAction, SheetApi, SheetRead, TableApi, TableFileEdit, TableFileItem,
    TableFilesApi, TableFilesContext, TableFilesRead, TableOpened, TablePlayer, Target, TextField,
    UploadResult, VariantFields, XpSave,
};
use wasm_bindgen::JsCast;
use wasm_bindgen::prelude::{Closure, wasm_bindgen};
use wasm_bindgen_futures::spawn_local;
use web_sys::{Document, Element, Event, HtmlButtonElement, HtmlInputElement, Storage, Window};

use crate::group::GroupSessionApi;
use crate::ids;
use crate::login::{self, ReturnResult, SendResult, SignOut, Who};
use crate::next;
use crate::table::TableSessionApi;
use crate::tables;
use crate::tables::SessionApi;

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

/// O [`MesasApi`] do navegador: a sessão do `localStorage` e o `fetch`, com a configuração que o gerador gravou
/// no `<head>`. A tela de `mesas/` (um módulo sem Leptos, de quem a desenha) a recebe pronta e não conhece o
/// Supabase. A entrada do pacote que a monta (`conta_montar_mesas`) chama a tela com este valor.
#[derive(Debug)]
pub struct BrowserApi {
    auth: Auth<BrowserStorage>,
    client: Client<FetchTransport>,
    /// Os nomes das contas já lidos pela mesa (o `CACHE_NOMES`), enquanto a página vive.
    names: RefCell<NameCache>,
    /// As URLs assinadas já lidas pelo Grupo (o `CACHE_URL`), enquanto a página vive.
    images: RefCell<ImageCache>,
}

/// O [`MesasApi`] da página, ou nada quando o site foi montado sem o projeto configurado.
#[must_use]
pub fn mesas_api() -> Option<BrowserApi> {
    Some(BrowserApi {
        auth: Auth::new(BrowserStorage),
        client: client()?,
        names: RefCell::new(NameCache::new()),
        images: RefCell::new(ImageCache::new()),
    })
}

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
/// (`escudo` em `mesa`, `grupo` em `mesa/grupo`, `diario` em `mesa/diario`, `arquivos` em `mesa/arquivos`,
/// `criaturas` em `mesa/criaturas`), depois de carregar o pacote. A tela (`centelha_telas::mesa`)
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
    // o corpo da aba, quando ela já tem o seu (o Diário, F10; os Arquivos, F9; as Criaturas, F7)
    let table = header.table;
    match aba.as_str() {
        // o Grupo (F6): aqui até o pacote próprio dele (ADR 0010)
        "grupo" => centelha_telas::mesa::montar_grupo(&doc, &base, &table, api).await,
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
        "criaturas" => {
            let ctx = RosterContext {
                table_id: table.id,
                is_master: table.is_master,
            };
            centelha_telas::criaturas::montar(&doc, &base, ctx, api).await;
        }
        _ => {}
    }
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

/// O [`FichaApi`] da página da ficha (`personagem/`, tarefa 085): o mesmo valor de [`mesas_api`], que fala as duas
/// páginas.
#[must_use]
pub fn ficha_api() -> Option<BrowserApi> {
    mesas_api()
}

impl FichaApi for BrowserApi {
    fn open(&self, target: &Target) -> impl Future<Output = Opened> {
        tables::open_character(&self.auth, &self.client, now_ms(), target)
    }
}

/// O [`SheetApi`] do "Ver ficha resumida" de `mesas/` (tarefa 072): a mesma sessão e o mesmo `fetch`.
impl SheetApi for BrowserApi {
    fn character_sheet(&self, character_id: &str) -> impl Future<Output = SheetRead> {
        tables::character_sheet(&self.auth, &self.client, now_ms(), character_id)
    }
}

impl BrowserApi {
    /// O `SessionApi` desta sessão do navegador (o mesmo que o teste usa com transporte de mentira).
    fn session_api(&self) -> SessionApi<'_, FetchTransport, BrowserStorage> {
        SessionApi::new(&self.auth, &self.client, now_ms)
    }

    fn group_api(&self) -> GroupSessionApi<'_, FetchTransport, BrowserStorage> {
        GroupSessionApi::new(&self.auth, &self.client, now_ms, &self.names, &self.images)
    }

    fn table_api(&self) -> TableSessionApi<'_, FetchTransport, BrowserStorage> {
        TableSessionApi::new(&self.auth, &self.client, now_ms, &self.names)
    }
}

/// O [`GroupApi`] da aba Grupo (tarefa 092): a mesma sessão, o mesmo `fetch` e os nomes e retratos guardados.
impl GroupApi for BrowserApi {
    async fn read(&self, ctx: &GroupContext) -> Remote<GroupRead> {
        self.group_api().read(ctx).await
    }

    async fn members(&self, ctx: &GroupContext) -> Remote<MembersRead> {
        self.group_api().members(ctx).await
    }

    async fn change(
        &self,
        ctx: &GroupContext,
        change: GroupChange,
    ) -> Remote<Result<(), ChangeError>> {
        self.group_api().change(ctx, change).await
    }

    async fn create_slot(
        &self,
        ctx: &GroupContext,
        name: &str,
        concept: &str,
        label: &str,
    ) -> Remote<Result<Option<String>, String>> {
        self.group_api()
            .create_slot(ctx, name, concept, label)
            .await
    }

    async fn save_summary(
        &self,
        ctx: &GroupContext,
        character_id: &str,
        summary: &serde_json::Value,
    ) -> Remote<()> {
        self.group_api()
            .save_summary(ctx, character_id, summary)
            .await
    }

    async fn claim(&self, ctx: &GroupContext, code: &str) -> Remote<Result<String, String>> {
        self.group_api().claim(ctx, code).await
    }
}

/// O [`TableApi`] das páginas da mesa (F5): a mesma sessão, o mesmo `fetch` e os nomes guardados.
impl TableApi for BrowserApi {
    async fn open_table(&self, table_id: Option<&str>, tab: &str) -> TableOpened {
        self.table_api().open_table(table_id, tab).await
    }

    async fn regenerate_code(&self, table_id: &str) -> Remote<Result<String, String>> {
        self.table_api().regenerate_code(table_id).await
    }

    async fn edit_table(
        &self,
        table_id: &str,
        name: &serde_json::Value,
        description: &str,
    ) -> Remote<Result<(), String>> {
        self.table_api()
            .edit_table(table_id, name, description)
            .await
    }

    async fn leave_table(&self, table_id: &str) -> Remote<()> {
        self.table_api().leave_table(table_id).await
    }

    async fn names(&self, ids: &[String]) -> Remote<HashMap<String, String>> {
        self.table_api().names(ids).await
    }
}

/// O [`DiaryApi`] do Diário da mesa (tarefa 093): a mesma sessão e o mesmo `fetch`.
impl DiaryApi for BrowserApi {
    async fn sessions(&self, ctx: &DiaryContext) -> Remote<SessionsRead> {
        self.session_api().sessions(ctx).await
    }

    async fn notes(&self, ctx: &DiaryContext) -> Remote<NotesRead> {
        self.session_api().notes(ctx).await
    }

    async fn new_session(&self, ctx: &DiaryContext, today: &str) -> Remote<Created> {
        self.session_api().new_session(ctx, today).await
    }

    async fn new_note(&self, ctx: &DiaryContext) -> Remote<Created> {
        self.session_api().new_note(ctx).await
    }

    async fn edit(&self, change: &DiaryEdit) -> Remote<()> {
        self.session_api().edit(change).await
    }
}

/// O [`TableFilesApi`] dos arquivos da mesa (tarefa 096): a mesma sessão e o mesmo `fetch`.
impl TableFilesApi for BrowserApi {
    async fn table_files(&self, ctx: &TableFilesContext) -> Remote<TableFilesRead> {
        self.session_api().table_files(ctx).await
    }

    async fn table_players(&self, ctx: &TableFilesContext) -> Remote<Vec<TablePlayer>> {
        self.session_api().table_players(ctx).await
    }

    async fn upload_table_file(
        &self,
        ctx: &TableFilesContext,
        file: &FileUpload<'_>,
        now_ms: i64,
    ) -> Remote<UploadResult> {
        self.session_api()
            .upload_table_file(ctx, file, now_ms)
            .await
    }

    async fn add_table_link(
        &self,
        ctx: &TableFilesContext,
        url: &str,
        name: &str,
        visible: bool,
    ) -> Remote<LinkResult> {
        self.session_api()
            .add_table_link(ctx, url, name, visible)
            .await
    }

    async fn open_table_file(&self, item: &TableFileItem) -> Remote<OpenTarget> {
        self.session_api().open_table_file(item).await
    }

    async fn edit_table_file(&self, edit: &TableFileEdit) -> Remote<()> {
        self.session_api().edit_table_file(edit).await
    }
}

/// O [`RosterApi`] das criaturas da mesa (tarefa 098): a mesma sessão e o mesmo `fetch`.
impl RosterApi for BrowserApi {
    async fn roster_read(&self, ctx: &RosterContext) -> Remote<RosterRead> {
        self.session_api().roster_read(ctx).await
    }

    async fn roster_add(&self, ctx: &RosterContext, creature_id: &str) -> Remote<RosterWrite> {
        self.session_api().roster_add(ctx, creature_id).await
    }

    async fn roster_toggle_visible(&self, row_id: &str, current: bool) -> Remote<RosterWrite> {
        self.session_api()
            .roster_toggle_visible(row_id, current)
            .await
    }

    async fn roster_save_variant(
        &self,
        row_id: &str,
        fields: &VariantFields,
        base_soak: Option<&serde_json::Map<String, serde_json::Value>>,
    ) -> Remote<RosterWrite> {
        self.session_api()
            .roster_save_variant(row_id, fields, base_soak)
            .await
    }

    async fn roster_edit(&self, edit: &RosterEdit) -> Remote<()> {
        self.session_api().roster_edit(edit).await
    }
}

/// O [`FilesApi`] do retrato e dos arquivos da ficha (tarefa 086): a mesma sessão e o mesmo `fetch`.
impl FilesApi for BrowserApi {
    async fn portrait_url(&self, path: &str) -> Remote<Option<String>> {
        self.session_api().portrait_url(path).await
    }

    async fn upload_portrait(
        &self,
        character_id: &str,
        file: &FileUpload<'_>,
    ) -> Remote<PortraitUpload> {
        self.session_api().upload_portrait(character_id, file).await
    }

    async fn remove_portrait(&self, character_id: &str, path: &str) -> Remote<Result<(), String>> {
        self.session_api().remove_portrait(character_id, path).await
    }

    async fn save_position(&self, character_id: &str, position: (f64, f64, f64)) -> Remote<()> {
        self.session_api()
            .save_position(character_id, position)
            .await
    }

    async fn list_files(&self, character_id: &str) -> Remote<FileList> {
        self.session_api().list_files(character_id).await
    }

    async fn upload_attachment(
        &self,
        character_id: &str,
        table_id: Option<&str>,
        file: &FileUpload<'_>,
    ) -> Remote<AttachmentUpload> {
        self.session_api()
            .upload_attachment(character_id, table_id, file)
            .await
    }

    async fn add_link(
        &self,
        character_id: &str,
        table_id: Option<&str>,
        url: &str,
        name: &str,
    ) -> Remote<LinkAdd> {
        self.session_api()
            .add_link(character_id, table_id, url, name)
            .await
    }

    async fn open_file(&self, bucket: &str, path: &str) -> Remote<Option<String>> {
        self.session_api().open_file(bucket, path).await
    }

    async fn remove_file(&self, item: &FileItem) -> Remote<()> {
        self.session_api().remove_file(item).await
    }
}

/// O [`SaveApi`] da ficha salva (tarefa 087): a mesma sessão e o mesmo `fetch`.
impl SaveApi for BrowserApi {
    async fn save_text(&self, character_id: &str, field: TextField, value: &str) -> Remote<()> {
        self.session_api()
            .save_text(character_id, field, value)
            .await
    }

    async fn save_sheet(
        &self,
        character_id: &str,
        sheet: &serde_json::Value,
        summary: Option<&serde_json::Value>,
        fallback_name: Option<&str>,
    ) -> Remote<String> {
        self.session_api()
            .save_sheet(character_id, sheet, summary, fallback_name)
            .await
    }

    async fn save_xp(&self, character_id: &str, input: &str) -> Remote<XpSave> {
        self.session_api().save_xp(character_id, input).await
    }

    async fn run_flow(&self, character_id: &str, action: SheetAction<'_>) -> Remote<FlowOutcome> {
        self.session_api().run_flow(character_id, action).await
    }
}

impl MesasApi for BrowserApi {
    fn load(&self) -> impl Future<Output = Loaded> {
        tables::load(&self.auth, &self.client, now_ms())
    }

    fn create_character(&self) -> impl Future<Output = ActionResult> {
        tables::create_character(&self.auth, &self.client, now_ms())
    }

    fn create_table(&self, name: &str, description: &str) -> impl Future<Output = ActionResult> {
        tables::create_table(&self.auth, &self.client, now_ms(), name, description)
    }

    fn join_table(&self, code: &str) -> impl Future<Output = ActionResult> {
        tables::join_table(&self.auth, &self.client, now_ms(), code)
    }
}
