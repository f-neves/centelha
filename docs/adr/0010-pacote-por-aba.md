# 0010 · Um pacote por aba pesada da mesa

Data: 10/12/2026. Estado: aceita (decisão da coordenação, sobre as medidas da tarefa 100).

## Contexto
O pacote da conta (`centelha-conta`, ADR 0009) passou a levar, além de entrar, sair, `mesas/` e `personagem/`, a casca da mesa e cada aba que ganhou tela: o Escudo e o Grupo (F5), o Diário (F10), os Arquivos (F9) e as Criaturas (F7). Cada tela somou de 18 a 40 KB com gzip, e o pacote chegou a 282.376 B no CI do PR 313. Toda página da conta e da mesa baixa o pacote inteiro. O card da criatura (F7b) e as abas da fase 5 (Combate, Grid, Compêndio, Mapas) ainda vão entrar.

A tarefa 100 mediu quatro saídas no mesmo build local, com o caminho do `cargo xtask site` (release com `opt-level = "z"`, `wasm-bindgen --target web`, `wasm-opt -Oz`) e `gzip -9 -n`. Nesse build, a conta do main dava 282.164 B.

| Saída | Conta (gzip) | Pacote novo (gzip) | Quem baixa o quê |
|---|---|---|---|
| Hoje | 282.164 B | não há | todas as páginas da conta e da mesa: 282 KB |
| 1. Uma future só por tela, nas cinco telas do main | ~282 KB (de -1 a +1 KB) | não há | igual |
| 2a. O `String(numero)` do cliente sem a formatação de `f64` do Rust | 280.836 B (-1,3 KB) | não há | igual |
| 2b. 2a mais o serde sem formatar `f64` na mensagem de erro | 271.350 B (-10,8 KB) | não há | igual |
| 3. As Criaturas num pacote próprio, com a casca da mesa | 241.611 B (-40,6 KB) | 171.221 B | `mesa/criaturas/` baixa só o pacote novo; o resto, 241 KB |
| 3 com o card da F7b (estimativa) | 241.611 B | ~186 KB | `mesa/criaturas/`: ~186 KB |
| 4. Um pacote por aba da mesa | 179.253 B (-102,9 KB) | casca 123.340 B; Diário 145.566 B; Arquivos 155.750 B; Criaturas 171.221 B | cada página, entre 123 e 171 KB; ~120 KB comuns repetidos em cada aba |

**O que as medidas mostraram:**
- **A future única.** Trocar os `spawn_local` de cada ouvinte por uma fila e um laço único rendeu -594 B nos Arquivos e +361 B no Diário. O código da tela vai inteiro para dentro do laço, e cada `spawn_local` custa só ~300 B.
- **A formatação de `f64`.** O `flt2dec` (~25 KB crus) entra por três caminhos: o `js_number_text` de `mesas/`, o `js_number` do JSON gravado e a mensagem de erro de tipo do serde (`Unexpected::Float`). O serde monta o texto na hora em qualquer `Deserialize` de número, então só sai com o serde corrigido.
- **Um pacote por aba.** A base comum (o serde_json, o cliente, a sessão, a casca e os diálogos) pesa ~120 KB e se repete em cada pacote. Quem passa pelas cinco abas baixa ~595 KB além da conta, contra 282 KB uma vez.

## Decisão
1. **Sem future única nas telas que já existem.** Ela não reduz o peso. As telas novas podem usá-la para ler e testar melhor, não por causa do peso.
2. **O `String(numero)` do cliente deixa de usar o `Display` e o `LowerExp` de `f64`.** Os dois caminhos nossos (`tables_page` e `write`) passam a usar um módulo só, `js_number`, que pega os dígitos do `serde_json` (o `zmij`, já no pacote) e põe a vírgula e o expoente pelas regras do `Number::toString`. Não há fork do serde: 10,8 KB não pagam manter um.
3. **As Criaturas ganham um pacote próprio, `centelha-criaturas` (`pkg/centelha_criaturas.js`).**
   - O pacote leva a casca da mesa, a sessão e a tela. `mesa/criaturas` o carrega por `import()` no lugar do pacote da conta, e o card da F7b entra nele.
   - A sessão do navegador e as chamadas da conta (o `BrowserApi`, os passos de entrar e sair, as chamadas de cada página) saem para um crate rlib, `centelha-conta-api`, que não exporta nada ao JavaScript. A conta e o pacote novo dependem dele, e cada um exporta só as suas entradas.
   - Não se usa feature para isso: uma feature se unifica no workspace e poderia levar as entradas da conta para o outro pacote.
   - `centelha-conta`, `centelha-conta-api` e `centelha-criaturas` ficam sem `centelha-engine` e sem Leptos.
   - O pacote tem o seu teto no `tools/ci/tetos.json`, pela regra da ADR 0006 (base do CI mais 2%, ao milhar seguinte), e uma linha no `tamanho.mjs`.
   - **Como o pacote é carregado:** pelo `import()` direto do mesmo domínio, no módulo da página. Um carregador global (como o `globalThis` do `centelha-ficha-card`) só entra quando o pacote é chamado de outra página, que precisa dividir o carregamento; hoje só `mesa/criaturas/` chama este.
   - A paridade e a P2 de `mesa/criaturas/` continuam as mesmas; a P2 confere também que a página baixa o pacote novo e não o da conta.
4. **A regra para as próximas abas.** Uma aba nova vai para um pacote próprio, com a casca, quando somaria mais que ~30 KB com gzip à conta: o Combate e o Grid da fase 5 são os candidatos. As abas que já estão na conta (Escudo, Grupo, Diário, Arquivos) ficam.

## Consequências
- **Pesos (tarefa 101, CI do PR 314):**
  - a conta cai para 241.237 B (no build local, 241.016 B: -41.148 B sobre o mesmo build antes), com as Criaturas fora e o `js_number`;
  - o pacote das Criaturas fica com 168.677 B (teto de 173.000 B; a conta, 247.000 B);
  - `mesa/criaturas/` baixa 168 KB em vez de 282 KB;
  - as outras páginas da conta e da mesa baixam 241 KB.
- **O que se repete:** a casca da mesa, o cliente e a sessão vão nos dois pacotes. Quem abre uma aba da conta e depois as Criaturas baixa essa base duas vezes, ~120 KB.
- **A interface do pacote novo** (`criaturas_montar_mesa(base, aba)`) é estável entre versões, como a da conta (ADR 0009, item 5).
- **O "Sair" da barra** é JavaScript (`account.js`, tarefa 090) e não carrega pacote nenhum, também em `mesa/criaturas/`; a P2 confere.
- **A página da mesa** escolhe o pacote pela aba (`table_page::package_of`), e o `xtask` monta o pacote novo com os outros.
- **Os testes dos passos da conta** passaram para o `centelha-conta-api`, com os mesmos nomes e as mesmas referências de paridade.
