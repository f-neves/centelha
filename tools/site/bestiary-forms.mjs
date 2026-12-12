// Gera `tools/site/bestiary-forms.json`: a troca de Forma de cada card do bestiário do site atual (o script do
// `BestaCard.astro`, fonte 05ec83bc), a 1280 e a 375 px. A P2 (`checkBestiaryForms`, em `hydration.mjs`) lê a página
// em Rust com o mesmo `READ_FORMS` e compara (tarefa 107).
//   BASE=/centelha-rpg/ node tools/site/bestiary-forms.mjs <dist do site atual>
//
// De cada card com o seletor "Forma", para cada opção (escolhida como a pessoa escolhe: o `value` e o `change`):
// o painel à vista, o texto dele e se os botões de Poderes e de Habilidades ficam à vista. No fim volta à primeira
// opção, depois de o auto-link do glossário marcar a página inteira (o servidor segura o `ref-index.json` até as fichas
// estarem montadas, e a leitura espera o `a.ref`; sem tempo de espera). O texto é só o dos painéis à vista: o resto do card (a arte, o selo) já está no `bestiary-top.json`.
import { writeFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { detectBase, launch, serve } from './cdp.mjs';
import { fonteDoDist } from './fonte.mjs';

/** As duas larguras da prova. */
export const FORM_WIDTHS = [
  { width: 1280, height: 900, deviceScaleFactor: 1, mobile: false },
  { width: 375, height: 812, deviceScaleFactor: 1, mobile: true },
];

/** A página com todas as fichas montadas, no site atual e aqui. */
export const FORMS_READY = "!document.querySelector('template.besta-adiada') && !!document.querySelector('.bf-count')?.textContent";

/** Cada opção de cada seletor: `{ id: [[valor, rótulo, painéis à vista, texto, botões à vista], ...] }`. */
export const READ_FORMS = `(async () => {
  const res = {};
  const st = document.createElement('style');
  st.textContent = '.besta{content-visibility:visible !important}';
  document.head.append(st);
  const shown = (e) => !e.hidden && getComputedStyle(e).display !== 'none';
  const text = (s) => s.replace(/[ \\t]+/g, ' ').replace(/\\s*\\n\\s*/g, '\\n').trim();
  for (const sel of document.querySelectorAll('select.besta-forma-escolha')) {
    const card = sel.closest('.besta');
    res[card.id] = [];
    for (const opt of [...sel.options]) {
      sel.value = opt.value;
      sel.dispatchEvent(new Event('change', { bubbles: true }));
      await new Promise((ok) => requestAnimationFrame(() => requestAnimationFrame(ok)));
      const panels = [...card.querySelectorAll('[data-forma-painel]')].filter(shown);
      const buttons = [...card.querySelectorAll('.besta-mech, .besta-treino')].map((b) => b.className.includes('besta-mech') ? 'mech:' + shown(b) : 'treino:' + shown(b));
      res[card.id].push([opt.value, opt.textContent.trim(), panels.map((e) => e.dataset.formaPainel), text(panels.map((e) => e.innerText).join('\\n')), buttons]);
    }
    sel.value = sel.options[0].value;
    sel.dispatchEvent(new Event('change', { bubbles: true }));
  }
  st.remove();
  return res;
})()`;

/** As diferenças entre duas leituras, uma linha por opção, no máximo `max`. */
export function diffForms(want, got, label, max = 20) {
  const out = [];
  const ids = (o) => Object.keys(o).sort().join(' ');
  if (ids(want) !== ids(got)) out.push(`${label}: os cards com Forma diferem (${ids(want)} lá; ${ids(got)} aqui)`);
  for (const [id, opts] of Object.entries(want)) {
    const mine = got[id] ?? [];
    // as opções que só existem aqui também contam: a mesma quantidade, na mesma ordem
    if (mine.length !== opts.length) out.push(`${label}: ${id}: ${mine.length} formas aqui (${mine.map((m) => m[0]).join(', ')}), e não ${opts.length} (${opts.map((o) => o[0]).join(', ')})`);
    opts.forEach((o, i) => {
      const m = mine[i];
      if (JSON.stringify(o) !== JSON.stringify(m)) {
        const what = !m ? 'falta a opção' : o[2].join() !== m[2].join() ? `painel ${JSON.stringify(m[2])}, e não ${JSON.stringify(o[2])}` : o[3] !== m[3] ? `texto ${JSON.stringify(m[3].slice(0, 160))}..., e não ${JSON.stringify(o[3].slice(0, 160))}...` : `botões ${JSON.stringify(m[4])}, e não ${JSON.stringify(o[4])}`;
        out.push(`${label}: ${id}, forma ${o[0]}: ${what}`);
      }
    });
  }
  return out.slice(0, max).concat(out.length > max ? [`... e mais ${out.length - max}`] : []);
}

if (process.argv[1] && resolve(process.argv[1]) === resolve(new URL(import.meta.url).pathname.replace(/^\/(\w:)/, '$1'))) {
  const [dist] = process.argv.slice(2);
  if (!dist) throw new Error('uso: node tools/site/bestiary-forms.mjs <dist do site atual>');
  const fonte = fonteDoDist(dist);
  const base = process.env.BASE || detectBase(resolve(dist));
  // O auto-link do glossário (`Referencias.astro`) roda uma vez só, quando o `ref-index.json` chega, e marca só as
  // fichas que já estão montadas: as adiadas montam em fatias, no idle, e a ordem entre as duas coisas muda de uma
  // rodada para outra (a leitura do marid a 375 px saiu sem o link uma vez). Por isso o servidor segura o
  // `ref-index.json` até todas as fichas estarem montadas (o estado, `FORMS_READY`), e só então solta: o auto-link
  // roda sobre a página inteira, sempre, e a leitura espera o resultado dele (um `a.ref` na página), não um tempo.
  const hold = { path: 'ref-index.json', gate: null };
  const server = await serve(resolve(dist), base, { hold });
  const browser = await launch();
  const widths = {};
  try {
    for (const metrics of FORM_WIDTHS) {
      // numa janela própria: numa aba de fundo o requestAnimationFrame para, e as fichas adiadas não montam
      const page = await browser.newPage({ newWindow: true });
      await page.send('Page.enable');
      await page.send('Emulation.setDeviceMetricsOverride', metrics);
      let release;
      hold.gate = new Promise((ok) => { release = ok; });
      await page.goto(`${server.origin}${base}bestiario/`);
      await page.waitFor(FORMS_READY, 90000);
      release();
      // o auto-link é uma passada só, síncrona: com um `a.ref` na página, ela acabou
      await page.waitFor("!!document.querySelector('main a.ref')", 90000);
      widths[metrics.width] = await page.eval(READ_FORMS);
      await page.close?.();
    }
  } finally {
    await browser.close();
    await server.close();
  }
  if (JSON.stringify(widths[1280]) !== JSON.stringify(widths[375])) console.log('aviso: a leitura muda com a largura');
  const combos = Object.values(widths[1280]).reduce((s, l) => s + l.length, 0);
  writeFileSync('tools/site/bestiary-forms.json', JSON.stringify({
    note: 'A troca de Forma do bestiário do site atual (o script do BestaCard.astro), a 1280 e a 375 px: de cada card com o seletor, cada opção escolhida com value e change, os painéis à vista, o texto deles e os botões de Poderes e Habilidades. Gerado por tools/site/bestiary-forms.mjs a partir do dist do site atual.',
    fonte,
    cards: Object.keys(widths[1280]).length,
    combos,
    widths,
  }) + '\n');
  console.log(`${Object.keys(widths[1280]).length} cards, ${combos} combinações`);
}
