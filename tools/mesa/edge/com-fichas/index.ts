// A mesma função com o módulo das fichas ao lado, que só abre no pedido que põe uma peça.
import * as mesa from "./centelha_mesa.js";
import { WASM_BASE64 } from "./wasm_embutido.ts";

const bytes = (b64: string) => Uint8Array.from(atob(b64), (c) => c.charCodeAt(0));
mesa.initSync({ module: bytes(WASM_BASE64) });

let aberto: Promise<typeof import("./centelha_fichas.js")> | undefined;
async function abre() {
  const [cola, embutido] = await Promise.all([import("./centelha_fichas.js"), import("./fichas_embutido.ts")]);
  cola.initSync({ module: bytes(embutido.WASM_BASE64) });
  return cola;
}

// Corpo vazio: não abre o módulo. `{` no começo: uma ficha. O resto: o id de uma criatura.
Deno.serve(async (pedido: Request) => {
  const corpo = await pedido.text();
  if (corpo === "") return Response.json({ pronta: true });
  const inicio = performance.now();
  const fichas = await (aberto ??= abre());
  const aberta = performance.now();
  const conta = () => corpo.startsWith("{") ? fichas.numeros_da_ficha(corpo) : fichas.numeros_da_criatura(corpo);
  const peca = conta();
  const primeira = performance.now();
  const VEZES = 20;
  for (let i = 0; i < VEZES; i++) conta();
  const fim = performance.now();
  return Response.json({
    peca,
    abrir: aberta - inicio,
    primeira: primeira - aberta,
    seguinte: (fim - primeira) / VEZES,
  });
});
