# Glossário · português para inglês

Fonte única dos nomes dos termos do jogo no código (R8): o identificador em inglês sai daqui. Os dados continuam em português; a tradução fica na leitura (`serde(rename)`). Termo que não está aqui: pedir a inclusão antes de inventar.

Estado: **aprovado em 25/11/2026; é regra.** Identificador de termo do jogo sai desta tabela; nome fora dela, só depois de entrar aqui. Os acréscimos das seções de criaturas e derivados seguem a mesma regra. A coluna "nome próprio" marca o que NÃO se traduz.

`gm_compendium_entry` é o nome do Códice do Mestre no código; a tabela do banco não muda e o seu nome só aparece nos lugares que o ADR 0011 aceita (as constantes do `centelha-supabase` e a referência do Escudo). `melee` (Armas) foi conferido no livro: a Habilidade Armas não cobre lançar a arma, que é Arremesso (`throwing`).

## Termos centrais

| Português | Inglês no código | Nome próprio | Nota |
|---|---|---|---|
| Centelha (o jogo) | `Centelha` | sim | nome do jogo e dos crates |
| Centelha (o nível de poder) | `spark` | | `escalaCentelha` vira `spark_scale` |
| Proeza | `feat` | | |
| Técnica | `technique` | | |
| Caminho | `path` | | a trilha do Caminho: `track` (`trilha`) |
| Arte | `art` | | as Artes mágicas; `artes-grid` vira `art_grid` |
| Efeito | `effect` | | |
| Dano do personagem (as três marcas na ficha) | `harm` | | |
| Desgaste | `strain` | | |
| Absorção | `soak` | | |
| Defesa | `defense` | | Defesa Mental: `mental_defense`; Social: `social_defense`; de agarrão: `grapple_defense` |
| Tick | `tick` | | unidade de tempo do combate |
| Margem | `margin` | | |
| Habilidade | `skill` | | Habilidade Secundária: `secondary_skill` |
| Atributo | `attribute` | | |
| Virtude | `virtue` | | |
| Força de Vontade | `willpower` | | |
| Iniciativa | `initiative` | | |
| entrada na luta (o Tick pela iniciativa) | `entry` (`Entry`, `join_at`) | | o degrau de 6 pontos de atraso: `steps` |
| contrapé | `off_balance` | | |
| ordem de declaração (no Tick) | `declaration_order` (`DeclareKey`) | | o 1d6 de desempate da mesa: `roll` |
| Pool (parada de dados) | `pool` | | |
| Dificuldade | `difficulty` | | |
| Modos de dano | `damage_modes` | | |
| Nível de Perfuração | `pierce_level` | | |
| Penetração | `penetration` | | |
| Energia | `energy` | | |
| Mana | `mana` | | |
| Integridade | `integrity` | | também é Habilidade |
| Especialidade | `specialty` | | |
| Nível | `level` | | |
| Firula | `flourish` | | |
| Valor Passivo | `passive_value` | | |
| Tamanho | `size` | | |
| Velocidade (custo em Ticks) | `speed` | | |
| Condição | `condition` | | |
| Ferimento | `wound` | | |
| Vida e as marcas de dano da peça | `Wounds` (`hp`, `max`) | | ADR 0021; a marca: `Harm::{Nonlethal, Lethal, Aggravated}` (não letal, letal, agravado) |
| os estados pela Vida | `WoundState` | | Saudável `Healthy`, Machucado `Hurt`, Grave `Severe`, Crítico `Critical`, Desacordado `Unconscious`, Incapacitado `Incapacitated` |
| o limite da morte | `death_line` | | a Vida em que se morre |
| só derrubar | `knock_out` | | o dano não letal que para em 0 |
| Criatura | `creature` | | |
| Bestiário | `bestiary` | | |
| Ameaça | `threat` | | campo `ameaca` da criatura |
| Couraça | `carapace` | | `perfilCouraca`: `carapace_profile` |
| Ficha | `character_sheet` | | `ficha-engine`: `sheet` no módulo |
| Personagem | `character` | | |
| Mesa | `table` | | a sessão de jogo; no banco, o nome da tabela fica como está |
| Mestre | `game_master` | | |
| Jogador | `player` | | |
| Grid | `grid` | | o tabuleiro da mesa |
| Arena | `arena` | | |
| Peça (token) | `token` | | |
| Lado do ataque | `Side` | | no Grid, de onde vem o ataque em relação à direção do alvo (ADR 0015) |
| Frente | `front` | | lado do ataque (`Side::Front`) |
| Flanco | `flank` | | lado do ataque (`Side::Flank`) |
| Costas | `rear` | | lado do ataque (`Side::Rear`) |
| Forma (da peça no chão) | `Shape` | | no Grid, círculo ou cápsula; não confundir com a forma de criatura (`form`) |
| Ao alcance | `within` | | no Grid, de borda a borda, a borda incluída |
| Colado | `close` | | no Grid, a até 1 m de borda a borda (`is_close`) |
| a colada (o que barra o caminho e já está junto da peça no começo dele) | `glued` | | ADR 0018, item 11: a menos de 1 cm de encostar; barra o ponto inteiro, e a peça pode sair dela. Não confundir com `Colado` (`close`) |
| enxame, o raio do indivíduo (da peça) | `swarm` / `"enxame"`; na vista do dono, `passes` / `"passa"` | | na peça do Grid: que ela é um enxame e por onde passa; a base (`radius`) é a da porção |
| muro ou degrau baixo (do enxame) | `low`, `LOW_CM` | | até que altura o enxame sobe e desce, como terreno difícil |
| Área (de efeito, no Grid) | `Area` | | um molde do Arcano posto no chão |
| Explosão / Leque / Linha (moldes) | `Burst` / `Fan` / `Line` | | `arcano.moldes.lista` |
| faixa de dano da área (inteiro, metade, metade com teste, fora) | `AreaBand` (`Full`, `Half`, `Light`, `Out`) | | pela fração do corpo dentro |
| área no chão (com altura) | `fraction_on_ground` | | R80: a área acompanha o chão de cada ponto e pega até a altura que quem chama dá (`area_height`) |
| o corpo na área no chão (pé, altura, voa) | `Standing` (`foot`, `height`, `flying`) | | R80 (GitLab 196): quem voa nunca é pego por área no chão |
| área de contato (tremor, ácido, gelo, eletricidade) | `AREA_CONTACT_CM` | | altura 0: só quem toca o chão |
| área que pega acima do chão (fogo e lava, espinhos, frio intenso) | `AREA_ABOVE_GROUND_CM` | | 50 cm, salvo quando a Arte diz outro número (GitLab 202) |
| a menor altura do voo | `FLY_MIN_CM` | | 50 cm acima do chão (R80, GitLab 196) |
| Muro | `Wall` | | no Grid, segmento com espessura que barra |
| Linha de visão / ver (no Grid) | `Sight` (`sees`, `clear`) | | CB3; as duas peças se veem se uma vê alguma coluna da silhueta da outra |
| terreno difícil | `difficult` | | no Grid, polígono onde o passo custa o dobro |
| Mapa (do Grid) | `Map` | | o `mapa.json`: regiões, muros e beiras, em centímetros |
| beira (de plataforma) | `edge` | | no Grid, barra o caminho como muro de espessura 0; sem altura, não tapa |
| abertura (porta ou janela, no Grid) | `Opening` (`OpeningKind::Door`, `Window`) | | `mapa.json` versão 4: um muro com `tipo`, `estado`, `secreta` e `quem_abre` (CB12) |
| porta | `Door` / `"tipo": "porta"` | | fechada barra o caminho e tapa a visão; aberta não barra nada |
| janela | `Window` / `"tipo": "janela"` | | barra o caminho e deixa passar a visão, aberta ou fechada |
| passar pela janela | `DoorUse::Pass`, `DoorAction::Pass` / `"passar"` | | 2 Ticks, só com ela aberta; o que houve com cada peça é o `Through` (`"janelas"` do `tick`, só do Mestre) |
| porta secreta | `Opening::secret` / `"secreta"` | | começa fechada; na versão dos jogadores (`Map::for_players`) chega como muro comum |
| estado da porta (aberta, fechada) | `DoorState` (`Open`, `Closed`) / `"estado"` | | o inicial vem do mapa, os da partida vêm da mesa |
| quem abre (o Mestre, todos) | `Opener` (`Master`, `Everyone`) / `"quem_abre"` | | `"mestre"` ou `"todos"` |
| versão dos jogadores (do mapa) | `Map::for_players`, `players_json`, `players_text` | | CB12: o que vai ao navegador do jogador, sem o que o Mestre esconde; o `players_text` escreve o mapa que já é o dos jogadores, e sem abertura a versão cai para 3 |
| peça escondida (do Mestre) | `hidden`, `Board::hidden` | | ADR 0018, item 14: o Mestre tira a peça dele da vista dos jogadores; não tem relação com a Furtividade (`stealth`) do livro: esconder é decisão do Mestre na mesa, não teste |
| esconder | `Hide` / `"esconder"` | | a intenção do Mestre; dá o evento `escondida` |
| mostrar | `Show` / `"mostrar"` | | a intenção do Mestre; dá o evento `mostrada` |
| pôr escondida | `PlaceHidden` / `"por_escondida"` | | a `colocada` e a `escondida` sem marca numa intenção só |
| compilado (do mapa) | `Compiled` (`compiled`) | | ADR 0016: o binário com o que o editor calcula (regiões limpas, área andável e triângulos) |
| público (do compilado: Mestre, jogadores) | `Audience` (`Master`, `Players`) | | um compilado por público; o dos jogadores sai só do `for_players` |
| camada (do compilado) | `Layer` | | uma região de piso ou de terreno difícil, limpa e unida |
| classe de raio | `RadiusClass` | | a área andável e os triângulos para uma peça de um raio |
| revelar (a porta secreta) | `Map::reveal` | | o Mestre mostra a porta: ela deixa de ser secreta e passa a chegar aos jogadores |
| a porta em jogo (o estado das aberturas na partida) | `Doors` (`DoorNow`, `door`) | | aberta ou fechada e, na secreta, se já foi revelada: `revealed` |
| abrir, fechar, revelar (na partida) | `DoorAction` (`Open`, `Close`, `Reveal`) | | |
| quem mexe na porta (o Mestre, uma peça do Mestre, um jogador) | `DoorActor` (`Master`, `Npc`, `Player`) | | NPC é a peça do Mestre |
| ver o trecho (da porta) | `sees_opening` | | |
| alcançar a porta (para abrir ou fechar) | `reaches_opening` | | o alcance de toque (`touch_reach`: só o corpo, sem a arma), de borda a borda até o vão |
| estado da mesa (um combate num valor) | `Board` (`board`) | | ADR 0017 |
| peça no tabuleiro (corpo, direção, dono, passos e chaves) | `Piece` | | a peça do Tick é o `Body` |
| dono da peça (o Mestre ou um jogador) | `Owner` (`Master`, `Player`) | | o jogador pelo número do membro da mesa |
| instantâneo (do estado da mesa) | `Board::encode` / `Board::decode` | | cache; a verdade são os eventos |
| intenção (o que o navegador pede à mesa) | `Intent` | | validada por `validate`, que devolve os eventos ou a recusa (`Refusal`) |
| evento da mesa | `Event` / `EventKind` | | `tipo` no JSON: `colocada`, `retirada`, `movida`, `reposicionada`, `virada`, `relogio`, `porta`... |
| papel (o Mestre ou um jogador) | `Role` (`Master`, `Player`) | | vem do banco, pela conta do JWT, nunca do corpo do pedido |
| o mapa dos jogadores no banco (o texto, a versão, a mensagem) | `grid_mapa_jogadores`, `mseq`, evento `mapa` (`m`, `a`, `t`) | | nomes do banco; ao lado do `aseq` (a vista) e do `nseq` (nome e arte, e o encerrar e o reabrir). CONTRACTS, "O mapa dos jogadores" |
| o jogador na mesa (o N, a jogada, a ação e a chave de abrir) | `grid_jogador` (`n`), `grid_jogada`, `?acao=jogada`, `MESA_JOGADOR` | | nomes do banco e da função, em português; o N é o do `jogador:N`. CONTRACTS, "O jogador na mesa" e "A jogada" |
| os combates da mesa (a lista do Mestre, a dos jogadores e o que está mostrado) | `grid_combates_do_mestre`, `grid_combates_da_mesa`, `grid_mostrar_combate`, `grid_encerrar_combate`, `grid_combate_mostrado` | | nomes do banco. CONTRACTS, "Os combates da mesa" |
| reposicionar (o Mestre põe a peça noutro lugar, sem caminho) | `Intent::Reposition` / `EventKind::Repositioned` | | mantém o tempo da peça no relógio |
| ordem do Tick (o movimento pedido para o Tick) | `Intent::Order` / `EventKind::Ordered` / `Board::orders` | | a ordem é `tick::Order`; vale no fechamento |
| fechar o Tick | `Intent::CloseTick` / `EventKind::TickClosed` | | o evento traz as posições, sem rodar o Tick de novo |
| entrada na luta pela iniciativa (na mesa) | `Intent::Initiative` / `EventKind::Entered` (`Entering`) | | |
| desfazer / refazer pelo histórico | `undo` / `replay` / `EventKind::Reverted` | | só o último evento que ainda vale |
| o JSON da mesa (evento, intenção, as chamadas do servidor) | `board::wire` | | `novo_combate`, `intencao`, `desfazer`, `refazer`, `aplicar` são `new_combat`, `intent`, `undo`, `replay`, `apply`; `intencao_jogador` é `player_intent` |
| papel (mestre, jogador:N) | `Role`, `role_from_text` | | |
| vista (o que uma audiência vê do estado da mesa) | `View` (`board::view`) | | ADR 0018; vai ao jogador no lugar do estado inteiro |
| audiência (da vista: os jogadores; jogador:N reservado) | `board::view::Audience` (`Players`) | | não é o público do compilado (`compiled::Audience`); o Mestre não tem vista |
| projeção (o estado visto por uma audiência) | `project` | | pura: estado, mapa e vista anterior |
| hash da vista | `view_hash` (`View::hash`, `view_hash_text`) / `"hash_visao"` | | XXH64 dos bytes canônicos da vista |
| marca "visto por último" | `LastSeen` | | onde e em que Tick o grupo viu a peça pela última vez |
| apareceu (no lote da vista) | `Appeared` | | fatia b |
| sumiu (no lote da vista) | `Vanished` | | fatia b |
| lote da vista | `ViewBatch` (`board::batch`) | | fatia b: a diferença e a narração, ou a vista inteira; o `aseq` é do servidor, fora do lote |
| mudou (no lote da vista) | `Changed` | | fatia b: a peça inteira, nova |
| diferença (do lote: o que leva a vista anterior à nova) | `diff`, `Change` / `ViewBatch::Diff` | | fatia b; função só das duas vistas |
| narração (do lote: os eventos do grupo que a diferença não diz) | `narrate`, `narration` | | fatia b; sem o `seq` |
| filtrar (a chamada do lote) | `filter` | | fatia b; `filtrar` no wasm da mesa |
| grupo (as peças cuja vista vai aos jogadores) | `party` | | as peças de jogador e os aliados (fatia d3); os olhos do grupo são todos os aliados, escondidos ou não |
| aliado (o NPC que o Mestre marca para dar vista ao grupo) | `ally`, `Board::allies` | | ADR 0018, item 15; o padrão é desmarcado |
| aliada, no movimento (a peça do mesmo lado) | `side` igual | | deixa passar quem anda, que não termina sobre ela (`OnAlly` / `"sobre_aliado"`); não é a marca de `aliado` do Mestre, que só dá vista |
| aliar, desaliar | `Ally` / `"aliar"`, `Unally` / `"desaliar"` | | as intenções do Mestre; dão os eventos `aliado` e `sem_aliado` |
| mostra as intenções (do aliado) | `shows_intents` / `"mostra_intencoes"` | | o grupo vê fase, ordem, alcance e passos do aliado; não é a `Intent` da mesa |
| esbarrou (o encontro com o que o grupo não vê) | `Bumped` / `"esbarrou"`, com `into` / `"em"` | | ADR 0018, item 11: evento do Mestre, não narrado; `em` é `Bump::Piece` / `{"peca":N}`, a peça junto da qual a peça do jogador parou, ou `Bump::Wall` / `{"muro":N}`, a porta fechada que o grupo não vê (o muro no número do Mestre, fatia c3); desde a fatia c4, sai também depois do `tick`, para a peça que o grupo via, de jogador ou do Mestre, que uma que ele não via barrou, tirou do lugar ou deixou colada nela; desde a fatia c6, o `tick` também dá `Bump::Wall` na porta fechada (comum ou secreta revelada) que o grupo não via e em que uma peça à vista terminou encostada |
| esbarrões omitidos | `BumpsOmitted` / `"esbarroes_omitidos"`, com `count` / `"quantos"` | | evento do Mestre, não narrado: quantos `esbarrou` ficaram fora do fechamento do Tick por não caberem no limite do fechamento do Tick (256) |
| marca, ir até a (o alvo que sai da vista) | `Ordered` com `Order::GoTo` | | ADR 0018, item 11, fatia c4: a ordem de `encontro` ou `seguir` da peça do jogador cujo alvo sai da vista do grupo vira, na mesma intenção, a de ir até onde o grupo o viu por último |
| prévia (do jogador) | `preview`, `board::preview` | | ADR 0018, item 11, fatia c3: a recusa que o servidor daria, calculada pela vista do grupo e pelo mapa dos jogadores |
| intenção do jogador (a chamada) | `player_intent` / `intencao_jogador` | | ADR 0018, item 11, fatia c5: a intenção nos números da audiência; ao jogador vai só o bloco `jogador` |
| teto da intenção do jogador | `MAX_PLAYER_INTENT_BYTES` | | 8 KiB; acima, `intencao_grande` |
| renumerar a intenção (da audiência ao motor) | `renumber_intent` (`board::number`) | | a peça, a peça da `porta` e o `alvo` da ordem |
| não é jogador, intenção grande, erro do servidor | `"nao_e_jogador"`, `"intencao_grande"`, `"erro_do_servidor"` | | os códigos da `intencao_jogador`; `erro_do_servidor` só no bloco `jogador`, no lugar da falha do servidor |
| mapa dos jogadores (a chamada) | `players_map` / `mapa_jogadores` | | ADR 0018, item 12: o mapa com as secretas não reveladas como muro, o que vai ao navegador do jogador |
| aliado (na vista) | `SeenPiece::ally` / `"aliado"` | | ADR 0018, fatia c3: a marca da peça à vista que é aliada do grupo, com ou sem as intenções |
| modo (da vista) | `mode` / `"modo"` | | `"pgr"` ou `"simplificado"`, o sistema do combate, que a prévia precisa para as recusas do relógio |
| código da recusa | `refusal_code` | | estável, em português com sublinhado |
| histórico (a lista de eventos) | `log_from_json` | | |
| região (piso, terreno difícil) | `Region` (`Floor`, `Difficult`) | | polígono do mapa |
| chão (com altura) | `Ground` | | no Grid, os níveis do chão; fora deles, altura 0 |
| nível do chão | `GroundLevel` | | polígono com altura constante ou rampa; não confundir com `level` (o Nível de poder) |
| chão conhecido (as células que o grupo já viu) | `known::KnownFloor`, `FloorEye` | | um bit por célula de 25 cm do mapa dos jogadores; só cresce |
| chão visto (na vista e no lote) | `board::floor::SeenFloor`, `FloorGain` / `"chao"` | | o chão conhecido com o que há em cada célula, as beiras e as alturas dos muros vistos de perto |
| plano (a altura do chão em volta de um ponto) | `ground::Plane` / `"planos"` | | a inclinação na forma reduzida, sem dizer onde a rampa acaba |
| rampa | `Ramp` (de `Slope`) | | altura linear ao longo de um eixo |
| degrau | `step_up_cm` | | o que a peça sobe andando (CB10) |
| descida (andando) | `step_down_cm` | | a maior descida que ainda é andar; acima, é salto (R73) |
| saltar para baixo | `JumpDown` / `check_climb_jump` | | a descida maior que `step_down_cm` (ver descida, acima), declarada na ordem: beira, pouso e altura; o salto encerra o Tick (fatia 5c) |
| declarar o salto | `jump` (na ordem) | | em `GoTo`, `GoAlong` e `Approach`; sem ele, a descida grande é barrada como antes |
| Quedas, dano da queda | `fall`, `full_damage`, `Damage` (`dice`, `flat`) | | a escada do livro (`LADDER`) até 30 m e a tabela das grandes alturas (`HIGH_TABLE`, `high_damage`) acima, em cm |
| Aterrissar | `Landing::Land` | | quem cai livre e consciente testa; alcançou a Dificuldade (`difficulty`), de pé; cada 6 acima (`MARGIN_STEP`) tira 1d6 |
| Despencar | `Landing::Plummet` | | sem teste, o dano inteiro, sempre Caído |
| total para chegar sem dano | `clean_total` | | o menor total do Aterrissar que zera o dano |
| Absorção da queda (Centelha) | `spark_absorption`, `final_damage` | | 2 por ponto de Centelha; nem Vigor nem armadura |
| fator do Tamanho (na queda) | `size_factor` / `size_damage` | | Minúsculo 0, Miúdo ¼, Pequeno ½, Médio ou maior 1, nos dados e no fixo, para baixo (R77) |
| tempo da queda | `air_ticks`, `recovery_ticks`, `interrupts`, `recovery_limits` | | os Ticks no ar, a Recuperação e a ação interrompida, pela altura inteira e pelo Tamanho (GitLab 191 e 200) |
| a queda (o resultado) / Caído | `Fall` / `prone` | | `fall`: a altura que sobrou, o dano bruto e Caído (houve dano antes da Absorção) |
| régua de uma ação (Preparo, Golpe e Recuperação em Ticks inteiros) | `Timing` (`windup`, `blows`, `recovery`, `speed`) | | a fita do tempo; `flurry` (Rajada), `aim` (Mirar), `dual` (empunhadura dupla), `phase` (`TimingPhase`) |
| linha do livro em Ticks | `BookLine`, `book_line`, `weapon_line`, `creature_line` (`centelha_engine::ticks`) | | a fronteira dos dados para o Grid: recusa número quebrado (`TickError::Fraction`) e arma sem linha no livro (`NoBookLine`) |
| arma a distância (tiro e arremesso) | `ranged` (`BookLine`, `ActionKind::Strike`) | | pela classe de tempo (`sheet_time_class`): `distancia` ou `arremesso`; não investe (`ClockRefusal::ChargeNeedsMelee`) |
| recarga (a besta) | `reload` (`BookLine`, `ActionKind::Strike`), `MoveRefusal::Reload` | | a tag `recarga` do catálogo; o Preparo não anda (L10) |
| relógio da mesa / tempo de uma peça | `Clock` / `PieceClock` | | a fita do tempo; o sistema é `Mode` (`Pgr`, `Simplified`) |
| declarar a ação / a ação em curso | `ClockEvent::Declare` / `Action` (`timing`, `kind`) | | |
| tipo da ação: ataque, Corrida, Salto | `ActionKind` (`Strike { charge, jumping, off_hand_guard, dual, ranged, reload }`, `Run`, `Jump`) | | `off_hand_guard`: golpeia com uma mão e guarda com a outra arma (o −4 do Golpe vira −2); `dual`: a empunhadura dupla |
| a outra ação (o que o jogador descreve e o Mestre aceita) | `ActionKind::Other` | | JSON: `outra`; o Golpe dela se escreve "Tick da Ação" na tela |
| usar a porta na luta (abrir, fechar, fechar depressa) | `Order::Use`, `ActionKind::Door`, `DoorUse` (`Open`, `Close`, `Slam`) | | JSON: `usar`, `porta`, `abrir`, `fechar`, `fechar_depressa`; o Golpe dela se escreve "Tick da Ação" na tela |
| ação fora de hora (andar, sair da área, outra) | `ClockEvent::OffBeat` / `OffBeat` (`Move`, `AreaDodge`, `Other`) | | paga em dívida (`Clock::debt`); `AreaDodge` é o desvio de área, fora da trava de uma por ação |
| o espelho (atrasa a ação) | `ClockEvent::Delay` | | no Preparo, ou entre os Golpes da Rajada (empurra os que faltam) |
| a ação cai pelo limiar | `ClockEvent::Dropped` | | o teste do golpe no Preparo falhou; só no P/G/R |
| desistir (no Preparo) | `ClockEvent::GiveUp` | | livre no Tick de agora, sem atacar nesse Tick; a Corrida para a qualquer Tick, o Salto nunca |
| sem alvo ao alcance (a Rajada perde os golpes restantes) | `ClockEvent::NoTarget` | | |
| a queda no relógio / Recuperação da queda | `ClockEvent::Fall` / `TimingPhase::FallRest` | | L9 |
| a trava que recusou | `ClockRefusal` | | cada recusa diz a trava (`OneOffBeatPerAction`, `WindupDoesNotReact`, `BeforeFirstAction`...) |
| os passos da ficha no Tick | `Pace` (`movement_cm`, `dash_cm`, `run_cm`) | | Deslocamento de Batalha, Arranque e Corrida, em cm por Tick |
| o passo de quem corre no Tick | `Stride` (`Dash`, `Run`), `Clock::stride` | | Arranque ou Corrida (L12) |
| a régua da Corrida e do Salto | `MOVEMENT_TIMING` | | Velocidade 3: Preparo 2, Golpe 1, Recuperação 0 (leitura do Grid) |
| mapa por partes (o editor monta o mapa) | `Map::from_parts`, `Parts` (`RegionPart`, `WallPart`, `OpeningPart`), `Map::parts` | | sai sempre na versão 4, com as conferências da leitura do `mapa.json` |
| desenho (o mapa que o Mestre edita, ADR 0023) | `Drawing`, `DrawnWall`, `Gap` (`centelha-mapas`) | | o texto guardado tem `"desenho": 1`; a porta é um vão dentro do muro inteiro, e o `mapa.json` sai dele (`combat_text`) |
| desenho trancado (só para ver) | `Opened::locked`, `Refusal::Locked` | | tem algo que este editor não conhece: nunca se salva por cima |
| encaixe do ponteiro | `snap` | | o vértice, depois o muro, depois a grade de 50 cm, que só ajuda a desenhar |
| quadro do editor (a ferramenta na mão, o gesto pela metade e a escolha) | `Board` (`centelha_mapas::board`), `Tool`, `Shown` | | não é o `Board` do combate; o que se vê no meio do gesto sai da mesma conta que o grava |
| nível, rampa e beira do desenho | `Tool::Level`, `Tool::Ramp`, `Tool::Edge` | | o nível é um piso com altura; a beira barra a passagem e não tapa a visão |
| objeto do desenho (a mesa, o caixote, o barril) | `Tool::Object`, `Part::Object`, `centelha_mapas::objects` | | nasce com a medida de costume do tipo; o motor guarda só o contorno |
| imagem do Mestre, ou imagem-guia (por baixo do desenho) | `Guide`, `FileId` (`centelha_mapas::guide`) | | só do Mestre; campo `imagem` do desenho |
| ver como o grupo | `group_view` (`centelha_mapas::make`) | | o mapa pela conta do servidor (`Map::for_players`); só se olha |
| porta secreta à vista (aviso do editor) | `Warning::SecretShows` | | na versão dos jogadores ela não some dentro da parede |
| mapas que servem (os do Mestre na escolha do combate novo) | `Mine`, `Check` (`centelha_telas::combates::mine`) | | quem confere é o pacote dos mapas; o que passou fica anotado no navegador |
| câmera do editor | `View` (`centelha_mapas::view`) | | em pixels por cm |
| folha (o mapa aberto, com a versão que se conhece) | `Sheet` (`centelha_telas::mapas::editor`) | | o texto sem resposta vai de novo antes do novo |
| fresta (aviso do editor) | `Warning::Chink` | | a ponta de um muro a até 30 cm do outro, sem encostar |
| teto da queda | `FALL_DAMAGE_CEILING` | | o "teto em 355" do livro |
| altura da queda | `fall_height` | | só a medida; o dano é do motor de regras |
| apoio (bípede, quadrúpede, outro) | `Support` (`Biped`, `Quadruped`, `Other`) | | `corpo.apoio` da ficha de criatura |
| custo da subida | `climb_cost` | | k vezes o que sobe; k = 2, ou 1,5 no quadrúpede (R74, R75) |
| paredão | `steep` | | rampa acima de 45° subindo, ou acima de 60° descendo (R78), na direção andada |
| ganho da descida | `descent_gain` | | R78: 0,25 × o que desce na rampa, até 0,25 × o plano |
| teste da descida (Equilíbrio, na entrada da rampa) | `DescentCheck` (`descent_checks`) | | R78: Dificuldade 5 de 45° a 52°, 10 de 52° a 60° |
| faixa de voo (no chão, Rente, No ar, Alto) | `FlightBand` (`Grounded`, `Low`, `Aloft`, `High`) | | CB10 (R73, A3): pela elevação do pé sobre o chão; cada faixa começa onde a de baixo acaba, e o número que a fecha ainda é dela |
| Rente (o topo da faixa) | `low_band_cm` | | 2 m na referência, escalado pela altura de quem voa, e nunca abaixo de 1 m (`LOW_BAND_MIN_CM`, GitLab 203) |
| terreno alto | `high_ground` / `high_ground_cm` | | o −2 do livro; o desnível escala pela altura de quem defende (R73, A6); quem voa Rente não dá |
| alcance com altura | `reaches` | | CB4 (R79): a distância de borda a borda em 3D entre os corpos, em qualquer direção, até o alcance |
| Golpe saltando | `reaches_jumping` | | R79 (GitLab 194): o Preparo gasto saltando; no Tick do Golpe o alcance para cima soma o Salto vertical |
| peça na visão com altura | `Viewer` | | centro, raio, pé e altura do corpo (CB3, fatia 5b) |
| cobertura (a medida) | `Sight::cover` / `CoverReading` | | CB11: a fração coberta em milésimos, o nível e o aviso de limítrofe |
| nível da cobertura (sem, parcial, pesada, total) | `CoverLevel` (`Open`, `Partial`, `Heavy`, `Total`) | | parcial +2 a partir de 30%, pesada +4 a partir de 70%; total só sem linha de visão |
| limítrofe (cobertura) | `borderline` | | a menos de 5 pontos de um limite (`BORDERLINE_COVER_MILLIS`) |
| criatura no caminho (cobertura) | `Bystander` / `Sight::creature_cover` | | CB11, R80: o corpo e se está Caída; cobre até parcial, e a Caída não cobre |
| cobertura com as criaturas | `Sight::cover_with_bystanders` | | R80: a maior entre a dos muros e chão e a das criaturas |
| o que o chão tapa (numa coluna) | `Shade` (`Clear`, `Below`, `Full`) | | `Ground::shade`: o limiar de altura abaixo do qual o chão tapa |
| altura da peça caída | `lying_height` | | a menor entre largura, comprimento e altura (R73, A2) |
| teto (da região de piso) | `ceiling`, `ceiling_at` / `"teto"` | | ADR 0024, `mapa.json` versão 7: a altura absoluta em que se anda de cabeça para baixo |
| escalada (como a peça escala) | `Climbing`, `Climber` / `"escalada"` | | ADR 0024: os passos na parede e no teto, e se vai ao teto |
| apoio fora do chão (parede, teto) | `Hold` (`Wall`, `Ceiling`), `Face` / `"apoio"` no evento | | ADR 0024; não é o `Support`, o apoio do corpo |
| apoio na vista dos jogadores | `SeenHold` (`Wall`, `Ceiling`) / `"no_alto"` | | ADR 0024, item 7: as pontas do muro no mapa deles, e não o número |
| postura do corpo no apoio (de pé, pendurado, deitado para fora da parede) | `Stance` (`Upright`, `Hung`, `Flat`) | | ADR 0024: como a visão, o alcance e as áreas leem o corpo; não é a postura da ficha |
| despencar da parede ou do teto (`despencou`) | `Fell`, `Fall` | | ADR 0024; não é o `Downed`, o ficar Caído |
| base e topo do muro | `with_heights`, `heights` | | `base` e `topo` no `mapa.json` versão 3 |
| Alcance (do ataque, no Grid) | `reach` | | de borda a borda |
| contornar (quem persegue com a reta barrada) | `Route` (`Along`, `Wait`), `way::chase` | | ADR 0025: o caminho só existe durante a conta do Tick; `Wait` é quem o limite de células deixou para o Tick seguinte |
| ordem de movimento no Tick (ir a, ir por um caminho, ir de encontro, seguir) | `Order` (`GoTo`, `GoAlong`, `Approach`, `Follow`) | | `GoTo`, `GoAlong` e `Approach` levam `jump` (declarar o salto) |
| peça no Tick / chão do Tick | `Body` / `Field` | | |
| resultado do Tick | `TickOutcome` / `resolve_tick_full` | | as posições, as quedas (`drops`) e, desde a fatia c4 do ADR 0018, quem barrou cada peça no caminho (`hits`) do Tick; `resolve_tick` dá só as posições |
| Encontro | `encounter` | | |
| Combatente | `combatant` | | |
| Lance (resolver golpe) | `strike` | | `lance.ts` |
| Golpe | `blow` | | |
| Arma | `weapon` | | |
| Armadura | `armor` | | |
| Escudo | `shield` | | |
| Equipamento | `equipment` | | |
| Raça | `ancestry` | | `racas.json` |
| Antecedente | `background` | | |
| Horda | `horde` | | |
| Sangramento | `bleeding` | | |
| Quase acerto | `near_miss` | | |
| Acaso (gerador aleatório) | `rng` | | `Mulberry32` |
| Códice do Mestre | `gm_compendium_entry` | | a tabela do banco guarda o nome do site atual, só nos lugares do ADR 0011 |

