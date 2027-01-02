# 0016 · O compilado do mapa em binário

Data: 19/12/2026. Estado: aceito (19/12/2026).

## Contexto

O ADR 0015 (item 1) põe a compilação do mapa num crate próprio, o `centelha-grid-mapa`. Esse crate lê o `mapa.json` e gera, com o `i_overlay` e o `i_triangle`, o que o motor não sabe calcular sem ponto flutuante:
- as regiões limpas de cada camada;
- a área andável de cada classe de raio;
- os triângulos dessa área.

A sonda S4 (G004, aceita em 18/12/2026) mediu esse compilado nos mapas sintéticos de 500 e de 1.000 trechos:

| Formato | Tamanho com gzip | Meta |
|---|---|---|
| JSON | 264.186 e 273.948 B | passa dos 200 KB |
| Binário da sonda (`CGM1`: LEB128, zigue-zague e delta) | 99.082 e 101.288 B | cabe |

O XXH64 do binário deu o mesmo no nativo e no navegador. O plano (§7.2b) fechou o binário e deixou o contrato para este ADR.

O que o motor já calcula ao ler o `mapa.json` (as células da visão, os muros, as aberturas e as conferências do `Map::from_json`) não entra no compilado. O `mapa.json` continua sendo a fonte. O compilado é derivado e sempre se refaz a partir dele.

## Decisão

1. **Dois arquivos, um por público, no mesmo formato.**
   - O `mapa.compilado.bin` é feito do `Map` do Mestre e só vai ao Mestre e à função que decide.
   - O `mapa.jogadores.compilado.bin` é feito só do `Map::for_players()` (a porta secreta já virou muro, como no `players_json`). É o único que vai ao jogador.
   - Nenhum dos dois diz se o outro é diferente dele. Se o mesmo arquivo trouxesse a parte dos jogadores só quando ela difere da do Mestre, o próprio sinal já contaria ao jogador que o mapa tem algo escondido (o canário, item 9).
   - Cada arquivo tem no máximo 4 MiB, o mesmo `MAX_BYTES` do `mapa.json`. O leitor e o escritor ficam no `centelha-grid`, no módulo `compiled`, em inteiros e sem dependência nova. Assim o mesmo código lê na tela, na função do Supabase e nos testes nativos. O `centelha-grid-mapa` só monta os valores e chama o escritor.

2. **O cabeçalho.**
   - Bytes 0 a 2: `CGM` em ASCII.
   - Byte 3: a versão do formato, um `u8`. Este ADR é a versão 2, e a 3 é a de quem tem teto (nota no fim). A 1 foi a da sonda e é recusada.
   - Bytes 4 a 11: o XXH64 do texto de origem, em `u64` little-endian. No do Mestre, o texto é o `Map::to_json()`; no dos jogadores, o `Map::players_json()`. É o único campo de largura fixa do arquivo, e por isso o único em que a ordem dos bytes importa. Usar a forma canônica de escrita faz o compilado não depender de espaços nem da ordem das chaves do arquivo que o Mestre subiu.
   - Depois, em LEB128 sem sinal: a largura e a altura do mapa, em cm.
   - Por fim, um `u8` de sinais, todo reservado: na versão 2 ele vale 0.

3. **Os números.**
   - Todo número depois do cabeçalho é LEB128, com 7 bits por byte e o byte menos significativo primeiro. O LEB128 não tem ordem de bytes de plataforma.
   - Os números com sinal vão em zigue-zague (`0, -1, 1, -2...` viram `0, 1, 2, 3...`).
   - Cada lista leva a contagem na frente.
   - Cada contorno grava o primeiro ponto como diferença de `(0, 0)` e cada ponto seguinte como diferença do anterior.
   - Os índices dos triângulos gravam a diferença para o índice anterior, em zigue-zague.

4. **A ordem dos campos.** Depois do cabeçalho, nos dois arquivos:
   1. **Pisos:** uma lista. Cada item tem a região de origem (o índice dela no `Map` de onde o arquivo foi feito) e as formas.
   2. **Terreno difícil:** uma lista no mesmo formato.
   3. **Classes de raio:** uma lista. Cada classe tem o raio em cm, a área andável (as formas), os pontos (um contorno) e os índices dos triângulos.

   Uma forma é uma lista de contornos: o primeiro é a borda de fora e os outros são os buracos. Cada uma das listas acima vai numa ordem fixa:
   - os pisos e o terreno difícil, pela região de origem, crescente;
   - as classes, pelo raio, crescente;
   - as formas e os contornos, na ordem em que a compilação os entrega. O hash igual no nativo e no navegador já foi medido na S4, e a prova de ida e volta abaixo o confere.

5. **As classes de raio.** São as que o jogo usa: hoje 25, 50 e 100 cm. Um raio novo entra por nota neste ADR, sem mudar a versão, porque a lista já leva os raios.

