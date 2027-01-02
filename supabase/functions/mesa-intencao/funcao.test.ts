// A função `mesa-intencao` de ponta a ponta, contra o Postgres de teste com as
// tabelas e as funções de `grid-mesa.sql`, por trás de um PostgREST de verdade:
// o `banco.ts` real, as conversões de base64 e as concessões por papel entram
// na prova. O motor é o WebAssembly de `cargo xtask mesa`.
//
// A partida das fixtures da mesa (`crates/centelha-grid/tests/fixtures/mesa/`)
// passa pela função, e cada resposta, o hash e o instantâneo do banco têm de
// ser os das fixtures, byte a byte. Os passos de `jogador:N` não passam pelo
// HTTP (a função só aceita o Mestre até a frente 3): entram pelo núcleo com o
// papel do motor, gravados em nome do Mestre.

import { lerPasso, PASSOS_DO_MESTRE, textoDesfazer } from "../../../tools/mesa-banco/passos.mjs";
import { criarHandler } from "./http.ts";
import { intencao, novoCombate, PADRAO } from "./nucleo.ts";
import type { Banco } from "./tipos.ts";
import {
  assert,
  assertEquals,
  bases,
  chamar,
  contar,
  criarDeps,
  estado,
  jwtUsuario,
  lerFixture,
  MESA_URL,
  novaMesa,
  REST,
  rest,
  restOk,
  rpcComo,
  servir,
  U,
  porComo,
} from "./teste_apoio.ts";

/** Uma intenção `virar` para a peça, numa de quatro direções (a seguinte a cada índice, para nunca repetir a de antes). */
function virar(peca: number, i: number): string {
  const direcoes = [[-1, 1], [0, 1], [-1, 0], [0, -1]];
  return JSON.stringify({ v: 1, tipo: "virar", peca, direcao: direcoes[i % direcoes.length] });
}

const GRANDE = !!MESA_URL; // com a função montada rodando fora, os testes que precisam trocar peças dela pulam
const dentro = { ignore: GRANDE };

const PASSOS = [...Deno.readDirSync(new URL("cenario/", new URL("../../../crates/centelha-grid/tests/fixtures/mesa/", import.meta.url)))]
  .map((e) => e.name).filter((n) => n.endsWith(".json")).sort();

interface Ambiente {
  url: string;
  deps: ReturnType<typeof criarDeps>;
  jwt: string;
  parar: () => Promise<void>;
}

async function ambiente(config = {}, banco?: Banco): Promise<Ambiente> {
  const deps = criarDeps(config, banco);
  const s = servir(deps);
  return { url: s.url, deps, jwt: await jwtUsuario(U.mestre), parar: s.parar };
}

async function abrir(a: Ambiente, sistema = "pgr") {
  const { mesa, mapa } = await novaMesa();
  const r = await chamar(a.url, a.jwt, { acao: "novo_combate", mesa, mapa, sistema });
  assertEquals(r.status, 201, JSON.stringify(r.corpo));
  return { mesa, mapa, combate: r.corpo.combate as string, hash: r.corpo.hash as string };
}

/** Roda os passos do cenário até o `ate` (inclusive) pela função; confere cada resposta. */
async function cenario(a: Ambiente, ate: number): Promise<string> {
  let combate = "";
  for (const nome of PASSOS) {
    const n = Number(nome.slice(0, 2));
    if (n > ate) break;
    const d = lerFixture(`cenario/${nome}`);
    if (d.chamada === "novo_combate") {
      const r = await abrir(a, d.sistema);
      combate = r.combate;
      const e = await estado(combate);
      assertEquals(e.hash, d.resposta.hash, nome);
      assertEquals(e.instantaneo, d.resposta.instantaneo, nome);
      continue;
    }
    if (d.chamada !== "intencao" && d.chamada !== "desfazer") continue;
    const antes = await estado(combate);
    const texto = JSON.stringify(d.intencao);
    const id = crypto.randomUUID();
    let resp: { status: number; corpo: any };
    if (d.papel === "mestre") {
      resp = await chamar(a.url, a.jwt, { acao: "intencao", combate, id }, texto);
    } else {
      // O jogador não entra pela função: o núcleo roda o motor com o papel dele.
      resp = await intencao(a.deps.nucleo, U.mestre, { combate, id, texto }, d.papel).then((r) => ({
        status: r.status,
        corpo: r.corpo,
      }));
    }
    assertEquals(resp.status, 200, `${nome}: ${JSON.stringify(resp.corpo)}`);
    const depois = await estado(combate);
    if (d.resposta.recusa !== undefined) {
      assertEquals(resp.corpo, d.resposta, nome);
      assertEquals(depois, antes, `${nome}: a recusa não grava`);
    } else {
      assertEquals(resp.corpo.eventos, d.resposta.eventos, nome);
      assertEquals(resp.corpo.hash, d.resposta.hash, nome);
      assertEquals(depois.hash, d.resposta.hash, nome);
      assertEquals(depois.instantaneo, d.resposta.instantaneo, `${nome}: o instantâneo gravado`);
      assertEquals(depois.seq, d.resposta.eventos.at(-1).seq, nome);
      assertEquals(resp.corpo.seq, depois.seq, nome);
    }
  }
  return combate;
}

