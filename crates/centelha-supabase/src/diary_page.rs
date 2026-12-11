//! O Diário da mesa (`mesa/diario.astro` do site atual, tarefa 093, F10): as sessões e as anotações avulsas, a
//! leitura, as escritas que a página faz e os textos, em dados (a tela é de quem a desenha).
//!
//! O que a página lê e escreve (fonte `05ec83bc`):
//!
//! | o quê | chamada do site atual | aqui |
//! |---|---|---|
//! | as sessões | `from('mesa_sessoes').select('*').eq('mesa_id', id).order('numero', { ascending: false })` | [`sessions_query`] |
//! | as notas | `from('mesa_notas').select('*').eq('mesa_id', id).order('ordem').order('criado_em')` | [`notes_query`] |
//! | o número da sessão nova | `select('numero').eq('mesa_id', id).order('numero', { ascending: false }).limit(1)` | [`last_number_query`] |
//! | sessão nova | `insert({ mesa_id, numero, titulo: '', data: hoje })` | [`new_session_mutation`] |
//! | editar um campo da sessão | `update({ [campo]: valor }).eq('id', id)` | [`session_update_mutation`], [`session_value`] |
//! | publicar o resumo | `update({ visivel_jogadores }).eq('id', id)` | [`session_visible_mutation`] |
//! | excluir a sessão | `delete().eq('id', id)` | [`delete_session_mutation`] |
//! | nota nova, editar, compartilhar, excluir | `insert({ mesa_id, titulo: 'Nova nota', corpo: '', visivel_jogadores: false })`, `update`, `delete` | [`new_note_mutation`], [`note_update_mutation`], [`note_visible_mutation`], [`delete_note_mutation`] |
//!
//! Como na página, o que falha ao **editar** (campo, publicar, excluir) não avisa ninguém: o `error` nunca é lido.
//! Só a sessão nova e a nota nova mostram `Erro: ...`, e só a leitura das sessões e a das notas escrevem o erro
//! no lugar da lista.
//!
//! Paridade: `tests/parity/diary-page.json`, de `tools/parity/diary-page.mjs`, que executa o `<script>` do
//! `diario.astro` de verdade (com `autoSalvar` e `bancoAntigo` do `mesa-core.ts`, cortados do arquivo da fonte) contra o
//! `postgrest-js` real.

use serde::Deserialize;
use serde_json::{Value, json};

use crate::character_save::js_parse_int;
use crate::client::Client;
use crate::config::Session;
use crate::group_text::message;
use crate::http::Transport;
use crate::mutation::Mutation;
use crate::query::{Direction, Relation, Select};
use crate::shield_page::{GM_COMPENDIUM_ID_COLUMN, GM_COMPENDIUM_TABLE};
use crate::{Error, Remote};

/// Quem abriu o Diário.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiaryContext {
    pub table_id: String,
    pub is_master: bool,
}

/// A linha de `mesa_sessoes` (`select('*')`), tolerante a campo nulo ou ausente.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct DiarySessionRow {
    #[serde(default)]
    pub id: String,
    #[serde(rename = "numero", default)]
    pub number: Option<i64>,
    #[serde(rename = "titulo", default)]
    pub title: Option<String>,
    #[serde(rename = "data", default)]
    pub date: Option<String>,
    #[serde(rename = "resumo", default)]
    pub summary: Option<String>,
    #[serde(rename = "notas", default)]
    pub notes: Option<String>,
    #[serde(rename = "ganchos", default)]
    pub hooks: Option<String>,
    #[serde(default)]
    pub xp: Option<i64>,
    #[serde(rename = "visivel_jogadores", default)]
    pub visible_to_players: Option<bool>,
}

/// A linha de `mesa_notas` (`select('*')`).
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct DiaryNoteRow {
    #[serde(default)]
    pub id: String,
    #[serde(rename = "titulo", default)]
    pub title: Option<String>,
    #[serde(rename = "corpo", default)]
    pub body: Option<String>,
    #[serde(rename = "visivel_jogadores", default)]
    pub visible_to_players: Option<bool>,
}

