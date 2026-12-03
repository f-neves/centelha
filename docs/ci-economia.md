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
  - no CI, o job "Plano (economia)" aparece como pulado e não custa nada;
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
| A prova de hidratação de **release** roda só no PR, e a de **depuração** só no `main` | CI, job "Prova 2" | Um erro que só aparece no WebAssembly de depuração é pego depois do merge, no `main`, e não no PR. A prévia é publicada mesmo assim (ela não espera o CI). |
| A prova 2 roda **numa parte só** (as mesmas páginas e conferências, num job) | CI, job "Prova 2" | Nenhum na prova. A execução fica uns 2 minutos mais longa no relógio. |
| As **capturas** rodam só no PR, não no `main` | CI, job "Capturas" | As marcas do `main` não se atualizam, e o PR passa a comparar contra um `main` mais antigo. Mais páginas entram no artefato (ele tem teto). A rolagem horizontal continua conferida em todo PR. |
| PR que só muda **documentação** (`docs/` e os `.md` da raiz) não roda Site, Prova 2 nem Capturas | CI, job "Plano" | Se um dia o site passar a ler um desses arquivos, uma mudança nele não seria provada no PR. Hoje nenhum código, teste ou ferramenta do site lê esses arquivos. O "Verificar" (com a varredura anti-rastro) roda sempre. |
| A conferência da prévia roda **no mesmo job** da publicação | Prévia | Nenhum na prova: os mesmos passos, num job a menos. |

O que **não** muda: o "Verificar" (formatação, varredura anti-rastro, conteúdo
e referências do mesmo commit, clippy, testes, paridade, WebAssembly) roda em
todo PR e todo push no `main`, como hoje. Nenhuma prova deixa de rodar: cada uma
roda pelo menos uma vez, no PR ou no `main`.

## A conta (03/12/2026)

Medido nas execuções reais das duas últimas semanas (minutos cobrados, cada
job arredondado para cima):

| | hoje | com a chave |
|---|---:|---:|
| CI num PR que muda o site | 21 a 23 min | 15 min |
| CI num PR só de documentação | 21 a 23 min | 4 min (estimado: Plano e Verificar) |
| CI num push no `main` | 21 a 24 min | 12 min |
| Prévia num push no `main` | 4 min | 3 min (estimado) |

No ritmo das duas últimas semanas (310 execuções do CI e 71 da prévia, ou seja,
cerca de 660 execuções do CI e 150 da prévia por mês; 31% dos PRs só de
documentação):

- **hoje:** perto de 15.400 minutos por mês;
- **com a chave:** perto de 8.300 minutos por mês.

As duas contas passam da cota de 2.000 minutos. O que mais reduz, e ainda
precisa de decisão:

- **Juntar a prova 2 e as capturas no job "Site"** (sem enviar e baixar o
  `dist/` nem preparar outra máquina): perto de 3 minutos a menos por
  execução, uns 1.900 por mês. O CI fica uns 5 minutos mais longo no relógio.
- **Não repetir o CI no `main`** para o commit que já passou no PR (exige o
  ramo em dia com o `main` antes do merge). O `main` hoje grava o cache do
  Cargo que os PRs usam; sem essa execução, o cache precisa de outro caminho.
- **Um executor próprio** (self-hosted) numa máquina do projeto: não gasta a
  cota, mas disputa a máquina com as compilações locais e precisa dela ligada.
- **Pagar o excedente:** o minuto de Linux custa US$ 0,006.
