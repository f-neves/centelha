//! Os combates da mesa (tarefa 145, F6a e F6b): a lista do Mestre, encerrar, reabrir e mostrar aos jogadores; e a lista que o
//! grupo vê. Só há no site em Rust.
//!
//! | função | argumentos | devolve | quem pode (conferido no banco) |
//! |---|---|---|---|
//! | `grid_combates_do_mestre` | `p_mesa` | todos os combates da mesa, do mais novo ao mais antigo | qualquer Mestre da mesa |
//! | `grid_encerrar_combate` | `p_combate`, `p_encerrar` | `{"encerrado_em"}` | só quem abriu o combate |
//! | `grid_mostrar_combate` | `p_combate`, `p_nome` (nulo tira da lista) | o `mostrado` de agora | só quem abriu o combate |
//! | `grid_combates_da_mesa` | `p_mesa` | os mostrados, do último ao primeiro | qualquer membro da mesa |
//!
//! Abrir um combate (F6c) são três pedidos: os mapas da mesa com o nome do mapa pronto (`grid_mapa`), a linha dele se o texto
//! ainda não está lá, e a função `mesa-intencao?acao=novo_combate`. O mapa não muda depois de gravado, e a mesa guarda no
//! máximo 50 (200 com a `grid-mapa-copia.sql`): por isso o mesmo texto não entra duas vezes.

use serde::Deserialize;
use serde_json::{Value, json};

use crate::client::Client;
use crate::config::Session;
use crate::error::Error;
use crate::http::{Method, Request, Response, Transport};
use crate::mutation::Mutation;
use crate::query::{Relation, Select, auth_headers};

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
    /// O nome com que os jogadores o veem na lista deles; nada se ele não foi mostrado.
    #[serde(rename = "mostrado", default)]
    pub shown: Option<Shown>,
}

/// Como o combate aparece na lista dos jogadores.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Shown {
    #[serde(rename = "nome")]
    pub name: String,
}

/// Um combate que o Mestre mostrou, como qualquer membro da mesa o vê.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct SharedCombat {
    pub id: String,
    #[serde(rename = "nome")]
    pub name: String,
    /// Quando foi mostrado.
    #[serde(rename = "desde")]
    pub since: String,
    #[serde(rename = "encerrado", default)]
    pub ended: bool,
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

/// `rpc('grid_mostrar_combate', { p_combate, p_nome })`: sem nome, tira da lista.
pub fn show_combat_mutation(combat_id: &str, name: Option<&str>) -> Mutation {
    Mutation::rpc(
        "grid_mostrar_combate",
        Some(json!({ "p_combate": combat_id, "p_nome": name })),
    )
}

/// `rpc('grid_combates_da_mesa', { p_mesa })`.
pub fn shared_combats_mutation(table_id: &str) -> Mutation {
    Mutation::rpc("grid_combates_da_mesa", Some(json!({ "p_mesa": table_id })))
}

/// A resposta que chegou e não se lê.
const ANSWER_CUT: &str = "A resposta do servidor chegou incompleta. Recarregue a página e confira na lista antes de tentar de novo.";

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
        Error::Http { message, .. } if message == "combate_encerrado" => {
            "Este combate está encerrado: reabra-o antes de mostrar.".to_owned()
        }
        Error::Http { code: Some(c), .. } if c == "23514" => {
            "O nome tem de ter de 1 a 80 letras, sem quebra de linha.".to_owned()
        }
        // cortada no caminho, ou de outro formato: quem mandou gravar pode ter gravado
        Error::Decode(_) => ANSWER_CUT.to_owned(),
        Error::Http { message, .. } => format!("O servidor não aceitou: {message}"),
    }
}

/// Um mapa guardado na mesa, com o texto como o Mestre o mandou.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct StoredMap {
    pub id: String,
    #[serde(rename = "texto")]
    pub text: String,
}

impl Relation for StoredMap {
    const NAME: &'static str = "grid_mapa";
}

/// Por que o combate não abriu. `maybe`: o servidor pode ter aberto mesmo assim, e a lista é quem diz.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NotOpened {
    pub text: String,
    pub maybe: bool,
}

/// Os mapas da mesa com este nome.
pub fn stored_maps_query(table_id: &str, name: &str) -> Select<StoredMap> {
    Select::new()
        .columns("id,texto")
        .eq("mesa_id", table_id)
        .eq("nome", name)
}

