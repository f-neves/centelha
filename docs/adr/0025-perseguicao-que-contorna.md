# 0025 · A perseguição que contorna

Data: 02/01/2027. Estado: aceito. As fatias 1, 2 e 3 estão no código; a 4, da tela, espera a função no ar.

## Contexto

O autor decidiu (01/01/2027): quem persegue contorna os obstáculos sozinho, a cada Tick, sem nova ordem.

Hoje `Seguir` e `Ir ao encontro` vão em linha reta e param no muro. Para dar a volta, a tela acha o caminho e troca a perseguição por uma ida fixa até onde o alvo está: a peça deixa de acompanhar quem anda.

## Decisão

### 1. Uma busca só, no motor

1. **A busca passa para o `centelha-grid`,** num módulo `way`, e a tela usa a mesma e apaga a dela. A tela continua com o desenho e com a folga guardada entre um clique e outro.
2. **Muda pouco na conta.** A busca da tela já anda em inteiros. O ponto flutuante está na distância da célula ao muro, que vira raiz inteira em décimos de cm, na parada perto do alvo e no muro baixo do enxame, que o motor já tem em inteiros (`low.rs`).
3. A busca propõe, e o `check_path` e o `check_climb` conferem cada trecho, como hoje.
4. **O fechamento do Tick** busca para quem persegue com a reta barrada, a partir de onde todos estão no começo do Tick. A ordem continua `seguir` ou `encontro`; o caminho só existe durante a conta. O trajeto vai pelas dobras e acaba no alvo, e a peça para pela distância, como hoje.
5. **Parar perto passa a pedir a linha livre.** Hoje a distância não olha o muro. Com o contorno, a peça que passa rente a uma parede fina pararia do lado errado dela.
6. **O lugar de chegada não pode ter aliada parada.** A regra de hoje devolve ao começo do Tick quem pararia em cima dela, e no ensaio 10 de 480 perseguidores tinham caminho e não saíam do lugar, ao que parece por isso. O lugar ocupado sai da lista.
7. **Sem caminho, vai em reta, como hoje.** A porta fechada é muro: perseguir não abre porta. O contorno não salta; o `salto` do `encontro` só vale na reta. Com o escalador (ADR 0024), as duas peças precisam estar no chão.
8. **Peça comprida (ADR 0026):** o contorno não olha o rumo nem o corte. O caminho é o do círculo da largura, a partir do meio do corpo, e o mesmo tabuleiro dá o mesmo caminho, esticada ou apertada.

**Recusado:** *a tela mandar o caminho a cada Tick.* Dependeria de uma tela aberta.

### 2. O custo

Ensaio no ramo `frontend/181-ensaio`, em WebAssembly com `opt-level = "z"`, no Node, sem o `wasm-opt`, com a máquina dividida com outro trabalho. Só a busca, com a reta barrada; mediana e pior de cinco sorteios, em ms. O teto do Tick inteiro é 600.

| Mapa | Peças, alvos | Células de 10 cm, uma busca por peça | De 20 cm, uma por alvo (regra 3, abaixo) |
|---|---|---|---|
| labirinto | 30, 6 | 131 / 150 | **23 / 27** |
| | 200, 20 | 826 / 903 | **54 / 59** |
| | 200, um cada | 879 / 991 | **197 / 202** |
| aldeia | 30, 6 | 184 / 213 | **37 / 47** |
| | 200, 20 | 867 / 973 | **84 / 86** |
| | 200, um cada | 883 / 936 | **222 / 242** |
| floresta fechada | 30, 6 | 59 / 70 | **20 / 22** |
| | 200, 20 | 405 / 499 | **51 / 58** |
| | 200, um cada | 407 / 463 | **110 / 115** |

- Somando a grade do mapa e o movimento, **o pior Tick com 20 cm dá uns 335 ms.** Com 10 cm e 200 peças, passa do teto.
- Em nativo, a busca leva de metade a dois terços desse tempo. Caminhos e posições saíram iguais, por hash, nos dois.
- **Chega de verdade:** de 480 perseguidores de alvo parado, em 40 Ticks, 111 chegam perto em reta e 427 contornando. Dos 53 que faltam, 43 ficaram sem caminho pela busca (não conferidos um a um), e 10 são os do item 6 acima. Com 10 cm dá quase igual.

**O que se faz para caber,** nesta ordem:

1. Buscar só quando a reta está barrada.
2. Células de 20 cm na perseguição, com o ponto de mais folga guardado nos vãos estreitos. O clique da tela continua com 10.
3. Três ou mais do mesmo lado e corpo, atrás do mesmo alvo, fazem uma busca só, do alvo para fora.
4. **Um limite de células por Tick,** medido na fatia 2 para o fechamento caber nos 600 ms do CI: **100 mil células**. Com 1.024 peças, cada uma atrás de outra, ela levou até 1,6 s. Quem fica de fora **espera no lugar naquele Tick**, com a ordem viva e sem contar como barrado. Não vai em reta: a reta dele está barrada, e ele entraria num beco para voltar no Tick seguinte, sem fim. Parado, não perde o que já andou. A fila de cada grupo da seção 4 começa, a cada Tick, na peça seguinte, e a primeira de cada um é sempre atendida: a vez de todos chega.

5. **Antes da busca, pergunta-se se há passagem** para o corpo da peça até perto do alvo, com a linha livre, pelo que ela sabe (seção 4). Sem passagem, ela vai em reta, como manda o item 7, e não gasta nada do limite. A pergunta junta as células do tabuleiro uma vez só, para todos os tamanhos e alvos. Ela não olha os degraus, e na dúvida responde "pode haver": quem decide então é a busca. Tem limite próprio, e passado ele a resposta também é essa. Quando o limite da busca não estoura, o resultado é o mesmo de antes.

