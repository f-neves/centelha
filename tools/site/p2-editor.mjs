// O editor dos mapas do Mestre na Prova 2 (`mesa/mapas?id=<mesa>&desenho=<mapa>`, ADR 0023). Quem chama é o `p2-mapas.mjs`.
//
//   desenhar   uma sala com porta pelo ponteiro, o quadro da porta, o teclado, desfazer; salvar com Ctrl+S e reabrir igual;
//   o teto     o que a sala propõe, mudar, o erro do piso que chega a ele, o aviso do muro mais alto e desfazer;
//   alturas    nível, rampa, beira e porta secreta, e o mapa como o grupo o recebe;
//   objetos    pôr, girar antes e depois, trocar o tipo e a medida, mover, copiar e apagar;
//   o banco    a resposta perdida se pede de novo antes do texto novo; outra aba não se grava por cima, e dá para guardar como
//              outro mapa; a sessão vencida e o mapa apagado deixam o desenho na tela;
//   sair       com mudança por salvar, o navegador pergunta; sem mudança, não;
//   de outra versão   abre só para ver, e nada se salva;
//   o combate  salva antes, e o texto que o jogador recebe não traz o nome do mapa;
//   o tamanho  um mapa de 100 m com 2.000 muros e 200 aberturas: o tempo de um quadro com a sala toda sendo arrastada.
import { writeFileSync } from 'node:fs';
import { join } from 'node:path';

/** Um mapa de 100 × 100 m: 2.000 muros de 2 m, 200 deles com porta. */
function huge() {
  const walls = [];
  for (let y = 0; y < 50; y++) {
    for (let x = 0; x < 40; x++) {
      const [ax, ay] = [x * 250 + 20, y * 200 + 100];
      const gaps = (x + y * 40) % 10 ? [] : [{ em: 50, largura: 100, tipo: 'porta', estado: 'fechada', secreta: false, quem_abre: 'todos', material: 'tabuas', trancada: false, chave: false }];
      walls.push({ de: [ax, ay], ate: [ax + 200, ay], espessura: 20, tapa: true, aberturas: gaps });
    }
  }
  const floor = { tipo: 'piso', pontos: [[0, 0], [10000, 0], [10000, 10000], [0, 10000]] };
  return JSON.stringify({ desenho: 1, largura: 10000, altura: 10000, regioes: [floor], muros: walls, beiras: [], objetos: [] });
}

