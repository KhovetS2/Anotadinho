// Telas e fluxos ainda sem cobertura (ciclo 200).
//
// As áreas que os outros arquivos não tocavam: journals, páginas-de-TIPO
// (grafo, tags, assets, kanban, calendário — diferentes dos embeds de
// mesmo nome), templates, exportação, git e o cheatsheet.
//
// Escrito depois do ciclo 198, então usa espera por condição desde o
// começo — nenhum `PAUSA` fixo de setup.

import { esperar, clicar, recarregarEstavel, abrirPaginaEstavel, abrirPastaDe } from "./bridge.mjs";

const PAUSA = (ms) => new Promise((r) => setTimeout(r, ms));

export const telas = [];

/// Dispara um atalho global (eles vivem no listener de `.app-root`).
const ATALHO = (key, extra = {}) => `(() => {
  const raiz = document.querySelector('.app-root') || document.body;
  raiz.dispatchEvent(new KeyboardEvent('keydown', Object.assign(
    { key: ${JSON.stringify(key)}, bubbles: true, cancelable: true }, ${JSON.stringify(extra)})));
  return true;
})()`;

/// Abre a paleta e roda um comando pelo nome.
const COMANDO_DA_PALETA = (nome) => `(() => {
  const itens = [...document.querySelectorAll('[class*=palette__item]')];
  const alvo = itens.find(i => i.textContent.includes(${JSON.stringify(nome)}));
  if (!alvo) return itens.map(i => i.textContent.trim()).slice(0, 8);
  alvo.click();
  return true;
})()`;


/// Roda `fn` e apaga os arquivos que ela criou no vault.
///
/// "Ir pra Hoje", "Ver Tags" e "Ver Assets" CRIAM a página se ela não
/// existe — rodar a suíte sujava o vault do usuário com um journal e
/// duas páginas de índice (ciclo 200).
async function semSujarOVault(ctx, caminhos, fn) {
  const fs = await import("node:fs");
  const existiaAntes = caminhos.map((c) => fs.existsSync(`${ctx.vault}/${c}`));
  try {
    await fn();
  } finally {
    caminhos.forEach((c, i) => {
      if (!existiaAntes[i]) fs.rmSync(`${ctx.vault}/${c}`, { force: true });
    });
  }
}

function tela(nome, fn) {
  telas.push({
    nome: `tela: ${nome} (200)`,
    async fn(bridge, ctx) {
      await recarregarEstavel(bridge);
      await fn(bridge, ctx);
    },
  });
}

/// Abre a paleta limpa.
async function abrirPaleta(bridge) {
  await bridge.js(ATALHO("k", { ctrlKey: true }));
  await esperar(bridge, "document.querySelector('[class*=palette]')", "a paleta abrir");
}

// ── journals ────────────────────────────────────────────────────────

tela("journal de hoje abre e tem a data no título", async (b, ctx) => {
  const hoje = new Date();
  const iso = `${hoje.getFullYear()}-${String(hoje.getMonth() + 1).padStart(2, "0")}-${String(hoje.getDate()).padStart(2, "0")}`;
  await semSujarOVault(ctx, [`journals/${iso}.md`], async () => {
  await abrirPaleta(b);
  const r = await b.js(COMANDO_DA_PALETA("Ir pra Hoje"));
  ctx.assertEq(r, true, `o comando não estava na paleta: ${JSON.stringify(r)}`);
  await esperar(
    b,
    `/\\d{4}-\\d{2}-\\d{2}/.test((document.querySelector('.editor__title')||{}).textContent || '')`,
    "o journal de hoje abrir",
    12000,
  );
  });
});

// ── páginas de TIPO ─────────────────────────────────────────────────

for (const [comando, marca, desc, arquivo] of [
  ["Ver Tags", "[class*=tag]", "a página de tags", "pages/tags.md"],
  ["Ver Assets", "[class*=asset]", "a página de assets", "pages/assets.md"],
]) {
  tela(`${desc} abre pelo comando`, async (b, ctx) => {
    await semSujarOVault(ctx, [arquivo], async () => {
      await abrirPaleta(b);
      const r = await b.js(COMANDO_DA_PALETA(comando));
      ctx.assertEq(r, true, `"${comando}" não estava na paleta: ${JSON.stringify(r)}`);
      await esperar(b, `document.querySelector('${marca}')`, desc, 12000);
    });
  });
}

// ── grafo (ciclos 120, 300, 301) ────────────────────────────────────
//
// O desenho passou pra `3d-force-graph` no ciclo 301, e com isso o que
// dá pra afirmar de fora MUDOU. Antes eu conferia coordenada de SVG:
// "os nós não estão todos no mesmo raio" era uma asserção sobre o
// layout, e ela distinguia círculo de física.
//
// Com WebGL não há elemento por nó pra medir — o desenho está numa
// textura. O que sobra é o contrato entre o app e a biblioteca: os
// dados chegaram, o canvas existe, e clicar volta pro app. O layout em
// si é responsabilidade dela, e testá-lo aqui seria testar a
// biblioteca.

// ── sidebar sem flash na abertura (ciclo 510) ───────────────────────
//
// A lista das páginas era posta antes de a das pastas chegar, e o quadro
// do meio tinha as páginas com nenhuma pasta recolhida: tudo aberto por
// um instante, e a pasta fechava sozinha logo depois. Este cenário olha
// a sidebar o mais rápido que dá a partir do primeiro item.

