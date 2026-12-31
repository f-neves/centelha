// O apoio dos testes da função `mesa-intencao`: o PostgREST de verdade na
// frente do Postgres de teste (`supabase/tests/funcao.sh` sobe os dois), o
// motor carregado de `target/mesa/pkg/`, os JWT assinados por uma chave que o
// teste gera (e entrega à função como o JWKS) e as fixtures da mesa.

import nodeAssert from "node:assert/strict";
import { exportJWK, generateKeyPair, importJWK, type JWK, SignJWT } from "jose";
import { criarBanco } from "./banco.ts";
import { criarHandler, type DepsHttp } from "./http.ts";
import { criarVerificador } from "./jwt.ts";
import { abrirFichas, type Cola, type ColaFichas, carregarMotor } from "./motor.ts";
import { type Config, PADRAO } from "./nucleo.ts";
import type { Banco, Motor } from "./tipos.ts";

function ambiente(nome: string): string {
  const v = Deno.env.get(nome);
  if (v === undefined || v === "") throw new Error(`falta a variável ${nome} (veja supabase/tests/funcao.sh)`);
  return v;
}

export const REST = ambiente("POSTGREST_URL");
const SEGREDO = new TextEncoder().encode(ambiente("PGRST_JWT_SECRET"));
const PKG = ambiente("MESA_PKG").replace(/\\/g, "/");
/** Quando definida, os testes chamam a função montada (`cargo xtask mesa --funcao`) rodando neste endereço. */
export const MESA_URL = Deno.env.get("MESA_URL") ?? null;
export const URL_PROJETO = "https://teste.supabase.co";

/** Os usuários que `funcao.sh` põe em `auth.users`. */
export const U = {
  mestre: "aaaaaaaa-0000-0000-0000-000000000001",
  mestre2: "aaaaaaaa-0000-0000-0000-000000000002",
  jogador: "aaaaaaaa-0000-0000-0000-000000000003",
  fora: "aaaaaaaa-0000-0000-0000-000000000004",
  jogador2: "aaaaaaaa-0000-0000-0000-000000000005",
};

// ------------------------------------------------------------------ motor

function urlDeArquivo(caminho: string): URL {
  return new URL(caminho.startsWith("/") ? `file://${caminho}` : `file:///${caminho}`);
}

export const motor: Motor = await (async () => {
  const cola = await import(urlDeArquivo(`${PKG}/centelha_mesa.js`).href) as Cola;
  return carregarMotor(cola, Deno.readFileSync(`${PKG}/centelha_mesa_bg.wasm`));
})();

/** O módulo das fichas, de `cargo xtask fichas`. */
export const fichas = abrirFichas(async () => {
  const pasta = ambiente("FICHAS_PKG").replace(/\\/g, "/");
  const cola = await import(urlDeArquivo(`${pasta}/centelha_fichas.js`).href) as ColaFichas;
  return { cola, bytes: Deno.readFileSync(`${pasta}/centelha_fichas_bg.wasm`) };
});

// ------------------------------------------------------------------- JWT

// As chaves da rodada: de `TESTE_CHAVES` (a função montada, rodando fora, recebe o mesmo JWKS) ou geradas aqui.
const CHAVES = Deno.env.get("TESTE_CHAVES") ? JSON.parse(Deno.env.get("TESTE_CHAVES")!) : null;
const PAR = CHAVES ? null : await generateKeyPair("ES256", { extractable: true });
const PRIVADA = CHAVES ? await importJWK(CHAVES.privada, "ES256") : PAR!.privateKey;
const PUBLICA: JWK = CHAVES
  ? CHAVES.jwks.keys[0]
  : { ...(await exportJWK(PAR!.publicKey)), kid: "teste", alg: "ES256", use: "sig" };
/** O conjunto de chaves públicas que a função recebe (o `SUPABASE_JWKS`). */
export const JWKS = JSON.stringify({ keys: [PUBLICA] });

/** Um JWT de usuário como o do Supabase, assinado pela chave de teste (ES256). */
export function jwtUsuario(
  sub: string,
  extra: { papel?: string; expira?: number | string; audiencia?: string; emissor?: string } = {},
): Promise<string> {
  return new SignJWT({ role: extra.papel ?? "authenticated" })
    .setProtectedHeader({ alg: "ES256", kid: "teste" })
    .setSubject(sub)
    .setAudience(extra.audiencia ?? "authenticated")
    .setIssuer(extra.emissor ?? `${URL_PROJETO}/auth/v1`)
    .setIssuedAt()
    .setExpirationTime(extra.expira ?? "10m")
    .sign(PRIVADA);
}

