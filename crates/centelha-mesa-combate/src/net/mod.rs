//! A rede da mesa do Mestre (tarefa 136): a parte pura, testada no nativo com um servidor de mentira. O navegador
//! só liga estas peças ao `fetch`, ao WebSocket e aos relógios (`browser`).
//!
//! - [`request`]: os pedidos à função `mesa-intencao` e ao banco, e a leitura das respostas.
//! - [`live`]: o transporte de verdade (a sessão do site, o envio, a repetição do pedido sem resposta).
//! - [`sync`]: conferir a tela com o servidor pelo número do evento, sem entrar duas vezes.
//! - [`channel`]: as mensagens do Realtime e a regra de entrar, tentar de novo e cair no pulso.

pub mod channel;
pub mod live;
pub mod request;
pub mod sync;
