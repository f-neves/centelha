//! Seguir o combate do jogador contra o servidor de mentira (tarefa 145, fatia 3): o que se pede ao banco, o que cada
//! resposta faz à tela e quando se abre de novo.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "arquivo de teste: a falha do teste é o aviso"
)]

mod server;

use std::cell::Cell;
use std::rc::Rc;

use centelha_grid_view::player::News;
use centelha_grid_view::unread::OLD_PAGE;
use centelha_mesa_jogador::follow::{Follower, Outcome, read_news};
use centelha_mesa_jogador::open::open;
use centelha_mesa_rede::session::{NO_CONNECTION, READ_MS, SESSION_OVER, TOO_LATE};
use centelha_supabase::{MemoryStorage, RENEW_MS};
use serde_json::{Value, json};
use server::{
    CANARY, COMBAT, Reply, Server, URL, block_on, fixture, ok, opened, session, session_until,
};

type Follow = Follower<Server, MemoryStorage>;

/// O combate aberto no passo dado (o lote 12), com o servidor dele.
fn follow(step: &str) -> (Follow, Server) {
    let s = Server::default();
    s.replies.borrow_mut().push_back(ok(&opened(step)));
    let session = session(&s, true);
    let keeper = block_on(open(&session)).unwrap();
    s.asked.borrow_mut().clear();
    let f = Follower::new(session, keeper);
    f.take();
    (f, s)
}

/// O lote do passo `step` da partida, com o número `number`.
fn batch(step: &str, number: u64) -> Value {
    let r = &fixture(&format!("lotes/{step}.json"))["resposta"];
    json!({ "aseq": number, "lote": r["lote"].to_string(), "hash_visao": r["hash_visao"] })
}

fn page(batches: &[Value]) -> Value {
    json!({
        "aseq": 12, "nseq": 0, "ate": 12, "mais": false, "recomecar": false,
        "lotes": batches, "aparencias": null, "mseq": 1, "mapa": null,
    })
}

fn with(mut v: Value, k: &str, x: Value) -> Value {
    v[k] = x;
    v
}

fn answer(s: &Server, replies: &[Reply]) {
    s.replies.borrow_mut().extend(replies.iter().cloned());
}

fn catch_up(f: &Follow) -> Outcome {
    block_on(f.catch_up(&|| {}))
}

fn hash(f: &Follow) -> Option<String> {
    f.take().map(|d| d.seat.hash_text())
}

fn hash_of(step: &str) -> Option<String> {
    let v = fixture(&format!("vistas/{step}.json"));
    v["resposta"]["hash_visao"].as_str().map(str::to_owned)
}

/// Os corpos dos pedidos feitos à função dada.
fn asked(s: &Server, name: &str) -> Vec<Value> {
    let url = format!("{URL}/rest/v1/rpc/{name}");
    s.asked
        .borrow()
        .iter()
        .filter(|r| r.url == url)
        .map(|r| serde_json::from_str(r.body.as_deref().unwrap()).unwrap())
        .collect()
}

#[test]
fn it_asks_for_what_the_screen_does_not_have() {
    let (f, s) = follow("44");
    answer(&s, &[ok(&page(&[batch("45", 13), batch("46", 14)]))]);
    assert_eq!(catch_up(&f), Outcome::Fine);
    assert_eq!(
        asked(&s, "grid_lotes_do_jogador"),
        [json!({ "p_combate": COMBAT, "p_aseq": 12, "p_nseq": 0, "p_mseq": 1, "p_limite": 200 })]
    );
    assert_eq!(hash(&f), hash_of("46"));
    // a vez seguinte pede dali em diante, e o pulso sem novidade não desenha nada
    answer(&s, &[ok(&page(&[]))]);
    assert_eq!(catch_up(&f), Outcome::Fine);
    assert_eq!(asked(&s, "grid_lotes_do_jogador")[1]["p_aseq"], 14);
    assert_eq!(hash(&f), None);
}

/// O mapa que chegou pelo canal conta no pedido seguinte.
#[test]
fn it_says_which_map_it_has() {
    let (f, s) = follow("44");
    let map = fixture("mapa-jogadores/47.json")["resposta"]["mapa"].to_string();
    assert!(!f.hear("mapa", &json!({ "m": 2, "a": 12, "t": map })));
    answer(&s, &[ok(&page(&[]))]);
    assert_eq!(catch_up(&f), Outcome::Fine);
    assert_eq!(asked(&s, "grid_lotes_do_jogador")[0]["p_mseq"], 2);
}

