// O retrato e os arquivos de `personagem/` na Prova 2 (F4d, tarefa 103), contra o servidor de contas falso: as rotas
// do Storage e da tabela `arquivos` são acrescentadas aqui (o `p2-personagem.mjs` as liga para todas as suas
// entradas, que assim leem a lista vazia). Nenhum envio sai da máquina.
//
// O que cada entrada prova:
//
//   com sessão, retrato        o dono com a ficha em rascunho, a 1280 px, sem retrato e sem arquivos: o "Nenhum arquivo
//                              ainda."; o "Enviar imagem" (um botão, que o teclado alcança) envia pelo seletor, grava o
//                              caminho, assina e mostra, e o enquadramento padrão é gravado depois da espera; o
//                              "Ajustar enquadramento" deixa arrastar (a posição muda, presa entre 0 e 100) e a barra
//                              dá zoom, e cada um grava uma vez depois da espera; o clique na foto amplia e o Esc
//                              fecha; o "Excluir imagem" pergunta (cancelar não apaga) e, confirmado, apaga o arquivo e
//                              zera o caminho, e o "Enviar imagem" volta; o link inválido avisa e não grava; o link bom
//                              e o anexo gravam e aparecem na lista (o nome do anexo no caminho só com caracteres
//                              seguros); abrir o anexo assina e abre numa aba nova; o "✕" pergunta e remove;
//   com sessão, retrato 375    o dono, a 375 px, com retrato e enquadramento salvos: a posição e o zoom de antes; a faixa
//                              sobre a foto some e o par de botões de baixo aparece; o "Ajustar" de baixo mostra a
//                              barra de zoom sobre a foto e esconde o par; a exclusão que o Storage recusa avisa e o
//                              retrato fica; a lista que não se lê mostra o erro escapado;
//   com sessão, retrato mestre o mestre abrindo a ficha enviada de outra pessoa: o retrato sem a faixa nem o envio, a
//                              lista sem o "✕" e sem as ferramentas, e o anexo abre.

export const PORTRAIT_VIEWERS = ['com sessão, retrato', 'com sessão, retrato 375', 'com sessão, retrato mestre'];

const IDS = {
  'com sessão, retrato': 'p2-pers-1-retrato',
  'com sessão, retrato 375': 'p2-pers-1-retrato-cel-falha',
  'com sessão, retrato mestre': 'p2-pers-1-mestre-enviado-retrato',
};
const SAVED = 'p2-pers-1-retrato-cel-falha/retrato-1.png';
const MASTER_FILE = 'p2-pers-1-mestre-enviado-retrato/anexo-1-mapa.pdf';
/** O retrato e o enquadramento que cada ficha já tem (o resto do personagem é do `p2-personagem.mjs`). */
export const portraitOf = (id) => {
  if (id === IDS['com sessão, retrato 375']) return { imagem_path: SAVED, imagem_pos: { x: 30, y: 70, z: '1.5' } };
  if (id === IDS['com sessão, retrato mestre']) return { imagem_path: 'p2-pers-1-mestre-enviado-retrato/retrato-1.png', imagem_pos: null };
  return {};
};

const PNG = Buffer.from('iVBORw0KGgoAAAANSUhEUgAAAAIAAAADCAYAAAC56t6BAAAAEklEQVR42mP8z8DwnwEJMBJgBAA2ZQL+2FMIzgAAAABJRU5ErkJggg==', 'base64');
const fail = (status, message) => ({ status, json: { code: 'XX000', details: null, hint: null, message } });
const routed = new WeakSet();