## Atributos

| Português | Inglês | Grupo |
|---|---|---|
| Força | `strength` | físico (`physical`) |
| Destreza | `dexterity` | físico |
| Vigor | `stamina` | físico |
| Influência | `influence` | social (`social`) |
| Perspicácia | `insight` | social |
| Compostura | `composure` | social |
| Percepção | `perception` | mental (`mental`) |
| Inteligência | `intelligence` | mental |
| Raciocínio | `wits` | mental |

## Habilidades

| Português | Inglês | Português | Inglês |
|---|---|---|---|
| Briga | `brawl` | Persuasão | `persuasion` |
| Armas | `melee` | Oratória | `oratory` |
| Arremesso | `throwing` | Sociabilidade | `socializing` |
| Atirador | `marksmanship` | Empatia | `empathy` |
| Esquiva | `dodge` | Manha | `streetwise` |
| Bloqueio | `block` | Política | `politics` |
| Atletismo | `athletics` | Investigação | `investigation` |
| Furtividade | `stealth` | Conhecimentos Gerais | `general_knowledge` |
| Prontidão | `alertness` | Ocultismo | `occult` |
| Resistência | `resilience` | Burocracia | `bureaucracy` |
| Integridade | `integrity` | Sobrevivência | `survival` |
| Prestidigitação | `sleight_of_hand` | Ofícios Gerais | `general_crafts` |

