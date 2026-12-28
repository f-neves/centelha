// O nome e a arte que os jogadores veem das peças do Mestre (ADR 0018, item 10),
// pela função `mesa-intencao` (`?acao=aparencia`), contra o Postgres de teste com
// `grid-mesa.sql`, `grid-evento-v2.sql`, `grid-vista.sql`, `grid-aparencia.sql` e `grid-nome-jogador.sql`.
//
//  * a leitura da escolha (`lerEscolha`): o que vale e o que não vale;
//  * só o Mestre do combate escolhe; o resto recebe o 404 do combate que não existe;
//  * a escolha sobre peça à vista muda o que o jogador lê e manda `{n}` no canal; a
//    sobre peça que ninguém vê não muda nada e não manda nada;
//  * o jogador lê só o número da audiência, o nome e a arte: nunca o número do
//    motor, os modos nem a chave.

import { lerEscolha } from "./nucleo.ts";
import {
  assert,
  assertEquals,
  chamar,
  criarDeps,
  jwtUsuario,
  lerFixture,
  motor,
  novaMesa,
  restOk,
  rpcComo,
  servir,
  U,
} from "./teste_apoio.ts";

const COMBATE = "dddddddd-1111-0000-0000-000000000001";
const IMAGEM = `${COMBATE}/0d1cc7f4-87f0-4f58-9d4e-7a7c0a000001.webp`;

Deno.test("a escolha: o que vale", () => {
  const ok = (corpo: unknown) => lerEscolha(JSON.stringify(corpo), COMBATE);
  assertEquals(ok({ nome: { modo: "oculto" }, arte: { modo: "oculta" } }),
    { nomeModo: "oculto", nomeTexto: null, arteModo: "oculta", arteRef: null });
  assertEquals(ok({ nome: { modo: "oculto", texto: null }, arte: { modo: "oculta", ref: null } }),
    { nomeModo: "oculto", nomeTexto: null, arteModo: "oculta", arteRef: null });
  assertEquals(ok({ nome: { modo: "proprio", texto: "Sombra do pântano" }, arte: { modo: "outra", ref: IMAGEM } }),
    { nomeModo: "proprio", nomeTexto: "Sombra do pântano", arteModo: "outra", arteRef: IMAGEM });
  assertEquals(
    ok({ nome: { modo: "bestiario", texto: "Aboleth" }, arte: { modo: "bestiario", ref: "bestiario/aboleth_criatura.webp" } }),
    { nomeModo: "bestiario", nomeTexto: "Aboleth", arteModo: "bestiario", arteRef: "bestiario/aboleth_criatura.webp" },
  );
  // 80 letras (e não 80 bytes) passam.
  assert(typeof ok({ nome: { modo: "proprio", texto: "é".repeat(80) }, arte: { modo: "oculta" } }) !== "string");
});