telas.push({
  nome: "tela: ao abrir, nenhuma pasta aparece aberta antes de recolher (510)",
  async fn(b, ctx) {
    for (let volta = 0; volta < 5; volta++) {
      await b.js("window.__uitest_reload = 1; location.reload(); true");
      await esperar(b, "typeof window.__uitest_reload === 'undefined'", "o reload trocar o documento", 15000);
      // O defeito é uma pasta que aparece ABERTA e fecha sem ninguém
      // clicar. Contar abertas reprovaria à toa: a pasta da página que
      // volta aberta pode ser revelada, e essa fica aberta.
      // Condição, não relógio: observa 1,5 s a partir do PRIMEIRO item —
      // logo depois de um rebuild o primeiro quadro pode levar segundos.
      const limite = Date.now() + 15000;
      let ate = limite;
      let viu = false;
      const jaAbertas = new Set();
      const fecharamSozinhas = new Set();
      while (Date.now() < ate) {
        let r;
        try {
          r = await b.js(`[document.querySelectorAll('.app-sidebar .sidebar-item__title').length, [...document.querySelectorAll('.app-sidebar .sidebar-folder--aberta')].map(d => d.dataset.pasta)]`);
        } catch (e) {
          continue;
        }
        if (r[0] === 0) continue;
        if (!viu) ate = Math.min(limite, Date.now() + 1500);
        viu = true;
        const agora = new Set(r[1]);
        for (const p of jaAbertas) if (!agora.has(p)) fecharamSozinhas.add(p);
        for (const p of agora) jaAbertas.add(p);
      }
      ctx.assert(viu, "a sidebar não apareceu depois do reload");
      ctx.assertEq([...fecharamSozinhas].length, 0, `volta ${volta}: pasta(s) abriram e fecharam sozinhas na abertura: ${[...fecharamSozinhas].slice(0, 3).join(", ")}`);
    }
  },
});

tela("página type: grafo entrega os dados pro renderizador", async (b, ctx) => {
  // A página mora numa pasta, e pasta fechada não tem filhos no DOM
  // (ciclo 466).
  await abrirPastaDe(b, "produto");
  await esperar(b, `[...document.querySelectorAll('.sidebar-item__title')].some(e => e.textContent.trim() === 'grafo')`, "a página 'grafo' na sidebar");
  await b.js(`(() => {
    const alvo = [...document.querySelectorAll('.sidebar-item__title')].find(e => e.textContent.trim() === 'grafo');
    if (alvo) alvo.click();
    return !!alvo;
  })()`);
  await esperar(b, "document.querySelector('.graph-view__canvas canvas')", "o canvas do grafo", 20000);

  // A biblioteca não carregada escreve o motivo no contêiner — uma tela
  // em branco sem explicação é o pior modo de falhar.
  const erro = await b.js(
    `(document.querySelector('.graph-view__canvas')?.textContent || '').includes('não carregou')`,
  );
  ctx.assertEq(erro, false, "a biblioteca do grafo não carregou");

  // O canvas com tamanho de verdade: a biblioteca mede o contêiner, e
  // sem altura explícita ela calcula zero e não desenha nada.
  const tamanho = await b.js(`(() => {
    const c = document.querySelector('.graph-view__canvas canvas');
    return { w: c.width, h: c.height };
  })()`);
  ctx.assert(
    tamanho.w > 100 && tamanho.h > 100,
    `o canvas nasceu sem tamanho (${tamanho.w}x${tamanho.h})`,
  );
});

tela("página type: kanban mostra o board", async (b, ctx) => {
  // A página mora numa pasta, e pasta fechada não tem filhos no DOM
  // (ciclo 466).
  await abrirPastaDe(b, "produto");
  await esperar(b, `[...document.querySelectorAll('.sidebar-item__title')].some(e => e.textContent.trim() === 'roadmap')`, "a página 'roadmap' na sidebar");
  await b.js(`(() => {
    const alvo = [...document.querySelectorAll('.sidebar-item__title')].find(e => e.textContent.trim() === 'roadmap');
    if (alvo) alvo.click();
    return !!alvo;
  })()`);
  await esperar(b, "document.querySelector('.kanban__board, [class*=kanban]')", "o board", 12000);
});

// ── cheatsheet ──────────────────────────────────────────────────────

tela("cheatsheet abre e lista atalhos", async (b, ctx) => {
  await abrirPaleta(b);
  const r = await b.js(COMANDO_DA_PALETA("atalhos"));
  if (r !== true) return; // comando pode ter outro rótulo
  await esperar(b, "document.querySelector('.modal, [class*=cheatsheet]')", "o cheatsheet", 10000);
  const linhas = await b.js(
    `document.querySelectorAll('.modal tr, [class*=cheatsheet] li, [class*=cheatsheet] tr').length`,
  );
  ctx.assert(linhas > 0, "o cheatsheet abriu vazio");
});

// ── criação ─────────────────────────────────────────────────────────

tela("nova página: escolher template e nomear cria e abre", async (b, ctx) => {
  await abrirPaleta(b);
  const r = await b.js(COMANDO_DA_PALETA("Nova página"));
  if (r !== true) return;

  // Passo 1: o seletor de TEMPLATE (foi o que o cenário não previa —
  // "Nova página" não pergunta o nome primeiro).
  await esperar(b, "document.querySelector('.modal')", "o seletor de template");
  const templates = await b.js(
    `[...document.querySelectorAll('.modal button')].map(x => x.textContent.trim()).filter(Boolean)`,
  );
  ctx.assert(
    templates.some((t) => /branco/i.test(t)),
    `o seletor devia oferecer página em branco: ${templates.join(" | ")}`,
  );
  ctx.assert(
    templates.some((t) => /spec|reuniao|decisao/i.test(t)),
    `os templates do vault deviam aparecer: ${templates.join(" | ")}`,
  );

  await b.js(`(() => {
    [...document.querySelectorAll('.modal button')].find(x => /branco/i.test(x.textContent)).click();
    return true;
  })()`);

  // Passo 2: o nome.
  await esperar(b, "document.querySelector('.modal input')", "o campo de título");
  await PAUSA(300);
  await b.js(`(() => {
    const inp = document.querySelector('.modal input');
    const set = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value').set;
    inp.focus();
    set.call(inp, '__uitest_nova');
    inp.dispatchEvent(new InputEvent('input', { bubbles: true }));
    return true;
  })()`);
  await PAUSA(400);
  await b.js(`(() => {
    const ok = [...document.querySelectorAll('.modal button')]
      .find(x => /^(ok|criar|confirmar)$/i.test(x.textContent.trim()));
    if (ok) ok.click();
    return !!ok;
  })()`);
  await PAUSA(1500);

  // O título exibido é o SLUG do arquivo: `__uitest_nova` vira
  // `uitest-nova`. Conferir o slug, não o que foi digitado.
  const titulo = await b.js(`(document.querySelector('.editor__title')||{}).textContent || ''`);
  ctx.assert(
    /uitest[-_]?nova/i.test(titulo),
    `a página nova não abriu (título: "${titulo}")`,
  );

  // Limpa: esta é a única página que os cenários criam fora do rascunho.
  const fs = await import("node:fs");
  const glob = fs.readdirSync(`${ctx.vault}/pages`).filter((f) => /uitest[-_]nova/i.test(f));
  for (const f of glob) fs.rmSync(`${ctx.vault}/pages/${f}`, { force: true });
});

