# Lido (`.`) por rodar.sh e funcao.sh: esses scripts APAGAM e recriam um banco
# de teste, e nunca podem tocar num servidor que não seja desta máquina (o
# projeto real do Supabase, por exemplo). Duas conferências antes de qualquer
# `drop database`:
#   1. pelo nome: PGHOST vazio (socket), localhost, 127.0.0.1, ::1 ou um
#      caminho de socket; sem PGSERVICE e sem PGHOSTADDR de fora;
#   2. pelo endereço que o servidor diz que tem, depois de conectar.

so_local_nome() {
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
  local ip
  ip="$(psql -X -q -At -d postgres -c "select coalesce(host(inet_server_addr()), 'socket')")" || return 1
  case "$ip" in
    socket | 127.0.0.1 | ::1) ;;
    *) echo "recusado: o servidor diz ser $ip, que não é desta máquina" >&2; return 1 ;;
  esac
}

so_local() { so_local_nome && so_local_servidor; }
