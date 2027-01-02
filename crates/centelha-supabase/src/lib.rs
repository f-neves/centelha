//! Cliente tipado do Supabase do jogo (o mesmo banco do site atual, R2).
//!
//! Lê (`select` em tabelas e views do PostgREST e as funções `stable` que o site
//! chama, `eh_admin` e `grupo_visivel`) e grava a ficha do jogador em
//! `personagens` ([`Client::insert_character`], [`Client::update_character`]),
//! como o site atual. O pedido é montado como dado ([`Request`]) e enviado por
//! um [`Transport`]: o `fetch` do navegador no WebAssembly (`FetchTransport`), o
//! `reqwest` no nativo (`ReqwestTransport`), ou respostas gravadas nos testes.
//!
//! Regras:
//! - a URL e a chave `anon` chegam num [`Config`] montado por quem usa o
//!   crate; nenhuma das duas fica no código;
//! - toda leitura de tabela, view ou função pede um [`Session`]; sem sessão,
//!   só se lê o que é [`PublicRelation`] (`migracoes`). Dado de mesa nunca
//!   depende do acesso `anon`:
//!
//! ```compile_fail
//! # use centelha_supabase::{Client, Select, Table, Transport};
//! # async fn f<T: Transport>(c: &Client<T>) {
//! // a mesa não é relação pública: sem sessão, não compila
//! let _ = c.select_public(&Select::<Table>::new()).await;
//! # }
//! ```
//!
//! ```
//! # use centelha_supabase::{Client, Migration, Select, Session, Table, Transport};
//! # async fn f<T: Transport>(c: &Client<T>, s: &Session) {
//! let _ = c.select_public(&Select::<Migration>::new()).await;
//! let _ = c.select(s, &Select::<Table>::new().columns("id, nome")).await;
//! # }
//! ```
//!
//! - admin é só quem a `eh_admin` aprova, e qualquer falha é não admin
//!   ([`Client::is_admin`], R22);
//! - a sessão é a que o `supabase-js` do site atual guarda no `localStorage`
//!   (R26): [`Auth`] a lê, a renova e a grava no mesmo formato, por um
//!   [`SessionStorage`] que quem usa entrega (o crate não toca no navegador);
//!   sem sessão, não há acesso (R22). Ver [`session`](Auth).

// Etapa 3 dos lints (ADR 0008): o grupo `pedantic` do clippy vale neste crate,
// com as quatro lints que a ADR deixa de fora. O grupo é ligado aqui porque o
// `[lints] workspace = true` do Cargo.toml não aceita acréscimo por crate.
#![deny(clippy::pedantic)]
#![allow(
    clippy::module_name_repetitions,
    clippy::missing_errors_doc,
    clippy::must_use_candidate,
    clippy::return_self_not_must_use
)]

mod account_page;
mod character_files;
mod character_page;
mod character_save;
mod client;
mod config;
mod creatures_page;
mod diary_page;
mod error;
mod flow;
mod group;
mod group_page;
mod group_text;
mod harm;
mod http;
mod js_number;
mod mutation;
mod preferences;
mod query;
mod retry;
mod rows;
mod session;
mod shield_page;
mod storage;
mod strain;
mod table_combats;
mod table_creatures;
mod table_drawings;
mod table_files_page;
mod table_guides;
mod table_open;
mod table_rpc;
mod tables_page;
mod transport;
mod write;

pub use harm::{
    HARM_REFUSED_TEXT, HarmApi, HarmRow, harm_error_text, harm_query, set_harm_mutation,
};
pub use js_number::js_number_text;
pub use shield_page::{
    CHARACTER_DEFAULT_NAME as SHIELD_CHARACTER_DEFAULT_NAME, CreaturesVisible, FilesVisible,
    GM_COMPENDIUM_ID_COLUMN, GM_COMPENDIUM_TABLE, GmCompendiumEntry, GmCompendiumVisible,
    HOOKS_OLD_DATABASE_TEXT, HookItem, HooksRead, LastSessionRow, NO_CHARACTERS_TEXT,
    NO_HOOKS_TEXT, NO_NOTES_TEXT, NOTE_CUT, NOTE_DEFAULT_TITLE, NextScene, NotesVisible, QuickNote,
    QuickNoteRow, QuickNotesRead, Released, ReleasedQueries, ReleasedRead, Reveal, RevealForm,
    SessionsVisible, ShieldApi, ShieldCharacter, ShieldContext, ShieldGroupRead, VisibleFlag,
    hooks_query, last_session_query, note_excerpt, quick_notes_query, released_queries,
    reveal_default, shield_characters_query,
};
pub use strain::{
    STRAIN_REFUSED_TEXT, StrainApi, StrainRow, set_strain_mutation, strain_error_text, strain_query,
};