/** As rotas do Storage dos personagens e de `arquivos` das fichas. */
export function addFileRoutes(fakeAuth) {
  if (routed.has(fakeAuth)) return;
  routed.add(fakeAuth);
  const denied = { status: 401, json: { code: 'PGRST301', message: 'JWT expired' } };
  const files = new Map([[IDS['com sessão, retrato mestre'], [
    { id: 'p2-arq-m1', nome: 'Mapa <velho>', url: null, storage_path: MASTER_FILE, bucket: 'personagens', tipo: 'application/pdf' },
  ]]]);
  let n = 0;
  const eq = (v) => (v ?? '').replace(/^eq\./, '');
  fakeAuth.route('GET', (p, q) => p === '/rest/v1/arquivos' && !!q?.personagem_id, ({ session, entry }) => {
    if (!session) return denied;
    const id = eq(entry.query.personagem_id);
    if (id.endsWith('-falha')) return fail(500, 'falhou <de> propósito');
    return { json: files.get(id) ?? [] };
  }, { first: true });
  fakeAuth.route('POST', (p) => p === '/rest/v1/arquivos', ({ session, entry }) => {
    const row = JSON.parse(entry.body || '{}');
    if (!row.personagem_id) return { next: true };
    if (!session) return denied;
    n += 1;
    files.set(row.personagem_id, [{ id: `p2-arq-${n}`, ...row }, ...(files.get(row.personagem_id) ?? [])]);
    return { status: 201, raw: '', type: 'text/plain' };
  }, { first: true });
  fakeAuth.route('DELETE', (p, q) => p === '/rest/v1/arquivos' && eq(q?.id).startsWith('p2-arq-'), ({ session, entry }) => {
    if (!session) return denied;
    const id = eq(entry.query.id);
    for (const [k, rows] of files) files.set(k, rows.filter((r) => r.id !== id));
    return { status: 204, raw: '', type: 'text/plain' };
  }, { first: true });
  fakeAuth.route('POST', (p) => p.startsWith('/storage/v1/object/sign/personagens/'), ({ session, entry }) => {
    if (!session) return denied;
    return { json: { signedURL: `${entry.path.replace('/storage/v1', '')}?token=p2` } };
  }, { first: true });
  fakeAuth.route('GET', (p) => p.startsWith('/storage/v1/object/sign/personagens/'), () => ({ raw: PNG, type: 'image/png' }), { open: true, first: true });
  fakeAuth.route('POST', (p) => p.startsWith('/storage/v1/object/personagens/'), ({ session, entry }) => {
    if (!session) return denied;
    return { json: { Key: entry.path.replace('/storage/v1/object/', '') } };
  }, { first: true });
  fakeAuth.route('DELETE', (p) => p === '/storage/v1/object/personagens', ({ session, entry }) => {
    if (!session) return denied;
    if ((entry.body ?? '').includes('-falha/')) return { status: 403, json: { statusCode: '403', error: 'Unauthorized', message: 'sem permissão' } };
    return { json: [] };
  }, { first: true });
}

/** As recusas que as entradas provocam de propósito (o navegador as anota como erro de carga). */
export const expectedFailure = (viewer, url, text, authUrl) => PORTRAIT_VIEWERS.includes(viewer)
  && ((url?.startsWith(`${authUrl}/rest/v1/arquivos`) && /status of 500/.test(text))
    || (url?.startsWith(`${authUrl}/storage/v1/object/personagens`) && /status of 403/.test(text)));

/**
 * Roda a entrada `viewer`. `open(path)` abre a página numa aba nova (do `p2-personagem.mjs`), `calls` são os
 * pedidos ao servidor falso.
 */
