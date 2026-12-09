// sheet-editor.mjs · as contas da ficha interativa na referência de paridade
// (src/lib/ficha-engine.ts).
//
// Usado por gen-references.mjs. O motor da ficha da fonte é uma função só,
// `montarFicha`, que monta a tela e guarda as contas dentro dela (nada é
// exportado). Para rodar as contas como estão, o gerador:
//
//   1. carrega o ficha-engine.ts pelo esbuild com dois remendos de texto, cada
//      um conferido (se o trecho não for achado, o gerador para):
//      - logo depois de `export function montarFicha(opts: FichaOpts) {`, um
//        gancho em `globalThis.__ficha` que expõe as funções internas
//        (fresh, recompute, normalize, capFor, pisoAttr, clampSpecs,
//        renderCaminhos, efeitosAoAlcance) e o estado `S`;
//      - antes de `const total = ...` do `recompute`, a cópia das parcelas do
//        XP em `globalThis.__xp`;
//   2. roda `montarFicha` num DOM falso (um Proxy que aceita tudo, guarda o
//      `innerHTML` de cada elemento e os ouvintes de evento);
//   3. chama as funções pelo gancho. A troca de raça é o ouvinte `change` do
//      `#raca-sel`, chamado como o navegador chamaria. O estado das Técnicas sai
//      do HTML que o `renderCaminhos` escreve em `#tecnicas`.
//
// Cada caso é { fn, args, out }. As fichas de entrada ficam à parte, em
// `inputs` (por id, com o `massaEscolhida` que o normalize deixou), e o caso
// cita o id. São as de tests/parity/sheets.json (a `ficha` de cada uma)
// passadas pelo `normalize` da fonte, só com os campos que as contas leem, mais
// a ficha nova em cada raça e quatro fichas com compras de propósito.

import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { pathToFileURL } from 'node:url';

// O gancho das Artes e dos Efeitos: as funções da fonte como estão (nenhum
// trecho copiado, então nada para guardar). Elas devolvem HTML; o gerador lê dele
// os dados que o Rust devolve em estrutura.
const HOOK_ARTES = String.raw`
  Object.assign(globalThis.__ficha, {
    idRef: (x) => idRef(x), nomeArte: (id) => nomeArte(id), artesDe: (e) => artesDe(e), rotPar: (n) => rotPar(n),
    parCurto: (e) => parCurto(e), gruposEfeito: () => gruposEfeito(), corpoEfeitos: () => corpoEfeitos(),
    arteFx: (a, l) => arteFx(a, l), artePrint: (a, l) => artePrint(a, l), conteudoArtePop: (a) => conteudoArtePop(a),
    conteudoEfeitoPop: (e) => conteudoEfeitoPop(e), cardEfeito: (e, arteId) => cardEfeito(e, arteId),
    setEF: (o) => Object.assign(EF, o), arteD: () => ARTE_D, efeitoD: () => EFEITO_D,
  });`;

// O gancho do painel de combate: as funções da fonte como estão, e três
// remendos que só ACRESCENTAM uma linha cada, para expor as partes do
// `renderCombate` e do `linhaPGR` antes de virarem texto (nenhum trecho da fonte
// é copiado; se o ponto de entrada mudar, o gerador para).
const HOOK_PAINEL = String.raw`
  Object.assign(globalThis.__ficha, {
    renderCombate: () => renderCombate(), statsConj: (c, trava) => statsConj(c, trava),
    statsBlocos: (w) => statsBlocos(w), statsBlocosEscudo: (s) => statsBlocosEscudo(s),
    statsBlocosArmadura: (a) => statsBlocosArmadura(a), optsItens: (sel, semVazio) => optsItens(sel, semVazio),
  });`;
const COMBATE_AT = "el('combate').innerHTML =";
const COMBATE = String.raw`globalThis.__combate = {
      nomeSet, nome: nomeMao(w), rola: act.dados > 0, atk, dano, ticks: w.ticks, semDano: !!w.semDano,
      modos: w.semDano ? null : modos.map((m) => ({ tipo: m.tipo ?? null, perf: m.perf ?? null, principal: !!m.principal })),
      modoStr: w.semDano ? null : modoStr, temSec, blk: act.dist ? null : blk,
      projetil: escudos.length ? (escudos.some((e) => e.vsProjetilRapido?.bloqueia) ? 'bloqueia' : 'pequeno') : 'nenhum',
      notas: w.notas ?? null, pecas: pecas.map((p) => p.nome) };
    el('combate').innerHTML =`;
const PGR_ZERA_AT = 'function linhaPGR(w: any) {';
const PGR_ZERA = String.raw`function linhaPGR(w: any) {
    globalThis.__pgr = null;`;
const PGR_AT = 'const extras = linhasComExtra(w, regras);';
const PGR = String.raw`const extras = linhasComExtra(w, regras);
    globalThis.__pgr = { preparo: a.preparo, golpes: a.golpes, recuperacao: a.recuperacao, ciclo: a.ciclo, teto,
      extras: extras.map((e: any) => ({ id: e.id, nome: e.nome, preparo: e.preparo, golpes: e.golpes, recuperacao: e.recuperacao, ciclo: e.ciclo })) };`;
const HOOK_AT = 'export function montarFicha(opts: FichaOpts) {';
const HOOK = `
  globalThis.__ficha = {
    fresh: () => fresh(), recompute: () => recompute(), normalize: () => normalize(),
    getS: () => S, setS: (v) => { S = v; }, massaEscolhida: () => massaEscolhida,
    capFor: (k, key) => capFor(k, key), pisoAttr: (k) => pisoAttr(k),
    clampSpecs: (a, s) => clampSpecs(a, s), renderCaminhos: () => renderCaminhos(),
    efeitosAoAlcance: () => efeitosAoAlcance(), renderDerived: () => renderDerived(),
    renderForca: () => renderForca(), cargaCalculada: () => cargaCalculada(), cargaAtual: () => cargaAtual(),
    numPeso: (x) => numPeso(x), r1n: (x) => r1n(x),
    marcarUso: (u, p) => marcarUso(u, p), ehDuasMaos: (p) => ehDuasMaos(p), pecaPara: (r) => pecaPara(r),
    calcConj: (c) => calcConj(c), conjAtivo: () => conjAtivo(), duplaConj: (c) => duplaConj(c),
    // o normalize de uma ficha crua: a ficha que sai, o que subiu pelo piso, a
    // massa e os uid sorteados, na ordem
    normalizar: (raw) => {
      S = structuredClone(raw); SUBIU_PELO_PISO.length = 0; globalThis.__uids = [];
      normalize();
      return { ficha: structuredClone(S), subiu: SUBIU_PELO_PISO.map((x) => ({ ...x })), massa: massaEscolhida, uids: [...globalThis.__uids] };
    },
  };`;
// O uid das peças e das instâncias, que a fonte sorteia, passa a ser anotado em
// ordem: o Rust o recebe pela lista e a referência diz quantos o normalize pediu.
const UID_AT = "const novoUid = () => 'p' + Math.random().toString(36).slice(2, 9) + Date.now().toString(36).slice(-3);";
const UID = `const novoUid = () => {
    const u = 'p' + Math.random().toString(36).slice(2, 9) + Date.now().toString(36).slice(-3);
    (globalThis.__uids ||= []).push(u);
    return u;
  };`;
const TOTAL_AT = 'const total = xa + xs + xsp + xv + xw + xap + xc + x2 + xt + xar + xef + xan + xr;';
const TOTAL = `${TOTAL_AT}\n    globalThis.__xp = { xa, xs, xsp, xv, xw, xap, xc, x2, xt, xar, xef, xan, xr, total };`;
// No renderDerived, depois das duas contas do deslocamento com a penalidade: a
// penalidade física, o deslocamento sem ela e cada medida que o card escreve,
// pelas próprias `mp` e `cmp` da fonte (as mesmas linhas da tabela).
const MOVE_AT = 'const cmp = (v: number) => Math.max(0, v - penMov * 10);';
const MOVE = `${MOVE_AT}
        globalThis.__mov = { penFisica, dz: { ...dz }, out: { batalha: mp(dz.normal), arranque: mp(dz.arranque),
          corrida: mp(dz.corrida), natacao: dz.natacao, saltoVertical: cmp(dz.saltoVertical),
          saltoHorizontalParado: mp(dz.saltoHorizontalParado), saltoHorizontalCorrendo: mp(dz.saltoHorizontalCorrendo) } };`;

// Mais gancho, para mexer nos traços: as funções da fonte como estão, e cópias
// conferidas do que os ouvintes fazem dentro de um modal que o DOM falso não
// monta (as especialidades, o diálogo da especialidade de defesa, a linha de
// identidade). Cada trecho copiado tem o original em GUARDAS: se ele mudar na
// fonte, o gerador para.
const HOOK2 = String.raw`
  Object.assign(globalThis.__ficha, {
    applyVal: (k, key, v) => applyVal(k, key, v), pisoDe: (k, key) => pisoDe(k, key), valOf: (k, key) => valOf(k, key),
    apEfetiva: (v) => apEfetiva(v), racApMod: () => racApMod(), tetoRacialAttr: (k) => tetoRacialAttr(k),
    pisoRacialAttr: (k) => pisoRacialAttr(k), anteInst: (k) => anteInst(k), ehSecLivre: (k) => ehSecLivre(k),
    nomeLivre: (k) => nomeLivre(k), specCount: (a) => specCount(a), specSkill: (sc, k) => specSkill(sc, k),
    setMassa: (v) => { massaEscolhida = v; },
    espAbrir: (scope, key) => { const cap = Math.floor(specSkill(scope, key) / 2); if (cap <= 0) return false; const arr = specArr(scope, key); if (!arr.length) arr.push({ s: '', v: 0 }); return true; },
    espQuad: (scope, key, i, d) => { const cap = Math.floor(specSkill(scope, key) / 2); if (d > cap) return; const arr = specArr(scope, key); arr[i].v = arr[i].v === d ? d - 1 : Math.min(cap, d); },
    espNome: (scope, key, i, v) => { const arr = specArr(scope, key); arr[i].s = v; },
    espTirar: (scope, key, i) => { const arr = specArr(scope, key); arr.splice(i, 1); if (!arr.length) arr.push({ s: '', v: 0 }); },
    espMais: (scope, key) => { const cap = Math.floor(specSkill(scope, key) / 2); const arr = specArr(scope, key); if (arr.length < cap) { arr.push({ s: '', v: 0 }); } },
    espFechar: (scope, key) => { const arr = scope === 'p' ? S.spec[key] : S.spec2[key]; if (Array.isArray(arr)) { const p = arr.filter((e) => e.v > 0); if (scope === 'p') S.spec[key] = p; else S.spec2[key] = p; } },
    idLinha: (id, value) => { S.id[id] = value; if (id === 'peso') { const massa = Number(value.replace(',', '.').match(/\d+(?:\.\d+)?/)?.[0]); if (massa > 0) { S.corpo ??= {}; S.corpo.massa = massa; massaEscolhida = true; } else if (!value.trim()) { if (S.corpo) delete S.corpo.massa; massaEscolhida = false; } } },
  });`;
const GUARDAS = [
  String.raw`const cap = Math.floor(specSkill(scope, key) / 2); if (cap <= 0) return;`,
  String.raw`if (!arr.length) arr.push({ s: '', v: 0 });`,
  String.raw`arr[i].v = arr[i].v === d ? d - 1 : Math.min(cap, d);`,
  String.raw`arr[+inp.dataset.spname!].s = inp.value; save();`,
  String.raw`arr.splice(+b.dataset.sprm!, 1); paint(arr.length - 1); recompute();`,
  String.raw`if (arr.length < cap) { arr.push({ s: '', v: 0 }); paint(arr.length - 1); }`,
  // o espFechar: a lista de que se parte e o teste de que é lista, antes do filtro
  String.raw`const arr = scope === 'p' ? S.spec[key] : S.spec2[key];`,
  String.raw`if (Array.isArray(arr)) { const p = arr.filter(`,
  String.raw`const p = arr.filter((e: any) => e.v > 0); if (scope === 'p') S.spec[key] = p; else S.spec2[key] = p;`,
  // a mesma regra do espQuad, vista de dois lados: o quadradinho acima do teto sai com a classe `dis`, e o
  // clique nele não faz nada
  "${d > cap ? ' dis' : ''}",
  String.raw`if (s.classList.contains('dis')) return;`,
  String.raw`S.id[inp.dataset.id!] = inp.value; if (inp.dataset.id === 'peso') { const massa = Number(inp.value.replace(',', '.').match(/\d+(?:\.\d+)?/)?.[0]); if (massa > 0) { S.corpo ??= {}; S.corpo.massa = massa; massaEscolhida = true; renderForca(); } else if (!inp.value.trim()) { if (S.corpo) delete S.corpo.massa; massaEscolhida = false; renderForca(); } }`,
];

// O gancho do arsenal: as funções da fonte como estão, e cópias conferidas dos
// trechos que vêm depois de um diálogo (a escolha do item e a confirmação do
// descarte), que o DOM falso não responde. O original de cada um está em
// GUARDAS3.
const HOOK3 = String.raw`
  Object.assign(globalThis.__ficha, {
    refLivre: (r) => refLivre(r), ehLivre: (p) => ehLivre(p), it2H: (it) => it2H(it), itemDe: (p) => itemDe(p),
    papelDaPeca: (uid) => papelDaPeca(uid), nomePeca: (p) => nomePeca(p), improvisado: (p, ro) => improvisado(p, ro),
    limparArsenal: () => limparArsenal(), reordenar: (l, u) => reordenar(l, u), difereDaOrigem: (p, c) => difereDaOrigem(p, c),
    igualCampo: (a, b) => igualCampo(a, b), mostraCampo: (c, v) => mostraCampo(c, v), camposItem: (it) => camposItem(it),
    alvoMod: (chave) => { const a = alvoMod(chave); return a ? { campos: a.campos.map((c) => c.k) } : null; },
    arsAdd: (escolha, uid) => { (S.arsenal ||= []).push(escolha === REF_ARMA_LIVRE
      ? { uid, ref: escolha, nome: '', dado: 1, danoBonus: 0, acerto: -2 }
      : escolha === REF_ESCUDO_LIVRE ? { uid, ref: escolha, nome: '' } : { uid, ref: escolha }); },
    arsRm: (uid) => { const p = pecaArsenal(uid); if (!p) return; marcarUso(uid, 'nada'); S.arsenal = S.arsenal.filter((x) => x.uid !== uid); sincronizarSlots(); },
  });`;
const GUARDAS3 = [
  String.raw`(S.arsenal ||= []).push(escolha === REF_ARMA_LIVRE`,
  String.raw`? { uid, ref: escolha, nome: '', dado: 1, danoBonus: 0, acerto: -2 }`,
  String.raw`: escolha === REF_ESCUDO_LIVRE ? { uid, ref: escolha, nome: '' } : { uid, ref: escolha });`,
  String.raw`const uid = rm.dataset.arsRm!, p = pecaArsenal(uid); if (!p) return;`,
  String.raw`marcarUso(uid, 'nada');`,
  String.raw`S.arsenal = S.arsenal.filter((x: any) => x.uid !== uid);`,
  // e a linha logo depois, que sozinha se repete em outros lugares da fonte
  String.raw`S.arsenal = S.arsenal.filter((x: any) => x.uid !== uid);
    sincronizarSlots(); redesenhaArmas();
`,
];

