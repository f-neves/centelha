//! O "Adicionar à Mesa" do bestiário: o que a janela pede ao banco e o que ela diz.
//!
//! A conta que a ilha faz (`bestiario.astro`, `abrirMesas`, `846-945` no site atual): quem está logado
//! (a [`crate::Auth`]), as mesas em que a pessoa é Mestre ([`game_master_tables_query`]), quais delas já têm a
//! criatura ([`creature_tables_query`]), e marcar e desmarcar ([`add_creature_mutation`],
//! [`remove_creature_mutation`]). Aqui estão os pedidos, a regra do duplicado, a ordem e os textos como
//! funções puras; quem manda o pedido é o [`crate::Client`], e a tela é da ilha.
//!
//! Paridade: `tests/parity/table-creatures.json`, gerado por `tools/parity/table-creatures.mjs`: os pedidos
//! vêm do `postgrest-js` do site atual rodando de verdade, e a regra do duplicado, os textos e a ordem são
//! trechos que o gerador **corta do arquivo da fonte** e executa (e para se ele mudou).
//!
//! Só escreve quem é Mestre da mesa, e quem decide é a regra do banco (R22); aqui nenhuma regra é decidida.

use std::cmp::Ordering;

use serde::Deserialize;
use serde_json::json;

use crate::client::Client;
use crate::config::Session;
use crate::group_text::{has, message};
use crate::http::Transport;
use crate::query::{Relation, Select};
use crate::rows::{Table, TableCreature, TableMember};
use crate::{Error, Mutation, Remote};

/// `from('mesa_criaturas').insert(entra.map((id) => ({ mesa_id: id, monstro_id })))`: a criatura entra
/// em cada mesa de `table_ids` (uma lista, mesmo com uma mesa só). A tela só chama com a lista não vazia.
pub fn add_creature_mutation(creature_id: &str, table_ids: &[&str]) -> Mutation {
    let rows: Vec<_> = table_ids
        .iter()
        .map(|id| json!({ "mesa_id": id, "monstro_id": creature_id }))
        .collect();
    Mutation::insert("mesa_criaturas", json!(rows))
}

/// `from('mesa_criaturas').delete().eq('monstro_id', criatura).in('mesa_id', saem)`: a criatura sai de
/// cada mesa de `table_ids`. A tela só chama com a lista não vazia.
pub fn remove_creature_mutation(creature_id: &str, table_ids: &[&str]) -> Mutation {
    Mutation::delete("mesa_criaturas")
        .eq("monstro_id", creature_id)
        .is_in("mesa_id", table_ids.iter().copied())
}

/// `from('mesa_membros').select('papel, mesa:mesas(id, nome)').eq('user_id', usuario).eq('papel', 'mestre')`:
/// só as mesas em que a pessoa é Mestre (`mesa_criaturas` é escrita de mestre).
pub fn game_master_tables_query(user_id: &str) -> Select<TableMember> {
    master_query(user_id)
}

/// O pedido de [`game_master_tables_query`] com a linha que for: a janela lê a magra ([`MasterRow`]).
fn master_query<R: Relation>(user_id: &str) -> Select<R> {
    Select::new()
        .columns("papel, mesa:mesas(id, nome)")
        .eq("user_id", user_id)
        .eq("papel", "mestre")
}

/// `from('mesa_criaturas').select('mesa_id').eq('monstro_id', criatura).in('mesa_id', mesas)`: quais das
/// mesas já têm a criatura.
pub fn creature_tables_query(creature_id: &str, table_ids: &[&str]) -> Select<TableCreature> {
    inside_query(creature_id, table_ids)
}

/// O pedido de [`creature_tables_query`] com a linha que for: a janela lê a magra ([`InsideRow`]).
fn inside_query<R: Relation>(creature_id: &str, table_ids: &[&str]) -> Select<R> {
    Select::new()
        .columns("mesa_id")
        .eq("monstro_id", creature_id)
        .is_in("mesa_id", table_ids.iter().copied())
}

/// `linhas.map((l) => l.mesa).filter(Boolean)`: a mesa embutida de cada linha, sem as que vieram sem ela.
pub fn game_master_tables(members: Vec<TableMember>) -> Vec<Table> {
    members.into_iter().filter_map(|m| m.table).collect()
}

