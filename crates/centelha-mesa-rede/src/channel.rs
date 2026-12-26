//! O canal do combate (Realtime do Supabase, protocolo Phoenix): as mensagens que a tela troca com o servidor e a
//! regra de quando entrar, tentar de novo e cair no pulso. Nada aqui abre socket nem espera: quem o faz (a cola do
//! navegador) lê as mensagens com [`read_frame`] e entrega a [`Link`] o que aconteceu, e executa o que ela manda.
//!
//! O canal é `combate:<id>:jogadores`, privado. Ele leva o lote da vista dos jogadores (`{a, h, n, l}`), que o banco
//! manda a cada intenção que muda o que os jogadores veem. A tela do Mestre o usa só como aviso de que há eventos
//! novos. O que não muda a vista dos jogadores não gera mensagem: o pulso cobre.

use serde_json::{Value, json};

/// De quanto em quanto tempo a tela confere os eventos quando não há canal, em milissegundos.
pub const PULSE_MS: u32 = 30_000;
/// A espera antes da segunda tentativa de entrar, depois de uma recusa do servidor, em milissegundos.
pub const RETRY_MS: u32 = 2_000;
/// As esperas depois de cada falha seguida da rede, em milissegundos. A última se repete, sem fim.
pub const WAITS_MS: [u32; 7] = [1_000, 2_000, 3_000, 5_000, 8_000, 15_000, PULSE_MS];
/// Quanto da espera a sorte pode tirar, em centésimos: a mesa inteira cai junto, e não deve voltar no mesmo instante.
const SPREAD: u32 = 30;
/// De quanto em quanto tempo o socket manda o sinal de vida, em milissegundos.
pub const HEARTBEAT_MS: u32 = 25_000;
/// Depois da resposta `ok` à entrada, quanto se espera um erro de sistema antes de dar a entrada por boa.
pub const JOIN_GRACE_MS: u32 = 1_500;
/// Quanto se espera o socket abrir e a entrada responder, e, antes disso, o token, em milissegundos.
pub const JOIN_TIMEOUT_MS: u32 = 10_000;
/// Quanto se espera a resposta ao sinal de vida, em milissegundos: a rede que some sem fechar o socket não avisa.
pub const BEAT_WAIT_MS: u32 = 8_000;
/// O mesmo, para o sinal mandado quando a rede volta ou a aba reaparece, em milissegundos.
pub const PROBE_WAIT_MS: u32 = 4_000;
/// Quanto o relógio pode passar da espera do sinal de vida antes de ela não valer, em milissegundos: o navegador atrasa e
/// congela os relógios da aba escondida, e a resposta pode estar na fila.
pub const LATE_MS: u32 = 2_000;
/// Depois de recusada, a cada tantos pulsos a tela tenta entrar no canal de novo.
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
    /// Um aviso do canal (`lote`, `mapa`, `aparencia`) e o que ele traz.
    Broadcast {
        event: String,
        payload: Value,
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
            payload: v
                .get("payload")
                .and_then(|p| p.get("payload"))
                .cloned()
                .unwrap_or_default(),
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
    /// Uma tentativa de entrar está correndo.
    Joining,
    /// A rede falhou: a próxima tentativa tem hora, ou espera o combate reabrir.
    Waiting,
    /// O servidor recusou: a segunda tentativa tem hora; depois dela, a cada [`REJOIN_EVERY`] pulsos.
    Refused,
    /// Entrou: os avisos chegam por ele.
    Live,
}

/// O que aconteceu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Input {
    /// A página abriu.
    Start,
    /// A entrada deu certo (a resposta `ok` e nenhum erro de sistema na janela).
    Joined,
    /// A rede: o socket não abriu, passou do prazo ou caiu, o servidor fechou o canal, o sinal de vida não voltou.
    Lost,
    /// O servidor recusou (a política, a partição, o token), ou a sessão acabou: o motivo.
    Refused(String),
    /// Chegou um aviso do canal.
    Lote,
    /// Venceu a espera de número tal, pedida por [`Output::RetryIn`].
    RetryDue(u32),
    /// A resposta a um sinal de vida.
    Beat,
    /// Venceu a espera de um sinal de vida sem a resposta: quanto se queria esperar, e quanto o relógio esperou.
    Mute { wait: u32, waited: u32 },
    /// Venceu o pulso.
    PulseDue,
    /// O navegador diz que a rede voltou.
    Online,
    /// A aba voltou a ficar à vista.
    Seen,
}

