//! O canal do combate (Realtime do Supabase, protocolo Phoenix): as mensagens que a tela troca com o servidor e a
//! regra de quando entrar, tentar de novo e cair no pulso. Nada aqui abre socket nem espera: quem o faz (a cola do
//! navegador) lê as mensagens com [`read_frame`] e entrega a [`Link`] o que aconteceu, e executa o que ela manda.
//!
//! O canal é `combate:<id>:jogadores`, privado. Ele leva o lote da vista dos jogadores (`{a, h, n, l}`), que o banco
//! manda a cada intenção que muda o que os jogadores veem; o Mestre não monta a mesa por ele (o lote é filtrado,
//! com os números das peças permutados), usa-o só como aviso de que há eventos novos, e os pede pela função
//! `grid_eventos_desde`. O que o Mestre faz longe da vista dos jogadores não gera mensagem: o pulso cobre.

use serde_json::{Value, json};

/// De quanto em quanto tempo a tela confere os eventos quando não há canal, em milissegundos.
pub const PULSE_MS: u32 = 30_000;
/// A espera antes da segunda tentativa de entrar, em milissegundos.
pub const RETRY_MS: u32 = 2_000;
/// A espera antes de reentrar num canal que caiu, em milissegundos.
pub const RECONNECT_MS: u32 = 1_000;
/// De quanto em quanto tempo o socket manda o sinal de vida, em milissegundos.
pub const HEARTBEAT_MS: u32 = 25_000;
/// Depois da resposta `ok` à entrada, quanto se espera um erro de sistema antes de dar a entrada por boa.
pub const JOIN_GRACE_MS: u32 = 1_500;
/// Quanto se espera a resposta à entrada, em milissegundos.
pub const JOIN_TIMEOUT_MS: u32 = 10_000;
/// No pulso, a cada tantos pulsos a tela tenta entrar no canal de novo.
pub const REJOIN_EVERY: u32 = 10;
/// O aviso discreto do pulso.
pub const NO_REALTIME: &str = "Sem tempo real: a mesa confere a cada 30 s.";

/// O tópico do combate (a política do banco só deixa os membros da mesa entrar nele).
#[must_use]
pub fn topic(combat: &str) -> String {
    format!("combate:{combat}:jogadores")
}

/// A mensagem de entrada no canal privado, com o token do usuário.
#[must_use]
pub fn join_frame(combat: &str, token: &str, r: u32) -> String {
    json!({
        "topic": format!("realtime:{}", topic(combat)),
        "event": "phx_join",
        "payload": {
            "config": {
                "broadcast": { "self": false, "ack": false },
                "presence": { "key": "", "enabled": false },
                "postgres_changes": [],
                "private": true,
            },
            "access_token": token,
        },
        "ref": r.to_string(),
        "join_ref": r.to_string(),
    })
    .to_string()
}

/// O sinal de vida do socket.
#[must_use]
pub fn heartbeat_frame(r: u32) -> String {
    json!({ "topic": "phoenix", "event": "heartbeat", "payload": {}, "ref": r.to_string() })
        .to_string()
}

/// O token novo, para o canal que segue aberto (o token da entrada vence em uma hora).
#[must_use]
pub fn token_frame(combat: &str, token: &str, r: u32) -> String {
    json!({
        "topic": format!("realtime:{}", topic(combat)),
        "event": "access_token",
        "payload": { "access_token": token },
        "ref": r.to_string(),
    })
    .to_string()
}

/// O que uma mensagem do servidor diz.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Frame {
    /// A resposta a um pedido no canal (a entrada): deu certo, ou o motivo.
    Reply {
        ok: bool,
        reason: String,
        r: Option<String>,
    },
    /// A resposta ao sinal de vida.
    Beat,
    /// Um aviso do canal (`lote`, `aparencia`).
    Broadcast {
        event: String,
    },
    /// Um erro de sistema do canal (a política recusou, a partição não existe, o token venceu).
    SystemError(String),
    /// O servidor fechou o canal (`phx_close`, `phx_error`).
    Closed,
    Other,
}