Deno.test("a escolha: o que não vale", () => {
  const ruim = (corpo: unknown, bruto?: string) => {
    const r = lerEscolha(bruto ?? JSON.stringify(corpo), COMBATE);
    assert(typeof r === "string", `devia recusar: ${bruto ?? JSON.stringify(corpo)}`);
  };
  const nome = { modo: "proprio", texto: "X" };
  const arte = { modo: "oculta" };
  ruim(null, "isto não é JSON");
  ruim([]);
  ruim({});
  ruim({ nome });
  ruim({ arte });
  ruim({ nome, arte, extra: 1 });
  ruim({ nome: { ...nome, extra: 1 }, arte });
  ruim({ nome, arte: { ...arte, extra: 1 } });
  ruim({ nome: { modo: "automatico", texto: "X" }, arte });
  ruim({ nome, arte: { modo: "silhueta" } });
  ruim({ nome: { modo: "oculto", texto: "X" }, arte });                 // oculto com texto
  ruim({ nome: { modo: "proprio" }, arte });                             // sem texto
  ruim({ nome: { modo: "proprio", texto: "" }, arte });
  ruim({ nome: { modo: "proprio", texto: "x".repeat(81) }, arte });
  ruim({ nome: { modo: "proprio", texto: 7 }, arte });
  ruim({ nome: { modo: "proprio", texto: "a\nb" }, arte });
  ruim({ nome: { modo: "proprio", texto: "a\u0085b" }, arte });
  ruim({ nome, arte: { modo: "oculta", ref: "x.webp" } });               // arte oculta com referência
  ruim({ nome, arte: { modo: "outra" } });                               // sem referência
  ruim({ nome, arte: { modo: "outra", ref: "https://exemplo.com/x.webp" } });
  ruim({ nome, arte: { modo: "outra", ref: "../x.webp" } });
  ruim({ nome, arte: { modo: "outra", ref: `${COMBATE}/../x.webp` } });
  ruim({ nome, arte: { modo: "outra", ref: `dddddddd-1111-0000-0000-0000000000ff/0d1cc7f4-87f0-4f58-9d4e-7a7c0a000001.webp` } }); // outro combate
  for (const ext of ["gif", "png", "jpg", "jpeg", "svg", "webp.png", "WEBP"]) {
    ruim({ nome, arte: { modo: "outra", ref: `${COMBATE}/0d1cc7f4-87f0-4f58-9d4e-7a7c0a000001.${ext}` } }); // só webp
  }
  // A arte do bestiário entrega o nome pelo endereço: só com o nome do bestiário.
  ruim({ nome: { modo: "oculto" }, arte: { modo: "bestiario", ref: "bestiario/aboleth_criatura.webp" } });
  ruim({ nome: { modo: "proprio", texto: "Sombra" }, arte: { modo: "bestiario", ref: "bestiario/aboleth_criatura.webp" } });
  ruim({ nome: { modo: "bestiario", texto: "Aboleth" }, arte: { modo: "bestiario", ref: "bestiario/../x.webp" } });
  ruim({ nome: { modo: "bestiario", texto: "Aboleth" }, arte: { modo: "bestiario", ref: "outra/aboleth.webp" } });
});

Deno.test("a arte do bestiário: a imagem antiga e a da galeria, e só com o nome do bestiário", () => {
  const le = (ref: string, nome: unknown = { modo: "bestiario", texto: "Aboleth" }, modo = "bestiario") =>
    lerEscolha(JSON.stringify({ nome, arte: { modo, ref } }), COMBATE);
  const pasta = (p: string) =>
    [...Deno.readDirSync(new URL(`../../../content/public/${p}/`, import.meta.url))].map((e) => `${p}/${e.name}`);
  const galeria = pasta("bestiario-galeria");
  assert(galeria.some((r) => r.endsWith("_mini.webp")) && galeria.some((r) => /_01\.webp$/.test(r)), "a galeria está na pasta");
  // Toda imagem que o site publica, das duas pastas, entra como veio; e nenhuma entra sem o nome do bestiário.
  for (const ref of [...galeria, ...pasta("bestiario").filter((r) => r.endsWith("_criatura.webp"))]) {
    assertEquals(le(ref), { nomeModo: "bestiario", nomeTexto: "Aboleth", arteModo: "bestiario", arteRef: ref });
    for (const nome of [{ modo: "oculto" }, { modo: "proprio", texto: "Sombra" }]) {
      const r = le(ref, nome);
      assert(typeof r === "string" && r.includes("entrega o nome"), `${ref} com o nome ${nome.modo}`);
      // Nem disfarçada de outra imagem.
      assert(typeof le(ref, nome, "outra") === "string", `${ref} como outra, com o nome ${nome.modo}`);
    }
  }
  const G = "bestiario-galeria";
  for (
    const ref of [
      `${G}/aboleth.webp`, `${G}/aboleth_criatura.webp`, `${G}/aboleth_1.webp`, `${G}/aboleth_001.webp`, `${G}/aboleth_0a.webp`,
      `${G}/aboleth_01_mini_mini.webp`, `${G}/aboleth_01_grande.webp`, `${G}/aboleth_mini.webp`, `${G}/_01.webp`, `${G}/-a_01.webp`,
      `${G}/Aboleth_01.webp`, `${G}/abolête_01.webp`, `${G}/a_b_01.webp`, `${G}/${"a".repeat(81)}_01.webp`,
      `${G}/aboleth_01.png`, `${G}/aboleth_01.WEBP`, `${G}/aboleth_01.webp.png`, `${G}/aboleth_01xwebp`, `${G}/aboleth_01.webp\n`,
      `${G}/aboleth_01.webp?x=1`, `${G}/aboleth_01.webp#x`, `${G}/aboleth%5f01.webp`, ` ${G}/aboleth_01.webp`,
      `${G}/../bestiario/aboleth_criatura.webp`, `${G}/../${G}/aboleth_01.webp`, `${G}/./aboleth_01.webp`, `${G}/x/aboleth_01.webp`,
      `${G}//aboleth_01.webp`, `${G}\\aboleth_01.webp`, `/${G}/aboleth_01.webp`, `./${G}/aboleth_01.webp`, `x/${G}/aboleth_01.webp`,
      `https://exemplo.com/${G}/aboleth_01.webp`, `${G}-2/aboleth_01.webp`, `galeria/aboleth_01.webp`, `bestiario/${G}/aboleth_01.webp`,
      "bestiario/../x.webp", "bestiario/x/y.webp", "bestiario/x.webp\n",
    ]
  ) assertEquals(le(ref), "referência do bestiário torta", JSON.stringify(ref));
});

