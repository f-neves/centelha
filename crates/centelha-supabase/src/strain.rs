//! O Desgaste do personagem (`personagem_desgaste`, G024): uma linha por personagem, à parte da ficha, para o jogador e
//! o Mestre marcarem a qualquer hora, com a ficha em qualquer estado. Sem linha vale 0. O site atual não o tem.

use std::future::Future;

use serde::Deserialize;
use serde_json::json;

use crate::character_files::Remote;
use crate::group_text::message;
use crate::{Client, Error, Mutation, Relation, Select, Session, Transport, UpsertOptions};

const TABLE: &str = "personagem_desgaste";

/// A linha de `personagem_desgaste` (`select('degrau')`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
pub struct StrainRow {
    #[serde(rename = "degrau")]
    pub degree: u32,
}

impl Relation for StrainRow {
    const NAME: &'static str = TABLE;
}

/// O Desgaste guardado.
pub fn strain_query(character_id: &str) -> Select<StrainRow> {
    Select::new()
        .columns("degrau")
        .eq("personagem_id", character_id)
}

/// Grava o degrau e pede de volta o que ficou.
pub fn set_strain_mutation(character_id: &str, degree: u32) -> Mutation {
    Mutation::upsert(
        TABLE,
        json!({ "personagem_id": character_id, "degrau": degree }),
        UpsertOptions {
            on_conflict: Some("personagem_id"),
            ignore_duplicates: false,
        },
    )
    .select("degrau")
}

/// A recusa de quem não é dono nem Mestre.
pub const STRAIN_REFUSED_TEXT: &str =
    "Só quem joga com o personagem e o Mestre da mesa mudam o Desgaste.";

/// O texto da gravação que falhou.
#[must_use]
pub fn strain_error_text(e: &Error) -> String {
    match e {
        Error::Http { code: Some(c), .. } if c == "42501" => STRAIN_REFUSED_TEXT.to_owned(),
        _ => format!("Erro: {}", message(e)),
    }
}

impl<T: Transport> Client<T> {
    /// O degrau guardado, 0 sem linha.
    pub async fn strain(&self, session: &Session, character_id: &str) -> Result<u32, Error> {
        let row = self
            .maybe_single(session, &strain_query(character_id))
            .await?;
        Ok(row.map_or(0, |r| r.degree))
    }

    /// Grava o degrau e devolve o que o banco guardou.
    pub async fn set_strain(
        &self,
        session: &Session,
        character_id: &str,
        degree: u32,
    ) -> Result<u32, Error> {
        let w = self
            .write(session, &set_strain_mutation(character_id, degree))
            .await?;
        let rows: Vec<StrainRow> =
            serde_json::from_value(w.data).map_err(|e| Error::Decode(e.to_string()))?;
        rows.first()
            .map(|r| r.degree)
            .ok_or_else(|| Error::Decode("o Desgaste não voltou".to_owned()))
    }
}

/// O que a caixa do Desgaste de `personagem/` pede ao pacote da conta.
pub trait StrainApi {
    /// O degrau guardado. `None` se não deu para ler (o banco sem a tabela, por exemplo): a página fica sem a caixa.
    fn read_strain(&self, character_id: &str) -> impl Future<Output = Option<u32>>;
    /// Grava e devolve o que ficou, ou o texto da falha.
    fn save_strain(
        &self,
        character_id: &str,
        degree: u32,
    ) -> impl Future<Output = Remote<Result<u32, String>>>;
}
