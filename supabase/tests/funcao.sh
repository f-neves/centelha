#!/usr/bin/env bash
# A função `mesa-intencao` de ponta a ponta: um Postgres vazio com o molde do
# site e as migrações (a da mesa, a do evento v2, a da vista, a do nome e da
# arte, a da anotação e a do jogador), um PostgREST de verdade na frente e o `deno test` da função
# (supabase/functions/mesa-intencao/*.test.ts) com o WebAssembly de
# `cargo xtask mesa` e `cargo xtask fichas` (target/mesa/pkg/ e target/fichas/pkg/;
# o `cargo xtask mesa --funcao` monta os dois).
#
# Precisa de: PGHOST, PGPORT, PGUSER e PGPASSWORD (se houver) no ambiente; o
# `deno` (a versão do Edge, 2.1.4) em DENO ou no PATH; o PostgREST pelo
# `POSTGREST_BIN` (o executável) ou, sem ele, pelo Docker (imagem oficial).
# Com FUNCAO_MONTADA=1, depois da prova de dentro, roda a função MONTADA
# (cargo xtask mesa --funcao, com o WebAssembly embutido) como servidor e passa
# a partida das fixtures por ela. FUNCAO_TESTES escolhe os arquivos da prova de dentro
# (sem ela, todos).
set -euo pipefail

aqui="$(cd "$(dirname "$0")" && pwd)"
raiz="$(cd "$aqui/../.." && pwd)"
mig="$raiz/supabase/migracoes"
DENO="${DENO:-deno}"
PORTA="${PORTA_REST:-3001}"
POSTGREST_IMAGEM="${POSTGREST_IMAGEM:-postgrest/postgrest:v16.8}"
# Antes de qualquer `drop database`: só um servidor desta máquina.
. "$aqui/so_local.sh"
so_local_nome || exit 1
export PGDATABASE=grid_funcao
export PGOPTIONS="${PGOPTIONS:-} -c client_min_messages=warning"
so_local_servidor || exit 1
export MESA_PKG="${MESA_PKG:-$raiz/target/mesa/pkg}"
[ -f "$MESA_PKG/centelha_mesa_bg.wasm" ] || { echo "falta o WebAssembly: cargo xtask mesa"; exit 1; }
export FICHAS_PKG="${FICHAS_PKG:-$raiz/target/fichas/pkg}"
[ -f "$FICHAS_PKG/centelha_fichas_bg.wasm" ] || { echo "falta o WebAssembly das fichas: cargo xtask fichas"; exit 1; }

# O segredo do PostgREST nasce a cada rodada e só existe neste processo.
export PGRST_JWT_SECRET="$(python3 -c 'import secrets; print(secrets.token_urlsafe(48))' 2>/dev/null || python -c 'import secrets; print(secrets.token_urlsafe(48))')"
export POSTGREST_URL="http://127.0.0.1:$PORTA"

P() { psql -X -q -v ON_ERROR_STOP=1 "$@"; }
P -d postgres -c "drop database if exists $PGDATABASE with (force)" -c "create database $PGDATABASE"
P -f "$aqui/apoio.sql"
P -f "$mig/grid-mesa.sql"
P -f "$mig/grid-evento-v2.sql"
P -f "$mig/grid-vista.sql"
P -f "$mig/grid-aparencia.sql"
P -f "$mig/grid-anotacao.sql"
P -f "$mig/grid-mapa-jogadores.sql"
P -f "$mig/grid-jogador.sql"

SENHA="$(python3 -c 'import secrets; print(secrets.token_hex(16))' 2>/dev/null || python -c 'import secrets; print(secrets.token_hex(16))')"
P -d postgres <<SQL
do \$\$ begin
  if not exists (select 1 from pg_roles where rolname = 'authenticator') then
    create role authenticator login noinherit;
  end if;
end \$\$;
alter role authenticator password '$SENHA';
grant anon, authenticated, service_role to authenticator;
SQL
P <<'SQL'
insert into auth.users (id) values
  ('aaaaaaaa-0000-0000-0000-000000000001'), ('aaaaaaaa-0000-0000-0000-000000000002'),
  ('aaaaaaaa-0000-0000-0000-000000000003'), ('aaaaaaaa-0000-0000-0000-000000000004'),
  ('aaaaaaaa-0000-0000-0000-000000000005');
SQL

pids=()
limpa() {
  for p in "${pids[@]:-}"; do [ -n "$p" ] && kill "$p" 2>/dev/null || true; done
  docker rm -f pgrst-grid >/dev/null 2>&1 || true
}
trap limpa EXIT

