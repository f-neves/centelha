// O Tick que a tela mostrava, no pedido de fechá-lo (`&tick=`), contra o Postgres de teste: duas abas do Mestre fecham um só.

import { assertEquals, chamar } from "./teste_apoio.ts";
import { cena, desfazer, marcas, PECA_1 } from "./teste_cena.ts";

const FECHAR = '{"v":1,"tipo":"fechar_tick"}';
const JA = { recusa: "tick_ja_fechado", frase: "Outra tela já fechou este Tick." };

async function mesaDePe() {
  const c = await cena();
  await c.faz(PECA_1);
  const fecha = (tick?: number | string, id: string = crypto.randomUUID()) =>
    chamar(c.url, c.jwt, { acao: "intencao", combate: c.combate, id, ...(tick === undefined ? {} : { tick: String(tick) }) }, FECHAR);
  const primeiro = await fecha();
  return { ...c, fecha, agora: (primeiro.corpo.eventos[0].tick as number) + 1 };
}
const fechou = (r: { corpo: any }) => r.corpo.eventos?.find((e: any) => e.tipo === "tick")?.tick ?? r.corpo;

Deno.test("dois pedidos juntos do mesmo Tick fecham um só, vinte vezes seguidas", async () => {
  const c = await mesaDePe();
  try {
    for (let i = 0; i < 20; i++) {
      const tick = c.agora + i, antes = await c.seq();
      const juntos = (await Promise.all([c.fecha(tick), c.fecha(tick)])).map(fechou);
      assertEquals(juntos.filter((r) => r === tick).length, 1, `volta ${i}: ${JSON.stringify(juntos)}`);
      assertEquals(juntos.find((r) => r !== tick), JA, `volta ${i}`);
      assertEquals(await c.seq(), antes + 1, "um evento só");
    }
  } finally {
    await c.parar();
  }
});

Deno.test("dois seguidos da mesma aba fecham dois, e o atrasado da outra não grava", async () => {
  const c = await mesaDePe();
  try {
    assertEquals([fechou(await c.fecha(c.agora)), fechou(await c.fecha(c.agora + 1))], [c.agora, c.agora + 1]);
    const antes = [await c.seq(), await c.jogador()];
    assertEquals(fechou(await c.fecha(c.agora)), JA);
    assertEquals([await c.seq(), await c.jogador()], antes, "nada se grava nem se avisa");
  } finally {
    await c.parar();
  }
});

Deno.test("o mesmo pedido repetido pela rede devolve os eventos dele, mesmo com a mesa já noutro Tick", async () => {
  const c = await mesaDePe();
  try {
    const id = crypto.randomUUID();
    const primeira = (await c.fecha(c.agora, id)).corpo;
    assertEquals(fechou(await c.fecha(c.agora + 1)), c.agora + 1);
    assertEquals((await c.fecha(c.agora, id)).corpo, primeira);
  } finally {
    await c.parar();
  }
});

Deno.test("com o Tick desfeito noutra aba, a que mostra o seguinte não fecha o anterior", async () => {
  const c = await mesaDePe();
  try {
    await c.fecha(c.agora);
    const n = await c.seq();
    assertEquals(marcas(await c.faz(desfazer(n))), [[n + 1, "desfeito", n]]);
    assertEquals(fechou(await c.fecha(c.agora + 1)), { recusa: "tick_ja_fechado", frase: "Outra tela voltou a um Tick anterior." });
    assertEquals(fechou(await c.fecha(c.agora)), c.agora);
  } finally {
    await c.parar();
  }
});

Deno.test("sem o campo, a página antiga fecha o que houver; noutra intenção ele não conta; torto, é 400", async () => {
  const c = await mesaDePe();
  try {
    assertEquals([fechou(await c.fecha()), fechou(await c.fecha())], [c.agora, c.agora + 1]);
    const vira = await chamar(c.url, c.jwt, { acao: "intencao", combate: c.combate, id: crypto.randomUUID(), tick: "0" },
      '{"v":1,"tipo":"virar","peca":1,"direcao":[0,1]}');
    assertEquals(vira.corpo.eventos?.[0].tipo, "virada", vira.texto);
    for (const t of ["", "-1", "1.5", "01", "x"]) assertEquals((await c.fecha(t)).status, 400, t);
  } finally {
    await c.parar();
  }
});
