# 0020 · Cair e levantar-se

Data: 29/12/2026. Estado: proposto, com a chave `MESA_CAIDO` desligada.

## Contexto

O motor já sabe que uma peça caída não barra o caminho e é mais baixa, mas ela só fica assim se entra caída no tabuleiro. Nenhum gesto derruba nem levanta alguém no meio do combate. O objeto que cai em alguém precisa disso; o Derrubar, a queda e o escorregão também.

## Decisão

1. **Cair** (`cair {peca}`). Só do Mestre, na hora e sem Ticks, em qualquer peça de pé. A peça fica onde está. O que ela fazia não muda: quem está Caído age normalmente (Combate, *Derrubar*). O evento é `caida {peca}`. O enxame não cai.

2. **Levantar-se** (`levantar {peca, agora}`). Do dono da peça ou do Mestre.
   - **Como ação:** Velocidade 3, em 1/1/1. A peça fica de pé no fechamento do Tick da Ação, com as peças já paradas. Sem a penalidade de ataque na Defesa; o que vale contra o Caído continua até ela estar de pé. A divisão em 1/1/1 é leitura, e fica num ponto só do código.
   - **Fora de hora:** quem está na Recuperação paga 3 Ticks, pelas travas de toda ação fora de hora, e fica de pé na hora (Combate, *O tempo de cada ataque*).
   - **Na hora, sem Ticks** (`agora`): só do Mestre.
   - Quem já está de pé é recusado.

3. **O lugar.** Se há alguém de pé onde a peça se levantaria, ela vai para o lugar livre mais perto, pelo mesmo preço (Combate, *Derrubar*).
   - Livre é sem muro, porta fechada, objeto nem peça de pé na base dela, e sem nenhum deles no caminho reto até lá.
   - Procura-se em anéis de 5 cm, da menor distância à maior, até 3 m. No empate, o menor x e depois o menor y. Não depende do número da peça.
   - A peça de jogador escolhe pelo que o grupo vê. Se no escolhido há algo que o grupo não vê, ela vai para o seguinte da mesma ordem. O jogador só recebe o lugar final; **limite aceito**, como na peça que esbarra numa escondida.
   - Dois que se levantam no mesmo Tick: escolhe primeiro o de menor x, depois o de menor y. Quem o grupo não vê escolhe por último e não muda o lugar de quem ele vê.
   - Sem lugar livre, a peça continua Caída e gastou a ação. A disputa com quem está em cima é rolada na mesa, e o Mestre põe o resultado com os gestos dele.

4. **Os eventos.** `caida {peca}` e `de_pe {peca, lugar}` nos gestos sem relógio. No fechamento do Tick, o `tick` ganha a chave `levantaram`, só quando há alguém: a peça e o lugar, ou nada se ficou no chão.

5. **O instantâneo.**
   - O "Caída" **que fica** já cabe no formato de hoje: é o byte do "de pé" de cada peça. A peça caída não muda a versão, e a função anterior a lê.
   - A versão 6 só é escrita enquanto alguém está se levantando: a ação em curso tem um tipo novo. Quando ela acaba, o instantâneo volta à versão de antes, com os mesmos bytes.

6. **A chave `MESA_CAIDO`**, na função `mesa-intencao`, desligada por padrão; só `1` liga. Desligada, `cair` e `levantar` são recusados. O combate que já tem um evento deles segue, para a partida não travar no meio. Tombar um objeto pedirá esta chave e a `MESA_OBJETOS`.
   - No CI, só as combinações que vão existir em produção: as duas desligadas, só a `MESA_OBJETOS` e as duas ligadas.
   - Ordem para ligar: a página que lê os eventos novos no ar, a função, e só então a chave e as linhas do menu.

7. **O que o jogador recebe:** a peça caída ou de pé pela vista, como hoje, e o lugar novo. A peça que ele não vê cair ou se levantar não muda nada no que ele recebe.

## Voltar à função anterior

Ela não lê os eventos `caida`, `de_pe` e o `tick` com `levantaram`, nem o instantâneo 6. Uma consulta conta os combates com qualquer um deles, no histórico, no base e no instantâneo. O combate só com peça que entrou caída não conta: a função anterior o lê.

## Provas

- Dois mundos, com igualdade exata: a peça escondida que cai ou se levanta; algo escondido longe do lugar escolhido; algo escondido nele, que só muda o lugar final.
- Sorteio: quem se levanta nunca fica por cima de peça de pé, de muro nem de objeto; renumerar as peças dá os mesmos lugares.
- Desfazer e refazer, o da mesa e o de uma peça só; "Completar já".
- O instantâneo: 6 só durante a ação; antes e depois, os bytes de hoje.
- Medida: a peça grande cercada, sem lugar nenhum, e várias se levantando juntas, dentro dos 600 ms do Tick.
