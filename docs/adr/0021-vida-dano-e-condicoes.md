# 0021 · Vida, dano e condições da peça

Data: 30/12/2026. Estado: proposto, sem código. Falta a resposta do autor às perguntas do fim.

## Contexto

A mesa não guarda a Vida de ninguém: o Mestre anota fora dela. O autor decidiu em 30/12/2026:

1. A Vida atual mora no combate. A peça entra com a Vida da ficha, e no fim o Mestre escolhe se passa o resultado para ela.
2. O jogador vê os números do próprio personagem. Dos outros, só um estado geral.
3. Condição é só uma marca: o Mestre aplica o efeito.
4. Quem está se levantando não anda até ficar de pé (já é assim, ADR 0020).

**O que o livro dá** (Vida, Ferimentos & Cura; os mesmos números estão no `regras.json`). A porcentagem é a Vida que resta sobre a máxima, arredondada para baixo; com Vida acima de 0, nunca menos de 1%.

| Vida restante | Estado | Ações físicas | Defesa Física |
|---|---|---|---|
| 61 a 100% | Saudável | nenhuma | nenhuma |
| 31 a 60% | Machucado | −2 | −2 |
| 11 a 30% | Grave | −1d6 | −4 |
| 1 a 10% | Crítico | −2d6 | −8 |
| 0 ou menos | Incapacitado | fora da briga | |

- A Vida desce abaixo de zero. Morre-se em −(Vida máxima ÷ 2); a divisão que não é exata arredonda para cima com Centelha e para baixo sem ela.
- Há um número só: dano é dano, cura é cura. A exceção é o dano agravado (pergunta 5).
- As condições são as do capítulo Condições; a lista com `id`, nome e lembrete já existe em `content/data/condicoes.json`.

**O que já existe e serve:** a `mesa-intencao` já calcula os números da peça pela ficha ou pela criatura (`por_peca`), e o `peca_devolvida` já devolve uma peça inteira a como ela estava.

## Decisão

### 1. Onde se guarda: no motor, por evento

A Vida e as condições entram no estado do tabuleiro, numa lista à parte por peça (`vitals`), e não no corpo que o Tick lê. O Tick, o caminho, a visão e as recusas não a leem.

- **Por que não uma tabela ao lado**, como o nome e a anotação: o botão Desfazer desfaria o último movimento em vez do dano que acabou de entrar, e seria preciso um segundo histórico, com outro refazer. No motor, o desfazer, o refazer, a repetição da rede e o registro já existem.
- **O preço:** formato novo de evento, de instantâneo e de vista, e a ordem de publicação do item 7.
- **O que se guarda por peça:** a Vida máxima (1 a 10.000), a que resta (de −10.000 à máxima) e as condições: até 16 por peça, cada uma com o `id` e se está à vista do grupo. A peça pode não ter Vida: é o caso das que já estão nos combates de hoje.
- O motor não conhece o catálogo: confere só a forma do `id` e a repetição. Quem oferece a lista é a tela.

### 2. Como a peça recebe a Vida

- O `centelha-fichas-wasm` passa a dar `vida: {maxima, morre_em}`, pela conta que a ficha e o bestiário já fazem. A `morre_em` é só para o quadro do Mestre e fica nos números de `grid_peca`.
- A função põe `vida` no corpo do `por`. Vai no mesmo evento `colocada`: desfazer o pôr leva a Vida junto.
- **Ficha:** a máxima, menos o que a ficha já tem marcado (item 6). **Criatura:** a do bestiário, inteira, uma por peça: três goblins, três Vidas. **Enxame:** a do enxame, como o bestiário a dá. **Improvisada:** o Mestre digita, ou deixa sem.
- A ficha que muda no meio do combate não muda a peça. O Mestre ajusta, se quiser.

### 3. O gesto do Mestre

No quadro da peça escolhida: a Vida em números, o estado do livro com a penalidade dele como lembrete, em quanto ela morre, um campo de número com **Dano** e **Cura**, e as condições como marcas de um clique.

| Intenção, só do Mestre | O que faz |
|---|---|
| `ferir {peca, dano}` | tira da Vida; o dano já é o que passou da Absorção |
| `curar {peca, cura}` | soma, até a máxima |
| `ajustar_vida {peca, vida}` | dá, corrige ou tira (`null`) a máxima e a que resta |
| `marcar {peca, condicao, a_vista}` | põe a marca, ou troca se o grupo a vê |
| `desmarcar {peca, condicao}` | tira |

