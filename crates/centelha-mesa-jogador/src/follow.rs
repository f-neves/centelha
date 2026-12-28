//! Seguir o combate (tarefa 145, fatia 3): o que chega pelo canal e o que se pede ao banco, entregues ao [`Keeper`], que
//! decide. Uma conferência por vez; o que se pede enquanto uma corre vira mais uma volta no fim dela.

use std::cell::{Cell, RefCell};

use centelha_grid_view::player::{Ask, BatchText, Draw, Keeper, MapText, Need, News, Page};
use centelha_grid_view::unread::OLD_PAGE;
use centelha_mesa_rede::endpoint::{Endpoint, rpc};
use centelha_mesa_rede::session::{SESSION_OVER, Session};
use centelha_supabase::{Request, Response, SessionStorage, Transport};
use serde_json::{Value, json};

use crate::open::{Closed, NO_COMBAT, open, read_names};

/// Quantos lotes por resposta (o banco não dá mais que isto).
const PAGE: u32 = 200;
/// Quantas vezes uma conferência abre o combate de novo antes de desistir.
const REOPENS: u8 = 2;
/// Quantos pedidos uma conferência faz antes de parar: o banco guarda os 256 lotes mais novos, e dois pedidos os trazem.
/// Um servidor que sempre tenha mais a dizer não prende a página num laço: o pulso seguinte continua.
const ROUNDS: u8 = 20;

/// O que falta à tela (`grid_lotes_do_jogador`).
#[must_use]
pub fn page_request(ep: &Endpoint, token: &str, combat: &str, at: Ask) -> Request {
    rpc(
        ep,
        token,
        "grid_lotes_do_jogador",
        &json!({
            "p_combate": combat,
            "p_aseq": at.batch,
            "p_nseq": at.names,
            "p_mseq": at.map,
            "p_limite": PAGE,
        }),
    )
}

fn text(v: &Value) -> Option<String> {
    v.as_str().map(str::to_owned)
}

fn read_map(v: &Value) -> Option<MapText> {
    Some(MapText {
        version: v["m"].as_u64()?,
        since: v["a"].as_u64()?,
        text: text(&v["t"])?,
    })
}

/// Lê a resposta do banco. O campo que a tela não conhece não é lido.
///
/// # Errors
///
/// A frase, sem ponto final.
pub fn read_page(r: &Response) -> Result<Page, String> {
    let v = serde_json::from_str::<Value>(&r.body).unwrap_or(Value::Null);
    match r.status {
        200 => {}
        401 => return Err(SESSION_OVER.to_owned()),
        _ if v["code"] == "P0002" => return Err(NO_COMBAT.trim_end_matches('.').to_owned()),
        s => return Err(format!("o servidor respondeu com o erro {s}")),
    }
    let batch = |b: &Value| {
        Some(BatchText {
            number: b["aseq"].as_u64()?,
            text: text(&b["lote"])?,
            hash: text(&b["hash_visao"])?,
        })
    };
    let read = || {
        Some(Page {
            batches: v["lotes"]
                .as_array()?
                .iter()
                .map(batch)
                .collect::<Option<_>>()?,
            more: v["mais"].as_bool()?,
            restart: v["recomecar"].as_bool()?,
            names: (!v["aparencias"].is_null()).then(|| read_names(&v["aparencias"])),
            names_version: v["nseq"].as_u64()?,
            map: match &v["mapa"] {
                Value::Null => None,
                m => Some(read_map(m)?),
            },
            // o banco de antes do aviso de encerramento não diz: não saber não é estar aberto
            closed: v["encerrado"].as_bool(),
        })
    };
    read().ok_or_else(|| "a resposta do servidor não é a esperada".to_owned())
}

/// Lê um aviso do canal. O que a tela não conhece, ou não lê, não é novidade.
#[must_use]
pub fn read_news(event: &str, v: &Value) -> Option<News> {
    match event {
        "lote" => Some(News::Batch {
            number: v["a"].as_u64()?,
            hash: text(&v["h"])?,
            names: v["n"].as_u64()?,
            text: text(&v["l"]),
        }),
        "mapa" => Some(News::Map {
            version: v["m"].as_u64()?,
            since: v["a"].as_u64()?,
            text: text(&v["t"]),
        }),
        "aparencia" => Some(News::Names {
            version: v["n"].as_u64()?,
        }),
        "combate" => Some(News::Closing {
            closed: v["e"].as_bool()?,
            batch: v["a"].as_u64()?,
            version: v["n"].as_u64()?,
        }),
        _ => None,
    }
}

/// Como acabou uma conferência.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    /// A tela está em dia.
    Fine,
    /// Já havia uma conferência correndo: ela dá mais uma volta.
    Busy,
    /// Não deu para perguntar, ou o servidor não quis responder: a frase, sem ponto final.
    Failed(String),
    /// O que o servidor manda não casa, nem abrindo de novo.
    Broken,
    /// A mesa mandou o que esta página não conhece: ela é mais antiga.
    Old,
}

