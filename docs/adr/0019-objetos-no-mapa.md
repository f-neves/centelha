# 0019 · Os objetos no mapa

Data: 29/12/2026. Estado: aceito, com a chave `MESA_OBJETOS` desligada.

## Contexto

A mesa, o baú, a estante e a estátua eram parte do desenho: ninguém os contornava nem se escondia atrás deles. O autor aprovou em 29/12/2026 as regras dos objetos. Elas entram em quatro entregas. Esta é a primeira: o objeto no mapa e no estado, o caminho, a visão, a cobertura, a vista do jogador e os gestos do Mestre. Golpear, tombar e cair em alguém são a segunda; empurrar e barrar a porta, a terceira; subir, a quarta.

## Decisão

1. **O mapa, versão 6.** Lista `objetos`: o tipo, o contorno em pontos, a altura e, se o mapa quiser, o peso, a Absorção e a Vida próprios.
   - O contorno é convexo, de 3 a 8 pontos em cm inteiros, em até 10 m de lado; até 200 objetos por mapa (`MAX_OBJECTS`). Em pontos, e não em centro e ângulo, a conta toda fica em inteiros.
   - O mapa sem objeto continua na versão que tinha, com os mesmos bytes e o mesmo hash.

2. **O instantâneo, versão 5.** O estado guarda só o que não está como no mapa: o objeto que o Mestre pôs, o lugar, a Vida que falta e o que saiu. A versão 5 só é gravada quando há algo a guardar; o que volta a ser o do mapa sai da lista, e o instantâneo volta à versão 3 ou 4. Sem objeto nenhum, os bytes e o hash são os de antes. Prova: nenhuma fixture que já existia mudou, nem do instantâneo, nem da vista, nem dos lotes.

3. **Girar e tombar** (`map/pose.rs`).
   - O contorno novo se calcula uma vez, no servidor, e o evento `objeto` guarda os pontos prontos. Desfazer, refazer e a tela leem os pontos; ninguém refaz a conta.
   - A conta parte sempre do contorno do mapa, e não do último: dezesseis giros de um oitavo não acumulam arredondamento.
   - **O tamanho:** o teto de 10 m vale para o que se desenha no mapa ou se põe. O girado e o tombado têm o próprio, `POSE_SPAN_MAX` (17,4 m de caixa e de altura): cabe a maior diagonal de um objeto de 10 m nos três lados, tombado, com a folga do arredondamento. A mesma conta (`is_shape`) confere o evento, o instantâneo, a vista e a prévia: o que o servidor escreve é sempre o que a tela lê.
   - O arredondamento para o centímetro pode juntar dois pontos ou tirar a convexidade de um contorno muito pequeno. Aí o gesto é recusado (`objeto_nao_cabe`), como o que sairia do mapa, e nada muda.
   - O tombado sai do contorno de pé, da altura e do rumo da queda: ocupa, para o lado em que caiu, a altura que tinha, e a altura nova é a medida dele nesse rumo. A mesa de 80 cm que cai de lado vira uma parede da largura do tampo.

4. **O que o objeto faz.**
   - Os lados dele viram muros com base e topo, e o motor mede o caminho, o Tick, a visão e a cobertura por eles, sem regra nova.
   - **O apoio:** de pé ou tombado, o objeto se apoia no chão mais alto entre os cantos e o meio dele. Por cima de um buraco, fica na beira e cobre dali; todo dentro, fica no fundo. O canto conta 3 cm para dentro: rente a um degrau, o objeto não sobe nele. Provas: `tests/object_rest.rs`.
   - De pé, a mesa e a cadeira barram o caminho e não cobrem: vê-se por baixo. Tombadas, cobrem. O barril, o caixote, a estante e a estátua cobrem de pé.
   - Por dentro ele é cheio: ninguém é posto no meio de um caixote grande, nem sai de uma janela dentro dele. O enxame, que não ocupa lugar, pode ficar por cima.
   - Quebrado, não barra nem cobre, e deixa escombros, que são terreno difícil. Só a cadeira não deixa.