URI="postgres://authenticator:$SENHA@${PGHOST:-localhost}:${PGPORT:-5432}/$PGDATABASE"
export PGRST_DB_URI="$URI" PGRST_DB_SCHEMAS=public PGRST_DB_ANON_ROLE=anon \
  PGRST_SERVER_HOST=127.0.0.1 PGRST_SERVER_PORT="$PORTA" PGRST_DB_POOL=6
registro="${TMPDIR:-/tmp}/postgrest-grid.log"
if [ -n "${POSTGREST_BIN:-}" ]; then
  # No Windows o executável às vezes morre logo depois do "Starting", sem dizer por quê, e a segunda
  # partida, igual, sobe: esperar mais não adianta. Só o processo que morreu parte de novo.
  # O registro guarda as três, para um dia se saber por quê.
  : > "$registro"
  for vez in 1 2 3; do
    echo "== partida $vez" >> "$registro"
    "$POSTGREST_BIN" >> "$registro" 2>&1 &
    rest=$!
    pids+=("$rest")
    for _ in $(seq 1 60); do
      curl -sf "$POSTGREST_URL/" >/dev/null 2>&1 && break 2
      kill -0 "$rest" 2>/dev/null || break
      sleep 0.5
    done
    kill -0 "$rest" 2>/dev/null && break
    saiu=0
    wait "$rest" || saiu=$?
    echo "o PostgREST morreu ao subir (partida $vez de 3, saída $saiu)" | tee -a "$registro"
  done
else
  docker rm -f pgrst-grid >/dev/null 2>&1 || true
  docker run -d --name pgrst-grid --network host \
    -e PGRST_DB_URI -e PGRST_DB_SCHEMAS -e PGRST_DB_ANON_ROLE -e PGRST_SERVER_HOST \
    -e PGRST_SERVER_PORT -e PGRST_DB_POOL -e PGRST_JWT_SECRET "$POSTGREST_IMAGEM" >/dev/null
  for _ in $(seq 1 60); do
    curl -sf "$POSTGREST_URL/" >/dev/null 2>&1 && break
    sleep 0.5
  done
fi
curl -sf "$POSTGREST_URL/" >/dev/null || {
  echo "o PostgREST não subiu"
  if [ -n "${POSTGREST_BIN:-}" ]; then tail -20 "$registro"; else docker logs pgrst-grid 2>&1 | tail -20 || true; fi
  exit 1
}
# Com o PostgREST já no ar, como na produção: esta troca uma função `stable` por uma que
# escreve, e sem o `notify pgrst` dela o PostgREST a rodaria em transação só de leitura (o
# jogador sem N receberia 405; o `jogada.test.ts` pega).
P -f "$mig/grid-jogador-abrir.sql"
P -f "$mig/grid-combates.sql"
P -f "$mig/grid-encerrar.sql"
P -f "$mig/grid-dono.sql"
P -f "$mig/grid-nome-jogador.sql"
P -f "$mig/grid-aviso-encerrar.sql"
P -f "$mig/grid-balde.sql"
P -f "$mig/grid-orfas.sql"
P -f "$mig/grid-peca-origem.sql"
P -f "$mig/grid-eventos-teto.sql"
P -f "$mig/grid-refazer-peca.sql"
P -f "$mig/grid-pedido.sql"
P -f "$mig/grid-desenhos.sql"
# Depois do `grid-combates.sql`, que traz o teto antigo dos mapas.
P -f "$mig/grid-mapa-copia.sql"
P -f "$mig/grid-canal-do-mestre.sql"
# O dano da ficha é do site: pede o que o molde do site tem a mais.
P -f "$aqui/site_apoio.sql"
P -f "$mig/personagem-dano.sql"
# O PostgREST relê o esquema depois do aviso, e leva um instante: sem esperar pela última função, o primeiro
# teste a chama antes de ele a conhecer (`PGRST202`).
for _ in $(seq 1 60); do
  curl -s -X POST "$POSTGREST_URL/rpc/personagem_dano_na_mesa" -H 'Content-Type: application/json' -d '{"p_mesa":null,"p_personagem":null}' | grep -q PGRST202 || break
  sleep 0.5
done
# Duas imagens de um combate que não existe, uma delas de hoje: a varredura (`varredura.test.ts`) só leva a antiga.
P -c "insert into storage.objects (bucket_id, name, created_at)
  select 'grid-pecas', 'dddddddd-9999-0000-0000-000000000001/eeeeeeee-9999-0000-0000-00000000000' || n || '.webp',
         now() - make_interval(hours => 25 * (2 - n)) from generate_series(1, 2) n"

