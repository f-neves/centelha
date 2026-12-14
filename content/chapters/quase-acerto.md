---
ordem: 20
numeral: "XII"
titulo: "Quase-Acerto"
resumo: "Errar por pouco ainda raspa: a válvula de dano que mantém o combate vivo mesmo contra guardas altas."
---

No [Combate](/regras/combate), um ataque acerta quando a soma supera a Defesa. Mas **errar por pouco não é errar de todo**: a lâmina ainda roça e a flecha ainda risca o couro.

O Quase-Acerto é **regra opcional**. O Mestre decide se a mesa a usa. O que o livro diz sobre raspão vale quando a mesa usa a regra.

O **Quase-Acerto** é essa válvula: um pingo de dano garantido. Ele impede que duelos entre guardas altas (ou contra placa pesada) virem horas de zeros. Também dá identidade tátil a cada arma. A leve *nica* o tempo todo, de raspão. A pesada nica raramente, mas fundo.

## Como funciona

Depois de rolar o ataque e **não** superar a Defesa, compare o quanto faltou com a **Margem de Quase-Acerto**:

<p class="formula">Margem de QA = Bônus QA da arma + Bônus QA da armadura do alvo</p>

"Errar por X" é **quanto faltou para acertar**, e não a diferença crua. Como a regra do acerto é `total > Defesa`, **empate não passa**. Quem tira exatamente a Defesa errou por 1.

<p class="formula">Errou por = (Defesa + 1) − total</p>

Se o ataque pode causar dano e você errou por **um valor menor ou igual à Margem**, é um raspão. O raspão causa:

<p class="formula">Dano do raspão = Dano QA da arma − Redução QA da armadura + Centelha do atacante − Centelha do alvo (mínimo 0)</p>

O dano do raspão **ignora a Absorção normal**, o desconto que a armadura e o corpo fazem no dano de um golpe. O raspão já é o que sobra de um golpe que quase não conectou. Seu dano é um valor fixo e **não rola dados**.

Por si só, o raspão é só o arranhão. Não abre Margem de dano ([Combate](/regras/combate)) nem dispara Sangramento ([Vida, Ferimentos & Cura](/regras/vida-ferimentos-cura)). Mas ele sempre **inocula** o veneno da lâmina ([Resistir & Desgaste](/regras/acoes-resistir)).

A Centelha entra dos dois lados. Quem golpeia com a fagulha acesa arranha mais fundo mesmo num raspão. Quem já Despertou ([Cap. V](/regras/centelha)) sente menos o arranhão, porque a Centelha do alvo desconta ponto a ponto. O Vigor não entra nessa conta.

Um golpe de verdade nunca dói **menos** que o raspão do mesmo ataque. Se a Absorção deixou o dano do acerto abaixo do que o raspão teria causado, vale o raspão. O piso vale depois do Nível de Perfuração: o golpe que não atravessa o Nível da armadura resvala, com dano 0.

<div class="callout exemplo"><span class="lbl">Exemplo</span>
<p>Sora (Centelha 3) ataca um cavaleiro de <strong>placa</strong>, sem Centelha, com a <strong>espada longa</strong> (dano médio 3,5, arma média). Ela rola <strong>13</strong> contra Defesa <strong>16</strong>. Precisava de 17, então errou por <strong>4</strong>.</p>
<p>A Margem soma os Bônus de QA da arma e da armadura (tabelas abaixo): <strong>2 (arma média) + 3 (placa) = 5</strong>. Como 4 ≤ 5, raspa. O dano é <strong>4 (o raspão da arma média) − 5 (a redução da placa) + 3 (a Centelha de Sora) = 2</strong>: um risco no verniz, não faíscas no nada.</p>
<p>Contra um alvo de <strong>couro</strong> (armadura leve, redução 1) e Centelha 0, a mesma arma faria <strong>4 − 1 + 3 − 0 = 6</strong> de raspão. Mas o couro quase não alarga a Margem. O mesmo 13 contra Defesa 16 <em>não</em> raspa nele: margem 2 + 1 = 3, e 4 &gt; 3.</p>
</div>

## A lógica das classes

Os valores são **fixos por classe**: nada de campo por arma. A classe da arma vem do **dano médio** dela. Com o dado e o bônus de dano do catálogo, a conta é `dado × 3,5 + bônus de dano`. Até **2** é leve, de **2,5 a 5,5** é média, **6 ou mais** é pesada. Ataques que só impõem estado, como a Rede, não raspam.

É o dano da ARMA, e não o do personagem. A Força de quem empunha não muda a classe, senão o mesmo aço raspava diferente em duas mãos.

<p class="muted">Esta classe é uma régua PRÓPRIA do Quase-Acerto, e não a mesma classe de <a href="/centelha-rpg/regras/armas-e-armaduras">Armas &amp; Armaduras</a>. Lá, a classe (leve/média/pesada/haste/distância/arremesso) decide Preparo e Velocidade. As duas concordam na maioria das armas comuns, mas nascem de contas diferentes: uma lê o dano médio, a outra lê o catálogo.</p>

<div class="table-wrap">

| Arma | Dano médio | Classe de QA |
|---|:---:|:---:|
| Adaga, Espada Curta, Punhos | 1,5 | Leve |
| Espada Longa, Machado, Maça, Arco Longo, Lança, Pilum | 3,5 | Média |
| Alabarda, Glaive, Lança Longa, Besta Pequena | 5,5 | Média |
| Montante, Martelo de Guerra | 7,0 | Pesada |
| Besta Média, Besta Grande | 7,5 · 11,5 | Pesada |

</div>