## Virtudes

| Português | Inglês |
|---|---|
| Compaixão | `compassion` |
| Convicção | `conviction` |
| Temperança | `temperance` |
| Bravura | `bravery` |

## Livro e páginas (acréscimo de 25/11, ADR 0003)

| Português | Inglês | Nota |
|---|---|---|
| capítulo | `chapter` | arquivo de `content/chapters` |
| ordem | `order` | `ordem` no cabeçalho |
| numeral | `numeral` | o algarismo romano do capítulo |
| título | `title` | `titulo` |
| resumo | `summary` | `resumo` |
| nome do capítulo (de várias páginas) | `chapter_name` | `capitulo`, opcional |
| corpo (do capítulo) | `body` | o Markdown sem o cabeçalho |
| diagrama | `diagram` | `diagramas.json` vira `diagrams` |
| tema (`classico`, `escuro`, `legivel`) | `theme` (`Classic`, `Dark`, `Readable`) | o valor gravado continua o português |
| ilha (parte interativa) | `island` | termo do Leptos |

## Nomes próprios

Nomes de Caminhos, Técnicas, Artes, criaturas e lugares são texto do jogo: ficam em português, nos dados, e não viram identificador. No código eles aparecem só como `id` (a string do JSON, como `punho-de-ferro`).

## Criaturas e ataques (acréscimo de 25/11, pedido)

| Português | Inglês | Português | Inglês |
|---|---|---|---|
| corpo | `body` | classe (do ataque) | campo `class`, tipo `AttackClass` |
| enxame | `swarm` | dado | `dice` |
| forma (de criatura) | `form` | multiplicador de Força | `strength_multiplier` |
| forma principal | `main_form` | tipo de dano | `damage_type` |
| ataque | `attack` | bloqueia como arma | `blocks_as_weapon` |
| acerto | `accuracy` | arsenal | `arsenal` |
| PV (pontos de vida) | `hp` | vestida | `worn` |
| bônus de PV | `hp_bonus` | veneno | `poison` |
| linha de PV | `hp_line` | indivíduos por quadrado | `individuals_per_square` |
| massa | `mass` | Tamanho equivalente | `equivalent_size` |
| sem massa | `massless` | Tamanho escolhido | `chosen_size` |
| não ergue | `cannot_lift` | segundo Tamanho | `second_size` |
| categoria | `category` | | |

**P/G/R** (as três parcelas da Velocidade, `pgr`): o campo vira `timing`, com `windup` (Preparo), `blow` (Golpe) e `recovery` (Recuperação). Na leitura, `#[serde(rename = "pgr")]`.

**A parte do tempo de uma peça** (acréscimo de 17/12/2026, do ensaio da fita do tempo, tarefa G006): o tipo é `TimingPhase`, com `TimingPhase::{Windup, Blow, Recovery, Idle, Debt, OutOfCombat}`: `Windup` (Preparo), `Blow` (Golpe) e `Recovery` (Recuperação), as do P/G/R; `Idle` (livre: sem ação, e quem está livre declara no Tick; diferente da ação livre, `free_action`); `Debt` (a dívida: o tempo que uma ação fora de hora, paga na Recuperação, empurra para o futuro); e `OutOfCombat` (fora da luta: quem ainda não entrou na briga). A ação declarada é `action`.

**Tamanhos:** `minusculo` `Minuscule`, `miudo` `Tiny`, `pequeno` `Small`, `medio` `Medium`, `grande` `Large`, `enorme` `Huge`, `imenso` `Immense`, `colossal` `Colossal`.

**Perfis de Couraça:** `rigida` `Rigid`, `couro` `Leather`, `mole` `Soft`. **Linha de PV:** `acima` `Above`, `abaixo` `Below`.

**Classes do ataque:** `leve` `Light`, `media` `Medium`, `pesada` `Heavy`, `haste` `Polearm`, `haste-media` `MediumPolearm`, `haste-guerra` `WarPolearm`, `distancia` `Ranged`, `arremesso` `Thrown`.

**Categorias de criatura:** `aberracao` `Aberration`, `animal` `Animal`, `besta-magica` `MagicalBeast`, `celestial` `Celestial`, `construto` `Construct`, `corruptor` `Corruptor`, `dragao` `Dragon`, `elemental` `Elemental`, `fada` `Fey`, `gigante` `Giant`, `humanoide` `Humanoid`, `humanoide-monstruoso` `MonstrousHumanoid`, `limo` `Ooze`, `morto-vivo` `Undead`, `outsider` `Outsider`, `planta` `Plant`.

## Derivados, regras e catálogos (acréscimo de 25/11, tarefa 002)

Oficializados como a tarefa usou: `hp_line_reason` (`linhaPVMotivo`); sufixo `Patch` para a versão parcial que a forma aplica (`BodyPatch`, `AttributesPatch`, `EquipmentPatch`); `Timing`; `MainForm`; `ArsenalItem.reference` (`ref`); `WornArmor`; `lifted_weight` (peso erguido); `mass_band` (faixa de massa); `dodge` e `block` (Esquiva e Bloqueio como Defesa); `roll` (jogada); `penalty` (Penalidade); `against_shots` (`contraTiro`); `with_equipment` (`comEquipamento`); `Defense::Immune` (imune); `SwarmState` (`full_hp`, `individuals`, `minimum`, `still_swarm`); Absorção por tipo de dano `impact`, `cut`, `pierce` (Impacto, Corte, Perfuração); `pierce_level` também para o `resistPerf` da armadura.

Regras (`regras.json`): `size_accuracy` (`porteAcerto`), `derived` (`derivados`), `by_size` (`porte`), `tolerance` (`folga`), `floor` (`piso`), `strength_damage` (`danoForca`) com `one_hand`/`two_hands`, `scale_by_size` (`escalaPorTamanho`), `plus_wits`, `plus_willpower`, `traits` (`tracos`), `spark_mult`; os demais nomes técnicos das curvas seguem a tradução literal da chave.

Catálogos: `stats` (o bloco `arma`/`armadura`/`escudo`), `skill` (`pericia`), `damage_bonus`, `hands` (`maos`), `strength_cap`, `strength_min`, `melee_block` (`bloqCaC`), `vs_fast_projectile` (`vsProjetilRapido`), `blocks`.

Habilidades Secundárias de criatura (`musculatura`, `corrida`, `voo`, `halterofilismo`, `natacao`, `escalada`, `equilibrio` e outras) e as Habilidades de tiro do ataque natural (`disparo`, `atirador`, `arremesso`, ver `RANGED_SKILLS`) continuam texto: são chaves do mapa de Habilidades, não viram identificador. Quando uma delas aparecer como parâmetro de função, o nome em inglês é a tradução literal (`musculature`, `weightlifting`).

## Ficha do jogador (acréscimo de 26/11, tarefa 003)

