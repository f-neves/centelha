//! A conta no navegador: entrar por link no e-mail e sair (tarefa 081, ADR 0009).
//!
//! É o **segundo pacote WebAssembly** do site, sem Leptos, com o cliente do
//! Supabase dentro. O pacote comum (que todas as páginas baixam) não leva o
//! cliente: a barra do site lê a sessão gravada no navegador com código mínimo
//! e só carrega este pacote (por `import()`) quando a pessoa clica em "Sair";
//! a página `entrar/` o carrega ao abrir. O estudo que mediu a opção está no
//! relatório 077b; a decisão, na ADR 0009.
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
//! - [`ids`]: os `id` do HTML da página `entrar/`, que o gerador (`centelha-web`)
//!   e o navegador compartilham;
//! - `browser` (só no alvo wasm32): liga os passos à página e exporta as
//!   funções que o JavaScript chama.
//!
//! A interface do pacote (`conta_montar_entrada`, `conta_sair`) é estável entre
//! versões: os arquivos não têm hash no nome, e quem deixou a aba aberta antes
//! de uma publicação pode chamar o pacote novo a partir de uma ilha velha.

pub mod diary;
pub mod files;
pub mod group;
pub mod ids;
pub mod login;
pub mod next;
pub mod roster;
pub mod save;
pub mod table;
pub mod table_files;
pub mod tables;

#[cfg(target_arch = "wasm32")]
pub mod browser;
