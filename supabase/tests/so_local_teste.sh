#!/usr/bin/env bash
# A trava do so_local.sh: recusa o que não é desta máquina, sem conectar.
set -u
aqui="$(cd "$(dirname "$0")" && pwd)"
. "$aqui/so_local.sh"
falhas=0
caso() { # esperado (0 aceita, 1 recusa) descrição, depois as variáveis
  local esperado="$1" nome="$2"; shift 2
  local r
  r=$(env -i PATH="$PATH" "$@" bash -c ". '$aqui/so_local.sh'; so_local_nome" >/dev/null 2>&1; echo $?)
  if [ "$r" != "$esperado" ]; then echo "FALHOU: $nome (deu $r, esperava $esperado)"; falhas=$((falhas + 1)); fi
}
caso 0 "sem PGHOST (socket)" A=1
caso 0 "localhost" PGHOST=localhost
caso 0 "127.0.0.1" PGHOST=127.0.0.1
caso 0 "::1" PGHOST=::1
caso 0 "caminho de socket" PGHOST=/var/run/postgresql
caso 1 "o banco do Supabase" PGHOST=db.abcdefghijklmnop.supabase.co
caso 1 "o pooler do Supabase" PGHOST=aws-0-sa-east-1.pooler.supabase.com
caso 1 "um IP da rede" PGHOST=10.0.0.5
caso 1 "nome que começa por localhost" PGHOST=localhost.exemplo.com
caso 1 "PGHOSTADDR de fora" PGHOST=localhost PGHOSTADDR=8.8.8.8
caso 1 "PGSERVICE" PGHOST=localhost PGSERVICE=producao
caso 1 "socket e, depois, o Supabase" PGHOST=/tmp,db.x.supabase.co
caso 1 "dois locais em lista" PGHOST=localhost,127.0.0.1
caso 1 "lista em PGHOSTADDR" PGHOST=localhost PGHOSTADDR=127.0.0.1,8.8.8.8
caso 1 "o Supabase depois do localhost" PGHOST=localhost,db.x.supabase.co
[ "$falhas" = 0 ] && echo "so_local_teste.sh: a trava recusa o que não é local"
exit "$falhas"