/** Assina um JWT montado à mão (sem `exp`, sem `sub`, `kid` torto...) com a chave de teste. */
export function assinarComChaveDeTeste(jwt: SignJWT): Promise<string> {
  return jwt.sign(PRIVADA);
}

/** Um JWT para o PostgREST (assinado com o segredo dele, HS256). */
function jwtRest(papel: string, sub?: string): Promise<string> {
  const j = new SignJWT({ role: papel }).setProtectedHeader({ alg: "HS256" }).setExpirationTime("10m");
  return (sub ? j.setSubject(sub) : j).sign(SEGREDO);
}

export const JWT_SERVICO: string = CHAVES?.servico ?? await jwtRest("service_role");

// ------------------------------------------------------------- PostgREST

/** Uma chamada ao PostgREST com a chave do servidor (a RLS não vale). */
export async function rest(caminho: string, init: RequestInit = {}): Promise<Response> {
  return await fetch(`${REST}${caminho}`, {
    ...init,
    headers: {
      authorization: `Bearer ${JWT_SERVICO}`,
      "content-type": "application/json",
      prefer: "return=representation",
      ...(init.headers as Record<string, string> ?? {}),
    },
  });
}

export async function restOk(caminho: string, init: RequestInit = {}): Promise<unknown> {
  const r = await rest(caminho, init);
  const texto = await r.text();
  if (!r.ok) throw new Error(`${caminho}: ${r.status} ${texto.slice(0, 300)}`);
  return texto === "" ? null : JSON.parse(texto);
}

/** Um comando no banco de teste, como o dono dele (`teste_sql` do `apoio.sql`): as linhas de um `select`, ou nulo. */
export async function sql(comando: string): Promise<unknown> {
  return await restOk("/rpc/teste_sql", { method: "POST", body: JSON.stringify({ p_comando: comando }) });
}

/** Uma função do banco chamada como o usuário (JWT do PostgREST com `sub`), como o navegador do Mestre faria. */
export async function rpcComo(
  sub: string | null,
  nome: string,
  args: Record<string, unknown>,
): Promise<{ status: number; corpo: any }> {
  const jwt = sub ? await jwtRest("authenticated", sub) : null;
  const r = await fetch(`${REST}/rpc/${nome}`, {
    method: "POST",
    headers: { "content-type": "application/json", ...(jwt ? { authorization: `Bearer ${jwt}` } : {}) },
    body: JSON.stringify(args),
  });
  const t = await r.text();
  return { status: r.status, corpo: t === "" ? null : JSON.parse(t) };
}

/** Uma leitura direta de tabela pelo PostgREST como o usuário (a RLS e as concessões valem), sem a chave do servidor. */
export async function restComo(sub: string | null, caminho: string): Promise<{ status: number; corpo: any }> {
  const jwt = sub ? await jwtRest("authenticated", sub) : null;
  const r = await fetch(`${REST}${caminho}`, { headers: jwt ? { authorization: `Bearer ${jwt}` } : {} });
  const t = await r.text();
  let corpo: unknown = null;
  try {
    corpo = t === "" ? null : JSON.parse(t);
  } catch { /* não era JSON */ }
  return { status: r.status, corpo };
}

/** Uma escrita direta em tabela pelo PostgREST como o usuário (nulo: sem login). `prefer` é o cabeçalho, se houver. */
export async function porComo(sub: string | null, caminho: string, linhas: unknown[], prefer?: string): Promise<{ status: number; corpo: any }> {
  const jwt = sub ? await jwtRest("authenticated", sub) : null;
  const r = await fetch(`${REST}${caminho}`, {
    method: "POST",
    headers: { "content-type": "application/json", ...(jwt ? { authorization: `Bearer ${jwt}` } : {}), ...(prefer ? { prefer } : {}) },
    body: JSON.stringify(linhas),
  });
  const t = await r.text();
  return { status: r.status, corpo: t === "" ? null : JSON.parse(t) };
}

// -------------------------------------------------------------- a função

export function criarDeps(config: Partial<Config> = {}, banco?: Banco): DepsHttp {
  return {
    nucleo: {
      motor,
      fichas,
      banco: banco ?? criarBanco({ urlRest: REST, chave: JWT_SERVICO }),
      config: { ...PADRAO, ...config },
      agora: () => performance.now(),
      dormir: (ms) => new Promise((resolve) => setTimeout(resolve, ms)),
      acaso: () => Math.random(),
    },
    verificar: criarVerificador({ jwks: JWKS, urlProjeto: URL_PROJETO }),
    origens: ["https://site.exemplo"],
    jogador: true,
  };
}