/// `{ numero }` da consulta do número novo.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct SessionNumber {
    #[serde(rename = "numero", default)]
    pub number: Option<i64>,
}

impl Relation for DiarySessionRow {
    const NAME: &'static str = "mesa_sessoes";
}
impl Relation for DiaryNoteRow {
    const NAME: &'static str = "mesa_notas";
}
impl Relation for SessionNumber {
    const NAME: &'static str = "mesa_sessoes";
}

// ------------------------------------------------------------ os pedidos

/// As sessões da mesa, da mais nova à mais antiga.
pub fn sessions_query(table_id: &str) -> Select<DiarySessionRow> {
    Select::new()
        .eq("mesa_id", table_id)
        .order("numero", Direction::Descending)
}

/// As anotações, pela ordem e depois pela criação.
pub fn notes_query(table_id: &str) -> Select<DiaryNoteRow> {
    Select::new()
        .eq("mesa_id", table_id)
        .order("ordem", Direction::Ascending)
        .order("criado_em", Direction::Ascending)
}

/// O maior número de sessão da mesa (uma linha).
pub fn last_number_query(table_id: &str) -> Select<SessionNumber> {
    Select::new()
        .columns("numero")
        .eq("mesa_id", table_id)
        .order("numero", Direction::Descending)
        .limit(1)
}

/// O que um campo da sessão grava (`xp` é o inteiro de `parseInt(v, 10) || 0`, `data` vazio é `null`, o resto é o
/// texto como está).
pub fn session_value(key: &str, typed: &str) -> Value {
    match key {
        "xp" => json!(js_parse_int(typed).unwrap_or(0)),
        "data" if typed.is_empty() => Value::Null,
        _ => json!(typed),
    }
}

/// `insert({ mesa_id, numero, titulo: '', data: hoje })`: a sessão nova (`today` é `AAAA-MM-DD`).
pub fn new_session_mutation(table_id: &str, number: i64, today: &str) -> Mutation {
    Mutation::insert(
        "mesa_sessoes",
        json!({ "mesa_id": table_id, "numero": number, "titulo": "", "data": today }),
    )
}

/// O número da sessão nova: `((data || [])[0]?.numero || 0) + 1`.
pub fn next_number(last: &[SessionNumber]) -> i64 {
    last.first().and_then(|r| r.number).unwrap_or(0) + 1
}

/// `update({ [campo]: valor }).eq('id', id)`: um campo da sessão como o mestre o digitou.
pub fn session_update_mutation(session_id: &str, key: &str, typed: &str) -> Mutation {
    Mutation::update("mesa_sessoes", json!({ key: session_value(key, typed) })).eq("id", session_id)
}

/// `update({ visivel_jogadores: on }).eq('id', id)`.
pub fn session_visible_mutation(session_id: &str, on: bool) -> Mutation {
    Mutation::update("mesa_sessoes", json!({ "visivel_jogadores": on })).eq("id", session_id)
}

/// `delete().eq('id', id)`.
pub fn delete_session_mutation(session_id: &str) -> Mutation {
    Mutation::delete("mesa_sessoes").eq("id", session_id)
}

/// `insert({ mesa_id, titulo: 'Nova nota', corpo: '', visivel_jogadores: false })`.
pub fn new_note_mutation(table_id: &str) -> Mutation {
    Mutation::insert(
        "mesa_notas",
        json!({ "mesa_id": table_id, "titulo": NEW_NOTE_TITLE, "corpo": "", "visivel_jogadores": false }),
    )
}

/// `update({ [campo]: v }).eq('id', id)`: `titulo` ou `corpo` da nota, como foi digitado.
pub fn note_update_mutation(note_id: &str, key: &str, typed: &str) -> Mutation {
    Mutation::update("mesa_notas", json!({ key: typed })).eq("id", note_id)
}