/// `from('grid_mapa').insert({ mesa_id, nome, texto, criado_por }).select('id').single()`.
pub fn store_map_mutation(table_id: &str, name: &str, text: &str, user_id: &str) -> Mutation {
    Mutation::insert(
        "grid_mapa",
        json!({ "mesa_id": table_id, "nome": name, "texto": text, "criado_por": user_id }),
    )
    .select("id")
    .single()
}

/// O pedido que abre o combate no mapa guardado, no sistema P/G/R. O corpo vai vazio.
pub fn new_combat_request(
    config: &crate::Config,
    session: &Session,
    table_id: &str,
    map_id: &str,
) -> Request {
    Request {
        method: Method::Post,
        url: format!(
            "{}/functions/v1/mesa-intencao?acao=novo_combate&mesa={table_id}&mapa={map_id}&sistema=pgr",
            config.url()
        ),
        headers: auth_headers(config, session.access_token()),
        body: None,
        bytes: None,
    }
}

/// O que a função respondeu: o `id` do combate novo, ou por que ele não abriu.
///
/// # Errors
///
/// A recusa do motor (com a frase dele), a do servidor, ou uma resposta de outro formato.
pub fn read_new_combat(r: &Response) -> Result<String, NotOpened> {
    let body: Value = serde_json::from_str(&r.body).unwrap_or_default();
    let text = |k: &str| body.get(k).and_then(Value::as_str);
    if let (201, Some(id)) = (r.status, text("combate")) {
        return Ok(id.to_owned());
    }
    let sure = |text: &str| {
        Err(NotOpened {
            text: text.to_owned(),
            maybe: false,
        })
    };
    if let (200, Some(why)) = (r.status, text("frase")) {
        return sure(&format!("O combate não abriu. {why}"));
    }
    match (r.status, text("erro")) {
        // o servidor conta os abertos e o total com a mesma recusa, e não diz qual dos dois encheu
        (413, Some("combates_demais")) => sure(
            "O servidor não abriu: a mesa chegou a 100 combates abertos, ou a 1.000 contando os encerrados. Encerrar um só resolve o primeiro caso.",
        ),
        (401, _) => sure("O servidor não aceitou a sua sessão. Entre de novo e repita."),
        (404, _) => sure("Só o Mestre da mesa abre um combate nela."),
        (400..=499, _) => sure("O servidor não aceitou abrir o combate."),
        _ => Err(NotOpened::unsure()),
    }
}

impl NotOpened {
    /// Sem a confirmação do servidor.
    #[must_use]
    pub fn unsure() -> Self {
        Self {
            text: "O servidor não confirmou o combate. Veja na lista se ele abriu antes de tentar de novo."
                .to_owned(),
            maybe: true,
        }
    }
}

/// Por que o mapa não entrou na mesa: sem ele, nada abriu.
fn map_error(e: &Error) -> NotOpened {
    let text = match e {
        Error::Http { message, .. } if message == "mapas_demais" => {
            "Esta mesa já tem o máximo de mapas guardados.".to_owned()
        }
        Error::Http { code: Some(c), .. } if c == "42501" => {
            "Só o Mestre da mesa abre um combate nela.".to_owned()
        }
        other => combats_error_text(other),
    };
    NotOpened { text, maybe: false }
}

impl<T: Transport> Client<T> {
    /// Abre um combate no mapa de texto `text`, chamado `name`, e devolve o `id` dele. O texto que a mesa já guarda se usa de
    /// novo.
    ///
    /// # Errors
    ///
    /// [`NotOpened`], com a frase pronta.
    pub async fn new_combat(
        &self,
        session: &Session,
        user_id: &str,
        table_id: &str,
        name: &str,
        text: &str,
    ) -> Result<String, NotOpened> {
        let stored = self
            .select(session, &stored_maps_query(table_id, name))
            .await
            .map_err(|e| map_error(&e))?;
        let map_id = if let Some(m) = stored.into_iter().find(|m| m.text == text) {
            m.id
        } else {
            let w = self
                .write(session, &store_map_mutation(table_id, name, text, user_id))
                .await
                .map_err(|e| map_error(&e))?;
            w.data
                .get("id")
                .and_then(Value::as_str)
                .ok_or_else(|| map_error(&Error::Decode("o mapa voltou sem id".to_owned())))?
                .to_owned()
        };
        self.combat_on(session, table_id, &map_id).await
    }

    /// Pede à função o combate no mapa que a mesa já guarda.
    pub(crate) async fn combat_on(
        &self,
        session: &Session,
        table_id: &str,
        map_id: &str,
    ) -> Result<String, NotOpened> {
        let request = new_combat_request(self.config(), session, table_id, map_id);
        match self.transport().send(request).await {
            Ok(r) => read_new_combat(&r),
            Err(_) => Err(NotOpened::unsure()),
        }
    }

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