Deno.test("a partida INTEIRA das fixtures, até o último passo, passa pela função: o próximo evento que o banco não aceitar quebra aqui", async () => {
  const a = await ambiente();
  try {
    const combate = await cenario(a, 99);
    const ultimo = PASSOS.at(-1)!;
    const f = lerFixture(`cenario/${ultimo}`);
    assert(Number(ultimo.slice(0, 2)) >= 40, "o cenário das fixtures tem pelo menos 41 passos");
    // O que o banco guarda depois do cenário todo é o estado do último passo com resposta de evento.
    const e = await estado(combate);
    assert(e.seq >= 1 && f !== undefined);
    const tipos = (await restOk(`/grid_evento?combate_id=eq.${combate}&select=evento&order=seq`) as any[])
      .map((x) => x.evento.v);
    assert(tipos.includes(2), "a partida tem eventos de versão 2 (esconder e aliar)");
  } finally {
    await a.parar();
  }
});

Deno.test("a partida das fixtures passa pela função, byte a byte", async () => {
  const a = await ambiente();
  try {
    const combate = await cenario(a, 19);
    // Os eventos gravados são os da partida, em ordem: 1 a 12.
    const gravados = await restOk(`/grid_evento?combate_id=eq.${combate}&select=seq,evento&order=seq`) as any[];
    assertEquals(gravados.map((e) => e.seq), [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12]);
    assertEquals(gravados.map((e) => e.evento.tipo), [
      "porta", "colocada", "colocada", "colocada", "movida", "porta", "entrada", "ordem", "ordem", "tick", "desfeito", "tick",
    ]);
    // O fechamento do Tick grava um base; desfazer o apaga, e o seguinte grava outro.
    assertEquals(await bases(combate), [12, 0]);
  } finally {
    await a.parar();
  }
});

Deno.test("o desfazer desce do base mais novo ao mais antigo (base_antiga)", async () => {
  const a = await ambiente();
  try {
    const combate = await cenario(a, 17);
    assertEquals(await bases(combate), [10, 0]); // o do fechamento do Tick, e o do começo
    // O base mais novo (seq 10) é o do próprio fechamento: o motor pede um mais velho.
    const d = lerFixture("cenario/18-desfazer-o-fechamento.json");
    const r = await chamar(a.url, a.jwt, {
      acao: "intencao",
      combate,
      id: crypto.randomUUID(),
    }, JSON.stringify(d.intencao));
    assertEquals(r.status, 200);
    assertEquals(r.corpo.eventos, d.resposta.eventos);
    assertEquals(r.corpo.hash, d.resposta.hash);
    assertEquals(await bases(combate), [0], "desfazer apaga o base do evento desfeito");
    assertEquals((await estado(combate)).instantaneo, d.resposta.instantaneo);
  } finally {
    await a.parar();
  }
});

/** O texto é uma das intenções que vão pelo histórico (pelo `tipo`, como a função decide a chamada)? */
function eDaVolta(texto: string): boolean {
  try {
    return ["desfazer", "restaurar", "desfazer_peca", "refazer_peca"].includes(JSON.parse(texto)?.tipo);
  } catch {
    return false;
  }
}

/** As recusas de leitura de `chamada`, passadas pela função (Mestre) ou pelo núcleo (jogador); devolve quantas. */
async function recusas(a: Ambiente, combate: string, chamada: string, desfazer: boolean): Promise<number> {
  const dir = new URL("recusas/", new URL("../../../crates/centelha-grid/tests/fixtures/mesa/", import.meta.url));
  let n = 0;
  for (const e of Deno.readDirSync(dir)) {
    const d = lerFixture(`recusas/${e.name}`);
    if (d.chamada !== chamada || d.intencao_texto === undefined) continue;
    // A função manda essas quatro para o `desfazer` do motor e as outras para o `intencao`.
    if (eDaVolta(d.intencao_texto) !== desfazer) continue;
    const texto = d.intencao_texto + " ".repeat(d.espacos_no_fim ?? 0);
    let resp: { status: number; corpo: any };
    if (d.papel === "mestre") {
      resp = await chamar(a.url, a.jwt, { acao: "intencao", combate, id: crypto.randomUUID() }, texto);
      if (resp.status === 413) {
        assertEquals(resp.corpo, { erro: "intencao_grande" }, e.name); // acima do teto: a função corta antes do motor
        n++;
        continue;
      }
    } else {
      const r = await intencao(a.deps.nucleo, U.mestre, { combate, id: crypto.randomUUID(), texto }, d.papel);
      resp = { status: r.status, corpo: r.corpo };
    }
    assertEquals(resp.status, 200, e.name);
    if (d.resposta.recusa === "base_antiga") {
      // É a resposta do motor a um base só: a função desce até o 0, onde a peça nunca existiu.
      assertEquals(resp.corpo.recusa, "peca_desconhecida", e.name);
    } else {
      assertEquals(resp.corpo, d.resposta, e.name);
    }
    n++;
  }
  return n;
}

Deno.test("as recusas de leitura voltam como o motor as dá, e nenhuma grava", async () => {
  const a = await ambiente();
  try {
    // A chamada intencao: contra o estado do passo 04 do cenário.
    const c4 = await cenario(a, 4);
    const antes = await estado(c4);
    const n = await recusas(a, c4, "intencao", false);
    assert(n >= 20, `foram ${n} recusas da intenção`);
    assertEquals(await estado(c4), antes);
    // A chamada desfazer: contra o estado do passo 17 (o Tick fechado).
    const c17 = await cenario(a, 17);
    const antes17 = await estado(c17);
    const m = await recusas(a, c17, "desfazer", true);
    assert(m >= 2, `foram ${m} recusas do desfazer`);
    assertEquals(await estado(c17), antes17);
    assertEquals(await bases(c17), [10, 0]);
  } finally {
    await a.parar();
  }
});

