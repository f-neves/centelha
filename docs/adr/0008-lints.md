# 0008 · Lints do workspace: mais rígidos, em etapas, sem tocar na paridade

Data: 05/12/2026. Estado: aceita.

## Contexto
Até aqui o workspace tinha `unsafe_code = "forbid"` e `clippy::all` em aviso, com o CI tratando aviso como erro. O autor mandou como referência uma configuração mais rígida: todo o `clippy::pedantic` em erro, `nursery` em aviso, e as falhas sempre explícitas (sem `unwrap`, `expect`, `panic`, indexação direta nem aritmética que possa estourar fora de teste). A medida da tarefa 044 da Infraestrutura (alvo nativo, fora de teste) deu: `pedantic` 322, `nursery` 697, `arithmetic_side_effects` 344, `indexing_slicing` 259, `unreachable_pub` 64, e as de falha explícita de 1 a 13 cada. A maior parte do peso das quatro maiores (de 71% a 87%) está no `centelha-engine` e no `centelha-web`, boa parte em código de conta.

O motor é um port com paridade obrigatória contra o TypeScript (R7). Trocar `+` por `checked_*` ou `saturating_*`, um `as` por outra conversão, ou `a * b + c` por `mul_add` pode mudar o resultado em borda, e a referência de paridade não se edita para passar.

## Decisão
1. **Etapas, cada uma numa tarefa, com o CI verde e a paridade igual no fim:**
   - etapa 1 (PR 120): `unused_qualifications`, `unused_import_braces`, `trivial_casts`, `trivial_numeric_casts`, `missing_debug_implementations`, `clippy::todo`, `clippy::unimplemented`, e o `rustdoc` (`broken_intra_doc_links` em erro, `private_intra_doc_links` em aviso, `cargo doc` com `-D warnings` no CI);
   - etapa 2: `unwrap_used`, `expect_used`, `panic`, `unreachable` em erro, liberados em teste pelo `clippy.toml`; `unreachable_pub` e `single_use_lifetimes`;
   - etapa 3: `clippy::pedantic`, crate por crate (primeiro `centelha-supabase` e `centelha-data`), com `module_name_repetitions`, `missing_errors_doc`, `must_use_candidate` e `return_self_not_must_use` liberados;
   - etapa 4: `indexing_slicing` e `arithmetic_side_effects`, caso a caso, com a paridade como prova de cada troca.
2. **Exceção no ponto, com motivo.** Quando a regra não cabe (um invariante de verdade, uma exigência do Leptos), `#[expect(lint, reason = "...")]` no item, com o porquê em português. Nada de `allow` amplo por módulo ou por crate. A única exceção é o código que só roda em teste e não vai ao site nem ao app: os arquivos de teste de integração (`tests/`) e os exemplos (`examples/`) levam no topo um `#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, reason = "...")]`, porque o `allow-*-in-tests` do `clippy.toml` só cobre as funções `#[test]` e os módulos `#[cfg(test)]`, não as funções de apoio desses arquivos.
3. **O que não entra nunca no motor:** `clippy::suboptimal_flops` (o `mul_add` arredonda uma vez só e o JavaScript arredonda duas; a conta muda) e qualquer troca de conversão numérica (`cast_*`) que a paridade não confirme. O `nursery` entra só lint por lint, as mecânicas (`use_self`, `missing_const_for_fn`), nunca o grupo inteiro.
4. **Comportamento observável não muda por lint.** Um `panic` que hoje nunca dispara pode virar erro tipado; uma saída que hoje sai não muda. Assinatura pública listada no `CONTRACTS.md` só muda com o contrato junto.

## Consequências
- Cada etapa custa uma tarefa e um PR; as etapas 3 e 4 podem levar várias.
- Código novo nasce já dentro das etapas ligadas.
- A configuração de referência fica fora do repositório; esta ADR guarda o que foi decidido dela.

## Andamento
- Etapa 1: ligada no PR 120.
- Etapa 2: ligada no PR 126.
- Etapa 3a: `clippy::pedantic` em `deny` no `centelha-data` e no `centelha-supabase` (PR 128), pelo topo do `lib.rs` de cada um, com quatro `allow` (`module_name_repetitions`, `missing_errors_doc`, `must_use_candidate`, `return_self_not_must_use`); `doc-valid-idents` no `clippy.toml` com `PostgREST` e `GoTrue`. 14 exceções no ponto, com motivo.
- Etapa 3b: `clippy::pedantic` em `deny` no `xtask` e no `centelha-web` (PR 139), inclusive `src/bin/site.rs` e o módulo `supabase`, com os mesmos quatro `allow`; 128 correções mecânicas e 87 pontos cobertos por 58 `#[expect]`, com motivo. O `sheet_editor.rs` fica fora por um `allow(clippy::pedantic)` na declaração do módulo, até a tarefa própria dele. Melhoria possível depois: `tech_item` e `tree_panel` (privados) por referência.
- Etapa 3c: `clippy::pedantic` em `deny` no `centelha-engine` (PR 148), com os mesmos quatro `allow`. 150 pontos no alvo `lib` (nativo e `wasm32`), 260 com os módulos de teste do crate (106 deles `unreadable_literal` em tabelas de teste); um commit mecânico à parte e 88 `#[expect(lint, reason)]`. Regra do motor: nenhuma conta muda e nenhuma referência de paridade é editada; cast ou `float_cmp` que repete o JavaScript leva `#[expect]` com o motivo; nunca `mul_add` nem `midpoint` (o do std não é a conta `(a + b) / 2` do JavaScript em todos os casos); função grande de porte leva `#[expect(clippy::too_many_lines)]`, sem ser quebrada. A guarda do `to_fixed_2` para valores acima de 2^53 vem à parte (PR 149).
- Etapa 3d: `clippy::pedantic` no `sheet_editor.rs` (PR 154): saiu o `allow` da declaração do módulo no `lib.rs`; 38 pontos, 21 corrigidos num commit mecânico e 17 cobertos por `#[expect]` com motivo (9 deles `format_collect`, a trocar por `fold` com `write!` depois da fatia 8 da ficha). O `sheet_editor/browser/arsenal.rs` já tinha nascido com `#![deny(clippy::pedantic)]` (PR 147). O CI confere também a feature `supabase` do site (PR 141).
- Com a etapa 3d, todo o código existente está em `deny(clippy::pedantic)`; `centelha-app` e `centelha-grid` ainda são só o nome e levam o cabeçalho quando ganharem código. A prática: `#![deny(clippy::pedantic)]` e os quatro `allow` no topo de cada raiz de crate (`lib.rs`, `main.rs`, `bin/site.rs`), com comentário citando esta ADR, porque `[lints] workspace = true` não aceita acréscimo por crate. Exceções que se repetiram: `needless_pass_by_value` em componente do Leptos e em API pública do `CONTRACTS.md`; `too_many_lines` em desenho de página, leitura passo a passo e porte de função grande; `format_collect`; casts exatos no domínio, com o motivo dizendo qual é o domínio.
- Regra de merge que veio das etapas: lint não conflita em texto, conflita em significado (o PR 128 quase entrou com um `Select::neq` que o PR 125 trouxe depois do CI dele). Antes do merge, o CI do PR tem de ter rodado sobre o `main` da hora; se o `main` andou com código em crate que o PR usa, junta-se o `main` e roda-se o CI de novo.
- Fica para depois: a etapa 4 (`indexing_slicing`, `arithmetic_side_effects`), com a paridade como prova de cada troca no motor; o `nursery`, lint por lint. `suboptimal_flops` e a troca de `cast_*` no motor continuam proibidos.
