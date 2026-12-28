//! As páginas `conta/` (F2) e `admin/` (F11): os textos, os casos que a tela recebe e os traits que o pacote da
//! conta implementa com a sessão (tarefa 106).
//!
//! Port do `<script>` de `src/pages/conta.astro` e de `src/pages/admin.astro` do site atual (05ec83bc), sem a
//! senha (R41: no Rust a entrada é por link no e-mail). Ficam:
//! - em `conta/`, "Excluir minha conta" (`excluir_minha_conta`), com as duas confirmações do atual, e depois sair
//!   e voltar ao início;
//! - em `admin/`, a lista das contas (`admin_listar_contas`) e o "Excluir" de cada uma (`admin_excluir_conta`).
//!
//! A `admin/` só abre quando `eh_admin` responde `true` ([`Client::is_admin`]: qualquer falha é "não admin",
//! R22). Isso é um portão de interface: quem decide de verdade é o banco, que confere `eh_admin()` dentro de
//! `admin_listar_contas` (a lista vem vazia para os outros) e de `admin_excluir_conta` (`nao permitido`).
//!
//! [`Client::is_admin`]: crate::Client::is_admin

use std::future::Future;

use crate::error::Error;
use crate::group_text::message;
use crate::rows::Account;

/// `conta/`: a primeira confirmação de "Excluir minha conta".
pub const DELETE_MY_TITLE: &str = "Excluir conta";
pub const DELETE_MY_TEXT: &str = "Tem certeza que quer excluir sua conta? Não dá para desfazer.";
pub const DELETE_MY_OK: &str = "Quero excluir";
/// `conta/`: a segunda.
pub const DELETE_MY_AGAIN_TITLE: &str = "Última confirmação";
pub const DELETE_MY_AGAIN_TEXT: &str =
    "Confirme mais uma vez: excluir definitivamente sua conta e seus dados?";
pub const DELETE_MY_AGAIN_OK: &str = "Excluir definitivamente";

/// `admin/`: a confirmação do "Excluir" de uma conta.
pub const DELETE_ACCOUNT_TITLE: &str = "Excluir conta";
pub const DELETE_ACCOUNT_OK: &str = "Excluir";

/// A pergunta do "Excluir" usa o e-mail, o nome ou o id da conta.
#[must_use]
pub fn delete_account_text(label: &str) -> String {
    format!("Excluir a conta {label} e todos os dados dela?")
}

/// `conta/`: a sessão passou a ser de outra conta (noutra aba) entre abrir a página e confirmar a exclusão. Nada
/// foi excluído; a página recarrega com a conta de agora (tarefa 125).
pub const OTHER_ACCOUNT_TEXT: &str = "A sessão agora é de outra conta (entrou noutra aba). Nada foi excluído: a página vai abrir de novo.";

/// `admin/`: a confirmação de tornar admin e a de tirar.
pub const MAKE_ADMIN: &str = "Tornar admin";
pub const REMOVE_ADMIN: &str = "Tirar admin";

/// A pergunta de tornar ou tirar o admin. `who` é o nome e o e-mail da conta.
#[must_use]
pub fn set_admin_text(who: &str, admin: bool) -> String {
    if admin {
        format!(
            "Tornar {who} admin do site? Um admin vê todas as contas, pode excluí-las e escolhe quem mais é admin."
        )
    } else {
        format!("Tirar o admin de {who}? A conta continua, sem acesso à Administração.")
    }
}

/// Por que o botão da própria linha está apagado.
pub const OWN_ADMIN_TEXT: &str = "Você não pode tirar o próprio admin: peça a outro admin.";
pub const LAST_ADMIN_TEXT: &str = "Esta é a única conta de admin: promova outra antes.";
/// A conta dona do site: por que os botões dela estão apagados, e a recusa `conta_dona` do banco.
pub const OWNER_TEXT: &str = "Esta é a conta dona do site: ninguém tira o admin dela nem a exclui.";
/// A sessão passou a ser de outra conta (noutra aba) entre a lista e a confirmação.
pub const OTHER_ADMIN_TEXT: &str =
    "A sessão agora é de outra conta (entrou noutra aba). Nada mudou: a lista vai abrir de novo.";