export async function checkPortraitPart({ open, calls, problem, rel, base, fakeAuth }, viewer) {
  const id = IDS[viewer];
  const { page, hydrateMs } = await open(`${rel}?id=${id}`);
  const ev = (e) => page.eval(e);
  const wait = (ms) => new Promise((ok) => setTimeout(ok, ms));
  const say = (m, got) => problem(`${m}: ${JSON.stringify(got)}`);
  const writes = (method, path) => calls.filter((c) => c.method === method && c.path === path);
  const posWrites = () => writes('PATCH', '/rest/v1/personagens').map((c) => JSON.parse(c.body)).filter((b) => 'imagem_pos' in b);
  const state = () => ev(`JSON.stringify((() => {
    const e = (i) => document.getElementById(i);
    const shown = (i) => !!e(i) && !e(i).hidden && getComputedStyle(e(i)).display !== 'none';
    const img = e('retrato-img');
    return {
      quadro: shown('retrato-frame'), src: img.getAttribute('src'), lbSrc: e('retrato-lb-img').getAttribute('src'),
      faixa: shown('retrato-barra'), zoomVisivel: shown('retrato-range') && getComputedStyle(e('retrato-range').parentElement).display !== 'none',
      fora: shown('retrato-fora'), enviar: shown('retrato-enviar'), ajustando: e('retrato-frame').classList.contains('ajustando'),
      pos: [img.style.objectPosition, img.style.transform, e('retrato-range').value], ampliado: shown('retrato-lb'),
      ferramentas: shown('arq-tools'),
      lista: [...document.querySelectorAll('#arqs li')].map((li) => [li.className, li.querySelector('a')?.textContent ?? li.textContent, li.querySelector('a')?.getAttribute('href') ?? null, li.querySelector('.arq-tipo')?.textContent ?? null, !!li.querySelector('.arq-rm')]),
    };
  })())`).then(JSON.parse);
  const uiDialog = () => ev(`JSON.stringify((() => { const d = document.querySelector('dialog.ui-dlg[open]'); if (!d) return null; return { titulo: d.querySelector('.ui-dlg-tit')?.textContent, msg: d.querySelector('.ui-dlg-msg')?.textContent, ok: d.querySelector('.ui-dlg-ok')?.textContent }; })())`).then(JSON.parse);
  const answer = async (want, sel, what) => {
    await page.waitFor("!!document.querySelector('dialog.ui-dlg[open]')", 10000).catch(() => {});
    const got = await uiDialog();
    if (JSON.stringify(got) !== JSON.stringify(want)) say(what, got);
    // Espera fechar o aviso respondido, e não "nenhum aviso aberto" (tarefa 126). Quando a resposta abre outro aviso
    // (a exclusão recusada depois do "Excluir"), ele entra 10 a 25 ms depois do clique; a primeira consulta só sai
    // quando o CDP devolve o clique, e no CI carregado isso pode passar desse tempo: a prova via só o segundo aviso
    // e dizia que o primeiro não fechou. O aviso que fecha sai do documento (`ui_dialog`).
    await ev(`(() => { const d = document.querySelector('dialog.ui-dlg[open]'); if (d) d.dataset.p2Respondido = ''; d?.querySelector(${JSON.stringify(sel)})?.click(); })()`);
    await page.waitFor("!document.querySelector('dialog.ui-dlg[data-p2-respondido][open]')", 5000).catch(() => problem(`${what}: o aviso não fechou`));
    await wait(300);
  };
  const choose = (input, name, type, bytes) => ev(`(() => {
    const i = document.getElementById(${JSON.stringify(input)});
    const dt = new DataTransfer();
    dt.items.add(new File([new Uint8Array(${JSON.stringify([...bytes])})], ${JSON.stringify(name)}, { type: ${JSON.stringify(type)} }));
    i.files = dt.files;
    i.dispatchEvent(new Event('change', { bubbles: true }));
  })()`);
  const press = (sel) => ev(`document.querySelector(${JSON.stringify(sel)}).click()`);
  await page.waitFor("document.querySelectorAll('#arqs li').length > 0", 15000).catch(() => problem('a lista de arquivos não apareceu'));
  await wait(300);
  let got = await state();

  if (viewer === 'com sessão, retrato mestre') {
    const want = { quadro: true, faixa: false, fora: false, enviar: false, ferramentas: false };
    for (const [k, v] of Object.entries(want)) if (got[k] !== v) say(`o mestre, ${k}`, got);
    if (!got.src?.startsWith(`${fakeAuth.url}/storage/v1/object/sign/personagens/p2-pers-1-mestre-enviado-retrato/retrato-1.png?token=p2`)) say('o retrato do mestre', got.src);
    if (JSON.stringify(got.lista) !== JSON.stringify([['', 'Mapa <velho>', '#', 'pdf', false]])) say('a lista do mestre', got.lista);
    await ev("window.__abertas = []; window.open = (...a) => { window.__abertas.push(a); return null; }");
    await press('#arqs .arq-abrir');
    await page.waitFor('window.__abertas.length > 0', 5000).catch(() => {});
    const opened = await ev('window.__abertas');
    if (opened.length !== 1 || opened[0][0] !== `${fakeAuth.url}/storage/v1/object/sign/personagens/${MASTER_FILE}?token=p2` || opened[0][1] !== '_blank') say('abrir o anexo', opened);
    await press('#retrato-frame');
    if (!(await state()).ampliado) problem('o clique na foto não ampliou');
    return `ilhas em ${hydrateMs} ms`;
  }

  if (viewer === 'com sessão, retrato 375') {
    await page.send('Emulation.setDeviceMetricsOverride', { width: 375, height: 800, deviceScaleFactor: 1, mobile: true });
    await wait(300);
    got = await state();
    if (JSON.stringify(got.pos) !== JSON.stringify(['30% 70%', 'scale(1.5)', '1.5'])) say('o enquadramento salvo', got.pos);
    if (!got.quadro || got.faixa || !got.fora || got.enviar) say('a 375 px, o par de baixo no lugar da faixa', got);
    if (JSON.stringify(got.lista) !== JSON.stringify([['erro', 'falhou <de> propósito', null, null, false]])) say('a lista que não se lê', got.lista);
    await press('#retrato-ajustar-fora');
    got = await state();
    if (!got.ajustando || !got.faixa || !got.zoomVisivel || got.fora) say('o ajuste a 375 px', got);
    await press('#retrato-concluir');
    got = await state();
    if (got.ajustando || got.faixa || !got.fora) say('o "Concluir" a 375 px', got);
    // a janela que não abre (o showModal falha uma vez): a pergunta vale como o Esc, nada se apaga, e a página não
    // fica parada (o clique seguinte pergunta de novo, logo abaixo)
    await ev(`(() => { const orig = HTMLDialogElement.prototype.showModal; HTMLDialogElement.prototype.showModal = function () { HTMLDialogElement.prototype.showModal = orig; throw new DOMException('de propósito', 'InvalidStateError'); }; })()`);
    await press('#retrato-del-fora');
    await wait(500);
    const left = await ev("document.querySelectorAll('dialog.ui-dlg').length");
    if (left !== 0) problem(`a janela que não abriu ficou no documento (${left})`);
    if (writes('DELETE', '/storage/v1/object/personagens').length) problem('a janela que não abriu apagou o retrato');
    // o arquivo escolhido que não se deixa ler avisa como o envio que falha, e nada sobe
    await ev(`(() => { const orig = Blob.prototype.arrayBuffer; Blob.prototype.arrayBuffer = function () { Blob.prototype.arrayBuffer = orig; return Promise.reject(new DOMException('o disco sumiu', 'NotReadableError')); }; })()`);
    const uploads = calls.filter((x) => x.method === 'POST' && x.path.startsWith('/storage/')).length;
    await choose('arq-file', 'mapa.pdf', 'application/pdf', [1, 2, 3]);
    await answer({ titulo: 'Erro', msg: 'Erro ao enviar arquivo: o disco sumiu', ok: 'Fechar' }, '.ui-dlg-ok', 'o arquivo que não se lê');
    if (calls.filter((x) => x.method === 'POST' && x.path.startsWith('/storage/')).length !== uploads) problem('o arquivo que não se lê subiu');
    await press('#retrato-del-fora');
    await answer({ titulo: 'Excluir imagem', msg: 'Excluir a imagem do personagem? Você poderá enviar outra.', ok: 'Excluir' }, '.ui-dlg-ok', 'a pergunta de excluir');
    await answer({ titulo: 'Erro', msg: 'Erro ao excluir imagem: sem permissão', ok: 'Fechar' }, '.ui-dlg-ok', 'a exclusão recusada');
    got = await state();
    if (!got.quadro || !got.src || !got.fora) say('depois da exclusão recusada, o retrato fica', got);
    if (writes('PATCH', '/rest/v1/personagens').some((c) => c.body.includes('imagem_path'))) problem('a exclusão recusada zerou o caminho');
    // o retrato que ficou ainda se exclui: a segunda tentativa pede de novo
    await press('#retrato-del-fora');
    await answer({ titulo: 'Excluir imagem', msg: 'Excluir a imagem do personagem? Você poderá enviar outra.', ok: 'Excluir' }, '.ui-dlg-cancelar', 'a pergunta de excluir, de novo');
    if (writes('DELETE', '/storage/v1/object/personagens').length !== 1) problem('cancelar a exclusão apagou');
    return `ilhas em ${hydrateMs} ms`;
  }

  // com sessão, retrato: 1280 px
  if (JSON.stringify(got.lista) !== JSON.stringify([['muted', 'Nenhum arquivo ainda.', null, null, false]])) say('a lista vazia', got.lista);
  if (got.quadro || !got.enviar || !got.ferramentas || got.fora) say('sem retrato, o "Enviar imagem"', got);
  if (calls.some((c) => c.path.startsWith('/storage/'))) problem('sem retrato, a página assinou');
  // o botão abre o seletor escondido (sem a ativação do usuário o navegador não o mostra: a prova só conta a chamada)
  const opensPicker = (button, input) => ev(`(() => { const i = document.getElementById(${JSON.stringify(input)}); let n = 0; i.click = () => { n += 1; }; document.getElementById(${JSON.stringify(button)}).click(); delete i.click; return n; })()`);
  if ((await opensPicker('retrato-enviar', 'retrato-file')) !== 1) problem('o "Enviar imagem" não abriu o seletor');
  await choose('retrato-file', 'Foto Nova.PNG', 'image/png', PNG);
  await page.waitFor("!document.getElementById('retrato-frame').hidden", 10000).catch(() => problem('o retrato enviado não apareceu'));
  await wait(900);
  got = await state();
  const up = calls.filter((c) => c.method === 'POST' && c.path.startsWith(`/storage/v1/object/personagens/${id}/retrato-`));
  if (up.length !== 1 || !/\/retrato-\d+\.png$/.test(up[0].path)) say('o envio do retrato', up);
  const path = up[0]?.path.replace('/storage/v1/object/personagens/', '');
  const set = writes('PATCH', '/rest/v1/personagens').map((c) => JSON.parse(c.body)).filter((b) => 'imagem_path' in b);
  if (JSON.stringify(set) !== JSON.stringify([{ imagem_path: path }])) say('o caminho gravado', set);
  if (!got.src?.startsWith(`${fakeAuth.url}/storage/v1/object/sign/personagens/${path}?token=p2`) || got.src !== got.lbSrc) say('o retrato mostrado', got);
  if (!got.quadro || got.enviar || !got.faixa) say('com retrato, sem o "Enviar imagem"', got);
  if (JSON.stringify(posWrites()) !== JSON.stringify([{ imagem_pos: { x: 50, y: 50, z: 1 } }])) say('o enquadramento padrão gravado', posWrites());
  // o enquadramento: arrastar e dar zoom
  await press('#retrato-ajustar');
  const box = await ev("JSON.stringify(document.getElementById('retrato-frame').getBoundingClientRect())").then(JSON.parse);
  const [cx, cy] = [box.x + box.width / 2, box.y + box.height / 3];
  const mouse = (type, x, y) => page.send('Input.dispatchMouseEvent', { type, x, y, button: 'left', buttons: type === 'mouseReleased' ? 0 : 1, clickCount: 1 });
  await mouse('mousePressed', cx, cy);
  await mouse('mouseMoved', cx - box.width / 10, cy + box.height / 5);
  await mouse('mouseMoved', cx - box.width / 5, cy + box.height * 2);
  await mouse('mouseReleased', cx - box.width / 5, cy + box.height * 2);
  got = await state();
  // o ponteiro anda em pixels inteiros e o quadro tem largura quebrada: o x fica perto de 70
  const near70 = (v) => Math.abs(Number(v) - 70) < 1;
  const [px, py] = got.pos[0].split(' ').map(parseFloat);
  if (!near70(px) || py !== 0 || !got.ajustando) say('o arrasto (20% à esquerda, e o y preso em 0)', got.pos);
  await ev("((r) => { r.value = '2'; r.dispatchEvent(new Event('input', { bubbles: true })); })(document.getElementById('retrato-range'))");
  got = await state();
  if (got.pos[1] !== 'scale(2)') say('o zoom', got.pos);
  await wait(800);
  const saved = posWrites();
  if (saved.length !== 2 || !near70(saved[1].imagem_pos?.x) || saved[1].imagem_pos.y !== 0 || saved[1].imagem_pos.z !== 2) say('o enquadramento gravado uma vez depois da espera', saved);
  await press('#retrato-concluir');
  // a ampliação
  await press('#retrato-frame');
  if (!(await state()).ampliado) problem('o clique na foto não ampliou');
  await page.send('Input.dispatchKeyEvent', { type: 'keyDown', key: 'Escape', code: 'Escape', windowsVirtualKeyCode: 27 });
  await page.send('Input.dispatchKeyEvent', { type: 'keyUp', key: 'Escape', code: 'Escape', windowsVirtualKeyCode: 27 });
  if ((await state()).ampliado) problem('o Esc não fechou a ampliação');
  // excluir: cancelar não apaga; confirmado, apaga e zera
  await press('#retrato-del');
  await answer({ titulo: 'Excluir imagem', msg: 'Excluir a imagem do personagem? Você poderá enviar outra.', ok: 'Excluir' }, '.ui-dlg-cancelar', 'a pergunta de excluir');
  if (writes('DELETE', '/storage/v1/object/personagens').length) problem('cancelar a exclusão apagou');
  await press('#retrato-del');
  await answer({ titulo: 'Excluir imagem', msg: 'Excluir a imagem do personagem? Você poderá enviar outra.', ok: 'Excluir' }, '.ui-dlg-ok', 'a pergunta de excluir');
  await page.waitFor("document.getElementById('retrato-frame').hidden", 5000).catch(() => {});
  got = await state();
  const del = writes('DELETE', '/storage/v1/object/personagens');
  if (del.length !== 1 || JSON.stringify(JSON.parse(del[0].body)) !== JSON.stringify({ prefixes: [path] })) say('o arquivo apagado', del);
  if (JSON.stringify(writes('PATCH', '/rest/v1/personagens').map((c) => JSON.parse(c.body)).filter((b) => 'imagem_path' in b).pop()) !== '{"imagem_path":null}') problem('a exclusão não zerou o caminho');
  if (got.quadro || got.src || !got.enviar || got.fora || got.faixa) say('depois de excluir, o "Enviar imagem" de volta', got);
  // os links
  const link = async (url, name) => {
    await ev(`document.getElementById('arq-link-url').value = ${JSON.stringify(url)}; document.getElementById('arq-link-nome').value = ${JSON.stringify(name)};`);
    await press('#arq-link-add');
  };
  await link('javascript:alert(1)', 'x');
  await answer({ titulo: 'Link inválido', msg: 'Cole um link válido começando com http:// ou https://', ok: 'Entendi' }, '.ui-dlg-ok', 'o link inválido');
  if (writes('POST', '/rest/v1/arquivos').length) problem('o link inválido gravou');
  await link('  https://exemplo.invalid/a?b=1&c=2  ', '  ');
  await page.waitFor("[...document.querySelectorAll('#arqs .arq-link')].length === 1", 8000).catch(() => problem('o link não apareceu na lista'));
  const fields = await ev("[document.getElementById('arq-link-url').value, document.getElementById('arq-link-nome').value]");
  if (JSON.stringify(fields) !== '["",""]') say('os campos do link depois de gravar', fields);
  const lk = JSON.parse(writes('POST', '/rest/v1/arquivos')[0]?.body ?? 'null');
  if (lk?.url !== 'https://exemplo.invalid/a?b=1&c=2' || lk?.nome !== lk?.url || lk?.tipo !== 'link' || lk?.categoria !== 'link-jogador' || lk?.mesa_id !== 'p2-pmesa-1' || !lk?.dono_id) say('o link gravado', lk);
  // o anexo
  if ((await opensPicker('arq-enviar', 'arq-file')) !== 1) problem('o "Enviar arquivo" não abriu o seletor');
  await choose('arq-file', 'Mapa do Norte (v2).pdf', 'application/pdf', Buffer.from('%PDF-1'));
  await page.waitFor("document.querySelectorAll('#arqs li').length === 2", 8000).catch(() => problem('o anexo não apareceu na lista'));
  const sent = calls.filter((c) => c.method === 'POST' && c.path.startsWith(`/storage/v1/object/personagens/${id}/anexo-`));
  if (sent.length !== 1 || !/\/anexo-\d+-Mapa_do_Norte_v2_\.pdf$/.test(sent[0].path)) say('o envio do anexo', sent);
  const reg = JSON.parse(writes('POST', '/rest/v1/arquivos')[1]?.body ?? 'null');
  if (reg?.nome !== 'Mapa do Norte (v2).pdf' || reg?.tipo !== 'application/pdf' || reg?.bucket !== 'personagens' || reg?.categoria !== 'anexo-jogador' || `/storage/v1/object/personagens/${reg?.storage_path}` !== sent[0]?.path) say('o anexo registrado', reg);
  got = await state();
  if (JSON.stringify(got.lista.map((l) => [l[1], l[3], l[4]])) !== JSON.stringify([['Mapa do Norte (v2).pdf', 'pdf', true], ['https://exemplo.invalid/a?b=1&c=2', 'link', true]])) say('a lista com o anexo e o link', got.lista);
  await ev("window.__abertas = []; window.open = (...a) => { window.__abertas.push(a); return null; }");
  await press('#arqs .arq-abrir');
  await page.waitFor('window.__abertas.length > 0', 5000).catch(() => {});
  const opened = await ev('window.__abertas');
  if (opened.length !== 1 || opened[0][0] !== `${fakeAuth.url}/storage/v1/object/sign/personagens/${reg?.storage_path}?token=p2`) say('abrir o anexo', opened);
  // remover o link: cancelar não remove
  await press('#arqs li[data-link] .arq-rm');
  await answer({ titulo: 'Remover', msg: 'Remover este item?', ok: 'Remover' }, '.ui-dlg-cancelar', 'a pergunta de remover');
  if (calls.some((c) => c.method === 'DELETE' && c.path === '/rest/v1/arquivos')) problem('cancelar a remoção removeu');
  await press('#arqs li[data-link] .arq-rm');
  await answer({ titulo: 'Remover', msg: 'Remover este item?', ok: 'Remover' }, '.ui-dlg-ok', 'a pergunta de remover');
  await page.waitFor("document.querySelectorAll('#arqs li').length === 1", 8000).catch(() => problem('o link removido ficou na lista'));
  if (writes('DELETE', '/storage/v1/object/personagens').length !== 1) problem('remover o link apagou do Storage');
  return `ilhas em ${hydrateMs} ms`;
}
