# 0021 · Vida, dano e condições da peça

Data: 30/12/2026, revisto em 31/12/2026 com as respostas do autor. Estado: aceito, em construção (veja *A divisão*).

## Contexto

A mesa não guarda a Vida de ninguém: o Mestre anota fora dela. O autor decidiu:

1. A Vida atual mora no combate. A peça entra com a da ficha, e no fim o Mestre escolhe se passa o resultado para ela.
2. **Personagens dos jogadores:** o grupo vê a Vida deles em números, sempre. Não há opção de esconder, por enquanto.
3. **Inimigos:** nada da Vida aparece, nem o estado, até o Mestre ligar um botão, que vale para todos juntos. O NPC nunca conta como aliado aqui, mesmo mostrando as intenções.
4. **Condições:** são só marcas, e o Mestre aplica o efeito. À vista por padrão, também nos inimigos; ele esconde a que quiser.
5. **A zero,** qualquer peça desmaia e cai sozinha. A do inimigo fica com a imagem cinza. Se a Vida estiver à vista, a peça diz "Incapacitado" ou "Desacordado".
6. **Três marcas de dano:** não letal, letal e agravado. Todas descontam da mesma Vida, com as mesmas penalidades. Só somam: nenhuma se transforma em outra.
7. No dano que fica na ficha mexem o dono e o Mestre.

**Os estados do livro** (Vida, Ferimentos & Cura, e `regras.json`). A porcentagem é a Vida que resta sobre a máxima, arredondada para baixo; com Vida acima de 0, nunca menos de 1%.

| Vida restante | Estado | Ações físicas | Defesa Física |
|---|---|---|---|
| 61 a 100% | Saudável | nenhuma | nenhuma |
| 31 a 60% | Machucado | −2 | −2 |
| 11 a 30% | Grave | −1d6 | −4 |
| 1 a 10% | Crítico | −2d6 | −8 |
| 0 ou menos | Desacordado ou Incapacitado | fora da briga | |

As condições são as do capítulo Condições, com `id`, nome e lembrete em `content/data/condicoes.json`.

**Ainda não está no livro:** as três marcas, o Desacordado e o limite da morte com o dano não letal (hoje ele é só a metade da máxima). O texto, a tabela de recuperação e o teste para acordar ficam fora deste ADR.

## Decisão

### 1. Onde se guarda: no motor, por evento

A Vida e as condições entram no estado do tabuleiro, numa lista à parte por peça, e não no corpo que o Tick lê.

- **Por que não uma tabela ao lado**, como o nome e a anotação: o Desfazer levaria o último movimento em vez do dano que acabou de entrar, e seria preciso um segundo histórico. No motor, o desfazer, o refazer, a repetição da rede e o registro já existem. E a queda a zero mexe na peça e na ação dela, que são do motor.
- **Por peça:** a Vida máxima (1 a 10.000); as três marcas; se ela **não desmaia** (item 4); e as condições, até 16, cada uma com o `id` e se está à vista. A peça pode não ter Vida: é o caso das que já estão nos combates de hoje.
- **A Vida que resta não se guarda:** é a máxima menos a soma das marcas, e pode ficar negativa. Assim os dois números nunca discordam.
- **Por combate:** se a Vida dos inimigos está à vista (item 6).
- O instantâneo e o hash levam o "não desmaia" junto da Vida, na versão 7.
- O motor não conhece o catálogo das condições: confere só a forma do `id` e a repetição. Quem oferece a lista é a tela.

### 2. A conta das três marcas

**Vida = máxima − (agravado + letal + não letal).** O dano entra inteiro na marca que o Mestre escolheu, também em 0 ou menos. O mais grave empurra o mais leve: na barra, vêm o agravado, o letal e o não letal, nessa ordem.

| | Quando |
|---|---|
| **Desacordado** | Vida em 0 ou menos, e agravado + letal abaixo da máxima |
| **Incapacitado** | agravado + letal igual à máxima ou acima |
| **Passou do limite da morte** | Vida ≤ −mínimo(metade da máxima + não letal, máxima) |

A metade arredonda para cima com Centelha e para baixo sem ela, como hoje.

**A cura comum** fecha primeiro o não letal, depois o letal, e nunca o agravado. **A cura do agravado** é um gesto à parte: fecha só ele, e pode vir antes da outra.

**"Só derrubar"** (Combate, *Derrubar sem matar*): um botão à parte, ao lado dos três danos. É sempre não letal, para em 0, e o que sobra se perde. Era para ser uma caixa do dano não letal, mas ela ficaria marcada de um golpe para o outro, e o seguinte sairia fraco sem ninguém notar.

