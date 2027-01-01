//! A rede comum das páginas do combate da mesa (tarefa 145): a do Mestre (`mesa/combate/`) e a do jogador. O que é de
//! uma só (os pedidos, as frases, o que fazer com o que chega) fica no pacote dela, para o texto e o código do Mestre
//! não irem ao navegador do jogador.
//!
//! - [`endpoint`]: o endereço do projeto, os cabeçalhos e a chamada de uma função do banco.
//! - [`session`]: a sessão do site no combate, o envio e a repetição do pedido sem resposta.
//! - [`channel`]: as mensagens do Realtime e a regra de entrar, tentar de novo e cair no pulso.
//! - [`sheet`]: a ficha que se abre pela peça, com o endereço do retrato.
//! - `browser` (só no wasm32): o armazenamento da sessão, os relógios e o socket do canal.

pub mod channel;
pub mod endpoint;
pub mod session;
pub mod sheet;

#[cfg(target_arch = "wasm32")]
pub mod browser;
