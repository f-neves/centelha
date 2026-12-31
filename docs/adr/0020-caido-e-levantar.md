# 0020 · Cair e levantar-se

Data: 29/12/2026. Estado: proposto, com a chave `MESA_CAIDO` desligada.

## Contexto

O motor já sabe que uma peça caída não barra o caminho e é mais baixa, mas ela só fica assim se entra caída no tabuleiro. Nenhum gesto derruba nem levanta alguém no meio do combate. O objeto que cai em alguém precisa disso; o Derrubar, a queda e o escorregão também.

## Decisão

1. **Cair** (`cair {peca}`). Só do Mestre, na hora e sem Ticks, em qualquer peça de pé. A peça fica onde está. O que ela fazia não muda: quem está Caído age normalmente (Combate, *Derrubar*). O evento é `caida {peca}`. O enxame não cai.

2. **Levantar-se** (`levantar {peca, como}`). Do dono da peça ou do Mestre.
   - **`acao`:** Velocidade 3, em 1/1/1. A peça fica de pé no fechamento do Tick da Ação, com as peças já paradas. Sem a penalidade de ataque na Defesa; o que vale contra o Caído continua até ela estar de pé. A divisão em 1/1/1 é leitura, e fica num ponto só do código (`STAND_TIMING`). **Escolha, que não está no livro:** ela não anda no Preparo nem no Tick da Ação, e a ordem de movimento dela espera; também num ponto só (`Clock::move_cap`). Fora da luta, na hora.
   - **`fora_de_hora`:** quem está na Recuperação paga 3 Ticks, pelas travas de toda ação fora de hora, e fica de pé na hora (Combate, *O tempo de cada ataque*). Como todo fora de hora, quem o declara é o Mestre.
   - **`agora`**, sem Ticks: só do Mestre.
   - Quem já está de pé é recusado. O `declarar` não aceita esta ação: só o gesto próprio, que confere o lugar e a chave.
   - "Completar já" a põe de pé, e completa só isso: a ordem de movimento fica para depois.

3. **O lugar.** Se há alguém de pé onde a peça se levantaria, ela vai para o lugar livre mais perto, pelo mesmo preço (Combate, *Derrubar*: "um lugar livre ao lado").
   - Livre é sem muro, porta fechada, objeto nem peça de pé na base dela, e sem nenhum deles no caminho reto até lá. Quem já está por cima dela não barra o caminho: só o lugar.
   - Procura-se de 5 em 5 cm, da menor distância à maior, até o bastante para sair de baixo de quem está por cima (o raio do maior dos que o grupo vê mais o dela; se ele não vê nenhum deles, o do maior de todos) e mais 1 m. Acima de 3 m de procura, só com quem é muito grande, o passo cresce de 5 em 5 cm, para a conta caber no Tick. No empate, o menor x e depois o menor y. Não depende do número da peça.
   - O que o grupo não vê só conta quando ocupa o próprio lugar: aí a peça vai para o seguinte da mesma ordem. No caminho até lá, não conta. O jogador só recebe o lugar final; **limite aceito**, como na peça que esbarra numa escondida. De quem o grupo não vê, tudo conta.
   - Segundo efeito aceito: se o escondido ocupa o único lugar, a peça fica no chão, e só o Mestre sabe por quê.
   - O estado de uma passagem que o grupo não conhece também não conta. Para quem ele vê, a secreta não revelada é parede, mesmo aberta, e a porta aberta fora da vista dele barra como a fechada.
   - **Canto conhecido:** a peça caída sobre uma porta aberta que está fora da vista do grupo, com alguém por cima, não acha lugar nenhum, nem com o `agora`: para ela, a porta barra como a fechada. O Mestre a move antes.
   - Dois que se levantam no mesmo Tick: escolhe primeiro o de menor x, depois o de menor y. Quem o grupo não vê escolhe por último e não muda o lugar de quem ele vê.
   - Sem lugar livre: na ação, a peça continua Caída, e os Ticks se gastaram. Nos gestos que valem na hora, é a recusa `lugar_ocupado`, e nada se gasta. Se o que falta é por algo que o grupo não vê, o jogador não ouve a recusa: paga, a peça continua no chão, e o Mestre recebe o `esbarrou`.
   - Quem quer ficar e disputar o lugar com quem está em cima diz na mesa e rola: o Mestre põe a peça de pé com o `agora`, ou a deixa Caída.

4. **Os eventos.** `caida {peca}` e `de_pe {peca, lugar}`, com `lugar` `null` se ela não mudou, nos gestos que valem na hora. No fechamento do Tick e na `completada`, só quando há alguém: `levantaram`, os que ficaram de pé, e `sem_lugar`, os que não acharam onde. O lugar novo vai nas `posicoes` (ou no `destino`), com o caminho. Tudo isso é só do Mestre. Quem cai de um salto no mesmo Tick segue no chão.

5. **O instantâneo.**
   - O "Caída" **que fica** já cabe no formato de hoje: é o byte do "de pé" de cada peça. A peça caída não muda a versão, e a função anterior a lê.
   - A versão 6 só é escrita enquanto a ação de se levantar está em curso, que é um tipo novo. Quando ela acaba, o instantâneo volta à versão de antes, com os mesmos bytes. A 6 traz todas as partes, também as vazias, e a leitura a recusa sem ninguém se levantando.

6. **A chave `MESA_CAIDO`**, na função `mesa-intencao`, desligada por padrão; só `1` liga. Desligada, `cair` e `levantar` são recusados pelo pedido, antes do motor: a resposta não depende do que está em volta da peça. `cair` se recusa sempre. `levantar` vale para a peça caída do combate que já tem um evento deles, para a partida não travar no meio; só com a peça caída se lê o histórico, que num combate de 100.000 eventos leva 1,4 s. Na jogada, quem diz se ela está caída é a vista do próprio jogador, e só para a peça dele: a demora não conta nada do que o grupo não vê. Tombar um objeto pedirá esta chave e a `MESA_OBJETOS`.
   - No CI, só as combinações que vão existir em produção: as duas desligadas, só a `MESA_OBJETOS` e as duas ligadas.
   - Ordem para ligar: a página que lê os eventos novos no ar, a função, e só então a chave e as linhas do menu.

7. **O que o jogador recebe:** a peça caída ou de pé pela vista, como hoje, e o lugar novo. A peça que ele não vê cair ou se levantar não muda nada no que ele recebe.

## Voltar à função anterior

Ela não lê os eventos `caida`, `de_pe`, a declaração de se levantar e o `tick` com `levantaram` ou `sem_lugar`, nem o instantâneo 6. A consulta `supabase/tests/combates_com_caidos.sql` conta os combates com qualquer um deles, no histórico, no base e no instantâneo. O combate só com peça que entrou caída não conta: a função anterior o lê.

## Provas

- Dois mundos, com igualdade exata: a peça escondida que cai ou se levanta; algo escondido longe do lugar escolhido; algo escondido nele, que só muda o lugar final.
- Sorteio: quem se levanta nunca fica por cima de peça de pé, de muro nem de objeto; renumerar as peças dá os mesmos lugares.
- Desfazer e refazer, o da mesa e o de uma peça só; "Completar já".
- O instantâneo: 6 só durante a ação; antes e depois, os bytes de hoje.
- Medida: a peça grande cercada, sem lugar nenhum, e várias se levantando juntas, dentro dos 600 ms do Tick.