| Português | Inglês | Português | Inglês |
|---|---|---|---|
| Deslocamento | `movement` | conjunto (de armas nas mãos) | `hand_set` |
| passo (de Batalha) | `step`, campo `battle` | mão hábil / inábil | `main_hand` / `off_hand` |
| Arranque | `dash` | empunhadura dupla | `dual_wield` (`DualWield`) |
| Corrida | `run` | peça personalizada | `custom` |
| Natação | `swim` | armaduras vestidas | `worn_armor` |
| salto vertical / parado / com corrida | `vertical_jump` / `standing_jump` / `running_jump` | Defesa das mãos (soma) | `hands_defense` |
| Investida | `charge` | Força que falta (requisito) | `strength_missing` |
| Força a mais da Investida | `charge_strength` | arma do ataque | `attack_weapon` |
| Proezas (`tech` na ficha de leitura) | `feats` | Perfuração da arma | `weapon_pierce` |
| Aparência | `appearance` | Valor Passivo (o tipo) | `Passive` |
| Vigor somado aos PV (pela Raça) | `vitality` | | |

O passo de Batalha é `battle` em todo lugar: na saída da ficha (`Movement.battle`, `Step.battle`) e nas regras lidas (`rules::MovementRules.battle`, lido da chave `derivados.deslocamento.normal`). A soma de Defesa das mãos é `hands_defense`.

## Glossário do livro (acréscimo de 26/11, tarefa 003)

| Português | Inglês |
|---|---|
| verbete do glossário | `glossary_entry` (`GlossaryEntry`) |
| termo | `term` (`termo`) |
| sinônimo | `alias` (`aliases`) |
| definição | `definition` (`definicao`) |

## Personagem, XP e Quase-Acerto (acréscimo de 26/11, tarefa 004)

| Português | Inglês | Português | Inglês |
|---|---|---|---|
| raspão | `graze` | piso de XP | `xp_floor` |
| errou por | `missed_by` | preço do nível | `level_price` |
| saída do ataque | `attack_outcome` (`Hit`, `Graze`, `Miss`) | trilha de XP / tipo da trilha | `XpTrack` / `XpKind` (`acum` `Accumulated`, `flat` `Flat`, `gratis` `Free`) |
| limite da morte | `death_limit` | custo da Proeza (chave `tecnica`) | `feat_cost` |
| passou do limite | `past_death_limit` | levantamento (da Arte de força) | `lifting`, `art_lifting` |
| modo de ataque | `DamageMode` (`Cut`, `Pierce`, `Impact`) | jogada da manobra | `maneuver_roll` |
| Absorção natural | `natural_soak` | curva | `curve` |
| portão da Perfuração | `pierce_gate` | reforma (por categoria) | `reform`, `per_category` |

`DamageMode` segue o `pierce` da Absorção por tipo: a variante é `Pierce`.

## Dados e lance (acréscimo de 26/11, tarefa 006)

| Português | Inglês | Português | Inglês |
|---|---|---|---|
| fonte de dados | `DiceSource` | dano líquido | `net` |
| dados que já caíram | `FixedDice` | resvalar (no portão da Perfuração) | `slips` |
| dados rolados | `RolledDice` | | |
| rolagem | `Roll` | Defesa perdida | `lost_defense` |
| expressão de dados | `DiceExpr` | condições da Defesa | `conditions_defense` |
| dados ajustados | `adjusted_dice` | penalidade de dados do golpe | `blow_penalty_dice` |
| Defesa efetiva | `effective_defense` | índice do golpe | `blow_index` |
| dano bruto | `gross` | modificador manual | `manual_mod` |
| dano absorvido | `absorbed` | margem do raspão / dano do raspão | `graze_margin` / `graze_damage` |

## Catálogos da fase 2 (acréscimo de 26/11, tarefa 008)

Proeza, Caminho e Técnica: a fonte usa "Proeza" nos dois sentidos (às vezes o Caminho, como "Proeza Quebra-Muralhas"; às vezes a compra, como na ficha). No código: cada entrada de `caminhos.json` é um Caminho (`path`); cada Técnica comprada é uma `technique`, e a lista das compradas na ficha é `feats` (por isso `feat_cost`, que é o custo pelo nível da Técnica, e `feat_scales`, de `escalasProeza`, que dá a escala por trilha que cada Técnica usa); `technique_modifier` é o `modProeza`.

"Trilha" tem três sentidos no código, sempre com o tipo dizendo qual: a trilha de XP (`XpTrack`), a trilha de melhora da Técnica (`FeatScaleTrack`) e a trilha do Caminho (`Track`: `Body`, `Voice`, `Mind`, já na tabela de termos centrais).

| Português | Inglês | Português | Inglês |
|---|---|---|---|
| tipo da Técnica: passiva, ativa, reflexiva | `TechniqueKind`: `Passive`, `Active`, `Reflexive` | categoria da Arte: elemental, universal | `ArtCategory`: `Elemental`, `Universal` |
| trilha de melhora (da Técnica) | `effect` (o campo), `FeatScaleTrack` | atributo de conjuração | `casting_attribute` |
| escalas da Proeza | `feat_scales` | nível da Arte | `ArtLevel` |
| modificador da Técnica | `technique_modifier`, `TechniqueModifier` | exemplos | `examples` |
| rótulo / unidade / valores | `label` / `unit` / `values` | sabor (do Efeito numa Arte) | `flavor` |
| fecho dos pré-requisitos | `prerequisite_closure` | parâmetro: padrão, substitui, fixo | `ParameterKind`: `Standard`, `Replaces`, `Fixed` |
| XP da cadeia | `chain_xp` | escala / régua / pontos / por nível / custa Mana | `scale` / `ruler` / `points` / `per_level` / `mana_cost` |
| | | escalonável | `scalable` |
| Habilidade âncora | `anchor_skill` | ação livre | `free_action` |
| dano bruto (da Arte) | `raw_damage` | dado por nível | `dice_per_level` |

No `grid` do Efeito: forma `shape`, âncora `anchor`, gatilho `trigger`, alvo `target`, persiste `persists`, matéria `matter`, condição `condition`, condição aparente `apparent_condition`, pega item `takes_item`, arena inteira `whole_arena`, dissipa `dispels`, fere `harms`, cura `heals`, teste `test`.

## Card do bestiário e escalas (acréscimo de 26/11, tarefas 009 e 009a)

| Português | Inglês | Português | Inglês |
|---|---|---|---|
| card do bestiário | `bestiary_card` | massa da conta (do card) | `card_mass` |
| tabelas do card | `CardTables` | pool com a penalidade | `pool_with_penalty` |
| entrada da forma | `form_entry` | | |
| linha de PV na zona (de transição) | `hp_line_in_zone`, `HpLineInZone` | escala de Força de Vontade | `willpower_scale` |
| zona / PV da linha de cima / de baixo | `zone_kg` / `hp_above` / `hp_below` | degrau (de uma escala) | `ScaleStep` |
| provisório | `provisional` | escala de Centelha | `spark_scale` |

## Ficha interativa (acréscimo de 26/11, tarefa 010)

| Português | Inglês | Português | Inglês |
|---|---|---|---|
| tabelas da ficha interativa | `EditorTables` | troca de Raça | `change_ancestry` |
| ficha nova | `fresh_sheet` | massa escrita pelo jogador | `mass_chosen` |
| orçamento (de XP) | `budget`, `FRESH_BUDGET` | especialidade nomeada | `Specialty { name, level }` |
| Secundárias livres | `FREE_SECONDARY` | teto das especialidades | `specialty_cap`, `clamp_specialties` |
| XP gasto | `spent_xp`, `SpentXp` | estado da Técnica | `TechniqueStatus` |
| parcela dos Antecedentes (no XP gasto) | `SpentXp::backgrounds` | Centelha que basta / pré-requisitos que faltam | `spark_ok` / `missing` |
| teto (de uma trilha) | `trait_cap` | Efeitos ao alcance | `effects_in_reach` |
| piso do Atributo | `attribute_floor` | teto da Arte pela Centelha | `arcane.art_level_cap.by_spark` |
| custo da Raça | `Ancestry::cost` | | |

## Colação e ficha, fatia 2 (acréscimo de 26/11, tarefas 011 e 012)

| Português | Inglês | Português | Inglês |
|---|---|---|---|
| colação (a ordem alfabética do `localeCompare`) | `collate` | linha com o item extra | `extra_lines`, `ExtraLine` |
| letra de base | `fold`, `primary_key` | teto da rajada do item | `sheet_flurry_cap` |
| comparação só pela base / com números | `compare_base` / `compare_numeric_base` | metade da penalidade no deslocamento | `half_movement_penalty` |
| catálogos da ficha interativa | `EditorCatalogs` | deslocamento com a penalidade | `penalized_movement`, `PenalizedMovement` |
| linha Preparo, Golpe e Recuperação da ficha | `sheet_anatomy` | alcance do arremesso / Força aplicada (FAA) | `throw_range` / `reserve` |
| tabela do livro (a reforma do P/G/R) | `PgrReform`, `PgrRow` (`melee`, `shot`), `PgrOtherUse` (o outro uso da arma: `other_use`, `other_use_line`) | regras do arremesso | `ThrowRules` |

## Dados de texto e cliente do banco (acréscimo de 26/11, tarefas 014 e 014a)

| Português | Inglês | Português | Inglês |
|---|---|---|---|
| descrição de um nível | `LevelText` | tabela ou view do banco (PostgREST) | `Relation` (a mesa do jogo continua `Table`) |
| resiste (da Virtude) | `resists` | sessão (o token do usuário) | `Session` |
| conduta | `conduct` | | |

## Regras do Arcano (acréscimo de 26/11, tarefa 016)

| Português | Inglês | Português | Inglês |
|---|---|---|---|
| improviso (da Arte) | `improvisation` | manifestação | `manifestation` |
| fonte do elemento (fonteElemental) | `elemental_source` | esticar | `stretch` |
| desvio (sair da área) | `detour` | Cura (a Arte) | `healing` (o campo `cura` do Efeito continua `heals`) |
| padrão (valor) | `standard` (no `SideState`, o campo do JSON `padrao` ficou `default`) | acima de (linha do esticar) | `above` |
| aberturas (graus do arco) | `openings` | estado no lado | `side_state` |
| fatias | `slices` | árvore de texto (de uma regra) | `Node` |

## Cliente do banco, só leitura (acréscimo de 26/11, tarefa 015)

| Português | Inglês | Português | Inglês |
|---|---|---|---|
| configuração (URL e chave anon) | `Config` | transporte (quem envia o pedido) | `Transport` |
| consulta (select do PostgREST) | `Select` | está em (filtro `in`) | `is_in` (`in` é palavra reservada) |
| perfil | `Profile` | membro da mesa | `TableMember` |
| papel na mesa | `MemberRole` (`GameMaster`, `Player`) | situação da ficha | `CharacterStatus` (`Draft` rascunho, `Submitted` enviado, `Approved` aprovado) |
| colega do grupo (linha da `grupo_visivel`) | `PartyMember` | grupo visível | `visible_party` |
| é admin (pela `eh_admin`) | `is_admin` | migração (linha de `migracoes`) | `Migration` |
| código de convite | `invite_code` | XP inicial | `starting_xp` |
| revelar | `reveal` | gravar lances | `record_strikes` |
| dono | `owner` | conceito | `concept` |
| história | `history` | anotações | `notes` |
| nota de revisão | `review_note` | vaga / código da vaga | `slot` / `slot_code` |
| posição da imagem | `image_position` | à mão / aplicada em (migração) | `by_hand` / `applied_at` |
| resumo (da ficha na mesa: Vida, Energia) | `summary` (o mesmo termo do resumo do capítulo, em outro contexto) | | |

## Força, carga e mãos (acréscimo de 26/11, tarefas 013 e 014)

| Português | Inglês | Português | Inglês |
|---|---|---|---|
| levantar acima da cabeça | `overhead_lift` | teto do arremesso | `throw_cap` |
| faixa de carga (Mínima, Leve, Média, Pesada, Máxima) | `LoadBand` | fração da velocidade com carga | `load_speed_fraction` |
| carga carregada / carga atual | `carried_load` / `current_load` | velocidade com a penalidade | `penalized_speed` |
| corte e expoente da carga | `cut` / `exponent` (`LoadRules`) | peso escrito como texto | `weight_from_text` |
| papel da peça nas mãos (nada, mão hábil, mão inábil) | `HandRole` (`None`, `Main`, `Off`) | marcar uso | `mark_hand_use` |
| ataque duplo (uma arma em cada mão; ver `dual_wield`) | `DualAttack` | peça do arsenal para uma referência | `piece_for` |
| campo de edição da peça | `EditField` | sincronizar as mãos (aqui `slot` é a mão da ficha, não a vaga do banco) | `sync_slots` |

## Imagens do carrossel do bestiário (acréscimo de 03/12, tarefa 027)

| Português | Inglês | Português | Inglês |
|---|---|---|---|
| índice das imagens do bestiário | `BestiaryImages` | imagem de uma criatura | `CreatureImage` |
| imagens de uma criatura (o `imagensDe`) | `images_of` / `CreatureImages` | miniatura | `thumbnail` |
| sexo da imagem (homem, mulher) | `ImageSex` (`Man`, `Woman`) | legenda | `caption` |
| estilo (padrão) | `style` (`DEFAULT_STYLE`) | máximo do carrossel | `MAX_CAROUSEL` |

## Painel de combate e a fonte do elemento (acréscimo de 03/12, tarefas 025, 028 e 029)

| Português | Inglês | Português | Inglês |
|---|---|---|---|
| painel de combate | `CombatPanel` | tempos do painel (Preparo, Golpe, Recuperação) | `CombatTiming` |
| resumo do conjunto | `SetSummary` | categoria de Absorção | `SoakCategory` |
| opção do seletor de itens | `ItemOption` | linha de modo de dano | `ModeLine` |
| fonte do elemento (nenhuma, comum, com condição especial) | `ElementalSource` (`None`, `Common`, `Special`) | condição especial (da fonte) | `elemental_special_*` |


## Página e editor do bestiário (acréscimo de 03/12, tarefa 026)