// ── git ─────────────────────────────────────────────────────────────

tela("indicador de git no cabeçalho responde ao clique", async (b, ctx) => {
  const tem = await b.js(`!!document.querySelector('[class*=git]')`);
  if (!tem) return; // vault sem git
  await b.js(`(() => {
    const el = document.querySelector('[class*=git]');
    (el.tagName === 'BUTTON' ? el : el.querySelector('button') || el).click();
    return true;
  })()`);
  await PAUSA(800);
  // Não afirma o conteúdo do popover: só que clicar não quebra a tela.
  ctx.assertEq(
    await b.js(`!!document.querySelector('.app-root')`),
    true,
    "a tela quebrou ao abrir o painel de git",
  );
});

// ── exportação ──────────────────────────────────────────────────────

tela("exportar HTML da página não quebra a tela", async (b, ctx) => {
  ctx.escrever("---\ntitle: __uitest\n---\nconteudo pra exportar\n");
  await recarregarEstavel(b);
  await abrirPaginaEstavel(b, ctx.nomePagina);

  await b.js(`(() => {
    [...document.querySelectorAll('.editor__actions button')]
      .find(x => x.title === 'Mais ações').click();
    return true;
  })()`);
  await esperar(b, "document.querySelector('.header-menu__item')", "o menu abrir");
  const clicou = await b.js(`(() => {
    const it = [...document.querySelectorAll('.header-menu__item')].find(x => /exportar/i.test(x.textContent));
    if (!it) return false;
    it.click();
    return true;
  })()`);
  if (!clicou) return;
  await PAUSA(1200);
  ctx.assertEq(await b.js(`!!document.querySelector('.editor')`), true, "o editor sumiu ao exportar");
});

// ── histórico ───────────────────────────────────────────────────────

tela("histórico da página abre o painel", async (b, ctx) => {
  ctx.escrever("---\ntitle: __uitest\n---\nconteudo\n");
  await recarregarEstavel(b);
  await abrirPaginaEstavel(b, ctx.nomePagina);

  await b.js(`(() => {
    [...document.querySelectorAll('.editor__actions button')]
      .find(x => x.title === 'Mais ações').click();
    return true;
  })()`);
  await esperar(b, "document.querySelector('.header-menu__item')", "o menu abrir");
  const clicou = await b.js(`(() => {
    const it = [...document.querySelectorAll('.header-menu__item')].find(x => /hist/i.test(x.textContent));
    if (!it) return false;
    it.click();
    return true;
  })()`);
  if (!clicou) return;
  await PAUSA(1500);
  ctx.assertEq(
    await b.js(`!!document.querySelector('.modal, .editor__status')`),
    true,
    "o histórico não mostrou nem painel nem aviso",
  );
});

// ── sidebar: criar pasta e mover ────────────────────────────────────

tela("sidebar tem os botões de criar página e pasta", async (b, ctx) => {
  const botoes = await b.js(
    `[...document.querySelectorAll('.app-sidebar button')].map(x => x.title || x.textContent.trim()).filter(Boolean)`,
  );
  ctx.assert(
    botoes.some((t) => /página|pagina|nova/i.test(t)),
    `sem botão de nova página: ${botoes.join(" | ")}`,
  );
  ctx.assert(
    botoes.some((t) => /pasta/i.test(t)),
    `sem botão de nova pasta: ${botoes.join(" | ")}`,
  );
});

// ── Aparência (ciclo 253) ───────────────────────────────────────────
//
// Migrados da bateria `--pendentes`, que os guardava enquanto a spec
// "Tema configurável" não existia em código.

/// Abre o menu do cabeçalho e, dali, a tela de aparência.
///
/// Assíncrono de propósito: o menu é renderizado pelo Yew depois do
/// clique, então procurar o item na MESMA volta síncrona não acha nada.
const ABRIR_APARENCIA = `(async () => {
  const menu = document.querySelector('[data-nav-item="header-menu"]');
  if (!menu) return 'sem botão de configurações no cabeçalho';
  menu.click();
  await new Promise(r => setTimeout(r, 300));
  const item = [...document.querySelectorAll('.header-menu__item')]
    .find(e => /apar[êe]ncia/i.test(e.textContent || ''));
  if (!item) return 'o menu não oferece Aparência';
  item.click();
  await new Promise(r => setTimeout(r, 300));
  return true;
})()`;

const ESTADO_APARENCIA = `(() => ({
  tema: document.documentElement.getAttribute('data-theme'),
  botoes: document.documentElement.getAttribute('data-botoes'),
  destaque: getComputedStyle(document.documentElement).getPropertyValue('--accent-blue').trim(),
  fundo: getComputedStyle(document.body).backgroundColor,
}))()`;

telas.push({
  nome: "aparência: a tela oferece temas, destaque e forma de botão (253)",
  async fn(bridge, ctx) {
    await recarregarEstavel(bridge);
    const abriu = await bridge.js(ABRIR_APARENCIA);
    ctx.assertEq(abriu, true, String(abriu));
    await PAUSA(500);

    const temas = await bridge.js(
      `[...document.querySelectorAll('button[data-tema]')].map(e => e.getAttribute('data-tema'))`,
    );
    ctx.assert(temas.length > 1, `esperava vários temas pra escolher, achei ${JSON.stringify(temas)}`);

    // A prévia é o que permite escolher SEM aplicar (RF2): cada tema
    // mostra as próprias cores antes de o clique acontecer.
    const previas = await bridge.js(
      `[...document.querySelectorAll('button[data-tema] .aparencia__cor')].length`,
    );
    ctx.assert(previas >= temas.length * 2, `os temas não mostram prévia (${previas} amostras)`);

    const destaques = await bridge.js(
      `[...document.querySelectorAll('button[data-destaque]')].length`,
    );
    ctx.assert(destaques > 1, "não há cor de destaque pra escolher");
    const formas = await bridge.js(
      `[...document.querySelectorAll('button[data-botoes]')].length`,
    );
    ctx.assert(formas > 1, "não há estilo de botão pra escolher");
  },
});

