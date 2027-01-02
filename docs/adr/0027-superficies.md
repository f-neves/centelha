# 0027 · As superfícies: fogo, óleo, gelo e água

Data: 02/01/2027. Estado: aceito em 02/01/2027, por construir. O autor respondeu com o recomendado; só o dano definitivo do fogo segue em aberto. Nada disto entra no código antes da peça comprida (ADR 0026).

## Contexto

O chão do tabuleiro tem altura e terreno difícil, e mais nada. O autor quer que o cenário participe da luta, e decidiu em 01/01/2027:

- **Fogo:** quem entra ou fica pega "Em chamas", 3 de dano a cada 6 Ticks até apagar. **O dano não é definitivo.** O fogo só passa sozinho para o óleo encostado.
- **Óleo e gelo:** terreno difícil, com teste para não cair só ao correr. O óleo pega fogo. A exceção é o gelo do sopro do dragão-branco-jovem (seção 4).
- **Água:** apaga o fogo e "Em chamas". Eletrificada, só quando uma Arte disser.
- **Duração:** o Mestre ou a Arte diz os Ticks; sem isso, fica até alguém tirar.

**O que o livro diz:**
- Gelo é terreno difícil: o passo, a corrida e os saltos caem pela metade (Combate, *Terreno difícil*). O óleo não é citado: entra pela decisão do autor.
- "Em chamas" não tem regra no livro. Está em `content/data/condicoes.json` como lembrete de mesa.
- O teste no óleo e no gelo está na seção 4.

## Decisão

### 1. O chão em quadros

1. **Quadros de 50 cm.** Cada um tem no máximo uma superfície, e a última posta vale. O Mestre pinta com o pincel ou com uma forma.
2. Guardam-se por faixas: linha, começo, fim, tipo e os Ticks que faltam. O limite é de 10.000 quadros por combate (2.500 m²), a confirmar na medida.
3. **Na primeira versão só o Mestre pinta, durante o combate.** A superfície desenhada no mapa pronto pede versão nova do mapa e fica para depois. O golpe ou a Arte que a cria sozinho também.
4. **A superfície se vê sempre que se vê o chão dela.** Não há óleo disfarçado: seria outra regra, como a da porta secreta.

**Recusado:** *polígonos, como as regiões do mapa.* Apagar um canto do fogo pediria recortar um no outro, e em inteiros isso não sai exato.

### 2. O que vence o quê

| Chega | Em cima de | Fica |
|---|---|---|
| água | fogo, óleo em chamas | água |
| fogo | óleo | óleo em chamas, que some quando o fogo acaba |
| fogo | água | água |
| fogo | gelo | fogo; quem quiser o gelo derretido pinta água |
| qualquer outra | qualquer outra | a que chegou |

No fechar do Tick, o óleo encostado num quadro em chamas pega fogo, até 1 m por Tick (resposta 3).

### 3. O fogo e o dano

1. **A marca:** a base encostou num quadro em chamas em qualquer ponto do caminho, ou estava nele no fechar do Tick. O motor põe a marca "Em chamas". A água a tira do mesmo jeito, e o Mestre a põe e tira quando quiser.
2. **A conta:** só começa quando é o fogo do chão que põe a marca; a posta à mão continua como hoje, sem conta nem aviso. A cada 6 Ticks com a marca, o Mestre recebe o aviso, com um botão que aplica o dano. O motor nunca tira Vida sozinho: as condições continuam sendo marcas (ADR 0021).
3. **O botão não recebe o foco sozinho.** O aviso aparece sem tirar o foco de onde está, e a tecla que o Mestre estava usando não aplica nada.
4. **O número vem só de `condicoes.json`,** no campo `porSeisTicks` de `em-chamas`. Nenhum código, tela, teste ou mensagem o repete. Ele **não é definitivo**: a tela do Mestre diz "provisório" ao lado, e um teste acusa o número escrito em outro lugar.
5. A chave só se liga depois de o autor confirmar o número e dizer se a Absorção desconta.

### 4. O teste no óleo e no gelo

**Não há no livro uma regra pronta para correr em gelo ou óleo no plano.** O que o sustenta:

- a secundária Equilíbrio é "manter-se de pé onde não se deveria", e cita o gelo (Habilidades Secundárias);
- a ação *Equilibrar-se*, para terreno instável, rola Destreza + Atletismo, secundária Equilíbrio (Corpo e Movimento), sem dar a Dificuldade deste caso;
- na descida íngreme, correr ou investir soma 5 à Dificuldade, e o chão com gelo soma 5. Quem falha fica Caído onde pisou, e o movimento acaba (Corpo e Movimento). É uma regra de rampa, usada aqui por semelhança.

