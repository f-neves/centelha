---
ordem: 15
numeral: "IX"
titulo: "Combate Físico"
resumo: "Como uma luta funciona: a linha do tempo, o ataque, o dano, a defesa, o movimento, a vantagem tática e as Técnicas."
---

O combate não corre em turnos rígidos: corre numa **linha do tempo de Ticks** (cada um ≈ **1 segundo**). Cada ação custa um tempo (a sua **Velocidade**) e, depois de agir, você só volta a jogar quando esses Ticks passarem. Escolher *quando* agir vale tanto quanto *como*.

## Como uma luta acontece

Antes dos detalhes, o esqueleto de uma briga, do começo ao fim:

1. **Role a Iniciativa** (1d6 + Raciocínio + Prontidão): ela diz **em que Tick cada um entra** na linha de Ticks.
2. **Na sua vez, escolha uma ação.** Cada ação custa um tempo (a **Velocidade**); após agir, você só volta quando esses Ticks passarem.
3. **Para acertar, role seu pool de ataque** e compare com a **Defesa** do alvo: um número fixo. Se o total **superar** a Defesa, você acerta (empate erra).
4. **Quanto melhor o acerto, mais forte o golpe.** A cada **6 pontos acima da Defesa**, você ganha uma **Margem**, que acrescenta **+1d6** ao dano.
5. **O dano, menos a Absorção** (a absorção do alvo), vira ferimento.
6. **Quem chega a 0 de Vida cai e desmaia.** Se houver dano não letal (o de Impacto), fica Desacordado, sem risco de morrer. Se tudo for letal, fica Incapacitado. Ferimentos, morte e sangramento são assunto do capítulo [Vida, Ferimentos & Cura](/regras/vida-ferimentos-cura) (Cap. IV).

<div class="callout exemplo"><span class="lbl">Exemplo</span>Sora ataca um bandido de <strong>Defesa 20</strong>. Seu pool de ataque dá <strong>5d6+9</strong> (Destreza 6 + Armas 5, mais o acerto da espada e a Centelha); ela rola 17 nos dados e soma <strong>26</strong>. 26 supera 20 → acerta, com diferença de 6, exatamente <strong>uma Margem</strong>, então o dano ganha <strong>+1d6</strong>. Ela rola o dano da espada (1d6) + a Margem (1d6) + a Força + a Centelha, desconta a Absorção do bandido, e o que sobra abre ferimento.</div>

O **Quase-Acerto** (errar por pouco com um ataque que pode causar dano ainda raspa) é **regra opcional**: o Mestre decide se a mesa a usa, e o que o livro diz sobre raspão vale quando ela usa.

No osso, é só isso. O resto do capítulo são as camadas que dão profundidade tática: **quando** agir, **como** se mover, **usar a posição** e **desencadear Técnicas**.

## A linha do tempo: Ticks, Velocidade e Iniciativa

No início, cada um rola a **Iniciativa = 1d6 + Raciocínio + Prontidão** (de 2 a 18 em quem tem ficha e não tem ponto sobrenatural). A Iniciativa não leva Centelha, Especialidade nem penalidade ([Cap. V](/regras/centelha)). Você rola a Iniciativa **uma vez só**. Ela só diz **em que Tick cada um entra na luta**. Depois da entrada, vale o relógio de cada um.

<p class="formula">Quem tirar o maior entra sozinho no <strong>Tick 1</strong> · os demais entram <strong>um Tick depois por degrau de 6 pontos</strong> de atraso, arredondando para cima</p>

Cada degrau custa também **1d6 na ação**: é o **contrapé**, de quem chegou atrasado à briga e ainda está reencontrando o eixo. (Empate na maior iniciativa: entram juntos no Tick 1, e age primeiro quem tiver o maior Raciocínio; persistindo, decidam no 1d6.)

| Atrás da maior | Entra no | Contrapé |
|---|:---:|:---:|
| — (é a maior) | Tick 1 | — |
| 1 a 6 | Tick 2 | −1d6 |
| 7 a 12 | Tick 3 | −2d6 |
| 13 a 18 | Tick 4 | −3d6 |

<div class="callout exemplo"><span class="lbl">Exemplo</span>Cinco combatentes rolam <strong>13, 12, 10, 9 e 5</strong>. O 13 entra sozinho no <strong>Tick 1</strong>. O 12, o 10 e o 9 estão de 1 a 4 atrás, um degrau: entram no <strong>Tick 2</strong>, com <strong>−1d6</strong>. O 5 está 8 atrás, dois degraus: entra no <strong>Tick 3</strong>, com <strong>−2d6</strong>.</div>

### O contrapé desce sozinho

O contrapé **cai 1d6 a cada Tick que passa**. A queda vem do relógio e independe da sua ação. Quem entrou no Tick 3 com −2d6 escolhe entre **bater no Tick 3 por −2d6**, **no Tick 4 por −1d6** ou **no Tick 5 inteiro**.

Vale o contrapé do Tick em que a ação é declarada, nos dois sistemas: no P/G/R, o Preparo que vem depois não o desconta.

Essa é a decisão que a iniciativa cria, e ela é real: num sistema em que a jogada é *total supera a Defesa*, **um dado a menos corta a chance de acertar quase pela metade**. Esperar custa tempo, e tempo, aqui, é a moeda de tudo. A vantagem de quem rolou bem não é "o outro erra": é **o outro chega depois**.

<p class="muted">E é por isso que o contrapé não se apaga fazendo qualquer coisa. Se bastasse gastar um Tick com uma bobagem para limpá-lo, a jogada certa seria sempre essa, e uma penalidade que vale metade da luta não pode custar um instante.</p>

Cada ação tem uma **Velocidade**, quantos Ticks ela custa antes de você poder agir de novo:

| Ticks | Tipo de ação | Exemplos |
|:---:|---|---|
| 2 | Porta | abrir uma porta, ou fechá-la sem barulho (fechá-la depressa custa 1 Tick, com barulho); trancar ou destrancar com a chave já na fechadura, ou com o ferrolho |
| 3 | Muito rápida | correr, saltar, sacar arma, levantar-se |
| 4 | Utilitária | pegar item, interagir com o cenário (também é a Velocidade da Shuriken, da Mini-faca e da Kunai, armas de ataque) |
| 5 | Ataque leve | adaga, espada curta, bastão, adaga de arremesso, plumbata |
| 6 | Ataque médio | espada longa, machado de uma mão, lança, arco curto, azagaia |
| 7 | Ataque pesado | martelo de guerra, montante, alabarda, arco longo e composto |
| 9 a 15 | Ação demorada | recarregar uma besta; arrombar uma fechadura sem a chave (10 por teste) |
| 5 a 7 (esticada: 10 em diante) | Arte | conjurar uma Arte: 5 a 7 Ticks, pela escada de As Artes; esticar a conjuração a leva a duas, três ou quatro vezes essa Velocidade (10, 15 e 20 na Velocidade 5) |

<p class="muted">Armas leves, em geral, agem mais vezes e defendem melhor: acertam mais (a maioria com Acerto +2), guardam melhor (a maioria com +1 no Bloqueio), expõem menos (1 Tick de Preparo) e perdem contra armadura de propósito; as pesadas batem como um trovão, mas deixam você exposto entre os golpes. A arma define o seu estilo. A tabela é uma <strong>lista de exemplos</strong>, não um contrato: o "Tipo de ação" é só orientação de leitura, e a Velocidade real de cada arma está no catálogo de <a href="/centelha-rpg/regras/armas-e-armaduras">Armas &amp; Armaduras</a>.</p>

<p class="muted"><strong>A tabela não termina no 7.</strong> Ela desenha a faixa em que quase tudo cai, e não um teto: a Velocidade é só quantos Ticks a ação custa, e nada impede uma de custar mais. As <strong>bestas</strong> são o caso concreto (9, 12 e 15, pela recarga), e as Artes esticadas passam de 7 pela escada do capítulo das Artes. Acima de 7 a diferença não é de regra, é de exposição: quem se compromete por doze Ticks fica doze Ticks com a escada de Defesa aberta em cima.</p>

## Preparo, Golpe e Recuperação

Por baixo da Velocidade, toda ação de ataque se divide em fases, e o capítulo usa os três nomes aqui e mais adiante (na Investida, na Recarga e em "Golpes no mesmo instante"): **Preparo** (o tempo até o golpe estar pronto), **Golpe** (o instante em que ele sai, sempre **1 Tick**) e **Recuperação** (o que sobra da Velocidade depois do golpe).

<p class="formula">Preparo + Golpe + Recuperação = Velocidade</p>

Toda arma tem **ao menos 1 Tick de Preparo**, e a conta é **Preparo = Velocidade − 1 − Recuperação**, com o Golpe sempre em 1 Tick. O Preparo e a Recuperação dependem da **classe da arma**, na tabela abaixo.

<p class="muted">"O <strong>Tick do Golpe</strong>" e "um <strong>Tick de Golpe</strong>" são o mesmo Tick, o da fase de Golpe: o capítulo diz "o Tick do Golpe" quando fala daquele golpe e "um Tick de Golpe" quando conta os Ticks dessa fase (a Rajada e a dupla têm mais de um). O mesmo vale para a Recuperação.</p>

| Classe | Velocidade | Preparo | Golpe | Recuperação |
|---|:---:|:---:|:---:|:---:|
| Leve | 5 | 1 | 1 | 3 |
| Média | 6 | 2 | 1 | 3 |
| Haste média | 6 | 2 | 1 | 3 |
| Haste de Guerra | 7 | 3 | 1 | 3 |
| Pesada | 7 | 3 | 1 | 3 |
| Aríete | 9 | 5 | 1 | 3 |
| Punhos | 5 | 1 | 1 | 3 |
| Arremesso leve | 4 | 2 | 1 | 1 |
| Arremesso médio | 5 | 3 | 1 | 1 |
| Arremesso pesado | 6 | 3 | 1 | 2 |
| Funda | 6 | 4 | 1 | 1 |
| Arco Curto | 6 | 4 | 1 | 1 |
| Arco Longo e Composto | 7 | 4 | 1 | 2 |
| Besta Pequena | 9 | 7 | 1 | 1 |
| Besta Média | 12 | 9 | 1 | 2 |
| Besta Grande | 15 | 12 | 1 | 2 |
| Azagaia com atlatl | 8 | 5 | 1 | 2 |
| Arte, maior grau 0 a 3 | 5 | 3 | 1 | 1 |
| Arte, maior grau 4 | 6 | 4 | 1 | 1 |
| Arte, maior grau 5 ou 6 | 7 | 5 | 1 | 1 |

A **Haste** se divide em duas: a **média** (Lança, Bordão, Cajado, Tridente, Arpão) e a **de Guerra** (Foice Grande, Lança Longa, Alabarda, Glaive, Guisarme, Nagamaki, Poleaxe), maior e mais lenta. No corpo a corpo o Golpe cai no Tick logo depois do Preparo, e sobram três Ticks de Recuperação. Nas armas de **tiro** (os arcos, as bestas, a Funda e o Arremesso) o Golpe cai no Tick **imediatamente antes da Recuperação**, que **toda arma de tiro tem**: quase toda a Velocidade é Preparo, e é por isso que a Besta Grande (Velocidade 15) passa **doze Ticks** armando, com a guarda aberta, um Tick de Golpe e dois de Recuperação. Na versão simplificada (ver *Dois sistemas de tempo*), o tiro já foi rolado na declaração, e esses Ticks marcam quanto tempo a guarda fica aberta. Até o Arremesso leve tem um Tick de Recuperação depois do Golpe, o de voltar à postura.

**A mesma arma, na mão ou arremessada.** A Velocidade não muda, mas a linha da tabela, sim. A **Adaga** arremessada usa a do Arremesso médio (3/1/1). A **Lança**, o **Tridente** e o **Arpão** arremessados usam a do Arremesso pesado (3/1/2). A **Azagaia** é arma de arremesso, e na mão, sem arremessar, usa a da Lança (2/1/3). Arremessada, qualquer uma delas segue a regra geral do arremesso: sem Rajada e sem Investida (ver *Rajada* e *Investida*, mais adiante).

A **Arte** tem a mesma forma, com 1 Tick de Recuperação, e a Velocidade vem do maior grau investido na conjuração (5, 6 ou 7); ao esticar, a Velocidade que se multiplica é a do conjuro antes de esticar, pelo maior grau investido até o nível de Arte de quem conjura. Ela sai no **Tick do Golpe, o penúltimo da Velocidade** (a Velocidade menos um), e não no último: na Velocidade 5 o Preparo ocupa os Ticks 1 a 3, o Golpe é o Tick 4 e a Recuperação é o 5; na Velocidade 7, o Golpe é o Tick 6. Quem vê a Arte se juntar tem o Preparo mais o Golpe de aviso, de **4 a 6 Ticks**. A Recuperação da Arte cobra −2, como a de qualquer ataque. Esticar a conjuração, que se decide a cada Tick de Golpe, está em *Passar do seu limite*, em As Artes.

Cada fase custa Defesa, pela mesma moeda: estar comprometido com um gesto abre a guarda.

<p class="formula">Preparo: Defesa −2 · Golpe (o Tick em que ele sai): Defesa −4</p>

É a régua que aparece mais adiante em *Correndo* (o mesmo −4 do Tick do Golpe), na Investida e na Recarga (o −2 do Preparo) e em *Golpes no mesmo instante* (o −4 no Tick do golpe). Empunhar duas armas e golpear só com uma alivia esse −4 para **−2** no Tick do Golpe: a outra mão continua guardando. Quem tem a Técnica **Ambidestria** tem o mesmo alívio golpeando com as duas.

**Abrir ou fechar uma porta** expõe do mesmo jeito. São 2 Ticks, sem Recuperação: o primeiro é o Preparo, com **−2** na Defesa, e o segundo é o da Ação, com o mesmo **−4** do Golpe, e é nele que a porta se abre ou se fecha. Fechar depressa gasta só o Tick da Ação, com o **−4**, e faz barulho.

