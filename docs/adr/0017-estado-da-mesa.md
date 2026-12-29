# 0017 · O estado da mesa e o evento

Data: 19/12/2026. Estado: aceito (19/12/2026).

## Contexto

O motor do Grid (`centelha-grid`) já tem as partes de uma partida, mas cada uma solta:
- o relógio da fita (`clock`: a ação, as fases, os eventos da mesa, a entrada pela iniciativa, o contrapé e a ordem de declaração);
- o Tick com o chão (`step`);
- a porta em jogo (`door`);
- a visão e a cobertura (`sight`);
- o mapa e o compilado (`map`, `compiled`, ADR 0016).

Falta o que a mesa usa de verdade: um estado só, as intenções do jogador e do Mestre, e os eventos que o servidor grava. O plano do Grid (v3, §4.1 e §5) põe a decisão no servidor:
- a função `mesa-intencao` roda o motor em Wasm;
- o `grid_anexar_eventos` grava os eventos numa transação;
- os navegadores aplicam os mesmos eventos com o mesmo motor.

O servidor precisa do formato do evento estável antes das tabelas, do `grid_anexar_eventos` e da função (etapas 3 a 5 do plano).

## Decisão

1. **A fonte da verdade são os eventos.**
   - O combate é a lista dos eventos, em ordem de `seq`, desde o começo. O instantâneo é só cache: serve para não refazer tudo a cada intenção.
   - Um instantâneo de versão desconhecida, ou que a leitura recusa, é jogado fora, e o estado se refaz pelos eventos desde o começo do combate.
   - Por isso o `apply` de cada versão de evento continua existindo enquanto houver combate gravado com ela. Uma versão nova de evento acrescenta; não troca a leitura da antiga.

2. **Os tipos** (módulo `board` do `centelha-grid`; nomes do Rust em inglês, como o resto do motor):
   - `Board`, o estado de um combate:
     - `map: u64`, o XXH64 do `Map::to_json()` do Mestre;
     - `seq: u64`, o último evento aplicado;
     - `clock: Clock`, `doors: Doors` e `pieces: ById<Piece>`;
     - `orders: ById<Order>`, as ordens de movimento do Tick que ainda não fechou (fatia 3).
   - O mapa vai por referência. Ele nunca entra no instantâneo; a função guarda o mapa e o compilado no isolado. Mapa que não casa com o `map` do estado é recusado (`MapMismatch`).
   - `Piece`:
     - o corpo que o Tick usa (`Body`): posição, raio, lado, se está de pé, FAH, alcance, altura e apoio. O pé vem do chão do mapa, como no Tick;
     - a direção;
     - dono: `Owner::Master` ou `Owner::Player(membro)`;
     - os passos da ficha (`Pace`) e as chaves da ordem de declaração (`DeclareKey`), que o Mestre dá ao pôr a peça.
   - O nome e a arte da peça não são estado do `Board`: ficam numa tabela ao lado, no servidor, fora do formato do motor. Na frente 3, a projeção filtra essa tabela também.
   - `Role`: `Master` ou `Player(membro)`. Na função, vem do banco, pela conta do JWT, nunca do corpo do pedido.
   - `Intent`, o que o navegador pede:
     - `Place` e `Remove`;
     - `Move { piece, route, expect }`, com `expect` a posição em que o cliente viu a peça. É o pressuposto da intenção: quem mexe em peças diferentes não se recusa. Só fora do relógio: na luta, a peça anda pela ordem do Tick (fatia 3), e a ação fora de hora que anda é uma intenção só, com a rota, que paga o relógio e anda juntos ou é recusada inteira (a recusa do relógio antes da do caminho);
     - `Reposition { piece, to }`, só do Mestre: põe a peça noutro lugar sem caminho, com o destino livre de muro e de peça, e mantém todo o tempo dela no relógio;
     - `Face`;
     - os eventos do relógio com a peça: declarar, desistir, ação fora de hora, espelho, limiar, sem alvo e queda;
     - `Door { piece, wall, action }`, com `piece` a peça que age (sem peça, só o Mestre, pelo controle dele);
     - `Initiative { rolls }`: `(peça, iniciativa, 1d6)`, a entrada a partir do Tick de agora; recusada inteira se alguma peça não existe, já está no relógio ou vem repetida (para rolar de novo, o Mestre desfaz). A iniciativa e o 1d6 vão para as chaves da peça, e a peça sem chave entra e fica no fim do bloco;
     - `Order { piece, order }`: a ordem de movimento para o Tick (`tick::Order`), do dono ou do Mestre, para peça no relógio. A fase de agora (`move_cap`) confere na ordem e de novo no fechamento; a peça livre anda até o Deslocamento de Batalha;
     - `CloseTick`: roda o Tick com as ordens pendentes. As que não acabaram ficam para o Tick seguinte, no `seguem` do `tick` (25/12/2026; a regra está na ADR 0018, item 11, "A ordem que segue"). No Tick, a porta secreta aberta e ainda escondida barra todas as peças como muro (leitura: não vaza, e a recusa de passo é a de um muro comum);
     - `Undo { seq, until }`: desfaz o último evento que ainda vale; com `until`, o `seq` e os `esbarrou` que vieram depois dele (item 8).
     - `Restore { seq }`: refaz o último evento desfeito (item 8).
   - `validate(&Board, &Map, Role, &Intent) -> Result<Vec<Event>, Refusal>` é pura. Devolve os eventos com o resultado já resolvido, ou a recusa com a frase.
   - `apply(&mut Board, &Map, &Event) -> Result<(), ApplyError>` aplica um evento. O erro só aparece quando o evento não casa com o estado (o `seq` fora de ordem, a peça que não existe, o mapa trocado), e aí nada muda.