/// `.sort((a, b) => String(a.nome).localeCompare(String(b.nome)))`: as mesas por nome. A comparação é de
/// quem chama (`centelha_engine::collate::compare`, o `localeCompare` de `'pt'`): este crate não depende
/// do motor. A ordenação é estável, como a do JavaScript.
pub fn order_tables(tables: &mut [Table], compare: impl Fn(&str, &str) -> Ordering) {
    tables.sort_by(|a, b| compare(&a.name, &b.name));
}

/// `/duplicate|unique/i.test(erro.message)`: a gravação que falhou porque a criatura já estava na mesa
/// não é erro para a tela (a caixa marcada é "está nesta mesa"). Só o ASCII muda de caixa.
pub fn is_duplicate_error(e: &Error) -> bool {
    let m = message(e);
    has(&m, "duplicate") || has(&m, "unique")
}

/// Um aviso da janela: o título e o texto (`uiAviso(texto, { titulo })`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Notice {
    pub title: &'static str,
    pub message: &'static str,
}

/// A pergunta que leva a outra página (`uiConfirmar(texto, { titulo, ok })`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ConfirmNotice {
    pub title: &'static str,
    pub message: &'static str,
    /// O rótulo do botão que confirma.
    pub confirm: &'static str,
}

/// O site foi montado sem a conta (`bestiario.astro:861`).
pub fn accounts_off_notice() -> Notice {
    Notice {
        title: "Sem mesas",
        message: "A área de contas ainda não está ligada neste site.",
    }
}

/// Quem não está logado (`bestiario.astro:867`): a pergunta, e o botão leva a [`sign_in_url`].
pub fn sign_in_prompt() -> ConfirmNotice {
    ConfirmNotice {
        title: "Precisa entrar",
        message: "Entre na sua conta para separar criaturas para as suas campanhas.",
        confirm: "Entrar",
    }
}

/// Para onde o "Entrar" leva: `${base}/entrar`, com a barra do fim do caminho base tirada (uma só, como
/// o `replace(/\/$/, '')` da fonte).
pub fn sign_in_url(base_path: &str) -> String {
    let base = base_path.strip_suffix('/').unwrap_or(base_path);
    format!("{base}/entrar")
}

/// A pessoa não é Mestre de mesa nenhuma (`bestiario.astro:880`).
pub fn no_tables_notice() -> Notice {
    Notice {
        title: "Nenhuma mesa",
        message: "Crie uma mesa primeiro para adicionar a criatura à ela.",
    }
}

/// A leitura das mesas falhou (`bestiario.astro:877`): `'Erro ao buscar suas mesas: ' + error.message`.
/// A gravação que falhou diz `'Erro: ' + error.message`, que é o [`crate::flow_error_text`].
pub fn load_tables_error_text(e: &Error) -> String {
    format!("Erro ao buscar suas mesas: {}", message(e))
}

// ------------------------------------------------------------ a janela, com a sessão

/// Uma mesa da janela: o `id` e o nome (a `mesa:mesas(id, nome)` embutida).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct TableRef {
    #[serde(default)]
    pub id: String,
    #[serde(rename = "nome", default)]
    pub name: String,
}

/// A linha de `mesa_membros` que a janela lê, como JSON solto: a janela só tira dela a mesa embutida. As linhas
/// inteiras ([`TableMember`], [`TableCreature`]), ou mesmo uma linha magra com `Deserialize`, levariam ao
/// pacote um leitor próprio; o do JSON solto o pacote já tem.
#[derive(Debug, Deserialize)]
#[serde(transparent)]
struct MasterRow(serde_json::Value);

impl Relation for MasterRow {
    const NAME: &'static str = "mesa_membros";
}

/// A linha de `mesa_criaturas` que a janela lê (só a mesa), como JSON solto.
#[derive(Debug, Deserialize)]
#[serde(transparent)]
struct InsideRow(serde_json::Value);

/// O texto de um campo do JSON solto; ausente, nulo ou de outro tipo, vazio.
fn text_of(v: &serde_json::Value, key: &str) -> String {
    v.get(key)
        .and_then(serde_json::Value::as_str)
        .unwrap_or_default()
        .to_owned()
}

impl Relation for InsideRow {
    const NAME: &'static str = "mesa_criaturas";
}

