# tools/mesa-banco

A prova real da função da mesa no projeto do Supabase, com contas de teste. Nada aqui guarda ou imprime senha ou token.

- `token.mjs`: o dono da conta roda no terminal dele; pede e-mail e senha (sem eco) ou, com `--sessao`, a sessão colada do navegador, e grava só o token de acesso (1 hora) num arquivo **fora de qualquer repositório** (o script recusa o contrário).
- `prova-real.mjs`: cria uma mesa de teste, abre o combate, passa a partida do Mestre pela função, confere o que o jogador e a conta de administrador não enxergam, mede os tempos e **apaga a mesa** no fim.
- `passos.mjs`: os passos do Mestre da partida das fixtures; a prova real e o teste da função (`supabase/tests/funcao.sh`) usam os mesmos.

```
node tools/mesa-banco/token.mjs --url https://<ref>.supabase.co --chave <chave publicável> --saida <pasta fora do repositório>/mestre.json
node tools/mesa-banco/prova-real.mjs --url https://<ref>.supabase.co --chave <chave publicável> \
     --mestre <...>/mestre.json --jogador <...>/jogador.json [--admin <...>/admin.json]
```

Os arquivos do `token.mjs` trazem `access_token`, `expires_at` e `user_id`; a prova real usa o `user_id` do Mestre (o payload do JWT é base64url, que `atob` não lê).

## Depois da prova: a mesa de teste sumiu mesmo?

No fim, a prova apaga a mesa, confere que a mesa, o mapa, o combate (`grid_visao_atual`) e as peças não existem mais e imprime o id da mesa e do combate. Se a exclusão falhar, ela avisa o id com `ATENÇÃO` na saída de erro, para apagar à mão (o `on delete cascade` leva o resto).

A conferência do Mestre passa pela RLS, que esconde o que não é dele. A contagem que vale é a de leitura direta no banco (nada é alterado), com o id da mesa e o do combate que a prova imprimiu:

```
npx supabase db query --remote=<ref> --read-only "
select 'grid_mapa' t, count(*) from public.grid_mapa where mesa_id = '<mesa>'
union all select 'grid_combate', count(*) from public.grid_combate where mesa_id = '<mesa>' or id = '<combate>'
union all select 'grid_evento', count(*) from public.grid_evento where combate_id = '<combate>'
union all select 'grid_base', count(*) from public.grid_base where combate_id = '<combate>'
union all select 'grid_peca', count(*) from public.grid_peca where combate_id = '<combate>'
union all select 'grid_intencao', count(*) from public.grid_intencao where combate_id = '<combate>'
"
```

As seis contagens têm de dar 0. Sem os ids, `select count(*)` de cada uma das seis tabelas dá 0 se nenhuma outra mesa usa o Grid.

## A medida da prova real (20/12/2026)

Do computador do autor, com a função na região sa-east-1 (a mais próxima do navegador) e o banco em us-east-2, 12 intenções do Mestre: mediana 367 ms e p95 665 ms com a função aquecida; a primeira chamada de uma rodada fria levou de 0,5 a 2,5 s. Serve à mesa por turnos. A próxima alavanca, se incomodar, é fixar a região da função perto do banco (o cabeçalho `x-region`, que a prova aceita em `--regiao`), porque cada passo custa duas idas da função ao banco (carregar e gravar).

## O 500 do jogador

`grid_visao_atual` e `grid_eventos_desde` dão **500** a quem não é Mestre do combate, igual ao do combate que não existe (por isso nada vaza). Vem de `raise exception 'combate_inexistente' using errcode = 'P0002'` (`no_data_found`): o PostgREST não tem esse código na tabela de estados HTTP e o traduz como 500, que aparece no log de erros do servidor. A função `mesa-intencao` já o traduz para 404 `combate_inexistente`. Se o log incomodar, trocar por um código próprio (`P0001` com `hint`, que o PostgREST devolve como 400) é uma mudança da migração, para um PR futuro; não é urgente.

## Pendências

- Limite de taxa para um token HS256 forjado: a função manda o token ao serviço de contas (`/auth/v1/user`), que já se protege; não há limite próprio na função. Fica para depois.
