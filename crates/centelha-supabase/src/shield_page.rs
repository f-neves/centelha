//! O Escudo do mestre (a aba `escudo` da mesa, `mesa.astro` do site atual, F8): o que a página lê do Supabase e o
//! que decide com isso, em dados (o HTML é da tela, no `centelha-telas`).
//!
//! O que a página lê (fonte `05ec83bc`; as linhas são do `mesa.astro`, e do `mesa-revelacao.ts` no placar):
//!
//! | o quê | chamada do site atual | aqui |
//! |---|---|---|
//! | as fichas da mesa (`:340`) | `from('personagens').select('id, nome, conceito, dono_id, status, imagem_path, ficha').eq('mesa_id', id).order('nome')` | [`shield_characters_query`] |
//! | os nomes e os retratos (`:349`) | `nomesDe` e `urlsImagens(caminhos, 'personagens')` | [`Client::table_names`], [`Client::group_images`] |
//! | os ganchos (`:542`) | o compêndio da mesa com `tipo = 'gancho'`, pela ordem, até oito | [`hooks_query`] |
//! | a próxima cena (`:552`) | `from('mesa_sessoes').select('numero, titulo, ganchos')`, a última sessão | [`last_session_query`] |
//! | as notas rápidas (`:569`) | `from('mesa_notas').select('id, titulo, corpo, visivel_jogadores')`, até seis | [`quick_notes_query`] |
//! | o placar do painel (`mesa-revelacao.ts:64`) | seis `select('visivel_jogadores', { count: 'exact' })` | [`released_queries`] |
//! | gravar o painel (`mesa-revelacao.ts:162`) | `from('mesas').update({ revelar })` | [`Client::set_reveal`] |
//!
//! O "Em cena" (`encontros` e `combatentes`) fica fora: vem com o combate, na fase 5. Sem ele, a Vida e a Energia
//! do grupo são as da ficha (o site atual troca pelas do combate quando há um encontro aberto) e não há condições.
//!
//! A aba é só do mestre: o jogador é mandado ao Grupo antes de a página desenhar (a casca da mesa), então os
//! textos do jogador do `mesa.astro` não chegam a aparecer e não estão aqui.
//!
//! O nome da tabela do Códice do Mestre (o compêndio da mesa) só aparece nas constantes [`GM_COMPENDIUM_TABLE`] e
//! [`GM_COMPENDIUM_ID_COLUMN`] (exceção da varredura, R27, ADR 0011); o tipo é [`GmCompendiumEntry`].

use std::collections::HashMap;

use serde::Deserialize;
use serde_json::{Map, Value};

use crate::client::Client;
use crate::config::Session;
use crate::diary_page::old_database;
use crate::group_page::ImageCache;
use crate::group_text::message;
use crate::http::Transport;
use crate::query::{Direction, Relation, Select};
use crate::table_open::{NameCache, text_content};
use crate::tables_page::js_text;

/// A tabela do Códice do Mestre (o compêndio da mesa, migração 11).
pub const GM_COMPENDIUM_TABLE: &str = "mesa_codex";
/// A coluna que liga um pino do mapa a uma entrada do compêndio (só entra no `bancoAntigo`).
pub const GM_COMPENDIUM_ID_COLUMN: &str = "codex_id";

/// A mesa aberta, como o Escudo a lê.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShieldContext {
    pub table_id: String,
    /// O caminho base do site (`BASE_URL`), para o `u()` dos retratos que são do próprio site.
    pub base: String,
}

// ------------------------------------------------------------ as linhas

/// A linha de `personagens` que o Escudo lê.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct ShieldCharacter {
    #[serde(default)]
    pub id: String,
    #[serde(rename = "nome", default)]
    pub name: Option<String>,
    #[serde(rename = "conceito", default)]
    pub concept: Option<String>,
    #[serde(rename = "dono_id", default)]
    pub owner_id: Option<String>,
    #[serde(default)]
    pub status: Option<String>,
    #[serde(rename = "imagem_path", default)]
    pub image_path: Option<String>,
    #[serde(rename = "ficha", default)]
    pub sheet: Value,
}