- `ferir` e `curar` levam a diferença, e não o total: dois cliques seguidos somam, sem um apagar o outro.
- Os eventos são `vida {peca, gesto, valor, vida}`, com a Vida que ficou, e `condicao {peca, condicao, a_vista}`, com `a_vista` `null` ao tirar. São só do Mestre. A linha do registro diz "Korg: 6 de dano, restam 28 de 34".
- Tudo na hora, sem Ticks e em qualquer fase.
- **Nada acontece sozinho:** chegar a 0 não derruba a peça, não tira a ação e não põe marca. O quadro avisa, e o Mestre usa o Cair, que já existe.
- A lista da tela deixa de fora o que o tabuleiro já sabe ou mede: Caído, Flanqueado, as coberturas, Escondido e Terreno difícil.

**Desfazer e refazer.** O botão da mesa leva um gesto por vez, como os outros. O "Desfazer" de uma peça só leva a última mudança dela, e o dano é uma mudança dela: o `estado` do `peca_devolvida` ganha a Vida e as condições. Isto é diferente da Vida da porta, que o desfazer da peça não devolve, porque a porta não é a peça.

### 4. O que cada lado recebe

| | Mestre | Dono da peça | Resto do grupo e a TV |
|---|---|---|---|
| Vida em números | todas | a das peças dele | nunca |
| Estado geral | todas | as que ele vê | as que o grupo vê |
| Condições | todas | as à vista | as à vista |

**O estado geral vai na vista do grupo.** Cada peça vista ganha `estado`, só quando é `machucado`, `grave`, `critico` ou `incapacitado`, e `condicoes`, só quando há alguma à vista.
- **Saudável não se escreve.** A peça inteira, a que perdeu 39% e a que não tem Vida anotada saem com os mesmos bytes.
- Incapacitado é a última palavra: não diz quanto falta para morrer, nem se morreu.
- Vale para as peças do Mestre e para as dos jogadores. A marca "visto por último aqui" não leva nada disto.

**Os números do dono vão por outro caminho**, porque a vista é uma só para o grupo inteiro, e o que está nela chega ao navegador de todos.
- Depois de cada gesto do Mestre, a função pede ao motor a Vida das peças de jogador e a grava, na mesma transação, em `grid_vida_jogador (combate_id, n, vidas)`. A tabela não tem leitura direta.
- O jogador lê a dele por `grid_minha_vida(combate)`: o banco acha o N pela conta de quem pede.
- Quando a lista de um N muda, o banco avisa no tópico privado dele, `combate:<id>:j:<n>`, que já estava reservado. O aviso é vazio, sempre igual; o número só sai pela leitura. A política do canal passa a aceitar esse tópico só para a conta daquele N.
- Sem o canal, a página lê ao abrir e ao reconectar.

### 5. Como se prova que o número não vaza

Os caminhos por onde ele poderia sair, e a prova de cada um:

| Caminho | Por que não sai | Prova |
|---|---|---|
| O conteúdo da vista e do lote | só a palavra entra na conta | dois mundos por sorteio: Vidas diferentes na mesma faixa dão vista, lote e `hash_visao` iguais, byte a byte |
| O tamanho | o mesmo: bytes iguais, tamanho igual | a mesma, e os pares na beira de cada faixa (61 e 60%, 31 e 30%, 11 e 10%, 1 e 0) |
| A hora | o gesto que não muda a palavra nem marca à vista não gera lote, não anda o `aseq` e não manda mensagem | na função: ferir sem trocar de faixa, ferir quem está fora da vista e pôr marca oculta deixam a vista, o `aseq` e o canal parados |
| Os avisos aos donos | cada um só escuta o tópico dele; só muda com a Vida das peças dele | matriz de acesso no banco: outro jogador, a TV, quem é de fora e quem saiu não leem nem escutam |
| As respostas ao jogador | nenhuma recusa lê a Vida | dois mundos: com Vidas e marcas ocultas quaisquer, cada pedido dele tem a mesma resposta |
| O erro e o log | levam só o código | o teste que procura a Vida nas respostas e no log |
| O desfazer e o refazer | a vista é refeita do estado | os mesmos dois mundos, com desfazer e refazer no meio |

**Limites aceitos.** Quem soma o dano que causou e vê a palavra mudar estima a Vida do inimigo, como na mesa de verdade. O inimigo que muda de faixa fora da vista aparece com a palavra nova quando volta a ser visto.

### 6. O resultado volta para a ficha

