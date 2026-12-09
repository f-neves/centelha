// A conta na casca do site (tarefa 081, ADR 0009): o link "Entrar" do menu vira "Sair · nome" quando há
// sessão, e uma página que exige login (`<meta name="centelha-exige-login">`) manda para `entrar/` quem não tem.
//
// Código mínimo e sem o cliente do Supabase: só lê o que a sessão deixou no `localStorage`, na chave e no
// formato do `supabase-js` do site atual (R26), e não renova, não pergunta ao servidor e não confere a
// assinatura (quem decide o que a pessoa pode é o servidor, R22). O cliente vive no pacote da conta
// (`centelha_conta`), que só é baixado no clique em "Sair" ou na página `entrar/`. Escrito em JavaScript, e
// não numa ilha do pacote comum, porque no pacote comum custava uns 3.400 B a mais com gzip em todas as páginas
// (medido na tarefa 081). É um arquivo à parte (`assets/account.js`, com `defer`), baixado uma vez e guardado
// pelo navegador; sem o Supabase configurado na página (os `<meta>`), não faz nada.
//
// O nome vem da sessão guardada (`user_metadata.nome`, o que o cadastro gravou; sem ele, a parte do e-mail
// antes do `@`). O site atual lê a tabela `profiles` a cada página (`perfilNome` do `lib/auth.ts`, com o mesmo
// e-mail antes do `@` como reserva); o `nome` do perfil nasce por gatilho do `user_metadata.nome` do cadastro.
//
// Marcas para a prova de hidratação: o link leva `data-conta="barra"` (o gerador) e, com sessão, ganha
// `data-sessao` (este script); a página que exige login leva `<meta name="centelha-exige-login">`.
(function () {
  var meta = function (name) {
    var e = document.querySelector('meta[name="' + name + '"]');
    return e ? e.getAttribute('content') : null;
  };
  var link = document.getElementById('auth-link');
  var url = meta('centelha-supabase-url');
  if (!link || !url) return;
  var base = link.getAttribute('data-base') || '/';
  var key;
  try {
    // a chave do `supabase-js`: sb-<primeira parte do nome do servidor>-auth-token
    key = 'sb-' + new URL(url).hostname.split('.')[0] + '-auth-token';
  } catch (e) {
    return;
  }
  var store = function () { try { return localStorage; } catch (e) { return null; } };
  var session = function () {
    var s = store();
    var raw = s && s.getItem(key);
    if (!raw) return null;
    try {
      var v = JSON.parse(raw);
      if (!v || typeof v !== 'object' || Array.isArray(v)) return null;
      var has = function (k) { return Object.prototype.hasOwnProperty.call(v, k); };
      return has('access_token') && has('refresh_token') && has('expires_at') ? v : null;
    } catch (e) {
      return null;
    }
  };
  var text = function (v) { return typeof v === 'string' && v.trim() ? v.trim() : ''; };
  var nameOf = function (v) {
    var user = v.user && typeof v.user === 'object' ? v.user : {};
    var md = user.user_metadata && typeof user.user_metadata === 'object' ? user.user_metadata : {};
    return text(md.nome) || text(user.email).split('@')[0];
  };
  var label = link.querySelector('.auth-label');
  var s = session();
  if (s) {
    var name = nameOf(s);
    if (label) label.textContent = name ? 'Sair · ' + name : 'Sair';
    link.setAttribute('href', '#');
    link.setAttribute('data-sessao', '');
    link.addEventListener('click', function (e) {
      e.preventDefault();
      var before = label ? label.textContent : '';
      if (label) label.textContent = 'Saindo…';
      var fail = function (message) {
        if (label) label.textContent = before;
        link.setAttribute('title', message || 'Não foi possível carregar a conta. Tente de novo.');
      };
      var pkg = meta('centelha-conta-pkg');
      if (!pkg) {
        try { store().removeItem(key); } catch (err) { /* sem armazenamento: nada a apagar */ }
        location.assign(base);
        return;
      }
      // a conta sai pelo cliente: renova o que precisar, avisa o servidor e apaga a sessão daqui
      import(pkg)
        .then(function (m) { return m.default().then(function () { return m.conta_sair(); }); })
        .then(function (message) { if (message) fail(message); else location.assign(base); })
        .catch(function () { fail(''); });
    });
    return;
  }
  if (meta('centelha-exige-login') !== null) {
    // `entrar/?proximo=<a página>`, o caminho com a consulta, como o `exigirLogin` do site atual
    location.replace(base + 'entrar/?proximo=' + encodeURIComponent(location.pathname + location.search));
  }
})();
