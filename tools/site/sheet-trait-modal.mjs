// Gera `tools/site/sheet-trait-modal.json`: o que o modal do traço da ficha do
// site atual mostra (o `openTraitModal` de `src/lib/ficha-engine.ts`, aberto
// pelo clique no nome da linha), num traço de cada tipo, lido da página no
// navegador. A P2 (`checkSheetTraitModal`, em `hydration.mjs`) compara o modal
// da ficha em Rust com este arquivo.
//   node tools/site/sheet-trait-modal.mjs <dist do site atual>   (BASE no ambiente)
import { readFileSync, writeFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { detectBase, launch, serve } from './cdp.mjs';
import { fonteDoDist } from './fonte.mjs';

export function traitReference() {
  const read = (file) => JSON.parse(readFileSync(new URL(file, import.meta.url), 'utf8'));
  const ref = read('./sheet-trait-modal.json');
  for (const { question, kind, key, level, before, after } of read('../parity/approved-changes.json').traits) {
    const modal = ref.traits.find((t) => t.kind === kind && t.key === key)?.modal;
    const row = level === undefined ? modal : modal?.niveis.find(([n]) => n === level);
    const field = level === undefined ? 'descricao' : 2;
    if (row?.[field] !== before) throw new Error(`Modal do traço ${key ?? kind}: falta o texto original da decisão ${question}`);
    row[field] = after;
  }
  return ref;
}

// Os traços: o `data-kind` e o `data-key` da régua da linha, e o nome a
// digitar na Secundária livre. O Antecedente Nomeado é criado antes (o
// primeiro botão de criar instância).
export const TRAITS = [
  { label: 'Atributo', kind: 'attr', key: 'forca' },
  { label: 'Habilidade', kind: 'skill', key: 'armas' },
  { label: 'Secundária do catálogo', kind: 'skill2', key: 'equilibrio' },
  { label: 'Secundária livre com nome', kind: 'skill2', key: 'livre-1', typed: 'Navegar <b>às</b> estrelas' },
  { label: 'Secundária livre vazia', kind: 'skill2', key: 'livre-2' },
  { label: 'Virtude', kind: 'virtue', key: 'compaixao' },
  { label: 'Centelha', kind: 'centelha' },
  { label: 'Força de Vontade', kind: 'willpower' },
  { label: 'Aparência', kind: 'aparencia' },
  { label: 'Antecedente', kind: 'ante', key: 'recursos' },
  { label: 'Antecedente Nomeado', kind: 'anten' },
];

/** O seletor da régua de um traço. */
export const dotsSelector = (t) => `.dots[data-kind="${t.kind}"]${t.key ? `[data-key="${t.key}"]` : ''}`;

/** Lê o diálogo aberto: tipo, nome, descrição, níveis e endereço. */
export const READ_MODAL = `(() => {
  const m = document.querySelector('.ref-modal');
  if (!m || !m.open) return null;
  const b = m.querySelector('.ref-modal-body');
  const t = (s) => b.querySelector(s)?.textContent ?? null;
  return {
    tipo: t('.rm-head .ref-tipo'), nome: t('.rm-head b'), descricao: t('.rm-desc'),
    niveis: [...b.querySelectorAll('.rm-lv')].map((l) => [l.querySelector('.rm-n')?.textContent, l.querySelector('span:not(.rm-n) > b')?.textContent ?? '', l.children[1]?.textContent ?? '']),
    url: b.querySelector('.rm-go')?.getAttribute('href') ?? null,
  };
})()`;

/** Prepara a página: digita o nome da livre e cria a instância do Nomeado. */
export const PREPARE = `(() => {
  const free = document.querySelector('.dots[data-kind="skill2"][data-key="livre-1"]')?.closest('.trow')?.querySelector('.nm input');
  if (free) { free.value = ${JSON.stringify(TRAITS.find((t) => t.typed).typed)}; free.dispatchEvent(new Event('input', { bubbles: true })); }
  if (!document.querySelector('.dots[data-kind="anten"]')) document.querySelector('[data-ante-add]')?.click();
  return true;
})()`;

/** O nome digitado no Nomeado, depois de a instância existir: o modal mostra
 * o do catálogo mesmo assim (só a livre usa o nome digitado). */
export const NOMEADO_TYPED = 'Velho Corvo';
export const NAME_NOMEADO = `(() => {
  const i = document.querySelector('.dots[data-kind="anten"]')?.closest('.trow')?.querySelector('.nm input');
  if (!i) return false;
  i.value = ${JSON.stringify(NOMEADO_TYPED)}; i.dispatchEvent(new Event('input', { bubbles: true }));
  return true;
})()`;

/** Abre o modal pelo nome (o clique cai no próprio `.nm`, fora da marca). */
export const clickName = (t) => `(() => {
  const m = document.querySelector('.ref-modal'); if (m?.open) m.close();
  const nm = document.querySelector(${JSON.stringify(dotsSelector(t))})?.closest('.trow')?.querySelector('.nm');
  if (!nm) return false;
  nm.click();
  return true;
})()`;

if (process.argv[1] && resolve(process.argv[1]) === resolve(new URL(import.meta.url).pathname.replace(/^\/(\w:)/, '$1'))) {
  const [dist] = process.argv.slice(2);
  if (!dist) throw new Error('uso: node tools/site/sheet-trait-modal.mjs <dist do site atual>');
  const fonte = fonteDoDist(dist);
  const base = process.env.BASE || detectBase(resolve(dist));
  const server = await serve(resolve(dist), base);
  const browser = await launch();
  const page = await browser.newPage();
  await page.send('Page.enable');
  await page.send('Emulation.setDeviceMetricsOverride', { width: 1280, height: 900, deviceScaleFactor: 1, mobile: false });
  await page.goto(`${server.origin}${base}ficha/`);
  await page.eval("(() => { localStorage.removeItem('centelha:ficha'); return true; })()");
  await page.goto(`${server.origin}${base}ficha/`);
  await page.waitFor("document.querySelectorAll('#skills .trow').length > 0 && typeof window.refModal === 'function'", 30000);
  await page.eval(PREPARE);
  await page.waitFor("!!document.querySelector('.dots[data-kind=\"anten\"]')", 10000);
  if (!(await page.eval(NAME_NOMEADO))) throw new Error('sem o campo do nome do Nomeado');
  const out = [];
  for (const t of TRAITS) {
    if (!(await page.eval(clickName(t)))) throw new Error(`sem a linha de ${t.label}`);
    await page.waitFor("document.querySelector('.ref-modal')?.open === true", 5000);
    out.push({ ...t, modal: await page.eval(READ_MODAL) });
  }
  await browser.close();
  await server.close();
  writeFileSync('tools/site/sheet-trait-modal.json', JSON.stringify({
    note: 'O modal do traço da ficha do site atual (openTraitModal de src/lib/ficha-engine.ts), aberto pelo nome, num traço de cada tipo, com um nome digitado na livre-1 e outro no Nomeado. Gerado por tools/site/sheet-trait-modal.mjs a partir do dist do site atual; os endereços estão com a base dele.',
    fonte,
    base,
    traits: out,
  }, null, 1) + '\n');
  console.log(out.map((t) => `${t.label}: ${t.modal?.tipo} ${t.modal?.nome} (${t.modal?.niveis.length} níveis)`).join('\n'));
}
