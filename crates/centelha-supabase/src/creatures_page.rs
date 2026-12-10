//! As criaturas da mesa (`mesa/criaturas.astro` do site atual, tarefa 098, F7): o que a aba lê do banco, o que ela
//! grava (adicionar, anotar, liberar, remover, a variante da casa) e os textos, em dados (a tela é de quem a
//! desenha).
//!
//! O que a página lê e escreve (fonte `05ec83bc`):
//!
//! | o quê | chamada do site atual | aqui |
//! |---|---|---|
//! | a lista do mestre | `from('mesa_criaturas').select('*').eq('mesa_id', id).order('ordem').order('criado_em')` | [`roster_query`] |
//! | a lista do jogador | o mesmo na view `criatura_visao` (só as liberadas, sem as notas do mestre) | [`roster_query`] |
//! | a lista do jogador sem a migração 14 | o `select` na tabela, só `order('criado_em')` | [`roster_fallback_query`], [`Client::read_roster`] |
//! | adicionar | `insert({ mesa_id, monstro_id })`; o duplicado vale como feito | [`add_creature_row_mutation`], [`Client::add_creature_to_table`] |
//! | anotações | `update({ notas }).eq('id', id)`, 700 ms depois de parar de digitar | [`roster_notes_mutation`] |
//! | liberar ou esconder | `update({ visivel_jogadores: !atual }).eq('id', id)` | [`roster_visible_mutation`], [`Client::toggle_creature_visible`] |
//! | remover | `delete().eq('id', id)` | [`roster_delete_mutation`] |
//! | salvar a variante | `update({ apelido, grupo, dados, notas }).eq('id', id)` | [`variant_data`], [`variant_save_mutation`], [`Client::save_variant`] |
//! | voltar ao original | `update({ apelido: '', dados: {}, grupo: '' }).eq('id', id)` | [`variant_clear_mutation`] |
//!
//! Fica **fora** (de quem desenha a tela, que tem o bestiário): o card da criatura, a busca no bestiário, as imagens
//! e a lista filtrada e ordenada (o filtro de texto ignora acento e o nome vem do modelo da criatura), e o
//! "Mandar para o combate" (a pergunta 2 do mapa: o combate é da fase 5). A leitura do encontro ativo, que só serve
//! para esse botão, também fica fora.
//!
//! Como na página, o que falha ao **editar** (anotar, remover, voltar ao original) não avisa ninguém. Só adicionar,
//! liberar e salvar a variante mostram o erro.
//!
//! Diferença de propósito: o `bancoAntigo` do site atual também reconhece duas palavras de tabelas do Escudo que o
//! portão do repositório barra; nenhuma das consultas desta aba as toca, e voltam com a exceção da R27.
//!
//! Paridade: `tests/parity/creatures-page.json`, de `tools/parity/creatures-page.mjs`, que executa o `<script>` do
//! `criaturas.astro` de verdade contra o `postgrest-js` real.

use serde::Deserialize;
use serde_json::{Map, Value, json};

use crate::character_save::js_parse_int;
use crate::client::Client;
use crate::config::Session;
use crate::group_text::{has, message};
use crate::http::Transport;
use crate::mutation::Mutation;
use crate::query::{Direction, Relation, Select};
use crate::tables_page::js_trim;
use crate::{Error, Remote};

/// Quem abriu as criaturas da mesa.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RosterContext {
    pub table_id: String,
    pub is_master: bool,
}

/// A linha de `mesa_criaturas` ou de `criatura_visao` (`select('*')`), tolerante a campo nulo ou ausente.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct RosterRow {
    #[serde(default)]
    pub id: String,
    #[serde(rename = "monstro_id", default)]
    pub creature_id: Option<String>,
    #[serde(rename = "apelido", default)]
    pub nickname: Option<String>,
    #[serde(rename = "notas", default)]
    pub notes: Option<String>,
    #[serde(rename = "grupo", default)]
    pub group: Option<String>,
    /// A variante da casa (`{}` quando não há).
    #[serde(rename = "dados", default)]
    pub data: Option<Value>,
    #[serde(rename = "visivel_jogadores", default)]
    pub visible_to_players: Option<bool>,
}

impl Relation for RosterRow {
    const NAME: &'static str = "mesa_criaturas";
}

/// A leitura da view `criatura_visao` (o jogador).
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(transparent)]
pub struct VisionRow(pub RosterRow);

impl Relation for VisionRow {
    const NAME: &'static str = "criatura_visao";
}

// ------------------------------------------------------------ os pedidos

/// A lista do mestre: a tabela, pela ordem e depois pela criação.
pub fn roster_query(table_id: &str) -> Select<RosterRow> {
    Select::new()
        .eq("mesa_id", table_id)
        .order("ordem", Direction::Ascending)
        .order("criado_em", Direction::Ascending)
}

