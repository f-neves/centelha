//! A sessão do navegador (só no alvo wasm32): o `localStorage` como armazenamento da sessão, a configuração que o
//! gerador gravou no `<head>` e o [`BrowserApi`] que as telas recebem. Nada aqui é exportado ao JavaScript: as
//! entradas são dos pacotes (`centelha-conta`, `centelha-criaturas`, `centelha-grupo` e `centelha-escudo`, ADR 0010).

use std::cell::{Cell, RefCell};
use std::collections::HashMap;

use centelha_supabase::{
    AccountApi, AccountRead, ActionResult, AdminApi, AdminRead, AttachmentUpload, Auth,
    ChangeError, Client, CombatsApi, Config, ConfigRead, ConfigSaved, Created, Deleted, DiaryApi,
    DiaryContext, DiaryEdit, DrawingError, DrawingSaved, DrawingsApi, FetchTransport, FichaApi,
    FileItem, FileList, FileUpload, FilesApi, FlowOutcome, GroupApi, GroupChange, GroupContext,
    GroupRead, GuideApi, GuideError, GuideFile, HooksRead, ImageCache, LinkAdd, LinkResult, Loaded,
    MasterTables, MembersRead, MesasApi, NameCache, NotOpened, NotesRead, OpenTarget, Opened,
    PortraitUpload, PreferencesApi, QuickNotesRead, ReleasedRead, Remote, RosterApi, RosterContext,
    RosterEdit, RosterRead, RosterWrite, SaveApi, SessionStorage, SessionsRead, SharedCombat,
    SharedCombatsApi, SheetAction, SheetApi, SheetRead, ShieldApi, ShieldContext, ShieldGroupRead,
    TableApi, TableCombat, TableCreaturesApi, TableDrawing, TableFileEdit, TableFileItem,
    TableFilesApi, TableFilesContext, TableFilesRead, TableOpened, TablePlayer, Target, TextField,
    UploadResult, VariantFields, WholeDrawing, XpSave,
};
use web_sys::{Document, Storage, Window};

use crate::group::GroupSessionApi;
use crate::ids;
use crate::table::TableSessionApi;
use crate::tables;
use crate::tables::SessionApi;

/// O `localStorage` do navegador como armazenamento da sessão, na chave e no texto do `supabase-js`
/// do site atual (R26). Negado (modo privado, armazenamento bloqueado): ler dá nada e gravar não faz nada.
#[derive(Debug, Clone, Copy, Default)]
pub struct BrowserStorage;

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
pub fn now_ms() -> i64 {
    js_sys::Date::now() as i64
}

/// A janela do navegador.
pub fn window() -> Option<Window> {
    web_sys::window()
}

/// O documento da página.
pub fn document() -> Option<Document> {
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

/// O cliente do Supabase com a configuração da página, ou nada sem ela.
pub fn client() -> Option<Client<FetchTransport>> {
    Some(Client::new(config()?, FetchTransport))
}

// ------------------------------------------------------------ o BrowserApi das telas

/// O [`MesasApi`] (e as outras APIs das telas) do navegador: a sessão do `localStorage` e o `fetch`, com a
/// configuração que o gerador gravou no `<head>`. As telas (módulos sem Leptos, de quem as desenha) o recebem
/// pronto e não conhecem o Supabase; as entradas dos pacotes chamam as telas com este valor.
#[derive(Debug)]
pub struct BrowserApi {
    auth: Auth<BrowserStorage>,
    client: Client<FetchTransport>,
    admin_read: Cell<u32>,
    /// Os nomes das contas já lidos pela mesa (o `CACHE_NOMES`), enquanto a página vive.
    names: RefCell<NameCache>,
    /// As URLs assinadas dos retratos já lidas pelo Grupo (o `CACHE_URL`), enquanto a página vive.
    images: RefCell<ImageCache>,
}

/// O [`MesasApi`] da página, ou nada quando o site foi montado sem o projeto configurado.
#[must_use]
pub fn mesas_api() -> Option<BrowserApi> {
    Some(BrowserApi {
        auth: Auth::new(BrowserStorage),
        client: client()?,
        admin_read: Cell::new(0),
        names: RefCell::new(NameCache::new()),
        images: RefCell::new(ImageCache::new()),
    })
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
    pub fn session_key(&self) -> String {
        centelha_supabase::storage_key(self.client.config())
    }

    /// O `GroupSessionApi` desta sessão do navegador: a aba Grupo, com os nomes e os retratos guardados.
    fn group_api(&self) -> GroupSessionApi<'_, FetchTransport, BrowserStorage> {
        GroupSessionApi::new(&self.auth, &self.client, now_ms, &self.names, &self.images)
    }

    /// O `SessionApi` desta sessão do navegador (o mesmo que o teste usa com transporte de mentira).
    fn session_api(&self) -> SessionApi<'_, FetchTransport, BrowserStorage> {
        SessionApi::new(&self.auth, &self.client, now_ms)
    }

    fn table_api(&self) -> TableSessionApi<'_, FetchTransport, BrowserStorage> {
        TableSessionApi::new(&self.auth, &self.client, now_ms, &self.names)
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