/// Uma entrada do Códice do Mestre (só as colunas dos ganchos).
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct GmCompendiumEntry {
    #[serde(default)]
    pub id: Value,
    #[serde(rename = "nome", default)]
    pub name: Value,
    #[serde(rename = "resumo", default)]
    pub summary: Value,
    #[serde(rename = "tipo", default)]
    pub kind: Value,
    #[serde(rename = "visivel_jogadores", default)]
    pub visible: Value,
}

/// A última sessão do Diário, só com o "para a próxima".
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct LastSessionRow {
    #[serde(rename = "numero", default)]
    pub number: Value,
    #[serde(rename = "titulo", default)]
    pub title: Value,
    #[serde(rename = "ganchos", default)]
    pub hooks: Value,
}

/// Uma nota do Diário, como as notas rápidas a leem.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct QuickNoteRow {
    #[serde(default)]
    pub id: Value,
    #[serde(rename = "titulo", default)]
    pub title: Value,
    #[serde(rename = "corpo", default)]
    pub body: Value,
    #[serde(rename = "visivel_jogadores", default)]
    pub visible: Value,
}

/// Só a coluna `visivel_jogadores`, de qualquer das tabelas do placar.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct VisibleFlag {
    #[serde(rename = "visivel_jogadores", default)]
    pub visible: Value,
}

impl Relation for ShieldCharacter {
    const NAME: &'static str = "personagens";
}
impl Relation for GmCompendiumEntry {
    const NAME: &'static str = GM_COMPENDIUM_TABLE;
}
impl Relation for LastSessionRow {
    const NAME: &'static str = "mesa_sessoes";
}
impl Relation for QuickNoteRow {
    const NAME: &'static str = "mesa_notas";
}

macro_rules! visible_in {
    ($($t:ident => $name:expr),* $(,)?) => {$(
        /// [`VisibleFlag`] de uma tabela do placar.
        #[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
        #[serde(transparent)]
        pub struct $t(pub VisibleFlag);
        impl Relation for $t {
            const NAME: &'static str = $name;
        }
    )*};
}

visible_in! {
    CreaturesVisible => "mesa_criaturas",
    FilesVisible => "arquivos",
    GmCompendiumVisible => GM_COMPENDIUM_TABLE,
    NotesVisible => "mesa_notas",
    SessionsVisible => "mesa_sessoes",
}

// ------------------------------------------------------------ os pedidos

/// As fichas da mesa, por nome.
pub fn shield_characters_query(table_id: &str) -> Select<ShieldCharacter> {
    Select::new()
        .columns("id, nome, conceito, dono_id, status, imagem_path, ficha")
        .eq("mesa_id", table_id)
        .order("nome", Direction::Ascending)
}

/// Os ganchos: as entradas do compêndio da mesa de `tipo = 'gancho'`, pela ordem, até oito.
pub fn hooks_query(table_id: &str) -> Select<GmCompendiumEntry> {
    Select::new()
        .columns("id, nome, resumo, tipo, visivel_jogadores")
        .eq("mesa_id", table_id)
        .eq("tipo", "gancho")
        .order("ordem", Direction::Ascending)
        .limit(8)
}

/// A última sessão do Diário (o "para a próxima" dela).
pub fn last_session_query(table_id: &str) -> Select<LastSessionRow> {
    Select::new()
        .columns("numero, titulo, ganchos")
        .eq("mesa_id", table_id)
        .order("numero", Direction::Descending)
        .limit(1)
}

/// As notas rápidas: as seis primeiras do Diário, pela ordem e depois pela criação.
pub fn quick_notes_query(table_id: &str) -> Select<QuickNoteRow> {
    Select::new()
        .columns("id, titulo, corpo, visivel_jogadores")
        .eq("mesa_id", table_id)
        .order("ordem", Direction::Ascending)
        .order("criado_em", Direction::Ascending)
        .limit(6)
}

/// As seis leituras do placar, na ordem do site atual (todas pedem a contagem junto; quem lê conta as linhas).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReleasedQueries {
    pub creatures: Select<CreaturesVisible>,
    /// Os mapas (`categoria = 'mapa'`).
    pub maps: Select<FilesVisible>,
    /// Os handouts (`bucket = 'mesa'`, `categoria <> 'mapa'`).
    pub files: Select<FilesVisible>,
    pub gm_compendium: Select<GmCompendiumVisible>,
    pub notes: Select<NotesVisible>,
    pub sessions: Select<SessionsVisible>,
}