    /// Mostra o combate aos jogadores com o nome dado, troca o nome, ou o tira da lista (sem nome).
    ///
    /// # Errors
    ///
    /// A recusa do banco, ou a rede.
    pub async fn show_combat(
        &self,
        session: &Session,
        combat_id: &str,
        name: Option<&str>,
    ) -> Result<(), Error> {
        self.write(session, &show_combat_mutation(combat_id, name))
            .await
            .map(|_| ())
    }

    /// Os combates que o Mestre mostrou ao grupo, na ordem do banco.
    ///
    /// # Errors
    ///
    /// A recusa do banco, a rede, ou uma resposta de outro formato.
    pub async fn shared_combats(
        &self,
        session: &Session,
        table_id: &str,
    ) -> Result<Vec<SharedCombat>, Error> {
        let w = self
            .write(session, &shared_combats_mutation(table_id))
            .await?;
        serde_json::from_value(w.data).map_err(|e| Error::Decode(e.to_string()))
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
    /// Sem nome, tira da lista dos jogadores.
    fn show_combat(
        &self,
        combat_id: &str,
        name: Option<&str>,
    ) -> impl Future<Output = crate::Remote<Result<(), String>>>;
    /// Abre um combate no mapa dado e devolve o `id` dele.
    fn new_combat(
        &self,
        table_id: &str,
        name: &str,
        text: &str,
    ) -> impl Future<Output = crate::Remote<Result<String, NotOpened>>>;
}

/// O que a aba Grupo pede: só o que o Mestre mostrou.
pub trait SharedCombatsApi {
    fn shared_combats(
        &self,
        table_id: &str,
    ) -> impl Future<Output = crate::Remote<Result<Vec<SharedCombat>, String>>>;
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
            combats_error_text(&http(Some("PT409"), "combate_encerrado")),
            "Este combate está encerrado: reabra-o antes de mostrar."
        );
        assert_eq!(
            combats_error_text(&http(Some("23514"), "violates check constraint")),
            "O nome tem de ter de 1 a 80 letras, sem quebra de linha."
        );
        assert_eq!(
            combats_error_text(&http(None, "outra coisa")),
            "O servidor não aceitou: outra coisa"
        );
        assert_eq!(
            combats_error_text(&Error::Decode("EOF while parsing a list".to_owned())),
            ANSWER_CUT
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
        assert_eq!(rows[0].shown, None);
        assert_eq!(rows[1].shown.as_ref().map(|s| s.name.as_str()), Some("x"));
    }

    #[test]
    fn a_shared_row_reads_with_and_without_the_end() {
        let rows: Vec<SharedCombat> = serde_json::from_value(json!([
            { "id": "a", "nome": "A travessia", "desde": "2026-12-23T12:30:00+00:00", "encerrado": true },
            { "id": "b", "nome": "A torre", "desde": "2026-12-21T12:30:00+00:00" },
        ]))
        .unwrap();
        let one = |id: &str, name: &str, since: &str, ended| SharedCombat {
            id: id.to_owned(),
            name: name.to_owned(),
            since: since.to_owned(),
            ended,
        };
        assert_eq!(
            rows,
            [
                one("a", "A travessia", "2026-12-23T12:30:00+00:00", true),
                one("b", "A torre", "2026-12-21T12:30:00+00:00", false),
            ]
        );
    }

    #[test]
    fn the_requests_carry_the_arguments_the_bank_names() {
        let config = crate::config::Config::new("https://exemplo.invalid", "chave-de-teste");
        let sent = |m: Mutation| {
            let r = m.request(&config, &Session::new("token-de-teste"));
            let name = r.url.rsplit('/').next().unwrap_or_default().to_owned();
            let body: Value = serde_json::from_str(&r.body.unwrap()).unwrap();
            (name, body)
        };
        let show = "grid_mostrar_combate".to_owned();
        assert_eq!(
            sent(show_combat_mutation("c1", Some("A travessia"))),
            (
                show.clone(),
                json!({ "p_combate": "c1", "p_nome": "A travessia" })
            )
        );
        // tirar da lista é o nome nulo, e não a falta dele: sem o argumento, o banco não acha a função
        assert_eq!(
            sent(show_combat_mutation("c1", None)),
            (show, json!({ "p_combate": "c1", "p_nome": null }))
        );
        assert_eq!(
            sent(shared_combats_mutation("m1")),
            (
                "grid_combates_da_mesa".to_owned(),
                json!({ "p_mesa": "m1" })
            )
        );
    }
}
