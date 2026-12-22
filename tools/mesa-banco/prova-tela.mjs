// A prova real da tela da mesa do Mestre (tarefa 136): a página `mesa/combate/?id=` publicada, aberta num navegador de
// prova com a sessão de uma conta de teste, contra o projeto real do Supabase. Cria uma mesa de teste, um mapa e um
// combate, passa uns gestos do Mestre pela tela (a função `mesa-intencao`), faz o Mestre agir "em outra tela" (a mesma
// função, por script) para o canal e a leitura por número entregarem, confere o estado da tela com o do banco, mede os
// tempos e APAGA a mesa no fim (o `on delete cascade` leva mapa, combate, eventos, bases e peças), contando o que sobra.
//
// Em cada evento de outra tela a prova lê o `aseq` da vista dos jogadores (`grid_visao_jogador`) antes e depois: o servidor
// só manda `lote` pelo canal quando a vista dos jogadores muda, isto é, quando o `aseq` anda. Se andou, o `lote` tem de
// chegar pelo canal em até 3 s (senão é perda no Realtime e a conferência falha); se não andou, o pulso de 30 s basta e o
// evento é registrado como "sem lote, pelo desenho". O veredito está em `fora.mjs` (testado por `fora-teste.mjs`).
//
//   node tools/mesa-banco/prova-tela.mjs --url https://<ref>.supabase.co --chave <chave publicável> \
//        --mestre <arquivo do token> --site https://<site>/<base>/
//
// O arquivo do token vem do `token.mjs`, rodado pelo dono da conta. Este script não pede senha, não imprime o token e
// só o põe no `localStorage` do navegador da prova (a sessão sem renovação: o token vale 1 h, e a prova leva uns 3
// minutos). O navegador é o de WebGL por software (SwiftShader), o mesmo da Prova 2. Sai com 1 se alguma conferência
// falhar (depois de apagar a mesa).

