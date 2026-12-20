// A prova real da função da mesa no projeto do Supabase, com contas de teste
// (R28 e R34): cria uma mesa de teste, abre um combate, passa a partida do
// Mestre pela função, confere o que cada conta enxerga e APAGA a mesa no fim
// (o `on delete cascade` leva mapa, combate, eventos, bases e peças).
//
//   node tools/mesa-banco/prova-real.mjs --url https://<ref>.supabase.co --chave <chave publicável> \
//        --mestre <arquivo do token> --jogador <arquivo do token> [--admin <arquivo do token>]
//
// Os arquivos de token vêm do `token.mjs`, rodado pelo dono de cada conta. Este
// script não pede nem guarda senha, e não imprime token. Sai com 1 se alguma
// conferência falhar (depois de apagar a mesa).

import { readFileSync } from "node:fs";
import { dirname, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { lerPasso, PASSOS_DO_MESTRE, textoDesfazer } from "./passos.mjs";

const aqui = dirname(fileURLToPath(import.meta.url));
const args = Object.fromEntries(
  process.argv.slice(2).reduce((acc, v, i, a) => (v.startsWith("--") ? [...acc, [v.slice(2), a[i + 1]]] : acc), []),
);
for (const k of ["url", "chave", "mestre", "jogador"]) {
  if (!args[k]) {
    console.error("uso: --url <url> --chave <chave publicável> --mestre <token> --jogador <token> [--admin <token>] [--regiao <região da função>]");
    process.exit(2);
  }
}
const url = args.url.replace(/\/$/, "");
const pastaFixtures = resolve(aqui, "../../crates/centelha-grid/tests/fixtures/mesa");
const lerToken = (arquivo) => JSON.parse(readFileSync(arquivo, "utf8"));
const contas = { mestre: lerToken(args.mestre), jogador: lerToken(args.jogador), admin: args.admin ? lerToken(args.admin) : null };
const T = { mestre: contas.mestre.access_token, jogador: contas.jogador.access_token, admin: contas.admin?.access_token ?? null };
// O usuário do Mestre vem do arquivo do `token.mjs` (o payload do JWT é base64url, que `atob` não lê).
const idDoMestre = contas.mestre.user_id;
if (!T.mestre || !T.jogador || !idDoMestre) {
  console.error("o arquivo do token do Mestre ou do jogador está sem access_token ou user_id: rode o token.mjs de novo");
  process.exit(2);
}

const falhas = [];
const tempos = [];
function conferir(ok, texto) {
  console.log(`${ok ? "ok    " : "FALHOU"} ${texto}`);
  if (!ok) falhas.push(texto);
}

async function rest(quem, caminho, init = {}) {
  const r = await fetch(`${url}/rest/v1${caminho}`, {
    ...init,
    headers: {
      apikey: args.chave,
      authorization: `Bearer ${T[quem]}`,
      "content-type": "application/json",
      prefer: "return=representation",
      ...(init.headers ?? {}),
    },
  });
  const t = await r.text();
  let corpo = null;
  try {
    corpo = t === "" ? null : JSON.parse(t);
  } catch {
    corpo = t.slice(0, 200);
  }
  return { status: r.status, corpo };
}
const rpc = (quem, nome, corpo) => rest(quem, `/rpc/${nome}`, { method: "POST", body: JSON.stringify(corpo) });

async function funcao(quem, params, corpo) {
  const inicio = performance.now();
  const r = await fetch(`${url}/functions/v1/mesa-intencao?${new URLSearchParams(params)}`, {
    method: "POST",
    headers: {
      apikey: args.chave,
      ...(quem ? { authorization: `Bearer ${T[quem]}` } : {}),
      ...(args.regiao ? { "x-region": args.regiao } : {}),
    },
    body: corpo,
  });
  const ms = performance.now() - inicio;
  tempos.push({ acao: params.acao, ms, regiao: r.headers.get("x-sb-edge-region") });
  const t = await r.text();
  let json = null;
  try {
    json = JSON.parse(t);
  } catch { /* corpo que não é JSON */ }
  return { status: r.status, corpo: json ?? t.slice(0, 200) };
}

/** O valor com as chaves em ordem, para comparar JSON sem depender da ordem. */
function canonico(v) {
  if (Array.isArray(v)) return v.map(canonico);
  if (v && typeof v === "object") return Object.fromEntries(Object.keys(v).sort().map((k) => [k, canonico(v[k])]));
  return v;
}

let mesa = null;let combate = null;
let ultimo = 0;
try {
  // ---- a mesa de teste, com o Mestre e o jogador
  const criada = await rpc("mestre", "criar_mesa", { p_nome: "PROVA grid (apagar)", p_descricao: "mesa de teste da prova real; apagada no fim" });
  conferir(criada.status === 200 && criada.corpo?.id, `o Mestre cria a mesa de teste (${criada.status})`);
  mesa = criada.corpo.id;
  const entrou = await rpc("jogador", "entrar_na_mesa", { p_codigo: criada.corpo.codigo_convite });
  conferir(entrou.status === 200, `o jogador de teste entra na mesa pelo código (${entrou.status})`);

  // ---- o mapa e o combate
  const mapaTexto = readFileSync(`${pastaFixtures}/mapa.json`, "utf8");
  const mapa = await rest("mestre", "/grid_mapa", {
    method: "POST",
    body: JSON.stringify({ mesa_id: mesa, nome: "sala da prova", texto: mapaTexto, criado_por: idDoMestre }),
  });
  conferir(mapa.status === 201, `o Mestre põe o mapa (${mapa.status})`);
  const jMapa = await rest("jogador", "/grid_mapa?select=id");
  conferir(jMapa.status === 200 && jMapa.corpo.length === 0, "o jogador não lê o mapa (a RLS esconde)");

  const aberto = await funcao("mestre", { acao: "novo_combate", mesa, mapa: mapa.corpo[0].id, sistema: "pgr" });
  conferir(aberto.status === 201 && aberto.corpo.combate, `a função abre o combate (${aberto.status})`);
  combate = aberto.corpo.combate;

  // ---- a partida do Mestre pela função
  let primeiro = null;
  for (const passo of PASSOS_DO_MESTRE) {
    const texto = passo.desfazer_ultimo ? textoDesfazer(ultimo) : lerPasso(pastaFixtures, passo.arquivo).texto;
    const id = crypto.randomUUID();
    const r = await funcao("mestre", { acao: "intencao", combate, id }, texto);
    const ok = r.status === 200 && Array.isArray(r.corpo.eventos);
    conferir(ok, `passo "${passo.nome}": ${r.status} ${ok ? `seq ${r.corpo.seq}` : JSON.stringify(r.corpo)}`);
    if (ok) ultimo = r.corpo.seq;
    if (!primeiro && ok) primeiro = { id, texto, resposta: r.corpo };
  }
  // A repetição da rede devolve os mesmos eventos e não grava.
  const rep = await funcao("mestre", { acao: "intencao", combate, id: primeiro.id }, primeiro.texto);
  // Os eventos voltam do banco em jsonb, que não guarda a ordem das chaves: compara o valor, não o texto.
  const mesmoValor = (a, b) => JSON.stringify(canonico(a)) === JSON.stringify(canonico(b));
  const repetiu = rep.status === 200 && mesmoValor(rep.corpo.eventos, primeiro.resposta.eventos);
  conferir(repetiu, "a repetição do primeiro passo devolve os mesmos eventos");
  if (repetiu) console.log(`       (texto idêntico ao original: ${JSON.stringify(rep.corpo.eventos) === JSON.stringify(primeiro.resposta.eventos)})`);
  if (!repetiu) console.log(`       repetição: ${rep.status} ${JSON.stringify(rep.corpo).slice(0, 400)}\n       original:  ${JSON.stringify(primeiro.resposta.eventos).slice(0, 400)}`);

  // ---- o que o Mestre lê
  const v = await rpc("mestre", "grid_visao_atual", { p_combate: combate });
  conferir(v.status === 200 && v.corpo.combate.seq === ultimo && /^[0-9a-f]{16}$/.test(v.corpo.hash), `grid_visao_atual: seq ${v.corpo?.combate?.seq}, hash ${v.corpo?.hash}`);
  const e = await rpc("mestre", "grid_eventos_desde", { p_combate: combate, p_seq: 0 });
  conferir(e.status === 200 && e.corpo.eventos.length === ultimo && !e.corpo.mais, `grid_eventos_desde: ${e.corpo?.eventos?.length} eventos`);
  const peca = await rest("mestre", "/grid_peca", { method: "POST", body: JSON.stringify({ combate_id: combate, peca: 1, nome: "Peça de teste" }) });
  conferir(peca.status === 201, `o Mestre dá nome à peça (${peca.status})`);

  // ---- o que as outras contas NÃO enxergam
  const inexistente = await rpc("mestre", "grid_visao_atual", { p_combate: crypto.randomUUID() });
  for (const quem of ["jogador", ...(T.admin ? ["admin"] : [])]) {
    const rotulo = quem === "admin" ? "a conta de administrador" : "o jogador";
    const visao = await rpc(quem, "grid_visao_atual", { p_combate: combate });
    conferir(visao.status !== 200 && JSON.stringify(visao.corpo) === JSON.stringify(inexistente.corpo), `${rotulo}: grid_visao_atual dá o mesmo erro do combate que não existe (${visao.status})`);
    const ev = await rpc(quem, "grid_eventos_desde", { p_combate: combate, p_seq: 0 });
    conferir(ev.status !== 200, `${rotulo}: grid_eventos_desde recusa (${ev.status})`);
    for (const tabela of ["grid_evento", "grid_base", "grid_combate", "grid_intencao"]) {
      const d = await rest(quem, `/${tabela}?select=*`);
      conferir(d.status !== 200, `${rotulo}: a tabela ${tabela} não se lê direto (${d.status})`);
    }
    const pecas = await rest(quem, "/grid_peca?select=nome");
    conferir(pecas.status === 200 && pecas.corpo.length === 0, `${rotulo}: não lê o nome das peças`);
    const anexo = await rpc(quem, "grid_anexar_eventos", { p_combate: combate, p_esperado: ultimo, p_autor: "00000000-0000-0000-0000-000000000000", p_intencao: crypto.randomUUID(), p_eventos: [], p_instantaneo: "AQID", p_hash: "0123456789abcdef", p_base: false });
    conferir(anexo.status !== 200, `${rotulo}: grid_anexar_eventos não executa (${anexo.status})`);
    const i = await funcao(quem, { acao: "intencao", combate, id: crypto.randomUUID() }, textoDesfazer(1));
    conferir(i.status === 404 && i.corpo.erro === "combate_inexistente", `${rotulo}: a função responde 404 combate_inexistente (${i.status})`);
    const n = await funcao(quem, { acao: "novo_combate", mesa, mapa: mapa.corpo[0].id, sistema: "pgr" });
    conferir(n.status === 404 && n.corpo.erro === "mapa_inexistente", `${rotulo}: não abre combate nesta mesa (${n.status})`);
  }
  const sem = await funcao(null, { acao: "intencao", combate, id: crypto.randomUUID() }, "{}");
  conferir(sem.status === 401, `sem JWT a função recusa (${sem.status})`);
} catch (erro) {
  conferir(false, `a prova parou: ${erro?.stack ?? erro}`);
} finally {
  // ---- apaga a mesa de teste (o cascade leva o resto)
  if (mesa) {
    let apagada = false;
    try {
      const d = await rest("mestre", `/mesas?id=eq.${mesa}`, { method: "DELETE" });
      apagada = d.status === 200 && d.corpo?.length === 1;
      conferir(apagada, `a mesa de teste é apagada (${d.status})`);
      // Confere o que o Mestre ainda enxerga (a RLS esconde o que não é dele, então isto
      // não substitui a contagem de leitura das seis tabelas: veja o LEIA-ME).
      const resto = await rest("mestre", `/mesas?id=eq.${mesa}&select=id`);
      conferir(resto.status === 200 && resto.corpo.length === 0, "a mesa não existe mais");
      const mapas = await rest("mestre", `/grid_mapa?mesa_id=eq.${mesa}&select=id`);
      conferir(mapas.status === 200 && mapas.corpo.length === 0, "o mapa foi junto");
      if (combate) {
        const visao = await rpc("mestre", "grid_visao_atual", { p_combate: combate });
        const inexistente = await rpc("mestre", "grid_visao_atual", { p_combate: crypto.randomUUID() });
        conferir(
          visao.status !== 200 && JSON.stringify(visao.corpo) === JSON.stringify(inexistente.corpo),
          `o combate não existe mais: grid_visao_atual dá o mesmo erro do combate que nunca existiu (${visao.status})`,
        );
        const pecas = await rest("mestre", `/grid_peca?combate_id=eq.${combate}&select=peca`);
        conferir(pecas.status === 200 && pecas.corpo.length === 0, "as peças do combate foram junto");
      }
    } catch (e) {
      conferir(false, `a conferência da exclusão parou: ${e?.message ?? e}`);
    }
    if (apagada) {
      console.log(`mesa apagada: ${mesa} (combate ${combate ?? "nenhum"}). Confira com a consulta de leitura do LEIA-ME que as seis tabelas grid_ não têm mais linha dela.`);
    } else {
      console.error(`\n!!! ATENÇÃO: a mesa de teste NÃO foi apagada. Apague à mão (o cascade leva o resto):`);
      console.error(`!!!   mesa ${mesa}${combate ? `, combate ${combate}` : ""}`);
      console.error(`!!!   (o Mestre de teste a apaga em Minhas mesas, ou: DELETE /rest/v1/mesas?id=eq.${mesa} com o token do Mestre)`);
    }
  }
}

// ---- os tempos
const por = (acao) => tempos.filter((t) => t.acao === acao).map((t) => t.ms).sort((a, b) => a - b);
const pct = (v, p) => (v.length ? v[Math.min(v.length - 1, Math.floor(p * v.length))] : NaN).toFixed(0);
const intencoes = por("intencao");
console.log(`tempos (ms, do navegador deste computador até a função e de volta): ${tempos.map((t) => `${t.acao} ${t.ms.toFixed(0)}`).join(", ")}`);
console.log(`intencao: ${intencoes.length} chamadas, mediana ${pct(intencoes, 0.5)}, p95 ${pct(intencoes, 0.95)}, primeira chamada (a frio) ${tempos[0] ? tempos[0].ms.toFixed(0) : "?"}; região da função: ${[...new Set(tempos.map((t) => t.regiao))].join(", ")}`);
console.log(falhas.length ? `\n${falhas.length} conferência(s) falharam` : "\ntodas as conferências passaram");
process.exit(falhas.length ? 1 : 0);
