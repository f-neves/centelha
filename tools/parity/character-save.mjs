// character-save.mjs · salvar e agir na ficha salva (src/pages/personagem.astro) na referência de paridade
// (tarefa 087, a parte de dados da F4b e da F4c): os quatro textos, a ficha, o XP do mestre e os botões do fluxo.
//
// Usado por gen-references.mjs. O gerador CORTA o `<script>` do `personagem.astro` (o mesmo corte do
// character-page.mjs) e o EXECUTA: o `main()` inteiro e, por cenário, os ouvintes que ele liga (a digitação nos
// textos, o `salvar` que entrega ao painel da ficha, o botão "Salvar XP" e os botões do fluxo) contra o
// `@supabase/postgrest-js` real com o `fetch` trocado. O painel da ficha, o cálculo do resumo e os diálogos são
// registradores: o resumo é uma função de mentira que o teste do Rust repete.
//
//   requests   o que a página pediu, por rota, com método, endereço, cabeçalhos e corpo;
//   open       os botões que a página pôs (texto e classe) e o que a abertura escreveu;
//   actions    o que cada ação fez: avisos e diálogos, recarregamentos, o nome do cabeçalho, a linha do XP.

import { El, UID, pageScript } from './character-page.mjs';
import { WRITE_ANON, WRITE_TOKEN } from './postgrest-write.mjs';

const URL_BASE = 'https://abcd.exemplo.invalid';
const OTHER = '00000000-0000-4000-8000-0000000000ff';
const M1 = '00000000-0000-4000-8000-0000000000a1';
const P = (n) => `00000000-0000-4000-8000-0000000000b${n}`;
const NOW = 1_800_000_000_123;
const AsyncFunction = Object.getPrototypeOf(async () => {}).constructor;

const GUARDS = [
  "mestre-xp",
  "const xp = Math.max(0, +xpInput.value || 0);",
  ".upsert( { personagem_id: id, xp, definido_por: user.id, atualizado_em: new Date().toISOString() }, { onConflict: 'personagem_id' }, );",
  "st.textContent = 'Erro: ' + error.message; st.style.color = 'var(--perigo)'; return;",
  "st.textContent = 'XP salvo (recarregando…)'; st.style.color = '';",
  "setTimeout(() => location.reload(), 700);",
  "const salvarTexto = debounce(async (valor: string) => { await sb.from('personagens').update({ [campo]: valor }).eq('id', id);",
  "}, 700);",
  "nome: ((S.nome ?? S.id?.nome) || pers.nome || 'Personagem'),",
  "conceito: ((S.conceito ?? S.id?.conceito) || ''),",
  "atualizado_em: new Date().toISOString(),",
  "...(resumo ? { resumo } : {}),",
  "}, 900);",
  "const rpc = async (fn: string, args: any = {}) => { const { error } = await sb.rpc(fn, { p_id: id, ...args }); if (error) return uiErro('Erro: ' + error.message); location.reload(); };",
  "btn('Enviar para aprovação', 'primary').onclick = () => rpc('enviar_ficha');",
  "btn('Cancelar envio').onclick = () => rpc('cancelar_envio');",
  "const rem = parseInt(document.getElementById('xpRem')?.textContent || '0', 10);",
  "`Atenção: XP estourado (restam ${rem}). Aprovar mesmo assim?`, { titulo: 'Aprovar ficha', ok: 'Aprovar assim mesmo' }",
  "rpc('aprovar_ficha');",
  "'Recado para o jogador', ''",
  "titulo: 'Devolver ficha'",
  "msg: 'A ficha volta a rascunho e o jogador vê o recado no topo da página.'",
  "placeholder: 'O que precisa ser ajustado…', longo: true, ok: 'Devolver',",
  "rpc('devolver_ficha', { p_nota: nota });",
  "btn('Reabrir para edição').onclick = () => rpc('reabrir_ficha');",
];