import { readFileSync } from "node:fs";
import { dirname, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { launch } from "../site/cdp.mjs";
import { ESPERA_CANAL_MS, ESPERA_PULSO_MS, LOTE_EM_MS, julgar } from "./fora.mjs";

const aqui = dirname(fileURLToPath(import.meta.url));
const args = Object.fromEntries(
  process.argv.slice(2).reduce((acc, v, i, a) => (v.startsWith("--") ? [...acc, [v.slice(2), a[i + 1]]] : acc), []),
);
for (const k of ["url", "chave", "mestre", "site"]) {
  if (!args[k]) {
    console.error("uso: --url <url do projeto> --chave <chave publicável> --mestre <arquivo do token> --site <endereço do site, com o caminho base>");
    process.exit(2);
  }
}
const url = args.url.replace(/\/$/, "");
const site = args.site.endsWith("/") ? args.site : `${args.site}/`;
const fixtures = resolve(aqui, "../../crates/centelha-grid/tests/fixtures/mesa");
const conta = JSON.parse(readFileSync(args.mestre, "utf8"));
const token = conta.access_token;
const idDoMestre = conta.user_id;
if (!token || !idDoMestre) {
  console.error("o arquivo do token está sem access_token ou user_id: rode o token.mjs de novo");
  process.exit(2);
}
// o vencimento vem do próprio token (o payload do JWT é base64url)
const exp = JSON.parse(Buffer.from(token.split(".")[1], "base64url").toString("utf8")).exp;
if (!(exp * 1000 - Date.now() > 10 * 60 * 1000)) {
  console.error("o token vence em menos de 10 minutos: rode o token.mjs de novo");
  process.exit(2);
}

let falhas = 0;
const conferir = (ok, texto) => {
  console.log(`${ok ? "ok   " : "FALHA"} ${texto}`);
  if (!ok) falhas += 1;
};
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const cabecalhos = (extra = {}) => ({ apikey: args.chave, authorization: `Bearer ${token}`, "content-type": "application/json", ...extra });
const rest = async (caminho, opcoes = {}) => {
  const r = await fetch(`${url}/rest/v1${caminho}`, { ...opcoes, headers: cabecalhos(opcoes.headers) });
  const texto = await r.text();
  let corpo = null;
  try { corpo = JSON.parse(texto); } catch { /* sem corpo */ }
  return { status: r.status, corpo };
};
const rpc = (nome, argumentos) => rest(`/rpc/${nome}`, { method: "POST", body: JSON.stringify(argumentos) });
const funcao = async (consulta, corpo = "") => {
  const r = await fetch(`${url}/functions/v1/mesa-intencao?${new URLSearchParams(consulta)}`, { method: "POST", headers: cabecalhos(), body: corpo });
  const texto = await r.text();
  let json = null;
  try { json = JSON.parse(texto); } catch { /* sem corpo */ }
  return { status: r.status, corpo: json };
};

// os textos das intenções, das fixtures do motor (o Mestre)
const passo = (n) => JSON.parse(readFileSync(`${fixtures}/cenario/${n}.json`, "utf8")).intencao;
const ABRE = JSON.stringify(passo("01-mestre-abre-a-secreta"));
const POE = ["02-por-a-peca-1", "03-por-a-peca-2", "04-por-a-peca-3"].map((n) => JSON.stringify(passo(n)));
const ESCONDE = JSON.stringify(passo("22-esconder-com-marca"));
const MOSTRA = JSON.stringify(passo("24-mostrar"));
const ESCONDE_SEM_MARCA = JSON.stringify(passo("23-esconder-de-novo"));
// uma peça de jogador posta à vista (as peças 1 e 2 deram lote quando entraram): muda a vista dos jogadores, o `aseq` anda
const POE_A_VISTA = JSON.stringify(passo("42-por-a-peca-6"));
const mapaTexto = readFileSync(`${fixtures}/mapa.json`, "utf8");

let mesa = null;
let combate = null;
let browser = null;
const tempos = { gesto: [], lote: [], pulso: [] };
const pct = (v, p) => (v.length ? [...v].sort((a, b) => a - b)[Math.min(v.length - 1, Math.floor(p * v.length))] : NaN);

try {
  // ---- a mesa, o mapa e o combate de teste
  const criada = await rpc("criar_mesa", { p_nome: "PROVA tela 136 (apagar)", p_descricao: "mesa de teste da prova real da tela; apagada no fim" });
  conferir(criada.status === 200 && criada.corpo?.id, `o Mestre cria a mesa de teste (${criada.status})`);
  mesa = criada.corpo?.id ?? null;
  if (!mesa) throw new Error("sem a mesa de teste não há o que provar");
  const mapa = await rest("/grid_mapa", { method: "POST", headers: { prefer: "return=representation" }, body: JSON.stringify({ mesa_id: mesa, nome: "sala da prova", texto: mapaTexto, criado_por: idDoMestre }) });
  conferir(mapa.status === 201 && mapa.corpo?.[0]?.id, `o mapa entra (${mapa.status})`);
  const aberto = await funcao({ acao: "novo_combate", mesa, mapa: mapa.corpo?.[0]?.id ?? "", sistema: "pgr" });
  conferir(aberto.status === 201 && aberto.corpo?.combate, `o combate abre (${aberto.status})`);
  combate = aberto.corpo?.combate ?? null;
  if (!combate) throw new Error("sem o combate de teste não há o que provar");

  // ---- o navegador: a sessão da conta de teste (sem renovação) e o registro das mensagens do canal (sem o token)
  browser = await launch(undefined, ["--enable-unsafe-swiftshader"]);
  const ctx = await browser.send("Target.createBrowserContext");
  const page = await browser.newPage({ browserContextId: ctx.browserContextId });
  const chave = `sb-${new URL(url).hostname.split(".")[0]}-auth-token`;
  const sessao = JSON.stringify({ access_token: token, refresh_token: "prova-sem-renovacao", expires_at: exp, expires_in: 3600, token_type: "bearer", user: { id: idDoMestre } });
  await page.send("Page.enable");
  await page.send("Page.addScriptToEvaluateOnNewDocument", {
    source: `try { localStorage.setItem(${JSON.stringify(chave)}, ${JSON.stringify(sessao)}); } catch {}
    (() => { const Native = window.WebSocket; window.__canal = [];
      window.WebSocket = function (u, p) { const ws = p ? new Native(u, p) : new Native(u); const t0 = performance.now();
        ws.addEventListener('message', (e) => { try { const m = JSON.parse(e.data); if (m.topic === 'phoenix') return; window.__canal.push({ t: Math.round(performance.now() - t0), w: Date.now(), evento: m.event, status: m.payload?.status, motivo: m.payload?.response?.reason ?? m.payload?.message, canalEvento: m.payload?.event, a: m.payload?.payload?.a }); } catch {} });
        ws.addEventListener('close', () => window.__canal.push({ t: Math.round(performance.now() - t0), evento: 'socket fechou' }));
        return ws; };
      window.WebSocket.prototype = Native.prototype; window.WebSocket.OPEN = Native.OPEN; window.WebSocket.CONNECTING = Native.CONNECTING; window.WebSocket.CLOSING = Native.CLOSING; window.WebSocket.CLOSED = Native.CLOSED;
      window.__marcas = []; let ultimo = -1;
      setInterval(() => { try { const s = JSON.parse(window.centelhaMesa.estado()); if (s.seq !== ultimo) { ultimo = s.seq; window.__marcas.push([s.seq, Date.now()]); } } catch {} }, 10);
    })();`,
  });
  await page.goto(`${site}mesa/combate/?id=${combate}`);
  const abriu = await page.waitFor("document.getElementById('mesa-palco')?.hasAttribute('data-pronto') && !!window.centelhaMesa", 45000).then(() => true, () => false);
  const aviso = await page.eval("(() => { const e = document.getElementById('mesa-aviso'); return e && !e.hidden ? e.textContent : null; })()");
  conferir(abriu, `a tela abre o combate de verdade${abriu ? "" : `: ${aviso}`}`);
  if (!abriu) throw new Error("a tela não abriu");
  const estado = async () => JSON.parse(await page.eval("window.centelhaMesa.estado()"));
  let s = await estado();
  conferir(s.hash === aberto.corpo.hash, `o combate novo abre com o hash do servidor (${s.hash})`);
  await sleep(2500); // a entrada no canal e a janela de 1,5 s
  const frames = await page.eval("window.__canal");
  const entrada = frames.filter((f) => f.evento === "phx_reply");
  console.log(`canal: ${JSON.stringify(frames)}`);
  const nota = await page.eval("(() => { const e = document.getElementById('mesa-rede'); return e && !e.hidden ? e.textContent : null; })()");
  conferir(entrada.some((f) => f.status === "ok") && nota === null, `o canal privado do combate entrou${nota ? ` (aviso na tela: ${nota})` : ""}`);

  // ---- os gestos do Mestre pela tela
  const gesto = async (rotulo, texto, { recusa = false } = {}) => {
    const antes = await estado();
    const ms = await page.eval(`new Promise((ok) => { const t0 = performance.now(); window.centelhaMesa.mandar(${JSON.stringify(texto)}); const w = () => { const s = JSON.parse(window.centelhaMesa.estado()); if (!s.esperando && !s.animando) ok(performance.now() - t0); else setTimeout(w, 2); }; w(); })`);
    const depois = await estado();
    const certo = recusa ? depois.registro.at(-1)?.startsWith("Recusado:") && depois.hash === antes.hash : depois.seq > antes.seq && !depois.foraDePasso && depois.hashRefeito === depois.hash;
    conferir(!!certo, `${rotulo}: ${Math.round(ms)} ms${recusa ? ` (${depois.registro.at(-1)})` : ""}`);
    if (!recusa) tempos.gesto.push(ms);
    return depois;
  };
  await gesto("abrir a porta secreta", ABRE);
  for (const [i, t] of POE.entries()) await gesto(`pôr a peça ${i + 1}`, t);
  await gesto("esconder a peça 3", ESCONDE);
  await gesto("mostrar a peça 3", MOSTRA);
  await gesto("mostrar de novo (o motor recusa)", MOSTRA, { recusa: true });
  await gesto("esconder sem a marca", ESCONDE_SEM_MARCA);
  await gesto("mostrar", MOSTRA);
  s = await estado();
  // o desfazer do último "mostrar": a peça 3 volta a ficar escondida
  await gesto("desfazer o último evento", JSON.stringify({ v: 1, tipo: "desfazer", evento: s.desfazivel }));
  await gesto("mostrar", MOSTRA);
  await gesto("esconder", ESCONDE);
  await gesto("mostrar", MOSTRA);

  // ---- o Mestre em "outra tela": a função, por script; a tela tem de receber sozinha
  const aseqDosJogadores = async () => {
    const v = await rpc("grid_visao_jogador", { p_combate: combate });
    return v.status === 200 && Number.isInteger(v.corpo?.aseq) ? v.corpo.aseq : null;
  };
  const lotesDesde = (n) => page.eval(`window.__canal.slice(${n}).filter((f) => f.canalEvento === "lote").map((f) => ({ a: f.a, w: f.w }))`);
  // o primeiro mexe na vista dos jogadores (o lote tem de chegar pelo canal); os outros mexem só na peça 3, que está fora
  // da vista deles (sem lote, pelo desenho: a tela os pega no pulso)
  let andaram = 0;
  for (const [i, texto] of [POE_A_VISTA, ESCONDE, MOSTRA, ESCONDE_SEM_MARCA, MOSTRA].entries()) {
    const antes = await estado();
    const aseqAntes = await aseqDosJogadores();
    const quadros = await page.eval("window.__canal.length");
    const t0 = Date.now();
    const r = await funcao({ acao: "intencao", combate, id: crypto.randomUUID() }, texto);
    const chamada = Date.now() - t0;
    const ok = r.status === 200 && r.corpo?.eventos;
    const seq = r.corpo?.seq;
    const aseqDepois = await aseqDosJogadores();
    const andou = Number.isInteger(aseqAntes) && Number.isInteger(aseqDepois) && aseqDepois > aseqAntes;
    // o lote, quando o aseq andou: espera até 3 s do pedido (depois disso é perda); a tela, até o pulso quando não andou
    let lotes = await lotesDesde(quadros);
    while (andou && !lotes.length && Date.now() - t0 < LOTE_EM_MS) {
      await sleep(50);
      lotes = await lotesDesde(quadros);
    }
    // a espera é pela marca de tempo da própria página (o poller de 10 ms), não pelo estado: assim o tempo nunca fica sem leitura
    const chegou = ok && (await page.waitFor(`window.__marcas.some(([sq]) => sq >= ${seq})`, andou ? ESPERA_CANAL_MS : ESPERA_PULSO_MS).then(() => true, () => false));
    lotes = await lotesDesde(quadros);
    const marca = chegou ? (await page.eval("window.__marcas")).find(([sq]) => sq >= seq)?.[1] ?? null : null;
    if (andou) andaram += 1;
    const v = julgar({ aseqAntes, aseqDepois, lotes, t0, chegou: !!chegou, marca, seq });
    if (v.via && v.telaMs !== null) tempos[v.via].push(v.telaMs);
    const partes = [
      `a função respondeu em ${chamada} ms`,
      `aseq ${aseqAntes ?? "?"} para ${aseqDepois ?? "?"}`,
      v.loteMs !== null ? `lote em ${v.loteMs} ms` : "sem lote",
      v.telaMs !== null ? `a tela mudou ${v.telaMs} ms depois do pedido, pelo ${v.via}` : "a tela não mudou",
    ];
    conferir(!!ok && v.falhas.length === 0, `de outra tela ${i + 1}: ${partes.join("; ")}`);
    if (v.nota) console.log(`       ${v.nota}`);
    for (const f of v.falhas) console.log(`       ${f}`);
    if (!ok || !chegou) console.log(`       a tela estava no evento ${antes.seq}, a função deu ${JSON.stringify(r.corpo)?.slice(0, 200)}`);
    await sleep(300);
  }

  conferir(andaram > 0, `pelo menos um evento de outra tela mexeu na vista dos jogadores (o aseq andou em ${andaram}), e assim o caminho do lote foi exercido`);

  // ---- o estado da tela é o do banco
  s = await estado();
  const visao = await rpc("grid_visao_atual", { p_combate: combate });
  conferir(visao.status === 200 && visao.corpo?.hash === s.hash && visao.corpo?.combate?.seq === s.seq, `a tela (evento ${s.seq}, hash ${s.hash}) é o banco (evento ${visao.corpo?.combate?.seq}, hash ${visao.corpo?.hash})`);
  conferir(s.hashRefeito === s.hash && !s.foraDePasso, "o replay da tela refaz o hash do servidor");
  console.log(`canal ao fim: ${JSON.stringify(await page.eval("window.__canal"))}`);
  console.log(`registro: ${JSON.stringify(s.registro)}`);
} catch (e) {
  console.error(`a prova parou: ${e?.message ?? e}`);
  falhas += 1;
} finally {
  try { await browser?.close(); } catch { /* já fechou */ }
  // ---- apaga: a mesa leva o resto (cascade), e confere
  if (mesa) {
    const d = await rest(`/mesas?id=eq.${mesa}`, { method: "DELETE", headers: { prefer: "return=representation" } });
    const apagada = d.status === 200 && Array.isArray(d.corpo) && d.corpo.length === 1;
    conferir(apagada, `a mesa de teste é apagada (${d.status})`);
    if (apagada) {
      // a contagem separada: o que sobra de cada tabela, filtrado pelos ids criados. O Mestre só lê `mesas`, `grid_mapa` e
      // `grid_peca`; as outras `grid_*` dão 403 para ele (o papel `authenticated` não tem `select` nelas) e ficam
      // cobertas pelo cascade e pela prova de que o combate não existe mais.
      const tabelas = [["mesas", "id", mesa], ["grid_mapa", "mesa_id", mesa]];
      if (combate) {
        tabelas.push(["grid_peca", "combate_id", combate], ["grid_combate", "id", combate]);
        for (const t of ["grid_evento", "grid_intencao", "grid_vista", "grid_vista_peca", "grid_lote", "grid_base", "grid_chave", "grid_aparencia"]) tabelas.push([t, "combate_id", combate]);
      }
      const legiveis = [];
      for (const [t, col, id] of tabelas) {
        const c = await rest(`/${t}?${col}=eq.${id}&select=*&limit=1`);
        if (c.status === 200 && Array.isArray(c.corpo)) {
          legiveis.push(t);
          conferir(c.corpo.length === 0, `contagem: ${t} com ${col} = ${id.slice(0, 8)}…: ${c.corpo.length === 0 ? "0 linhas" : "AINDA TEM LINHA"}`);
        } else if (c.status === 401 || c.status === 403) {
          console.log(`       contagem: ${t}: sem leitura para o Mestre (HTTP ${c.status}); coberta pelo cascade`);
        } else {
          conferir(false, `contagem: ${t}: resposta inesperada (HTTP ${c.status})`);
        }
      }
      conferir(["mesas", "grid_mapa"].every((t) => legiveis.includes(t)), "contagem: as tabelas que o Mestre lê (mesas e grid_mapa) foram contadas");
      if (combate) {
        conferir(legiveis.includes("grid_peca"), "contagem: grid_peca foi contada");
        for (const nome of ["grid_visao_atual", "grid_eventos_desde"]) {
          const argumentos = nome === "grid_visao_atual" ? { p_combate: combate } : { p_combate: combate, p_seq: 0 };
          const v = await rpc(nome, argumentos);
          const nunca = await rpc(nome, { ...argumentos, p_combate: crypto.randomUUID() });
          conferir(v.status !== 200 && JSON.stringify(v.corpo) === JSON.stringify(nunca.corpo), `o combate não existe mais para ${nome} (HTTP ${v.status}, igual ao de um id que nunca existiu)`);
        }
      }
      console.log(`mesa apagada: ${mesa} (combate ${combate ?? "nenhum"}); a contagem por tabela está acima.`);
    } else {
      console.error(`\n!!! ATENÇÃO: a mesa de teste NÃO foi apagada. Apague à mão (o cascade leva o resto): mesa ${mesa}, combate ${combate ?? "nenhum"}`);
    }
  }
  const resumo = (v) => (v.length ? `${v.length} amostra(s), mediana ${Math.round(pct(v, 0.5))} ms, p95 ${Math.round(pct(v, 0.95))} ms` : "0 amostras");
  console.log(`tempos: gesto até a resposta aplicada, ${resumo(tempos.gesto)}; evento de outra tela até a tela, pelo lote: ${resumo(tempos.lote)}; pelo pulso: ${resumo(tempos.pulso)} (a medida da função foi de 144 ms de mediana)`);
  if (falhas) {
    console.error(`${falhas} conferência(s) falharam`);
    process.exitCode = 1;
  }
}
