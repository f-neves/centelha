// O dano que a ficha traz de fora do combate (`personagem_dano`, ADR 0021, item 8), na função `mesa-intencao` e pelo PostgREST, como a
// tela grava: a peça entra com as marcas da ficha, e nunca inteira em silêncio.

import { criarBanco } from "./banco.ts";
import { DANO_ILEGIVEL } from "./por_peca.ts";
import { cena, PECA_1 } from "./teste_cena.ts";
import { assert, assertEquals, estado, MESA_URL, porComo, restComo, rpcComo, sql, U } from "./teste_apoio.ts";

const dentro = { ignore: !!MESA_URL };
const MONTADA = Deno.env.get("MESA_VIDA") === "1" && Deno.env.get("MESA_CAIDO") === "1";
const ligada = { ignore: !!MESA_URL && !MONTADA };
const LIGADA = { caido: true, vida: true };
const marcas = (nao_letal: number, letal: number, agravado: number) => ({ nao_letal, letal, agravado });

type Cena = Awaited<ReturnType<typeof cena>>;

/** Um humano de Vigor 3, com 34 de Vida. */
async function ficha(mesa: string, dono = U.jogador): Promise<string> {
  const id = crypto.randomUUID();
  const f = { raca: "humano", corpo: { altura: 1.8, massa: 80 }, atributos: { raciocinio: 3, destreza: 4, forca: 3, vigor: 3 }, equipamento: {} };
  await sql(`insert into public.personagens (id, nome, dono_id, mesa_id, status, ficha)
    values ('${id}', 'Ficha', '${dono}', '${mesa}', 'aprovado', '${JSON.stringify(f)}'::jsonb)`);
  return id;
}

/** Grava as marcas como a tela: o upsert do PostgREST, com a conta de quem está nela. */
async function passar(quem: string | null, personagem_id: string, m: Record<string, number>): Promise<[number, unknown]> {
  const r = await porComo(quem, "/personagem_dano?on_conflict=personagem_id&select=nao_letal,letal,agravado", [{ personagem_id, ...m }],
    "resolution=merge-duplicates,return=representation");
  return [r.status, r.corpo];
}

const le = async (quem: string | null, id: string) =>
  (await restComo(quem, `/personagem_dano?personagem_id=in.(${id})&select=nao_letal,letal,agravado`)).corpo;

const daFicha = (c: Cena, id: string, peca: number, pedido = crypto.randomUUID()) =>
  c.pede({ peca, nome: "Peça", pos: [300, 100 + peca * 4], direcao: [1, 0], lado: 0, dono: 7, escondida: false, origem: { tipo: "ficha", id } },
    pedido, undefined, "por_peca");

Deno.test("a tela lê e grava as marcas: o dono e o Mestre da mesa, e mais ninguém", async () => {
  const c = await cena();
  try {
    const id = await ficha(c.mesa);
    // o jogador2 é colega de mesa, e o `fora`, de mesa nenhuma
    const recusado = async (quem: string | null) => {
      const [status, corpo] = await passar(quem, id, marcas(1, 1, 1)) as [number, any];
      assert([401, 403].includes(status), `${quem}: ${status}`);
      return JSON.stringify([status, corpo]);
    };
    const antes = [await recusado(U.jogador2), await recusado(U.fora), await recusado(null)];
    assert(antes.every((r) => r.includes('"42501"')));
    assertEquals(await le(U.jogador, id), []);
    assertEquals(await passar(U.jogador, id, marcas(1, 2, 3)), [201, [marcas(1, 2, 3)]]);
    // de novo, e a repetição da rede: troca, não soma
    for (let n = 0; n < 2; n++) assertEquals(await passar(U.mestre, id, marcas(20, 15, 0)), [200, [marcas(20, 15, 0)]]);
    for (const quem of [U.jogador, U.mestre]) assertEquals(await le(quem, id), [marcas(20, 15, 0)]);
    // com linha, o colega e o de fora ouvem o mesmo que sem ela
    for (const quem of [U.jogador2, U.fora]) assertEquals(await le(quem, id), []);
    assertEquals([await recusado(U.jogador2), await recusado(U.fora), await recusado(null)], antes);
    assertEquals((await rpcComo(U.jogador, "personagem_dano_na_mesa", { p_mesa: c.mesa, p_personagem: id })).status, 403);
    // o personagem apagado leva a linha, e gravar nele é a recusa de sempre
    await sql(`delete from public.personagens where id = '${id}'`);
    assertEquals(await sql(`select 1 from public.personagem_dano where personagem_id = '${id}'`) ?? [], []);
    assertEquals((await passar(U.mestre, id, marcas(1, 1, 1)))[0], 403);
  } finally {
    await c.parar();
  }
});