// ------------------------------------------------------------------ a função

/** O combate com os passos do Mestre das fixtures até o passo `ate` (no 4: as três peças postas, a 3 atrás da muralha). */
async function combateAte(url: string, jwt: string, ate: number): Promise<{ combate: string; mesa: string }> {
  const { mesa, mapa } = await novaMesa();
  const r = await chamar(url, jwt, { acao: "novo_combate", mesa, mapa, sistema: "pgr" });
  assertEquals(r.status, 201);
  const combate = r.corpo.combate as string;
  for (const nome of [...Deno.readDirSync(new URL("cenario/", new URL("../../../crates/centelha-grid/tests/fixtures/mesa/", import.meta.url)))]
    .map((e) => e.name).filter((n) => n.endsWith(".json")).sort()) {
    const n = Number(nome.slice(0, 2));
    if (n > ate) break;
    const d = lerFixture(`cenario/${nome}`);
    if (d.chamada !== "intencao" || d.papel !== "mestre") continue;
    const x = await chamar(url, jwt, { acao: "intencao", combate, id: crypto.randomUUID() }, JSON.stringify(d.intencao));
    assertEquals(x.status, 200, nome);
  }
  return { combate, mesa };
}

async function chaveDe(combate: string): Promise<string> {
  const c = await restOk("/rpc/grid_chave_do_mestre", {
    method: "POST",
    body: JSON.stringify({ p_combate: combate, p_usuario: U.mestre }),
  }) as string;
  assert(/^[0-9a-f]{32}$/.test(c));
  return c;
}

const numeroDa = (chave: string, peca: number): number => JSON.parse(motor.numero(chave, "jogadores", peca)).numero;

function corpo(texto: string, ref: string | null = null): string {
  return JSON.stringify({ nome: { modo: "proprio", texto }, arte: ref ? { modo: "outra", ref } : { modo: "oculta" } });
}

Deno.test("só o Mestre do combate escolhe, e o pedido é conferido antes do banco", async () => {
  const s = servir(criarDeps());
  try {
    const jwt = await jwtUsuario(U.mestre);
    const { combate } = await combateAte(s.url, jwt, 4);
    const p = (peca: string, c = combate) => ({ acao: "aparencia", combate: c, peca });
    // Sem JWT, e o JWT do jogador, do outro Mestre da mesa e de fora: 401 ou o mesmo 404 do combate que não existe.
    assertEquals((await chamar(s.url, null, p("3"), corpo("A"))).status, 401);
    for (const sub of [U.jogador, U.mestre2, U.fora]) {
      const r = await chamar(s.url, await jwtUsuario(sub), p("3"), corpo("A"));
      assertEquals([r.status, r.corpo], [404, { erro: "combate_inexistente" }], sub);
    }
    const fantasma = await chamar(s.url, jwt, p("3", crypto.randomUUID()), corpo("A"));
    assertEquals([fantasma.status, fantasma.corpo], [404, { erro: "combate_inexistente" }]);
    // O pedido torto.
    for (const peca of ["", "-1", "1.5", "abc", "01", "4294967296", "99999999999"]) {
      assertEquals((await chamar(s.url, jwt, p(peca), corpo("A"))).status, 400, `peça ${peca}`);
    }
    assertEquals((await chamar(s.url, jwt, { acao: "aparencia", combate: "x", peca: "3" }, corpo("A"))).status, 400);
    const torta = await chamar(s.url, jwt, p("3"), '{"nome":1}');
    assertEquals([torta.status, torta.corpo.erro], [400, "aparencia_invalida"]);
    assert(typeof torta.corpo.frase === "string");
    assertEquals((await chamar(s.url, jwt, p("3"), new Uint8Array([0xff, 0xfe]))).status, 400);
    assertEquals((await chamar(s.url, jwt, p("3"), "x".repeat(40 * 1024))).status, 413);
    // Nada disso gravou escolha.
    assertEquals(((await restOk(`/grid_aparencia?combate_id=eq.${combate}`)) as unknown[]).length, 0);
  } finally {
    await s.parar();
  }
});

