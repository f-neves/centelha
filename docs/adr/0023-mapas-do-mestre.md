# 0023 · Os mapas do Mestre

Data: 31/12/2026. Estado: aceito em 01/01/2027, em construção. O autor respondeu às cinco perguntas do fim com o recomendado. A parte 1 da divisão está feita.

## Contexto

Quando este ADR foi escrito, o Mestre abria o combate num de três mapas prontos. O autor quer que ele crie, guarde e escolha os próprios, com ou sem uma imagem de fundo.

**O autor já decidiu:**
- O tabuleiro não tem casas, e tudo se mede em centímetros.
- O chão tem níveis: plataformas, rampas, fossos e muros com altura, que o Mestre desenha sobre a imagem do mapa.
- Começa-se pelo 2D, o mais simples e jogável. A imagem nasce fora do site e é importada.
- O editor é para o PC, com mouse e teclado. O tablet é o mínimo.
- Os próximos mapas prontos podem ter janelas, rampas e mais elementos.
- `fonte` e `licenca` só são obrigatórias no mapa que entra no repositório ou em material publicado.

**O que já existe:**
- **O formato.** O `mapa.json` guarda piso, terreno difícil, alturas, rampas, muros com espessura, base e topo, beiras, portas e janelas (com material, tranca, chave e porta secreta) e objetos. O motor lê, confere, monta a partir de partes e escreve. O desenho e as regras já usam tudo isso, menos os objetos, que seguem desligados.
- **Onde se guarda.** A tabela `grid_mapa` é da mesa, e só o Mestre lê, grava e apaga. O texto não muda depois de gravado, porque o combate depende dele. São no máximo 50 mapas por mesa.
- **A abertura.** O combate novo recebe um mapa guardado. A tela só oferece os três prontos, e grava o escolhido na mesa.
- **O jogador** recebe a versão dele: a porta secreta é um muro comum, os objetos não vão, e o chão vai conforme o grupo o vê.
- **A imagem de fundo.** O desenho do tabuleiro sabe mostrá-la, mas só a página de demonstração a usa. O mapa não tem campo para ela, e a mesa não a guarda.

**O que falta:** o editor, um lugar para o desenho em andamento, a lista dos mapas da mesa e a imagem. O motor não tem escuro nem luz, e este ADR não os traz: pedem regras do autor antes.

## Decisão

### 1. O desenho e o mapa são duas coisas

- **O desenho** é o que o Mestre edita. Fica numa tabela nova, da mesa, só dele. Salvar troca o texto, e pode estar incompleto.
- **O mapa** é a cópia que o combate usa. Ao abrir o combate, o desenho é conferido e vai para `grid_mapa`, que segue sem mudança. Editar o desenho depois não toca no combate aberto.
- **Duas abas:** salvar leva o número da versão que se abriu. Se outra aba salvou antes, a tela avisa e oferece guardar como outro desenho.
- **O mesmo desenho aberto de novo** usa a cópia que já existe, para não gastar os 50 lugares.

### 2. O editor

Uma página própria, aberta pelo Escudo, no bloco dos combates. O pacote dela não pesa no combate.

**No Escudo,** a escolha do mapa do combate novo ganha o grupo "Meus mapas", só com os que já servem. A lista do banco não diz se um mapa tem erro. Por isso a tela lê e confere cada um, com o pacote dos mapas, que só é baixado quando há o que conferir. O que passou fica anotado no navegador, pela versão, e não se lê de novo. Ao abrir, o texto se confere outra vez: o mapa apagado ou estragado no meio não abre nada, e a tela diz por quê. Sem a tabela no banco, nem o link aparece.

- **Ferramentas:** sala (um retângulo com os quatro muros), piso livre, muro, porta, janela, terreno difícil, nível com altura, rampa, beira e objeto.
- **Objetos:** o Mestre escolhe o tipo ao lado, e cada clique põe um com a medida de costume, que se muda depois. Ele se move de 10 em 10 cm, sem grudar no muro, para encostar na parede. O peso, a Absorção e a Vida são os do tipo. Com a chave dos objetos desligada no servidor, o combate num mapa que os tem é recusado, com a frase dele.
- **Medidas prontas:** o muro nasce com a espessura comum e do chão ao teto, e a porta, de tábuas e fechada. O Mestre muda no quadro ao lado. A porta corta o muro onde é posta.
- **Encaixe:** as pontas grudam no vértice mais perto e numa grade de 50 cm, que se desliga com uma tecla. A grade só ajuda a desenhar, e não vira casa.
- **Desfazer e refazer,** copiar, mover e girar.
- **Conferir:** o motor lê o desenho enquanto se edita, e o erro aparece no lugar dele ("a porta não está em nenhum muro").
- **"Ver como o grupo":** o que um jogador recebe do mapa, com a porta secreta escondida. Usa a mesma conta do servidor.
- **Partir de um pronto,** baixar o desenho num arquivo e abrir um arquivo. Assim ele também passa de uma mesa a outra.

### 3. A imagem de fundo

