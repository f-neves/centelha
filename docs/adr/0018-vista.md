# 0018 · A vista de cada audiência (projeção, hash da vista e filtro)

Data: 19/12/2026. Estado: aceito (20/12/2026).

## Contexto

O ADR 0017 fechou o estado da mesa: o servidor guarda o estado inteiro e manda ao jogador só os eventos, todos. A CB12 pede outra coisa: o jogador vê só o que o grupo vê. A peça fora da vista não chega ao navegador, e no lugar dela fica a marca "visto por último aqui".

O item 7 e a seção "O que o servidor recebe" do ADR 0017 deixaram três coisas para esta frente:
- a projeção por audiência;
- o `hash_visao`;
- o filtro dos eventos.

Este ADR registra as escolhas da coordenação (itens 2, 6, 7, 8 e 9) e as respostas do autor (itens 2 e 3, "Porta vista de longe" e "NPC aliado e a vista do grupo", de 19/12/2026, e itens 10, 11, 14 e 15, o nome, a arte, o esconder, o aliado, a escondida no caminho e a porta secreta revelada pelo aliado, de 20/12/2026, na DECISOES).

## Decisão

1. **As audiências.**
   - `mestre`: vê o estado inteiro e recebe os eventos do motor, como no ADR 0017. Não tem vista.
   - `jogadores`: o grupo. A TV recebe a mesma vista.
   - `jogador:N`: fica reservado no formato, para o que for só de um jogador. Nenhum caso nesta frente. A chamada recusa com `audiencia_reservada`.

2. **O grupo.**
   - **Na fatia a:** o grupo são as peças de jogador (`Owner::Player`, de qualquer membro). O que uma peça do grupo vê, a audiência `jogadores` vê (CB12).
   - **O aliado** (resposta do autor). O Mestre pode marcar um NPC como aliado. Marcado, ele dá vista ao grupo. O padrão é desmarcado. Marcar e desmarcar são eventos do Mestre, na fatia d3 (item 15).

3. **A projeção.** É uma função pura do estado, do mapa e da vista anterior: `project(&Board, &Map, Audience, Option<&View>)`. Ela dá a vista nova da audiência.
   - **A visão** é a do motor: `sees_with_height` nos dois sentidos (CB3), sobre o mapa dos jogadores (`Doors::players_map`), com as portas no estado de agora. A porta secreta não revelada é muro para o grupo, mesmo aberta.
   - **As peças do grupo** vão sempre. Levam os campos do corpo e os do dono:
     - do corpo: `pos`, `direcao`, `raio`, `altura`, `lado`, `de_pe`, `apoio`;
     - do dono: `dono`, `alcance`, `passos`, `fase` e `golpe` (a fase do relógio), `tempo` (o tempo inteiro da peça no relógio) e `ordem` (a ordem de movimento do Tick), estes dois desde a fatia b (item 7, "O que fica na vista").
   - **As outras peças** vão só quando alguma peça do grupo as vê, e só com os campos do corpo. A peça não tapa a vista de outra.
   - **O que fica de fora** das peças de fora do grupo:
     - a fase do relógio (as declarações escondidas são da frente 4, N8);
     - o dono, o alcance, os passos, as chaves e a FAH.
   - **As portas** são as aberturas do mapa dos jogadores, cada uma com o estado que o grupo conhece.
     - **A porta vista de longe** (resposta do autor, extensão da CB12) conta como vista quando alguma peça do grupo enxerga o meio do vão, com a altura (`sees_gap_middle`). É o ponto a 4/8 do eixo, nas três alturas do `sees_opening` (o pé da porta, o olho preso entre o pé e o topo, e o topo), pela linha de visão `clear_with_height`.
     - **O estado:** a porta vista mostra o estado de agora. A que não está à vista mostra o da vista anterior. Sem vista anterior, vale o estado do mapa dos jogadores.
     - **A porta da vista anterior** é achada pelas pontas do trecho (`pontas`), e não pelo número do muro. O número muda quando o Mestre revela uma secreta, porque o mapa dos jogadores separa os pedaços que a escondiam.
   - **As marcas.** A peça do Mestre (aliada ou não, desde a fatia d3) que estava na vista anterior e saiu da vista deixa a marca. A marca leva a posição e o Tick daquela vista, e fica até a peça voltar à vista.
     - A peça tirada do tabuleiro à vista não deixa marca.
     - A tirada longe da vista deixa a marca onde o grupo a viu.
   - **A memória.** As marcas e as portas conhecidas vêm só da vista anterior, que o servidor guarda por audiência. Não entram no `Board` nem no instantâneo.
   - **Se o servidor perder a vista anterior.** A vista é refeita sem memória: sem marcas, e com as portas de longe como os jogadores as conhecem pelo mapa deles. Perde-se o lembrado, e nunca se mostra o que o grupo não viu. A chamada que recebe uma vista anterior ilegível recusa com `vista_invalida`. O servidor chama de novo com `""`, e vale esta regra.
   - **A vista anterior é só a que o servidor guardou**, a `vista` da última resposta para aquela audiência, nunca texto vindo do cliente. Com uma vista anterior forjada, a marca de uma peça só nasce se a peça existe, e quem a forjasse sondaria os números das peças do Mestre.
   - **O servidor projeta depois de cada evento**, e guarda essa vista. Uma vista anterior mais velha que um evento mostraria se uma peça foi tirada à vista (sem marca) ou longe dela (com marca).

4. **A vista em JSON, versão 1.**
   - **A forma:**
     - `{"v":1,"audiencia":"jogadores","tick":T,"pecas":[...],"portas":[...],"marcas":[...]}`;
     - a peça: `{"peca","pos","direcao","raio","altura","lado","de_pe","apoio"}`, e a do grupo segue com `"dono","alcance","passos","fase","golpe","tempo","ordem"`. O `dono` é `"mestre"` ou o número do membro, como no corpo da peça (o `"mestre"` é o do aliado com as intenções, item 15);
     - o `tempo`: `null` fora do relógio, ou `{"acao","divida","fora_de_hora_usada","agiu","correndo","defesa_ate_agir","desistiu","pago_cm","queda_ate","entrada"}`, com a `acao` `null` ou `{"acao","declarada","pausas"}` (a ação com a grafia do evento `declarar`, o Tick da declaração e as pausas do espelho, `[início, Ticks]`), `desistiu` e `queda_ate` em Tick ou `null`, e a `entrada` `{"tick","degraus"}` ou `null`;
     - a `ordem`: `null`, ou a ordem com a grafia do evento `ordem`;
     - a porta: `{"muro","pontas","estado"}`;
     - a marca: `{"peca","pos","tick"}`.
   - **A fase** é uma destas: `preparo`, `golpe`, `recuperacao`, `livre`, `divida`, `queda`, `fora_da_luta`. Vale `null` para a peça fora do relógio. O `golpe` traz o índice do golpe só na fase `golpe`, e `null` nas outras.
   - **A escrita** é canônica como a do evento: os campos em ordem fixa e sem espaço. As peças vão em ordem de número, as portas em ordem de muro e as marcas em ordem de peça.
   - **A leitura** é estrita, com as grafias do ADR 0017, item 5, até 4 MiB. Ela também recusa:
     - a ordem quebrada;
     - mais de 1.024 peças;
     - a marca de peça que está na vista;
     - a peça de fora do grupo com campo do dono, e a do grupo com campo faltando.
   - **A leitura é de confiança no conteúdo:** a vista só vem do servidor, que a projeta do estado. Por isso a leitura confere a forma, mas não a coerência entre os campos: não confere se o `tempo` casa com a `fase`, nem se as pausas do espelho cabem na régua da ação.
   - O `aseq` e o `hash_visao` não fazem parte da vista.
   - **O formato da vista só congela quando ela for ao primeiro jogador.** Até lá, mudar a vista é mudar no lugar, com as fixtures refeitas pelo teste, sem subir o `"v"`. Assim foram o `tempo` e a `ordem` (PR 461) e o `dono` do aliado (fatia d3), que passou a levar um byte (0 o Mestre, ou 1 e o membro) nos bytes canônicos: o `hash_visao` de toda vista mudou, e o JSON da peça de jogador não.

