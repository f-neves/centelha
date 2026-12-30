# 0021 · Vida, dano e condições da peça

Data: 30/12/2026, revisto no mesmo dia com as respostas do autor. Estado: proposto, sem código. O caminho (no motor, por evento) está aprovado.

## Contexto

A mesa não guarda a Vida de ninguém: o Mestre anota fora dela. O autor decidiu em 30/12/2026:

1. A Vida atual mora no combate. A peça entra com a da ficha, e no fim o Mestre escolhe se passa o resultado para ela.
2. **Aliados:** os jogadores veem a Vida em números, por padrão. O Mestre pode trocar para só o estado, ou para nada.
3. **Inimigos:** por padrão, nada da Vida aparece, nem o estado. O Mestre pode mostrar.
4. **Condições:** são só marcas, e o Mestre aplica o efeito. À vista por padrão, também nos inimigos; ele esconde a que quiser.
5. **A zero,** qualquer peça desmaia e cai sozinha. A do inimigo fica com a imagem cinza. Se a Vida ou o estado estiver à vista, a peça diz "Incapacitado" ou "Desacordado".
6. **Três marcas de dano:** não letal, letal e agravado. Todas descontam da mesma Vida, com as mesmas penalidades.
7. No dano que fica na ficha mexem o dono e o Mestre.

**Os estados do livro** (Vida, Ferimentos & Cura, e `regras.json`). A porcentagem é a Vida que resta sobre a máxima, arredondada para baixo; com Vida acima de 0, nunca menos de 1%.

| Vida restante | Estado | Ações físicas | Defesa Física |
|---|---|---|---|
| 61 a 100% | Saudável | nenhuma | nenhuma |
| 31 a 60% | Machucado | −2 | −2 |
| 11 a 30% | Grave | −1d6 | −4 |
| 1 a 10% | Crítico | −2d6 | −8 |
| 0 ou menos | Desacordado ou Incapacitado | fora da briga | |

Morre-se em −(Vida máxima ÷ 2); a divisão que não é exata arredonda para cima com Centelha e para baixo sem ela. As condições são as do capítulo Condições, com `id`, nome e lembrete em `content/data/condicoes.json`.

**Ainda não está no livro:** as três marcas e o Desacordado. O texto, a tabela de recuperação e o teste para acordar ficam fora deste ADR.

## Decisão

### 1. Onde se guarda: no motor, por evento

A Vida e as condições entram no estado do tabuleiro, numa lista à parte por peça, e não no corpo que o Tick lê.

- **Por que não uma tabela ao lado**, como o nome e a anotação: o Desfazer levaria o último movimento em vez do dano que acabou de entrar, e seria preciso um segundo histórico. No motor, o desfazer, o refazer, a repetição da rede e o registro já existem. E a queda a zero mexe na peça e na ação dela, que são do motor.
- **Por peça:** a Vida máxima (1 a 10.000); as três marcas; se ela **não desmaia** (item 4); e as condições, até 16, cada uma com o `id` e se está à vista. A peça pode não ter Vida: é o caso das que já estão nos combates de hoje.
- **A Vida que resta não se guarda:** é a máxima menos a soma das marcas. Assim os dois números nunca discordam.
- **Por combate:** as duas opções do item 6.
- O motor não conhece o catálogo das condições: confere só a forma do `id` e a repetição. Quem oferece a lista é a tela.

### 2. A conta das três marcas

**O dano entra ponto a ponto:**
- Com Vida acima de 0, o ponto entra na marca que o Mestre escolheu.
- Em 0, com alguma marca não letal, o ponto transforma uma não letal em letal. A Vida continua em 0.
- Em 0, sem marca não letal, o ponto desce a Vida abaixo de zero. O ponto não letal, aí, entra como letal: não há como morrer de marca não letal.

**A cura** fecha primeiro o não letal, depois o letal. O agravado só fecha com a caixa "fecha agravado", que o Mestre liga quando o livro permite, e por último.

**Em 0 ou menos:** com alguma marca não letal, Desacordado; sem nenhuma, Incapacitado.

**A regra que nunca se quebra:** Vida abaixo de zero quer dizer nenhuma marca não letal. O motor recusa o ajuste do Mestre que a quebre, e a leitura do instantâneo também a confere.

**Exemplo.** Korg, Vida 34, tem 20 de letal e 10 de não letal: restam 4. Leva 6 de Corte: 4 entram como letal, e ele chega a 0 (24 e 10). Os 2 que sobram transformam 2 não letais em letais (26 e 8). Está Desacordado. Com mais 8, fica todo letal: Incapacitado, ainda em 0. O ponto seguinte o leva a −1.