| Português | Inglês | Português | Inglês |
|---|---|---|---|
| rascunho da criatura | `draft` (`draft_gaps`, `DRAFT_TEXTS`) | prévia do editor | `preview` (`derived_preview`) |
| rolagem do ataque | `attack_roll` / `AttackRoll` | nova criatura | `new_creature` |
| fixar para comparar | `pin` (`toggle_pin`, `PinChange`, `PINS_MAX`) | filtros do bestiário | `CardFilters`, `FilterOptions` |
| Tipo (o filtro da página, pela `categoria`) | `kinds` | terreno, clima | `terrain`, `climate` |
| nome em inglês | `english_name` (`SortKey::EnglishName`) | régua de tamanho (`PORTES`) | `SIZE_RULER`, `size_rank` |
| ordem da lista | `SortKey`, `sort_cards` | ids antigos | `OldIds` |
| texto da busca (`data-txt`) | `search_text` | | |

## Linha e ordem do bestiário (acréscimo de 06/12, tarefa 064)

| Português | Inglês | Português | Inglês |
|---|---|---|---|
| linha do card | `CardRow` (`from_card`, `attributes`, `from_attributes`) | filtro sobre a linha | `matches_row` |
| rank de ordem por critério | `CardRanks::by_key` | rank de desempate | `CardRanks::tie` |
| cálculo dos ranks | `sort_ranks` | ordem da ilha | `sort_ranked` |
| item da lista ordenada | `RankedCard` | prefixo dos atributos de rank | `data-ord-*` |

## Textos do `BestaCard.astro` e Centelhas do filtro (acréscimo de 06/12, tarefa 065)

| Português | Inglês | Português | Inglês |
|---|---|---|---|
| uso do poder natural por extenso | `uses_text` | período de uso | `USE_PERIODS` |
| contra o que resiste | `RESISTS_LABELS`, `resists_label` | perfil da cobertura da Couraça | `CARAPACE_PROFILE_LABELS`, `carapace_profile_label` |
| Ameaça em losangos | `threat_stars` | Centelhas do filtro | `FilterOptions::sparks` |
| título da linha da Couraça (065a) | `carapace_title` | texto da Couraça, nível e perfil (065a) | `carapace_text` |
| linha de meta do poder natural (065a) | `natural_meta_text` | | |

## Textos de regra do card fechado (acréscimo de 07/12, tarefa 069)

| Português | Inglês | Português | Inglês |
|---|---|---|---|
| linhas de elemento (Fraqueza, Resiste, Imune) | `ELEMENT_LINES` | siglas e nomes das Virtudes | `VIRTUE_LABELS`, `VIRTUES_TITLE` |
| linha das Virtudes | `virtues_text` | Aparência com o modificador | `appearance_text` |
| marca de poder sem regra | `NO_RULE_LABEL`, `NO_RULE_TITLE` | classe do Sentido | `sense_class` |
| classe do Poder | `power_class` | selo, texto ou nada da classe | `ClassMark` (`None`, `Text`, `Seal`) |

Nota: no card, a chave da Bravura é `valor`, não `bravura`.

## Gravar a ficha (acréscimo de 03/12, tarefa 031)

| Português | Inglês | Português | Inglês |
|---|---|---|---|
| personagem novo (a linha a inserir) | `NewCharacter` | mudança do personagem | `CharacterUpdate` |
| `atualizado_em` | `updated_at` | `mesa_id` (na linha do personagem) | `table_id` |
| ficha na forma gravada | `for_saving` | ficha na forma de leitura | `for_reading` |

## Árvore das Técnicas e índice dos fixados (acréscimo de 03/12, tarefas 016 e 016b)

| Português | Inglês | Português | Inglês |
|---|---|---|---|
| árvore de Técnicas (de uma Proeza) | `FeatTree` (ilha), `feat_tree` | nó da árvore | `TreeNode` |
| painel do nó | `tree_panel`, `panel_badges` | Técnica na lista da Proeza | `TechItem` |
| etiqueta (Nível, XP, custo, modificador, Rascunho) | `badge` (`badges`) | nome da faixa de poder da Técnica (Tocado a Semideus; o número é `level` e a Centelha é `spark`) | `TIER_NAMES` (`tier` só em nome local; `banda` é só a classe CSS do selo de Nível) |
| índice dos fixados (`ref-index.json`) | `RefEntry` | ignorar na busca | `data-pagefind-ignore` |

As classes CSS `arv-*`, `cam-*` e `tec-*` ficam em português por paridade com o site atual; não são identificadores do Rust.

## Rolador de dados e a Raça (acréscimo de 03/12, tarefa 032)

| Português | Inglês | Português | Inglês |
|---|---|---|---|
| rolagem do teste | `roll_check`, `CheckRoll` | resultado contra o Alvo | `CheckOutcome` |
| Alvo | `target` | Margens (do resultado) | `margins` |
| Bônus do rolador | `RollBonus`, `parse_roll_bonus` | dados do Bônus | `bonus_rolls` |
| dados descartados (pela Especialidade) | `dropped` | pool (os dados, o +2 e a soma) | `Pool { dice, bonus, sum }` |
| descrição da Raça | `description` | traços da Raça | `traits` |
| ilha do rolador | `DiceRoller` (módulo `roller`) | painel do rolador | `RollerPanel` (com `compact`) |
| página do rolador | `RollerPage` | linha do pool | `pool_text` |
| resumo da rolagem | `summary` | linha do Alvo | `outcome_text` |
| atributo dos campos do rolador | `data-rd` (como no site atual) | | |

## Textos do card do bestiário (acréscimo de 03/12, tarefa 033)

| Português | Inglês | Português | Inglês |
|---|---|---|---|
| locomoção | `locomotion` (`Locomotion`, `locomotion_of`) | Habilidades de treino | `training` (`Training`, `TrainedSkill`) |
| base do poder natural | `natural base` (`NaturalBase`, `base_text`) | Justificativa | `justification` (`justification_text`) |
| linha de PV | `hp line` (`hp_line_text`) | rótulos dos Atributos | `ATTRIBUTE_LABELS` |
| rótulo do elemento | `element_label` | Atributos raciais (na ordem do arquivo) | `Ancestry::attributes`, `attribute` |

## Página da ficha (acréscimo de 03/12, tarefas 018 e 018b)

| Português | Inglês | Português | Inglês |
|---|---|---|---|
| ilha da ficha | `SheetEditor` | página da ficha | `sheet_page` |
| pacote da ficha (o segundo WebAssembly) | feature `sheet`, `centelha_ficha` (`SHEET_PKG_NAME`) | pacote de cada página | `pkg_for` |

Os ids e classes da casca (`fdeck`, `xpbar`, `fx-bar` e os outros) ficam como no site atual, por paridade.

## Validação da fonte da criatura (acréscimo de 03/12, tarefa 034)

| Português | Inglês | Português | Inglês |
|---|---|---|---|
| contrato da fonte (o `criaturaParaLeituraSchema`) | `SourceContract` | catálogos do contrato (Artes, Efeitos, vocabulário de elementos) | `SourceCatalogs` |
| validar a fonte, o rascunho | `validate_source`, `validate_draft` | problema (do Zod) | `Issue` |
| caminho do problema | `path`, `PathKey`, `path_text` | problemas de cada opção da união | `union_errors` |
| expressão regular do JavaScript | `js_regex::Regex` | núcleo que repete o Zod (interno) | `zod_like` |
| regras de poder da criatura (interno) | `bestiary_powers` | | |

## A sessão do Supabase (acréscimo de 03/12, tarefa 035)

| Português | Inglês | Português | Inglês |
|---|---|---|---|
| armazenamento da sessão | `SessionStorage` | armazenamento em memória | `MemoryStorage` |
| chave do armazenamento | `storage_key` | sessão guardada (o objeto do `supabase-js`) | `StoredSession` |
| o que está guardado | `Stored` (`Absent`, `Invalid`, `Valid`) | ler o texto guardado | `parse_stored` |
| venceu (com a margem) | `has_expired` | margem do vencimento | `EXPIRY_MARGIN_MS` |
| espera depois de falhar a renovação | `REFRESH_FAILURE_COOLDOWN_MS` | renovar | `refresh` (`refresh_request`) |
| pedido do usuário | `user_request` | pedido de sair | `sign_out_request` |
| quem cuida da sessão | `Auth` | sem sessão | `NoSession` (`Absent`, `Invalid`, `Refused`, `Unreachable`, `Discarded`) |
| retorno pela URL | `accept_url`, `UrlOutcome` (`NotACallback`, `Signed`, `Failed`) | tipo do retorno (`recovery`) | `redirect_type` |
| limpar a `#` | `clear_hash` | sair | `sign_out`, `SignOutError` (`Session`, `Request`) |
| parâmetros da URL | `parse_url_params` | | |

`Session` (só o token de acesso, da primeira entrega) não é `StoredSession` (o objeto inteiro que o `supabase-js` guarda).

## Vocabulário de elementos (acréscimo de 03/12, tarefa 036)

| Português | Inglês | Português | Inglês |
|---|---|---|---|
| vocabulário de elementos | `ElementVocabulary` | grupo do vocabulário | `ElementGroup` |
| palavras, rótulo | `words`, `label` | ler o vocabulário | `parse_element_vocabulary`, `load_element_vocabulary` |
| catálogos a partir dos leitores | `SourceCatalogs::from_catalogs` | | |

Os campos `nome`, `palavras`, `grupos` e `rotulos` ficam como no arquivo, por paridade.

## Escritas do PostgREST (acréscimo de 03/12, tarefa 041)

| Português | Inglês | Português | Inglês |
|---|---|---|---|
| escrita | `Mutation` | resultado da escrita | `Written` |
| inserir, atualizar, apagar | `insert`, `update`, `delete` | inserir ou atualizar | `upsert` |
| conflito (`onConflict`) | `on_conflict` | padrão do banco (`defaultToNull: false`) | `missing_default` |
| contagem | `Count` | uma linha, nenhuma ou uma | `single`, `maybe_single` |

Os nomes de tabela e coluna (`personagens`, `mesa_membros` e os outros) ficam como no banco.

## Entrar por link (acréscimo de 03/12, tarefa 043)

| Português | Inglês | Português | Inglês |
|---|---|---|---|
| link de entrada | `login_link` (`send_login_link`) | erro de autenticação | `AuthError`, `AuthErrorKind` |
| problema do link | `LoginLinkProblem` | endereço recusado | `AddressRefused` |
| cedo demais (esperar) | `TooSoon` | limite do projeto | `ProjectLimit` |
| conta que não existe | `UnknownAccount` | código do e-mail (entrar com o código) | `verify_code`, `CodeResult` |
| problema do código | `LoginCodeProblem` | código errado ou vencido | `WrongOrExpired` |
| entrar com senha | `sign_in_with_password`, `PasswordResult` | definir a senha | `set_password`, `SetPasswordResult` |
| problema da senha | `PasswordProblem` | senha errada | `WrongCredentials` |
| senha fraca | `Weak` | entrar de novo para trocar a senha | `ReauthenticationNeeded` |
| esqueci a senha | `send_forgot_link`, `FORGOT` | mostrar/ocultar a senha | `PASSWORD_TOGGLE`, `SHOW_PASSWORD_LABEL`, `HIDE_PASSWORD_LABEL` |

Os códigos do servidor (`over_email_send_rate_limit`, `otp_disabled` e afins) ficam como ele os manda.

## Índice e marcação das referências (acréscimo de 05/12, tarefa 020)

| Português | Inglês | Português | Inglês |
|---|---|---|---|
| item do índice de referências | `RefTarget` | detalhe do diálogo (descrição e níveis) | `Detail` |
| o que o índice lê | `Sources` | marcação das referências | `Refs`, `Mark`, `Marked` |
| caminho por onde o cartão acha o item | `via` (`ref`, `hash`, `path`) | auto-link | `autolink` |

## Ficha, fatia 2 (acréscimo de 05/12, tarefa 022)

| Português | Inglês | Português | Inglês |
|---|---|---|---|
| bolinha, régua de bolinhas | `dot`, `dots` (`dots_html`, `refresh_dots`) | Derivados da ficha (a tela) | `render_derived`, `apply_deriv_col` |
| faísca (o desenho; não é a Centelha, nível de poder) | `Spark` (`site::pages`, módulo `spark`) | fecha no clique do fundo (`fecharNoFundo`) | `close_on_backdrop` |
| nome dos pacotes do WebAssembly | `pkg_names` (`PKG_NAME`, `SHEET_PKG_NAME`) | | |

## Ficha, fatia 3 (acréscimo de 05/12, tarefa 025)

| Português | Inglês | Português | Inglês |
|---|---|---|---|
| Habilidades primárias (a tela) | `render_skills`, `group_html` | Secundárias (a tela) | `render_secondary` |
| Secundária livre | `free secondary` (`FREE_SECONDARY`, `free_secondary_name`) | modal de especialidades | `spec_pop` (`open_spec`, `paint_spec`, `close_spec`) |
| botão ✦ das especialidades | `spec_btn` | seção recolhível | `sec_col` (`apply_sec_col`) |
| verdadeiro como o `!!` do JavaScript | `js_truthy` | ordem alfabética dos nomes da ficha | `sort_names` |

## Fluxo da ficha e XP (acréscimo de 05/12, tarefa 042)

| Português | Inglês | Português | Inglês |
|---|---|---|---|
| ação do fluxo da ficha | `SheetAction` (`change_sheet_status`) | enviar, cancelar o envio | `Submit`, `CancelSubmission` |
| aprovar, devolver com recado, reabrir | `Approve`, `ReturnToDraft { note }`, `Reopen` | recado de devolução (`revisao_nota`) | `note` |
| chamar uma função do banco | `rpc` | caixa de XP | `xp_from_input` (`set_character_xp`) |
| texto do erro do fluxo | `flow_error_text` | | |

Os nomes seguem as palavras do banco: `sheet` nas funções `*_ficha`, `character` na tabela `personagem_xp` e nas escritas de `personagens`.

## Tabelas e funções da mesa (acréscimo de 06/12, tarefa 045)

