# 0026 · A peça comprida

Data: 02/01/2027. Estado: aceito em 02/01/2027, por construir. O autor respondeu às cinco perguntas com o recomendado. Nada disto entra no código antes da peça na parede e no teto (ADR 0024) e da perseguição que contorna (ADR 0025).

## Contexto

Toda peça é um círculo com a largura do corpo. O cavalo, de 0,61 × 2,45 m, ocupa 61 cm.

Das 333 criaturas do bestiário, fora os enxames:
- 165 são mais compridas que largas, e em 157 o comprimento é o dobro da largura ou mais;
- em 95 ele passa da largura em mais de 2 m, e em 14, em mais de 10 m.

O personagem dos jogadores não tem comprimento na ficha, e continua um círculo.

**O que o autor já decidiu:**

| Onde | Decisão |
|---|---|
| CB13 | a peça comprida é uma cápsula: a faixa reta de pontas redondas, do tamanho exato da ficha, no rumo da peça |
| CB13-1 | vale o comprimento inteiro, com a cauda |
| 109 | a peça gira livre pelo caminho; o caminho se confere pela largura, e a posição final, pela forma inteira |
| CB13-2 | a serpente anda como um rastro; parada, fica enrolada num círculo de mesma área |
| A2 | caída, a altura é a menor das três medidas |
| P1 | o alcance se mede de borda a borda |

A 109 é o que torna isto viável: o caminho de hoje, do círculo, não muda. Só ganham comprimento a peça parada e a que barra as outras.

## Decisão

### 1. O corpo

1. **O `eixo`** é o comprimento menos a largura, em cm. Quem não é mais comprido que largo não tem eixo, e é o círculo de hoje.
2. **O `pos` é o meio do corpo.** O eixo vai metade para a frente e metade para trás, no rumo da peça.
3. **Parada, o corpo inteiro não invade** muro, porta nem peça que barra.
4. **Andando, o corpo é o pedaço do trecho reto em que o centro está,** até metade do eixo para cada lado. A largura já conferiu esse trecho, então o pedaço nunca atravessa muro, e não pede conta nova. Na curva, o corpo vai até a esquina.
5. **Apertada:** a peça que parou onde o corpo inteiro não cabe em rumo nenhum. Cada ponta encurta até o primeiro muro ou peça. O estado guarda quanto sobrou na frente e atrás.
   - O círculo do meio sempre cabe: a largura o conferiu. Por isso o jogo nunca trava.
   - O corte fica guardado, e não se refaz sozinho quando a vizinha sai. Se saísse de uma conta a cada vez, duas apertadas lado a lado dependeriam da ordem em que se olha.
   - Ele se refaz quando a peça anda, gira ou é posta de novo.
6. **A serpente parada** é um círculo de mesma área, que barra as outras. Ela anda com a metade da largura: são os dois raios que o enxame já tem. O maior caso, o Linnorm dos Lagos (0,8 × 36 m), fica com 6 m de diâmetro. Se o círculo não cabe onde ela parou, encolhe até caber, e ela fica apertada.

**Recusado:**
- *o corpo inteiro conferido em cada ponto do caminho:* contraria a 109 e prenderia o cavalo em qualquer corredor com esquina;
- *o rastro em curva agora:* guardaria o caminho andado no estado. Enquanto ele não vem, a serpente anda pelo item 4.

### 2. A ordem e o giro

1. **Ao dar a ordem,** a tela mostra o corpo no destino, no rumo da chegada. Se não cabe, tenta os outros rumos, do mais perto ao mais longe, e mostra o primeiro que serve. Quem dá a ordem pode girar o corpo ali.
2. **Sem rumo que sirva,** a tela recusa o destino com a frase. O Mestre pode pôr a peça onde quiser, e ela fica apertada.
3. **O rumo passa a andar junto.** Hoje só a ordem de virar muda a direção guardada. O fim do movimento de quem tem eixo grava o rumo novo. Quem não tem continua como hoje.
4. **Girar parada** não custa nada, como hoje. É recusado se o corpo fosse parar num muro ou em cima de outra peça (resposta 3).

### 3. O instantâneo

1. **Versão 9,** depois da 8 do ADR 0024. Uma lista no fim, `compridas`: a peça, o eixo, se é serpente e, na apertada, o que sobrou na frente e atrás.
2. **Vale a regra da 8.** Só se grava a 9 quando a lista não está vazia, e a leitura a recusa sem ninguém nela. A 9 traz todas as partes anteriores, também as vazias: a lista dos escaladores pode vir vazia dentro dela. Quem só tem escalador continua na 8.
3. **A peça não muda por dentro.** Os bytes dela são os de hoje, com o mesmo `raio`. No hash, a lista entra com a marca 9, só quando há alguém.
4. **Cada peça tem uma escrita só.** A leitura recusa o eixo zero, a peça repetida ou que não existe, a lista fora de ordem, o corte maior que a metade do eixo e o corte que não cortou nada.
5. **A escaladora comprida** está nas duas listas. A 8 diz onde ela se apoia, e a 9, o corpo.
6. **Os eventos.** A `colocada` ganha o campo opcional `comprida`. O fim do movimento de quem tem eixo entra, com o rumo e o corte, na lista à parte que o ADR 0024 cria no `tick`, com o mesmo limite medido: o `tick` cheio só tem 341 B de folga nos 256 KiB.
7. **O combate aberto antes não muda:** as peças dele seguem círculos. Para dar o comprimento a uma delas, o Mestre a tira e a põe de novo.
8. **Ponto sem volta:** a função anterior não lê o combate que já teve uma peça comprida. A chave `MESA_COMPRIDA`, desligada por padrão, decide quando ele começa, e uma consulta conta esses combates.