/** `bank` é o banco de mentira do `p2-mapas.mjs`: as linhas, as falhas a dar e os pedidos. */
export async function checkEditor({ ctx, open, ev, ready, dialogOpen, press, problem, bank, master }) {
  const { rows, fail, bodies } = bank;
  const d1 = rows().find((r) => r.nome === 'Campo');
  const at = (id) => `mesa/mapas?id=${master}&desenho=${id}`;
  const saves = () => bodies('grid_salvar_desenho');
  const load = async (id) => {
    const { page } = await open(at(id));
    await ready(page);
    await page.waitFor("!!document.getElementById('mapa-tela')?.dataset.vista", 15000).catch(() => problem('o editor não abriu'));
    return page;
  };
  const page = await load(d1.id);

  const frame = (p) => p.eval('new Promise((ok) => requestAnimationFrame(() => requestAnimationFrame(() => ok(true))))');
  const where = (p, x, y) => ev(p, `(() => { const c = document.getElementById('mapa-tela'); const r = c.getBoundingClientRect(); const [s, ox, oy] = c.dataset.vista.split(' ').map(Number); return { x: r.left + c.clientLeft + ${x} * s + ox, y: r.top + c.clientTop + ${y} * s + oy }; })()`);
  const mouse = async (p, type, x, y, more = {}) => p.send('Input.dispatchMouseEvent', { type, ...(await where(p, x, y)), button: 'left', clickCount: 1, ...more });
  const drag = async (p, a, b) => { await mouse(p, 'mouseMoved', ...a); await mouse(p, 'mousePressed', ...a); await mouse(p, 'mouseMoved', ...b); await mouse(p, 'mouseReleased', ...b); await frame(p); };
  const click = async (p, ...a) => { await mouse(p, 'mouseMoved', ...a); await mouse(p, 'mousePressed', ...a); await mouse(p, 'mouseReleased', ...a); await frame(p); };
  const key = async (p, k, modifiers = 0) => { for (const type of ['rawKeyDown', 'keyUp']) await p.send('Input.dispatchKeyEvent', { type, key: k, code: k.length === 1 ? `Key${k.toUpperCase()}` : k, modifiers }); await frame(p); };
  const tool = async (p, t) => { await press(p, `[data-ferramenta="${t}"]`); await frame(p); };
  const act = async (p, a) => { await press(p, `#mapa-editor [data-faz="${a}"]`); await frame(p); };
  const set = async (p, field, value) => {
    await ev(p, `(() => { const f = document.querySelector('[data-campo="${field}"]'); if (f.type === 'checkbox') f.checked = ${JSON.stringify(value)}; else f.value = ${JSON.stringify(value)}; f.dispatchEvent(new Event('change', { bubbles: true })); })()`);
    await frame(p);
  };
  const said = (p) => ev(p, "document.getElementById('mapa-fala').textContent");
  const says = async (p, want) => { if (!(await p.waitFor(`document.getElementById('mapa-fala').textContent === ${JSON.stringify(want)}`, 8000).then(() => true, () => false))) problem(`a fala do editor é ${JSON.stringify(await said(p))}, e não ${JSON.stringify(want)}`); };
  const title = (p) => ev(p, "document.querySelector('#mapa-quadro h3')?.textContent");
  const now = (id) => JSON.parse(rows().find((r) => r.id === id).texto);
  const shot = async (p, name) => { if (process.env.FOTOS) writeFileSync(join(process.env.FOTOS, `${name}.png`), Buffer.from((await p.send('Page.captureScreenshot', { format: 'png' })).data, 'base64')); };
  // o navegador pergunta ao sair só quando o `beforeunload` é recusado
  const asks = (p) => ev(p, "(() => { const e = new Event('beforeunload', { cancelable: true }); dispatchEvent(e); return e.defaultPrevented; })()");

  if (await ev(page, "document.getElementById('mapa-nome').textContent") !== 'Campo') problem('o editor não diz o nome do mapa');
  if (!(await ev(page, "document.getElementById('mapas-bloco').hidden && !document.getElementById('mapa-trabalho').hidden"))) problem('a lista não deu lugar ao editor');
  if (await asks(page)) problem('sem mudança, a página pergunta ao sair');

  // desenhar: a sala arrastada, a porta num clique, e o quadro dela
  await page.send('Emulation.setDeviceMetricsOverride', { width: 1280, height: 900, deviceScaleFactor: 1, mobile: false });
  await frame(page);
  await tool(page, 'sala');
  await drag(page, [500, 500], [900, 800]);
  if ((await title(page)) !== '5 partes escolhidas') problem(`depois da sala, o quadro diz ${await title(page)}`);
  // o teto que a sala propõe, mudado com ela toda ainda escolhida; o piso que sobe até ele é erro; desfeito, o teto escrito fica
  const ceiling = () => ev(page, "document.querySelector('[data-campo=\"teto\"]')?.value");
  const warned = () => ev(page, "document.getElementById('mapa-erros').textContent");
  if ((await ceiling()) !== '3') problem(`o teto da sala nova: ${await ceiling()}`);
  await set(page, 'teto', '2,5');
  await tool(page, 'escolher');
  await click(page, 700, 650);
  if ((await title(page)) !== 'Piso' || (await ceiling()) !== '2,5') problem(`o teto da sala: ${await title(page)}, ${await ceiling()}`);
  await shot(page, 'editor-teto');
  await set(page, 'forma', 'nivel');
  await set(page, 'altura', '2,5');
  if (!(await warned()).includes('O teto deste piso está na altura dele, ou abaixo.')) problem(`o piso na altura do teto: ${await warned()}`);
  await shot(page, 'editor-teto-erro');
  await key(page, 'z', 2);
  await key(page, 'z', 2);
  // o aviso não impede nada: o muro de 3 m debaixo do teto de 2,5
  await click(page, 900, 650);
  await set(page, 'topo', '3');
  if (!/já serve para um combate.*O topo deste muro passa do teto\./.test(await warned())) problem(`o muro acima do teto: ${await warned()}`);
  await shot(page, 'editor-teto-aviso');
  await key(page, 'z', 2);
  if (/teto/.test(await warned())) problem(`desfeito, o aviso do teto ficou: ${await warned()}`);
  await tool(page, 'porta');
  await click(page, 700, 500);
  if ((await title(page)) !== 'Porta') problem(`depois da porta, o quadro diz ${await title(page)}`);
  await click(page, 1500, 1200);
  await says(page, 'Clique num muro: a porta e a janela ficam nele.');
  await set(page, 'material', 'carvalho');
  await set(page, 'trancada', true);
  await shot(page, 'editor-1280');
  // um muro clique a clique, que o Esc termina, e que o teclado apaga e desfaz
  await tool(page, 'muro');
  await click(page, 1200, 300);
  await click(page, 1500, 300);
  await key(page, 'Escape');
  if ((await title(page)) !== 'Muro') problem(`depois do muro, o quadro diz ${await title(page)}`);
  await key(page, 'Delete');
  await key(page, 'z', 2);
  await key(page, 'z', 2);
  if (!(await asks(page))) problem('com mudança por salvar, a página não pergunta ao sair');
  if (saves().length) problem('o editor salvou sem ninguém pedir');
  await key(page, 's', 2);
  await says(page, 'Mapa salvo.');
  const kept = now(d1.id);
  const door = kept.muros[0]?.aberturas?.[0];
  if (kept.muros.length !== 4 || kept.regioes.length !== 1 || kept.regioes[0].teto !== 250 || door?.material !== 'carvalho' || door?.trancada !== true) problem(`o mapa salvo: ${JSON.stringify(kept).slice(0, 500)}`);
  if (await asks(page)) problem('depois de salvar, a página pergunta ao sair');

  // o campo escrito e ainda não largado entra no salvar
  await tool(page, 'escolher');
  await click(page, 700, 500);
  await ev(page, "(() => { const f = document.querySelector('[data-campo=\"largura\"]'); f.focus(); f.select(); return true; })()");
  await page.send('Input.insertText', { text: '1,4' });
  await key(page, 's', 2);
  await page.waitFor("document.getElementById('mapa-fala').textContent === 'Mapa salvo.'", 3000).catch(() => {});
  await says(page, 'Mapa salvo.');
  if (now(d1.id).muros[0].aberturas[0].largura !== 140) problem(`a largura escrita antes do Ctrl+S: ${JSON.stringify(now(d1.id).muros[0].aberturas)}`);
  if ((await ev(page, 'document.activeElement?.dataset.campo')) !== 'largura') problem('depois do Ctrl+S, o foco saiu do campo');

  // a câmera: a roda aproxima no ponteiro, o botão direito arrasta, e Ver tudo volta; nada disso é mudança
  const view = () => ev(page, "document.getElementById('mapa-tela').dataset.vista.split(' ').map(Number)");
  await act(page, 'ver-tudo');
  const start = await view();
  const spot = await where(page, 700, 650);
  await page.send('Input.dispatchMouseEvent', { type: 'mouseWheel', ...spot, deltaX: 0, deltaY: -200 });
  await frame(page);
  const after = await where(page, 700, 650);
  if ((await view())[0] <= start[0] || Math.hypot(after.x - spot.x, after.y - spot.y) > 1.5) problem(`a roda: ${JSON.stringify([start, await view(), spot, after])}`);
  const near = await view();
  await mouse(page, 'mousePressed', 700, 650, { button: 'right' });
  await page.send('Input.dispatchMouseEvent', { type: 'mouseMoved', x: after.x + 40, y: after.y + 20, button: 'right' });
  await page.send('Input.dispatchMouseEvent', { type: 'mouseReleased', x: after.x + 40, y: after.y + 20, button: 'right', clickCount: 1 });
  await frame(page);
  const moved = await view();
  if (Math.abs(moved[1] - near[1] - 40) > 1 || Math.abs(moved[2] - near[2] - 20) > 1) problem(`o botão direito: ${JSON.stringify([near, moved])}`);
  await act(page, 'ver-tudo');
  if (JSON.stringify(await view()) !== JSON.stringify(start)) problem('Ver tudo não mostra o mapa inteiro');
  if (await asks(page)) problem('a câmera conta como mudança');

  // a resposta que se perde: o texto antigo vai de novo, e só então o novo
  const count = saves().length;
  await tool(page, 'piso');
  await drag(page, [1200, 900], [1500, 1200]);
  fail('grid_salvar_desenho', 'perde');
  await act(page, 'salvar');
  await page.waitFor("document.getElementById('mapa-fala').textContent.startsWith('O mapa não foi salvo.')", 8000).catch(async () => problem(`com a resposta perdida: ${await said(page)}`));
  await drag(page, [1600, 900], [1800, 1200]);
  await act(page, 'salvar');
  await says(page, 'Mapa salvo.');
  const sent = saves().slice(count);
  if (sent.length !== 3 || sent[0].p_texto !== sent[1].p_texto || sent[2].p_versao !== sent[0].p_versao + 1) problem(`a resposta perdida: ${JSON.stringify(sent.map((s) => [s.p_versao, s.p_texto.length]))}`);

  // a resposta que se perde, e a tela que volta ao texto de antes: segue por salvar, e o banco acaba com o da tela
  const calm = rows().find((r) => r.id === d1.id).texto;
  const tried = saves().length;
  await drag(page, [1600, 100], [1800, 300]);
  fail('grid_salvar_desenho', 'perde');
  await act(page, 'salvar');
  await page.waitFor("document.getElementById('mapa-fala').textContent.startsWith('O mapa não foi salvo.')", 8000).catch(async () => problem(`com a resposta perdida: ${await said(page)}`));
  await act(page, 'desfazer');
  if (!(await asks(page)) || (await ev(page, "document.querySelector('[data-faz=\"salvar\"]').getAttribute('aria-disabled')")) !== 'false') problem('desfazer depois da resposta perdida conta como salvo');
  await act(page, 'salvar');
  await says(page, 'Mapa salvo.');
  if (saves().length !== tried + 3 || rows().find((r) => r.id === d1.id).texto !== calm) problem(`depois de desfazer, o banco ficou com outro mapa (${saves().length - tried} pedidos)`);
  if (await asks(page)) problem('salvo o texto de antes, a página ainda pergunta ao sair');

  // outra aba salvou antes: nada por cima, e o daqui se guarda como outro
  const other = await load(d1.id);
  await tool(other, 'terreno');
  await drag(other, [100, 100], [300, 300]);
  await act(other, 'salvar');
  await says(other, 'Mapa salvo.');
  const theirs = rows().find((r) => r.id === d1.id).texto;
  await tool(page, 'piso');
  await drag(page, [100, 1200], [300, 1400]);
  await act(page, 'salvar');
  await says(page, 'Outra aba salvou este mapa antes desta. Nada foi gravado por cima.');
  if (rows().find((r) => r.id === d1.id).texto !== theirs) problem('uma aba gravou por cima da outra');
  await shot(page, 'editor-conflito');
  const before = rows().length;
  await act(page, 'outro');
  await says(page, 'Guardado como outro mapa: Campo (cópia).');
  const copy = rows().find((r) => r.nome === 'Campo (cópia)');
  if (rows().length !== before + 1 || (await ev(page, 'location.search')) !== `?id=${master}&desenho=${copy?.id}`) problem(`guardar como outro: ${rows().length}, ${await ev(page, 'location.search')}`);

  // os níveis, a rampa, a beira e a porta secreta; e o mapa como o grupo o recebe
  await tool(page, 'nivel');
  await drag(page, [1200, 100], [1500, 400]);
  if ((await title(page)) !== 'Nível') problem(`depois do nível, o quadro diz ${await title(page)}`);
  await set(page, 'altura', '-1,5');
  await tool(page, 'rampa');
  await drag(page, [1900, 200], [1500, 300]);
  await set(page, 'rampa-ate', '-1,5');
  await tool(page, 'beira');
  await click(page, 1200, 100);
  await click(page, 1200, 400);
  await key(page, 'Escape');
  if ((await title(page)) !== 'Beira') problem(`depois da beira, o quadro diz ${await title(page)}`);
  await tool(page, 'escolher');
  await click(page, 700, 500);
  await set(page, 'secreta', true);
  const notes = () => ev(page, "document.getElementById('mapa-erros').textContent");
  if ((await title(page)) !== 'Porta secreta' || /secreta/.test(await notes())) problem(`a porta secreta: ${await title(page)}, ${await notes()}`);
  await shot(page, 'editor-niveis');
  await act(page, 'grupo');
  const pressed = () => ev(page, "document.querySelector('[data-faz=\"grupo\"]').getAttribute('aria-pressed')");
  if ((await pressed()) !== 'true' || !(await said(page)).startsWith('Assim o mapa chega ao grupo')) problem(`ver como o grupo: ${await pressed()}, ${await said(page)}`);
  await shot(page, 'editor-grupo');
  await key(page, 'Delete');
  await act(page, 'salvar');
  await says(page, 'Mapa salvo.');
  const high = now(copy.id);
  const slopes = high.regioes.map((r) => r.altura ?? r.rampa).filter(Boolean);
  if (JSON.stringify(slopes) !== JSON.stringify([-150, { de: [1900, 250, 0], ate: [1500, 250, -150] }]) || high.beiras.length !== 1 || high.muros[0].aberturas[0].secreta !== true) problem(`os níveis salvos: ${JSON.stringify([slopes, high.beiras, high.muros[0]])}`);

  // os objetos: o tipo se escolhe ao lado, e cada clique põe um
  await tool(page, 'objeto');
  if ((await title(page)) !== 'Objeto novo') problem(`com o objeto na mão, o quadro diz ${await title(page)}`);
  await click(page, 1600, 900);
  await key(page, 'g');
  await set(page, 'objeto-novo', 'barril');
  await click(page, 1800, 900);
  // a tecla não troca o tipo que já está na mão
  await key(page, 'o');
  if ((await ev(page, "document.querySelector('[data-campo=\"objeto-novo\"]').value")) !== 'barril') problem('a tecla do objeto trocou o tipo escolhido');
  await set(page, 'objeto-novo', 'mesa-de-carvalho');
  await click(page, 1600, 1200);
  await tool(page, 'escolher');
  await drag(page, [1600, 900], [1600, 1000]);
  if ((await title(page)) !== 'Mesa') problem(`com a mesa escolhida, o quadro diz ${await title(page)}`);
  await set(page, 'comprimento', '1,2');
  await key(page, 'd', 2);
  await key(page, 'Delete');
  await click(page, 1800, 900);
  await set(page, 'tipo', 'caixote');
  await act(page, 'girar');
  await shot(page, 'editor-objetos');
  await act(page, 'salvar');
  await says(page, 'Mapa salvo.');
  const box = (o) => [o.tipo, ...[0, 1].map((k) => o.pontos.map((q) => q[k])).flatMap((v) => [Math.min(...v), Math.max(...v)]), o.altura];
  const things = JSON.stringify(now(copy.id).objetos.map(box));
  const wanted = JSON.stringify([['mesa', 1520, 1680, 940, 1060, 80], ['caixote', 1770, 1830, 860, 940, 60], ['mesa-de-carvalho', 1550, 1650, 1100, 1300, 80]]);
  if (things !== wanted) problem(`os objetos salvos: ${things}`);

  // o combate: salva antes, e o texto que vai não traz o nome
  await tool(page, 'piso');
  await drag(page, [400, 1200], [600, 1400]);
  await act(page, 'combate');
  await says(page, 'Combate aberto: Campo (cópia). Os jogadores ainda não o veem na lista deles.');
  const fight = bodies('grid_guardar_mapa').at(-1);
  if (now(copy.id).regioes.length !== JSON.parse(fight.p_texto).regioes.length || fight.p_texto.includes('Campo') || JSON.parse(fight.p_texto).objetos?.length !== 3) problem(`o mapa do combate: ${JSON.stringify(fight).slice(0, 300)}`);

  // a sessão que vence e o mapa apagado noutra aba: o desenho continua aqui
  await drag(other, [400, 100], [600, 300]);
  rows().splice(rows().findIndex((r) => r.id === d1.id), 1);
  await act(other, 'salvar');
  await says(other, 'Este mapa foi apagado noutra aba. O desenho ainda está aqui.');
  if (!(await asks(other))) problem('com o mapa apagado, a página deixa sair sem perguntar');
  if (!(await ev(other, "document.getElementById('mapa-reabrir').hidden"))) problem('com o mapa apagado, ainda se oferece abrir o que está guardado');

  // de uma versão que o editor não conhece: só para ver
  rows().push({ ...copy, id: '60000000-0000-4000-8000-0000000000d9', nome: 'Do futuro', texto: copy.texto.replace('"desenho":1', '"desenho":2,"luzes":[1]') });
  const future = await load('60000000-0000-4000-8000-0000000000d9');
  const tries = saves().length;
  await tool(future, 'sala');
  await drag(future, [500, 500], [900, 800]);
  await key(future, 's', 2);
  if (saves().length !== tries || (await ev(future, "!!document.querySelector('#mapa-quadro [data-campo]')"))) problem('o mapa de outra versão se mudou');

  // a imagem do Mestre com um endereço no lugar do arquivo: só para ver, e a guarda da sessão falsa acusaria o pedido para fora
  const strange = { arquivo: 'https://exemplo.com/a.webp', x: 0, y: 0, escala: 1000 };
  rows().push({ ...copy, id: '60000000-0000-4000-8000-0000000000db', nome: 'Estranho', texto: JSON.stringify({ ...JSON.parse(copy.texto), imagem: strange }) });
  const odd = await load('60000000-0000-4000-8000-0000000000db');
  if (await ev(odd, "!!document.querySelector('#mapa-quadro [data-campo]')")) problem('o mapa com a imagem estranha se deixa mudar');
  if (/exemplo\.com/.test(await ev(odd, "document.documentElement.outerHTML + performance.getEntriesByType('resource').map((r) => r.name).join()"))) problem('o endereço da imagem estranha chegou à página');

  // o mapa que não existe
  const { page: lost } = await open(at('60000000-0000-4000-8000-0000000000ff'));
  await ready(lost);
  await lost.waitFor("document.getElementById('mapa-fala').textContent !== 'Abrindo o mapa…'", 8000).catch(() => problem('o mapa que não existe ficou abrindo'));
  if (!(await ev(lost, "document.getElementById('mapa-trabalho').hidden"))) problem('o mapa que não existe abriu o editor');

  // o mapa grande: cada quadro com tudo sendo arrastado
  rows().push({ ...copy, id: '60000000-0000-4000-8000-0000000000da', nome: 'Grande', texto: huge() });
  const wide = await load('60000000-0000-4000-8000-0000000000da');
  if (await ev(wide, "document.getElementById('mapa-fala').textContent")) problem(`o mapa grande diz ${await said(wide)}`);
  const count2 = await ev(wide, "document.querySelector('#mapa-quadro .nota-mini')?.textContent");
  if (!/Muros: 2000\. Portas e janelas: 200\./.test(count2)) problem(`o mapa grande: ${count2}`);
  const times = await wide.eval(`(async () => {
    const c = document.getElementById('mapa-tela'), r = c.getBoundingClientRect();
    const send = (type, x, y) => c.dispatchEvent(new PointerEvent(type, { bubbles: true, clientX: r.left + x, clientY: r.top + y, button: 0, pointerId: 1 }));
    c.setPointerCapture = () => {};
    const [s, ox, oy] = c.dataset.vista.split(' ').map(Number);
    send('pointerdown', 2, 2); send('pointermove', c.clientWidth - 2, c.clientHeight - 2); send('pointerup', c.clientWidth - 2, c.clientHeight - 2);
    await new Promise((ok) => requestAnimationFrame(() => requestAnimationFrame(ok)));
    const real = window.requestAnimationFrame; let job = null; window.requestAnimationFrame = (f) => { job = f; return 1; };
    const out = [];
    send('pointerdown', ox + 120 * s, oy + 100 * s);
    for (let i = 1; i <= 20; i++) { const t = performance.now(); send('pointermove', ox + 120 * s + i, oy + 100 * s + i / 2); job?.(0); job = null; out.push(performance.now() - t); }
    const t = performance.now(); send('pointerup', ox + 120 * s + 20, oy + 100 * s + 10); job?.(0); const end = performance.now() - t;
    window.requestAnimationFrame = real;
    out.sort((a, b) => a - b);
    return { middle: out[10], worst: out[19], end, chosen: document.querySelector('#mapa-quadro h3').textContent };
  })()`);
  await shot(wide, 'editor-grande');
  for (let i = ctx.messages.length - 1; i >= 0; i--) if (/Failed to load resource: .*\/rpc\/grid_(salvar|ler)_desenho/.test(ctx.messages[i])) ctx.messages.splice(i, 1);
  // o limite é largo: o pacote de depuração, com a máquina do CI cheia, já levou 24 ms por quadro e 1.083 ms para soltar. A conta
  // sem o atalho dos muros longe (`neighbours`) leva umas 24 vezes mais para soltar, e passa dele
  if (times.middle > 250 || times.end > 5000) problem(`o mapa grande está lento: ${JSON.stringify(times)}`);
  return `mapa grande (${times.chosen}): quadro ${times.middle.toFixed(1)} ms, pior ${times.worst.toFixed(1)}, soltar ${times.end.toFixed(1)}`;
}
