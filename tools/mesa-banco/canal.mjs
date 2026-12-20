// Um cliente mínimo do Realtime do Supabase (protocolo Phoenix, versão 1.0.0 do
// serializador), só o que a prova real da vista precisa: entrar num tópico de
// Broadcast (privado ou não), guardar as mensagens que chegam, mandar um
// Broadcast e fechar. Usa o `WebSocket` do Node (22 ou mais novo), sem
// dependência. Nunca imprime o token: ele só vai no `phx_join`.
//
// O tópico do protocolo é `realtime:<tópico>`; a política de `realtime.messages`
// vê o `<tópico>` (sem o prefixo).

/** Abre o socket e entra no tópico. Devolve o canal; `canal.pronto` resolve `{ok, motivo}`. */
export function abrirCanal({ url, chaveApi, token, topico, privado = true, presenca = false, esperaMs = 10000 }) {
  const ws = new WebSocket(
    `${url.replace(/^http/, "ws")}/realtime/v1/websocket?apikey=${encodeURIComponent(chaveApi)}&vsn=1.0.0`,
  );
  const mensagens = []; // os Broadcast recebidos: { evento, payload, em }
  const sistema = []; // o que o servidor disse que não é Broadcast (erros, fechamento)
  let ref = 0;
  let refJoin = null;
  let resolver = null;
  let batida = null;
  let aberto = false;
  let decidido = false;
  const pronto = new Promise((resolve) => {
    resolver = (r) => {
      if (decidido) return;
      decidido = true;
      resolve(r);
    };
  });
  const enviar = (m) => ws.send(JSON.stringify(m));

  const prazo = setTimeout(() => resolver({ ok: false, motivo: "sem resposta ao phx_join" }), esperaMs);
  ws.addEventListener("open", () => {
    aberto = true;
    refJoin = String(++ref);
    enviar({
      topic: `realtime:${topico}`,
      event: "phx_join",
      payload: {
        config: {
          broadcast: { self: false, ack: false },
          presence: { key: presenca ? "prova" : "", enabled: presenca },
          postgres_changes: [],
          private: privado,
        },
        access_token: token,
      },
      ref: refJoin,
      join_ref: refJoin,
    });
    batida = setInterval(() => enviar({ topic: "phoenix", event: "heartbeat", payload: {}, ref: String(++ref) }), 25000);
  });
  ws.addEventListener("message", (ev) => {
    let m;
    try {
      m = JSON.parse(typeof ev.data === "string" ? ev.data : Buffer.from(ev.data).toString("utf8"));
    } catch {
      return;
    }
    if (m.event === "phx_reply" && m.ref === refJoin) {
      const st = m.payload?.status;
      resolver(st === "ok" ? { ok: true } : { ok: false, motivo: String(m.payload?.response?.reason ?? JSON.stringify(m.payload?.response ?? m.payload).slice(0, 200)) });
    } else if (m.event === "broadcast") {
      mensagens.push({ evento: m.payload?.event, payload: m.payload?.payload, em: performance.now() });
    } else if (m.event !== "phx_reply" && m.topic !== "phoenix") {
      sistema.push({ evento: m.event, payload: m.payload });
      if (m.event === "phx_error" || m.event === "phx_close" || (m.event === "system" && m.payload?.status === "error")) {
        resolver({ ok: false, motivo: String(m.payload?.message ?? m.event).slice(0, 200) });
      }
    }
  });
  ws.addEventListener("error", () => resolver({ ok: false, motivo: aberto ? "erro no socket" : "o socket não abriu" }));
  ws.addEventListener("close", () => resolver({ ok: false, motivo: "o socket fechou" }));

  return {
    pronto: pronto.finally(() => clearTimeout(prazo)),
    mensagens,
    sistema,
    /** Manda um Broadcast (a prova mostra que o jogador não pode mandar no tópico do Grid). */
    mandar(evento, payload) {
      enviar({
        topic: `realtime:${topico}`,
        event: "broadcast",
        payload: { type: "broadcast", event: evento, payload },
        ref: String(++ref),
        join_ref: refJoin,
      });
    },
    fechar() {
      clearInterval(batida);
      clearTimeout(prazo);
      try {
        ws.close();
      } catch { /* já fechado */ }
    },
  };
}

/** Espera até `ms` que `condicao()` seja verdadeira (olha a cada 25 ms). */
export async function esperar(condicao, ms) {
  const fim = performance.now() + ms;
  while (performance.now() < fim) {
    if (condicao()) return true;
    await new Promise((r) => setTimeout(r, 25));
  }
  return condicao();
}
