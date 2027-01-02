// A imagem de fundo do editor dos mapas na Prova 2 (ADR 0023, parte 6). Quem chama é o `p2-mapas.mjs`.
//
//   desligada   sem o balde no banco, o editor e a lista dizem isso, e o resto segue igual;
//   pôr         o que sai do computador é webp, sem os dados do arquivo nem o nome dele, e cabe no balde;
//   mexer       a escala por dois pontos, mover, esconder, tirar e desfazer; salvar guarda o lugar, e reabrir a mostra;
//   o sigilo    nem o texto do combate nem o arquivo baixado a levam, e os pacotes do combate não conhecem o balde;
//   sem uso     na lista dos mapas, só a imagem antiga que nenhum mapa usa; ver, desistir, apagar, e a que o banco segura;
//   sumida      o desenho abre igual, e dá para buscar de novo.
import { writeFileSync } from 'node:fs';
import { join } from 'node:path';

const OBJECT = '/storage/v1/object/mapas-guia/';
const MARK = 'LUGAR-DA-FOTO';

/** O balde de mentira: `my.guides` é o mapa do caminho aos bytes, ou nada, com ele desligado; `my.sent`, o do caminho à hora. */
export function addGuideRoutes(fakeAuth, rpc, bankOf, table, denied) {
  const off = { status: 404, json: { code: 'PGRST202', details: null, hint: null, message: 'Could not find the function public.grid_reservar_guia' } };
  rpc('grid_reservar_guia', (a, d, my) => {
    if (!my.guides) return off;
    if (!a.p_arquivo) return { status: 400, json: { code: '22023', details: null, hint: null, message: 'guia_invalida' } };
    my.place = `${table}/${a.p_arquivo}.webp`;
    return { json: { caminho: my.place } };
  });
  const mine = (p) => p.startsWith(OBJECT);
  fakeAuth.route('POST', mine, ({ entry, session }) => {
    if (!session) return denied;
    const my = bankOf(session);
    const path = entry.path.slice(OBJECT.length);
    if (path !== my.place) return { status: 403, json: { statusCode: '403', error: 'Unauthorized', message: 'new row violates row-level security policy' } };
    const start = entry.bytes.indexOf('RIFF');
    my.guides.set(path, entry.bytes.subarray(start, start + 8 + entry.bytes.readUInt32LE(start + 4)));
    my.sent.set(path, new Date().toISOString());
    return { json: { Id: 'x', Key: `mapas-guia/${path}` } };
  });
  fakeAuth.route('GET', mine, ({ entry, session }) => {
    if (!session) return denied;
    const got = bankOf(session).guides?.get(entry.path.slice(OBJECT.length));
    return got ? { raw: got, type: 'image/webp' } : { status: 400, json: { statusCode: '404', error: 'not_found', message: 'Object not found' } };
  });
  fakeAuth.route('POST', (p) => p === '/storage/v1/object/list/mapas-guia', ({ entry, session }) => {
    if (!session) return denied;
    const my = bankOf(session);
    const { prefix } = JSON.parse(entry.body);
    const all = [...(my.guides ?? [])].filter(([path]) => path.startsWith(prefix));
    return { json: all.map(([path, bytes]) => ({ name: path.slice(prefix.length), id: path, created_at: my.sent.get(path), metadata: { size: bytes.length, mimetype: 'image/webp' } })) };
  });
  // como a política do banco: a que um mapa usa fica, sem aviso
  fakeAuth.route('DELETE', (p) => p === '/storage/v1/object/mapas-guia', ({ entry, session }) => {
    if (!session) return denied;
    const my = bankOf(session);
    const gone = JSON.parse(entry.body).prefixes.filter((path) => !my.rows.some((r) => r.texto.includes(path.slice(-41, -5))) && my.guides.delete(path));
    return { json: gone.map((name) => ({ name })) };
  });
}

