// Os nomes dos WebAssembly em `dist/pkg/`, num lugar só: o gerador os
// lê daqui (`site::PKG_NAME`, `site::SHEET_PKG_NAME`, `site::BESTIARY_PKG_NAME`) e o `xtask` inclui este
// mesmo arquivo (`#[path]`) para gravar os pacotes com esses nomes.

/// O nome dos arquivos do WebAssembly e do script de cola em `dist/pkg/`.
pub const PKG_NAME: &str = "centelha_web";

/// O WebAssembly próprio da ficha (feature `sheet`, ADR 0006 item 4): as
/// ilhas comuns mais a ficha. Só `ficha/` o carrega; as outras páginas, o
/// [`PKG_NAME`].
pub const SHEET_PKG_NAME: &str = "centelha_ficha";

/// O WebAssembly próprio do bestiário (feature `bestiary`, ADR 0006, nota de
/// 06/12): as ilhas comuns que a página usa mais a montagem das fichas
/// adiadas. Só `bestiario/` o carrega.
pub const BESTIARY_PKG_NAME: &str = "centelha_bestiario";

/// O WebAssembly próprio do editor do bestiário (feature `bestiary-editor`): as ilhas comuns mais o
/// motor do editor (o contrato da fonte, a prévia e o card). Só `bestiario/editor/` o carrega.
pub const BESTIARY_EDITOR_PKG_NAME: &str = "centelha_bestiario_editor";

/// O WebAssembly da conta (`centelha-conta`, tarefa 081, ADR 0009): o cliente do Supabase sem o
/// Leptos, carregado por `import()` na página `entrar/` e no clique em "Sair". Nenhuma página o
/// carrega pelo `HydrationScripts`: o endereço sai por um `<meta>` do gerador.
pub const CONTA_PKG_NAME: &str = "centelha_conta";

/// O WebAssembly próprio da calculadora de recompensa (feature `reward`, tarefa 067): as ilhas comuns que a
/// página usa mais a calculadora. Só `recompensa/` o carrega; o comum não leva a conta nem os dados.
pub const REWARD_PKG_NAME: &str = "centelha_recompensa";

/// O WebAssembly da ficha resumida (`centelha-ficha-card`, tarefa 072): o card de leitura com o motor, sem o
/// Leptos e sem o Supabase. Só o clique em "Ver ficha resumida" o carrega, por `import()`; o endereço sai pelo
/// módulo da página que tem o botão.
pub const FICHA_CARD_PKG_NAME: &str = "centelha_ficha_card";

/// O WebAssembly da aba Criaturas da mesa (`centelha-criaturas`, ADR 0010): a casca da mesa, a sessão e a tela, sem
/// o Leptos e sem o motor. `mesa/criaturas` o carrega, por `import()`, no lugar do pacote da conta; o bestiário, só no
/// clique em "Adicionar à Mesa" (tarefa 108).
pub const CRIATURAS_PKG_NAME: &str = "centelha_criaturas";

/// O WebAssembly da aba Grupo da mesa (`centelha-grupo`, ADR 0010, F6): a casca da mesa, a sessão e a tela do
/// Grupo, sem o Leptos e sem o motor (o resumo das fichas vem do pacote da ficha resumida). Só `mesa/grupo` o
/// carrega, por `import()`, no lugar do pacote da conta.
pub const GRUPO_PKG_NAME: &str = "centelha_grupo";

/// O WebAssembly do Escudo do mestre (`centelha-escudo`, ADR 0010, F8): a casca da mesa, a sessão e a tela do
/// Escudo, sem o Leptos e sem o motor (o resumo das fichas vem do pacote da ficha resumida). Só `mesa` o carrega,
/// por `import()`, no lugar do pacote da conta.
pub const ESCUDO_PKG_NAME: &str = "centelha_escudo";

/// O WebAssembly dos mapas do Mestre (`centelha-meus-mapas`, ADR 0023): a casca da mesa, a sessão e a lista, sem o Leptos. Só
/// `mesa/mapas/` o carrega, por `import()`.
pub const MAPAS_PKG_NAME: &str = "centelha_meus_mapas";

/// O WebAssembly das preferências de leitura (`centelha-preferencias`, ADR 0010, F12, tarefa 105): a tela de
/// `configuracoes/` e a sessão para gravar na conta, sem o Leptos. Só `configuracoes/` o carrega, por `import()`.
pub const PREFERENCIAS_PKG_NAME: &str = "centelha_preferencias";

/// O WebAssembly do Grid local (feature `grid`, tarefa G003): as ilhas comuns que a página usa mais o desenho em
/// WebGL2 (`centelha-grid-view`). Só `grid/` o carrega.
pub const GRID_PKG_NAME: &str = "centelha_grid";

/// O WebAssembly da mesa de verdade do Mestre (`centelha-mesa-combate`, tarefa 135): o desenho do Grid com o `Board`
/// do motor, sem o Leptos. Só `mesa/combate/` o carrega, por `import()`; a `grid/` segue com o [`GRID_PKG_NAME`].
pub const MESA_COMBATE_PKG_NAME: &str = "centelha_mesa_combate";

/// O WebAssembly do combate do lado do jogador (`centelha-mesa-jogador`, tarefa 145). Só `mesa/jogador/` o carrega, por
/// `import()`. Não leva nada do que é só do Mestre.
pub const MESA_JOGADOR_PKG_NAME: &str = "centelha_mesa_jogador";

/// O lugar da versão no endereço dos pacotes do combate (`?v=`), nas duas páginas dele. O `xtask` troca a marca pelo resumo do
/// conteúdo do pacote, depois de o compilar: recarregar a página depois de uma publicação nunca devolve o pacote velho que o
/// navegador guardou, e a mesma montagem dá sempre o mesmo endereço.
pub const PKG_VERSION_MARK: &str = "versao-do-pacote";
