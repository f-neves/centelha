//! O motor da mesa (ADR 0017) em WebAssembly, para a função do servidor: as chamadas do
//! `centelha_grid::board::wire` com os nomes em português (`novo_combate`, `intencao`, `desfazer`, `refazer`,
//! `aplicar`, e `vista`, `filtrar`, `aplicar_lote`, `numero`, `peca_do_numero`, `intencao_jogador` e
//! `mapa_jogadores`, do ADR 0018), sem estado de uma chamada para outra. O mapa e os JSON entram em texto, os
//! instantâneos em bytes
//! (`Uint8Array`), e cada chamada devolve o texto JSON da resposta, o mesmo do motor nativo, byte a byte: as
//! fixtures de `crates/centelha-grid/tests/fixtures/mesa/` passam pelo WebAssembly no Node e no Deno
//! (`tools/mesa/fixtures.mjs`).
//!
//! O `desfazer` recebe a intenção `{"v":1,"tipo":"desfazer","evento":seq}`, ou a `restaurar` com o mesmo campo, como ela
//! chega do navegador, e não o `seq` como número (o `u64` viraria `BigInt`): é o `undo_by_intent` do motor.
//!
//! `cargo xtask mesa` monta o WebAssembly, a cola e os tipos em `target/mesa/pkg/`, fora do `dist/` do site, com
//! teto próprio (`tools/ci/tetos-mesa.json`). Quem carrega chama `initSync({ module: bytes })` da cola e depois as
//! funções. No nativo o crate fica vazio: as chamadas são as do `board::wire`, testadas lá.

/// As chamadas para o JavaScript.
#[cfg(target_arch = "wasm32")]
pub mod server {
    use centelha_grid::board::wire;
    use wasm_bindgen::prelude::wasm_bindgen;

    /// O combate novo no mapa, com `system` `pgr` ou `simplificado`: o `wire::new_combat`.
    #[wasm_bindgen(js_name = novo_combate)]
    pub fn new_combat(map_json: &str, system: &str) -> String {
        wire::new_combat(map_json, system)
    }

    /// A intenção de quem pede (`mestre` ou `jogador:N`, que vem do banco, pela conta do JWT) no estado do
    /// instantâneo: o `wire::intent`.
    #[wasm_bindgen(js_name = intencao)]
    pub fn intent(snapshot: &[u8], map_json: &str, role: &str, intent_json: &str) -> String {
        wire::intent(snapshot, map_json, role, intent_json)
    }

    /// A `intencao` com a chave do combate e a vista guardada dos jogadores (o texto dela, `""` ou `chao`), que diz o chão que o grupo
    /// já viu a quem persegue: o `wire::intent_seen` (ADR 0025).
    #[wasm_bindgen(js_name = intencao_vista)]
    pub fn intent_seen(
        snapshot: &[u8],
        map_json: &str,
        role: &str,
        intent_json: &str,
        key_hex: &str,
        view_json: &str,
    ) -> String {
        wire::intent_seen(snapshot, map_json, role, intent_json, key_hex, view_json)
    }

    /// A intenção do jogador (`jogador:N`, do banco), nos números da audiência, com a chave do combate: o
    /// `wire::player_intent` (ADR 0018, item 11, fatia c5). Ao jogador vai só o campo `jogador` da resposta.
    #[wasm_bindgen(js_name = intencao_jogador)]
    pub fn player_intent(
        snapshot: &[u8],
        map_json: &str,
        role: &str,
        intent_json: &str,
        key_hex: &str,
    ) -> String {
        wire::player_intent(snapshot, map_json, role, intent_json, key_hex)
    }

    /// A `intencao_jogador` com a vista guardada (o texto dela, `""` ou `chao`), que diz o chão que o grupo já viu: o
    /// `wire::player_intent_seen`.
    #[wasm_bindgen(js_name = intencao_jogador_vista)]
    pub fn player_intent_seen(
        snapshot: &[u8],
        map_json: &str,
        role: &str,
        intent_json: &str,
        key_hex: &str,
        view_json: &str,
    ) -> String {
        wire::player_intent_seen(snapshot, map_json, role, intent_json, key_hex, view_json)
    }