**Exemplo do autor.** Vida 30, com 20 não letais e 5 letais: restam 5. Mais 10 letais dão 15 letais e 20 não letais, Vida −5: Desacordado, porque 15 não chega a 30. O limite é −30: metade (15) mais 20 dá 35, e a máxima segura em 30.

**Só de dano não letal** também se morre, mas é preciso o dobro da máxima: 60 pontos em quem tem 30.

### 3. O gesto do Mestre

No quadro da peça escolhida: a Vida em números com as três marcas, o estado com a penalidade dele como lembrete, em quanto ela morre, um campo de número, três botões de dano (**Não letal**, **Letal**, **Agravado**), **Curar** e **Curar agravado**, e as condições como marcas de um clique.

- O botão é a escolha do tipo: um número e um clique. A dica de cada um diz o que é dele. Não letal: Impacto. Letal: Corte, Perfuração, queda alta, esmagamento, golpe de criatura gigante, fogo, frio, raio, ácido e veneno. Terra, gelo e água: conforme o efeito.
- O motor guarda a marca, e não a causa: quem julga a causa é o Mestre.

| Intenção, só do Mestre | O que faz |
|---|---|
| `ferir {peca, dano, marca, so_derrubar}` | o dano que já passou da Absorção |
| `curar {peca, cura, agravado}` | a cura comum, ou só a do agravado |
| `ajustar_vida {peca, vida}` | dá, corrige ou tira (`null`) a máxima e as marcas |
| `nao_desmaia {peca, sim}` | item 4. O evento tem o mesmo nome, com `caiu` ou `de_pe` (o lugar) quando ela cai ou se levanta |
| `marcar {peca, condicao, a_vista}` | põe a marca, ou troca se o grupo a vê |
| `desmarcar {peca, condicao}` | tira |
| `mostrar_vida {inimigos}` | item 6. O evento é `vida_dos_inimigos {a_vista}` |

- `ferir` e `curar` levam a diferença, e não o total: dois cliques seguidos somam, sem um apagar o outro.
- Tudo vale na hora, sem Ticks e em qualquer fase. Os eventos são só do Mestre. A linha do registro diz "Korg: 10 de dano letal, −5 de 30. Desacordado, caiu".
- A lista das condições deixa de fora o que o tabuleiro já sabe ou mede: Caído, Flanqueado, as coberturas, Escondido e Terreno difícil.

### 4. A zero

**Chegar a 0 ou menos, no mesmo evento do dano:**
- a peça cai onde está, como no Cair (ADR 0020), e está **desmaiada**;
- a ação e a ordem de movimento dela acabam, e os Ticks se gastaram. O Cair comum não faz isso, porque quem está só Caído age;
- ela deixa de dar vista ao grupo (31/12/2026): não vê peça, porta, objeto nem chão, não conta a chave da porta que alcança, e a secreta que se abre só na frente dela não se revela. Vale também para o aliado, o enxame e quem já estava no chão. O dono segue vendo a própria peça no lugar, com a Vida, e o chão embaixo dela, mais o que os companheiros veem. Com todos no chão, sobram as próprias peças, as marcas e o que já se explorou. Ao acordar, a vista volta no mesmo lote;
- enquanto está desmaiada, não declara, não anda, não abre porta e não se levanta: a recusa é `desmaiada`, também para o Mestre, que pode acordá-la, virá-la e mudá-la de lugar.

O evento é um só, `vida {peca, gesto, valor, vida, caiu}` (o `caiu` só vem quando a peça cai): **um Desfazer devolve tudo**, a Vida, a peça de pé, a ação e a ordem. Vale também para o ajuste que leva a 0.

**A cura que a deixa com 1 ou mais** a acorda, no mesmo evento, e ela segue Caída até se levantar pelo preço de sempre. O dano que ela levar no chão não a derruba de novo; se voltar a 0 ou menos, desmaia outra vez.

**Não desmaia** (`nao_desmaia`): para as Proezas que mantêm de pé, o morto-vivo e o que o Mestre decidir.
- Ligada antes, a peça passa de 0 sem cair nem parar.
- Ligada depois, ela acorda e fica de pé na hora, no lugar que o levantar-se escolheria (ADR 0020, item 3). Sem lugar, ela acorda e continua Caída.
- Desligada com a Vida em 0 ou menos, ela desmaia. Fica ligada até o Mestre desligar.

**O enxame não cai.** Em 0 ele desmaia do mesmo jeito: para, não age e fica cinza.

**A morte não é automática.** O quadro diz o limite de agora, avisa quando a Vida passou dele, e "Morto" é uma marca do Mestre.