/// [`order_tables`] sobre as mesas da janela: estável, por inserção (as mesas de uma pessoa são poucas, e a
/// ordenação da biblioteca pesaria mais no pacote do que a lista toda).
pub fn order_table_refs(tables: &mut [TableRef], compare: impl Fn(&str, &str) -> Ordering) {
    for i in 1..tables.len() {
        let mut j = i;
        while j > 0 && compare(&tables[j - 1].name, &tables[j].name) == Ordering::Greater {
            tables.swap(j - 1, j);
            j -= 1;
        }
    }
}

/// O que a leitura das mesas da pessoa deu.
#[derive(Debug, Clone, PartialEq)]
pub enum MasterTables {
    /// As mesas em que ela é Mestre, por nome, e os `id` das que já têm a criatura.
    Read {
        tables: Vec<TableRef>,
        inside: Vec<String>,
    },
    /// O texto do erro ([`load_tables_error_text`]).
    Failed(String),
}

/// O que a janela do "Adicionar à Mesa" pede ao pacote da conta (`centelha_conta_api::table_creatures` o
/// implementa com a sessão e o cliente). Nenhuma chamada lança.
pub trait TableCreaturesApi {
    /// As mesas em que a pessoa é Mestre e quais delas já têm a criatura.
    fn master_tables(&self, creature_id: &str) -> impl Future<Output = Remote<MasterTables>>;
    /// Põe a criatura nas mesas de `add` e tira das de `remove`; o erro é o texto do aviso.
    fn save_creature_tables(
        &self,
        creature_id: &str,
        add: &[&str],
        remove: &[&str],
    ) -> impl Future<Output = Remote<Result<(), String>>>;
}

impl<T: Transport> Client<T> {
    /// As mesas de `user_id` em que ele é Mestre, em ordem de nome por `compare`, e as que já têm a criatura.
    ///
    /// No site atual, a falha da segunda leitura passava calada e a janela abria com tudo desmarcado (e o
    /// "Salvar" não tirava a criatura de mesa nenhuma); aqui ela é erro, como a primeira (regra 9).
    pub async fn read_master_tables(
        &self,
        session: &Session,
        user_id: &str,
        creature_id: &str,
        compare: impl Fn(&str, &str) -> Ordering,
    ) -> MasterTables {
        let members: Vec<MasterRow> = match self.select(session, &master_query(user_id)).await {
            Ok(m) => m,
            Err(e) => return MasterTables::Failed(load_tables_error_text(&e)),
        };
        let mut tables: Vec<TableRef> = members
            .iter()
            .filter_map(|m| m.0.get("mesa").filter(|t| t.is_object()))
            .map(|t| TableRef {
                id: text_of(t, "id"),
                name: text_of(t, "nome"),
            })
            .collect();
        order_table_refs(&mut tables, compare);
        if tables.is_empty() {
            return MasterTables::Read {
                tables,
                inside: Vec::new(),
            };
        }
        let ids: Vec<&str> = tables.iter().map(|t| t.id.as_str()).collect();
        let inside: Result<Vec<InsideRow>, _> =
            self.select(session, &inside_query(creature_id, &ids)).await;
        match inside {
            Ok(rows) => MasterTables::Read {
                inside: rows.iter().map(|r| text_of(&r.0, "mesa_id")).collect(),
                tables,
            },
            Err(e) => MasterTables::Failed(load_tables_error_text(&e)),
        }
    }

    /// Grava o "Salvar" da janela: primeiro o que entra (o duplicado vale como feito), depois o que sai. O
    /// primeiro erro para tudo e vira o texto `Erro: ...` ([`crate::flow_error_text`]).
    pub async fn save_creature_tables(
        &self,
        session: &Session,
        creature_id: &str,
        add: &[&str],
        remove: &[&str],
    ) -> Result<(), String> {
        if !add.is_empty()
            && let Err(e) = self
                .write(session, &add_creature_mutation(creature_id, add))
                .await
            && !is_duplicate_error(&e)
        {
            return Err(crate::flow_error_text(&e));
        }
        if !remove.is_empty()
            && let Err(e) = self
                .write(session, &remove_creature_mutation(creature_id, remove))
                .await
        {
            return Err(crate::flow_error_text(&e));
        }
        Ok(())
    }
}