5. **Os gestos do Mestre**, na hora e sem Ticks: `por_objeto`, `ajustar_objeto` (o lugar, o giro, a queda e a Vida, sempre os quatro) e `tirar_objeto`. Um evento só, `objeto`, com o estado inteiro do objeto depois dele. Pôr em cima de peça de pé é recusado (`lugar_ocupado`).

   - **O golpe** (`golpear_objeto`), da peça de quem a conduz: o tempo, os números e as classes de arma do golpe na porta, contra a madeira de tábuas. O evento `objeto_golpeado` traz o golpe como foi dito e a Vida que restou, e é só do Mestre. A estátua recusa (`objeto_so_no_romper`), tenha ou não números próprios no mapa: só o Romper a quebra.
   - Quem golpeia aponta o objeto pelo contorno que a vista lhe deu, e não pelo número, que contaria quantos há. Com mais de um no mesmo contorno, vale o inteiro antes do quebrado, depois o mais alto, e por fim o de menor número. Dois iguais no mesmo contorno aparecem como um só na vista, e o golpe que danifica um deles faz aparecer os dois: aceito.
   - O golpe fraco separa o que a vista junta: 3 de machado danifica a mesa comum e não a de carvalho. É o que se vê ao bater, como na porta, e custa o golpe: aceito.
   - Para a peça de jogador só existem os objetos que o grupo vê agora. Os outros recusam todos igual, `objeto_fora_da_vista`: o que nunca foi visto, o lembrado que segue lá, o que mudou longe da vista e o contorno onde nunca houve nada. O que não se vê também não tapa o golpe. Provas: `tests/object_blow.rs`.

6. **O que o jogador recebe** de um objeto que o grupo vê: o tipo à vista, o contorno, a altura, `tombado`, `dano` (`danificada` ou `quebrada`) e `lembrado`. Vai na vista e nos lotes, em `objetos`, e só quando há algum.

7. **O que ele nunca recebe:**
   - o objeto que o grupo não viu. O mapa dos jogadores não traz objeto nenhum, e é igual, byte a byte, ao de um mapa sem objetos;
   - o peso, a Absorção, a Vida e o material: a mesa de carvalho vai como `mesa`, e o baú com ferragens, como `caixote`;
   - o número do objeto, que diria quantos há; nem a ordem dos pontos do arquivo, que diria o giro;
   - o que mudou longe da vista. O objeto lembrado fica como estava da última vez, no lugar antigo, e sai da memória quando o grupo vê o lugar dele, ou outro objeto ali.

8. **Esbarrar.** Só o objeto que o grupo vê agora recusa a rota. No que ele não vê, também no lembrado, a peça anda até encostar e para, como na peça escondida: a resposta é o mesmo `{"ok":true}`. O `esbarrou` com o número do objeto é só do Mestre; o jogador vê a peça parar e, se o objeto fica à vista, o objeto.
   - **A janela:** o objeto não visto do outro lado não recusa a passagem, nem de perto, nem de longe. Na luta, a peça gasta os Ticks e não passa, como com a peça escondida; fora dela, fica onde está.
   - **A porta:** o objeto não visto na linha não recusa o golpe da peça de jogador, e não muda o que o grupo fica sabendo de uma porta: a secreta que se abre à vista dele fica conhecida. Para a peça do Mestre, que sabe de todos, o objeto na linha recusa o golpe.
   - Provas: `tests/objects_doors.rs`, com o chão na vista e sem ele.

9. **O objeto que o grupo não vê não tapa nada.** Tapar o que está atrás contaria ao jogador que há algo ali. Por isso quem monta a vista calcula primeiro os objetos que cada olho vê, do mais perto ao mais longe, e só esses entram no caminho dos raios (`Objects::seen`).
   - **O preço:** um objeto é procurado pelos vértices, por um ponto a cada 50 cm de cada lado, e pelo centro. Por uma fresta mais estreita que 50 cm, o olho pode não achar nenhum desses pontos. O grupo então não vê o objeto, e vê através dele o que está atrás.
   - O mesmo vale para o vão entre um objeto que o grupo vê e um muro, ou entre dois objetos. E o olho só procura em três alturas: no pé, a meia altura e logo acima do topo. O objeto que só aparece entre elas, por uma fresta deitada, também não é visto.
   - **Os escombros que o grupo não viu** são terreno difícil para quem passa: no Tick, a peça anda menos. O jogador sente o chão pesado antes de ver por quê, como no terreno difícil comum que ele ainda não viu. Eles não recusam nada.
   - **Na mesa:** a porta do depósito está quase fechada, com um vão de 20 cm entre a folha e um muro. Lá dentro há uma estante, e atrás dela, na mesma linha, um guarda. Se nenhum ponto da estante cai no vão, o jogador vê o guarda, e não a estante que devia escondê-lo. O jogador pode ver uma peça a mais; nunca fica sabendo de um objeto por algo que sumiu. Quando a peça anda um pouco e um ponto da estante aparece, ela entra na vista e o guarda some.
   - **Por que assim:** o contrário (a estante tapar sem aparecer) daria ao jogador um buraco na vista com a forma do que ele não devia saber. Procurar de mais perto encolhe a fresta e custa mais em toda vista.
   - Provas: `an_unseen_object_hides_nothing` (sorteio: tirar do mapa qualquer objeto não visto dá a mesma vista) e `what_crosses_a_slit_unseen_hides_nothing` (a fresta de 20 cm).