3. **Dono e papel.**
   - O Mestre faz tudo.
   - O jogador só move, vira e declara as próprias peças (`Owner::Player` com o membro dele), e só mexe nas portas pelas regras da porta (`quem_abre`, a secreta).
   - Pôr, tirar, iniciativa, fechar o Tick e desfazer são do Mestre.
   - A recusa não diz nada que o jogador não veja. Nenhuma recusa ao jogador distingue o escondido do inexistente, nem na frase nem na variante: a peça de outro e a peça que não existe recebem a mesma recusa, e a porta secreta não revelada recebe a do muro comum.
   - Até a projeção (frente 3), "o que o jogador vê" é o que o mapa dos jogadores mostra (`Doors::players_map`) e todas as peças. A peça escondida do Mestre chega com a frente 3, e a recusa já nasce sem dizer de quem é a peça.

4. **O evento versionado.**
   - `Event { v, seq, kind }`. O `v` é a versão do formato e começa em 1.
   - O `kind` (`EventKind`) traz sempre o resultado, nunca o pedido: o caminho já medido, a resposta do relógio, a porta revelada ou não, as posições do Tick.

   | `tipo` no JSON | `EventKind` | o que traz |
   |---|---|---|
   | `colocada` | `Placed` | a peça inteira |
   | `retirada` | `Removed` | a peça |
   | `movida` | `Moved` | a peça, o caminho e o custo |
   | `reposicionada` | `Repositioned` | a peça e o destino |
   | `virada` | `Faced` | a peça e a direção |
   | `relogio` | `Clock` | o `ClockEvent` aplicado |
   | `porta` | `Door` | o muro, o estado e se revelou |
   | `porta_ajustada` | `DoorAdjusted` | o muro, o estado, se revelou, o feitio, a Vida, se ferida, e se o grupo a tem por trancada (versão 2) |
   | `porta_golpeada` | `DoorStruck` | a peça, o muro, o golpe como foi dito (o dano, o bônus e a arma, antes dos descontos), o estado, se revelou, a Vida, se ferida, e o que muda no que o grupo sabe da tranca (versão 2) |
   | `entrada` | `Entered` | a entrada de cada peça (`Entry`), a iniciativa e o 1d6 |
   | `ordem` | `Ordered` | a peça e a ordem de movimento do Tick |
   | `tick` | `TickClosed` | o Tick, as posições que mudaram, as recusas de passo e os saltos para baixo |
   | `desfeito` | `Reverted` | o `seq` desfeito |
   | `restaurado` | `Restored` | o `seq` que voltou a valer |
   | `completada` | `Completed` | a peça que o Mestre mandou completar o que fazia, sem o Tick andar: onde terminou, o salto, as portas que mudou, por onde andou, e as ordens que viraram a ida à marca |
   | `peca_devolvida` | `PieceBack` | a peça que o Mestre desfez ou refez sozinha: a mudança dela, o estado inteiro com que fica (ausente se sai do mapa), e as ordens das outras que viraram a ida à marca |