5. **O hash da vista.**
   - **A conta:** o `hash_visao` é o XXH64 dos bytes canônicos da vista (`View::write`, inteiros em little-endian, como o hash do estado, nunca o texto JSON), em 16 dígitos hexadecimais.
   - **No navegador:** ele escreve a vista que tem pelo mesmo motor e confere o hash. Se der diferente, pede a vista inteira.
   - **O hash do estado inteiro** continua só do Mestre, do servidor e dos testes.

6. **A peça escondida pelo Mestre** (decisão da coordenação).
   - **Onde fica:** entra no estado, com os eventos de esconder e mostrar, o instantâneo v2 e a leitura do v1.
   - **Por que é evento da fila:** esconder e mostrar mudam a vista e a recusa do jogador. Como eventos, são desfazíveis, entram no hash inteiro e o `replay` os refaz.
   - **Quando:** na fatia d. Até lá, toda peça vista vai.

7. **O lote (o filtro), numa chamada à parte** (decisão da coordenação; feito na fatia b, `board::batch`).
   - **A chamada `filtrar`** recebe a vista anterior, o instantâneo depois da intenção, o mapa, a audiência e os eventos do motor. Devolve o lote, a vista nova e o `hash_visao`. A vista nova é a mesma da chamada `vista` com a mesma vista anterior.
   - **As duas formas do lote:**
     - a diferença: `{"v":1,"tipo":"diferenca","audiencia","diferenca":[...],"narracao":[...]}`;
     - a vista inteira: `{"v":1,"tipo":"vista","audiencia","vista":{...}}`, na primeira vez, quando o servidor perdeu a vista anterior e no desfazer que muda a vista (item 8).
   - **A diferença** leva a vista anterior à nova. É uma função só das duas vistas: não lê o estado, e o que não está na vista nova não entra nela. As operações vão nesta ordem, cada grupo em ordem de número:
     - `{"op":"tick","tick"}`;
     - `{"op":"sumiu","peca"}`;
     - `{"op":"apareceu","peca":{...}}` e `{"op":"mudou","peca":{...}}`, com a peça inteira, como na vista;
     - `{"op":"sem_marca","peca"}` e `{"op":"marca","peca","pos","tick"}`;
     - `{"op":"portas","portas":[...]}`, a lista inteira, quando qualquer porta muda.
   - **Por que as portas vão em lista inteira, e não uma a uma:** quando o Mestre revela uma secreta, o mapa dos jogadores separa os pedaços que a escondiam, e os números dos muros das outras portas mudam. Uma troca porta a porta teria de renumerar. A lista tem no máximo 200 portas. (Mudança aprovada pela coordenação em 20/12/2026; o rascunho tinha `porta`.)
   - **As marcas têm operação própria** para que a diferença sirva entre duas vistas quaisquer. Na partida, a marca nasce quando a peça some e sai quando ela volta.
   - **A narração** são os eventos do motor sobre as peças do grupo que a diferença não diz, na ordem do motor, sem o `seq` e sem o `v` (o `seq` conta os eventos escondidos). Nada nela conta os eventos que ficaram de fora:
     - a `movida`, o `relogio` e a `ordem` de peça do grupo vão inteiros. A `ordem` com alvo só vai se o alvo é do grupo ou está na vista nova;
     - a `entrada` vai só com as peças do grupo, e sem nenhuma não vai;
     - o `tick` vai com o Tick, as recusas e os saltos das peças do grupo, sem as `posicoes` (a diferença já as dá);
     - não vão a `colocada`, a `retirada`, a `reposicionada` e a `virada`, que a diferença diz, nem a `porta`, porque o `muro` do evento é o número do Mestre e denunciaria a secreta;
     - nada de peça fora do grupo. A peça vista de fora do grupo que anda sai como `mudou`, sem o caminho. O caminho visível dela, para a animação, é pergunta ao autor para depois.
   - **O que fica na vista** (decisão da coordenação de 20/12/2026): todo efeito duradouro de um evento narrado às peças do grupo está na vista. Assim o desfazer desse evento muda a vista e vai a vista inteira (item 8), sem entrada nova na chamada e sem o servidor saber o que foi narrado. Por isso a peça do grupo leva o `tempo` e a `ordem` (item 4).

     | evento narrado | o que deixa de duradouro na peça do grupo | onde está na vista |
     |---|---|---|
     | `movida` | a posição | `pos` |
     | `relogio`, declarar | a ação e o Tick dela; já agiu; a trava da ação fora de hora e a Defesa até agir voltam a zero | `tempo.acao`, `agiu`, `fora_de_hora_usada`, `defesa_ate_agir`, e a `fase` |
     | `relogio`, fora de hora, andar e sair da área | a dívida, a trava (menos no sair da área) e os centímetros pagos no Tick | `divida`, `fora_de_hora_usada`, `pago_cm` |
     | `relogio`, espelho | a pausa na ação | `tempo.acao.pausas` |
     | `relogio`, limiar | a ação cai | `tempo.acao` |
     | `relogio`, desistir | a ação cai; o Tick da desistência; na Corrida, o −4 até agir | `tempo.acao`, `desistiu`, `defesa_ate_agir` |
     | `relogio`, sem alvo | a régua encurtada (os golpes que não saem) | `tempo.acao.acao.regua` |
     | `relogio`, queda | a ação cai; o fim da Recuperação da queda | `tempo.acao`, `queda_ate` |
     | `ordem` | a ordem para o Tick | `ordem` |
     | `entrada` | a entrada no relógio (o Tick e os degraus) | `tempo.entrada`, e a `fase` |
     | `tick` | o Tick; as posições; o avanço do relógio de cada peça (a ação que acaba, a dívida paga, os Ticks correndo) | `tick`, `pos`, `tempo`; as ordens do Tick caem |

     - **O evento narrado que não muda nada** não deixa efeito, e o desfazer dele também não deixa lote: a queda com Recuperação 0, o "sem alvo" sem golpe a perder (o golpe único) e a mesma ordem dada de novo. O que a peça tinha não mudou, e a vista que o jogador tem continua certa.
     - **A ordem que mira uma peça fora do grupo e fora da vista** não vai na vista, como não vai na narração. Quando o alvo entra na vista, a ordem aparece (`mudou`), porque passa a mirar uma peça que o grupo vê.
     - **A prova:** numa luta sorteada (`the_undo_of_a_narrated_event_changes_the_view`), desfazer o último evento de cada intenção dá a vista inteira quando o evento foi narrado e mudou o grupo, e lote nulo quando não foi narrado e a vista não muda; e, à mão, o desfazer de cada tipo da tabela manda a vista inteira (`the_undo_of_each_narrated_kind`).
   - **O lote vazio não existe:** sem mudança e sem narração, o `filtrar` devolve `"lote": null`. O servidor não grava nada, o `aseq` não anda e a vista guardada fica a mesma (igual byte a byte). O que o Mestre faz longe da vista não deixa nem um lote vazio que denuncie a hora.
   - **O `aseq`** é do servidor: um contador por combate e por audiência, de 1 em 1 a cada lote gravado. O motor não o conhece. O navegador recebe `{"aseq","lote","hash_visao"}`; um buraco no `aseq` ou um hash diferente o fazem pedir a vista inteira.
   - **A leitura do lote** é estrita, até 8 MiB. Ela recusa a diferença fora da ordem, a operação repetida, a mesma peça em dois dos grupos `sumiu`, `apareceu` e `mudou`, a mesma marca em `sem_marca` e em `marca`, o lote vazio, o evento que a narração não traz e o `tick` narrado com as posições.
   - **Aplicar o lote** (`apply_batch`) confere cada operação contra a vista: a peça que some ou muda tem de estar nela, a que aparece não, e nada muda para o que já está assim. O lote que não casa dá erro, e o navegador pede a vista inteira.
   - **A prova central:** aplicar o lote à vista anterior dá a vista nova, byte a byte (o JSON e o hash). Ela vale para duas vistas sorteadas quaisquer e ao longo de uma partida sorteada (`tests/board_batch.rs`), e nas fixtures pelo WebAssembly.