const ROUTES = [
  ['pers', (m, u) => m === 'GET' && u.includes('/rest/v1/personagens?')],
  ['mesa', (m, u) => m === 'GET' && u.includes('/rest/v1/mesas?')],
  ['xp', (m, u) => m === 'GET' && u.includes('/rest/v1/personagem_xp?')],
  ['atualiza', (m, u) => m === 'PATCH' && u.includes('/rest/v1/personagens?')],
  ['xpup', (m, u) => m === 'POST' && u.includes('/rest/v1/personagem_xp')],
  ['rpc', (m, u) => m === 'POST' && u.includes('/rest/v1/rpc/')],
  ['lista', (m, u) => m === 'GET' && u.includes('/rest/v1/arquivos?')],
];
const REPORTED = ['pers', 'mesa', 'xp', 'atualiza', 'xpup', 'rpc'];

async function runScenario({ PostgrestClient, StorageClient, code }, sc) {
  const requests = Object.fromEntries(ROUTES.map(([k]) => [k, []]));
  const queues = Object.fromEntries(Object.entries(sc.responses ?? {}).map(([k, v]) => [k, Array.isArray(v) ? [...v] : [v]]));
  const fetcher = async (url, init) => {
    const method = init.method ?? 'GET';
    const route = ROUTES.find(([, test]) => test(method, url))?.[0];
    if (!route) throw new Error(`pedido que o gerador não conhece: ${method} ${url}`);
    requests[route].push({
      method,
      url,
      headers: Object.entries(init.headers ?? {}).map(([k, v]) => [k.toLowerCase(), v]).filter(([k]) => k !== 'x-client-info').sort((a, b) => (a[0] < b[0] ? -1 : 1)),
      body: init.body ?? null,
    });
    const q = queues[route] ?? [];
    const r = q.length > 1 ? q.shift() : q[0] ?? (route === 'lista' ? { status: 200, json: [] } : { status: 599, json: { message: 'resposta que o cenário não deu' } });
    if (r.network) throw new TypeError('Failed to fetch');
    const body = r.text ?? JSON.stringify(r.json);
    return new Response(r.status === 204 ? null : body, { status: r.status, headers: r.text !== undefined ? {} : { 'content-type': 'application/json' } });
  };
  const headers = { apikey: WRITE_ANON, Authorization: `Bearer ${WRITE_TOKEN}` };
  const pg = new PostgrestClient(`${URL_BASE}/rest/v1`, { headers, fetch: fetcher });
  const st = new StorageClient(`${URL_BASE}/storage/v1`, headers, fetcher);
  const sb = { from: (t) => pg.from(t), rpc: (n, a) => pg.rpc(n, a), storage: { from: (b) => st.from(b) } };

  const els = new Map();
  const shown = new Set(['retrato-acoes']);
  const el = (id) => { if (!els.has(id)) { const e = new El(id); e.hidden = !shown.has(id); els.set(id, e); } return els.get(id); };
  const bySelector = new Map();
  const query = (sel) => { if (!bySelector.has(sel)) bySelector.set(sel, new El(sel)); return bySelector.get(sel); };
  const document = { getElementById: el, querySelector: query, querySelectorAll: () => [], createElement: (t) => new El(t), addEventListener() {}, body: { style: {} } };
  const state = { reloads: 0, replaced: null };
  const location = { search: '?' + new URLSearchParams(sc.query).toString(), replace(u) { state.replaced = u; }, reload() { state.reloads += 1; } };
  const notices = [];
  const crumbUpdates = [];
  const confirms = [...(sc.confirm ?? [])];
  const asks = [...(sc.ask ?? [])];
  const FakeDate = class extends Date { constructor(...a) { super(...(a.length ? a : [NOW])); } static now() { return NOW; } };
  let panel = null;
  const montarFicha = (opts) => { panel = opts; };
  // o resumo de mentira: o teste do Rust o repete (`quebra` faz o cálculo falhar, como o `try/catch` da página prevê)
  const resumoFicha = (S) => { if (S.quebra) throw new Error('resumo quebrou'); return { res: S.marca ?? null }; };
  const resumoParaBanco = (r) => ({ banco: r });
  const names = ['getSupabase', 'montarFicha', 'exigirLogin', 'supabaseConfigurado', 'uiAviso', 'uiConfirmar', 'uiErro', 'uiPerguntar', 'atualizarUltimoCrumb', 'definirCrumbs', 'resumoFicha', 'resumoParaBanco', 'document', 'location', 'Date', 'window'];
  const factory = new AsyncFunction(...names, code + '\nreturn { main };');
  const fns = await factory(
    () => sb, montarFicha, async () => ({ id: UID }), true,
    async (msg, o) => { notices.push(['aviso', msg, o?.titulo ?? null]); },
    async (msg, o) => { notices.push(['confirma', msg, o?.titulo ?? null, o?.ok ?? null]); return confirms.length ? confirms.shift() : true; },
    async (msg) => { notices.push(['erro', msg]); },
    async (rotulo, valor, o) => { notices.push(['pergunta', rotulo, valor, o?.titulo ?? null, o?.msg ?? null, o?.placeholder ?? null, o?.longo ?? null, o?.ok ?? null]); return asks.length ? asks.shift() : ''; },
    (label) => crumbUpdates.push(label), () => {}, resumoFicha, resumoParaBanco,
    document, location, FakeDate, { open() {} },
  );
  let threw = null;
  try { await fns.main(); } catch (e) { threw = String(e?.message ?? e); }

  const buttons = () => el('status-acoes').children.map((b) => ({ texto: b.textContent, classe: b.className }));
  const open = { pagina: !el('pg').hidden, botoes: buttons(), areaDoMestre: !el('mestre-xp').hidden, xpInicial: el('xp-input').value };
  const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
  const actions = [];
  for (const a of sc.actions ?? []) {
    const mark = notices.length;
    const reloadsBefore = state.reloads;
    let thrown = null;
    try {
      if (a.do === 'texto') {
        const ta = query(`textarea[data-campo="${a.campo}"]`);
        ta.value = a.valor;
        ta.handlers.input();
        await sleep(950);
      } else if (a.do === 'ficha') {
        panel.salvar(a.sheet);
        await sleep(1150);
      } else if (a.do === 'xp') {
        el('xp-input').value = a.valor;
        await el('xp-salvar').handlers.click();
        await sleep(850);
      } else if (a.do === 'botao') {
        el('xpRem').textContent = a.xpRem ?? '';
        await el('status-acoes').children[a.index].onclick();
        await sleep(100);
      } else throw new Error(`ação ${a.do}`);
    } catch (e) { thrown = String(e?.message ?? e); }
    actions.push({
      do: a.do,
      avisos: notices.slice(mark),
      recarregou: state.reloads - reloadsBefore,
      cabecalho: String(el('pers-nome').textContent), // o DOM escreve o texto do valor
      ultimoDegrau: crumbUpdates.length ? String(crumbUpdates[crumbUpdates.length - 1]) : null,
      salvo: el('txt-status').textContent,
      xpLinha: { texto: el('xp-salvo').textContent, cor: el('xp-salvo').style.color ?? null },
      thrown,
    });
  }
  return { requests: Object.fromEntries(REPORTED.map((k) => [k, requests[k]])), open, actions, threw };
}