| Português | Inglês | Português | Inglês |
|---|---|---|---|
| XP do personagem (`personagem_xp`) | `CharacterXp` | anexo, handout (`arquivos`) | `Attachment` |
| relógio da mesa | `Clock` | sessão do diário (não é a sessão do login) | `PlaySession` |
| nota da mesa | `TableNote` | criatura da mesa | `TableCreature` |
| conta (retorno do `admin_listar_contas`) | `Account` | criar mesa, entrar na mesa | `create_table`, `join_table` |
| gerar código de convite novo | `regenerate_invite_code` | excluir a própria conta, excluir conta (admin) | `delete_my_account`, `delete_account` |
| listar contas (admin) | `list_accounts` | filtro "diferente de" | `neq` |

## Ficha, fatia 4 (acréscimo de 06/12, tarefa 026)

| Português | Inglês | Português | Inglês |
|---|---|---|---|
| grade de Proezas escrita pelo gerador | `techniques_html` | pílula da Técnica | `technique_pill` (`pill_state`, `pill_inner`) |
| estado das pílulas | `refresh_techniques` | comprar ou devolver pela pílula | `click_technique` |
| abrir ou recolher a Proeza | `set_path_open` | grupo de Proezas por Atributo (classe do site atual) | `camgrupo` |

## Ficha, fatia 5 (acréscimo de 06/12, tarefa 027)

| Português | Inglês | Português | Inglês |
|---|---|---|---|
| Artes na ficha | `render_arts` | Efeitos na ficha | `render_effects`, `effects_body_html` |
| repintar só os grupos de Efeitos | `paint_effect_groups` | cartão flutuante da Arte ou do Efeito | `Pop` (`open_pop_for`, `relink_pop`, `place_pop`, `close_pop`, `schedule_pop_close`, `pop_html`) |
| rótulo do parâmetro que abre o cartão de formas | `param_label` | estado de tela dos Efeitos | `only_bought`, `all_open`, `group_open` |
| recolher um grupo de Efeitos (atributo do site atual) | `data-eftog` | | |

## Storage (acréscimo de 06/12, tarefa 046)

| Português | Inglês | Português | Inglês |
|---|---|---|---|
| balde (`personagens`, `mesa`, `itens`) | `Bucket::{Characters, Table, Items}` (`Table` aqui é o balde, não a linha da mesa) | caminho no balde | `path` |
| conferir o caminho | `validate_path` | entrada recusada pelo cliente | `InvalidInput` |
| URL assinada | `signed_url` (`create_signed_url`, `create_signed_urls`, `expires_in`) | URL pública | `public_url`, `public_url_unchecked` |
| enviar arquivo | `upload_file`, `FileUpload`, `Uploaded`, `upsert`, `content_type` | remover arquivos | `remove_files` |
| erro do Storage | `StorageError`, `StorageErrorKind` (`Api`, `Unknown`, `InvalidInput`) | | |

## O cliente do Supabase no site (acréscimo de 06/12, tarefa 047)

| Português | Inglês | Português | Inglês |
|---|---|---|---|
| armazenamento do navegador (`localStorage`) | `BrowserStorage` | configuração da página (lida dos `<meta>`) | `page_config` |
| agora, em milissegundos | `now_ms` | configuração quando há as duas variáveis | `Config::from_optional` |
| os `<meta>` do Supabase no head | `supabase_meta` | variáveis e nomes dos `<meta>` | `SUPABASE_ENV_URL`, `SUPABASE_ENV_ANON`, `SUPABASE_META_URL`, `SUPABASE_META_ANON` |

## Grupo no cliente (acréscimo de 06/12, tarefa 048)

| Português | Inglês | Português | Inglês |
|---|---|---|---|
| reivindicar (a ficha pela vaga) | `claim` (`claim_sheet`) | liberar (devolver a ficha para vaga) | `release` (`release_sheet`) |
| criar vaga, gerar código novo da vaga | `create_slot`, `regenerate_slot_code` (aqui `slot` é a vaga do banco, não a mão da ficha) | atribuir ficha | `assign_sheet` |
| gravar lances, XP inicial, revelar | `set_record_strikes`, `set_starting_xp`, `set_reveal` | papel do membro, tirar membro | `set_member_role` (`MemberRole::as_str`), `remove_member` |
| apagar ficha | `delete_character` | limites da criação (postos pelo Mestre) | `creation_limits` (banco e tela), `MasterLimits` (motor) |
| intervalo do cortejo | `courtship` | Aterrissar (o teste somado, na ficha) | `LandingRoll` |
| peça do ofício (as tabelas do capítulo) | `CraftPiece`, `CraftRow` | Requisito / Dificuldade / Acúmulo (da peça) | `requirement` / `difficulty` / `work` |
| Montagem / Piso (da peça) | `setup` / `minimum` | grau (de qualidade) | `Grade`, `grade` |

## Ficha, fatia 6 (acréscimo de 06/12, tarefa 028)

| Português | Inglês | Português | Inglês |
|---|---|---|---|
| Antecedente Único | unique background (kind `ante`) | Antecedente Nomeado | named background (kind `anten`) |
| desenho dos Antecedentes | `render_backgrounds` | chave da instância nomeada | `id~uid` |
| achar a régua pela chave | `dots_span` | aviso do piso racial | `floor_notice` |
| classes e atributos do site atual (ficam por paridade) | `ante-bloco`, `ante-grupo`, `ante-cab`, `ante-nome`, `ante-rm`, `data-ante-add`, `data-ante-nome`, `data-ante-rm` | | |

## Opções de itens (acréscimo de 06/12, tarefa 050)

| Português | Inglês | Português | Inglês |
|---|---|---|---|
| opções de itens lidas só do catálogo | `item_options_from_catalog` | ordem dos escudos no catálogo (interno) | `shield_order` |

## Textos de erro do Grupo (acréscimo de 06/12, tarefa 049)

| Português | Inglês | Português | Inglês |
|---|---|---|---|
| texto de erro do Grupo (ao lado do `flow_error_text`) | `record_strikes_error_text`, `starting_xp_error_text`, `create_slot_error_text`, `claim_sheet_error_text`, `set_reveal_error_text` | texto da exclusão de ficha recusada | `delete_character_refused_text` |

## Ficha, fatia 7 (acréscimo de 06/12, tarefa 029)

| Português | Inglês | Português | Inglês |
|---|---|---|---|
| arsenal | `arsenal` (`render_arsenal`, `redraw_arms`, `apply_order`) | peça | `piece` |
| catálogo de adicionar (o `uiEscolher`) | `open_catalog`, `choose` | opção do catálogo | `Choice` |
| card do catálogo | `catalog_card` | filtro (minúsculo, sem acento) | `bind_filter`, `fold` |
| painel de ajuste (o `campoMod`) | `panel_html`, `field_html` | painéis abertos | `OpenPanels` |
| achar elemento pelo atributo | `by_attr` | texto como o `${v}` do navegador | `js_text` |
| arte da peça | `art_slot`, `art_id`, `EQUIPMENT_ART` | números do card | `weapon_blocks_html`, `shield_blocks_html` |
| etiquetas da peça | `tags_html` | mão hábil e inábil | `HandRole::{Main, Off}` (`role_id`) |
| arrasto | `bind_drag`, `DragState` | ordem pelo teclado | `bind_keyboard` |

Nomes de classe e atributo do site atual que ficam por paridade: `eq-peca`, `eq-uso`, `eqm-c`, `eq-n`, `data-ars`, `data-ars-rm`, `data-ars-add`, `data-eqm`, `data-uso`.

## Lidas do catálogo (acréscimo de 06/12, tarefas 053 e 054)

| Português | Inglês | Português | Inglês |
|---|---|---|---|
| painel de combate lido só do catálogo | `combat_panel_from_catalog` | anatomia e teto da rajada lidos do catálogo | `sheet_anatomy_from_catalog`, `sheet_flurry_cap_from_catalog` |
| miolo da classe de tempo | `time_class_with` | arma do catálogo por id ou nome | `Catalog::weapon_by_id_or_name` |

## Ficha, fatia 8 (acréscimo de 06/12, tarefa 030)

| Português | Inglês | Português | Inglês |
|---|---|---|---|
| armadura | `armor` (`render_armor`, `refresh_armor`, `apply_armor_order`, `edit_armor_field`, `piece_title`) | Absorção combinada | `render_absorption` |
| painel de Combate | `render_combat`, `combat_html` | armadura personalizada | `CUSTOM` (`"c"`) |
| ordem pelo teclado e arrasto | `Order`, `ARMOR_ORDER`, `ARSENAL_ORDER`, `order_uids` | dados do módulo | `Data`, `with_data` |

Nomes de classe e atributo do site atual que ficam por paridade: `eq-peca arm`, `eq-vestir`, `eq-n`, `abs-t`, `abs-nota`, `cmb`, `data-arm-peca`, `data-arm-nums`, `data-arm-vestir`, `data-arm-rm`, `data-arm-nome`, `data-arm-add`.

## Ficha, fatia 9 (acréscimo de 06/12, tarefa 031)

| Português | Inglês | Português | Inglês |
|---|---|---|---|
| bolsa | `bag` (`render_bags`, `on_bag_input`, `on_bag_click`) | massa do corpo | `mass` (`render_mass`, `on_mass_input`) |
| seção de força | `render_strength` | Carga atual | `edit_load` |
| gráfico | `Graph`, `draw`, `throw_graph`, `speed_graph`, `open_graph`, `panel` | escala dos eixos | `nice_step`, `round_top`, `y_marks`, `linear_ticks` |
| faixas ao fundo | `band_back`, `BAND_OPACITY` | formatação | `fmt_kg`, `kg`, `fixed1`, `client_x` |
| números de força | `Nums`, `strength_nums`, `speed_at` | ordenação de poucos elementos (motor) | `sort_small` |

Nomes de classe e atributo do site atual que ficam por paridade: `bolsa`, `bolsa-tbl`, `fa-wrap`, `fa-head`, `fa-linha`, `fa-chart`, `data-bolsa`, `data-bolsa-nome`, `data-bolsa-peso`, `data-bolsa-add`, `data-bolsa-rm`, `data-fa-carga`, `data-fa-graf`, `data-fa-esc`.

## Regras da ficha (acréscimo de 06/12, tarefa 059)

| Português | Inglês | Português | Inglês |
|---|---|---|---|
| regras da ficha | `SheetRules` (`parse_sheet_rules`, `sheet_rules_json`) | ramo arcano completo | `ArcaneFull` |
| Vida pela massa | `hp_by_mass` | escala por Tamanho | `scale_by_size` |
| peso erguido (criatura) | `creature_lift` | ordenação por inserção / por balde (motor) | `insertion_sort_by`, `stable_sort_by_small_key` |

## Números de força (acréscimo de 06/12, tarefa 060)

| Português | Inglês | Português | Inglês |
|---|---|---|---|
| números de força | `StrengthNumbers`, `strength_numbers` | velocidade com carga | `speed_under_load` |
| pesos da tabela de velocidade | `speed_table_weights` | peso mínimo do gráfico | `chart_min_weight` |
| peso máximo erguido (P) | `max_kg` | ápice do arremesso | `apex` |
| peso acima da cabeça | `overhead` | teto do arremesso | `cap` |
| Vel. de Corrida e de Natação sem carga | `run`, `swim` | | |

## Ficha, fatia 10 (acréscimo de 06/12, tarefa 032)

| Português | Inglês | Português | Inglês |
|---|---|---|---|
| foto da peça | `photo` (`piece_slot`, `frame_block`, `safe_url`, `frame_photo`, `frame_all`, `toggle_frame_mode`) | ampliação | `bind_lightbox` |
| arrasto da foto | `Drag`, `start_drag` | abas | `Tabs` (`setup`, `go`, `apply`, `center`, `move_ribbon`, `mark_ends`) |
| vitais | `update_vitals` | barra fixa | `update_fx_xp`, `bind_fx` |

Nomes de classe e atributo do site atual que ficam por paridade: `eq-img`, `eq-foto`, `eq-img-zoom`, `eqm-enq`, `data-eq-quadro`, `data-enq-z`, `data-enq-reset`, `data-eq-zoom`, `data-eq-zoom-arte`, `ftab-bar`, `ftab`, `ftab-fita`, `fx-bar`, `fvitais`.

## Erro de rede (acréscimo de 06/12, tarefas 061 e 061b)

| Português | Inglês | Português | Inglês |
|---|---|---|---|
| texto do erro JavaScript | `js_error_text` | erro de transporte (nome, mensagem) | `Error::Transport { name, message }`, `Error::transport` |

## Termos dos Derivados (acréscimo de 06/12, tarefa 062)

| Português | Inglês | Português | Inglês |
|---|---|---|---|
| termos dos Derivados | `DerivedTerms`, `derived_terms` | parcela de Centelha | `SparkTerm` |
| Defesa da mão | `HandDefense` | meia Penalidade | `half_penalty` |
| PV | `HitPointTerms` | Esquiva | `DodgeTerms` |
| Bloqueio | `BlockTerms` | Defesa Social | `SocialDefenseTerms` |
| Defesa Mental | `MentalDefenseTerms` | Absorção | `SoakTerms` |
| Energia | `EnergyTerms` | Mana | `ManaTerms` |
| Iniciativa | `InitiativeTerms` | deslocamentos e saltos | `MovementTerms` |
| Batalha, Arranque, Corrida, Natação | `BattleTerms`, `DashTerms`, `RunTerms`, `SwimTerms` | Salto Vertical, Salto Parado, Salto Correndo | `VerticalJumpTerms`, `StandingJumpTerms`, `RunningJumpTerms` |

## Ficha, fatia 11, parte 1 (acréscimo de 06/12, tarefas 035 e 036)

| Português | Inglês | Português | Inglês |
|---|---|---|---|
| texto da ilha (o que uma ilha escreve depois, dito ao gerador) | `IslandText`, `IslandPiece` | marcação com o texto da ilha | `Refs::mark_with_islands`, `spend_island`, `hits` |
| texto das ilhas da ficha vazia | `island_texts`, `catalog_names` | lista que o gerador grava na raiz | `data-refs`, `push_with_refs` |
| marcas de uma raiz (na ilha) | `RootRefs`, `root_refs` | embrulhar o nome com a marca | `link`, `word_at` |
| lista das 97 marcas do site atual (prova) | `SHEET_REFS`, `SHEET_REF_ROOTS` | conferência das marcas e do enquadramento a 375 px | `checkSheetRefs`, `checkSheetFrame` |