**Recusado:** *um campo na peça, como o raio do indivíduo do enxame.* Pouparia a versão nova, mas misturaria na mesma marca duas coisas que se leem em lugares diferentes, e a função anterior leria a peça errada em vez de recusar o combate.

### 4. A comprida que escala

Das 27 que escalam, 15 são mais compridas que largas, fora os enxames: da aranha-gigante (0,27 × 0,60 m) ao behir (1,95 × 9 m) e ao Linnorm do Gelo (1,11 × 24 m). **Ela cabe nas contas do ADR 0024, com uma mudança na tabela do corpo dele:**

| Apoio | De cima, ocupa | Na altura, ocupa |
|---|---|---|
| chão | a cápsula | do pé ao pé mais a altura do corpo |
| teto | a cápsula | do teto menos a altura do corpo ao teto |
| parede | uma faixa saindo do muro pelo comprimento da altura do corpo; ao longo dele, a sombra da cápsula | a sombra da cápsula na altura |

1. **Na parede, a cápsula vive no plano dela:** o centro é `(s, z)`, e o rumo é a direção que o ADR 0024 já guarda ali. Deitada ao longo do muro, ocupa a largura na altura; de pé, ocupa o comprimento na altura.
2. **Duas peças na mesma face** se conferem pela cápsula exata, nesse plano. É a mesma conta do chão, com `(s, z)` no lugar de `(x, y)`.
3. **Contra quem está noutro apoio,** vale a regra do 0024, de cima **e** na altura, com as duas sombras. Na diagonal as sombras são maiores que o corpo: ela barra um pouco a mais, e nunca a menos. O alcance e a visão usam o corpo exato, e não as sombras: ninguém acerta nem vê um canto vazio.
4. **Parada, fica num apoio só.** O corpo inteiro tem de caber entre o chão, o teto e as pontas da face. O behir não cabe de pé numa parede de 3 m: fica deitado ao longo dela, se ela tem 9 m, ou apertado. No teto, as pontas são a borda dele e os muros que chegam até o corpo.
5. **Trocando de apoio,** o item 4 da seção 1 já responde: o corpo é o pedaço do trecho daquele apoio. Na quina, ele encurta até ela, como numa esquina do chão. A peça não fica dobrada entre o chão e a parede.
6. **Se cai,** cai no `pos`, no rumo que tinha, e a busca do lugar livre usa a forma inteira. Se só cabe apertada, fica apertada. A altura da queda segue a resposta 1 do 0024: da parte mais baixa do corpo.
7. **A serpente** enrola no teto como no chão. Na parede ela não enrola: fica esticada, como as outras.

### 5. A perseguição que contorna

O plano da perseguição é do ADR 0025. Este só fecha o encontro dos dois:

1. **No meio da perseguição não há apertada.** Enquanto a ordem vive, a peça está andando, também na virada do Tick, e o corpo é o da seção 1, item 4. A apertada só nasce quando a ordem acaba ou se interrompe.
2. **No Tick seguinte ela sai como qualquer outra.** O caminho novo parte do círculo do meio e se confere pela largura. Esse círculo está livre de muro e de peça, então a apertada nunca fica presa pelo próprio corpo. Ao andar, o corte some.
3. **O contorno não olha o rumo nem o corte.** O mesmo tabuleiro dá o mesmo caminho, esteja ela esticada ou apertada. Sem isso, o caminho mudaria a cada Tick, e ela ficaria indo e voltando.
4. **Ela chega quando a borda do corpo alcança o alvo,** com o corpo como fica no rumo da chegada. Se ali não cabe inteira, para apertada e não procura outro lugar: alcançar o alvo vale mais que caber. Só anda de novo se o alvo sai do alcance.
5. **Barrada e sem contorno,** para apertada. No Tick seguinte, com a ordem viva, tenta de novo pela regra do 0025. Parar apertada não conta como ter andado nem recomeça conta nenhuma.

### 6. O combate

1. **Alcance e área:** de borda a borda, com o corpo de agora, cortado se está apertada. O motor já faz as duas contas com a cápsula.
2. **Ser vista e cobertura:** a silhueta é a da cápsula vista do olho, com as 7 colunas e as 7 alturas de hoje. Ver qualquer parte mostra a peça inteira (resposta 1).
3. **Os olhos** ficam na ponta da frente (resposta 2); na serpente enrolada, no centro.
4. **Frente, flanco e costas:** pelo ângulo a partir do centro, como hoje.
5. **Ataca de qualquer parte do corpo** (resposta 4).
6. **Usar porta:** de borda a borda. A porta não fecha com o corpo no vão, nem com uma ponta dele.
7. **Caída,** ocupa o mesmo lugar, com a altura da A2.