/// A recusa do banco ao tornar ou tirar o admin.
#[must_use]
pub fn set_admin_error_text(e: &Error) -> String {
    let m = message(e);
    match m.as_ref() {
        "sem_permissao" => "Só um admin pode fazer isso.".to_owned(),
        "ultimo_admin" => LAST_ADMIN_TEXT.to_owned(),
        "a_si_mesmo" => OWN_ADMIN_TEXT.to_owned(),
        "conta_dona" => OWNER_TEXT.to_owned(),
        "conta_inexistente" => "Essa conta não existe mais.".to_owned(),
        // o banco sem a função (`PGRST202`)
        m if m.contains("Could not find the function") => {
            "O banco ainda não deixa mudar quem é admin.".to_owned()
        }
        m => format!("Erro: {m}"),
    }
}

/// `'Erro: ' + error.message`, o texto das falhas das duas páginas. As duas recusas dos gatilhos de `admins`, que
/// valem também ao excluir a conta, saem em palavras.
#[must_use]
pub fn account_error_text(e: &Error) -> String {
    let m = message(e);
    match m.as_ref() {
        "conta_dona" => OWNER_TEXT.to_owned(),
        "ultimo_admin" => LAST_ADMIN_TEXT.to_owned(),
        m => format!("Erro: {m}"),
    }
}

/// A lista das contas quando o banco recusa: só a mensagem (`error.message`, sem o "Erro: "), como o atual a
/// põe na tabela.
#[must_use]
pub fn accounts_error_text(e: &Error) -> String {
    message(e).into_owned()
}

/// O que a abertura de `conta/` dá.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AccountRead {
    /// Sem sessão: a página pede a entrada.
    NoSession,
    /// A sessão venceu e a rede não deixou renová-la.
    Unreachable,
    /// A conta: o `id` (a exclusão confere que a sessão ainda é dela), o e-mail da sessão e se ela é de admin (o
    /// link "Administração").
    Ready {
        user_id: String,
        email: String,
        is_admin: bool,
    },
}

/// O que a abertura de `admin/` dá.
#[derive(Debug, Clone, PartialEq)]
pub enum AdminRead {
    /// Outra leitura começou enquanto esta esperava a resposta.
    Superseded,
    NoSession,
    Unreachable,
    /// `eh_admin` não respondeu `true` (inclusive quando falhou): "Acesso restrito.".
    NotAdmin,
    /// Admin: o `id` de quem está (o "(você)"), o da conta dona e a lista, ou o texto da recusa.
    Ready {
        user_id: String,
        /// `None` quando o banco não diz (a função ainda não existe, ou a leitura falhou): a tela segue sem a marca,
        /// e o banco recusa do mesmo jeito.
        owner: Option<String>,
        accounts: Result<Vec<Account>, String>,
    },
}

/// O que uma exclusão deu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Deleted {
    /// O id da conta que fez a exclusão.
    Done(String),
    /// O texto da falha ("Erro: ...").
    Failed(String),
    NoSession,
    Unreachable,
    /// A sessão é de outra conta que não a mostrada: nada foi pedido (tarefa 125).
    OtherAccount,
}

/// O que tornar ou tirar o admin deu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AdminSet {
    /// A conta está como se pediu.
    Done,
    /// O texto da recusa ou da falha.
    Failed(String),
    NoSession,
    Unreachable,
    /// A sessão é de outra conta que não a da lista: nada foi pedido.
    OtherAccount,
}

/// O que a tela de `conta/` pede ao pacote da conta.
pub trait AccountApi {
    /// O e-mail da sessão e o `eh_admin`.
    fn read_account(&self) -> impl Future<Output = AccountRead>;
    /// `excluir_minha_conta`, só se a sessão ainda for de `user_id` (a conta mostrada): o banco exclui pela sessão
    /// (`auth.uid()`), e com outra aba logada noutra conta seria ela a excluída.
    fn delete_my_account(&self, user_id: &str) -> impl Future<Output = Deleted>;
    /// Sai se a sessão guardada ainda for da conta excluída.
    fn sign_out_if_current(&self, user_id: &str) -> impl Future<Output = ()>;
}

/// O que a tela de `admin/` pede ao pacote da conta.
pub trait AdminApi {
    /// O `eh_admin` e, se for admin, a lista.
    fn read_admin(&self) -> impl Future<Output = AdminRead>;
    /// `admin_excluir_conta`.
    fn delete_account(&self, user_id: &str) -> impl Future<Output = Deleted>;
    /// `admin_definir_admin`, só se a sessão ainda for de `actor` (quem a lista mostra como "você").
    fn set_admin(&self, actor: &str, user_id: &str, admin: bool) -> impl Future<Output = AdminSet>;
}
