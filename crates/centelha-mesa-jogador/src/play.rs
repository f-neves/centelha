//! A jogada (tarefa 145, fatia 4): o gesto do jogador vai à função `mesa-intencao` e volta só um "sim" ou a frase da
//! recusa. O que mudou no combate chega pelo canal, como para todo o grupo. A peça não anda na tela antes disso: se
//! andasse e o servidor a parasse, a volta dela chamaria a atenção para o ponto.

use centelha_mesa_rede::endpoint::Endpoint;
use centelha_mesa_rede::session::{GESTURE_MS, NO_CONNECTION, SESSION_OVER, Session, TOO_LATE};
use centelha_supabase::{Method, Request, Response, SessionStorage, Transport};
use serde_json::Value;

/// As esperas antes de mandar de novo a jogada que encontrou a fila ocupada, em milissegundos.
pub const QUEUE_WAITS_MS: [f64; 2] = [150.0, 400.0];
/// A espera antes de mandar de novo a que a rede perdeu.
pub const LOST_WAIT_MS: f64 = 400.0;

/// Como acabou a jogada. As frases vêm sem ponto final.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Played {
    /// Valeu: o que mudou chega pelo canal.
    Done,
    /// O motor recusou: a frase dele.
    Refused(String),
    /// Pedidos demais: espera um instante, e não manda de novo sozinha.
    TooFast,
    /// O Mestre encerrou o combate: nada mais vale nele.
    Closed,
    /// Não valeu, e a tela não muda.
    Failed(String),
    /// Não se sabe se valeu: a tela confere.
    Unsure(String),
    /// A tela já tinha desistido de esperar: nada mais saiu.
    Dropped,
}

/// O pedido da jogada: a intenção é o corpo, byte a byte, com os números da vista.
#[must_use]
pub fn play_request(ep: &Endpoint, token: &str, combat: &str, id: &str, intent: &str) -> Request {
    Request {
        method: Method::Post,
        url: format!(
            "{}/functions/v1/mesa-intencao?acao=jogada&combate={combat}&id={id}",
            ep.url()
        ),
        headers: ep.headers(token, Some("application/json")),
        body: Some(intent.to_owned()),
        bytes: None,
    }
}

/// O que fazer com uma resposta: acabou, ou vale mandar de novo.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Answer {
    End(Played),
    Queue,
    Lost,
}

fn read(r: &Response) -> Answer {
    let v = serde_json::from_str::<Value>(&r.body).unwrap_or(Value::Null);
    let failed = |t: &str| Answer::End(Played::Failed(t.to_owned()));
    let unsure = |t: &str| Answer::End(Played::Unsure(t.to_owned()));
    match (r.status, v["erro"].as_str().unwrap_or_default()) {
        (200, _) if v["ok"] == true => Answer::End(Played::Done),
        (200, _) if v["recusa"].is_string() => Answer::End(Played::Refused(
            v["frase"]
                .as_str()
                .unwrap_or("isso não vale agora")
                .to_owned(),
        )),
        (401, _) => failed(SESSION_OVER),
        (404, _) => failed("este combate não existe, ou você não está na mesa dele"),
        // o mesmo número para duas coisas: a fila passa logo, o combate encerrado não
        (409, "combate_encerrado") => Answer::End(Played::Closed),
        (409, _) => Answer::Queue,
        (413, _) => failed("o caminho é grande demais"),
        (429, _) => Answer::End(Played::TooFast),
        (400, "acao_desconhecida") => failed("a mesa ainda não está aberta aos jogadores"),
        (400 | 405, _) => failed("a mesa não entendeu o gesto"),
        (502..=504, _) => Answer::Lost,
        _ => unsure("o servidor não conseguiu atender agora"),
    }
}

/// Manda a jogada. A fila ocupada e a rede que caiu mandam de novo com o mesmo `id`, que o servidor reconhece; o resto
/// não se repete: são no máximo 4 pedidos. `luck` é o sorteio de 0 a 1 que espalha as esperas de quem bateu na fila junto.
/// `wanted` diz se a tela ainda espera: antes de cada pedido, se ela já desistiu, ele não sai. Um gesto que chegasse
/// depois, com a pessoa já fazendo outra coisa, seria uma surpresa.
pub async fn play<T: Transport, S: SessionStorage>(
    s: &Session<T, S>,
    id: &str,
    intent: &str,
    luck: f64,
    wanted: &dyn Fn() -> bool,
) -> Played {
    let token = match s.token().await {
        Ok(t) => t,
        Err(why) => return Played::Failed(why),
    };
    let mut queue = QUEUE_WAITS_MS.iter();
    let mut lost = false;
    loop {
        if !wanted() {
            return Played::Dropped;
        }
        let request = play_request(s.endpoint(), &token, s.combat(), id, intent);
        let answer = match s.send_within(request, GESTURE_MS).await {
            Ok(r) => read(&r),
            // já se esperou o bastante: não vale outro pedido, e a mesa pode ter atendido este
            Err(why) if why == TOO_LATE => Answer::End(Played::Unsure(why)),
            Err(_) => Answer::Lost,
        };
        match answer {
            Answer::End(p) => return p,
            Answer::Queue => match queue.next() {
                Some(ms) => s.wait(ms * (1.0 + luck / 2.0)).await,
                None => {
                    return Played::Failed("a mesa está ocupada, tente de novo".to_owned());
                }
            },
            Answer::Lost if lost => return Played::Unsure(NO_CONNECTION.to_owned()),
            Answer::Lost => {
                lost = true;
                s.wait(LOST_WAIT_MS).await;
            }
        }
    }
}
