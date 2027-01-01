# 0022 · Abrir a ficha pela peça

Data: 31/12/2026. Estado: aceito, em construção. O autor respondeu às perguntas do fim no mesmo dia; os itens 1 e 2 da divisão estão no PR 695.

## Contexto

No combate, quem precisa da ficha abre outra aba e procura o personagem. O autor quer abri-la pela peça e atacar por ela.

**O que já existe:**
- **A ficha resumida** (`centelha-ficha-card`), só de leitura, que `mesas/` abre no botão "Ver ficha resumida". Traz a jogada e o dano da arma em uso.
- **O cartão da criatura** (`creature_card`), que a aba Criaturas da mesa abre. A criatura inteira vem de `dados/criatura/<id>.json`.
- **A página `personagem/`**, com a ficha completa, para ler e editar conforme a permissão de cada um.
- **O painel "Ação" do Mestre**, que já põe primeiro os ataques da peça, com o nome, os Ticks e o teto da Rajada. O quadro da peça mostra o alcance de cada um. Nenhum dos dois traz a jogada nem o dano.

## Decisão

### 1. O que cada um abre

| Peça | Mestre | Dono da peça | Colega |
|---|---|---|---|
| De ficha | a ficha resumida | a ficha resumida | nada |
| De criatura ou enxame | o cartão do bestiário | nada | nada |
| Improvisada | nada: o quadro já diz tudo | nada | nada |

- **Onde:** a linha "Ver a ficha" no menu da peça, nas duas telas, e um botão no quadro da peça, na do Mestre. Abre numa caixa por cima do combate. Ao fechar, a peça escolhida e a câmera estão como estavam.
- **A ficha completa:** a caixa leva um link para `personagem/`, em outra aba. É lá que se edita, com as permissões de hoje.
- **O colega** não ganha linha nenhuma no menu. O site já deixa todo membro da mesa ler o personagem que ocupa uma vaga; o combate não acrescenta atalho para isso.
- **A ficha é a de agora, e a peça tem os números de quando entrou.** A caixa avisa disso. A Vida que vale no combate é a do tabuleiro.

### 2. Como chega

- **Mestre:** `grid_pecas_do_mestre` já dá a `ficha` e a `criatura` de cada peça, e ele já lê a ficha. Não muda nada no banco.
- **Dono:** a página do jogador não sabe de que ficha a peça veio. Falta uma função no banco que diga a ficha da peça a quem é dono dela. Para a peça de outro, a escondida e a que não existe, a resposta é a mesma, para não contar nada.
- **Tela cheia:** o modal de `mesas/` é um bloco comum da página, e não apareceria por cima do tabuleiro em tela cheia. No combate ele é um `<dialog>`, como a caixa de encerrar.

### 3. O tamanho

Os cartões ficam nos pacotes deles, baixados só no primeiro clique. Quem não abre ficha não os baixa. Medidas com gzip:

| O que se baixa no clique | Pacote | Dados |
|---|---|---|
| Ficha resumida | 178 KB | 22 KB |
| Cartão da criatura | 199 KB (`centelha_criaturas`, com uma entrada nova) | cerca de 3 KB por criatura |

Os pacotes do combate só ganham o clique, a leitura e as frases. Quanto isso pesa, o CI mede em cada PR. Pôr os cartões dentro deles foi descartado: todos pagariam ao abrir a mesa.

### 4. Atacar pela ficha

O Mestre continua declarando por todos, e a página não rola dado por ninguém.

- **Já vem pronto:** a arma, os Ticks e o teto da Rajada, no painel; o alcance, no quadro.
- **Falta trazer:** o alcance ao lado de cada ataque no painel, e a jogada e o dano por escrito ("3d6", "1d6 + 3, Perfuração"). A jogada e o dano têm de sair do módulo das fichas, para cada ataque. Entram nos `numeros` da peça, que só o Mestre lê. A peça posta antes disso fica sem eles.
- **Onde aparecem:** só na tela do Mestre: no painel, antes de declarar, e na linha do golpe: "Golpe de Lobo neste Tick: hora de rolar. Mordida: 3d6, dano 1d6 + 3."
- **A jogada é a da ficha,** com a penalidade ao lado como lembrete, sem somar: "3d6 · Grave: −1d6".
- **O atalho:** "Atacar com…", no menu da peça do Mestre, abre o painel com a arma já escolhida. Nada se manda antes de declarar.

## A divisão

1. **A ficha do personagem, para o Mestre:** o menu, o botão e a caixa. Só tela.
2. **O cartão da criatura e do enxame, para o Mestre:** a entrada nova no `centelha_criaturas`. Só tela.
3. **A ficha para o dono:** a função no banco primeiro, depois a página do jogador, com a prova de que as recusas são iguais. A linha do menu está em toda peça dele. A que não tem ficha que ele possa abrir diz uma frase só, seja qual for o motivo.
4. **A jogada e o dano nos `numeros`:** o módulo das fichas e a função da mesa. Antes, conferir que a página que está no ar ignora os campos novos.
5. **O painel com a jogada, o dano e o alcance, a linha do golpe e o "Atacar com…".** Depois do 4. A linha do golpe só sabe o ataque que a própria tela declarou, porque o evento guarda a régua e não o nome.

O 1 e o 2 não dependem de nada. O 3 e o 4 podem andar juntos.

## As respostas do autor (31/12/2026)

1. **A caixa mostra a ficha resumida, com link para a completa em outra aba.** Sim.
2. **O cartão da criatura mostra tudo ao Mestre,** também a história e as informações. Sim.
3. **A jogada é a da ficha, com a penalidade de Ferimento ao lado:** "3d6 · Grave: −1d6". O Mestre aplica o efeito, e a conta pronta esconderia o que entrou nela.
4. **O dono não vê a jogada nem o dano na hora do golpe.** A ficha resumida já os traz para a arma em uso.