#[test]
fn it_asks_again_while_there_is_more() {
    let (f, s) = follow("44");
    let first = with(page(&[batch("45", 13)]), "mais", json!(true));
    answer(&s, &[ok(&first), ok(&page(&[batch("46", 14)]))]);
    let shown = Cell::new(0);
    assert_eq!(
        block_on(f.catch_up(&|| shown.set(shown.get() + 1))),
        Outcome::Fine
    );
    assert_eq!(
        (asked(&s, "grid_lotes_do_jogador").len(), shown.get()),
        (2, 2)
    );
    assert_eq!(hash(&f), hash_of("46"));
}

/// Um pedido que chega com outro correndo não vai ao servidor junto: vira mais uma volta.
#[test]
fn one_check_at_a_time_and_the_late_one_is_not_lost() {
    let (f, s) = follow("44");
    answer(&s, &[ok(&page(&[batch("45", 13)])), ok(&page(&[]))]);
    let first = Cell::new(true);
    let out = block_on(f.catch_up(&|| {
        if first.replace(false) {
            assert_eq!(block_on(f.catch_up(&|| {})), Outcome::Busy);
        }
    }));
    assert_eq!(
        (out, asked(&s, "grid_lotes_do_jogador").len()),
        (Outcome::Fine, 2)
    );
}

#[test]
fn what_does_not_fit_opens_the_combat_again_and_asks_from_there() {
    let restart = with(page(&[]), "recomecar", json!(true));
    let wrong = with(batch("45", 13), "hash_visao", json!("0000000000000000"));
    for bad in [restart, page(&[wrong]), page(&[batch("46", 14)])] {
        let (f, s) = follow("44");
        let whole = with(opened("46"), "aseq", json!(14));
        answer(&s, &[ok(&bad), ok(&whole), ok(&page(&[]))]);
        assert_eq!(catch_up(&f), Outcome::Fine);
        assert_eq!(hash(&f), hash_of("46"));
        assert_eq!(asked(&s, "grid_abrir_do_jogador").len(), 1);
        assert_eq!(asked(&s, "grid_lotes_do_jogador")[1]["p_aseq"], 14);
    }
}

/// O canal fala enquanto o pedido está no ar: a resposta é do pedido de antes. A vazia não reabre o combate: a tela
/// pergunta de novo, já com o que tem.
#[test]
fn what_the_channel_says_during_the_request_makes_the_answer_old() {
    let (f, s) = follow("44");
    let f = Rc::new(f);
    let r = &fixture("lotes/45.json")["resposta"];
    let lote = json!({ "a": 13, "h": r["hash_visao"], "n": 0, "l": r["lote"].to_string() });
    // a resposta velha diz `recomecar`: vale para o lote 12, e a tela já está no 13
    let old = with(page(&[]), "recomecar", json!(true));
    answer(&s, &[ok(&old), ok(&page(&[]))]);
    let hearing = Rc::clone(&f);
    *s.meanwhile.borrow_mut() = Some(Box::new(move || {
        assert!(!hearing.hear("lote", &lote));
    }));
    assert_eq!(catch_up(&f), Outcome::Fine);
    let pages = asked(&s, "grid_lotes_do_jogador");
    let from: Vec<&Value> = pages.iter().map(|p| &p["p_aseq"]).collect();
    assert_eq!(from, [&json!(12), &json!(13)]);
    assert!(asked(&s, "grid_abrir_do_jogador").is_empty());
    assert_eq!(hash(&f), hash_of("45"));
}

/// A mesa confirma o gesto com uma pergunta no ar: a resposta dela pode ser de antes dele, e não diz que a peça parou.
#[test]
fn a_check_that_left_before_the_gesture_was_confirmed_does_not_answer_it() {
    let (f, s) = follow("44");
    let f = Rc::new(f);
    f.gesture(false);
    answer(&s, &[ok(&page(&[]))]);
    let host = Rc::clone(&f);
    *s.meanwhile.borrow_mut() = Some(Box::new(move || host.gesture(true)));
    assert_eq!(catch_up(&f), Outcome::Fine);
    assert!(!f.answers_gesture());
    // a que sai depois responde
    answer(&s, &[ok(&page(&[batch("45", 13)]))]);
    assert_eq!(catch_up(&f), Outcome::Fine);
    assert!(f.answers_gesture());
    // sem gesto confirmado, nenhuma responde
    f.gesture(false);
    answer(&s, &[ok(&page(&[]))]);
    assert_eq!(catch_up(&f), Outcome::Fine);
    assert!(!f.answers_gesture());
}

