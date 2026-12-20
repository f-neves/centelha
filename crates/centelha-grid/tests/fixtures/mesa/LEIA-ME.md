# As fixtures da mesa

ADR 0017, fatia 4, e ADR 0018, fatias a (as vistas), b (os lotes) e d1 (o número da peça por audiência). O teste `crates/centelha-grid/tests/mesa_fixtures.rs` gera estes arquivos pelo motor e confere, byte a byte, que o motor ainda escreve os mesmos.

**Nunca edite à mão.** Para mudar, mude o motor ou o teste e regrave:

```
MESA_FIXTURES=regravar cargo test -p centelha-grid --test mesa_fixtures
```

O diff mostra o que mudou. Depois do merge da fatia 4, a versão 1 do evento e do instantâneo está congelada: um diff aqui que não seja acréscimo pede outra versão. A fatia d2 do ADR 0018 (esconder e mostrar) trouxe a versão 2: os tipos novos (`escondida`, `mostrada`, `esconder`, `mostrar`, `por_escondida`) têm `"v":2`, os da v1 seguem com `"v":1`, e o instantâneo passou à versão 2 (todo `instantaneo` destas fixtures mudou por isso: o byte da versão e a contagem das escondidas no fim). O hash do estado sem escondida não mudou. A fatia d3 (o aliado) trouxe os tipos `aliado`, `sem_aliado`, `aliar` e `desaliar`, também com `"v":2`, e o instantâneo passou à versão 3 (outra vez todo `instantaneo` mudou: o byte da versão e a contagem dos aliados no fim; o hash do estado sem aliado não mudou). Na vista, o `dono` da peça com os campos do dono passou a ser `"mestre"` ou o número do membro, como no corpo da peça, e o byte do dono entrou nos bytes canônicos: o JSON das vistas destas fixtures não mudou, e o `hash_visao` de todas mudou. O formato da vista só congela quando ela for ao primeiro jogador. A fatia c2 trouxe o tipo `esbarrou`, com `"v":2`; nada antigo mudou.

## O que tem

Cada `.json` é o texto exato que o motor escreve, numa linha só e sem quebra no fim.

- `mapa.json`: o mapa do Mestre, o `mapa_json` de todas as chamadas. É uma sala com a parede em x = 500: o muro 0, a porta comum 1, a porta secreta 2, o muro 3, a janela 4, o muro 5, e um terreno difícil.
- `eventos/`: um exemplo de cada evento (`relogio-*` um por evento do relógio).
- `intencoes/`: um exemplo de cada intenção (`ordem-*` um por tipo de ordem). Os eventos e as intenções são exemplos do formato e não vêm de uma partida.
- `cenario/NN-*.json`: uma partida curta pelas chamadas, em ordem. Do 22 ao 31: esconder com marca, as recusas, mostrar, esconder sem marca, pôr a peça 4 já escondida e desfazer essa escondida. Do 32 ao 39: a peça 4 vira aliada mostrando as intenções (`mostra_intencoes`) e sem mostrar, as recusas, é escondida aliada e é desmarcada. O 40 e o 41: a ordem do jogador mirando a peça escondida e a que não existe dão a mesma recusa (fatia c1). O 42 e o 43: uma peça do jogador fora da luta anda contra a peça 4, escondida, e para no contato, com a `movida` cortada e o `esbarrou` (fatia c2), que não vai no lote dos jogadores. O campo `chamada` diz qual:
  - `novo_combate`: `sistema` e `resposta`;
  - `intencao`: `papel`, `intencao` e `resposta`. O instantâneo de entrada é o da última resposta antes dele que tem `instantaneo`;
  - `desfazer`: `papel`, `base_passo`, `evento` (o `seq` a desfazer), `intencao` (a intenção `desfazer` desse `seq`, que a chamada do servidor recebe) e `resposta`. O `base` é o instantâneo da resposta do passo `base_passo`, e o histórico é a lista dos eventos das respostas depois dele, em ordem;
  - `refazer`: `base_passo` e `resposta`, com o histórico da mesma forma, até o passo de antes;
  - `aplicar`: `instantaneo_passo`, `evento` e `resposta`.
