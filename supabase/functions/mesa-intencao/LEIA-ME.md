# mesa-intencao

A função do servidor da mesa do Grid (Edge Function do Supabase, Deno): recebe a intenção do Mestre ou de um jogador, roda o motor em WebAssembly (`centelha-mesa-wasm`, ADR 0017), projeta o que os jogadores veem (ADR 0018) e grava tudo pelo banco (`supabase/migracoes/`). O jogador entra por ações próprias, `jogada`, `pedir` e `confirmar`, que só existem com `MESA_JOGADOR=1` no projeto (abaixo, "A jogada" e "Outra coisa…"); a vista ele lê pelas funções do banco.

## A chamada

`POST <projeto>/functions/v1/mesa-intencao`, com `Authorization: Bearer <JWT do usuário>` (e a chave publicável em `apikey`). A chamada vai na URL, e o corpo é o texto da intenção **byte a byte** (a leitura estrita do motor recusa o que o `JSON.parse` do JavaScript aceitaria, como o `-0`, o BOM e os escapes desnecessários):

| chamada | URL | corpo | resposta |
|---|---|---|---|
| abrir o combate | `?acao=novo_combate&mesa=<uuid>&mapa=<uuid>&sistema=pgr` (ou `simplificado`) | vazio | 201 `{"combate","seq":0,"hash"}`, ou 200 `{"recusa","frase"}` (mapa que o motor não lê), ou 413 `combates_demais` (a mesa já tem 100 abertos, ou 1000 contando os encerrados) |
| o nome e a arte de uma peça | `?acao=aparencia&combate=<uuid>&peca=<número do motor>` | `{"nome":{"modo":"oculto"\|"bestiario"\|"proprio","texto"},"arte":{"modo":"oculta"\|"bestiario"\|"outra","ref"}}` (até 8 KiB) | 200 `{"ok":true,"mudou"}`, 400 `aparencia_invalida` com a frase, 404 |
| a anotação numa peça | `?acao=anotacao&combate=<uuid>&peca=<número do motor>` | o texto, até 2.000 letras (até 8 KiB); vazio apaga | 200 `{"ok":true}`, 400 `anotacao_invalida` com a frase, 404 |
| a jogada de um jogador | `?acao=jogada&combate=<uuid>&id=<uuid>` | o JSON da intenção, nos números de peça da vista dele (até 8 KiB) | 200 `{"ok":true}` ou 200 `{"recusa","frase"}` |
| pedir outra coisa (jogador) | `?acao=pedir&combate=<uuid>&id=<uuid>` | `{"peca","ponto":[x,y],"texto"}` (até 8 KiB) | 200 `{"ok":true,"pedido"}` ou 200 `{"recusa","frase"}`; 400 `pedido_invalido` com a frase |
| confirmar o preço do pedido (jogador) | `?acao=confirmar&combate=<uuid>&id=<uuid do pedido>&proposta=<número>` | vazio | 200 `{"ok":true,"pedido"}`, 200 `{"ok":false,"pedido"}` (o pedido mudou, nada se declarou) ou 200 `{"recusa","frase"}` |
| pôr uma peça pela ficha, pela criatura ou improvisada | `?acao=por_peca&combate=<uuid>&id=<uuid>` | `{"peca","nome","pos","direcao","lado","dono","escondida","origem","alcance","escalada"}` (até 8 KiB) | 200 `{"eventos","hash","seq","peca"}` ou 200 `{"recusa","frase"}`; 400 `por_peca_invalida` com a frase |
| uma intenção do Mestre | `?acao=intencao&combate=<uuid>&id=<uuid>` | o JSON da intenção (até 256 KiB) | 200 `{"eventos":[...],"hash","seq"}` (com `avisos`, se houver), ou 200 `{"recusa","frase"}` |