/// O combate aberto, seguido.
#[derive(Debug)]
pub struct Follower<T: Transport, S: SessionStorage> {
    session: Session<T, S>,
    keeper: RefCell<Keeper>,
    busy: Cell<bool>,
    again: Cell<bool>,
    /// A mesa mandou o que esta página não lê. Só a tela em dia desliga.
    old: Cell<bool>,
    /// Quantas perguntas já saíram, e quantas eram quando a mesa confirmou o último gesto.
    asks: Cell<u64>,
    confirmed: Cell<Option<u64>>,
}

impl<T: Transport, S: SessionStorage> Follower<T, S> {
    pub fn new(session: Session<T, S>, keeper: Keeper) -> Self {
        Self {
            session,
            keeper: RefCell::new(keeper),
            busy: Cell::new(false),
            again: Cell::new(false),
            old: Cell::new(false),
            asks: Cell::new(0),
            confirmed: Cell::new(None),
        }
    }

    /// Um gesto saiu, ou, com `confirmed`, a mesa disse que ele valeu.
    pub fn gesture(&self, confirmed: bool) {
        self.confirmed.set(confirmed.then(|| self.asks.get()));
    }

    /// A última pergunta ao banco saiu depois de a mesa confirmar o gesto: a resposta dela conta com ele. A que saiu antes
    /// pode voltar sem o lote do gesto.
    pub fn answers_gesture(&self) -> bool {
        self.confirmed.get().is_some_and(|n| self.asks.get() > n)
    }

    pub fn session(&self) -> &Session<T, S> {
        &self.session
    }

    /// O que há de novo para desenhar, uma vez.
    pub fn take(&self) -> Option<Draw> {
        self.keeper.borrow_mut().take()
    }

    /// Por que nenhum gesto sai agora, se é o caso: a página é mais antiga que a mesa, ou a tela espera o mapa que casa com a
    /// vista.
    pub fn held(&self) -> Option<&'static str> {
        if self.old.get() {
            Some(OLD_PAGE)
        } else if self.keeper.borrow().torn() {
            Some("O mapa da mesa mudou: espere um instante e faça de novo.")
        } else {
            None
        }
    }

    /// A mesa mandou o que esta página não lê.
    pub fn old(&self) -> bool {
        self.old.get()
    }

    /// O combate está encerrado: dá para olhar, e nenhum gesto vale.
    pub fn closed(&self) -> bool {
        self.keeper.borrow().closed()
    }

    /// O último lote que entrou.
    pub fn at(&self) -> u64 {
        self.keeper.borrow().ask().batch
    }

    /// Entrega um aviso do canal. Diz se é preciso conferir com o servidor. A página antiga não confere a cada aviso: cada
    /// conferência dela abre o combate de novo, e o pulso já faz isso.
    pub fn hear(&self, event: &str, payload: &Value) -> bool {
        let missing = read_news(event, payload)
            .is_some_and(|news| self.keeper.borrow_mut().hear(news) != Need::Nothing);
        missing && !self.old.get()
    }

    /// Há uma conferência correndo.
    pub fn checking(&self) -> bool {
        self.busy.get()
    }

    /// Confere a tela com o servidor. `show` é chamado a cada resposta que entrou.
    pub async fn catch_up(&self, show: &dyn Fn()) -> Outcome {
        if self.busy.replace(true) {
            self.again.set(true);
            return Outcome::Busy;
        }
        let out = self.rounds(show).await;
        self.busy.set(false);
        match out {
            Outcome::Old => self.old.set(true),
            Outcome::Fine => self.old.set(false),
            _ => {}
        }
        out
    }

    async fn rounds(&self, show: &dyn Fn()) -> Outcome {
        let mut reopened = 0;
        for _ in 0..ROUNDS {
            self.again.set(false);
            let (asked, page) = match self.page().await {
                Ok(p) => p,
                // quem pediu no meio é atendido também quando esta não deu certo: só o pulso traria o que ele veio contar
                Err(_) if self.again.get() => continue,
                Err(why) => return Outcome::Failed(why),
            };
            let need = self.keeper.borrow_mut().answer(asked, &page);
            show();
            match need {
                Need::Nothing if self.again.get() => {}
                Need::Nothing => return Outcome::Fine,
                Need::Ask => {}
                Need::Reopen if reopened == REOPENS => return Outcome::Broken,
                Need::Reopen => {
                    reopened += 1;
                    // a foto nova pode ser mais velha que o canal: a volta seguinte pergunta de novo
                    match open(&self.session).await {
                        Ok(k) => *self.keeper.borrow_mut() = k,
                        Err(Closed::Mismatch | Closed::NotStarted) => return Outcome::Broken,
                        Err(Closed::Old) => return Outcome::Old,
                        Err(Closed::Why(_)) if self.again.get() => continue,
                        Err(Closed::Why(t)) => {
                            return Outcome::Failed(t.trim_end_matches('.').to_owned());
                        }
                    }
                    show();
                }
            }
        }
        Outcome::Failed("a mesa muda mais depressa do que a tela acompanha".to_owned())
    }

    /// O pedido do que falta, e a resposta dele.
    async fn page(&self) -> Result<(Ask, Page), String> {
        let token = self.session.token().await?;
        let at = self.keeper.borrow().ask();
        self.asks.set(self.asks.get() + 1);
        let r = self
            .session
            .send(page_request(
                self.session.endpoint(),
                &token,
                self.session.combat(),
                at,
            ))
            .await?;
        read_page(&r).map(|page| (at, page))
    }
}