/// O placar (`contarLiberado`): `select('visivel_jogadores', { count: 'exact' }).eq('mesa_id', id)` em cada tabela.
pub fn released_queries(table_id: &str) -> ReleasedQueries {
    fn base<R: Relation>(table_id: &str) -> Select<R> {
        Select::new()
            .columns("visivel_jogadores")
            .eq("mesa_id", table_id)
    }
    ReleasedQueries {
        creatures: base(table_id),
        maps: base(table_id).eq("categoria", "mapa"),
        files: base(table_id).eq("bucket", "mesa").neq("categoria", "mapa"),
        gm_compendium: base(table_id),
        notes: base(table_id),
        sessions: base(table_id),
    }
}

// ------------------------------------------------------------ os textos

/// O grupo sem ficha.
pub const NO_CHARACTERS_TEXT: &str = "Nenhum personagem nesta mesa ainda.";
/// Os ganchos num banco sem a migração 11.
pub const HOOKS_OLD_DATABASE_TEXT: &str = "O compêndio chega com a migração 11.";
/// Nem gancho nem próxima cena.
pub const NO_HOOKS_TEXT: &str =
    "Sem ganchos anotados. Crie no Compêndio o que você quer puxar na próxima cena.";
/// Nenhuma nota.
pub const NO_NOTES_TEXT: &str = "Nenhuma nota. O Diário guarda as suas.";
/// O nome da ficha que não tem (`p.nome || 'Personagem'`).
pub const CHARACTER_DEFAULT_NAME: &str = "Personagem";
/// O título da nota que não tem.
pub const NOTE_DEFAULT_TITLE: &str = "(sem título)";
/// Quantas unidades de texto (UTF-16) da nota aparecem.
pub const NOTE_CUT: usize = 320;

// ------------------------------------------------------------ o que a tela recebe

/// O verdadeiro do JavaScript.
fn truthy(v: &Value) -> bool {
    match v {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64().is_some_and(|f| f != 0.0 && !f.is_nan()),
        Value::String(s) => !s.is_empty(),
        Value::Array(_) | Value::Object(_) => true,
    }
}

/// As fichas do grupo.
#[derive(Debug, Clone, PartialEq)]
pub enum ShieldGroupRead {
    /// A leitura falhou: a mensagem crua.
    Failed(String),
    /// Nenhuma ficha.
    Empty,
    /// As fichas, pela ordem do banco, com os nomes dos donos e os retratos já assinados.
    Characters {
        characters: Vec<ShieldCharacter>,
        names: HashMap<String, String>,
        images: HashMap<String, String>,
    },
}

impl ShieldGroupRead {
    /// As fichas como o pacote da ficha resumida as recebe: `{id: ficha}`.
    #[must_use]
    pub fn sheets_json(&self) -> String {
        let Self::Characters { characters, .. } = self else {
            return "{}".to_owned();
        };
        let m: Map<String, Value> = characters
            .iter()
            .map(|c| (c.id.clone(), c.sheet.clone()))
            .collect();
        Value::Object(m).to_string()
    }
}

/// O "Da sessão N" da última sessão.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NextScene {
    /// `${numero}` (o nulo vira "null", como no site).
    pub number: String,
    /// O título, quando há.
    pub title: Option<String>,
    pub hooks: String,
}

/// Um gancho do compêndio.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HookItem {
    pub name: String,
    /// Só o mestre vê (o "·oculto").
    pub hidden: bool,
    pub summary: Option<String>,
}

/// Os ganchos e a próxima cena.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HooksRead {
    /// Banco sem a migração 11.
    OldDatabase,
    Failed(String),
    /// A próxima cena (se a última sessão tem) e os ganchos; os dois vazios dão o aviso de "sem ganchos".
    Hooks {
        next: Option<NextScene>,
        hooks: Vec<HookItem>,
    },
}

/// Uma nota rápida.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QuickNote {
    pub title: String,
    /// Não compartilhada (o "·oculta").
    pub hidden: bool,
    /// O começo do texto (até [`NOTE_CUT`] unidades), com "…" quando passa.
    pub body: String,
}

/// As notas rápidas.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum QuickNotesRead {
    Failed(String),
    /// As notas (vazia: o aviso de "nenhuma nota").
    Notes(Vec<QuickNote>),
}

