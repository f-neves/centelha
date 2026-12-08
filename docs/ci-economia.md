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
| O Site, a prova 2 e as capturas rodam **num job só**, "Site e provas (economia)", sem enviar e baixar o `dist/` nem preparar outras máquinas. Os passos do Site são os mesmos, por referência no YAML (`&nome` e `*nome`) | CI | Nenhum na prova. O job leva uns 7 a 8 minutos no relógio, perto do que Site e Prova 2 somavam em sequência. |
| A prova de hidratação de **release** roda só no PR, e a de **depuração** só no `main` | CI | Um erro que só aparece no WebAssembly de depuração é pego depois do merge, no `main`, e não no PR. A prévia é publicada mesmo assim (ela não espera o CI). |
| A prova 2 roda **numa parte só** (todas as páginas, as mesmas conferências). As entradas que na Prova 2 normal têm parte própria (`HYDRATION_ALONE`, hoje as sete do bestiário) ficam para o fim e rodam uma de cada vez, em 1 aba; a lista é a mesma, por referência no YAML (tarefa 068) | CI | Nenhum na prova. Juntas em 4 abas, as sete do bestiário encostavam no limite de 120 s (run 47986055970: de 90 a 119 s, e o carrossel caiu). |
| As **capturas** rodam só no PR, não no `main` | CI | As marcas do `main` não se atualizam, e o PR passa a comparar contra um `main` mais antigo. Mais páginas entram no artefato (ele tem teto). A rolagem horizontal continua conferida em todo PR. |
| PR que só muda **documentação** (`docs/` e os `.md` da raiz) não roda o "Site e provas" | CI, job "Plano" | Se um dia o site passar a ler um desses arquivos, uma mudança nele não seria provada no PR. Hoje nenhum código, teste ou ferramenta do site lê esses arquivos. O "Verificar" (com a varredura anti-rastro) roda sempre. |
| A conferência da prévia roda **no mesmo job** da publicação | Prévia | Nenhum na prova: os mesmos passos, num job a menos. |

O que **não** muda: o "Verificar" (formatação, varredura anti-rastro, conteúdo
e referências do mesmo commit, clippy, testes, paridade, WebAssembly) roda em
todo PR e todo push no `main`, como hoje. Nenhuma prova deixa de rodar: cada uma
roda pelo menos uma vez, no PR ou no `main`.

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
