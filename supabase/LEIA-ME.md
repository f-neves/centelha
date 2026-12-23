# supabase/

O que o Centelha em Rust põe no projeto do Supabase, só em acréscimo ao site atual.

- `migracoes/grid-mesa.sql`: o banco da mesa do Grid (ADR 0017). `grid-mesa-volta.sql` desfaz; `grid-mesa-confere.sql` confere o que existe, sem mudar nada. O resumo do que o arquivo cria e quem lê o quê está no `CONTRACTS.md` ("O banco da mesa").
- `migracoes/grid-evento-v2.sql`: o CHECK de `grid_evento` passa a aceitar a versão do evento 1 ou 2 (a fatia d trouxe eventos de versão 2). Com volta e confere. Entre `grid-mesa.sql` e `grid-vista.sql`.
- `migracoes/grid-aparencia.sql`: o nome e a arte que os jogadores veem das peças do Mestre (escolha do Mestre e a vista filtrada). Com volta e confere. Depois de `grid-vista.sql`.
- `migracoes/grid-anotacao.sql`: a anotação do Mestre na peça e o aviso quando um jogador esbarra nela. Só do Mestre. Com volta e confere. Depois de `grid-vista.sql`.
- `migracoes/grid-mapa-jogadores.sql`: o mapa que o jogador lê (as secretas não reveladas como muro) e a primeira vista, já na abertura do combate. Com volta e confere. Depois de `grid-anotacao.sql`.
- `migracoes/grid-jogador.sql`: o número de cada jogador na mesa e o caminho da intenção dele. Com volta e confere. Depois de `grid-mapa-jogadores.sql`.
- `migracoes/grid-jogador-abrir.sql`: o jogador ganha o número dele ao abrir o combate. Com volta e confere. Sempre depois de `grid-jogador.sql`, que, aplicado de novo, traz de volta a função antiga.
- `migracoes/grid-combates.sql`: a lista dos combates da mesa (a do Mestre e a dos jogadores) e o teto de mapas e de combates por mesa. Com volta e confere. Só precisa de `grid-mesa.sql`.
- `migracoes/grid-encerrar.sql`: encerrar e reabrir um combate, e o teto de 100 abertos e 1000 no total. Com volta e confere. Sempre depois de `grid-combates.sql`, que, aplicado de novo, traz de volta três funções antigas.
- `migracoes/grid-dono.sql`: a peça nova de um jogador só entra se ele é da mesa. Com volta e confere. Depois de `grid-jogador.sql`.
- `migracoes/grid-nome-jogador.sql`: o nome e a arte que o Mestre escolhe para a peça de um jogador passam a chegar ao grupo. Com volta e confere. Sempre depois de `grid-aparencia.sql`, que, aplicado de novo, traz de volta a função antiga.
- `migracoes/grid-aviso-encerrar.sql`: encerrar e reabrir avisam no canal dos jogadores, e as leituras dizem se o combate está encerrado. Com volta e confere. Sempre depois de `grid-encerrar.sql`: aplicar de novo uma das cinco migrações de que ele troca função (o cabeçalho as lista) traz a antiga.
- `migracoes/grid-vista.sql`: o banco da vista dos jogadores (ADR 0018): a chave do combate, a vista, os lotes e a política do canal. `grid-vista-volta.sql` desfaz (antes do `grid-mesa-volta.sql`); `grid-vista-confere.sql` confere. Depois do `grid-mesa.sql`.
- `tests/`: a prova. `rodar.sh` roda tudo num Postgres vazio (`PGHOST`, `PGPORT`, `PGUSER` e `PGPASSWORD` no ambiente; recria o banco `grid_teste`). Local: qualquer Postgres 15 ou mais novo. No CI, o job `Banco da mesa`.
  - `apoio.sql`: o molde do site (`mesas`, `mesa_membros`, `personagens`) e do Supabase (`auth.uid()`, os papéis e os privilégios padrão do esquema `public`). Não é o esquema do site: só o que as tabelas novas usam.
  - `catalogo.sql`: o resumo md5 do catálogo do site. Tem de ser o mesmo antes e depois da migração e do desfazer.
  - `banco.sql`, `vista.sql`, `aparencia.sql`, `nome_jogador.sql`, `anotacao.sql`, `mapa_jogadores.sql`, `jogador.sql`, `abrir_jogador.sql`, `combates.sql`, `encerrar.sql`, `aviso_encerrar.sql`, `dono.sql`, `fila.sh`, `fila_vista.sh`, `fila_jogador.sh`, `fila_abrir.sh`, `fila_teto.sh`, `fila_encerrar.sh` e `fila_nome.sh`: as provas. O `apoio.sql` traz também um `realtime` de mentira (só a lógica das políticas; o servidor do Realtime fica para a prova real).