Deno.test("a escolha sobre peça à vista muda o que o jogador lê e manda o nseq; sobre peça que ninguém vê, nada", async () => {
  const s = servir(criarDeps());
  try {
    const jwt = await jwtUsuario(U.mestre);
    // Até o passo 4: três peças postas, a 3 do Mestre atrás da muralha.
    const { combate } = await combateAte(s.url, jwt, 4);
    const chave = await chaveDe(combate);
    const n3 = numeroDa(chave, 3);
    const p = { acao: "aparencia", combate, peca: "3" };
    const vistaAntes = (await rpcComo(U.jogador, "grid_visao_jogador", { p_combate: combate })).corpo;
    assertEquals(vistaAntes.aparencias, []);

    const msgs = async () =>
      (await restOk("/rpc/teste_canal", { method: "POST", body: JSON.stringify({ p_combate: combate }) })) as
        { evento: string; payload: any }[];
    const antes = (await msgs()).length;

    // A peça 3 está atrás da muralha: a escolha grava, mas ninguém vê nada (sem nseq, sem mensagem).
    const longe = await chamar(s.url, jwt, p, corpo("Sombra", IMAGEM.replace(COMBATE, combate)));
    assertEquals([longe.status, longe.corpo], [200, { ok: true, mudou: false }]);
    assertEquals((await msgs()).length, antes);
    assertEquals((await rpcComo(U.jogador, "grid_visao_jogador", { p_combate: combate })).corpo.nseq, vistaAntes.nseq);
    const guardada = await restOk(`/grid_aparencia?combate_id=eq.${combate}&peca=eq.3`) as any[];
    assertEquals(guardada.length, 1);
    assertEquals(guardada[0].numero_jogadores, n3);
    assert(n3 !== 3, "o número da audiência não é o do motor");

    // O Mestre traz a peça 3 para junto da peça 1 do grupo (a sala, do mesmo lado da muralha): o grupo passa
    // a vê-la, e a linha do jogador nasce com o lote.
    const traz = await chamar(s.url, jwt, { acao: "intencao", combate, id: crypto.randomUUID() },
      JSON.stringify({ v: 1, tipo: "reposicionar", peca: 3, destino: [350, 250] }));
    assertEquals(traz.status, 200, JSON.stringify(traz.corpo));
    assert(traz.corpo.eventos !== undefined, JSON.stringify(traz.corpo));
    const vista = (await rpcComo(U.jogador, "grid_visao_jogador", { p_combate: combate })).corpo;
    const pecas = JSON.parse(vista.vista).pecas as { peca: number; dono?: unknown }[];
    assert(pecas.some((q) => q.peca === n3), "o grupo vê a peça 3 do Mestre");
    assertEquals(vista.aparencias, [{ numero: n3, nome: "Sombra", arte: IMAGEM.replace(COMBATE, combate) }]);
    assert(vista.nseq > vistaAntes.nseq, "a aparência que chegou com o lote andou o nseq");

    // Agora a peça está à vista: trocar o nome muda a linha, anda o nseq e manda `{n}` no tópico privado.
    const tinha = (await msgs()).length;
    const troca = await chamar(s.url, jwt, p, corpo("Sombra cinzenta"));
    assertEquals([troca.status, troca.corpo], [200, { ok: true, mudou: true }]);
    const depois = (await rpcComo(U.jogador, "grid_visao_jogador", { p_combate: combate })).corpo;
    assertEquals(depois.aparencias, [{ numero: n3, nome: "Sombra cinzenta", arte: null }]);
    assertEquals(depois.nseq, vista.nseq + 1);
    const ms = await msgs();
    assertEquals(ms.length, tinha + 1);
    assertEquals(ms.at(-1)!.evento, "aparencia");
    // O `id` é do `realtime.send`: o cliente o ignora.
    const { id, ...resto } = ms.at(-1)!.payload;
    assert(/^[0-9a-f-]{36}$/.test(id));
    assertEquals(resto, { n: depois.nseq });

    // A mesma escolha de novo: nada muda, nada sai.
    const igual = await chamar(s.url, jwt, p, corpo("Sombra cinzenta"));
    assertEquals(igual.corpo, { ok: true, mudou: false });
    assertEquals((await msgs()).length, tinha + 1);

    // O jogador lê só numero, nome e arte, e o número é o da audiência; nada de modos, número do motor ou chave.
    const lido = JSON.stringify(depois) +
      JSON.stringify((await rpcComo(U.jogador, "grid_lotes_desde", { p_combate: combate, p_aseq: 0 })).corpo);
    assert(!lido.includes(chave), "a chave vazou");
    assert(!lido.includes("nome_modo") && !lido.includes("proprio") && !lido.includes("arte_modo"), "os modos vazaram");
    assertEquals(Object.keys(depois.aparencias[0]).sort(), ["arte", "nome", "numero"]);
    // O Mestre lê as escolhas dele, com os modos e o número do motor.
    const doMestre = (await rpcComo(U.mestre, "grid_aparencias_do_mestre", { p_combate: combate })).corpo;
    assertEquals(doMestre, [{ peca: 3, nome: { modo: "proprio", texto: "Sombra cinzenta" }, arte: { modo: "oculta", ref: null } }]);
    // O jogador e quem é de fora não as leem (o erro é o do combate que não existe).
    for (const sub of [U.jogador, U.fora]) {
      const r = await rpcComo(sub, "grid_aparencias_do_mestre", { p_combate: combate });
      const f = await rpcComo(sub, "grid_aparencias_do_mestre", { p_combate: crypto.randomUUID() });
      assertEquals([r.status, r.corpo], [f.status, f.corpo]);
    }

    // Voltar a oculto nos dois: a linha some e o nseq anda.
    const oculto = await chamar(s.url, jwt, p, JSON.stringify({ nome: { modo: "oculto" }, arte: { modo: "oculta" } }));
    assertEquals(oculto.corpo, { ok: true, mudou: true });
    assertEquals((await rpcComo(U.jogador, "grid_visao_jogador", { p_combate: combate })).corpo.aparencias, []);

    // A peça de um jogador (a 1): os dois jogadores leem o nome que o Mestre deu, e nunca o que ele guarda em `grid_peca`.
    const p1 = { acao: "aparencia", combate, peca: "1" };
    const lidoPor = async (sub: string) =>
      [
        (await rpcComo(sub, "grid_abrir_do_jogador", { p_combate: combate })).corpo,
        (await rpcComo(sub, "grid_lotes_do_jogador", { p_combate: combate, p_aseq: 0 })).corpo,
      ];
    await restOk("/grid_peca", { method: "POST", body: JSON.stringify({ combate_id: combate, peca: 1, nome: "CANARIO-GUARDADO" }) });
    assertEquals((await chamar(s.url, jwt, p1, corpo("CANARIO-NOME"))).corpo, { ok: true, mudou: true });
    for (const sub of [U.jogador, U.jogador2]) {
      for (const r of await lidoPor(sub)) {
        assertEquals(r.aparencias, [{ numero: numeroDa(chave, 1), nome: "CANARIO-NOME", arte: null }]);
        assert(!JSON.stringify(r).includes("GUARDADO"));
      }
    }
    // Oculto de novo: não está em nada do que eles leem, nem no canal.
    assertEquals((await chamar(s.url, jwt, p1, JSON.stringify({ nome: { modo: "oculto" }, arte: { modo: "oculta" } }))).corpo, { ok: true, mudou: true });
    const tudo = JSON.stringify([await lidoPor(U.jogador), await lidoPor(U.jogador2), await msgs()]);
    assert(!tudo.includes("CANARIO"), "o nome oculto da peça de jogador vazou");
  } finally {
    await s.parar();
  }
});