    /// O Mestre desfaz pela intenção `desfazer`, com o base e o histórico depois dele: o `wire::undo_by_intent`.
    #[wasm_bindgen(js_name = desfazer)]
    pub fn undo(
        base: &[u8],
        map_json: &str,
        role: &str,
        log_json: &str,
        intent_json: &str,
    ) -> String {
        wire::undo_by_intent(base, map_json, role, log_json, intent_json)
    }

    /// O estado refeito a partir do base com o histórico: o `wire::replay`.
    #[wasm_bindgen(js_name = refazer)]
    pub fn replay(base: &[u8], map_json: &str, log_json: &str) -> String {
        wire::replay(base, map_json, log_json)
    }

    /// Um evento aplicado ao estado do instantâneo: o `wire::apply`.
    #[wasm_bindgen(js_name = aplicar)]
    pub fn apply(snapshot: &[u8], map_json: &str, event_json: &str) -> String {
        wire::apply(snapshot, map_json, event_json)
    }

    /// A vista da audiência (`jogadores`) no estado do instantâneo, com a vista anterior (`""` sem ela) e a chave
    /// do combate em hexadecimal: o `wire::view` (ADR 0018).
    #[wasm_bindgen(js_name = vista)]
    pub fn view(
        snapshot: &[u8],
        map_json: &str,
        audience: &str,
        previous_json: &str,
        key_hex: &str,
    ) -> String {
        wire::view(snapshot, map_json, audience, previous_json, key_hex)
    }

    /// O lote da audiência depois dos eventos de uma intenção, com a vista que o servidor guardou (`""` sem ela) e
    /// a chave do combate: o `wire::filter` (ADR 0018, fatia b).
    #[wasm_bindgen(js_name = filtrar)]
    pub fn filter(
        previous_json: &str,
        snapshot: &[u8],
        map_json: &str,
        audience: &str,
        events_json: &str,
        key_hex: &str,
    ) -> String {
        wire::filter(
            previous_json,
            snapshot,
            map_json,
            audience,
            events_json,
            key_hex,
        )
    }

    /// O número que a audiência vê para a peça do motor, pela chave do combate: o `wire::audience_number` (ADR
    /// 0018, item 13). Para o servidor juntar o nome e a arte da tabela à peça da vista.
    #[wasm_bindgen(js_name = numero)]
    pub fn audience_number(key_hex: &str, audience: &str, piece: u32) -> String {
        wire::audience_number(key_hex, audience, piece)
    }

    /// A volta: a peça do motor que a audiência vê com o número, sem olhar o tabuleiro: o
    /// `wire::piece_of_number`. Quem decide se a peça existe é a intenção.
    #[wasm_bindgen(js_name = peca_do_numero)]
    pub fn piece_of_number(key_hex: &str, audience: &str, number: u32) -> String {
        wire::piece_of_number(key_hex, audience, number)
    }

    /// O mapa dos jogadores no estado do instantâneo, com as secretas não reveladas como muro: o
    /// `wire::players_map`. É o mapa que vai ao navegador do jogador.
    #[wasm_bindgen(js_name = mapa_jogadores)]
    pub fn players_map(snapshot: &[u8], map_json: &str) -> String {
        wire::players_map(snapshot, map_json)
    }

    /// O `mapa_jogadores` do combate em que o chão vai na vista (`chao` no lugar da primeira vista anterior): o
    /// `wire::players_map_without_floor`, sem chão, terreno, beira nem altura de muro.
    #[wasm_bindgen(js_name = mapa_jogadores_sem_chao)]
    pub fn players_map_without_floor(snapshot: &[u8], map_json: &str) -> String {
        wire::players_map_without_floor(snapshot, map_json)
    }

    /// O lote aplicado à vista, como o navegador do jogador faz: o `wire::apply_batch`. Fica aqui para as fixtures
    /// conferirem no Node e no Deno o mesmo que o navegador vai fazer.
    #[wasm_bindgen(js_name = aplicar_lote)]
    pub fn apply_batch(view_json: &str, batch_json: &str) -> String {
        wire::apply_batch(view_json, batch_json)
    }
}