/// A rede cai com a conferência no ar, e no meio dela o canal pediu outra: a tela pergunta de novo, sem esperar o pulso.
#[test]
fn a_request_in_the_middle_of_a_failed_check_is_answered() {
    let (f, s) = follow("44");
    let f = Rc::new(f);
    s.replies.borrow_mut().push_back(None);
    answer(&s, &[ok(&with(page(&[]), "encerrado", json!(true)))]);
    let asking = Rc::clone(&f);
    *s.meanwhile.borrow_mut() = Some(Box::new(move || {
        assert_eq!(catch_up(&asking), Outcome::Busy);
    }));
    assert_eq!(catch_up(&f), Outcome::Fine);
    assert!(f.closed());
    // sem pedido no meio, a queda se diz na hora
    s.replies.borrow_mut().push_back(None);
    assert!(matches!(catch_up(&f), Outcome::Failed(_)));
}

/// Um servidor que sempre tem mais um nome a dar não prende a tela: a conferência para, e a seguinte continua.
#[test]
fn a_server_that_never_ends_does_not_hold_the_page() {
    let (f, s) = follow("44");
    let f = Rc::new(f);
    // a cada pedido o canal avisa outro nome: sempre falta uma volta
    let again = Cell::new(0u64);
    let show = || {
        again.set(again.get() + 1);
        assert_eq!(block_on(f.catch_up(&|| {})), Outcome::Busy);
        answer(&s, &[ok(&page(&[]))]);
    };
    answer(&s, &[ok(&page(&[]))]);
    let out = block_on(f.catch_up(&show));
    assert!(matches!(out, Outcome::Failed(_)), "{out:?}");
    assert_eq!(asked(&s, "grid_lotes_do_jogador").len(), 20);
    s.replies.borrow_mut().clear();
    answer(&s, &[ok(&page(&[]))]);
    assert_eq!(catch_up(&f), Outcome::Fine);
}

/// O lote que a tela não lê faz abrir de novo: se a vista também traz o que ela não conhece, a página é antiga. A rede que
/// cai no meio é outra coisa.
#[test]
fn a_mesa_newer_than_the_page_is_told_apart_from_a_net_that_fails() {
    let restart = ok(&with(page(&[]), "recomecar", json!(true)));
    let mut newer = opened("44");
    newer["vista"] = json!(newer["vista"].as_str().unwrap().replacen(
        "\"v\":1",
        "\"v\":1,\"novo\":true",
        1
    ));
    let (f, s) = follow("44");
    // o aviso de um lote que falta faz conferir, e o gesto sai
    let missed = json!({ "a": 9_999, "h": "0000000000000000", "n": 0 });
    assert_eq!((f.hear("lote", &missed), f.held()), (true, None));
    answer(&s, &[restart.clone(), ok(&newer)]);
    assert_eq!(catch_up(&f), Outcome::Old);
    // daí em diante nenhum gesto sai, e o canal não faz abrir o combate de novo a cada aviso
    assert!(f.old());
    assert_eq!((f.hear("lote", &missed), f.held()), (false, Some(OLD_PAGE)));
    answer(&s, &[restart, None]);
    assert!(matches!(catch_up(&f), Outcome::Failed(_)));
    assert_eq!(f.held(), Some(OLD_PAGE));
    // a tela em dia de novo volta a mandar
    answer(&s, &[ok(&page(&[]))]);
    assert_eq!(catch_up(&f), Outcome::Fine);
    assert_eq!((f.old(), f.held()), (false, None));
}

/// O mapa que falta segura o gesto; se a página também é antiga, é isso que se diz, porque esperar não resolve.
#[test]
fn the_old_page_is_told_over_the_missing_map() {
    let r = &fixture("lotes/48.json")["resposta"];
    let reveal = json!({ "a": 13, "h": r["hash_visao"], "n": 0, "l": r["lote"].to_string() });
    let (f, _) = follow("47");
    assert!(f.hear("lote", &reveal));
    assert_eq!(
        f.held(),
        Some("O mapa da mesa mudou: espere um instante e faça de novo.")
    );
    let mut newer = opened("47");
    newer["vista"] = json!(newer["vista"].as_str().unwrap().replacen(
        "\"v\":1",
        "\"v\":1,\"novo\":true",
        1
    ));
    let restart = ok(&with(page(&[]), "recomecar", json!(true)));
    let (f, s) = follow("47");
    answer(&s, &[restart, ok(&newer)]);
    assert_eq!(catch_up(&f), Outcome::Old);
    assert!(!f.hear("lote", &reveal));
    assert_eq!(f.held(), Some(OLD_PAGE));
}