/// `update({ visivel_jogadores: on }).eq('id', id)`.
pub fn note_visible_mutation(note_id: &str, on: bool) -> Mutation {
    Mutation::update("mesa_notas", json!({ "visivel_jogadores": on })).eq("id", note_id)
}

/// `delete().eq('id', id)`.
pub fn delete_note_mutation(note_id: &str) -> Mutation {
    Mutation::delete("mesa_notas").eq("id", note_id)
}

// ------------------------------------------------------------ os textos

pub const SESSIONS_WHAT: &str = "O diário de sessões";
pub const EMPTY_SESSIONS_MASTER: &str = "Nenhuma sessão registrada. Uma entrada por noite de jogo: o que aconteceu, o que ficou pendurado.";
pub const EMPTY_SESSIONS_PLAYER: &str = "O mestre ainda não publicou nenhum resumo de sessão.";
pub const EMPTY_NOTES_MASTER: &str = "Sem notas. Aqui vale tudo que não é sessão: nomes de taberna, ideias soltas, o que perguntar ao jogador.";
pub const EMPTY_NOTES_PLAYER: &str = "O mestre ainda não compartilhou notas.";
pub const NO_SUMMARY_TEXT: &str = "(sem resumo)";
pub const NO_TITLE_TEXT: &str = "(sem título)";
pub const NEW_NOTE_TITLE: &str = "Nova nota";
pub const DELETE_SESSION_TITLE: &str = "Excluir sessão";
pub const DELETE_SESSION_TEXT: &str = "Excluir esta sessão do diário?";
pub const DELETE_NOTE_TITLE: &str = "Excluir nota";
pub const DELETE_NOTE_TEXT: &str = "Excluir esta nota?";
pub const DELETE_OK: &str = "Excluir";
/// O "Salvo" que some depois de `SAVED_LABEL_MS` do diário (`autoSalvar`, 1.100 ms) e o debounce dele.
pub const DIARY_SAVED_MS: u32 = 1100;
pub const DIARY_DEBOUNCE_MS: u32 = 700;

/// `'Erro: ' + error.message`.
pub fn diary_error_text(e: &Error) -> String {
    format!("Erro: {}", message(e))
}

/// `bancoAntigo` do `mesa-core.ts`, inteiro: `(column|relation).*(does not exist)` (o `.` não passa de uma quebra
/// de linha), ou um dos nomes de tabela e coluna que só existem depois das migrações (os dois do Códice do Mestre,
/// [`GM_COMPENDIUM_TABLE`] e [`GM_COMPENDIUM_ID_COLUMN`], entraram com a exceção da varredura, R27, ADR 0011).
pub fn old_database(message: &str) -> bool {
    let lower = message.to_ascii_lowercase();
    let line_break = |c: char| matches!(c, '\n' | '\r' | '\u{2028}' | '\u{2029}');
    for word in ["column", "relation"] {
        for (at, _) in lower.match_indices(word) {
            let rest = &lower[at + word.len()..];
            let line = rest.find(line_break).map_or(rest, |i| &rest[..i]);
            if line.contains("does not exist") {
                return true;
            }
        }
    }
    [
        GM_COMPENDIUM_TABLE,
        "mesa_sessoes",
        "mesa_relogios",
        "condicoes",
        GM_COMPENDIUM_ID_COLUMN,
    ]
    .iter()
    .any(|w| lower.contains(w))
}

// ------------------------------------------------------------ o que a tela recebe

/// A sessão como o mestre a edita.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MasterSession {
    pub id: String,
    pub number: String,
    pub title: String,
    pub date: String,
    pub xp: i64,
    pub summary: String,
    pub notes: String,
    pub hooks: String,
    pub published: bool,
}

/// A sessão como o jogador a lê.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlayerSession {
    /// `Sessão N` e, com título, ` · título`.
    pub heading: String,
    /// A data como a página a escreve (`dd/mm/aaaa`), se há data.
    pub date: Option<String>,
    /// O resumo, ou `(sem resumo)`.
    pub summary: String,
    /// `XP concedido: N`, quando há XP.
    pub xp_line: Option<String>,
}

