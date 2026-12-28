//! `conta/` e `admin/` (F2 e F11, tarefa 106) com a sessão: o e-mail de quem está, o `eh_admin`, excluir a própria
//! conta, a lista das contas e excluir uma delas. Os textos e os casos são do `centelha-supabase`
//! (`account_page`); aqui estão só a sessão e as chamadas.
//!
//! Sem sessão não há dado (R22). O `eh_admin` que falha vale "não admin" (`Client::is_admin`).

use centelha_supabase::{
    AccountApi, AccountRead, AdminApi, AdminRead, AdminSet, Deleted, NoSession, SessionStorage,
    Transport, account_error_text, accounts_error_text, set_admin_error_text,
};

use crate::tables::{Access, SessionApi, access};

impl<T: Transport, S: SessionStorage> AccountApi for SessionApi<'_, T, S> {
    async fn read_account(&self) -> AccountRead {
        let stored = match self.auth().session(self.client(), self.now()).await {
            Ok(stored) => stored,
            Err(NoSession::Unreachable) => return AccountRead::Unreachable,
            Err(_) => return AccountRead::NoSession,
        };
        let (Some(session), Some(user_id)) = (stored.session(), stored.user_id()) else {
            return AccountRead::NoSession;
        };
        let (user_id, email) = (
            user_id.to_owned(),
            stored.email().unwrap_or_default().to_owned(),
        );
        let is_admin = self.client().is_admin(Some(&session)).await;
        AccountRead::Ready {
            user_id,
            email,
            is_admin,
        }
    }

    async fn delete_my_account(&self, user_id: &str) -> Deleted {
        let session = match access(self.auth(), self.client(), self.now()).await {
            // outra aba entrou noutra conta: o banco excluiria essa (tarefa 125)
            Access::Ready { user_id: now, .. } if now != user_id => return Deleted::OtherAccount,
            Access::Ready { session, .. } => session,
            Access::NoSession => return Deleted::NoSession,
            Access::Unreachable => return Deleted::Unreachable,
        };
        match self.client().delete_my_account(&session).await {
            Ok(()) => Deleted::Done(user_id.to_owned()),
            Err(e) => Deleted::Failed(account_error_text(&e)),
        }
    }

    async fn sign_out_if_current(&self, user_id: &str) {
        self.auth()
            .sign_out_if_current(self.client(), user_id)
            .await;
    }
}

impl<T: Transport, S: SessionStorage> AdminApi for SessionApi<'_, T, S> {
    async fn read_admin(&self) -> AdminRead {
        let (session, user_id) = match access(self.auth(), self.client(), self.now()).await {
            Access::Ready { session, user_id } => (session, user_id),
            Access::NoSession => return AdminRead::NoSession,
            Access::Unreachable => return AdminRead::Unreachable,
        };
        if !self.client().is_admin(Some(&session)).await {
            return AdminRead::NotAdmin;
        }
        let accounts = self
            .client()
            .list_accounts(&session)
            .await
            .map_err(|e| accounts_error_text(&e));
        let owner = self.client().owner_account(&session).await.ok().flatten();
        AdminRead::Ready {
            user_id,
            owner,
            accounts,
        }
    }

    async fn delete_account(&self, user_id: &str) -> Deleted {
        let (session, actor) = match access(self.auth(), self.client(), self.now()).await {
            Access::Ready { session, user_id } => (session, user_id),
            Access::NoSession => return Deleted::NoSession,
            Access::Unreachable => return Deleted::Unreachable,
        };
        match self.client().delete_account(&session, user_id).await {
            Ok(()) => Deleted::Done(actor),
            Err(e) => Deleted::Failed(account_error_text(&e)),
        }
    }

    async fn set_admin(&self, actor: &str, user_id: &str, admin: bool) -> AdminSet {
        let session = match access(self.auth(), self.client(), self.now()).await {
            Access::Ready { user_id: now, .. } if now != actor => return AdminSet::OtherAccount,
            Access::Ready { session, .. } => session,
            Access::NoSession => return AdminSet::NoSession,
            Access::Unreachable => return AdminSet::Unreachable,
        };
        match self.client().set_admin(&session, user_id, admin).await {
            Ok(()) => AdminSet::Done,
            Err(e) => AdminSet::Failed(set_admin_error_text(&e)),
        }
    }
}
