// A Vida e as condições (ADR 0021), na função `mesa-intencao`, contra o Postgres de teste, com o WebAssembly de `cargo xtask mesa`:
// nenhuma mesa as liga ainda, e nenhum gesto delas chega ao banco.

import { VIDA_DESLIGADA } from "./nucleo.ts";
import { cena, PECA_1 } from "./teste_cena.ts";
import { assertEquals, estado, jwtUsuario, lerFixture, U } from "./teste_apoio.ts";

const GESTOS = [
  "ferir",
  "ferir-so-derrubar",
  "curar",
  "curar-agravado",
  "ajustar-vida",
  "ajustar-vida-tirar",
  "marcar",
  "marcar-oculta",
  "desmarcar",
  "nao-desmaia",
  "nao-desmaia-desligar",
  "mostrar-vida",
  "por-com-vida",
].map((nome) => lerFixture(`intencoes/${nome}.json`));

Deno.test("nenhum gesto da Vida nem das condições se grava", async () => {
  const c = await cena();
  try {
    await c.faz(PECA_1);
    const antes = await estado(c.combate);
    for (const i of GESTOS) assertEquals(await c.tenta(i), VIDA_DESLIGADA, i.tipo);
    const [por] = GESTOS.slice(-1);
    assertEquals(await c.tenta({ ...por, v: 2, tipo: "por_escondida" }), VIDA_DESLIGADA);
    assertEquals(await estado(c.combate), antes);
    // ao jogador responde o motor, o mesmo na peça dele e na que não existe
    for (const peca of [1, 9]) {
      const r = await c.pede({ ...GESTOS[0], peca }, undefined, await jwtUsuario(U.jogador), "jogada");
      assertEquals([r.status, r.corpo.recusa], [200, "so_mestre"]);
    }
    assertEquals(await estado(c.combate), antes);
    // sem a Vida no corpo, a peça entra como sempre
    const { vida: _, ...corpo } = por.corpo;
    assertEquals((await c.faz({ ...por, corpo })).map((e) => e.tipo), ["colocada"]);
  } finally {
    await c.parar();
  }
});
