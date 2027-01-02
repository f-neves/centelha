# 0024 · A peça na parede e no teto

Data: 01/01/2027. Estado: aceito. Nada disto entra no código antes da 25ª publicação.

## Contexto

27 criaturas do bestiário têm velocidade própria de escalada (`deslocamento.escalada`). O autor decidiu (01/01/2027):
- a peça fica na altura certa da parede, com os pés nela, e no teto fica de cabeça para baixo;
- quem pode e a que velocidade vem da ficha da criatura;
- quem anda em parede anda no teto, salvo uma marca na criatura;
- quem está na parede ou no teto tem terreno alto contra quem está no chão, pela regra de altura que já existe.

Hoje a altura da peça não é estado. O motor a tira do chão sob o centro dela, em toda conta de visão, alcance e terreno alto. As contas em si já aceitam um pé em qualquer altura.

**O que o livro diz:** a escalada com teste (Corpo e Movimento, *Escalar*), a queda (*Quedas*) e quem perde o voo (*Perder o voo*). Sobre a criatura que anda em parede, só a velocidade na ficha. O que falta o autor respondeu, no fim.

## Decisão

### 1. O estado

1. **O `pos` continua sendo um ponto do chão.** Na parede, é o lugar em que a base encosta nela, como se a peça estivesse no chão. No teto, é o ponto embaixo do centro. Quem cai, cai no `pos`.
2. **O apoio** é novo, e só existe em quem está fora do chão:
   - **parede:** o número do muro no mapa do Mestre, o lado, `s` (cm ao longo do muro, da primeira ponta), `z` (a altura do centro da base, em cm absolutos) e para onde a peça olha no plano da parede;
   - **teto:** a altura dele no ponto. A direção é a de hoje, vista de cima;
   - **ar:** reservado para o voo. A leitura o recusa até lá.
3. **Na parede, quem manda é `s`, `z` e o lado.** O `pos` sai deles por uma conta só, e a leitura recusa o que não bate. Guardar só o `pos` perderia até 1 cm por Tick, e a peça descolaria do muro.
4. **Quem escala** guarda também o passo de escalada e se pode ir ao teto. Isso vem da ficha quando a peça é posta.
5. **O instantâneo, versão 8.** Uma lista no fim, `escaladores`: a peça, o passo, o teto e o apoio. Só se grava a 8 quando a lista não está vazia. A 8 traz todas as partes anteriores, também as vazias, e a leitura a recusa sem ninguém na lista. No hash, a lista entra com a marca 8, só quando há alguém.
   - A peça sem escalada não muda um byte, nem no instantâneo nem no hash.
   - O combate aberto antes segue como está: as peças dele não têm o passo de escalada e não sobem. Para dar a escalada a uma delas, o Mestre a tira e a põe de novo.
   - **Ponto sem volta:** a função anterior não lê o combate que já teve um escalador. A chave `MESA_PAREDE`, desligada por padrão, é o que decide quando ele começa. Uma consulta conta esses combates.
6. **Os eventos.** A `colocada` ganha o campo opcional `escalada`, com o passo e o teto. O evento que move alguém entre apoios ou fora do chão diz o apoio final. Sem nada disso, os bytes são os de hoje. O `tick` cheio tem só 341 B de folga no teto de 256 KiB: quem termina fora do chão ou passa por outro apoio entra numa lista com limite próprio, medido na fatia 3.

**Recusado:**
- *um `z` em toda peça:* mudaria os bytes de todos os combates, e o chão já diz a altura;
- *só a altura, sem o muro:* na quina, não se sabe em qual parede a peça está;
- *buscar o passo na ficha a cada ordem:* o motor deixaria de refazer o combate só com os eventos.

### 2. O mapa

1. **Versão 7:** a região de piso aceita `"teto": z`, em cm absolutos, acima do piso dela em todo ponto. Onde duas se sobrepõem, vale a última, como na altura do chão. O mapa sem teto não muda de versão.
2. **O teto é só apoio.** Não tapa a visão. A passagem entre tetos de alturas diferentes vale até o degrau que a peça sobe andando; acima disso, barra.
3. **Até onde a parede vai:**
   - o muro com `topo`, até o topo;
   - o muro sem `topo`, até o teto; sem teto, até 2 m do chão, a altura em que a tela o desenha. Nos 41 mapas do repositório, com os de teste, 421 muros não têm topo e 981 têm;
   - havendo teto, nunca além dele.