/** Sobe a função na porta que o sistema der (ou usa a que já roda em `MESA_URL`). */
export function servir(deps: DepsHttp): { url: string; parar: () => Promise<void> } {
  if (MESA_URL) return { url: MESA_URL, parar: () => Promise.resolve() };
  const servidor = Deno.serve({ port: 0, onListen: () => {} }, criarHandler(deps));
  return { url: `http://127.0.0.1:${servidor.addr.port}`, parar: () => servidor.shutdown() };
}

/** Chama a função: `params` na URL, `corpo` é o texto da intenção. */
export async function chamar(
  url: string,
  jwt: string | null,
  params: Record<string, string>,
  corpo?: string | Uint8Array,
  extra: RequestInit = {},
): Promise<{ status: number; corpo: any; texto: string; cabecalhos: Headers }> {
  const r = await fetch(`${url}/?${new URLSearchParams(params)}`, {
    method: "POST",
    headers: { ...(jwt ? { authorization: `Bearer ${jwt}` } : {}) },
    body: corpo,
    ...extra,
  });
  const t = await r.text();
  let json: unknown = null;
  try {
    json = t === "" ? null : JSON.parse(t);
  } catch { /* não era JSON */ }
  return { status: r.status, corpo: json, texto: t, cabecalhos: r.headers };
}

// -------------------------------------------------------------- asserções

export const assert: (valor: unknown, mensagem?: string) => asserts valor = nodeAssert.ok;

/** Igualdade profunda e estrita (o `node:assert/strict`, sem biblioteca de fora). */
export function assertEquals(real: unknown, esperado: unknown, mensagem?: string): void {
  nodeAssert.deepStrictEqual(real, esperado, mensagem);
}

// ---------------------------------------------------------------- dados

export const FIXTURES = new URL("../../../crates/centelha-grid/tests/fixtures/mesa/", import.meta.url);

export function lerFixture(caminho: string): any {
  return JSON.parse(Deno.readTextFileSync(new URL(caminho, FIXTURES)));
}

export const MAPA_TEXTO = Deno.readTextFileSync(new URL("mapa.json", FIXTURES));

/** Uma mesa de teste com o mapa das fixtures, dois Mestres e dois jogadores, que têm o N das fixtures (7 e 8), ou nenhum ainda (`comN` falso). */
export async function novaMesa(mapaTexto = MAPA_TEXTO, comN = true): Promise<{ mesa: string; mapa: string }> {
  const mesa = crypto.randomUUID();
  const mapa = crypto.randomUUID();
  await restOk("/mesas", { method: "POST", body: JSON.stringify([{ id: mesa, nome: "teste", mestre_id: U.mestre }]) });
  await restOk("/mesa_membros", {
    method: "POST",
    body: JSON.stringify([
      { mesa_id: mesa, user_id: U.mestre, papel: "mestre" },
      { mesa_id: mesa, user_id: U.mestre2, papel: "mestre" },
      { mesa_id: mesa, user_id: U.jogador, papel: "jogador" },
      { mesa_id: mesa, user_id: U.jogador2, papel: "jogador" },
    ]),
  });
  await restOk("/grid_mapa", {
    method: "POST",
    body: JSON.stringify([{ id: mapa, mesa_id: mesa, nome: "sala", texto: mapaTexto, criado_por: U.mestre }]),
  });
  if (comN) {
    await sql(`insert into public.grid_jogador (mesa_id, n, usuario) values
      ('${mesa}', 7, '${U.jogador}'), ('${mesa}', 8, '${U.jogador2}')`);
  }
  return { mesa, mapa };
}

/** O estado do combate como o Mestre o lê (`grid_visao_atual`). */
export async function estado(combate: string): Promise<{ seq: number; hash: string; instantaneo: string }> {
  const r = await rpcComo(U.mestre, "grid_visao_atual", { p_combate: combate });
  if (r.status !== 200) throw new Error(`grid_visao_atual: ${r.status} ${JSON.stringify(r.corpo)}`);
  return { seq: r.corpo.combate.seq, hash: r.corpo.hash, instantaneo: r.corpo.instantaneo };
}

/** Os `seq` dos bases do combate, do mais novo ao mais velho. */
export async function bases(combate: string): Promise<number[]> {
  const r = await restOk("/rpc/grid_historico", {
    method: "POST",
    body: JSON.stringify({ p_combate: combate, p_base: null }),
  }) as { bases: number[] };
  return r.bases;
}

export async function contar(tabela: string, combate: string): Promise<number> {
  const linhas = await restOk(`/${tabela}?combate_id=eq.${combate}&select=combate_id`) as unknown[];
  return linhas.length;
}