Deno.test("a arte da galeria chega ao jogador só com o nome do bestiário; recusada, nada muda nem vaza", async () => {
  const s = servir(criarDeps());
  try {
    const jwt = await jwtUsuario(U.mestre);
    const { combate } = await combateAte(s.url, jwt, 4);
    const n3 = numeroDa(await chaveDe(combate), 3);
    const p = { acao: "aparencia", combate, peca: "3" };
    const manda = (nome: unknown, ref: string | null) =>
      chamar(s.url, jwt, p, JSON.stringify({ nome, arte: ref ? { modo: "bestiario", ref } : { modo: "oculta" } }));
    const traz = await chamar(s.url, jwt, { acao: "intencao", combate, id: crypto.randomUUID() },
      JSON.stringify({ v: 1, tipo: "reposicionar", peca: 3, destino: [350, 250] }));
    assertEquals(traz.status, 200, JSON.stringify(traz.corpo));
    const lido = async () => [
      (await rpcComo(U.jogador, "grid_abrir_do_jogador", { p_combate: combate })).corpo,
      (await rpcComo(U.jogador, "grid_lotes_do_jogador", { p_combate: combate, p_aseq: 0 })).corpo,
      await restOk("/rpc/teste_canal", { method: "POST", body: JSON.stringify({ p_combate: combate }) }),
    ];
    const refs = ["bestiario-galeria/aboleth_01.webp", "bestiario-galeria/aboleth_01_mini.webp"];
    const recusa = async () => {
      for (const nome of [{ modo: "oculto" }, { modo: "proprio", texto: "Sombra" }]) {
        for (const ref of refs) {
          const r = await manda(nome, ref);
          assertEquals([r.status, r.corpo.erro], [400, "aparencia_invalida"], `${ref} com o nome ${nome.modo}`);
        }
      }
    };
    // Com o nome escondido ou trocado: recusada, e o endereço não aparece em nada do que o jogador lê.
    await recusa();
    assertEquals(await restOk(`/grid_aparencia?combate_id=eq.${combate}`), []);
    assert(!JSON.stringify(await lido()).includes("aboleth"), "o nome vazou pelo endereço");
    // Com o nome do bestiário, o jogador lê o nome e a imagem, como a mandaram; e a recusa seguinte não os muda.
    for (const ref of refs) {
      const r = await manda({ modo: "bestiario", texto: "Aboleth" }, ref);
      assertEquals([r.status, r.corpo], [200, { ok: true, mudou: true }]);
      await recusa();
      assertEquals((await lido())[0].aparencias, [{ numero: n3, nome: "Aboleth", arte: ref }]);
    }
    // Esconder o nome depois tira também a imagem.
    assertEquals((await manda({ modo: "oculto" }, null)).corpo, { ok: true, mudou: true });
    assert(!JSON.stringify((await lido())[0]).includes("aboleth"), "a imagem ficou depois de o nome se esconder");
  } finally {
    await s.parar();
  }
});

Deno.test("o teto de 1.024 escolhas por combate: a peça nova passa do teto e dá 413; a que já tem escolha segue valendo", async () => {
  const s = servir(criarDeps());
  try {
    const jwt = await jwtUsuario(U.mestre);
    const { combate } = await combateAte(s.url, jwt, 1);
    const linhas = Array.from({ length: 1024 }, (_, i) => ({ combate_id: combate, peca: 1000 + i, numero_jogadores: 500000 + i }));
    await restOk("/grid_aparencia", { method: "POST", body: JSON.stringify(linhas) });
    const nova = await chamar(s.url, jwt, { acao: "aparencia", combate, peca: "9000" }, corpo("Demais"));
    assertEquals([nova.status, nova.corpo], [413, { erro: "aparencias_demais" }]);
    const velha = await chamar(s.url, jwt, { acao: "aparencia", combate, peca: "1000" }, corpo("Ainda vale"));
    assertEquals([velha.status, velha.corpo.ok], [200, true]);
    assertEquals(((await restOk(`/grid_aparencia?combate_id=eq.${combate}&select=peca`)) as unknown[]).length, 1024);
  } finally {
    await s.parar();
  }
});
