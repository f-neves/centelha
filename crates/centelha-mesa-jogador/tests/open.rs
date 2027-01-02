//! Abrir o combate do jogador contra um servidor de mentira (tarefa 145): as respostas do banco, com as fixtures da mesa
//! do motor, a sessão em memória e as falhas que o teste manda.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "arquivo de teste: a falha do teste é o aviso"
)]

mod server;

use centelha_mesa_jogador::open::{Closed, NO_COMBAT, open};
use centelha_mesa_rede::session::{NO_CONNECTION, SESSION_OVER};
use serde_json::{Value, json};
use server::{CANARY, COMBAT, Reply, Server, URL, block_on, fixture, ok, opened, session};

/// Abre com as respostas dadas; devolve também quantas vezes perguntou.
fn run(replies: &[Reply]) -> (Result<Vec<String>, Closed>, usize) {
    let s = Server::default();
    s.replies.borrow_mut().extend(replies.iter().cloned());
    let out = block_on(open(&session(&s, true))).map(|k| {
        k.seat()
            .ids()
            .into_iter()
            .map(|i| k.seat().label(i))
            .collect()
    });
    let n = s.asked.borrow().len();
    (out, n)
}

#[test]
fn the_combat_opens_with_one_call_of_the_player() {
    let s = Server::default();
    s.replies.borrow_mut().push_back(ok(&opened("43")));
    let keeper = block_on(open(&session(&s, true))).unwrap();
    let seat = keeper.seat();
    let asked = s.asked.borrow();
    assert_eq!(asked.len(), 1);
    assert_eq!(
        asked[0].url,
        format!("{URL}/rest/v1/rpc/grid_abrir_do_jogador")
    );
    assert_eq!(
        asked[0].body.as_deref(),
        Some(&*format!(r#"{{"p_combate":"{COMBAT}"}}"#))
    );
    assert_eq!(asked[0].header("authorization"), Some("Bearer tok"));
    assert_eq!(
        seat.hash_text(),
        opened("43")["hash_visao"].as_str().unwrap()
    );
    assert!(seat.has_piece());
}

#[test]
fn the_combat_without_a_view_or_a_map_has_not_started() {
    for k in ["vista", "mapa"] {
        let mut v = opened("43");
        v[k] = Value::Null;
        assert_eq!(run(&[ok(&v)]), (Err(Closed::NotStarted), 1), "{k}");
    }
}

/// O hash e as portas que não casam pedem outra foto, uma vez.
#[test]
fn what_does_not_match_is_asked_once_more() {
    let good = opened("43");
    let mut hash = good.clone();
    hash["hash_visao"] = json!("0000000000000000");
    let mut doors = good.clone();
    doors["mapa"]["t"] =
        json!(fixture("mapa-jogadores/revelada.json")["resposta"]["mapa"].to_string());
    for bad in [hash, doors] {
        let (out, n) = run(&[ok(&bad), ok(&good)]);
        assert!(out.is_ok());
        assert_eq!(n, 2);
        assert_eq!(
            run(&[ok(&bad), ok(&bad), ok(&good)]),
            (Err(Closed::Mismatch), 2)
        );
    }
}

#[test]
fn who_may_not_see_it_gets_the_same_words_as_when_it_does_not_exist() {
    let why = |status, body: &str| match run(&[Some((status, body.to_owned()))]).0 {
        Err(Closed::Why(t)) => t,
        other => panic!("{other:?}"),
    };
    assert_eq!(
        why(500, r#"{"code":"P0002","message":"combate_inexistente"}"#),
        NO_COMBAT
    );
    assert_eq!(
        why(401, "{}"),
        format!("O combate não abriu: {SESSION_OVER}.")
    );
    assert_eq!(
        why(503, "<html>"),
        "O combate não abriu: o servidor respondeu com o erro 503."
    );
    let torn = "O combate não abriu: a resposta do servidor não é a esperada.";
    for k in ["vista", "hash_visao"] {
        let mut v = opened("43");
        v[k] = json!(3);
        assert_eq!(why(200, &v.to_string()), torn, "{k}");
    }
    let mut v = opened("43");
    v["mapa"] = json!({ "m": 1, "a": 0 });
    assert_eq!(why(200, &v.to_string()), torn);
    let mut v = opened("43");
    let whole = v["vista"].as_str().unwrap().to_owned();
    v["vista"] = json!(whole[..whole.len() - 1]);
    assert!(why(200, &v.to_string()).starts_with("O combate não abriu: a vista não abre:"));
    // a rede que caiu e a sessão que não há
    assert_eq!(
        run(&[None]).0,
        Err(Closed::Why(format!(
            "O combate não abriu: {NO_CONNECTION}."
        )))
    );
    let s = Server::default();
    assert!(matches!(
        block_on(open(&session(&s, false))),
        Err(Closed::Why(_))
    ));
    assert!(s.asked.borrow().is_empty(), "sem sessão nada sai");
}

/// O texto inteiro com um campo que esta página não tem: quem está velha é ela. Pedir de novo não adianta.
#[test]
fn what_the_page_does_not_know_yet_means_the_page_is_old() {
    for (field, from, to) in [
        ("vista", "\"v\":1", "\"v\":1,\"novo\":true"),
        ("mapa", "\"tipo\":\"piso\"", "\"tipo\":\"lava\""),
    ] {
        let mut v = opened("43");
        let text = if field == "mapa" {
            &mut v["mapa"]["t"]
        } else {
            &mut v["vista"]
        };
        let new = text.as_str().unwrap().replacen(from, to, 1);
        assert_ne!(text.as_str().unwrap(), new, "{field}");
        *text = json!(new);
        assert_eq!(run(&[ok(&v)]), (Err(Closed::Old), 1), "{field}");
    }
}

/// A peça com mais campos do que a leitura aceita num objeto: a recusa é outra, e a página continua sendo a antiga.
#[test]
fn a_piece_with_too_many_fields_means_the_page_is_old() {
    let mut v = opened("44");
    let mut view: Value = serde_json::from_str(v["vista"].as_str().unwrap()).unwrap();
    let piece = view["pecas"][0].as_object_mut().unwrap();
    for i in 0.. {
        if piece.len() == 18 {
            break;
        }
        piece.insert(format!("novo{i}"), json!(1));
    }
    v["vista"] = json!(view.to_string());
    assert_eq!(run(&[ok(&v)]), (Err(Closed::Old), 1));
}

/// Sem número na mesa (o Mestre, a TV), quem abre só assiste. O nome em branco é como nenhum.
#[test]
fn without_a_number_one_only_watches_and_a_blank_name_is_no_name() {
    let mut v = opened("44");
    v["eu"] = Value::Null;
    let numbers: Vec<Value> = serde_json::from_str::<Value>(v["vista"].as_str().unwrap()).unwrap()
        ["pecas"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| json!({ "numero": p["peca"], "nome": "  " }))
        .collect();
    v["aparencias"] = json!(numbers);
    let s = Server::default();
    s.replies.borrow_mut().push_back(ok(&v));
    let keeper = block_on(open(&session(&s, true))).unwrap();
    let seat = keeper.seat();
    assert!(seat.watching() && !seat.has_piece());
    let labels: Vec<String> = seat.ids().into_iter().map(|i| seat.label(i)).collect();
    assert!(labels.contains(&"Desconhecido".to_owned()), "{labels:?}");
}

/// O que veio a mais, e o nome de um número que não está na vista, não chegam a lugar nenhum.
#[test]
fn a_field_nobody_knows_and_a_name_of_nobody_go_nowhere() {
    let mut v = opened("44");
    let foe = {
        let (labels, _) = run(&[ok(&v)]);
        let at = labels
            .unwrap()
            .iter()
            .position(|l| l == "Desconhecido")
            .unwrap();
        serde_json::from_str::<Value>(v["vista"].as_str().unwrap()).unwrap()["pecas"][at]["peca"]
            .clone()
    };
    v["anotacao"] = json!(CANARY);
    v["aparencias"] = json!([
        { "numero": foe, "nome": "Lobo", "arte": CANARY },
        { "numero": 5, "nome": CANARY, "arte": null },
        { "numero": foe, "nome": "  " },
        { "numero": "x", "nome": CANARY },
        { "nome": CANARY },
        CANARY,
    ]);
    let s = Server::default();
    s.replies.borrow_mut().push_back(ok(&v));
    let keeper = block_on(open(&session(&s, true))).unwrap();
    let seat = keeper.seat();
    let labels: Vec<String> = seat.ids().into_iter().map(|i| seat.label(i)).collect();
    assert!(labels.contains(&"Lobo".to_owned()), "{labels:?}");
    assert!(!labels.join(" ").contains(CANARY));
    let marks = seat.marks(&seat.scene(&[]).0);
    assert!(
        marks.iter().all(|(_, t, _)| !t.contains(CANARY)),
        "{marks:?}"
    );
}

/// O nome que o Mestre deixou oculto: a peça é "Desconhecido", e nada do que venha junto aparece.
#[test]
fn a_hidden_name_is_nowhere_on_the_player_screen() {
    let (labels, _) = run(&[ok(&opened("44"))]);
    let plain = labels.unwrap();
    let at = plain.iter().position(|l| l == "Desconhecido").unwrap();
    let mut v = opened("44");
    let foe =
        serde_json::from_str::<Value>(v["vista"].as_str().unwrap()).unwrap()["pecas"][at]["peca"]
            .clone();
    for hidden in [
        json!({ "numero": foe, "nome": null, "arte": CANARY }),
        json!({ "numero": foe, "nome": null, "nome_modo": "oculto", "nome_texto": CANARY }),
        json!({ "numero": foe, "nome": { "modo": "oculto", "texto": CANARY } }),
    ] {
        v["aparencias"] = json!([hidden]);
        let s = Server::default();
        s.replies.borrow_mut().push_back(ok(&v));
        let keeper = block_on(open(&session(&s, true))).unwrap();
        let seat = keeper.seat();
        let labels: Vec<String> = seat.ids().into_iter().map(|i| seat.label(i)).collect();
        assert_eq!(labels, plain);
        assert!(!format!("{seat:?}").contains(CANARY), "{hidden}");
    }
}