/// A lista do jogador: a view, que só tem as liberadas e não traz as notas do mestre.
pub fn vision_query(table_id: &str) -> Select<VisionRow> {
    Select::new()
        .eq("mesa_id", table_id)
        .order("ordem", Direction::Ascending)
        .order("criado_em", Direction::Ascending)
}

/// A lista do jogador num banco sem a migração 14: a tabela, só pela criação.
pub fn roster_fallback_query(table_id: &str) -> Select<RosterRow> {
    Select::new()
        .eq("mesa_id", table_id)
        .order("criado_em", Direction::Ascending)
}

/// `semMigracao14` do `mesa-core.ts`: o erro é "esta view ou coluna chega com a migração 14"
/// (`/combate_visao|criatura_visao|mapa_visao|grupo_fisico|revelar|visivel_jogadores|does not exist|schema cache/i`).
pub fn without_migration_14(message: &str) -> bool {
    [
        "combate_visao",
        "criatura_visao",
        "mapa_visao",
        "grupo_fisico",
        "revelar",
        "visivel_jogadores",
        "does not exist",
        "schema cache",
    ]
    .iter()
    .any(|w| has(message, w))
}

/// `bancoAntigo` do `mesa-core.ts` para o que esta aba toca:
/// `/(column|relation).*(does not exist)|mesa_sessoes|mesa_relogios|condicoes/i` (o `.` não passa de uma quebra de
/// linha; as duas palavras do Escudo ficam de fora, ver o cabeçalho).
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
    ["mesa_sessoes", "mesa_relogios", "condicoes"]
        .iter()
        .any(|w| lower.contains(w))
}

// ------------------------------------------------------------ as escritas

/// A criatura entra na mesa: `insert({ mesa_id, monstro_id })` (um objeto só, não a lista da janela do bestiário).
pub fn add_creature_row_mutation(table_id: &str, creature_id: &str) -> Mutation {
    Mutation::insert(
        "mesa_criaturas",
        json!({ "mesa_id": table_id, "monstro_id": creature_id }),
    )
}

/// As anotações do mestre, como foram digitadas.
pub fn roster_notes_mutation(row_id: &str, notes: &str) -> Mutation {
    Mutation::update("mesa_criaturas", json!({ "notas": notes })).eq("id", row_id)
}

/// Liberar para os jogadores ou esconder: `current` é o valor de agora (`!current` é o que se grava).
pub fn roster_visible_mutation(row_id: &str, current: bool) -> Mutation {
    Mutation::update("mesa_criaturas", json!({ "visivel_jogadores": !current })).eq("id", row_id)
}

/// Tira a criatura da campanha.
pub fn roster_delete_mutation(row_id: &str) -> Mutation {
    Mutation::delete("mesa_criaturas").eq("id", row_id)
}

/// Os campos da janela da variante, como a pessoa os escreveu (texto cru de cada caixa).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct VariantFields {
    pub nickname: String,
    pub group: String,
    pub hp: String,
    pub defense: String,
    pub speed: String,
    pub attack: String,
    pub damage: String,
    pub absorb_impact: String,
    pub absorb_cut: String,
    pub absorb_pierce: String,
    pub notes: String,
}

/// `nOuNulo`: o inteiro do começo do texto (sem as bordas), ou nada se vazio ou não numérico.
fn int_or_none(text: &str) -> Option<i64> {
    let v = js_trim(text);
    if v.is_empty() { None } else { js_parse_int(v) }
}

/// `sOuNada`: o texto sem as bordas, ou nada se vazio.
fn text_or_none(text: &str) -> Option<&str> {
    let v = js_trim(text);
    if v.is_empty() { None } else { Some(v) }
}

/// O `dados` da variante: `pv`, `defesa`, `velocidade`, `ataque`, `dano` e, se alguma absorção foi preenchida,
/// `soak` (a absorção do modelo, `base_soak`, com as preenchidas por cima); o que está vazio não entra.
pub fn variant_data(fields: &VariantFields, base_soak: Option<&Map<String, Value>>) -> Value {
    let mut soak = Map::new();
    for (key, text) in [
        ("impacto", &fields.absorb_impact),
        ("corte", &fields.absorb_cut),
        ("perfuracao", &fields.absorb_pierce),
    ] {
        if let Some(n) = int_or_none(text) {
            soak.insert(key.to_owned(), json!(n));
        }
    }
    let mut data = Map::new();
    if let Some(n) = int_or_none(&fields.hp) {
        data.insert("pv".into(), json!(n));
    }
    if let Some(n) = int_or_none(&fields.defense) {
        data.insert("defesa".into(), json!(n));
    }
    if let Some(n) = int_or_none(&fields.speed) {
        data.insert("velocidade".into(), json!(n));
    }
    if let Some(t) = text_or_none(&fields.attack) {
        data.insert("ataque".into(), json!(t));
    }
    if let Some(t) = text_or_none(&fields.damage) {
        data.insert("dano".into(), json!(t));
    }
    if !soak.is_empty() {
        let mut merged = base_soak.cloned().unwrap_or_default();
        for (k, v) in soak {
            merged.insert(k, v);
        }
        data.insert("soak".into(), Value::Object(merged));
    }
    Value::Object(data)
}

