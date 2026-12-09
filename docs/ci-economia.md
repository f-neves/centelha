# CI no modo economia

Para quando o repositório for privado. Público, o GitHub Actions não cobra
minutos; privado, a conta gratuita tem 2.000 minutos de Linux por mês, e cada
job é cobrado arredondado para cima ao minuto.

## Como ligar e desligar

- **Ligar:** Settings, Secrets and variables, Actions, aba Variables, variável
  do repositório `CI_ECONOMIA` com o valor `1`.
- **Desligar:** apagar a variável ou trocar o valor. Sem ela, o CI e a prévia
  rodam as mesmas provas de sempre, com duas diferenças que não mudam o
  resultado:
  - no CI, os jobs "Plano (economia)" e "Site e provas (economia)" aparecem como pulados e não custam nada;
  - na prévia, o job "Publicar" tem duas permissões a mais (`contents: read`
    e `actions: read`, usadas pela conferência quando ela roda ali) e cinco
    passos de conferência que aparecem como pulados. A conferência continua
    no job "Conferir a prévia", como antes.
- **Testar num ramo sem ligar:** Actions, CI, "Run workflow", no ramo, com a
  caixa "economia" (e "como_main" para ver o que roda num push no `main`).
  Na prévia a caixa existe, mas só funciona no `main`, porque o Pages só aceita
  publicar a partir dele.

## O que muda com a chave ligada

| Corte | Onde | Risco |
|---|---|---|
| O Site, a prova 2 e as capturas rodam **num job só**, "Site e provas (economia)", sem enviar e baixar o `dist/` nem preparar outras máquinas. Os passos do Site são os mesmos, por referência no YAML (`&nome` e `*nome`) | CI | Nenhum na prova. O job leva uns 16 minutos no relógio (15,6 no run 47996872380, com as entradas do bestiário em série, tarefa 068). |
| A prova de hidratação de **release** roda só no PR, e a de **depuração** só no `main` | CI | Um erro que só aparece no WebAssembly de depuração é pego depois do merge, no `main`, e não no PR. A prévia é publicada mesmo assim (ela não espera o CI). |
| A prova 2 roda **numa parte só** (todas as páginas, as mesmas conferências). As entradas que na Prova 2 normal têm parte própria (`HYDRATION_ALONE`, hoje as nove entradas do bestiário (a nona, `[filtros]`, desde a tarefa 063) e o editor do bestiário, que também roda sozinho desde a tarefa 059) ficam para o fim e rodam uma de cada vez, em 1 aba; a lista é a mesma, por referência no YAML (tarefa 068) | CI | Nenhum na prova. Juntas em 4 abas, as entradas do bestiário encostavam no limite de 120 s (run 47986055970: de 65 a 119 s, e o carrossel caiu aos 120 s). |
| As **capturas** rodam só no PR, não no `main` | CI | As marcas do `main` não se atualizam, e o PR passa a comparar contra um `main` mais antigo. Mais páginas entram no artefato (ele tem teto). A rolagem horizontal continua conferida em todo PR. |
| PR que só muda **documentação** (`docs/` e os `.md` da raiz) não roda o "Site e provas" | CI, job "Plano" | Se um dia o site passar a ler um desses arquivos, uma mudança nele não seria provada no PR. Hoje nenhum código, teste ou ferramenta do site lê esses arquivos. O "Verificar" (com a varredura anti-rastro) roda sempre. |
| A conferência da prévia roda **no mesmo job** da publicação | Prévia | Nenhum na prova: os mesmos passos, num job a menos. |

O que **não** muda: o "Verificar" (formatação, varredura anti-rastro, conteúdo
e referências do mesmo commit, clippy, testes, paridade, WebAssembly) roda em
todo PR e todo push no `main`, como hoje. Nenhuma prova deixa de rodar: cada uma
roda pelo menos uma vez, no PR ou no `main`.

## Regras que valem com a chave ligada ou desligada (tarefa 067)

- **O "Run workflow" de repetir** (com `ficha_parte` ou `paginas` preenchida)
  roda só o Site (a montagem dos dois `dist/`) e o job Repetir. O Verificar, a
  prova 2, as capturas e as conferências do Site ficam de fora, e o Plano
  também, para a chave ligada não trocar a repetição pelo "Site e provas". De 15
  jobs e 35 minutos somados para 4 jobs (6 a 11 minutos, conforme as abas;
  07/12/2026).
- **A caixa `abas`** do Repetir, vazia, vale 1 aba quando a fila é uma entrada
  só (por mais repetida que seja), como a entrada roda na prova 2, e 4 com mais
  de uma. Quem conta é o `tools/site/hydration.mjs`: `ficha/` sem
  `ficha_parte` (cinco partes) e `bestiario/` sozinho (nove entradas) são
  várias. Com 4 abas na mesma entrada, a prova é mais dura que o CI (as abas
  disputam a máquina) e continua disponível pela caixa.
- **O job "Limpar o cache"** roda depois de cada push no `main`, quando os
  outros jobs já gravaram (`tools/ci/limpa-cache.mjs`). De cada prefixo de
  chave do `main` fica a entrada mais nova, exceto a que nenhum run usa há mais
  de dois dias, que sai mesmo sendo a mais nova (um prefixo que nenhum job pede
  mais). Os jobs do mesmo push acabaram de restaurar os seus caches, então todo
  prefixo vivo tem uso recente; os dois dias são folga para um job que não rodou
  naquele push. Uma falha de listar ou de apagar não reprova o `main`
  (`continue-on-error`). A caixa `simular_limpeza` do "Run workflow" lista o que
  apagaria, sem apagar. No primeiro push, o cache foi de 167 entradas e 9,74 GB
  para 6 e 1,76 GB (o limite do GitHub é 10 GB).

## A conta (03/12/2026, refeita em 05/12/2026)

Medido nas execuções reais das duas últimas semanas (minutos cobrados, cada
job arredondado para cima):

| | hoje | com a chave |
|---|---:|---:|
| CI num PR que muda o site | 21 a 23 min | 12 min |
| CI num PR só de documentação | 21 a 23 min | 4 min (estimado: Plano e Verificar) |
| CI num push no `main` | 21 a 24 min | 11 min |
| Prévia num push no `main` | 4 min | 3 min (estimado) |

No ritmo das duas últimas semanas (310 execuções do CI e 71 da prévia, ou seja,
cerca de 660 execuções do CI e 150 da prévia por mês; 31% dos PRs só de
documentação):

- **hoje:** perto de 15.400 minutos por mês;
- **com a chave:** perto de 7.100 minutos por mês (eram 8.300 com Site, Prova 2 e Capturas em jobs separados).

As duas contas passam da cota de 2.000 minutos. O que mais reduz, e ainda
precisa de decisão:

- **Não repetir o CI no `main`** para o commit que já passou no PR (exige o
  ramo em dia com o `main` antes do merge). O `main` hoje grava o cache do
  Cargo que os PRs usam; sem essa execução, o cache precisa de outro caminho.
- **Um executor próprio** (self-hosted) numa máquina do projeto: não gasta a
  cota, mas disputa a máquina com as compilações locais e precisa dela ligada.
- **Pagar o excedente:** o minuto de Linux custa US$ 0,006.