5. **O JSON.**
   - O evento e a intenção vão ao banco e ao navegador em JSON estrito, escrito e lido pelo motor, como o `mapa.json`.
   - Os campos levam nomes em português, como no mapa, e o `tipo` é estável: o da tabela acima. Forma: `{"v": 1, "seq": n, "tipo": "...", ...}`.
   - A escrita é canônica, com os campos em ordem fixa e sem espaço. O mesmo evento dá os mesmos bytes no Rust nativo, no navegador e no Deno.
   - A leitura recusa campo a mais ou faltando, `tipo` desconhecido, versão desconhecida, número quebrado e texto maior que o teto. Usa o mesmo leitor do `mapa.json`, com a profundidade e o tamanho limitados.
   - No motor (fatia 4): o módulo `board::wire`. O leitor e o escritor de JSON saíram do `map` para um módulo próprio (`json`), sem mudar o mapa.
   - Todo número que entra ou sai fica dentro de ±(2^53 − 1), o maior inteiro que o `JSON.parse` lê sem perder: a leitura recusa o que passa, e a escrita não sai. Vale para `seq`, custo, cm, Ticks e tudo o mais. O `u64` do hash vai em texto (16 dígitos hexadecimais).
   - Os tetos: 256 KiB por evento ou intenção; na lista do histórico do desfazer e do refazer, 100 mil eventos e 16 MiB no total, lida evento por evento, sem reservar pela contagem. O pior caso, medido no texto que o `jsonb` devolve (com espaço depois de vírgula e de dois-pontos) e com os números mais largos que a leitura aceita: o `tick` com 1.024 peças andando e saltando, 256 delas com `caminhos` de 13 pontos, e com 200 portas que se fecham com barulho sobre alguém, tem 261.803 B dos 262.144 (sobram 341 B: campo novo no `tick` pede teto maior ou lista menor; cada porta tem quem age nela, e quem age não salta, então 824 saltam; sem portas e com todas saltando, 255.356 B), e o Tick cheio (uma ordem por peça, com o caminho de 256 pontos, e o `tick`) tem 5,1 MB; cabem três na lista. O servidor fica longe do teto pelos bases do item 8: a lista vai do base mais novo até agora.
   - As grafias que a versão 1 lê, para sempre (o `jsonb` do Postgres reordena, espaça e devolve os escapes curtos):
     - aceita os campos em qualquer ordem, o espaço em branco entre os tokens e o escape só onde ele é preciso: `\"`, `\\` e os de controle, nas formas curtas (`\n`, `\t`, `\r`, `\b`, `\f`) e em `\u00XX`;
     - recusa o `-0`, o BOM, o `\u` de caractere que não precisa de escape (como `\u0074`) e o `\/`.
     - A escrita é sempre a canônica. O `mapa.json` continua com a leitura dele, que aceita o BOM e todo escape.
   - A recusa sai com um código estável em português (`refusal_code`) e a frase. A peça de outro e a que não existe dão o mesmo código ao jogador (`nao_e_sua`); a secreta escondida dá o do muro comum, na porta (`porta_nao_e_abertura`) e no caminho (`bloqueado`).

