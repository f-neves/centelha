//! A rede da mesa do Mestre (tarefa 136): a parte pura, testada no nativo com um servidor de mentira. O navegador
//! só liga estas peças ao `fetch`, ao WebSocket e aos relógios (`browser`).
//!
//! - [`pedido`]: os pedidos à função `mesa-intencao` e ao banco, e a leitura das respostas.
//! - [`real`]: o transporte de verdade (a sessão do site, o envio, a repetição do pedido sem resposta).
//! - [`sincronia`]: conferir a tela com o servidor pelo número do evento, sem entrar duas vezes.
//! - [`canal`]: as mensagens do Realtime e a regra de entrar, tentar de novo e cair no pulso.

pub mod canal;
pub mod pedido;
pub mod real;
pub mod sincronia;