**Trancar ou destrancar** com a chave já na fechadura, ou correr o ferrolho, custa os mesmos 2 Ticks, com a mesma Defesa. **Sem a chave**, cada teste de Arrombar fechadura ([Sentidos, Furtividade & Engano](/regras/acoes-sentidos-e-engano)) leva 10 Ticks, todos de Preparo, e a Defesa fica em **−4** em todos eles, em vez do −2. Quem arromba pode parar quando quiser e fica livre no Tick de agora: perde só a tentativa em curso, e o progresso das outras fica. O dano no meio segue *O golpe no Preparo*, mais adiante.

### Mirar: mais Preparo, mais Acerto

Quem quer acertar melhor pode gastar mais tempo no golpe: **Mirar é aumentar o Preparo do ataque.** Cada Tick de Preparo a mais dá **+2 de Acerto**: 1 Tick, +2; 2 Ticks, +4; 3 Ticks, +6, que é o teto. A Velocidade sobe os mesmos Ticks, pela conta de cima. Numa Rajada, Mirar vale só para o primeiro golpe, o único que tem Preparo. O Preparo mais longo pode ser visto e interrompido como qualquer outro. O Mirar vale também para a **Arte mirada** (a que rola Percepção + Acerto Arcano, em [Regras das Artes](/artes/regras)), e na mesma conjuração não se mira e se estica: o tempo a mais paga o Acerto ou o desconto de Mana, não os dois.

<div class="callout exemplo"><span class="lbl">Exemplo</span>Uma espada de classe Média tem Preparo 2 e Velocidade 6. Quem mira por 2 Ticks leva o Preparo a 4, a Velocidade a 8 e o Acerto a <strong>+4</strong>; mirando os 3 Ticks, Preparo 5, Velocidade 9 e <strong>+6</strong>.</div>

### Distância e tempo de voo

Cada arma de tiro tem uma **Efetiva** (a coluna Efetiva em [Armas & Armaduras](/regras/armas-e-armaduras)): a distância até a qual a distância não atrapalha a mira. **Além dela, cada meia Efetiva custa −3 no acerto, sem teto**: com a Efetiva E e o alvo a uma distância d, são n = ⌈(d − E) ÷ (E ÷ 2)⌉ passos, e a penalidade é −3 × n. Ela entra na jogada de acerto, e não na Defesa do alvo. O projétil também leva tempo, e o tempo é o mesmo n:

- **Até a Efetiva**, o projétil chega no **mesmo Tick do Golpe**.
- **Cada incremento além dela soma 1 Tick** entre o Golpe e a chegada: −3 no acerto e +1 Tick de voo, por incremento.
- O ataque é **rolado no Golpe** e vale contra a **Defesa do alvo no Tick da chegada**: o alvo se defende no Tick em que o projétil chega.
- A **distância e o n ficam fixos no disparo.** Se o alvo sair da linha antes da chegada, o **Mestre decide** se escapou; o mesmo vale para um aliado, uma cobertura ou um terreno que entre na linha durante o voo.
- Para a **Guarda sob pressão**, o Tick que conta é o da chegada, e não o do Golpe. É na chegada que o ataque conta como **recebido**.
- O **bumerangue de retorno** volta no mesmo número de Ticks que levou para ir. Até a Efetiva, a ida leva 0 Ticks e a volta também, porque a arma está na mão ao fim do Golpe.

<div class="callout exemplo"><span class="lbl">Exemplo</span>A <strong>Adaga de Arremesso</strong> (Efetiva 10 m) contra um alvo a <strong>25 m</strong>: n = 3, <strong>−9</strong> no acerto, e o projétil chega <strong>3 Ticks depois do Golpe</strong>. O <strong>Arco Longo</strong> (Efetiva 50 m) contra um alvo a <strong>150 m</strong>: n = 4, <strong>−12</strong>, chega 4 Ticks depois. Na Máxima do arco (Arco Longo com Força 3: 250 m): n = 8, <strong>−24</strong>, 8 Ticks de voo.</div>

**A versão simplificada não tem tempo de voo**: o tiro continua rolado na declaração, e o projétil chega no mesmo instante.

**Projéteis do corpo.** Quem cospe, lança espinhos ou dispara um jato contra um alvo rola **o maior entre Vigor, Destreza e Percepção + Atirador**. A anatomia faz as vezes de arma; o treino é o do tiro. Se o jato cobre uma área, não há jogada de ataque: quem está na área se defende, como em toda área.

## Dois sistemas de tempo: o P/G/R e a versão simplificada

Existe mais de um jeito de jogar esta mesma régua, e o que muda é o **quanto** se separam Preparo, Golpe e Recuperação em Ticks distintos. O sistema padrão é o P/G/R. A versão simplificada, por Velocidade, é um **segundo sistema**, e o Mestre pode escolher usá-lo na mesa.

- **Três fases (P/G/R)**, a regra básica deste capítulo: a mesma Velocidade se abre em Ticks separados de verdade, e a jogada é rolada **no Golpe**, e não ao declarar. Todo gesto de ataque **telegrafa** (tem sempre ao menos 1 Tick de Preparo: dá para ver e interromper, não só o de quem conjura), e a Recuperação cobra **−2 de Defesa por golpe ainda pendurado**, a mesma Guarda sob pressão que a versão simplificada usa, além do Preparo e do Golpe. No Preparo ainda dá para desistir; na Recuperação já não dá, só dá para pagar. A variante **Simultâneo (Tick a Tick)** é a mesma física do P/G/R rodando um Tick por vez no tabuleiro digital, com o deslocamento acontecendo passo a passo; o tabuleiro só representa o combate e ajuda o Mestre a contar os Ticks, e o jogo não depende dele. Em cada Tick, quem está livre declara numa ordem fixa, sempre da menor chave para a maior: nos Ticks de entrada, declara primeiro quem tirou a menor iniciativa; depois da entrada, quem tem menor Raciocínio + Prontidão (desempate: Raciocínio, depois Destreza, depois a iniciativa), e cada peça usa a regra da entrada só na sua primeira declaração. A resolução é na ordem inversa da declaração e só decide o que se narra primeiro. Num Tick em que há peças entrando e peças que já estão na luta, quem ainda está entrando declara antes, como bloco, e cada grupo segue a sua ordem. E quando uma ação só faz sentido depois de outra (interpor-se antes de o golpe chegar, por exemplo), a dependência vence a ordem, e é o Mestre quem decide o encaixe.
- **Versão simplificada** (o antigo Normal), que conta cada ação só pela Velocidade: a ação resolve inteira no Tick da declaração, com a Defesa em −2 durante o Preparo e −4 no Tick do golpe, exatamente como descrito acima, e **−2 até a próxima ação** pelo ataque que acabou de fazer (a Guarda sob pressão). **Rola-se ao declarar**, em todo golpe de arma: o acerto e o dano valem no Tick da declaração, e o Preparo e o Golpe que vêm depois só marcam a Defesa em −2 e em −4. A Velocidade é a soma do Preparo, do Golpe e da Recuperação, e a Defesa fica aberta em todos os Ticks da ação, num custo total de **2 × Velocidade + 2** (em pontos de Defesa somados nos Ticks da ação), seja qual for a divisão entre Preparo e Recuperação. A **Arte** é a exceção: só o tamanho de cada parâmetro se declara no primeiro Tick, e a Arte rola e produz o efeito no Tick do Golpe, o penúltimo da Velocidade (ver O tempo da Arte, em As Artes). Não há um Tick isolado de Recuperação: a Velocidade inteira empurra a próxima ação. Esta versão também não tem tempo de voo: o tiro rola na declaração, e o projétil chega no mesmo instante.

<p class="muted">Na mesa presencial, todos que agem no mesmo Tick rolam juntos; a ordem de resolução serve só para anotar.</p>

### Três fases: o que se faz no Preparo e na Recuperação

Na Recuperação já não dá para desistir, mas dá para **pagar**: quem já agiu pode fazer **uma ação fora de hora**, que cobra a Velocidade da ação nova e a empurra para o próprio futuro (a **dívida**). A guarda não se refaz, e cabe **uma por ação sua**. Os preços seguem o catálogo: sair da área, 1 Tick por metro; levantar-se do chão, 3 (a Velocidade do livro); avançar para fechar distância, 1 por metro; interpor-se, a distância em metros, no mínimo 2; agarrar o braço de quem conjura, a Velocidade do agarrão; atacar, a Velocidade inteira da arma. Quatro travas seguram o resto: quem está em Preparo não reage; ninguém reage antes da própria primeira ação na luta; só se reage ao gatilho da janela (interromper ou finalizar), não para adiantar dano; e é uma por ação.

Na Recuperação também cabem uma Técnica **Reflexiva** (0 Ticks, paga em Energia; uma Reflexiva e uma ação fora de hora no mesmo gatilho cabem as duas, uma de cada, porque são moedas diferentes), andar a 1 Tick por metro e os testes de ação (pulo, acrobacia, ajudar), a **−1d6**. O **ataque** fora de hora é a exceção: rola sem penalidade. O −1d6 não soma à escada do desvio de área, e sair da área vale também no Tick do Golpe. Falar, largar um item e olhar em volta ficam com o Mestre. A dívida acaba com a cena: luta nova, iniciativa nova.

**O espelho.** O ataque fora de hora que acerta alguém no Preparo atrasa a ação dele em tantos Ticks quantos o atacante pagou (o espelho). Se o golpe ainda causar dano, o alvo faz o teste do golpe no Preparo. O limiar e o teste estão mais abaixo, em "O golpe no Preparo". Se falhar, o alvo perde a ação e o atraso deixa de importar. Se passar, segue com a ação atrasada. O espelho vale quando o golpe **acerta**, e não só quando fere: pagar para interromper continua valendo alguma coisa mesmo quando o golpe bate na armadura ou é uma Manobra.

**Duas áreas na mesma janela.** Cada área que pega o personagem pode ser desviada, pagando os Ticks de novo, e os Ticks se somam à dívida. O desvio de área **não conta na trava de uma por ação; os Ticks se somam**: quem desviou de uma área ainda pode desviar da segunda e ainda pode fazer a sua ação fora de hora. A exceção vale também para quem ainda não entrou na luta.

**Desistir no Preparo.** No Preparo ainda dá para desistir: quem desiste fica livre no Tick de agora e perde os Ticks de Preparo que já gastou e o que já pagou (o Mana de uma Arte, por exemplo); o que só seria pago mais tarde, no Golpe ou na Recuperação, não se perde. Desiste-se só para mover (1 Tick por metro), para desviar de uma área (o desvio de emergência, com a jogada de Destreza + Esquiva) ou para se interpor, nunca para atacar. No Golpe não se desiste: o braço já está caindo.

**Interpor-se.** Interpor-se é entrar na frente de um golpe que ia num aliado e levá-lo no lugar dele, em seis pontos. **1.** O acerto e o dano já resolvidos contra o aliado passam inteiros para quem se interpôs, e a Absorção que vale é a dele; não se rola o acerto de novo. **2.** Não há teste: pagando os Ticks e estando ao alcance, a interposição acontece. **3.** No corpo a corpo, quem se interpõe precisa estar ao alcance da arma do agressor (com arma comprida, isso pode ser bem mais longe que o braço); à distância, precisa terminar dentro do alcance da arma, na linha entre o atirador e o aliado (na mesa presencial o Mestre julga a linha). **4.** O escudo de quem se interpõe não entra, porque o acerto não é rolado de novo. **5.** Vale um golpe só, o que disparou a interposição. **6.** Há duas portas, com dois preços: no Preparo, interpor-se é uma das saídas de desistir, a 1 Tick por metro, perdendo o próprio Preparo; na Recuperação, é uma ação fora de hora, que custa a distância em metros, no mínimo 2 Ticks, paga em dívida e uma por ação. **Quem está livre**, nem no Preparo nem na Recuperação, também se interpõe, sem teste: paga em Ticks a distância até o aliado (1 por metro, no mínimo 2) e, pago, fica livre; se os Ticks que sobram antes de o golpe cair não bastam, o Interpor não acontece e o golpe cai no alvo original. O Interpor não vale contra área (não há golpe a interceptar), e o golpe que já saiu com tempo de voo cai na decisão do Mestre. O **aliado à frente** da Vantagem tática é outra coisa: ele só tapa o alvo (+2 na Defesa), e ninguém leva o golpe.

*Exemplo.* Um inimigo vai golpear Sora, que conjura, e Bram, no Preparo da besta a 2 m do inimigo, desiste do Preparo e anda os 2 m (2 Ticks) até ficar ao alcance dele: o golpe que ia em Sora cai em Bram, com a Absorção de Bram, e o escudo dele não entra.

**O golpe no Preparo.** Ao sofrer dano no Preparo de qualquer ação (golpe, tiro, movimento, Arte), ou enquanto sustenta uma Arte, o personagem compara o dano sofrido (o que passou da Absorção) com o seu **limiar**: (Atributo + Habilidade) × 2 + 2 × o menor entre a Centelha e a Habilidade, com o par que ele escolher, o maior entre Vigor, Compostura e Raciocínio mais o maior entre Resistência e Concentração. Dano até o limiar: **sem teste**. Acima do limiar, há teste: a jogada de sempre com o mesmo par (a Centelha soma como sempre), contra Dificuldade igual ao dano sofrido; passa quem supera, e empatar é falhar. A Força de Vontade entra como +1d6 antes da jogada. **Falhando, a ação cai** e perde os Ticks e o que já foi pago; o que só seria pago mais tarde (no Golpe ou na Recuperação) não se perde. Na Arte, o Mana sai da reserva na declaração, então se perde (desistir no Preparo também o perde), e no feitiço sustentado nada volta. O Ritual segue a mesma regra: dano no meio dele pede o teste. Dano no próprio Tick do Golpe não desfaz a ação, que já saiu.