- O `id` é o identificador do cliente: repetir a mesma intenção com o mesmo `id` devolve os mesmos eventos, sem passar pelo motor de novo.
- Fechar o Tick não diz qual: a tela manda à parte, na URL, o que ela mostra (`&tick=5`). Se o que ia fechar é outro, nada se grava e a resposta é a recusa `tick_ja_fechado`, com a frase "Outra tela já fechou este Tick." (ou a de que voltou, se a mesa está num Tick anterior). Vale a cada volta do conflito, que é onde dois pedidos juntos fechariam dois. Sem o campo (a página antiga), fecha o que houver; noutra intenção, ele não conta. A repetição do mesmo `id` segue devolvendo os eventos dela.
- A intenção `desfazer` (`{"v":1,"tipo":"desfazer","evento":N}`, com `"ate":M` para desfazer de uma vez o N e os `esbarrou` que vieram depois dele, até o M, com um `desfeito` por evento) é a do motor: a função desfaz do base mais novo e desce até o mais antigo enquanto o motor responde `base_antiga`. Se a lista dos eventos passa dos tetos (100 mil eventos ou 16 MiB), a recusa é `historico_longo`.
- A intenção `restaurar` (`{"v":1,"tipo":"restaurar","evento":N}`), que refaz o último desfeito, vai pelo mesmo caminho: a função a entrega à chamada `desfazer` do motor, com a mesma descida pelos bases e os mesmos tetos. A resposta traz um `restaurado` por evento que volta, do mais velho ao mais novo. As recusas são `nada_a_refazer` e `nao_e_o_ultimo_desfeito`. Antes de publicar, ver abaixo "Refazer e a volta".
- As intenções `desfazer_peca` e `refazer_peca` (`{"v":1,"tipo":"desfazer_peca","peca":N}`) mexem numa peça só, e vão pelo mesmo caminho. A resposta traz um evento, `peca_devolvida`. A função desce até o base 0 quando a peça não mudou desde os dois mais novos. Acima de 2.000.000 de bytes de histórico o motor recusa com `historia_longa`. O pedido não diz qual mudança se desfaz: dois seguidos desfazem duas.
- Pôr a peça de um jogador que não é da mesa é a recusa `dono_invalido`: quem confere é o banco, na gravação (`grid-dono.sql`).
- Mais de 1.100 eventos numa intenção só (o motor não chega lá) é a recusa `eventos_demais`, com a frase que diz ao Mestre para tirar ou mover peças: o banco não grava, e repetir dá o mesmo. Vale também ao pôr a peça e na jogada; ao jogador, a frase é outra e não fala de peças.
- O evento que passaria do tamanho que o motor lê é a recusa `evento_grande`, com uma frase para o Mestre, na intenção, no desfazer e no refazer: quem mede é o motor, antes de mudar o estado, e nada se grava. Repetir dá o mesmo. Na jogada, o jogador recebe o erro de toda falha do servidor.
- **A intenção do Mestre leva a vista guardada** (`intencao_vista`): ao fechar o Tick e ao completar, a peça do grupo persegue só pelo chão que ele já viu (ADR 0025). A que o motor não lê vai de novo pela `vistaRefeita`.
- **A projeção para os jogadores** (`projecao.ts`). Depois de cada intenção que o motor aceita, a função chama o `filtrar` do motor sobre o estado novo, com a vista que o BANCO guardou (nunca o pedido) e a chave do combate, e grava o lote e a vista junto com os eventos (`grid_anexar_com_mapa`, uma transação só). O lote e a vista vão ao banco como o motor os escreveu, byte a byte. Lote nulo (nada mudou para os jogadores): nada se grava da vista, o `aseq` não anda e nenhuma mensagem sai. A vista guardada que o motor não lê (`vista_invalida`) se refaz sem memória, e vai a vista inteira: com `""`, ou com `"chao"` quando o combate esconde o chão não visto (abaixo). Qualquer outro erro do `filtrar`, ou resposta torta, recusa a intenção inteira: 500 `projecao`, sem gravar nada (a vista guardada é sempre a do `seq` do combate). A resposta ao Mestre não muda.
- **O mapa dos jogadores.** O combate nasce com a primeira vista e com o texto do `mapa_jogadores` do motor (`grid_abrir_combate`), e o jogador os lê antes da primeira intenção. A função refaz o texto quando uma porta se revela (a `porta` com `revelou`, ou o `tick` ou a `completada` com uma das `portas` revelada), no desfazer, no refazer e no combate de antes, que ainda não o tem; quem decide se mudou é o banco, comparando. A falha do motor aqui também é 500 `projecao`, sem gravar.
- **A arte do bestiário.** Na `aparencia`, o `ref` do modo `bestiario` é a imagem antiga (`bestiario/<nome>.webp`) ou a da galeria (`bestiario-galeria/<id>_<NN>.webp`, e `<id>_<NN>_mini.webp`). O endereço traz o nome da criatura nas duas pastas: só vale com o nome no modo `bestiario`; com o nome oculto ou próprio é 400. A função não troca a antiga pela nova nem mexe no que já se gravou.
- **O chão que o grupo não viu** (`MESA_CHAO`). Com o valor `1`, o combate NOVO nasce com `chao` na vista, e o mapa dos jogadores vai sem chão, terreno, beira nem altura de muro (`mapa_jogadores_sem_chao`). A chave só decide o nascimento: daí em diante quem diz é a vista guardada antes da intenção (`chaoDaVista`), uma resposta só para a vista e para o mapa. Desligá-la não muda os que já têm o `chao`, e ligá-la não muda os outros. A vista guardada que nem se reconhece como vista recomeça escondendo o chão, e o mapa sem ele se grava junto: o combate de antes perde o chão que já mostrava, e nunca o contrário. Depois do primeiro combate com `chao`, a função não volta a uma versão que não o conhece: ela gravaria o mapa inteiro. Antes de ligar, a página do jogador que lê o `chao` tem de estar no ar.
- **Os objetos no mapa** (`MESA_OBJETOS`, ADR 0019). Só com o valor `1` um combate nasce em mapa da versão 6, ou o Mestre põe o primeiro objeto num combate que não tem nenhum; sem ele, os dois recebem `objetos_desligados`, com a frase, e nada se grava. O guarda olha o que ia ser gravado (a versão do instantâneo), e não o nome da intenção: vale para o refazer também. O combate que já tem objeto segue. Antes de ligar, as páginas que leem os objetos têm de estar no ar; antes de voltar a uma função que não os conhece, o `supabase/tests/combates_com_objetos.sql` diz quais combates ela não abriria.
- **Cair e levantar-se** (`MESA_CAIDO`, ADR 0020). Só com o valor `1` uma peça cai ou se levanta; sem ele, a intenção e a jogada recebem `caido_desligado`, com a frase, e nada se grava. Desligada, `cair` se recusa sempre, sem ler nada. `levantar` segue valendo para a peça caída do combate em que alguém já caiu ou se levantou (o `despencou` com `caida` conta), e só com a peça caída se lê o histórico inteiro: na intenção quem diz se ela está caída é o motor, e na jogada, a vista guardada, e só para a peça de quem pede. O refazer se olha pelos eventos que iam ser gravados. Ligue-a depois da `MESA_OBJETOS`, com as páginas que leem os eventos no ar; antes de voltar a uma função que não os conhece, o `supabase/tests/combates_com_caidos.sql` diz quais combates ela não abriria.
- **A Vida e as condições** (`MESA_VIDA`, ADR 0021). Só com o valor `1`, e só com a `MESA_CAIDO` ligada: sozinha, conta como desligada, com um aviso no log. Desligada, `ferir`, `curar`, `ajustar_vida`, `marcar`, `desmarcar`, `nao_desmaia`, `mostrar_vida` e o pôr com `vida` recebem `vida_desligada`, com a frase, antes do motor, e nada se grava. O combate que já tem Vida, condição ou a Vida dos inimigos à vista (o instantâneo 7) segue aceitando tudo isso, para a peça desmaiada não ficar presa, e a peça caída dele se levanta mesmo com a `MESA_CAIDO` desligada. Ao jogador, isso só vale se foi a peça dele que caiu ou teve Vida: a de outro mudaria a resposta e contaria o que o grupo não vê. Ligue-a por último, com as páginas que leem os eventos no ar; antes de voltar a uma função que não os conhece, o `supabase/tests/combates_com_vida.sql` diz quais combates ela não abriria.
- **A parede e o teto** (`MESA_PAREDE`, ADR 0024). Só com o valor `1`, e só com a `MESA_VIDA` e a `MESA_CAIDO` ligadas: sem elas, conta como desligada, com um aviso no log. Desligada, o combate novo em mapa da versão 7 e o pôr com `escalada` recebem `parede_desligada`, com a frase, e nada se grava. O combate que já tem quem escale (o instantâneo 8) segue. Com a chave desligada, desfazer ou refazer ainda devolve um escalador que o histórico já tinha. Ao pôr pela criatura que escala (`por_peca`), ela entra sem a `escalada`. Antes de voltar a uma função que não os conhece, o `supabase/tests/combates_com_parede.sql` diz quais combates ela não abriria.
- **Os avisos.** Quando um `esbarrou` da resposta foi numa peça que o Mestre anotou, a resposta ganha `avisos: [{"seq","peca","texto"}]`, na repetição também. Só com o papel `mestre` dado pelo banco. A leitura vem depois da gravação: se falhar, a resposta é 200 com `avisos: null`, nunca um erro, porque a intenção já entrou.
- **A chave do combate** só entra na chamada ao motor: nunca em resposta, em log (o log diz só o código do erro do motor) ou em mensagem de erro. Na repetição da rede ela nem é carregada.
- O papel nunca vem do pedido: é o do banco (`grid_carregar`). Quem não é o Mestre do combate recebe 404 `combate_inexistente`, igual ao combate que não existe; em `novo_combate`, 404 `mapa_inexistente`. O da jogada também é do banco (`grid_carregar_jogador`).
- Erros: 400 (`pedido_invalido`, `acao_desconhecida`, `sistema_invalido`, `utf8_invalido`), 401 (`sem_jwt`, `jwt_invalido`), 404, 405, 409 `fila_ocupada` (outro passou na frente e o prazo de 300 ms acabou) ou `combate_encerrado` (nada se grava até o Mestre reabrir), 413 (`intencao_grande`, `estado_grande`, `mapa_grande`, `aparencia_grande`, `aparencias_demais`, `anotacao_grande`, `anotacoes_demais`, `por_peca_grande`), 500 (`erro_interno`, `projecao`), 503 `banco_indisponivel`. Nenhum erro leva texto do banco.
- CORS só para as origens de `MESA_ORIGENS` (abaixo, "Antes de implantar").