- `aceitas/`: as grafias que a versão 1 aceita, cada uma com o `texto` dado, o `canonico` que o motor escreve depois de ler, o `instantaneo_passo` e a `resposta`, que o texto dado e o canônico dão iguais: dois eventos da partida como o `jsonb` do Postgres os devolve (outra ordem de chaves, com espaço), pela chamada `aplicar` no instantâneo de antes deles, e uma intenção escrita à mão, com quebras de linha e tabulação, pela chamada `intencao` como o `papel`.
- `recusas/`: as leituras recusadas. As da chamada `intencao` vão contra o instantâneo da resposta do passo 04 do cenário e trazem o `papel`, o texto exato da intenção (`intencao_texto`) e `espacos_no_fim`: quantos espaços acrescentar ao texto antes de chamar, que é o caso acima do teto. As `desfazer-*` são da chamada `desfazer`, com o `base_passo` e o histórico das respostas depois dele até o `ate_passo`, e mostram a ordem da conferência: a leitura estrita, o tipo (`nao_e_desfazer`, mesmo para o jogador) e o papel. Entre elas, as grafias que a versão 1 recusa: o `-0`, o BOM (o `bom.json` tem o caractere U+FEFF de verdade no começo do `intencao_texto`), o `\u` sem precisão e o `\/`. Os dois `escape-*-lido` mostram o contrário: o `\n` e o `\u000a` são lidos, e a recusa é a da palavra (`valor desconhecido em tipo`), não a do JSON. As `vista-*` são da chamada `vista` no instantâneo do passo 04, com a `audiencia`, a `chave` e o texto da vista anterior (`vista_anterior_texto`): a do Mestre, a de um jogador só, a vista anterior que não se lê, a chave em maiúsculas e a chave vazia. A `filtrar-eventos-invalidos` é da chamada `filtrar`, com a `chave` e o texto dos eventos (`eventos_texto`); as `lote-*` são da chamada `aplicar_lote`, com a `vista` e o texto do lote (`lote_texto`): a mesma peça duas vezes em `sumiu` (`lote_invalido`) e a peça que a vista não tem (`lote_nao_casa`).
- `vistas/NN.json`: a vista dos jogadores (`chamada` `vista`) depois de cada passo NN do cenário, com o `instantaneo_passo`, a `audiencia`, a `chave`, a `vista_anterior` (a `vista` da resposta do arquivo anterior, ou `null` no 00, quando a chamada recebe `""`) e a `resposta`. O `marca.json` usa o instantâneo do passo 04 (a porta fechada) com a vista do passo 07 (a peça 3 vista pela porta aberta) e mostra a marca "visto por último".
- `lotes/NN.json`: o lote dos jogadores (`chamada` `filtrar`) depois de cada passo NN do cenário, com a `chave`, encadeado como o servidor faz: a `vista_anterior` é a `vista` da resposta do arquivo anterior (`null` no 00, quando a chamada recebe `""`), e os eventos são os da resposta do passo `eventos_passo` do cenário, em lista (`[]` no passo sem eventos). O 00 e o 18 (o desfazer) trazem a vista inteira; os passos sem nada para os jogadores, `"lote": null`. O `fixtures.mjs` também aplica cada lote à vista anterior pelo `aplicar_lote` e confere que dá a `vista` da resposta, byte a byte.
- `numero/`: o número da peça por audiência (ADR 0018, item 13). O `vetor.json` é o vetor fixo da permutação: uma lista de `chave`, `audiencia`, `peca` (o número do motor) e `numero` (o da audiência), com as duas chaves de teste e os extremos, que o servidor e o Node conferem pela chamada `numero`. Os `peca-*` são da chamada `peca_do_numero` (a volta), com a `chave`, a `audiencia` e o `numero`: o número de uma peça da vista do passo 04, um número de peça nenhuma (a volta responde a peça do motor do mesmo jeito; quem recusa é a intenção, com `nao_e_sua` para o jogador, como para a peça de outro), a chave vazia e a audiência do Mestre.

O cenário mostra o que o servidor precisa ver:
- a recusa da peça de outro e a da peça que não existe são iguais (passos 08 e 09);
- a porta secreta escondida recusa como o muro comum, na porta (10 e 11) e no caminho (12 e 13);
- desfazer o fechamento do Tick volta com as ordens pendentes (18), e fechar de novo dá o mesmo Tick (19);
- refazer do começo dá o mesmo estado (20).

## Para o servidor

- O `tools/mesa/fixtures.mjs` passa estas fixtures pelo WebAssembly do servidor (`cargo xtask mesa`), no Node e no Deno, e confere cada resposta byte a byte. É também o exemplo de como encadear as chamadas.

- O `JSON.stringify` dos objetos `intencao`, `evento` e `resposta` dá o texto exato: a ordem dos campos é a do motor, nenhum campo é número como nome, e os textos não têm caractere de controle.
- O `instantaneo` vem em base64 padrão: o servidor guarda os bytes e manda os bytes na chamada seguinte.
- O `hash` vem em 16 dígitos hexadecimais, porque o `u64` não cabe no número do JavaScript. Todo número dos eventos fica dentro de ±(2^53 − 1).
- O instantâneo e o hash são só do Mestre e do servidor. Ao jogador vai a vista (ADR 0018), e só depois da fatia d.
- As chaves destas fixtures são de teste e públicas. A chave de um combate o servidor sorteia ao criar o combate (16 bytes, `gen_random_bytes`), guarda onde o jogador não lê e passa às chamadas `vista`, `filtrar`, `numero` e `peca_do_numero` em 32 dígitos hexadecimais minúsculos (`encode(..., 'hex')`). Nenhuma resposta traz a chave, nem a de erro. O servidor guarda a última `vista` de cada audiência e a manda como `vista_anterior` na chamada seguinte; se a perder, manda `""`.
- O `papel` vem do JWT, nunca do corpo do pedido.
- Os códigos de recusa e de erro estão no `CONTRACTS.md` (`board::wire`).
