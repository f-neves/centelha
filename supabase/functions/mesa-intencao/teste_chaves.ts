// Gera, para uma rodada de teste, o par de chaves ES256 dos JWT de usuário (o
// JWKS vai para a função montada, a chave privada para o teste) e o JWT de
// `service_role` que o PostgREST aceita (assinado com o segredo da rodada).
// Escreve um JSON na saída: `funcao.sh` o põe em `TESTE_CHAVES`.

import { exportJWK, generateKeyPair, SignJWT } from "jose";

const par = await generateKeyPair("ES256", { extractable: true });
const privada = { ...(await exportJWK(par.privateKey)), kid: "teste", alg: "ES256" };
const publica = { ...(await exportJWK(par.publicKey)), kid: "teste", alg: "ES256", use: "sig" };
const segredo = new TextEncoder().encode(Deno.env.get("PGRST_JWT_SECRET") ?? "");
const servico = await new SignJWT({ role: "service_role" })
  .setProtectedHeader({ alg: "HS256" })
  .setExpirationTime("2h")
  .sign(segredo);
console.log(JSON.stringify({ privada, jwks: { keys: [publica] }, servico }));