## Pôr a peça

O Mestre diz de onde a peça vem, onde fica e de quem é (`por_peca.ts`); os números saem do `centelha-fichas-wasm`.

- **A origem:** `{"tipo":"ficha","id":<uuid>}`, `{"tipo":"criatura","id":"lobo"}` ou `{"tipo":"improvisada","raciocinio","prontidao","destreza"}`, com `vida` (a máxima, de 1 a 10.000) se o Mestre a digitar. O `alcance`, em centímetros, só vai na criatura cuja fonte não o diz (`falta_alcance`).
- **A ficha** é lida do banco, e só se for da mesa do combate, na leitura e na gravação. A de outra mesa e a que não existe são a mesma recusa. O jogador escreve a própria ficha: o que ela pode dar é o módulo que limita (CONTRACTS, `centelha-fichas-wasm`).
- **A Vida:** com a `MESA_VIDA`, a ficha, a criatura e o enxame entram com a que o módulo dá, no mesmo evento `colocada`; sem nenhuma, entram sem. A ficha entra com o dano que ela já tem em `personagem_dano` (`personagem-dano.sql`), e desmaiada se ele a deixa em 0; sem linha, inteira. Se o dano não se lê, também por falta da migração, a peça não entra: `dano_ilegivel`. A `metade` fica em `numeros.vida`, só para o Mestre; a da improvisada sobe. Com a chave desligada, a improvisada com `vida` recebe `vida_desligada`, e as outras entram sem ela.
- **A escalada:** com a `MESA_PAREDE`, a criatura entra com a que a fonte dá, e ela vem em `numeros.escalada`. O Mestre muda com o campo `escalada` do pedido, em qualquer origem: `{"batalha","arranque","corrida","teto"}`, em centímetros, ou `null` para a peça não escalar. Com a chave desligada, o pedido com uma recebe `parede_desligada`; os outros entram sem ela, também nos números.
- **O que volta:** os eventos, como em toda intenção, e `peca`, com a origem e os números. Vem `null` só na repetição de um pedido cuja peça já saiu da lista. `rpc/grid_pecas_do_mestre` devolve a lista inteira, só ao Mestre.
- **Nada disto chega a um jogador:** a origem e os números não entram no evento nem no lote. O log leva só o código do erro.
- **O módulo das fichas só abre aqui**, na primeira peça que tem o que calcular, uma vez por isolado.
- **As recusas e as frases** estão gravadas em `crates/centelha-fichas-wasm/tests/fixtures/por-peca.json`. A função é conferida contra o arquivo.

