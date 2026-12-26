// Apaga UMA ficha que uma prova interrompida deixou, pelo id que está em `target/mesa/fichas-da-prova.txt`.
//
//   node tools/mesa-banco/limpar-ficha.mjs --url <url> --chave <chave publicável> --mestre <arquivo do token> --id <uuid> [--apagar]
//
// Sem `--apagar`, só lê e diz o que faria. A ficha tem de ser da conta do token e ter o nome da prova; a mesa pode já não
// existir (apagá-la só tira o vínculo). O pedido de apagar leva o id, o dono e o nome juntos: se a ficha mudar depois da leitura, ela fica.

import { readFileSync } from "node:fs";
import { NOME_DA_FICHA } from "./por-peca.mjs";

const args = Object.fromEntries(process.argv.slice(2).map((v, i, a) => (v.startsWith("--") ? [v.slice(2), a[i + 1] ?? true] : null)).filter(Boolean));
if (!args.url || !args.chave || !args.mestre || !/^[0-9a-f]{8}(-[0-9a-f]{4}){3}-[0-9a-f]{12}$/.test(args.id ?? "")) {
  console.error("uso: --url <url> --chave <chave publicável> --mestre <arquivo do token> --id <uuid> [--apagar]");
  process.exit(2);
}
const { access_token, user_id } = JSON.parse(readFileSync(args.mestre, "utf8"));
const pedir = async (method, resto) => {
  const r = await fetch(`${args.url.replace(/\/$/, "")}/rest/v1/personagens?id=eq.${args.id}${resto}`, {
    method,
    headers: { apikey: args.chave, authorization: `Bearer ${access_token}`, prefer: "return=representation" },
  });
  return { status: r.status, corpo: await r.json().catch(() => null) };
};
/** Diz o que fez e devolve a saída do programa: sair no meio, com a conexão aberta, derruba o Node no Windows. */
async function limpar() {
  const parar = (porque) => (console.error(`NADA foi apagado: ${porque}`), 1);
  const lida = await pedir("GET", "&select=id,dono_id,nome");
  if (lida.status !== 200) return parar(`a leitura deu ${lida.status}`);
  if (lida.corpo.length === 0) return parar("a ficha não existe, ou não é desta conta");
  if (!user_id || lida.corpo[0].dono_id !== user_id) return parar("o dono não é a conta do token");
  if (lida.corpo[0].nome !== NOME_DA_FICHA) return parar("o nome não é o da ficha da prova");
  if (!args.apagar) {
    console.log(`é a ficha da prova ${args.id}: rode de novo com --apagar`);
    return 0;
  }
  const d = await pedir("DELETE", `&${new URLSearchParams({ dono_id: `eq.${user_id}`, nome: `eq.${NOME_DA_FICHA}`, select: "id" })}`);
  const resta = await pedir("GET", "&select=id");
  const ok = d.status === 200 && d.corpo?.length === 1 && d.corpo[0].id === args.id && resta.status === 200 && resta.corpo.length === 0;
  console.log(ok ? `apagada: ${args.id}` : `CONFIRA ${args.id}: o pedido deu ${d.status}, ${d.corpo?.length ?? "?"} linha(s)`);
  return ok ? 0 : 1;
}
process.exitCode = await limpar();