- **Acertar a escala:** o Mestre marca dois pontos da imagem e diz a distância entre eles. O primeiro fica onde está.
- **Onde fica a posição:** no texto do desenho, no campo `imagem` (o arquivo, o lugar e a escala). Assim ela entra no desfazer, no salvar e na cópia do mapa. O combate e o arquivo que se baixa não a levam.
- **A regra vem do desenho.** A imagem é só o que se vê. Muro que está nela e não foi desenhado não barra ninguém.
- **Onde se guarda:** num balde privado novo. O das peças é público por endereço, e o mapa conta mais do que o rosto de uma criatura. No envio, o navegador a converte para webp e tira os dados do arquivo.

**O sigilo é o ponto difícil.** A imagem mostra a porta secreta que o artista desenhou, a sala não vista e a armadilha pintada no chão. Cobri-la só na tela não basta: quem abre as ferramentas do navegador vê tudo. Há três caminhos:

| Caminho | O jogador vê | O que pode vazar |
|---|---|---|
| A. A imagem é só guia do Mestre | o desenho, com o visual de hoje | nada |
| B. A imagem em pedaços | os pedaços onde o grupo já viu o chão | o resto do pedaço, até o tamanho dele, e o que estiver pintado à vista |
| C. A imagem inteira | a imagem, coberta onde o grupo não viu | tudo, a quem procurar |

O autor escolheu A na primeira versão. O B fica para depois: nele, o navegador do Mestre corta a imagem em pedaços de 5 m ao enviá-la, cada um com nome sorteado, e o servidor só dá ao jogador o endereço dos que ele já pode ver. O tamanho do pedaço sai de uma medida: menor vaza menos e pede mais arquivos. Ao ligar, a tela avisa o Mestre de que a porta secreta pintada na imagem aparece.

### 4. Limites

| | Limite | De onde vem |
|---|---|---|
| Texto do mapa | 4 MiB | o de hoje |
| Texto do desenho | 1 MiB | novo |
| Lado do mapa | 327 m no motor; 100 m no editor | o do editor é novo, para o desenho não pesar |
| Portas e janelas | 200 | o de hoje |
| Mapas por mesa | 200, com 50 MiB na soma | eram 50, sem soma |
| Desenhos por mesa | 50 | novo |
| Imagem | 1 por desenho, até 4.096 pontos de lado e 3 MB | novo |

**A medida (01/01/2027).** Um mapa de 100 m com 200 portas e uns 2.500 pedaços de muro dá 180 KB de texto:

- **Desenhar:** no navegador, um quadro com uma porta sendo arrastada leva 3 ms, e soltar, com a conferência, 56 ms.
- **Fechar o Tick:** com 30 peças, todas andando atrás de outra, de 65 a 306 ms no motor nativo, e a vista do grupo, de 16 a 42 ms. No servidor o motor roda em WebAssembly, mais devagar, e essa medida fica para o primeiro combate num mapa desses.

Os limites da tabela ficam. O texto de 1 MiB dá uns 11.000 muros, bem além do que se mediu: o que pesa antes dele é o combate, e não o banco.

### 5. O que o jogador recebe

- Nada do desenho: nem a existência, nem o nome, nem a lista.
- Do mapa do combate, o que já recebe hoje. Um mapa do Mestre passa pela mesma versão dos jogadores.
- **Um cuidado do editor:** a porta secreta só se esconde bem entre dois trechos de muro iguais. Quando os vizinhos têm outra espessura ou altura, ou um deles não tapa a visão, ou a porta fica na ponta da parede, a tela avisa antes de salvar.
- Cada PR que mexer nisso traz a prova dos dois mundos: dois mapas que só diferem no que o grupo não viu dão a mesma resposta.

## A divisão

1. **Mais mapas prontos,** com janelas, rampas e níveis. Só arquivos e a lista.
2. **O banco dos desenhos:** a tabela, as permissões, o limite e a conferência de versão.
3. **A lista na mesa:** "Meus mapas", com abrir arquivo, baixar, renomear, apagar e abrir o combate. Já serve a quem tem um `mapa.json`.
4. **O editor, primeira parte:** sala, piso, muro, porta, janela e terreno difícil, com desfazer e a conferência do motor.
5. **O editor, segunda parte:** níveis, rampas, beiras, porta secreta com o aviso e "ver como o grupo".
6. **A imagem como guia do Mestre** (caminho A): o balde, o envio e a escala.
7. **A imagem para o grupo** (caminho B): os pedaços, a função que os entrega e as provas de sigilo.

O 1 não depende de nada. O 3 pede o 2; o 4 pede o 3; o 5 e o 6 pedem o 4, e podem andar juntos. O 7 vem por último e pede um plano próprio.

## As respostas do autor (01/01/2027)

1. **O jogador vê a imagem de fundo?** Na primeira versão, não: ela guia o Mestre, e o grupo vê o desenho. Depois, em pedaços, conforme o grupo explora.
2. **O mapa é da mesa ou do Mestre?** Da mesa. Para usar em outra, baixa-se e abre-se o arquivo.
3. **Um ajudante do Mestre pode editar os mapas?** Por ora, só o Mestre.
4. **O Mestre pode mudar o mapa com o combate aberto** (derrubar um muro, abrir um buraco)? Não nesta etapa. Portas, janelas e objetos já mudam pelo jogo, e trocar o chão debaixo das peças pede regra própria.
5. **O escuro e a luz entram nos mapas?** Depois do editor, com as regras decididas antes.