**Desfazer a peça só.** A Vida, a condição e o desmaio são mudanças dela: o `estado` do `peca_devolvida` os leva. O botão de mostrar a Vida dos inimigos não é da peça, e não volta com ela. A Vida da porta segue como está: o desfazer da peça não a devolve. Se o que volta é só a Vida, o "não desmaia" ou uma condição, o tempo e a ordem da peça ficam os de agora: devolver o tempo mudaria a peça à vista do grupo, e contaria que havia algo escondido. O que a fez desmaiar volta inteiro.

### 5. Como a peça recebe a Vida

- O `centelha-fichas-wasm` passa a dar `vida: {maxima, metade}`, pela conta que a ficha e o bestiário já fazem. A `metade` já vem arredondada pela Centelha: entra no limite da morte, é só para o quadro do Mestre e fica nos números de `grid_peca`. Se o Mestre muda a máxima, ou a peça é improvisada, a metade arredonda para cima.
- A função põe `vida` no corpo do `por`, no mesmo evento `colocada`: desfazer o pôr leva a Vida junto.
- **Ficha:** a máxima e as três marcas que ela já tem (item 8). Se entra em 0 ou menos, entra desmaiada. **Criatura:** a do bestiário, inteira, uma por peça: três goblins, três Vidas. **Enxame:** a do enxame. **Improvisada:** o Mestre digita, ou deixa sem.
- A ficha que muda no meio do combate não muda a peça. O Mestre ajusta, se quiser.

### 6. O que o grupo recebe

**O botão** "Mostrar a Vida dos inimigos" é do combate e fica no estado do motor, porque a vista é uma função só do estado. Nasce desligado. É um evento, e o Desfazer o leva como qualquer outro.

- **Inimigo**, aqui, é toda peça que não é de jogador: também o NPC aliado, com as intenções à mostra ou não.
- O painel "o que os jogadores veem" do Escudo continua valendo para o rastreador do site. O combate não o lê: os padrões dele são outros.

Cada peça vista ganha, na vista do grupo:
- **`vida`**, a máxima e as três marcas: sempre na peça de jogador; na do Mestre, só com o botão ligado. Só se a peça tem Vida anotada. O estado (Machucado, Grave, Desacordado) a página tira daí, pela mesma conta: não há campo para ele.
- **`desmaiada`**, só quando é verdade, com o botão ligado ou não: quem vê a peça a vê no chão, sem sentidos. É daí que sai o cinza do inimigo. As palavras "Desacordado" e "Incapacitado" só aparecem com a `vida`. A peça que não desmaia não leva este campo.
- **`condicoes`**, só as que estão à vista, em ordem de `id`. O Mestre recebe também as ocultas.

A marca "visto por último aqui" não leva nada disto.

**Trocar o botão no meio do combate** muda, no lote seguinte, todos os inimigos vistos de uma vez; os de fora da vista mudam quando voltarem a ser vistos. Desligar vale dali em diante: o que já chegou ao navegador já foi lido.

**Não há caminho privado do dono.** A primeira versão deste ADR mandava os números só a ele, por uma tabela e um canal próprios. O grupo inteiro os vê, e eles vão na vista, que é uma só.

### 7. O sigilo dos inimigos

Com o botão desligado, **ferir, curar e ajustar um inimigo não muda nada do que o grupo recebe até ele chegar a zero**: nem lote, nem `aseq`, nem mensagem no canal. Chegar a zero só aparece a quem vê a peça.

| Por onde poderia sair | Prova |
|---|---|
| O conteúdo e o tamanho | dois mundos por sorteio, com a vista, o lote e o `hash_visao` iguais byte a byte: Vidas e marcas de dano quaisquer nos inimigos, ou nenhuma Vida anotada, desde que a peça esteja desmaiada nos dois mundos ou em nenhum |
| A hora | na função: ferir um inimigo sem chegar a zero, ferir o que já desmaiou, ferir quem está fora da vista e pôr marca oculta deixam a vista, o `aseq` e o canal parados |
| O que se passa no escuro | dois mundos com o grupo inteiro desmaiado: o que os inimigos fazem e as portas que mexem não mudam a vista, os lotes nem as respostas, também no Tick, no desfazer e no refazer (`tests/blind.rs`) |
| A queda fora da vista | dois mundos: a peça que desmaia longe do grupo não muda nada; quando é vista, aparece no chão |
| As respostas ao jogador | a única recusa nova é `desmaiada`, da peça do próprio jogador. Dois mundos: com Vidas de inimigos e marcas ocultas quaisquer, cada pedido dele tem a mesma resposta |
| A prévia do jogador | lê só o `desmaiada` da vista; a recusa é a mesma do servidor |
| O botão | ligar sem nenhum inimigo com Vida à vista não manda nada; ligado, o inimigo fora da vista segue sem sinal |
| O NPC aliado | os mesmos dois mundos, com ele mostrando as intenções |
| O desfazer e o refazer | os mesmos dois mundos, com os dois no meio |
| O erro e o log | levam só o código; um teste procura a Vida neles |

