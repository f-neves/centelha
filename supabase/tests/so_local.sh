# Lido (`.`) por rodar.sh e funcao.sh: esses scripts APAGAM e recriam um banco
# de teste, e nunca podem tocar num servidor que não seja desta máquina (o
# projeto real do Supabase, por exemplo). Duas conferências antes de qualquer
# `drop database`:
#   1. pelo nome: PGHOST vazio (socket), localhost, 127.0.0.1, ::1 ou um
#      caminho de socket; sem PGSERVICE e sem PGHOSTADDR de fora;
#   2. pelo que o servidor tem, depois de conectar e antes de apagar: o banco
#      `postgres` dele não pode ter os esquemas de plataforma do Supabase.

so_local_nome() {
  # A libpq aceita uma lista (`/tmp,db.abc.supabase.co`) e cai no host seguinte
  # se o primeiro falha: nenhuma lista passa, nem em PGHOST nem em PGHOSTADDR.
  case "${PGHOST:-}${PGHOSTADDR:-}" in
    *,*) echo "recusado: PGHOST/PGHOSTADDR com vírgula (lista de hosts): a libpq tenta o seguinte se o primeiro falhar" >&2; return 1 ;;
  esac
  case "${PGHOST:-}" in
    "" | localhost | 127.0.0.1 | ::1 | "[::1]" | /*) ;;
    *) echo "recusado: PGHOST=${PGHOST} não é desta máquina (este script apaga e recria o banco de teste)" >&2; return 1 ;;
  esac
  case "${PGHOSTADDR:-}" in
    "" | 127.0.0.1 | ::1) ;;
    *) echo "recusado: PGHOSTADDR=${PGHOSTADDR} não é desta máquina" >&2; return 1 ;;
  esac
  if [ -n "${PGSERVICE:-}" ] || [ -n "${PGSERVICEFILE:-}" ]; then
    echo "recusado: PGSERVICE/PGSERVICEFILE podem apontar para outro servidor" >&2; return 1
  fi
}

so_local_servidor() {
  # Num Docker o servidor tem o IP da rede dele, então o endereço não prova nada.
  # O que prova é o banco `postgres` do servidor: o do Supabase (projeto real,
  # mesmo por um túnel em localhost) tem os esquemas de plataforma; o de teste não.
  local n
  n="$(psql -X -q -At -d postgres -c "select count(*) from pg_namespace where nspname in ('auth','storage','realtime','supabase_functions','vault','pgsodium','supabase_migrations')")" || return 1
  if [ "$n" != "0" ]; then
    echo "recusado: o banco postgres deste servidor tem esquemas do Supabase (auth, storage, realtime...): parece um projeto real" >&2
    return 1
  fi
}

so_local() { so_local_nome && so_local_servidor; }