## A jogada

A intenção de um jogador (`jogada.ts`, ADR 0018, item 11). O pedido diz só o combate, o `id` e a intenção; quem ele é, o banco diz pela conta do JWT.

- **Quem:** a conta com papel `jogador` em `mesa_membros` da mesa do combate, com o N que o banco deu a ela (`grid_jogador`). Todo o resto recebe 404 `combate_inexistente`: o Mestre do combate, o segundo Mestre da mesa, quem é de fora, quem saiu.
- **O que volta:** só o bloco `jogador` da `intencao_jogador_vista` do motor. Nunca os eventos, o hash, o `seq` ou o instantâneo. O que mudou para ele chega pelo lote, no canal.
- **A vista vai junto:** a que o banco guardou, nunca a do pedido. Se ela traz o `chao`, o desnível, a beira e o muro baixo cortam a rota em vez de recusar (CONTRACTS, "O pedido do jogador com o chão na vista"). A que o motor não lê vai de novo como `chao`, ou como `""` se ainda se reconhece como a de um combate que mostra o chão (`vistaRefeita`).
- **O que ele pede:** mover, ordem, virar e porta. Declarar, desistir e as ações fora de hora voltam com `mestre_declara`, sem olhar o estado; o que é só do Mestre, com `so_mestre`. A lista é do motor (CONTRACTS, `player_intent`).
- **A ordem:** o tamanho se corta antes do token e do banco; depois o token, os identificadores, a mesa, o limite, a repetição (`id` já gravado por ele: `{"ok":true}` sem motor), o motor e a gravação, que confere a mesa de novo sob a trava do combate.
- **O limite:** 10 pedidos de uma vez e 2 por segundo, por jogador e mesa. Conta tudo o que chega ao banco, também a recusa e a repetição; a volta do conflito, dentro da função, não conta.
- **Erros:** 400 (`pedido_invalido`, `utf8_invalido`), 401, 404 `combate_inexistente`, 409 `fila_ocupada` (mande de novo com o mesmo `id`) ou `combate_encerrado`, 413 `intencao_grande`, 429 `muitos_pedidos` e 500 `erro_do_servidor`. Este vale para toda falha do servidor, sem dizer qual: o tamanho do estado ou do mapa já diria algo do que está escondido. O motivo fica no log, só com o código.
- **`MESA_JOGADOR`:** sem o valor `1`, a ação responde `acao_desconhecida`, como qualquer outra que não existe. É a chave de abrir e de fechar a mesa aos jogadores sem implantar de novo.

