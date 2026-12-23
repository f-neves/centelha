//! A jogada contra o servidor de mentira (tarefa 145, fatia 4): o pedido, o que cada resposta quer dizer e o que se manda
//! de novo.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "arquivo de teste: a falha do teste é o aviso"
)]

mod server;

use std::cell::Cell;

use centelha_mesa_jogador::play::{LOST_WAIT_MS, Played, QUEUE_WAITS_MS, play};
use centelha_mesa_rede::session::{GESTURE_MS, NO_CONNECTION, SESSION_OVER, TOO_LATE};
use centelha_supabase::Method;
use server::{COMBAT, Reply, Server, URL, block_on, session};

const ID: &str = "00000000-0000-4000-8000-0000000001d1";
const INTENT: &str = r#"{"v":1,"tipo":"virar","peca":3,"direcao":[0,1]}"#;

fn reply(status: u16, body: &str) -> Reply {
    Some((status, body.to_owned()))
}

/// Manda uma jogada com as respostas dadas; devolve como acabou, quantos pedidos saíram e as esperas.
fn send(replies: &[Reply], luck: f64) -> (Played, Server) {
    let s = Server::default();
    s.replies.borrow_mut().extend(replies.iter().cloned());
    let out = block_on(play(&session(&s, true), ID, INTENT, luck, &|| true));
    (out, s)
}

