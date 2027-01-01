//! A conta sem as entradas do pacote (ADR 0010): os passos de entrar e sair, as chamadas de cada página com a
//! sessão e, no alvo wasm32, a sessão do navegador (`browser::BrowserApi`). Os pacotes WebAssembly que a usam
//! (`centelha-conta`, ADR 0009, e o das Criaturas da mesa, `centelha-criaturas`) exportam as suas próprias
//! entradas; este crate não exporta nada para o JavaScript, para que um pacote não leve as entradas do outro.
//!
//! O que há aqui:
//!
//! - [`next`]: o destino depois de entrar (`?proximo=`, só caminho interno do site);
//! - [`login`]: os passos da tela de entrar (pedir o link, ler o retorno, saber
//!   quem está, sair) e os textos, genéricos sobre o transporte e o
//!   armazenamento, para o teste rodar sem navegador;
//! - [`tables`]: as mesas e as fichas da pessoa (a página `mesas/`, tarefa 084): as duas listas, o personagem em
//!   branco, criar mesa e entrar por código, e o JSON que a ilha da página recebe;
//! - [`table`]: abrir a mesa (o cabeçalho de toda página da mesa, F5), com a sessão e os nomes guardados;
//! - [`files`]: o retrato e os arquivos da ficha salva (a página `personagem/`, tarefa 086), com a sessão;
//! - [`save`]: salvar e agir na ficha salva (a página `personagem/`, tarefa 087), com a sessão;
//! - [`group`]: o Grupo da mesa (a página `mesa/grupo`, F6 e tarefa 092), com a sessão, os nomes e os retratos;
//! - [`table_creatures`]: o "Adicionar à Mesa" do bestiário (tarefa 108), com a sessão;
//! - [`account`]: `conta/` e `admin/` (F2 e F11, tarefa 106), com a sessão: excluir a própria conta, o `eh_admin`,
//!   a lista das contas e excluir uma;
//! - [`ids`]: os `id` do HTML da página `entrar/`, que o gerador (`centelha-web`)
//!   e o navegador compartilham;
//! - `browser` (só no alvo wasm32): a sessão do `localStorage`, a configuração do `<head>` e o
//!   `browser::BrowserApi` que as telas recebem.

pub mod account;
pub mod combats;
pub mod diary;
pub mod drawings;
pub mod files;
pub mod group;
pub mod ids;
pub mod login;
pub mod next;
pub mod preferences;
pub mod roster;
pub mod save;
pub mod shield;
pub mod table;
pub mod table_creatures;
pub mod table_files;
pub mod tables;

#[cfg(target_arch = "wasm32")]
pub mod browser;