Deno.test("a peça entra com as marcas da ficha, desmaiada se elas a deixam em zero, e inteira sem linha", ligada, async () => {
  const c = await cena(LIGADA);
  try {
    const [inteira, ferida, caida] = [await ficha(c.mesa), await ficha(c.mesa), await ficha(c.mesa)];
    await passar(U.jogador, ferida, marcas(5, 6, 7));
    await passar(U.mestre, caida, marcas(20, 15, 0));
    const casos: [string, number, ReturnType<typeof marcas>, boolean][] = [
      [inteira, 10, marcas(0, 0, 0), false],
      [ferida, 30, marcas(5, 6, 7), false],
      [caida, 50, marcas(20, 15, 0), true],
    ];
    for (const [id, peca, m, desmaia] of casos) {
      const pedido = crypto.randomUUID();
      const r = await daFicha(c, id, peca, pedido);
      assertEquals(r.corpo.eventos?.[0].corpo.vida, { maxima: 34, ...m }, r.texto);
      const { recusa } = await c.tenta({ v: 2, tipo: "levantar", peca, como: "agora" });
      assertEquals(recusa, desmaia ? "desmaiada" : "ja_de_pe");
      const { vista } = (await c.jogador()).abriu;
      const vista_da = JSON.parse(vista).pecas.find((p: any) => JSON.stringify(p.vida) === JSON.stringify({ maxima: 34, ...m }));
      assertEquals([vista_da?.desmaiada, vista_da?.de_pe], desmaia ? [true, false] : [undefined, true]);
      // a repetição da rede devolve o que entrou, mesmo que a ficha tenha mudado
      await passar(U.mestre, id, marcas(1, 1, 1));
      assertEquals((await daFicha(c, id, peca, pedido)).corpo.eventos, r.corpo.eventos);
    }
    // a peça não leva nada de volta para a ficha, nem ao encerrar
    await c.faz({ v: 2, tipo: "ferir", peca: 10, dano: 9, marca: "letal", so_derrubar: false });
    assertEquals((await rpcComo(U.mestre, "grid_encerrar_combate", { p_combate: c.combate, p_encerrar: true })).status, 200);
    assertEquals(await le(U.mestre, inteira), [marcas(1, 1, 1)]);
  } finally {
    await c.parar();
  }
});

Deno.test("sem ler o dano, a peça não entra; com a Vida desligada, ele nem se lê", dentro, async () => {
  const c = await cena(LIGADA);
  const log: string[] = [];
  const { error } = console;
  try {
    await c.faz(PECA_1);
    const id = await ficha(c.mesa);
    await passar(U.mestre, id, marcas(3, 0, 0));
    const { nucleo } = c.deps, { banco } = nucleo;
    const antes = await estado(c.combate);
    const responde = (r: () => Promise<Response>) => criarBanco({ urlRest: "http://banco", chave: "x", fetch: r }).danoDaFicha;
    console.error = (...a) => void log.push(a.join(" "));
    // a migração por aplicar, a rede, e a resposta torta
    for (const danoDaFicha of [
      responde(() => Promise.resolve(Response.json({ code: "PGRST202", message: "nada" }, { status: 404 }))),
      responde(() => Promise.reject(new TypeError("caiu"))),
      responde(() => Promise.resolve(Response.json({ letal: 1 }))),
      responde(() => Promise.resolve(new Response("<html>"))),
    ]) {
      nucleo.banco = { ...banco, danoDaFicha };
      const r = await daFicha(c, id, 50);
      assertEquals([r.status, r.corpo], [200, DANO_ILEGIVEL]);
    }
    assertEquals(log, ["PGRST202", "rede", "resposta_torta", "resposta_torta"].map((x) => `mesa-intencao: dano ${x}`));
    // o personagem que saiu da mesa no meio
    nucleo.banco = { ...banco, danoDaFicha: () => Promise.resolve(null) };
    assertEquals((await daFicha(c, id, 50)).corpo.recusa, "ficha_desconhecida");
    assertEquals(await estado(c.combate), antes);
    // desligada, e na criatura e na improvisada, não se pergunta
    let leituras = 0;
    nucleo.banco = { ...banco, danoDaFicha: (...a) => (leituras++, banco.danoDaFicha(...a)) };
    await c.por({ peca: 41, pos: [300, 500], origem: { tipo: "criatura", id: "goblin" } });
    await c.por({ peca: 42, pos: [300, 600] });
    assertEquals(leituras, 0);
    assertEquals((await daFicha(c, id, 50)).corpo.eventos[0].corpo.vida, { maxima: 34, ...marcas(3, 0, 0) });
    assertEquals(leituras, 1);
  } finally {
    console.error = error;
    await c.parar();
  }
  const d = await cena();
  try {
    const id = await ficha(d.mesa);
    d.deps.nucleo.banco = { ...d.deps.nucleo.banco, danoDaFicha: () => Promise.reject(new Error("leu")) };
    assertEquals("vida" in (await daFicha(d, id, 50)).corpo.eventos[0].corpo, false);
  } finally {
    await d.parar();
  }
});