## Outra coisa…

O jogador escreve o que a peça dele quer tentar, e o Mestre recusa, deixa de graça ou põe um preço em Ticks (`pedido.ts`, `supabase/migracoes/grid-pedido.sql`). A forma de cada chamada e de cada recusa está no CONTRACTS, "O pedido de outra coisa".

- **O que é daqui e o que é do banco:** a função só entra onde o motor entra. `pedir` leva o número da vista ao de verdade; `confirmar` declara a ação. Ler, desistir e responder são funções do banco, que a tela chama direto.
- **O preço que se paga é o que se leu:** o `confirmar` leva o número da proposta. Se o Mestre trocou ou retirou o preço, nada se gasta, e volta o pedido de agora. O gesto do Mestre leva o mesmo número: o que a rede entrega atrasado não muda nada.
- **A declaração é a do Mestre** (`outra`, com a régua do pedido), montada aqui com a peça e a régua que o banco guardou. Do jogador só vêm o `id` e a proposta. O banco confere, sob a trava, que a peça ainda é dele, e grava a ação e o aceite numa transação. Repetir o `confirmar` devolve o mesmo, sem declarar de novo. Se o motor recusa, a função relê o pedido antes de responder: a recusa pode vir da ação que outro toque do mesmo `confirmar` acabou de declarar. A `jogada` faz o mesmo com a repetição dela.
- **O que o motor recusa:** passam ao jogador só `relogio_ocupada`, `relogio_nao_entrou` e `relogio_fora_do_relogio`, que falam da peça dele. O resto é `agora_nao`, uma frase só. O pedido segue proposto.
- **Quem lê:** só quem pediu e o Mestre. Nada do pedido vai ao canal, a um evento, à vista ou ao log. O grupo vê a ação declarada, como vê as outras.
- **Quem entra, o limite e os erros** são os da jogada. A mais: 404 `pedido_inexistente` e 413 `pedido_grande`.