#[test]
fn it_gives_up_when_the_server_never_fits() {
    let (f, s) = follow("44");
    let restart = ok(&with(page(&[]), "recomecar", json!(true)));
    let whole = ok(&opened("44"));
    answer(
        &s,
        &[
            restart.clone(),
            whole.clone(),
            restart.clone(),
            whole,
            restart,
        ],
    );
    assert_eq!(catch_up(&f), Outcome::Broken);
    assert_eq!(asked(&s, "grid_abrir_do_jogador").len(), 2);
    // e a vez seguinte ainda pergunta: o pulso pode trazer a volta
    answer(&s, &[ok(&page(&[]))]);
    assert_eq!(catch_up(&f), Outcome::Fine);
}

#[test]
fn what_went_wrong_is_said_and_the_screen_stays() {
    let failed = |t: &str| Outcome::Failed(t.to_owned());
    for (reply, want) in [
        (None, failed(NO_CONNECTION)),
        (Some((401, "{}".to_owned())), failed(SESSION_OVER)),
        (
            Some((500, r#"{"code":"P0002"}"#.to_owned())),
            failed("Este combate não existe, ou você não está na mesa dele"),
        ),
        (
            Some((503, "nada".to_owned())),
            failed("o servidor respondeu com o erro 503"),
        ),
        (
            Some((200, "{}".to_owned())),
            failed("a resposta do servidor não é a esperada"),
        ),
        (
            ok(&page(&[json!({ "aseq": 13, "lote": null })])),
            failed("a resposta do servidor não é a esperada"),
        ),
    ] {
        let (f, s) = follow("44");
        answer(&s, &[reply]);
        assert_eq!(catch_up(&f), want);
        assert_eq!(hash(&f), None);
        // e a conferência seguinte corre
        answer(&s, &[ok(&page(&[batch("45", 13)]))]);
        assert_eq!(catch_up(&f), Outcome::Fine);
        assert_eq!(hash(&f), hash_of("45"));
    }
}

/// A leitura que nunca responde não prende a tela: o prazo acaba, e a conferência seguinte corre.
#[test]
fn the_read_that_never_answers_has_a_deadline() {
    let (f, s) = follow("44");
    s.hangs.set(1);
    assert_eq!(catch_up(&f), Outcome::Failed(TOO_LATE.to_owned()));
    assert_eq!(*s.waits.borrow(), [READ_MS]);
    answer(&s, &[ok(&page(&[batch("45", 13)]))]);
    assert_eq!(catch_up(&f), Outcome::Fine);
    assert_eq!(hash(&f), hash_of("45"));
}

/// A renovação do token que nunca responde solta a conferência no prazo dela, e a seguinte traz o que faltava.
#[test]
fn the_check_that_waits_for_a_hung_renewal_is_let_go() {
    let s = Server::default();
    s.replies.borrow_mut().push_back(ok(&opened("44")));
    let keeper = block_on(open(&session(&s, true))).unwrap();
    let f = Follower::new(session_until(&s, Some(1_000)), keeper);
    f.take();
    s.hangs.set(1);
    assert_eq!(catch_up(&f), Outcome::Failed(NO_CONNECTION.to_owned()));
    assert_eq!(s.waits.borrow().last(), Some(&RENEW_MS));
    let renewed = json!({"access_token": "tok2", "refresh_token": "r2", "expires_in": 3600, "expires_at": 4_102_444_800_u64, "token_type": "bearer", "user": {"id": "u1"}});
    answer(&s, &[ok(&renewed), ok(&page(&[batch("45", 13)]))]);
    assert_eq!(catch_up(&f), Outcome::Fine);
    assert_eq!(hash(&f), hash_of("45"));
}

/// A rede voltou com uma leitura no ar: ela se abandona, a resposta dela não entra, e sai outra.
#[test]
fn the_read_of_before_the_network_came_back_is_dropped_and_another_goes() {
    let (f, s) = follow("44");
    let f = Rc::new(f);
    // só o abandono solta a leitura, e não o prazo dela
    s.stopped.set(true);
    s.hangs.set(1);
    // a primeira traria um lote que não casa: se entrasse, a tela abriria o combate de novo
    answer(
        &s,
        &[ok(&page(&[batch("46", 13)])), ok(&page(&[batch("45", 13)]))],
    );
    let host = Rc::clone(&f);
    *s.meanwhile.borrow_mut() = Some(Box::new(move || {
        assert_eq!(catch_up(&host), Outcome::Busy);
        host.session().drop_reads();
    }));
    assert_eq!(catch_up(&f), Outcome::Fine);
    assert_eq!(s.asked.borrow().len(), 2);
    assert_eq!(hash(&f), hash_of("45"));
    // abandonada sem outra na fila, a conferência acaba, e a seguinte corre
    s.hangs.set(1);
    let host = Rc::clone(&f);
    *s.meanwhile.borrow_mut() = Some(Box::new(move || host.session().drop_reads()));
    assert_eq!(catch_up(&f), Outcome::Failed(NO_CONNECTION.to_owned()));
    answer(&s, &[ok(&page(&[batch("46", 14)]))]);
    assert_eq!(catch_up(&f), Outcome::Fine);
    assert_eq!(hash(&f), hash_of("46"));
}

#[test]
fn the_channel_brings_the_batch_whole_or_asks_for_it() {
    let (f, s) = follow("44");
    let r = &fixture("lotes/45.json")["resposta"];
    let lote =
        json!({ "a": 13, "h": r["hash_visao"], "n": 0, "l": r["lote"].to_string(), "id": CANARY });
    assert!(!f.hear("lote", &lote));
    assert_eq!(hash(&f), hash_of("45"));
    assert!(!f.hear("lote", &lote), "o repetido");
    assert!(f.hear("lote", &json!({ "a": 14, "h": "x", "n": 0 })));
    assert!(f.hear("aparencia", &json!({ "n": 1 })));
    assert!(f.hear("mapa", &json!({ "m": 2, "a": 14 })));
    assert!(s.asked.borrow().is_empty());
    assert_eq!(hash(&f), None);
}

/// O encerramento pelo canal, pela leitura e ao abrir; e o combate reaberto.
#[test]
fn the_closed_combat_is_told_by_the_channel_and_by_the_database() {
    // a resposta do banco na conta `n`: os nomes vêm sempre que ela andou
    let said = |n: u64, closed: Value| {
        let v = with(with(page(&[]), "nseq", json!(n)), "aparencias", json!([]));
        ok(&with(v, "encerrado", closed))
    };
    let (f, s) = follow("44");
    let check = |reply: Reply| {
        answer(&s, &[reply]);
        assert_eq!(catch_up(&f), Outcome::Fine);
        f.closed()
    };
    assert!(!f.closed());
    assert!(!f.hear(
        "combate",
        &json!({ "e": true, "a": 12, "n": 1, "id": CANARY })
    ));
    assert!(f.closed());
    assert!(!check(said(2, json!(false))));
    // quem perdeu o aviso lê no banco; o banco que não traz o campo não diz nada, nem que está aberto
    assert!(check(said(3, json!(true))));
    assert!(check(said(4, Value::Null)));
    assert!(!check(said(5, json!(false))));
    let s = Server::default();
    s.replies
        .borrow_mut()
        .push_back(ok(&with(opened("44"), "encerrado", json!(true))));
    assert!(block_on(open(&session(&s, true))).unwrap().closed());
}

#[test]
fn an_unknown_message_is_not_news() {
    for (event, v) in [
        ("outro", json!({ "n": 1 })),
        ("lote", json!({})),
        ("lote", json!({ "a": -1, "h": "x", "n": 0 })),
        ("mapa", json!({ "m": "2", "a": 1 })),
        ("aparencia", Value::Null),
        ("combate", json!({ "e": 1, "a": 1, "n": 1 })),
    ] {
        assert_eq!(read_news(event, &v), None, "{event} {v}");
    }
    assert_eq!(
        read_news(
            "mapa",
            &json!({ "m": 2, "a": 14, "t": "x", "nota": CANARY })
        ),
        Some(News::Map {
            version: 2,
            since: 14,
            text: Some("x".to_owned())
        })
    );
}

/// O que veio a mais na resposta ou na mensagem não fica em lugar nenhum da tela.
#[test]
fn a_field_nobody_knows_goes_nowhere() {
    let (f, s) = follow("44");
    let foe = fixture("vistas/44.json")["resposta"]["vista"]["pecas"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["dono"].is_null())
        .unwrap()["peca"]
        .clone();
    let names = json!([
        { "numero": foe, "nome": "Lobo", "arte": CANARY, "nota": CANARY },
        { "numero": foe, "nome": null, "nome_texto": CANARY },
    ]);
    let v = with(page(&[]), "aparencias", names);
    let v = with(with(v, "nseq", json!(1)), "anotacao", json!(CANARY));
    answer(&s, &[ok(&v)]);
    assert!(!f.hear("lote", &json!({ "a": 12, "h": "x", "n": 0, "l": CANARY })));
    assert_eq!(catch_up(&f), Outcome::Fine);
    let seat = f.take().unwrap().seat;
    assert!(seat.ids().into_iter().any(|i| seat.label(i) == "Lobo"));
    assert!(!format!("{f:?}{seat:?}").contains(CANARY));
}