8. **O desfazer para os jogadores** (decisão da coordenação). Vai a vista inteira de novo, projetada do estado refeito com a memória da vista de agora, com o `aseq` seguinte.
   - **Salvo quando a vista não muda** (correção de 20/12/2026, na fatia b): se a vista nova é igual à anterior, o `filtrar` devolve `"lote": null`, como em qualquer intenção. O desfazer de uma ação feita longe da vista não deixa lote, assim como a ação não deixou. Com a vista inteira nesse caso, o `aseq` andaria, e o jogador saberia que o Mestre agiu longe e desfez.

9. **A marca "visto por último" fica na vista e no hash** (decisão da coordenação). Quem reconecta a recebe de novo.

10. **O nome e a arte.**
    - **Onde ficam:** na tabela do servidor (ADR 0017, item 1).
    - **O que o servidor manda:** o motor diz quais peças a audiência vê. O servidor junta o nome e a arte só dessas.
    - **O nome que os jogadores veem de uma peça do Mestre** (resposta do autor). Por peça, o Mestre escolhe: o nome oculto, o nome da criatura no bestiário ou um nome escrito por ele. Com o nome oculto, a peça vai sem nome. Não há nome automático ("Criatura 1"): se a tela precisar distinguir duas peças sem nome, isso é da tela, não do servidor. É do servidor e da tela; o motor não muda.
    - **A arte que os jogadores veem** (resposta do autor): como o nome. Por peça, o Mestre escolhe entre a arte oculta (uma silhueta genérica), a do bestiário ou outra imagem.
    - **A peça de um jogador** (resposta do autor, 23/12/2026): o mesmo vale para ela. Só o Mestre dá o nome e a arte, por ora, e o grupo inteiro os vê. Sem nome, a tela segue com "Sua peça" e "Do grupo"; com nome, a do dono mostra "Nome (você)". O nome não vem da ficha: num disfarce, o Mestre escreve outro.

