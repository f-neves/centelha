//! O dano do personagem (`personagem_dano`, ADR 0021, item 8): uma linha por personagem, à parte da ficha, com as três
//! marcas. Sem linha, ele está inteiro. Só o dono e o Mestre da mesa leem e gravam; ao colega a leitura vem vazia, e por
//! isso quem não é um dos dois nem deve perguntar.

use std::future::Future;

use serde::Deserialize;
use serde_json::json;

use crate::character_files::Remote;
use crate::group_text::message;
use crate::{Client, Error, Mutation, Relation, Select, Session, Transport, UpsertOptions};

const TABLE: &str = "personagem_dano";
const COLUMNS: &str = "nao_letal,letal,agravado";

/// As três marcas de `personagem_dano`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
pub struct HarmRow {
    #[serde(rename = "nao_letal")]
    pub nonlethal: i32,
    #[serde(rename = "letal")]
    pub lethal: i32,
    #[serde(rename = "agravado")]
    pub aggravated: i32,
}

impl Relation for HarmRow {
    const NAME: &'static str = TABLE;
}

/// As marcas guardadas.
pub fn harm_query(character_id: &str) -> Select<HarmRow> {
    Select::new()
        .columns(COLUMNS)
        .eq("personagem_id", character_id)
}

/// Troca as três marcas de uma vez e pede de volta o que ficou.
pub fn set_harm_mutation(character_id: &str, marks: HarmRow) -> Mutation {
    Mutation::upsert(
        TABLE,
        json!({
            "personagem_id": character_id,
            "nao_letal": marks.nonlethal,
            "letal": marks.lethal,
            "agravado": marks.aggravated,
        }),
        UpsertOptions {
            on_conflict: Some("personagem_id"),
            ignore_duplicates: false,
        },
    )
    .select(COLUMNS)
}

/// A recusa de quem não é dono nem Mestre.
pub const HARM_REFUSED_TEXT: &str =
    "Só quem joga com o personagem e o Mestre da mesa mudam o dano.";

/// O texto da leitura ou da gravação que falhou.
#[must_use]
pub fn harm_error_text(e: &Error) -> String {
    match e {
        Error::Http { code: Some(c), .. } if c == "42501" => HARM_REFUSED_TEXT.to_owned(),
        _ => format!("Erro: {}", message(e)),
    }
}

impl<T: Transport> Client<T> {
    /// As marcas guardadas, zeros sem linha.
    pub async fn harm(&self, session: &Session, character_id: &str) -> Result<HarmRow, Error> {
        let row = self
            .maybe_single(session, &harm_query(character_id))
            .await?;
        Ok(row.unwrap_or_default())
    }

    /// Grava as três marcas e devolve o que o banco guardou.
    pub async fn set_harm(
        &self,
        session: &Session,
        character_id: &str,
        marks: HarmRow,
    ) -> Result<HarmRow, Error> {
        let w = self
            .write(session, &set_harm_mutation(character_id, marks))
            .await?;
        let rows: Vec<HarmRow> =
            serde_json::from_value(w.data).map_err(|e| Error::Decode(e.to_string()))?;
        rows.first()
            .copied()
            .ok_or_else(|| Error::Decode("o dano não voltou".to_owned()))
    }
}

/// O que a caixa do dano de `personagem/` pede ao pacote da conta.
pub trait HarmApi {
    /// As marcas guardadas, ou o texto da falha (o banco sem a tabela é uma delas).
    fn read_harm(
        &self,
        character_id: &str,
    ) -> impl Future<Output = Remote<Result<HarmRow, String>>>;
    /// Grava e devolve o que ficou, ou o texto da falha.
    fn save_harm(
        &self,
        character_id: &str,
        marks: HarmRow,
    ) -> impl Future<Output = Remote<Result<HarmRow, String>>>;
}
