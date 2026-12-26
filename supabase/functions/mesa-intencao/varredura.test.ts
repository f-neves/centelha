// A varredura das imagens órfãs (`varredura.ts`): o banco de verdade diz quais, e um serviço de arquivos de mentira
// recebe o pedido. O `funcao.sh` deixa duas imagens de um combate que não existe: uma de ontem e uma de hoje.

import { criarBanco } from "./banco.ts";
import {
  assert,
  assertEquals,
  chamar,
  criarDeps,
  JWT_SERVICO,
  jwtUsuario,
  MESA_URL,
  novaMesa,
  REST,
  servir,
  U,
} from "./teste_apoio.ts";
import { varrer, varrerSemFalhar } from "./varredura.ts";

const dentro = { ignore: !!MESA_URL };
const ANTIGA = "dddddddd-9999-0000-0000-000000000001/eeeeeeee-9999-0000-0000-000000000001.webp";
const banco = criarBanco({ urlRest: REST, chave: JWT_SERVICO });

interface Pedido {
  metodo: string;
  caminho: string;
  apikey: string | null;
  autorizacao: string | null;
  corpo: string;
}

/** O serviço de arquivos de mentira: guarda os pedidos e responde o que apagou, ou o `status`. */
function arquivos(status = 200) {
  const pedidos: Pedido[] = [];
  const responder = async (req: Request) => {
    const corpo = await req.text();
    pedidos.push({
      metodo: req.method,
      caminho: new URL(req.url).pathname,
      apikey: req.headers.get("apikey"),
      autorizacao: req.headers.get("authorization"),
      corpo,
    });
    if (status !== 200) return new Response("{}", { status });
    return Response.json(JSON.parse(corpo).prefixes.map((name: string) => ({ name })));
  };
  return { pedidos, responder, fetch: ((url, init) => responder(new Request(url, init))) as typeof fetch };
}

Deno.test("a varredura pede ao serviço de arquivos que apague só o que o banco diz", dentro, async () => {
  const a = arquivos();
  const saiu = await varrer({ banco, urlArquivos: "https://x/storage/v1", chave: "sb_secret_x", fetch: a.fetch });
  assertEquals(saiu, 1);
  assertEquals(a.pedidos, [{
    metodo: "DELETE",
    caminho: "/storage/v1/object/grid-pecas",
    apikey: "sb_secret_x",
    autorizacao: null,
    corpo: JSON.stringify({ prefixes: [ANTIGA] }),
  }]);
});

Deno.test("sem órfã não há pedido, e o nome fora da forma não sai", dentro, async () => {
  const a = arquivos();
  const com = (nomes: string[]) =>
    varrer({ banco: { imagensOrfas: () => Promise.resolve(nomes) }, urlArquivos: "https://x", chave: "k", fetch: a.fetch });
  assertEquals(await com([]), 0);
  assertEquals(await com(["", "solta.webp", `${ANTIGA}/`, `../${ANTIGA}`, ANTIGA.replace("webp", "png"), ANTIGA.slice(0, 36)]), 0);
  assertEquals(a.pedidos, []);
  assertEquals(await com(["solta.webp", ANTIGA]), 1);
  assertEquals(JSON.parse(a.pedidos[0].corpo), { prefixes: [ANTIGA] });
});

Deno.test("a falha do banco ou do serviço vai só para o log, sem nome de arquivo", dentro, async () => {
  const linhas: string[] = [];
  const antes = console.error;
  console.error = (m: string) => linhas.push(m);
  try {
    const o = { banco, urlArquivos: "https://x", chave: "k" };
    await varrerSemFalhar({ ...o, fetch: arquivos(503).fetch });
    await varrerSemFalhar({ ...o, fetch: () => Promise.reject(new Error("rede")) });
    await varrerSemFalhar({ ...o, banco: { imagensOrfas: () => Promise.reject(new Error("banco")) } });
  } finally {
    console.error = antes;
  }
  assertEquals(linhas, ["arquivos 503", "rede", "banco"].map((m) => `mesa-intencao: varredura falhou (${m})`));
});

Deno.test("só o combate que abre chama a varredura", dentro, async () => {
  let vezes = 0;
  const s = servir({ ...criarDeps(), depoisDoCombateNovo: () => vezes++ });
  try {
    const jwt = await jwtUsuario(U.mestre);
    const { mesa, mapa } = await novaMesa();
    const ok = await chamar(s.url, jwt, { acao: "novo_combate", mesa, mapa, sistema: "pgr" });
    assertEquals([ok.status, vezes], [201, 1]);
    const recusado = await chamar(s.url, jwt, { acao: "novo_combate", mesa, mapa, sistema: "xx" });
    const outro = await chamar(s.url, jwt, { acao: "aparencia", combate: ok.corpo.combate, peca: "1" }, "{}");
    assert(recusado.status === 400 && outro.status >= 400 && vezes === 1, `${recusado.status} ${outro.status} ${vezes}`);
  } finally {
    await s.parar();
  }
});

// A função montada, com `MESA_VARREDURA=1` e o serviço de arquivos na porta 8789 (`funcao.sh`).
Deno.test("a função montada varre depois de abrir o combate", { ignore: !MESA_URL }, async () => {
  const a = arquivos();
  let chegou = () => {};
  const pedido = new Promise<void>((r) => chegou = r);
  const servico = Deno.serve({ port: 8789, hostname: "127.0.0.1", onListen: () => {} }, async (req) => {
    const r = await a.responder(req);
    chegou();
    return r;
  });
  let prazo = 0;
  try {
    const { mesa, mapa } = await novaMesa();
    const r = await chamar(MESA_URL!, await jwtUsuario(U.mestre), { acao: "novo_combate", mesa, mapa, sistema: "pgr" });
    assertEquals(r.status, 201);
    await Promise.race([pedido, new Promise((_, nao) => prazo = setTimeout(() => nao(new Error("não varreu")), 10_000))]);
    assertEquals([a.pedidos[0].metodo, a.pedidos[0].caminho], ["DELETE", "/object/grid-pecas"]);
    assertEquals(JSON.parse(a.pedidos[0].corpo), { prefixes: [ANTIGA] });
  } finally {
    clearTimeout(prazo);
    await servico.shutdown();
  }
});