/// A nota como o mestre a edita.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MasterNote {
    pub id: String,
    pub title: String,
    pub body: String,
    pub shared: bool,
}

/// A nota como o jogador a lê.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlayerNote {
    pub title: String,
    pub body: String,
}

/// A leitura das sessões.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SessionsRead {
    /// O banco não tem a tabela (antes da migração 11): o aviso com `SESSIONS_WHAT`.
    NoMigration,
    /// A leitura falhou: a mensagem crua.
    Failed(String),
    /// Nenhuma sessão: o texto do vazio.
    Empty(String),
    Master(Vec<MasterSession>),
    Player(Vec<PlayerSession>),
}

/// A leitura das notas.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NotesRead {
    Failed(String),
    Empty(String),
    Master(Vec<MasterNote>),
    Player(Vec<PlayerNote>),
}

fn text(v: Option<&String>) -> String {
    v.cloned().unwrap_or_default()
}

/// `new Date(d + 'T12:00:00').toLocaleDateString('pt-BR')` de `AAAA-MM-DD`: `dd/mm/aaaa`. O dia passa para o mês
/// seguinte quando o mês é mais curto (o V8 aceita de 1 a 31 em qualquer mês: `2026-02-30` é `02/03/2026`); o
/// que não é data vira o texto `Invalid Date` (o `toLocaleDateString` não lança).
pub fn format_date(date: &str) -> String {
    let parts: Vec<&str> = date.split('-').collect();
    if let [y, m, d] = parts.as_slice()
        && y.len() == 4
        && m.len() == 2
        && d.len() == 2
        && y.bytes()
            .chain(m.bytes())
            .chain(d.bytes())
            .all(|b| b.is_ascii_digit())
        && let (Ok(y), Ok(m), Ok(d)) = (y.parse::<i64>(), m.parse::<i64>(), d.parse::<i64>())
        && (1..=12).contains(&m)
        && (1..=31).contains(&d)
    {
        // dias desde 1970-01-01 (algoritmo civil de Howard Hinnant), e de volta com o dia já somado
        let yy = if m <= 2 { y - 1 } else { y };
        let era = yy.div_euclid(400);
        let yoe = yy - era * 400;
        let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
        let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
        let z = era * 146_097 + doe;
        let era = z.div_euclid(146_097);
        let doe = z - era * 146_097;
        let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
        let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
        let mp = (5 * doy + 2) / 153;
        let day = doy - (153 * mp + 2) / 5 + 1;
        let month = if mp < 10 { mp + 3 } else { mp - 9 };
        let year = yoe + era * 400 + i64::from(month <= 2);
        return format!("{day:02}/{month:02}/{year}");
    }
    "Invalid Date".to_owned()
}

/// A leitura das sessões, pura: o resultado do `select` e o papel.
pub fn sessions_view(rows: Result<Vec<DiarySessionRow>, Error>, is_master: bool) -> SessionsRead {
    let rows = match rows {
        Ok(rows) => rows,
        Err(e) => {
            let msg = message(&e).into_owned();
            return if old_database(&msg) {
                SessionsRead::NoMigration
            } else {
                SessionsRead::Failed(msg)
            };
        }
    };
    if rows.is_empty() {
        return SessionsRead::Empty(
            if is_master {
                EMPTY_SESSIONS_MASTER
            } else {
                EMPTY_SESSIONS_PLAYER
            }
            .to_owned(),
        );
    }
    let number = |s: &DiarySessionRow| {
        s.number
            .map_or_else(|| "null".to_owned(), |n| n.to_string())
    };
    if is_master {
        SessionsRead::Master(
            rows.iter()
                .map(|s| MasterSession {
                    id: s.id.clone(),
                    number: number(s),
                    title: text(s.title.as_ref()),
                    date: text(s.date.as_ref()),
                    xp: s.xp.unwrap_or(0),
                    summary: text(s.summary.as_ref()),
                    notes: text(s.notes.as_ref()),
                    hooks: text(s.hooks.as_ref()),
                    published: s.visible_to_players == Some(true),
                })
                .collect(),
        )
    } else {
        SessionsRead::Player(
            rows.iter()
                .map(|s| {
                    let title = text(s.title.as_ref());
                    PlayerSession {
                        heading: if title.is_empty() {
                            format!("Sessão {}", number(s))
                        } else {
                            format!("Sessão {} · {title}", number(s))
                        },
                        date: s.date.as_deref().filter(|d| !d.is_empty()).map(format_date),
                        summary: s
                            .summary
                            .clone()
                            .filter(|r| !r.is_empty())
                            .unwrap_or_else(|| NO_SUMMARY_TEXT.to_owned()),
                        xp_line: s
                            .xp
                            .filter(|x| *x != 0)
                            .map(|x| format!("XP concedido: {x}")),
                    }
                })
                .collect(),
        )
    }
}