/// Lê uma mensagem do servidor.
#[must_use]
pub fn read_frame(text: &str, combat: &str) -> Frame {
    let Ok(v) = serde_json::from_str::<Value>(text) else {
        return Frame::Other;
    };
    let get = |k: &str| v.get(k).and_then(Value::as_str).unwrap_or_default();
    let ours = get("topic") == format!("realtime:{}", topic(combat));
    match get("event") {
        "phx_reply" if get("topic") == "phoenix" => Frame::Beat,
        "phx_reply" if ours => {
            let payload = v.get("payload");
            let ok = payload
                .and_then(|p| p.get("status"))
                .and_then(Value::as_str)
                == Some("ok");
            let reason = payload
                .and_then(|p| p.get("response"))
                .map(|r| {
                    r.get("reason")
                        .and_then(Value::as_str)
                        .map_or_else(|| r.to_string(), str::to_owned)
                })
                .unwrap_or_default();
            Frame::Reply {
                ok,
                reason: if ok { String::new() } else { reason },
                r: v.get("ref").and_then(Value::as_str).map(str::to_owned),
            }
        }
        "broadcast" if ours => Frame::Broadcast {
            event: v
                .get("payload")
                .and_then(|p| p.get("event"))
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned(),
        },
        "system" if ours => {
            let p = v.get("payload");
            let status = p.and_then(|p| p.get("status")).and_then(Value::as_str);
            if status == Some("error") {
                Frame::SystemError(
                    p.and_then(|p| p.get("message"))
                        .and_then(Value::as_str)
                        .unwrap_or("erro de sistema")
                        .to_owned(),
                )
            } else {
                Frame::Other
            }
        }
        "phx_close" | "phx_error" if ours => Frame::Closed,
        _ => Frame::Other,
    }
}

/// A plataforma não achou a partição do dia na tabela de mensagens: a primeira entrada num projeto parado falha uma
/// vez, e a segunda dá certo.
#[must_use]
pub fn is_missing_partition(reason: &str) -> bool {
    reason.contains("MissingPartition")
}

// ------------------------------------------------------------ a regra do canal

/// Em que pé está o canal.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    /// Ainda não começou.
    Idle,
    /// Entrando: a tentativa de número tal (1 ou 2).
    Joining(u8),
    /// Esperando para tentar de novo: a tentativa de número tal.
    Backoff(u8),
    /// Entrou: os avisos chegam por ele.
    Live,
    /// Não entrou (duas tentativas falharam): a tela confere de 30 em 30 s.
    Pulse,
}

/// O que aconteceu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Input {
    /// A página abriu.
    Start,
    /// A entrada deu certo (a resposta `ok` e nenhum erro de sistema na janela).
    Joined,
    /// A entrada falhou: o motivo (vazio quando é falha de transporte).
    Failed(String),
    /// O canal que estava de pé caiu (o socket fechou, o servidor fechou o canal, o sinal de vida não voltou).
    Lost,
    /// Chegou um aviso do canal.
    Lote,
    /// Venceu a espera pedida por [`Output::RetryIn`].
    RetryDue,
    /// Venceu o pulso.
    PulseDue,
}