**Não se guarda o caminho entre Ticks.** Entraria no estado, no hash e nos eventos, e o alvo anda: teria de se refazer do mesmo jeito.

**Medido na fatia 2** (o fechamento inteiro, em WebAssembly no Node, com `opt-level = 3`, sem o `wasm-opt`; quatro mapas, mediana de cada um): 30 peças perseguindo, de 37 a 65 ms; 200, de 77 a 221 ms; 1.024, uma atrás da outra, de 145 a 476 ms, menos que os 591 a 1.443 de antes, porque quem passa do limite não anda. Com 250 mil células, 1.024 peças levavam 663 ms no CI. O caso que passa do teto, aqui, é o de 984 peças atrás de 40, na floresta: 1,3 s, contra 1,4 s antes. O custo é o de assentar a multidão, e não o da busca.

**Não medido:** a função no ar, e o fechamento completo com leitura e escrita.

### 3. Os combates abertos

1. **Nada novo se grava.** O evento `tick` já traz o resultado: onde cada uma terminou e por onde andou. O `apply` não busca nada. O que está gravado refaz igual, com o mesmo hash, e o desfazer não muda.
2. **Não há versão nova** do evento nem do instantâneo. Voltar à função anterior é seguro: ela lê tudo, e a perseguição volta a ir em reta.
3. A ordem de perseguir já dada passa a contornar no primeiro Tick fechado depois da publicação.

### 4. O segredo (ADR 0018)

Sim, o desvio conta. Por isso **a peça só desvia do que pode saber**:

| O que está no caminho | Peça de jogador, e aliado que mostra as intenções | Outra do Mestre |
|---|---|---|
| porta secreta não revelada, mesmo aberta | muro, como hoje para todos | muro |
| porta fechada que o grupo não vê | conta como aberta: a peça vai, encosta e para | desvia |
| peça escondida ou fora da vista | não conta: encosta e para, com o `esbarrou` só para o Mestre | a escondida não conta; das outras, desvia |
| chão que o grupo não viu | conta como liso: para na beira | desvia |

1. **O fechamento do Tick passa a receber o chão visto.** Hoje só o pedido do jogador o recebe (`validate_seen`). Sem ele, a peça do jogador não desviaria nem do buraco à vista.
2. **Sem caminho não vira recusa nem aviso ao jogador:** a peça vai em reta, como hoje.
3. **O limite por Tick atende primeiro as peças do grupo, depois as que ele vê, e por último as outras.** Num limite comum, uma multidão escondida mudaria o caminho de quem está à vista.
4. Perdido o alvo de vista, vale a marca de hoje, em reta. O grupo viu o lugar, então a reta costuma estar livre.

**Resíduo:** a criatura à vista que desvia de uma porta ou de um buraco que o grupo não viu conta que há algo ali. É o que o caminho traçado pelo Mestre já conta hoje (decisão 1).

### 5. Quem é segurado

Já decidido (fim do ADR 0024): quem é segurado por outra peça e anda menos de um décimo do passo daquele Tick conta como barrado.

1. **A conta:** o que ela andou contra o que andaria naquele Tick sem as outras peças (`stretch`, que já existe). Muro, subida e terreno difícil entram nos dois lados, e só sobra o que outra peça segurou.
2. **Não se olha quem segurou.** Se a escondida desse outra resposta, a ordem que acaba a denunciaria. Para a peça de jogador, a conta usa só o que o grupo sabe.
3. **No caminho comum,** a ordem acaba, com o aviso que já existe. **Na perseguição, não acaba:** o aviso sai, e no Tick seguinte a busca conta a parada como obstáculo, se a peça pode saber dela.

### 6. As fatias

| | O que entra | Publicação |
|---|---|---|
| 1 | A busca no motor, com a tela usando a mesma. Os testes de caminho da tela passam a valer para as duas | **site** |
| 2 | A perseguição no fechamento do Tick e no "completar a ação", a parada com linha livre, o lugar ocupado, o limite e o `esbarrou` | com a 3 |
| 3 | O que cada peça pode saber, o chão visto no fechamento, e quem é segurado | **função** |
| 4 | A tela: "Seguir" e "Ir ao encontro" voltam a ser uma ordem só, sem "dando a volta" | **site** |

A 4 só vai ao ar depois da 3: antes dela, a ordem simples iria em reta. A fatia 1 mexe em toda rota da tela e vai sozinha, com a comparação entre a busca antiga e a nova nos 38 mapas.

## Provas

- Os combates das referências: os mesmos bytes e hashes ao refazer. O mesmo Tick, por hash, em nativo e em WebAssembly.
- Com o alvo parado, o que falta do caminho nunca aumenta de um Tick para o outro.
- Dois mundos, com igualdade exata na vista: cada linha da tabela do item 4, e uma multidão escondida perseguindo, com o limite estourado.
- O beco com o limite tão baixo que só uma peça é atendida por Tick: o que falta do caminho de cada uma nunca aumenta, e todas chegam.
- A peça que cabe justa num vão o atravessa com a célula de 20 cm.
- O fechamento inteiro, com 200 perseguidores e com 1.024 peças, dentro dos 600 ms.

## Decisões de regra

Pela recomendação de cada pergunta, que mantém o que o jogo já faz. O autor pode mudar.

1. **A criatura do Mestre desvia do que o grupo ainda não viu:** da porta e do buraco, sim, porque conhece o lugar. De uma peça escondida, não, para não a denunciar.
2. **Quem persegue não abre a porta fechada no caminho.** Dá a volta ou para. Abrir continua sendo uma ordem.
3. **Quem não acha caminho** vai em reta até onde der, como hoje.
4. **O aliado do Mestre que mostra as intenções** sabe só o que o grupo sabe. O grupo vê a ordem dele.