Deno.test("a sequência da prova real (só os passos do Mestre) dá evento em todos os passos", async () => {
  const a = await ambiente();
  try {
    const { combate } = await abrir(a);
    const pasta = decodeURIComponent(new URL("../../../crates/centelha-grid/tests/fixtures/mesa", import.meta.url).pathname)
      .replace(/^\/([A-Za-z]:)/, "$1");
    let ultimo = 0;
    for (const passo of PASSOS_DO_MESTRE) {
      let texto: string;
      if (passo.desfazer_ultimo) {
        texto = textoDesfazer(ultimo);
      } else {
        const p = lerPasso(pasta, passo.arquivo!);
        assertEquals(p.papel, "mestre", passo.nome);
        texto = p.texto;
      }
      const r = await chamar(a.url, a.jwt, { acao: "intencao", combate, id: crypto.randomUUID() }, texto);
      assertEquals(r.status, 200, `${passo.nome}: ${JSON.stringify(r.corpo)}`);
      assert(Array.isArray(r.corpo.eventos), `${passo.nome}: ${JSON.stringify(r.corpo)}`);
      ultimo = r.corpo.seq;
    }
    assertEquals((await estado(combate)).seq, ultimo);
  } finally {
    await a.parar();
  }
});

Deno.test("a mesma intenção repetida devolve o mesmo resultado, mesmo depois de o estado mudar", async () => {
  const a = await ambiente();
  try {
    const combate = await cenario(a, 4);
    const id = crypto.randomUUID();
    const mover = virar(1, 0);
    const primeira = await chamar(a.url, a.jwt, { acao: "intencao", combate, id }, mover);
    assertEquals(primeira.status, 200);
    assert(primeira.corpo.eventos, JSON.stringify(primeira.corpo));
    // Outra intenção muda o estado (a peça 1 sai do mapa)...
    const tirar = await chamar(a.url, a.jwt, { acao: "intencao", combate, id: crypto.randomUUID() },
      JSON.stringify({ v: 1, tipo: "tirar", peca: 1 }));
    assertEquals(tirar.status, 200);
    const antes = await estado(combate);
    // ... e a repetição da primeira (a resposta se perdeu) volta igual, sem recusa e sem gravar.
    const repetida = await chamar(a.url, a.jwt, { acao: "intencao", combate, id }, mover);
    assertEquals(repetida.status, 200);
    assertEquals(repetida.corpo.eventos, primeira.corpo.eventos);
    assertEquals(repetida.corpo.hash, primeira.corpo.hash);
    assertEquals(repetida.corpo.seq, primeira.corpo.seq);
    assertEquals(await estado(combate), antes);
    assertEquals(await contar("grid_evento", combate), 4 + 2);
  } finally {
    await a.parar();
  }
});

Deno.test("quem não é o Mestre do combate não abre, não lê e não grava: sempre o mesmo 404", async () => {
  const a = await ambiente();
  try {
    const { mesa, mapa, combate } = await abrir(a);
    const virar = JSON.stringify({ v: 1, tipo: "tirar", peca: 1 });
    const alheios = [U.mestre2, U.jogador, U.fora, "aaaaaaaa-0000-0000-0000-0000000000ff"];
    for (const quem of alheios) {
      const jwt = await jwtUsuario(quem);
      const r = await chamar(a.url, jwt, { acao: "intencao", combate, id: crypto.randomUUID() }, virar);
      assertEquals([r.status, r.corpo], [404, { erro: "combate_inexistente" }], quem);
      // (O segundo Mestre da mesa pode abrir o PRÓPRIO combate: só os que não são Mestre da mesa recebem 404.)
      if (quem === U.mestre2) continue;
      const n = await chamar(a.url, jwt, { acao: "novo_combate", mesa, mapa, sistema: "pgr" });
      assertEquals([n.status, n.corpo], [404, { erro: "mapa_inexistente" }], quem);
    }
    // O combate que não existe dá a mesma resposta.
    const x = await chamar(a.url, a.jwt, { acao: "intencao", combate: crypto.randomUUID(), id: crypto.randomUUID() }, virar);
    assertEquals([x.status, x.corpo], [404, { erro: "combate_inexistente" }]);
    // Mapa de outra mesa não abre combate.
    const outra = await novaMesa();
    const m = await chamar(a.url, a.jwt, { acao: "novo_combate", mesa, mapa: outra.mapa, sistema: "pgr" });
    assertEquals([m.status, m.corpo], [404, { erro: "mapa_inexistente" }]);
    assertEquals(await contar("grid_evento", combate), 0);
  } finally {
    await a.parar();
  }
});

