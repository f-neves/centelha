// O usuário do pedido, tirado do JWT: nunca do corpo. A plataforma já barra o
// JWT inválido (`verify_jwt`), mas esse cabeçalho também aceita a chave
// publicável sozinha, então a função confere o JWT de novo e pega o `sub`.
//
// Duas formas: local, pelo JWKS do projeto (chave assimétrica, sem ir à
// rede), ou, para o JWT assinado com o segredo antigo (HS256), perguntando ao
// serviço de contas (`/auth/v1/user`), uma ida a mais.

import { createLocalJWKSet, decodeProtectedHeader, type JSONWebKeySet, jwtVerify } from "jose";

export type Verificador = (token: string) => Promise<string | null>;

const UUID = /^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/;

export interface OpcoesJwt {
  /** O conjunto de chaves públicas (`SUPABASE_JWKS`), em JSON; vazio, sem verificação local. */
  jwks?: string;
  /** `https://<ref>.supabase.co`: o emissor é `<url>/auth/v1`, e é daqui que vem o `/auth/v1/user`. */
  urlProjeto: string;
  /** A chave publicável (ou anon), para perguntar ao serviço de contas. */
  chavePublica?: string;
  fetch?: typeof fetch;
}

export function criarVerificador(opcoes: OpcoesJwt): Verificador {
  const buscar = opcoes.fetch ?? fetch;
  let conjunto: ReturnType<typeof createLocalJWKSet> | null = null;
  if (opcoes.jwks && opcoes.jwks.trim() !== "") {
    try {
      const j = JSON.parse(opcoes.jwks) as JSONWebKeySet;
      if (Array.isArray(j.keys) && j.keys.length > 0) conjunto = createLocalJWKSet(j);
    } catch { /* JWKS torto: cai para o serviço de contas */ }
  }

  async function local(token: string): Promise<string | null> {
    try {
      const { payload } = await jwtVerify(token, conjunto!, {
        algorithms: ["ES256", "RS256", "EdDSA"],
        audience: "authenticated",
        issuer: `${opcoes.urlProjeto.replace(/\/$/, "")}/auth/v1`,
        // Sem validade o token valeria para sempre; sem `sub` não há usuário.
        requiredClaims: ["exp", "sub"],
      });
      return sub(payload.sub, payload.role);
    } catch {
      return null;
    }
  }

  async function servico(token: string): Promise<string | null> {
    try {
      const r = await buscar(`${opcoes.urlProjeto.replace(/\/$/, "")}/auth/v1/user`, {
        headers: { authorization: `Bearer ${token}`, apikey: opcoes.chavePublica ?? "" },
        signal: AbortSignal.timeout(5_000),
      });
      if (!r.ok) return null;
      const u = await r.json();
      return sub(u?.id, "authenticated");
    } catch {
      return null;
    }
  }

  return async (token) => {
    let alg = "";
    try {
      alg = decodeProtectedHeader(token).alg ?? "";
    } catch {
      return null;
    }
    // O JWKS só vale para o que ele assina; o segredo antigo (HS256) é do serviço de contas.
    if (conjunto && ["ES256", "RS256", "EdDSA"].includes(alg)) return await local(token);
    if (alg === "HS256") return await servico(token);
    return null;
  };
}

function sub(valor: unknown, papel: unknown): string | null {
  if (papel !== "authenticated") return null;
  return typeof valor === "string" && UUID.test(valor) ? valor : null;
}