**"Só derrubar"** (Combate, *Derrubar sem matar*): uma caixa do dano não letal. O golpe para em 0, e o que sobra se perde.

### 3. O gesto do Mestre

No quadro da peça escolhida: a Vida em números com as três marcas, o estado com a penalidade dele como lembrete, em quanto ela morre, um campo de número, três botões de dano (**Não letal**, **Letal**, **Agravado**), **Curar**, e as condições como marcas de um clique.

- O botão é a escolha do tipo: um número e um clique. A dica de cada um diz o que é dele. Não letal: Impacto. Letal: Corte, Perfuração, queda alta, esmagamento, golpe de criatura gigante, fogo, frio, raio, ácido e veneno. Terra, gelo e água: conforme o efeito.
- O motor guarda a marca, e não a causa: quem julga a causa é o Mestre.

| Intenção, só do Mestre | O que faz |
|---|---|
| `ferir {peca, dano, marca, so_derrubar}` | o dano que já passou da Absorção |
| `curar {peca, cura, agravado}` | fecha as marcas, na ordem do item 2 |
| `ajustar_vida {peca, vida}` | dá, corrige ou tira (`null`) a máxima e as marcas |
| `nao_desmaia {peca, sim}` | item 4 |
| `marcar {peca, condicao, a_vista}` | põe a marca, ou troca se o grupo a vê |
| `desmarcar {peca, condicao}` | tira |
| `mostrar_vida {aliados, inimigos}` | item 6 |

- `ferir` e `curar` levam a diferença, e não o total: dois cliques seguidos somam, sem um apagar o outro.
- Tudo vale na hora, sem Ticks e em qualquer fase. Os eventos são só do Mestre. A linha do registro diz "Korg: 6 de dano letal, 0 de 34. Desacordado, caiu".
- A lista das condições deixa de fora o que o tabuleiro já sabe ou mede: Caído, Flanqueado, as coberturas, Escondido e Terreno difícil.

### 4. A zero

**Chegar a 0 ou menos, no mesmo evento do dano:**
- a peça cai onde está, como no Cair (ADR 0020), e está **desmaiada**;
- a ação e a ordem de movimento dela acabam, e os Ticks se gastaram. O Cair comum não faz isso, porque quem está só Caído age;
- enquanto está desmaiada, não declara, não anda, não abre porta e não se levanta: a recusa é `desmaiada`.

O evento é um só, `vida {peca, gesto, valor, vida, caiu}`: **um Desfazer devolve tudo**, a Vida, a peça de pé, a ação e a ordem. Vale também para o ajuste que leva a 0.

**A cura que a tira de 0** a acorda, no mesmo evento, e ela segue Caída até se levantar pelo preço de sempre. O dano que ela levar no chão não a derruba de novo; se voltar a 0, desmaia outra vez.

**Não desmaia** (`nao_desmaia`): para as Proezas que mantêm de pé, o morto-vivo e o que o Mestre decidir.
- Ligada antes, a peça passa de 0 sem cair nem parar.
- Ligada depois, ela acorda e fica de pé na hora, no lugar que o levantar-se escolheria (ADR 0020, item 3). Sem lugar, ela acorda e continua Caída.
- Desligada com a Vida em 0 ou menos, ela desmaia. Fica ligada até o Mestre desligar.

**O enxame não cai.** Em 0 ele desmaia do mesmo jeito: para, não age e fica cinza.

**A morte não é automática.** O quadro avisa quando a Vida passou do limite, e "Morto" é uma marca do Mestre.

**Desfazer a peça só.** A Vida, a condição e o desmaio são mudanças dela: o `estado` do `peca_devolvida` os leva. As duas opções de mostrar não são da peça, e não voltam com ela. A Vida da porta segue como está: o desfazer da peça não a devolve.

### 5. Como a peça recebe a Vida

- O `centelha-fichas-wasm` passa a dar `vida: {maxima, morre_em}`, pela conta que a ficha e o bestiário já fazem. A `morre_em` é só para o quadro do Mestre e fica nos números de `grid_peca`.
- A função põe `vida` no corpo do `por`, no mesmo evento `colocada`: desfazer o pôr leva a Vida junto.
- **Ficha:** a máxima e as três marcas que ela já tem (item 8). Se entra em 0 ou menos, entra desmaiada. **Criatura:** a do bestiário, inteira, uma por peça: três goblins, três Vidas. **Enxame:** a do enxame. **Improvisada:** o Mestre digita, ou deixa sem.
- A ficha que muda no meio do combate não muda a peça. O Mestre ajusta, se quiser.