/// Salvar a variante: `apelido` e `grupo` sem as bordas, o `dados` de [`variant_data`] e as anotações como estão.
pub fn variant_save_mutation(
    row_id: &str,
    fields: &VariantFields,
    base_soak: Option<&Map<String, Value>>,
) -> Mutation {
    Mutation::update(
        "mesa_criaturas",
        json!({
            "apelido": js_trim(&fields.nickname),
            "grupo": js_trim(&fields.group),
            "dados": variant_data(fields, base_soak),
            "notas": fields.notes,
        }),
    )
    .eq("id", row_id)
}

/// Voltar ao bloco original do bestiário.
pub fn variant_clear_mutation(row_id: &str) -> Mutation {
    Mutation::update(
        "mesa_criaturas",
        json!({ "apelido": "", "dados": {}, "grupo": "" }),
    )
    .eq("id", row_id)
}

// ------------------------------------------------------------ os textos

pub const EMPTY_ROSTER_MASTER: &str =
    "Nenhuma criatura separada ainda. Busque acima para montar o bestiário desta campanha.";
pub const EMPTY_ROSTER_PLAYER: &str =
    "O mestre ainda não liberou nenhuma criatura. Aqui aparece o que o grupo já encontrou.";
pub const NO_GROUP_TEXT: &str = "sem grupo";
pub const REMOVE_TEXT: &str = "Remover esta criatura da campanha?";
pub const REMOVE_TITLE: &str = "Remover criatura";
pub const REMOVE_OK: &str = "Remover";
pub const CLEAR_TEXT: &str = "Descartar a variante e voltar ao bloco original do bestiário?";
pub const CLEAR_TITLE: &str = "Voltar ao original";
pub const CLEAR_OK: &str = "Voltar";
pub const MIGRATION_14_TEXT: &str = "Liberar criatura chega com a migração 14. Rode supabase/migracao-14.sql no SQL Editor do Supabase.";
pub const MIGRATION_11_TEXT: &str = "As colunas de variante (apelido/dados/grupo) ainda não existem. Rode supabase/migracao-11.sql.";
/// Por quantos ms as anotações esperam o fim da digitação.
pub const NOTES_DEBOUNCE_MS: u32 = 700;

/// `'Erro: ' + error.message`.
pub fn roster_error_text(e: &Error) -> String {
    format!("Erro: {}", message(e))
}

/// A lista, como a leitura a entrega (a tela filtra, ordena e desenha).
#[derive(Debug, Clone, PartialEq)]
pub enum RosterRead {
    /// A leitura falhou: a mensagem crua (`<p class="erro">`).
    Failed(String),
    Rows(Vec<RosterRow>),
}

/// O que adicionar, liberar ou salvar deu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RosterWrite {
    /// Deu certo (ou, ao adicionar, a criatura já estava): a tela recarrega a lista.
    Done,
    /// O texto do aviso (`uiErro`).
    Failed(String),
}

impl<T: Transport> Client<T> {
    /// A lista da mesa: o mestre lê a tabela; o jogador, a view, e num banco sem a migração 14 cai na tabela.
    pub async fn read_roster(&self, session: &Session, ctx: &RosterContext) -> RosterRead {
        if ctx.is_master {
            return match self.select(session, &roster_query(&ctx.table_id)).await {
                Ok(rows) => RosterRead::Rows(rows),
                Err(e) => RosterRead::Failed(message(&e).into_owned()),
            };
        }
        match self.select(session, &vision_query(&ctx.table_id)).await {
            Ok(rows) => RosterRead::Rows(rows.into_iter().map(|r| r.0).collect()),
            Err(e) if without_migration_14(&message(&e)) => {
                match self
                    .select(session, &roster_fallback_query(&ctx.table_id))
                    .await
                {
                    Ok(rows) => RosterRead::Rows(rows),
                    Err(e) => RosterRead::Failed(message(&e).into_owned()),
                }
            }
            Err(e) => RosterRead::Failed(message(&e).into_owned()),
        }
    }

