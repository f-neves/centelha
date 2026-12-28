//! As funções do banco da mesa e da conta, tipadas, como o site atual as chama.
//!
//! O pedido é o `rpc(nome, args)` do `postgrest-js` ([`Mutation::rpc`]); a
//! segurança é do banco (ADR 0007, R22): cada função confere sozinha quem pode e
//! levanta uma exceção de texto quando não pode, que o site mostra como
//! `'Erro: ' + error.message`.
//!
//! | função | argumentos | devolve | quem pode (conferido no banco) | exceções |
//! |---|---|---|---|---|
//! | `criar_mesa` (`migracao.sql:146`) | `p_nome`, `p_descricao` | a `mesas` criada | quem tem sessão; vira o mestre e o primeiro membro | `nao autenticado` |
//! | `entrar_na_mesa` (`migracao.sql:158`) | `p_codigo` | a `mesas` do código | quem tem sessão; entra como jogador (se já está, nada muda) | `nao autenticado`, `codigo invalido` |
//! | `regenerar_codigo` (`migracao-2.sql:66`) | `p_mesa` | o código novo (6 caracteres hexadecimais: 0 a 9 e A a F) | o mestre da mesa (`eh_mestre`) | `nao permitido` |
//! | `excluir_minha_conta` (`migracao-3.sql:29`) | nenhum | nada | quem tem sessão; apaga a própria conta | `nao autenticado` |
//! | `admin_listar_contas` (`migracao-3.sql:39`) | nenhum | as contas (`id`, `nome`, `email`, `is_admin`, `criado_em`) | só quem `eh_admin()` (para os outros a lista vem vazia) | nenhuma |
//! | `admin_excluir_conta` (`migracao-3.sql:54`) | `p_uid` | nada | só quem `eh_admin()` | `nao permitido` |
//! | `admin_definir_admin` (G025) | `p_uid`, `p_admin` | `true` se mudou, `false` se já era assim | só quem `eh_admin()` | `sem_permissao`, `ultimo_admin`, `a_si_mesmo`, `conta_dona`, `conta_inexistente`, `pedido_invalido` |
//! | `admin_conta_dona` (`admin-dona.sql`) | nenhum | o `id` da conta dona do site | só quem `eh_admin()` (para os outros, nulo) | nenhuma; antes da migração, 404 `PGRST202` |
//!
//! `admin_definir_senha` não está aqui: no Rust não há senha (R41).

use serde_json::{Value, json};

use crate::client::Client;
use crate::config::Session;
use crate::error::Error;
use crate::http::Transport;
use crate::mutation::Mutation;
use crate::rows::{Account, Table};

/// `rpc('criar_mesa', { p_nome, p_descricao })`.
pub fn create_table_mutation(name: &str, description: &str) -> Mutation {
    Mutation::rpc(
        "criar_mesa",
        Some(json!({ "p_nome": name, "p_descricao": description })),
    )
}

/// `rpc('entrar_na_mesa', { p_codigo })`.
pub fn join_table_mutation(code: &str) -> Mutation {
    Mutation::rpc("entrar_na_mesa", Some(json!({ "p_codigo": code })))
}

/// `rpc('regenerar_codigo', { p_mesa })`.
pub fn regenerate_invite_code_mutation(table_id: &str) -> Mutation {
    Mutation::rpc("regenerar_codigo", Some(json!({ "p_mesa": table_id })))
}

/// `rpc('excluir_minha_conta')`.
pub fn delete_my_account_mutation() -> Mutation {
    Mutation::rpc("excluir_minha_conta", None)
}

/// `rpc('admin_listar_contas')`.
pub fn list_accounts_mutation() -> Mutation {
    Mutation::rpc("admin_listar_contas", None)
}

/// `rpc('admin_conta_dona')`.
pub(crate) fn owner_mutation() -> Mutation {
    Mutation::rpc("admin_conta_dona", None)
}

/// `rpc('admin_excluir_conta', { p_uid })`.
pub fn delete_account_mutation(user_id: &str) -> Mutation {
    Mutation::rpc("admin_excluir_conta", Some(json!({ "p_uid": user_id })))
}

/// `rpc('admin_definir_admin', { p_uid, p_admin })`.
pub(crate) fn set_admin_mutation(user_id: &str, admin: bool) -> Mutation {
    Mutation::rpc(
        "admin_definir_admin",
        Some(json!({ "p_uid": user_id, "p_admin": admin })),
    )
}

fn decode<V: serde::de::DeserializeOwned>(data: Value) -> Result<V, Error> {
    serde_json::from_value(data).map_err(|e| Error::Decode(e.to_string()))
}

impl<T: Transport> Client<T> {
    /// Cria a mesa e vira o mestre dela. A chamada não se repete.
    pub async fn create_table(
        &self,
        session: &Session,
        name: &str,
        description: &str,
    ) -> Result<Table, Error> {
        let w = self
            .write(session, &create_table_mutation(name, description))
            .await?;
        decode(w.data)
    }

    /// Entra na mesa pelo código de convite (o banco o põe em maiúsculas e tira as bordas).
    pub async fn join_table(&self, session: &Session, code: &str) -> Result<Table, Error> {
        let w = self.write(session, &join_table_mutation(code)).await?;
        decode(w.data)
    }

    /// Troca o código de convite (só o mestre) e devolve o novo.
    pub async fn regenerate_invite_code(
        &self,
        session: &Session,
        table_id: &str,
    ) -> Result<String, Error> {
        let w = self
            .write(session, &regenerate_invite_code_mutation(table_id))
            .await?;
        decode(w.data)
    }

    /// Exclui a própria conta e tudo dela.
    pub async fn delete_my_account(&self, session: &Session) -> Result<(), Error> {
        self.write(session, &delete_my_account_mutation())
            .await
            .map(|_| ())
    }

    /// As contas do site (só o admin vê; para os outros vem vazia).
    pub async fn list_accounts(&self, session: &Session) -> Result<Vec<Account>, Error> {
        let w = self.write(session, &list_accounts_mutation()).await?;
        if w.data.is_null() {
            return Ok(Vec::new());
        }
        decode(w.data)
    }

    /// O `id` da conta dona do site (só o admin fica sabendo).
    pub async fn owner_account(&self, session: &Session) -> Result<Option<String>, Error> {
        decode(self.write(session, &owner_mutation()).await?.data)
    }

    /// Torna a conta admin, ou tira o admin dela (só o admin; o banco confere). Repetir o que já é não é erro.
    pub async fn set_admin(
        &self,
        session: &Session,
        user_id: &str,
        admin: bool,
    ) -> Result<(), Error> {
        self.write(session, &set_admin_mutation(user_id, admin))
            .await
            .map(|_| ())
    }

    /// Exclui uma conta (só o admin; o banco confere).
    pub async fn delete_account(&self, session: &Session, user_id: &str) -> Result<(), Error> {
        self.write(session, &delete_account_mutation(user_id))
            .await
            .map(|_| ())
    }
}
