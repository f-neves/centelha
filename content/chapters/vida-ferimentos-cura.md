---
ordem: 6
numeral: "IV"
titulo: "Vida, Ferimentos & Cura"
resumo: "Pontos de Vida, limiares de ferimento, queda, morte e recuperação."
---

Os **Pontos de Vida** medem o quanto você suporta antes de cair. Heróis aguentam o tranco. O combate não começa com a morte à espreita a cada golpe, a não ser que a diferença de poder seja gritante.

Quando você sofre dano, você o **marca** na sua folha. O dano é o que sobra do golpe depois da **Absorção**. A Absorção é o número que reduz cada dano antes de virar ferimento, salvo o golpe na Fraqueza, que a ignora. Ela soma a da armadura com a natural do corpo, como detalha [Dano e Armadura](/regras/combate#dano-e-armadura).

A Vida é uma só, e todo dano desconta dela, com as mesmas penalidades. O que muda é a **marca** que cada dano deixa: **não letal**, **letal** ou **agravado**. A marca decide o quanto você aguenta abaixo de zero e quanto tempo a ferida leva para fechar (ver [Os três tipos de dano](#os-três-tipos-de-dano)).

O descanso, a Habilidade Cura e a magia fecham o não letal e o letal, e o **não letal fecha primeiro**. O dano **agravado** vem de um golpe que acerta a Fraqueza de uma criatura ou do Efeito Marca do Fim, que torna agravado todo dano que o alvo sofre enquanto estiver marcado. Esse dano não fecha com descanso nem com a Habilidade Cura, só com tratamento específico ou com a Arte de Cura (ver [Fraqueza e resistência](/artes/regras)). Se o mesmo tipo for a fraqueza da regeneração da criatura, vale a [Regeneração](/regras/poderes-das-criaturas#regeneração), e o dano não é agravado.

O tipo do golpe importa, e importa **antes**. É ele que escolhe a Absorção com que a sua armadura resiste. A Placa Completa absorve 8 de Corte e 4 de Impacto, então o malho contra placa continua sendo a via que era. Depois da Absorção, o tipo só decide a marca.

## Os três tipos de dano

| Marca | De onde vem | Como fecha |
|---|---|---|
| **Não letal** | Impacto (soco, bastão, maça, martelo) e som | primeiro, e com o dobro da velocidade |
| **Letal** | Cortante, Perfurante, fogo, frio, raio, ácido, veneno, luz e sombra | depois do não letal |
| **Agravado** | a Fraqueza da criatura e o Efeito Marca do Fim | só com tratamento específico ou com a Arte de Cura |

**O mais grave empurra o mais leve.** O agravado ocupa a Vida primeiro, depois o letal, e por último o não letal. Um dano novo entra no lugar dele e empurra para baixo o que for mais leve. Nada se transforma: quem levou 20 pontos não letais continua com 20 pontos não letais para curar.

**A cura vem de baixo para cima:** fecha primeiro o não letal, depois o letal. O agravado se cura à parte, e pode ser curado antes dos outros por um poder que o alcance.

**O Impacto que fere de verdade.** A queda alta, o esmagamento e o golpe de uma criatura gigante são de Impacto, usam a Absorção de Impacto e causam dano **letal**.

**Terra, gelo e água** seguem a forma do golpe. O que perfura ou corta é **letal**: o projétil, a lasca e a lâmina de pedra ou de gelo. O que só bate é **não letal**: a marreta de pedra e o jato de água. A aura de gelo, o Sopro do Norte e o Maremoto são sempre letais. A Arma Elemental segue o golpe da arma, e os muros de terra e de gelo só bloqueiam.

<div class="callout exemplo"><span class="lbl">Exemplo</span>Um guarda de <strong>PV 30</strong> tem 20 pontos não letais e 5 letais: restam 5 PV. Uma espada causa mais 10 letais. Agora são 15 letais, que empurram os 20 não letais para baixo, e a Vida dele é <strong>−5</strong>. Os 5 pontos abaixo de zero são não letais: ele está <strong>Desacordado</strong>.</div>

## Pontos de Vida

<p class="formula">PV = 25 + (Vigor × 3)</p>

Essa é a Vida de quem pesa **de 35 a 220 kg**, como os humanoides.

A Vida da **criatura** vem da **massa**, e não do tamanho. Mesmo com o mesmo Vigor, quem pesa mais aguenta mais e quem pesa menos aguenta bem menos. A base sobe com a massa, e o multiplicador do Vigor também, até × 5. Um urso de 400 kg com Vigor 5 tem 30 + 5 × 4 = 50 PV. Um elfo de 55 kg com o mesmo Vigor tem 40.

| Massa | PV | Com Vigor 3 | Zona de transição |
|---|---|---|---|
| até 100 g | 1 | 1 | 70 a 130 g |
| 100 g a 1 kg | Vigor | 3 | 0,7 a 1,3 kg |
| 1 a 4 kg | 5 + (Vigor ÷ 2, para baixo) | 6 | 3 a 5 kg |
| 4 a 8 kg | 10 + Vigor | 13 | 6,4 a 9,6 kg |
| 8 a 15 kg | 15 + Vigor | 18 | 12 a 18 kg |
| 15 a 35 kg | 20 + (Vigor × 2) | 26 | 28 a 42 kg |
| 35 a 220 kg | 25 + (Vigor × 3) | 34 | 187 a 253 kg |
| 220 kg a 1,8 t | 30 + (Vigor × 4) | 42 | 1,62 a 1,98 t |
| 1,8 a 14 t | 35 + (Vigor × 5) | 50 | 12,6 a 15,4 t |
| 14 a 110 t | 40 + (Vigor × 5) | 55 | 104,5 a 115,5 t |
| acima de 110 t | 45 + (Vigor × 5) | 60 | |

Na **zona de transição**, perto de um corte, a ficha da criatura escolhe a linha pelo corpo (o robusto sobe, o frágil desce) e diz por quê. Criaturas sem massa de verdade (um elemental, um fantasma, uma geleia) usam o volume no lugar da massa.

Esta tabela é só da Vida. As Manobras e o Bloqueio usam sete faixas de massa (ver [Combate](/regras/combate#massa-nas-manobras)).

**O personagem é a exceção: a Vida dele sai do Tamanho da raça**, e não da massa. O gnomo e o halfling, que são Pequenos, usam a linha de 15 a 35 kg (20 + Vigor × 2). As outras raças, que são Médias, usam a de 35 a 220 kg (25 + Vigor × 3). O orc e o meio-orc somam a Vitalidade por cima.

Vale qualquer que seja a massa que o jogador escreve na ficha. Um elfo de 25 kg continua Médio, e um orc de 500 kg também. A massa padrão de cada raça cai nessa mesma linha (ver [Raças](/regras/racas)), então, na massa padrão, as duas contas dão o mesmo número (sem contar a Vitalidade do orc e do meio-orc).

A sua **Vida restante** é o PV máximo menos o dano total marcado. É a porcentagem dela que diz em que estado você está, na tabela abaixo.

<div class="callout exemplo"><span class="lbl">Exemplo</span>Bram, um dos personagens dos exemplos deste livro, tem <strong>PV 34</strong>. Numa briga feia, leva <strong>28</strong> de dano somado (malho, lâmina e uma queda). Restam <strong>6 PV</strong> (17% → <strong>Grave</strong>). Está mal, mas ainda de pé, e o chão dele é longe. Cai em <strong>0</strong> e só morre em <strong>−17</strong>, que é metade do seu PV máximo abaixo do zero, ou mais longe ainda, porque parte do dano é não letal.</div>

## Limiares de Ferimento

Conforme a Vida restante cai, a dor cobra seu preço nas **ações físicas** e na **Defesa Física**. Ações físicas são as que rolam Força, Destreza ou Vigor. A Defesa Física é o valor fixo que um ataque precisa superar para acertar o corpo, no [Cap. XI](/regras/defesas).

O **ataque à distância** também sofre, mesmo rolando Percepção. É a única rolagem de Percepção que a dor alcança, porque o arco e a besta pedem o corpo firme. Social e mental não sentem nenhum dos quatro graus abaixo. Um personagem Crítico ainda pensa e convence direito, só não corre nem briga direito.

| Vida restante | Estado | Ações físicas | Defesa Física |
|---|---|---|---|
| 61–100% | Saudável | nenhuma | nenhuma |
| 31–60% | Machucado | −2 | −2 |
| 11–30% | Grave | −1d6 | −4 |
| 1–10% | Crítico | −2d6 | −8 |
| ≤ 0% | Desacordado ou Incapacitado | normalmente Inconsciente, fora da briga | — |

A porcentagem é a Vida restante sobre o PV máximo, **arredondada para baixo**. Com PV 43 e 26 de Vida, 60,47% conta como 60%, e o estado é Machucado. Com Vida acima de 0, ela nunca fica abaixo de 1%, que é Crítico.

Quando uma Técnica ou um poder fala em **degrau** de penalidade de ferimento, é um estado desta tabela. Crítico vira Grave, Grave vira Machucado e Machucado vira Saudável, nas ações físicas e na Defesa Física.

<p class="muted">A tabela para em Crítico, e só uma coisa passa dele sem cair em Incapacitado: a <strong>ressaca do Frenesi</strong> dos orcs e meio-orcs. Cada estado de ressaca além de Crítico soma mais −1d6 na ação física e −4 na Defesa Física, e nunca leva a Incapacitado. O degrau não existe fora dela (ver <a href="/centelha-rpg/regras/racas#frenesi">Frenesi</a>).</p>

**O pool nunca desce abaixo de 1d6**, a mesma trava do Desgaste. O Desgaste é a penalidade que se acumula com a fome, o sono, o veneno e as outras ameaças do capítulo Resistir. Grave e Crítico tiram dado de verdade, mas nunca zeram a ação física por inteiro. O piso vale para quem tinha dado. Quem já rolava zero dados (soma 1, o 2 fixo) continua no 2 fixo. A penalidade não inventa um dado que não existia.

A única exceção é o teste para entrar no [Frenesi](/regras/racas#frenesi): ali a penalidade de ferimento e o ponto de Força de Vontade que o próprio orc aplica para ceder podem zerar a parada.

<div class="callout regra"><span class="lbl">As duas moedas, lado a lado no mesmo degrau</span>O jogo penaliza de dois jeitos. O <strong>ponto</strong> sai do <strong>total</strong> depois que os dados pararam de rolar. O <strong>dado</strong> sai do <strong>pool</strong>, antes de rolar. Nenhuma categoria converte um no outro, mas o Ferimento agora atravessa os dois. <strong>Machucado é ponto</strong> (−2 no total, sem tirar dado da mão). <strong>Grave e Crítico são dado</strong> (−1d6 e −2d6 do pool). É a mesma moeda que até aqui era exclusiva do <strong>Desgaste</strong> (fome, sede, sono, veneno, exaustão, no capítulo <a href="/centelha-rpg/regras/acoes-resistir">Resistir</a>). Um personagem Grave ou Crítico <strong>e</strong> com Desgaste ao mesmo tempo (ferido e envenenado, por exemplo) tem as duas fontes cortando do <strong>mesmo</strong> pool. Elas somam direto, com o piso comum em 1d6.</div>

O teto de 4 é só do Desgaste. O ferimento soma por cima, do mesmo pool, e só o piso de 1d6 segura o personagem: quem está em Desgaste 3 e leva um golpe Grave perde 4d6, e quem tinha dado e fica abaixo do piso rola 1d6. Penalidades de fontes diferentes somam quando todas pesam na ação. O Mestre diz quais pesam. Ferimento, cansaço, veneno, doença, cegueira e as outras somam assim, desde que façam sentido para o que o personagem faz. O Cego, por exemplo, soma por fora, com o mesmo piso.

## Queda e Morte

Quem chega a **0 PV ou menos** cai e desmaia na hora, fora da briga e ainda vivo. O estado depende do que encheu a Vida:

- **Desacordado:** há dano não letal, e o letal e o agravado, sozinhos, não chegam ao PV máximo.
- **Incapacitado:** o letal e o agravado, sozinhos, já chegam ao PV máximo.

Os dois normalmente deixam **Inconsciente**. Esse desmaio não tem teste. Nem a Resistência o evita. As exceções são as Proezas que mantêm de pé ou deixam agir em 0 PV ou menos (Não Vou Cair, Último Suspiro, Não Sentir Dor) e o Mestre.

A Vida não para no zero. Todo dano continua contando, inclusive o não letal, e é abaixo do zero que mora a morte.

<p class="formula">Morre em Vida ≤ −(PV máximo ÷ 2 + dano não letal), até no máximo −PV máximo</p>

Quem só tem dano letal ou agravado morre na metade do PV máximo abaixo do zero. Cada ponto **não letal** marcado afasta a morte em 1 ponto, até o PV máximo inteiro. Uma surra também mata, mas demora o dobro.

| Bram, PV 34 | Morre em |
|---|:---:|
| sem dano não letal | −17 |
| com 5 pontos não letais | −22 |
| com 17 ou mais pontos não letais | −34 |

**Quando a metade não é exata, a Centelha decide para que lado o meio ponto cai**. Quem não tem Centelha arredonda para baixo. Quem tem arredonda para cima. Um **PV 37** sem Centelha e sem dano não letal morre em **−18**. O mesmo **PV 37** de quem tem Centelha morre em **−19**. É um ponto de diferença, e ele fica com quem tem a fagulha.

Essa margem é a razão de a cena existir. Um aliado que caiu não está morto. Alguém pode atravessar o campo, estancar o sangue e trazê-lo de volta. Quem está batendo escolhe se continua batendo nele. **Matar deixa de ser acidente de dado e vira decisão de quem tem a arma na mão**, tomada na mesa, no momento.

## Acordar

<div class="callout regra"><span class="lbl">Em teste</span>Os números desta seção e os da Recuperação estão em teste e podem mudar depois de jogados.</div>

O **Desacordado** não acorda em pouco tempo. Se a Vida dele está abaixo de zero, ele recupera por dia o **dobro do Vigor** em PV não letais, até chegar a **0**. Só então começa a tentar acordar.

Em 0 PV, uma vez por dia, ele testa **Vigor + Resistência**. A Dificuldade começa em **12** e cai **2 por dia**. Quando o total supera a Dificuldade, ele acorda com **1 PV**, em Crítico.

| Dia em 0 PV | 1º | 2º | 3º | 4º | 5º | 6º | 7º |
|---|:---:|:---:|:---:|:---:|:---:|:---:|:---:|
| Dificuldade | 12 | 10 | 8 | 6 | 4 | 2 | acorda |

Uma pessoa comum leva perto de cinco dias, e um aventureiro resistente, perto de três. Quem cuida dele pode fazer o teste do dia no lugar dele, com **Raciocínio + Cura** e a mesma Dificuldade. Qualquer cura de PV que o leve a 1 PV ou mais o acorda na hora.

O Desacordado não usa Tratar. Se o letal e o agravado chegarem ao PV máximo, ele passa a Incapacitado, e valem as regras de [Tratar](#tratar).

## Sangramento e Estabilização

Nem todo ferimento para de doer quando o golpe termina. O **Sangramento** representa feridas abertas que continuam drenando vida. A cada **6 [Ticks](/regras/combate#a-linha-do-tempo-ticks-velocidade-e-iniciativa) desde o ferimento**, um Sangramento **N** causa **N de dano**, que já passa direto pela Absorção. O relógio é de cada um, e não da mesa. Quem levou duas feridas em momentos diferentes sangra por dois contadores desalinhados.

O Sangramento é lento de propósito: há tempo de reagir antes que mate.

Há duas formas de começar a sangrar:

- **Ferimento muito grave.** Cair ao estado **Grave** (ou pior) por dano de **corte ou perfuração** abre um **Sangramento 1**.
- **Arma ou poder próprio para isso.** Armas com a tag **Sangramento** (lâminas serrilhadas, garras) e certas Técnicas/Artes que rasgam carne abrem um **Sangramento igual à Margem do golpe** (máximo 3), em qualquer estado. A exceção é o raspão que sangra, da Técnica do Quase-Acerto: abre Sangramento 1, sem Margem.

Sangramentos não se somam livremente. Vale o **maior**, e cada fonte adicional acrescenta apenas +1 (teto **5**).

<div class="callout"><span class="lbl">Estabilizar</span>Uma ação dedicada e um teste de <strong>Raciocínio + Cura vs Dif 10</strong> (pano limpo, pressão, sutura) encerram um Sangramento. Sozinho, cerrando os dentes, role <strong>Vigor + Resistência vs Dif 10</strong>. Qualquer cura de PV (descanso, Cura ou magia) também o estanca.</div>

**Anticoagulante.** Algumas mordidas (o morcego vampiro, a sanguessuga) deixam uma ferida que não fecha sozinha. O Sangramento é o comum, mas só o teste de **Raciocínio + Cura** estanca essa ferida. As outras saídas do Estabilizar (o Vigor + Resistência de quem sangra e qualquer cura de PV) não a fecham.

<p class="muted">Um aliado <strong>Incapacitado</strong> que ainda sangra continua perdendo Vida rumo ao limite. A margem de meio PV máximo encurta sozinha enquanto ninguém chega. É a hora em que parar para estabilizar o companheiro pesa tanto quanto desferir mais um golpe.</p>

## Tratar

Quem está **Incapacitado** não se recupera sozinho (o Desacordado segue [Acordar](#acordar)). Enquanto o PV for negativo, quem cuida faz um teste de **Tratar** por dia, com **Raciocínio + Cura**. Chame de **X** o PV negativo atual (a −16, X é 16). Como em todo teste, o total precisa **superar** a Dificuldade. Há duas Dificuldades, **metade de X** e **um quarto de X**, as duas arredondadas para cima. A X = 16, as Dificuldades são 8 e 4. A X = 15, são 8 e 4. A X = 17, são 9 e 5.

| Total do teste de Tratar | Faixa | O paciente, naquele dia |
| --- | --- | --- |
| supera metade de X | **recupera** | recupera o seu Vigor em PV, até no máximo 1 PV |
| supera um quarto de X, mas não metade | **segura** | nada muda |
| igual ou abaixo de um quarto de X | **piora** | perde **1d6 PV** |

Em 0 PV exato (X = 0) não há teste de Tratar: com cuidado, o paciente recupera até 1 PV. Com **1 PV** o paciente acorda, em Crítico, e dali em diante vale a tabela de Recuperação.

**Cura, a Habilidade.** A Cura é uma Habilidade secundária (o saber de tratar o corpo). Identificar o mal (a ferida, o veneno, a doença) é **Inteligência + Cura**. O Mestre decide se é preciso rolar.

O tratamento que exige mão (sutura, colocar osso, cirurgia, administração intravenosa) é **Raciocínio + Cura**. É o caso do Estabilizar, do Tratar e do tratamento de veneno e de doença no capítulo Resistir. Dar um remédio para beber não pede teste.

**A Arte no Tratar.** Quem cuida e conhece uma Arte de cura soma ao teste **+3 por nível da Arte de Cura**, ou **+1 por nível da Arte de Vida**. Os dois não se somam, e vale o maior. Quem a usa escolhe o nível, até o que tem na Arte, e paga a **Mana desse nível**. Como toda cura, custa 2 por nível, menos a Centelha (pode sair de graça). Um Efeito específico (Mão Firme, Campo de Alívio, Acelerar a Cura) vale o que o próprio Efeito disser.

**Tratar não é Estabilizar.** Estabilizar encerra um Sangramento, numa ação, contra Dificuldade 10. Tratar é o cuidado diário de quem está em 0 PV ou menos. Quem ainda sangra precisa primeiro ser estabilizado. Enquanto sangra, continua perdendo Vida rumo ao limite.

**Cura de PV.** Toda cura de PV (a Arte de Cura, uma Técnica como o Estancar, a magia em geral) soma ao PV negativo. Se levar o paciente a 1 PV ou mais, ele acorda na hora.

**Transporte.** O grupo só segue viagem com quem está em 0 PV ou menos se puder levá-lo sem piorar as feridas. Uma carroça serve.

**Sem tratamento.** Se ninguém trata, e o paciente não sangra nem sofre de nada que piore a situação, o PV fica parado onde está. Não há regra para a morte por abandono. O Mestre decide o que acontece, e quando.

<div class="callout exemplo"><span class="lbl">Exemplo</span>
<p>Sora (PV 37, Vigor 4, Centelha 3) cai a −16. Morre em −19. Kael cuida dela com Raciocínio 3 e Cura 1 (2d6, mais 2 de Centelha: 2d6+2).</p>
<ul>
<li><strong>Dia 1.</strong> X é 16, e as Dificuldades são 8 e 4. Kael tira 6. Não supera 8, mas supera 4. <strong>Segura</strong>, e nada muda.</li>
<li><strong>Dia 2.</strong> Tira 10 e supera 8. <strong>Recupera</strong>, e Sora sobe o Vigor, para −12.</li>
<li><strong>Dia 3.</strong> X é 12, e as Dificuldades são 6 e 3. Tira 9. Sora fica em −8.</li>
<li><strong>Dia 4.</strong> As Dificuldades são 4 e 2. Tira 8. Sora fica em −4.</li>
<li><strong>Dia 5.</strong> As Dificuldades são 2 e 1. Tira 7. Sora fica em 0.</li>
<li><strong>Dia 6.</strong> X é 0. Kael cuida de Sora sem teste, e ela chega a 1 PV e acorda em Crítico.</li>
</ul>
<p>Um companheiro sem a Habilidade Cura (Raciocínio 3: 1d6+2) nunca recuperaria Sora a −16. O total máximo é 8, e a Dificuldade é 8. Cada dia com total 4 ou menos (rolar 1 ou 2) custaria a ela 1d6 PV.</p>
<p>Se esse mesmo companheiro conhecer a Arte de Cura no nível 1 (+3, 2 de Mana, de graça para quem tem Centelha 2), ele rola 1d6+5 e recupera Sora na metade dos dias (total 9 ou mais), sem nunca piorá-la.</p>
</div>

## Recuperação

A cada intervalo, você recupera o seu **Vigor** em PV de dano **letal**, ou o **dobro do Vigor** se o dano for **não letal**. O não letal fecha primeiro. Quanto pior o estado, mais devagar você recupera. O estado segue a mesma porcentagem dos Limiares, arredondada para baixo.

| Estado | Letal | Não letal | Intervalo |
|---|:---:|:---:|---|
| Saudável (61–100%) | Vigor | Vigor × 2 | por dia |
| Machucado (31–60%) | Vigor | Vigor × 2 | a cada 3 dias |
| Grave (11–30%) | Vigor | Vigor × 2 | a cada 5 dias |
| Crítico (1–10%) | Vigor | Vigor × 2 | por semana |
| Incapacitado (0 PV ou menos) | Vigor, até 1 PV | · | por dia, com Tratar |
| Desacordado (0 PV ou menos) | · | Vigor × 2, até 0 PV | por dia; em 0, teste para [Acordar](#acordar) |

**Descanso completo.** Um dia inteiro de descanso, sem viagem, luta nem trabalho pesado, conta como **dois dias** nesta tabela. Não conta para o teste de Acordar nem para o Tratar.

Os dias para ir de 1 PV até a Vida cheia, sem ninguém tratando, para quem tem PV 25 + (Vigor × 3):

| Vigor | Não letal, vida normal | Não letal, em descanso | Letal, vida normal | Letal, em descanso |
|:---:|:---:|:---:|:---:|:---:|
| 2 | 26 | 13 | 47 | 23 e meio |
| 4 | 17 | 8 e meio | 29 | 14 e meio |
| 6 | 16 | 8 | 25 | 12 e meio |

<p class="muted">O dano agravado não fecha por esta tabela. Quem trata acelera a recuperação. <strong>Cada nível de Cura</strong> de quem cuida <strong>encurta o intervalo</strong> da tabela em <strong>10%</strong>. Com Cura 3, o "a cada 5 dias" vira 3,5 dias. Com Cura 5, cai à metade.</p>

<p class="muted">O encurtamento não vale na linha "por dia", porque o dia é o menor intervalo da tabela. Também não vale para quem está em 0 PV ou menos, que precisa de Tratar. A magia também acelera (Acelerar a Cura, na Arte de Vida).</p>