Deno.test("os combates da mesa: o Mestre mostra, o jogador lista, e a mesa cheia recusa com o código dela", dentro, async () => {
  const a = await ambiente();
  try {
    const { mesa, mapa, combate } = await abrir(a);
    const lista = async (quem: string) => await rpcComo(quem, "grid_combates_da_mesa", { p_mesa: mesa });
    assertEquals(await lista(U.jogador), { status: 200, corpo: [] });
    const mostrado = await rpcComo(U.mestre, "grid_mostrar_combate", { p_combate: combate, p_nome: "A ponte" });
    assertEquals([mostrado.status, mostrado.corpo.nome], [200, "A ponte"]);
    assertEquals(await lista(U.jogador), { status: 200, corpo: [{ id: combate, nome: "A ponte", desde: mostrado.corpo.desde, encerrado: false }] });
    const doMestre = await rpcComo(U.mestre, "grid_combates_do_mestre", { p_mesa: mesa });
    assertEquals(doMestre.corpo.map((c: any) => [c.id, c.mapa.id, c.meu]), [[combate, mapa, true]]);
    for (const [quem, nome] of [[U.fora, "grid_combates_da_mesa"], [U.jogador, "grid_combates_do_mestre"]]) {
      assertEquals((await rpcComo(quem, nome, { p_mesa: mesa })).corpo.code, "P0002", nome);
    }

    // Faltando um lugar: o combate 100 abre, o 101 não. O mesmo com os 200 mapas, direto pelo PostgREST.
    const outros = Array.from({ length: 98 }, () => ({
      mesa_id: mesa, mapa_id: mapa, sistema: "pgr", mestre_id: U.mestre, instantaneo: "\\x01", hash: "0123456789abcdef",
    }));
    await restOk("/grid_combate", { method: "POST", body: JSON.stringify(outros) });
    const abre = async () => await chamar(a.url, a.jwt, { acao: "novo_combate", mesa, mapa, sistema: "pgr" });
    assertEquals((await abre()).status, 201);
    const cheia = await abre();
    assertEquals([cheia.status, cheia.corpo], [413, { erro: "combates_demais" }]);
    const mapas = (n: number) => Array.from({ length: n }, () => ({ mesa_id: mesa, nome: "m", texto: "{}", criado_por: U.mestre }));
    assertEquals((await porComo(U.mestre, "/grid_mapa", mapas(199))).status, 201);
    const demais = await porComo(U.mestre, "/grid_mapa", mapas(1));
    assertEquals([demais.status, demais.corpo.code, demais.corpo.message], [413, "PT413", "mapas_demais"]);
    assertEquals((await porComo(U.fora, "/grid_mapa", mapas(1))).corpo.code, "42501");
  } finally {
    await a.parar();
  }
});

Deno.test("o JWT: sem, torto, de outro emissor, vencido, de outro público e do papel anon dão 401", async () => {
  const a = await ambiente();
  try {
    const { combate } = await abrir(a);
    const p = { acao: "intencao", combate, id: crypto.randomUUID() };
    const corpo = JSON.stringify({ v: 1, tipo: "tirar", peca: 1 });
    const casos: [string, string | null][] = [
      ["sem JWT", null],
      ["lixo", "isto-nao-e-um-jwt"],
      ["emissor errado", await jwtUsuario(U.mestre, { emissor: "https://outro.supabase.co/auth/v1" })],
      ["vencido", await jwtUsuario(U.mestre, { expira: Math.floor(Date.now() / 1000) - 3600 })],
      ["público errado", await jwtUsuario(U.mestre, { audiencia: "outro" })],
      ["papel anon", await jwtUsuario(U.mestre, { papel: "anon" })],
      ["sub que não é uuid", await jwtUsuario("mestre")],
    ];
    for (const [nome, jwt] of casos) {
      const r = await chamar(a.url, jwt, p, corpo);
      assertEquals(r.status, 401, nome);
    }
    // Adulterado: troca a assinatura.
    const bom = await jwtUsuario(U.mestre);
    const adulterado = bom.slice(0, -4) + (bom.endsWith("AAAA") ? "BBBB" : "AAAA");
    assertEquals((await chamar(a.url, adulterado, p, corpo)).status, 401);
    assertEquals(await contar("grid_evento", combate), 0);
  } finally {
    await a.parar();
  }
});

Deno.test("os tetos: a intenção acima de 256 KiB é cortada antes do motor, e bytes que não são UTF-8 também", async () => {
  const a = await ambiente();
  try {
    const { combate } = await abrir(a);
    const p = { acao: "intencao", combate, id: crypto.randomUUID() };
    // Com o Content-Length.
    const grande = '{"v":1,"tipo":"tirar","peca":1}' + " ".repeat(PADRAO.tetoIntencao);
    const r1 = await chamar(a.url, a.jwt, p, grande);
    assertEquals([r1.status, r1.corpo], [413, { erro: "intencao_grande" }]);
    // Sem o tamanho declarado (corpo em pedaços).
    const pedacos = new ReadableStream<Uint8Array>({
      start(c) {
        const bloco = new TextEncoder().encode("x".repeat(64 * 1024));
        for (let i = 0; i < 5; i++) c.enqueue(bloco);
        c.close();
      },
    });
    const r2 = await fetch(`${a.url}/?${new URLSearchParams(p)}`, {
      method: "POST",
      headers: { authorization: `Bearer ${a.jwt}` },
      body: pedacos,
      // @ts-ignore: obrigatório para corpo em fluxo no fetch do Deno
      duplex: "half",
    });
    assertEquals(r2.status, 413);
    await r2.body?.cancel();
    // 1 MiB e 1 byte (mais de 4 vezes o teto, que é a folga da leitura): com o tamanho declarado e em pedaços.
    // Passada a folga a função larga o corpo: o cliente recebe o 413 ou, se ainda estava mandando, a
    // conexão cortada (um TypeError do fetch). O que não pode é a resposta ser outra.
    const cortado = async (envia: () => Promise<{ status: number; corpo: unknown }>) => {
      try {
        const r = await envia();
        return [r.status, r.corpo];
      } catch (e) {
        if (e instanceof TypeError) return "cortado";
        throw e;
      }
    };
    const recusado = (r: unknown) => r === "cortado" || JSON.stringify(r) === JSON.stringify([413, { erro: "intencao_grande" }]);
    const eventosAntes = await contar("grid_evento", combate);
    const umMiBMais1 = 4 * PADRAO.tetoIntencao + 1;
    const r5 = await cortado(() => chamar(a.url, a.jwt, p, new Uint8Array(umMiBMais1).fill(0x20)));
    assert(recusado(r5), JSON.stringify(r5));
    const r6 = await cortado(async () => {
      const r = await fetch(`${a.url}/?${new URLSearchParams(p)}`, {
        method: "POST",
        headers: { authorization: `Bearer ${a.jwt}` },
        body: new ReadableStream<Uint8Array>({
          start(c) {
            const bloco = new Uint8Array(64 * 1024).fill(0x20);
            for (let i = 0; i < 16; i++) c.enqueue(bloco);
            c.enqueue(new Uint8Array(1).fill(0x20));
            c.close();
          },
        }),
        // @ts-ignore: obrigatório para corpo em fluxo no fetch do Deno
        duplex: "half",
      });
      return { status: r.status, corpo: await r.json() };
    });
    assert(recusado(r6), JSON.stringify(r6));
    assertEquals(await contar("grid_evento", combate), eventosAntes, "os pedidos grandes não gravaram nada");
    // No teto exato cabe (a leitura estrita do motor é que decide).
    const exato = '{"v":1,"tipo":"tirar","peca":1}' + " ".repeat(PADRAO.tetoIntencao - 31);
    const r3 = await chamar(a.url, a.jwt, p, exato);
    assertEquals(r3.status, 200);
    // UTF-8 inválido.
    const r4 = await chamar(a.url, a.jwt, p, new Uint8Array([0x7b, 0xff, 0xfe, 0x7d]));
    assertEquals([r4.status, r4.corpo], [400, { erro: "utf8_invalido" }]);
  } finally {
    await a.parar();
  }
});