    /// Entra na mesa; o duplicado (`/duplicate|unique/i`) vale como feito.
    pub async fn add_creature_to_table(
        &self,
        session: &Session,
        ctx: &RosterContext,
        creature_id: &str,
    ) -> RosterWrite {
        match self
            .write(
                session,
                &add_creature_row_mutation(&ctx.table_id, creature_id),
            )
            .await
        {
            Ok(_) => RosterWrite::Done,
            Err(e) if has(&message(&e), "duplicate") || has(&message(&e), "unique") => {
                RosterWrite::Done
            }
            Err(e) => RosterWrite::Failed(roster_error_text(&e)),
        }
    }

    /// Libera ou esconde (`current` é o valor de agora).
    pub async fn toggle_creature_visible(
        &self,
        session: &Session,
        row_id: &str,
        current: bool,
    ) -> RosterWrite {
        match self
            .write(session, &roster_visible_mutation(row_id, current))
            .await
        {
            Ok(_) => RosterWrite::Done,
            Err(e) => RosterWrite::Failed(if without_migration_14(&message(&e)) {
                MIGRATION_14_TEXT.to_owned()
            } else {
                roster_error_text(&e)
            }),
        }
    }

    /// Salva a variante.
    pub async fn save_variant(
        &self,
        session: &Session,
        row_id: &str,
        fields: &VariantFields,
        base_soak: Option<&Map<String, Value>>,
    ) -> RosterWrite {
        match self
            .write(session, &variant_save_mutation(row_id, fields, base_soak))
            .await
        {
            Ok(_) => RosterWrite::Done,
            Err(e) => RosterWrite::Failed(if old_database(&message(&e)) {
                MIGRATION_11_TEXT.to_owned()
            } else {
                roster_error_text(&e)
            }),
        }
    }

    /// As edições que a página grava sem avisar (anotações, remover, voltar ao original).
    pub async fn write_roster_quietly(&self, session: &Session, mutation: &Mutation) {
        let _ = self.write(session, mutation).await;
    }
}

/// Uma edição que a página grava sem avisar.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RosterEdit {
    Notes { id: String, notes: String },
    Remove { id: String },
    ClearVariant { id: String },
}

impl RosterEdit {
    /// O pedido que a edição faz.
    pub fn mutation(&self) -> Mutation {
        match self {
            Self::Notes { id, notes } => roster_notes_mutation(id, notes),
            Self::Remove { id } => roster_delete_mutation(id),
            Self::ClearVariant { id } => variant_clear_mutation(id),
        }
    }
}

/// O que a tela das criaturas da mesa pede ao pacote da conta (`centelha_conta_api::roster` o implementa com a sessão
/// e o cliente, e o teste com respostas de mentira). Nenhuma chamada lança.
pub trait RosterApi {
    fn roster_read(&self, ctx: &RosterContext) -> impl Future<Output = Remote<RosterRead>>;
    fn roster_add(
        &self,
        ctx: &RosterContext,
        creature_id: &str,
    ) -> impl Future<Output = Remote<RosterWrite>>;
    fn roster_toggle_visible(
        &self,
        row_id: &str,
        current: bool,
    ) -> impl Future<Output = Remote<RosterWrite>>;
    fn roster_save_variant(
        &self,
        row_id: &str,
        fields: &VariantFields,
        base_soak: Option<&Map<String, Value>>,
    ) -> impl Future<Output = Remote<RosterWrite>>;
    fn roster_edit(&self, edit: &RosterEdit) -> impl Future<Output = Remote<()>>;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_variant_data_follows_the_page() {
        let f = VariantFields {
            hp: " 12 ".into(),
            attack: "  3d6 ".into(),
            absorb_cut: "2".into(),
            ..VariantFields::default()
        };
        let base = json!({"impacto": 1, "corte": 1, "perfuracao": 0});
        let d = variant_data(&f, base.as_object());
        assert_eq!(
            d,
            json!({"pv": 12, "ataque": "3d6", "soak": {"impacto": 1, "corte": 2, "perfuracao": 0}})
        );
        assert_eq!(variant_data(&VariantFields::default(), None), json!({}));
        let nan = VariantFields {
            hp: "abc".into(),
            ..VariantFields::default()
        };
        assert_eq!(variant_data(&nan, None), json!({}));
    }

    #[test]
    fn the_migration_errors_are_told_apart() {
        assert!(without_migration_14(
            "relation \"public.criatura_visao\" does not exist"
        ));
        assert!(without_migration_14(
            "Could not find the table in the schema cache"
        ));
        assert!(!without_migration_14(
            "permission denied for table mesa_criaturas"
        ));
        assert!(old_database("column mesa_criaturas.apelido does not exist"));
        assert!(!old_database("permission denied"));
    }
}