/// Quantas linhas e quantas abertas, de uma tabela do placar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Released {
    pub total: usize,
    pub open: usize,
}

/// O placar do painel; `None` é a leitura que falhou (a linha some).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReleasedRead {
    pub creatures: Option<Released>,
    pub maps: Option<Released>,
    pub files: Option<Released>,
    pub gm_compendium: Option<Released>,
    pub notes: Option<Released>,
    pub sessions: Option<Released>,
}

/// `(texto || '').slice(0, 320)` mais "…" se passou: o corte é em unidades de UTF-16, como no JavaScript. Uma
/// metade de par que o corte separa vira U+FFFD (no site ficaria a metade sozinha, que a tela mostra igual).
#[must_use]
pub fn note_excerpt(body: &Value) -> String {
    let text = if truthy(body) {
        js_text(body)
    } else {
        String::new()
    };
    let units: Vec<u16> = text.encode_utf16().collect();
    if units.len() <= NOTE_CUT {
        return text;
    }
    let mut out = String::from_utf16_lossy(&units[..NOTE_CUT]);
    out.push('…');
    out
}

/// `{ total: data.length, abertos: data.filter((x) => x.visivel_jogadores).length }`.
fn released(rows: &[VisibleFlag]) -> Released {
    Released {
        total: rows.len(),
        open: rows.iter().filter(|r| truthy(&r.visible)).count(),
    }
}

fn hooks_view(entries: Vec<GmCompendiumEntry>, last: Option<LastSessionRow>) -> HooksRead {
    let next = last.filter(|s| truthy(&s.hooks)).map(|s| NextScene {
        number: js_text(&s.number),
        title: truthy(&s.title).then(|| js_text(&s.title)),
        hooks: js_text(&s.hooks),
    });
    let hooks = entries
        .into_iter()
        .map(|g| HookItem {
            name: text_content(&g.name),
            hidden: !truthy(&g.visible),
            summary: truthy(&g.summary).then(|| js_text(&g.summary)),
        })
        .collect();
    HooksRead::Hooks { next, hooks }
}

fn notes_view(rows: Vec<QuickNoteRow>) -> QuickNotesRead {
    QuickNotesRead::Notes(
        rows.into_iter()
            .map(|n| QuickNote {
                title: if truthy(&n.title) {
                    js_text(&n.title)
                } else {
                    NOTE_DEFAULT_TITLE.to_owned()
                },
                hidden: !truthy(&n.visible),
                body: note_excerpt(&n.body),
            })
            .collect(),
    )
}

impl<T: Transport> Client<T> {
    /// As fichas do grupo, os nomes dos donos e os retratos.
    pub async fn read_shield_group(
        &self,
        session: &Session,
        ctx: &ShieldContext,
        names: &mut NameCache,
        images: &mut ImageCache,
    ) -> ShieldGroupRead {
        let characters = match self
            .select(session, &shield_characters_query(&ctx.table_id))
            .await
        {
            Ok(rows) => rows,
            Err(e) => return ShieldGroupRead::Failed(message(&e).into_owned()),
        };
        if characters.is_empty() {
            return ShieldGroupRead::Empty;
        }
        let owners: Vec<&str> = characters
            .iter()
            .filter_map(|p| p.owner_id.as_deref())
            .collect();
        let names = self.table_names(session, names, owners).await;
        let paths: Vec<&str> = characters
            .iter()
            .filter_map(|p| p.image_path.as_deref())
            .collect();
        let images = self.group_images(session, images, &ctx.base, &paths).await;
        ShieldGroupRead::Characters {
            characters,
            names,
            images,
        }
    }

    /// Os ganchos e, se eles vieram, a próxima cena (a falha dessa segunda leitura não aparece).
    pub async fn read_shield_hooks(&self, session: &Session, ctx: &ShieldContext) -> HooksRead {
        let entries = match self.select(session, &hooks_query(&ctx.table_id)).await {
            Ok(rows) => rows,
            Err(e) => {
                let m = message(&e);
                return if old_database(&m) {
                    HooksRead::OldDatabase
                } else {
                    HooksRead::Failed(m.into_owned())
                };
            }
        };
        let last = self
            .select(session, &last_session_query(&ctx.table_id))
            .await
            .ok()
            .and_then(|mut rows| (!rows.is_empty()).then(|| rows.remove(0)));
        hooks_view(entries, last)
    }