Deno.test("o pedido: método, ação, identificadores e CORS", async () => {
  const a = await ambiente();
  try {
    const get = await fetch(`${a.url}/`, { method: "GET", headers: { authorization: `Bearer ${a.jwt}` } });
    assertEquals(get.status, 405);
    await get.body?.cancel();
    assertEquals((await chamar(a.url, a.jwt, { acao: "nada" })).status, 400);
    assertEquals((await chamar(a.url, a.jwt, { acao: "intencao", combate: "x", id: "y" }, "{}")).status, 400);
    assertEquals((await chamar(a.url, a.jwt, { acao: "novo_combate", mesa: "x", mapa: "y", sistema: "pgr" })).status, 400);
    // O preflight da origem permitida e o de uma origem de fora.
    const ok = await fetch(`${a.url}/`, { method: "OPTIONS", headers: { origin: "https://site.exemplo" } });
    assertEquals(ok.status, 204);
    assertEquals(ok.headers.get("access-control-allow-origin"), "https://site.exemplo");
    assert(ok.headers.get("access-control-allow-headers")!.includes("authorization"));
    const fora = await fetch(`${a.url}/`, { method: "OPTIONS", headers: { origin: "https://mau.exemplo" } });
    assertEquals(fora.status, 204);
    assertEquals(fora.headers.get("access-control-allow-origin"), null);
    // A resposta de erro também leva o CORS da origem permitida.
    const r = await chamar(a.url, null, { acao: "intencao" }, "{}", { headers: { origin: "https://site.exemplo" } });
    assertEquals(r.status, 401);
    assertEquals(r.cabecalhos.get("access-control-allow-origin"), "https://site.exemplo");
  } finally {
    await a.parar();
  }
});

Deno.test("abrir o combate: sistema, mapa inválido e o simplificado", async () => {
  const a = await ambiente();
  try {
    const { mesa, mapa } = await novaMesa();
    const s = await chamar(a.url, a.jwt, { acao: "novo_combate", mesa, mapa, sistema: "xx" });
    assertEquals([s.status, s.corpo], [400, { erro: "sistema_invalido" }]);
    const ok = await chamar(a.url, a.jwt, { acao: "novo_combate", mesa, mapa, sistema: "simplificado" });
    assertEquals(ok.status, 201);
    const d = lerFixture("cenario/00-novo-combate.json");
    assertEquals(typeof ok.corpo.hash, "string");
    assertEquals(ok.corpo.seq, 0);
    assert(d.resposta.hash !== ok.corpo.hash, "o sistema entra no estado");
    // Um mapa que o motor não lê: recusa do motor, e o combate não nasce.
    const ruim = crypto.randomUUID();
    await restOk("/grid_mapa", {
      method: "POST",
      body: JSON.stringify([{ id: ruim, mesa_id: mesa, nome: "ruim", texto: "{}", criado_por: U.mestre }]),
    });
    const r = await chamar(a.url, a.jwt, { acao: "novo_combate", mesa, mapa: ruim, sistema: "pgr" });
    assertEquals(r.status, 200);
    assertEquals(r.corpo.recusa, "mapa_invalido");
    const combates = await restOk(`/grid_combate?mapa_id=eq.${ruim}&select=id`) as unknown[];
    assertEquals(combates.length, 0);
  } finally {
    await a.parar();
  }
});