Só o **dano** pede o teste: Derrubar, Empurrar e o clarão seguem as próprias regras (o Impacto do Empurrar contra a parede é dano e conta). O golpe que pode atordoar resolve o atordoamento antes: quem ficou Atordoado já perdeu a ação, e quem não ficou testa continuar. O limiar existe para que ninguém seja interrompido o tempo todo, o não combatente inclusive, e o Mestre pode não usar a regra, ou usar outro limiar. *Exemplos* (Atributo + Habilidade, Centelha): um não combatente (2 + 1, Centelha 0) tem limiar 6; um personagem médio (3 + 3, Centelha 2), 16; um forte (4 + 4, Centelha 3), 22; um muito forte (5 + 5, Centelha 5), 30. O médio que leva 9 de dano no Preparo segue sem teste; se levasse 19, rolaria o par contra 19. A regra vale no P/G/R.

## O ataque: acertar e a Margem

Para atacar, monte o pool de **Atributo + Habilidade**, some o **Acerto da Arma**, aplique Firulas e Técnicas, e role. Você acerta se o total **superar a Defesa** do alvo (empate erra).

<p class="muted"><strong>A Especialidade não é parcela somada numa rolagem.</strong> Se o escopo nomeado dela se aplica ao que você está fazendo (Armas <em>(machados)</em> com um machado na mão), ela rende <strong>+N dados, descartando os N menores</strong>, onde N é o nível. É por isso que ela sobe a confiança do golpe sem mexer no teto dele.</p>

<p class="formula">Ataque = [(Atributo + Habilidade) ÷ 2]d6 (+2 se a soma for ímpar) + Arma + 2 × menor(Centelha, Habilidade)</p>

<p class="muted">O <strong>Atributo</strong> usado em combate corpo a corpo (armas ou punhos) é <strong>Destreza ou Força</strong>, à escolha de quem ataca, normalmente o maior dos dois (Força 5 e Destreza 2? use a Força). Para <strong>arremessos</strong>, também Destreza ou Força, à escolha de quem arremessa, normalmente o maior dos dois; para <strong>atirar</strong> (arco ou besta), sempre Percepção.</p>

A Defesa é um valor **fixo** e **passivo**, o alvo não rola para se defender, e ela **nunca fica abaixo de 0**. Quem **não sabe do ataque** ou **não tem como se defender** fica com a Defesa correspondente **zerada** (ver *Vantagem tática*). A Habilidade que entra é **Esquiva ou Bloqueio**, detalhado a seguir em *Esquivar ou Bloquear*:

<p class="formula">Defesa = (Destreza + Habilidade) × 2 + Especialidade + 2 × menor(Centelha, Habilidade)</p>

O Atributo é sempre a Destreza, também no Bloqueio; a Força pesa no Bloqueio por outro caminho, o limite de *Força e massa: quando a guarda não segura*. A Especialidade da Habilidade só soma à Defesa quando o escopo nomeado se aplica.

Acertar não é tudo ou nada: a cada **6 pontos acima da Defesa**, você ganha **1 Margem**, e cada Margem vira **+1d6 de dano**. Um acerto raspando arranha; um acerto folgado despedaça. Contra uma Defesa zerada a Margem **não tem teto**: quem dorme, está imobilizado ou ficou sem guarda pode morrer num golpe só.

<p class="muted">A <strong>Centelha</strong> soma <strong>2 × o menor entre ela e a Habilidade da jogada</strong> (Habilidade 0 dá bônus 0), dos dois lados, ao ataque e a todas as defesas: quem tem a fagulha acesa e nenhuma prática ainda ganha só o que a prática sustenta, que com Habilidade 0 é nada. Entre Centelhas iguais (e Habilidade suficiente dos dois lados) ela se cancela, e o duelo joga igual do mortal ao semideus; contra quem tem menos Centelha, a diferença vira vantagem líquida no acerto e na guarda. No <strong>dano</strong> a conta é outra: a Centelha do atacante soma inteira, sem esse teto (veja abaixo).</p>

### Alcance do corpo a corpo

O golpe de arma ou de punho cai em quem está **ao alcance**, e o alcance é físico: depende do **Tamanho** de quem ataca, da **forma do corpo** e da **arma**. Soma-se o braço (ou o bote, a cabeçada) com o quanto a ponta da arma passa da mão, e mede-se de **borda a borda**, do corpo de quem ataca ao corpo do alvo. A tabela dá a ordem de grandeza para um bípede com a arma feita para o seu Tamanho, em passos de meio metro:

| Tamanho (bípede) | Corpo | + arma leve | + média | + pesada | + haste média | + haste de Guerra |
|---|:---:|:---:|:---:|:---:|:---:|:---:|
| Pequeno | 0,5 m | +0,5 | +0,5 | +1 | +1,5 | +2 |
| Médio | 0,5 a 1 m | +0,5 | +1 | +1 | +1,5 | +2,5 |
| Grande | 1 m | +0,5 | +1 | +1,5 | +2 | +3 |
| Enorme | 2,5 m | +0,5 | +1 | +1,5 | +2,5 | +3,5 |

Sem arma (punho, mordida, garra, coice), vale só o corpo, e a ficha de um ataque natural pode dizer outro alcance (a cauda, a língua, o tentáculo). Quem anda em quatro patas, ou tem outra forma, alcança menos que um bípede do mesmo Tamanho, e abaixo de Pequeno ou acima de Enorme o Mestre segue o mesmo padrão. A arma leve é a que menos alcança e a haste é a que mais: é isso que a arma comprida compra.

Para cima, quem gasta o Preparo saltando soma ao alcance a altura do Salto vertical, no Tick do Golpe (ver Golpe saltando, adiante).

Sem tabuleiro, ninguém mede: o Mestre olha a tabela e diz **chega** ou **não chega**, pelo bom senso, e arredonda para o lado que a cena pede.

### Rajada: golpes extras com a mesma arma

Uma ação, um golpe: essa é a régua padrão. Duas coisas rendem mais: lutar com **duas armas** (a seguir) ou puxar uma **Rajada**, vários golpes com a **mesma** arma, corpo a corpo, declarados de uma vez e sem interromper por vontade própria.

**Nada dá ataque extra sem dizer que dá.** Ter várias armas, ou partes do corpo que servem de arma, é ter opções de ataque, e não ataques a mais: um gato pode atacar com qualquer das quatro patas ou com a mordida, e nem por isso ataca mais vezes. Os golpes a mais são os que uma regra dá pelo nome, como a Rajada e a empunhadura dupla, abaixo.

A Rajada tem a forma **P → G → G → … → R**: um Preparo, os golpes em Ticks seguidos e uma Recuperação. Cada golpe **além do primeiro** custa duas coisas: **−1d6 no acerto, acumulando** (o **1º golpe** sai **sem penalidade**, o **2º** a **−1d6** e o **3º** a **−2d6**) e **+1 Tick de Recuperação**, além do Tick do Golpe que ele próprio ocupa. Cada golpe extra dado soma, portanto, **+2 de Velocidade** ao ciclo inteiro (na versão simplificada também).

Há um teto de golpes por Rajada, pela classe da arma, e o ciclo fica assim:

| Classe | Golpes no teto | Ciclo com 1, 2 e 3 golpes dados |
|---|:---:|:---:|
| Leve | 3 | 5, 7 e 9 |
| Média | 3 | 6, 8 e 10 |
| Haste média | 2 | 6 e 8 |
| Haste de Guerra | 2 | 7 e 9 |
| Pesada | 2 | 7 e 9 |

A Rajada é só **corpo a corpo** (arco, besta e Arremesso não fazem: recarregar é Preparo) e é de golpes de arma. Agarrar, derrubar e empurrar (Manobras) não entram nela: o acerto de uma Manobra agarra e não fere.

- **Alvos diferentes:** golpe a golpe, qualquer um ao alcance. É o que faz da Rajada a ferramenta contra a horda.
- **Interrupção:** só o Preparo é interrompível; os golpes seguidos não têm janela. O espelho de quem pagou ação fora de hora **empurra os golpes restantes**, não os cancela.
- **Sem alvo ao alcance:** os golpes restantes se perdem. A Recuperação começa no Tick seguinte ao último golpe dado e só conta os golpes que saíram. Por exemplo, numa Rajada Leve de três golpes que começa no Tick 1 e em que o único alvo sai do alcance após o primeiro, o ciclo termina no Tick 5, e a próxima ação pode começar no Tick 6.
- **Uma só fonte de golpes múltiplos por ação:** a Rajada não acumula com a empunhadura dupla nem com Técnicas de ataque extra.
- A **Investida** e o **Mirar** valem só para o primeiro golpe: compram Preparo, e há um só.

Cada golpe dado na Rajada conta como um ataque feito pela Guarda sob pressão: uma Rajada de 3 golpes baixa a sua Esquiva e o Bloqueio em **−6** até a sua próxima ação, e a de 2 golpes (as duas Hastes e a Pesada), em **−4** (−2 por golpe, a mesma conta da empunhadura dupla).

**Multiataque de criatura.** Algumas criaturas golpeiam com várias partes do corpo no mesmo lance: garra, garra e mordida. Isso só existe quando a ficha diz, e funciona como uma Rajada com partes diferentes: a mesma forma, −1d6 acumulado a cada golpe além do primeiro, cada golpe contando para a Guarda sob pressão e um teto de 3 golpes (4 só para corpos de muitas partes, como a hidra, quando a ficha disser). Não se soma à Rajada comum.

### Empunhadura dupla: um ataque por mão

A outra forma de multiplicar ataques é lutar com **uma arma em cada mão**: aí você pode desferir **um ataque por mão** na mesma ação (mesma Velocidade). Você pode dar só o golpe da mão hábil. Nesse caso, o golpe é normal, sem penalidade.

Ao desferir os dois golpes:

- **as duas mãos atacam a −1d6** (coordenar dois gumes tira precisão, e tira igual das duas);
- cada golpe rola o próprio acerto e o próprio dano, com a arma daquela mão (a Força soma uma vez em cada);
- podem cair no **mesmo alvo** ou em **alvos diferentes**, um por mão.

Na regra básica, a dupla ganha **um Tick de Golpe para cada mão**, as duas a −1d6, e o ciclo muda pouco:

| Dupla | Preparo | Golpes | Recuperação | Ciclo |
|---|:---:|:---:|:---:|:---:|
| Par de armas leves | 1 | 2 | 2 | 5 |
| Arma média na mão hábil | 2 | 2 | 3 | 7 |
| Par de médias (só os Punhos com a Técnica Punhos Temperados) | 2 | 2 | 3 | 7 |

No par de leves o segundo Golpe **come um Tick de Recuperação**, e o ciclo não muda; com arma média na mão hábil o ciclo **cresce 1**. Segurando a segunda arma (ou o escudo) **sem golpear com ela**, o Tick do Golpe fica a **−2** em vez de −4: a outra mão continua guardando. Os dois golpes contam, os dois, como ataques feitos para a Guarda sob pressão. O tempo é a identidade da dupla, e os dados são o preço dela.

**Dois Punhos contam como duas armas leves**, cada um com as estatísticas dos Punhos (1/1/3). Fazem par para a empunhadura dupla (a linha do par de leves) e para o Bloqueio (+1 cada), e contam como **2 ataques** para a Guarda sob pressão. A Rajada de Punhos é de um Punho só golpeando de novo (teto de 3 golpes, o da classe leve; com a Técnica Punhos Temperados, o da classe média: 6, 8 e 10) e não acumula com a empunhadura dupla. **Só as mãos fazem par**: os dois punhos e qualquer mão que conta como arma (a Mão de Ferro, por exemplo). Com a Técnica **Punhos Temperados** (Punho de Ferro), os dois Punhos ficam médios e fazem par: cada mão bate 1d6 + Força, e a dupla usa o ciclo 7 da arma mais lenta (a linha "par de médias" da tabela). Chute, mordida, cauda e patas de animal seguem a regra de que nada dá ataque extra sem dizer que dá: são opções de ataque, não um par.

A dupla de armas de Velocidades diferentes fica a critério do Mestre: o ciclo é o da arma **mais lenta** das duas, em qualquer mão que ela esteja. Uma adaga na mão hábil e uma espada longa na inábil têm o ciclo da dupla com a espada, 7 Ticks (a Velocidade 6 dela mais 1, como na tabela acima), como se ela estivesse na mão hábil. Esse é o básico: 7. Na versão simplificada, a dupla tem a Velocidade da arma mais lenta, 6.

O preço não está tanto nos dados (pela régua da Margem, um golpe que **encosta** já rende quase todo o dano), e sim na **exposição**: cada ataque que você faz baixa a Esquiva e o Bloqueio (ver *Guarda sob pressão*), então brigar com as duas mãos derruba a sua guarda o **dobro** de um golpe só, até a sua próxima ação.

Em troca, a **Defesa das armas continua valendo** para aparar: empunhar duas lâminas ataca e defende ao mesmo tempo: o que custa é ficar aberto, não largar a guarda da arma.

Uma **arma de duas mãos** ocupa as duas e não permite o segundo ataque; um **escudo** na mão inábil troca o golpe extra por Bloqueio. É a terceira via da empunhadura, ao lado do dano concentrado das duas mãos e da muralha do escudo: **tempo e pressão**, dois golpes por vez ao custo da própria guarda.

## Manobras: agarrar, derrubar, empurrar

Controlar alguém em vez de feri-lo é uma **Manobra**: agarrar, derrubar ou empurrar. É um ataque desarmado, rola-se como em todo golpe, e conta como ataque feito para a Guarda sob pressão. Na Manobra quem pesa é a **massa**, e não o tamanho: o bônus de tamanho do acerto não entra em agarrar, derrubar e empurrar (ver *Massa nas Manobras*, abaixo). Uma Proeza pode transformar um soco que acerta em agarrão.