4. **No topo, a peça para ou passa para o outro lado.** Ela não fica em cima do muro. Para passar, paga a espessura, no passo da parede, e precisa caber do outro lado.
5. **Porta e janela não servem de apoio,** nem fechadas: a folha se mexe. A peça dá a volta pelo teto ou pelo chão. Objeto também não serve: pode ser arrastado ou quebrado.
6. **A porta secreta não revelada serve de apoio,** como o muro que ela parece. Recusar contaria o segredo. Se ela se abre, quem está nela perde o apoio e cai.
7. O muro com `base` acima do chão só se alcança dali se a base está até o degrau da peça. O compilado do mapa (ADR 0016) leva o teto.

**Recusado:** *ficar em cima do muro.* A peça precisaria de chão num lugar que hoje é muro, e o caminho, a visão e a queda mudariam para todas.

### 3. A ordem e o caminho

1. **A ordem é uma lista de trechos.** Cada um tem o apoio e os pontos: `[x, y]` no chão e no teto, `[s, z]` na parede. O caminho só de chão continua sendo a ordem de hoje, com os mesmos bytes.
2. **A tela procura o caminho, e o motor confere,** como hoje. O clique dá um ponto do chão, de uma face do muro ou do teto.
   - A busca (`board::seek`) dá o caminho de menos Ticks. Quem chega pelo chão no mesmo Tick vai pelo chão, e troca de apoio que não ganha um Tick não se faz.
   - O clique no chão com a reta livre dá a ordem de sempre, mesmo que por cima se chegasse antes.
   - O jogador busca no mapa dele, em que a secreta é um muro.
3. **Trocar de apoio não custa nada.** Paga-se o chão até a base encostar na parede, a parede do chão ao teto, e o teto. Vale igual entre duas paredes, na quina para dentro ou para fora. Perto da quina com o chão, a peça está virando: o corpo nunca passa do chão nem do teto.
   - Cada troca poupa no máximo um raio da base.
   - Cobrar esse raio prenderia os maiores: o shoggoth, com 2,25 m de raio e 2 m por Tick na parede, nunca completaria a virada, porque a peça não pode parar no meio dela.
4. **Duas velocidades no mesmo Tick.** O Tick se gasta em fração, com inteiros: se a peça faz `c` no chão e `p` na parede, ele vale `c · p`, cada cm de chão gasta `p`, e cada cm de parede ou teto gasta `c`. O terreno difícil e a subida multiplicam só o trecho de chão.
   - **Exemplo:** a aranha gigante faz 3 m no chão e 2 m na parede. Com a parede a 1,5 m, gasta meio Tick até ela e sobe 1 m. No Tick seguinte sobe mais 2 m e chega ao teto de 3 m.
5. **O passo na parede** é a `batalha` da escalada. Quem não tem `arranque` nem `corrida` ali usa a `batalha` também correndo. Se a fase da ação corta o passo no chão, corta o da parede na mesma proporção.
6. **Na primeira versão,** fora do chão só se anda por caminho. `Seguir` e `Ir ao encontro` pedem as duas peças no chão. Usar porta também.
7. O que barra na parede e no teto: outro muro, porta ou janela, a borda do teto e outra peça. No teto, só barra o muro que chega até o corpo da peça.

**Recusado:** *arredondar o que sobra de cada trecho para o metro.* Com passos de 1 a 5 m, a criatura perderia quase um Tick em cada troca.

### 4. O corpo

| Apoio | De cima, ocupa | Na altura, ocupa |
|---|---|---|
| chão | o círculo da base | do pé ao pé mais a altura do corpo |
| parede | uma faixa da largura da base, saindo do muro pelo comprimento da altura do corpo | do centro menos o raio ao centro mais o raio, sem passar do chão nem do teto |
| teto | o círculo da base | do teto menos a altura do corpo ao teto |

1. **Duas peças se barram** quando se cruzam de cima **e** na altura. Se as duas estão no chão, a conta é a de hoje, sem olhar a altura.
2. **Passar por baixo** sai daí. Num teto de 3 m, a aranha gigante ocupa de 2,67 a 3 m, e uma pessoa de 1,70 m passa. O bebilith desce até 1,10 m, e barra.
3. O enxame segue sem barrar nem ser barrado, e passa com o raio do indivíduo.
4. Objeto barra quem está no teto ou na parede só se chega à altura do corpo.

