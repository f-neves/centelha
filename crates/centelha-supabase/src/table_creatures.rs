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

use serde_json::json;

use crate::group_text::{has, message};
use crate::query::Select;
use crate::rows::{Table, TableCreature, TableMember};
use crate::{Error, Mutation};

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
    Select::new()
        .columns("papel, mesa:mesas(id, nome)")
        .eq("user_id", user_id)
        .eq("papel", "mestre")
}

/// `from('mesa_criaturas').select('mesa_id').eq('monstro_id', criatura).in('mesa_id', mesas)`: quais das
/// mesas já têm a criatura.
pub fn creature_tables_query(creature_id: &str, table_ids: &[&str]) -> Select<TableCreature> {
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