**Agarrar.** Jogada de ataque: Força ou Destreza (à escolha, normalmente a maior) + Briga, mais a Centelha como em qualquer ataque (2 × menor entre Centelha e Briga), contra a **Defesa de agarrão** do alvo. A Defesa de agarrão é passiva: (Força ou Destreza + Briga ou Atletismo) × 2 + 2 × menor(Centelha, Habilidade usada), sempre o maior de cada par.

Se o total superar a Defesa de agarrão, o alvo fica **Agarrado**, e quem agarrou **controla**. Errar a primeira tentativa é um erro comum de ataque. **Não existe Rajada de agarrão.** O acerto agarra e não fere. A Margem desse acerto não rende nada. O dano vem na manutenção.

**Manter.** A cada 6 Ticks, contados a partir de quem controla (5 de Preparo e 1 de Golpe), quem controla rola de novo, com a mesma jogada, contra a Defesa de agarrão do outro. Manter é a ação de quem controla, e a jogada e o dano caem no Tick do Golpe. Ele pode soltar em qualquer Tick antes do Golpe.

* **Superou:** mantém e causa o dano, ou escolhe soltar.
* **Igual:** durante 6 Ticks ninguém controla e ninguém causa dano, e quem desistir entrega o controle ao outro. Passados os 6 Ticks, quem controlava antes rola de novo. Aqui o empate não segue o "empate erra" do acerto: é a regra própria da Manobra.
* **Abaixo:** os papéis se invertem, e o agarrado passa a controlar.

**Dano do agarrão.** 2 × Força + Centelha, de Impacto, sem dado base, e +1d6 por Margem da manutenção. A Absorção do alvo conta (armadura inclusa), e por isso ferir agarrando quem veste armadura é mais difícil.

**O agarrado.** Não age e não rola nada: quando quem o controla erra, os papéis se invertem, e o agarrado passa a controlar, podendo continuar ou soltar. Pode gritar. A Firula dele é só descrição. Contra quem ataca de fora, a Esquiva dele leva −8 e o Bloqueio −4, mais as penalidades da situação (por exemplo, no chão), sem dobro (a linha *Corpo, grave* da tabela de restrição é esta mesma penalidade, contada uma vez). Entre os dois envolvidos não há penalidade de ataque nem de Defesa, só as de outra natureza (veneno, doença, ferimento). Quem controla sofre as penalidades do Preparo (Defesa −2, e −4 no Tick do Golpe) e da situação, mas não a do agarrado, porque pode largar o agarrão para se defender.

**Três estados**, do mais leve ao mais forte: Preso, Agarrado, Imobilizado.

* **Preso:** não se desloca, mas age. Vem da boleadeira, da Rede e da Arte de prender, e tem dois perfis. **Pela tabela de restrição** (a boleadeira e a Arte de prender, parcial nas pernas): Esquiva −4. **Pela Rede**, que tem regra própria ([Armas & Armaduras](/regras/armas-e-armaduras)): −2 na Esquiva e −2 no Bloqueio, e mais −1 em cada por grau de Margem do lançamento, sem teto. Para se soltar da boleadeira e da Rede: Força + Atletismo (secundária Escapismo, pela regra da primária e da secundária, em [Ações & Sistema](/regras/acoes-e-sistema)) contra o total do lançamento, uma tentativa por ação; da Arte de prender, contra a Dificuldade do Efeito ([Corpo e Movimento](/regras/acoes-corpo-e-movimento), Cap. VIII). Tudo o que gruda ou enreda à distância (a teia, o fio que laça) usa o Preso da Rede; Agarrado é só do corpo a corpo.
* **Agarrado:** o agarrão acima; não age. O agarrão comum só gera Agarrado: não prende (Preso) nem imobiliza.
* **Imobilizado:** o que a Técnica Chave de Braço e as parecidas causam, e o estado de quem está amarrado ou preso em gelo. Nenhum movimento, não age (nem com Firula) e, conforme o tipo de imobilização, nem grita. A Esquiva e o Bloqueio dele ficam **zerados** (não a Defesa de agarrão), como em *Corpo, total* (ver *Restrição de corpo e de lugar*). Quem está imobilizado sem agarrão (amarrado, preso em gelo) pode tentar se soltar sozinho (das amarras, pela jogada de *Escapar de amarras* em [Corpo e Movimento](/regras/acoes-corpo-e-movimento)), e essa tentativa sofre a penalidade para agir que o tipo de imobilização der; se a fonte não disser, o Mestre decide pelo aperto (a corda frouxa pesa menos que o gelo até o peito). A Chave de Braço cobra a manutenção se o alvo estiver tentando se libertar.

**Deslocamento no agarrão.** Quem mantém o agarrão pode se deslocar levando a presa, à metade do Deslocamento de Batalha, se ela couber no peso que arrasta. É o movimento da manutenção: o agarrado não ganha com isso nenhuma jogada.