/// O que a cola faz.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Output {
    /// Abre um socket novo e entra no canal (com o token de agora). A tentativa de antes, se havia, acaba.
    Connect,
    /// Chama [`Input::RetryDue`] com o número `n` daqui a `ms` milissegundos.
    RetryIn { ms: u32, n: u32 },
    /// Liga o pulso de tantos em tantos milissegundos, para o resto da vida da página (se já está ligado, nada muda).
    /// Com o canal de pé o pulso é silencioso: só confere. É ele que traz o que o Mestre faz fora da vista dos
    /// jogadores, que não gera mensagem no canal.
    StartPulse(u32),
    /// Manda um sinal de vida agora: o canal parece de pé, e a rede pode ter sumido sem avisar.
    Probe,
    /// Confere os eventos da tela com os do servidor.
    CatchUp,
    /// O aviso discreto na tela: o texto, ou nada para tirá-lo.
    Note(Option<&'static str>),
    /// Uma linha no registro.
    Log(&'static str),
}

/// A regra. A falha da rede tenta de novo sem desistir, com espera crescente; a recusa do servidor tenta uma vez mais e
/// depois só de vez em quando. Uma tentativa por vez, e nenhuma repetição com o combate encerrado.
#[derive(Debug, Clone)]
pub struct Link {
    state: State,
    /// A sorte, de 0 a 1: espalha as esperas.
    luck: fn() -> f64,
    /// As falhas seguidas da rede. Só um pulso com o canal de pé as esquece: o que entra e logo cai segue esperando mais.
    drops: u32,
    /// As entradas que não deram certo desde a última que deu.
    misses: u32,
    /// As recusas do servidor desde a última entrada que deu certo.
    refusals: u32,
    /// Os pulsos desde a recusa.
    pulses: u32,
    /// O número da última espera: só ela vale.
    wait: u32,
    /// O aviso está na tela.
    noted: bool,
    /// A espera venceu com o combate encerrado: a tentativa fica para quando ele reabrir.
    held: bool,
    /// Um sinal de vida venceu com o relógio atrasado, e outro já saiu.
    doubt: bool,
    closed: bool,
}

impl Link {
    #[must_use]
    pub fn new(luck: fn() -> f64) -> Self {
        Self {
            state: State::Idle,
            luck,
            drops: 0,
            misses: 0,
            refusals: 0,
            pulses: 0,
            wait: 0,
            noted: false,
            held: false,
            doubt: false,
            closed: false,
        }
    }

    #[must_use]
    pub fn state(&self) -> State {
        self.state
    }

    /// O combate está encerrado, pelo que a página sabe agora. A entrada de quando a página abre acontece assim mesmo: é por
    /// ela que chega o aviso de que ele reabriu.
    pub fn set_closed(&mut self, closed: bool) {
        self.closed = closed;
    }

    /// Entrega o que aconteceu e devolve o que fazer, em ordem.
    pub fn step(&mut self, input: Input) -> Vec<Output> {
        match (self.state, input) {
            (State::Idle, Input::Start) => {
                self.state = State::Joining;
                vec![Output::Connect, Output::StartPulse(PULSE_MS)]
            }
            (State::Joining, Input::Joined) => {
                self.state = State::Live;
                self.misses = 0;
                self.refusals = 0;
                self.doubt = false;
                self.noted = false;
                // a conferência ao entrar traz o que se perdeu desde a última vez que a tela falou com a mesa
                vec![Output::Note(None), Output::CatchUp]
            }
            (State::Live, Input::Lost) => self.lost("O canal caiu: reconectando."),
            (State::Joining, Input::Lost) => {
                self.misses += 1;
                self.lost("O canal não abriu: tentando de novo.")
            }
            (State::Live, Input::Beat) => {
                self.doubt = false;
                Vec::new()
            }
            // o relógio parou com a aba: pergunta de novo, uma vez
            (State::Live, Input::Mute { wait, waited })
                if waited > wait.saturating_add(LATE_MS) && !self.doubt =>
            {
                self.doubt = true;
                vec![Output::Probe]
            }
            (State::Live, Input::Mute { .. }) => self.step(Input::Lost),
            (State::Live, Input::Refused(_)) => {
                // o token pode ter vencido: a entrada nova leva o de agora
                self.state = State::Refused;
                self.pulses = 0;
                vec![
                    Output::Log("O canal caiu: reconectando."),
                    self.retry_in(RETRY_MS),
                ]
            }
            (State::Joining, Input::Refused(why)) => self.refused(&why),
            (State::Waiting | State::Refused, Input::RetryDue(n)) if n == self.wait => self.again(),
            (State::Waiting, Input::Online) => {
                self.drops = 0;
                self.now()
            }
            (State::Waiting, Input::Seen) => self.now(),
            // a tentativa que começou sem rede não tem por que esperar o prazo dela
            (State::Joining, Input::Online) => vec![Output::Connect, Output::CatchUp],
            (State::Live, Input::Online) => vec![Output::Probe, Output::CatchUp],
            (State::Live, Input::Seen) => vec![Output::Probe],
            (State::Refused, Input::Online) => vec![Output::CatchUp],
            (_, Input::Lote) => vec![Output::CatchUp],
            (_, Input::PulseDue) => {
                let mut out = vec![Output::CatchUp];
                match self.state {
                    State::Live => self.drops = 0,
                    State::Waiting if self.held => out.extend(self.again()),
                    State::Refused => {
                        self.pulses += 1;
                        if self.pulses >= REJOIN_EVERY {
                            out.extend(self.again());
                        }
                    }
                    _ => {}
                }
                out
            }
            _ => Vec::new(),
        }
    }

    /// A rede falhou: a próxima tentativa, cada vez mais longe. O aviso só aparece na segunda entrada que falha.
    fn lost(&mut self, line: &'static str) -> Vec<Output> {
        self.state = State::Waiting;
        let last = WAITS_MS.len() - 1;
        let at = usize::try_from(self.drops).map_or(last, |n| n.min(last));
        self.drops = self.drops.saturating_add(1);
        let mut out = if self.misses >= 2 {
            self.note()
        } else {
            vec![Output::Log(line)]
        };
        out.push(self.retry_in(spread(WAITS_MS[at], (self.luck)())));
        out
    }

    /// O servidor recusou a entrada. A política (`Unauthorized`) não muda na segunda tentativa.
    fn refused(&mut self, why: &str) -> Vec<Output> {
        self.state = State::Refused;
        self.pulses = 0;
        self.misses += 1;
        self.refusals += 1;
        if self.refusals >= 2 || why.contains("Unauthorized") {
            // nenhuma espera corre: a próxima tentativa é a dos pulsos
            self.wait += 1;
            return self.note();
        }
        let line = if is_missing_partition(why) {
            "O servidor ainda não tinha o espaço do dia para o canal: tentando de novo."
        } else {
            "O canal não abriu: tentando de novo."
        };
        vec![Output::Log(line), self.retry_in(RETRY_MS)]
    }

    /// Põe o aviso, uma vez, e confere: daqui em diante é o pulso que traz o que muda.
    fn note(&mut self) -> Vec<Output> {
        if std::mem::replace(&mut self.noted, true) {
            return Vec::new();
        }
        vec![Output::Note(Some(NO_REALTIME)), Output::CatchUp]
    }

    fn retry_in(&mut self, ms: u32) -> Output {
        self.wait += 1;
        self.held = false;
        Output::RetryIn { ms, n: self.wait }
    }

    /// Tenta de novo, se o combate não está encerrado.
    fn again(&mut self) -> Vec<Output> {
        if self.closed {
            self.held = true;
            return self.note();
        }
        self.state = State::Joining;
        self.held = false;
        vec![Output::Connect]
    }

    /// Tenta já, sem esperar a hora; com o combate encerrado, só confere.
    fn now(&mut self) -> Vec<Output> {
        let mut out = if self.closed {
            Vec::new()
        } else {
            self.again()
        };
        out.push(Output::CatchUp);
        out
    }
}

/// A espera com a sorte dentro: nunca passa de `ms`.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "a sorte vai de 0 a 1, e a parte que ela tira é menor que a espera"
)]
fn spread(ms: u32, luck: f64) -> u32 {
    let most = f64::from(ms * SPREAD / 100);
    ms - (most * luck.clamp(0.0, 1.0)) as u32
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
                event: "lote".to_owned(),
                payload: json!({ "a": 3 })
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
        let mut l = Link::new(|| 0.0);
        assert_eq!(
            l.step(Input::Start),
            vec![Output::Connect, Output::StartPulse(PULSE_MS)]
        );
        l
    }

    fn live() -> Link {
        let mut l = started();
        l.step(Input::Joined);
        l
    }

    /// A espera que a regra pediu: quanto e o número.
    fn wait_of(out: &[Output]) -> (u32, u32) {
        out.iter()
            .find_map(|o| match o {
                Output::RetryIn { ms, n } => Some((*ms, *n)),
                _ => None,
            })
            .expect("uma espera")
    }

    fn refusal(why: &str) -> Input {
        Input::Refused(why.to_owned())
    }

    #[test]
    fn the_first_join_that_works_goes_live_and_catches_up() {
        let mut l = started();
        assert_eq!(l.state(), State::Joining);
        assert_eq!(
            l.step(Input::Joined),
            vec![Output::Note(None), Output::CatchUp]
        );
        assert_eq!(l.state(), State::Live);
        assert_eq!(l.step(Input::Lote), vec![Output::CatchUp]);
        // o pulso de 30 s segue com o canal de pé, em silêncio: só confere, sem aviso na tela
        // (o que o Mestre faz fora da vista dos jogadores não gera mensagem)
        assert_eq!(l.step(Input::PulseDue), vec![Output::CatchUp]);
        assert_eq!(l.state(), State::Live);
    }

    #[test]
    fn the_missing_partition_gets_one_more_try_and_the_second_works() {
        let mut l = started();
        let (ms, n) = wait_of(&l.step(refusal("MissingPartition: x")));
        assert_eq!((l.state(), ms), (State::Refused, RETRY_MS));
        assert_eq!(l.step(Input::RetryDue(n)), vec![Output::Connect]);
        assert_eq!(
            l.step(Input::Joined),
            vec![Output::Note(None), Output::CatchUp]
        );
        assert_eq!(l.state(), State::Live);
    }

    #[test]
    fn the_refusal_tries_twice_and_then_only_every_ten_pulses() {
        let mut l = started();
        let (_, n) = wait_of(&l.step(refusal("MissingPartition")));
        l.step(Input::RetryDue(n));
        assert_eq!(
            l.step(refusal("MissingPartition")),
            vec![Output::Note(Some(NO_REALTIME)), Output::CatchUp]
        );
        for _ in 0..2 {
            // nem a rede que volta nem a aba à vista a apressam: a rede só pede a conferência
            assert_eq!(l.step(Input::Online), vec![Output::CatchUp]);
            assert_eq!(l.step(Input::Seen), Vec::new());
            assert_eq!(l.step(Input::RetryDue(n)), Vec::new());
            for _ in 1..REJOIN_EVERY {
                assert_eq!(l.step(Input::PulseDue), vec![Output::CatchUp]);
                assert_eq!(l.state(), State::Refused);
            }
            assert_eq!(
                l.step(Input::PulseDue),
                vec![Output::CatchUp, Output::Connect]
            );
            // recusada de novo: uma tentativa só, e o aviso já está na tela
            assert_eq!(l.step(refusal("MissingPartition")), Vec::new());
        }
        for _ in 0..REJOIN_EVERY {
            l.step(Input::PulseDue);
        }
        assert!(l.step(Input::Joined).contains(&Output::Note(None)));
        // a política não tem segunda tentativa
        let mut p = started();
        assert_eq!(
            p.step(refusal("Unauthorized: You do not have permissions")),
            vec![Output::Note(Some(NO_REALTIME)), Output::CatchUp]
        );
        assert_eq!(p.state(), State::Refused);
    }

    #[test]
    fn the_first_refusal_after_a_network_failure_still_has_its_second_try() {
        let mut l = live();
        let mut out = l.step(Input::Lost);
        for _ in 0..3 {
            let (_, n) = wait_of(&out);
            l.step(Input::RetryDue(n));
            out = l.step(Input::Lost);
        }
        let (_, n) = wait_of(&out);
        l.step(Input::RetryDue(n));
        let (ms, n) = wait_of(&l.step(refusal("MissingPartition")));
        assert_eq!(ms, RETRY_MS);
        assert_eq!(l.step(Input::RetryDue(n)), vec![Output::Connect]);
        // e a recusa que vira falha da rede volta à regra da rede
        let (_, n) = wait_of(&l.step(Input::Lost));
        assert_eq!(l.state(), State::Waiting);
        assert_eq!(l.step(Input::RetryDue(n)), vec![Output::Connect]);
    }

    #[test]
    fn a_live_channel_the_server_refuses_enters_once_more_with_the_token_of_now() {
        let mut l = live();
        let (ms, n) = wait_of(&l.step(refusal("Token has expired")));
        assert_eq!((l.state(), ms), (State::Refused, RETRY_MS));
        assert_eq!(l.step(Input::RetryDue(n)), vec![Output::Connect]);
        assert_eq!(l.step(Input::Joined).len(), 2);
    }

    #[test]
    fn the_network_that_fails_is_tried_forever_each_time_a_little_later() {
        let mut l = live();
        let mut out = l.step(Input::Lost);
        // sem aviso na tela: caiu agora há pouco
        assert_eq!(out[0], Output::Log("O canal caiu: reconectando."));
        assert!(!out.iter().any(|o| matches!(o, Output::Note(_))));
        let mut waits = Vec::new();
        let mut notes = 0;
        for _ in 0..12 {
            let (ms, n) = wait_of(&out);
            waits.push(ms);
            // o pulso confere e não tenta: a tentativa tem a hora dela
            assert_eq!(l.step(Input::PulseDue), vec![Output::CatchUp]);
            assert_eq!(l.step(Input::RetryDue(n)), vec![Output::Connect]);
            // uma por vez
            assert_eq!(l.step(Input::RetryDue(n)), Vec::new());
            out = l.step(Input::Lost);
            notes += out
                .iter()
                .filter(|o| **o == Output::Note(Some(NO_REALTIME)))
                .count();
        }
        assert_eq!(waits[..WAITS_MS.len()], WAITS_MS);
        assert!(waits[WAITS_MS.len()..].iter().all(|&w| w == PULSE_MS));
        assert_eq!(notes, 1, "o aviso entra uma vez");
        let (_, n) = wait_of(&out);
        l.step(Input::RetryDue(n));
        assert_eq!(
            l.step(Input::Joined),
            vec![Output::Note(None), Output::CatchUp],
            "ao voltar, o aviso sai e a tela pede o que faltou"
        );
    }

    #[test]
    fn a_channel_that_enters_and_drops_keeps_waiting_longer_until_it_holds_for_a_pulse() {
        let mut l = live();
        for want in [WAITS_MS[0], WAITS_MS[1], WAITS_MS[2]] {
            let (ms, n) = wait_of(&l.step(Input::Lost));
            assert_eq!(ms, want);
            l.step(Input::RetryDue(n));
            l.step(Input::Joined);
        }
        l.step(Input::PulseDue);
        assert_eq!(wait_of(&l.step(Input::Lost)).0, WAITS_MS[0]);
    }

    #[test]
    fn the_wait_is_spread_and_never_longer_than_its_step() {
        assert_eq!(spread(30_000, 0.0), 30_000);
        assert_eq!(spread(30_000, 1.0), 21_000);
        assert_eq!(spread(1_000, 0.5), 850);
        assert_eq!(spread(1_000, f64::NAN), 1_000);
        assert_eq!(spread(1_000, 7.0), 700);
        let mut l = Link::new(|| 1.0);
        l.step(Input::Start);
        assert_eq!(wait_of(&l.step(Input::Lost)).0, 700);
    }

    #[test]
    fn the_network_back_or_the_tab_in_sight_tries_at_once_and_the_old_wait_is_worth_nothing() {
        for wake in [Input::Online, Input::Seen] {
            let mut l = live();
            let (_, old) = wait_of(&l.step(Input::Lost));
            assert_eq!(l.step(wake.clone()), vec![Output::Connect, Output::CatchUp]);
            assert_eq!(l.state(), State::Joining);
            assert_eq!(l.step(Input::RetryDue(old)), Vec::new());
            // e, falhando esta, a espera velha não adianta a nova
            let (ms, new) = wait_of(&l.step(Input::Lost));
            assert_ne!(old, new);
            assert_eq!(l.step(Input::RetryDue(old)), Vec::new());
            // a rede que voltou recomeça a conta das esperas; a aba, não
            let want = if wake == Input::Online { 0 } else { 1 };
            assert_eq!(ms, WAITS_MS[want]);
        }
        // de pé, só confere se o canal vive
        let mut l = live();
        assert_eq!(l.step(Input::Online), vec![Output::Probe, Output::CatchUp]);
        assert_eq!(l.step(Input::Seen), vec![Output::Probe]);
        assert_eq!(l.state(), State::Live);
        // entrando: a aba espera a tentativa que corre, e a rede que volta a recomeça
        let mut l = started();
        assert_eq!(l.step(Input::Seen), Vec::new());
        assert_eq!(
            l.step(Input::Online),
            vec![Output::Connect, Output::CatchUp]
        );
        assert_eq!(l.state(), State::Joining);
    }

    #[test]
    fn a_late_clock_does_not_drop_a_good_channel() {
        let on_time = Input::Mute {
            wait: BEAT_WAIT_MS,
            waited: BEAT_WAIT_MS + 100,
        };
        // a aba escondida: o relógio de 8 s tocou um minuto depois
        let late = Input::Mute {
            wait: BEAT_WAIT_MS,
            waited: 60_000,
        };
        let mut l = live();
        for _ in 0..3 {
            assert_eq!(l.step(late.clone()), vec![Output::Probe]);
            assert_eq!(l.state(), State::Live);
            assert_eq!(l.step(Input::Beat), Vec::new());
        }
        // sem resposta também ao segundo, atrasado ou não, caiu; e o pulso no meio não conta como resposta
        for second in [late.clone(), on_time.clone()] {
            let mut l = live();
            l.step(late.clone());
            l.step(Input::PulseDue);
            assert_eq!(wait_of(&l.step(second)).0, WAITS_MS[0]);
            assert_eq!(l.state(), State::Waiting);
        }
        // com o relógio em dia, a primeira falta já derruba
        let mut l = live();
        wait_of(&l.step(on_time));
        assert_eq!(l.state(), State::Waiting);
        // fora do canal de pé, não diz nada
        assert_eq!(l.step(late), Vec::new());
    }

    #[test]
    fn a_closed_combat_is_not_tried_again_until_it_reopens() {
        let mut l = live();
        l.set_closed(true);
        let (_, n) = wait_of(&l.step(Input::Lost));
        assert_eq!(
            l.step(Input::RetryDue(n)),
            vec![Output::Note(Some(NO_REALTIME)), Output::CatchUp]
        );
        assert_eq!(l.step(Input::Online), vec![Output::CatchUp]);
        assert_eq!(l.step(Input::Seen), vec![Output::CatchUp]);
        for _ in 0..2 * REJOIN_EVERY {
            assert_eq!(l.step(Input::PulseDue), vec![Output::CatchUp]);
        }
        l.set_closed(false);
        assert_eq!(
            l.step(Input::PulseDue),
            vec![Output::CatchUp, Output::Connect]
        );
        // recusado e encerrado: o mesmo
        let mut l = started();
        l.step(refusal("Unauthorized"));
        l.set_closed(true);
        for _ in 0..2 * REJOIN_EVERY {
            assert_eq!(l.step(Input::PulseDue), vec![Output::CatchUp]);
        }
        l.set_closed(false);
        assert!(l.step(Input::PulseDue).contains(&Output::Connect));
    }

    #[test]
    fn what_comes_out_of_turn_changes_nothing() {
        let mut l = Link::new(|| 0.0);
        for i in [
            Input::Joined,
            Input::Lost,
            Input::RetryDue(0),
            Input::Online,
            Input::Seen,
            refusal("x"),
        ] {
            assert_eq!(l.step(i), Vec::new());
        }
        assert_eq!(l.state(), State::Idle);
        let mut l = live();
        assert_eq!(l.step(Input::Joined), Vec::new());
        assert_eq!(l.step(Input::RetryDue(0)), Vec::new());
        assert_eq!(l.step(Input::Start), Vec::new());
        assert_eq!(l.state(), State::Live);
    }
}