### 7. O segredo (ADR 0018)

| O que pode vazar | Como se fecha |
|---|---|
| a ponta encurtada mostra um muro ou uma peça que o grupo não viu | a vista leva o eixo inteiro e o rumo. Não leva o corte nem a marca "apertada", que são só do Mestre |
| "não cabe" no destino conta o que há no escuro | a tela do jogador confere só contra o que o grupo conhece. Onde o que ele não vê impede, a peça para apertada, sem recusa nem aviso |
| o alcance sai do corpo cortado, e a tela do jogador mostra o inteiro | a tela do jogador faz a conta dela com o que vê, como hoje com o resto; quem decide é o Mestre |
| o eixo e o raio dizem qual é a criatura | só vão na vista de quem é visto, como o raio de hoje |
| a porta secreta | encurta o corpo como o muro que ela parece |

**Prova:** dois mundos, com igualdade exata na vista do jogador: o muro não visto na ponta do corpo contra nenhum; a escondida ao lado da comprida contra nenhuma; a secreta contra o muro comum; e a escondida em dois rumos diferentes. Um resíduo para o trabalho.

### 8. Os dados

1. O comprimento sai da ficha quando a criatura é posta. O Mestre o vê e o muda, como faz com os passos.
2. **A serpente é uma marca na ficha:** `"serpente": true` em `corpo`. Hoje só o texto da `postura` o diz. São 16, fora o enxame de sanguessugas: cobra-de-ferro, couatl, grande wyrm vermelho, jararaca, jiboia, os três linnorms, marilith, as três nagas, neothelid, salamandra, serpente-venenosa e verme-púrpura. A lesma-gigante e a sanguessuga-gigante também rastejam, mas não enrolam: levam `false` (resposta 5).
3. Um teste acusa a ficha com "serpente", "serpentino", "verme" ou "rasteja" na postura e sem a marca. Quem não deve enrolar diz `false`.

### 9. O tempo

Protótipo só da conta, com 1.024 peças e cerca de um milhão de pares, o melhor de 7 rodadas. A máquina estava carregada: vale a razão entre as colunas, e não o número.

| Conta | círculo | cápsula |
|---|---|---|
| duas formas se invadem | 100 ns | 111 ns |
| andar contra uma peça parada | 371 ns | 354 ns |

Quase igual, porque o Tick já trata a peça parada como um muro com espessura.

**Não medido:** a comprida tem mais vizinhas, e o fim do Tick tenta vários rumos. A fatia 2 começa por medir o fechar do Tick com 1.024 compridas coladas. O teto de 600 ms não sobe, e acima de 500 ms o trabalho para.

### 10. As fatias

| | O que entra | Publicação |
|---|---|---|
| 1 | O eixo no estado, no instantâneo 9, no hash e nos eventos; alcance e área pela forma inteira. Nenhum gesto o usa | com a 3 |
| 2 | A medida; barrar, parar, girar e a apertada, no chão, na parede e no teto; o encontro com a perseguição | com a 3 |
| 3 | Ver e ser vista, a cobertura, a vista do jogador e a chave `MESA_COMPRIDA` desligada | **função** |
| 4 | As telas: o corpo, o rumo no destino, a prévia e o girar | **site** |
| 5 | A marca nas fichas, o comprimento e a serpente ao pôr a criatura | **site** |
| 6 | Ligar a chave, com a prova real | **chave** |

A página nova funciona com a função antiga: só manda o comprimento quando a função diz que o conhece.

**Fora daqui:** o rastro em curva, a montaria e o corpo que muda quando a criatura troca de forma.

## Provas

- Todos os combates das referências, sem peça comprida: os mesmos bytes e os mesmos hashes.
- Sorteio: nenhum corpo parado invade muro ou peça que barra; quem anda passa exatamente por onde o círculo passa; a apertada sempre sai no Tick seguinte, se o círculo tem saída.
- A perseguição num corredor com esquinas: o mesmo caminho com a peça esticada e apertada.
- Os dois mundos da seção 7.
- Desfazer e refazer, o da mesa e o de uma peça só, com a apertada no meio.
- O Tick cheio dentro dos 256 KiB e dos 600 ms.

## As respostas do autor (02/01/2027)

1. **Quem vê só a cauda vê a criatura inteira.** Ver a borda já mostra a peça, como hoje.
2. **Ela enxerga da ponta da frente.**
3. **Ela gira parada, sem custo.** É recusado se o corpo fosse parar num muro ou em cima de alguém.
4. **Ela ataca de qualquer parte do corpo,** de borda a borda.
5. **A lesma-gigante e a sanguessuga-gigante não se enrolam paradas.** As outras 16 se enrolam.