### 5. O combate

1. **Alcance:** a conta de hoje, de borda a borda nas três dimensões. Na parede, o corpo de cima é a faixa, e não o círculo. **Exemplo:** para quem está bem embaixo da aranha do item 4, faltam 97 cm, e um alcance de 1 m chega. Num teto de 4 m faltam 197 cm, e não chega.
2. **Visão e cobertura:** as contas de hoje, com a faixa de altura do corpo. Os olhos ficam na ponta oposta aos pés: embaixo, no teto; do lado de fora, na parede. O muro em que a peça se apoia não a cobre, e a parte da silhueta que cairia dentro dele não conta.
3. **Terreno alto:** a regra de hoje, com o pé no apoio: a altura do teto, ou o `z` na parede. Contra uma pessoa de 1,70 m, vale a partir de 1 m. Quem está num apoio não conta como voando Rente, que tiraria a vantagem entre 50 cm e 2 m.
4. **Flanco e costas:** no teto, a direção vista de cima, como hoje. Na parede, a mesma conta no plano dela. Quem ataca de frente para a parede, sem desvio para um lado nem para o outro, conta como pela frente: na dúvida, ganha quem defende.
5. **Áreas:** a área no chão só pega o corpo que ela alcança na altura, como já faz com o desnível. O volume pega quem está dentro. A régua do Mestre é toda no plano, e passa a dizer quem está fora do chão (resposta 6).

### 6. A queda

1. **Cai quem fica Caído ou perde o apoio:** derrubado, desmaiado (Vida a zero, ADR 0021), ou com o apoio desfeito. Ninguém fica Caído na parede nem no teto.
2. **Onde:** no `pos`. Se há alguém de pé ali, no lugar livre mais perto, pela busca do ADR 0020, com as mesmas regras para o que o grupo não vê. Sem lugar livre, ela fica Caída; e nunca dentro de muro ou de objeto, se há para onde ir. Quem cai não atravessa porta, janela nem muro mais alto que o lugar de onde caiu.
3. **De que altura:** da parte mais baixa do corpo ao chão (resposta 1).
4. **O resto é a queda de hoje:** a tela diz a altura, a Dificuldade e o dano, e a mesa rola. O motor cuida da Recuperação e de quem fica Caído. Quem não pode agir despenca, sem teste.
5. As condições continuam sendo marcas (ADR 0021): o motor não derruba por elas. O gesto `cair` do Mestre vale para a peça na parede e no teto.

### 7. O segredo (ADR 0018)

1. **Nada muda em quem é visto.** A criatura no teto de uma sala que o grupo não enxerga não chega ao jogador: nem ela, nem o apoio, nem a ordem.
2. **A que ele vê** traz o apoio na vista: parede ou teto, a altura, para onde olha e, na parede, as pontas do muro **no mapa dos jogadores**. O número do muro do Mestre denunciaria a porta secreta.
3. **O passo de escalada e a permissão de teto não vão** na peça do Mestre, nem antes de ela subir: junto com o raio, diriam qual criatura é.
4. **A marca "visto por último"** guarda o apoio que o grupo viu.
5. **Quem esbarra numa escondida no teto** para e gera o `esbarrou` de hoje, só para o Mestre.
6. **A queda de quem o grupo não via** chega só se ele vê o lugar em que ela para. A altura de onde caiu não vai.
7. O teto do mapa é público como o piso: onde o chão chega pela vista, o teto de cada célula chega com ela, e antes disso a tela não sabe nem que há um. O muro sem topo entre duas regiões se sobe até o teto do lado em que a peça está; o do outro lado não conta.

**Prova:** dois mundos, com igualdade exata: a escondida no teto contra nenhuma; no teto contra no chão; e a secreta contra o muro comum, com alguém subindo nela.

### 8. Os dados

1. A tabela de criaturas da função passa a levar `deslocamento.escalada`. Sem `arranque` e `corrida`, vale a `batalha`.
2. A marca que tira o teto: `"teto": false` dentro de `escalada`. Sem ela, pode. Nenhuma das 27 a tem hoje.
3. O Mestre vê e muda os dois ao pôr a peça, como já faz com os passos.

### 9. O que o voo e a escalada com teste aproveitam