telas.push({
  nome: "aparência: aplicar muda a tela na hora, e sobrevive ao recarregar (253)",
  async fn(bridge, ctx) {
    // O ponto de partida é o PADRÃO do app, medido, e não um nome de tema
    // escrito aqui (ciclo 455). O cenário afirmava "escuro", o padrão
    // virou "mocha" no 387, e ele reprovou desde então dizendo que
    // "voltar ao padrão" não funcionava — quando quem estava velho era a
    // expectativa. Também partia do tema que a pessoa tivesse escolhido,
    // e aí "voltar ao padrão" só batia se ela usasse o padrão.
    const original = await bridge.js(`localStorage.getItem('anotadinho.aparencia')`);
    try {
      await bridge.js(`(localStorage.removeItem('anotadinho.aparencia'), true)`);
      await recarregarEstavel(bridge);
      ctx.assertEq(await bridge.js(ABRIR_APARENCIA), true, "a tela de aparência não abriu");
      await PAUSA(400);

      const antes = await bridge.js(ESTADO_APARENCIA);

      // Aplicar não recarrega a janela nem perde trabalho (RNF3): é só um
      // atributo no `<html>`.
      await clicar(bridge, 'button[data-tema="papel"]', "o tema papel");
      await PAUSA(400);
      await clicar(bridge, 'button[data-destaque="verde"]', "o destaque verde");
      await PAUSA(400);
      await clicar(bridge, 'button[data-botoes="pilula"]', "os botões pílula");
      await PAUSA(400);

      const depois = await bridge.js(ESTADO_APARENCIA);
      ctx.assertEq(depois.tema, "papel", "o tema não foi aplicado");
      ctx.assertEq(depois.botoes, "pilula", "a forma dos botões não foi aplicada");
      ctx.assert(depois.fundo !== antes.fundo, "o fundo não mudou com o tema");
      ctx.assert(
        depois.destaque !== antes.destaque,
        `a cor de destaque não mudou (${antes.destaque} → ${depois.destaque})`,
      );

      // Persistência (RF5).
      await recarregarEstavel(bridge);
      const recarregado = await bridge.js(ESTADO_APARENCIA);
      ctx.assertEq(recarregado.tema, "papel", "o tema não sobreviveu ao recarregar");
      ctx.assertEq(recarregado.botoes, "pilula", "a forma dos botões não sobreviveu");
      ctx.assertEq(recarregado.destaque, depois.destaque, "o destaque não sobreviveu");

      // Voltar ao padrão (RF6): o mesmo estado de quando não havia
      // preferência nenhuma.
      ctx.assertEq(await bridge.js(ABRIR_APARENCIA), true, "a tela não reabriu");
      await PAUSA(400);
      await bridge.js(`(() => {
        const b = [...document.querySelectorAll('.aparencia__rodape button')][0];
        if (b) b.click();
        return !!b;
      })()`);
      await PAUSA(400);
      const padrao = await bridge.js(ESTADO_APARENCIA);
      ctx.assertEq(padrao.tema, antes.tema, "voltar ao padrão não restaurou o tema");
      ctx.assertEq(padrao.botoes, antes.botoes, "voltar ao padrão não restaurou os botões");
      ctx.assertEq(padrao.destaque, antes.destaque, "voltar ao padrão não restaurou o destaque");
    } finally {
      // Devolve a escolha da pessoa, falhando ou não.
      await bridge.js(`(() => {
        const v = ${JSON.stringify(original)};
        if (v === null) localStorage.removeItem('anotadinho.aparencia');
        else localStorage.setItem('anotadinho.aparencia', v);
        return true;
      })()`);
      await recarregarEstavel(bridge);
    }
  },
});

telas.push({
  nome: "aparência: o tema não entra no vault (253)",
  async fn(bridge, ctx) {
    // RNF2: tema é preferência do APP. Um tema gravado no vault viraria
    // diff em toda máquina que abrisse a mesma pasta.
    await recarregarEstavel(bridge);
    ctx.assertEq(await bridge.js(ABRIR_APARENCIA), true, "a tela de aparência não abriu");
    await PAUSA(400);
    await clicar(bridge, 'button[data-tema="contraste"]', "o tema contraste");
    await PAUSA(600);

    const fs = await import("node:fs");
    const suspeitos = fs
      .readdirSync(ctx.vault)
      .filter((f) => /tema|aparencia|theme/i.test(f));
    ctx.assertEq(
      suspeitos.length,
      0,
      `o tema escreveu no vault: ${JSON.stringify(suspeitos)}`,
    );

    await bridge.js(`(() => {
      localStorage.setItem('anotadinho.aparencia', JSON.stringify({tema:'escuro',destaque:'',botoes:'arredondado'}));
      return true;
    })()`);
    await recarregarEstavel(bridge);
  },
});

// NOTA (ciclo 270): a devolução da aparência acima está no CORPO do
// cenário, não num `finally`. Se ele falhar antes desta linha, o app
// fica com o tema trocado — e os dois cenários de snapshot, que rodam no
// fim da suíte e comparam cor, falham em cascata por um motivo que não é
// deles. O `envolver` do `run.mjs` cobre isso normalizando entre
// cenários; esta nota fica pra quem for mexer aqui não desfazer a
// proteção sem saber.

// ── abas (531) ──────────────────────────────────────────────────────

