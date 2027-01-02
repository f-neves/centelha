// A função `mesa-intencao` do Edge do Supabase: o motor da mesa em
// WebAssembly (ADR 0017) com o banco do Grid (`supabase/migracoes/grid-mesa.sql`).
//
// Este arquivo só liga as peças com o ambiente. Ele importa as colas e os
// WebAssembly embutidos (o da mesa ao subir, o das fichas quando alguém põe uma
// peça por elas), que `cargo xtask mesa --funcao` põe ao lado dele: por
// isso só é montado e checado no pacote da função, e os testes usam os outros
// módulos direto. O ambiente que a plataforma injeta:
//   SUPABASE_URL, SUPABASE_JWKS, SUPABASE_PUBLISHABLE_KEYS (ou SUPABASE_ANON_KEY),
//   SUPABASE_SECRET_KEYS (ou SUPABASE_SERVICE_ROLE_KEY).
// O que se define com `supabase secrets set`: MESA_ORIGENS (as origens do
// navegador, separadas por vírgula; não é segredo) e MESA_JOGADOR (`1` abre a
// mesa aos jogadores; sem ela, a ação `jogada` não existe), MESA_CHAO (`1` faz o
// combate NOVO nascer sem mostrar aos jogadores o chão que o grupo não viu; os que já
// existem seguem como nasceram, com ela ou sem ela), MESA_OBJETOS (`1` deixa nascer combate em mapa com
// objetos e o Mestre pôr objetos nos outros; o que já tem segue), MESA_CAIDO (`1` deixa derrubar
// peças e levantá-las; sem ela, a que ficou caída no combate ainda se levanta), MESA_VIDA (`1`, só com a
// MESA_CAIDO, deixa anotar a Vida e as condições das peças; o combate que já as tem segue), MESA_PAREDE (`1`, só com a
// MESA_VIDA, deixa nascer combate em mapa com teto e pôr peça que escala) e MESA_VARREDURA (`1`
// apaga as imagens órfãs das peças a cada combate novo; `varredura.ts`).

import * as cola from "./centelha_mesa.js";
import { WASM_BASE64 } from "./wasm_embutido.ts";
import { criarBanco } from "./banco.ts";
import { criarHandler } from "./http.ts";
import { criarVerificador } from "./jwt.ts";
import { abrirFichas, carregarMotor, deBase64 } from "./motor.ts";
import { lerChaves, PADRAO } from "./nucleo.ts";
import { varrerSemFalhar } from "./varredura.ts";

// A plataforma segura o isolado até a promessa acabar, com a resposta já entregue.
declare const EdgeRuntime: { waitUntil(p: Promise<unknown>): void } | undefined;

function chaveDe(dicionario: string | undefined, antiga: string | undefined): string {
  if (dicionario) {
    try {
      const j = JSON.parse(dicionario) as Record<string, string>;
      const valor = j["default"] ?? Object.values(j)[0];
      if (valor) return valor;
    } catch { /* cai na chave antiga */ }
  }
  return antiga ?? "";
}

const urlProjeto = Deno.env.get("SUPABASE_URL") ?? "";
const chaveServidor = chaveDe(
  Deno.env.get("SUPABASE_SECRET_KEYS"),
  Deno.env.get("SUPABASE_SERVICE_ROLE_KEY"),
);
const chavePublica = chaveDe(
  Deno.env.get("SUPABASE_PUBLISHABLE_KEYS"),
  Deno.env.get("SUPABASE_ANON_KEY"),
);

// O WebAssembly compila uma vez por isolado, no carregamento.
const motor = carregarMotor(cola, deBase64(WASM_BASE64));

const fichas = abrirFichas(async () => {
  const [cola, embutido] = await Promise.all([import("./centelha_fichas.js"), import("./fichas_embutido.ts")]);
  return { cola, bytes: deBase64(embutido.WASM_BASE64) };
});

// `MESA_REST_URL` só existe nos testes (o PostgREST direto, sem o `/rest/v1` do gateway).
const urlRest = Deno.env.get("MESA_REST_URL") ?? `${urlProjeto.replace(/\/$/, "")}/rest/v1`;

const banco = criarBanco({ urlRest, chave: chaveServidor });
// `MESA_ARQUIVOS_URL` só existe nos testes.
const urlArquivos = Deno.env.get("MESA_ARQUIVOS_URL") ?? `${urlProjeto.replace(/\/$/, "")}/storage/v1`;

function depoisDoCombateNovo() {
  const p = varrerSemFalhar({ banco, urlArquivos, chave: chaveServidor });
  if (typeof EdgeRuntime !== "undefined") EdgeRuntime.waitUntil(p);
}

const handler = criarHandler({
  nucleo: {
    motor,
    fichas,
    banco,
    config: {
      ...PADRAO,
      ...lerChaves((nome) => Deno.env.get(nome)),
    },
    agora: () => performance.now(),
    dormir: (ms) => new Promise((resolve) => setTimeout(resolve, ms)),
    acaso: () => Math.random(),
  },
  verificar: criarVerificador({
    jwks: Deno.env.get("SUPABASE_JWKS"),
    urlProjeto,
    chavePublica,
  }),
  origens: (Deno.env.get("MESA_ORIGENS") ?? "").split(",").map((s) => s.trim()).filter(Boolean),
  jogador: Deno.env.get("MESA_JOGADOR") === "1",
  depoisDoCombateNovo: Deno.env.get("MESA_VARREDURA") === "1" ? depoisDoCombateNovo : undefined,
});

// `MESA_PORTA` também só existe nos testes: no Edge, `Deno.serve(handler)` é o que vale.
const porta = Deno.env.get("MESA_PORTA");
if (porta) Deno.serve({ port: Number(porta) }, handler);
else Deno.serve(handler);