/// O [`CombatsApi`] dos combates da mesa (tarefa 145, F6a): a mesma sessão e o mesmo `fetch`.
impl CombatsApi for BrowserApi {
    async fn combats(&self, table_id: &str) -> Remote<Result<Vec<TableCombat>, String>> {
        self.session_api().combats(table_id).await
    }

    async fn end_combat(&self, combat_id: &str, end: bool) -> Remote<Result<(), String>> {
        self.session_api().end_combat(combat_id, end).await
    }

    async fn show_combat(&self, combat_id: &str, name: Option<&str>) -> Remote<Result<(), String>> {
        self.session_api().show_combat(combat_id, name).await
    }

    async fn new_combat(
        &self,
        table_id: &str,
        name: &str,
        text: &str,
    ) -> Remote<Result<String, NotOpened>> {
        self.session_api().new_combat(table_id, name, text).await
    }
}

/// O [`DrawingsApi`] dos mapas do Mestre (ADR 0023).
impl DrawingsApi for BrowserApi {
    async fn drawings(&self, table_id: &str) -> Remote<Result<Vec<TableDrawing>, DrawingError>> {
        self.session_api().drawings(table_id).await
    }

    async fn drawing(&self, drawing_id: &str) -> Remote<Result<WholeDrawing, DrawingError>> {
        self.session_api().drawing(drawing_id).await
    }

    async fn create_drawing(
        &self,
        table_id: &str,
        id: &str,
        name: &str,
        text: &str,
    ) -> Remote<Result<TableDrawing, DrawingError>> {
        let api = self.session_api();
        api.create_drawing(table_id, id, name, text).await
    }

    async fn save_drawing(
        &self,
        drawing_id: &str,
        version: i64,
        text: &str,
    ) -> Remote<Result<DrawingSaved, DrawingError>> {
        let api = self.session_api();
        api.save_drawing(drawing_id, version, text).await
    }

    async fn rename_drawing(
        &self,
        drawing_id: &str,
        name: &str,
    ) -> Remote<Result<(), DrawingError>> {
        self.session_api().rename_drawing(drawing_id, name).await
    }

    async fn delete_drawing(&self, drawing_id: &str) -> Remote<Result<(), DrawingError>> {
        self.session_api().delete_drawing(drawing_id).await
    }

    async fn new_drawn_combat(
        &self,
        table_id: &str,
        name: &str,
        text: &str,
    ) -> Remote<Result<String, NotOpened>> {
        let api = self.session_api();
        api.new_drawn_combat(table_id, name, text).await
    }
}

/// O [`GuideApi`] da imagem por baixo desses mapas.
impl GuideApi for BrowserApi {
    async fn send_guide(
        &self,
        table_id: &str,
        file: &str,
        bytes: &[u8],
    ) -> Remote<Result<(), GuideError>> {
        self.session_api().send_guide(table_id, file, bytes).await
    }

    async fn read_guide(&self, table_id: &str, file: &str) -> Remote<Result<Vec<u8>, GuideError>> {
        self.session_api().read_guide(table_id, file).await
    }

    async fn guides(&self, table_id: &str) -> Remote<Result<Vec<GuideFile>, GuideError>> {
        self.session_api().guides(table_id).await
    }

    async fn delete_guide(&self, table_id: &str, file: &str) -> Remote<Result<(), GuideError>> {
        self.session_api().delete_guide(table_id, file).await
    }
}

/// O [`SharedCombatsApi`] da aba Grupo (tarefa 145, F6b).
impl SharedCombatsApi for BrowserApi {
    async fn shared_combats(&self, table_id: &str) -> Remote<Result<Vec<SharedCombat>, String>> {
        self.session_api().shared_combats(table_id).await
    }
}