### 6. O que o grupo recebe

**As duas opções** são do combate e ficam no estado do motor, porque a vista é uma função só do estado. Cada uma vale `numeros`, `estado` ou `nada`; o combate nasce com `numeros` para os aliados e `nada` para os inimigos. São um evento, e o Desfazer as leva como qualquer outro.

- **Aliado** é a peça de jogador e, até a resposta da pergunta 5, o NPC aliado que mostra as intenções. **Inimigo** é todo o resto.
- O painel "o que os jogadores veem" do Escudo continua valendo para o rastreador do site. O combate não o lê: os padrões dele são outros (o estado do inimigo vem à vista).

| Opção | O que a peça vista ganha na vista do grupo |
|---|---|
| `numeros` | `vida`: a máxima e as três marcas, se ela tem Vida |
| `estado` | `estado`: `machucado`, `grave`, `critico`, `desacordado` ou `incapacitado` |
| `nada` | nada |

Em qualquer opção:
- **`desmaiada`**, só quando é verdade: quem vê a peça a vê no chão, sem sentidos. É daí que sai o cinza do inimigo. As palavras "Desacordado" e "Incapacitado" só com o número ou o estado à vista.
- **`condicoes`**, só as que estão à vista, em ordem de `id`. O Mestre recebe também as ocultas.
- Com `estado`, o Saudável não se escreve: a peça inteira, a que perdeu 39% e a que não tem Vida anotada saem iguais.
- A peça que não desmaia, em 0 ou menos, não leva `desmaiada`. Com o número ou o estado à vista, a palavra sai como é.
- A marca "visto por último aqui" não leva nada disto.

**Trocar no meio do combate** muda, no lote seguinte, todas as peças vistas de uma vez; as de fora da vista mudam quando voltarem a ser vistas. Esconder vale dali em diante: o que já chegou ao navegador não se apaga da memória de ninguém.

**O caminho privado do dono sai.** Na primeira versão deste ADR, os números iam só ao dono, por uma tabela e um canal próprios. Com os números dos aliados na vista do grupo, ele só serviria quando o Mestre os esconde. Custaria uma tabela, uma política de canal, um aviso e a prova de acesso deles, para o caso raro. Fica a pergunta 1.

### 7. O sigilo dos inimigos

Com a opção padrão, **ferir, curar e ajustar um inimigo não muda nada do que o grupo recebe até ele chegar a zero**: nem lote, nem `aseq`, nem mensagem no canal. Chegar a zero só aparece a quem vê a peça.

| Por onde poderia sair | Prova |
|---|---|
| O conteúdo e o tamanho | dois mundos por sorteio, com a vista, o lote e o `hash_visao` iguais byte a byte. Com `nada`: Vidas e marcas quaisquer, desde que a peça esteja desmaiada nos dois mundos ou em nenhum. Com `estado`: Vidas diferentes na mesma faixa, e os pares na beira de cada uma |
| A hora | na função: ferir sem chegar a zero, ferir quem está em zero, ferir quem está fora da vista e pôr marca oculta deixam a vista, o `aseq` e o canal parados |
| A queda fora da vista | dois mundos: a peça que desmaia longe do grupo não muda nada; quando é vista, aparece no chão |
| As respostas ao jogador | a única recusa nova é `desmaiada`, da peça do próprio jogador. Dois mundos: com Vidas de inimigos e marcas ocultas quaisquer, cada pedido dele tem a mesma resposta |
| A prévia do jogador | lê só o `desmaiada` da vista; a recusa é a mesma do servidor |
| A troca da opção | com `nada` antes e depois, ou sem peça vista que mude, nada sai |
| O desfazer e o refazer | os mesmos dois mundos, com os dois no meio |
| O erro e o log | levam só o código; um teste procura a Vida neles |

**Limites aceitos.** O inimigo que desmaia diz que a Vida dele cabia no dano que levou. Com `estado`, quem soma o dano e vê a palavra mudar estima a Vida. É como na mesa de verdade.

### 8. O resultado volta para a ficha

- Ao encerrar o combate, a tela lista os personagens com dano mudado: "Korg: a ficha tem 0; passar 8 não letal e 26 letal?". As caixas vêm **desmarcadas**, e nada passa sem o Mestre marcar.
- Fica numa tabela à parte, `personagem_dano (personagem_id, nao_letal, letal, agravado)`, no molde da `personagem_desgaste`: a ficha aprovada não muda. Guardam-se as marcas, como no livro: se a máxima mudar depois, a conta continua certa.
- O dono e o Mestre da mesa leem e gravam. Os colegas não a leem: o Mestre pode ter escondido os números.
- Passar de novo troca os valores, não soma. As condições não passam. Se passar falhar, o combate encerra e a tela diz o que não foi.
- No próximo combate, a peça entra com o que estiver marcado.

