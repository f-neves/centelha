//! As preferências de leitura na conta (tarefa 105, F12): `profiles.config` de quem entrou (migração 9, a política
//! que já existe deixa cada um ler e gravar só o próprio perfil).
//!
//! | o que a página faz | no site atual (`src/lib/config-site.ts`) | aqui |
//! |---|---|---|
//! | ler (`sincronizarDaConta`) | `from('profiles').select('config').eq('id', user.id).maybeSingle()` | [`config_query`] |
//! | gravar (`salvarNaConta`) | `from('profiles').update({ config: cfg }).eq('id', user.id)` | [`config_mutation`] |
//!
//! A tela (`centelha_telas::preferencias`) escreve contra o trait [`PreferencesApi`] e não conhece o Supabase.

use std::future::Future;

use serde::Deserialize;
use serde_json::{Map, Value, json};

use crate::mutation::Mutation;
use crate::query::{Relation, Select};

/// `{ config }` de `profiles`.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct ConfigRow {
    #[serde(default)]
    pub config: Value,
}

impl Relation for ConfigRow {
    const NAME: &'static str = "profiles";
}

/// `from('profiles').select('config').eq('id', user.id)`.
#[must_use]
pub fn config_query(user_id: &str) -> Select<ConfigRow> {
    Select::new().columns("config").eq("id", user_id)
}

/// `from('profiles').update({ config }).eq('id', user.id)`.
#[must_use]
pub fn config_mutation(user_id: &str, config: &Map<String, Value>) -> Mutation {
    Mutation::update("profiles", json!({ "config": config })).eq("id", user_id)
}

/// O que a leitura da conta devolveu.
#[derive(Debug, Clone, PartialEq)]
pub enum AccountConfig {
    /// Sem sessão (ou sem o Supabase configurado): as preferências ficam neste aparelho.
    NoAccount,
    /// Há conta, mas nada guardado nela ainda (o `config` nulo, ou o que não é objeto).
    Empty,
    /// O que a conta guardou.
    Found(Map<String, Value>),
    /// A sessão venceu e a rede não deixou renová-la, ou o servidor recusou a leitura.
    Failed,
}

/// A leitura, com o `id` da conta lida (`None` quando não houve conta). A gravação confere que a sessão ainda é
/// dessa conta (tarefa 123): trocada noutra aba, a config de uma conta iria para o perfil da outra.
#[derive(Debug, Clone, PartialEq)]
pub struct ConfigRead {
    pub config: AccountConfig,
    pub owner: Option<String>,
}

/// O que a gravação deu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConfigSaved {
    /// A conta gravou.
    Done,
    /// Sem sessão, sem rede ou recusada: fica neste aparelho.
    Failed,
    /// A sessão agora é de outra conta: nada foi pedido.
    OtherAccount,
}

/// A conta das preferências: o que a tela de `configuracoes/` pede.
pub trait PreferencesApi {
    /// `sincronizarDaConta`, sem aplicar (quem aplica é a tela).
    fn read_config(&self) -> impl Future<Output = ConfigRead>;
    /// `salvarNaConta`, só se a sessão ainda for de `owner`.
    fn save_config(
        &self,
        owner: &str,
        config: &Map<String, Value>,
    ) -> impl Future<Output = ConfigSaved>;
}

/// O `config` lido: só o objeto vale (o site atual aceitava qualquer valor "verdadeiro", regra 9).
#[must_use]
pub fn account_config(row: Option<ConfigRow>) -> AccountConfig {
    match row.map(|r| r.config) {
        Some(Value::Object(m)) => AccountConfig::Found(m),
        _ => AccountConfig::Empty,
    }
}