10. **Tombar** (`tombar {peca, pontos, rumo}`, `board/topple.rs`). Do dono da peça ou do Mestre, com o contorno que a vista deu e o rumo da queda.
   - **O tempo:** 4 Ticks, em 2/1/1 (`TOPPLE_TIMING`). O objeto cai no fechamento do Tick da Ação. Fora da luta, na hora. No Preparo e no Tick da Ação a peça não anda.
   - **De perto:** a peça tem de estar encostada no objeto (1 m), sem muro no meio, quando pede e quando ele cai.
   - **A força:** metade do peso contra P, que é 2 × FAH. A estátua de pedra é recusada na hora, pelo tipo; o peso não: quem não aguenta gasta os 4 Ticks e o objeto fica de pé.
   - **Não tombou** é uma resposta só: peso demais, muro, borda do mapa, outro objeto na faixa da queda, a peça já longe. Vem sempre depois dos Ticks, sem dizer o motivo. Assim o jogador não mede o peso nem acha o que o grupo não vê. O Mestre recebe `nao_tombou`.
   - **Quem está embaixo:** toda peça com a base na faixa em que o objeto caiu, de pé ou caída, sai para o lugar livre mais perto, com a base a até 1 m do contorno. É o mesmo lugar para quem esquiva e para quem é pego: a rolagem se faz na mesa, e o Mestre põe Caído quem falhou (`cair`). No empate, o menor x e depois o menor y; não depende do número da peça.
   - **No caminho até lá** contam os muros e os objetos que o grupo conhece; as peças, não. A secreta não revelada é parede, mesmo aberta, e a porta aberta fora da vista barra como a fechada, como no ADR 0020.
   - **Sem lugar livre:** a peça fica onde está, Caída, junto do objeto. O enxame não cai: só fica.
   - **Duas quedas no mesmo Tick** são simultâneas: primeiro as das peças que o grupo vê, na ordem do menor x, e depois as das outras. No mesmo lugar só cai a primeira, e a outra é um `nao_tombou`. Quem está sob mais de uma aparece em todas e muda de lugar uma vez só.
   - **Os tetos:** 32 tombos em curso das peças de jogador e 32 das do Mestre. O jogador só conta os do lado dele, para a recusa não dizer quantos o Mestre tem.
   - **O golpe de quem mirava** uma peça ou uma porta que deixou de estar ao alcance se resolve depois das quedas, com tudo no lugar final.
   - **Os eventos**, só do Mestre: `tombou {peca, objeto, como, pegas, sem_lugar}`, um por objeto, e `nao_tombou {pecas}`, um só, logo depois do `tick` ou da `completada` e antes dos `esbarrou`. O `tick` não muda. Desfazer o Tick desfaz o lote inteiro.
   - **O jogador recebe** o objeto tombado e as peças nos lugares novos, se os vê. Na vista, a ação da peça dele vai sem o número do objeto e sem o rumo.
   - **O dano, o Impacto e a esquiva** são da mesa: o Grid não rola nem tira Vida.
   - **Acima de 1,8 t** o livro não dá dado: o Mestre decide.
   - **Limite aceito:** a peça que o grupo não vê, se ocupa o lugar escolhido, muda o lugar final, como na peça que esbarra numa escondida. Longe dele, não muda nada.