    /// As notas rápidas.
    pub async fn read_quick_notes(&self, session: &Session, ctx: &ShieldContext) -> QuickNotesRead {
        match self
            .select(session, &quick_notes_query(&ctx.table_id))
            .await
        {
            Ok(rows) => notes_view(rows),
            Err(e) => QuickNotesRead::Failed(message(&e).into_owned()),
        }
    }

    /// O placar do painel: as seis leituras (o site as faz juntas; aqui, uma depois da outra).
    pub async fn read_released(&self, session: &Session, ctx: &ShieldContext) -> ReleasedRead {
        let q = released_queries(&ctx.table_id);
        let flags = |r: Vec<VisibleFlag>| released(&r);
        ReleasedRead {
            creatures: self
                .select_counted(session, &q.creatures)
                .await
                .ok()
                .map(|r| flags(r.into_iter().map(|x| x.0).collect())),
            maps: self
                .select_counted(session, &q.maps)
                .await
                .ok()
                .map(|r| flags(r.into_iter().map(|x| x.0).collect())),
            files: self
                .select_counted(session, &q.files)
                .await
                .ok()
                .map(|r| flags(r.into_iter().map(|x| x.0).collect())),
            gm_compendium: self
                .select_counted(session, &q.gm_compendium)
                .await
                .ok()
                .map(|r| flags(r.into_iter().map(|x| x.0).collect())),
            notes: self
                .select_counted(session, &q.notes)
                .await
                .ok()
                .map(|r| flags(r.into_iter().map(|x| x.0).collect())),
            sessions: self
                .select_counted(session, &q.sessions)
                .await
                .ok()
                .map(|r| flags(r.into_iter().map(|x| x.0).collect())),
        }
    }
}

// ------------------------------------------------------------ o que os jogadores veem

/// `REVELAR_PADRAO` (`mesa-core.ts:475`): a mesa fechada, menos as condições do inimigo e a Vida dos colegas.
#[must_use]
pub fn reveal_default() -> Map<String, Value> {
    let mut m = Map::new();
    m.insert("vidaInimigo".into(), Value::String("estado".into()));
    m.insert("statsInimigo".into(), Value::Bool(false));
    m.insert("condInimigo".into(), Value::Bool(true));
    m.insert("fichaColegas".into(), Value::String("fisico".into()));
    m.insert("statusColegas".into(), Value::Bool(false));
    m.insert("vidaColegas".into(), Value::Bool(true));
    m.insert("energiaColegas".into(), Value::Bool(false));
    m
}

/// O quadro de chaves da mesa (`revelarDaMesa`): o padrão com o que `mesas.revelar` tiver por cima. Só um objeto
/// mexe nas chaves (o espalhamento de um texto ou de uma lista dá chaves numéricas, que ninguém lê).
#[derive(Debug, Clone, PartialEq)]
pub struct Reveal(pub Map<String, Value>);

impl Reveal {
    #[must_use]
    pub fn of_table(revelar: &Value) -> Self {
        let mut m = reveal_default();
        if let Value::Object(o) = revelar {
            for (k, v) in o {
                m.insert(k.clone(), v.clone());
            }
        }
        Reveal(m)
    }

    fn get(&self, key: &str) -> &Value {
        self.0.get(key).unwrap_or(&Value::Null)
    }

    /// `r[chave] === texto`.
    #[must_use]
    pub fn is(&self, key: &str, text: &str) -> bool {
        self.get(key).as_str() == Some(text)
    }

    /// `!!r[chave]`.
    #[must_use]
    pub fn on(&self, key: &str) -> bool {
        truthy(self.get(key))
    }

    /// `r[chave] !== false`.
    #[must_use]
    pub fn not_false(&self, key: &str) -> bool {
        self.get(key) != &Value::Bool(false)
    }

    /// O texto de uma chave de nível (`r.fichaColegas`), para marcar o rádio (`o.v === atual`).
    #[must_use]
    pub fn level(&self, key: &str) -> Option<&str> {
        self.get(key).as_str()
    }

