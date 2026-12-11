// A conta na casca do site (tarefa 081, ADR 0009): o link "Entrar" do menu vira "Sair · nome" quando há
// sessão, e uma página que exige login (`<meta name="centelha-exige-login">`) manda para `entrar/` quem não tem.
//
// Código mínimo e sem o cliente do Supabase: ao abrir a página só lê o que a sessão deixou no `localStorage`, na
// chave e no formato do `supabase-js` do site atual (R26); não renova, não pergunta ao servidor e não confere a
// assinatura (quem decide o que a pessoa pode é o servidor, R22). O servidor só é chamado no clique em "Sair"
// (renovar a sessão, se vence em menos de 90 s, e avisar), feito aqui em JavaScript (tarefa 090) com o mesmo
// pedido e o mesmo desfecho do `signOut` do `supabase-js` do site atual. O cliente do pacote da conta
// (`centelha_conta`) só é baixado na página `entrar/` e nas telas de dados.
// Escrito em JavaScript, e não numa ilha do pacote comum, porque no pacote comum custava uns 3.400 B a mais com
// gzip em todas as páginas (medido na tarefa 081). É um arquivo à parte (`assets/account.js`, com `defer`),
// baixado uma vez e guardado pelo navegador; sem o Supabase configurado na página (os `<meta>`), não faz nada.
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
  // ---- Sair: o `signOut` do `supabase-js` (`scope=global`), na ordem do cliente do pacote da conta -----------
  // 1. a sessão que está guardada; se falta menos de 90 s para vencer, tenta renovar antes (`getSession`);
  // 2. avisa o servidor (`POST /auth/v1/logout?scope=global`, com o token de acesso); 401, 403, 404 e a sessão que o
  //    servidor já não tem (`session_not_found`) valem como saída; qualquer outra falha, inclusive a da rede, não
  //    segura ninguém aqui;
  // 3. apaga a sessão daqui (a chave, o `-code-verifier` e o `-user`), aconteça o que acontecer com o aviso.
  // Se a renovação falha por causa da rede e o token de acesso já venceu, a sessão fica guardada e o link diz isso.
  var API_VERSION = '2024-01-01';
  var UNREACHABLE = 'Não deu para falar com o servidor, e a sessão continua neste aparelho. Tente sair de novo.';
  var anon = (meta('centelha-supabase-anon') || '').trim();
  var apiUrl = url.trim().replace(/\/+$/, '');
  var headers = function (bearer) {
    return {
      'Content-Type': 'application/json;charset=UTF-8',
      'Authorization': 'Bearer ' + bearer,
      'apikey': anon,
      'X-Supabase-Api-Version': API_VERSION,
    };
  };
  var removeSession = function () {
    var s = store();
    if (!s) return;
    [key, key + '-code-verifier', key + '-user'].forEach(function (k) {
      try { s.removeItem(k); } catch (err) { /* sem armazenamento: nada a apagar */ }
    });
  };
  // `handleError` do `auth-js`: 500 a 504 e 520 a 530 se repetem; as outras recusas, não
  var retryable = function (res) {
    return (res.status >= 500 && res.status <= 504) || (res.status >= 520 && res.status <= 530);
  };
  var truthy = function (v) { return !!v && v !== '0'; };
  var refresh = function (current) {
    return fetch(apiUrl + '/auth/v1/token?grant_type=refresh_token', {
      method: 'POST',
      headers: headers(anon),
      body: JSON.stringify({ refresh_token: current.refresh_token }),
    }).then(function (res) {
      if (!res.ok) return { fail: { retryable: retryable(res) } };
      return res.text().then(function (body) {
        var d;
        try { d = JSON.parse(body); } catch (err) { return { fail: { retryable: true } }; }
        if (!d || typeof d !== 'object' || Array.isArray(d) || !d.access_token || !d.refresh_token || !d.expires_in) {
          return { fail: { retryable: false } };
        }
        return { access: d.access_token };
      });
    }, function () { return { fail: { retryable: true } }; });
  };
  // toda falha do aviso (recusa, 401, 404, rede, `session_not_found`) apaga a sessão e sai
  var logout = function (access) {
    var done = function () { removeSession(); return ''; };
    return fetch(apiUrl + '/auth/v1/logout?scope=global', { method: 'POST', headers: headers(access) }).then(done, done);
  };
  var signOut = function () {
    var current = session();
    if (!current || !anon || !/^(https:\/\/|http:\/\/(localhost|127\.0\.0\.1)(:[0-9]+)?([\/?#]|$))/.test(apiUrl)) {
      removeSession();
      return Promise.resolve('');
    }
    if (typeof current.access_token !== 'string') {
      removeSession();
      return Promise.resolve('');
    }
    var now = Date.now();
    var at = truthy(current.expires_at) ? Number(current.expires_at) * 1000 : null;
    if (at === null || at - now >= 90000) return logout(current.access_token);
    if (typeof current.refresh_token !== 'string') return Promise.resolve('');
    return refresh(current).then(function (r) {
      if (r.access) return logout(r.access);
      if (at > now) return logout(current.access_token);
      if (r.fail.retryable) return UNREACHABLE;
      removeSession();
      return '';
    });
  };

  var label = link.querySelector('.auth-label');
  var s = session();
  if (s) {
    var name = nameOf(s);
    if (label) label.textContent = name ? 'Sair · ' + name : 'Sair';
    link.setAttribute('href', '#');
    link.setAttribute('data-sessao', '');
    // "Minha Conta" (tarefa 106): só com sessão, sem pedir nada ao servidor
    var account = document.getElementById('conta-link');
    if (account) account.hidden = false;
    link.addEventListener('click', function (e) {
      e.preventDefault();
      var before = label ? label.textContent : '';
      if (label) label.textContent = 'Saindo…';
      var fail = function (message) {
        if (label) label.textContent = before;
        link.setAttribute('title', message || 'Não foi possível sair. Tente de novo.');
      };
      signOut().then(
        function (message) { if (message) fail(message); else location.assign(base); },
        function () { fail(''); }
      );
    });
    return;
  }
  if (meta('centelha-exige-login') !== null) {
    // `entrar/?proximo=<a página>`, o caminho com a consulta, como o `exigirLogin` do site atual
    location.replace(base + 'entrar/?proximo=' + encodeURIComponent(location.pathname + location.search));
  }
})();
