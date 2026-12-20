// Entra numa conta de teste do projeto e grava só o token de acesso (1 hora),
// para a prova real da função da mesa (`prova-real.mjs`). Quem roda é o dono da
// conta, no terminal dele: a senha é pedida aqui, sem eco, e nunca vai para
// outro lugar além do pedido de entrada do próprio Supabase. Nenhuma sessão
// de assistente digita senha nem lê o arquivo gravado.
//
//   node tools/mesa-banco/token.mjs --url https://<ref>.supabase.co --chave <chave publicável> --saida <arquivo>
//   node tools/mesa-banco/token.mjs ... --sessao       (em vez da senha: cola a sessão JSON que o site guarda no navegador)
//
// A chave publicável é a pública do projeto (a mesma que o site usa). O arquivo
// de saída tem de ficar FORA de qualquer repositório git: o script recusa o
// contrário. O `--sessao` serve para a conta que entra só por link: no
// navegador, com a conta aberta no site, o `localStorage` guarda a sessão em
// `sb-<ref>-auth-token`.

import { execFileSync } from "node:child_process";
import { chmodSync, mkdirSync, writeFileSync } from "node:fs";
import { dirname, resolve } from "node:path";

function argumentos() {
  const a = process.argv.slice(2);
  const r = { sessao: false };
  for (let i = 0; i < a.length; i++) {
    if (a[i] === "--sessao") r.sessao = true;
    else if (a[i] === "--url") r.url = a[++i];
    else if (a[i] === "--chave") r.chave = a[++i];
    else if (a[i] === "--saida") r.saida = a[++i];
    else throw new Error(`argumento desconhecido: ${a[i]}`);
  }
  if (!r.url || !r.chave || !r.saida) throw new Error("uso: --url <url do projeto> --chave <chave publicável> --saida <arquivo> [--sessao]");
  return r;
}

function foraDeRepositorio(arquivo) {
  const pasta = dirname(resolve(arquivo));
  mkdirSync(pasta, { recursive: true });
  try {
    execFileSync("git", ["-C", pasta, "rev-parse", "--show-toplevel"], { stdio: "pipe" });
  } catch {
    return true; // não é um repositório
  }
  return false;
}

/** Lê uma linha sem mostrar o que se digita (ou cola). */
function lerOculto(pergunta) {
  return new Promise((ok) => {
    const { stdin, stdout } = process;
    if (!stdin.isTTY) throw new Error("preciso de um terminal de verdade para pedir isto sem eco");
    stdout.write(pergunta);
    stdin.setRawMode(true);
    stdin.resume();
    stdin.setEncoding("utf8");
    let s = "";
    const aoReceber = (blocos) => {
      for (const c of blocos) {
        if (c === "\r" || c === "\n") {
          stdin.setRawMode(false);
          stdin.pause();
          stdin.off("data", aoReceber);
          stdout.write("\n");
          return ok(s);
        }
        if (c === "\u0003") process.exit(130);
        if (c === "\u007f" || c === "\b") s = s.slice(0, -1);
        else s += c;
      }
    };
    stdin.on("data", aoReceber);
  });
}

function lerLinha(pergunta) {
  return new Promise((ok) => {
    process.stdout.write(pergunta);
    process.stdin.setEncoding("utf8");
    process.stdin.resume();
    process.stdin.once("data", (d) => {
      process.stdin.pause();
      ok(String(d).trim());
    });
  });
}

const args = argumentos();
if (!foraDeRepositorio(args.saida)) {
  console.error("recusado: o arquivo de saída fica dentro de um repositório git. Escolha uma pasta fora dele.");
  process.exit(1);
}
const base = args.url.replace(/\/$/, "");
let acesso;
if (args.sessao) {
  const colado = await lerOculto("Cole a sessão JSON (a linha inteira de sb-...-auth-token) e tecle Enter: ");
  const sessao = JSON.parse(colado);
  acesso = { access_token: sessao.access_token, expires_at: sessao.expires_at, user: sessao.user };
} else {
  const email = await lerLinha("E-mail da conta de teste: ");
  const senha = await lerOculto("Senha (não aparece): ");
  const r = await fetch(`${base}/auth/v1/token?grant_type=password`, {
    method: "POST",
    headers: { apikey: args.chave, "content-type": "application/json" },
    body: JSON.stringify({ email, password: senha }),
  });
  const j = await r.json();
  if (!r.ok) {
    console.error(`o Supabase recusou a entrada (${r.status}): ${j.msg ?? j.error_description ?? j.error ?? "sem detalhe"}`);
    process.exit(1);
  }
  acesso = j;
}
if (!acesso.access_token) {
  console.error("não veio token de acesso");
  process.exit(1);
}
writeFileSync(
  args.saida,
  JSON.stringify({ access_token: acesso.access_token, expires_at: acesso.expires_at ?? null, user_id: acesso.user?.id ?? null }),
  { mode: 0o600 },
);
try {
  chmodSync(args.saida, 0o600);
} catch { /* no Windows o modo não vale */ }
const vence = acesso.expires_at ? new Date(acesso.expires_at * 1000).toLocaleString("pt-BR") : "em cerca de 1 hora";
console.log(`token gravado em ${resolve(args.saida)} (usuário ${acesso.user?.id ?? "?"}, vale até ${vence}). O conteúdo não foi mostrado.`);