6. **A leitura é estrita.** O leitor recusa o arquivo inteiro, com um erro tipado, e não devolve nada pela metade. Os casos de recusa:
   - **Cabeçalho e tamanho:**
     - marca errada;
     - versão diferente de 2;
     - arquivo maior que 4 MiB;
     - byte de sinais diferente de 0.
   - **Números:**
     - arquivo que acaba no meio;
     - número que não cabe no campo (`i32` nas coordenadas, `u32` nos índices);
     - LEB128 com byte sobrando (como `0x80 0x00` para o 0). Cada valor tem uma escrita só, e é isso que garante um hash só.
     - contagem cujos itens, no menor tamanho que ocupam (um ponto, 2 bytes; um contorno, 7; um polígono, 8; uma camada, 2; uma classe, 4; um índice, 1), não cabem nos bytes que restam;
     - sobra no fim.
   - **Formas:**
     - polígono sem nenhum contorno (a forma tem ao menos a borda de fora);
     - contorno com menos de 3 pontos;
     - ponto fora do retângulo do mapa, de `(0, 0)` até `(largura, altura)`;
     - região de origem repetida, fora de ordem ou além das regiões do `mapa.json`;
     - raios fora de ordem crescente, repetidos ou menores que 1.
   - **Triângulos:**
     - número de índices que não é múltiplo de 3;
     - índice além dos pontos da classe.
   - **Origem:** o XXH64 de origem diferente do texto do mapa com que o compilado é lido (o `to_json()` para o do Mestre, o `players_json()` para o dos jogadores).

   O leitor não reserva memória pela contagem lida: as listas crescem com o que de fato se lê. A ordem das regiões e dos raios, o raio de pelo menos 1, o polígono com contorno, o contorno de 3 pontos e os índices de três em três são conferidos enquanto se lê. Um arquivo hostil de 4 MiB é recusado cedo, sem ocupar centenas de MiB.

7. **O hash.** O hash de cada compilado é o XXH64, com semente 0 (`hash::hash_bytes`), do arquivo inteiro. Ele fica ao lado do arquivo, na linha do mapa no banco, e quem lê o confere antes de usar.
   - O JSON do compilado, se for preciso para depurar, sai do binário sob pedido e não vai para o servidor.

8. **A versão muda quando muda o layout.** Um compilado de outra versão não é migrado: os dois se refazem a partir do `mapa.json`. O mapa sem os dois compilados válidos abre no editor, que compila de novo, e não abre na mesa.

9. **O canário.** O compilado dos jogadores de um mapa com porta secreta é igual, byte a byte, ao do mesmo mapa com a parede inteira no lugar da porta. É a mesma prova da 7b da G004, que fez isso no `players_json` (0 diferenças em 1.000 cortes), agora no compilado. Ela vale porque o arquivo dos jogadores só vê o `for_players()`. Uma mudança que leve ao arquivo dos jogadores qualquer coisa do mapa do Mestre derruba essa prova.

## Alternativas

- **JSON:** passa da meta (264 a 274 KB com gzip) e não traz nada que o binário não tenha.
- **`postcard`:** é uma dependência a mais e não faz o delta dos contornos. Teria de ser medido de novo, e a recusa estrita ficaria por conta da biblioteca.
- **`bitcode` e `bincode`:** já foram descartados no plano (§8), um por não prometer o formato e o outro por estar abandonado.
- **Inteiros de largura fixa em little-endian:** a leitura fica mais simples, mas os bytes antes do gzip passam a ser cerca de três vezes mais. Um ponto passa de 2 a 4 bytes em delta para 8.
- **Manter a versão 1 da sonda:** ela não tem a ligação com o mapa de origem e aceita LEB128 com byte sobrando. Dois arquivos diferentes poderiam ser o mesmo compilado.
- **Um arquivo só, com a parte dos jogadores gravada só quando difere da do Mestre:** era a primeira proposta deste ADR. Vaza: o jogador que recebe o arquivo vê o sinal ligado e sabe que há porta secreta, e leva junto a parte do Mestre e o hash do JSON do Mestre.

## Consequências

- **As provas:**
  - uma proptest de ida e volta (escrever e ler dá o mesmo valor, e ler e escrever dá os mesmos bytes);
  - um teste por recusa;
  - os bytes de um compilado pequeno fixados no teste;
  - o hash de um compilado de exemplo igual no nativo e no wasm, na bancada;
  - a prova do canário (item 9), sorteando o corte da porta secreta, como a 7b;
  - mutantes no leitor, com zero sobrevivente.
- **O custo no wasm** do motor é o do leitor e o do escritor, sem dependência nova. Ele entra na medida do PR.
- **A tabela de tamanhos** (1.000 trechos e 200 aberturas, §7.3) passa a ser medida com o compilado novo. A meta continua 200 KB com gzip, para cada um dos dois arquivos.
- **A sonda S4** recomendou duas reduções: guardar só as classes de raio que o jogo usa, e omitir a parte dos jogadores quando ela é igual à do Mestre. A primeira está no item 5. A segunda fica de fora pelo canário (item 9): o mapa sem segredo guarda dois arquivos com o mesmo corpo, o que custa espaço no Storage e nada ao jogador. Os dois diferem só na origem, porque o `players_json` de um mapa sem aberturas sai na versão 3 do `mapa.json`.
- **Fora deste ADR:** onde o arquivo mora no Storage e a coluna do hash no banco. Os dois entram com a tarefa que guarda o mapa no servidor.

## Nota de 02/01/2027: a versão 3, com o teto (ADR 0024)

- A versão 3 tem mais uma lista, a dos **tetos**, entre o terreno difícil e as classes de raio, no formato das outras duas: a região de origem, crescente, e as formas. A altura de cada teto é a da região, no `mapa.json`.
- Só se grava a 3 quando há teto. O compilado do mapa sem teto é o da versão 2, com os mesmos bytes.
- A leitura aceita as duas. Ela recusa a 3 sem nenhum teto, e o teto de uma região que não tem um.