// O gancho das armaduras e das bolsas: as funções da fonte como estão, o HTML
// que ela escreve (de onde saem os números do card e da Absorção) e cópias
// conferidas dos trechos que vêm depois de um diálogo (a escolha do item e a
// confirmação do descarte). O original de cada um está em GUARDAS4.
// O gancho do enquadramento da foto (R31): as duas funções da fonte como estão.
const HOOK_FOTO = String.raw`
  Object.assign(globalThis.__ficha, { enqDe: (p) => enqDe(p), enquadraFoto: (img) => enquadraFoto(img) });`;
const HOOK4 = String.raw`
  Object.assign(globalThis.__ficha, {
    pecasArmadura: () => pecasArmadura(), pecaArm: (uid) => pecaArm(uid), pesoPeca: (p) => pesoPeca(p), pesoBolsa: (b) => pesoBolsa(b),
    pecaPorChave: (c) => pecaPorChave(c), renderArmaduras: () => renderArmaduras(), renderAbsorcao: () => renderAbsorcao(),
    armAdd: (escolha, uid) => { (S.equip.armaduras ||= []).push({ uid, base: escolha, vestida: true }); },
    armRm: (uid) => { const p = pecaArm(uid); if (!p) return; S.equip.armaduras = S.equip.armaduras.filter((x) => x.uid !== p.uid); },
  });`;
const GUARDAS4 = [
  String.raw`(S.equip.armaduras ||= []).push({ uid, base: escolha, vestida: true });`,
  String.raw`const p = pecaArm(rm.dataset.armRm!); if (!p) return;`,
  String.raw`S.equip.armaduras = S.equip.armaduras.filter((x: any) => x.uid !== p.uid);`,
];

function patch(text, at, by) {
  if (text.split(at).length !== 2) throw new Error(`ficha-engine.ts: o trecho do remendo não está lá uma vez só: ${at}`);
  return text.replace(at, by);
}

// O DOM falso. Todo acesso devolve um objeto que aceita tudo; o que se grava
// fica guardado. `getElementById` devolve o mesmo elemento para o mesmo id.
function fakeDom() {
  const elements = {};
  const listeners = [];
  const quiet = new Set(['firstChild', 'lastChild', 'firstElementChild', 'lastElementChild', 'nextSibling',
    'previousSibling', 'nextElementSibling', 'previousElementSibling', 'parentNode', 'parentElement', 'then']);
  function anything(name) {
    const store = {};
    const target = function fake() {};
    return new Proxy(target, {
      get(_, k) {
        if (k in store) return store[k];
        if (k === Symbol.toPrimitive) return () => '';
        if (k === Symbol.iterator) return function* empty() {};
        if (typeof k === 'symbol' || quiet.has(k)) return undefined;
        if (k === 'length') return 0;
        if (k === 'addEventListener') return (type, fn) => listeners.push({ name, type, fn });
        if (k === 'querySelectorAll' || k === 'getElementsByClassName' || k === 'getElementsByTagName') return () => [];
        if (k === 'getElementById') return (id) => (elements[id] ??= anything('#' + id));
        if (k === 'classList') return { add() {}, remove() {}, toggle() {}, contains: () => false };
        if (k === 'dataset' || k === 'style') return (store[k] = {});
        return anything(`${name}.${k}`);
      },
      set(_, k, v) { store[k] = v; return true; },
      apply() { return anything(`${name}()`); },
      construct() { return anything(`new ${name}`); },
    });
  }
  return { anything, elements, listeners };
}

// A semente do sorteio e o relógio parado da ficha (ver `loadSheetEditor`).
const UID_SEED = 20261126;
const FIXED_NOW = Date.UTC(2026, 10, 26);

export async function loadSheetEditor({ build, SRC }) {
  const file = path.join(SRC, 'src', 'lib', 'ficha-engine.ts');
  // No renderForca, antes da tabela de arremesso: as contas da seção de força,
  // pelas próprias funções locais da fonte (`dist`, `vel`, `velNatacao`, `velFrac`,
  // a escada `tw`). A segunda linha do deslocamento (a Vel. de Corrida com a
  // penalidade de armadura e das mãos) sai com a penalidade inteira e a corrida
  // sem ela, pelas mesmas chamadas da fonte.
  const FORCE_AT = 'const rows = tw.map((w) => {';
  const FORCE = `globalThis.__forca = (() => {
      const pen = (empilharArmaduras(pecasArmadura()).penalidade || 0) + (calcConj(conjAtivo()).penSum || 0);
      const dzC = deslocamento({ forca, destreza: A('destreza'), atletismo: atl, centelha: S.centelha }, dzFrac);
      const dzN = deslocamento({ vigor: A('vigor'), atletismo: atl, natacao: S.skills2['natacao'] || 0 }, dzFrac);
      const limites = [cMin, cLeve, cMedia, cPesada, maxKg];
      const amostra = [...limites.flatMap((w) => [w * (1 - 1e-9), w, w * (1 + 1e-9)]),
        ...Array.from({ length: 15 }, (_, i) => maxKg * (i + 1) / 20), maxKg * 0.3333, maxKg * 0.7, maxKg * 0.749];
      return { forca, atl, arr, faa, maxKg, acimaKg, tetoKg, pen, penMov, corridaBruta: dzC.corrida, vBase,
        natacaoBruta: dzN.natacao, vBaseNatacao, bandas: bandas.map((b) => ({ de: b.de, ate: b.ate, nome: b.nome })),
        tw, dist: tw.map(dist), amostra, velFrac: amostra.map(velFrac), velFracAgua: amostra.map(velFracAgua),
        vel: amostra.map(vel), velNatacao: amostra.map(velNatacao) };
    })();
    ${FORCE_AT}`;
  let text = patch(patch(patch(patch(patch(fs.readFileSync(file, 'utf8'), HOOK_AT, HOOK_AT + HOOK + HOOK2 + HOOK3 + HOOK4 + HOOK_FOTO + HOOK_ARTES + HOOK_PAINEL), TOTAL_AT, TOTAL),
    MOVE_AT, MOVE), FORCE_AT, FORCE), UID_AT, UID);
  text = patch(patch(patch(text, COMBATE_AT, COMBATE), PGR_ZERA_AT, PGR_ZERA), PGR_AT, PGR);
  // o original de cada trecho copiado no gancho tem de estar na fonte, uma vez só
  const fonte = fs.readFileSync(file, 'utf8');
  for (const g of [...GUARDAS, ...GUARDAS3, ...GUARDAS4]) patch(fonte, g, g);
  const outfile = path.join(os.tmpdir(), `parity-ficha-engine-${process.pid}.mjs`);
  await build({
    entryPoints: [file], outfile, bundle: true, format: 'esm', platform: 'node', logLevel: 'error',
    loader: { '.json': 'json' }, define: { 'import.meta.env': 'globalThis.__ENV__' },
    plugins: [{
      name: 'ficha-remendada',
      setup(b) {
        b.onLoad({ filter: /ficha-engine\.ts$/ }, () => ({ contents: text, loader: 'ts' }));
      },
    }],
  });
  globalThis.__ENV__ = globalThis.__ENV__ || { BASE_URL: '/', MODE: 'test' };
  const dom = fakeDom();
  const saved = {};
  for (const k of ['document', 'window', 'navigator', 'location', 'localStorage', 'requestAnimationFrame',
    'MutationObserver', 'HTMLElement', 'getComputedStyle', 'matchMedia', 'FileReader']) {
    saved[k] = Object.getOwnPropertyDescriptor(globalThis, k);
    Object.defineProperty(globalThis, k, { value: dom.anything(k), configurable: true, writable: true });
  }
  // O `novoUid` da fonte sorteia com `Math.random` e o relógio: com os dois
  // fixos (o Mulberry32 de semente fixa e um `Date.now` parado), os `uid` das
  // peças saem iguais a cada regeneração e a referência se repete byte a byte.
  const random = Math.random, now = Date.now;
  let seed = UID_SEED;
  Math.random = () => {
    seed = (seed + 0x6d2b79f5) | 0;
    let t = Math.imul(seed ^ (seed >>> 15), 1 | seed);
    t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t;
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
  Date.now = () => FIXED_NOW;
  let mod;
  try {
    mod = await import(pathToFileURL(outfile).href);
  } finally {
    try { fs.unlinkSync(outfile); } catch { /* o sistema limpa */ }
  }
  mod.montarFicha({ carregar: () => null, salvar: () => {} });
  await new Promise((r) => setTimeout(r, 0));
  if (!globalThis.__ficha) throw new Error('o gancho da ficha não rodou');
  return { hook: globalThis.__ficha, dom, restore: async () => {
    // as micro-tarefas que a fonte agenda (o enquadramento das fotos) rodam antes de tirar o DOM falso
    await new Promise((r) => setTimeout(r, 0));
    Math.random = random;
    Date.now = now;
    for (const [k, d] of Object.entries(saved)) {
      if (d) Object.defineProperty(globalThis, k, d); else delete globalThis[k];
    }
  } };
}

// Os campos que as contas daqui leem da ficha.
const READS = ['raca', 'attrs', 'skills', 'spec', 'virtues', 'willpower', 'aparencia', 'centelha',
  'skills2', 'spec2', 'tech', 'arte', 'efeito', 'ante', 'anteNom', 'budget', 'corpo', 'id'];
const pick = (s) => Object.fromEntries(READS.filter((k) => s[k] !== undefined).map((k) => [k, structuredClone(s[k])]));

// O estado das Técnicas no HTML do `renderCaminhos`: as classes de cada pílula e
// o motivo do bloqueio.
function techniquesFromHtml(html) {
  const out = {};
  const re = /<span class="(tpill[^"]*)" data-tech="([^"]+)"(?: title="Requer ([^"]*)")?>/g;
  let m;
  while ((m = re.exec(html))) {
    const cls = m[1].split(' ').slice(1);
    if (!cls.length) continue; // a pílula comum, nem comprada nem bloqueada
    out[m[2]] = { classes: cls, ...(m[3] ? { requer: m[3] } : {}) };
  }
  return out;
}