- Ao encerrar o combate, a tela lista os personagens com Vida mudada: "Korg: a ficha tem 0 de dano marcado; passar 12?". As caixas vêm **desmarcadas**, e nada passa sem o Mestre marcar.
- Guarda-se o **dano marcado**, e não a Vida que resta, como o livro manda anotar: se a máxima mudar depois, a conta continua certa.
- Fica numa tabela à parte, `personagem_dano (personagem_id, dano)`, no molde da `personagem_desgaste`: a ficha aprovada não muda. Diferença: só o dono e o Mestre da mesa a leem, porque os colegas só recebem o estado geral.
- Passar de novo troca o valor, não soma. As condições não passam.
- Encerrar não depende disto: se passar falhar, o combate encerra e a tela diz o que não foi.

### 7. A chave e a volta

- **`MESA_VIDA`**, na `mesa-intencao`, desligada por padrão; só `1` liga. Desligada, os cinco gestos são recusados pelo pedido, antes do motor (`vida_desligada`), e a peça posta não leva `vida`. O combate que já tem Vida segue, para a partida não travar.
- **A ordem:** o motor no main; as páginas que leem os campos novos no ar por 10 minutos; a migração e a função; a chave; e só então a tela que grava. As páginas funcionam com a função antiga: sem os campos, não mostram nada.
- **O instantâneo:** a versão 7 só se escreve quando alguma peça tem Vida ou condição. Sem isso, os bytes são os de hoje.
- **A volta à função anterior:** ela não lê a `colocada` com `vida`, os eventos novos nem o instantâneo 7. Uma consulta (`combates_com_vida.sql`) conta esses combates no histórico, no base e no instantâneo. Com algum aberto, desliga-se a chave e fica-se na função nova; só se volta sem nenhum. As migrações trazem volta e confere, e a de `personagem_dano` avisa que apaga o que foi marcado.

## A divisão

Os tamanhos são estimativa, em linhas mudadas com os testes. O do WebAssembly quem diz é o CI.

| PR | O que leva | Tamanho |
|---|---|---|
| 1. Motor: Vida e condições | o estado, os cinco gestos, o desfazer, o instantâneo 7, as fixtures | médio, ~1.200 |
| 2. Motor: a vista | a palavra e as marcas, os dois mundos, a leitura no pacote do jogador | médio, ~700 |
| 3. Fichas: a Vida nos números | ficha, criatura e enxame, conferidos com o bestiário | pequeno, ~250 |
| 4. Páginas que leem | o registro e o quadro do Mestre só de leitura; a palavra e as marcas na página do jogador | médio, ~600 |
| 5. Banco e função | `grid_vida_jogador`, o tópico do dono, a chave, as provas da hora e do acesso | médio, ~900 |
| 6. Os gestos do Mestre e os números do dono | Dano, Cura, ajustar, marcas; a Vida na página do dono | médio, ~700 |
| 7. O resultado na ficha | `personagem_dano`, a lista ao encerrar, a peça que entra ferida | médio, ~600 |

O 1 e o 3 não dependem um do outro. Do 1 ao 6, a mesa já serve para jogar; o 7 pode vir depois.

## Fora daqui

O golpe que tira Vida sozinho, a Absorção, a penalidade do ferimento nas contas da mesa, o Sangramento a cada 6 Ticks, a duração das condições, o Tratar e a Recuperação. Cada automação entra depois, uma de cada vez.

## Perguntas ao autor

1. **Os colegas veem a Vida do Korg em números?** Pela decisão de 30/12, não: só o estado. Mas o painel "o que os jogadores veem" do Escudo já tem a opção da Vida entre colegas, e ela vem ligada. **Recomendo** valer a decisão: no combate, só o estado.
2. **O grupo vê as condições dos inimigos?** O Mestre marca um ogro como Envenenado. **Recomendo** que a marca na peça do Mestre nasça oculta e ele a mostre com um clique, e que a marca na peça de jogador nasça à vista do grupo.
3. **O inimigo que chega a 0 ou menos aparece como?** **Recomendo** "Incapacitado", sem dizer se morreu nem quanto falta. "Morto" é uma marca que o Mestre põe e mostra se quiser.
4. **Quem mexe no dano que ficou na ficha, depois do combate?** O Korg terminou com 12 de dano e descansou três dias. **Recomendo** o dono e o Mestre, como já é com o Desgaste, e que ele entre no próximo combate com o que ainda estiver marcado.
5. **O dano agravado se anota à parte?** Ele não fecha com descanso nem com a Habilidade Cura. **Recomendo** que não, por ora: soma no mesmo número, e o Mestre lembra.
