//! A ficha resumida: o card de leitura de um personagem (port de `src/lib/ficha-card.ts` do site atual).
//!
//! A ficha completa é a ferramenta de montar o personagem; o card mostra só o que existe (perícia zerada,
//! Arte não comprada e saco de itens não aparecem), no vocabulário visual do card de criatura. Os números
//! saem do motor (`resumoFicha`, os textos do equipamento), nunca de uma conta repetida aqui.
//!
//! É um WebAssembly próprio, fora do comum e da conta: a página `mesas/` (e, adiante, o Grupo da mesa) o
//! carrega por `import()` só quando alguém clica em "Ver ficha resumida". Ele busca uma vez o
//! `dados/ficha-card.json` ([`data_json`]: o dicionário de nomes, as regras, as Raças e o equipamento),
//! monta o card e abre o modal que o gerador deixou na página.
//!
//! O card escapa todo texto que vem da ficha ou de quem chama (nome, conceito, textos livres, números
//! gravados como texto), inclusive os que o site atual escrevia crus (regra 9).
//!
//! - [`card`]: o HTML do card, puro, testado no nativo contra o `cardFichaHTML` executado;
//! - [`names`](mod@names): o dicionário de nomes (o `nomes-ficha.json.ts`) e o arquivo de dados inteiro;
//! - `browser` (só no `wasm32`): a busca do arquivo e o modal.

pub mod card;
pub mod names;

#[cfg(target_arch = "wasm32")]
mod browser;
#[cfg(target_arch = "wasm32")]
pub use browser::ficha_card_abrir;

pub use card::{CardData, Opts, card_html};
#[cfg(not(target_arch = "wasm32"))]
pub use names::data_json;
pub use names::{DATA_FILE, names};