<p class="muted">A régua não é o <strong>número de dados</strong> da arma. Hoje 45 das 48 armas têm um dado só e nenhuma tem três. Ao pé da letra, por essa régua, a espada longa viraria leve e a categoria pesada deixaria de existir. Quem decide a classe é o <strong>dano médio</strong>: ele mede quanto a arma pesa no golpe, por um número que varia por arma.</p>

<p class="muted">Arma fora do catálogo (criatura, item improvisado) tem o dano médio lido da própria expressão de dano. Ali a expressão <em>é</em> a arma.</p>

### Armas

<div class="table-wrap">

| Classe da arma | Bônus de QA | Dano do raspão |
|---|:---:|:---:|
| Leve (dano médio até 2) | +3 | 2 |
| Média (2,5 a 5,5) | +2 | 4 |
| Pesada (6 ou mais) | +1 | 6 |

</div>

A arma **leve** raspa muito (Margem larga), mas raso. A **pesada** raspa pouco, mas o arranhão dói. É o oposto do dano cheio: a leve compensa o golpe fraco com constância.

### Armaduras

<div class="table-wrap">

| Classe da armadura | Bônus de QA | Redução do raspão |
|---|:---:|:---:|
| Nenhuma | +0 | 0 |
| Leve | +1 | 1 |
| Média | +2 | 3 |
| Pesada | +3 | 5 |

</div>

Repare na contramão: quanto **mais pesada** a armadura, **mais** ela aumenta a Margem do atacante. Isso acontece porque um alvo encouraçado é maior, mais lento e mais fácil de roçar.

Em troca, a **Redução** come o dano do raspão. O cavaleiro de placa é nicado quase o tempo todo, mas a maioria desses raspões bate em **0**. A armadura leve quase não muda a Margem e reduz **pouco**. Ela protege pela Absorção, não pela Redução do raspão.

<div class="callout"><span class="lbl">Empilhar</span>Ao usar mais de uma peça de armadura, <strong>some</strong> os Bônus de Quase-Acerto. A Redução do raspão não se soma: use só a <strong>maior</strong> Redução entre elas.</div>

Quem veste uma armadura por baixo de outra (uma camisa de malha sob uma placa) soma os Bônus de Quase-Acerto das duas e usa a maior Redução do raspão. A peça de baixo não acrescenta mais nada ao raspão. Se a peça de baixo não couber sob a outra, o Mestre diz.

*Exemplo:* a camisa de malha (Bônus +1, Redução 1) sob a placa completa (Bônus +3, Redução 5) dá Bônus +4 e Redução 5.

## Modificadores

A Margem e o dano do raspão são o ponto de partida. Várias coisas os ajustam:

- **Situacionais**: as mesmas circunstâncias que mexem na Defesa também afetam o quanto você quase-acerta (cobertura, alvo caído, flanco, postura). Um alvo difícil de acertar é difícil de raspar. Um alvo exposto é fácil de raspar. Use o bom senso na mesma escala dos [modificadores de combate](/regras/combate).
- **Encantamentos**: armas e armaduras mágicas podem trazer Bônus de QA, Dano de raspão ou Redução próprios (uma lâmina élfica que "sempre tira sangue", uma cota que "ignora arranhões"). Esses valores se somam aos da classe.
- **Proezas**: Técnicas podem ampliar a Margem, transformar raspões em golpes de verdade ou fazer o raspão sangrar. Na defesa, podem anular o Quase-Acerto contra o portador. São o caminho do herói para fazer da válvula uma arma.
- **Magia (Feitiçaria)**: feitiços podem conceder os mesmos efeitos por uma cena (afiar, amaldiçoar a guarda do alvo, blindar contra raspões). Também podem criar raspões a partir de efeitos que normalmente nem rolam para acertar.

<p class="muted">Em todos os casos, o raspão continua <strong>ignorando a Absorção normal</strong> e sendo um valor fixo. Os modificadores mexem na Margem, no Dano do raspão ou na Redução. A natureza do Quase-Acerto só muda com as Técnicas do Caminho Fio da Navalha, que fazem o raspão sangrar e valer como acerto.</p>

## O Caminho do raspão

A Proeza **Fio da Navalha**, de Destreza e âncora Armas / Atirador, é para quem faz do raspão a arma. Vale em qualquer ataque que raspe: corpo a corpo, tiro, arremesso e Punhos. Só vale quando a mesa usa o Quase-Acerto.

Tem duas linhas, que não pedem uma à outra: a **linha da Margem** e a **linha do raspão**. Em cada linha, cada degrau substitui o anterior. Dois ramos saem da linha do raspão e não são degraus: o raspão que sangra e o raspão que conta como acerto.

<div class="table-wrap">

| Nível | Margem de QA | Raspão | Outros degraus |
|:---:|:---:|:---:|---|
| 1 | +3 | +2 | |
| 2 | | +3 | |
| 3 | +6 | +4 | **o raspão que sangra** (passiva): seu raspão de Corte ou Perfuração abre Sangramento 1; raspões seus no mesmo alvo não somam entre si |
| 4 | +9 | +6 | |
| 5 | | +9 | **o raspão que conta como acerto** (reflexiva, 5 de Energia): o raspão vira acerto de Margem 0; vale o maior entre o dano do golpe e o raspão, e dispara o que pede acerto |
| 6 | | +12 | |

</div>

A coluna do raspão diz "seu raspão soma +N". O raspão continua ignorando a Absorção, inclusive a de Proeza.

Em Dança da Lâmina há uma Técnica de nível 4 que se defende disso: **raspões contra você não causam dano, salvo os de quem tem Técnica de raspão de nível maior que 4**. A Guarda anula também o Sangramento dos raspões de nível até 4. O raspão de nível 5 (o Arranhão que Conta) a fura.
