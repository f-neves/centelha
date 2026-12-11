//! As preferências de leitura na conta (tarefa 105): ler e gravar `profiles.config` de quem entrou, com a sessão
//! do navegador (`sincronizarDaConta` e `salvarNaConta` de `src/lib/config-site.ts`). Os pedidos são do
//! `centelha-supabase` ([`config_query`], [`config_mutation`]); aqui entra só a sessão.

use centelha_supabase::{
    AccountConfig, Auth, Client, SessionStorage, Transport, account_config, config_mutation,
    config_query,
};
use serde_json::{Map, Value};

use crate::tables::{Access, access};

/// Lê o `config` da conta: sem sessão, [`AccountConfig::NoAccount`]; a rede ou o servidor recusando,
/// [`AccountConfig::Failed`].
pub async fn read_config<T: Transport, S: SessionStorage>(
    auth: &Auth<S>,
    client: &Client<T>,
    now_ms: i64,
) -> AccountConfig {
    match access(auth, client, now_ms).await {
        Access::NoSession => AccountConfig::NoAccount,
        Access::Unreachable => AccountConfig::Failed,
        Access::Ready { session, user_id } => {
            match client.maybe_single(&session, &config_query(&user_id)).await {
                Ok(row) => account_config(row),
                Err(_) => AccountConfig::Failed,
            }
        }
    }
}

/// Grava o `config` na conta; `false` sem sessão ou com a gravação recusada (o site atual: "Salvo neste aparelho.").
pub async fn save_config<T: Transport, S: SessionStorage>(
    auth: &Auth<S>,
    client: &Client<T>,
    now_ms: i64,
    config: &Map<String, Value>,
) -> bool {
    match access(auth, client, now_ms).await {
        Access::Ready { session, user_id } => client
            .write(&session, &config_mutation(&user_id, config))
            .await
            .is_ok(),
        _ => false,
    }
}