11. **A recusa pelo que o jogador vê** (CB8). O `validate` do jogador passa a conferir o caminho contra a vista do grupo. É da fatia c.
    - **A escondida no caminho** (resposta do autor): por padrão, a peça do jogador anda até encostar na escondida e para, como numa colisão, e a escondida não aparece. Parar já diz que há algo ali, e o autor aceitou.
    - **A peça comum fora da vista** (consequência da resposta acima, decisão da coordenação): a mesma colisão. Para o jogador, a escondida e a peça que ele só não vê são iguais; recusar a rota por uma e não pela outra diria qual das duas está ali. A "ação pronta" que o Mestre arma na escondida só avisa o Mestre, por anotação no servidor (`grid_anotacao`, CONTRACTS, "A anotação do Mestre"), fora do tabuleiro (R0, fatia c4).
    - **O alvo da ordem:** para o jogador, o alvo que não existe e o alvo que ele não vê dão a mesma recusa, e a ordem a um alvo que ele não vê nunca vira evento aceito de um jeito que se distinga. Feito na fatia c1: para o jogador, a `ordem` com alvo (`encontro`, `seguir`) só vale se o alvo está entre as peças que o grupo vê agora (`view::seen`, a vista sem memória); o alvo fora da vista, escondido ou não, dá `ordem_invalida`, como o que não existe. O Mestre mira qualquer peça que existe. A prova é de dois mundos (`the_order_target_in_two_worlds`): com peças do Mestre a mais e a mesma vista, cada ordem do jogador dá a mesma recusa ou o mesmo evento.
    - **A rota e o esbarrou** (feito na fatia c2): na `mover` e na `mover_fora_de_hora` do jogador, só os muros (com a secreta não revelada como muro) e as peças que o grupo vê recusam a rota (`bloqueado`). A peça de pé que ele não vê, escondida ou não, e a porta fechada que ele não vê cortam a rota, pela regra da folga logo abaixo: a peça anda em passos de 1 cm no eixo mais longo do trecho que bate e para antes do contato. O ponto de parada é o ponto inteiro da reta naquele passo; se ele invade um muro ou uma peça vista, a peça recua um passo de cada vez até não invadir nada (o recuo só olha o que o jogador vê). Saem a `movida` cortada (sem ela, se a peça nem saiu do lugar) e o evento novo `esbarrou {peca, em, pos}`, versão 2, só do Mestre: não muda o estado (o `apply` confere que a peça está em `pos` e que `em` existe) e não é narrado. O servidor junta a ele a anotação do Mestre sobre a escondida (resposta do autor), que fica no servidor, fora do tabuleiro. A `mover_fora_de_hora` cobra no relógio a rota pedida, que o jogador já sabia. O Mestre segue recusado por toda peça de pé. **A folga do que o jogador não vê** (correção de 22/12/2026): a peça e a porta fora da vista barram a rota com 1 cm de folga, pela rota exata (o pedaço da reta em frações, `prefix_free`, sem arredondar): a rota bate na que o trecho exato passa a menos de 1 cm de encostar, e a peça para no último passo de 1 cm do eixo mais longo a 2 cm ou mais de encostar nas que barraram. Como o ponto arredondado sai no máximo 0,71 cm da reta, nem ele nem a reta até ele chegam perto do que o jogador não vê, e não há recuo por elas: a parada não depende de nada que a rota não bateu. Quando mais de uma bate no mesmo passo (a escondida rente e a da frente, por exemplo), o `esbarrou` é a que faz a peça parar antes, e no empate a de número menor, as peças antes das portas; quando batem em passos diferentes, é a do primeiro passo. A escondida rente, de um lado, do outro ou dos dois, ou barra (passa a menos de 1 cm de encostar, e aí é a divergência aceita) ou não muda um byte. A peça parada fica a mais de 1 cm de encostar, livre para a rota seguinte. **A colada**, a escondida ou a porta fora da vista que já está a menos de 1 cm de encostar no começo da rota (posta ali pelo Mestre, ou pelo fechamento do Tick), barra o ponto inteiro: a peça para no passo anterior ao primeiro cujo ponto inteiro a invadiria, com o `esbarrou` nela. A peça pode se afastar da colada e nunca termina sobre ela, e a colada que não barra não muda nada (correção de 23/12/2026; antes, a colada congelava a rota). **No Tick** (o mesmo critério, correção de 23/12/2026): a peça parada barra quem anda com 1 cm de folga, pela conta exata do subpasso (`piece_free`, o pedaço do trecho entre dois instantes, sem arredondar as pontas), e quem anda para no último instante a 2 cm ou mais de encostar nas que barraram, mesmo que ele venha subpassos antes. **Por que 2 cm:** o ponto exato fica a 2 cm ou mais da que barra, e o centímetro inteiro da parada é o exato truncado para o lado do começo, menos de 1 cm em cada eixo. Quem se aproxima da que barra só pode perder num dos eixos (se perdesse nos dois, estaria se afastando), então perde menos de 1 cm, e a parada fica sempre a mais de 1 cm, fora da faixa da colada: a peça barrada não vira colada no Tick seguinte. Em 45.048 paradas sorteadas, a menor folga foi de 1,22 cm; em 15,9 milhões, de 1,02 cm. **A fronteira:** colada é a menos de 1 cm de encostar; a 1 cm exato, não é. Quem começa o Tick a 2 cm ou mais da peça que a barra para sempre a mais de 1 cm dela. Quem já começa entre 1 e 2 cm não anda: fica com a folga que tinha, que pode ser 1 cm exato, não vira colada, e dá o `esbarrou` de novo no Tick seguinte (`a_piece_one_centimetre_away_is_not_glued`). **O que a folga não cobre:** peças que andam não se barram (caso 1), e a que para no meio do Tick pode ter outra já dentro da faixa, ou sobre ela. Se o ponto inteiro seguinte não a invade, a outra segue o caminho para fora, sem atravessá-la (`a_piece_grazing_the_one_that_stops_goes_on_only_outwards`); se invade, para ali, e o assentamento separa as duas. Em 69.914 paradas contra uma peça que andou e parou, 69% ficam a 2 cm ou mais, 6% entre 1 e 2 cm, 1% a menos de 1 cm e 24% sobrepostas antes do assentamento; antes do corte fixo, 65%, 9%, 1% e 24%. Acima de uns 40 m por Tick, quem corre pode passar inteiro, entre um subpasso e outro, pela que parou no meio do Tick: 10 de 1.404 cenas com 100 m, e nenhuma até 30 m. E contra uma parada que não barrou a peça, a garantia é só a de não encostar. A folga vale para toda peça parada, porque o Tick não sabe o que o grupo vê. A colada barra o ponto inteiro, como na rota. O critério é o mesmo, mas o ponto não: a rota arredonda ao centímetro mais próximo, e o Tick trunca o ponto do instante, então a parada da rota e a do Tick podem diferir (a medida da coordenação achou 32 de 748 casos com mais de 1 cm de diferença, nenhum com vazamento). O `esbarrou` do Tick sai para a peça que barrou a do jogador no caminho e para a que ela encosta sem folga no fim, salvo a que estava colada nela no começo do Tick (a menos de 1 cm de encostar, o mesmo critério da colada): a peça barrada por algo que o grupo não via sempre avisa o Mestre, e a colada não avisa de novo a cada Tick. A porta fechada segue barrando no contato exato, como os muros: a medida `the_tick_door_graze` (4.180 pares, a porta aberta num mundo e fechada no outro) não achou parada diferente sem que o caminho exato invadisse a porta, e o `esbarrou` da porta segue com a faixa de 2 cm, que também não atravessa muro (ver a porta atrás do muro, abaixo). **A porta atrás do muro** (correção de 23/12/2026): a folga não atravessa o muro que o jogador vê. A porta que termina no eixo de um muro barrava com folga quem passava rente ao muro pelo outro lado, e a parada dizia se ela estava aberta ou fechada. Agora cada ponta da porta sobre o eixo de um muro pelo menos tão grosso quanto ela recua, só para a folga, até o primeiro ponto inteiro a 2 cm ou mais desse eixo (`trimmed`); a porta inteira segue barrando no contato exato. Quando o contato é com ela inteira, a peça para a 2 cm ou mais dela inteira, e nunca termina sobre ela. A mesma regra vale para a faixa de 2 cm do `esbarrou` da porta no Tick. Três limites conhecidos: o muro mais fino que a porta fica com a regra antiga, porque a ponta redonda dela sobra para o outro lado; a porta cuja ponta passa 2 cm ou mais do eixo do muro não recua, e a folga dela ainda sai do outro lado (o mapa tem de terminar a porta no eixo do muro ou antes dele, num muro pelo menos tão grosso quanto ela); e a peça escondida atrás de um muro com menos de 1 cm de espessura ainda é alcançada pela folga. As provas: `the_door_behind_a_wall_changes_nothing` (a porta fechada, aberta e ausente, na rota e no Tick, com os mesmos eventos), `the_hidden_behind_a_wall_changes_nothing` e, dentro do motor, `the_route_by_the_door_end`, `the_shallow_door_stops_at_the_contact` e `the_bump_names_what_stops_the_route`. Antes desta correção, a busca testava a reta até pontos arredondados ao centímetro, a escondida tangenciada tirava a busca da ordem, e a peça parava longe do contato (126 cm no caso do CI de 22/12/2026), com o `esbarrou` na peça errada. As provas: na rota, `the_cut_ignores_the_grazed_piece` (o caso do CI, guardado também no `board_view.proptest-regressions`), `the_grazed_piece_changes_nothing`, `the_grazed_hidden_changes_nothing` (pares de mundos que variam só as escondidas rentes, uma ou duas, dos dois lados: os mesmos eventos, byte a byte, salvo a que barra) e, nas provas de dois mundos da rota e da porta, a conferência de que a parada fica junto do que o `esbarrou` aponta; no Tick, `the_tick_grazed_hidden_changes_nothing` (pares de mundos, uma ou duas rentes; a semente do caso da colada no `board_view.proptest-regressions`), `the_tick_glued_residual` (10.564 pares, 0 diferenças) e `the_tick_bump_by_the_gap` (a escondida de 0 a 5 cm da peça que anda: o `esbarrou` sai sempre que ela barra, salvo a colada); da colada, nos dois, `the_glued_hidden_lets_the_route_leave` e `the_glued_hidden_never_overlaps` (oito Ticks indo e voltando rente à colada, sem sobreposição).
    - **A porta longe** (auditoria da fatia c2): o alcance (`reaches_opening`) lê das portas só a revelação da secreta, e não o estado. Mas o `já está aberta` e o `já está fechada` vinham antes do alcance e diziam ao jogador longe como está a porta que ele não vê. Agora vem a recusa da porta que não lê o estado (`porta_nao_e_abertura`, `so_o_mestre_abre`), depois o alcance (`nao_alcanca`), e só então a do estado. O alcance da porta é o toque (regra do autor de 19/12): ao alcance de toque, o estado da porta é conhecido mesmo sem ver o meio do vão. A secreta fechada segue respondendo como muro.
    - **A ordem das conferências:** toda conferência que depende do que o grupo não vê vem antes de qualquer recusa que diferencie (o relógio, o alcance, o estado da porta). Os testes prendem a ordem: o alvo escondido e o que não existe na Recuperação da queda, e a porta fechada e a aberta longe da peça (`the_far_door_does_not_tell_its_state`). Os dois mundos (`the_order_target_in_two_worlds` e `the_route_in_two_worlds`) cobrem a porta aberta e o aliado, escondido ou não, e conferem que cada peça a mais foi posta.
    - **A porta, a prévia e o modo** (fatia c3, decisões da coordenação):
        - A `porta` do jogador usa o número do muro no mapa dos jogadores, que é o mapa que ele tem; o motor traduz pela lista de origem (`Doors::players_map`), e o Mestre segue com o número dele. O muro dos jogadores que cobre uma secreta não revelada não é abertura e dá `porta_nao_e_abertura`, byte a byte igual ao muro comum (fixtures 10 e 11).
        - A porta fechada que o grupo não vê agora (`seen_now`, o meio do vão visto por uma peça do grupo, sem memória) corta a rota no contato, como a peça fora da vista, com o `esbarrou` no muro. A porta vista fechada segue recusando com `bloqueado`. O `em` do `esbarrou` é `{"peca":N}` ou `{"muro":N}`, o muro no número do Mestre, porque o evento é só do Mestre. A prova é de dois mundos (`the_door_out_of_sight_in_two_worlds`): a porta do canto fechada fora da vista contra a mesma porta aberta.
        - A vista leva o `modo` (`"pgr"` ou `"simplificado"`), que a prévia precisa para as recusas do relógio, e o byte do modo entra nos bytes canônicos.
        - Toda peça da vista leva `aliado` (`true` ou `false`): o grupo sabe quem são os aliados que vê, porque todo aliado é olho do grupo e o jogador precisa ver na tela quem está do lado dele. O aliado sem `mostra_intencoes` vai marcado, sem os campos do dono. O escondido não está na vista e segue sem sinal.
        - A prévia (`board::preview` e `wire::preview`) monta o tabuleiro pela vista sobre o mapa dos jogadores e passa a intenção pela mesma função do `validate` (`validate_with`, que recebe as peças e as portas vistas). As provas são `the_preview_matches_the_server`, `the_preview_takes_the_unseen_door_as_the_map_brings_it` (a porta nunca vista, aberta e fechada no servidor) e as fixtures `previa/`, uma por intenção de jogador da partida, com a recusa igual à do servidor, código e frase. As divergências aceitas: a rota que o servidor corta na peça que o grupo não vê passa na prévia; a porta que o grupo nunca viu a prévia toma como o mapa a traz (fechada no mapa, a prévia corta no contato mesmo que no servidor esteja aberta e a rota passe; aberta no mapa e fechada no servidor, a prévia passa e o servidor corta); e o aliado escondido, que não está na vista, não é olho do grupo na prévia, então a porta fechada que só ele vê corta a rota na prévia e recusa no servidor. O aliado à vista é olho na prévia pelo `aliado`. A chamada do navegador vem com a página do jogador.
    - **O alvo que sai da vista e o esbarrou do Tick** (fatia c4; respostas do autor R0 e R1, e decisões da coordenação). Sem estado novo e sem instantâneo novo:
        - **A marca (R1).** A ordem vale um Tick só, e no Tick o destino de `encontro` e de `seguir` é onde o alvo estava no começo dele. O furo era o alvo sair da vista do grupo entre a ordem aceita e o fechamento do Tick (o Mestre esconde ou tira o alvo, a porta fecha, o aliado sai, uma peça anda ou é posta noutro lugar): no fechamento, a ordem miraria onde o alvo está agora, e a peça do jogador denunciaria o lugar novo. Agora, depois dos eventos de qualquer intenção, de qualquer papel, o motor confere as ordens de peça de jogador com alvo: a que mira uma peça que o grupo via antes e não vê depois vira, na mesma intenção, um `ordem` comum de `ir` até onde o alvo estava (a marca), com o passo da ordem e o `salto` do `encontro`. A peça vai até a marca e para; a ordem nova de seguir é recusada, porque o alvo está fora da vista. Vale também com a escondida sem marca, porque o grupo já viu o alvo ali (a vista depois da conversão é a mesma, salvo a própria marca: `the_lost_target_goes_to_the_mark`). **O alvo tirado** (decisão da coordenação): para o grupo, o alvo tirado e o escondido sem marca têm de ser iguais, senão a vista diria qual dos dois aconteceu; então a ordem que cai junto com o alvo tirado também vira a ida à marca, e a vista depois é a mesma da escondida sem marca (`the_removed_target_goes_to_the_mark`). Ficam como estão: o alvo que muda de lugar à vista, a ordem que já mirava um alvo fora da vista (só o Mestre a dá) e a ordem de peça do Mestre. Só os eventos que podem tirar uma peça da vista disparam a conferência (tirar, andar, pôr noutro lugar, porta, esconder e desaliar), e a vista é só a dos alvos (`view::seen_among`).
        - **O desfazer.** O Mestre desfaz um evento por vez, sempre o último, e o `ordem` da conversão vem depois do evento que tirou o alvo da vista. Desfazer esse evento primeiro dá `NotLast`; desfeito o `ordem`, a ordem de seguir volta, com o alvo ainda fora da vista (escolha do Mestre, como dar qualquer ordem); desfeito depois o outro, tudo volta (`the_undo_of_the_lost_target`). Com o `esbarrou` do Tick é igual: desfazer o `tick` dá `NotLast` até desfazer os `esbarrou` que vêm depois dele (`the_undo_of_the_tick_bump`). A tela do Mestre mostra o `ordem` da conversão e o `esbarrou` como consequência do evento de antes.
        - **Limitação aceita: a parada do `encontro` dentro do Tick.** A parada é medida contra onde o alvo está no mesmo instante. Se o alvo sai da vista no meio do Tick e passa perto da peça do jogador, ela para na distância de combate dele, e isso diz que ele está ali, como a colisão. Rodar o Tick de novo para essas peças seria mais caro e arriscado.
        - **O esbarrou do Tick (R0).** A ação pronta é só um aviso ao Mestre, por anotação no servidor, fora do tabuleiro. Para o servidor saber do encosto no fechamento do Tick, depois do `tick` vem um `esbarrou {peca, em: {peca: q}, pos}` para cada peça que o grupo via no começo do Tick e cada peça de pé `q` que ele não via, quando as duas se encontram: a `q` a barrou no caminho (o `hits` do Tick, que anota a peça parada em que cada uma parou), mudou o lugar dela no assentamento do fim (o `pushes`) ou terminou colada nela, a menos de 1 cm de encostar. As que já começaram coladas não avisam. Vale para a peça de jogador e para a do Mestre à vista, com ou sem ordem: a escondida que anda e termina colada numa peça parada avisa também. Em ordem de número da peça, e depois da outra. **Quem muda o lugar no assentamento** (23/12/2026) é a que ficou com o lugar, ou que recuou junto, e também a que só ocupava um lugar em volta para onde a peça iria. Se duas ou mais ocupavam o mesmo lugar, elas só contam se o grupo não via nenhuma: com uma à vista, a peça não iria para lá de qualquer jeito. Quando a escondida desloca uma aliada, e a aliada toma o lugar de outra, só a primeira avisa. Escondida contra escondida não avisa. É o mesmo evento v2 do Mestre, não narrado; o servidor cruza o `em.peca` com a anotação da ação pronta e avisa o Mestre.
        - **A porta fechada no Tick** (fatia c6): depois dos `esbarrou` nas peças vem um `esbarrou {peca, em: {muro: w}, pos}` para cada peça com ordem, de jogador ou do Mestre, que o grupo via no começo do Tick e que termina o Tick encostada (a menos de 2 cm, a folga do arredondamento da parada) na porta fechada do muro `w` sem estar encostada nela no começo, quando o grupo não via essa porta no começo do Tick (`seen_now`). Só a porta que o grupo conhece como porta: a comum e a secreta revelada (a secreta escondida é muro para ele, e a janela barra sempre). O muro vai no número do Mestre, como na `mover`. Para a mesma peça, os de peça vêm antes dos de porta. A porta fechada que o grupo vê conta como muro: a folga de 2 cm não a atravessa até a ponta de outra porta. A prova é de dois mundos (`the_tick_door_in_two_worlds`): a porta do canto aberta contra a mesma porta fechada, que o grupo nunca viu; a narração do grupo é a mesma, e o lugar das peças só difere com o `esbarrou` na porta.
        - **A intenção do jogador pela chamada dele** (fatia c5, decisões da coordenação). Até aqui o servidor passava a intenção do jogador pela `intencao`, nos números do motor. Agora ela tem chamada própria, `intencao_jogador(instantaneo, mapa_json, papel, intencao_json, chave)` (item 12):
            - A intenção vem como o navegador do jogador a manda, nos números da audiência `jogadores` (a peça, a peça da `porta` e o `alvo` da ordem); o motor os leva aos do motor pela `chave` do combate (`number::renumber_intent`) e passa pelo mesmo `validate`. Um número que não é de peça nenhuma vira um número do motor que não é peça, e a resposta é a mesma da peça que existe e não é dele (item 13).
            - A resposta é a da `intencao` (os eventos, o `hash` e o `instantaneo`, ou a recusa e a frase), que fica no servidor, mais o `jogador`, que é o que vai ao jogador: `{"ok":true}` ou `{"recusa","frase"}`, sem número do motor. A recusa que vem da intenção vai igual; a falha do servidor (o papel, que tem de ser `jogador:N` e com o Mestre dá `nao_e_jogador`, a chave, o mapa, o instantâneo, `mapa_errado`) vai como `erro_do_servidor`, sem dizer qual.
            - Nenhuma recusa carrega número de peça (`no_refusal_carries_a_piece_number`, que não compila com uma variante nova até alguém dizer o que ela carrega). O motor não tem nome de peça nem do Mestre; o servidor não acrescenta nome ao `jogador`.
            - **O teto da intenção do jogador:** 8 KiB (`MAX_PLAYER_INTENT_BYTES`), contra os 256 KiB do Mestre. A maior intenção que vale, a rota de 256 pontos nos extremos do mapa, tem uns 4.100 bytes no texto canônico. Acima do teto, `intencao_grande`, antes de ler o mapa e o instantâneo (`the_player_intent_ceiling`).
            - **O que o jogador pede** (regra do autor de 23/12: o Mestre declara por todos): `mover`, `ordem` nos quatro tipos, `virar` e `porta`. `declarar`, `desistir`, `fora_de_hora` e `andar_fora_de_hora` dão `mestre_declara` logo depois da leitura da intenção, antes do mapa e do instantâneo: a resposta não depende do estado, nem de a peça existir. O que já era só do Mestre segue com `so_mestre`. A conferência fica na porta do jogador (a `intencao_jogador` e a prévia em JSON), e não no `validate`: as regras do relógio para a peça do jogador seguem prontas e provadas para quando ele puder declarar. As provas são `what_the_player_may_ask` e, do lado da tela, `every_gesture_is_one_the_player_may_ask`.
            - **A prova de dois mundos é da chamada inteira** (`the_player_intent_in_two_worlds`): com peças do Mestre a mais, escondidas ou atrás de muro, a mesma sequência sorteada de intenções do jogador 7 nos números da audiência (andar, seguir, ir até um alvo sorteado, porta, virar, esconder, a peça do Mestre) dá o mesmo `jogador` nos dois mundos, e os eventos do servidor são os do `validate` da intenção traduzida. Aceita nos dois, a narração e a vista do grupo depois são as mesmas; a prova para quando o B esbarra numa peça que só ele tem ou quando o grupo passa a ver uma delas.
            - As fixtures `jogador/` (uma por intenção de jogador da partida, com `jogador:7`, mais os casos de fora dela) são o contrato com o servidor e o navegador.
        - **A prova de dois mundos** (`the_tick_in_two_worlds`): com peças do Mestre a mais, escondidas ou atrás de muro, as mesmas ordens sorteadas das peças do grupo e um passo sorteado do Mestre antes do fechamento (esconder com e sem marca, fechar a porta, pôr o alvo noutro lugar, desaliar, tirar o alvo ou o aliado), os eventos do passo do Mestre são os mesmos nos dois mundos (as conversões inclusive), e a narração e a vista do grupo depois dele também. No fechamento, a narração é a mesma (as recusas das peças do grupo inclusive, que vêm só do relógio de cada peça). Tirando do B as peças que só ele tem, os dois tabuleiros só diferem no lugar das peças. Isso só acontece quando o B tem um `esbarrou` numa peça que só ele tem, e só nas peças que andavam (a barrada e as que o assentamento mexeu); sem diferença de lugar, a vista é a mesma. Desde 23/12/2026, as peças que só o B tem também andam, dos dois lados da parede, e a 3, do Mestre e à vista, também: toda mudança de lugar vem com um `esbarrou` numa peça que só o B tem. A 3 que sai da vista antes do fechamento é, ela também, uma que o grupo não vê, e uma a mais pode segurá-la longe dele sem encontro nenhum: aí a prova não exige o aviso. A mesma prova direto no Tick, numa sala apertada, com muro, plataforma e peças de três tamanhos, é a `a_change_by_the_unseen_is_always_told`: o lugar de uma peça do grupo, ou a existência do salto dela, só muda se o `hits` ou o `pushes` dá uma delas mudada por uma que ele não vê.
        - **O corte do Tick não depende do que o grupo não vê** (23/12/2026). O Tick era dividido pelo passo da peça mais rápida da mesa, e o assentamento do fim tinha um teto de voltas pelo número de peças. As duas contas incluíam as escondidas: uma que corria longe, sem encostar em ninguém, mudava onde as do grupo paravam (em até 547 cm no caso guardado em teste), e uma só parada também podia mudar. Agora todo Tick tem 40 subpassos de 102.400 instantes, e o assentamento, 256 voltas (o pior caso medido, em cerca de 10 milhões de cenas amontoadas, usa 142). Se um dia não bastarem, quem ainda invade alguém volta ao começo do Tick, um a um em ordem de número: acaba sempre, sem ninguém sobre ninguém, e igual nos dois mundos.
    - **O jogador na função do servidor** (decisões da coordenação, 22/12/2026; CONTRACTS, "O jogador na mesa" e "A jogada"):
        - **O N do `jogador:N` é dado pelo banco e nunca reaproveitado** (`grid_jogador`, um por pessoa e por mesa). A linha fica quando a pessoa sai da mesa ou apaga a conta: as peças guardam o N como dono, e reaproveitá-lo daria a peça de uma pessoa a outra.
        - **A autoria fica em `grid_jogada`**, gravada na mesma transação dos eventos, e `grid_evento.autor` continua sendo o Mestre do combate: a gravação é feita em nome dele, pelo mesmo caminho de sempre.
        - **O limite de pedidos é de 10 de uma vez e 2 por segundo**, por jogador e por mesa. São números escolhidos sem medida, a rever na prova real.
        - **A ação `jogada` fica atrás de `MESA_JOGADOR`:** sem o valor `1` no ambiente do projeto, ela responde `acao_desconhecida`, como a que não existe. A mesa abre e fecha aos jogadores sem publicar a função de novo.
        - **O segundo Mestre da mesa recebe 404 na `jogada`**, o mesmo de quem é de fora: ele não é `jogador`, e de Mestre só age quem abriu o combate.