## Ficha, fatia 11, parte 2 (acréscimo de 06/12, tarefa 038)

| Português | Inglês | Português | Inglês |
|---|---|---|---|
| frase da conta de um Derivado (balão) | `derived_rows`, `Row` | quantas linhas ficam à vista | `ALWAYS_SHOWN` |
| balão de conta (na ilha) | `calc::bind`, `.calcpop` | frase no atributo da linha | `data-calc` |
| conferência dos balões (P2) | `checkSheetDerived` | prova da frase nas 280 fichas | `tests/derived_calc.rs` |

## Ficha, ordem dos nomes (acréscimo de 06/12, tarefa 039)

| Português | Inglês | Português | Inglês |
|---|---|---|---|
| ordem dos nomes da ficha (uma função só) | `sort_names` | referência da ordem do site atual (gerada) | `sheet-name-order.json`, `sheet-name-order.mjs` |

## Ficha, o modal do traço (acréscimo de 06/12, tarefa 041)

| Português | Inglês | Português | Inglês |
|---|---|---|---|
| modal do traço (o que abre ao clicar no nome da linha) | `trait_modal::bind` | bloco de dados do traço na página | `ficha-traco`, `trait_data` |
| abrir o diálogo com um item | `open_item` | abrir o diálogo com um conteúdo de fora | `open_payload` |
| referência do modal (gerada) | `sheet-trait-modal.json`, `sheet-trait-modal.mjs` | conferência do modal (P2) | `checkSheetTraitModal` |

## Ficha, as faltas finais (acréscimo de 06/12, tarefa 043)

| Português | Inglês | Português | Inglês |
|---|---|---|---|
| seções da ficha no "Nesta página" | `SECTIONS`, `section_title` | raiz da nota da Absorção combinada | `eq-absorcao` |
| conferência do "Nesta página" (P2) | `checkSheetOnThisPage` | esconder o botão fixo nas conferências (P2) | `sheetHideOnThisPage` |
| conferência da marca no cabeçalho (P2) | `checkSheetTheadRef` | conferência das marcas da ficha cheia (P2) | `checkSheetFullRefs` |

## Ficha, sem pulo ao desenhar (acréscimo de 06/12, tarefa 044)

| Português | Inglês | Português | Inglês |
|---|---|---|---|
| conferência do pulo da página ao desenhar (P2) | `checkSheetLayoutShift` | soma dos deslocamentos de layout (limite 0,1) | `layout-shift`, `PerformanceObserver` |

## Ficha, o pacote sem as ilhas alheias (acréscimo de 06/12, tarefa 045)

| Português | Inglês | Português | Inglês |
|---|---|---|---|
| conferência das ilhas do pacote da ficha (P2) | `checkSheetIslands` | ilha que a ficha não usa e sai do pacote | `#[cfg(not(feature = "sheet"))]` |

## Ficha, os pulos que sobraram (acréscimo de 06/12, tarefa 046)

| Português | Inglês | Português | Inglês |
|---|---|---|---|
| conferência do pulo da ficha a 1024 px (P2) | `checkSheetLayoutShiftMid` | conferência do pulo da ficha no celular (P2) | `checkSheetLayoutShiftPhone` |
| conferência do pulo de um capítulo (P2) | `checkChapterLayoutShift` | medida comum do pulo (P2) | `measureShift` |
| fontes pré-carregadas | `PRELOADED_FONTS` | modo de abas já no gerador | `ficha-abas`, `ftab on` |

## Bestiário, fatia 1 (acréscimo de 07/12, tarefa 047)

| Português | Inglês | Português | Inglês |
|---|---|---|---|
| página do bestiário | `BestiaryPage`, `Bestiary` | topo do card | `CardTop` |
| arte do card | `Art`, `webp_size` | linha do `dl.besta-stats` | `Stat`, `Piece` |
| cards abertos na página | `OPEN_CARDS` | card adiado (em `<template>`) | `besta-adiada` |
| conferência do topo contra o site atual (P2) | `checkBestiaryTop`, `READ_TOP` | conferência da arte (P2) | `checkBestiaryArt` |

## Bestiário, fatia 2 (acréscimo de 07/12, tarefa 048)

| Português | Inglês | Português | Inglês |
|---|---|---|---|
| resto do card fechado | `CardRest` | linha de elemento (Fraqueza, Resiste, Imune) | `ElementLine` |
| ataque do card | `Attack` | traços (Vontade, Aparência, Virtudes) | `Traits` |
| troca do nome de papel na referência | `neutralize` | impressão do texto do painel | `panelPrint` |

## Bestiário, fatia 3 (acréscimo de 07/12, tarefa 049)

| Português | Inglês | Português | Inglês |
|---|---|---|---|
| fim do card (seletor, formas, rodapé, cartões) | `CardFoot` | outra forma da criatura | `FormPanel` |
| cartão dos Poderes | `Mech` | nomes de Artes, Habilidades e Técnicas | `Names` |
| painel escondido permitido na busca | `PAINEIS_PERMITIDOS` | impressão do texto de um bloco | `printBlocks` |

## Bestiário, fatia 4 (acréscimo de 07/12, tarefa 050)

| Português | Inglês | Português | Inglês |
|---|---|---|---|
| topo da página do bestiário | `PageTop`, `intro_view` | painel de filtros (só HTML) | `filters_view` |
| opções da Centelha do painel | `FilterOptions::sparks` (até o PR 240, `SPARK_OPTIONS`) | atributos de cada card | `CardRow::attributes`, `CardRanks::attributes` |
| leitura das marcas da página viva | `READ_REFS` | espera pelo fim da montagem (P2) | `waitBestiaryMounted` |
| atributos que a referência pula | `SKIPPED_ATTRS` | | |

`SKIPPED_ATTRS` e `READ_REFS` são de `tools/site/bestiary-top.mjs`.

## Bestiário, fatia 5 (acréscimo de 07/12, tarefa 051)

| Português | Inglês | Português | Inglês |
|---|---|---|---|
| pacote do bestiário | `centelha_bestiario`, `BESTIARY_PKG_NAME` | ilha da montagem das fichas adiadas | `BestiaryMount` |
| fim da montagem | `data-bestiario-montado` | bloco dos ids antigos | `ids-antigos`, `OLD_IDS_ID` |
| conferência das ilhas do bestiário (P2) | `checkBestiaryIslands` | conferência do permalink (P2) | `checkBestiaryPermalinks` |
| regra do alvo do endereço (ilha) | `resolve_target` | sonda do pulo de leiaute (P2) | `BESTIARY_SHIFT_PROBE` |

## O modal sem rolar (acréscimo de 07/12, tarefa 052)

| Português | Inglês | Português | Inglês |
|---|---|---|---|
| abrir o diálogo sem rolar a página | `open_no_scroll` | devolver a rolagem por quadros | `restore_scroll` |
| conferência do modal sem rolar (P2) | `checkSheetModalNoScroll` | espera da última devolução (P2) | `refModalRestored` |

## Bestiário, fatia 6 (acréscimo de 07/12, tarefa 053)

| Português | Inglês | Português | Inglês |
|---|---|---|---|
| texto do contador de adversários | `count_text` | aviso do limite de fixadas | `pins_full_text` |
| diálogo comum (ficha e bestiário) | `ui_dialog`, `dialog` | fechar no fundo | `close_on_backdrop` |
| roteiro dos filtros (P2) | `bestiary-filters.mjs`, `runScript` | conferência dos filtros (P2) | `checkBestiaryFilters`, `diffScript` |
| parte própria da P2 | `HYDRATION_ALONE` | botão de fixar | `.besta-pin` |

## Esperas por condição na P2 (acréscimo de 07/12, tarefa 061)

| Português | Inglês | Português | Inglês |
|---|---|---|---|
| esperar até a condição valer (P2) | `until`, `untilTrue` | condição que não chegou a tempo (P2) | `late` |
| reabrir a página e conferir o tema (P2) | `reopenTheme` | rodar só uma conferência da ficha (CI) | `SHEET_CHECK` |
| somar na aba o tempo do `until` e do `settleScroll` (P2; o `untilTrue` não entra na soma; acréscimo da tarefa 063) | `noteWait` | campos da linha de cada página (P2) | `reabrir N ms`, `esperas N ms (K no limite)` |

## Bestiário, fatia 7 (acréscimo de 07/12, tarefa 054)

| Português | Inglês | Português | Inglês |
|---|---|---|---|
| visor da arte | `#lightbox`, `View` | cartão flutuante | `#infobox`, `open_card` |
| voltar ao topo (bestiário) | `#ao-topo`, `bind_back_to_top` | faíscas pausadas fora da tela | `Sparks`, `fora-de-vista` |
| roteiro do visor e do cartão (P2) | `bestiary-viewer.mjs`, `runViewer` | conferência do visor (P2) | `checkBestiaryViewer` |
| partes do bestiário na P2 | `HYDRATION_ALONE_PARTS` | entrada do visor e do cartão | `viewer` |

## Editor do bestiário, o pacote (acréscimo de 07/12, tarefa 073)

| Português | Inglês | Português | Inglês |
|---|---|---|---|
| editor (o que a tela chama) | `Editor`, `EditorData` | problema da validação (caminho e mensagem) | `Problem` |
| blocos de dados enxutos do editor | `EditorBlocks`, `editor_blocks` | textos dos blocos | `EditorTexts` |
| ler pares e ids dos blocos | `parse_pairs`, `parse_ids` | tabelas do card pelos dados enxutos | `from_lean` |
| arquivos de fonte por criatura | `creature_files`, `CREATURE_DIR` | fonte editável da criatura | `edicao` |
| pacote do editor | `bestiary-editor`, `BESTIARY_EDITOR_PKG_NAME` | ids dos blocos de dados na página | `EDITOR_DATA_IDS` |

## A cópia do conteúdo de 07/12 (tarefas 071 e 055)

| Português | Inglês | Português | Inglês |
|---|---|---|---|
| desenho da classe no card (selo ou texto) | `class_view` | selo de poder sem regra | `.sem-regra` |
| guia do bestiário (página) | `guide_view`, `bestiario/guia` | link para o guia no topo | `.guia-link` |
| metades do roteiro do cartão (P2) | `CARD_PARTS`, `CARD_IDS` | abas do job de repetir | `HYDRATION_TABS` |

## Páginas públicas: o motor (acréscimo de 07/12, tarefa 075)

| Português | Inglês | Português | Inglês |
|---|---|---|---|
| probabilidades da Área do Mestre | `probabilities` | chance de pelo menos X, e de sucesso | `at_least`, `success` |
| régua de Dificuldade (dado) | `DifficultyStep`, `parse_difficulty` | mapa de calor das chances | `heat_rows`, `heat_color` |
| Recompensa (conta) | `reward`, `calculate` | recibo da conta, passo a passo | `receipt`, `purse_line` |
| desafio do encontro | `encounter_challenge` | número no formato pt-BR | `pt_number` |
| parâmetros da Recompensa, faixa de renda | `RewardParams`, `IncomeBand` | lista dos marcadores | `marker_list`, `MarkerList` |
| blocos enxutos dos marcadores | `MarkerBlocks`, `marker_blocks` | texto das páginas por blocos (P2) | `pagina-texto.mjs`, `comparePage` |
| contadores escritos na geração (exceção) | `COUNTERS` | texto de um bloco sem os marcadores, e a comparação | `plain`, `sameText` |

## As imagens da criatura no visor e o andar entre criaturas (acréscimo de 07/12, tarefa 056; revisto em 16/12, o carrossel saiu)

| Português | Inglês | Português | Inglês |
|---|---|---|---|
| as imagens da criatura, lidas do card | `gallery`, `shots` | dados das imagens no card | `gallery_json`, `data-galeria` |
| máximo de imagens no card | `MAX_CAROUSEL` | criatura vizinha | `neighbor` |
| criaturas à vista, na ordem do filtro | `visible` | andar entre criaturas | `navigate`, `update_nav` |
| montar as fichas adiadas | `mount_all` | entradas da P2 sozinhas numa parte | `HYDRATION_ALONE_PARTS` |
| entrada das imagens no visor (P2) | `[imagens]`, `checkBestiaryImages` | arrasto que troca a imagem do visor | `bind_swipe` |
| arrasto mínimo que troca a imagem | `SWIPE_PX` | trava do clique depois do arrasto | `CLICK_AFTER_SWIPE_MS` |

## Erros do editor do bestiário (acréscimo de 07/12, tarefa 077)

| Português | Inglês | Português | Inglês |
|---|---|---|---|
| erro do editor | `EditorError` | erro do card | `CardError` |
| fonte sem a forma de criatura | `Invalid` | ataque que a fonte não tem | `UnknownAttack` |
| Técnica ou Arte fora do catálogo | `MissingReference` | deslocamento ausente | `NoMovement` |

## Foco sem rolagem e o texto das páginas no CI (acréscimo de 07/12, tarefas 057 e 066)

| Português | Inglês | Português | Inglês |
|---|---|---|---|
| foco firme, sem rolagem suave | `focus_steady` | conferência do foco do Arsenal (P2) | `checkSheetArsenalFocus`, `ArsenalFocus` |
| páginas que têm de existir | `REQUIRED` | páginas pendentes | `PENDING` |
| blocos lado a lado na falha | `sideBySide` | comparação do `dist` com a referência | `pagina-texto-dist.mjs` |

## A criatura na mesa, no cliente (acréscimo de 07/12, tarefa 078)

| Português | Inglês | Português | Inglês |
|---|---|---|---|
| aviso da janela | `Notice` | pergunta com botão | `ConfirmNotice` |
| mesas em que a pessoa é Mestre | `game_master_tables`, `game_master_tables_query` | mesas que já têm a criatura | `creature_tables_query` |
| adicionar e tirar a criatura da mesa | `add_creature_mutation`, `remove_creature_mutation` | duplicado ou único aceito | `is_duplicate_error` |
| "Entrar" (o destino) | `sign_in_prompt`, `sign_in_url` | contas desligadas | `accounts_off_notice` |
| nenhuma mesa | `no_tables_notice` | erro ao buscar as mesas | `load_tables_error_text` |
| ordenar as mesas | `order_tables` | | |