**Limites aceitos.** O inimigo que desmaia diz que a Vida dele cabia no dano que levou. É como na mesa de verdade.

### 8. O resultado volta para a ficha

- Ao encerrar o combate, a tela lista os personagens com dano mudado: "Korg: a ficha tem 0; passar 20 não letal e 15 letal?". As caixas vêm **desmarcadas**, e nada passa sem o Mestre marcar.
- Fica numa tabela à parte, `personagem_dano (personagem_id, nao_letal, letal, agravado)`, no molde da `personagem_desgaste`: a ficha aprovada não muda. Guardam-se as marcas, como no livro: se a máxima mudar depois, a conta continua certa.
- O dono e o Mestre da mesa leem e gravam. Os colegas não a leem: fora do combate, quanto da ficha um vê do outro é o painel do Escudo que diz.
- Passar de novo troca os valores, não soma. As condições não passam. Se passar falhar, o combate encerra e a tela diz o que não foi.
- No próximo combate, a peça entra com o que estiver marcado.

### 9. A chave e a volta

- **`MESA_VIDA`**, na `mesa-intencao`, desligada por padrão. **Só vale com a `MESA_CAIDO` ligada:** sem ela, a peça que acorda não teria como se levantar. Com a `MESA_VIDA` sozinha, a função a trata como desligada e avisa no log.
- Até a chave existir (PR 7), a função recusa os gestos e o pôr com `vida` sempre: o motor já os conhece, e nada pode se gravar antes de as páginas saberem ler.
- Desligada, os gestos são recusados pelo pedido, antes do motor (`vida_desligada`), e a peça posta não leva `vida`. O combate que já tem Vida segue, com o levantar-se junto, mesmo que a `MESA_CAIDO` se desligue depois.
- **No CI,** uma combinação a mais: `MESA_CAIDO` e `MESA_VIDA`, com os objetos como estiverem em produção.
- **A ordem:** o motor no main; as páginas que leem os campos novos no ar por 10 minutos; a função; a `MESA_CAIDO`, com as linhas do menu dela; a `MESA_VIDA`; e só então a tela que grava. Com a função antiga, as páginas não mostram nada de novo.
- **O instantâneo:** a versão 7 só se escreve quando há Vida, condição ou o botão ligado. Sem isso, os bytes são os de hoje.
- **A volta à função anterior:** ela não lê a `colocada` com `vida`, os eventos novos nem o instantâneo 7. Uma consulta (`combates_com_vida.sql`) conta esses combates no histórico, no base e no instantâneo. Com algum aberto, desliga-se a chave e fica-se na função nova. A volta da `personagem_dano` avisa que apaga o que foi marcado.

## A divisão

Os tamanhos são estimativa, em linhas mudadas com os testes. O do WebAssembly quem diz é o CI.

| PR | O que leva | Tamanho |
|---|---|---|
| 1. Motor: a conta | as três marcas, a cura, os estados e o limite da morte, com os sorteios, conferidos com o `regras.json` | pequeno, ~500 |
| 2. Motor: Vida e condições no estado | os gestos e os eventos, o desfazer, o instantâneo 7, as fixtures | médio, ~1.200 |
| 3. Motor: a zero | cair, desmaiar, acordar, não desmaia, as recusas | médio, ~800 |
| 4. Motor: a vista | o botão dos inimigos, os campos novos, os dois mundos | médio, ~800 |
| 5. Fichas: a Vida nos números | ficha, criatura e enxame, conferidos com o bestiário | pequeno, ~250 |
| 6. Páginas que leem | o quadro do Mestre só de leitura e o registro; a Vida, o estado, as condições e o cinza na página do jogador | médio, ~800 |
| 7. Função | a chave, a Vida ao pôr a peça, as provas da hora; sem migração | médio, ~500 |
| 8. Os gestos do Mestre | dano, cura, condições, não desmaia e o botão dos inimigos | médio, ~800 |
| 9. O resultado na ficha | `personagem_dano`, a lista ao encerrar, a peça que entra ferida | médio, ~700 |

Cada um do 2 ao 4 depende do anterior; o 5 não depende de nenhum. Do 1 ao 8, a mesa já serve para jogar; o 9 pode vir depois.

## Fora daqui

O golpe que tira Vida sozinho, a Absorção, a penalidade do ferimento nas contas da mesa, o Sangramento a cada 6 Ticks, a duração das condições, o Tratar, a Recuperação e o teste para acordar. Cada automação entra depois, uma de cada vez.