12. **As chamadas do wasm do servidor** (crate `centelha-mesa-wasm`).
    - **`vista(instantaneo, mapa_json, audiencia, vista_anterior_json, chave)`:**
      - devolve `{"vista","hash_visao"}`, ou `{"erro","frase"}`;
      - os erros são `audiencia_invalida`, `audiencia_reservada`, `chave_invalida`, `vista_invalida`, `mapa_invalido`, `instantaneo_invalido` e `mapa_errado`;
      - a vista anterior é `""` na primeira vez;
      - a `chave` é a do combate (item 13), e a vista, a de entrada e a de saída, vem nos números da audiência.
    - **`filtrar(vista_anterior_json, instantaneo, mapa_json, audiencia, eventos_json, chave)`** (fatia b):
      - devolve `{"lote","vista","hash_visao"}`, com o `lote` `null` quando não há o que mandar, ou `{"erro","frase"}`;
      - os eventos são a lista dos eventos da intenção, como a do histórico;
      - os erros são os da `vista` e `eventos_invalidos`;
      - a vista anterior é só a que o servidor guardou, nunca texto vindo do cliente.
    - **`aplicar_lote(vista_json, lote_json)`** (fatia b): devolve `{"vista","hash_visao"}`, ou `{"erro","frase"}` com `vista_invalida`, `lote_invalido` ou `lote_nao_casa`. O servidor não precisa dela: está no wasm para as fixtures conferirem no Node e no Deno o mesmo que o navegador do jogador vai fazer.
    - **`numero(chave, audiencia, peca)`** (fatia d1): o número que a audiência vê para a peça do motor, `{"numero"}`, ou `{"erro","frase"}` com `audiencia_invalida`, `audiencia_reservada` ou `chave_invalida`. É para o servidor juntar o nome e a arte da tabela, que guarda o número do motor, à peça da vista.
    - **`peca_do_numero(chave, audiencia, numero)`** (fatia d1): a volta, a peça do motor que a audiência vê com o número, `{"peca"}`, para qualquer número e sem olhar o tabuleiro, ou `{"erro","frase"}` com `audiencia_invalida`, `audiencia_reservada` ou `chave_invalida`. Quem decide se a peça existe é a intenção: para o jogador, a peça que não existe e a de outro dão a mesma recusa (`nao_e_sua`), então o número de peça nenhuma e o de uma peça que ele não vê dão a mesma resposta final. A fatia c a usa para ler a intenção do jogador.
    - **`intencao_jogador(instantaneo, mapa_json, papel, intencao_json, chave)`** (fatia c5, item 11): a intenção do jogador nos números da audiência `jogadores`. Devolve a resposta da `intencao` mais o `jogador`, `{"ok":true}` ou `{"recusa","frase"}`, que é a única parte que vai ao jogador; a falha do servidor vai ao jogador como `erro_do_servidor`. Os códigos novos são `nao_e_jogador` (o papel do Mestre), `intencao_grande` (acima de 8 KiB), `mestre_declara` (o que só o Mestre declara) e `erro_do_servidor` (só no `jogador`).
    - **`mapa_jogadores(instantaneo, mapa_json)`** (item 12): o mapa dos jogadores no estado do instantâneo, `{"mapa":{...}}`, o texto do `mapa.json` na versão 3 ou 4 (sem nenhuma abertura sobrando, a 3, pela mesma regra do `Map::players_json`: senão o mapa só com secretas não reveladas sairia na 4 e o sem porta na 3), ou `{"erro","frase"}` com `mapa_invalido`, `instantaneo_invalido` ou `mapa_errado`. As secretas não reveladas viram muro, juntas aos vizinhos, e as reveladas viram porta comum, com a numeração dos muros que a vista, a prévia e a intenção do jogador usam (`Doors::players_map`). As portas vão no estado inicial do mapa; o de agora o grupo sabe pela vista. É o mapa que vai ao navegador do jogador: o `mapa.json` do combate é só do Mestre, porque tem as secretas. A prova de dois mundos (`the_players_map_in_two_worlds`): a mesma parede com secretas não reveladas em lugares diferentes, fechadas ou abertas, dá o mesmo texto, byte a byte; e as fixtures `mapa-jogadores/` são, sem secreta revelada, o `mapa-jogadores.json` da prévia.
        - **No servidor** (CONTRACTS, "O mapa dos jogadores"): o banco guarda o texto (`grid_mapa_jogadores`), que nasce com o combate, junto com a primeira vista, e se refaz quando uma secreta é revelada e no desfazer. A versão dele só anda quando o texto muda: abrir uma secreta sem revelar não manda mensagem nem muda número nenhum que o jogador leia.
        - **A primeira vista** sai com uma chave de zeros, porque o banco só sorteia a do combate ao gravá-lo. O combate nasce sem peça, e a chave só troca o número delas; se um dia nascer com alguma, a função recusa abrir em vez de mostrar o número verdadeiro.