## Páginas públicas, contraste e a cópia de 5ab1339a (acréscimo de 09/12, tarefas 058 a 067, 080 e 082)

| Português | Inglês | Português | Inglês |
|---|---|---|---|
| entrada dos filtros do bestiário (P2) | `[filtros]` | | |
| aviso do permalink lento (P2) | `HYDRATION_PERMALINK_SLOW_MS` | conferência das tabelas do Mestre (P2) | `checkMasterTables` |
| tela do editor do bestiário | `BestiaryEditorScreen` | página do editor (casca) | `editor_page` |
| resumos das Artes no Arcano | `SUMMARIES` | erro de página na geração | `SiteError::Page` |
| texto sobre o dourado (token) | `--on-gold` | ✕ com o ponteiro em cima (token) | `--accent-hover` |
| fraqueza de elemento (token, um valor por tema) | `--dano` | par de texto sobre fundo declarado | `PAIRS` |
| prova do botão dentro de link | `botao-em-link.mjs` | prova do contraste do texto | `contraste.mjs` |
| calculadora de recompensa | `RewardCalculator`, `reward_calc` | pacote da recompensa | `reward`, `REWARD_PKG_NAME` |
| exceções de propósito no texto das páginas | `PURPOSE`, `applyPurpose` | lista dos marcadores na página | `LIST_ID` (`mk-out`) |
| peça da mão sem nome | `NAMELESS_HAND` | nome que a tela escreve | `display_name` |
| `uid` seguro (`uidSeguro`) | `safe_uid` | | |

O pacote comum deixou de ficar sem o `centelha-data`: desde a tarefa 067, a feature `hydrate` depende direto dele.

## Telas da conta (acréscimo de 10/12, PRs 293 a 297)

| Português | Inglês | Português | Inglês |
|---|---|---|---|
| Diário da mesa | `diary` (`diary_page`, `DiaryApi`) | sessão do Diário, como o mestre e o jogador a veem | `MasterSession`, `PlayerSession` (vistas de uma `PlaySession`) |
| nota do Diário, como o mestre e o jogador a veem | `MasterNote`, `PlayerNote` | número da sessão | `SessionNumber` |
| ficha salva (aberta de `personagens`) | saved sheet (`#ficha-salva`, `data-ficha="salva"`) | só para ler | `read_only` |
| telas da conta | `centelha-telas` | aba das mesas (Personagens, Mesas) | `Tab` |

## Telas da conta, segunda parte (acréscimo de 10/12, PRs 300 a 307)

| Português | Inglês | Português | Inglês |
|---|---|---|---|
| ficha resumida | sheet summary (`SheetApi`, `centelha-ficha-card`) | Arquivos da mesa | table files (`table_files_page`, `TableFilesApi`) |
| Criaturas da mesa (a lista do mestre) | roster (`creatures_page`, `RosterApi`) | variante da casa | variant (`variant_data`) |
| diálogo do site | `ui_dialog` (`dialog.ui-dlg`) | leitura enxuta das regras do card | `SummaryRules` |

## Abas da mesa (acréscimo de 10/12, PRs 309 a 316)

| Português | Inglês | Português | Inglês |
|---|---|---|---|
| casca da mesa (cabeçalho e abas) | table shell (`mesa`, `table_open`) | Grupo da mesa | group (`group_page`, `montar_grupo`) |
| Diário da mesa | diary (`diario`) | card da criatura | creature card (`criaturas`) |
| bestiário magro da mesa | table bestiary (`mesa-bestiario.json`) | pacote por aba | per-tab package (ADR 0010) |

## A peça tirada da ficha ou da criatura (acréscimo de 23/12, PR 525)

| Português | Inglês | Português | Inglês |
|---|---|---|---|
| alcance do corpo a corpo (a regra) | `reach` (`ReachRules`, `ReachBody`, `ReachBlow`) | por que não há alcance | `NoReach` (`Ranged`, `UnknownWeapon`, `NoMeasure`) |
| desarmado, arma e ataque natural (o que bate) | `Unarmed`, `Weapon`, `Natural` | o que a arma passa da mão | `past_the_hand` |
| corpo da peça (a base e a altura) | `body` (`radius_of`, `radius_of_width`, `height_of`) | raio do enxame | `SWARM_RADIUS_CM` |
| números da peça | `PieceNumbers`, `Paces` | ataque da peça | `PieceAttack` |
| levantar acima da cabeça (`fah`) | `overhead_lift` | teto da Rajada | `flurry_cap` |
| massa que ergue peso | `lifting_mass` | altura suposta (a da Raça) | `assumed_height` |
| raio da criatura | `creature_radius` | arma que não é a do livro (`arma_diferente_do_livro`) | `unlike_the_book` |
| traço acima do teto da ficha (`ficha_acima_do_teto`) | `AboveCap` | caractere que não se vê | `unseen` |
| ataque dado no espaço do alvo, o do enxame (`no_espaco`) | `swarm` e `to_json` | teto de eventos por intenção | `grid-eventos-teto.sql` |

## Os combates da mesa (acréscimo de 23/12, PRs 526 e 536, e a F6c)

| Português | Inglês | Português | Inglês |
|---|---|---|---|
| combate da mesa (a linha da lista do Mestre) | `TableCombat` | o que o bloco dos combates pede à sessão | `CombatsApi` |
| o que um botão da lista faz (copiar o link, encerrar, reabrir, mostrar aos jogadores, tirar da lista deles) | `Act` (`Copy`, `End`, `Reopen`, `Show`, `Unshow`) | encerrar ou reabrir pela tela do combate | `Aside::End` |
| combate mostrado ao grupo (a linha da lista dos jogadores) | `SharedCombat` | o que a aba Grupo pede à sessão | `SharedCombatsApi` |
| como o combate aparece aos jogadores (o nome dado) | `Shown` (`grid_mostrar_combate`, `"mostrado"`) | ler e desenhar a lista dos jogadores | `show_shared` (chamada pelo `montar_grupo` do `centelha_telas::combates`) |
| a frase de quem gravou e não teve resposta no prazo | `WRITE_LATE` (a da leitura: `LIST_LATE`) | | |
| mapa pronto (que o Mestre escolhe para abrir o combate) | `ReadyMap`, `ready_maps`, `map_url` | mapa guardado na mesa | `StoredMap` (`grid_mapa`), `store_map_mutation` |
| abrir um combate | `create` (a tela), `new_combat` (os pedidos), `OPEN_MS` (o prazo) | por que não abriu (`maybe`: pode ter aberto) | `NotOpened` |

O `Act::Show` mostra o **combate** inteiro na lista da aba Grupo, por um pedido ao banco, e não muda nada no tabuleiro. O `Show` do motor (`"mostrar"`) mostra uma **peça** escondida dentro do combate. O mesmo vale para o `Shown` daqui e o `EventKind::Shown` (`"mostrada"`). Há também dois `montar_grupo`: o do `centelha_telas::mesa` monta o corpo do Grupo, e o do `centelha_telas::combates`, o bloco dos combates na mesma aba.

## A página mais antiga que a mesa (acréscimo de 24/12)

| Português | Inglês | Português | Inglês |
|---|---|---|---|
| o que o servidor mandou e a tela não leu | `Unread` (`Old`, `Why`) | a frase da página antiga | `OLD_PAGE` |
| a tela recusa por ser antiga | `Fed::Old` | a conferência ou a abertura que acaba assim | `Outcome::Old`, `Closed::Old` |
| por que nenhum gesto sai agora | `held` | o que só recarregar resolve, já dito | `stuck` |
| o estado da tela não bate com o do servidor | `APART` | a frase de quando o aviso volta | `OLD_PAGE_AGAIN` |
| a versão no endereço do pacote | `PKG_VERSION_MARK` | o resumo do conteúdo dele | `digest` |

## Os esbarrões juntos no registro (acréscimo de 24/12)

| Português | Inglês | Português | Inglês |
|---|---|---|---|
| a linha do registro (e o que ela abre) | `Row` (`more`) | as linhas de um lote de eventos | `Table::rows` |
| os esbarrões de um fechamento de Tick | `TickBumps` | as linhas que esta substitui | `joins` |
| o esbarrão igual do Tick de antes | `same_before` | o aviso que repete o de antes | `Notebook::repeats` |

## O caminho escolhido ponto a ponto (acréscimo de 24/12)

| Português | Inglês | Português | Inglês |
|---|---|---|---|
| o caminho que a pessoa está escolhendo | `Way` (`way.rs`) | ponto de passagem | `Way::stops`, `add_way_point` (`"passagens"` no `estado()` da P2) |
| um trecho do caminho | `Board::leg` | o caminho por todos os pontos | `Board::route_on` |

## Pôr uma peça (acréscimo de 24/12, F7d)

| Português | Inglês | Português | Inglês |
|---|---|---|---|
| a peça preparada no painel, sem lugar ainda | `Placing` | de onde ela vem | `Origin` (`Sheet`, `Creature`, `Improvised`) |
| a peça que o servidor pôs | `Placed` | a vaga da ficha | `opening` |
| o painel de pôr | `Places` (`web/mesa/place.rs`) | a volta da base no chão | `Scene::ring` |
| pôr várias seguidas | `PLACE_MANY` | o ponto do teclado a partir do meio da vista | `free_aim` |

## O modo livre do Mestre (acréscimo de 25/12)

| Português | Inglês | Português | Inglês |
|---|---|---|---|
| modo livre | `free` (`FREE_MODE`) | o que pôr a peça manda nele | `free_move` |
| a peça que o ponteiro leva | `carried` (`"levando"`) | largar a peça | `drop_piece` |

## A régua do Mestre (acréscimo de 30/12)

| Português | Inglês | Português | Inglês |
|---|---|---|---|
| a mira (o golpe e a área) | `aim::Aim` | a régua na tela do Mestre | `gauge::Gauge` |
| golpe | `strike` (`"golpe"`) | o setor marcado no anel | `sector` |
| medir uma área | `measuring` | as ferramentas de área | `TOOLS` (`mesa-area-*`) |

## Desfazer em bloco (acréscimo de 25/12)

| Português | Inglês | Português | Inglês |
|---|---|---|---|
| bloco (do Desfazer) | `Block` | o que o Desfazer manda agora | `undo_next` |
| os esbarrões dele | `own` | a linha do bloco desfeito | `undone_row` |

## As peças do painel (acréscimo de 25/12)

| Português | Inglês | Português | Inglês |
|---|---|---|---|
| a peça como o banco a guarda para o Mestre | `OwnPiece` (`Table::own`) | os números dela | `Numbers` |
| de onde ela veio | `Source` | até onde o ataque chega | `Reach` |
| as linhas do quadro | `sheet_lines` | os eventos que mudam as linhas do banco | `own_changed` |
| um ataque da peça | `Attack`, `Choice::Own` | os ataques dela na lista de ações | `own_weapons` |
| o que se soma ao dado da Iniciativa | `initiative_bonus` | rolar quem falta | `roll_the_rest` |

## Os objetos no mapa (acréscimo de 29/12)

| Português | Inglês | Português | Inglês |
|---|---|---|---|
| objeto (do mapa) | `Object`, `ObjectKind` | o contorno | `outline` |
| os objetos em jogo | `Objects` (`board/objects.rs`) | o que se guarda de um | `Kept` |
| o lugar, o giro e a queda | `Pose` | tombado | `fallen` |
| os lados e os escombros postos no mapa | `furnish` | escombros | `leaves_rubble`, `rubble_at` |
| o objeto como o grupo o conhece | `KnownObject` | lembrado | `remembered` |
| pôr, ajustar e tirar | `AddObject`, `ArrangeObject`, `RemoveObject` | como o Mestre o quer | `Arranged` |
| o golpe no objeto | `StrikeObject`, `ObjectStruck` | o que se golpeia (porta ou objeto) | `Struck` |
| o objeto na tela | `Thing` (`things.rs`) | o que o Mestre leva ou tomba | `Carry` |

## Cair e levantar-se (acréscimo de 29/12)

| Português | Inglês | Português | Inglês |
|---|---|---|---|
| derrubar (cair, `caida`) | `Down`, `Downed` | levantar-se (`levantar`, `de_pe`) | `Stand`, `Stood` |
| como a peça se levanta | `Rise` | a ação de se levantar | `ActionKind::Stand`, `STAND_TIMING` |
| quem se levantou, ou não achou lugar | `risen` | onde ela pode ficar de pé | `Spots` (`board/prone.rs`) |

## A Vida e as condições no combate (acréscimo de 31/12)

| Português | Inglês | Português | Inglês |
|---|---|---|---|
| a Vida e as condições de uma peça | `Vitals` (`board/vitals.rs`) | uma condição marcada | `ConditionMark` |
| ferir e curar (`ferir`, `curar`) | `Intent::Hp`, `HpGesture` | só derrubar | `HpGesture::KnockOut` |
| ajustar a Vida (`ajustar_vida`) | `AdjustHp` | o evento `vida` | `HpSet` |
| marcar e desmarcar (`marcar`, `desmarcar`) | `Intent::Condition` | o evento `condicao` | `ConditionSet` |
| desmaiada (`desmaiada`) | `is_faint`, `Refusal::Fainted` | não desmaia (`nao_desmaia`) | `StaysUp`, `StaysUpSet` |
| ela desmaiou de pé, e caiu (`caiu`) | `fell` | onde ela ficou de pé ao acordar (`de_pe`) | `up` |
| pôr a peça com a Vida | `PlaceWithHp` | à vista do grupo (`a_vista`) | `shown` |
| mostrar a Vida dos inimigos (`mostrar_vida`) | `ShowFoes`, `shows_foes` | o evento `vida_dos_inimigos` | `FoesShown` |
| a Vida e as condições que o grupo vê | `SeenVitals` (`board/view.rs`) | | |