**A regra** (respostas 1 e 2): Destreza + Atletismo, secundária Equilíbrio, **Dificuldade 10**, uma vez ao entrar na superfície, só correndo ou investindo. Quem falha fica Caído onde pisou, e o movimento acaba. O 10 é decisão do autor, e não número do livro: são os dois acréscimos da descida.

**Como corre:** o motor não rola. Quem conduz a peça rola: o jogador pela sua, o Mestre pelos NPCs.

1. **A superfície que o grupo conhece no caminho:** a tela pede o teste junto com a ordem, e o resultado vai nela. Sem o resultado, a ordem é recusada.
2. **A que o grupo não conhece:** a ordem é aceita como qualquer outra. A peça para ao entrar, e o teste se pede ali. Passou: segue no Tick seguinte, sem novo teste nessa superfície. Falhou: cai pelo gesto do ADR 0020.
3. Os quadros encostados do mesmo tipo são uma superfície só, para contar "uma vez ao entrar".

**O gelo do sopro do dragão-branco-jovem** (resposta 5) pede o teste também a quem só anda, e só no Tick seguinte ao sopro. Depois, é gelo como os outros. Na primeira versão quem pinta é o Mestre, e ele marca ali que o gelo é do sopro. Essa marca fica guardada com os quadros até o fim daquele Tick.

### 5. Quem conta e quem não conta

| | Conta? |
|---|---|
| a peça no chão, de pé ou caída, e o enxame | sim |
| a peça na parede ou no teto sobre a superfície (ADR 0024) | **não**, nem o fogo. Conta quando desce ou cai nela |
| quem voa, quando o voo existir | não |
| a peça comprida (ADR 0026) | o corpo inteiro, para o fogo e para a água; a base do meio, para o passo e o teste |
| **o objeto, de madeira ou não, em cima do fogo** | **não**: não queima, não perde Vida e não passa o fogo. Se o Mestre quer queimá-lo, ajusta a Vida dele |
| a superfície debaixo do objeto | continua ali, e o fogo passa pelo óleo embaixo dele |

O fogo não ilumina, não faz fumaça e não tapa a visão. Escuro e luz vêm depois do editor de mapas.

**O que vem da ficha:**

1. **Imune ao fogo não pega "Em chamas".** Vale a ficha de hoje, em `elementos.imunidades`, com o tipo `fogo`: são 29 criaturas. Não há marca nova. A resistência não conta aqui.
2. **Quem ignora terreno difícil** leva uma marca nova na ficha, que diz em qual: `todo`, `pantano` ou `gelo`. Hoje só o texto das habilidades o diz, e em sete criaturas nem ele:

| Criatura | Marca | O que a ficha diz |
|---|---|---|
| marilith | `todo` | desliza sem perder deslocamento em terreno difícil |
| boggard | `pantano` | a lama, a água rasa e a vegetação do pântano não o atrasam |
| dragão-branco-jovem | `gelo` | anda, corre e luta no gelo e na neve sem penalidade e sem cair |
| lobo-do-inverno, yeti, linnorm-do-gelo, golem-de-gelo, gigante-do-gelo, diabo-de-gelo e urso-polar | `gelo` | nada: é decisão do autor (resposta 4) |

   - `gelo` tira o passo pela metade e também o teste. `todo` e `pantano` tiram só o passo: a ficha não fala em cair.
   - `pantano` só age quando o terreno difícil disser de que tipo é, o que o mapa ainda não faz. Até lá, o Mestre julga.
   - A boca-tagarela não leva a marca: só ignora a lama que ela mesma faz. O buscador, que anda sobre a água, e a pixie, que voa, também não: são outros casos.
   - Um teste acusa a ficha que fala em ignorar terreno difícil e não tem a marca, nem está nessas exceções.

### 6. O segredo (ADR 0018)

1. **A vista leva só os quadros que o grupo vê,** e os lembrados como estavam da última vez. Não diz quantos há, nem os Ticks que faltam.
2. **A recusa da ordem sem teste olha só o que o grupo conhece.** A superfície desconhecida nunca recusa nada.
3. **A peça do jogador que para num óleo ou gelo desconhecido:**

| Quem | Recebe |
|---|---|
| quem conduz a peça | a peça parada no ponto de entrada, os quadros que o grupo passa a ver dali, e o pedido do teste, com o tipo da superfície |
| os outros do grupo | a mesma peça parada e os mesmos quadros, pela vista comum do grupo. O pedido do teste não vai a eles |
| o Mestre | tudo, e o aviso com o nome da peça |

   - O quadro em que a peça parou sempre conta como visto: ela o está pisando.
   - O resto da poça que o grupo não vê não vai, nem o tamanho dela.
   - A queda, se vier, aparece como qualquer peça caída.
