//! As preferências de leitura na conta (tarefa 105): ler e gravar `profiles.config` de quem entrou, com a sessão
//! do navegador (`sincronizarDaConta` e `salvarNaConta` de `src/lib/config-site.ts`). Os pedidos são do
//! `centelha-supabase` ([`config_query`], [`config_mutation`]); aqui entra só a sessão.

use centelha_supabase::{
    AccountConfig, Auth, Client, ConfigRead, ConfigSaved, SessionStorage, Transport,
    account_config, config_mutation, config_query,
};
use serde_json::{Map, Value};

use crate::tables::{Access, access};

/// Lê o `config` da conta: sem sessão, [`AccountConfig::NoAccount`]; a rede ou o servidor recusando,
/// [`AccountConfig::Failed`]. O `owner` é a conta lida, só quando a leitura deu.
pub async fn read_config<T: Transport, S: SessionStorage>(
    auth: &Auth<S>,
    client: &Client<T>,
    now_ms: i64,
) -> ConfigRead {
    let none = |config| ConfigRead {
        config,
        owner: None,
    };
    match access(auth, client, now_ms).await {
        Access::NoSession => none(AccountConfig::NoAccount),
        Access::Unreachable => none(AccountConfig::Failed),
        Access::Ready { session, user_id } => {
            match client.maybe_single(&session, &config_query(&user_id)).await {
                Ok(row) => ConfigRead {
                    config: account_config(row),
                    owner: Some(user_id),
                },
                Err(_) => none(AccountConfig::Failed),
            }
        }
    }
}

/// Grava o `config` na conta `owner` (a que a tela leu). Sem sessão ou com a gravação recusada,
/// [`ConfigSaved::Failed`] (o site atual: "Salvo neste aparelho."); com a sessão de outra conta (trocada noutra
/// aba), [`ConfigSaved::OtherAccount`], sem pedir nada (tarefa 123).
pub async fn save_config<T: Transport, S: SessionStorage>(
    auth: &Auth<S>,
    client: &Client<T>,
    now_ms: i64,
    owner: &str,
    config: &Map<String, Value>,
) -> ConfigSaved {
    match access(auth, client, now_ms).await {
        Access::Ready { user_id, .. } if user_id != owner => ConfigSaved::OtherAccount,
        Access::Ready { session, user_id } => {
            if client
                .write(&session, &config_mutation(&user_id, config))
                .await
                .is_ok()
            {
                ConfigSaved::Done
            } else {
                ConfigSaved::Failed
            }
        }
        _ => ConfigSaved::Failed,
    }
}