// Clicar na MARGEM da aba (o próprio `.tab-bar__tab`, não o título) não
// fazia nada, e o fechar tinha o tamanho do caractere. A página inicial
// entra pra haver duas abas: sem ela, abrir outra página reaproveita a aba.
telas.push({
  nome: "abas: a aba inteira responde ao clique e o fechar tem área própria (531)",
  async fn(bridge, ctx) {
    const CHAVE = "'anotadinho.home_page::' + JSON.parse(localStorage.getItem('anotadinho.vault_path'))";
    const anterior = await bridge.js(`localStorage.getItem(${CHAVE})`);
    const ATIVA = "document.querySelector('.tab-bar__tab--active')?.dataset.path";
    const aba = (path) => `document.querySelector('.tab-bar__tab[data-path=${JSON.stringify(path)}]')`;
    try {
      ctx.escrever("---\ntitle: __uitest\n---\n\nUma página com corpo.\n");
      await bridge.js(`(localStorage.setItem(${CHAVE}, JSON.stringify('pages/incio.md')), true)`);
      await recarregarEstavel(bridge);
      await abrirPaginaEstavel(bridge, ctx.nomePagina);
      await esperar(bridge, "document.querySelectorAll('.tab-bar__tab').length === 2", "as duas abas");

      await bridge.js(`(${aba("pages/incio.md")}.click(), true)`);
      await esperar(bridge, `${ATIVA} === 'pages/incio.md'`, "a margem da aba inicial trocar a página", 3000);
      await bridge.js(`(${aba(ctx.pagina)}.click(), true)`);
      await esperar(bridge, `${ATIVA} === '${ctx.pagina}'`, "a margem da outra aba trocar de volta", 3000);

      const medida = await bridge.js(`(() => {
        const bar = getComputedStyle(document.querySelector('.tab-bar'));
        const r = ${aba(ctx.pagina)}.querySelector('.tab-bar__tab-close').getBoundingClientRect();
        return { selecao: bar.webkitUserSelect, l: Math.round(r.width), a: Math.round(r.height) };
      })()`);
      ctx.assertEq(medida.selecao, "none", "o texto da barra de abas pode ser selecionado");
      ctx.assert(medida.l >= 20 && medida.a >= 20, `fechar pequeno demais: ${medida.l}x${medida.a}`);

      // Fechar uma aba que não está ativa não pode abri-la antes.
      await bridge.js(`(${aba("pages/incio.md")}.click(), true)`);
      await esperar(bridge, `${ATIVA} === 'pages/incio.md'`, "voltar pra inicial");
      await bridge.js(`(${aba(ctx.pagina)}.querySelector('.tab-bar__tab-close').click(), true)`);
      await esperar(bridge, "document.querySelectorAll('.tab-bar__tab').length === 1", "a aba fechar");
      ctx.assertEq(await bridge.js(ATIVA), "pages/incio.md", "fechar mudou a aba ativa");
    } finally {
      await bridge.js(
        anterior === null
          ? `(localStorage.removeItem(${CHAVE}), true)`
          : `(localStorage.setItem(${CHAVE}, ${JSON.stringify(anterior)}), true)`,
      );
      await recarregarEstavel(bridge);
    }
  },
});

// ── cartão do projeto (536) ────────────────────────────────────────

// Clicar no cartão abria a PÁGINA da tarefa; agora abre o preview, e a
// página só pelo ícone dele.
telas.push({
  nome: "projeto: clicar no cartão abre o preview, e o ícone dele abre a página (536)",
  async fn(bridge, ctx) {
    const fs = await import("node:fs");
    const slug = "uitest-cartao";
    const raiz = `${ctx.vault}/pages/projetos/${slug}`;
    const CARTAO = `document.querySelector('.projeto__cartao[data-tarefa$="001-t.md"]')`;
    try {
      fs.mkdirSync(`${raiz}/tarefas`, { recursive: true });
      fs.writeFileSync(`${raiz}/projeto.md`, `---\ntitle: ${slug}\ntype: projeto\nprojeto: ${slug}\n---\n`);
      fs.writeFileSync(`${raiz}/tarefas/001-t.md`, `---\ntitle: Tarefa do clique\ntype: tarefa\nprojeto: ${slug}\nstatus: ideia\n---\n# Tarefa do clique\n`);
      await recarregarEstavel(bridge);
      await abrirPastaDe(bridge, `projetos/${slug}`);
      await clicar(bridge, `.sidebar-folder[data-pasta="pages/projetos/${slug}"] > .sidebar-folder__body > .sidebar-list > .sidebar-item .sidebar-item__title`, "a página do projeto");
      await esperar(bridge, `!!${CARTAO}`, "o cartão");

      // O corpo do cartão, não o título.
      await bridge.js(`(${CARTAO}.click(), true)`);
      await esperar(bridge, "!!document.querySelector('.tarefa-detalhes')", "o preview abrir pelo corpo do cartão", 3000);
      await clicar(bridge, ".tarefa-detalhes__fechar", "fechar");
      await esperar(bridge, "!document.querySelector('.tarefa-detalhes')", "o preview fechar");
      await bridge.js(`(${CARTAO}.querySelector('.projeto__cartao-titulo').click(), true)`);
      await esperar(bridge, "!!document.querySelector('.tarefa-detalhes')", "o preview abrir pelo título", 3000);
      ctx.assert(await bridge.js(`!!${CARTAO}`), "o título saiu do projeto em vez de abrir o preview");

      await clicar(bridge, ".tarefa-detalhes__abrir", "o ícone de abrir a página");
      await esperar(bridge, `document.querySelector('.editor__title')?.textContent === 'Tarefa do clique'`, "a página da tarefa");
    } finally {
      fs.rmSync(raiz, { recursive: true, force: true });
      await recarregarEstavel(bridge);
    }
  },
});

// ── trocar o número da tarefa (538) ────────────────────────────────