## Aplicar no projeto real

Só pela CLI do Supabase (`supabase db query --remote=<ref>`, que executa o SQL pela API de gerenciamento, sem a senha do banco), com o login feito pelo autor: nenhuma chave no repositório. A CLI pede confirmação num projeto hospedado (`--yes` pula) e tem `--read-only` para a conferência. A forma de passar o arquivo (`--help` do comando, na versão instalada) fica registrada no relatório da tarefa, junto com a versão da CLI.

O `ref` é o do projeto de hoje. A migração é idempotente e roda numa transação.

## Ordem no projeto real

Depois do merge, e só depois do aval do autor: `grid-mesa.sql` (já está), `grid-evento-v2.sql`, `grid-vista.sql`, `grid-aparencia.sql`, `grid-anotacao.sql`, `grid-mapa-jogadores.sql`, `grid-jogador.sql`, `grid-jogador-abrir.sql`, `grid-combates.sql`, `grid-encerrar.sql`, a função nova (`mesa-intencao`), num projeto com o segredo `MESA_ORIGENS` (o `LEIA-ME.md` da função diz como), e, logo depois dela, `grid-dono.sql` (com ela antes da função, a peça de quem não é da mesa volta 500 em vez da frase, até a função entrar). O `grid-aviso-encerrar.sql` não depende da função: entra em qualquer hora depois de `grid-encerrar.sql`. O `grid-nome-jogador.sql` não depende da função: entra em qualquer hora depois de `grid-aparencia.sql`. Antes dele, a consulta de leitura do cabeçalho conta as escolhas já gravadas em peças de jogador à vista, que aparecem ao aplicar: com uma ou mais, a coordenação decide antes se aqueles nomes devem aparecer. A função nova grava eventos de versão 2 e chama as funções de `grid-mapa-jogadores.sql`: sem as migrações antes dela, nem abrir o combate funciona. A função de antes segue funcionando com elas aplicadas. Antes de cada passo, `grid-*-confere.sql` com `--read-only`; antes da função, `functions list` (só leitura) e a construção a partir de um tronco limpo do dia.

## Limites conhecidos do canal dos jogadores

- **O jogador tirado da mesa segue ouvindo até o JWT dele vencer ou ser trocado.** O Realtime confere a política ao entrar no tópico e guarda o resultado pela vida da conexão; ele não consulta o banco a cada mensagem. As funções de leitura (`grid_visao_jogador`, `grid_lotes_desde`) conferem a mesa a cada chamada, então ele perde o resto na hora. Encurtar a validade do JWT é configuração do projeto, que é do autor, e não muda agora.
- **`realtime.send` engole erro** e a partição do dia só existe se algum cliente conectou: a mensagem pode não sair com o lote gravado. O cliente cobre com o pulso de 30 s (`grid_lotes_desde`) e com o `aseq`.
- **"Allow public access" fica ligado:** o site de hoje usa canal público. Isso não abre o tópico do Grid, porque a mensagem do banco é privada e só alcança quem entra com `private: true`.

## A imagem que o Mestre escolhe para uma peça (arte "outra")

A arte "outra" aponta para `<combate>/<uuid>.webp` (só webp: a tela converte a imagem antes de enviar) num armazenamento da mesa. **O balde ainda não existe**: criá-lo é um acréscimo no Storage que o autor precisa aprovar (um balde `grid-pecas`, de leitura pública e escrita só do Mestre do combate, com nome aleatório para o endereço não entregar nada). Enquanto isso, nome e arte do bestiário com o nome do bestiário funcionam, e a arte "outra" fica sem onde ser guardada.

- Tamanho esperado: uma imagem de peça em 512 px de lado, em webp, fica entre 30 e 60 KB (as miniaturas do bestiário têm uns 33 KB). Uma mesa com 100 peças com arte própria usa de 3 a 6 MB por combate; o plano gratuito tem 1 GB de arquivos, o que dá algumas centenas de combates antes de limpar.
- O que se apaga junto: **nada, sozinho**. O Storage não entra na cascata do Postgres, e apagar linha de `storage.objects` à mão deixa o arquivo para trás. Apagar a mesa ou o combate leva as linhas do Grid (escolhas, vista, lotes) e deixa as imagens. A limpeza não pode depender da tela do Mestre (quem fecha a aba nunca encerra): o PR do balde traz também uma limpeza do servidor, que apaga a pasta `<combate>/` pelo Storage quando o combate ou a mesa é apagado (um gatilho que chama uma função) ou numa varredura periódica das pastas sem combate. Esse PR só sai depois da palavra do autor.
