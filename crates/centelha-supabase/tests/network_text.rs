//! O texto de uma falha de rede, por biblioteca do site atual, com o erro do Chrome
//! (`TypeError` / `Failed to fetch`): o `postgrest-js` escreve `nome: mensagem`, e o
//! Storage e a sessão (`storage-js` e `auth-js`) só a mensagem. A tabela do que cada
//! tela do site mostra está no relatório da tarefa 061b.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "arquivo de teste: a falha do teste é o aviso"
)]

use std::future::Future;
use std::pin::pin;
use std::task::{Context, Poll, Waker};

use centelha_supabase::{
    AuthErrorKind, Bucket, Client, Config, Error, Request, Response, Session, StorageErrorKind,
    Transport, claim_sheet_error_text, flow_error_text, js_error_text, record_strikes_error_text,
};

fn block_on<F: Future>(f: F) -> F::Output {
    let mut f = pin!(f);
    let mut cx = Context::from_waker(Waker::noop());
    loop {
        if let Poll::Ready(v) = f.as_mut().poll(&mut cx) {
            return v;
        }
    }
}

/// O que o Chrome devolve com o servidor fora.
fn chrome() -> Error {
    Error::Transport {
        name: "TypeError".into(),
        message: "Failed to fetch".into(),
    }
}

struct Down;

impl Transport for Down {
    async fn send(&self, _: Request) -> Result<Response, Error> {
        Err(chrome())
    }
}

fn client() -> Client<Down> {
    Client::new(
        Config::new("https://abcd.exemplo.invalid", "anon-de-teste"),
        Down,
    )
}

#[test]
fn postgrest_screens_show_name_and_message() {
    // Conta, excluir; Personagem e fluxo; Admin, excluir: `Erro: TypeError: Failed to fetch`
    assert_eq!(
        flow_error_text(&chrome()),
        "Erro: TypeError: Failed to fetch"
    );
    // Admin, lista; Mesas ("Não deu para criar: ", "Código inválido ou erro: "): o texto cru
    assert_eq!(
        js_error_text("TypeError", "Failed to fetch"),
        "TypeError: Failed to fetch"
    );
    // Grupo: a gravação dos lances (`'Erro: ' + error.message`)
    assert_eq!(
        record_strikes_error_text(&chrome()),
        "Erro: TypeError: Failed to fetch"
    );
    // o erro de rede do nativo (sem nome) segue com o texto inteiro
    assert_eq!(
        flow_error_text(&Error::transport("connection refused")),
        "Erro: connection refused"
    );
}

#[test]
fn the_group_claim_screen_cuts_the_prefix_like_the_site() {
    // Grupo, reivindicar: `m.replace(/^.*?:\s*/, '')` tira o `TypeError: `
    assert_eq!(claim_sheet_error_text(&chrome()), "Failed to fetch");
}

#[test]
fn storage_shows_only_the_message() {
    // Enviar imagem, anexo: `Erro ao enviar imagem: Failed to fetch`
    let e = block_on(client().create_signed_url(
        &Session::new("token-de-teste"),
        Bucket::Characters,
        "a/b.png",
        60,
    ))
    .unwrap_err();
    assert_eq!(e.kind, StorageErrorKind::Unknown);
    assert_eq!(e.message, "Failed to fetch");
}

#[test]
fn the_session_shows_only_the_message() {
    // auth-js: `AuthRetryableFetchError('Failed to fetch', 0)`
    let e = block_on(client().send_login_link("jogador@exemplo.invalid", None)).unwrap_err();
    assert_eq!(e.kind, AuthErrorKind::RetryableFetch);
    assert_eq!(e.message, "Failed to fetch");
    assert_eq!(e.status, Some(0));
}