cd "$raiz/supabase/functions/mesa-intencao"
export TESTE_CHAVES="$("$DENO" run --allow-env --allow-read --allow-net teste_chaves.ts)"
echo "== a função, por dentro (o motor de $MESA_PKG)"
"$DENO" test --allow-net --allow-read --allow-env ${FUNCAO_TESTES:-.}

if [ "${FUNCAO_MONTADA:-0}" = "1" ]; then
  echo "== a função montada (WebAssembly embutido), como servidor"
  [ -n "${FUNCAO_PRONTA:-}" ] || (cd "$raiz" && cargo xtask mesa ${XTASK_MESA:---funcao} >/dev/null)
  dir="$raiz/target/mesa/funcao/supabase/functions/mesa-intencao"
  ( cd "$dir" && "$DENO" check index.ts )
  jwks="$(python3 -c 'import json,os; print(json.dumps(json.loads(os.environ["TESTE_CHAVES"])["jwks"]))' 2>/dev/null || python -c 'import json,os; print(json.dumps(json.loads(os.environ["TESTE_CHAVES"])["jwks"]))')"
  servico="$(python3 -c 'import json,os; print(json.loads(os.environ["TESTE_CHAVES"])["servico"])' 2>/dev/null || python -c 'import json,os; print(json.loads(os.environ["TESTE_CHAVES"])["servico"])')"
  # $1: a porta; $2: a chave do chão não visto; $3: a dos objetos; $4: a de cair e levantar-se; $5: a da Vida (vazia: desligada, como sem ela).
  subir() {
    ( cd "$dir" && SUPABASE_URL="https://teste.supabase.co" SUPABASE_JWKS="$jwks" \
        SUPABASE_SERVICE_ROLE_KEY="$servico" MESA_REST_URL="$POSTGREST_URL" MESA_PORTA="$1" MESA_CHAO="$2" MESA_OBJETOS="$3" MESA_CAIDO="$4" MESA_VIDA="$5" \
        MESA_ORIGENS="https://site.exemplo" MESA_JOGADOR=1 MESA_VARREDURA=1 \
        MESA_ARQUIVOS_URL="http://127.0.0.1:8789" exec "$DENO" run --allow-env --allow-net --allow-read index.ts \
        > "${TMPDIR:-/tmp}/mesa-montada-$1.log" 2>&1 ) &
    pids+=($!)
    for _ in $(seq 1 60); do
      curl -s -o /dev/null "http://127.0.0.1:$1/" && break
      sleep 0.5
    done
  }
  subir 8788 "" "" "" ""
  MESA_URL="http://127.0.0.1:8788" "$DENO" test --allow-net --allow-read --allow-env funcao.test.ts jogada.test.ts mapa.test.ts declarar.test.ts por_peca.test.ts varredura.test.ts pedido.test.ts chao.test.ts objetos.test.ts caido.test.ts vida.test.ts parede.test.ts
  # As chaves da produção de hoje: o chão ligado, e os objetos e o cair desligados.
  subir 8791 1 "" "" ""
  MESA_URL="http://127.0.0.1:8791" MESA_CHAO=1 "$DENO" test --allow-net --allow-read --allow-env chao.test.ts objetos.test.ts caido.test.ts
  subir 8790 1 1 "" ""
  MESA_URL="http://127.0.0.1:8790" MESA_CHAO=1 MESA_OBJETOS=1 "$DENO" test --allow-net --allow-read --allow-env chao.test.ts objetos.test.ts caido.test.ts
  # A de cair só se liga depois da dos objetos: a combinação sem ela não existe em produção.
  subir 8792 1 1 1 ""
  MESA_URL="http://127.0.0.1:8792" MESA_CHAO=1 MESA_OBJETOS=1 MESA_CAIDO=1 "$DENO" test --allow-net --allow-read --allow-env objetos.test.ts caido.test.ts
  # A da Vida, com a de cair, e os objetos como em produção: desligados.
  subir 8793 1 "" 1 1
  MESA_URL="http://127.0.0.1:8793" MESA_CHAO=1 MESA_CAIDO=1 MESA_VIDA=1 "$DENO" test --allow-net --allow-read --allow-env caido.test.ts vida.test.ts dano.test.ts
fi
echo "funcao.sh: tudo passou"