pub use account_page::{
    AccountApi, AccountRead, AdminApi, AdminRead, AdminSet, DELETE_ACCOUNT_OK,
    DELETE_ACCOUNT_TITLE, DELETE_MY_AGAIN_OK, DELETE_MY_AGAIN_TEXT, DELETE_MY_AGAIN_TITLE,
    DELETE_MY_OK, DELETE_MY_TEXT, DELETE_MY_TITLE, Deleted, LAST_ADMIN_TEXT, MAKE_ADMIN,
    OTHER_ACCOUNT_TEXT, OTHER_ADMIN_TEXT, OWN_ADMIN_TEXT, OWNER_TEXT, REMOVE_ADMIN,
    account_error_text, accounts_error_text, delete_account_text, set_admin_error_text,
    set_admin_text,
};
pub use character_files::{
    AttachmentUpload, EMPTY_FILES_TEXT, FILES_BUCKET, FileItem, FileKind, FileList, FilesApi,
    INVALID_LINK_TEXT, INVALID_LINK_TITLE, LINK_LABEL, LinkAdd, PageFile, PortraitPosition,
    PortraitStyle, PortraitUpload, Remote, SIGNED_SECONDS, attachment_path, file_items,
    files_query, portrait_path, safe_link,
};
pub use character_page::{
    BACK_TO_LIST_TEXT, BACK_TO_TABLE_TEXT, CRUMBS_ROOT_TEXT, CharacterView, Crumb, DEFAULT_NAME,
    DRAFT, FichaApi, LIST_PAGE, Link, NO_CHARACTER_TEXT, NOT_FOUND_TEXT, Opened, PageCharacter,
    PageTable, PageXp, STANDALONE_TABLE_TEXT, Target, Texts, WAITING_XP_TEXT, character_link,
    character_query, character_view, create_error_text, load_error_text, new_character_mutation,
    table_query, xp_query,
};
pub use character_save::{
    FlowButton, FlowKind, FlowOutcome, OVER_BUDGET_OK, OVER_BUDGET_TITLE, RETURN_PROMPT_LABEL,
    RETURN_PROMPT_MESSAGE, RETURN_PROMPT_OK, RETURN_PROMPT_PLACEHOLDER, RETURN_PROMPT_TITLE,
    SAVED_LABEL, SAVED_LABEL_MS, SaveApi, TextField, XP_RELOAD_MS, XP_SAVED_TEXT, XpSave,
    flow_buttons, iso_from_ms, js_parse_int, over_budget, over_budget_text, sheet_update_mutation,
};
pub use client::Client;
pub use config::{Config, Session};
pub use creatures_page::{
    CLEAR_OK, CLEAR_TEXT, CLEAR_TITLE, EMPTY_ROSTER_MASTER, EMPTY_ROSTER_PLAYER, MIGRATION_11_TEXT,
    MIGRATION_14_TEXT, NO_GROUP_TEXT, NOTES_DEBOUNCE_MS, REMOVE_OK as ROSTER_REMOVE_OK,
    REMOVE_TEXT as ROSTER_REMOVE_TEXT, REMOVE_TITLE as ROSTER_REMOVE_TITLE, RosterApi,
    RosterContext, RosterEdit, RosterRead, RosterRow, RosterWrite, VariantFields, VisionRow,
    add_creature_row_mutation, old_database as roster_old_database, roster_delete_mutation,
    roster_error_text, roster_fallback_query, roster_notes_mutation, roster_query,
    roster_visible_mutation, variant_clear_mutation, variant_data, variant_save_mutation,
    vision_query, without_migration_14,
};
pub use diary_page::{
    Created, DELETE_NOTE_TEXT, DELETE_NOTE_TITLE, DELETE_OK, DELETE_SESSION_TEXT,
    DELETE_SESSION_TITLE, DIARY_DEBOUNCE_MS, DIARY_SAVED_MS, DiaryApi, DiaryContext, DiaryEdit,
    DiaryNoteRow, DiarySessionRow, EMPTY_NOTES_MASTER, EMPTY_NOTES_PLAYER, EMPTY_SESSIONS_MASTER,
    EMPTY_SESSIONS_PLAYER, MasterNote, MasterSession, NEW_NOTE_TITLE, NO_SUMMARY_TEXT,
    NO_TITLE_TEXT, NotesRead, PlayerNote, PlayerSession, SESSIONS_WHAT, SessionNumber,
    SessionsRead, delete_note_mutation, delete_session_mutation, diary_error_text, format_date,
    last_number_query, new_note_mutation, new_session_mutation, next_number, note_update_mutation,
    note_visible_mutation, notes_query, notes_view, old_database, session_update_mutation,
    session_value, session_visible_mutation, sessions_query, sessions_view,
};
pub use error::Error;
pub use flow::{
    SheetAction, flow_error_text, set_xp_mutation, sheet_action_mutation, xp_from_input,
};
pub use group::{
    assign_sheet_mutation, claim_sheet_mutation, create_slot_mutation, delete_character_mutation,
    regenerate_slot_code_mutation, release_sheet_mutation, remove_member_mutation,
    set_creation_limits_mutation, set_member_role_mutation, set_record_strikes_mutation,
    set_reveal_mutation, set_starting_xp_mutation,
};
pub use group_page::{
    Badge, ChangeError, DEFAULT_PLAYER, EMPTY_MASTER_TEXT, EMPTY_PLAYER_TEXT, GROUP_DEFAULT_NAME,
    GroupAction, GroupApi, GroupBody, GroupCard, GroupChange, GroupCharacter, GroupContext,
    GroupPassive, GroupRead, GroupSummary, ImageCache, MemberItem, MemberRow, MemberSheetRow,
    MembersRead, NO_NAME_MEMBER, OUTSIDE_HINT_NONE, OUTSIDE_HINT_SOME, OUTSIDE_TITLE, OutsideCard,
    OverviewRow, PassivesRow, PassivesTable, RELEASE_SLOT_LABEL, Who, group_cards,
    group_characters_fallback_query, group_characters_query, member_sheets_query, members_query,
    outside_cards, overview_rows, passives_table, physical_notice, waiting_text,
};
pub use group_text::{
    claim_sheet_error_text, create_slot_error_text, delete_character_refused_text,
    record_strikes_error_text, set_reveal_error_text, starting_xp_error_text,
};
pub use http::{Lock, Method, Request, Response, Transport, within};
pub use mutation::{Count, Mutation, UpsertOptions, Written};
pub use preferences::{
    AccountConfig, ConfigRead, ConfigRow, ConfigSaved, PreferencesApi, account_config,
    config_mutation, config_query,
};
pub use query::{Direction, PublicRelation, Relation, Select};
pub use rows::{
    Account, Attachment, Character, CharacterStatus, CharacterXp, Clock, MemberRole, Migration,
    PartyMember, PlaySession, Profile, Table, TableCreature, TableMember, TableNote,
};
pub use session::{
    Auth, AuthError, AuthErrorKind, EXPIRY_MARGIN_MS, LoginCodeProblem, LoginLinkProblem,
    MemoryStorage, NoSession, REFRESH_FAILURE_COOLDOWN_MS, RENEW_MS, SessionStorage, SignOutError,
    Stored, StoredSession, UrlOutcome, classify_login_code_error, classify_login_link_error,
    code_is_plausible, has_expired, login_code_message, login_link_message,
    login_link_sent_message, login_link_url_error, parse_stored, parse_url_params, refresh_request,
    sign_in_with_otp_request, sign_out_request, storage_key, user_request, verify_otp_request,
};
pub use session::{
    PASSWORD_MIN_LENGTH, PasswordProblem, classify_password_error, password_sign_in_message,
    set_password_message, sign_in_with_password_request, update_password_request,
};
pub use session::{
    SIGN_UP_REGISTERED_TEXT, SignUp, SignUpProblem, classify_sign_up_error, sign_up_message,
    sign_up_request, sign_up_sent_message,
};
pub use storage::{
    Bucket, FileUpload, SignedUrl, StorageError, StorageErrorKind, Uploaded, public_url,
    public_url_unchecked, remove_request, signed_url_request, signed_urls_request, upload_request,
    validate_path,
};
pub use table_combats::{
    CombatMap, CombatsApi, NotOpened, SharedCombat, SharedCombatsApi, Shown, StoredMap,
    TableCombat, combats_error_text, end_combat_mutation, new_combat_request, read_new_combat,
    shared_combats_mutation, show_combat_mutation, store_map_mutation, stored_maps_query,
    table_combats_mutation,
};
pub use table_creatures::{
    ConfirmNotice, MasterTables, Notice, TableCreaturesApi, TableRef, accounts_off_notice,
    add_creature_mutation, creature_tables_query, game_master_tables, game_master_tables_query,
    is_duplicate_error, load_tables_error_text, no_tables_notice, order_table_refs, order_tables,
    remove_creature_mutation, sign_in_prompt, sign_in_url,
};
pub use table_drawings::{
    DRAWING_NAME_MAX, DrawingError, DrawingFault, DrawingSaved, DrawingsApi, TableDrawing,
    WholeDrawing, create_drawing_mutation, delete_drawing_mutation, drawing_name,
    keep_map_mutation, read_drawing_mutation, rename_drawing_mutation, save_drawing_mutation,
    table_drawings_mutation,
};
pub use table_files_page::{
    EMPTY_FILES_MASTER, EMPTY_FILES_PLAYER, HANDOUT_CATEGORY, LINK_COLUMN_MISSING_TEXT, LinkResult,
    NO_PLAYER_NAME, NameRow, OPEN_SECONDS, OpenTarget, PlayerRow, REMOVE_OK, REMOVE_TEXT,
    REMOVE_TITLE, TableFileEdit, TableFileItem, TableFileRow, TableFilesApi, TableFilesContext,
    TableFilesRead, TablePlayer, UploadResult, delete_file_mutation, file_targets_mutation,
    file_visible_mutation, names_query, per_player_label, players_query, players_view,
    register_file_mutation, register_link_mutation, table_file_path, table_files_query,
    table_files_view,
};
pub use table_guides::{
    GUIDE_BYTES_MAX, GuideApi, GuideError, GuideFault, GuideFile, reserve_guide_mutation,
};
pub use table_open::{
    MASTER_TEXT, NO_TABLE_TEXT, NOT_FOUND_TEXT as TABLE_NOT_FOUND_TEXT, NameCache,
    NameRow as ProfileNameRow, OpenTableRow, OpenedTable, PLAYER_TAB, PLAYER_TEXT, RoleRow,
    TABLE_TABS, TabLink, TableApi, TableOpened, TableTab, dialogs as table_dialogs,
    edit_table_mutation, edited_name, error_text as table_error_text, my_role_query,
    names_query as profile_names_query, open_table_query, opened_table, table_id_from_query,
    table_tab, text_content,
};
pub use table_rpc::{
    create_table_mutation, delete_account_mutation, delete_my_account_mutation,
    join_table_mutation, list_accounts_mutation, regenerate_invite_code_mutation,
};
pub use tables_page::{
    ActionResult, BLANK_CHARACTER_NAME, CHARACTER_PAGE, CREATING_CHARACTER_TEXT,
    CREATING_TABLE_TEXT, CharacterCard, EMPTY_CHARACTERS, EMPTY_TABLES, GROUP_PAGE,
    JOINING_TABLE_TEXT, Lists, Loaded, MesasApi, MyCharacter, MyMembership, MyTable, NO_NAME_TEXT,
    NamedTable, PORTRAIT_SECONDS, STANDALONE_TEXT, SheetApi, SheetRead, SheetRow, TAB_KEY,
    TABLE_PAGE, TableCard, TableRole, blank_character_mutation, character_cards,
    character_sheet_query, characters_error_text, create_character_error_text,
    create_table_error_text, join_table_error_text, js_trim, my_characters_query,
    my_memberships_query, portrait_paths, sheet_error_text, sheet_or_empty, tab_count, table_cards,
    tables_error_text,
};
#[cfg(target_arch = "wasm32")]
pub use transport::FetchTransport;
#[cfg(not(target_arch = "wasm32"))]
pub use transport::ReqwestTransport;
pub use transport::js_error_text;
pub use write::{CharacterUpdate, NewCharacter, character_concept, character_name, js_json};
