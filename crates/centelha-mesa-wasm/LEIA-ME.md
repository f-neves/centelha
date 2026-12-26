# centelha-mesa-wasm

O motor da mesa (ADR 0017) em WebAssembly, para a função do servidor. As chamadas são as do `board::wire` do `centelha-grid`, com os nomes em português, e devolvem o mesmo texto JSON, byte a byte.

## Montar

```
cargo xtask mesa
```

Grava em `target/mesa/pkg/`:

- `centelha_mesa_bg.wasm`, o WebAssembly (release, `opt-level = "z"` e `wasm-opt -Oz`);
- `centelha_mesa.js`, a cola em módulo ES (`wasm-bindgen --target web`);
- `centelha_mesa.d.ts`, os tipos;
- `package.json`, que só diz ao Node que a cola é módulo ES.

O pacote fica fora do `dist/` do site. O teto dele está em `tools/ci/tetos-mesa.json`. `--dev` monta sem otimizar e sem o `wasm-opt`.

## Carregar

A mesma cola roda no Node e no Deno. Carregue os bytes do WebAssembly e chame `initSync` uma vez:

```js
import { initSync, intencao } from './centelha_mesa.js';

initSync({ module: await Deno.readFile(new URL('./centelha_mesa_bg.wasm', import.meta.url)) });
const resposta = JSON.parse(intencao(instantaneo, mapaJson, papel, intencaoJson));
```

As chamadas:

| chamada | resposta |
|---|---|
| `novo_combate(mapa_json, sistema)` | `{"hash","instantaneo"}` ou `{"recusa","frase"}` |
| `intencao(instantaneo, mapa_json, papel, intencao_json)` | `{"eventos":[...],"hash","instantaneo"}` ou `{"recusa","frase"}` |
| `desfazer(base, mapa_json, papel, eventos_json, intencao_json)` | `{"eventos":[desfeito ou restaurado],"hash","instantaneo"}` ou `{"recusa","frase"}` |
| `refazer(base, mapa_json, eventos_json)` | `{"hash","instantaneo"}` ou `{"erro","frase"}` |
| `aplicar(instantaneo, mapa_json, evento_json)` | `{"hash","instantaneo"}` ou `{"erro","frase"}` |
| `vista(instantaneo, mapa_json, audiencia, vista_anterior_json)` (ADR 0018) | `{"vista","hash_visao"}` ou `{"erro","frase"}` |
| `filtrar(vista_anterior_json, instantaneo, mapa_json, audiencia, eventos_json)` (ADR 0018, fatia b) | `{"lote","vista","hash_visao"}` (o `lote` pode ser `null`) ou `{"erro","frase"}` |
| `aplicar_lote(vista_json, lote_json)` (ADR 0018, fatia b; para as fixtures) | `{"vista","hash_visao"}` ou `{"erro","frase"}` |
| `intencao_jogador(instantaneo, mapa_json, papel, intencao_json, chave)` (ADR 0018, item 11, fatia c5) | `{"eventos":[...],"hash","instantaneo","jogador":{"ok":true}}` ou `{"recusa","frase","jogador":{"recusa","frase"}}` |
| `mapa_jogadores(instantaneo, mapa_json)` (ADR 0018, item 12) | `{"mapa":{...}}` (o mapa dos jogadores, o que vai ao navegador do jogador) ou `{"erro","frase"}` |

- O `instantaneo` e o `base` entram em bytes (`Uint8Array`); a resposta os devolve em base64 padrão.
- O `papel` é `mestre` ou `jogador:N` e vem do banco, pela conta do JWT, nunca do corpo do pedido.
- O `desfazer` recebe a intenção `{"v":1,"tipo":"desfazer","evento":seq}`, com `"ate":seq` se são vários, ou a `{"v":1,"tipo":"restaurar","evento":seq}`, que refaz o último desfeito, como ela chega do navegador.
- Os códigos de recusa e de erro estão no `CONTRACTS.md` (`board::wire`).
- A `intencao_jogador` é a intenção do jogador como o navegador dele a manda: nos números de peça da audiência `jogadores`, que a `chave` do combate leva aos do motor, e com o `papel` `jogador:N` que o banco deu. Os eventos, o `hash` e o `instantaneo` são do servidor (gravar e `filtrar`); ao jogador vai só o `jogador`, byte a byte. Quando a falha é do servidor (o papel, a chave, o mapa, o instantâneo), o `jogador` traz `erro_do_servidor`, e o motivo de verdade fica no `recusa` de fora. O jogador pede mover, ordem, virar e porta; a declaração de ação dá `mestre_declara`.

## O tamanho das entradas

A memória do WebAssembly cresce com a entrada e não encolhe depois: com 32 MiB de zeros numa chamada, o pico foi de 97 MiB. Por isso a função do servidor corta o tamanho de cada entrada antes de chamar, e recusa o que passar:

| entrada | teto |
|---|---|
| instantâneo e base | 4 MiB |
| histórico (`eventos_json`) | 16 MiB, o teto da lista (`MAX_LOG_BYTES`) |
| intenção e evento | 256 KiB (`MAX_JSON_BYTES`) |
| intenção do jogador (`intencao_jogador`) | 8 KiB (`MAX_PLAYER_INTENT_BYTES`; a maior que vale, a rota de 256 pontos nos extremos do mapa, tem uns 4.100 bytes); acima, `intencao_grande`, antes de ler o mapa e o instantâneo |
| mapa | 4 MiB, o teto do `mapa.json` (`map::MAX_BYTES`) |
| vista anterior | 4 MiB (`MAX_VIEW_BYTES`) |
| eventos da intenção (`filtrar`) | 16 MiB, como o histórico |
| lote (`aplicar_lote`) | 8 MiB (`MAX_BATCH_BYTES`) |

A `vista_anterior_json` das chamadas `vista` e `filtrar` é só a `vista` que o servidor guardou da última resposta para aquela audiência, nunca texto vindo do cliente: com uma vista anterior forjada, a marca de uma peça só nasce se a peça existe, e isso sonda os números das peças. O servidor projeta depois de cada evento e guarda a vista; uma vista anterior mais velha que um evento mostraria se uma peça foi tirada à vista ou longe dela (ADR 0018, item 3).

O `filtrar` é a chamada de cada intenção: recebe a vista guardada e os eventos que a `intencao` (ou o `desfazer`) acabou de devolver, e responde o lote e a vista nova. Com o `lote` `null`, o servidor não grava nada e o `aseq` da audiência não anda; senão, grava a vista nova e manda ao navegador `{"aseq","lote","hash_visao"}` com o `aseq` seguinte (ADR 0018, item 7).

## Provar

```
node tools/mesa/fixtures.mjs
deno run --allow-read tools/mesa/fixtures.mjs
```

Passa as fixtures de `crates/centelha-grid/tests/fixtures/mesa/` pelo WebAssembly e confere cada resposta. O CI roda os dois no job `Site`.