/// A leitura das notas, pura.
pub fn notes_view(rows: Result<Vec<DiaryNoteRow>, Error>, is_master: bool) -> NotesRead {
    let rows = match rows {
        Ok(rows) => rows,
        Err(e) => return NotesRead::Failed(message(&e).into_owned()),
    };
    if rows.is_empty() {
        return NotesRead::Empty(
            if is_master {
                EMPTY_NOTES_MASTER
            } else {
                EMPTY_NOTES_PLAYER
            }
            .to_owned(),
        );
    }
    if is_master {
        NotesRead::Master(
            rows.iter()
                .map(|n| MasterNote {
                    id: n.id.clone(),
                    title: text(n.title.as_ref()),
                    body: text(n.body.as_ref()),
                    shared: n.visible_to_players == Some(true),
                })
                .collect(),
        )
    } else {
        NotesRead::Player(
            rows.iter()
                .map(|n| PlayerNote {
                    title: n
                        .title
                        .clone()
                        .filter(|t| !t.is_empty())
                        .unwrap_or_else(|| NO_TITLE_TEXT.to_owned()),
                    body: text(n.body.as_ref()),
                })
                .collect(),
        )
    }
}

// ------------------------------------------------------------ as chamadas

/// O que a sessão ou a nota nova deu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Created {
    Done,
    /// `Erro: ...`.
    Failed(String),
}

impl<T: Transport> Client<T> {
    /// A leitura das sessões, pronta para a tela.
    pub async fn read_diary_sessions(&self, session: &Session, ctx: &DiaryContext) -> SessionsRead {
        sessions_view(
            self.select(session, &sessions_query(&ctx.table_id)).await,
            ctx.is_master,
        )
    }

    /// A leitura das anotações avulsas, pronta para a tela.
    pub async fn read_diary_notes(&self, session: &Session, ctx: &DiaryContext) -> NotesRead {
        notes_view(
            self.select(session, &notes_query(&ctx.table_id)).await,
            ctx.is_master,
        )
    }

    /// "+ nova sessão": o número é o maior mais um (o erro dessa consulta não é lido: sem linha, é 1) e a data é
    /// a de hoje (`today`, `AAAA-MM-DD`, em UTC como o `toISOString` do site atual).
    pub async fn new_diary_session(
        &self,
        session: &Session,
        ctx: &DiaryContext,
        today: &str,
    ) -> Created {
        let last = self
            .select(session, &last_number_query(&ctx.table_id))
            .await
            .unwrap_or_default();
        created(
            self.write(
                session,
                &new_session_mutation(&ctx.table_id, next_number(&last), today),
            )
            .await,
        )
    }

    /// "+ nova nota".
    pub async fn new_diary_note(&self, session: &Session, ctx: &DiaryContext) -> Created {
        created(self.write(session, &new_note_mutation(&ctx.table_id)).await)
    }

    /// As edições (campo, publicar, compartilhar, excluir) não leem o `error`: a falha passa em silêncio, como
    /// na página.
    pub async fn write_quietly(&self, session: &Session, mutation: &Mutation) {
        let _ = self.write(session, mutation).await;
    }
}