11. **A chave `MESA_OBJETOS`**, na função `mesa-intencao`, desligada por padrão. Só se liga com uma função que leia tudo o que a página no ar oferece fazer com um objeto: senão a linha aparece no menu e a mesa a recusa. O gesto que vier depois segue a mesma ordem: a função primeiro, e a linha dele só quando ela já o aceita. Tombar pede também a `MESA_CAIDO`: sem uma das duas, é recusado pelo pedido, antes do motor (`tombar_desligado`); o combate em que algo já tombou segue.
    - **Desligada**, o combate novo num mapa da versão 6 é recusado (`objetos_desligados`, com a frase, sem criar nada), e o gesto que gravaria o primeiro objeto num combate que não tem nenhum também. Nada grava mapa 6 em combate nem instantâneo 5.
    - **O combate que já tem objeto segue**, com ela ligada ou desligada: desligá-la não trava uma partida no meio.
    - Só o valor `1` liga. Ligar pede antes, no ar, a página que sabe ler os objetos.
    - A tela do Mestre só mostra "Pôr um objeto…" em mapa da versão 6 ou em combate que já tem objeto, para funcionar com a função de antes. Mostrar em todo combate fica para depois da chave ligada.

## Voltar à função anterior

A função de antes não lê o mapa 6, o instantâneo 5, o evento `objeto` nem a vista com `objetos`. A de antes do tombar não lê o `tombou`, o `nao_tombou` nem a declaração de tombar: esses, quem conta é o `combates_com_caidos.sql` (ADR 0020). Um combate com qualquer um deles não abre, não joga e não desfaz nela. Os outros seguem iguais.

- **O que contar no banco:** `supabase/tests/combates_com_objetos.sql` lista os combates que têm algum dos quatro, e se estão encerrados. O instantâneo de agora não basta: o combate em que o Mestre pôs e tirou uma cadeira está de novo na versão 3, e o histórico, um base ou a memória do jogador ainda a trazem.
- **Lista vazia:** pode voltar à função anterior a qualquer hora. Um mapa 6 guardado na mesa, sem combate, não impede.
- **Só encerrados na lista:** pode voltar, sem reabrir nenhum deles enquanto a anterior estiver no ar.
- **Algum aberto na lista:** não volte antes de encerrá-lo ou apagá-lo. Desligar a chave impede os novos, e é o primeiro passo.
- A página não volta junto: a anterior não sabe ler a vista com `objetos` e diz que é mais antiga que a mesa.

## Medida

O `custo.test.ts` mede, no log do CI:
- 200 objetos de 45 cm e 20 peças andando, metade dos objetos fora do lugar do mapa: o Tick, o `filtrar` e os tamanhos, ao lado dos de um mapa sem objeto. Teto: 400 ms, o mesmo do chão visto.
- O pior desenho para a visão: 200 objetos de 9 m por 4 num mapa de 100 m, com 6 e com 20 olhos de jogador, com o chão na vista e sem ele. Teto: 600 ms, o da intenção. No CI, 120 ms com 6 e 327 ms com 20.
- 44 estantes que caem no mesmo Tick (32 do Mestre e 12 do grupo) sobre 660 peças coladas. Teto: 600 ms. O maior Tick de quedas que o motor deixa pedir, 64 objetos com 960 peças embaixo de todos, dá 65 eventos e 379 KB, e o `tombar.test.ts` o grava e o desfaz no banco.
- **Limite conhecido das quedas:** o que o grupo vê se procura uma vez por Tick, e só em volta das quedas e de quem se levanta. Centenas de peças se levantando pelo mapa todo, entre 200 objetos girados, custam uma vista inteira a mais; e 960 peças de 34 m de raio embaixo de 44 objetos também passam do teto. Uma mesa não chega perto: na taverna, com 12 olhos e 6 quedas, o Tick fica abaixo de 1 ms.
- **Limite conhecido:** o tempo cresce com o número de olhos, e nada o trava. Nesse pior desenho, a vista passa dos 600 ms perto de 40 olhos; com os mesmos objetos todos girados, metade deles tombados, perto de 25. São estimativas: a medida numa máquina de mesa, na proporção do CI com 20 olhos. A mesa comum tem poucos olhos e objetos menores, e fica longe disso.

## Consequências

- O mapa pronto com objetos é `crates/centelha-grid/maps/taverna/mapa.json`. Os de referência não mudaram.
- P, o peso máximo que a peça levanta, não ganha campo: é 2 × FAH, e entra nas entregas seguintes. A FAH do inimigo não vai ao jogador, nem por prévia, nem por recusa.
- O topo do objeto ainda não é nível do chão: fica para a quarta entrega, com a prova de que o topo de um objeto não visto não aparece como chão.
