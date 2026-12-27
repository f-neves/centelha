//! A conferência da tela com o servidor: pede os eventos depois do último que a tela conhece e os entrega a ela. É o
//! que o canal (um lote chegou), o pulso de 30 s, a volta de uma queda e o pedido sem resposta clara pedem. Os eventos
//! que a tela já tem não entram duas vezes (a conta é pelo número do evento), e uma conferência não começa por cima
//! da outra.

use std::cell::Cell;
use std::future::Future;

use centelha_grid_view::mesa::{Batch, Fed};

/// De onde vêm os eventos.
pub trait Source {
    /// Os eventos depois de `seq`, o texto de cada um, em ordem, e os avisos deles.
    fn since(&self, seq: u64) -> impl Future<Output = Result<Batch, String>>;
    /// Espera `ms` milissegundos.
    fn pause(&self, ms: u32) -> impl Future<Output = ()>;
}

/// Para onde vão: a tela.
pub trait Sink {
    /// De onde pedir: depois do último evento que a tela conhece, ou de antes de um esbarrão cujo aviso ela não leu.
    /// Nada enquanto ela não abriu.
    fn known(&self) -> Option<u64>;
    /// Entrega os eventos à tela.
    fn feed(&self, batch: &Batch) -> Fed;
}

/// Quantas vezes se espera a tela ficar livre (ela espera uma resposta ou anima), e quanto cada vez, em ms.
pub const BUSY_TRIES: u32 = 40;
pub const BUSY_WAIT_MS: u32 = 250;

/// O que uma conferência fez.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    /// Nada de novo (ou outra conferência já está rodando e vai refazer a pergunta).
    Quiet,
    /// Entraram tantos eventos na tela.
    Applied(usize),
    /// A tela não ficou livre a tempo: o próximo aviso do canal ou o pulso traz de novo.
    Busy,
    /// Não deu para perguntar ao servidor: a frase.
    Offline(String),
    /// Os eventos não casam com o estado da tela: ela está fora de passo.
    Broken,
    /// A mesa mandou o que esta página não conhece: ela é mais antiga.
    Old,
}

/// Uma conferência por vez: quem chega com outra rodando só pede que ela repita a pergunta no fim.
#[derive(Debug, Default)]
pub struct Catcher {
    running: Cell<bool>,
    again: Cell<bool>,
}

impl Catcher {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Há uma conferência correndo.
    #[must_use]
    pub fn running(&self) -> bool {
        self.running.get()
    }

    /// Confere a tela com o servidor.
    pub async fn run<S: Source, K: Sink>(&self, src: &S, sink: &K) -> Outcome {
        if self.running.replace(true) {
            self.again.set(true);
            return Outcome::Quiet;
        }
        let mut total = 0usize;
        let (mut broken, mut old) = (false, false);
        // quem pediu no meio é atendido também quando esta não deu certo: a leitura dela pode ser de antes do que o pedido
        // veio contar (o encerramento, por exemplo), e só o pulso o traria
        let last = loop {
            self.again.set(false);
            let one = pass(src, sink).await;
            if let Outcome::Applied(n) = one {
                total += n;
            }
            broken |= one == Outcome::Broken;
            old |= one == Outcome::Old;
            if !self.again.get() {
                break match one {
                    _ if old => Outcome::Old,
                    _ if broken => Outcome::Broken,
                    Outcome::Applied(_) | Outcome::Quiet if total > 0 => Outcome::Applied(total),
                    other => other,
                };
            }
        };
        self.running.set(false);
        last
    }
}

async fn pass<S: Source, K: Sink>(src: &S, sink: &K) -> Outcome {
    let Some(known) = sink.known() else {
        return Outcome::Quiet;
    };
    let batch = match src.since(known).await {
        Ok(t) => t,
        Err(why) => return Outcome::Offline(why),
    };
    if batch.events.is_empty() {
        return Outcome::Quiet;
    }
    for _ in 0..BUSY_TRIES {
        match sink.feed(&batch) {
            Fed::Applied(n) => return Outcome::Applied(n),
            Fed::Failed => return Outcome::Broken,
            Fed::Old => return Outcome::Old,
            Fed::Busy => src.pause(BUSY_WAIT_MS).await,
        }
    }
    Outcome::Busy
}