fn created(r: Result<crate::Written, Error>) -> Created {
    match r {
        Ok(_) => Created::Done,
        Err(e) => Created::Failed(diary_error_text(&e)),
    }
}

/// O que a tela do Diário pede ao pacote da conta (o `centelha_conta_api::diary` o implementa com a sessão e o
/// cliente, e o teste com respostas de mentira). Nenhuma chamada lança.
pub trait DiaryApi {
    fn sessions(&self, ctx: &DiaryContext) -> impl Future<Output = Remote<SessionsRead>>;
    fn notes(&self, ctx: &DiaryContext) -> impl Future<Output = Remote<NotesRead>>;
    /// `today` é `new Date().toISOString().slice(0, 10)`.
    fn new_session(&self, ctx: &DiaryContext, today: &str)
    -> impl Future<Output = Remote<Created>>;
    fn new_note(&self, ctx: &DiaryContext) -> impl Future<Output = Remote<Created>>;
    /// Uma edição: grava e não avisa nada (a falha passa em silêncio).
    fn edit(&self, change: &DiaryEdit) -> impl Future<Output = Remote<()>>;
}

/// Uma edição que a página grava sem avisar.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DiaryEdit {
    /// Um campo da sessão (`titulo`, `data`, `xp`, `resumo`, `notas`, `ganchos`), como foi digitado.
    SessionField {
        id: String,
        key: String,
        typed: String,
    },
    SessionVisible {
        id: String,
        on: bool,
    },
    DeleteSession {
        id: String,
    },
    /// Um campo da nota (`titulo` ou `corpo`).
    NoteField {
        id: String,
        key: String,
        typed: String,
    },
    NoteVisible {
        id: String,
        on: bool,
    },
    DeleteNote {
        id: String,
    },
}

impl DiaryEdit {
    /// O pedido que a edição faz.
    pub fn mutation(&self) -> Mutation {
        match self {
            Self::SessionField { id, key, typed } => session_update_mutation(id, key, typed),
            Self::SessionVisible { id, on } => session_visible_mutation(id, *on),
            Self::DeleteSession { id } => delete_session_mutation(id),
            Self::NoteField { id, key, typed } => note_update_mutation(id, key, typed),
            Self::NoteVisible { id, on } => note_visible_mutation(id, *on),
            Self::DeleteNote { id } => delete_note_mutation(id),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_session_values_are_what_the_page_writes() {
        assert_eq!(session_value("xp", " 15 pontos"), json!(15));
        assert_eq!(session_value("xp", "abc"), json!(0));
        assert_eq!(session_value("xp", "-5"), json!(-5));
        assert_eq!(session_value("data", ""), Value::Null);
        assert_eq!(session_value("data", "2026-12-09"), json!("2026-12-09"));
        assert_eq!(session_value("titulo", ""), json!(""));
        assert_eq!(session_value("resumo", " x "), json!(" x "));
    }

    #[test]
    fn the_date_is_formatted_like_pt_br_and_the_rest_is_invalid() {
        assert_eq!(format_date("2026-12-09"), "09/12/2026");
        assert_eq!(format_date("2028-02-29"), "29/02/2028");
        assert_eq!(format_date("2026-02-29"), "01/03/2026");
        assert_eq!(format_date("2026-04-31"), "01/05/2026");
        assert_eq!(format_date("2026-02-32"), "Invalid Date");
        assert_eq!(format_date("abc"), "Invalid Date");
        assert_eq!(format_date("2026-13-01"), "Invalid Date");
    }

    #[test]
    fn an_old_database_is_recognised_by_the_message() {
        assert!(old_database("relation \"mesa_sessoes\" does not exist"));
        assert!(old_database("column mesa_notas.ordem does not exist"));
        assert!(old_database(
            "Could not find the table 'public.mesa_sessoes' in the schema cache"
        ));
        assert!(!old_database("permission denied for table mesa_notas"));
        assert!(!old_database("JWT expired"));
    }
}