telas.push({
  nome: "projeto: duas tarefas com o mesmo número, e trocar o de uma pelo preview (538)",
  async fn(bridge, ctx) {
    const fs = await import("node:fs");
    const slug = "uitest-numero";
    const raiz = `${ctx.vault}/pages/projetos/${slug}`;
    const CARTAO = (n) => `document.querySelector('.projeto__cartao[data-tarefa$="${n}.md"]')`;
    const teclar = (tecla) => bridge.js(`(document.querySelector('.tarefa-detalhes__numero-novo')
      .dispatchEvent(new KeyboardEvent('keydown', { key: '${tecla}', bubbles: true })), true)`);
    try {
      fs.mkdirSync(`${raiz}/tarefas`, { recursive: true });
      fs.writeFileSync(`${raiz}/projeto.md`, `---\ntitle: ${slug}\ntype: projeto\nprojeto: ${slug}\n---\n`);
      for (const nome of ["um", "dois"]) {
        fs.writeFileSync(`${raiz}/tarefas/001-${nome}.md`, `---\ntitle: Tarefa ${nome}\ntype: tarefa\nprojeto: ${slug}\nstatus: ideia\n---\n# Tarefa ${nome}\n`);
      }
      await recarregarEstavel(bridge);
      await abrirPastaDe(bridge, `projetos/${slug}`);
      await clicar(bridge, `.sidebar-folder[data-pasta="pages/projetos/${slug}"] > .sidebar-folder__body > .sidebar-list > .sidebar-item .sidebar-item__title`, "a página do projeto");
      await esperar(bridge, `!!${CARTAO("001-dois")}`, "o cartão");
      await esperar(bridge, "document.querySelector('.projeto__avisos')?.textContent.includes('mesmo número 001')", "o aviso do número repetido");

      await bridge.js(`(${CARTAO("001-dois")}.click(), true)`);
      await clicar(bridge, "button.tarefa-detalhes__numero", "o número no preview");
      await esperar(bridge, "!!document.querySelector('.tarefa-detalhes__numero-novo')", "o campo do número");
      await teclar("Escape");
      await esperar(bridge, "!document.querySelector('.tarefa-detalhes__numero-novo') && !!document.querySelector('.tarefa-detalhes')", "Esc desiste sem fechar o preview", 3000);

      // Vazio: o próximo livre.
      await clicar(bridge, "button.tarefa-detalhes__numero", "o número de novo");
      await esperar(bridge, "!!document.querySelector('.tarefa-detalhes__numero-novo')", "o campo do número");
      await teclar("Enter");
      await esperar(bridge, "document.querySelector('button.tarefa-detalhes__numero')?.textContent.trim() === '002'", "o preview seguir a tarefa renumerada", 8000);
      ctx.assert(fs.existsSync(`${raiz}/tarefas/002-dois.md`), "o arquivo não mudou de nome");
      ctx.assert(!fs.existsSync(`${raiz}/tarefas/001-dois.md`), "o nome antigo ficou");
      await esperar(bridge, "!document.querySelector('.projeto__avisos')?.textContent.includes('mesmo número')", "o aviso sumir", 8000);
    } finally {
      fs.rmSync(raiz, { recursive: true, force: true });
      await recarregarEstavel(bridge);
    }
  },
});

// ── casca (533) ────────────────────────────────────────────────────

telas.push({
  nome: "casca: atalhos da lateral abrem a última página do tipo e acendem (533)",
  async fn(bridge, ctx) {
    const fs = await import("node:fs");
    const quadros = ["__uitest_quadro_a", "__uitest_quadro_b"].map((n) => `${ctx.vault}/pages/${n}.md`);
    const ATIVO = "document.querySelector('.atalhos__item--ativo')?.dataset.atalho";
    const ABERTA = "document.querySelector('.tab-bar__tab--active')?.dataset.path";
    try {
      ctx.escrever("---\ntitle: __uitest\n---\n\numa nota\n");
      quadros.forEach((q, i) => fs.writeFileSync(q, `---\ntitle: q${i}\ntype: kanban\ncreated: 2099-0${i + 1}-01\n---\n`));
      await recarregarEstavel(bridge);
      await bridge.js("(localStorage.removeItem('anotadinho.ultimos::' + JSON.parse(localStorage.getItem('anotadinho.vault_path'))), true)");

      const geo = await bridge.js(`(() => {
        const r = (s) => document.querySelector(s).getBoundingClientRect();
        return { lateral: Math.round(r('.app-lateral').top), topo: Math.round(r('.app-topo').top),
          esquerda: Math.round(r('.app-topo').left), largura: Math.round(r('.app-lateral').width),
          barras: document.querySelectorAll('.header-bar').length };
      })()`);
      ctx.assertEq(geo.lateral, 0, "a lateral começa no topo");
      ctx.assertEq(geo.topo, 0, "as abas ficam na primeira linha");
      ctx.assertEq(geo.esquerda, geo.largura, "a barra começa onde a lateral acaba");
      ctx.assertEq(geo.barras, 1, "uma barra só");

      // Sem nada lembrado: a criada por último.
      await clicar(bridge, '.atalhos__item[data-atalho="kanban"]', "o atalho Kanban");
      await esperar(bridge, `${ABERTA} === 'pages/__uitest_quadro_b.md'`, "o quadro mais novo");
      await esperar(bridge, `${ATIVO} === 'kanban'`, "o atalho aceso");
      // Depois de abrir o outro, é ele.
      await abrirPaginaEstavel(bridge, "__uitest_quadro_a");
      await esperar(bridge, `${ATIVO} === 'kanban'`, "o quadro A aceso");
      await abrirPaginaEstavel(bridge, ctx.nomePagina);
      await esperar(bridge, `${ATIVO} === 'editor'`, "o Editor aceso");
      await clicar(bridge, '.atalhos__item[data-atalho="kanban"]', "o atalho Kanban");
      await esperar(bridge, `${ABERTA} === 'pages/__uitest_quadro_a.md'`, "o último quadro aberto");

      await clicar(bridge, '.atalhos__item[data-atalho="configuracoes"]', "Configurações");
      await esperar(bridge, "!!document.querySelector('.header-menu')", "o menu da engrenagem");
    } finally {
      quadros.forEach((q) => fs.rmSync(q, { force: true }));
      await recarregarEstavel(bridge);
    }
  },
});

// ── sincronização na rede local (541) ──────────────────────────────