6. **O instantâneo.**
   - `Board::encode() -> Vec<u8>` e `Board::decode(&[u8]) -> Result<Board, BoardError>`, binário estrito como o compilado.
   - Formato: `CGB` em ASCII, a versão num byte, o XXH64 do mapa em `u64` little-endian, e o resto em LEB128 (zigue-zague nos números com sinal), cada lista com a contagem na frente.
   - O instantâneo e o compilado (ADR 0016) leem e escrevem os números pelo mesmo código, com a mesma regra; cada um traduz o erro para o seu.
   - A leitura não reserva memória pela contagem lida: cada contagem tem de caber nos bytes que restam pelo menor tamanho do item, e o arquivo passa de 4 MiB antes de qualquer leitura.
   - Os limites do formato: até 1024 peças (`MAX_PIECES`), no tabuleiro e no relógio, e até `MAX_OPENINGS` portas, o teto do mapa. Uma mesa maior pede uma versão nova do instantâneo.
   - O instantâneo guarda o `seq` do último evento, e a função só usa o instantâneo se o `seq` dele bater com o último `seq` gravado. Se não bater, o estado se refaz pelos eventos.
   - O que a leitura recusa, ou a versão desconhecida, cai no item 1: o estado se refaz pelos eventos.
   - A versão 4 (28/12/2026) acrescenta no fim as portas que não estão como o mapa as fez (o feitio, a tranca, a Vida e se o grupo a tem por trancada) e quantos golpes cada peça já deu em porta neste Tick. Ela só é gravada quando há alguma porta mexida ou algum golpe contado: o combate sem porta mexida segue na versão 3, com os mesmos bytes e o mesmo hash, e o que volta ao mapa volta à 3. A leitura recusa a 4 sem porta e sem golpe, a porta igual à do mapa, a lista repetida ou fora de ordem, a Vida que não é menor que a inteira e a condição que não cabe no estado. **Ponto sem volta:** a partir do primeiro evento `porta_ajustada` gravado, do primeiro combate num mapa da versão 5, da primeira `porta_golpeada`, do primeiro `sabem`, das primeiras `trancas` ou `forcadas` de um `tick` ou de um `completada`, ou da primeira ordem ou ação de trancar, destrancar ou forçar (os bytes 4, 5 e 6 do uso da porta), a função que os lê é a mínima para onde se pode voltar. **Também a vista guardada com `chave` ou `trancada`:** a `chave` aparece nela sem evento novo, só por uma peça do grupo chegar junto de uma porta com a chave (do ajuste ou do mapa da versão 5). A função anterior recusa essa vista e a refaz sem a memória, e o grupo perde as marcas, as portas lembradas e o chão visto. A marca não é o instantâneo na versão 4: o ajuste que devolve a porta ao mapa volta à 3 e deixa o evento no histórico, que se lê ao desfazer, ao refazer e ao remontar o estado.
   - **Duas peças na mesma porta, no mesmo Tick** (28/12/2026): a ordem é destrancar, abrir ou fechar, e trancar, seja qual for o número das peças. Quem destranca deixa o outro abrir, a que se abre não se tranca, e a que se fecha ainda se tranca. Prova: `two_pieces_on_one_door_in_the_same_tick`.
   - **Desfazer só na peça que golpeou uma porta** (28/12/2026) não devolve a Vida da porta: o Mestre a corrige no "Ajustar…". O golpe segue contado no Tick, também se a peça volta a antes de entrar na luta: o ataque que o refazer traz já golpeou, e o declarado de novo tem os golpes dele. **Resíduo aceito,** só no mesmo Tick e com gesto do Mestre: a peça tirada do mapa e devolvida por esse desfazer volta com o golpe por dar, e, com dois ataques dela no Tick, desfazer até o primeiro deixa nele a contagem do segundo. Prova: `the_blow_on_a_door_stays_counted`.
   - A fatia 3 pôs as ordens pendentes no fim da versão 1, mudada no lugar porque ainda não havia combate gravado nem fixture publicada. Com o merge da fatia 4, que publica as fixtures, a versão 1 do instantâneo e do evento fica congelada: toda mudança no formato vira a versão 2, com a leitura da 1.

7. **O hash.**
   - `Board::write(&mut Canonical)` põe no hash: o mapa, o `seq`, o relógio (`Clock::write`), as portas (`Doors::write`), as peças e as ordens pendentes, em ordem de número.
   - O hash do estado inteiro é só do Mestre, da função e dos testes. Para o jogador ele deixaria testar palpites sobre o que está escondido (plano §4.4). O `hash_visao` por audiência vem com a projeção.
   - Nem o instantâneo nem o hash vão ao jogador. O instantâneo traz as portas secretas, e o hash muda quando o Mestre abre uma secreta longe da vista, mesmo sem o jogador receber evento: comparar hashes denunciaria a porta. Ao jogador vão só os eventos, e o filtro deles chega com a frente 3.