/// O que a cola faz.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Output {
    /// Abre um socket novo e entra no canal (com o token de agora).
    Connect,
    /// Chama [`Input::RetryDue`] daqui a tantos milissegundos.
    RetryIn(u32),
    /// Liga o pulso de tantos em tantos milissegundos (se já está ligado, nada muda), ou o desliga.
    PulseEvery(Option<u32>),
    /// Confere os eventos da tela com os do servidor.
    CatchUp,
    /// O aviso discreto na tela: o texto, ou nada para tirá-lo.
    Note(Option<&'static str>),
    /// Uma linha no registro.
    Log(&'static str),
}

/// A regra: entrar, tentar uma vez de novo, cair no pulso, reentrar.
#[derive(Debug, Clone)]
pub struct Link {
    state: State,
    pulses: u32,
}

impl Default for Link {
    fn default() -> Self {
        Self::new()
    }
}

impl Link {
    #[must_use]
    pub fn new() -> Self {
        Self {
            state: State::Idle,
            pulses: 0,
        }
    }

    #[must_use]
    pub fn state(&self) -> State {
        self.state
    }

    /// Entrega o que aconteceu e devolve o que fazer, em ordem.
    pub fn step(&mut self, input: Input) -> Vec<Output> {
        match (self.state, input) {
            (State::Idle, Input::Start) => {
                self.state = State::Joining(1);
                vec![Output::Connect]
            }
            (State::Joining(_), Input::Joined) => {
                self.state = State::Live;
                self.pulses = 0;
                // a conferência ao entrar traz o que se perdeu desde a última vez que a tela falou com a mesa
                vec![
                    Output::Note(None),
                    Output::PulseEvery(None),
                    Output::CatchUp,
                ]
            }
            (State::Joining(n), Input::Failed(why)) => {
                // a política que recusa (`Unauthorized`) não muda na segunda tentativa
                if n < 2 && !why.contains("Unauthorized") {
                    self.state = State::Backoff(n + 1);
                    let line = if is_missing_partition(&why) {
                        "O servidor ainda não tinha o espaço do dia para o canal: tentando de novo."
                    } else {
                        "O canal não abriu: tentando de novo."
                    };
                    vec![Output::Log(line), Output::RetryIn(RETRY_MS)]
                } else {
                    self.state = State::Pulse;
                    self.pulses = 0;
                    vec![
                        Output::Note(Some(NO_REALTIME)),
                        Output::PulseEvery(Some(PULSE_MS)),
                        Output::CatchUp,
                    ]
                }
            }
            (State::Joining(_), Input::Lost) => self.step(Input::Failed(String::new())),
            (State::Backoff(n), Input::RetryDue) => {
                self.state = State::Joining(n);
                vec![Output::Connect]
            }
            (State::Live, Input::Lost) => {
                self.state = State::Backoff(1);
                vec![
                    Output::Log("O canal caiu: reconectando."),
                    Output::PulseEvery(Some(PULSE_MS)),
                    Output::RetryIn(RECONNECT_MS),
                ]
            }
            (_, Input::Lote) => vec![Output::CatchUp],
            (State::Pulse, Input::PulseDue) => {
                self.pulses += 1;
                if self.pulses.is_multiple_of(REJOIN_EVERY) {
                    self.state = State::Joining(1);
                    vec![Output::CatchUp, Output::Connect]
                } else {
                    vec![Output::CatchUp]
                }
            }
            (_, Input::PulseDue) => vec![Output::CatchUp],
            _ => Vec::new(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const COMBAT: &str = "00000000-0000-4000-8000-000000000136";

    fn frame(v: &Value) -> String {
        v.to_string()
    }

    #[test]
    fn the_join_asks_for_the_private_channel_of_the_combat_with_the_token() {
        let v: Value = serde_json::from_str(&join_frame(COMBAT, "tok", 3)).unwrap();
        assert_eq!(v["topic"], format!("realtime:combate:{COMBAT}:jogadores"));
        assert_eq!(v["event"], "phx_join");
        assert_eq!(v["ref"], "3");
        assert_eq!(v["join_ref"], "3");
        assert_eq!(v["payload"]["access_token"], "tok");
        assert_eq!(v["payload"]["config"]["private"], true);
        assert_eq!(v["payload"]["config"]["broadcast"]["self"], false);
        assert_eq!(v["payload"]["config"]["postgres_changes"], json!([]));
        let b: Value = serde_json::from_str(&heartbeat_frame(9)).unwrap();
        assert_eq!(
            (b["topic"].as_str(), b["event"].as_str(), b["ref"].as_str()),
            (Some("phoenix"), Some("heartbeat"), Some("9"))
        );
        let t: Value = serde_json::from_str(&token_frame(COMBAT, "novo", 4)).unwrap();
        assert_eq!(t["event"], "access_token");
        assert_eq!(t["payload"]["access_token"], "novo");
        assert_eq!(t["topic"], format!("realtime:combate:{COMBAT}:jogadores"));
    }

    #[test]
    fn the_server_messages_are_read_for_this_combat_only() {
        let topic = format!("realtime:combate:{COMBAT}:jogadores");
        let ok = json!({"topic": topic, "event": "phx_reply", "payload": {"status": "ok", "response": {}}, "ref": "1"});
        assert_eq!(
            read_frame(&frame(&ok), COMBAT),
            Frame::Reply {
                ok: true,
                reason: String::new(),
                r: Some("1".to_owned())
            }
        );
        let bad = json!({"topic": topic, "event": "phx_reply", "payload": {"status": "error", "response": {"reason": "MissingPartition: Realtime was unable to find the expected messages partition"}}, "ref": "1"});
        match read_frame(&frame(&bad), COMBAT) {
            Frame::Reply {
                ok: false, reason, ..
            } => assert!(is_missing_partition(&reason)),
            other => panic!("{other:?}"),
        }
        let beat = json!({"topic": "phoenix", "event": "phx_reply", "payload": {"status": "ok", "response": {}}, "ref": "2"});
        assert_eq!(read_frame(&frame(&beat), COMBAT), Frame::Beat);
        let lote = json!({"topic": topic, "event": "broadcast", "payload": {"type": "broadcast", "event": "lote", "payload": {"a": 3}}});
        assert_eq!(
            read_frame(&frame(&lote), COMBAT),
            Frame::Broadcast {
                event: "lote".to_owned()
            }
        );
        // outro combate, outro canal: nada
        let other = json!({"topic": "realtime:combate:outro:jogadores", "event": "broadcast", "payload": {"event": "lote"}});
        assert_eq!(read_frame(&frame(&other), COMBAT), Frame::Other);
        let system = json!({"topic": topic, "event": "system", "payload": {"status": "error", "message": "Unauthorized: sem permissão"}});
        assert_eq!(
            read_frame(&frame(&system), COMBAT),
            Frame::SystemError("Unauthorized: sem permissão".to_owned())
        );
        let fine = json!({"topic": topic, "event": "system", "payload": {"status": "ok", "message": "Subscribed"}});
        assert_eq!(read_frame(&frame(&fine), COMBAT), Frame::Other);
        for e in ["phx_close", "phx_error"] {
            let closed = json!({"topic": topic, "event": e, "payload": {}});
            assert_eq!(read_frame(&frame(&closed), COMBAT), Frame::Closed);
        }
        assert_eq!(read_frame("isto não é JSON", COMBAT), Frame::Other);
        assert!(!is_missing_partition("Unauthorized"));
    }

    fn started() -> Link {
        let mut l = Link::new();
        assert_eq!(l.step(Input::Start), vec![Output::Connect]);
        l
    }

    #[test]
    fn the_first_join_that_works_goes_live_and_catches_up() {
        let mut l = started();
        assert_eq!(l.state(), State::Joining(1));
        assert_eq!(
            l.step(Input::Joined),
            vec![
                Output::Note(None),
                Output::PulseEvery(None),
                Output::CatchUp
            ]
        );
        assert_eq!(l.state(), State::Live);
        assert_eq!(l.step(Input::Lote), vec![Output::CatchUp]);
    }

    #[test]
    fn the_missing_partition_gets_one_more_try_and_the_second_works() {
        let mut l = started();
        let out = l.step(Input::Failed("MissingPartition: x".to_owned()));
        assert_eq!(l.state(), State::Backoff(2));
        assert!(out.contains(&Output::RetryIn(RETRY_MS)));
        assert!(!out.contains(&Output::PulseEvery(Some(PULSE_MS))));
        assert_eq!(l.step(Input::RetryDue), vec![Output::Connect]);
        assert_eq!(l.state(), State::Joining(2));
        let out = l.step(Input::Joined);
        assert_eq!(l.state(), State::Live);
        assert!(out.contains(&Output::Note(None)));
        assert!(out.contains(&Output::CatchUp));
    }

    #[test]
    fn two_failures_fall_to_the_pulse_with_the_discreet_note() {
        let mut l = started();
        l.step(Input::Failed("MissingPartition".to_owned()));
        l.step(Input::RetryDue);
        let out = l.step(Input::Failed("MissingPartition".to_owned()));
        assert_eq!(l.state(), State::Pulse);
        assert_eq!(
            out,
            vec![
                Output::Note(Some(NO_REALTIME)),
                Output::PulseEvery(Some(PULSE_MS)),
                Output::CatchUp
            ]
        );
        // o pulso confere, e a cada REJOIN_EVERY pulsos tenta o canal de novo
        for _ in 1..REJOIN_EVERY {
            assert_eq!(l.step(Input::PulseDue), vec![Output::CatchUp]);
            assert_eq!(l.state(), State::Pulse);
        }
        assert_eq!(
            l.step(Input::PulseDue),
            vec![Output::CatchUp, Output::Connect]
        );
        assert_eq!(l.state(), State::Joining(1));
        // entrou: o aviso sai e o pulso desliga
        let out = l.step(Input::Joined);
        assert!(out.contains(&Output::Note(None)) && out.contains(&Output::PulseEvery(None)));
    }

    #[test]
    fn a_transport_failure_counts_like_the_refusal_and_the_policy_refusal_does_not_retry() {
        let mut l = started();
        // o socket que não abriu (sem motivo) também tenta de novo
        l.step(Input::Lost);
        assert_eq!(l.state(), State::Backoff(2));
        let mut p = started();
        let out = p.step(Input::Failed(
            "Unauthorized: You do not have permissions".to_owned(),
        ));
        assert_eq!(p.state(), State::Pulse);
        assert!(out.contains(&Output::Note(Some(NO_REALTIME))));
    }

    #[test]
    fn a_live_channel_that_drops_reconnects_and_the_pulse_covers_the_gap() {
        let mut l = started();
        l.step(Input::Joined);
        let out = l.step(Input::Lost);
        assert_eq!(l.state(), State::Backoff(1));
        assert!(out.contains(&Output::PulseEvery(Some(PULSE_MS))));
        assert!(out.contains(&Output::RetryIn(RECONNECT_MS)));
        // sem aviso na tela: caiu agora há pouco
        assert!(!out.iter().any(|o| matches!(o, Output::Note(_))));
        assert_eq!(l.step(Input::PulseDue), vec![Output::CatchUp]);
        assert_eq!(l.step(Input::RetryDue), vec![Output::Connect]);
        assert_eq!(l.state(), State::Joining(1));
        let out = l.step(Input::Joined);
        assert!(
            out.contains(&Output::CatchUp),
            "ao voltar, pede os eventos que faltam"
        );
        assert!(out.contains(&Output::PulseEvery(None)));
        // a segunda queda seguida também tem as suas duas tentativas
        l.step(Input::Lost);
        l.step(Input::RetryDue);
        l.step(Input::Failed(String::new()));
        l.step(Input::RetryDue);
        l.step(Input::Failed(String::new()));
        assert_eq!(l.state(), State::Pulse);
    }

    #[test]
    fn what_comes_out_of_turn_changes_nothing() {
        let mut l = Link::new();
        assert_eq!(l.step(Input::Joined), Vec::new());
        assert_eq!(l.step(Input::RetryDue), Vec::new());
        assert_eq!(l.state(), State::Idle);
        let mut l = started();
        l.step(Input::Joined);
        assert_eq!(l.step(Input::Joined), Vec::new());
        assert_eq!(l.step(Input::Failed("x".to_owned())), Vec::new());
        assert_eq!(l.state(), State::Live);
    }
}