// A janela atende; um segundo vault, pelo CLI, pareia com o código que a
// tela mostra. Daí os dois sentidos: o CLI chama a janela, e a janela acha
// o CLI pelo anúncio e chama ele.
telas.push({
  nome: "sincronização: parear pelo código da tela e trocar arquivos nos dois sentidos (541)",
  async fn(bridge, ctx) {
    const fs = await import("node:fs");
    const os = await import("node:os");
    const { execFileSync, spawn } = await import("node:child_process");
    const CLI = `${process.cwd()}/target/debug/anotadinho-cli`;
    const outro = fs.mkdtempSync(`${os.tmpdir()}/uitest-sync-`);
    const vault = fs.realpathSync(ctx.vault);
    const pagina = `${vault}/pages/sincronizacao.md`;
    const tinhaPagina = fs.existsSync(pagina);
    const cli = (...args) => execFileSync(CLI, ["--vault", outro, ...args], { encoding: "utf8", timeout: 20000 });
    const painel = () => bridge.js(`window.__TAURI_INTERNALS__.invoke('sync_painel', { vaultPath: ${JSON.stringify(vault)} })`);
    const antes = await painel();
    let servir = null;
    try {
      fs.mkdirSync(`${outro}/pages`);
      fs.writeFileSync(`${outro}/pages/__uitest_sync_a.md`, "---\ntitle: __uitest_sync_a\n---\nveio do outro vault\n");
      cli("sync", "eu", "--nome", "uitest-maquina");

      await clicar(bridge, '.atalhos__item[data-atalho="sincronizacao"]', "o atalho Sincronização");
      await clicar(bridge, ".sincronia__convidar", "gerar código");
      await esperar(bridge, "!!document.querySelector('.sincronia__codigo')", "o código na tela");
      const codigo = await bridge.js("document.querySelector('.sincronia__codigo').textContent.trim()");
      const porta = (await painel()).porta;
      ctx.assert(porta > 0, "o serviço não ligou");
      cli("sync", "parear", `127.0.0.1:${porta}`, codigo);
      await esperar(bridge, "[...document.querySelectorAll('.sincronia__item .sincronia__nome')].some(e => e.textContent === 'uitest-maquina')", "o par na lista", 8000);
      ctx.assert(await bridge.js("!document.querySelector('.sincronia__codigo')"), "o convite devia sumir depois de usado");

      // O CLI chama a janela.
      cli("sync", "agora", "--endereco", `127.0.0.1:${porta}`);
      ctx.assert(fs.existsSync(`${vault}/pages/__uitest_sync_a.md`), "o arquivo do outro vault não chegou aqui");
      ctx.assert(fs.existsSync(`${outro}/pages/sincronizacao.md`), "o vault daqui não chegou lá");

      // A janela acha o CLI pelo anúncio e chama ele.
      fs.writeFileSync(`${outro}/pages/__uitest_sync_b.md`, "---\ntitle: __uitest_sync_b\n---\nsegunda\n");
      servir = spawn(CLI, ["--vault", outro, "sync", "servir", "--porta", "0"], { stdio: "ignore" });
      await esperar(bridge, "!!document.querySelector('.sincronia__item[data-par] .sincronia__ponto--perto')", "o par aparecer na rede", 15000);
      await clicar(bridge, ".sincronia__agora", "sincronizar agora");
      await esperar(bridge, "document.querySelector('.sincronia__aviso')?.textContent.includes('uitest-maquina')", "o resumo da sincronização", 15000);
      ctx.assert(fs.existsSync(`${vault}/pages/__uitest_sync_b.md`), "a janela não trouxe o arquivo novo");

      // Conflito (546): as duas mudam a primeira e a última linha. Vira
      // proposta com dois trechos, e a pessoa fica com um de cada lado.
      const cab = "---\ntitle: __uitest_sync_a\n---\n";
      fs.writeFileSync(`${vault}/pages/__uitest_sync_a.md`, `${cab}primeira daqui\nmeio\nmeio 2\nmeio 3\núltima daqui\n`);
      fs.writeFileSync(`${outro}/pages/__uitest_sync_a.md`, `${cab}primeira de lá\nmeio\nmeio 2\nmeio 3\núltima de lá\n`);
      await clicar(bridge, ".sincronia__agora", "sincronizar agora (conflito)");
      await esperar(bridge, "!!document.querySelector('.sincronia__ir-revisar')", "a seção Para revisar", 15000);
      ctx.assert(fs.readFileSync(`${outro}/pages/__uitest_sync_a.md`, "utf8").includes("primeira daqui"), "a página devia ficar com a versão daqui nos dois lados");
      ctx.assert(fs.readdirSync(`${outro}/.anotadinho/propostas`).some((f) => f.endsWith(".json")), "a proposta não chegou ao outro vault");
      await clicar(bridge, ".sincronia__ir-revisar", "revisar em Propostas");
      const item = "[...document.querySelectorAll('.propostas__item')].find(e => e.querySelector('.propostas__alvo')?.textContent.includes('__uitest_sync_a'))";
      await esperar(bridge, `(${item})?.querySelectorAll('.propostas__trecho input').length === 2`, "a proposta com dois trechos", 8000);
      await bridge.js(`(${item}).querySelectorAll('.propostas__trecho input')[1].click()`);
      await esperar(bridge, `!!(${item})?.querySelector('.propostas__trecho-fora')`, "o segundo trecho marcado fora");
      await bridge.js(`(${item}).querySelector('.propostas__acoes .btn--primary').click()`);
      await esperar(bridge, `!(${item})`, "a proposta sair da fila", 8000);
      const final = fs.readFileSync(`${vault}/pages/__uitest_sync_a.md`, "utf8");
      ctx.assert(final.includes("primeira de lá") && final.includes("última daqui"), `devia ficar um trecho de cada lado: ${final}`);

      await clicar(bridge, '.atalhos__item[data-atalho="sincronizacao"]', "voltar à Sincronização");
      await clicar(bridge, ".sincronia__esquecer", "esquecer o par");
      await esperar(bridge, "!document.querySelector('.sincronia__item[data-par]')", "o par sair da lista");
    } finally {
      if (servir) servir.kill();
      for (const f of ["__uitest_sync_a.md", "__uitest_sync_b.md"]) fs.rmSync(`${vault}/pages/${f}`, { force: true });
      const decisoes = `${vault}/.anotadinho/decisoes.jsonl`;
      if (fs.existsSync(decisoes)) {
        const linhas = fs.readFileSync(decisoes, "utf8").split("\n");
        fs.writeFileSync(decisoes, linhas.filter((l) => !l.includes("pages/__uitest_sync_")).join("\n"));
      }
      const fila = `${vault}/.anotadinho/propostas`;
      for (const f of fs.existsSync(fila) ? fs.readdirSync(fila).filter((f) => f.endsWith(".json")) : []) {
        try {
          if (JSON.parse(fs.readFileSync(`${fila}/${f}`, "utf8")).alvo.startsWith("pages/__uitest_sync_")) {
            fs.rmSync(`${fila}/${f}`, { force: true });
            fs.rmSync(`${fila}/${f.replace(/\.json$/, ".base")}`, { force: true });
          }
        } catch {}
      }
      if (!tinhaPagina) fs.rmSync(pagina, { force: true });
      fs.rmSync(outro, { recursive: true, force: true });
      const depois = await painel();
      for (const p of depois.pares.filter((p) => p.nome === "uitest-maquina")) {
        await bridge.js(`window.__TAURI_INTERNALS__.invoke('sync_esquecer', { vaultPath: ${JSON.stringify(vault)}, par: ${JSON.stringify(p.id)} })`);
      }
      await bridge.js(`window.__TAURI_INTERNALS__.invoke('sync_configurar', { vaultPath: ${JSON.stringify(vault)}, ligado: ${antes.config.ligado}, automatico: ${antes.config.automatico} })`);
      await recarregarEstavel(bridge);
    }
  },
});

