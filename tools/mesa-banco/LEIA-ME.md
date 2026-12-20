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
