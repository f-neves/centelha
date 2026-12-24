//! Os combates da mesa para o Mestre (tarefa 145, F6a): a lista, encerrar e reabrir. Só há no site em Rust.
//!
//! | função | argumentos | devolve | quem pode (conferido no banco) |
//! |---|---|---|---|
//! | `grid_combates_do_mestre` | `p_mesa` | todos os combates da mesa, do mais novo ao mais antigo | qualquer Mestre da mesa |
//! | `grid_encerrar_combate` | `p_combate`, `p_encerrar` | `{"encerrado_em"}` | só quem abriu o combate |

use serde::Deserialize;
use serde_json::json;

use crate::client::Client;
use crate::config::Session;
use crate::error::Error;
use crate::group_text::message;
use crate::http::Transport;
use crate::mutation::Mutation;

/// Um combate da mesa, como o Mestre o vê.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct TableCombat {
    pub id: String,
    #[serde(rename = "mapa")]
    pub map: CombatMap,
    /// Quando foi aberto (a hora do banco, em ISO).
    #[serde(rename = "criado_em")]
    pub created: String,
    /// Quando foi encerrado; nada no aberto.
    #[serde(rename = "encerrado_em", default)]
    pub ended: Option<String>,
    /// Foi quem pede que o abriu: só ele o conduz, encerra e reabre.
    #[serde(rename = "meu", default)]
    pub mine: bool,
}

/// O mapa do combate. O combate não tem nome próprio: vale o do mapa.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct CombatMap {
    #[serde(rename = "nome")]
    pub name: String,
}

/// `rpc('grid_combates_do_mestre', { p_mesa })`.
pub fn table_combats_mutation(table_id: &str) -> Mutation {
    Mutation::rpc(
        "grid_combates_do_mestre",
        Some(json!({ "p_mesa": table_id })),
    )
}

/// `rpc('grid_encerrar_combate', { p_combate, p_encerrar })`.
pub fn end_combat_mutation(combat_id: &str, end: bool) -> Mutation {
    Mutation::rpc(
        "grid_encerrar_combate",
        Some(json!({ "p_combate": combat_id, "p_encerrar": end })),
    )
}

/// Por que o banco não deu a lista, ou não encerrou nem reabriu, em frase inteira.
#[must_use]
pub fn combats_error_text(e: &Error) -> String {
    match e {
        Error::Transport { .. } => {
            "Sem conexão com o servidor. Confira a rede e tente de novo.".to_owned()
        }
        Error::Http { message, .. } if message == "combates_demais" => {
            "Esta mesa já tem 100 combates abertos. Encerre um antes de reabrir este.".to_owned()
        }
        Error::Http { code: Some(c), .. } if c == "P0002" => {
            "Este combate não existe mais, ou não é você quem o conduz.".to_owned()
        }
        other => format!("O servidor não aceitou: {}", message(other)),
    }
}

impl<T: Transport> Client<T> {
    /// Os combates da mesa, na ordem do banco.
    ///
    /// # Errors
    ///
    /// A recusa do banco, a rede, ou uma resposta de outro formato.
    pub async fn table_combats(
        &self,
        session: &Session,
        table_id: &str,
    ) -> Result<Vec<TableCombat>, Error> {
        let w = self
            .write(session, &table_combats_mutation(table_id))
            .await?;
        serde_json::from_value(w.data).map_err(|e| Error::Decode(e.to_string()))
    }

    /// Encerra o combate, ou o reabre. Pedir o que já está não muda nada.
    ///
    /// # Errors
    ///
    /// A recusa do banco, ou a rede.
    pub async fn end_combat(
        &self,
        session: &Session,
        combat_id: &str,
        end: bool,
    ) -> Result<(), Error> {
        self.write(session, &end_combat_mutation(combat_id, end))
            .await
            .map(|_| ())
    }
}

/// O que o bloco dos combates pede à sessão. O `Err` traz a frase pronta ([`combats_error_text`]).
pub trait CombatsApi {
    fn combats(
        &self,
        table_id: &str,
    ) -> impl Future<Output = crate::Remote<Result<Vec<TableCombat>, String>>>;
    fn end_combat(
        &self,
        combat_id: &str,
        end: bool,
    ) -> impl Future<Output = crate::Remote<Result<(), String>>>;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_refusals_are_whole_sentences() {
        let http = |code: Option<&str>, message: &str| Error::Http {
            status: 413,
            code: code.map(str::to_owned),
            message: message.to_owned(),
        };
        assert!(
            combats_error_text(&http(Some("PT413"), "combates_demais"))
                .contains("100 combates abertos")
        );
        assert!(
            combats_error_text(&http(Some("P0002"), "combate_inexistente"))
                .contains("não é você quem o conduz")
        );
        assert_eq!(
            combats_error_text(&http(None, "outra coisa")),
            "O servidor não aceitou: outra coisa"
        );
        assert!(
            combats_error_text(&Error::transport("Failed to fetch")).starts_with("Sem conexão")
        );
    }

    #[test]
    fn a_row_reads_with_and_without_the_end() {
        let rows: Vec<TableCombat> = serde_json::from_value(json!([
            { "id": "a", "mapa": { "id": "m", "nome": "Ponte" }, "sistema": "pgr",
              "criado_em": "2026-12-23T08:00:00+00:00", "encerrado_em": null, "mostrado": null, "meu": true },
            { "id": "b", "mapa": { "id": "m", "nome": "Sala" }, "sistema": "pgr",
              "criado_em": "2026-12-22T08:00:00+00:00", "encerrado_em": "2026-12-22T10:00:00+00:00",
              "mostrado": { "nome": "x", "desde": "y" }, "meu": false },
        ]))
        .unwrap();
        assert_eq!((rows[0].map.name.as_str(), rows[0].mine), ("Ponte", true));
        assert_eq!(
            (rows[0].ended.is_none(), rows[1].ended.is_some()),
            (true, true)
        );
    }
}