### 9. A chave e a volta

- **`MESA_VIDA`**, na `mesa-intencao`, desligada por padrão. **Só vale com a `MESA_CAIDO` ligada:** sem ela, a peça que acorda não teria como se levantar. Com a `MESA_VIDA` sozinha, a função a trata como desligada e avisa no log.
- Desligada, os gestos são recusados pelo pedido, antes do motor (`vida_desligada`), e a peça posta não leva `vida`. O combate que já tem Vida segue, com o levantar-se junto, mesmo que a `MESA_CAIDO` se desligue depois.
- **No CI,** uma combinação a mais: `MESA_CAIDO` e `MESA_VIDA`, com os objetos como estiverem em produção.
- **A ordem:** o motor no main; as páginas que leem os campos novos no ar por 10 minutos; a função; a `MESA_CAIDO`, com as linhas do menu dela; a `MESA_VIDA`; e só então a tela que grava. Com a função antiga, as páginas não mostram nada de novo.
- **O instantâneo:** a versão 7 só se escreve quando há Vida, condição ou opção fora do padrão. Sem isso, os bytes são os de hoje.
- **A volta à função anterior:** ela não lê a `colocada` com `vida`, os eventos novos nem o instantâneo 7. Uma consulta (`combates_com_vida.sql`) conta esses combates no histórico, no base e no instantâneo. Com algum aberto, desliga-se a chave e fica-se na função nova. A volta da `personagem_dano` avisa que apaga o que foi marcado.

## A divisão

Os tamanhos são estimativa, em linhas mudadas com os testes. O do WebAssembly quem diz é o CI.

| PR | O que leva | Tamanho |
|---|---|---|
| 1. Motor: a conta | as três marcas, a cura, os estados, só a conta e os sorteios dela, conferida com o `regras.json` | pequeno, ~500 |
| 2. Motor: Vida e condições no estado | os gestos e os eventos, o desfazer, o instantâneo 7, as fixtures | médio, ~1.200 |
| 3. Motor: a zero | cair, desmaiar, acordar, não desmaia, as recusas | médio, ~800 |
| 4. Motor: a vista | as duas opções, os campos novos, os dois mundos | médio, ~900 |
| 5. Fichas: a Vida nos números | ficha, criatura e enxame, conferidos com o bestiário | pequeno, ~250 |
| 6. Páginas que leem | o quadro do Mestre só de leitura e o registro; a Vida, a palavra, as marcas e o cinza na página do jogador | médio, ~800 |
| 7. Função | a chave, a Vida ao pôr a peça, as provas da hora; sem migração | médio, ~500 |
| 8. Os gestos do Mestre | dano, cura, marcas, não desmaia e as opções | médio, ~800 |
| 9. O resultado na ficha | `personagem_dano`, a lista ao encerrar, a peça que entra ferida | médio, ~700 |

Cada um do 2 ao 4 depende do anterior; o 5 não depende de nenhum. Do 1 ao 8, a mesa já serve para jogar; o 9 pode vir depois.

## Fora daqui

O golpe que tira Vida sozinho, a Absorção, a penalidade do ferimento nas contas da mesa, o Sangramento a cada 6 Ticks, a duração das condições, o Tratar, a Recuperação e o teste para acordar. Cada automação entra depois, uma de cada vez.

## Perguntas ao autor

1. **Quando o Mestre esconde os números dos aliados, o dono ainda vê os do próprio personagem?** **Recomendo** que não: ele vê o mesmo que o grupo, e o Mestre conta a ele. O contrário pede um canal só para cada jogador, e dá para juntar depois.
2. **O dano que passa de 0 continua contando no mesmo golpe?** Korg tem 4 de Vida e leva 6 de Corte. **Recomendo** que sim: 4 o levam a 0, e os outros 2 já transformam não letal em letal. Um golpe enorme pode então matar de uma vez, como hoje no livro.
3. **O dano agravado em quem está Desacordado vira o quê?** **Recomendo** que transforme o não letal em agravado, e não em letal: senão, a ferida que não fecha passaria a fechar com descanso.
4. **O Mestre mostra a Vida de um inimigo só, ou de todos juntos?** **Recomendo** todos juntos, por ora, e a escolha por peça depois, se fizer falta.
5. **O NPC aliado conta como aliado?** **Recomendo** que sim quando ele mostra as intenções ao grupo, e que o outro conte como inimigo: você já decidiu que dele o grupo vê só o corpo.