## A varredura das imagens órfãs

Com `MESA_VARREDURA=1`, depois de responder a um `novo_combate`, a função apaga até 100 imagens do balde `grid-pecas` cujo combate não existe mais (`varredura.ts`; o banco decide quais, em `grid-orfas.sql`). A resposta não espera, e a falha só vai para o log. Sem o valor `1`, nada se apaga. Em produção está ligada desde 26/12/2026. Noutro projeto, só ligue depois da migração, e com o aval de quem responde pela mesa: o que sai não volta.

## Os arquivos

- `index.ts`: liga a função ao ambiente (só existe montado: importa as colas e os WebAssembly embutidos, o das fichas só quando alguém o pede).
- `http.ts`: método, CORS, tamanho do corpo, JWT e a escolha da chamada. `nucleo.ts`: a lógica, com o banco e o motor por parâmetro. `jogada.ts`: a intenção de um jogador. `pedido.ts`: o pedido de outra coisa. `por_peca.ts`: a peça pela ficha, pela criatura ou improvisada. `banco.ts`: o PostgREST. `varredura.ts`: as imagens órfãs. `projecao.ts`: o `filtrar`, o mapa dos jogadores, a primeira vista e a separação do texto do motor. `jwt.ts`: o `sub` do JWT (local, pelo JWKS do projeto; o segredo antigo, HS256, pergunta ao serviço de contas). `motor.ts`, `tipos.ts`.
- `*.test.ts`, `teste_*.ts`: os testes. Não vão para o pacote.

## Montar e provar

```
cargo xtask mesa --funcao        # target/mesa/funcao/: a função com as colas e os dois WebAssembly (mesa e fichas) em base64
supabase/tests/funcao.sh         # Postgres + PostgREST + deno test (e, com FUNCAO_MONTADA=1, a função montada como servidor)
```

Os testes da vista (`vista.test.ts`) passam a partida das fixtures pela função e conferem, byte a byte, a vista e os lotes gravados contra os das fixtures do motor; um jogador simulado, que só aplica os lotes que o canal recebeu, tem de chegar à vista e ao hash do banco a cada passo. O `custo.test.ts` mede a CPU da intenção no pior caso do ADR 0018 (512 peças do grupo, 512 do Mestre, 200 portas) sem IO, e o teste afirma o teto de 600 ms (os 2 s de CPU da Edge, com folga de 3). Medido no Deno 2.1.4: de 90 a 105 ms por intenção, e 360 ms para o maior evento, o fechamento do Tick com as 1.024 peças andando (o `custo.test.ts` mede os dois).

O `declarar.test.ts` prova os gestos com que o Mestre declara por todos: declarar, desistir, virar, a ordem com alvo, as ações fora de hora e o que ele julga (espelho, limiar, sem alvo, queda), nas peças de jogador e nas dele. O evento que volta é o gravado, a recusa não grava, e o grupo não sabe que a peça do Mestre declarou.

