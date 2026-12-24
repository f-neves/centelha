// A função com o motor da mesa só, aberto no carregamento, como a `mesa-intencao` de hoje: a base da medida.
import * as mesa from "./centelha_mesa.js";
import { WASM_BASE64 } from "./wasm_embutido.ts";

mesa.initSync({ module: Uint8Array.from(atob(WASM_BASE64), (c) => c.charCodeAt(0)) });

Deno.serve(() => Response.json({ pronta: true }));