/// O [`ShieldApi`] do Escudo do mestre (F8, tarefa 102): a mesma sessão e o mesmo `fetch`.
impl ShieldApi for BrowserApi {
    async fn group(&self, ctx: &ShieldContext) -> Remote<ShieldGroupRead> {
        self.session_api().group(ctx).await
    }

    async fn hooks(&self, ctx: &ShieldContext) -> Remote<HooksRead> {
        self.session_api().hooks(ctx).await
    }

    async fn quick_notes(&self, ctx: &ShieldContext) -> Remote<QuickNotesRead> {
        self.session_api().quick_notes(ctx).await
    }

    async fn released(&self, ctx: &ShieldContext) -> Remote<ReleasedRead> {
        self.session_api().released(ctx).await
    }

    async fn save_reveal(
        &self,
        ctx: &ShieldContext,
        reveal: &serde_json::Value,
    ) -> Remote<Result<(), String>> {
        self.session_api().save_reveal(ctx, reveal).await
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

/// O [`TableCreaturesApi`] do "Adicionar à Mesa" do bestiário (tarefa 108): a mesma sessão e o mesmo `fetch`.
impl TableCreaturesApi for BrowserApi {
    async fn master_tables(&self, creature_id: &str) -> Remote<MasterTables> {
        self.session_api().master_tables(creature_id).await
    }

    async fn save_creature_tables(
        &self,
        creature_id: &str,
        add: &[&str],
        remove: &[&str],
    ) -> Remote<Result<(), String>> {
        self.session_api()
            .save_creature_tables(creature_id, add, remove)
            .await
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

/// O dano de `personagem/` (ADR 0021, item 8).
impl centelha_supabase::HarmApi for BrowserApi {
    async fn read_harm(
        &self,
        character_id: &str,
    ) -> Remote<Result<centelha_supabase::HarmRow, String>> {
        self.session_api().read_harm(character_id).await
    }

    async fn save_harm(
        &self,
        character_id: &str,
        marks: centelha_supabase::HarmRow,
    ) -> Remote<Result<centelha_supabase::HarmRow, String>> {
        self.session_api().save_harm(character_id, marks).await
    }
}

/// O Desgaste de `personagem/` (G024).
impl centelha_supabase::StrainApi for BrowserApi {
    async fn read_strain(&self, character_id: &str) -> Option<u32> {
        self.session_api().read_strain(character_id).await
    }

    async fn save_strain(&self, character_id: &str, degree: u32) -> Remote<Result<u32, String>> {
        self.session_api().save_strain(character_id, degree).await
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

/// O [`AccountApi`] de `conta/` (F2, tarefa 106): a mesma sessão e o mesmo `fetch`.
impl AccountApi for BrowserApi {
    async fn read_account(&self) -> AccountRead {
        self.session_api().read_account().await
    }

    async fn delete_my_account(&self, user_id: &str) -> Deleted {
        self.session_api().delete_my_account(user_id).await
    }

    async fn sign_out_if_current(&self, user_id: &str) {
        self.session_api().sign_out_if_current(user_id).await;
    }
}

/// O [`AdminApi`] de `admin/` (F11, tarefa 106).
impl AdminApi for BrowserApi {
    async fn read_admin(&self) -> AdminRead {
        let read = self.admin_read.get() + 1;
        self.admin_read.set(read);
        let result = self.session_api().read_admin().await;
        if self.admin_read.get() == read {
            result
        } else {
            AdminRead::Superseded
        }
    }

    async fn delete_account(&self, user_id: &str) -> Deleted {
        self.session_api().delete_account(user_id).await
    }

    async fn set_admin(
        &self,
        actor: &str,
        user_id: &str,
        admin: bool,
    ) -> centelha_supabase::AdminSet {
        self.session_api().set_admin(actor, user_id, admin).await
    }
}

/// O [`PreferencesApi`] de `configuracoes/` (tarefa 105): a mesma sessão e o mesmo `fetch`.
impl PreferencesApi for BrowserApi {
    async fn read_config(&self) -> ConfigRead {
        crate::preferences::read_config(&self.auth, &self.client, now_ms()).await
    }

    async fn save_config(
        &self,
        owner: &str,
        config: &serde_json::Map<String, serde_json::Value>,
    ) -> ConfigSaved {
        crate::preferences::save_config(&self.auth, &self.client, now_ms(), owner, config).await
    }
}