#[test]
fn the_move_goes_out_once_with_the_exact_intent() {
    let (out, s) = send(&[reply(200, r#"{"ok":true}"#)], 0.0);
    assert_eq!(out, Played::Done);
    let asked = s.asked.borrow();
    assert_eq!(asked.len(), 1);
    let r = &asked[0];
    assert_eq!(r.method, Method::Post);
    assert_eq!(
        r.url,
        format!("{URL}/functions/v1/mesa-intencao?acao=jogada&combate={COMBAT}&id={ID}")
    );
    assert_eq!(r.body.as_deref(), Some(INTENT));
    let has = |k: &str, v: &str| {
        r.headers
            .iter()
            .any(|(a, b)| a.eq_ignore_ascii_case(k) && b == v)
    };
    assert!(has("authorization", "Bearer tok"), "{:?}", r.headers);
}

#[test]
fn what_is_final_is_not_sent_again() {
    let failed = |t: &str| Played::Failed(t.to_owned());
    for (r, want) in [
        (
            reply(
                200,
                r#"{"recusa":"nao_alcanca","frase":"a peça não alcança a porta"}"#,
            ),
            Played::Refused("a peça não alcança a porta".to_owned()),
        ),
        (reply(429, r#"{"erro":"muitos_pedidos"}"#), Played::TooFast),
        (reply(401, "{}"), failed(SESSION_OVER)),
        (
            reply(404, r#"{"erro":"combate_inexistente"}"#),
            failed("este combate não existe, ou você não está na mesa dele"),
        ),
        (
            reply(409, r#"{"erro":"combate_encerrado"}"#),
            failed("este combate foi encerrado"),
        ),
        (
            reply(413, r#"{"erro":"intencao_grande"}"#),
            failed("o caminho é grande demais"),
        ),
        (
            reply(400, r#"{"erro":"acao_desconhecida"}"#),
            failed("a mesa ainda não está aberta aos jogadores"),
        ),
        (
            reply(400, r#"{"erro":"pedido_invalido"}"#),
            failed("a mesa não entendeu o gesto"),
        ),
        (
            reply(500, r#"{"erro":"erro_do_servidor"}"#),
            Played::Unsure("o servidor não conseguiu atender agora".to_owned()),
        ),
        (
            reply(200, "nada"),
            Played::Unsure("o servidor não conseguiu atender agora".to_owned()),
        ),
    ] {
        let (out, s) = send(std::slice::from_ref(&r), 0.0);
        assert_eq!(out, want, "{r:?}");
        assert_eq!(s.asked.borrow().len(), 1, "{r:?}");
    }
}

#[test]
fn the_busy_queue_is_tried_twice_more_with_the_same_id() {
    let busy = reply(409, r#"{"erro":"fila_ocupada"}"#);
    let done = reply(200, r#"{"ok":true}"#);
    let (out, s) = send(&[busy.clone(), busy.clone(), done], 1.0);
    assert_eq!(out, Played::Done);
    let urls: Vec<String> = s.asked.borrow().iter().map(|r| r.url.clone()).collect();
    assert_eq!(urls.len(), 3);
    assert!(urls.iter().all(|u| *u == urls[0]));
    // o sorteio espalha as esperas, até metade a mais
    assert_eq!(*s.waits.borrow(), QUEUE_WAITS_MS.map(|ms| ms * 1.5));
    let (out, s) = send(&[busy.clone(), busy.clone(), busy], 0.0);
    assert_eq!(
        out,
        Played::Failed("a mesa está ocupada, tente de novo".to_owned())
    );
    assert_eq!(
        (s.asked.borrow().len(), s.waits.borrow().clone()),
        (3, QUEUE_WAITS_MS.to_vec())
    );
}

#[test]
fn the_lost_one_is_sent_again_once_with_the_same_id() {
    for lost in [None, reply(503, "{}")] {
        let (out, s) = send(&[lost.clone(), reply(200, r#"{"ok":true}"#)], 0.0);
        assert_eq!(out, Played::Done);
        assert_eq!(s.asked.borrow()[0].url, s.asked.borrow()[1].url);
        assert_eq!(*s.waits.borrow(), [LOST_WAIT_MS]);
        let (out, s) = send(&[lost.clone(), lost], 0.0);
        assert_eq!(out, Played::Unsure(NO_CONNECTION.to_owned()));
        assert_eq!(s.asked.borrow().len(), 2);
    }
}

#[test]
fn without_a_session_nothing_goes_out() {
    let s = Server::default();
    let out = block_on(play(&session(&s, false), ID, INTENT, 0.0, &|| true));
    assert_eq!(out, Played::Failed(SESSION_OVER.to_owned()));
    assert!(s.asked.borrow().is_empty());
}

/// Misturadas, as repetições ainda têm o teto de cada uma: 4 pedidos, em qualquer ordem.
#[test]
fn the_mixed_repetitions_stop_at_four_requests() {
    let busy = || reply(409, r#"{"erro":"fila_ocupada"}"#);
    let queue = Played::Failed("a mesa está ocupada, tente de novo".to_owned());
    let lost = Played::Unsure(NO_CONNECTION.to_owned());
    for (replies, want) in [
        (vec![busy(), busy(), None, busy()], &queue),
        (vec![busy(), None, busy(), busy()], &queue),
        (vec![None, busy(), busy(), busy()], &queue),
        (vec![busy(), busy(), None, None], &lost),
        (vec![busy(), None, None], &lost),
    ] {
        let n = replies.len();
        // depois das respostas dadas, a mesa segue ocupada: um pedido a mais apareceria
        let all: Vec<Reply> = replies.into_iter().chain((0..5).map(|_| busy())).collect();
        let (out, s) = send(&all, 0.0);
        assert_eq!((&out, s.asked.borrow().len()), (want, n));
        assert!(n <= 4);
    }
}

/// A resposta que não chega: o prazo acaba, nada se repete, e não se sabe se valeu.
#[test]
fn the_answer_that_never_comes_has_a_deadline() {
    let s = Server::default();
    s.hangs.set(1);
    let out = block_on(play(&session(&s, true), ID, INTENT, 0.0, &|| true));
    assert_eq!(out, Played::Unsure(TOO_LATE.to_owned()));
    assert_eq!(
        (s.asked.borrow().len(), s.waits.borrow().clone()),
        (1, vec![GESTURE_MS])
    );
}

/// A tela que desistiu de esperar não deixa o gesto sair atrasado, nem de novo.
#[test]
fn a_gesture_nobody_waits_for_does_not_go_out() {
    let s = Server::default();
    let out = block_on(play(&session(&s, true), ID, INTENT, 0.0, &|| false));
    assert_eq!((out, s.asked.borrow().len()), (Played::Dropped, 0));
    // desistiu entre a fila ocupada e a repetição
    let s = Server::default();
    s.replies
        .borrow_mut()
        .push_back(reply(409, r#"{"erro":"fila_ocupada"}"#));
    let asked = Cell::new(0);
    let wanted = || asked.replace(asked.get() + 1) == 0;
    let out = block_on(play(&session(&s, true), ID, INTENT, 0.0, &wanted));
    assert_eq!((out, s.asked.borrow().len()), (Played::Dropped, 1));
}