4. **A peça do Mestre que para:** o pedido vai só a ele. Quem a vê recebe a peça parada e os quadros que já veria. Quem não a vê não recebe nada.
5. **O fogo que avança fora da vista** não gera evento nem aviso ao jogador.
6. **Aceito:** ao pisar, o jogador sente o chão pesado ou para, e assim descobre a superfície. É o que acontece hoje com o terreno difícil e os escombros que ele não viu.

**Prova de dois mundos,** por sorteio e com igualdade exata na vista e na resposta à ordem. Em cada par, só muda o que o grupo não vê:
- óleo, gelo, fogo ou água fora do caminho e da vista, contra nada;
- a peça que para no óleo desconhecido: a poça que acaba logo depois do que ela vê, contra a que segue por 10 m;
- o instante antes de a peça entrar: com o óleo desconhecido adiante, contra sem ele;
- a peça escondida que para, cai ou pega fogo, contra a que não;
- o fogo que avança fora da vista, contra o parado.

Um resíduo para o trabalho.

### 7. O estado

1. **Instantâneo, versão 10,** depois da 9 do ADR 0026 e pela mesma regra: uma lista no fim, `superficies`, e as contas do item 2. Só se grava com algo em uma delas, e a leitura a recusa com todas vazias. Traz todas as partes anteriores, também as vazias. Sem nada disso, os bytes e o hash são os de hoje.
2. As contas são os 6 Ticks de cada peça que o fogo do chão pôs em chamas, e quem já passou no teste de qual superfície. Se a última superfície some com alguém ainda em chamas, a versão segue a 10 até a marca sair.
3. **Os eventos:** `superficie`, com os quadros que mudaram. O que o Tick muda sozinho vai no `tick`, numa lista com limite medido: o cheio só tem 341 B de folga nos 256 KiB.
4. **Uma escrita só:** a leitura recusa faixas sobrepostas, fora de ordem, vazias ou que se juntariam.
5. **A chave `MESA_SUPERFICIES`,** desligada por padrão. **Ponto sem volta:** a função anterior não lê o combate que já teve uma superfície. Uma consulta conta esses combates.

### 8. O tempo

**Nada medido ainda.** O risco é o Tick com muitas faixas de terreno difícil. A fatia 1 começa por medir 1.024 peças sobre 10.000 quadros alternados, o pior desenho. O teto de 600 ms não sobe, e acima de 500 ms o trabalho para. A saída, se estourar, é um limite menor de quadros.

### 9. As fatias

| | O que entra | Publicação |
|---|---|---|
| 1 | A medida; os quadros no estado, no instantâneo 10, no hash e nos eventos. Nenhum gesto os usa | com a 3 |
| 2 | O passo, o teste, "Em chamas", o fogo no óleo, a água e a duração | com a 3 |
| 3 | A vista do jogador, os dois mundos e a chave desligada | **função** |
| 4 | As telas: pintar, o desenho de cada superfície, o pedido do teste e o aviso do dano | **site** |
| 5 | Ligar a chave, com o dano confirmado e a prova real | **chave** |

A página nova funciona com a função antiga: só oferece pintar quando a função diz que aceita.

## Provas

- Todos os combates das referências, sem superfície: os mesmos bytes e os mesmos hashes.
- Sorteio: a ordem em que se olham os quadros não muda o resultado; o fogo nunca passa para quadro sem óleo; nenhum quadro tem duas superfícies.
- Os dois mundos da seção 6.
- Desfazer e refazer, o da mesa e o de uma peça só, com o fogo avançando e a conta dos 6 Ticks no meio.
- Na tela: com o aviso do dano aberto, Enter e Espaço não o aplicam sem o Mestre ir até o botão.
- O Tick cheio dentro dos 256 KiB e dos 600 ms.

## As respostas do autor (02/01/2027)

1. **O teste ao correr no óleo ou no gelo:** Destreza + Atletismo (Equilíbrio), Dificuldade 10, uma vez ao entrar. Quem falha fica Caído onde pisou.
2. **Investir conta como correr** nesse teste, como na descida íngreme.
3. **O fogo anda 1 m por Tick** pelo óleo.
4. **Também andam no gelo sem penalidade e sem cair:** lobo-do-inverno, yeti, linnorm-do-gelo, golem-de-gelo, gigante-do-gelo, diabo-de-gelo e urso-polar.
5. **O gelo do sopro do dragão-branco-jovem derruba também quem só anda.** É exceção dele, só no Tick seguinte ao sopro.

## Em aberto

**O dano definitivo do fogo, e se a Absorção desconta.** Só trava a fatia 5. Até lá, 3 direto, marcado como provisório.