- **Voo:** o apoio `ar` com a altura, o corpo por faixa de altura, a queda, a vista e o Tick em frações, que também serve para subir pela metade do passo. Falta decidir o resto.
- **Escalada com teste:** a parede, o topo, o corpo e a queda são os mesmos. Muda quem dá os metros: a jogada, e não o passo.

### 10. As fatias

Tudo depois da 25ª publicação. Cada uma entra sem mudar o combate aberto.

| | O que entra | Publicação |
|---|---|---|
| 1 | Mapa versão 7 e o compilado com o teto | com a 4 |
| 2 | O apoio no estado, no instantâneo 8, no hash e nos eventos, sem gesto que o use | com a 4 |
| 3 | O caminho por trechos, o Tick em frações e quem barra quem | com a 4 |
| 4 | Alcance, com o golpear porta ou objeto de quem está na parede, visão, cobertura, terreno alto, queda, a vista do jogador, a tabela e a chave `MESA_PAREDE` desligada | **função** |
| 5 | A tela: a peça deitada e de cabeça para baixo, o clique na parede e no teto, a régua e a etiqueta da altura | **site** |
| 6 | Os tetos nos mapas prontos e no editor de mapas | **mapas**, depois da 7 |
| 7 | Ligar a chave, com a prova real | **chave**, antes da 6 |

**Fica para uma tarefa própria:** um limite para o Tick do chão. Com 1.024 peças em ziguezague por 250 pontos, num mapa de 1.056 muros, ele leva de 5 a 12 s, sem ninguém na parede.

**A ordem no ar** é site, função, chave e mapas. Os números da tabela são os da construção.

- O site vai primeiro porque a função manda o campo `tetos` na vista, e a página de antes recusa a vista que o traz.
- Os mapas vão por último porque, com a chave desligada, a função recusa o combate novo em mapa com teto: o Mestre não abriria combate neles.

**A volta.** A função anterior só volta enquanto `supabase/tests/combates_com_parede.sql` não achar combate nenhum. A chave pode ser desligada sempre, e o combate que já tem quem escale segue; mas, depois da fatia 6, desligá-la volta a recusar o combate novo nos mapas com teto. Por isso os mapas e o editor saem antes dela.

## Provas

- Todos os combates das referências, sem escalador: os mesmos bytes e os mesmos hashes.
- Sorteio: cortar o caminho em mais Ticks nunca leva mais longe; ninguém termina dentro de muro, do chão ou do teto; o `pos` sempre bate com a parede; quem cai nunca fica por cima de peça de pé.
- Os dois mundos do item 7.
- Desfazer e refazer, o da mesa e o de uma peça só, em cada troca de apoio.
- O Tick cheio dentro dos 256 KiB e dos 600 ms.

## Respostas do autor (01/01/2027)

1. **A altura da queda** conta da parte mais baixa do corpo. Num teto de 3 m, a aranha gigante tem 2,67 m livres: conta 2 m, sem dano.
2. **Atordoado, Paralisado, Imobilizado e Inconsciente** soltam, como fazem com quem voa, e despencam.
3. **Preso (rede, teia) e Agarrado** não soltam. Preso fica onde está. Agarrado fica, e cai junto se quem o segura o arrasta para fora do apoio.
4. **Empurrado** na parede ou no teto cai, com o teste do Aterrissar. Antes dele pode tentar Agarrar a borda, Dificuldade 15, para continuar preso.
5. **Quem cai em cima de alguém** não machuca quem está embaixo, e vai para o lugar livre ao lado.
6. **A explosão e o leque da régua** pegam quem está no teto, se está dentro do raio, contado também na altura. A linha, só na altura de quem a lança.
7. **A corrida** não continua contando quando a peça sobe na parede e volta ao chão: os Ticks de Arranque recomeçam.

**Decidido sem pergunta,** por seguir o que a tela já faz: o muro sem topo num mapa sem teto se sobe até 2 m, a altura desenhada. Para subir mais, o mapa diz o topo.

Os itens 2 e 4 são avisos da tela ao Mestre: as condições continuam sendo marcas, e quem derruba é o gesto `cair`.

## Na lista do motor, fora deste assunto

Também depois da 24ª: quem é segurado por outra peça e anda menos de um décimo do passo daquele Tick conta como barrado, com o aviso que já existe. Hoje a peça que raspa numa parada anda de 1 a 4 cm por Tick, e a ordem não acaba.