8. **Desfazer: linear, só o último evento que ainda vale.**
   - O Mestre desfaz o último evento que ainda vale, e pode repetir para voltar mais de um. Desfazer o meio da fila é recusado com a frase.
   - Desfazer é evento novo (`desfeito`, com o `seq` que ele desfaz). O histórico só cresce, e não existe evento "caído" para o servidor marcar.
   - O estado sem o evento se refaz a partir do instantâneo do começo do Tick, guardado a cada `CloseTick`, aplicando os eventos que ainda valem depois dele.
   - O `CloseTick` só se desfaz se for o último que ainda vale. Desfeito, o estado volta ao instantâneo dele.
   - Se o instantâneo do começo do Tick não estiver guardado ou for recusado, o desfazer refaz pelos eventos desde o começo do combate, como no item 1.
   - Os bases do servidor (tabela `grid_base`, gravados pelo `grid_anexar_eventos` na mesma transação dos eventos): um instantâneo novo como base a cada `CloseTick` e, fora da luta, a cada 10.000 eventos (na prática, quando o `seq` novo passa 10.000 do `seq` do base mais novo), bem antes do teto de 100 mil da lista.
   - O combate novo é sempre um base, o do `seq` 0, e esse base nunca se apaga. Além dele ficam os dois bases mais novos; os outros saem.
   - Desfazer também mexe nos bases. O `grid_anexar_eventos`, ao gravar um `desfeito`, apaga na mesma transação os bases com `seq` maior ou igual ao do evento desfeito: o instantâneo deles leva o efeito do evento dentro, e o `replay` do motor só pula o `desfeito` que vem depois do base. Se o desfazer apaga o base mais novo, o anterior passa a ser o mais novo, e o base 0 garante que sempre sobra um para o próximo desfazer.
   - O servidor desfaz a partir do base mais novo e desce até o mais antigo: a recusa `OlderBase` (`base_antiga`) do motor faz o servidor tentar o base seguinte. Como o base 0 existe sempre, ela só chega ao Mestre quando a lista dos eventos desde o base mais antigo passa dos tetos do item 5.
   - No motor: `replay(base, &Map, eventos depois do base)` refaz o estado (pula os desfeitos), e `undo(base, &Map, Role, eventos, seq, until)` devolve os `desfeito` (um só, sem `until`) e o estado refeito. Os dois são puros. Desfazer um desfeito é recusado. Se o último evento que vale está no `base` ou antes, a recusa pede um `base` mais antigo; com `until`, quem decide isso é o `seq`, o evento a desfazer, e não o último que vale, para nunca desfazer só uma parte. O `apply` sozinho não aplica o `desfeito`.
   - **Refazer** também é evento novo (`restaurado`, com o `seq` que volta a valer). O histórico se lê como duas pilhas, a dos que valem e a dos desfeitos: desfazer e refazer passam o topo de uma à outra, e qualquer evento novo esvazia a dos desfeitos, como num editor de texto. Volta de uma vez o que é da mesma intenção, também se saiu um por um. O estado se refaz pelo `replay`, que segue pulando só o que não vale: refeito, o estado é o de antes do desfazer, com o `seq` adiante. No servidor, o `restaurado` tem de apagar os bases com `seq` maior ou igual ao dele, como o `desfeito`: o instantâneo deles não tem o evento. Se não há o que refazer depois do base e lá só há desfeitos e restaurados, a recusa pede um base mais antigo; com um evento comum, não há o que procurar atrás.
   - **A peça posta escondida sai inteira.** A intenção grava a `colocada` e a `escondida`; desfazer a segunda leva a primeira, porque sozinha ela mostraria a peça ao grupo. É o motor que junta o par, sem o pedido dizer, para nenhuma tela poder pedir só a metade. O par se conhece pelos eventos: a `escondida` sem marca logo depois da `colocada` da mesma peça. Pôr à vista e esconder em seguida, em dois gestos, dá o mesmo par e também sai junto.

9. **A rolagem fica com a mesa nesta frente.**
   - A iniciativa, o 1d6 de desempate e o que a queda pede chegam com o valor na intenção do Mestre.
   - O sorteio dentro do motor (bytes novos da função a cada intenção, plano §5.5) entra com a automação do ataque, porque pede o gerador igual ao do site de hoje.

10. **Fica para depois.**
    - A projeção por audiência, o `hash_visao` e a névoa (CB12): frente 3. Até lá, o lote dos jogadores leva os eventos com o mapa dos jogadores.
    - As declarações escondidas do Tick simultâneo até o Tick fechar (N8): frente 4. Aqui a declaração é um evento à vista.

## O que o servidor recebe

1. O instantâneo (`encode`/`decode`), para a coluna `combate.instantaneo`.
2. O JSON da intenção. O identificador do cliente, que evita repetir a mesma intenção, fica fora do motor.
   - Na função do servidor (`mesa-intencao`), a intenção chega como o corpo cru do `POST`, byte a byte, e a chamada vai na URL: `?acao=intencao&combate=<uuid>&id=<uuid>` (o `id` é o identificador do cliente) e `?acao=novo_combate&mesa=<uuid>&mapa=<uuid>&sistema=pgr|simplificado`. Não vai num JSON da chamada porque o `JSON.parse` do JavaScript aceita o que a leitura estrita do motor recusa (o `-0`, o BOM, o escape desnecessário), e a recusa tem de ser a do motor, com a frase dele. O papel nunca vem do pedido: a função o tira do banco (hoje só o Mestre do combate entra). A intenção `desfazer` vai para o `desfazer` do motor, pelo base mais novo e descendo.