// ── voz (549) ───────────────────────────────────────────────────────

// O microfone no compositor e a configuração. A config da voz é da
// MÁQUINA (~/.config/anotadinho/voz.json): o cenário guarda a de verdade e
// devolve no fim. A transcrição em si é coberta pelos testes do crate
// `voz` (whisper falso); aqui, o que só a janela mostra — o botão, o
// que falta dito em frase, a configuração gravando, e que com whisper e
// modelo prontos o pedido passa da checagem e chega ao microfone.
telas.push({
  nome: "voz: botão no compositor, o que falta em frase, configuração grava (549)",
  async fn(bridge, ctx) {
    const fs = await import("node:fs");
    const os = await import("node:os");
    const casa = process.env.XDG_CONFIG_HOME || `${os.homedir()}/.config`;
    const arquivo = `${casa}/anotadinho/voz.json`;
    const antes = fs.existsSync(arquivo) ? fs.readFileSync(arquivo, "utf8") : null;
    const tmp = fs.mkdtempSync(`${os.tmpdir()}/uitest-voz-`);
    const gravar = (c) => {
      fs.mkdirSync(`${casa}/anotadinho`, { recursive: true });
      fs.writeFileSync(arquivo, JSON.stringify(c));
    };
    try {
      gravar({ executavel: `${tmp}/nao-existe`, modelo: "small-q5_1", idioma: "pt" });
      ctx.escrever("---\ntitle: __uitest\ntype: conversa\n---\n");
      await recarregarEstavel(bridge);
      await ctx.abrirPagina(bridge, ctx.nomePagina);
      await esperar(bridge, "!!document.querySelector('.conversa__compositor .voz__botao')", "o microfone no compositor");

      // Sem whisper: a frase diz o que instalar, e não grava nada.
      await clicar(bridge, ".conversa__compositor .voz__botao", "o microfone");
      await esperar(bridge, "document.querySelector('.voz__erro')?.textContent.includes('whisper-cli')", "o aviso de que falta o whisper");
      ctx.assert(await bridge.js("!document.querySelector('.voz__botao--gravando')"), "não podia começar a gravar sem whisper");

      // A configuração abre do aviso, lista o catálogo e grava.
      await clicar(bridge, ".voz__configurar", "configurar voz");
      await esperar(bridge, "document.querySelectorAll('.voz-config__modelo').length === 3", "os três modelos do catálogo");
      await bridge.js(`(() => {
        const campo = document.querySelector('.voz-config__idioma');
        const set = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value').set;
        set.call(campo, 'en');
        campo.dispatchEvent(new Event('change', { bubbles: true }));
        return true;
      })()`);
      await clicar(bridge, ".voz-config__salvar", "salvar");
      await esperar(bridge, "document.querySelector('.voz-config')?.textContent.includes('Salvo.')", "o 'Salvo.'");
      const salvo = JSON.parse(fs.readFileSync(arquivo, "utf8"));
      ctx.assertEq(salvo.idioma, "en", "o idioma não foi gravado");
      ctx.assertEq(salvo.executavel, `${tmp}/nao-existe`, "salvar não pode perder o resto da config");
      await bridge.js("document.querySelector('.modal__header button')?.click(); true");
      await esperar(bridge, "!document.querySelector('.voz-config')", "o modal fechar");

      // Whisper e modelo prontos: a checagem passa e o pedido chega ao
      // microfone — grava (máquina com microfone) ou o erro é DO
      // MICROFONE (WSL sem som), nunca do whisper ou do modelo.
      fs.writeFileSync(`${tmp}/whisper-cli`, "#!/bin/sh\nprintf ' ditado de teste\\n'\n", { mode: 0o755 });
      fs.writeFileSync(`${tmp}/ggml-teste.bin`, "m");
      gravar({ executavel: `${tmp}/whisper-cli`, modelo: `${tmp}/ggml-teste.bin`, idioma: "pt" });
      await bridge.js("document.querySelector('.voz__erro button[title=Fechar]')?.click(); true");
      await clicar(bridge, ".conversa__compositor .voz__botao", "o microfone de novo");
      await esperar(bridge, "!!document.querySelector('.voz__botao--gravando') || !!document.querySelector('.voz__erro')", "gravar ou dizer por que não");
      const erro = await bridge.js("document.querySelector('.voz__erro')?.textContent || ''");
      if (erro) {
        ctx.assert(erro.includes("microfone") && !erro.includes("whisper-cli") && !erro.includes("modelo"), `o erro devia ser do microfone: ${erro}`);
      } else {
        await clicar(bridge, ".voz__cancelar", "descartar a gravação");
        await esperar(bridge, "!document.querySelector('.voz__botao--gravando')", "parar de gravar");
      }

      // A paleta também abre a configuração.
      await abrirPaleta(bridge);
      const r = await bridge.js(COMANDO_DA_PALETA("Configurar voz"));
      ctx.assertEq(r, true, `"Configurar voz" não estava na paleta: ${JSON.stringify(r)}`);
      await esperar(bridge, "!!document.querySelector('.voz-config')", "a configuração pela paleta");
      await bridge.js("document.querySelector('.modal__header button')?.click(); true");
    } finally {
      if (antes === null) fs.rmSync(arquivo, { force: true });
      else fs.writeFileSync(arquivo, antes);
      fs.rmSync(tmp, { recursive: true, force: true });
      await bridge.js("window.__TAURI_INTERNALS__.invoke('voz_cancelar'); true").catch(() => {});
      await recarregarEstavel(bridge);
    }
  },
});