O `porta_ajustada.test.ts` joga o `cenario-porta-ajustada` contra o banco: o evento, o instantâneo da versão 4, a vista e o mapa são os das fixtures, e o jogador lê do estrago só `danificada` ou `quebrada`; com outro material, outros números e a tranca, no ajuste ou no mapa da versão 5, ele recebe os mesmos bytes. A tranca ele só lê depois que a peça dele tenta abrir; a chave, só com a peça ao alcance da mão, e nada mais muda.

O `chao.test.ts` prova o `MESA_CHAO`: em cada caminho que grava o mapa dos jogadores, com a chave ligada e desligada, o mapa e a vista seguem a mesma escolha; e dois mapas que só diferem no chão não visto dão ao jogador os mesmos bytes, nas respostas também.

O `objetos.test.ts` prova o `MESA_OBJETOS`: o que a função responde e não grava com ela desligada (na função montada, com o `MESA_CHAO` desligado e ligado), o `cenario-objetos` inteiro no banco, e que o objeto que o grupo não vê não muda nada do que o jogador recebe.

O `vida.test.ts` prova o `MESA_VIDA`: a chave desligada, desligada no meio do combate, o `cenario-vida` no banco, a peça que entra com a Vida, e que o que o grupo não vê dela não muda a vista, o `aseq`, o canal, a resposta ao jogador nem o log. O `dano.test.ts` prova o dano da ficha: quem o lê e grava pelo PostgREST, a peça que entra com ele, e a recusa quando ele não se lê.

O `jogada.test.ts` passa as fixtures `jogador/` do motor pela ação do jogador, e compara dois mundos de ponta a ponta: com peças do Mestre a mais, escondidas ou atrás de muro, a mesma sequência de pedidos tem de dar o mesmo código, os mesmos cabeçalhos, o mesmo corpo, o mesmo canal e a mesma leitura. Fora do alcance: o tempo de resposta, que não se promete igual.

O `por_peca.test.ts` passa os pedidos gravados que a tela usa pela função e compara cada resposta. Prova também que a ficha que muda no meio recusa sem gravar, e que o jogador recebe exatamente o mesmo, venha a peça do Mestre de uma ficha, de uma criatura ou improvisada, quando o raio, a altura e o apoio são iguais.

O `pedido.test.ts` leva o pedido do texto à ação declarada, com o motor de verdade. Prova que o grupo lê o mesmo, byte a byte, antes, durante e depois de um pedido que não se confirma, e que quem pediu lê o mesmo com e sem peças escondidas no ponto. Prova também a peça que muda de dono no meio e o `confirmar` que chega com o Tick fechando.

Ordem de aplicação no projeto real: `grid-mesa.sql`, `grid-evento-v2.sql`, `grid-vista.sql`, `grid-aparencia.sql`, `grid-anotacao.sql`, `grid-jogador.sql`, `grid-jogador-abrir.sql`, `grid-combates.sql`, `grid-encerrar.sql`, e só então a função nova (ela chama as funções das migrações e grava eventos de versão 2). Logo depois da função, `grid-dono.sql`: com ela antes da função, a peça de quem não é da mesa volta 500 em vez da frase, até a função entrar. O `grid-nome-jogador.sql` vem em qualquer hora depois de `grid-aparencia.sql`; antes dele, a consulta do cabeçalho dele. O `grid-peca-origem.sql` vem antes da função que tem o `por_peca`; a de antes segue funcionando com ele. O `grid-refazer-peca.sql` vem antes da função que aceita `restaurar`; a de antes também segue funcionando com ele. O `grid-pedido.sql` vem por último, antes da função que tem o `pedir` e o `confirmar`; a de antes segue funcionando com ele.

## Refazer e a volta

Desfazer o pôr guarda a linha da peça, o `restaurado` a devolve, e um evento comum a descarta (`grid-refazer-peca.sql`). O `refazer.test.ts` prova o caminho inteiro, e o `custo.test.ts`, o tempo nos piores históricos: 40 fechamentos do Tick desfeitos e 10.000 gestos desde o base, com 1.024 peças.