13. **O número da peça por audiência** (decisão da coordenação, fatia d1). Até a fatia d inteira, a vista não vai a nenhum jogador.
    - **O motivo:** o número do motor diz demais. Uma peça inimiga com o número 9 diz que o Mestre já pôs 9.
    - **A permutação:** a audiência vê `P(chave, audiência, número do motor)`, uma permutação dos `u32`: uma rede de Feistel de 8 voltas sobre as duas metades de 16 bits, com o SipHash-2-4 com a chave sobre a audiência, a volta e a metade como função de cada volta (`board::number`). Ela é bijetora, e a volta é exata.
    - **Por que não a ordem da primeira aparição, guardada no estado:** a permutação não tem estado, não custa nada no `replay` nem no desfazer, e não denuncia quantas peças existem nem em que ordem o Mestre as pôs. A ordem da aparição pedia projetar a vista a cada evento, também no `replay`, ou um evento de numeração no fim da intenção, que o desfazer do último evento separaria da ação.
    - **A chave:** 128 bits, sorteados pelo servidor ao criar o combate (`gen_random_bytes(16)`), numa coluna que o jogador não lê. Ela entra nas chamadas em 32 dígitos hexadecimais minúsculos e nunca sai em vista, lote, erro ou log. Mudar a chave de um combate não é previsto.
    - **Onde vale:** todo número de peça que vai à audiência passa pela permutação: as peças da vista, o `alvo` da ordem, as marcas "visto por último", a diferença e a narração do lote. A conta (a projeção, a diferença, a narração) é feita nos números do motor, e só a saída é renumerada; a vista anterior que o servidor guardou volta aos números do motor pela volta.
    - **O vetor fixo:** as fixtures da mesa trazem pares de chave, peça e número (`numero/vetor.json`) para o servidor e o Node conferirem a mesma conta.
    - **A audiência por jogador** (`jogador:N`), quando vier, entra na função da volta e tem números próprios.

