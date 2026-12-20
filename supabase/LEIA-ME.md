# supabase/

O que o Centelha em Rust põe no projeto do Supabase, só em acréscimo ao site atual.

- `migracoes/grid-mesa.sql`: o banco da mesa do Grid (ADR 0017). `grid-mesa-volta.sql` desfaz; `grid-mesa-confere.sql` confere o que existe, sem mudar nada. O resumo do que o arquivo cria e quem lê o quê está no `CONTRACTS.md` ("O banco da mesa").
- `tests/`: a prova. `rodar.sh` roda tudo num Postgres vazio (`PGHOST`, `PGPORT`, `PGUSER` e `PGPASSWORD` no ambiente; recria o banco `grid_teste`). Local: qualquer Postgres 15 ou mais novo. No CI, o job `Banco da mesa`.
  - `apoio.sql`: o molde do site (`mesas`, `mesa_membros`, `personagens`) e do Supabase (`auth.uid()`, os papéis e os privilégios padrão do esquema `public`). Não é o esquema do site: só o que as tabelas novas usam.
  - `catalogo.sql`: o resumo md5 do catálogo do site. Tem de ser o mesmo antes e depois da migração e do desfazer.
  - `banco.sql` e `fila.sh`: as provas.

## Aplicar no projeto real

Só pela CLI do Supabase (`supabase db query --remote=<ref>`, que executa o SQL pela API de gerenciamento, sem a senha do banco), com o login feito pelo autor: nenhuma chave no repositório. A CLI pede confirmação num projeto hospedado (`--yes` pula) e tem `--read-only` para a conferência. A forma de passar o arquivo (`--help` do comando, na versão instalada) fica registrada no relatório da tarefa, junto com a versão da CLI.

O `ref` é o do projeto de hoje. A migração é idempotente e roda numa transação.