Deno.test("o instantâneo gravado que o motor recusa: o estado se refaz pelos eventos", dentro, async () => {
  const a = await ambiente();
  try {
    const combate = await cenario(a, 14);
    const certo = await estado(combate);
    // Estraga o cache do instantâneo (os eventos e o base ficam).
    await restOk(`/grid_combate?id=eq.${combate}`, { method: "PATCH", body: JSON.stringify({ instantaneo: "\\x000102" }) });
    const texto = virar(1, 1);
    const r = await chamar(a.url, a.jwt, { acao: "intencao", combate, id: crypto.randomUUID() }, texto);
    assertEquals(r.status, 200, JSON.stringify(r.corpo));
    assert(r.corpo.eventos, JSON.stringify(r.corpo));
    const depois = await estado(combate);
    assertEquals(depois.seq, certo.seq + 1);
    assert(depois.instantaneo !== "AAEC", "o instantâneo foi regravado");
    // Um segundo estado igual, sem estrago, dá o mesmo evento e o mesmo hash.
    const b = await ambiente();
    try {
      const c2 = await cenario(b, 14);
      const r2 = await chamar(b.url, b.jwt, { acao: "intencao", combate: c2, id: crypto.randomUUID() }, texto);
      assertEquals(r2.corpo.eventos.map((e: any) => ({ ...e, seq: 0 })), r.corpo.eventos.map((e: any) => ({ ...e, seq: 0 })));
      assertEquals(r2.corpo.hash, r.corpo.hash);
    } finally {
      await b.parar();
    }
  } finally {
    await a.parar();
  }
});

Deno.test("o conflito: outro passa na frente, a função recarrega e grava na vez seguinte", dentro, async () => {
  const real = criarDeps().nucleo.banco;
  let intrometeu = false;
  let intruso: (() => Promise<unknown>) | null = null;
  const banco: Banco = {
    ...real,
    anexar: async (args) => {
      if (!intrometeu && intruso) {
        intrometeu = true;
        await intruso(); // alguém grava antes: o seq esperado já não é o último
      }
      return await real.anexar(args);
    },
  };
  const a = await ambiente({}, banco);
  try {
    const combate = await cenario(a, 4);
    const antes = await estado(combate);
    intruso = () =>
      chamar(a.url, a.jwt, { acao: "intencao", combate, id: crypto.randomUUID() },
        virar(2, 0));
    const r = await chamar(a.url, a.jwt, { acao: "intencao", combate, id: crypto.randomUUID() },
      virar(3, 1));
    assert(intrometeu, "o intruso rodou");
    assertEquals(r.status, 200, JSON.stringify(r.corpo));
    assertEquals(r.corpo.seq, antes.seq + 2, "a segunda gravou depois da primeira");
    assertEquals(await contar("grid_evento", combate), 4 + 2);
    const seqs = (await restOk(`/grid_evento?combate_id=eq.${combate}&select=seq&order=seq`) as any[]).map((e) => e.seq);
    assertEquals(seqs, [1, 2, 3, 4, 5, 6]);
  } finally {
    await a.parar();
  }
});

Deno.test("o conflito que não passa: 409 depois do prazo, sem gravar", dentro, async () => {
  const real = criarDeps().nucleo.banco;
  let tentativas = 0;
  let travado = false;
  const banco: Banco = {
    ...real,
    anexar: (args) => {
      if (!travado) return real.anexar(args);
      tentativas++;
      return Promise.resolve({ ok: false, conflito: true, seq: args.esperado + 1 });
    },
  };
  const a = await ambiente({ prazoConflitoMs: 60 }, banco);
  try {
    const combate = await cenario(a, 4);
    const antes = await estado(combate);
    travado = true;
    const r = await chamar(a.url, a.jwt, { acao: "intencao", combate, id: crypto.randomUUID() },
      virar(1, 0));
    assertEquals([r.status, r.corpo], [409, { erro: "fila_ocupada" }]);
    assert(tentativas >= 2, `tentou ${tentativas} vez(es)`);
    assertEquals(await estado(combate), antes);
  } finally {
    await a.parar();
  }
});

Deno.test("os bases: o Tick grava, e passar do intervalo grava (com o intervalo pequeno)", dentro, async () => {
  assertEquals(PADRAO.baseACada, 10_000);
  const a = await ambiente({ baseACada: 3 });
  try {
    const combate = await cenario(a, 3); // seq 3 desde o base 0: grava no 3º evento
    assertEquals(await bases(combate), [3, 0]);
    for (const i of [0, 1]) {
      const r = await chamar(a.url, a.jwt, { acao: "intencao", combate, id: crypto.randomUUID() }, virar(1, i));
      assertEquals(r.status, 200, JSON.stringify(r.corpo));
      assert(r.corpo.eventos, JSON.stringify(r.corpo));
    }
    assertEquals(await bases(combate), [3, 0], "faltam eventos para o próximo");
    const r = await chamar(a.url, a.jwt, { acao: "intencao", combate, id: crypto.randomUUID() }, virar(1, 2));
    assert(r.corpo.eventos, JSON.stringify(r.corpo));
    assertEquals(r.status, 200);
    assertEquals(await bases(combate), [6, 3, 0]);
  } finally {
    await a.parar();
  }
});