const ok = (json, status = 200) => ({ status, json });
const pgErr = (status, code, message) => ({ status, json: { code, details: null, hint: null, message } });
const down = { status: 500, text: '<html>erro</html>' };
const net = { network: true };
const empty = { status: 204, text: '' };

const row = (n, extra = {}) => ({
  id: P(n), dono_id: UID, mesa_id: null, nome: `Personagem ${n}`, conceito: '', ficha: {}, descricao: '', historia: '', background: '', anotacoes: '',
  imagem_path: null, imagem_pos: null, atualizado_em: '2026-12-09T00:00:00Z', status: 'rascunho', revisao_nota: '', resumo: {}, ...extra,
});
const mesa = (extra = {}) => ({ id: M1, nome: 'Mesa do Norte', mestre_id: OTHER, xp_inicial: 0, ...extra });

export async function buildCharacterSaveCases({ srcDir, postgrest, storage, transform }) {
  const code = await pageScript(srcDir, transform, GUARDS);
  const env = { PostgrestClient: postgrest.PostgrestClient, StorageClient: storage.StorageClient, code };
  const cases = [];
  const add = async (name, id, responses, actions = [], extra = {}) => {
    const scenario = { query: { id }, responses, actions, ...extra };
    cases.push({ name, scenario, out: await runScenario(env, scenario) });
  };
  const id1 = P(1);
  const solo = (rowExtra = {}, extra = {}) => ({ pers: ok([row(1, rowExtra)]), ...extra });
  const inTable = (rowExtra = {}, tableExtra = {}, extra = {}) => ({ pers: ok([row(1, { mesa_id: M1, ...rowExtra })]), mesa: ok([mesa(tableExtra)]), xp: ok([{ xp: 10 }]), ...extra });
  const master = (rowExtra = {}, extra = {}) => inTable({ dono_id: OTHER, ...rowExtra }, { mestre_id: UID }, extra);

  // ---- os botões que a página põe
  await add('botoes/dono-rascunho', id1, solo());
  await add('botoes/dono-enviado', id1, solo({ status: 'enviado' }));
  await add('botoes/dono-aprovado', id1, solo({ status: 'aprovado' }));
  await add('botoes/dono-estado-vazio', id1, solo({ status: null }));
  await add('botoes/jogador-na-mesa-rascunho', id1, inTable());
  await add('botoes/mestre-ficha-de-outro-rascunho', id1, master());
  await add('botoes/mestre-ficha-de-outro-enviado', id1, master({ status: 'enviado' }));
  await add('botoes/mestre-ficha-de-outro-aprovado', id1, master({ status: 'aprovado' }));
  await add('botoes/mestre-da-propria-ficha', id1, inTable({}, { mestre_id: UID }));
  await add('botoes/mestre-da-propria-ficha-enviada', id1, inTable({ status: 'enviado' }, { mestre_id: UID }));
  await add('botoes/outro-jogador', id1, inTable({ dono_id: OTHER }));
  await add('botoes/outro-jogador-sem-mesa', id1, solo({ dono_id: OTHER }));

  // ---- os textos
  const t = { atualiza: empty };
  for (const campo of ['descricao', 'historia', 'background', 'anotacoes']) {
    await add(`texto/${campo}`, id1, solo({}, t), [{ do: 'texto', campo, valor: 'Veio do norte.' }]);
  }
  await add('texto/vazio', id1, solo({}, t), [{ do: 'texto', campo: 'descricao', valor: '' }]);
  await add('texto/linhas-e-aspas', id1, solo({}, t), [{ do: 'texto', campo: 'historia', valor: 'a "b"\n\tc & <d> ç\u{1F600}' }]);
  await add('texto/espacos-nas-bordas', id1, solo({}, t), [{ do: 'texto', campo: 'anotacoes', valor: '  duas  ' }]);
  await add('texto/mestre-edita', id1, master({}, t), [{ do: 'texto', campo: 'descricao', valor: 'nota do mestre' }]);
  await add('texto/recusado-nao-aparece', id1, solo({}, { atualiza: pgErr(403, '42501', 'rls') }), [{ do: 'texto', campo: 'descricao', valor: 'x' }]);
  await add('texto/rede-nao-aparece', id1, solo({}, { atualiza: net }), [{ do: 'texto', campo: 'descricao', valor: 'x' }]);
  await add('texto/dois-seguidos', id1, solo({}, t), [{ do: 'texto', campo: 'descricao', valor: 'um' }, { do: 'texto', campo: 'historia', valor: 'dois' }]);

  // ---- a ficha
  const sheetCases = [
    ['nome-na-raiz', { nome: 'Kael', conceito: 'Paladino', marca: 1 }],
    ['nome-em-id', { id: { nome: 'Ana', conceito: 'Bruxa' }, marca: 2 }],
    ['raiz-ganha-de-id', { nome: 'Raiz', id: { nome: 'Dentro' } }],
    ['nome-nulo-cai-em-id', { nome: null, id: { nome: 'Dentro' } }],
    ['nome-vazio-cai-no-do-personagem', { nome: '', conceito: '' }],
    ['sem-nome-nenhum', {}],
    ['nome-numero', { nome: 5 }],
    ['nome-zero-cai-no-do-personagem', { nome: 0 }],
    ['nome-falso', { nome: false, conceito: false }],
    ['nome-objeto', { nome: { a: 1 } }],
    ['conceito-numero', { nome: 'X', conceito: 7 }],
    ['conceito-em-id', { nome: 'X', id: { conceito: 'Dentro' } }],
    ['id-que-nao-e-objeto', { nome: 'X', id: 'texto' }],
    ['id-nulo', { nome: 'X', id: null }],
    ['nome-com-html', { nome: '<b>"x" & y</b>' }],
    ['resumo-quebra', { nome: 'Q', quebra: true }],
    ['ficha-grande', { nome: 'G', atributos: { for: 3, des: 2 }, lista: [1, [2, 3], { a: null }], decimal: 0.1, grande: 1e21, pequeno: 1e-7 }],
  ];
  for (const [n, sheet] of sheetCases) {
    await add(`ficha/${n}`, id1, solo({}, t), [{ do: 'ficha', sheet }]);
  }
  await add('ficha/personagem-sem-nome', id1, solo({ nome: '' }, t), [{ do: 'ficha', sheet: {} }]);
  await add('ficha/personagem-sem-nome-nulo', id1, solo({ nome: null }, t), [{ do: 'ficha', sheet: { nome: '' } }]);
  await add('ficha/mestre-grava', id1, master({}, t), [{ do: 'ficha', sheet: { nome: 'Do mestre' } }]);
  await add('ficha/recusada-nao-aparece', id1, solo({}, { atualiza: pgErr(403, '42501', 'rls') }), [{ do: 'ficha', sheet: { nome: 'R' } }]);
  await add('ficha/rede-nao-aparece', id1, solo({}, { atualiza: net }), [{ do: 'ficha', sheet: { nome: 'R' } }]);
  await add('ficha/duas-vezes', id1, solo({}, t), [{ do: 'ficha', sheet: { nome: 'Um' } }, { do: 'ficha', sheet: { nome: 'Dois', marca: 9 } }]);

  // ---- o XP do mestre
  const x = { xpup: empty };
  for (const [n, valor] of [['dez', '10'], ['vazio', ''], ['negativo', '-5'], ['texto', 'abc'], ['bordas', ' 7 '], ['expoente', '1e2'], ['fracao', '12.5'], ['hex', '0x10'], ['zero', '0'], ['mais-zero-negativo', '-0'], ['infinito', 'Infinity'], ['grande', '99999999999999999999']]) {
    await add(`xp/${n}`, id1, master({}, x), [{ do: 'xp', valor }]);
  }
  await add('xp/recusado', id1, master({}, { xpup: pgErr(403, '42501', 'new row violates row-level security policy for table "personagem_xp"') }), [{ do: 'xp', valor: '5' }]);
  await add('xp/rede', id1, master({}, { xpup: net }), [{ do: 'xp', valor: '5' }]);
  await add('xp/500', id1, master({}, { xpup: down }), [{ do: 'xp', valor: '5' }]);
  await add('xp/xp-inicial-da-mesa-na-caixa', id1, { ...master({}, { xp: ok([]) }), mesa: ok([mesa({ mestre_id: UID, xp_inicial: 12 })]), xpup: empty }, [{ do: 'xp', valor: '15' }]);

  // ---- as ações do fluxo
  const f = { rpc: empty };
  await add('fluxo/enviar', id1, solo({}, f), [{ do: 'botao', index: 0 }]);
  await add('fluxo/enviar-recusado', id1, solo({}, { rpc: pgErr(400, 'P0001', 'nao permitido') }), [{ do: 'botao', index: 0 }]);
  await add('fluxo/enviar-rede', id1, solo({}, { rpc: net }), [{ do: 'botao', index: 0 }]);
  await add('fluxo/enviar-500', id1, solo({}, { rpc: down }), [{ do: 'botao', index: 0 }]);
  await add('fluxo/enviar-funcao-nao-existe', id1, solo({}, { rpc: pgErr(404, 'PGRST202', 'Could not find the function public.enviar_ficha(p_id) in the schema cache') }), [{ do: 'botao', index: 0 }]);
  await add('fluxo/cancelar-envio', id1, solo({ status: 'enviado' }, f), [{ do: 'botao', index: 0 }]);
  await add('fluxo/cancelar-recusado', id1, solo({ status: 'enviado' }, { rpc: pgErr(400, 'P0001', 'nao permitido') }), [{ do: 'botao', index: 0 }]);
  await add('fluxo/aprovar-sem-estouro', id1, master({ status: 'enviado' }, f), [{ do: 'botao', index: 0, xpRem: '3' }]);
  await add('fluxo/aprovar-resto-zero', id1, master({ status: 'enviado' }, f), [{ do: 'botao', index: 0, xpRem: '0' }]);
  await add('fluxo/aprovar-estourado-confirmado', id1, master({ status: 'enviado' }, f), [{ do: 'botao', index: 0, xpRem: '-2' }], { confirm: [true] });
  await add('fluxo/aprovar-estourado-negado', id1, master({ status: 'enviado' }, f), [{ do: 'botao', index: 0, xpRem: '-2' }], { confirm: [false] });
  await add('fluxo/aprovar-resto-com-texto', id1, master({ status: 'enviado' }, f), [{ do: 'botao', index: 0, xpRem: '-7 pontos' }], { confirm: [true] });
  await add('fluxo/aprovar-resto-vazio', id1, master({ status: 'enviado' }, f), [{ do: 'botao', index: 0, xpRem: '' }]);
  await add('fluxo/aprovar-resto-nao-numero', id1, master({ status: 'enviado' }, f), [{ do: 'botao', index: 0, xpRem: 'abc' }]);
  await add('fluxo/aprovar-rascunho', id1, master({}, f), [{ do: 'botao', index: 0, xpRem: '1' }]);
  await add('fluxo/aprovar-recusado', id1, master({ status: 'enviado' }, { rpc: pgErr(400, 'P0001', 'nao permitido') }), [{ do: 'botao', index: 0, xpRem: '1' }]);
  await add('fluxo/devolver-com-recado', id1, master({ status: 'enviado' }, f), [{ do: 'botao', index: 1 }], { ask: ['Falta a história.'] });
  await add('fluxo/devolver-recado-vazio', id1, master({ status: 'enviado' }, f), [{ do: 'botao', index: 1 }], { ask: [''] });
  await add('fluxo/devolver-cancelado', id1, master({ status: 'enviado' }, f), [{ do: 'botao', index: 1 }], { ask: [null] });
  await add('fluxo/devolver-recado-com-aspas', id1, master({ status: 'enviado' }, f), [{ do: 'botao', index: 1 }], { ask: ['a "b" & <c>\nd'] });
  await add('fluxo/devolver-recusado', id1, master({ status: 'enviado' }, { rpc: pgErr(400, 'P0001', 'nao permitido') }), [{ do: 'botao', index: 1 }], { ask: ['x'] });
  await add('fluxo/reabrir', id1, master({ status: 'aprovado' }, f), [{ do: 'botao', index: 0 }]);
  await add('fluxo/reabrir-recusado', id1, master({ status: 'aprovado' }, { rpc: net }), [{ do: 'botao', index: 0 }]);

  return { cases, uid: UID, anon: WRITE_ANON, token: WRITE_TOKEN, url: URL_BASE, now: NOW };
}