14. **Esconder e mostrar** (fatia d2; respostas do autor de 20/12/2026, na DECISOES).
    - **O estado:** o `Board` ganha as peças escondidas (`hidden`), cada uma com a escolha da marca. Só peça do Mestre se esconde; a de jogador é recusada (`peca_de_jogador`) até a vista por jogador.
    - **As intenções e os eventos** (só o Mestre, versão 2):
      - `esconder {peca, marca}` dá a `escondida {peca, marca}`;
      - `mostrar {peca}` dá a `mostrada {peca}`;
      - `por_escondida {peca, corpo}` dá a `colocada` e a `escondida` sem marca numa intenção só, para a peça nunca aparecer na vista.
      - Esconder a escondida dá `ja_escondida`, e mostrar a que está à mostra dá `nao_escondida`: o evento sem efeito não existe.
    - **A marca** (resposta 2: o Mestre escolhe na hora). Sem `marca`, a peça que o grupo via some sem rastro, sem marca dela. Com `marca`, fica a marca no último lugar visto, como na saída do campo de visão. A peça que já estava fora da vista mantém a marca que havia, com qualquer escolha.
    - **Na projeção:** a escondida nunca vai à vista, mesmo à vista de uma peça do grupo. Mostrar não força a peça para a vista: ela volta à regra da visão.
    - **A narração:** a `escondida` e a `mostrada` não são narradas; a diferença já diz `sumiu` ou `apareceu`. Esconder e mostrar longe da vista dá lote nulo.
    - **O desfazer:** os dois são eventos da fila. O desfazer volta ao estado anterior exato e, se a vista muda, manda a vista inteira (item 8).
    - **As regras do motor** não mudam: a escondida continua no tabuleiro, ocupa lugar e segue o relógio. O que muda é só o que a audiência recebe.
    - **As versões:** cada tipo de evento e de intenção tem uma versão só. Os da v1 continuam com `"v":1` e estão congelados; os novos têm `"v":2`. A leitura recusa o tipo novo com `"v":1` e o velho com `"v":2`.
    - **O instantâneo** passa à versão 2: a v1 mais a lista das escondidas (o número e a marca) depois das ordens. O escritor grava só a 2, e a leitura aceita a 1 com a lista vazia.
    - **O hash do estado** acrescenta a lista das escondidas só quando há alguma. O estado sem escondida tem o mesmo hash de antes, e os hashes gravados continuam valendo.
    - **O aliado** (respostas 4 e 5): é a fatia d3, no item 15.

15. **O aliado** (fatia d3; respostas do autor 4 e 5 e "Aliado revela, mesmo escondido", de 20/12/2026, na DECISOES).
    - **O estado:** o `Board` ganha os aliados (`allies`), cada um com a escolha das intenções. Só peça do Mestre é aliada; a de jogador é recusada (`peca_de_jogador`), porque já é do grupo.
    - **As intenções e os eventos** (só o Mestre, versão 2):
      - `aliar {peca, mostra_intencoes}` dá o `aliado {peca, mostra_intencoes}`. Aliar de novo com a outra escolha troca a escolha, sem desaliar antes; com a mesma, dá `ja_aliado`;
      - `desaliar {peca}` dá o `sem_aliado {peca}`, e desaliar quem não é aliado dá `nao_aliado`;
      - a retirada tira a peça dos aliados.
    - **Os olhos do grupo:** as peças de jogador e todos os aliados, escondidos ou não. O que um aliado vê vai à vista, e a porta que ele vê de longe também (`sees_gap_middle`).
    - **Na vista** (resposta 4: o Mestre escolhe por aliado):
      - o aliado com `mostra_intencoes` vai sempre, com os campos do corpo e os do dono, e o `dono` é `"mestre"`;
      - o aliado sem `mostra_intencoes` vai sempre, só com os campos do corpo;
      - o aliado escondido (resposta 5) não vai, e dá vista do mesmo jeito. A vista é a mesma de uma peça de jogador no lugar dele, tirada a própria peça (`the_ally_in_the_view`).
    - **A marca da saída** vale para toda peça do Mestre que estava na vista anterior e saiu, aliada ou não: o aliado desmarcado à vista que ninguém mais vê deixa a marca. A escondida sem marca segue sem marca.
    - **A narração:** a do grupo vale para o aliado à vista com `mostra_intencoes` (a `movida`, o `relogio`, a `ordem`, a `entrada` e o `tick`). O aliado sem `mostra_intencoes` e o escondido não são narrados. O `aliado` e o `sem_aliado` não são narrados: a diferença diz o que mudou.
    - **O jogador não manda no aliado:** a intenção dele sobre o aliado dá `nao_e_sua`, com ou sem `mostra_intencoes`, como sobre a peça que não existe. Para o aliado escondido, a resposta final do número dele é a mesma do número de peça nenhuma (as fixtures conferem).
    - **A porta secreta** (resposta do autor, "Aliado revela, mesmo escondido"). Quando a secreta se abre e algum aliado vê o vão, ela fica revelada aos jogadores, também com o aliado escondido: os olhos da revelação (os `watchers` do `door`) são as peças de jogador e todos os aliados. O lote dessa revelação traz só as portas; a porta revelada já diz que há um olho ali, e o autor aceitou na resposta 5 (`the_hidden_ally_reveals_the_secret`).
    - **O instantâneo** passa à versão 3: a v2 mais a lista dos aliados (o número e as intenções) depois das escondidas. O escritor grava só a 3, e a leitura aceita a 1 e a 2 sem aliado.
    - **O hash do estado** acrescenta a lista dos aliados só quando há algum, depois da das escondidas. O estado sem aliado tem o mesmo hash de antes.
    - **A ordem que mira peça que o grupo não vê** continua fora da vista e da narração, também a do aliado com `mostra_intencoes`.