O desfazer de uma peça só não mexe na linha dela, nem na aparência, nem na anotação: ficam enquanto a peça está fora, como na retirada (`uma_peca.test.ts`). Por isso um número de peça não se repete no mesmo combate. Se o Mestre puser à mão outra peça com o número de uma que saiu e desfizer as duas coisas, a primeira volta com o nome e os números da segunda. A tela nunca repete número. No mesmo caso, com o mesmo dono nas duas peças, o pedido de outra coisa feito pela segunda, se ainda aberto, passa à primeira.

**Depois do primeiro `restaurado` gravado, não se volta para uma função de antes do refazer.** O motor antigo não lê o combate que tem esse evento: o desfazer dele e a leitura do histórico falham. A página antiga também não o abre. Daí em diante, a correção é para a frente: uma função nova, com o motor que conhece o evento.

Antes de publicar uma função de antes, conte (só leitura). Tem de dar zero:

```sql
select count(*) as restaurados from public.grid_evento where evento->>'tipo' = 'restaurado'
```

A ordem para ligar: a migração, a página que lê o `restaurado`, a função e, por último, o botão. Sem o botão, quem é Mestre ainda pode mandar o pedido à mão: publicada a função, a volta não está garantida.

Para voltar a uma função de antes, conte os `restaurado` logo antes e logo depois da troca. Se a segunda contagem não der zero, alguém refez no meio: republique a nova.

Vale o mesmo para os outros eventos que uma função de antes não conhece: `completada` (completar a ação) e `peca_devolvida` (desfazer uma peça só). Conte o tipo que a função de antes não lê.

**O mesmo vale para a outra ação** (o tipo `outra` em `declarar`): o motor de antes não lê o evento nem o instantâneo que a tem. Depois da primeira gravada, a correção é para a frente. Antes de publicar uma função de antes, isto também tem de dar zero:

```sql
select count(*) as outras from public.grid_evento
 where evento->>'tipo' = 'relogio' and evento->'acao'->>'tipo' = 'outra'
```

A página de antes não lê a `outra` na vista: a que a lê sai primeiro, e a função, depois.

Para voltar o banco também, primeiro a função e só depois o `grid-pedido-volta.sql`: a função que tem o `pedir` responde 500 nele sem a tabela. A volta apaga os pedidos; as ações já declaradas ficam.

## Antes de implantar: `MESA_ORIGENS`

**Pré-condição.** O projeto tem de ter o segredo `MESA_ORIGENS` com a origem do site: esquema e domínio, sem caminho e sem barra no fim, várias separadas por vírgula. Sem ele o navegador barra toda chamada pelo CORS. Os scripts da prova não passam pelo CORS e funcionam assim mesmo, então a falta só aparece na tela.

```
npx supabase@latest secrets list --remote=<ref>                                          # só os nomes: MESA_ORIGENS está lá?
npx supabase@latest secrets set MESA_ORIGENS=https://<site> --remote=<ref> --yes
curl -i -X OPTIONS "https://<ref>.supabase.co/functions/v1/mesa-intencao" -H "Origin: https://<site>"
```

O `OPTIONS` tem de dar 204 com `access-control-allow-origin` igual à origem; com outra origem, 204 sem nenhum `access-control-*`. O segredo vale sem implantar de novo (a plataforma sobe o número da versão sozinha), e fica no projeto: um projeto novo começa sem ele.

Os WebAssembly vão como texto dentro do pacote (`wasm_embutido.ts` e `fichas_embutido.ts`): o `static_files` do Supabase não passa pelo `--use-api` e pede o Docker. Implantar (com o login do autor): `npx supabase functions deploy mesa-intencao --use-api --project-ref <ref> --workdir target/mesa/funcao`.

O ambiente que a plataforma injeta: `SUPABASE_URL`, `SUPABASE_JWKS`, `SUPABASE_PUBLISHABLE_KEYS` (ou `SUPABASE_ANON_KEY`) e `SUPABASE_SECRET_KEYS` (ou `SUPABASE_SERVICE_ROLE_KEY`). Nenhuma chave vai para o repositório.

## Pendências

- Limite de taxa para token HS256 forjado: cada token desse vai ao serviço de contas (`/auth/v1/user`), que já se protege. Sem limite próprio na função por enquanto.