Deno.test("o desfazer desce base a base: o do meio serve quando o do começo passaria do teto", dentro, async () => {
  // Com um base a cada 2 eventos, depois de 4 eventos há os bases 4, 2 e 0.
  const a = await ambiente({ baseACada: 2, maxEventosHistorico: 2 });
  try {
    const combate = await cenario(a, 4);
    assertEquals(await bases(combate), [4, 2, 0]);
    // Desfazer o evento 4: o base 4 não serve (base_antiga), o base 2 serve (2 eventos). O base 0 teria 4
    // eventos e passaria do teto: quem pulasse do 4 direto para o 0 recusaria.
    const r = await chamar(a.url, a.jwt, { acao: "intencao", combate, id: crypto.randomUUID() },
      JSON.stringify({ v: 1, tipo: "desfazer", evento: 4 }));
    assertEquals(r.status, 200, JSON.stringify(r.corpo));
    assertEquals(r.corpo.eventos.map((e: any) => [e.seq, e.tipo, e.evento]), [[5, "desfeito", 4]]);
    assertEquals(await bases(combate), [2, 0]);
  } finally {
    await a.parar();
  }
});

Deno.test("o desfazer de lista grande demais recusa com a frase, sem tocar no motor", dentro, async () => {
  const a = await ambiente({ maxEventosHistorico: 1 });
  try {
    const combate = await cenario(a, 9);
    const r = await chamar(a.url, a.jwt, { acao: "intencao", combate, id: crypto.randomUUID() },
      JSON.stringify({ v: 1, tipo: "desfazer", evento: 9 }));
    assertEquals(r.status, 200);
    assertEquals(r.corpo.recusa, "historico_longo");
  } finally {
    await a.parar();
  }
});

Deno.test("os tetos do estado: instantâneo, mapa e lista do histórico acima do teto são cortados antes do motor", dentro, async () => {
  const a = await ambiente();
  try {
    const { combate } = await abrir(a);
    const antes = await estado(combate);
    const virarUm = virar(1, 0);
    const p = { acao: "intencao", combate, id: crypto.randomUUID() };
    // O instantâneo gravado passa do teto.
    const pequeno = await ambiente({ tetoInstantaneo: 4 });
    try {
      const r = await chamar(pequeno.url, pequeno.jwt, p, virarUm);
      assertEquals([r.status, r.corpo], [413, { erro: "estado_grande" }]);
    } finally {
      await pequeno.parar();
    }
    // O mapa passa do teto (ao abrir e ao jogar).
    const semMapa = await ambiente({ tetoMapa: 10 });
    try {
      const r = await chamar(semMapa.url, semMapa.jwt, p, virarUm);
      assertEquals([r.status, r.corpo], [413, { erro: "mapa_grande" }]);
      const { mesa, mapa } = await novaMesa();
      const n = await chamar(semMapa.url, semMapa.jwt, { acao: "novo_combate", mesa, mapa, sistema: "pgr" });
      assertEquals([n.status, n.corpo], [413, { erro: "mapa_grande" }]);
    } finally {
      await semMapa.parar();
    }
    // O histórico passa do teto em bytes (o desfazer).
    const curto = await ambiente({ tetoHistorico: 10 });
    try {
      const c = await cenario(curto, 4);
      const r = await chamar(curto.url, curto.jwt, { acao: "intencao", combate: c, id: crypto.randomUUID() },
        JSON.stringify({ v: 1, tipo: "desfazer", evento: 4 }));
      assertEquals(r.status, 200);
      assertEquals(r.corpo.recusa, "historico_longo");
    } finally {
      await curto.parar();
    }
    assertEquals(await estado(combate), antes);
  } finally {
    await a.parar();
  }
});

Deno.test("o teto do histórico conta bytes, não letras (o desfazer e o refazer)", dentro, async () => {
  const real = criarDeps().nucleo.banco;
  // Um evento a mais, na frente (o último diz até onde o histórico vai), com 100 letras de 2 bytes: a lista ganha 100 bytes a mais do que letras.
  const NOTA = { v: 1, seq: 1, tipo: "nota", nota: "é".repeat(100) };
  const banco: Banco = {
    ...real,
    historico: async (c, b) => {
      const h = await real.historico(c, b);
      return h && { ...h, eventos: [NOTA, ...h.eventos] };
    },
  };
  /** O tamanho em letras da lista que o banco acima entrega para o base mais novo. */
  async function letras(combate: string): Promise<number> {
    const h = (await banco.historico(combate, null))!;
    return ("[" + h.eventos.map((e) => JSON.stringify(e)).join(",") + "]").length;
  }
  const a0 = await ambiente();
  try {
    // O desfazer: a lista cabe em letras, mas não em bytes.
    const c1 = await cenario(a0, 4);
    const teto1 = (await letras(c1)) + 50; // cabe em letras, passa em bytes
    const w1 = await ambiente({ tetoHistorico: teto1 }, banco);
    try {
      const r = await chamar(w1.url, w1.jwt, { acao: "intencao", combate: c1, id: crypto.randomUUID() },
        JSON.stringify({ v: 1, tipo: "desfazer", evento: 4 }));
      assertEquals([r.status, r.corpo?.recusa], [200, "historico_longo"], JSON.stringify(r.corpo));
    } finally {
      await w1.parar();
    }
    // O refazer: o instantâneo gravado não serve e a lista dos eventos não cabe em bytes.
    const c2 = await cenario(a0, 14);
    const teto2 = (await letras(c2)) + 50;
    await restOk(`/grid_combate?id=eq.${c2}`, { method: "PATCH", body: JSON.stringify({ instantaneo: "\\x000102" }) });
    const w2 = await ambiente({ tetoHistorico: teto2 }, banco);
    try {
      const r = await chamar(w2.url, w2.jwt, { acao: "intencao", combate: c2, id: crypto.randomUUID() }, virar(1, 1));
      assertEquals([r.status, r.corpo], [500, { erro: "historico_grande" }]);
    } finally {
      await w2.parar();
    }
  } finally {
    await a0.parar();
  }
});