    /// `r[chave] || padrão`.
    #[must_use]
    pub fn level_or(&self, key: &str, default: &'static str) -> String {
        let v = self.get(key);
        if truthy(v) {
            js_text(v)
        } else {
            default.to_owned()
        }
    }
}

/// O que o painel grava, na ordem do site (`{vidaInimigo, statsInimigo, condInimigo, fichaColegas, statusColegas,
/// vidaColegas, energiaColegas}`).
#[derive(Debug, Clone, PartialEq, Eq)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "as caixas do painel, uma por chave do `revelar`"
)]
pub struct RevealForm {
    pub enemy_life: String,
    pub enemy_stats: bool,
    pub enemy_conditions: bool,
    pub sheet_level: String,
    pub status: bool,
    pub life: bool,
    pub energy: bool,
}

impl RevealForm {
    /// O objeto que vai para `mesas.revelar`.
    #[must_use]
    pub fn value(&self) -> Value {
        let mut m = Map::new();
        m.insert("vidaInimigo".into(), Value::String(self.enemy_life.clone()));
        m.insert("statsInimigo".into(), Value::Bool(self.enemy_stats));
        m.insert("condInimigo".into(), Value::Bool(self.enemy_conditions));
        m.insert(
            "fichaColegas".into(),
            Value::String(self.sheet_level.clone()),
        );
        m.insert("statusColegas".into(), Value::Bool(self.status));
        m.insert("vidaColegas".into(), Value::Bool(self.life));
        m.insert("energiaColegas".into(), Value::Bool(self.energy));
        Value::Object(m)
    }
}

/// O que o Escudo pede à sessão (o pacote do Escudo, ADR 0010).
pub trait ShieldApi {
    fn group(&self, ctx: &ShieldContext) -> impl Future<Output = crate::Remote<ShieldGroupRead>>;
    fn hooks(&self, ctx: &ShieldContext) -> impl Future<Output = crate::Remote<HooksRead>>;
    fn quick_notes(
        &self,
        ctx: &ShieldContext,
    ) -> impl Future<Output = crate::Remote<QuickNotesRead>>;
    fn released(&self, ctx: &ShieldContext) -> impl Future<Output = crate::Remote<ReleasedRead>>;
    /// Grava o painel: `Err` traz o texto do erro já pronto (`set_reveal_error_text`).
    fn save_reveal(
        &self,
        ctx: &ShieldContext,
        reveal: &Value,
    ) -> impl Future<Output = crate::Remote<Result<(), String>>>;
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn the_note_is_cut_in_utf16_units() {
        assert_eq!(note_excerpt(&json!("abc")), "abc");
        assert_eq!(note_excerpt(&Value::Null), "");
        let long = "x".repeat(321);
        assert_eq!(note_excerpt(&json!(long)), format!("{}…", "x".repeat(320)));
        assert_eq!(note_excerpt(&json!("x".repeat(320))), "x".repeat(320));
        // o dragão ocupa duas unidades: o corte no meio dele deixa a metade como U+FFFD
        let split = format!("{}🐉", "x".repeat(319));
        assert_eq!(
            note_excerpt(&json!(split)),
            format!("{}\u{fffd}…", "x".repeat(319))
        );
    }

    #[test]
    fn the_reveal_takes_only_an_object_over_the_default() {
        assert_eq!(Reveal::of_table(&Value::Null).0, reveal_default());
        assert_eq!(Reveal::of_table(&json!("tudo")).0, reveal_default());
        let r = Reveal::of_table(&json!({"vidaInimigo": "numero", "vidaColegas": null}));
        assert!(r.is("vidaInimigo", "numero"));
        assert!(r.not_false("vidaColegas"));
        assert!(!r.on("vidaColegas"));
        assert_eq!(r.level_or("fichaColegas", "fisico"), "fisico");
    }

    #[test]
    fn the_form_keeps_the_order_of_the_site() {
        let f = RevealForm {
            enemy_life: "estado".into(),
            enemy_stats: false,
            enemy_conditions: true,
            sheet_level: "fisico".into(),
            status: false,
            life: true,
            energy: false,
        };
        assert_eq!(
            f.value().to_string(),
            r#"{"vidaInimigo":"estado","statsInimigo":false,"condInimigo":true,"fichaColegas":"fisico","statusColegas":false,"vidaColegas":true,"energiaColegas":false}"#
        );
    }
}