**Engolir.** Algumas criaturas engolem quem já está Agarrado e cabe na boca: uma ação de Velocidade 7. Lá dentro, a vítima fica Imobilizada para o corpo, mas ainda golpeia com uma arma curta. Sufoca como em [Sufocamento](/regras/acoes-resistir#sufocamento) e sofre o dano interno da ficha uma vez a cada 6 Ticks; contra o ácido, a armadura vestida não protege.

Há duas saídas: abrir uma ferida por dentro, de tantos PV quanto a ficha diz (um aliado pode abri-la por fora), ou subir pela garganta, como quem escapa de um agarrão. Se quem engoliu morre, a vítima sai com uma ação.

**Derrubar.** Ataque comum, Força ou Destreza (à escolha) + Briga, contra a Defesa do alvo (a melhor entre Esquiva e Bloqueio). O alvo fica **Caído**: −2 na Defesa contra corpo a corpo e +2 contra distância (Vantagem tática). Quem está Caído age normalmente, e levantar-se é uma ação de Velocidade 3. Se alguém está de pé no mesmo lugar, quem levanta vai para um lugar livre ao lado, pelo mesmo preço. Se não houver lugar livre, ou se quiser ficar, disputa com quem está em cima: (Força ou Destreza) + Briga dos dois, −2 para quem está deitado, e o empate fica com quem está em cima. Perdendo, continua no chão e gastou a ação. O Caído continua sem penalidade nas outras jogadas.

**Empurrar.** Ataque comum, contra a Defesa do alvo. O alvo recua 1 m mais 1 m por Margem, afastando-se de quem empurra. Se o recuo o leva a uma borda, valem [Cair](/regras/acoes-corpo-e-movimento) e Agarrar a borda, no Cap. VIII. Se o recuo termina contra algo que não cede (parede, rocha, tronco), o alvo sofre 1d6 de Impacto a mais, uma vez por ação, e esse dano passa pela Absorção, como todo dano; prensar contra o obstáculo pede manter um agarrão.

**Empurrar um corpo contra outro.** Se o recuo leva o alvo contra outro corpo: **1.** quem está no caminho pode sair da frente antes (livre, pelo próprio passo; no meio de uma ação, pelo desvio de emergência, 1 Tick por metro), e saiu, o corpo segue o recuo; **2.** se não sai, há disputa: quem empurrou rola de novo (Força ou Destreza) + Briga pelo corpo que voa, contra o (Força ou Destreza) + Briga de quem é atingido, e as Massas das Manobras valem entre os dois corpos; **3.** quem é atingido vence ou empata e segura: o corpo bate, sofre o 1d6 de Impacto de quem bate no que não cede e cai ali mesmo, junto de quem o segurou; **4.** quem empurrou vence: o atingido fica Caído, e os dois ficam no chão no mesmo lugar (vencendo por 6 ou mais, os dois seguem o resto do recuo e caem no fim dele); **5.** cada empurrão faz no máximo uma colisão: se o resto do recuo encontra outro corpo ou parede, os dois param ali; **6.** a criatura grande bate na primeira que toca.

**Empurrado em linha por Arte.** Os Efeitos de Arte que empurram (Empurrão, Onda, Maremoto, Tromba e outros) não têm a disputa acima, porque quem conjura não rola Força. Quando o corpo que voa encontra outro pelo caminho, quem está no caminho pode sair da frente (ponto 1 acima). Se não sai, **resiste**: testa **Força + Briga** contra uma Dificuldade que é **10 vezes a razão** entre a massa de quem voa e a massa de quem resiste, mais **2 por metro** que ainda faltava percorrer. Empate falha.

* **Passou:** o alvo segura quem voa, que para ali.
* **Falhou:** o alvo é empurrado junto, e a distância que faltava continua para os dois.
* **Razão acima de 4:** ninguém segura, e o arremessado passa por cima.

Para não haver conta na mesa, a parte da razão vem numa tabela, e o Mestre soma os 2 por metro:

| Massa de quem voa ÷ massa de quem resiste | Dificuldade (sem a distância) |
|---|:--:|
| até ¼ | 3 |
| até ½ | 5 |
| até 1 | 10 |
| até 2 | 20 |
| até 4 | 40 |
| mais de 4 | ninguém segura |

*Exemplo:* um ogro de 200 kg é atirado contra um soldado de 80 kg, e faltavam 4 m para ele parar. A razão é 200 ÷ 80 = 2,5, que dá 25; os 4 m dão 8; a Dificuldade do soldado é **33** (Força + Briga). Quem usa a tabela em vez da conta lê a faixa "até 4" e fica com 40 + 8 = 48: a tabela arredonda a razão para o teto da faixa.

Isto vale só para o empurrão por Arte. A disputa do empurrão com as mãos, acima, fica como está (as faixas de massa). A conta manda: a tabela é só um atalho de mesa, e o Mestre que a usa acerta pelo teto da faixa. No empurrado por Arte não vale o 1d6 de Impacto da disputa com as mãos: o dano é o da Arte.

### Massa nas Manobras

A massa se conta em **sete faixas**:

| Faixa | Massa |
|---|---|
| 1 | até 4 kg |
| 2 | até 35 kg |
| 3 | até 220 kg |
| 4 | até 1,8 t |
| 5 | até 14 t |
| 6 | até 110 t |
| 7 | acima de 110 t |

- **+3 por faixa:** o mais pesado soma **+3 por faixa de massa de diferença**, sem teto <small>(provisório)</small>, na jogada da Manobra quando ataca e na Defesa de agarrão (ou na Defesa contra derrubar e empurrar) quando é o alvo. Esse +3 não entra na Margem. <small>(provisório)</small>
- **Anatomia firme (poder de criatura):** a criatura de anatomia firme soma um bônus à Defesa comum (a melhor entre Esquiva e Bloqueio), só contra Derrubar e Empurrar, como a ficha dela diz. Esse bônus entra no teto dos bônus de Defesa (*Vantagem tática*).
- **Trava de 2 faixas:** quem está **2 faixas ou mais acima** não pode ser agarrado, derrubado nem empurrado, nem ter o golpe aparado (ver *Força e massa*). Cada ponto de Centelha de quem está embaixo sobe a trava em uma faixa.
- **Agarrão contra a trava:** se o mais pesado perde a manutenção, o agarrado só se solta; os papéis não se invertem. <small>(provisório)</small>

<div class="callout exemplo"><span class="lbl">Exemplo</span>O humano é da faixa 3. Contra um halfling de 25 kg (faixa 2), o humano tem +3; contra um lobo ou um gorila (faixa 3), nada, e decidem a Força e a Briga; contra um cavalo, um urso ou um roc de 750 kg (faixa 4), o bicho tem +3; contra um rinoceronte ou um elefante (faixa 5), o humano não agarra, não derruba, não empurra e não apara sem Centelha.</div>

Estas sete faixas valem só para as Manobras e o Bloqueio. A Vida também usa a massa, com uma tabela própria em [Vida, Ferimentos & Cura](/regras/vida-ferimentos-cura).

<p class="muted">A mesa não resolve as Manobras sozinha; se o Mestre usar a folha do golpe para uma, ela soma o bônus de tamanho do acerto, que nas Manobras não vale.</p>

## Dano e Armadura

<p class="formula">Dano = (Dado da Arma + Margem) + Força + Centelha − Absorção</p>

O **Dado da Arma** vem da classe (leve 1d6−2, média 1d6, pesada 2d6, haste média 1d6, haste de Guerra 1d6+2, arremesso 1d6−4 a 1d6, distância 1d6−2 a 1d6+8). Armas de uma mão somam a **Força**. Armas de duas mãos somam o **dobro da Força**, incluindo a Lança. **A exceção é a Lança Longa.** Ela fere por alcance e precisão, não por peso, e soma apenas a **Força simples**. Cada Margem (6 pontos acima da Defesa) acrescenta +1d6. A **Centelha do atacante** soma inteira, sem teto de Habilidade: é a mesma fagulha que abre Proeza que faz o golpe doer mais fundo, em toda arma, em toda Arte e a cada pulso de dano contínuo.

**Derrubar sem matar** (não é a Manobra). Declare antes do golpe que quer só derrubar. Com o punho, uma arma contundente, o cabo da arma ou um choque, o dano é não letal e para em 0: quem cai fica Desacordado, sem risco de morrer. Uma arma de corte usada de lado também serve, com −1d6 no acerto, e fere de Impacto.

**Mutilar ou matar de um golpe.** O livro não tem regra para o golpe que arranca um membro ou mata de uma vez: quando uma arma, uma Proeza ou uma ficha descreve esse efeito, o Mestre decide o que acontece.

### Os três modos de dano

Todo golpe tem um **modo**. A maioria das armas pode usar mais de um. Você escolhe conforme o alvo:

- **Cortante**: gume deslizante (espada, machado).
- **Perfurante**, ponta ou projétil que fura: estocada, adaga de rondel, bico de picareta, flecha, virote, faca ou plumbata lançada. (Não há distinção entre projétil e estocada: ambos são Perfurante.)
- **Impacto**: maça, martelo, malho; também socos e quedas.

O modo escolhe a **Absorção** e a marca do dano que passa: Cortante e Perfurante são **letais**, e o Impacto é **não letal**, salvo a queda alta, o esmagamento e o golpe de uma criatura gigante. Tudo desconta da mesma Vida (ver [Os três tipos de dano](/regras/vida-ferimentos-cura#os-três-tipos-de-dano)).

**Som.** O dano de som é vibração: é dano físico, de Impacto, e usa a Absorção de Impacto. Resistência ou imunidade ao som não protege do efeito mental de uma música.

A **Absorção** total de um golpe é **Absorção natural + a absorção da armadura**. A armadura tem **três Absorções** (Impacto, Corte e Perfuração), e o **dano Perfurante usa a Absorção de Perfuração**:

- **Absorção natural:** **Vigor + Centelha** contra o **Impacto** (o corpo e a fagulha amortecem a pancada); **só a Centelha** contra o Cortante e o Perfurante: a carne nua não para o fio nem a ponta, apenas a dureza sobre-humana da **Centelha** o faz. Um mortal (Centelha 0) tem **0** de Absorção natural contra lâminas: depende inteiramente da armadura.
- **+ armadura:** a placa quase zera o Corte, mal segura o Impacto e tem Perfuração baixa. Empilhar peças vale a **maior Absorção de cada categoria**; ver [Armas & Armaduras](/regras/armas-e-armaduras).

### O gate de Perfuração

O modo **Perfurante** tem um **Nível de Perfuração** (0–3) e enfrenta o **Nível** (Resistência à Perfuração) da armadura:

- Se o Nível de Perfuração da arma for **menor** que o da armadura, o golpe **resvala, dano 0** (nem rola).
- Se for **igual ou maior**, o gate abre: rola o dano e subtrai a **Absorção de Perfuração** (baixa, ao furar, encontra pouca proteção).

**Cortante e Impacto não passam pelo gate.** Nesses modos, sempre se subtrai a absorção diretamente. É por isso que a placa completa (Nível 3) é à prova de golpes Perfurantes sem Técnica, salvo a melhoria de qualidade. A estocada da espada, a flecha, a lança, a besta e a picareta param em N0–N2 sem a melhoria de qualidade. O Corte ainda arranha contra a Absorção de Corte dela, e quem realmente entra é o Impacto, a perfuração nível 3+ (cerco, magia ou melhoria de qualidade), a Proeza ou a feitiçaria. O **Nível nunca soma** ao empilhar armaduras: vale sempre o maior.

### Couraça

A **Couraça** é a armadura natural de uma criatura, e vem **só da pele**: couro grosso, escama, placa, carapaça. A massa não dá Couraça. Ela decide a Vida (ver [Vida, Ferimentos & Cura](/regras/vida-ferimentos-cura)). Nas coberturas mais duras, a ficha também pode dar **Perfuração natural**, o mesmo gate da armadura.

Cada criatura tem um **nível de Couraça de 0 a 12**, numa escala única para animais, extintos, gigantes e criaturas sobrenaturais. O nível é de comparação: a criatura fica no nível em que cai quando posta ao lado das outras. Bicho grande tende a ter pele mais grossa, mas o tamanho não manda sozinho: um tatu de carapaça fica acima de um elefante. Para comparar: humano 0; cavalo 1; porco 1 a 2; búfalo e elefante 2 a 3; hipopótamo e rinoceronte 3 a 4; crocodilo e tatu 4 a 5; tartaruga grande, cerca de 6; anquilossauro 7 a 8. Acima disso ficam as criaturas sobrenaturais.

**Quanto a Couraça protege.** A ficha diz o nível (N) e o perfil da cobertura. O nível soma à Absorção assim (metades arredondadas para cima):

| Perfil | Corte | Perfuração | Impacto |
|---|---|---|---|
| **Rígida** (casco, carapaça, escama dura, pedra, metal) | N | N | N/2 |
| **Couro** (couro grosso, pele densa) | N | N/2 | N/2 |
| **Mole** (gel, borracha, gordura, corpo sem ossos) | N/2 | N/2 | N |

A Couraça não cria Nível de Perfuração. A criatura mágica usa o perfil do que a pele dela é.

### Trocar de modo

Cada arma tem um **modo principal**, sem custo. Algumas também têm modos **secundários**. Alternar para um secundário custa **−2 ao acerto e −1d6 no dano**. Estocar com uma lâmina de corte, por exemplo, é mais difícil e sai mais fraco. Algumas armas, como a **Alabarda**, têm vários modos *principais*. Você pode alternar entre eles sem penalidade.

## Quase-Acerto

O Mestre decide se a mesa usa a regra opcional de **Quase-Acerto**. Se usar, um ataque que pode causar dano ainda raspa o alvo quando erra por pouco. Como o **Quase-Acerto** funciona em detalhe (a Margem do raspão, os valores por classe de arma e de armadura, e os modificadores que o afetam) é o assunto do capítulo próprio, [Quase-Acerto](/regras/quase-acerto) (Cap. XII).

## Esquivar ou Bloquear

Sua Defesa pode vir de duas fontes. Contra cada golpe, você usa **a melhor** delas:

- **Esquiva**: com a habilidade Esquiva, mais a mobilidade do terreno. Sai da frente.
- **Bloqueio**: com a Habilidade **Bloqueio** (a mesma para qualquer arma, escudo ou mão), mais a **Defesa da Arma** e o escudo. Apara o golpe. Sem nada nas mãos, o corpo defende pela regra da [luta desarmada](/regras/armas-e-armaduras#luta-desarmada) (Cap. XIII), que também diz o que acontece quando a mão nua bloqueia um ataque armado: o dano da arma passa, a Margem não.

A **Defesa da Arma** (coluna *Defesa* em [Armas & Armaduras](/regras/armas-e-armaduras)) entra no **Bloqueio**: uma espada acrescenta **+1**, uma haste média **+2** (o alcance afasta o golpe; a Haste de Guerra, grande demais para aparar, **0**), e as **armas pesadas de duas mãos −2** (o espadão e o martelo dão muito dano, mas comprometem a guarda e **expõem o lutador entre os golpes**). Quem usa **uma só mão** pode ocupar a outra: um **escudo** (+1 a +3) ou uma **arma na mão inábil** (a Defesa dela, em geral +1) eleva o Bloqueio. E a arma da mão inábil não só defende: ela rende um **segundo ataque** na ação (ver *Empunhadura dupla*), e o Bloqueio dela continua valendo mesmo quando você golpeia com ela. É a troca central da empunhadura: **dano concentrado e alcance com as duas mãos, a muralha do escudo, ou dois golpes por vez com uma arma em cada mão.**

### Projéteis rápidos: só Esquiva ou escudo

Contra um **projétil rápido** (flecha, virote, bala de funda, sopro de zarabatana), **ninguém apara com a arma ou com a mão**: vem depressa demais. As saídas são duas:

- **Esquivar**, sempre.
- **Bloquear**, só com um **escudo hábil** e se você estiver **apto** a manejá-lo.

Um escudo é **hábil** quando cobre pelo menos **30% do seu corpo** (um escudo médio para uma criatura Média): o broquel e o targe são pequenos demais e não valem; do Hoplon para cima, sim. Estar **apto** exige estar consciente, não ser pego de surpresa, ter o braço do escudo livre e ter **espaço para manobrá-lo** (não vale encurralado ou no meio de galhos: é o *pouco espaço* da tabela de restrição, em que o escudo perde o bônus). Sem escudo hábil ou sem estar apto, contra o projétil rápido resta só a Esquiva.

Só é projétil rápido o que sai de um arco, de uma besta, de uma funda ou de uma zarabatana. O que é **lançado com a mão** (a Shuriken, a Mini-faca, a Kunai, a Adaga de Arremesso, a Plumbata, a lança ou o machado lançado, o pilum, os bumerangues, uma pedra) vem mais devagar: isso você **bloqueia normalmente**, com arma, escudo ou mão, como no corpo a corpo. Os projéteis das Artes têm regra própria, que depende do elemento: ver [Regras das Artes](/artes/regras#projeteis).

### Força e massa: quando a guarda não segura

Aparar exige **força e massa para bancar o impacto**. Num golpe **corpo a corpo**, se o atacante ultrapassa os limites abaixo, o **Bloqueio** deixa de ser opção. Resta só a Esquiva:

- **Massa:** você não bloqueia um atacante **2 ou mais faixas de massa acima** da sua (ver *Massa nas Manobras*). O humano (faixa 3) ainda apara um cavalo ou um urso (faixa 4), mas não um rinoceronte nem um elefante (faixa 5). No Bloqueio vale só a trava: o +3 por faixa das Manobras não entra. <small>(provisório)</small>
- **Força:** mesmo com a mesma massa, você não bloqueia quem tem **Força pelo menos o dobro da sua e ao menos +4 acima** (o brutamontes que arranca a arma da sua mão no impacto).

A **Centelha rompe o limite mortal:** cada ponto de Centelha do defensor **sobe a trava de massa em uma faixa** (com Centelha 1, o humano já apara um elefante). E se a **sua Centelha for maior que 0 e igual ou maior que a do atacante**, a regra de Força é ignorada: poder equipara poder. Entre dois mortais (Centelha 0 contra Centelha 0), a regra de Força vale. <small>(provisório)</small>

**Escudo grande escora:** plantar um escudo de tronco (heater, kite, scutum ou pavês) deixa você aguentar **uma faixa de massa acima** do seu limite, porque você escora a massa com o corpo todo em vez de aparar no braço.

<p class="muted">A mesa não aplica esta trava sozinha: quem decide é o Mestre.</p>

Mas **nem tudo se bloqueia ou se esquiva**: uma avalanche e uma onda de fogo cobram outra saída.

<span id="contra-area"></span>**Contra área, a saída é sair.** Área não vem de uma direção, ela ocupa o espaço, então não há número de Esquiva nem de Bloqueio a opor. Sair tem duas versões e **nenhuma delas é de graça**: as duas gastam Tick e as duas pedem a mesma jogada, porque a área pegou os dois.

- **Livre**, com a vez ainda na mão: você sai pelas próprias pernas, um Tick de **Deslocamento de Batalha** (ou o Arranque da Corrida, que rende mais). O Tick é gasto, porque aqui sair *é* o movimento e não o passo de brinde que acompanha outra ação, mas ele cobre vários metros de uma vez, a rolagem sai limpa e depois você continua livre para agir.
- **Fora da vez**, no meio de um Preparo, de um Golpe ou de uma Recuperação: é o **desvio de emergência**, a **1 Tick por metro** que falte para o corpo sair, e esses Ticks empurram a próxima ação para frente. Você já agiu, então não tem Tick na mão: empresta do próprio futuro, e ainda rola com a escada aberta em cima dos dados. O desvio não conta na trava de uma por ação; os Ticks se somam.

A Dificuldade é a mesma nos dois casos, e sai da distância: **5 + 5 × os metros** que faltam para ficar fora, para sofrer metade; o **dobro** disso, para não sofrer nada. A jogada é **Destreza + Esquiva**. A regra inteira está em [O tempo da Arte](/artes/regras#tempo).

Quem está na borda da área, com só uma ponta do corpo dentro, é pego de raspão: o Mestre pode dar metade do dano, mesmo sem a pessoa sair do lugar. A jogada de sair continua valendo.

**O sopro das criaturas é área, e segue esta regra.** O fogo do dragão, o gelo do linnorm, o ácido do behir e todo cone, linha ou nuvem que uma criatura cospe não têm jogada de ataque a esquivar: quem está na área segue a jogada de saída e a regra da borda acima. O card do bestiário diz a área, o alcance e o dano de cada sopro.

**Área e volume, e quem voa.** Há efeito de **área** (no chão: a bola, o cone, a linha, o sopro) e efeito de **volume** (com altura: o muro, a coluna, a cúpula). A área de **contato** (tremor, ácido, gelo, eletricidade) pega só quem toca o chão. A área que **pega acima** do chão (fogo e lava, espinhos, frio intenso) vai até **50 cm** acima dele, salvo quando a Arte disser outro número. **Quem voa não é pego por área no chão**, em nenhuma altura: quem voa fica a pelo menos 50 cm do chão. Se o efeito é um volume e a criatura, voando ou não, está **dentro** dele, é afetada normalmente. Sem tabuleiro, o Mestre diz quem toca o chão e quem está dentro do volume. A Arte mirada continua pela jogada de Percepção + Acerto Arcano. Ver [Voar](/regras/acoes-corpo-e-movimento#voar).

**Depois da área.** Uma área não deixa dano para trás, a não ser que o efeito diga. Ela pode deixar consequências: o sopro de fogo que pega o mato seco começa um incêndio, o de gelo congela a água. Isso o Mestre decide.

## Movimento: Deslocamento, Corrida e Salto

O jogo tem **um só número de andar em combate**. Ele mede o passo que você dá de graça enquanto faz outra coisa. Quando andar é a ação, o mesmo número diz quanto você cobre por Tick.

<p class="formula">Deslocamento de Batalha (m por Tick) = 2 + (Destreza + Atletismo) ÷ 4</p>

- **O primeiro Tick é de graça durante outra ação** (atacar, conjurar), em qualquer direção e sem gastar a vez. É o arqueiro que recua e dispara, o duelista que circula enquanto golpeia. É a regra da versão simplificada e das ações sem Preparo: no P/G/R, o Preparo pode ser andado inteiro (ver *Investida*, o Preparo andando), e quem ataca acompanha o alvo que se afastou.
- **Para ir além, cada Tick a mais rende outro tanto.** Não há ação separada nem tabela: andar cobra Tick como qualquer outra coisa, e você para quando quiser.

- **Voar tem regra própria** (**Voando**, a Habilidade secundária **Voo**, subir pela metade, mergulhar): ver [Voar](/regras/acoes-corpo-e-movimento#voar), em Corpo e Movimento. O voo de batalha é este mesmo passo, 2 + (Destreza + Atletismo) ÷ 4 m por Tick.

O Centelha **não tem ataque de oportunidade nem zona de controle**, de propósito: sair do alcance já custa Ticks e deixa o atacante com o golpe no ar.

<div class="callout exemplo"><span class="lbl">Exemplo</span>Kael anda <strong>4 m por Tick</strong>. O inimigo está a <strong>9 metros</strong>, e a espada de Kael alcança cerca de 1,5 m, então faltam uns 7,5 m. Ele gasta <strong>2 Ticks</strong> fechando a distância (8 m) e ataca do terceiro. Se preferisse correr, cobriria os 9 m em menos de dois Ticks, mas correndo não se ataca, e a guarda vai junto.</div>

Ele é, na prática, **um Tick de movimento**: como um Tick é mais ou menos um segundo, o número em metros é também a sua velocidade em metros por segundo. A faixa é humana de propósito: **de 2 a 5 m/s**. Andar tranquilo são 1,4 m/s; fechar distância numa briga, sem perder a guarda nem o equilíbrio, fica entre 2 e 4; e o teto de 5 é o acrobata. O resto do tempo da ação você não está andando, está lutando.

<p class="muted">Quem tem <strong>perna curta</strong> (anão, gnomo, halfling) desliza <strong>dois terços</strong> disso, e a mesma fração vale para a Corrida e para os Saltos.</p>

<p class="muted">A <strong>armadura</strong> também pesa no movimento: no Deslocamento, na Corrida e nos Saltos, ela tira metade da Penalidade dela, arredondada para baixo: um metro a cada dois pontos nas medidas horizontais; no <a href="/centelha-rpg/regras/combate#salto-velocidade-3">Salto Vertical</a>, dez centímetros a cada dois pontos, sem passar de zero.</p>

**Atravessar o espaço de outra criatura.** Dá para atravessar o espaço de um aliado e o de quem está no chão, mas não terminar o movimento nele; o caído é a exceção: quem está de pé pode parar em cima dele. O inimigo de pé barra: passar por ele é derrubá-lo, empurrá-lo, atropelá-lo ou contornar. Pular por cima ou passar por baixo de alguém fica com o Mestre: Atletismo ou Ginástica contra uma Dificuldade que ele escolhe pelo tamanho de quem está no caminho, e quem falha para antes. Quem não quer barrar (fugindo, distraído, imobilizado) não barra, e o aliado que não quer deixar passar (enfeitiçado, em pânico) barra; o Mestre julga.

**Terreno difícil.** Em terreno difícil (lama, escombros, gelo, mato fechado, água pela cintura) o Deslocamento de Batalha, a Corrida e os Saltos caem pela metade. O que ele faz com a luta já está na tabela de restrição. As ações não custam Tick a mais, e o desvio de emergência continua a 1 Tick por metro. A linha de visão é o que o Mestre julga, sem traçado; quando o Mestre reconhece terreno alto, o alvo abaixo sofre −2 na Defesa contra aquele ataque, e quem está de costas é o Mestre que diz.

Para ir além, gaste a vez numa **ação de movimento**: Corrida ou Salto, ambas **Velocidade 3**.

### Corrida (Velocidade 3)

Vai mais longe por Tick que o Deslocamento de Batalha: no Arranque, uns 40% a mais para a pessoa comum (3,5 m contra 2,5) e uns 60% para o teto humano sem ponto sobrenatural (8 m contra 5); na Corrida, do 4º Tick em diante, mais que o dobro (5,5 m contra 2,5; 11,5 m contra 5). O preço é a guarda:

<p class="formula">Correndo: <strong>Defesa −4</strong>, enquanto corre e até a sua próxima ação começar.</p>

É o mesmo −4 do Tick do Golpe, e ele diz uma coisa só: **correndo, apara e esquiva mal**. O acerto não sofre, porque quem parou, parou.

A Corrida é uma **ação de 3 Ticks**. Você decide quando parar e pode interrompê-la a **qualquer Tick**. A largada acelera: os **3 primeiros Ticks** correm à **Velocidade de Arranque** (a explosão do disparo). Para seguir correndo, declara-se outra Corrida sem parar: a declaração e o custo recomeçam, mas a velocidade não, e a Corrida seguinte já corre à **Velocidade de Corrida** (o ritmo sustentado), do **4º Tick em diante**. Kael (Força 3, Destreza 4, Atletismo 3) corre a **6 m por Tick** (5,5, arredondado) no Arranque e a **9 m por Tick** (8,5, arredondado) na Corrida. Cada valor é em metros por Tick.

| Fase | Quando | m por Tick |
|---|---|---|
| **Arranque** | Ticks 1–3 | 2 + Força ÷ 4 + Atletismo ÷ 4 + Destreza ÷ 2 |
| **Corrida** | Tick 4 em diante | 4 + Destreza × ¾ + Atletismo ÷ 2 |

Os valores em metros por Tick arredondam para o inteiro mais próximo, o meio para cima (3,75 vira 4; 5,5 vira 6; 8,5 vira 9).

<p class="muted">As duas têm um número fixo na frente porque <strong>qualquer corpo que corra já sai do zero</strong>: a fórmula antiga, sem ele, fazia quem não investiu em Destreza nem em Atletismo "correr" a 2,5 m/s, que é um trote, e quem investiu tudo passar de 15 m/s, que é mais rápido que o recorde mundial. Como referência: andar são 1,4 m/s, um adulto destreinado esprinta a 5 ou 6, um atleta amador a 7 ou 8, e um velocista de elite chega a 11.</p>

### Investida

Investir é **gastar o Preparo correndo** em vez de andando. Você usa o Preparo que a sua arma já tem e se desloca à velocidade de Corrida. Isso não cria uma ação nem uma regra nova.

A Investida é só corpo a corpo: arco, besta e arremesso não investem.

| | distância coberta | Defesa | dano |
|---|---|---|---|
| **Preparo andando** | Deslocamento de Batalha por Tick | o −2 do Preparo | — |
| **Preparo investindo** | velocidade atual da Corrida por Tick (Arranque nos 3 primeiros Ticks, Corrida depois, como no Salto correndo) | −2 **a mais** | a Força **mais uma vez**, sem dado a mais |

**A Força a mais é da ação de Investida, e não do golpe.** Quem investe soma a Força **mais uma vez** no dano do golpe que fecha a corrida, e nenhum dado a mais: com uma mão ou com o corpo, a Força vai de **× 1 para × 2**; com arma de duas mãos (o montante, o martelo de guerra, a versátil empunhada com as duas), de **× 2 para × 3**. O mesmo golpe, dado parado ou andando, soma a Força como sempre. Vale para o personagem e para a criatura: a marrada do touro, o pisão do elefante e o mergulho da águia somam a Força uma vez no golpe comum e duas quando ele vem numa Investida.

**Acompanhar o alvo que se afastou.** Nos Ticks de Preparo que faltam, quem ataca anda atrás do alvo um Deslocamento de Batalha por Tick, sem custo novo: é o Preparo andando (correndo, é a própria Investida, com o −2 a mais). No Tick do Golpe, o golpe cai no alvo declarado se ele estiver ao alcance; se não, em outro que esteja (corpo a corpo, qualquer um ao alcance da sua arma; arremesso e tiro, qualquer um no alcance da arma), como a Rajada já faz. Sem ninguém no primeiro golpe, ele sai no ar e vem a Recuperação desse golpe. Se a Rajada já deu um golpe, vale a regra acima para os golpes restantes. A posição que vale no próprio Tick do Golpe é a do começo dele. Contra alguém surpreso ou distraído, o Mestre diz se a surpresa vale para o novo alvo.

Como toda arma tem ao menos 1 Tick de Preparo, **toda arma investe**, a leve também, com a Força mais uma vez. O que se cobre depende do Preparo, e a Sora (4 m por Tick andando, 7 m por Tick no Arranque) mostra a escala:

| Arma | Preparo | Andando | Investindo |
|---|:---:|:---:|:---:|
| Leve | 1 | 4 m | 7 m |
| Média e Haste média | 2 | 8 m | 14 m |
| Haste de Guerra e Pesada | 3 | 12 m | 21 m |

<div class="callout exemplo"><span class="lbl">Exemplo</span>Sora, de martelo (Preparo 3), anda 4 m por Tick e corre 7 no Arranque. Fechando a distância no Preparo ela cobre <strong>12 metros</strong> com a Defesa em −2. Investindo, cobre <strong>21</strong>, com a Defesa em −4, e o martelo, que é o de guerra (o pesado, de duas mãos), cai com a Força <strong>× 3</strong> em vez de × 2, sem dado a mais. Com uma arma de uma mão, a Força iria de × 1 para × 2.</div>

Quanto maior o Preparo, mais longe e mais forte vai o golpe que investe, e a pesada, com Preparo 3, é a que investe melhor, que é exatamente a imagem de quem atravessa o salão com o martelo erguido.

### Investida do ar

**Mergulhar é investir no ar.** Se a ficha diz que a criatura caça mergulhando, ela gasta o Preparo **mergulhando**. A águia, o falcão, o grifo e o roc são exemplos. É a mesma Investida, com a descida no lugar da corrida. A Defesa fica em **−2 a mais**, e a **Força soma mais uma vez** no dano do golpe que fecha o mergulho, sem dado a mais. Nenhum mergulho passa de **55 m/s**, a velocidade-limite da queda (ver [Quedas](/regras/acoes-corpo-e-movimento#quedas)). Os poderes de mergulho dos dragões (Iniciativa e primeiro golpe) seguem como poder de criatura.

### Golpe saltando

Quem ataca corpo a corpo pode **gastar o Preparo saltando**, para alcançar quem está acima. No Tick do Golpe, o corpo está no alto do Salto vertical (ver Salto, adiante), e o alcance para cima soma essa altura. Não gasta ação e não pede teste.

- **O preço** · Defesa **−2 a mais** no Preparo, no Golpe e na Recuperação, somado às outras penalidades: no ar não se esquiva direito.
- **Com a Investida** · pode correr, saltar e golpear. Os dois −2 a mais somam, e a Defesa fica em **−4 a mais**.
- **O impulso** · pede chão firme: não sai da água nem de cima de uma corda.
- **A volta** · o corpo volta ao chão no Tick seguinte ao Golpe, sem dano: a altura do próprio salto não machuca.

Uma pessoa comum (Força 2, Atletismo 1, Destreza 2, sem Centelha) salta 58 cm. Com 1 m de alcance, ela chega ao pé de quem voa a até 2,70 m do chão; saltando, a até 3,28 m.

### Atropelar e Pisoteio

**Atropelar.** Um ataque diferente dos outros. São **3 Ticks de Preparo**; depois do terceiro Tick, cada Tick em que você segue correndo é um **Tick de Golpe** (o primeiro é o quarto, e cada um tem a mesma penalidade do Golpe), até você decidir parar ou ser parado; depois vêm **3 Ticks de Recuperação**. Quem estiver no caminho pode ser atropelado. A jogada é de **Força pura**, sem Habilidade, e soma **2 × Centelha** (uma exceção à regra do Atributo puro), mais 3 por categoria de Tamanho que você tem acima do alvo (menos 3 por categoria abaixo). Quem tenta **Parar** também soma 2 × Centelha à Força pura. Você rola uma vez, e o total vale contra cada alvo, com o ajuste de Tamanho de cada um.

Cada alvo no caminho escolhe como se defender:
- **Esquivar**, com Destreza + Esquiva (aqui a defesa é rolada, e não passiva): se igualar ou superar o seu total, sai do caminho sem dano, e você segue.
- **Parar**, com Força pura + 2 × Centelha: precisa **superar** o seu total (empate não basta), e então o atropelamento para ali.

**Dano do atropelamento:** 1d6 de Impacto no Médio, mais 1d6 por categoria de Tamanho acima do Médio (Grande 2d6, Enorme 3d6...), **+ Margem + 2 × Força + Centelha − Absorção**. O Pequeno atropela sem dado, só com 2 × Força + Centelha; quem é menor que isso não atropela. Quem não consegue se defender sofre esse dano, com a Margem contada contra 0, e fica Caído, e o atropelamento segue.

**Pisoteio** é outra coisa: pisar num alvo só. É um ataque natural da ficha, como uma garra ou uma mordida.

### Recarga: o Preparo que não anda

A Recarga é o espelho da Investida. Na Investida, você gasta o Preparo **correndo**. Para recarregar uma besta, você gasta o Preparo **parado**, porque não há outro jeito de girar a manivela.

<p class="formula">Arma com <strong>recarga</strong> (as três bestas): durante o Preparo você <strong>não se desloca</strong>, e isso inclui o primeiro Tick de graça</p>

É a única arma do jogo que perde o passo grátis. O arqueiro recua e dispara; o besteiro planta os pés e conta os Ticks. O tiro continua saindo no Tick do Golpe, como em toda arma de tiro: o que a besta perde é o passo, não o disparo. Na versão simplificada, o tiro já foi rolado na declaração; o Preparo só marca a guarda aberta.

O preço é grande porque o ciclo é grande. A **Besta Grande** custa **15 Ticks**, e o Preparo dela é de **doze Ticks**: são doze Ticks de manivela, imóvel, com a Defesa em **−2** o tempo todo (o mesmo −2 de qualquer Preparo: ele não cresce, mas também não alivia), e só então o virote sai (na versão simplificada ele já foi rolado na declaração, e esses Ticks só marcam a guarda aberta). É exatamente a vulnerabilidade que o **pavês** existe para cobrir, e é por isso que o livro chama o pavês de parede portátil do besteiro.

<div class="callout exemplo"><span class="lbl">Exemplo</span>Bram, de Besta Média (Velocidade 12), declara o tiro no Tick 0. Ele fica dos Ticks 0 ao 8 em Preparo, sem sair do lugar, e no Tick 9 em Golpe rola o tiro, com a guarda em −4, e os Ticks 10 e 11 são de Recuperação. Um espadachim de espada longa (Velocidade 6) atravessa esse mesmo intervalo golpeando duas vezes, e andando nos dois. Se Bram precisar sair do caminho de uma investida no Tick 7, a saída é a mesma de qualquer um pego no meio de um Preparo: o desvio de emergência, a 1 Tick por metro, fora da vez.</div>

<p class="muted">Mexer-se durante a recarga é desistir dela: os Ticks de manivela já girados se perdem (ver <em>Desistir no Preparo</em>, em <em>Dois sistemas de tempo</em>). O Grid trava o passo da besta no Preparo, inclusive no primeiro Tick de graça, e diz por quê: para andar, a peça desiste da recarga primeiro, e então anda.</p>

### Salto (Velocidade 3)

O Salto é um impulso único. **Uma vez iniciado, não pode ser interrompido.** Há três alcances, conforme a direção e o impulso:

| Salto | Alcance | Fórmula |
|---|---|---|
| **Vertical** | altura, em cm | (Força × 20) + (Atletismo × 10) + (Destreza × 4) + 50 por Centelha |
| **Horizontal (parado)** | distância, em m | (Força + Atletismo + Centelha) ÷ 2 |
| **Horizontal (correndo)** | distância, em m | Velocidade atual + (Atletismo ÷ 2) + Centelha |

<p class="muted">No salto correndo, <strong>Velocidade atual</strong> é a sua velocidade no instante do impulso: Arranque se você corre há ≤3 Ticks, Corrida depois (na ficha, supõe-se corrida plena). O <strong>Salto</strong> é a explosão de força do corpo: a Força lança, o Atletismo controla, a Destreza ajusta, e a Centelha rompe os limites mortais, do pulo humano ao salto lendário.</p>

## Vantagem tática: posição e número

Posição, cobertura e postura mudam o combate sem mudar suas fichas. As três ajustam o **valor passivo da Defesa do alvo**. Positivo torna o alvo mais difícil de acertar; negativo, mais fácil. Use o **grau menor (±2)** para vantagens comuns e o **maior (±4)** para situações marcantes.

| Situação | Defesa do alvo |
|---|:---:|
| Cobertura parcial (parapeito, aliado à frente) | **+2** |
| Cobertura pesada (só cabeça/braço expostos, seteira) | **+4** |
| Defesa total (abre mão do ataque) | **+4** |
| Alvo errático (movimento imprevisível), à distância | **+2** |
| Atacante em terreno alto | **−2** |
| Alvo caído, atacado **corpo a corpo** | **−2** |
| Alvo caído, atacado **à distância** | **+2** |
| Flanco ou pelas costas | **−2** |

<p class="muted"><strong>Terreno alto inclui quem voa acima do alvo:</strong> quando o atacante voa acima de quem está no chão, o alvo sofre −2 na Defesa contra esse ataque. O Mestre diz se há altura e se a posição vale; ver <a href="/centelha-rpg/regras/acoes-corpo-e-movimento#voar">Voar</a>.</p>

<p class="muted">O <strong>aliado à frente</strong> da cobertura parcial só tapa o alvo: ninguém leva o golpe. Quem entra na frente de um golpe e o leva <em>se interpõe</em> (ver <em>Três fases: o que se faz no Preparo e na Recuperação</em>).</p>

<p class="muted">O <strong>Mirar</strong> não é modificador da Defesa: ele compra Acerto com Preparo, em <em>Preparo, Golpe e Recuperação</em>, mais acima.</p>

<p class="muted">A <strong>postura agressiva</strong> é a exceção que mexe nos dois lados: você baixa <strong>−2</strong> a sua própria Defesa até a próxima ação em troca de <strong>+2</strong> no seu ataque. Os modificadores desta tabela, a condição, a tabela de restrição e a Guarda sob pressão (adiante) <strong>se somam todos na mesma Defesa</strong>. <strong>Os bônus têm teto, as penalidades não:</strong> os bônus de Defesa (cobertura, Defesa total, alvo errático, caído à distância, a defesa reflexiva de Proeza e as resistências à magia e à mente das criaturas, em <a href="/centelha-rpg/regras/poderes-das-criaturas">Os Poderes das Criaturas</a>) somam no máximo <strong>+6</strong>, e as penalidades <strong>não têm teto nenhum</strong>. O piso é um só: a Defesa <strong>nunca fica abaixo de 0</strong>.</p>

<p class="formula">Cobertura total (sem nenhuma linha de visão) não pode ser alvejada; primeiro é preciso flanquear ou destruir o anteparo.</p>

### Quando a Defesa zera, e quando o alvo não vê

Sempre que o personagem **não souber do ataque** ou **não tiver como se defender**, a Defesa correspondente é **zerada**: basta um total de 1 para acertar. Um ataque **imbloqueável** zera só o Bloqueio, um **inesquivável** zera só a Esquiva, e os dois juntos zeram tudo. Quem se mexe e **vê o ataque** tem a Defesa normal.

| Situação | Esquiva | Bloqueio |
|---|:---:|:---:|
| **Surpreso** (não sabe do ataque) | 0 | 0 |
| **Totalmente imobilizado** (amarrado, soterrado) | 0 | 0 |
| **Dormindo** ou **Inconsciente** | 0 | 0 |
| **Cego, vendado ou no escuro total**, sabendo que vai ser atacado | −4 | −8 |

Cego sem saber do ataque vale como surpreso. A penumbra fica sem regra, a critério do Mestre. **Saber que vai ser atacado** se decide numa jogada: o atacante rola **Furtividade** contra a **Percepção Passiva** do defendido ([Furtividade e engano](/regras/acoes-sentidos-e-engano#furtividade-e-engano)), e o atacante invisível usa o mesmo teste.

**O sinal do golpe não pede jogada.** Todo ataque tem Preparo, e perceber que alguém prepara um, no meio do combate sobretudo, não exige teste: é o que a cena mostra. A Finta dificulta a defesa de um golpe, mas não esconde que o ataque existe. O ataque surpresa pega o alvo desprevenido, mas do Tick do Golpe em diante todos, o alvo inclusive, notam que houve um ataque.

**Golpe na brecha.** Pegar alguém surpreso ou cercado já é vantagem para todos, na Defesa dele. Dano a mais é coisa de especialista: só quem tem a Proeza ou o poder escrito na ficha soma **+1d6 de dano** no primeiro golpe que fere um alvo Surpreso ou Flanqueado, uma vez por ação.

### Golpe Velado

O **Golpe Velado** é o ataque feito de modo que ninguém em volta perceba, às vezes nem o alvo. A surpresa comum esconde o ataque só do alvo; o Golpe Velado o esconde de todos. É coisa de especialista contra gente menos atenta, não contra iguais.

**A jogada** é Compostura + Furtividade; a descrição da ação pode trocar a Habilidade, como em qualquer jogada do livro (normalmente Prestidigitação). A arma cobra uma **penalidade** nessa jogada:

| Arma | Penalidade |
|---|:---:|
| Desarmado (Punhos), e armas que o Mestre julgar feitas para matar sem ser vistas (agulha, lâmina oculta) | **0** |
| Classe Leve (adaga, espada curta, florete) | **−2** |
| Classe Média (espada longa, martelo) e Besta Pequena | **−4** |
| Arremesso leve (Shuriken, Mini-faca, Kunai) | **−4** |
| Classe Pesada (montante, martelo de guerra, machado pesado) | **−6** |
| Arremesso médio (Adaga de Arremesso, Plumbata) | **−6** |
| Hastes (média e de Guerra, como a Foice Grande), Arco Curto e Funda | **−8** |
| Arremesso pesado (Machado de Arremesso, Azagaia, Pilum) | **−8** |
| Arco Longo e Composto, Besta Média e Besta Grande | **−10** |

**A Dificuldade.** Cada pessoa com ângulo para ver o golpe, o alvo incluído, tem uma Dificuldade = 3 × (Percepção + Prontidão) + 2 × o menor entre a Centelha e a Prontidão. Até 5 pessoas, vale a maior; de 6 em diante, vale a média de quem está em volta, arredondada para cima. **A atenção** da cena soma em tudo o que se compara, na Dificuldade e na Percepção Passiva: ambiente tranquilo, +0; até +6 em situações de muita atenção (território muito perigoso). Quem tem a Técnica [Sentidos Apurados](/caminhos/olho-agucado#sentidos-apurados) (+3) ou a [Percepção Aguçada](/caminhos/olho-agucado#percepcao-agucada) (+4) soma esse bônus uma vez na própria Dificuldade, como bônus fixo, além de já somá-lo na Percepção Passiva.

**O preço no ataque.** O Golpe Velado custa **−2 no Acerto** e **−1d6 no Dano**. Antes de rolar, quem ataca pode aceitar **−1d6 a mais** no Dano. Cada −1d6 a mais tira 2 da penalidade da arma, até 0. (Com a espada, −4: aceitando −2d6 a mais a penalidade zera, e o golpe sai com −3d6 no Dano.)

**Mirar.** Dá para mirar o Golpe Velado ([Mirar](#mirar-mais-preparo-mais-acerto)), mas cada Tick de Preparo a mais soma **+2 na Dificuldade**: o gesto fica mais tempo à vista.

**O resultado**, pelo total da jogada:

- **Supera a Dificuldade:** o ataque é surpresa e não gera iniciativa de imediato.
- **Não supera a Dificuldade, mas supera a Percepção Passiva do alvo:** ainda é surpresa, mas o ataque gera iniciativa assim que for resolvido.
- **Não supera a Percepção Passiva do alvo (ou do grupo):** rolam iniciativa todos que notaram a Preparação do ataque.

<div class="callout exemplo"><span class="lbl">Exemplo</span>Uma assassina competente (Compostura 3, Furtividade 3, Centelha 2) apunhala um mercador numa feira tranquila (atenção +0). Ele e dois guardas estão de frente para ela, e o maior é um guarda com Percepção 2, Prontidão 2 e sem Centelha: Dificuldade 3 × 4 = <strong>12</strong>. Compostura + Furtividade dá 6, ou <strong>3d6</strong>; a Centelha soma 2 × mín(2, 3) = <strong>+4</strong>; a adaga cobra <strong>−2</strong>. Ela rola 3d6 + 4 − 2, média 12,5: supera a Dificuldade por pouco. Se passar, é surpresa e ninguém rola iniciativa, e a adaga fere com −1d6 no Dano.</div>

### Restrição de corpo e de lugar

Para o Mestre. O corpo preso ou o lugar apertado tiram da Esquiva e do Bloqueio, e **só a parte presa conta**: quem tem uma perna presa perde Esquiva e conserva o Bloqueio dos braços.

| Restrição | Exemplo | Esquiva | Bloqueio |
|---|---|:---:|:---:|
| **Corpo, leve** | pé enroscado, lama funda | −2 | 0 |
| **Corpo, parcial nas pernas** | uma perna presa; Preso por boleadeira ou por Arte de prender | −4 | 0 |
| **Corpo, parcial nos braços** | um braço preso, arma travada | 0 | −4 |
| **Corpo, grave** | preso pela cintura; Agarrado (só contra quem está de fora) | −8 | −4 |
| **Corpo, total** | amarrado, soterrado; Imobilizado | zerada | zerado |
| **Lugar: pouco espaço** | corredor estreito, entre galhos, túnel | −2 | −4 |
| **Lugar: sem equilíbrio** | corda bamba, telhado inclinado, convés no temporal | −4 | −2 |

No Total, as Defesas zeradas são a Esquiva e o Bloqueio, e **não** a Defesa de agarrão. Em pouco espaço o escudo **perde o bônus**: ele não está *apto* (ver *Projéteis rápidos: só Esquiva ou escudo*). Quem está Preso (parcial nas pernas) não se desloca, mas age, e a Rede tem regra própria, em Armas & Armaduras. **Alguns estados se substituem em vez de se somar**, pela regra de [Quando as condições se juntam](/regras/condicoes#quando-as-condicoes-se-juntam) (Condições): quem está Caído, por exemplo, não está também "sem equilíbrio" só porque a tabela tem as duas linhas: os dois são da mesma família, o equilíbrio do corpo, e não somam.

### Golpes no mesmo instante

Quando dois golpes caem no **mesmo Tick**, os dois atacantes estão abertos ao mesmo tempo. Cada um ataca contra a guarda comprometida do outro. A escada se lê pela **agenda**. A ordem em que a mesa resolve ou narra as jogadas não muda essa leitura.

<div class="callout exemplo"><span class="lbl">Exemplo</span>Duas adagas (Preparo 1) declaradas no <strong>Tick 3</strong> golpeiam no <strong>Tick 4</strong> (a conta é a do P/G/R, em que o golpe sai no Tick do Golpe). As duas golpeiam nesse instante, então as duas estão em <strong>−4</strong>: cada uma ataca uma Defesa aberta. Se uma delas fosse uma espada longa (Preparo 2) declarada no <strong>Tick 2</strong>, o Golpe dela também cairia no 4, e o golpe rola ali: no Tick 4 a guarda dela estaria em −4, a mesma das adagas. Na versão simplificada ela rolaria no 2, contra a guarda que a adaga tinha então, e o Tick 4 só marcaria a Defesa dela.</div>

<p class="muted">Vale a pena dizer por que a regra é essa: se a guarda de quem ainda não narrou a jogada contasse como inteira, a jogada certa seria sempre <em>deixar o outro atacar primeiro</em>, e a vantagem de ter rolado bem na Iniciativa se voltaria contra quem a ganhou.</p>

O Tick é um instante só. Tudo o que sai no mesmo Tick é lido como o mundo estava quando as declarações terminaram: o ferimento, a condição, a queda, a posição e a Guarda sob pressão que nascem no Tick só valem do Tick seguinte em diante. Quem é derrubado ou morto num Tick ainda dá o golpe que saía naquele Tick (a morte dos dois é possível), e o que estava agendado para depois morre com ele. As exceções são as que o capítulo já escreve: a interposição e o desvio de área no Tick do Golpe, em que a dependência vence a ordem. A versão simplificada não muda, porque nela tudo resolve na declaração.

### Tamanho: o grande é fácil de acertar, o pequeno é difícil

O tamanho conta na **jogada de acerto** dos **ataques físicos**: cada **categoria de tamanho** de diferença (Minúsculo · Miúdo · Pequeno · Médio · Grande · Enorme · Imenso · Colossal) soma **+3**, **sem teto**. O corpo a corpo e a distância fazem a conta de jeitos diferentes:

- **Corpo a corpo: só o menor ganha.** Quem é menor que o alvo soma **+3 por categoria** de diferença contra ele. Quem é igual ou maior ataca **sem penalidade** e sem bônus. O motivo é de jogo: as criaturas grandes devem ser temidas pelas menores.
- **À distância, relativo nos dois sentidos.** Qualquer ataque à distância (arremesso, projétil, arco, besta, ataque mágico e Artes físicas à distância) segue a regra do tiro: alvo **maior** que quem ataca, **+3 por categoria**; alvo **menor**, **−3 por categoria**.

| Alvo, comparado a quem ataca | Corpo a corpo | À distância |
|---|:---:|:---:|
| **Maior** em *n* categorias | **+3 × n** | **+3 × n** |
| **Do mesmo tamanho** | 0 | 0 |
| **Menor** em *n* categorias | **0** | **−3 × n** |

Sem teto quer dizer sem teto: um Miúdo que ataca um Colossal soma **+18**, de perto ou de longe. O Colossal que bate no Miúdo de perto rola sem penalidade, e o que o atinge de longe (uma Arte, um arremesso) tem **−18**.

Atirar num Colossal **muito longe** continua difícil: o tamanho não escala a Efetiva (a distância em que a pontaria cai), entra só como bônus fixo no acerto.

Isso é **só no acerto**: não muda a Defesa passiva do alvo, não é modificador de Defesa (então fica fora do teto de +6 dos bônus de Defesa), e não se aplica a ataques **Sociais** ou **Mentais**, nem a Artes de **área** sem rolagem de ataque. Acertar o gigante fica fácil, e feri-lo é outra conta: a Vida dele sobe com a massa (ver [Vida, Ferimentos & Cura](/regras/vida-ferimentos-cura)), e a pele pode dar Couraça (ver *Couraça*).

<div class="callout regra"><span class="lbl">Nota ao Mestre</span>O tamanho não dá Defesa a ninguém. Quando duas criaturas maiores que Médio lutam <strong>entre si</strong>, o Mestre pode aumentar a Defesa delas.</div>

**Duas posturas, dois Tamanhos.** Algumas criaturas mudam de Tamanho pela postura: a águia gigante é maior de asas abertas que pousada; o polvo, maior com os braços estendidos. Vale sempre o Tamanho da postura atual. Abrir as asas para voar e fechá-las ao pousar fazem parte do movimento e não custam nada; qualquer outra troca de postura custa 1 Tick e vale até ser desfeita.

**O Tamanho do enxame.** Uma porção de enxame que enche o espaço de uma criatura Média conta como **Médio** para atacar e para ser atacado. Isso vale qualquer que seja o tamanho de cada bicho. O tamanho do indivíduo só diz onde o enxame cabe e por onde passa.

**Ferir um enxame.** A ficha diz se arma comum fere o enxame: uma espada mata ratos, mas não mosquitos. Quando fere, cada golpe atinge uma porção do enxame, do tamanho de um Médio. Um ataque de área aplica o dano inteiro a cada porção de enxame que cobre, sem dividir. Fogo, fumaça, água e Artes de área são as ferramentas contra o enxame que a arma não alcança.

**Dentro do enxame.** Ninguém se esquiva de mil picadas. Quem começa uma ação dentro do espaço ocupado pelo enxame sofre o dano de pulso da ficha, sem jogada de ataque, no máximo uma vez a cada 6 Ticks. A Absorção vale, e o veneno entra se o pulso causar ao menos 1 PV. Como em toda área, a saída é sair.

### Pressão: muitos contra um

Cada inimigo extra desgasta a sua guarda, e cada golpe que **você** desfere também.

<div class="callout regra"><span class="lbl">Guarda sob pressão</span>Cada ataque que você <strong>faz ou recebe</strong> reduz sua <strong>Esquiva e Bloqueio em −2</strong> (cada golpe de uma Rajada e cada Manobra é um ataque), e o efeito <strong>acumula até a sua próxima ação</strong>: quando você age, a guarda se refaz e o acúmulo zera. <strong>O golpe não desconta a si mesmo:</strong> o primeiro ataque recebido bate na Defesa cheia, e o segundo já pega −2, desde que não caia no mesmo Tick: a Guarda sob pressão que nasce num Tick só vale do Tick seguinte em diante. <strong>Sem teto:</strong> ninguém desvia de uma dúzia de golpes. Atacar te expõe (e atacar com as <strong>duas mãos</strong>, o dobro); ser cercado te expõe muito mais. Um único oponente brilhante resiste a alguns fracos, mas a maré da multidão acaba furando qualquer guarda.</div>

Na regra básica, o tiro com tempo de voo conta como **recebido** no Tick da **chegada** (ver *Distância e tempo de voo*), e não no do Golpe.

A posição fecha o cerco: quem ataca pelo **flanco ou pelas costas** ganha o **−2 na Defesa** do alvo, porque ele não pode voltar a melhor guarda contra todos ao mesmo tempo. Vale em **todo ataque com jogada** (corpo a corpo, tiro, arremesso). Fora do tabuleiro, os jogadores **descrevem a posição** para tentar ganhar a vantagem. **O Mestre diz se é flanco ou costas** e aprova a descrição. A ficha da criatura diz quem **não pode ser flanqueado** (com o motivo na descrição); quem decide é o Mestre. Dois inimigos coordenados (um prendendo a frente, outro contornando) combinam a penalidade de pressão com a de flanco: é assim que o número vira vantagem tática, e não só mais dados.

### Regra de Horda

Quando muitos capangas iguais avançam juntos, não role um por um: trate o bando como **um só esquadrão**. O tamanho do esquadrão vira **Magnitude**. Cada degrau exige cerca do **dobro** de gente:

<div class="table-wrap">

| Membros | 2–3 | 4–7 | 8–15 | 16–31 | 32–63 | 64–127 |
|---|:---:|:---:|:---:|:---:|:---:|:---:|
| **Magnitude** | 1 | 2 | 3 | 4 | 5 | 6 |

</div>

- **Ataque**: o esquadrão faz **um ataque por inimigo engajado, até Magnitude + 1, a cada 6 Ticks** (o teto é a frente de combate: só cabe tanta gente em volta). Contra um alvo só, os golpes **concentram numa rolagem**: é um ataque só, e o peso dos outros já está nos dados de Magnitude; contra vários, **espalham-se** um por inimigo. Cada ataque rola o pool de um capanga **+ Magnitude d6 no acerto e + Magnitude d6 no dano** (o enxame que conecta cai todo em cima). O esquadrão **não** aplica a penalidade de guarda da Pressão; sua ameaça já é a chuva de dados.
- **Modos**: os ataques podem misturar **Impacto / Corte / Perfuração** e **corpo a corpo ou à distância**. Um esquadrão **híbrido** o bastante (armas variadas) ataca sempre pelo **modo de menor Absorção do alvo**, achando a brecha na guarda.
- **Defesa**, a de um capanga **−2**: multidão amontoada é alvo fácil.
- **Baixas**: o esquadrão tem **PV = nº de membros × o PV-de-horda do capanga** (Comum **5**, Treinado **10**, Elite **15**). Na horda o capanga perde o **piso de durabilidade de 25** (o 25 fixo da fórmula do PV, em [Vida, Ferimentos & Cura](/regras/vida-ferimentos-cura)), que protege só heróis e NPCs nomeados. O dano que você causa **acumula**; cada vez que o dano acumulado completa mais um PV-de-horda, **cai um membro**: um golpe pesado derruba vários de uma vez. Conforme caem, a **Magnitude desce em degraus**, até sobrar um (Magnitude 0), que volta a ser um NPC comum. Ataques em **área** batem direto no PV do esquadrão.

Na prática, um lutador resistente abre caminho por ~**20 Comuns**, ~**8 Treinados** ou ~**5 Elites** antes de correr risco real, mas uma maré de **30 ou 40** afoga até ele. É o pilar do sistema: um herói vence vários fracos e, ainda assim, **perde para a multidão**.

<p class="muted">Uma sugestão, não um gatilho automático: a partir de <strong>2 capangas por personagem do grupo</strong>, considere tratar o bando como Horda em vez de rolar um por um. É o Mestre quem decide, cena a cena, se aquele número de inimigos já pesa o bastante para valer a simplificação.</p>

<div class="callout exemplo"><span class="lbl">Exemplo</span>Sora encara <strong>20 recrutas</strong> (Comuns). Magnitude <strong>4</strong>: o PV do esquadrão é 20 × 5 = <strong>100</strong>, e o ataque deles é <strong>1d6 + 4d6</strong> no acerto e <strong>+4d6</strong> no dano. No 1º golpe Sora rola o montante e causa 19 de dano: 19 ÷ 5 = <strong>3 baixas</strong> (sobram 4 acumulados). Restam 17: ainda Magnitude 4. Ela ceifa ~4–5 a cada 6 Ticks; ao chegar a 15 membros a Magnitude cai para 3 e a horda morde menos.</div>

## Técnicas em combate: tempo e combos

As Técnicas das Proezas entram na luta por **dois medidores independentes**: a **Energia** é o combustível da *cena* (quanto você ainda tem no tanque); os **Ticks** são o custo do *momento* (quanto tempo o poder rouba da sua linha do tempo). Decidir entre os dois ("gasto tempo agora ou guardo o tanque?") é metade da tática.

| Tipo de Técnica | Ticks | Como entra |
|---|:---:|---|
| **Passiva** | 0 | Sempre ligada. Não custa nada, não ocupa a sua vez. |
| **Reflexiva** | 0 | Dispara *fora da sua vez*, em reação (aparar, esquivar, contra-atacar). Paga Energia; **só 1 por gatilho**. |
| **Ativa suplementar** | +0 | Turbina uma ação que você já vai fazer (*"seu golpe ganha +2d6"*). Dobra junto com o ataque; você só paga a Energia. |
| **Ativa independente** | própria | A Técnica **é** a ação (um deslocamento, um grito em área). Custa Velocidade pelo nível: **5** (níveis 1–3), **6** (nível 4), **7** (níveis 5–6). |

A Técnica reflexiva de Defesa se declara depois que o golpe é visto e antes de o atacante rolar, e soma ao número fixo da Defesa. No P/G/R, isso é do Preparo do atacante até o Tick do Golpe; na versão simplificada, que rola ao declarar, é junto da declaração do golpe. Na Rajada, decide-se golpe a golpe; no tiro com tempo de voo, antes do Golpe; contra ataque surpresa e contra o Golpe Velado não há o que ver, e a Técnica não se declara.

### Combos: concentrar num golpe só

Numa única ação, você pode **empilhar várias Técnicas suplementares** sobre o mesmo golpe. Cada acréscimo aumenta o custo. A **k-ésima** Técnica somada à ação cobra uma **sobretaxa de +(k−1) de Energia** (a 2ª custa +1, a 3ª +2, a 4ª +3…).

<p class="formula">Separado: golpe A com Téc. X (custo X) + golpe B com Téc. Y (custo Y) = X + Y, em duas ações.<br>Combo: um golpe com X e Y juntos = X + Y + 1, numa ação só.</p>

Combinar é **mais caro em Energia**, mas economiza **Ticks** e concentra os efeitos: mais Margem, um único impacto demolidor em vez de dois mornos. O teto é o seu bolso: a Energia (metade arredondada para baixo de Vigor + Compostura + Raciocínio + Vontade, mais duas vezes a Centelha) é que diz até onde o combo vai, e é por isso que a Centelha mais alta comba mais fundo. Cada Técnica diz o seu próprio custo, o que torna combos de elite raros e climáticos.

### Posturas sustentadas

Algumas ativas são **guardas que você assume**. Você paga a Energia **uma vez**, e a postura dura a **cena** inteira. Você mantém até **Centelha** posturas ao mesmo tempo. Largá-las é de graça. É o lutador que "entra em sua forma" e luta a refrega inteira sob ela.

### Empilhar Proezas: o que não soma

Proezas dão bônus, e bônus que se somam sem limite quebram o combate. Cinco travas mantêm o número no lugar:

- **Absorção de Proeza** não soma entre passivas: vale a **maior** de cada tipo de dano (Impacto, Corte, Perfuração). A Absorção de uma Técnica reflexiva (como Tensionar) entra por cima só naquele golpe. A de uma Técnica ativa (Casca Grossa, Carne de Granito, Pele Adamantina) vale enquanto ela durar e substitui o que as passivas dão: a Absorção não soma. A Absorção de Proeza soma normalmente com a da **armadura** e com a **natural** (Vigor/Centelha).
- **Defesa reflexiva** de Proeza (Aparar, Reflexos de Vento, Voz Calma, +3) conta para o **teto de +6** dos bônus de Defesa: não empilha além disso com cobertura e Defesa total.
- **Ação extra** não acumula: no máximo **uma ação extra a cada 6 Ticks**, não importa de quantas fontes (Proeza ou Arte). Os vários "aja de novo" não se somam.
- **Ignorar a Absorção da armadura** (Punho que Parte Pedra, Esmagar) afeta só a parte da **armadura**; a Absorção **natural** do alvo continua valendo.
- **Iniciativa** de Proeza não soma entre Técnicas: vale o **maior** bônus.

**Ação mental** é a que não move o corpo nem pede fala: lembrar, calcular, decidir, ler a situação. Cada Técnica que fala em ação mental, em desconto de Ticks ou em ação extra diz em qual dessas três ela cai. Só a ação extra conta na cota de uma a cada 6 Ticks.