3. Na função, as chamadas ao Wasm (`board::wire`, pelo crate `centelha-mesa-wasm`, que `cargo xtask mesa` monta fora do site, com teto próprio):
   - `intencao(instantaneo, mapa_json, papel, intencao_json)` devolve `{"eventos":[...],"hash","instantaneo"}` ou `{"recusa","frase"}`. O `papel` é `mestre` ou `jogador:N`, dado pelo banco (o N é de `grid_jogador`), com leitura estrita (sem espaço, sem sinal, sem zero à esquerda, dentro do `u32`). O instantâneo vai em base64 padrão. O `grid_anexar_eventos` grava os eventos em ordem de `seq`.
   - `novo_combate(mapa_json, sistema)`, com `pgr` ou `simplificado`.
   - `desfazer(base, mapa_json, papel, eventos_json, intencao_json)`, com o instantâneo do começo de um Tick (ou o do combate novo) e a lista dos eventos depois dele. Recebe a intenção `desfazer` como ela chega do navegador, e não o `seq` como número (`undo_by_intent`). A ordem da conferência: a leitura estrita, o tipo (outra intenção dá `nao_e_desfazer`), o papel (só o Mestre) e as regras do item 8. Aceita também a intenção `restaurar`, com `restaurado` na resposta. Com `"ate"`, ela desfaz de uma vez o `evento` e os `esbarrou` que vieram depois dele, até o `ate`, com um `desfeito` por evento.
   - `refazer(base, mapa_json, eventos_json)`, para quando o instantâneo gravado não bate com o último `seq`, e `aplicar(instantaneo, mapa_json, evento_json)`; os dois respondem `{"erro","frase"}` quando falham.
   - O `aplicar` é para o Mestre e para a conferência. No navegador do jogador, ele espera a frente 3: com o mapa dos jogadores, o estado e o hash dele não batem com os do servidor.
4. As fixtures em `crates/centelha-grid/tests/fixtures/mesa/`: o mapa, um exemplo de cada evento e de cada intenção, uma partida pelas chamadas (com o instantâneo e o hash de cada passo) e as leituras recusadas, para testar a cola do servidor sem o motor. O teste as gera pelo motor e confere byte a byte; nunca se editam à mão (o `LEIA-ME.md` da pasta diz como usar).

## Fatias (um PR cada)

1. `Board`, `Piece`, `encode` e `decode` (com o relógio e as portas), `read` com o mapa, e o hash, com a ida e volta e o arquivo hostil.
2. `Intent`, `validate` e `apply` para pôr, tirar, mover, virar, a porta e os eventos do relógio, com o dono e o papel.
3. A iniciativa, o `CloseTick` com o instantâneo do Tick, e o desfazer.
4. O JSON do evento e da intenção e as fixtures.

## Consequências

- O estado do combate tem um dono só, o motor, e um caminho só para mudar: o evento.
- O servidor pode ganhar as tabelas e o `grid_anexar_eventos` com o formato da fatia 4, sem esperar a projeção.
- Toda versão de evento gravada em combate vira compromisso: o `apply` dela não sai enquanto houver combate com ela.
- O desfazer linear é simples de ler e de gravar, mas não volta um passo do meio da fila. O Mestre volta até ele, e o que vinha depois se pede de novo.
- A mesa do Mestre fala com o servidor pelo pacote próprio da página (`centelha-mesa-combate`): a função `mesa-intencao` para as intenções e o banco (`grid_visao_atual`, `grid_eventos_desde` e o mapa) para abrir e conferir. Usa o cliente do Supabase e a `Auth` do site, e por isso o pacote cresceu uns 75 KB com gzip (tarefa 136, teto em `tools/ci/tetos.json`). O canal `combate:<id>:jogadores` leva só o lote da vista dos jogadores: o Mestre o usa como aviso de que há eventos novos e os lê por número. O que o Mestre faz fora da vista dos jogadores não gera mensagem, e o pulso de 30 s cobre (o Mestre em dois aparelhos pode ver o gesto do outro com até 30 s de atraso).
