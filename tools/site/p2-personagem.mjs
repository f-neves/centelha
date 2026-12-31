// As entradas de `personagem/` na Prova 2 (tarefa 071, F4a; o salvar, F4b): a ficha salva contra o servidor de
// contas falso do `p2-sessao.mjs`, com as tabelas respondidas por rotas acrescentadas aqui. Nenhuma conta de
// verdade; nenhum pedido para fora da máquina.
//
// O `hydration.mjs` põe `PERSONAGEM_ENTRIES` na fila no lugar da entrada simples da página e chama
// `checkPersonagemPart`. O que cada entrada prova:
//
//   sem configuração        o aviso à vista; nenhum pacote da conta, nenhum pedido ao servidor; a ilha da ficha
//                           não desenha nada nem toca no `localStorage` da `ficha/`;
//   sem sessão              a página manda para `entrar/?proximo=<caminho com a consulta>` e não lê as tabelas;
//   com sessão              o dono com a ficha em rascunho (pode editar). A ilha hidrata ANTES de a ficha chegar (a
//                           leitura do personagem demora): o cabeçalho (o "voltar", a mesa, o nome, a trilha, o
//                           XP), o recado escapado, os quatro textos editáveis, a ficha salva no painel (um nome com
//                           "</script>" volta como texto); a abertura grava a ficha uma vez (como no site atual, o desenho já salva); um texto grava 700 ms depois da
//                           última tecla e mostra "Salvo" por 1,2 s; duas mudanças seguidas no nome da ficha gravam
//                           uma vez, 900 ms depois, com o resumo do motor, e o nome vai para o cabeçalho e para o
//                           último degrau; o `localStorage` da `ficha/` fica igual; `?novo=1&mesa=` cria e vai para a
//                           ficha nova;
//   com sessão, ilha depois a ficha chega ANTES de a ilha hidratar (o WebAssembly da ficha demora): a ilha a lê
//                           do `#ficha-salva` que já existe;
//   com sessão, só ler      a ficha enviada (o dono não edita): os quatro textos só para ler, os pontos do readOnly
//                           do site atual (o que ele não escreve, o que desliga e o que esconde), e, depois de clicar e
//                           digitar em tudo, nem o DOM da ficha nem o `localStorage` mudam, e nada é gravado;
//   com sessão, mestre      a ficha enviada de outra pessoa, aberta pelo mestre (F4c): a caixa do XP com o XP da
//                           ficha, os botões Aprovar e Devolver; aprovar com o XP estourado pergunta (cancelar não
//                           grava), devolver pede o recado num diálogo do site (fechar não grava; o recado vai no
//                           `devolver_ficha` e a página recarrega), o "Salvar XP" grava e recarrega; nunca um
//                           `alert`, `confirm` ou `prompt` do navegador.
//   com sessão, limites     os limites da criação (`LIMIT_CASES`): sem mesa, mesa sem limite, um só, os três, a Raça que
//                           soma, e o Mestre abrindo a ficha; o que passa ganha o motivo, e nada trava.
//
//   com sessão, desgaste    a ficha já enviada, que o jogador só lê: a caixa do Desgaste mostra o degrau do banco, a escolha
//                           grava só ele (a ficha não se grava), recarregar o traz de volta, e a recusa volta ao que era.
//                           Com o banco sem a tabela, a página abre sem a caixa.
//   com sessão, dano        a caixa da Vida (ADR 0021): o dono com a ficha enviada vê a Vida que resta, fere e cura, e cada
//                           clique grava as três marcas e mais nada; a recusa volta ao que era. Na ficha que se edita, a
//                           máxima nova chega à caixa, e gravar a ficha não leva o dano. O Mestre vê e grava. O colega não
//                           vê a caixa, e a página nem pergunta. Com o banco sem a tabela, a ficha abre sem ela.
//
// O retrato e os arquivos (F4d) têm entradas próprias, em `p2-personagem-retrato.mjs`.
import { writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { PORTRAIT_VIEWERS, addFileRoutes, checkPortraitPart, portraitOf } from './p2-personagem-retrato.mjs';
import { NO_CONFIG_HEADER, fakeUser } from './p2-sessao.mjs';

export const PERSONAGEM_REL = 'personagem/';
export const PERSONAGEM_ENTRIES = [
  { rel: PERSONAGEM_REL, part: null, viewer: 'sem configuração' },
  { rel: PERSONAGEM_REL, part: null, viewer: 'sem sessão' },
  { rel: PERSONAGEM_REL, part: null, viewer: 'com sessão' },
  { rel: PERSONAGEM_REL, part: null, viewer: 'com sessão, ilha depois' },
  { rel: PERSONAGEM_REL, part: null, viewer: 'com sessão, só ler' },
  { rel: PERSONAGEM_REL, part: null, viewer: 'com sessão, mestre' },
  { rel: PERSONAGEM_REL, part: null, viewer: 'com sessão, limites' },
  { rel: PERSONAGEM_REL, part: null, viewer: 'com sessão, desgaste' },
  { rel: PERSONAGEM_REL, part: null, viewer: 'com sessão, dano' },
  ...PORTRAIT_VIEWERS.map((viewer) => ({ rel: PERSONAGEM_REL, part: null, viewer })),
];

/** As recusas que as entradas do Desgaste e do dano provocam de propósito. */
const REFUSING = { 'com sessão, desgaste': 'personagem_desgaste', 'com sessão, dano': 'personagem_dano' };
export const expectedPersonagemFailure = (viewer, url, text, fakeUrl) => !!REFUSING[viewer] && !!url?.startsWith(`${fakeUrl}/rest/v1/${REFUSING[viewer]}?`) && /status of 40[34]/.test(text);

/** A entrada é de `personagem/`? */
export const isPersonagemEntry = (rel, viewer) => rel === PERSONAGEM_REL && PERSONAGEM_ENTRIES.some((e) => e.viewer === viewer);

const SHEET_KEY = 'centelha:ficha';
/** A ficha da `ficha/` que a pessoa já tinha no navegador: a página da ficha salva não a lê nem a grava. */
const LOCAL_SHEET = JSON.stringify({ id: { nome: 'Ficha local, não é esta' } });
// um nome que, lido como HTML, fecharia o <script> e rodaria código (`__p2pwn`)
const NAME = 'Aria </script><img src=x onerror="window.__p2pwn=1">';
const NOTE = 'Baixe a <Força>';

/** O personagem, a mesa e o XP da pessoa de mentira. */
function data(user) {
  return {
    character: {
      id: 'p2-pers-1', dono_id: user.id, mesa_id: 'p2-pmesa-1', nome: 'Aria', status: 'rascunho',
      // uma peça em cada lista, para os pontos do readOnly terem o que desligar
      ficha: {
        id: { nome: NAME, conceito: 'Bardo' }, peso: '70', budget: 900,
        arsenal: [{ uid: 'p2a', ref: 'a:espada-longa' }], equip: { armaduras: [{ uid: 'p2r', base: 'couro', vestida: true }] },
        bolsas: [{ nome: 'Mochila', itens: [{ item: 'Corda', peso: '1', preco: '2' }] }],
        anteNom: { aliados: [{ u: 'p2n', n: 'Bran', v: 1 }] },
      },
      descricao: 'alta', historia: 'veio do sul', background: null, anotacoes: 'nota <b>',
      revisao_nota: NOTE, imagem_path: null, imagem_pos: null,
    },
    table: { id: 'p2-pmesa-1', nome: 'Mesa do Norte', mestre_id: 'outra-pessoa', xp_inicial: 1500 },
    xp: { xp: 1800 },
  };
}

// os limites da criação: o Anão dá um ponto de Vigor. `want`: o motivo de cada trilha marcada
const LIMIT_SHEET = { raca: 'anao', centelha: 2, attrs: { forca: 6, vigor: 6 }, skills: { briga: 5 }, skills2: { natacao: 5 } };
const LIMIT_CASES = {
  avulso: { alone: true, want: {} },
  nulo: { limits: null, want: {} },
  um: { limits: { atributo: 5 }, want: { forca: 'O Mestre pôs Atributo até 5' } },
  tres: {
    limits: { atributo: 4, habilidade: 4, centelha: 1 }, master: true,
    want: {
      forca: 'O Mestre pôs Atributo até 4', vigor: 'O Mestre pôs Atributo até 4, e a Raça soma 1', briga: 'O Mestre pôs Habilidade até 4',
      natacao: 'O Mestre pôs Habilidade até 4', centelha: 'O Mestre pôs Centelha até 1',
    },
  },
};
const limitCase = (id) => LIMIT_CASES[id.split('-lim-')[1]];

// o personagem `-lento` demora a chegar (a ordem "ilha antes"); pelo id, porque as entradas correm juntas
const SLOW_MS = 2500;
// o XP que o mestre deu à ficha da mesa 2
// (negativo, para o que sobra ficar estourado com a ficha de prova, que não gasta XP)
const MASTER_XP = -5;
const routed = new WeakSet();
function addRoutes(fakeAuth) {
  if (routed.has(fakeAuth)) return;
  routed.add(fakeAuth);
  addFileRoutes(fakeAuth);
  const denied = { status: 401, json: { code: 'PGRST301', message: 'JWT expired' } };
  const eq = (q, k) => (q?.[k] ?? '').replace(/^eq\./, '');
  fakeAuth.route('GET', (p, q) => p === '/rest/v1/personagens' && !!q?.id, async ({ session, entry }) => {
    if (!session) return denied;
    const id = eq(entry.query, 'id');
    if (id.endsWith('-lento')) await new Promise((ok) => setTimeout(ok, SLOW_MS));
    const master = id.includes('-mestre') ? { dono_id: 'outra-pessoa', mesa_id: 'p2-pmesa-2', revisao_nota: '' } : id.includes('-colega') ? { dono_id: 'outra-pessoa', revisao_nota: '' } : {};
    const c = { ...data(session.user).character, id, ...(id.includes('-enviado') ? { status: 'enviado' } : {}), ...master, ...portraitOf(id) };
    const lim = limitCase(id);
    if (lim) Object.assign(c, { ficha: { id: { nome: 'Bruni' }, ...LIMIT_SHEET }, mesa_id: lim.alone ? null : `p2-pmesa-lim-${id.split('-lim-')[1]}`, revisao_nota: '' }, lim.master ? { dono_id: 'outra-pessoa' } : {});
    return { json: id.startsWith('p2-pers-1') ? [c] : [] };
  });
  // a mesa 2 é da própria pessoa (ela é a mestre), com pouco XP para a ficha: o que sobra fica negativo
  // só as mesas desta prova (`p2-pmesa-*`): as de `p2-mesa.mjs` têm rota própria
  fakeAuth.route('GET', (p, q) => p === '/rest/v1/mesas' && (q?.id ?? '').startsWith('eq.p2-pmesa-'), ({ session, entry }) => {
    if (!session) return denied;
    if (eq(entry.query, 'id') === 'p2-pmesa-2') return { json: [{ id: 'p2-pmesa-2', nome: 'Mesa do Sul', mestre_id: session.user.id, xp_inicial: 10 }] };
    const lim = limitCase(eq(entry.query, 'id'));
    if (lim) return { json: [{ ...data(session.user).table, id: eq(entry.query, 'id'), limites_criacao: lim.limits, ...(lim.master ? { mestre_id: session.user.id } : {}) }] };
    return { json: [data(session.user).table] };
  });
  fakeAuth.route('GET', (p) => p === '/rest/v1/personagem_xp', ({ session, entry }) => {
    if (!session) return denied;
    return { json: [eq(entry.query, 'personagem_id').includes('-mestre') ? { xp: MASTER_XP } : data(session.user).xp] };
  });
  // o Desgaste: um degrau por personagem; o 4 é recusado, e o personagem `-semtabela` vê o banco de antes da migração
  const degrees = new Map([['p2-pers-1-enviado-desgaste', 2]]);
  const noTable = { status: 404, json: { code: 'PGRST205', details: null, hint: null, message: "Could not find the table 'public.personagem_desgaste' in the schema cache" } };
  fakeAuth.route('GET', (p) => p === '/rest/v1/personagem_desgaste', ({ session, entry }) => {
    if (!session) return denied;
    const id = eq(entry.query, 'personagem_id');
    if (id.endsWith('-semtabela')) return noTable;
    return { json: degrees.has(id) ? [{ degrau: degrees.get(id) }] : [] };
  });
  fakeAuth.route('POST', (p) => p === '/rest/v1/personagem_desgaste', ({ session, entry }) => {
    if (!session) return denied;
    const body = [JSON.parse(entry.body)].flat()[0];
    if (body.degrau === 4) return { status: 403, json: { code: '42501', details: null, hint: null, message: 'new row violates row-level security policy for table "personagem_desgaste"' } };
    degrees.set(body.personagem_id, body.degrau);
    return { status: 201, json: [{ degrau: body.degrau }] };
  });
  // o dano: três marcas por personagem; 99 de agravado é recusado, e o `-semdano` vê o banco de antes da migração
  const harms = new Map([['p2-pers-1-enviado-dano', { nao_letal: 2, letal: 1, agravado: 0 }]]);
  fakeAuth.route('GET', (p) => p === '/rest/v1/personagem_dano', ({ session, entry }) => {
    if (!session) return denied;
    const id = eq(entry.query, 'personagem_id');
    if (id.endsWith('-semdano')) return { status: 404, json: { ...noTable.json, message: "Could not find the table 'public.personagem_dano' in the schema cache" } };
    return { json: harms.has(id) ? [harms.get(id)] : [] };
  });
  fakeAuth.route('POST', (p) => p === '/rest/v1/personagem_dano', ({ session, entry }) => {
    if (!session) return denied;
    const { personagem_id: id, ...marks } = [JSON.parse(entry.body)].flat()[0];
    if (marks.agravado >= 99) return { status: 403, json: { code: '42501', details: null, hint: null, message: 'new row violates row-level security policy for table "personagem_dano"' } };
    harms.set(id, marks);
    return { status: 201, json: [marks] };
  });
  fakeAuth.route('POST', (p) => p === '/rest/v1/personagem_xp', ({ session }) => (session ? { status: 201, raw: '', type: 'text/plain' } : denied));
  fakeAuth.route('POST', (p) => p.startsWith('/rest/v1/rpc/'), ({ session }) => (session ? { status: 204, raw: '', type: 'text/plain' } : denied), { last: true });
  fakeAuth.route('PATCH', (p) => p === '/rest/v1/personagens', ({ session }) => (session ? { status: 204, raw: '', type: 'text/plain' } : denied));
  fakeAuth.route('POST', (p) => p === '/rest/v1/personagens', ({ session }) => (session ? { status: 201, json: { id: 'p2-ficha-nova' } } : denied));
}

// a ordem dos três momentos: a ficha chegou ao DOM, as ilhas hidrataram, o painel desenhou
const ORDER_PROBE = `window.__p2ordem = {};
(() => {
  const mark = (k) => { if (!(k in window.__p2ordem)) window.__p2ordem[k] = performance.now(); };
  new MutationObserver(() => {
    if (document.getElementById('ficha-salva')) mark('dados');
    if (document.documentElement && document.documentElement.dataset.islands === 'hydrated') mark('ilhas');
    if (document.querySelector('#raca-sel option')) mark('painel');
  }).observe(document, { subtree: true, childList: true, attributes: true });
})();`;

/** Os limites da criação: cada caso de `LIMIT_CASES`, numa aba. */
async function checkLimits({ open, problem, calls, rel, ev }) {
  const marks = `JSON.stringify(Object.fromEntries([...document.querySelectorAll('.passa-limite')].map((r) => [r.querySelector('.dots').dataset.key, r.querySelector('.limite-aviso')?.textContent ?? ''])))`;
  const dot = (d) => `document.querySelector('.dots[data-kind="attr"][data-key="forca"] .dot[data-d="${d}"]')`;
  let ms = 0;
  for (const [name, { want }] of Object.entries(LIMIT_CASES)) {
    const { page, hydrateMs } = await open(`${rel}?id=p2-pers-1-lim-${name}`);
    ms = hydrateMs;
    await page.waitFor("document.querySelector('.idrow .txt[data-id=nome]')?.value === 'Bruni' && document.querySelector('.dots[data-kind=\"attr\"]')", 20000).catch(() => problem(`limites ${name}: a ficha não apareceu`));
    const sorted = (o) => JSON.stringify(Object.entries(o).sort());
    const got = JSON.parse(await ev(page, marks));
    if (sorted(got) !== sorted(want)) problem(`limites ${name}: ${JSON.stringify(got)}`);
    const some = Object.keys(want).length > 0;
    const page0 = await ev(page, `({ attr: document.getElementById('ficha-salva').hasAttribute('data-limites'), texto: document.getElementById('pg').textContent.includes('O Mestre pôs'), estouro: document.documentElement.scrollWidth - innerWidth })`);
    if (page0.attr !== some || page0.texto !== some || page0.estouro > 0) problem(`limites ${name}, a página: ${JSON.stringify(page0)}`);
    if (process.env.FOTOS) {
      await ev(page, "document.getElementById('attrs').scrollIntoView({ block: 'center', behavior: 'instant' })");
      writeFileSync(join(process.env.FOTOS, `limites-${name}.png`), Buffer.from((await page.send('Page.captureScreenshot', { format: 'png' })).data, 'base64'));
    }
    if (name !== 'um') continue;
    // descer tira a marca, subir a traz de volta: a bolinha não trava, e a ficha com o que passa é gravada
    const saves = () => calls.filter((c) => c.method === 'PATCH' && c.path === '/rest/v1/personagens');
    await ev(page, `${dot(6)}.click()`);
    if ((await ev(page, marks)) !== '{}') problem(`limites: no limite, a marca ficou: ${await ev(page, marks)}`);
    const before = saves().length;
    await ev(page, `${dot(6)}.click()`);
    if (sorted(JSON.parse(await ev(page, marks))) !== sorted(want)) problem('limites: acima do limite, a marca não voltou');
    if ((await ev(page, "document.querySelectorAll('.limite-aviso').length")) !== 1) problem('limites: o motivo se repetiu');
    for (const end = Date.now() + 6000; saves().length === before && Date.now() < end;) await new Promise((ok) => setTimeout(ok, 50));
    if (JSON.parse(saves().at(-1)?.body ?? '{}').ficha?.atributos?.forca !== 6) problem(`limites: a ficha acima do limite não foi gravada: ${saves().at(-1)?.body}`);
  }
  return `${Object.keys(LIMIT_CASES).length} casos, ilhas em ${ms} ms`;
}

/** A caixa do Desgaste na ficha já enviada, e a página com o banco sem a tabela. */
async function checkStrain({ open, problem, calls, rel, ev }) {
  const path = `${rel}?id=p2-pers-1-enviado-desgaste`;
  const look = "((b) => JSON.stringify([b.hidden, b.disabled, b.querySelector('input:checked')?.value]))(document.getElementById('desgaste'))";
  const until = (page, want, why) => page.waitFor(`${look} === ${JSON.stringify(JSON.stringify(want))}`, 10000).catch(async () => problem(`desgaste, ${why}: ${await ev(page, look)}`));
  const pick = (page, n) => ev(page, `document.querySelector('#desgaste input[value="${n}"]').click()`);
  const saves = () => calls.filter((c) => c.method !== 'GET');
  const { page, hydrateMs } = await open(path);
  await until(page, [false, false, '2'], 'o degrau do banco');
  const text = await ev(page, "document.querySelector('#desgaste p').textContent");
  if (text !== '−1d6 por degrau em todas as jogadas, menos a Iniciativa.') problem(`desgaste, o texto: ${text}`);
  if (process.env.FOTOS) {
    await ev(page, "document.getElementById('desgaste').scrollIntoView({ block: 'center', behavior: 'instant' })");
    writeFileSync(join(process.env.FOTOS, 'desgaste.png'), Buffer.from((await page.send('Page.captureScreenshot', { format: 'png' })).data, 'base64'));
  }
  await pick(page, 3);
  for (const end = Date.now() + 5000; !saves().length && Date.now() < end;) await new Promise((ok) => setTimeout(ok, 50));
  const body = saves()[0] && [JSON.parse(saves()[0].body)].flat()[0];
  if (JSON.stringify(body) !== JSON.stringify({ personagem_id: 'p2-pers-1-enviado-desgaste', degrau: 3 }) && JSON.stringify(body) !== JSON.stringify({ degrau: 3, personagem_id: 'p2-pers-1-enviado-desgaste' })) problem(`desgaste, o que se gravou: ${JSON.stringify(saves())}`);
  // a recusa: o aviso, e a escolha volta ao que o banco tem
  await pick(page, 4);
  await page.waitFor("document.querySelector('dialog.ui-dlg[open]')?.textContent.includes('mudam o Desgaste')", 10000).catch(() => problem('desgaste: a recusa não avisou'));
  await until(page, [false, false, '3'], 'depois da recusa');
  if (saves().length !== 2 || saves().some((c) => c.path !== '/rest/v1/personagem_desgaste')) problem(`desgaste, os pedidos: ${JSON.stringify(saves())}`);
  const again = await open(path);
  await until(again.page, [false, false, '3'], 'ao abrir de novo');
  const old = await open(`${rel}?id=p2-pers-1-semtabela`);
  await old.page.waitFor("document.querySelector('.dots[data-kind=\"attr\"]')", 20000).catch(() => problem('desgaste: sem a tabela, a ficha não abriu'));
  await new Promise((ok) => setTimeout(ok, 500));
  if ((await ev(old.page, "document.getElementById('desgaste').hidden")) !== true) problem('desgaste: sem a tabela, a caixa apareceu');
  return `ilhas em ${hydrateMs} ms`;
}

/** A caixa da Vida: o dono, a ficha que se edita, o Mestre, o colega e o banco sem a tabela. */
async function checkHarm({ open, problem, calls, rel, ev }) {
  const look = "((b) => JSON.stringify([b.hidden, ...['vida', 'estado', 'marcas'].map((k) => b.querySelector(`[data-dano=${k}]`).textContent)]))(document.getElementById('dano-ficha'))";
  const until = (page, want, why) => page.waitFor(`${look} === ${JSON.stringify(JSON.stringify([false, ...want]))}`, 10000).catch(async () => problem(`dano, ${why}: ${await ev(page, look)} em vez de ${JSON.stringify(want)}`));
  const max = async (page) => {
    await page.waitFor("document.querySelector('#derived .dv')", 20000).catch(() => problem('dano: a ficha não abriu'));
    return +(await ev(page, "document.querySelector('#derived .dv').textContent"));
  };
  const click = (page, gesture, points) => ev(page, `((b) => { b.querySelector('input').value = '${points}'; b.querySelector('[data-gesto=${gesture}]').click(); })(document.getElementById('dano-ficha'))`);
  const saves = () => calls.filter((c) => c.method !== 'GET');
  const settle = () => new Promise((ok) => setTimeout(ok, 800));
  const marks = (n, l, a) => `Não letal ${n} · Letal ${l} · Agravado ${a}`;

  const path = `${rel}?id=p2-pers-1-enviado-dano`;
  const { page, hydrateMs } = await open(path);
  const hp = await max(page);
  await until(page, [`${hp - 3} de ${hp}`, 'Saudável', marks(2, 1, 0)], 'ao abrir');
  if (process.env.FOTOS) {
    await ev(page, "document.getElementById('dano-ficha').scrollIntoView({ block: 'center', behavior: 'instant' })");
    writeFileSync(join(process.env.FOTOS, 'dano.png'), Buffer.from((await page.send('Page.captureScreenshot', { format: 'png' })).data, 'base64'));
  }
  // dois cliques seguidos somam, um pedido para cada
  await click(page, 'letal', 3);
  await click(page, 'agravado', 1);
  await until(page, [`${hp - 7} de ${hp}`, ((hp - 7) * 100) / hp >= 61 ? 'Saudável' : 'Machucado', marks(2, 4, 1)], 'depois de dois golpes');
  await click(page, 'nao_letal', hp);
  await until(page, [`−7 de ${hp}`, 'Desacordado', marks(hp + 2, 4, 1)], 'com a Vida abaixo de 0');
  await click(page, 'curar', hp + 4);
  await until(page, [`${hp - 3} de ${hp}`, 'Saudável', marks(0, 2, 1)], 'depois da cura');
  const sent = saves().map((c) => [c.path, [JSON.parse(c.body)].flat()[0]]);
  const want = [[2, 4, 0], [2, 4, 1], [hp + 2, 4, 1], [0, 2, 1]];
  const same = sent.length === want.length && sent.every(([p, b], i) => p === '/rest/v1/personagem_dano' && Object.keys(b).length === 4 && b.personagem_id === 'p2-pers-1-enviado-dano' && b.nao_letal === want[i][0] && b.letal === want[i][1] && b.agravado === want[i][2]);
  if (!same) problem(`dano, o que se gravou: ${JSON.stringify(sent)}`);
  await click(page, 'agravado', 98);
  await page.waitFor("document.querySelector('dialog.ui-dlg[open]')?.textContent.includes('mudam o dano')", 10000).catch(() => problem('dano: a recusa não avisou'));
  await until(page, [`${hp - 3} de ${hp}`, 'Saudável', marks(0, 2, 1)], 'depois da recusa');
  const before = saves().length;
  await click(page, 'letal', '');
  await click(page, 'letal', 0);
  await settle();
  if (saves().length !== before) problem('dano: o número que não serve foi gravado');
  const again = await open(path);
  await max(again.page);
  await until(again.page, [`${hp - 3} de ${hp}`, 'Saudável', marks(0, 2, 1)], 'ao abrir de novo');

  // no celular, na aba do Perfil: a caixa cabe na tela
  await again.page.send('Emulation.setDeviceMetricsOverride', { width: 390, height: 844, deviceScaleFactor: 1, mobile: true });
  await ev(again.page, "document.querySelector('.ftab-bar [data-ftab=\"perfil\"]')?.click()");
  await settle();
  const phone = await ev(again.page, "((b) => { b.scrollIntoView({ block: 'center', behavior: 'instant' }); const r = b.getBoundingClientRect(); return { largura: r.width, direita: r.right, sobra: document.documentElement.scrollWidth - innerWidth }; })(document.getElementById('dano-ficha'))");
  if (!(phone.largura > 200) || phone.direita > 390 || phone.sobra > 0) problem(`dano, no celular: ${JSON.stringify(phone)}`);
  if (process.env.FOTOS) writeFileSync(join(process.env.FOTOS, 'dano-celular.png'), Buffer.from((await again.page.send('Page.captureScreenshot', { format: 'png' })).data, 'base64'));

  // a ficha que se edita: a máxima nova chega à caixa, e a ficha gravada não leva o dano
  const draft = await open(`${rel}?id=p2-pers-1-rascunho-dano`);
  const first = await max(draft.page);
  await until(draft.page, [`${first} de ${first}`, 'Saudável', marks(0, 0, 0)], 'sem linha no banco');
  const from = saves().length;
  await ev(draft.page, "document.querySelector('.dots[data-kind=\"attr\"][data-key=\"vigor\"] .dot[data-d=\"4\"]').click()");
  const grown = await max(draft.page);
  if (!(grown > first)) problem(`dano: o Vigor não mudou a Vida (${first}, ${grown})`);
  await until(draft.page, [`${grown} de ${grown}`, 'Saudável', marks(0, 0, 0)], 'com o Vigor novo');
  for (const end = Date.now() + 6000; saves().length === from && Date.now() < end;) await new Promise((ok) => setTimeout(ok, 50));
  await settle();
  const kept = saves().slice(from);
  if (!kept.length || kept.some((c) => c.method !== 'PATCH' || c.path !== '/rest/v1/personagens' || /nao_letal|agravado/.test(c.body))) problem(`dano, o que a ficha gravou: ${JSON.stringify(kept.map((c) => [c.method, c.path, c.body.match(/.{0,40}(nao_letal|agravado).{0,40}/)?.[0]]))}`);

  const master = await open(`${rel}?id=p2-pers-1-mestre-enviado-dano`);
  const his = await max(master.page);
  await until(master.page, [`${his} de ${his}`, 'Saudável', marks(0, 0, 0)], 'na tela do Mestre');
  await click(master.page, 'letal', 1);
  await until(master.page, [`${his - 1} de ${his}`, 'Saudável', marks(0, 1, 0)], 'o golpe do Mestre');

  for (const [who, id, asks] of [['o colega', 'p2-pers-1-enviado-colega', false], ['sem a tabela', 'p2-pers-1-enviado-semdano', true]]) {
    const start = calls.length;
    const other = await open(`${rel}?id=${id}`);
    await max(other.page);
    await settle();
    if ((await ev(other.page, "document.getElementById('dano-ficha').hidden")) !== true) problem(`dano, ${who}: a caixa apareceu`);
    if ((await ev(other.page, "!!document.querySelector('dialog[open]')")) !== false) problem(`dano, ${who}: um aviso na tela`);
    if (calls.slice(start).some((c) => c.path === '/rest/v1/personagem_dano') !== asks) problem(`dano, ${who}: a página ${asks ? 'não leu' : 'pediu'} o dano`);
  }
  return `ilhas em ${hydrateMs} ms`;
}

/**
 * Roda a entrada `viewer`. `env`: `{ server, base, fakeAuth, openWithIslands, newTab, contextId }`.
 * Os problemas vão para `ctx.problems`; devolve o resumo da linha da página.
 */
export async function checkPersonagemPart(env, rel, ctx, viewer) {
  const { fakeAuth, base } = env;
  addRoutes(fakeAuth);
  const problem = (m) => ctx.problems.push(`personagem ${viewer}: ${m}`);
  const calls = [];
  const packageRequests = [];
  const open = async (path, { header = false, slowSheet = 0 } = {}) => {
    const tab = await env.newTab(env.contextId, ctx);
    await tab.send('Network.enable');
    tab.on('Network.requestWillBeSent', (p) => {
      const { method, url } = p.request;
      if (url.startsWith(fakeAuth.url) && method !== 'OPTIONS') calls.push({ method, path: new URL(url).pathname, query: new URL(url).search, body: p.request.postData ?? null });
      if (url.includes('centelha_conta')) packageRequests.push(url);
    });
    await tab.send('Page.addScriptToEvaluateOnNewDocument', { source: `if (!localStorage.getItem(${JSON.stringify(SHEET_KEY)})) localStorage.setItem(${JSON.stringify(SHEET_KEY)}, ${JSON.stringify(LOCAL_SHEET)});` });
    await tab.send('Page.addScriptToEvaluateOnNewDocument', { source: ORDER_PROBE });
    if (slowSheet) {
      await tab.send('Fetch.enable', { patterns: [{ urlPattern: '*pkg/centelha_ficha_bg.wasm*' }] });
      tab.on('Fetch.requestPaused', (p) => {
        setTimeout(() => tab.send('Fetch.continueRequest', { requestId: p.requestId }).catch(() => {}), slowSheet);
      });
    }
    if (header) await tab.send('Network.setExtraHTTPHeaders', { headers: { [NO_CONFIG_HEADER]: '1' } });
    return env.openWithIslands(env.contextId, ctx, `${env.server.origin}${base}${path}`, tab);
  };
  const ev = (page, e) => page.eval(e);
  const local = (page) => ev(page, `JSON.stringify(Object.keys(localStorage).filter((k) => k.startsWith('centelha:ficha')).map((k) => [k, localStorage.getItem(k)]))`);
  const LOCAL_WANT = JSON.stringify([[SHEET_KEY, LOCAL_SHEET]]);

  if (viewer === 'sem configuração') {
    const { page, hydrateMs } = await open(`${rel}?id=p2-pers-1`, { header: true });
    await new Promise((ok) => setTimeout(ok, 500));
    const got = await ev(page, `({ setup: !document.getElementById('setup').hidden, loading: !document.getElementById('carregando').hidden, pg: !document.getElementById('pg').hidden,
      dados: !!document.getElementById('ficha-salva'), painel: document.querySelectorAll('#raca-sel option').length })`);
    if (!got.setup || got.loading || got.pg || got.dados || got.painel) problem(`o aviso à vista e nada da ficha: ${JSON.stringify(got)}`);
    if (packageRequests.length) problem('sem a configuração a página baixou o pacote da conta');
    if (calls.length) problem(`sem a configuração a página pediu ao servidor: ${JSON.stringify(calls)}`);
    if ((await local(page)) !== LOCAL_WANT) problem(`o localStorage da ficha/ mudou: ${await local(page)}`);
    return `ilhas em ${hydrateMs} ms`;
  }

  if (viewer === 'sem sessão') {
    const { page, hydrateMs } = await open(`${rel}?id=p2-pers-1`);
    const want = `?proximo=${encodeURIComponent(`${base}${rel}?id=p2-pers-1`)}`;
    await page.waitFor(`location.pathname === ${JSON.stringify(`${base}entrar/`)} && location.search === ${JSON.stringify(want)}`, 15000)
      .catch(async () => problem(`não foi para entrar/${want}: está em ${await ev(page, 'location.pathname + location.search').catch(() => '?')}`));
    if (calls.some((c) => c.path.startsWith('/rest/'))) problem(`sem sessão a página leu as tabelas: ${JSON.stringify(calls)}`);
    return `ilhas em ${hydrateMs} ms`;
  }

  const user = fakeUser('Ana');
  const scenario = fakeAuth.register({ user });
  ctx.session = { scenario, kind: 'valida' };
  if (PORTRAIT_VIEWERS.includes(viewer)) return checkPortraitPart({ open, calls, problem, rel, base, fakeAuth }, viewer);
  if (viewer === 'com sessão, mestre') {
    const { page, hydrateMs } = await open(`${rel}?id=p2-pers-1-mestre-enviado`);
    return checkMaster(page, { problem, calls, user, fakeAuth, hydrateMs });
  }
  if (viewer === 'com sessão, desgaste') return checkStrain({ open, problem, calls, rel, ev });
  if (viewer === 'com sessão, dano') return checkHarm({ open, problem, calls, rel, ev });
  if (viewer === 'com sessão, limites') return checkLimits({ open, problem, calls, rel, ev });
  const after = viewer === 'com sessão, ilha depois';
  const readOnly = viewer === 'com sessão, só ler';
  const { page, hydrateMs } = await open(`${rel}?id=${after ? 'p2-pers-1' : readOnly ? 'p2-pers-1-lento-enviado' : 'p2-pers-1-lento'}`, { slowSheet: after ? 3000 : 0 });
  await page.waitFor("document.querySelector('#raca-sel option') && document.querySelector('.idrow .txt[data-id=nome]').value !== ''", 20000)
    .catch(() => problem('a ficha salva não apareceu no painel'));
  const order = await ev(page, 'window.__p2ordem');
  const { dados, ilhas, painel } = order;
  if (after ? !(dados < ilhas && ilhas <= painel) : !(ilhas < dados && dados <= painel)) problem(`a ordem (${after ? 'ficha, ilhas, painel' : 'ilhas, ficha, painel'}): ${JSON.stringify(order)}`);
  if ((await local(page)) !== LOCAL_WANT) problem(`o localStorage da ficha/ mudou na abertura: ${await local(page)}`);
  if (after) {
    // a ficha que já estava lá também traz o XP da mesa
    const orc = await ev(page, "((b) => [b.value, b.disabled])(document.getElementById('xpBudget'))");
    if (JSON.stringify(orc) !== JSON.stringify(['1800', true])) problem(`o XP da mesa com a ilha depois: ${JSON.stringify(orc)}`);
    return `ilhas em ${hydrateMs} ms`;
  }

  const got = await ev(page, `(() => {
    const t = (id) => document.getElementById(id)?.textContent ?? null;
    const crumbs = [...document.querySelectorAll('main.content nav.crumbs > *')].filter((e) => !e.classList.contains('crumb-sep')).map((e) => [e.textContent, e.getAttribute('href')]);
    const ta = [...document.querySelectorAll('textarea[data-campo]')].map((e) => [e.dataset.campo, e.value, e.readOnly]);
    return { back: [t('link-mesa'), document.getElementById('link-mesa').getAttribute('href')], mesa: t('pers-mesa'), nome: t('pers-nome'), xp: t('xp-nota'),
      recado: document.getElementById('revisao-box').innerHTML, recadoVisto: !document.getElementById('revisao-box').hidden, crumbs, ta,
      fichaNome: document.querySelector('.idrow .txt[data-id=nome]').value, scripts: document.querySelectorAll('#ficha-salva').length, pwn: window.__p2pwn ?? null, imgs: document.querySelectorAll('#ficha-wrap img[onerror]').length,
      loading: !document.getElementById('carregando').hidden, erro: !document.getElementById('erro').hidden,
      historia: !!document.querySelector('.ftab-bar [data-ftab=historia]'),
      orc: ((b) => [b.value, b.disabled, b.title, document.getElementById('xpRem').textContent, document.getElementById('ficha-salva').getAttribute('data-orcamento')])(document.getElementById('xpBudget')) };
  })()`);
  const say = (m) => problem(`${m}: ${JSON.stringify(got)}`);
  if (got.loading || got.erro) say('o "Carregando…" e o erro deviam estar escondidos');
  if (got.back[0] !== '‹ voltar à mesa' || got.back[1] !== `${base}mesa/grupo?id=p2-pmesa-1`) say('o "voltar" do jogador');
  // quem pode editar: a gravação da abertura (900 ms depois) já põe o nome da ficha no cabeçalho e no último degrau
  const opened = readOnly ? ['Aria'] : ['Aria', NAME];
  if (got.mesa !== 'Mesa: Mesa do Norte' || !opened.includes(got.nome) || got.xp !== 'XP definido pelo mestre: 1800') say('o cabeçalho');
  // o recado é só do dono com a ficha em rascunho
  if (readOnly ? got.recadoVisto : (got.recado !== '<strong>O mestre pediu ajustes:</strong> Baixe a &lt;Força&gt;' || !got.recadoVisto)) say('o recado escapado');
  const wantCrumbs = [['Início', base], ['Mesas / Fichas', `${base}mesas`], ['Mesa do Norte', `${base}mesa/grupo?id=p2-pmesa-1`], ['Aria', null]];
  const crumbsOk = opened.some((n) => JSON.stringify(got.crumbs) === JSON.stringify([...wantCrumbs.slice(0, -1), [n, null]]));
  if (!crumbsOk || got.crumbs.at(-1)?.[0] !== got.nome) say('a trilha');
  if (JSON.stringify(got.ta) !== JSON.stringify([['descricao', 'alta', readOnly], ['historia', 'veio do sul', readOnly], ['background', '', readOnly], ['anotacoes', 'nota <b>', readOnly]])) say(readOnly ? 'os quatro textos só para ler' : 'os quatro textos editáveis');
  if (got.fichaNome !== NAME || got.scripts !== 1 || got.pwn !== null || got.imgs !== 0) say('a ficha salva no painel, com o nome como texto');
  if (!got.historia) say('a aba História');
  // o XP do mestre no lugar do da ficha, com o campo travado (budgetValor e budgetLocked)
  if (JSON.stringify(got.orc.slice(0, 3)) !== JSON.stringify(['1800', true, 'O XP é definido pelo mestre da mesa.']) || got.orc[4] !== '1800' || !/^\d+$/.test(got.orc[3]) || +got.orc[3] > 1800) say('o XP da mesa');

  if (!readOnly) return checkEditing(page, ctx, { problem, calls, local, LOCAL_WANT, env, rel, user, fakeAuth, base, hydrateMs });

  // o que o readOnly do site atual não escreve e o que ele desliga
  const ro = await ev(page, `(() => {
    const q = (s) => document.querySelectorAll('#pg ' + s).length;
    const off = (s) => [...document.querySelectorAll('#pg ' + s)].every((e) => e.disabled);
    const rd = (s) => [...document.querySelectorAll('#pg ' + s)].every((e) => e.readOnly);
    return {
      ausentes: ['[data-ars-add]', '[data-arm-add]', '[data-ars-rm]', '[data-arm-rm]', '[data-eqm-tog]', '[data-eqm-reset]', '[data-bolsa-add]', '[data-bolsa-rm]', '[data-ante-add]', '[data-ante-rm]', '.eq-enq-dica', '.eq-peca[tabindex]'].filter((s) => q(s) > 0),
      presentes: ['.eq-peca[data-ars]', '.eq-peca[data-arm-peca]', '[data-arm-vestir]', '.bolsa', '[data-bolsa]', '[data-fa-carga]', '[data-ante-nome]', '#raca-sel', '#xpBudget', '.idrow .txt', '#corpo-massa'].filter((s) => q(s) === 0),
      ligados: ['[data-arm-vestir]', '[data-bolsa]', '[data-bolsa-nome]', '[data-bolsa-peso]', '[data-fa-carga]', '[data-ante-nome]', '#raca-sel', '#xpBudget', '.ef-card input[type=checkbox]'].filter((s) => !off(s)),
      escreviveis: ['.idrow .txt', '#corpo-massa'].filter((s) => !rd(s)),
      visiveis: ['#f-import', '#f-reset'].filter((s) => [...document.querySelectorAll(s)].some((e) => getComputedStyle(e).display !== 'none')),
    };
  })()`);
  for (const [k, v] of Object.entries(ro)) if (v.length) problem(`o readOnly, ${k}: ${v.join(', ')}`);

  // clicar e digitar em tudo: nada da ficha muda
  const SNAP = `(() => {
    const pg = document.getElementById('pg');
    const vals = [...pg.querySelectorAll('input, select, textarea')].map((e) => (e.type === 'checkbox' ? e.checked : e.value));
    return JSON.stringify([document.getElementById('ficha-wrap').innerHTML, document.querySelector('.pers-cab').innerHTML, vals]);
  })()`;
  const before = await ev(page, SNAP);
  const clicked = await ev(page, `(() => {
    // o que o readOnly do site atual deixa: abrir e fechar, ver e ampliar (o resto é edição)
    // os botões do fluxo (#status-acoes) não são da ficha: o dono de uma ficha enviada pode cancelar o envio
    // os arquivos (.arq-tools, #arqs) também não: o dono os gerencia em qualquer estado da ficha (F4d)
    // a caixa da Vida (#dano-ficha) também não: o dono marca o dano em qualquer estado da ficha (ADR 0021)
    const keep = '#status-acoes, #dano-ficha, .arq-tools, #arqs, .ftab-bar, .barh-tog, #deriv-toggle, #cam-all, #fx-mais, a[href], .rolador, [data-camtog], [data-eftog], [data-ef-all], [data-ef-so], .arte-nm, [data-efpop], [data-eqm-tog], [data-eq-zoom], [data-eq-zoom-arte], .eq-lb-fechar, .trow .nm';
    const all = [...document.querySelectorAll('#pg button, #pg .dot, #pg [data-tech], #pg input[type=checkbox], #pg .pill, #pg [data-efeito]')].filter((e) => !e.closest(keep));
    all.forEach((e) => e.click());
    return all.length;
  })()`);
  if (clicked < 20) problem(`poucos alvos para clicar (${clicked}): a ficha desenhou?`);
  for (const sel of ['.idrow .txt[data-id=nome]', '#xpBudget', 'textarea[data-campo=historia]', '#corpo-massa']) {
    await ev(page, `document.querySelector(${JSON.stringify(sel)})?.focus()`);
    await page.send('Input.insertText', { text: 'zz' });
  }
  await new Promise((ok) => setTimeout(ok, 400));
  const afterSnap = await ev(page, SNAP);
  if (afterSnap !== before) problem(`o DOM da ficha mudou depois dos cliques e da digitação (${before.length} para ${afterSnap.length} caracteres)`);
  if ((await local(page)) !== LOCAL_WANT) problem(`o localStorage da ficha/ mudou depois dos cliques: ${await local(page)}`);
  if (calls.some((c) => c.method !== 'GET')) problem(`a ficha só para ler escreveu no servidor: ${JSON.stringify(calls.filter((c) => c.method !== 'GET'))}`);
  return `ilhas em ${hydrateMs} ms`;
}

/**
 * A ficha que o dono pode editar (rascunho, F4b): os textos gravam 700 ms depois da última tecla e mostram "Salvo"
 * por 1,2 s; a ficha grava 900 ms depois da última mudança, uma vez só para mudanças seguidas, com o resumo do motor,
 * e o nome novo vai para o cabeçalho e para o último degrau; o `localStorage` da `ficha/` não muda. Depois,
 * `?novo=1&mesa=` cria e vai para a ficha nova.
 */
async function checkEditing(page, ctx, { problem, calls, local, LOCAL_WANT, env, rel, user, fakeAuth, base, hydrateMs }) {
  const ev = (e) => page.eval(e);
  const sleep = (ms) => new Promise((ok) => setTimeout(ok, ms));
  const patches = () => calls.filter((c) => c.method === 'PATCH');
  // como no site atual, desenhar a ficha aberta já a salva (o recompute do montarFicha chama o save): uma gravação
  // da ficha normalizada, 900 ms depois
  await sleep(1500);
  const opening = patches();
  let first = null;
  try { first = JSON.parse(opening[0]?.body ?? 'null'); } catch {}
  if (opening.length !== 1 || first?.ficha?.nome !== NAME || first?.nome !== NAME || typeof first?.resumo?.pv !== 'number') problem(`a gravação da abertura: ${JSON.stringify(opening).slice(0, 400)}`);
  const writes = () => patches().slice(opening.length);
  // um texto
  // a caixa fica na aba História, escondida: o valor e o evento `input` direto, como a digitação os deixa
  await ev("((t) => { t.value += ' e do mar'; t.dispatchEvent(new Event('input', { bubbles: true })); })(document.querySelector('textarea[data-campo=historia]'))");
  await sleep(350);
  if (writes().length) problem('o texto gravou antes dos 700 ms');
  await page.waitFor("document.getElementById('txt-status').textContent === 'Salvo'", 4000).catch(() => problem('o "Salvo" do texto não apareceu'));
  const text = writes();
  if (text.length !== 1 || text[0].path !== '/rest/v1/personagens' || text[0].query !== '?id=eq.p2-pers-1-lento' || text[0].body !== JSON.stringify({ historia: 'veio do sul e do mar' })) problem(`o texto gravado: ${JSON.stringify(text)}`);
  await page.waitFor("document.getElementById('txt-status').textContent === ''", 4000).catch(() => problem('o "Salvo" não sumiu'));
  // a ficha: duas mudanças seguidas no nome, uma gravação
  await ev("((i) => { i.value = 'Ka'; i.dispatchEvent(new Event('input', { bubbles: true })); i.value = 'Kael'; i.dispatchEvent(new Event('input', { bubbles: true })); })(document.querySelector('.idrow .txt[data-id=nome]'))");
  await sleep(500);
  if (writes().length !== 1) problem('a ficha gravou antes dos 900 ms');
  await page.waitFor("document.getElementById('pers-nome').textContent === 'Kael'", 5000).catch(() => problem('o nome novo não foi para o cabeçalho'));
  await sleep(300);
  const sheet = writes().slice(1);
  let body = null;
  try { body = JSON.parse(sheet[0]?.body ?? 'null'); } catch {}
  const keys = body ? Object.keys(body).join(',') : '';
  if (sheet.length !== 1 || keys !== 'ficha,resumo,nome,conceito,atualizado_em' || body.ficha?.nome !== 'Kael' || body.nome !== 'Kael' || body.conceito !== 'Bardo'
    || typeof body.resumo?.pv !== 'number' || typeof body.resumo?.soak?.corte !== 'number' || !/^\d{4}-\d\d-\d\dT\d\d:\d\d:\d\d\.\d{3}Z$/.test(body.atualizado_em)) {
    problem(`a ficha gravada: ${JSON.stringify(sheet)}`);
  }
  const crumb = await ev("document.querySelector('main.content nav.crumbs').lastElementChild.textContent");
  if (crumb !== 'Kael') problem(`o último degrau: ${crumb}`);
  if ((await local(page)) !== LOCAL_WANT) problem(`o localStorage da ficha/ mudou ao editar: ${await local(page)}`);

  // `?novo=1&mesa=`: cria na mesa e vai para a ficha nova
  // a ficha nova sai antes de as ilhas hidratarem, para `personagem?id=` (sem a barra, como o site atual): o
  // servidor da prova não redireciona, e a prova responde o destino com uma página vazia e confere o endereço
  const tab = await env.newTab(env.contextId, ctx);
  await tab.send('Network.enable');
  tab.on('Network.requestWillBeSent', (p) => { const { method, url } = p.request; if (url.startsWith(fakeAuth.url) && method !== 'OPTIONS') calls.push({ method, path: new URL(url).pathname, query: new URL(url).search, body: p.request.postData ?? null }); });
  await tab.send('Fetch.enable', { patterns: [{ urlPattern: `*${base}personagem\\?*` }] });
  tab.on('Fetch.requestPaused', (p) => {
    tab.send('Fetch.fulfillRequest', { requestId: p.requestId, responseCode: 200, responseHeaders: [{ name: 'content-type', value: 'text/html; charset=utf-8' }], body: Buffer.from('<!doctype html><link rel="icon" href="data:,"><title>p2</title>').toString('base64') }).catch(() => {});
  });
  await tab.send('Page.enable');
  await tab.goto(`${env.server.origin}${base}${rel}?novo=1&mesa=p2-pmesa-1`);
  const novo = { page: tab };
  await novo.page.waitFor(`[${JSON.stringify(`${base}personagem`)}, ${JSON.stringify(`${base}personagem/`)}].includes(location.pathname) && location.search === '?id=p2-ficha-nova'`, 15000)
    .catch(async () => problem(`a ficha nova não abriu: ${await novo.page.eval('location.href').catch(() => '?')}`));
  const insert = calls.find((c) => c.method === 'POST' && c.path === '/rest/v1/personagens');
  if (!insert || !insert.body.includes('"mesa_id":"p2-pmesa-1"') || !insert.body.includes(`"dono_id":"${user.id}"`)) problem(`o pedido de criar: ${JSON.stringify(insert)}`);
  const strays = fakeAuth.unexpected.filter((u) => !u.includes('/auth/v1/'));
  if (strays.length) problem(`pedidos que o servidor falso não esperava: ${strays.join('; ')}`);
  return `ilhas em ${hydrateMs} ms`;
}

/**
 * O mestre numa ficha enviada de outra pessoa (F4c): a caixa do XP, os botões e o que cada um faz, com os diálogos
 * do site (`dialog.ui-dlg`) e nunca os do navegador.
 */
async function checkMaster(page, { problem, calls, user, fakeAuth, hydrateMs }) {
  const ev = (e) => page.eval(e);
  const sleep = (ms) => new Promise((ok) => setTimeout(ok, ms));
  const natives = [];
  page.on('Page.javascriptDialogOpening', (d) => {
    natives.push(d.type);
    page.send('Page.handleJavaScriptDialog', { accept: false }).catch(() => {});
  });
  const ready = "document.querySelector('#raca-sel option') && document.querySelectorAll('#status-acoes button').length === 2 && /^-?\\d+$/.test(document.getElementById('xpRem').textContent)";
  const reloaded = async (what) => {
    await page.waitFor(`!window.__p2antes && ${ready}`, 20000).catch(() => problem(`a página não recarregou depois de ${what}`));
    await ev('window.__p2antes = 1');
  };
  await page.waitFor(ready, 20000).catch(() => problem('a ficha do mestre não abriu com os dois botões'));
  await ev('window.__p2antes = 1');
  const open = await ev(`(() => ({
    caixa: !document.getElementById('mestre-xp').hidden && getComputedStyle(document.getElementById('mestre-xp')).display !== 'none',
    valor: document.getElementById('xp-input').value,
    botoes: [...document.querySelectorAll('#status-acoes button')].map((b) => [b.textContent, b.className]),
    resto: document.getElementById('xpRem').textContent,
  }))()`);
  if (!open.caixa || open.valor !== String(MASTER_XP)) problem(`a caixa do XP do mestre: ${JSON.stringify(open)}`);
  if (JSON.stringify(open.botoes) !== JSON.stringify([['Aprovar', 'btn primary'], ['Devolver com recado', 'btn ']])) problem(`os botões do mestre: ${JSON.stringify(open.botoes)}`);
  if (!(+open.resto < 0)) problem(`o XP que sobra devia estar estourado: ${open.resto}`);
  const posts = () => calls.filter((c) => c.method === 'POST');
  const dialog = "document.querySelector('dialog.ui-dlg[open]')";
  const click = (i) => ev(`document.querySelectorAll('#status-acoes button')[${i}].click()`);

  // aprovar estourado: pergunta, e cancelar não grava
  await click(0);
  await page.waitFor(dialog, 4000).catch(() => problem('aprovar estourado não perguntou'));
  const ask = await ev(`((d) => d && [d.querySelector('.ui-dlg-tit').textContent, d.querySelector('.ui-dlg-msg').textContent, d.querySelector('.ui-dlg-ok').textContent, document.activeElement?.className])(${dialog})`);
  if (JSON.stringify(ask?.slice(0, 3)) !== JSON.stringify(['Aprovar ficha', `Atenção: XP estourado (restam ${open.resto}). Aprovar mesmo assim?`, 'Aprovar assim mesmo'])) problem(`a pergunta do XP estourado: ${JSON.stringify(ask)}`);
  await ev(`${dialog}.querySelector('.ui-dlg-cancelar').click()`);
  // O diálogo sai da página no evento `close`, que o navegador entrega numa tarefa depois do clique (tarefa G010).
  // Com o processo da página dividido com outras abas, como no runner do CI, essa tarefa chegou a passar de 300 ms;
  // a prova esperava 300 ms fixos e acusava o diálogo ainda lá. Agora espera ele sair, no mesmo limite de 4 s da
  // abertura; ficar na página continua sendo falha.
  await page.waitFor("!document.querySelector('dialog.ui-dlg')", 4000).catch(() => problem('o diálogo cancelado ficou na página'));
  await sleep(300);
  if (posts().length) problem(`cancelar a aprovação gravou: ${JSON.stringify(posts())}`);

  // devolver: o recado num diálogo; o ✕ não grava
  await click(1);
  await page.waitFor(`${dialog} && ${dialog}.querySelector('textarea')`, 4000).catch(() => problem('devolver não pediu o recado'));
  const form = await ev(`((d) => [d.querySelector('.ui-dlg-tit').textContent, d.querySelector('.ui-dlg-msg').textContent, d.querySelector('.ui-dlg-rot').textContent, d.querySelector('textarea').placeholder, d.querySelector('.ui-dlg-ok').textContent, document.activeElement === d.querySelector('textarea')])(${dialog})`);
  if (JSON.stringify(form) !== JSON.stringify(['Devolver ficha', 'A ficha volta a rascunho e o jogador vê o recado no topo da página.', 'Recado para o jogador', 'O que precisa ser ajustado…', 'Devolver', true])) problem(`o diálogo do recado: ${JSON.stringify(form)}`);
  await ev(`${dialog}.querySelector('.ui-dlg-x').click()`);
  await sleep(300);
  if (posts().length) problem(`fechar o recado gravou: ${JSON.stringify(posts())}`);
  // e o OK manda o recado (sem os espaços das bordas) e recarrega
  await click(1);
  await page.waitFor(`${dialog} && ${dialog}.querySelector('textarea')`, 4000).catch(() => problem('devolver não pediu o recado de novo'));
  await ev(`((d) => { d.querySelector('textarea').value = '  Baixe a <Força> "já"\\n  '; d.querySelector('.ui-dlg-ok').click(); })(${dialog})`);
  await reloaded('devolver');
  const back = posts();
  if (back.length !== 1 || back[0].path !== '/rest/v1/rpc/devolver_ficha' || back[0].body !== JSON.stringify({ p_id: 'p2-pers-1-mestre-enviado', p_nota: 'Baixe a <Força> "já"' })) problem(`o pedido de devolver: ${JSON.stringify(back)}`);

  // Salvar XP: grava o que está na caixa, diz que salvou e recarrega
  // O "XP salvo (recarregando…)" fica 700 ms na tela, até a página recarregar. Com a aba lenta, a leitura de 25 em
  // 25 ms podia perder essa janela (tarefa G010): um observador anota o texto na sessão da aba, que sobrevive à
  // recarga, e a prova aceita a anotação ou o texto à vista. O texto continua tendo de aparecer em até 4 s.
  await ev(`(() => {
    sessionStorage.removeItem('p2-xp-salvo');
    const mark = () => { if (document.getElementById('xp-salvo')?.textContent === 'XP salvo (recarregando…)') sessionStorage.setItem('p2-xp-salvo', '1'); };
    new MutationObserver(mark).observe(document.body, { childList: true, characterData: true, subtree: true });
  })()`);
  await ev("((i) => { i.value = '25'; document.getElementById('xp-salvar').click(); })(document.getElementById('xp-input'))");
  await page.waitFor("sessionStorage.getItem('p2-xp-salvo') === '1' || document.getElementById('xp-salvo')?.textContent === 'XP salvo (recarregando…)'", 4000).catch(() => problem('o "XP salvo" não apareceu'));
  await reloaded('salvar o XP');
  const xp = posts().slice(1);
  let xpBody = null;
  try { xpBody = JSON.parse(xp[0]?.body ?? 'null'); } catch {}
  if (xp.length !== 1 || xp[0].path !== '/rest/v1/personagem_xp' || xp[0].query !== '?on_conflict=personagem_id' || xpBody?.personagem_id !== 'p2-pers-1-mestre-enviado' || xpBody?.xp !== 25 || xpBody?.definido_por !== user.id) problem(`o XP gravado: ${JSON.stringify(xp)}`);

  // aprovar estourado, confirmando: grava e recarrega
  await click(0);
  await page.waitFor(dialog, 4000).catch(() => problem('aprovar estourado não perguntou na segunda vez'));
  await ev(`${dialog}.querySelector('.ui-dlg-ok').click()`);
  await reloaded('aprovar');
  const ok = posts().slice(2);
  if (ok.length !== 1 || ok[0].path !== '/rest/v1/rpc/aprovar_ficha' || ok[0].body !== JSON.stringify({ p_id: 'p2-pers-1-mestre-enviado' })) problem(`o pedido de aprovar: ${JSON.stringify(ok)}`);

  if (natives.length) problem(`diálogos do navegador: ${natives.join(', ')}`);
  const strays = fakeAuth.unexpected.filter((u) => !u.includes('/auth/v1/'));
  if (strays.length) problem(`pedidos que o servidor falso não esperava: ${strays.join('; ')}`);
  return `ilhas em ${hydrateMs} ms`;
}