Deno.test("o Mestre lê pelas funções do banco: grid_visao_atual e grid_eventos_desde batem com a partida", async () => {
  const a = await ambiente();
  try {
    const combate = await cenario(a, 17);
    const v = await rpcComo(U.mestre, "grid_visao_atual", { p_combate: combate });
    assertEquals(v.status, 200);
    assertEquals(v.corpo.combate.seq, 10);
    const e = await rpcComo(U.mestre, "grid_eventos_desde", { p_combate: combate, p_seq: 6 });
    assertEquals(e.corpo.eventos.map((x: any) => x.seq), [7, 8, 9, 10]);
    // O jogador, o outro Mestre e quem é de fora não leem (o mesmo erro do combate que não existe).
    for (const quem of [U.jogador, U.mestre2, U.fora]) {
      const r = await rpcComo(quem, "grid_visao_atual", { p_combate: combate });
      const inexistente = await rpcComo(quem, "grid_visao_atual", { p_combate: crypto.randomUUID() });
      assertEquals([r.status, r.corpo], [inexistente.status, inexistente.corpo], quem);
    }
    // Sem JWT (anon): sem permissão. E a tabela de eventos não se lê direto.
    assertEquals((await rpcComo(null, "grid_visao_atual", { p_combate: combate })).status, 401);
    const direto = await fetch(`${REST}/grid_evento?combate_id=eq.${combate}`, {
      headers: { authorization: `Bearer ${await jwtRestMestre()}` },
    });
    assertEquals(direto.status, 403);
    await direto.body?.cancel();
    // O grid_anexar_eventos é só do servidor: o Mestre pelo próprio JWT não executa.
    const anexo = await rpcComo(U.mestre, "grid_anexar_eventos", {
      p_combate: combate, p_esperado: 10, p_autor: U.mestre, p_intencao: crypto.randomUUID(),
      p_eventos: [{ v: 1, seq: 11, tipo: "colocada" }], p_instantaneo: "AQID", p_hash: "0123456789abcdef", p_base: false,
    });
    assertEquals(anexo.status, 403);
  } finally {
    await a.parar();
  }
});

async function jwtRestMestre(): Promise<string> {
  const { SignJWT } = await import("jose");
  return await new SignJWT({ role: "authenticated" })
    .setProtectedHeader({ alg: "HS256" })
    .setSubject(U.mestre)
    .setExpirationTime("10m")
    .sign(new TextEncoder().encode(Deno.env.get("PGRST_JWT_SECRET")!));
}

Deno.test("o handler sozinho: um erro do banco vira 404, 503 ou 500 sem vazar o texto", dentro, async () => {
  const falhas: [string, number][] = [["rede", 503], ["42501", 404], ["P0002", 404], ["XX000", 500]];
  for (const [codigo, status] of falhas) {
    const { ErroBanco } = await import("./banco.ts");
    const real = criarDeps().nucleo.banco;
    const banco: Banco = {
      ...real,
      carregar: () => Promise.reject(new ErroBanco(status, codigo, "segredo: a senha é 123")),
    };
    const deps = criarDeps({}, banco);
    const h = criarHandler(deps);
    const jwt = await jwtUsuario(U.mestre);
    const r = await h(new Request(
      `http://x/?acao=intencao&combate=${crypto.randomUUID()}&id=${crypto.randomUUID()}`,
      { method: "POST", headers: { authorization: `Bearer ${jwt}` }, body: "{}" },
    ));
    const texto = await r.text();
    assertEquals(r.status, status, codigo);
    assert(!texto.includes("segredo") && !texto.includes("123"), texto);
  }
});

Deno.test("o motor em teste vale o motor embutido: a função montada responde a mesma partida", { ignore: !GRANDE }, async () => {
  // Com MESA_URL (a função montada, com o WebAssembly embutido): a partida inteira, de novo.
  const a = await ambiente();
  try {
    await cenario(a, 19);
  } finally {
    await a.parar();
  }
});

// O núcleo sem HTTP, com o papel do motor trocado: a cola devolve a resposta do motor.
Deno.test("o núcleo: novo_combate e intencao respondem o que o motor dá, e o papel do jogador é do motor", dentro, async () => {
  const a = await ambiente();
  try {
    const { mesa, mapa } = await novaMesa();
    const aberto = await novoCombate(a.deps.nucleo, U.mestre, { mesa, mapa, sistema: "pgr" });
    assertEquals(aberto.status, 201);
    const combate = (aberto.corpo as any).combate as string;
    // O jogador (papel do motor) não põe peça: a frase é do motor, e nada se grava.
    const por = JSON.stringify(lerFixture("intencoes/por.json"));
    const r = await intencao(a.deps.nucleo, U.mestre, { combate, id: crypto.randomUUID(), texto: por }, "jogador:7");
    assertEquals(r.status, 200);
    assertEquals((r.corpo as any).recusa, "so_mestre");
    assertEquals((await estado(combate)).seq, 0);
    // E a mesma intenção pelo Mestre grava.
    const ok = await intencao(a.deps.nucleo, U.mestre, { combate, id: crypto.randomUUID(), texto: por });
    assertEquals(ok.status, 200);
    assertEquals((await estado(combate)).seq, 1);
    // `rest` e `REST` ficam usados nas outras provas; aqui só conferimos que o servidor de teste está de pé.
    const raiz = await rest("/");
    assertEquals(raiz.status, 200);
    await raiz.body?.cancel();
  } finally {
    await a.parar();
  }
});