export async function checkGuide({ ctx, open, ev, ready, dialogOpen, press, problem, bank, my, calls, base, master }) {
  const { rows, bodies } = bank;
  const id = '60000000-0000-4000-8000-0000000000f1';
  const texto = '{"desenho":1,"largura":2000,"altura":1500,"regioes":[],"muros":[],"beiras":[],"objetos":[]}';
  rows().push({ id, nome: 'Casa da ponte', versao: 1, criado_em: '2027-01-01T12:00:00+00:00', mudado_em: '2027-01-01T12:00:00+00:00', texto });
  const now = () => JSON.parse(rows().find((r) => r.id === id).texto);
  const load = async () => {
    const { page } = await open(`mesa/mapas?id=${master}&desenho=${id}`);
    await ready(page);
    await page.send('Emulation.setDeviceMetricsOverride', { width: 1280, height: 900, deviceScaleFactor: 1, mobile: false });
    await page.waitFor("!!document.getElementById('mapa-tela')?.dataset.vista", 15000).catch(() => problem('o editor da imagem não abriu'));
    await frame(page);
    return page;
  };
  const frame = (p) => p.eval('new Promise((ok) => requestAnimationFrame(() => requestAnimationFrame(() => ok(true))))');
  const mouse = async (p, type, x, y) => {
    const at = await ev(p, `(() => { const c = document.getElementById('mapa-tela'); const r = c.getBoundingClientRect(); const [s, ox, oy] = c.dataset.vista.split(' ').map(Number); return { x: r.left + c.clientLeft + ${x} * s + ox, y: r.top + c.clientTop + ${y} * s + oy }; })()`);
    await p.send('Input.dispatchMouseEvent', { type, ...at, button: 'left', clickCount: 1 });
  };
  const drag = async (p, a, b) => { await mouse(p, 'mouseMoved', ...a); await mouse(p, 'mousePressed', ...a); await mouse(p, 'mouseMoved', ...b); await mouse(p, 'mouseReleased', ...b); await frame(p); };
  const act = async (p, a) => { await press(p, `#mapa-editor [data-faz="${a}"]`); await frame(p); };
  const set = async (p, field, value) => {
    await ev(p, `(() => { const f = document.querySelector('[data-campo="${field}"]'); if (f.type === 'checkbox') f.checked = ${JSON.stringify(value)}; else f.value = ${JSON.stringify(value)}; f.dispatchEvent(new Event('change', { bubbles: true })); })()`);
    await frame(p);
  };
  const said = (p) => ev(p, "document.getElementById('mapa-fala').textContent");
  const says = async (p, want) => { if (!(await p.waitFor(`document.getElementById('mapa-fala').textContent === ${JSON.stringify(want)}`, 10000).then(() => true, () => false))) problem(`a fala da imagem é ${JSON.stringify(await said(p))}, e não ${JSON.stringify(want)}`); };
  const panel = (p) => ev(p, "document.getElementById('mapa-quadro').textContent");
  const shot = async (p, name) => { if (process.env.FOTOS) writeFileSync(join(process.env.FOTOS, `${name}.png`), Buffer.from((await p.send('Page.captureScreenshot', { format: 'png' })).data, 'base64')); };
  // a cor de um ponto do mapa, na tela
  const color = (p, x, y) => ev(p, `(() => { const c = document.getElementById('mapa-tela'); const [s, ox, oy] = c.dataset.vista.split(' ').map(Number); const k = c.width / c.clientWidth; const one = Object.assign(document.createElement('canvas'), { width: 1, height: 1 }).getContext('2d', { willReadFrequently: true }); one.drawImage(c, -Math.round((${x} * s + ox) * k), -Math.round((${y} * s + oy) * k)); return [...one.getImageData(0, 0, 1, 1).data.slice(0, 3)]; })()`);
  const red = ([r, g, b]) => r > g + 60 && r > b + 60;
  const image = async (p, x, y, want, what) => { const c = await color(p, x, y); if (red(c) !== want) problem(`${what}: a cor em ${x}, ${y} é ${c}`); };

  // um JPEG de 1.600 × 1.200, vermelho com uma sala branca no meio, e o lugar da foto nos dados dele
  const give = (p, type = 'image/jpeg') => ev(p, `(async () => {
    const c = Object.assign(document.createElement('canvas'), { width: 1600, height: 1200 }), g = c.getContext('2d');
    g.fillStyle = '#d01010'; g.fillRect(0, 0, 1600, 1200); g.fillStyle = '#fff'; g.fillRect(400, 300, 800, 600);
    const jpeg = new Uint8Array(await (await new Promise((ok) => c.toBlob(ok, 'image/jpeg'))).arrayBuffer());
    const exif = new TextEncoder().encode('Exif\\0\\0II*\\0\\x08\\0\\0\\0\\0\\0\\0\\0\\0\\0${MARK}');
    const head = new Uint8Array([0xff, 0xd8, 0xff, 0xe1, (exif.length + 2) >> 8, (exif.length + 2) & 255]);
    const file = new File([head, exif, jpeg.subarray(2)], 'mapa-da-casa-da-ana.jpg', { type: ${JSON.stringify(type)} });
    const d = new DataTransfer(); d.items.add(file);
    const i = document.getElementById('mapa-imagem'); i.files = d.files; i.dispatchEvent(new Event('change'));
    return new TextDecoder().decode(await file.arrayBuffer()).includes('${MARK}');
  })()`);

  // o balde desligado: a frase, e o resto igual
  my.guides = null;
  const { page: early } = await open(`mesa/mapas?id=${master}`);
  await ready(early);
  await early.waitFor("!document.getElementById('mapas-sobras').hidden", 15000).catch(() => problem('com o balde desligado, a lista dos mapas não abriu'));
  await press(early, '#mapas-sobras-ver');
  await early.waitFor("document.getElementById('mapas-sobras-fala').textContent === 'As imagens não se conferiram. As imagens de fundo ainda não estão ligadas no site.'", 8000).catch(async () => problem(`com o balde desligado, a lista diz ${JSON.stringify(await ev(early, "document.getElementById('mapas-sobras').textContent"))}`));
  if (await ev(early, "document.getElementById('mapas-sobras-lista').childElementCount")) problem('com o balde desligado, a lista mostra algo');
  const page = await load();
  if (!(await panel(page)).includes('Só o Mestre a vê')) problem(`o quadro não oferece a imagem: ${await panel(page)}`);
  if (!(await give(page))) problem('a imagem da prova saiu sem os dados que ela devia trazer');
  await says(page, 'A imagem não foi enviada. As imagens de fundo ainda não estão ligadas no site.');
  if (calls.some((c) => c.path.startsWith(OBJECT))) problem('com o balde desligado, a imagem saiu do computador');
  await press(page, '[data-ferramenta="sala"]');
  await drag(page, [1500, 1000], [1800, 1300]);
  await act(page, 'salvar');
  await says(page, 'Mapa salvo.');
  if (now().muros.length !== 4 || 'imagem' in now()) problem('com o balde desligado, o editor mudou');
  await give(page, 'image/svg+xml');
  await says(page, 'Escolha uma imagem PNG, JPEG, webp, AVIF ou GIF.');

  // ligado: o que chega é webp, sem os dados do arquivo
  my.guides = new Map();
  my.sent = new Map();
  await act(page, 'ver-tudo');
  await press(page, '[data-ferramenta="escolher"]');
  await mouse(page, 'mousePressed', 100, 1400);
  await mouse(page, 'mouseReleased', 100, 1400);
  await frame(page);
  await image(page, 230, 230, false, 'antes da imagem');
  await give(page);
  await says(page, 'Imagem posta. Acerte a escala dela e salve o mapa.');
  const [[path, bytes] = []] = [...my.guides];
  const uuid = path?.slice(master.length + 1, -5);
  if (!/^[0-9a-f]{8}(-[0-9a-f]{4}){3}-[0-9a-f]{12}$/.test(uuid ?? '') || !path.startsWith(`${master}/`)) problem(`o caminho da imagem: ${path}`);
  if (bytes?.subarray(8, 12).toString() !== 'WEBP' || bytes.length > 3145728) problem('o que se enviou não é webp, ou passa do teto');
  const sent = calls.filter((c) => c.method === 'POST' && c.path.startsWith(OBJECT));
  if (sent.length !== 1 || sent.some((c) => !c.body.includes('WEBP') || c.body.includes(MARK) || c.body.includes('Exif') || c.body.includes('casa-da-ana'))) problem('os dados do arquivo foram com a imagem');
  const place = bodies('grid_reservar_guia').at(-1);
  if (place.p_mesa !== master || place.p_arquivo !== uuid || place.p_bytes !== bytes?.length) problem(`o lugar pedido: ${JSON.stringify(place)}`);
  await frame(page);
  await image(page, 230, 230, true, 'a imagem posta não aparece');
  await image(page, 1000, 750, false, 'o branco da imagem');
  await shot(page, 'guia-posta');

  // a escala: a sala da imagem vai de 500 a 1.500 cm, e se diz que são 5 m; o primeiro ponto fica parado
  await act(page, 'guia-escala');
  for (const x of [500, 1500]) { await mouse(page, 'mousePressed', x, 750); await mouse(page, 'mouseReleased', x, 750); await frame(page); }
  if ((await ev(page, 'document.activeElement?.dataset.campo')) !== 'guia-distancia') problem('depois do segundo ponto, o foco não foi à distância');
  await shot(page, 'guia-escala');
  await set(page, 'guia-distancia', '5');
  await act(page, 'salvar');
  await says(page, 'Mapa salvo.');
  const scaled = now().imagem;
  if (scaled?.arquivo !== uuid || Math.abs(scaled.escala - 625) > 3 || Math.abs(scaled.x - 250) > 2) problem(`a escala salva: ${JSON.stringify(scaled)}`);

  // mover, desfazer, esconder e tirar
  await act(page, 'guia-mover');
  await drag(page, [600, 600], [800, 500]);
  await act(page, 'salvar');
  await says(page, 'Mapa salvo.');
  const moved = now().imagem;
  if (Math.abs(moved.x - scaled.x - 200) > 4 || Math.abs(moved.y - scaled.y + 100) > 4 || moved.escala !== scaled.escala) problem(`a imagem movida: ${JSON.stringify([scaled, moved])}`);
  await act(page, 'desfazer');
  await act(page, 'salvar');
  await says(page, 'Mapa salvo.');
  if (JSON.stringify(now().imagem) !== JSON.stringify(scaled)) problem(`desfazer o arrasto: ${JSON.stringify(now().imagem)}`);
  const edge = [scaled.x + 60, scaled.y + 60];
  await image(page, ...edge, true, 'a imagem acertada');
  await set(page, 'guia-mostrar', false);
  await image(page, ...edge, false, 'a imagem escondida');
  if (await ev(page, "(() => { const e = new Event('beforeunload', { cancelable: true }); dispatchEvent(e); return e.defaultPrevented; })()")) problem('esconder a imagem conta como mudança');
  await set(page, 'guia-mostrar', true);
  await act(page, 'guia-tirar');
  await image(page, ...edge, false, 'a imagem tirada');
  await act(page, 'desfazer');
  await image(page, ...edge, true, 'a imagem de volta');
  if (calls.some((c) => c.method === 'GET' && c.path.startsWith(OBJECT))) problem('a imagem enviada daqui se buscou de novo');

  // o mapa do grupo, o combate e o arquivo: sem ela
  await act(page, 'grupo');
  await image(page, ...edge, false, 'o mapa do grupo');
  await act(page, 'grupo');
  const clean = (text, what) => { if (/imagem|mapas-guia/.test(text) || text.includes(uuid)) problem(`${what} leva a imagem: ${text.slice(0, 200)}`); };
  await ev(page, "(() => { window.__down = []; URL.createObjectURL = (b) => { b.text().then((t) => window.__down.push(t)); return 'blob:x'; }; HTMLAnchorElement.prototype.click = function () {}; return true; })()");
  await act(page, 'baixar');
  await page.waitFor('window.__down.length === 1', 3000).catch(() => problem('o mapa com imagem não se baixou'));
  if (!(await said(page)).endsWith(' A imagem de fundo não vai no arquivo.')) problem(`ao baixar: ${await said(page)}`);
  clean(await ev(page, 'window.__down[0]'), 'o arquivo baixado');
  const before = calls.length;
  await act(page, 'combate');
  await says(page, 'Combate aberto: Casa da ponte. Os jogadores ainda não o veem na lista deles.');
  for (const c of calls.slice(before)) if (!/grid_salvar_desenho/.test(c.path)) clean(c.path + c.body, `o pedido ${c.path}`);
  // os pacotes do combate nem sabem que o balde existe; o dos mapas sabe, e a busca o acha
  const knows = await ev(page, `Promise.all(['mesa_jogador', 'mesa_combate', 'grupo', 'meus_mapas'].map(async (n) => { const r = await fetch('${base}pkg/centelha_' + n + '_bg.wasm'); return r.ok ? new TextDecoder('latin1').decode(await r.arrayBuffer()).includes('mapas-guia') : n + ' não veio'; }))`);
  if (JSON.stringify(knows) !== '[false,false,false,true]') problem(`quem conhece o balde: ${JSON.stringify(knows)}`);

  // reaberta, ela vem do banco; sumida, o desenho abre igual
  const again = await load();
  await again.waitFor("!!document.querySelector('[data-campo=\"guia-mostrar\"]')", 8000).catch(() => problem('a imagem não voltou ao reabrir'));
  await frame(again);
  await image(again, ...edge, true, 'a imagem reaberta');
  my.guides.clear();
  const bare = await load();
  await says(bare, 'A imagem de fundo não chegou. Ela não está mais guardada.');
  if (!(await panel(bare)).includes('O desenho continua igual.')) problem(`a imagem sumida: ${await panel(bare)}`);
  my.guides.set(path, bytes);
  await act(bare, 'guia-buscar');
  await bare.waitFor("!!document.querySelector('[data-campo=\"guia-mostrar\"]')", 8000).catch(() => problem('buscar de novo não trouxe a imagem'));

  // sem uso: a usada não aparece, a recente espera, e a antiga se vê e se apaga
  const other = (n) => `${master}/${uuid.slice(0, -1)}${uuid.at(-1) === String(n) ? 'f' : n}.webp`;
  const [old, late] = [other(1), other(2)];
  my.sent.set(path, '2026-12-01T12:00:00.000Z');
  for (const [p, when] of [[old, '2026-12-02T12:00:00.000Z'], [late, new Date().toISOString()]]) { my.guides.set(p, bytes); my.sent.set(p, when); }
  const { page: list } = await open(`mesa/mapas?id=${master}`);
  await ready(list);
  await list.send('Emulation.setDeviceMetricsOverride', { width: 1280, height: 900, deviceScaleFactor: 1, mobile: false });
  await list.waitFor("!document.getElementById('mapas-sobras').hidden", 15000).catch(() => problem('as imagens sem uso não apareceram na lista'));
  const free = () => list.waitFor("!document.querySelector('#mapas-lista[aria-busy]')", 8000).catch(() => problem('a lista dos mapas ficou ocupada'));
  const tell = async (want) => { if (!(await list.waitFor(`document.getElementById('mapas-sobras-fala').textContent === ${JSON.stringify(want)}`, 8000).then(() => true, () => false))) problem(`a fala das imagens é ${JSON.stringify(await ev(list, "document.getElementById('mapas-sobras-fala').textContent"))}, e não ${JSON.stringify(want)}`); await free(); };
  const offered = () => ev(list, "[...document.querySelectorAll('[data-imagem]')].map((e) => e.dataset.imagem)");
  const quiet = calls.length;
  await press(list, '#mapas-sobras-ver');
  await list.waitFor("!!document.querySelector('#mapas-sobras-lista > *')", 8000).catch(() => problem('as imagens sem uso não se conferiram'));
  await free();
  if (JSON.stringify(await offered()) !== JSON.stringify([old.slice(-41, -5)])) problem(`as imagens sem uso: ${JSON.stringify(await offered())}`);
  if (!(await ev(list, "document.getElementById('mapas-sobras-lista').textContent")).includes('Há mais uma sem uso')) problem('a imagem recente não se anuncia');
  if (calls.slice(quiet).some((c) => c.method === 'GET' && c.path.startsWith(OBJECT))) problem('conferir as imagens baixou alguma');
  await press(list, '[data-sobra="ver"]');
  await list.waitFor("document.querySelector('.mapa-sobra')?.naturalWidth === 1600", 8000).catch(() => problem('a imagem sem uso não se viu'));
  await free();
  await shot(list, 'guia-sem-uso');
  await press(list, '[data-sobra="ver"]');
  if (await ev(list, "!!document.querySelector('.mapa-sobra')")) problem('o segundo clique em Ver não guardou a imagem');
  await press(list, '[data-sobra="apagar"]');
  await dialogOpen(list);
  await press(list, 'dialog.ui-dlg[open] .ui-dlg-cancelar');
  await free();
  if (!my.guides.has(old)) problem('desistir de apagar a imagem a apagou');
  // um mapa passa a usá-la com a lista aberta
  const row = rows().find((r) => r.id === id);
  const text = row.texto;
  row.texto = text.replace(uuid, old.slice(-41, -5));
  await press(list, '[data-sobra="apagar"]');
  await dialogOpen(list);
  await press(list, 'dialog.ui-dlg[open] .ui-dlg-ok');
  await tell('A imagem não foi apagada. Algum mapa passou a usá-la.');
  row.texto = text;
  await press(list, '#mapas-sobras-ver');
  await tell('');
  await press(list, '[data-sobra="apagar"]');
  await dialogOpen(list);
  await press(list, 'dialog.ui-dlg[open] .ui-dlg-ok');
  await tell('Imagem apagada.');
  if (my.guides.has(old) || !my.guides.has(path) || !my.guides.has(late)) problem(`depois de apagar, o balde tem ${JSON.stringify([...my.guides.keys()])}`);
  if ((await offered()).length) problem('a imagem apagada ficou na lista');
  for (let i = ctx.messages.length - 1; i >= 0; i--) if (/Failed to load resource: .*(\/rpc\/grid_reservar_guia|\/mapas-guia\/)/.test(ctx.messages[i])) ctx.messages.splice(i, 1);
  return `imagem de fundo: ${bytes?.length} B`;
}
