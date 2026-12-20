// O `canal.mjs` com um WebSocket de mentira: o que conta como "o servidor recusou" (resposta de erro ou evento de
// sistema de erro, também logo depois do ok) e o que é falha de transporte (o socket não abre, fecha, não responde, ou
// o canal cai sem recusa). A prova real só aceita "não entra" quando a recusa é do servidor.
//   node tools/mesa-banco/canal-teste.mjs
import { abrirCanal } from "./canal.mjs";
class Falso {
  static roteiro = null;
  constructor() { this.l = {}; this.enviados = []; queueMicrotask(() => Falso.roteiro(this)); }
  addEventListener(t, f) { (this.l[t] ??= []).push(f); }
  emit(t, d) { (this.l[t] ?? []).forEach((f) => f(d)); }
  send(x) { this.enviados.push(JSON.parse(x)); }
  close() {}
}
globalThis.WebSocket = Falso;
const base = { url: "https://x.supabase.co", chaveApi: "k", token: "t", topico: "combate:a:jogadores", gracaMs: 100, esperaMs: 400 };
const caso = async (nome, roteiro, esperado) => {
  Falso.roteiro = roteiro;
  const c = abrirCanal(base);
  const r = await c.pronto; c.fechar();
  const ok = Object.entries(esperado).every(([k, v]) => r[k] === v);
  console.log(ok ? "ok    " : "FALHOU", nome, JSON.stringify(r));
  if (!ok) process.exitCode = 1;
};
const reply = (ws, status, resp = {}) => { const j = ws.enviados.at(-1); ws.emit("message", { data: JSON.stringify({ topic: j.topic, event: "phx_reply", ref: j.ref, payload: { status, response: resp } }) }); };
await caso("entra", (ws) => { ws.emit("open"); queueMicrotask(() => reply(ws, "ok")); }, { ok: true, recusado: false });
await caso("recusa por phx_reply", (ws) => { ws.emit("open"); queueMicrotask(() => reply(ws, "error", { reason: "Unauthorized" })); }, { ok: false, recusado: true });
await caso("recusa por system depois do ok", (ws) => { ws.emit("open"); queueMicrotask(() => { reply(ws, "ok"); ws.emit("message", { data: JSON.stringify({ topic: "realtime:x", event: "system", payload: { status: "error", message: "Unauthorized" } }) }); }); }, { ok: false, recusado: true });
await caso("socket não abre", (ws) => { ws.emit("error", {}); }, { ok: false, recusado: false });
await caso("sem resposta", (ws) => { ws.emit("open"); }, { ok: false, recusado: false });
await caso("fecha sem recusa", (ws) => { ws.emit("open"); queueMicrotask(() => ws.emit("close", {})); }, { ok: false, recusado: false });
await caso("canal cai (phx_close) sem recusa", (ws) => { ws.emit("open"); queueMicrotask(() => ws.emit("message", { data: JSON.stringify({ topic: "realtime:x", event: "phx_close", payload: {} }) })); }, { ok: false, recusado: false });