export function buildSheetEditorCases({ editor, sheets, races, attributes, techniques, arts, effects, pgr, tempo, forca, weapons, regras, equip, motor }) {
  const { hook, dom } = editor;
  const cases = [];
  const add = (fn, args, out) => cases.push({ fn, args, out: out === undefined ? null : out });
  const load = (ficha) => { hook.setS(structuredClone(ficha)); hook.normalize(); return hook.getS(); };

  // a ficha nova
  hook.fresh();
  const fresh = structuredClone(hook.getS());
  add('fresh', [], fresh);

  // as fichas lidas: a de cada referência, mais a nova em cada raça. `prepare`
  // deixa o estado da ficha (e o `massaEscolhida` do normalize) como ao abrir.
  const inputs = sheets.map((sh) => {
    const prepare = () => load(sh.ficha);
    prepare();
    return { id: sh.id, s: pick(hook.getS()), chosen: hook.massaEscolhida(), prepare };
  });
  for (const r of races) {
    const prepare = () => { hook.fresh(); hook.getS().raca = r.id; };
    prepare();
    inputs.push({ id: `nova-${r.id}`, s: pick(hook.getS()), chosen: hook.massaEscolhida(), prepare });
  }
  // Técnicas compradas de propósito (uma em cada cinco), com Centelha de 0 a 6, e
  // Artes em níveis variados: o bloqueio por Centelha, o pré-requisito que falta
  // e os Efeitos ao alcance
  for (const c of [0, 1, 3, 6]) {
    const prepare = () => {
      hook.fresh();
      const st = hook.getS();
      st.centelha = c;
      techniques.forEach((t, i) => { if (i % 5 === c % 5) st.tech[t.id] = true; });
      arts.forEach((a, i) => { st.arte[a.id] = (i + c) % 7; });
      effects.forEach((e, i) => { if (i % 9 === 0) st.efeito[e.id] = true; });
    };
    prepare();
    inputs.push({ id: `compras-${c}`, s: pick(hook.getS()), chosen: hook.massaEscolhida(), prepare });
  }
  // Uma ficha por Proeza, com Centelha 3 e as Técnicas dela compradas uma sim,
  // uma não (pela ordem de nível): o bloqueio pela Centelha, pelo
  // pré-requisito, pelos dois, e a comprada sem o pré-requisito
  const paths = [...new Set(techniques.map((t) => t.caminho))];
  for (const p of paths) {
    const prepare = () => {
      hook.fresh();
      const st = hook.getS();
      st.centelha = 3;
      techniques.filter((t) => t.caminho === p).sort((a, b) => a.nivel - b.nivel)
        .forEach((t, i) => { if (i % 2 === 0) st.tech[t.id] = true; });
    };
    prepare();
    inputs.push({ id: `proeza-${p}`, s: pick(hook.getS()), chosen: hook.massaEscolhida(), prepare });
  }

  // a massa escrita pelo jogador, como o normalize a lê ao abrir
  for (const x of inputs) add('massaEscolhida', [x.id], x.chosen);

  // o XP gasto
  for (const x of inputs) {
    hook.setS(structuredClone(x.s));
    globalThis.__xp = null;
    hook.recompute();
    add('xpGasto', [x.id], globalThis.__xp);
  }

  // os tetos e o piso, por raça
  const kinds = ['attr', 'skill', 'skill2', 'virtue', 'centelha', 'willpower', 'aparencia', 'ante', 'anten', 'outro'];
  for (const r of races) {
    hook.fresh();
    hook.getS().raca = r.id;
    for (const k of kinds) {
      if (k === 'attr') for (const a of attributes) add('capFor', [r.id, 0, k, a.id], hook.capFor(k, a.id));
      else add('capFor', [r.id, 0, k, null], hook.capFor(k, undefined));
    }
    for (const a of attributes) add('pisoAttr', [r.id, a.id], hook.pisoAttr(a.id));
  }
  for (const c of [-1, 0, 1, 2, 3, 4, 5, 6, 7, 9, 2.5]) {
    hook.fresh();
    hook.getS().centelha = c;
    add('capFor', ['humano', c, 'arte2', null], hook.capFor('arte2', undefined));
  }

  // a troca de raça: o ouvinte do `#raca-sel`
  const change = dom.listeners.find((l) => l.name === '#raca-sel' && l.type === 'change');
  if (!change) throw new Error('não achei o ouvinte de troca de raça');
  const someSheets = inputs.filter((x, i) => i % 7 === 0 || x.id.startsWith('nova-'));
  for (const x of someSheets) {
    for (const r of races) {
      x.prepare();
      change.fn({ target: { value: r.id } });
      const after = hook.getS();
      add('trocaDeRaca', [x.id, r.id], { attrs: after.attrs, corpo: after.corpo ?? null });
    }
  }

  // as especialidades: o recorte do `clampSpecs`
  const specs = [[], 3, 0, ['a', 'a', 'b'], [{ s: 'x', v: 5 }, { s: 'y', v: 1 }, { s: 'z', v: 0 }], [null, 'q', { v: 2 }]];
  for (const s of sheets) for (const v of Object.values(s.ficha.spec || {})) if (Array.isArray(v) && v.length) specs.push(v);
  for (const a of specs.slice(0, 80)) for (const lvl of [0, 1, 2, 3, 4, 5, 6, 7]) add('clampSpecs', [a, lvl], hook.clampSpecs(structuredClone(a), lvl));

  // o estado das Técnicas e os Efeitos ao alcance
  for (const x of inputs) {
    hook.setS(structuredClone(x.s));
    if (Object.values(x.s.tech || {}).some(Boolean) || x.id === 'nova-humano') {
      hook.renderCaminhos();
      const pills = techniquesFromHtml(String(dom.elements.tecnicas?.innerHTML ?? ''));
      // a ficha de uma Proeza grava só as pílulas daquela Proeza (o resto é
      // a ficha nova com Centelha 3, que as outras fichas já cobrem)
      const only = x.id.startsWith('proeza-') ? new Set(techniques.filter((t) => `proeza-${t.caminho}` === x.id).map((t) => t.id)) : null;
      add('tecnicas', [x.id], only ? Object.fromEntries(Object.entries(pills).filter(([k]) => only.has(k))) : pills);
    }
    add('efeitosAoAlcance', [x.id], hook.efeitosAoAlcance().map((e) => e.id));
  }
  // o deslocamento com a penalidade (o renderDerived de cada ficha, inteira:
  // a penalidade vem da armadura e do escudo, que a entrada recortada não leva)
  for (const x of inputs) {
    x.prepare();
    globalThis.__mov = null;
    hook.renderDerived();
    const m = globalThis.__mov;
    if (m) add('deslocamento', [m.penFisica, m.dz], m.out);
  }
  // a seção de força e a carga (o renderForca de cada ficha inteira)
  // (a força em uma ficha a cada duas; a carga nas que levam peso, até 60, e em
  // cinco sem peso, com as partes da ficha que ela lê no próprio caso)
  let comPeso = 0, semPeso = 0;
  inputs.forEach((x, i) => {
    x.prepare();
    globalThis.__forca = null;
    hook.renderForca();
    const fz = globalThis.__forca;
    if (fz && i % 2 === 0) {
      // a entrada da conta (o que a ficha leu) vai nos argumentos
      const entrada = Object.fromEntries(['forca', 'atl', 'arr', 'maxKg', 'pen', 'corridaBruta', 'natacaoBruta', 'amostra']
        .map((k) => [k, fz[k]]));
      add('forca', [x.id, entrada], fz);
    }
    const calculada = hook.cargaCalculada();
    if ((calculada > 0 && comPeso < 60) || (calculada === 0 && semPeso < 5)) {
      if (calculada > 0) comPeso++; else semPeso++;
      const st = hook.getS();
      const partes = Object.fromEntries(['bolsas', 'arsenal', 'equip', 'cargaAtual']
        .filter((k) => st[k] !== undefined).map((k) => [k, structuredClone(st[k])]));
      add('carga', [x.id, partes], { calculada, atual: hook.cargaAtual() });
    }
  });
  // a carga escrita à mão por cima da calculada
  for (const w of ['', '  ', '12', '1,5 kg', '≈3', '3.2', 'x', '7,25,1']) {
    hook.fresh();
    hook.getS().cargaAtual = w;
    add('cargaEscrita', [w], hook.cargaAtual());
  }
  for (const s of [null, '', '1,5', '2 kg', '≈3', '3.2', '1,2,3', '.5', '5.', 'abc', '12,5 e 3', 7, 0.25, true])
    add('numPeso', [s], hook.numPeso(s));
  for (const n of [0, 0.04, 0.05, 0.15, 1.25, 1.45, 9.95, 99.94, 99.95, 100, 100.5, 122.4, 1234.5, -1.25])
    add('r1n', [n], hook.r1n(n));

  // ----- as armas e as peças (fatia 4) -----
  // a peça nova do arsenal: o uid é sorteado pela fonte, e o Rust recebe o mesmo
  for (const x of [{ prepare: () => hook.fresh() }, ...inputs.slice(0, 6)]) {
    for (const ref of ['c', 'ce', 'a:montante', 'a:adaga', 'a:espada-longa', 'e:broquel']) {
      x.prepare();
      const antes = structuredClone(hook.getS().arsenal ?? null);
      const peca = structuredClone(hook.pecaPara(ref));
      add('pecaNova', [antes, ref], { arsenal: hook.getS().arsenal, peca });
    }
  }
  // a edição de peça: o valor de cada campo no item achatado do catálogo
  const lists = [['arma', equip.ARMAS, [...equip.CAMPOS_ARMA, ...equip.CAMPOS_ARMA_MAIS]],
    ['escudo', equip.ESCUDOS, equip.CAMPOS_ESCUDO], ['armadura', equip.ARMADURAS, equip.CAMPOS_ARMADURA]];
  for (const [tipo, itens, campos] of lists) {
    for (const it of itens) for (const c of campos) add('baseCampo', [tipo, it.id, c.k], equip.baseCampo(it, c));
  }
  // escrever um campo no envelope copiado do catálogo
  const amostra = { arma: ['espada-longa', 'montante', 'arco-curto', 'adaga'], escudo: ['broquel', 'escudo-medio'],
    armadura: ['couro', 'cota-de-malha', 'placas'] };
  const valores = (c) => (c.tipo === 'lista' ? [['a', 'b'], 'x', null]
    : c.tipo === 'opcao' ? [null, ...c.opcoes.map((o) => o.v)] : [null, 0, 3, -2]);
  for (const [tipo, itens, campos] of lists) {
    for (const origem of amostra[tipo]) {
      if (!equip.copiaDoCatalogo(tipo, origem)) continue;
      for (const c of campos) {
        for (const v of valores(c)) {
          const item = equip.copiaDoCatalogo(tipo, origem);
          equip.escreveCampo(item, c, structuredClone(v));
          add('escreveCampo', [tipo, origem, c.k, v], item);
        }
      }
    }
  }
  // restaurar o item de peças das fichas (o item delas e um trocado à mão)
  let restauradas = 0;
  for (const x of inputs) {
    if (restauradas >= 40) break;
    x.prepare();
    const st = hook.getS();
    for (const p of [...(st.arsenal || []), ...(st.equip?.armaduras || []).filter((a) => typeof a === 'object')]) {
      if (restauradas >= 40) break;
      const mexida = structuredClone(p);
      if (mexida.item?.arma) mexida.item.arma.dado = 9;
      if (mexida.item?.armadura?.soak) mexida.item.armadura.soak.corte = 9;
      for (const q of [p, mexida]) {
        const r = structuredClone(q);
        equip.restaurarItem(r);
        add('restaurarItem', [q], r);
      }
      restauradas++;
    }
  }
  // as duas mãos: ehDuasMaos de cada peça, e o marcarUso de cada peça em cada papel
  const comArsenal = inputs.filter((x) => { x.prepare(); return (hook.getS().arsenal || []).length; });
  let marcados = 0;
  for (const x of comArsenal) {
    x.prepare();
    for (const p of hook.getS().arsenal) add('ehDuasMaos', [p], hook.ehDuasMaos(p));
    for (const p of structuredClone(hook.getS().arsenal)) {
      for (const papel of ['nada', 'habil', 'inabil']) {
        if (marcados >= 60) break;
        x.prepare();
        const antes = { arsenal: structuredClone(hook.getS().arsenal), conjuntos: structuredClone(hook.getS().conjuntos) };
        hook.marcarUso(p.uid, papel);
        add('marcarUso', [antes, p.uid, papel], hook.getS().conjuntos);
        marcados++;
      }
    }
  }
  // a arma de duas mãos e a dupla, de propósito: montante, adaga e espada curta
  const pares = [['a:adaga', 'a:espada-curta'], ['a:montante', 'a:adaga'], ['a:espada-curta', 'a:montante'],
    ['a:machadinha', 'a:adaga'], ['c', 'a:adaga']];
  for (const [r1, r2] of pares) {
    for (const ordem of [['habil', 'inabil'], ['inabil', 'habil']]) {
      hook.fresh();
      const p1 = hook.pecaPara(r1), p2 = hook.pecaPara(r2);
      const antes = { arsenal: structuredClone(hook.getS().arsenal), conjuntos: structuredClone(hook.getS().conjuntos) };
      hook.marcarUso(p1.uid, ordem[0]);
      add('marcarUso', [antes, p1.uid, ordem[0]], structuredClone(hook.getS().conjuntos));
      const meio = { arsenal: structuredClone(hook.getS().arsenal), conjuntos: structuredClone(hook.getS().conjuntos) };
      hook.marcarUso(p2.uid, ordem[1]);
      add('marcarUso', [meio, p2.uid, ordem[1]], structuredClone(hook.getS().conjuntos));
      // o ataque duplo do conjunto em uso
      for (const forca of [1, 3, 5]) {
        hook.getS().attrs.forca = forca;
        const c = hook.calcConj(hook.conjAtivo());
        if (c.dupla) {
          add('ataqueDuplo', [{ dados: c.dados, bonus: c.bonus, flat: c.flat, dado: c.atk.dado ?? null, dupla: c.dupla }],
            hook.duplaConj(c));
        }
      }
    }
  }

  // a linha Preparo, Golpe e Recuperação de cada arma (o item como a ficha o
  // guarda: o do catálogo achatado, e variantes)
  const items = [];
  for (const w of weapons) {
    items.push(w);
    items.push({ ...w, ticks: (w.ticks ?? 5) + 1 });
    const { classe, ...semClasse } = w; void classe;
    items.push(semClasse);
    const { id, ...semId } = w;
    items.push({ ...semId, origem: id });
  }
  for (const t of [null, 3, 4, 5, 6, 7, 8, 9]) items.push(t === null ? { nome: 'Garras' } : { nome: 'Garras', ticks: t });
  items.push({}, { id: 'azagaia' }, { id: 'azagaia', ticks: 8 }, { nome: 'Azagaia', ticks: 6 });
  for (const w of items) {
    add('anatomiaDaFicha', [w], pgr.anatomiaDaFicha(structuredClone(w), regras));
    add('linhasComExtra', [w], pgr.linhasComExtra(structuredClone(w), regras));
    const cls = tempo.classeDeTempo(w?.id || w?.nome, w?.ticks, w?.classe);
    add('tetoDaRajada', [w], tempo.tetoDaRajada(cls));
  }

  // o alcance do arremesso
  for (const faa of [0, 1, 2, 5, 10, 20, 40]) {
    for (const max of [0, 20, 60, 150, 400]) {
      for (const kg of [-1, 0, 0.05, 0.1, 0.2, 0.5, 1, 2, 5, 10, 14, 15, 20, 30, 50, 80, 100]) {
        add('alcanceArremesso', [faa, kg, max], forca.alcanceArremesso(faa, kg, max, regras.forca));
      }
    }
  }


  // ----- abrir a ficha: o resto do `normalize` -----
  // Cada caso é a ficha crua (o formato velho, o gravado, o de hoje) e o que o
  // `normalize` da fonte deixa: a ficha, a lista do que subiu pelo piso, se a
  // massa foi escolhida e os `uid` que ele sorteou, na ordem (o Rust os recebe
  // por esta lista).
  const w1 = equip.ARMAS[0].id, w2 = equip.ARMAS[7].id, w3 = equip.ARMAS[12].id;
  const sh1 = equip.ESCUDOS.find((x) => x.id !== 'nenhum').id;
  const ar1 = equip.ARMADURAS[0].id, ar2 = equip.ARMADURAS[1].id;
  const base = () => { hook.fresh(); return structuredClone(hook.getS()); };
  const crua = [];
  const mk = (id, f) => { const s = base(); f(s); crua.push({ id, ficha: s }); };
  const so = (id, ficha) => crua.push({ id, ficha });
  so('vazia', {});
  so('so-raca', { raca: 'humano' });
  so('so-raca-elfo', { raca: 'elfo' });
  so('nulos', { attrs: null, skills: null, spec: null, skills2: null, spec2: null, virtues: null, willpower: null, aparencia: null, centelha: null, raca: null, budget: null });
  mk('raca-invalida', (s) => { s.raca = 'xyz'; });
  mk('raca-ausente', (s) => { delete s.raca; });
  mk('raca-vazia', (s) => { s.raca = ''; });
  mk('virtudes-valor', (s) => { s.virtues = { valor: 3 }; });
  mk('virtudes-valor-e-bravura', (s) => { s.virtues = { valor: 3, bravura: 2 }; });
  mk('escudos', (s) => { s.skills.escudos = 3; s.spec.escudos = [{ s: 'x', v: 1 }]; delete s.skills.bloqueio; delete s.spec.bloqueio; s.blkPericia = 'x'; });
  mk('escudos-e-bloqueio', (s) => { s.skills.escudos = 3; s.skills.bloqueio = 1; s.spec.escudos = [{ s: 'x', v: 1 }]; s.spec.bloqueio = []; });
  mk('armas-uma-mao', (s) => { s.skills['armas-uma-mao'] = 2; s.spec['armas-uma-mao'] = [{ s: 'espadas', v: 1 }]; });
  mk('armas-fundidas', (s) => {
    s.skills.armas = 1; s.skills['armas-uma-mao'] = 2; s.skills['armas-duas-maos'] = 4;
    s.spec.armas = [{ s: 'lanças', v: 1 }]; s.spec['armas-uma-mao'] = [{ s: 'espadas', v: 1 }]; s.spec['armas-duas-maos'] = [{ s: 'machados', v: 2 }];
  });
  mk('armas-duas-maos-so', (s) => { s.skills['armas-duas-maos'] = 5; s.skills.armas = '3'; });
  for (const [prim, sec] of [['lideranca', 'lideranca'], ['medicina', 'cura'], ['energia-espiritual', 'energia-espiritual']]) {
    mk(`primaria-${prim}`, (s) => { s.skills[prim] = 3; s.spec[prim] = [{ s: 'a', v: 1 }]; delete s.skills2[sec]; });
    mk(`primaria-${prim}-com-secundaria`, (s) => { s.skills[prim] = 3; s.spec[prim] = [{ s: 'a', v: 1 }]; s.skills2[sec] = 2; s.spec2[sec] = [{ s: 'b', v: 1 }]; });
  }
  for (const [velho, novo] of [['culinaria', 'gastronomia'], ['veterinario', 'veterinaria'], ['ferraria', 'ferreiro'], ['escrivania', 'escrivao'],
    ['comercio', 'comerciante'], ['abrir-fechaduras', 'abrir-mecanismos'], ['ladinagem', 'abrir-mecanismos'], ['marcenaria', 'carpintaria'],
    ['contrabando', 'ocultacao'], ['falsificacao', 'ocultacao']]) {
    mk(`renome-${velho}`, (s) => { s.skills2[velho] = 4; s.spec2[velho] = [{ s: 'x', v: 2 }]; delete s.skills2[novo]; });
    mk(`renome-${velho}-fusao`, (s) => { s.skills2[velho] = 2; s.spec2[velho] = [{ s: 'x', v: 1 }]; s.skills2[novo] = 3; s.spec2[novo] = [{ s: 'y', v: 1 }]; });
  }
  // as migrações juntas, em ficha sem nenhuma chave de destino: a ordem em que cada
  // uma roda é a ordem em que as chaves novas entram no objeto
  mk('migracoes-juntas', (s) => {
    delete s.skills.bloqueio; delete s.skills.armas; delete s.skills2.lideranca; delete s.skills2.cura; delete s.skills2.gastronomia;
    s.skills.escudos = 3; s.skills['armas-uma-mao'] = 2; s.skills.lideranca = 2; s.skills.medicina = 1;
    s.skills2.culinaria = 3; s.spec2.culinaria = [{ s: 'x', v: 1 }];
  });
  mk('renome-fusao-especialidades', (s) => {
    s.skills2['abrir-fechaduras'] = 2; s.skills2.ladinagem = 3; delete s.skills2['abrir-mecanismos']; s.spec2['abrir-mecanismos'] = [];
    s.spec2['abrir-fechaduras'] = [{ s: 'fechaduras', v: 1 }]; s.spec2.ladinagem = [{ s: 'ladrao', v: 1 }];
  });
  mk('renome-duplo-fusao', (s) => { s.skills2['abrir-fechaduras'] = 3; s.skills2.ladinagem = 2; s.skills2['abrir-mecanismos'] = 1; s.spec2.ladinagem = [{ s: 'l', v: 1 }]; });
  mk('renome-contrabando-falsificacao', (s) => { s.skills2.contrabando = 2; s.skills2.falsificacao = 5; s.spec2.falsificacao = [{ s: 'f', v: 2 }]; delete s.skills2.ocultacao; });
  for (const r of races) {
    mk(`piso-${r.id}`, (s) => { s.raca = r.id; for (const k of Object.keys(s.attrs)) s.attrs[k] = 0; });
    mk(`piso-${r.id}-faltando`, (s) => { s.raca = r.id; const ks = Object.keys(s.attrs); delete s.attrs[ks[0]]; delete s.attrs[ks[2]]; s.attrs[ks[1]] = '1'; s.attrs[ks[3]] = null; });
  }
  mk('sem-padroes', (s) => { delete s.willpower; delete s.aparencia; delete s.centelha; delete s.budget; delete s.derivCol; s.modo = 'criacao'; });
  mk('piso-nao-numerico', (s) => { s.raca = 'elfo'; for (const k of Object.keys(s.attrs)) s.attrs[k] = 'x'; });
  mk('reliquia', (s) => { s.ante.reliquia = 3; s.anteNom.reliquia = [{ n: 'Anel', v: 2 }]; });
  mk('reliquia-e-artefato', (s) => { s.ante.reliquia = 3; s.ante.artefato = 1; s.anteNom.reliquia = [{ n: 'Anel', v: 2 }]; s.anteNom.artefato = [{ u: 'u1', n: 'Cajado', v: 1 }]; });
  mk('nomeados-sem-u', (s) => { s.anteNom = { aliado: [{ n: 'Ana', v: 2 }, { u: 'fixo', n: 7, v: '3' }, { n: null, v: 'x' }, { u: '', n: 'b', v: -0 }], inimigo: 'texto', contato: [{ n: 'C', v: 1 }] }; });
  mk('nomeados-ausentes', (s) => { delete s.ante; delete s.anteNom; });
  // D-522: o `defSpec` que vem de ficha antiga sai, sem erro e sem XP
  mk('defspec-antigo', (s) => { s.defSpec = { esquiva: [{ s: 'a', v: 2 }, { s: 'b', v: 1 }], bloqueio: [], social: [{ s: 'c', v: 3 }], mental: [{ s: 'd', v: 1 }] }; });
  mk('defspec-parcial', (s) => { s.defSpec = { esquiva: [{ s: 'a', v: 1 }] }; });
  mk('defspec-nulo', (s) => { s.defSpec = null; });
  mk('defspec-texto', (s) => { s.defSpec = 'x'; });
  mk('defspec-ausente', (s) => { delete s.defSpec; });
  // o `uid` que vem de fora vira chave de elemento no HTML: só `[A-Za-z0-9_-]{1,40}` fica (uidSeguro)
  const uidsRuins = ['a"b', '<img>', 'com espaço', 'x'.repeat(41), 'a'.repeat(40), 'ok_-9', '', 7, null, true, { u: 1 }, 'ação', "a'b", 'a&b', `a${String.fromCharCode(10)}b`, 'a b'];
  // `aliados` e `contatos` são Antecedentes Nomeados de verdade (`aliado` e `inimigo` não são: a lista deles nem é lida)
  mk('uid-nomeados', (s) => { s.anteNom = { aliados: uidsRuins.map((u, i) => ({ u, n: `N${i}`, v: 1 })), contatos: [{ n: 'sem u', v: 1 }, { u: null, n: 'nulo', v: 1 }], inimigo: [{ n: 'sem u', v: 1 }] }; });
  mk('uid-armaduras', (s) => { s.equip = { armaduras: uidsRuins.map((uid, i) => ({ uid, base: i % 2 ? ar1 : ar2 })) }; });
  mk('uid-arsenal', (s) => { s.arsenal = uidsRuins.map((uid, i) => ({ uid, ref: `a:${i % 2 ? w1 : w2}` })); s.conjuntos = [{ habil: { ref: `a:${w1}` }, inabil: { ref: 'nada' }, ativo: true }]; });
  mk('uid-conjuntos', (s) => {
    s.arsenal = [{ uid: 'p1', ref: `a:${w1}` }, { uid: 'p2', ref: `e:${sh1}` }];
    s.conjuntos = uidsRuins.slice(0, 8).map((u, i) => ({ habil: { ref: `a:${w1}`, uid: u }, inabil: { ref: `e:${sh1}`, uid: uidsRuins[i + 3] }, ativo: i === 0 }));
  });
  // a mão sem peça (nada ou desarmado) não passa pelo arsenal: o `uid` dela só se confere pelo `uidSeguro`, e o nulo fica
  mk('uid-conjuntos-vazias', (s) => {
    s.conjuntos = [
      { habil: { ref: 'a:desarmado', uid: 'a b' }, inabil: { ref: 'nada', uid: '<img>' }, ativo: true },
      { habil: { ref: 'a:desarmado', uid: null }, inabil: { ref: 'nada', uid: null }, ativo: false },
      { habil: { ref: 'a:desarmado', uid: 'ok_-9' }, inabil: { ref: 'nada', uid: 7 }, ativo: false },
      { habil: { ref: 'a:desarmado', uid: 'x'.repeat(41) }, inabil: { ref: 'nada' }, ativo: false },
    ];
  });
  mk('equip-legado', (s) => { delete s.conjuntos; delete s.arsenal; s.equip = { arma: w1, escudo: sh1, armadura: ar1 }; });
  mk('equip-legado-vazio', (s) => { delete s.conjuntos; s.equip = { arma: 'desarmado', escudo: 'nenhum', armadura: 'nenhuma' }; });
  mk('equip-legado-armas-renomeadas', (s) => { delete s.conjuntos; s.equip = { arma: 'dardos' }; s.arsenal = [{ uid: 'p1', ref: 'a:glaive-serrilhada' }]; });
  mk('equip-sem-equip', (s) => { delete s.equip; delete s.conjuntos; });
  mk('armaduras-texto', (s) => { s.equip = { armaduras: [ar1, ar2], armMod: { [ar1]: { impacto: 1, corte: 'x' } } }; });
  mk('armaduras-objetos', (s) => {
    s.equip = { armaduras: [
      { base: ar1 }, { uid: 'keep', base: ar2, nome: 'Boa', mod: { impacto: 1 }, vestida: false },
      { uid: 'livre', base: 'c', item: { origem: null, nome: 'X', tipo: 'armadura', armadura: { soak: { impacto: 1, corte: 1, perfuracao: 1 } } }, img: 'a.png', enq: { x: 1 } },
      { base: 'zzz' }, { base: ar1, nome: '' }, { uid: 'x', vestida: true }, null, { uid: 'it', item: { origem: 'zzz' } },
    ] };
  });
  mk('armaduras-nao-lista', (s) => { s.equip = { armaduras: 'couro', armadura: ar2 }; });
  mk('conjuntos-estranhos', (s) => {
    s.arsenal = [];
    s.conjuntos = [
      { habil: { ref: `a:${w1}`, nome: 'Minha', dado: '2', danoBonus: null, acerto: '', mod: { dado: '1', ticks: 'a', acerto: 2 } }, inabil: { ref: `e:${sh1}`, item: { origem: sh1 } }, uidH: 'h', uidI: null },
      { habil: { ref: `a:${w1}`, nome: 'Minha', dado: 2, danoBonus: 0, mod: { dado: 1, acerto: 2 } }, inabil: { ref: `a:${w2}` } },
      null,
      { habil: { nome: 'sem ref' }, inabil: 'texto', ativo: 1 },
      { habil: { ref: 'c', nome: 'Livre', dado: 1, danoBonus: 0, acerto: -2 }, inabil: { ref: 'ce', nome: 'Escudo livre' } },
    ];
  });
  mk('conjuntos-sem-ativo', (s) => { s.conjuntos = [{ habil: { ref: 'a:desarmado' }, inabil: { ref: 'nada' } }, { habil: { ref: `a:${w3}` }, inabil: { ref: 'nada' } }]; });
  mk('conjuntos-vazio', (s) => { s.conjuntos = []; s.equip = { arma: w2 }; });
  mk('arsenal-sem-uid', (s) => { s.arsenal = [{ ref: `a:${w1}` }, null, { nome: 'sem ref' }, { uid: '', ref: `e:${sh1}`, nome: 'Escudo' }, { uid: 'ok', ref: 'c', nome: 'Livre', dado: 1, danoBonus: 0, acerto: -2 }, { uid: 'ok', ref: `a:${w2}` }]; s.conjuntos = [{ habil: { ref: `a:${w1}`, uid: 'velho' }, inabil: { ref: `e:${sh1}`, nome: 'Escudo' }, ativo: true }]; });
  mk('arsenal-mao-sumida', (s) => { s.arsenal = [{ uid: 'a1', ref: `a:${w1}` }]; s.conjuntos = [{ habil: { uid: 'a1', ref: `a:${w1}` }, inabil: { uid: 'nao-existe', ref: `a:${w2}` }, ativo: true }]; });
  mk('arsenal-nao-lista', (s) => { s.arsenal = 'x'; });
  mk('bolsas-texto', (s) => { s.bolsas = [{ nome: 'Carroça', texto: 'corda\r\n  tocha  \n\n \u00a0lanterna\u00a0 \r\nsaco' }, { nome: 'Mochila' }, null]; });
  mk('bolsas-itens', (s) => { s.bolsas = [{ nome: 5, itens: [{ item: 'x', peso: 2, preco: null }, { item: 3 }, 'texto', {}], pesoTotal: 12 }, { nome: 'Carroça', itens: [] }, { nome: '', itens: [{ item: 'a', peso: '1,5', preco: '2' }], pesoTotal: ' 3 ' }, { itens: [] }, {}]; });
  mk('bolsas-vazias', (s) => { s.bolsas = []; s.cargaAtual = 12; });
  mk('bolsas-ausentes', (s) => { delete s.bolsas; delete s.cargaAtual; });
  mk('bolsas-carga', (s) => { s.cargaAtual = null; });
  mk('livres', (s) => { delete s.livreNome; delete s.skills2['livre-1']; delete s.spec2['livre-2']; s.skills2['livre-3'] = 4; s.spec2['livre-3'] = [{ s: 'a', v: 1 }, { s: 'b', v: 1 }, { s: 'c', v: 1 }]; });
  mk('especialidades', (s) => {
    const ks = Object.keys(s.skills);
    s.skills[ks[0]] = 4; s.spec[ks[0]] = 3; s.skills[ks[1]] = 6; s.spec[ks[1]] = ['a', 'b', 'a', 'c', 'a'];
    s.skills[ks[2]] = 2; s.spec[ks[2]] = [{ s: 'x', v: 9 }, { s: 'y', v: 1 }]; s.skills[ks[3]] = 1; s.spec[ks[3]] = [{ s: 'x', v: 1 }];
    s.skills[ks[4]] = '5'; s.spec[ks[4]] = [null, { s: 3, v: '2' }];
  });
  mk('atributos-e-virtudes-faltando', (s) => { for (const k of Object.keys(s.attrs).slice(0, 4)) delete s.attrs[k]; for (const k of Object.keys(s.virtues).slice(0, 2)) delete s.virtues[k]; for (const k of Object.keys(s.skills).slice(0, 5)) delete s.skills[k]; });
  mk('massa-escolhida', (s) => { s.corpo = { massa: 80 }; s.id = { peso: '80 kg' }; });
  mk('massa-no-peso', (s) => { s.corpo = {}; s.id = { peso: '70 kg' }; });
  // as fichas de entrada do gerador (cruas): uma a cada quatro, no formato que cada uma tem
  sheets.forEach((sh, i) => { if (i % 4 === 0) so(`ficha-${sh.id ?? i}`, sh.ficha); });
  for (const x of crua) {
    const r = hook.normalizar(structuredClone(x.ficha));
    add('normalize', [x.ficha, r.uids], { ficha: r.ficha, subiu: r.subiu, massa: r.massa });
  }


  // ----- mexer nos traços: os ouvintes de verdade, com um alvo falso -----
  // O clique, a seta, o campo de massa e o do orçamento são os ouvintes da fonte,
  // chamados como o navegador os chamaria. O que o DOM falso não monta (o modal
  // das especialidades, o diálogo da especialidade de defesa, a linha de
  // identidade) vai pelas cópias conferidas do gancho.
  const achaOuvinte = (nome, tipo, pista) => {
    const l = dom.listeners.find((x) => x.name === nome && x.type === tipo && (!pista || String(x.fn).includes(pista)));
    if (!l) throw new Error(`não achei o ouvinte ${tipo} de ${nome} (${pista ?? ''})`);
    return l.fn;
  };
  const onClick = achaOuvinte('document', 'click', 'data-ante-add');
  const onKey = achaOuvinte('document', 'keydown', 'ArrowRight');
  const onInput = achaOuvinte('document', 'input', 'data-ante-nome');
  const onMassa = achaOuvinte('#corpo-massa', 'input');
  const onOrcamento = achaOuvinte('#xpBudget', 'input');
  const onLivre = achaOuvinte('#secondary', 'input', 'data-livre');
  const elfake = (dataset, extra = {}) => ({ dataset, classList: { contains: (c) => (extra.classes ?? []).includes(c) }, ...extra });
  const clicar = (mapa) => onClick({ target: { closest: (sel) => mapa[sel] ?? null } });

  const estados = {};
  const mkEstado = (id, raca, meio) => {
    hook.fresh();
    const s = hook.getS();
    s.raca = raca;
    for (const k of Object.keys(s.attrs)) s.attrs[k] = hook.pisoAttr(k);
    if (meio) {
      let i = 0;
      for (const k of Object.keys(s.attrs)) s.attrs[k] = Math.min(6, hook.pisoAttr(k) + (i++ % 4));
      Object.keys(s.skills).forEach((k, j) => { s.skills[k] = j % 7; if (j % 7 >= 2) s.spec[k] = [{ s: 'um', v: 1 }]; });
      Object.keys(s.skills2).slice(0, 12).forEach((k, j) => { s.skills2[k] = j % 6; if (j % 6 >= 4) s.spec2[k] = [{ s: 'dois', v: 2 }]; });
      Object.keys(s.virtues).forEach((k, j) => { s.virtues[k] = 1 + (j % 4); });
      s.centelha = 5; s.willpower = 6; s.aparencia = 4;
      for (const a of arts.slice(0, 5)) s.arte[a.id] = 3;
      for (const k of [...ANTE_UNICOS].slice(0, 3)) s.ante[k] = 2;
      s.anteNom = { ...s.anteNom, [ANTE_NOMEADO]: [{ u: 'ua', n: 'Ana', v: 2 }, { u: 'ub', n: 'Bia', v: 5 }] };
      techniques.slice(0, 8).forEach((tc) => { s.tech[tc.id] = true; });
    }
    estados[id] = structuredClone(s);
  };
  const ANTE_UNICOS = new Set(sheets.flatMap((sh) => Object.keys(sh.ficha?.ante ?? {})));
  const ANTE_NOMEADO = Object.keys(hook.normalizar({}).ficha.anteNom)[0];
  mkEstado('traco-humano', 'humano', false);
  mkEstado('traco-elfo', 'elfo', false);
  mkEstado('meio-anao', 'anao', true);
  mkEstado('meio-humano', 'humano', true);

  const ordem = (o) => Object.keys(o);
  const grupoDe = { attr: 'attrs', skill: 'skills', skill2: 'skills2', virtue: 'virtues', arte2: 'arte', ante: 'ante' };
  // o que a trilha guarda depois da operação
  const resumo = (kind, key) => {
    const S = hook.getS();
    if (kind === 'anten') return { v: hook.anteInst(key)?.v ?? null };
    if (grupoDe[kind]) {
      const r = { v: S[grupoDe[kind]]?.[key] ?? null };
      if (kind === 'skill') r.spec = S.spec?.[key] ?? null;
      if (kind === 'skill2') r.spec2 = S.spec2?.[key] ?? null;
      return r;
    }
    return { v: S[kind] ?? null };
  };
  // as chaves de topo da ficha que a operação mudou
  const mudou = (fn) => {
    const S0 = hook.getS();
    const antes = Object.fromEntries(Object.entries(S0).map(([k, v]) => [k, JSON.stringify(v)]));
    fn();
    const S1 = hook.getS();
    return Object.keys(S1).filter((k) => antes[k] !== JSON.stringify(S1[k]));
  };
  const abrir = (id) => { hook.setS(structuredClone(estados[id])); hook.setMassa(false); globalThis.__uids = []; };
  const trilhas = [];
  const cada = (kind, keys) => keys.forEach((key) => trilhas.push([kind, key]));
  const E = estados['meio-anao'];
  cada('attr', Object.keys(E.attrs));
  cada('skill', ['briga', 'armas', Object.keys(E.skills)[3], Object.keys(E.skills)[9]]);
  cada('skill2', Object.keys(E.skills2).slice(0, 3).concat(['livre-1']));
  cada('virtue', Object.keys(E.virtues));
  cada('centelha', ['']); cada('willpower', ['']); cada('aparencia', ['']);
  cada('arte2', arts.slice(0, 2).map((a) => a.id));
  cada('ante', [...ANTE_UNICOS].slice(0, 2));
  cada('anten', [`${ANTE_NOMEADO}~ua`, `${ANTE_NOMEADO}~ub`, `${ANTE_NOMEADO}~fantasma`]);
  const valoresDoTraco = [-2, 0, 1, 2, 3, 5, 6, 7, 9, 12, 13, 14];
  const bolinhas = [0, 1, 2, 3, 4, 5, 6, 7, 8, 12, 13];
  for (const id of Object.keys(estados)) {
    for (const [kind, key] of trilhas) {
      for (const v of valoresDoTraco) {
        abrir(id);
        const m = mudou(() => hook.applyVal(kind, key, v));
        add('aplicarValor', [id, kind, key, v], { ...resumo(kind, key), mudou: m });
      }
      for (const d of bolinhas) {
        abrir(id);
        const cap = d > hook.capFor(kind, key || undefined);
        const m = mudou(() => clicar({ '.dots .dot': elfake({ d: String(d) }, { classes: cap ? ['cap'] : [], parentElement: { dataset: { kind, key } } }) }));
        add('clicarBolinha', [id, kind, key, d], { ...resumo(kind, key), mudou: m });
      }
      for (const tecla of ['ArrowRight', 'ArrowLeft', 'ArrowUp', 'ArrowDown', 'Enter']) {
        if (tecla !== 'ArrowRight' && tecla !== 'ArrowLeft' && id !== 'meio-anao') continue;
        abrir(id);
        const m = mudou(() => onKey({ key: tecla, preventDefault() {}, target: { closest: (sel) => (sel === '.dots' ? { dataset: { kind, key } } : null) } }));
        add('teclaSeta', [id, kind, key, tecla], { ...resumo(kind, key), mudou: m });
      }
    }
  }
  // a Raça no piso, no teto e na Aparência; o valor da trilha
  for (const id of Object.keys(estados)) {
    hook.setS(structuredClone(estados[id]));
    for (const [kind, key] of trilhas) {
      add('pisoDe', [id, kind, key], hook.pisoDe(kind, key));
      add('valOf', [id, kind, key], hook.valOf(kind, key));
    }
    for (const a of Object.keys(estados[id].attrs)) {
      add('tetoRacial', [id, a], { teto: hook.tetoRacialAttr(a), piso: hook.pisoRacialAttr(a) });
    }
    add('racApMod', [id], hook.racApMod());
    for (const v of [-1, 0, 3, 11, 12, 15]) add('apEfetiva', [id, v], hook.apEfetiva(v));
  }
  for (const r of races) {
    hook.fresh(); hook.getS().raca = r.id;
    add('racApModDaRaca', [r.id], hook.racApMod());
    for (const v of [0, 5, 12]) add('apEfetivaDaRaca', [r.id, v], hook.apEfetiva(v));
  }
  add('ehSecLivre', ['livre-1'], hook.ehSecLivre('livre-1'));
  add('ehSecLivre', ['livre-4'], hook.ehSecLivre('livre-4'));
  add('ehSecLivre', ['culinaria'], hook.ehSecLivre('culinaria'));
  hook.setS({ livreNome: { 'livre-1': '  Cantoria \u00a0', 'livre-2': '', 'livre-3': 'Tricô' } });
  for (const k of ['livre-1', 'livre-2', 'livre-3', 'livre-4']) add('nomeLivre', [k], hook.nomeLivre(k));
  for (const lista of [[], [{ s: 'a', v: 2 }, { s: 'b', v: 1 }], [{ s: 'a' }, { v: 2 }, { s: 'c', v: null }]]) add('specCount', [lista], hook.specCount(lista));

  // a instância nomeada: pela chave, a que sumiu, e as três operações
  abrir('meio-anao');
  for (const key of [`${ANTE_NOMEADO}~ua`, `${ANTE_NOMEADO}~ub`, `${ANTE_NOMEADO}~fantasma`, 'x', `outro~ua`, `${ANTE_NOMEADO}`]) {
    add('anteInst', ['meio-anao', key], hook.anteInst(key));
  }
  for (const id of ['meio-anao', 'traco-humano']) {
    for (const nome of [ANTE_NOMEADO, 'inexistente']) {
      abrir(id);
      const m = mudou(() => clicar({ '[data-ante-add]': elfake({ anteAdd: nome }) }));
      add('anteAdd', [id, nome], { lista: hook.getS().anteNom?.[nome] ?? null, uids: [...globalThis.__uids], mudou: m });
    }
    for (const key of [`${ANTE_NOMEADO}~ua`, `${ANTE_NOMEADO}~fantasma`, `${ANTE_NOMEADO}~ub`]) {
      abrir(id);
      const m = mudou(() => clicar({ '[data-ante-rm]': elfake({ anteRm: key }) }));
      add('anteRm', [id, key], { lista: hook.getS().anteNom?.[ANTE_NOMEADO] ?? null, mudou: m });
      abrir(id);
      const m2 = mudou(() => onInput({ target: { closest: (sel) => (sel === '[data-ante-nome]' ? { dataset: { anteNome: key }, value: 'Novo nome' } : null) } }));
      add('anteNome', [id, key, 'Novo nome'], { lista: hook.getS().anteNom?.[ANTE_NOMEADO] ?? null, mudou: m2 });
    }
  }

  // as Técnicas (o clique na pílula) e os Efeitos
  for (const id of ['traco-humano', 'meio-anao']) {
    for (const tc of techniques.slice(0, 70)) {
      abrir(id);
      hook.renderCaminhos();
      const classes = techniquesFromHtml(String(dom.elements.tecnicas?.innerHTML ?? ''))[tc.id]?.classes ?? [];
      const m = mudou(() => clicar({ '.tpill': elfake({ tech: tc.id }, { classes }) }));
      add('tecnicaClique', [id, tc.id], { v: hook.getS().tech?.[tc.id] ?? null, mudou: m });
    }
    for (const ef of effects.slice(0, 25)) {
      abrir(id);
      const m = mudou(() => clicar({ '[data-efeito], [data-efbuy]': elfake({ efeito: ef.id }) }));
      add('efeitoClique', [id, ef.id], { v: hook.getS().efeito?.[ef.id] ?? null, mudou: m });
    }
  }

  // a massa, a identidade, o orçamento e o nome da Secundária livre
  for (const id of ['traco-humano', 'meio-anao']) {
    for (const texto of ['', '  ', '70', '82.5', '0', '-3', 'abc', '1e2']) {
      for (const antes of [false, true]) {
        abrir(id);
        hook.setMassa(antes);
        if (antes) { hook.getS().corpo = { massa: 80 }; hook.getS().id = { peso: '80 kg' }; }
        const numero = texto.trim() === '' ? NaN : Number(texto);
        const m = mudou(() => onMassa({ target: { value: texto, valueAsNumber: numero } }));
        add('massaCampo', [id, texto, antes], { corpo: hook.getS().corpo ?? null, id: hook.getS().id ?? null, massaEscolhida: hook.massaEscolhida(), mudou: m });
      }
    }
    for (const [campo, texto] of [['nome', 'Aria'], ['peso', '70 kg'], ['peso', '82,5'], ['peso', 'umas 3,5 e 7'], ['peso', ''], ['peso', '   '], ['peso', 'leve'], ['peso', '0 kg'], ['idade', '30']]) {
      abrir(id);
      hook.getS().corpo = { massa: 55 };
      const m = mudou(() => hook.idLinha(campo, texto));
      add('identidade', [id, campo, texto], { corpo: hook.getS().corpo ?? null, id: hook.getS().id ?? null, massaEscolhida: hook.massaEscolhida(), mudou: m });
    }
    for (const v of ['1200', '', 'abc', '-5', ' 800 ', '0x10', '3.5']) {
      abrir(id);
      const m = mudou(() => onOrcamento({ target: { value: v } }));
      add('orcamento', [id, v], { budget: hook.getS().budget ?? null, mudou: m });
    }
    for (const [k, v] of [['livre-1', 'Cantoria'], ['livre-3', ''], ['outra', 'x']]) {
      abrir(id);
      const m = mudou(() => onLivre({ target: { closest: (sel) => (sel === '[data-livre]' ? { dataset: { livre: k }, value: v } : null) } }));
      add('livreNome', [id, k, v], { livreNome: hook.getS().livreNome ?? null, mudou: m });
    }
  }


  // ----- arsenal, conjuntos e ajuste de peça -----
  // Os ouvintes da fonte, chamados com um alvo falso; o que vem depois de um
  // diálogo (escolher o item, confirmar o descarte) vai pelas cópias do gancho.
  const w1h = equip.ARMAS.find((w) => w.maos === 1 && !w.soCriatura && w.classe !== 'distancia').id;
  const w2h = equip.ARMAS.find((w) => w.maos === 2 && !w.soCriatura && w.classe !== 'distancia').id;
  const bow = equip.ARMAS.find((w) => w.classe === 'distancia' && !w.soCriatura).id;
  const escudoA = equip.ESCUDOS.find((x) => x.id !== 'nenhum').id;
  const armA = equip.ARMADURAS.find((x) => x.id !== 'nenhuma').id;
  // uma arma que o livro dá com acerto 0: o ajuste `-0,3` a leva a -0, que o `igualCampo` da fonte vê como 0
  const armaAcerto0 = equip.ARMAS.find((w) => w.acerto === 0 && !w.soCriatura).id;
  const eqBase = {
    arsenal: [{ uid: 'p1', ref: `a:${w1h}` }, { uid: 'p2', ref: `e:${escudoA}` }, { uid: 'p3', ref: 'c', nome: 'Minha', dado: 1, danoBonus: 0, acerto: -2 },
      { uid: 'p4', ref: 'ce', nome: 'Escudo meu' }, { uid: 'p5', ref: `a:${w2h}` }, { uid: 'p6', ref: `a:${bow}`, img: 'x.png' }],
    conjuntos: [{ habil: { uid: 'p1', ref: `a:${w1h}` }, inabil: { uid: 'p2', ref: `e:${escudoA}` }, ativo: true },
      { habil: { uid: 'p5', ref: `a:${w2h}` }, inabil: { ref: 'nada' }, ativo: false }],
    equip: { armaduras: [{ uid: 'a1', base: armA, vestida: true }, { uid: 'a2', base: 'c', item: { origem: null, nome: 'Minha armadura', tipo: 'armadura', armadura: { soak: { impacto: 2, corte: 2, perfuracao: 1 }, resistPerf: 1, penalidade: 1 } } }] },
  };
  const mkEq = (id, f) => {
    hook.fresh();
    const s = { ...hook.getS(), ...structuredClone(eqBase) };
    f?.(s);
    const n = hook.normalizar(s).ficha;
    estados[id] = structuredClone(n);
  };
  mkEq('equip-vazio', (s) => { s.arsenal = []; s.conjuntos = [{ habil: { ref: 'a:desarmado' }, inabil: { ref: 'nada' }, ativo: true }]; s.equip = { armaduras: [] }; });
  mkEq('equip-misto', null);
  // a arma da mão sem nome (o item guardado sem `nome`, ou com o nome vazio): o painel escreve a peça da mão, como `nomeMao`
  const armaSemNome = (() => { const { id, nome, ...env } = structuredClone(equip.ARMAS.find((w) => w.id === w1h)); return { ...env, origem: id }; })();
  mkEq('equip-mao-sem-nome', (s) => {
    s.arsenal = [];
    s.conjuntos = [{ habil: { ref: `a:${w1h}`, item: structuredClone(armaSemNome) }, inabil: { ref: 'nada' }, ativo: true }];
  });
  mkEq('equip-mao-nome-vazio', (s) => {
    s.arsenal = [];
    s.conjuntos = [{ habil: { ref: `a:${w1h}`, item: { ...structuredClone(armaSemNome), nome: '' } }, inabil: { ref: 'nada' }, ativo: true }];
  });
  mkEq('equip-mao-nome-nulo', (s) => {
    s.arsenal = [];
    s.conjuntos = [{ habil: { ref: `a:${w1h}`, item: { ...structuredClone(armaSemNome), nome: null } }, inabil: { ref: 'nada' }, ativo: true }];
  });
  mkEq('equip-mao-nome-zero', (s) => {
    s.arsenal = [];
    s.conjuntos = [{ habil: { ref: `a:${w1h}`, item: { ...structuredClone(armaSemNome), nome: 0 } }, inabil: { ref: 'nada' }, ativo: true }];
  });
  mkEq('equip-mao-nome-falso', (s) => {
    s.arsenal = [];
    s.conjuntos = [{ habil: { ref: `a:${w1h}`, item: { ...structuredClone(armaSemNome), nome: false } }, inabil: { ref: 'nada' }, ativo: true }];
  });
  // o escudo da mão inábil com o nome falso: o "Conjunto em uso" escreve `arma + a peça da mão`
  const escudoSemNome = (() => { const { id, nome, ...env } = structuredClone(equip.ESCUDOS.find((x) => x.id === escudoA)); return { ...env, origem: id }; })();
  mkEq('equip-escudo-nome-nulo', (s) => {
    s.arsenal = [];
    s.conjuntos = [{ habil: { ref: `a:${w1h}` }, inabil: { ref: `e:${escudoA}`, item: { ...structuredClone(escudoSemNome), nome: null } }, ativo: true }];
  });
  mkEq('equip-segundo-em-uso', (s) => { s.conjuntos[0].ativo = false; s.conjuntos[1].ativo = true; });
  // peças que ninguém usa: o `limparArsenal` tira as sem nada do jogador e deixa as com nome
  mkEq('equip-sobras', (s) => { s.arsenal.push({ uid: 'p12', ref: `a:${armaAcerto0}` }, { uid: 'p7', ref: `a:${w1h}` }, { uid: 'p8', ref: 'c', nome: '' }, { uid: 'p9', ref: 'ce', nome: 'Tem nome' }, { uid: 'p10', ref: `e:${escudoA}`, mod: { penalidade: 1 } }); });
  // o `mod` do modelo antigo, sem nada de diferente do livro: só ele segura a peça (um `{}` é verdadeiro)
  estados['equip-sobras'].arsenal.push({ uid: 'p11', ref: `a:${w1h}`, mod: {} });
  // o ajuste real de um campo, para ter uma peça que difere do livro
  const onArs = (tipo, pista) => achaOuvinte('#eq-arsenal', tipo, pista);
  const onAjusteInput = onArs('input', 'aoEditar');
  const onAjusteChange = onArs('change', 'select[data-eqm]');
  const onAjusteClick = onArs('click', 'data-eqm-reset');
  const onArsUso = onArs('change', 'data-uso');
  const onArsNome = onArs('input', 'data-ars-nome');
  const onConjChange = achaOuvinte('#eq-conjuntos', 'change', 'data-conj-sel');
  const onConjClick = achaOuvinte('#eq-conjuntos', 'click', 'data-conj-rm');
  const onConjAdd = achaOuvinte('#add-conjunto', 'click');
  const ajustar = (chave, k, valor, ehSelect = false) => {
    const inp = { dataset: { eqm: `${chave}:${k}` }, value: valor, closest: () => null };
    const target = { closest: (sel) => (sel === 'input[data-eqm], select[data-eqm]' ? inp : ehSelect && (sel === 'select' || sel === 'select[data-eqm]') ? inp : null) };
    (ehSelect ? onAjusteChange : onAjusteInput)({ target });
  };
  abrir('equip-misto');
  ajustar('ars:p1', 'dado', '3');
  ajustar('ars:p1', 'tags', 'a, b');
  ajustar('ars:p3', 'ticks', '7');
  ajustar('arm:a1', 'penalidade', '2');
  estados['equip-ajustado'] = structuredClone(hook.getS());
  // o `-0,3` em `acerto` dá -0 (Math.round(-0,3)): a peça fica igual ao livro, e o limparArsenal a descarta
  abrir('equip-sobras');
  ajustar('ars:p12', 'acerto', '-0,3');
  estados['equip-zero'] = structuredClone(hook.getS());

  const estadosEq = ['equip-vazio', 'equip-misto', 'equip-segundo-em-uso', 'equip-ajustado', 'equip-sobras', 'equip-zero'];
  const todasPecas = (S) => [...(S.arsenal ?? []).map((p) => ['ars', p]), ...(S.equip?.armaduras ?? []).map((p) => ['arm', p])];
  // o que o arsenal e os conjuntos deixam (as armaduras só entram no ajuste)
  const resumoEq = () => { const S = hook.getS(); return { arsenal: S.arsenal ?? null, conjuntos: S.conjuntos ?? null }; };
  const operaEm = ['equip-vazio', 'equip-misto', 'equip-segundo-em-uso'];
  const umaLista = (x) => (Array.isArray(x) ? x : []);

  // as contas de cada peça
  for (const id of estadosEq) {
    abrir(id);
    const S = hook.getS();
    for (const [grupo, p] of todasPecas(S)) {
      if (grupo === 'ars') {
        const it = hook.itemDe(p);
        add('ehLivre', [id, p.uid], hook.ehLivre(p));
        add('nomePeca', [id, p.uid], hook.nomePeca(p) ?? null);
        add('papelDaPeca', [id, p.uid], hook.papelDaPeca(p.uid));
        add('it2H', [id, p.uid], !!hook.it2H(it));
        add('camposItem', [id, p.uid], hook.camposItem(it).map((c) => c.k));
        add('difereDaOrigem', [id, p.uid], hook.difereDaOrigem(p, hook.camposItem(it)));
      }
      add('alvoMod', [id, `${grupo}:${p.uid}`], hook.alvoMod(`${grupo}:${p.uid}`));
    }
    for (const chave of ['ars:nao-existe', 'arm:nao-existe', 'xyz:p1', 'ars', 'ars:']) add('alvoMod', [id, chave], hook.alvoMod(chave));
    const m = mudou(() => hook.limparArsenal());
    add('limparArsenal', [id], { arsenal: hook.getS().arsenal ?? null, mudou: m });
  }

  // refLivre, igualCampo, mostraCampo, reordenar e o texto da peça personalizada
  for (const r of ['c', 'ce', 'a:x', 'e:y', '', null, 'C']) add('refLivre', [r], hook.refLivre(r));
  add('improvisado', [false], hook.improvisado({}, false));
  add('improvisado', [true], hook.improvisado({}, true));
  const campos = [...equip.CAMPOS_ARMA, ...equip.CAMPOS_ARMA_MAIS, ...equip.CAMPOS_ESCUDO, ...equip.CAMPOS_ARMADURA];
  const amostras = [null, 0, 3, -2, 2.5, 'x', '', ['a', 'b'], [], ['a', null, 3], { a: 1 }];
  for (const c of campos) for (const v of amostras) add('mostraCampo', [c.k, v], hook.mostraCampo(c, v) ?? null);
  for (const [a, b] of [[null, null], [null, 0], [1, 1], [1, '1'], [[1, 2], [1, 2]], [[1, 2], [2, 1]], [{ a: 1, b: 2 }, { b: 2, a: 1 }], [{ a: 1 }, { a: 1 }], ['x', 'x']]) {
    add('igualCampo', [a, b], hook.igualCampo(a, b));
  }
  hook.setS(structuredClone(estados['equip-misto']));
  const listaUid = [{ uid: 'a' }, { uid: 'b' }, { uid: 'c' }, { uid: 'd' }];
  for (const uids of [['a', 'b', 'c', 'd'], ['d', 'c', 'b', 'a'], ['c', 'a'], [], ['b', 'b', 'z'], ['z']]) {
    add('reordenar', [listaUid, uids], hook.reordenar(structuredClone(listaUid), uids));
  }

  // o arsenal: adicionar, descartar, usar, renomear
  for (const id of operaEm) {
    for (const escolha of ['c', 'ce', `a:${w1h}`]) {
      abrir(id);
      const m = mudou(() => hook.arsAdd(escolha, 'novo'));
      add('arsenalAdd', [id, escolha, 'novo'], { ...resumoEq(), mudou: m });
    }
    for (const uid of ['p1', 'p3', 'p5', 'nao-existe']) {
      abrir(id);
      const m = mudou(() => hook.arsRm(uid));
      add('arsenalRm', [id, uid], { ...resumoEq(), mudou: m });
      for (const papel of ['nada', 'habil', 'inabil']) {
        abrir(id);
        const m2 = mudou(() => onArsUso({ target: { closest: (sel) => (sel === 'input[data-uso]' ? { dataset: { uso: `${uid}:${papel}` } } : null) } }));
        add('arsenalUso', [id, uid, papel], { ...resumoEq(), mudou: m2 });
      }
      abrir(id);
      const m3 = mudou(() => onArsNome({ target: { closest: (sel) => (sel === 'input[data-ars-nome]' ? { dataset: { arsNome: uid }, value: 'Outro nome', closest: () => null } : null) } }));
      add('arsenalNome', [id, uid, 'Outro nome'], { ...resumoEq(), mudou: m3 });
    }
  }

  // os conjuntos: o seletor de cada mão, o "em uso", remover e adicionar
  const valoresMao = ['nada', `a:${w1h}`, `a:${w2h}`, `e:${escudoA}`, 'c'];
  for (const id of operaEm) {
    for (const i of [0, 1]) {
      if (i >= estados[id].conjuntos.length) continue;
      for (const mao of ['habil', 'inabil']) {
        for (const valor of valoresMao) {
          abrir(id);
          const m = mudou(() => onConjChange({ target: { closest: (sel) => (sel === 'select[data-conj-sel]' ? { dataset: { conjSel: `${i}:${mao}` }, value: valor } : null) } }));
          add('conjuntoMao', [id, i, mao, valor], { ...resumoEq(), uids: [...globalThis.__uids], mudou: m });
        }
      }
      abrir(id);
      const m = mudou(() => onConjChange({ target: { closest: (sel) => (sel === 'input[data-conj-uso]' ? { dataset: { conjUso: String(i) } } : null) } }));
      add('conjuntoUso', [id, i], { ...resumoEq(), mudou: m });
      // o último conjunto não se remove (a fonte falharia)
      if (estados[id].conjuntos.length <= 1) continue;
      abrir(id);
      const m2 = mudou(() => onConjClick({ target: { closest: (sel) => (sel === '[data-conj-rm]' ? { dataset: { conjRm: String(i) } } : null) } }));
      add('conjuntoRm', [id, i], { ...resumoEq(), mudou: m2 });
    }
    abrir(id);
    const m = mudou(() => onConjAdd({}));
    add('conjuntoAdd', [id], { ...resumoEq(), mudou: m });
  }

  // o ajuste: o texto de cada campo vira valor no item, e o botão de restaurar
  const textos = (c) => (c.tipo === 'lista' ? ['', 'a, b ,, c'] : c.tipo === 'opcao' ? ['', c.opcoes[0].v, 'zzz']
    : ['', '3', '-3', '2,5', '99', 'abc', '0x1F', '1,3', '0,74', '-0,3']);
  for (const id of ['equip-misto', 'equip-ajustado']) {
    for (const [chave, uid] of [['ars', 'p1'], ['ars', 'p3'], ['ars', 'p4'], ['arm', 'a1']]) {
      abrir(id);
      const alvoCampos = hook.alvoMod(`${chave}:${uid}`)?.campos ?? [];
      const catalogo = [...equip.CAMPOS_ARMA, ...equip.CAMPOS_ARMA_MAIS, ...equip.CAMPOS_ESCUDO, ...equip.CAMPOS_ARMADURA];
      for (const k of (id === 'equip-misto' ? alvoCampos : [])) {
        const c = (chave === 'arm' ? equip.CAMPOS_ARMADURA : catalogo).find((x) => x.k === k);
        for (const texto of textos(c)) {
          abrir(id);
          const m = mudou(() => ajustar(`${chave}:${uid}`, k, texto, c.tipo === 'opcao'));
          const peca = todasPecas(hook.getS()).find(([g, q]) => g === chave && q.uid === uid)?.[1];
          add('ajusteCampo', [id, `${chave}:${uid}:${k}`, texto], { item: peca?.item ?? null, mudou: m });
        }
      }
      abrir(id);
      const m = mudou(() => onAjusteClick({ target: { closest: (sel) => (sel === '[data-eqm-reset]' ? { dataset: { eqmReset: `${chave}:${uid}` } } : null) } }));
      const peca = todasPecas(hook.getS()).find(([g, q]) => g === chave && q.uid === uid)?.[1];
      add('ajusteReset', [id, `${chave}:${uid}`], { peca: peca ?? null, mudou: m });
    }
  }


  // ----- armaduras e bolsas -----
  // Os ouvintes de verdade (o nome, o "vestir", e tudo das bolsas), com um alvo
  // falso; o que vem depois de um diálogo vai pelas cópias do gancho. Os números
  // do card e do painel de Absorção saem do HTML que a própria fonte escreve.
  const armB = equip.ARMADURAS.find((x) => x.id !== 'nenhuma' && x.id !== armA).id;
  mkEq('equip-bolsas', (s) => {
    s.equip.armaduras.push({ uid: 'a3', base: armB, nome: 'Minha malha', vestida: false }, { uid: 'a4', base: armA, vestida: true });
    s.bolsas = [
      { nome: 'Mochila', itens: [{ item: 'corda', peso: '2,5', preco: '' }, { item: 'x', peso: '3 kg', preco: '1' }, { item: 'y', peso: 'muito', preco: '' },
        { item: 'z', peso: '≈1.2', preco: '' }, { item: '', peso: '', preco: '' }, { item: 'w', peso: 0.4, preco: '' }], pesoTotal: '' },
      { nome: 'Baú', itens: [{ item: 'a', peso: '10', preco: '' }, { item: 'b', peso: '4', preco: '' }], pesoTotal: '12,5' },
      { nome: 'Extra', itens: [{ item: 'só uma', peso: '1', preco: '' }], pesoTotal: ' leve ' },
      // 0,1 + 0,2 + 0,3 dá 0,6000000000000001 de um lado e 0,6 do outro: a ordem da soma das linhas conta
      { nome: 'Fina', itens: [{ item: 'a', peso: '0,1', preco: '' }, { item: 'b', peso: '0,2', preco: '' }, { item: 'c', peso: '0,3', preco: '' }], pesoTotal: '' },
    ];
  });
  const estadosArm = ['equip-vazio', 'equip-misto', 'equip-bolsas'];
  const onArmInput = achaOuvinte('#eq-armaduras', 'input', 'data-arm-nome');
  const onArmClick = achaOuvinte('#eq-armaduras', 'click', 'data-arm-vestir');
  const onBolsaInput = achaOuvinte('#eq-bolsas', 'input', 'data-bolsa-nome');
  const onBolsaClick = achaOuvinte('#eq-bolsas', 'click', 'data-bolsa-add');
  // uma bolsa com uma linha só (o remover repetido, pelo próprio ouvinte): tirar a última linha põe uma em branco
  abrir('equip-bolsas');
  for (let k = 0; k < 5; k++) onBolsaClick({ target: { closest: (sel) => (sel === '[data-bolsa-rm]' ? { dataset: { bolsaRm: '2:0' } } : null) } });
  estados['equip-bolsa-uma-linha'] = structuredClone(hook.getS());
  const resumoArm = () => ({ armaduras: hook.getS().equip?.armaduras ?? null });
  const resumoBolsas = () => ({ bolsas: hook.getS().bolsas ?? null });
  const numeroDe = (t) => { const n = Number(String(t).replace('−', '-')); return Number.isFinite(n) ? n : String(t); };

  // as contas da fonte, de cada peça e de cada bolsa
  for (const id of estadosArm) {
    abrir(id);
    const S = hook.getS();
    add('pecasArmadura', [id], hook.pecasArmadura());
    for (const [grupo, p] of todasPecas(S)) {
      add('pesoPeca', [id, `${grupo}:${p.uid}`], hook.pesoPeca(p));
      add('pecaPorChave', [id, `${grupo}:${p.uid}`], hook.pecaPorChave(`${grupo}:${p.uid}`));
    }
    for (const chave of ['ars:nao-existe', 'arm:nao-existe', 'zzz:p1', 'arm', 'ars:']) add('pecaPorChave', [id, chave], hook.pecaPorChave(chave));
    for (const uid of [...(S.equip?.armaduras ?? []).map((p) => p.uid), 'nao-existe']) add('pecaArm', [id, uid], hook.pecaArm(uid));
    (S.bolsas ?? []).forEach((b, i) => add('pesoBolsa', [id, i], hook.pesoBolsa(b)));
    add('pesoBolsa', [id, 'vazia'], hook.pesoBolsa({}));
    // os números do card de cada peça de armadura, no HTML do renderArmaduras
    hook.renderArmaduras();
    const html = String(dom.elements['eq-armaduras']?.innerHTML ?? '');
    for (const m of html.matchAll(/<div class="eq-peca arm([^"]*)" data-arm-peca="([^"]+)"[\s\S]*?<div class="eq-nums" data-arm-nums="[^"]+">([\s\S]*?)<\/div>/g)) {
      const nums = m[3];
      const pega = (rot) => (nums.match(new RegExp(`<b>${rot}</b>([^<]*)`)) ?? [])[1];
      add('numerosDaArmadura', [id, m[2]], {
        impacto: numeroDe(pega('Imp')), corte: numeroDe(pega('Cor')), perfuracao: numeroDe(pega('Perf')),
        nivel: numeroDe((nums.match(/<i>N([^<]*)<\/i>/) ?? [])[1]), penalidade: pega('Pen'),
        ajustado: / ajustado/.test(m[1]),
      });
    }
    // o painel de Absorção combinada, no HTML do renderAbsorcao
    hook.renderAbsorcao();
    const abs = String(dom.elements['eq-absorcao']?.innerHTML ?? '');
    const valor = (rot) => (abs.match(new RegExp(`<span class="abs-l">${rot}(?:<i>[^<]*</i>)?</span><span class="abs-v">([^<]*)</span>`)) ?? [])[1];
    add('painelAbsorcao', [id], {
      impacto: numeroDe(valor('Impacto')), corte: numeroDe(valor('Corte')), perfuracao: numeroDe(valor('Perfuração')),
      nivel: abs.includes('Nível N') ? numeroDe((abs.match(/Nível N(\d+)/) ?? [])[1]) : 0,
      penalidade: valor('Penalidade'), nota: (abs.match(/<p class="abs-nota muted">([^<]*)<\/p>/) ?? [])[1] ?? null,
    });
  }

  // os ouvintes das armaduras
  for (const id of estadosArm) {
    const uids = (estados[id].equip?.armaduras ?? []).map((p) => p.uid);
    for (const escolha of ['c', armA]) {
      abrir(id);
      const m = mudou(() => hook.armAdd(escolha, 'novo'));
      add('armaduraAdd', [id, escolha, 'novo'], { ...resumoArm(), mudou: m });
    }
    for (const uid of [...uids.slice(0, 3), 'nao-existe']) {
      for (const nome of ['Outro nome', '  ', '']) {
        abrir(id);
        const m = mudou(() => onArmInput({ target: { closest: (sel) => (sel === 'input[data-arm-nome]' ? { dataset: { armNome: uid }, value: nome, closest: () => null } : null) } }));
        add('armaduraNome', [id, uid, nome], { ...resumoArm(), mudou: m });
      }
      abrir(id);
      const m2 = mudou(() => onArmClick({ target: { closest: (sel) => (sel === '[data-arm-vestir]' ? { dataset: { armVestir: uid } } : null) } }));
      add('armaduraVestir', [id, uid], { ...resumoArm(), mudou: m2 });
      abrir(id);
      const m3 = mudou(() => hook.armRm(uid));
      add('armaduraRm', [id, uid], { ...resumoArm(), mudou: m3 });
    }
  }

  // os ouvintes das bolsas
  const alvoBolsa = (attr, valor, texto) => ({ target: { getAttribute: (n) => (n === attr ? valor : null), value: texto } });
  for (const id of ['equip-bolsas', 'equip-vazio', 'equip-bolsa-uma-linha']) {
    const nBolsas = (estados[id].bolsas ?? []).length;
    for (let i = 0; i < Math.min(nBolsas, 3); i++) {
      abrir(id);
      const mn = mudou(() => onBolsaInput(alvoBolsa('data-bolsa-nome', String(i), 'Novo nome')));
      add('bolsaNome', [id, i, 'Novo nome'], { ...resumoBolsas(), mudou: mn });
      for (const total of ['', '15', '2,5 kg']) {
        abrir(id);
        const m = mudou(() => onBolsaInput(alvoBolsa('data-bolsa-peso', String(i), total)));
        add('bolsaTotal', [id, i, total], { ...resumoBolsas(), mudou: m });
      }
      for (const [j, campo, texto] of [[0, 'item', 'novo item'], [0, 'peso', '7,5'], [1, 'preco', '9'], [9, 'peso', 'x']]) {
        abrir(id);
        const m = mudou(() => onBolsaInput(alvoBolsa('data-bolsa', `${i}:${j}:${campo}`, texto)));
        add('bolsaCelula', [id, i, j, campo, texto], { ...resumoBolsas(), mudou: m });
      }
      abrir(id);
      const m = mudou(() => onBolsaClick({ target: { closest: (sel) => (sel === '[data-bolsa-add]' ? { dataset: { bolsaAdd: String(i) } } : null) } }));
      add('bolsaAdd', [id, i], { ...resumoBolsas(), mudou: m });
      for (const j of [0, 1, 9]) {
        abrir(id);
        const m2 = mudou(() => onBolsaClick({ target: { closest: (sel) => (sel === '[data-bolsa-rm]' ? { dataset: { bolsaRm: `${i}:${j}` } } : null) } }));
        add('bolsaRm', [id, i, j], { ...resumoBolsas(), mudou: m2 });
      }
    }
  }


  // ----- o enquadramento da foto do jogador (R31) -----
  // `enqDe` e o `enquadraFoto` como estão na fonte; a barra de zoom e o
  // "reenquadrar" são os ouvintes de verdade, com um alvo falso.
  const enqs = [undefined, {}, { z: 1 }, { z: 2 }, { z: 4 }, { z: 5 }, { z: 1e9 }, { z: 0.5 }, { z: 0 }, { z: -2 }, { z: '2.5' },
    { z: '2,5' }, { z: '3' }, { z: ' 3 ' }, { z: '' }, { z: 'abc' }, { z: null }, { z: true }, { z: false }, { z: [3] }, { z: [1, 2] },
    { z: {} }, 'texto', 5, null, [], [2]];
  for (const enq of enqs) add('enqDe', [enq === undefined ? {} : { enq }], hook.enqDe(enq === undefined ? {} : { enq }));
  add('enqDe', [null], hook.enqDe(undefined));
  const desloc = [-2, -1, -0.5, 0, 0.5, 1, 2, '0.3', '-0.3', 'x', null, true, 1e9];
  for (const px of desloc) for (const py of desloc) {
    const p = { enq: { z: 2, px, py } };
    add('enqDe', [p], hook.enqDe(p));
  }

  const fotoSlider = { ars: achaOuvinte('#eq-arsenal', 'input', 'data-enq-z'), arm: achaOuvinte('#eq-armaduras', 'input', 'data-enq-z') };
  const fotoReset = { ars: achaOuvinte('#eq-arsenal', 'click', 'data-enq-reset'), arm: achaOuvinte('#eq-armaduras', 'click', 'data-enq-reset') };
  const pecaDaFoto = (grupo) => (grupo === 'arm' ? hook.getS().equip.armaduras[0] : hook.getS().arsenal[0]);
  const resumoFoto = (grupo) => { const p = pecaDaFoto(grupo); return { chaves: Object.keys(JSON.parse(JSON.stringify(p))), enq: p.enq ?? null }; };
  const enqsAntes = [undefined, { z: 2, px: 0.4, py: -0.2 }, { z: 4, px: 1, py: 1 }, { z: 1.5 }, { z: 1, px: 0.5, py: 0.5 }];
  for (const grupo of ['ars', 'arm']) {
    for (const antes of enqsAntes) {
      const prepara = () => { abrir('equip-misto'); const p = pecaDaFoto(grupo); if (antes === undefined) p.enq = undefined; else p.enq = structuredClone(antes); return `${grupo}:${p.uid}`; };
      for (const texto of ['100', '105', '150', '250', '400', '500', '1000', '50', '0', '', '-100', ' 300 ', '3e2', '0x1F4']) {
        const chave = prepara();
        const m = mudou(() => fotoSlider[grupo]({ target: { closest: (sel) => (sel === 'input[data-enq-z]' ? { dataset: { enqZ: chave }, value: texto } : null) } }));
        add('fotoZoom', ['equip-misto', grupo, antes ?? null, texto], { ...resumoFoto(grupo), mudou: m });
      }
      const chave = prepara();
      const m = mudou(() => fotoReset[grupo]({ target: { closest: (sel) => (sel === '[data-enq-reset]' ? { dataset: { enqReset: chave } } : null) } }));
      add('fotoReset', ['equip-misto', grupo, antes ?? null], { ...resumoFoto(grupo), mudou: m });
    }
    // uma chave que não é de nenhuma peça não muda nada
    abrir('equip-misto');
    const m = mudou(() => fotoSlider[grupo]({ target: { closest: (sel) => (sel === 'input[data-enq-z]' ? { dataset: { enqZ: `${grupo}:nao-existe` }, value: '300' } : null) } }));
    add('fotoZoom', ['equip-misto', grupo, 'sem-peca', '300'], { ...resumoFoto(grupo), mudou: m });
  }

  // onde a foto fica no quadro: o `enquadraFoto` com uma imagem e um quadro de mentira
  const fotoNoQuadro = (enq, nw, nh, cw, ch) => {
    abrir('equip-misto');
    const p = hook.getS().arsenal[0];
    if (enq === undefined) delete p.enq; else p.enq = structuredClone(enq);
    const estilos = {};
    let desloca = null;
    const img = {
      dataset: { eqFoto: `ars:${p.uid}` }, naturalWidth: nw, naturalHeight: nh,
      style: { setProperty: (k, v) => { estilos[k] = v; } },
      parentElement: { getBoundingClientRect: () => ({ width: cw, height: ch }), classList: { toggle: (c, on) => { desloca = on; } } },
    };
    const lim = hook.enquadraFoto(img);
    const px = (s) => (s === undefined ? null : Number(String(s).replace('px', '')));
    return { z: Number(estilos['--z']), tx: px(estilos['--tx']), ty: px(estilos['--ty']), desloca, lim: lim ? { maxX: lim.maxX, maxY: lim.maxY } : null };
  };
  const naturais = [[800, 600], [600, 800], [100, 100], [1920, 1080], [0, 600], [800, 0], [50, 400]];
  const quadros = [[200, 150], [150, 150], [100, 200], [0, 100], [300, 100]];
  const enqsFoto = [undefined, { z: 1 }, { z: 2, px: 0.5, py: -0.5 }, { z: 4, px: -1, py: 1 }, { z: 1.5, px: 0.3, py: 0.7 }, { z: 3 }, { z: 1, px: -1, py: -1 }];
  for (const enq of enqsFoto) for (const [nw, nh] of naturais) for (const [cw, ch] of quadros) {
    add('fotoNoQuadro', [enq ?? null, nw, nh, cw, ch], fotoNoQuadro(enq, nw, nh, cw, ch));
  }


  // ----- o painel de combate e o dos conjuntos, em dados -----
  // As funções da fonte escrevem HTML; as partes do `renderCombate` e do
  // `linhaPGR` saem pelos remendos de uma linha, e o resto vem do HTML.
  add('MODO_NOME', [], motor.MODO_NOME);
  add('MODO_ORDEM', [], motor.MODO_ORDEM);
  add('SOAK_CATS', [], motor.SOAK_CATS);
  const nDe = (t) => { const n = Number(String(t).replace('−', '-')); return Number.isFinite(n) ? n : String(t); };
  const spans = (h) => [...String(h).matchAll(/<span class="eq-n[^"]*"><b>([^<]*)<\/b>([\s\S]*?)<\/span>/g)].map((m) => ({ rot: m[1], val: m[2] }));
  const pega = (lista, rot) => lista.find((x) => x.rot === rot)?.val;
  for (const w of equip.ARMAS) {
    const sp = spans(hook.statsBlocos(w));
    const ult = sp[3];
    add('blocosArma', [w.id], {
      veloc: nDe(pega(sp, 'Veloc.')), acerto: nDe(pega(sp, 'Acerto')), dano: pega(sp, 'Dano'),
      ultimo: { rot: ult.rot, valor: nDe(String(ult.val).replace(' m', '')) },
    });
  }
  for (const s of equip.ESCUDOS) {
    const sp = spans(hook.statsBlocosEscudo(s));
    const pr = pega(sp, 'Projétil');
    add('blocosEscudo', [s.id], {
      defesa: nDe(pega(sp, 'Defesa')), penalidade: nDe(pega(sp, 'Penalid.')),
      projetil: pr === undefined ? null : { bonus: pr === 'hábil' ? 0 : nDe(pr.replace('hábil +', '')) },
    });
  }
  for (const a of equip.ARMADURAS) {
    const sp = spans(hook.statsBlocosArmadura(a));
    const perf = String(pega(sp, 'Perf'));
    add('blocosArmadura', [a.id], {
      imp: nDe(pega(sp, 'Imp')), cor: nDe(pega(sp, 'Cor')), perf: nDe(perf.replace(/<i>.*$/, '')),
      nivel: nDe((/<i>N([^<]*)<\/i>/.exec(perf) ?? [])[1]), pen: nDe(pega(sp, 'Pen')),
    });
  }
  const opcoes = hook.optsItens('', true);
  const grupos = opcoes.split('</optgroup>');
  const lerOpcoes = (g) => [...g.matchAll(/<option value="([^"]*)"[^>]*>([\s\S]*?)<\/option>/g)].map((m) => ({ value: m[1], rotulo: m[2] }));
  add('opcoesDeItens', [], { armas: lerOpcoes(grupos[0]), escudos: lerOpcoes(grupos[1]) });

  // o painel: cada arma sozinha, com cada escudo e como segunda arma
  const painel = (id, habil, inabil) => {
    abrir(id);
    globalThis.__uids = [];
    const usa = (mao, valor) => {
      globalThis.__uids = [];
      onConjChange({ target: { closest: (sel) => (sel === 'select[data-conj-sel]' ? { dataset: { conjSel: `0:${mao}` }, value: valor } : null) } });
      return globalThis.__uids[0] ?? '';
    };
    const u1 = habil ? usa('habil', habil) : '';
    const u2 = inabil ? usa('inabil', inabil) : '';
    globalThis.__combate = null; globalThis.__pgr = null;
    hook.renderCombate();
    const c = hook.calcConj(hook.conjAtivo());
    const h = hook.statsConj(c, !!hook.it2H(c.habil));
    const m = /<b>Acerto<\/b> ([\s\S]*?) · <b>Dano<\/b> ([\s\S]*?) · <b>Defesa<\/b> ([^ <]+)/.exec(h);
    return { args: [id, habil ?? null, inabil ?? null, u1, u2], combate: structuredClone(globalThis.__combate), pgr: structuredClone(globalThis.__pgr),
      conjunto: { acerto: m[1], dano: m[2], defesa: m[3], trava: h.includes('2 mãos: inábil travada'), reqForca: /sem a Força (\d+)/.test(h) ? Number(/sem a Força (\d+)/.exec(h)[1]) : null } };
  };
  const painelCase = (id, habil, inabil) => {
    const r = painel(id, habil, inabil);
    add('painelDeCombate', r.args, { combate: r.combate, pgr: r.pgr });
    add('resumoDoConjunto', r.args, r.conjunto);
  };
  for (const id of ['equip-vazio', 'equip-misto', 'equip-segundo-em-uso', 'equip-ajustado', 'equip-sobras', 'equip-zero', 'equip-mao-sem-nome', 'equip-mao-nome-vazio', 'equip-mao-nome-nulo', 'equip-mao-nome-zero', 'equip-mao-nome-falso', 'equip-escudo-nome-nulo']) painelCase(id, null, null);
  for (const w of equip.ARMAS) painelCase('equip-vazio', `a:${w.id}`, null);
  for (const s of equip.ESCUDOS.filter((x) => x.id !== 'nenhum')) {
    for (const w of equip.ARMAS.filter((_, i) => i % 4 === 0)) painelCase('equip-misto', `a:${w.id}`, `e:${s.id}`);
  }
  for (const w of equip.ARMAS.filter((x) => x.maos === 1)) painelCase('equip-misto', `a:${w1h}`, `a:${w.id}`);
  for (const w of equip.ARMAS.filter((x) => x.maos === 2).slice(0, 8)) painelCase('equip-misto', `a:${w.id}`, `e:${escudoA}`);
  // dois escudos (um que bloqueia o projétil rápido e outro que não), nas duas mãos
  for (const [x, y] of [['broquel', 'redondo'], ['redondo', 'broquel'], ['redondo', 'paves'], ['broquel', 'targe']]) painelCase('equip-misto', `e:${x}`, `e:${y}`);
  painelCase('equip-misto', 'c', null);
  painelCase('equip-misto', 'c', 'ce');
  painelCase('equip-misto', `a:${w1h}`, 'c');

  // as especialidades: o modal, uma operação por caso, sobre a lista dada
  const listas = [null, [], [{ s: 'a', v: 1 }], [{ s: 'a', v: 2 }, { s: 'b', v: 0 }], [{ s: 'a', v: 1 }, { s: 'b', v: 1 }, { s: 'c', v: 1 }]];
  const ops = [['abrir'], ['quad', 0, 1], ['quad', 0, 2], ['quad', 0, 3], ['quad', 1, 1], ['nome', 0, 'novo'], ['tirar', 0], ['tirar', 1], ['mais'], ['fechar']];
  for (const [scope, kind] of [['p', 'skill'], ['s', 'skill2']]) {
    const chave = scope === 'p' ? 'briga' : Object.keys(E.skills2)[1];
    for (const nivel of [0, 1, 2, 4, 6]) {
      for (const lista of listas) {
        for (const op of ops) {
          abrir('meio-humano');
          const S = hook.getS();
          (scope === 'p' ? S.skills : S.skills2)[chave] = nivel;
          if (lista === null) delete (scope === 'p' ? S.spec : S.spec2)[chave]; else (scope === 'p' ? S.spec : S.spec2)[chave] = structuredClone(lista);
          let aberto = null;
          // o modal só existe aberto: toda operação, menos abrir e fechar, vem depois de abrir
          const preabre = op[0] !== 'abrir' && op[0] !== 'fechar';
          const cap = Math.floor(nivel / 2);
          if (preabre && cap <= 0) continue;
          if (preabre) {
            const tam = lista === null ? 1 : Math.max(1, lista.length);
            if ((op[0] === 'quad' || op[0] === 'nome' || op[0] === 'tirar') && op[1] >= tam) continue;
          }
          const m = mudou(() => {
            if (preabre) hook.espAbrir(scope, chave);
            if (op[0] === 'abrir') aberto = hook.espAbrir(scope, chave);
            else if (op[0] === 'quad') hook.espQuad(scope, chave, op[1], op[2]);
            else if (op[0] === 'nome') hook.espNome(scope, chave, op[1], op[2]);
            else if (op[0] === 'tirar') hook.espTirar(scope, chave, op[1]);
            else if (op[0] === 'mais') hook.espMais(scope, chave);
            else hook.espFechar(scope, chave);
          });
          const S2 = hook.getS();
          add('especialidade', ['meio-humano', scope, chave, nivel, lista, op], { lista: (scope === 'p' ? S2.spec : S2.spec2)[chave] ?? null, aberto, mudou: m });
        }
      }
    }
  }


  // ----- Artes e Efeitos, em dados -----
  // As funções da fonte escrevem HTML; daqui saem os dados que o Rust devolve em
  // estrutura (os níveis, o cartão, o cartão de hover, os grupos).
  const ARTES = hook.arteD(), EFEITOS = hook.efeitoD();
  const tira = (s) => String(s).replace(/<[^>]+>/g, '');
  const formasDe = (s) => [...String(s).matchAll(/data-formas="([^"]+)"/g)].map((m) => m[1]);
  const parsePars = (h) => ({ texto: tira(h), formas: formasDe(h) });
  const linhasDe = (h) => [...String(h).matchAll(/<div class="fxline( hi)?">([^ ]+) · <b>([\s\S]*?)<\/b>: ([\s\S]*?)<\/div>/g)]
    .map((m) => ({ nivel: Number(m[2]), nome: m[3], efeito: m[4], alcancado: !!m[1] }));
  const titulo = (h) => { const m = /<span class="ficha-pop-tit">([\s\S]*?)<small>([\s\S]*?)<\/small><\/span>/.exec(h); return { titulo: m[1], rotulo: m[2] }; };
  const cartao = (h) => ({
    comprado: /class="ef-card on"/.test(h),
    nome: /<span class="ef-c-nm"[^>]*>([\s\S]*?)<\/span>/.exec(h)[1],
    nivel: Number(/<span class="ef-i-nv"[^>]*>([^<]*)<\/span>/.exec(h)[1]),
    xp: Number(/<span class="ef-c-xp">([^ ]*) XP<\/span>/.exec(h)[1]),
    tambem: (/<div class="ef-c-ar">também em ([\s\S]*?)<\/div>/.exec(h)?.[1] ?? '').split(' · ').filter(Boolean),
    texto: /<div class="ef-c-tx">([\s\S]*?)<\/div>/.exec(h)[1],
    parametros: parsePars(/<div class="ef-c-par muted">([\s\S]*?)<\/div>/.exec(h)[1]),
  });
  const cartaoHover = (h) => ({
    ...titulo(h),
    texto: /<div class="ef-pop-tx">([\s\S]*?)<\/div>/.exec(h)[1],
    sabores: [...h.matchAll(/<div class="ef-pop-sab"><b>([\s\S]*?):<\/b> ([\s\S]*?)<\/div>/g)].map((m) => ({ arte: m[1], texto: m[2] })),
    parametros: [...h.matchAll(/<div class="ef-pop-p"><b>([\s\S]*?):<\/b> ([\s\S]*?)<\/div>/g)].map((m) => {
      const q = /^([\s\S]*?)(?:<small>([\s\S]*?)<\/small>)?$/.exec(m[2]);
      return { nome: tira(m[1]), forma: formasDe(m[1])[0] ?? null, valor: q[1], nota: q[2] ?? null };
    }),
    notas: /<div class="ef-pop-nota muted">([\s\S]*?)<\/div>/.exec(h)?.[1] ?? null,
  });
  const corpo = (h) => {
    const vazio = /<div class="ef-vazio muted">([\s\S]*?)<\/div>/.exec(h);
    if (vazio) return { vazio: vazio[1] };
    return { grupos: [...h.matchAll(/data-eftog="([^"]+)"[\s\S]*?<span class="ef-g-nm">([\s\S]*?)<\/span>\s*<span class="ef-g-conta">([\s\S]*?)<\/span>/g)]
      .map((m) => ({ arte: m[1], nome: m[2], conta: m[3] })) };
  };

  for (const x of [{ id: 'fogo' }, { id: { id: 'agua' } }, { id: null }, { id: 3 }, { id: 'a b' }]) add('idRef', [x.id], hook.idRef(x.id) ?? null);
  for (const a of ARTES) add('nomeArte', [a.id], hook.nomeArte(a.id));
  add('nomeArte', ['nao-existe'], hook.nomeArte('nao-existe'));
  const nomesPar = [...new Set(EFEITOS.flatMap((e) => e.parametros.map((p) => p.nome)).concat(['Volume', 'volume (m³)', 'Área', 'area', 'Alcance', '']))];
  for (const n of nomesPar) add('rotPar', [n], parsePars(hook.rotPar(n)));
  for (const e of EFEITOS) add('parCurto', [e.id], parsePars(hook.parCurto(e)));

  // os estados com as Artes todas no mesmo nível, e metade dos Efeitos comprados
  for (let n = 0; n <= 6; n++) {
    const prepare = () => {
      hook.fresh();
      const st = hook.getS();
      ARTES.forEach((a) => { st.arte[a.id] = n; });
      EFEITOS.forEach((e, i) => { if (i % 2 === 0) st.efeito[e.id] = true; });
    };
    prepare();
    inputs.push({ id: `artes-${n}`, s: pick(hook.getS()), chosen: hook.massaEscolhida(), prepare });
  }
  for (const x of inputs) {
    hook.setS(structuredClone(x.s));
    for (const so of [false, true]) {
      hook.setEF({ soComprados: so });
      add('gruposEfeito', [x.id, so], hook.gruposEfeito().map((g) => ({ arte: g.arte.id, itens: g.itens.map((e) => e.id) })));
      add('corpoEfeitos', [x.id, so], corpo(hook.corpoEfeitos()));
    }
    hook.setEF({ soComprados: false });
  }
  const comNiveis = inputs.filter((x) => x.id.startsWith('compras-') || x.id.startsWith('artes-') || x.id === 'meio-humano');
  for (const x of comNiveis) {
    hook.setS(structuredClone(x.s));
    for (const a of ARTES) {
      const lvl = hook.getS().arte[a.id] || 0;
      add('arteFx', [x.id, a.id], linhasDe(hook.arteFx(a, lvl)));
      add('artePrint', [x.id, a.id], linhasDe(hook.artePrint(a, lvl)));
      add('conteudoArtePop', [x.id, a.id], { ...titulo(hook.conteudoArtePop(a)), linhas: linhasDe(hook.conteudoArtePop(a)) });
    }
  }
  const comEfeitos = inputs.filter((x) => ['compras-0', 'compras-3', 'artes-2', 'artes-6'].includes(x.id));
  for (const x of comEfeitos) {
    hook.setS(structuredClone(x.s));
    for (const e of EFEITOS) {
      add('artesDe', [x.id, e.id], hook.artesDe(e).map((a) => hook.idRef(a.id)));
      add('conteudoEfeitoPop', [x.id, e.id], cartaoHover(hook.conteudoEfeitoPop(e)));
      for (const a of e.artes) add('cardEfeito', [x.id, e.id, hook.idRef(a.id)], cartao(hook.cardEfeito(e, hook.idRef(a.id))));
    }
  }

  // os balões dos Derivados: o `renderDerived` de cada ficha inteira, com a ficha (o
  // estado depois do `prepare`) e, por linha, o rótulo, o valor e a frase do `data-calc`
  // (sem o escape do HTML). Vão para `derived-terms.json`, e nenhum caso novo entra aqui. No fim da função: cada `prepare` gasta os identificadores novos, e os casos de antes não podem mudar.
  const unescape = (s) => s.replace(/&quot;/g, '"').replace(/&gt;/g, '>').replace(/&lt;/g, '<').replace(/&amp;/g, '&');
  const derivedPhrases = [];
  for (const x of inputs) {
    x.prepare();
    hook.renderDerived();
    const html = String(dom.elements.derived?.innerHTML ?? '');
    const rows = [...html.matchAll(/<div class="derv(?: derv-extra)?"><span class="dl">([^<]*)<\/span><span class="dv" data-calc="([^"]*)">([^<]*)<\/span><\/div>/g)]
      .map((r) => ({ label: r[1], value: r[3], calc: unescape(r[2]) }));
    derivedPhrases.push({ id: x.id, sheet: structuredClone(hook.getS()), rows });
  }

  return { inputs: Object.fromEntries([...inputs.map((x) => [x.id, { ficha: x.s, massaEscolhida: x.chosen }]),
    ...Object.entries(estados).map(([id, s]) => [id, { ficha: s, massaEscolhida: false }])]), cases, derivedPhrases };
}