## Fatias

- **a.** A projeção, a vista em JSON (escrita e leitura estrita), o `hash_visao` e a chamada `vista`.
- **b.** O lote (a diferença e a narração), a chamada `filtrar`, a prova "aplicar o lote dá a vista nova" e as fixtures do lote.
- **d.** Os instantâneos v2 e v3, com a leitura dos anteriores, que trazem:
  - esconder e mostrar;
  - marcar e desmarcar o aliado;
  - o número próprio da peça por audiência (d1, item 13, sem estado: não depende da v2);
  - o nome e a arte que os jogadores veem (item 10), no servidor e na tela, sem mudar o motor.
  - Ordem dos PRs: d1 (o número, item 13), d2 (esconder e mostrar, item 14), d3 (o aliado, item 15).
- **c.** O `validate` do jogador pela vista (CB8).

## Medida (fatia a)

| caso | nativo (release) | WebAssembly (Node) |
|---|---|---|
| 512 peças do grupo e 512 do Mestre, sem nenhum par à vista | 267 ms | cerca de 420 ms |
| 200 aberturas que o grupo não vê, contra 512 peças do grupo | 20 ms | |
| masmorra de 584 muros, 8 peças do grupo e 150 do Mestre | 4 ms | |

- **De onde vem o custo:** dos pares. O caso adversário testa 262 mil pares, a uns 73 ns por raio. Os muros já têm índice (a grade do `Sight`).
- **O que cortaria esse custo:** um índice de visibilidade por olho, com as sombras dos muros por ângulo. É uma tarefa própria, antes da fatia d. Só entra com a prova em proptest de que dá a mesma resposta do `sees_with_height`.
- **O teto do servidor.** A função do Supabase tem 2 s de CPU por worker ("Maximum CPU time: 2s", na página de limites das Edge Functions, conferida em 19/12/2026). O teto conta o tempo de CPU do worker, sem o IO, e um worker pode atender mais de um pedido.
- **A conta por intenção:** a intenção mais uma vista por audiência. Hoje há uma audiência (`jogadores`).
  - No pior caso adversário, a vista gasta cerca de 0,42 s no WebAssembly, uns 21% do teto.
  - Com a TV na mesma vista e uma audiência por jogador no futuro, cada audiência a mais soma outra vista. Com 4 audiências, o pior caso chegaria a cerca de 1,7 s (4 × 0,42 s), e por isso o índice por olho vem antes da fatia d.
  - Na masmorra real, a vista fica em poucos milissegundos.
- **As medidas** são os testes `the_view_worst_case` e `the_view_dungeon` (`cargo test --release -p centelha-grid --test board_view -- --ignored --nocapture`); o tempo no WebAssembly sai do `tools/mesa/vista-pior.mjs`, com os arquivos que o `the_view_worst_case` grava quando `VISTA_PIOR` aponta uma pasta. O CI não falha por tempo: os números ficam neste ADR e no PR, para comparar depois.

## O índice por olho (20/12/2026, antes da fatia d)

- **O que é:** `Sight::eye(ponto)` monta, para um olho, os muros de altura cheia com as pontas relativas a ele, em 64 setores de ângulo (o ângulo em losango, em inteiros, 16 por quadrante), com os 6 mais perto em cada setor. `Eye::covers(centro, raio)` diz se as 7 colunas da silhueta de uma peça estão todas atrás de muros de altura cheia: primeiro a caixa que contém as 7 colunas, inteira atrás de um muro só (o último que tapou, depois os do setor); senão, coluna por coluna.
- **Por que a resposta não muda:** o índice só afirma "tapado com certeza". Um ponto está atrás do muro quando a direção dele fica no cone das pontas (menor que meia volta) e ele fica na reta do muro ou além dela; então o segmento do olho ao ponto cruza o eixo do muro, a distância é zero, e o muro tapa em qualquer espessura (é o teste do `Sight::clear`). O muro de altura cheia tapa o raio em qualquer altura, e o chão e o muro de base e topo só tapam mais. A região atrás de um muro é convexa, e por isso os quatro cantos da caixa bastam. Quando o índice não acha o muro (fresta, muro baixo, quina pela espessura, chão), a conta é a de sempre.
- **Na vista:** cada peça do grupo tem o seu índice; a peça de fora ganha o dela só quando a ida já saiu tapada. O par tapado nos dois sentidos não vai à conta dos raios.
- **A prova:** `tests/sight_eye.rs`. Em paredes cortadas em até 13 pedaços (de altura cheia ou baixos, com ou sem fresta, espessura de 0 a 40 cm), muros soltos e um palco no chão, com os índices reaproveitados de par em par, a resposta com o índice na frente é a do `sees_with_height` em todo par (512 casos); o mesmo com muros quaisquer e peças em qualquer lugar. E à mão: a parede inteira, a parede em 64 pedaços que se tocam e a parede com a porta fechada são resolvidas pelo índice; a parede baixa e a fresta vão à conta.
- **A medida** (os mesmos testes da seção anterior):

| caso | antes | com o índice |
|---|---|---|
| pior caso, nativo (release) | 267 ms | 49 ms, dos quais 26 ms são as 200 portas |
| pior caso, WebAssembly (Node, 5 chamadas) | cerca de 420 ms | de 73 a 104 ms |
| masmorra de 584 muros | 4 ms | 4 ms |

  - Com 4 audiências, o pior caso fica perto de 0,4 s no WebAssembly, um quinto do teto de 2 s de CPU.
  - O que sobra no pior caso são as portas: o `sees_gap_middle` monta a visão com a porta aberta para cada uma. Se a fatia d pedir, o mesmo índice pode servir a elas, tirando do índice o muro da própria porta.

## Medida da conferência do alvo (fatia c4)

O teste `the_lost_target_worst_case` usa as 1.024 peças do pior caso, com a parede toda como uma porta aberta, e as 512 peças do grupo no relógio, cada uma seguindo uma peça do Mestre à vista pela porta. O tempo no WebAssembly sai do `tools/mesa/conversao-pior.mjs`, com os arquivos que o teste grava quando `VALIDA_PIOR` aponta uma pasta. É a chamada `intencao` inteira, com a leitura do instantâneo e a resposta em JSON.

| intenção do Mestre | nativo (release) | WebAssembly (Node, 5 chamadas) |
|---|---|---|
| pôr uma peça dele noutro lugar, sem ordens pendentes | 0 ms | |
| a mesma, com as 512 ordens de seguir (nenhum alvo sai da vista) | 2 ms | de 3 a 5 ms (18 ms na primeira) |
| fechar a porta: os 512 alvos saem da vista, 513 eventos | 23 ms | de 32 a 38 ms |
| virar uma peça (não confere) | 0 ms | |

## Consequências

- **No jogador:** deixa de receber o estado inteiro. O navegador dele aplica vistas e lotes, não eventos do motor.
- **No servidor:**
  - guarda a última vista por audiência, além do `aseq`;
  - a cada intenção, chama a projeção uma vez por audiência;
  - a vista anterior ilegível se resolve chamando de novo sem ela.
- **A fase do relógio** das peças fora do grupo fica escondida até a frente 4 decidir as declarações (N8).
