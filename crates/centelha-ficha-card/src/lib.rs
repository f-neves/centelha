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
//! - [`group`](mod@group): o resumo das fichas que o Grupo da mesa imprime e grava;
//! - `browser` (só no `wasm32`): a busca do arquivo, o modal e os resumos do Grupo.

pub mod card;
pub mod group;
pub mod names;

#[cfg(target_arch = "wasm32")]
mod browser;
#[cfg(target_arch = "wasm32")]
pub use browser::{ficha_card_abrir, ficha_card_html, ficha_card_resumos};

pub use card::{CardData, Opts, card_html};
pub use group::{group_summaries, group_summary};
#[cfg(not(target_arch = "wasm32"))]
pub use names::data_json;
pub use names::{DATA_FILE, names};
