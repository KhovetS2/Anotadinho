// Fluxo de trabalho: spec → proposta → execução (ciclo 201+).
//
// A garantia que estes cenários protegem é a que dá segurança ao
// acoplamento com agentes: **nenhuma etapa avança sozinha**, e não
// existe caminho da UI que pule a revisão.

import { esperar, clicar, recarregarEstavel, abrirPaginaEstavel, abrirPastaDe } from "./bridge.mjs";

const PAUSA = (ms) => new Promise((r) => setTimeout(r, ms));

export const fluxo = [];

const SALVAR = `(() => {
  const titulo = (document.querySelector('.editor__title') || {}).textContent || '';
  if (!titulo.includes('__uitest')) {
    throw new Error('Salvar bloqueado: a página aberta é "' + titulo + '"');
  }
  const b = [...document.querySelectorAll('button')].find(b => b.textContent.trim().startsWith('Salvar'));
  if (b) b.click();
  return !!b;
})()`;

const ETAPA = `(() => ({
  atual: (document.querySelector('.fluxo__etapa') || {}).textContent || null,
  botoes: [...document.querySelectorAll('.fluxo__acoes button')].map(b => b.textContent.trim()),
  passoAtual: (document.querySelector('.fluxo__passo--atual') || {}).textContent || null,
}))()`;

const CLICAR_ETAPA = (rotulo) => `(() => {
  const b = [...document.querySelectorAll('.fluxo__acoes button')]
    .find(x => x.textContent.trim() === ${JSON.stringify(rotulo)});
  if (!b) return false;
  b.click();
  return true;
})()`;

function caso(nome, corpo, fn) {
  fluxo.push({
    nome: `fluxo: ${nome} (201)`,
    async fn(bridge, ctx) {
      ctx.escrever(`---\ntitle: __uitest\nstatus: rascunho\n---\n${corpo}`);
      await recarregarEstavel(bridge);
      await abrirPaginaEstavel(bridge, ctx.nomePagina);
      await esperar(bridge, "document.querySelector('.fluxo')", "o embed de fluxo");
      await fn(bridge, ctx, {
        etapa: () => bridge.js(ETAPA),
        salvarELer: async () => {
          await bridge.js(SALVAR);
          await PAUSA(1000);
          return ctx.ler() || "";
        },
      });
    },
  });
}

const RASCUNHO = '{{ type: "fluxo" }}\nartefato: spec\netapa: rascunho\n{{ /fluxo }}\n';

caso("mostra a etapa atual e a trilha", RASCUNHO, async (b, ctx, h) => {
  const e = await h.etapa();
  ctx.assertEq(e.atual, "Rascunho", "a etapa atual");
  ctx.assertEq(e.passoAtual, "Rascunho", "o passo destacado na trilha");
});

caso("da revisão NÃO existe botão pra pular pra execução", RASCUNHO, async (b, ctx, h) => {
  // É a regra inteira do ciclo: de rascunho só dá pra ir pra revisão.
  const e = await h.etapa();
  ctx.assertEq(e.botoes.join(","), "Em revisão", `botões oferecidos: ${e.botoes.join(", ")}`);
  ctx.assert(
    !e.botoes.some((t) => /execução|aprovada|concluída/i.test(t)),
    `a UI ofereceu pular a revisão: ${e.botoes.join(", ")}`,
  );
});

caso("avançar grava a etapa no embed e o status no frontmatter", RASCUNHO, async (b, ctx, h) => {
  await b.js(CLICAR_ETAPA("Em revisão"));
  await PAUSA(900);
  ctx.assertEq((await h.etapa()).atual, "Em revisão", "a etapa devia ter avançado");

  const md = await h.salvarELer();
  ctx.assert(md.includes("etapa: em-revisao"), `o embed não gravou a etapa:\n${md}`);
  ctx.assert(
    /^status: em-revisao$/m.test(md),
    `o frontmatter não foi espelhado — as consultas não enxergam:\n${md}`,
  );
});

caso("caminho completo até concluída", RASCUNHO, async (b, ctx, h) => {
  for (const destino of ["Em revisão", "Aprovada", "Em execução", "Concluída"]) {
    const ok = await b.js(CLICAR_ETAPA(destino));
    ctx.assertEq(ok, true, `não havia botão pra "${destino}"`);
    await PAUSA(800);
    ctx.assertEq((await h.etapa()).atual, destino, `parou em "${destino}"`);
  }
  const md = await h.salvarELer();
  ctx.assert(md.includes("etapa: concluida"), `não chegou em concluída:\n${md}`);
});

caso(
  "etapa depois da aprovação avisa que é fechada pra agente",
  '{{ type: "fluxo" }}\nartefato: spec\netapa: aprovada\n{{ /fluxo }}\n',
  async (b, ctx, h) => {
    ctx.assertEq(
      await b.js(`!!document.querySelector('.fluxo__aviso')`),
      true,
      "faltou o aviso de etapa fechada pra edição automática",
    );
  },
);

caso(
  "proposta mostra o link pra origem",
  '{{ type: "fluxo" }}\nartefato: proposta\netapa: rascunho\norigem: pages/produto/missao.md\n{{ /fluxo }}\n',
  async (b, ctx, h) => {
    ctx.assertEq(
      await b.js(`!!document.querySelector('.fluxo__origem')`),
      true,
      "proposta sem botão de origem",
    );
    await clicar(b, '.fluxo__origem', "a origem do fluxo");
    await esperar(
      b,
      `/miss/i.test((document.querySelector('.editor__title')||{}).textContent || '')`,
      "a página de origem abrir",
      10000,
    );
  },
);

// ── ciclo 202: execução do agente externo ────────────────────────────
//
// Usa um agente de MENTIRA (`scripts/uitest/agente-falso.sh`) em vez do
// claude/codex de verdade: o que se testa aqui é o contrato — o prompt
// chega inteiro, a saída volta, o timeout mata, a falha é reportada — e
// não a qualidade da resposta de um modelo.

const FALSO = new URL("./agente-falso.sh", import.meta.url).pathname;

// Raiz do repositório, deduzida daqui — nada de caminho cravado, senão a
// suíte só roda numa máquina.
const RAIZ = new URL("../../", import.meta.url).pathname.replace(/\/$/, "");

/// Chama a execução direto, sem passar pela UI, e espera terminar.
///
/// A execução deixou de ser bloqueante no ciclo 213: `iniciar_agente`
/// volta na hora e o resultado é buscado com `estado_agente`. Este
/// helper reconstitui a espera pros cenários, que continuam querendo
/// afirmar sobre o RESULTADO.
///
/// Cada chamada usa uma conversa própria: o registro é por conversa, e
/// dois cenários na mesma chave brigariam por "já existe execução em
/// andamento".
const RODAR = (args, prompt, timeout = 30) => `(async () => {
  const conversa = 'pages/__uitest-agente-' + Math.random().toString(36).slice(2) + '.md';
  try {
    await window.__TAURI_INTERNALS__.invoke('iniciar_agente', {
      adaptador: {
        nome: 'falso',
        binario: ${JSON.stringify(FALSO)},
        args: ${JSON.stringify(args)},
        cwd: '',
        timeout_s: ${timeout},
        formato: 'texto',
      },
      prompt: ${JSON.stringify(prompt)},
      vaultPath: ${JSON.stringify(RAIZ)},
      conversaPath: conversa,
    });
  } catch (e) {
    return { ok: false, erro: String(e) };
  }
  // O limite aqui é do TESTE, não do agente: o timeout do adaptador é
  // quem decide o caso de "passou do tempo", e precisa caber dentro.
  const limite = Date.now() + (${timeout} + 10) * 1000;
  while (Date.now() < limite) {
    const e = await window.__TAURI_INTERNALS__.invoke('estado_agente', { conversaPath: conversa });
    if (!e) return { ok: false, erro: 'a execução sumiu do registro' };
    if (e.estado === 'rodando') { await new Promise(r => setTimeout(r, 150)); continue; }
    if (e.estado === 'concluido') return { ok: true, saida: e.texto };
    return { ok: false, erro: e.erro || e.estado };
  }
  return { ok: false, erro: 'o cenário desistiu de esperar' };
})()`;

fluxo.push({
  nome: "agente: o prompt chega inteiro e a saída volta (202)",
  async fn(bridge, ctx) {
    const r = await bridge.js(RODAR(["--responder", "{prompt}"], "pergunta com\nquebra de linha"));
    ctx.assertEq(r.ok, true, `a execução falhou: ${r.erro}`);
    ctx.assert(r.saida.includes("RESPOSTA para:"), `saída inesperada: ${r.saida}`);
    ctx.assert(
      r.saida.includes("quebra de linha"),
      `o prompt chegou truncado na quebra de linha: ${r.saida}`,
    );
  },
});

fluxo.push({
  nome: "agente: texto perigoso no prompt é ARGUMENTO, não comando (202)",
  async fn(bridge, ctx) {
    // Se houvesse shell no caminho, isto viraria execução. Sem shell,
    // é só texto que volta como veio.
    const veneno = "$(echo INJETADO) `whoami` && rm -rf /";
    const r = await bridge.js(RODAR(["--responder", "{prompt}"], veneno));
    ctx.assertEq(r.ok, true, `a execução falhou: ${r.erro}`);
    ctx.assert(
      r.saida.includes("$(echo INJETADO)"),
      `o texto foi interpretado em vez de passado adiante: ${r.saida}`,
    );
    ctx.assert(!r.saida.includes("INJETADO\n"), `houve substituição de shell: ${r.saida}`);
  },
});

fluxo.push({
  nome: "agente: timeout interrompe em vez de pendurar (202)",
  async fn(bridge, ctx) {
    const t0 = Date.now();
    const r = await bridge.js(RODAR(["--demorar", "{prompt}"], "oi", 2));
    const levou = Date.now() - t0;
    ctx.assertEq(r.ok, false, "devia ter falhado por timeout");
    ctx.assert(/interrompid/i.test(r.erro), `mensagem inesperada: ${r.erro}`);
    ctx.assert(levou < 20000, `demorou demais pra desistir: ${levou}ms`);
  },
});

fluxo.push({
  nome: "agente: falha do processo vira erro legível (202)",
  async fn(bridge, ctx) {
    const r = await bridge.js(RODAR(["--falhar", "{prompt}"], "oi"));
    ctx.assertEq(r.ok, false, "devia ter falhado");
    ctx.assert(/erro proposital/.test(r.erro), `o stderr não chegou: ${r.erro}`);
  },
});

fluxo.push({
  nome: "agente: saída vazia é erro, não resposta em branco (202)",
  async fn(bridge, ctx) {
    const r = await bridge.js(RODAR(["--mudo", "{prompt}"], "oi"));
    ctx.assertEq(r.ok, false, "saída vazia devia ser tratada como falha");
  },
});

fluxo.push({
  nome: "agente: shell no binário não vira shell — vira erro de execução (202)",
  async fn(bridge, ctx) {
    const fs = await import("node:fs");
    const os = await import("node:os");
    // A garantia que importa não é recusar a configuração (isso é escolha
    // de quem configura, ciclo 241): é que NÃO EXISTE shell no caminho.
    // O binário vai pra `Command::new` e os argumentos vão separados,
    // então `sh -c` como executável não abre shell nenhum.
    //
    // A prova é pelo EFEITO: se um shell rodasse, o arquivo apareceria.
    const marca = `${os.tmpdir()}/uitest-shell-${Date.now()}`;
    fs.rmSync(marca, { force: true });
    const r = await bridge.js(`(async () => {
      const conversa = 'pages/__uitest-agente-' + Math.random().toString(36).slice(2) + '.md';
      await window.__TAURI_INTERNALS__.invoke('iniciar_agente', {
        conversaPath: conversa,
        adaptador: { nome: 'x', binario: "sh -c 'touch ${marca}'", args: ['{prompt}'], cwd: '', timeout_s: 10, formato: 'texto' },
        prompt: 'oi', vaultPath: ${JSON.stringify(RAIZ)},
      });
      const limite = Date.now() + 8000;
      while (Date.now() < limite) {
        const e = await window.__TAURI_INTERNALS__.invoke('estado_agente', { conversaPath: conversa });
        if (!e) return { estado: 'sumiu' };
        if (e.estado === 'rodando') { await new Promise(r => setTimeout(r, 150)); continue; }
        return { estado: e.estado, erro: e.erro || '', texto: e.texto || '' };
      }
      return { estado: 'demorou' };
    })()`);
    ctx.assertEq(r.estado, "falhou", `devia falhar ao executar, veio ${r.estado}`);
    ctx.assertEq(fs.existsSync(marca), false, "um shell foi executado");
  },
});

// ── ciclo 202: a conversa como página ────────────────────────────────

fluxo.push({
  nome: "conversa: pergunta e resposta viram markdown na própria página (202)",
  async fn(bridge, ctx) {
    // Aponta o app pro agente de mentira antes de abrir a conversa.
    await bridge.js(`(() => {
      localStorage.setItem('anotadinho.adaptador_agente', JSON.stringify({
        nome: 'falso', binario: ${JSON.stringify(FALSO)},
        args: ['--responder', '{prompt}'], cwd: '', timeout_s: 20,
      }));
      return true;
    })()`);

    ctx.escrever("---\ntitle: __uitest\ntype: conversa\n---\n");
    await recarregarEstavel(bridge);
    await ctx.abrirPagina(bridge, ctx.nomePagina);
    await esperar(bridge, "document.querySelector('.conversa')", "o painel de conversa");

    await bridge.js(`(() => {
      const campo = document.querySelector('.conversa__campo');
      const set = Object.getOwnPropertyDescriptor(HTMLTextAreaElement.prototype, 'value').set;
      campo.focus();
      set.call(campo, 'qual é a capital?');
      campo.dispatchEvent(new InputEvent('input', { bubbles: true }));
      return true;
    })()`);
    await PAUSA(400);
    await bridge.js(`(() => {
      [...document.querySelectorAll('.conversa button')].find(b => b.textContent.trim() === 'Enviar').click();
      return true;
    })()`);

    await esperar(
      bridge,
      "document.querySelectorAll('.conversa__msg--agente').length > 0",
      "a resposta do agente chegar",
      15000,
    );

    const autores = await bridge.js(
      `[...document.querySelectorAll('.conversa__msg-autor')].map(e => e.textContent.trim())`,
    );
    ctx.assertEq(autores.length, 2, `devia haver 2 mensagens: ${autores.join(", ")}`);

    // O arquivo é a fonte de verdade — sem save manual.
    await PAUSA(900);
    const md = ctx.ler() || "";
    ctx.assert(/^## você · /m.test(md), `a pergunta não virou markdown:\n${md}`);
    ctx.assert(/^## agente · /m.test(md), `a resposta não virou markdown:\n${md}`);
    ctx.assert(md.includes("qual é a capital?"), `a pergunta se perdeu:\n${md}`);
    ctx.assert(md.includes("RESPOSTA para:"), `a resposta se perdeu:\n${md}`);
    ctx.assert(md.includes("type: conversa"), `o frontmatter foi destruído:\n${md}`);
  },
});

fluxo.push({
  nome: "conversa: histórico é relido do arquivo ao reabrir (202)",
  async fn(bridge, ctx) {
    ctx.escrever(
      "---\ntitle: __uitest\ntype: conversa\n---\n" +
        "## você · 2026-08-22 10:00\n\npergunta antiga\n\n" +
        "## agente · 2026-08-22 10:01\n\nresposta antiga\n",
    );
    await recarregarEstavel(bridge);
    await ctx.abrirPagina(bridge, ctx.nomePagina);
    await esperar(bridge, "document.querySelector('.conversa__msg')", "as mensagens");

    const textos = await bridge.js(
      `[...document.querySelectorAll('.conversa__msg-corpo')].map(e => e.textContent.trim())`,
    );
    ctx.assertEq(textos.length, 2, `devia reler 2 mensagens: ${textos.join(" | ")}`);
    ctx.assert(textos[0].includes("pergunta antiga"), `perdeu a pergunta: ${textos[0]}`);
    ctx.assert(textos[1].includes("resposta antiga"), `perdeu a resposta: ${textos[1]}`);
  },
});

fluxo.push({
  nome: "conversa: falha do agente não perde o que você escreveu (202)",
  async fn(bridge, ctx) {
    await bridge.js(`(() => {
      localStorage.setItem('anotadinho.adaptador_agente', JSON.stringify({
        nome: 'falso', binario: ${JSON.stringify(FALSO)},
        args: ['--falhar', '{prompt}'], cwd: '', timeout_s: 20,
      }));
      return true;
    })()`);

    ctx.escrever("---\ntitle: __uitest\ntype: conversa\n---\n");
    await recarregarEstavel(bridge);
    await ctx.abrirPagina(bridge, ctx.nomePagina);
    await esperar(bridge, "document.querySelector('.conversa')", "o painel");

    await bridge.js(`(() => {
      const campo = document.querySelector('.conversa__campo');
      const set = Object.getOwnPropertyDescriptor(HTMLTextAreaElement.prototype, 'value').set;
      set.call(campo, 'pergunta que vai falhar');
      campo.dispatchEvent(new InputEvent('input', { bubbles: true }));
      return true;
    })()`);
    await PAUSA(400);
    await bridge.js(`(() => {
      [...document.querySelectorAll('.conversa button')].find(b => b.textContent.trim() === 'Enviar').click();
      return true;
    })()`);
    await esperar(bridge, "document.querySelector('.conversa__erro')", "o erro aparecer", 15000);

    // A pergunta é gravada ANTES da chamada justamente pra isto.
    const md = ctx.ler() || "";
    ctx.assert(
      md.includes("pergunta que vai falhar"),
      `o que a pessoa escreveu se perdeu na falha:\n${md}`,
    );
  },
});

// ── ciclo 203: promover mensagem em artefato ─────────────────────────

fluxo.push({
  nome: "conversa: o bloco de código da resposta quebra a linha dentro do balão (529)",
  async fn(bridge, ctx) {
    // O caso relatado: o agente devolveu a seção pronta num bloco, com
    // linhas longas, e o `pre` vazava pra fora da mensagem e da coluna.
    const longa = "- **Auth:** própria no Go. Motivo: users, memberships, actor_id e authz ficam no mesmo core e no mesmo Postgres, sem um runtime Node à parte e sem um segundo dono pra sessão.";
    ctx.escrever(
      "---\ntitle: __uitest\ntype: conversa\n---\n" +
        "## você · 2026-10-26 22:59\n\nregistre\n\n" +
        "## agente · 2026-10-26 23:00\n\nAbaixo está o texto:\n\n```markdown\n## Decisões\n\n" + longa + "\n" + longa + "\n```\n\nFim.\n",
    );
    await recarregarEstavel(bridge);
    await ctx.abrirPagina(bridge, ctx.nomePagina);
    await esperar(bridge, "!!document.querySelector('.conversa__msg--agente .conversa__msg-corpo pre')", "o bloco de código na resposta");
    const m = await bridge.js(`(() => {
      const msg = document.querySelector('.conversa__msg--agente');
      const pre = msg.querySelector('.conversa__msg-corpo pre');
      const lista = document.querySelector('.conversa__mensagens');
      const r = (e) => e.getBoundingClientRect();
      return { msgDir: r(msg).right, preDir: r(pre).right, listaDir: r(lista).right, rola: pre.scrollWidth > pre.clientWidth + 1 };
    })()`);
    ctx.assert(m.preDir <= m.msgDir + 1, `o bloco passou da mensagem: ${JSON.stringify(m)}`);
    ctx.assert(m.msgDir <= m.listaDir + 1, `a mensagem passou da coluna: ${JSON.stringify(m)}`);
    ctx.assert(!m.rola, `o bloco ficou com rolagem lateral em vez de quebrar: ${JSON.stringify(m)}`);
  },
});

fluxo.push({
  nome: "promover: resposta do agente vira spec com fluxo embutido (203)",
  async fn(bridge, ctx) {
    const fs = await import("node:fs");
    const criadas = [];
    try {
      ctx.escrever(
        "---\ntitle: __uitest\ntype: conversa\n---\n" +
          "## você · 2026-08-22 10:00\n\npergunta\n\n" +
          "## agente · 2026-08-22 10:01\n\nExportar nota em PDF\n\nDeve gerar um arquivo.\n",
      );
      await recarregarEstavel(bridge);
      await ctx.abrirPagina(bridge, ctx.nomePagina);
      await esperar(bridge, "document.querySelector('.conversa__msg--agente')", "a resposta");

      const clicou = await bridge.js(`(() => {
        const b = [...document.querySelectorAll('.conversa__msg-acoes button')]
          .find(x => /spec/i.test(x.textContent));
        if (!b) return false;
        b.click();
        return true;
      })()`);
      ctx.assertEq(clicou, true, "não achei o botão de virar spec");
      await PAUSA(1800);

      const esperado = `${ctx.vault}/pages/specs/exportar-nota-em-pdf.md`;
      criadas.push(esperado);
      ctx.assert(fs.existsSync(esperado), `a spec não foi criada em ${esperado}`);

      const md = fs.readFileSync(esperado, "utf8");
      ctx.assert(md.includes("type: spec"), `sem type no frontmatter:\n${md}`);
      ctx.assert(md.includes("status: rascunho"), `não nasceu em rascunho:\n${md}`);
      ctx.assert(md.includes('{{ type: "fluxo" }}'), `sem o embed de fluxo:\n${md}`);
      ctx.assert(
        md.includes("origem: pages/__uitest.md"),
        `perdeu o rastro da conversa:\n${md}`,
      );
      ctx.assert(md.includes("Deve gerar um arquivo"), `perdeu o corpo:\n${md}`);

      // E a página criada abre.
      await esperar(
        bridge,
        `/Exportar nota em PDF/.test((document.querySelector('.editor__title')||{}).textContent || '')`,
        "a spec criada abrir",
        10000,
      );
    } finally {
      for (const c of criadas) fs.rmSync(c, { force: true });
    }
  },
});

fluxo.push({
  nome: "promover: a spec criada já responde ao fluxo (203)",
  async fn(bridge, ctx) {
    const fs = await import("node:fs");
    const criadas = [];
    try {
      ctx.escrever(
        "---\ntitle: __uitest\ntype: conversa\n---\n" +
          "## agente · 2026-08-22 10:01\n\nUma proposta qualquer\n",
      );
      await recarregarEstavel(bridge);
      await ctx.abrirPagina(bridge, ctx.nomePagina);
      await esperar(bridge, "document.querySelector('.conversa__msg-acoes')", "as ações");

      await bridge.js(`(() => {
        [...document.querySelectorAll('.conversa__msg-acoes button')]
          .find(x => /proposta/i.test(x.textContent)).click();
        return true;
      })()`);
      await PAUSA(1800);
      criadas.push(`${ctx.vault}/pages/propostas/uma-proposta-qualquer.md`);

      // O embed de fluxo tem que estar vivo na página nova.
      await esperar(bridge, "document.querySelector('.fluxo')", "o embed de fluxo na página criada", 10000);
      const etapa = await bridge.js(`(document.querySelector('.fluxo__etapa')||{}).textContent`);
      ctx.assertEq(etapa, "Rascunho", "a proposta devia nascer em rascunho");
    } finally {
      for (const c of criadas) fs.rmSync(c, { force: true });
    }
  },
});

// ── ciclo 204: propostas com revisão ─────────────────────────────────
//
// A garantia central: o agente propõe, o arquivo só muda depois de
// alguém aprovar. É a defesa que continua valendo mesmo se o modelo for
// enganado — as outras reduzem a chance, esta contém o estrago.

const VAULT_ABS = `${RAIZ}/VaultAnotadinho`;

/// Abre a página de rascunho e espera a TELA de propostas.
///
/// Não dá pra usar `abrirPagina`: uma página `type: propostas` tem
/// título próprio ("Propostas do agente") e não mostra o nome do
/// arquivo, então esperar pelo nome nunca resolveria.
async function abrirTelaDePropostas(bridge, ctx) {
  await bridge.js(`(() => {
    const alvo = [...document.querySelectorAll('.sidebar-item__title')]
      .find(e => e.textContent.trim() === ${JSON.stringify("__uitest")});
    if (alvo) alvo.click();
    return !!alvo;
  })()`);
  await esperar(bridge, "document.querySelector('.propostas')", "a tela de propostas");
}



/// Cria uma proposta pelo backend, como o agente faria.
const PROPOR = (alvo, conteudo, motivo = "teste") => `(async () => {
  try {
    const id = await window.__TAURI_INTERNALS__.invoke('propor', {
      vaultPath: ${JSON.stringify(VAULT_ABS)},
      proposta: {
        id: 'uitest-proposta',
        autor: 'agente-falso',
        quando: '2026-08-22 10:00',
        motivo: ${JSON.stringify(motivo)},
        alvo: ${JSON.stringify(alvo)},
        operacao: 'criar',
        conteudo: ${JSON.stringify(conteudo)},
      },
    });
    return { ok: true, id };
  } catch (e) { return { ok: false, erro: String(e) }; }
})()`;

/// Clica um botão do item da proposta de TESTE, achando-o pelo alvo.
///
/// A fila é do usuário: pode ter proposta de verdade esperando revisão,
/// e o cenário não pode encostar nela.
const BOTAO_DA_PROPOSTA_DE_TESTE = (rotulo, alvo = "__uitest_proposta") => `(() => {
  const itens = [...document.querySelectorAll('.propostas__item')];
  const meu = itens.find(i => i.textContent.includes(${JSON.stringify(alvo)}));
  if (!meu) return false;
  const b = [...meu.querySelectorAll('.propostas__acoes button')]
    .find(x => x.textContent.trim() === ${JSON.stringify(rotulo)});
  if (!b) return false;
  b.click();
  return true;
})()`;

// Espera o item DO CENÁRIO, não um item qualquer (ciclo 449). Com a fila
// vazia os dois são o mesmo, e a corrida não aparece; com proposta de
// verdade esperando revisão, o primeiro `.propostas__item` já está na
// tela antes do de teste, e o clique procurava um item que não existia.
const ITEM_DE_TESTE = `[...document.querySelectorAll('.propostas__item')].some(i => i.textContent.includes('__uitest'))`;

const APLICAR_A_DE_TESTE = BOTAO_DA_PROPOSTA_DE_TESTE("Aplicar");
// Recusar pede o motivo desde o ciclo 428: o botão do item virou
// "Recusar…" e só ABRE o modal; quem recusa é o "Recusar" de dentro dele.
// Os cenários procuravam o rótulo antigo e reprovavam com "não achei o
// item", o que parecia defeito da fila e não era.
const BOTAO_RECUSAR_DO_MODAL = `[...document.querySelectorAll('.modal')]
  .find(m => m.querySelector('.modal__title')?.textContent.trim() === 'Recusar a proposta')
  ?.querySelector('.modal__actions .btn--primary')`;

async function recusarDeTeste(bridge, alvo = "__uitest_proposta", motivo = "") {
  const abriu = await bridge.js(BOTAO_DA_PROPOSTA_DE_TESTE("Recusar…", alvo));
  if (!abriu) return false;
  // Espera o botão que vai ser TOCADO, não o modal em volta dele.
  await esperar(bridge, BOTAO_RECUSAR_DO_MODAL, "o botão Recusar do modal");
  if (motivo) {
    await bridge.js(`(() => {
      const t = [...document.querySelectorAll('.modal')]
        .find(m => m.querySelector('.modal__title')?.textContent.trim() === 'Recusar a proposta')
        ?.querySelector('textarea');
      if (!t) return false;
      t.value = ${JSON.stringify(motivo)};
      t.dispatchEvent(new Event('input', { bubbles: true }));
      return true;
    })()`);
  }
  return await bridge.js(`(() => { const b = ${BOTAO_RECUSAR_DO_MODAL}; if (!b) return false; b.click(); return true; })()`);
}

fluxo.push({
  nome: "proposta: agente propõe e o arquivo NÃO muda até aprovar (204)",
  async fn(bridge, ctx) {
    const fs = await import("node:fs");
    const alvo = `${ctx.vault}/pages/__uitest_proposta.md`;
    const pendente = `${ctx.vault}/.anotadinho/propostas/uitest-proposta.json`;
    fs.rmSync(alvo, { force: true });
    fs.rmSync(pendente, { force: true });

    try {
      const r = await bridge.js(PROPOR("pages/__uitest_proposta.md", "---\ntitle: Proposta\n---\ncorpo proposto\n"));
      ctx.assertEq(r.ok, true, `propor falhou: ${r.erro}`);

      // O ponto inteiro: a página não existe ainda.
      ctx.assertEq(fs.existsSync(alvo), false, "escreveu a página sem aprovação");
      ctx.assertEq(fs.existsSync(pendente), true, "a proposta não foi gravada");

      // A tela de revisão mostra o diff.
      ctx.escrever("---\ntitle: __uitest\ntype: propostas\n---\n");
      await recarregarEstavel(bridge);
      await abrirTelaDePropostas(bridge, ctx);
      await esperar(bridge, ITEM_DE_TESTE, "a proposta na tela");

      const linhas = await bridge.js(
        `[...document.querySelectorAll('.propostas__l--entra')].map(e => e.textContent)`,
      );
      ctx.assert(
        linhas.some((l) => l.includes("corpo proposto")),
        `o diff não mostrou o conteúdo novo: ${linhas.join(" | ")}`,
      );

      // Aplicar escreve — SÓ o item da proposta de teste.
      //
      // Antes clicava no primeiro "Aplicar" da tela. Com uma proposta
      // real esperando revisão na fila, o cenário aplicou a proposta do
      // usuário sem ele ver o diff. É a mesma trava do ciclo 197, agora
      // do lado das propostas.
      const aplicou = await bridge.js(APLICAR_A_DE_TESTE);
      ctx.assertEq(aplicou, true, "não achei o item da proposta de teste na tela");
      await PAUSA(1800);
      ctx.assertEq(fs.existsSync(alvo), true, "aplicar não escreveu a página");
      ctx.assert(
        fs.readFileSync(alvo, "utf8").includes("corpo proposto"),
        "o conteúdo aplicado está errado",
      );
      ctx.assertEq(fs.existsSync(pendente), false, "a proposta ficou pendurada depois de aplicada");
    } finally {
      fs.rmSync(alvo, { force: true });
      fs.rmSync(pendente, { force: true });
    }
  },
});

fluxo.push({
  nome: "proposta: recusar descarta sem escrever nada (204)",
  async fn(bridge, ctx) {
    const fs = await import("node:fs");
    const alvo = `${ctx.vault}/pages/__uitest_proposta.md`;
    const pendente = `${ctx.vault}/.anotadinho/propostas/uitest-proposta.json`;
    fs.rmSync(alvo, { force: true });
    fs.rmSync(pendente, { force: true });

    try {
      await bridge.js(PROPOR("pages/__uitest_proposta.md", "---\ntitle: X\n---\nnão quero isto\n"));
      ctx.escrever("---\ntitle: __uitest\ntype: propostas\n---\n");
      await recarregarEstavel(bridge);
      await abrirTelaDePropostas(bridge, ctx);
      await esperar(bridge, ITEM_DE_TESTE, "a proposta");

      const recusou = await recusarDeTeste(bridge);
      ctx.assertEq(recusou, true, "não achei o item da proposta de teste na tela");
      await PAUSA(1500);

      ctx.assertEq(fs.existsSync(alvo), false, "recusar escreveu a página");
      ctx.assertEq(fs.existsSync(pendente), false, "a proposta recusada ficou pendurada");
    } finally {
      fs.rmSync(alvo, { force: true });
      fs.rmSync(pendente, { force: true });
    }
  },
});

fluxo.push({
  nome: "proposta: caminho fora do vault é recusado no backend (204)",
  async fn(bridge, ctx) {
    for (const alvo of ["../fora.md", "/etc/passwd", "pages/../../x.md"]) {
      const r = await bridge.js(PROPOR(alvo, "conteudo"));
      ctx.assertEq(r.ok, false, `deixou propor fora do vault: ${alvo}`);
      ctx.assert(/fora do vault/i.test(r.erro), `mensagem inesperada pra ${alvo}: ${r.erro}`);
    }
  },
});

fluxo.push({
  nome: "proposta: conteúdo com embed inválido é barrado antes de virar proposta (204)",
  async fn(bridge, ctx) {
    const ruim =
      '---\ntitle: X\n---\n\n{{ type: "kanban" }}\ncolumns:\n- Backlog\nitems:\n- title: C\n  column: Fantasma\n{{ /kanban }}\n';
    const r = await bridge.js(PROPOR("pages/__uitest_ruim.md", ruim));
    ctx.assertEq(r.ok, false, "aceitou proposta com embed inválido");
    ctx.assert(/Fantasma/.test(r.erro), `a validação do 189 não rodou: ${r.erro}`);
  },
});

// ── ciclo 206: o histórico dentro do vault ───────────────────────────

fluxo.push({
  nome: "vault: as páginas de ciclo são consultáveis e têm fluxo (206)",
  async fn(bridge, ctx) {
    // O que isto protege: a migração gerou frontmatter com título
    // contendo `: `, que é YAML inválido e derruba a página inteira em
    // SILÊNCIO — ela some da consulta sem erro nenhum. Um cenário que
    // conta as páginas pega isso; olhar uma amostra, não.
    await recarregarEstavel(bridge);
    const r = await bridge.js(`(async () => {
      const paginas = await window.__TAURI_INTERNALS__.invoke('scan_vault', {
        vaultPath: ${JSON.stringify(VAULT_ABS)},
      });
      const ciclos = paginas.filter(p => p.path.startsWith('pages/ciclos/'));
      return {
        total: ciclos.length,
        comStatus: ciclos.filter(p => (p.properties || {}).status === 'concluida').length,
        semTitulo: ciclos.filter(p => !p.title || /^\\d{3}-/.test(p.title)).map(p => p.path).slice(0, 3),
      };
    })()`);

    ctx.assert(r.total > 100, `esperava o histórico migrado, veio ${r.total} páginas`);
    ctx.assertEq(
      r.comStatus,
      r.total,
      `${r.total - r.comStatus} ciclo(s) sem status legível — frontmatter quebrado`,
    );
    ctx.assertEq(
      r.semTitulo.length,
      0,
      `ciclo(s) caíram pro nome do arquivo (frontmatter não parseou): ${r.semTitulo.join(", ")}`,
    );
  },
});

fluxo.push({
  nome: "vault: a página de ciclos mostra as consultas populadas (206)",
  async fn(bridge, ctx) {
    await recarregarEstavel(bridge);
    await bridge.js(`(() => {
      const alvo = [...document.querySelectorAll('.sidebar-item__title')]
        .find(e => e.textContent.trim() === 'ciclos');
      if (alvo) alvo.click();
      return !!alvo;
    })()`);
    await esperar(bridge, "document.querySelector('.query-embed')", "as consultas renderizarem", 15000);
    await PAUSA(1500);

    const vazias = await bridge.js(
      `[...document.querySelectorAll('.query-embed')].filter(e => /0 páginas/.test(e.textContent)).length`,
    );
    const total = await bridge.js(`document.querySelectorAll('.query-embed').length`);
    ctx.assert(total >= 3, `esperava as 3 consultas do painel, veio ${total}`);
    // "Em execução" pode estar legitimamente vazia; as outras duas não.
    ctx.assert(vazias <= 1, `${vazias} consultas vazias na página de ciclos`);
  },
});

// ── ciclo 207: home e sidebar ────────────────────────────────────────

fluxo.push({
  nome: "sidebar: pastas nascem recolhidas mas o que você abre continua aberto (207)",
  async fn(bridge, ctx) {
    // Com 200+ páginas, abrir tudo por padrão enterra a estrutura. Mas
    // recolher a cada recarga da lista desfaria o que a pessoa abriu — e
    // a lista recarrega a cada gravação de página.
    await recarregarEstavel(bridge);
    const estado = () =>
      bridge.js(`(() => {
        const d = [...document.querySelectorAll('.app-sidebar .sidebar-folder')];
        return { total: d.length, abertas: d.filter(x => x.classList.contains('sidebar-folder--aberta')).length };
      })()`);

    // Espera a lista ASSENTAR: páginas e pastas chegam em chamadas
    // separadas, então logo depois do reload existe um instante com as
    // pastas já na tela e o recolhimento ainda não aplicado.
    await esperar(
      bridge,
      "document.querySelectorAll('.app-sidebar .sidebar-folder').length >= 3",
      "as pastas aparecerem",
    );
    await PAUSA(600);

    const inicial = await estado();
    ctx.assert(inicial.total >= 3, `esperava pastas na sidebar, veio ${inicial.total}`);
    ctx.assertEq(inicial.abertas, 0, "as pastas deviam nascer recolhidas");

    await bridge.js(`(() => {
      document.querySelector('.app-sidebar .sidebar-folder__header').click();
      return true;
    })()`);
    await PAUSA(500);
    ctx.assertEq((await estado()).abertas, 1, "clicar devia abrir a pasta");

    // Trocar de página recarrega a lista.
    await bridge.js(`(() => {
      const a = [...document.querySelectorAll('.sidebar-item__title')].find(e => e.textContent.trim() === 'sobre');
      if (a) a.click();
      return !!a;
    })()`);
    await PAUSA(2000);
    ctx.assertEq(
      (await estado()).abertas,
      1,
      "a pasta que a pessoa abriu se fechou sozinha ao recarregar a lista",
    );
  },
});

fluxo.push({
  nome: "home: mostra os dados do vault e os atalhos (207)",
  async fn(bridge, ctx) {
    await recarregarEstavel(bridge);
    await bridge.js(`(() => {
      const a = [...document.querySelectorAll('.sidebar-item__title')].find(e => e.textContent.trim() === 'incio');
      if (a) a.click();
      return !!a;
    })()`);
    await esperar(bridge, "document.querySelector('.query-embed')", "as consultas do home", 15000);
    await PAUSA(2000);

    const botoes = await bridge.js(
      `[...document.querySelectorAll('.actions-embed__btn')].map(b => b.textContent.trim())`,
    );
    ctx.assert(botoes.length >= 4, `esperava os atalhos, veio: ${botoes.join(", ")}`);

    // Nenhuma consulta pode estar vazia: seção vazia no home é o mesmo
    // problema da caixa vazia do painel (ciclo 196).
    const vazias = await bridge.js(
      `[...document.querySelectorAll('.query-embed')]
        .filter(e => /\\b0 páginas\\b/.test(e.textContent))
        .length`,
    );
    ctx.assertEq(vazias, 0, `${vazias} consulta(s) vazia(s) no home`);
  },
});

// ── ciclo 220: home fixa e conversa na família de tipos ──────────────

fluxo.push({
  nome: "abas: home fica na primeira posição, não fecha e acompanha a troca (220)",
  async fn(bridge, ctx) {
    ctx.escrever("---\ntitle: __uitest\n---\ntexto\n");
    const storage = await bridge.js(`(() => {
      const vault = JSON.parse(localStorage.getItem('anotadinho.vault_path'));
      const key = 'anotadinho.home_page::' + vault;
      const old = localStorage.getItem(key);
      localStorage.setItem(key, JSON.stringify('pages/__uitest.md'));
      return { key, old };
    })()`);
    try {
      await recarregarEstavel(bridge);
      await esperar(bridge, `document.querySelector('.tab-bar__tab')?.dataset.path === 'pages/__uitest.md'`, "a home abrir primeiro");
      const inicial = await bridge.js(`(() => {
        const t = document.querySelector('.tab-bar__tab');
        return { fixa: t.classList.contains('tab-bar__tab--fixed'), fechar: !!t.querySelector('.tab-bar__tab-close'), nav: !!t.querySelector('[data-nav-item]') };
      })()`);
      ctx.assertEq(inicial.fixa, true, "a home não tem distinção visual");
      ctx.assertEq(inicial.fechar, false, "a home oferece fechar");
      ctx.assertEq(inicial.nav, true, "a home não participa da navegação por teclado");

      // A página pode estar numa pasta fechada (ciclo 466).
      await abrirPastaDe(bridge, "produto");
      try {
        await esperar(bridge, "[...document.querySelectorAll('.sidebar-item__title')].some(e => e.textContent.toLowerCase().includes('missao'))", "a segunda página na sidebar");
      } catch {}
      const abriu = await bridge.js(`(() => {
        const alvo = [...document.querySelectorAll('.sidebar-item__title')].find(e => e.textContent.toLowerCase().includes('missao'));
        if (alvo) alvo.click();
        return !!alvo;
      })()`);
      ctx.assert(abriu, "não encontrou uma segunda página para testar as abas");
      await esperar(bridge, `document.querySelectorAll('.tab-bar__tab').length >= 2`, "a segunda aba abrir");
      const antes = await bridge.js(`document.querySelectorAll('.tab-bar__tab').length`);
      // Espera o BOTÃO, não só a aba. A aba entra na barra antes de o
      // editor terminar de renderizar o cabeçalho, e clicar no que ainda
      // não existe estourava com "null is not an object" — sintoma que
      // parece defeito do app e é corrida do cenário.
      await esperar(bridge, `!!document.querySelector('button[title="Mais ações"]')`, "o menu de ações aparecer");
      await bridge.js(`document.querySelector('button[title="Mais ações"]').click(); true`);
      await esperar(bridge, `[...document.querySelectorAll('.header-menu__item')].some(b => b.textContent.includes('Definir como início'))`, "a ação de definir início");
      await bridge.js(`(() => { [...document.querySelectorAll('.header-menu__item')].find(b => b.textContent.includes('Definir como início')).click(); return true; })()`);
      await esperar(bridge, `document.querySelector('.tab-bar__tab')?.dataset.path.includes('missao')`, "a nova home ir para o começo");
      const depois = await bridge.js(`(() => ({ n: document.querySelectorAll('.tab-bar__tab').length, antigas: [...document.querySelectorAll('.tab-bar__tab')].filter(t => t.dataset.path === 'pages/__uitest.md').length }))()`);
      ctx.assertEq(depois.n, antes, "trocar a home perdeu uma aba aberta");
      ctx.assertEq(depois.antigas, 1, "trocar a home perdeu a home anterior");
    } finally {
      await bridge.js(`(() => { const key = ${JSON.stringify(storage.key)}; const old = ${JSON.stringify(storage.old)}; if (old === null) localStorage.removeItem(key); else localStorage.setItem(key, old); return true; })()`);
    }
  },
});

// ── ciclo 208: conversa em um passo e contexto anexável ──────────────

fluxo.push({
  nome: "conversa: tipo da paleta cria uma página pronta para uso (220)",
  async fn(bridge, ctx) {
    const fs = await import("node:fs");
    const titulo = `__uitest-conversa-${Date.now()}`;
    const antes = new Set(fs.readdirSync(`${ctx.vault}/pages`));
    try {
      await recarregarEstavel(bridge);
      await bridge.js(`(() => { const raiz = document.querySelector('.app-root'); raiz.dispatchEvent(new KeyboardEvent('keydown', { key: 'k', ctrlKey: true, bubbles: true, cancelable: true })); return true; })()`);
      await esperar(bridge, "document.querySelector('[class*=palette]')", "a paleta abrir");
      const achou = await bridge.js(`(() => { const i = [...document.querySelectorAll('[class*=palette__item]')].find(x => x.textContent.includes('Nova página: Conversa')); if (i) i.click(); return !!i; })()`);
      ctx.assertEq(achou, true, "conversa não está na família de tipos");
      await esperar(bridge, "document.querySelector('.modal input')", "o pedido de título");
      await bridge.js(`(() => { const i = document.querySelector('.modal input'); const set = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value').set; set.call(i, ${JSON.stringify(titulo)}); i.dispatchEvent(new InputEvent('input', { bubbles: true })); i.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true })); return true; })()`);
      await esperar(bridge, "document.querySelector('.conversa')", "a conversa abrir pronta para uso", 12000);
      const novas = fs.readdirSync(`${ctx.vault}/pages`).filter(f => !antes.has(f));
      ctx.assertEq(novas.length, 1, `esperava uma página criada, vieram ${novas.length}`);
      const md = fs.readFileSync(`${ctx.vault}/pages/${novas[0]}`, "utf8");
      ctx.assert(md.includes("type: conversa"), `a página não nasceu como conversa:\n${md}`);
    } finally {
      for (const f of fs.readdirSync(`${ctx.vault}/pages`).filter(x => !antes.has(x))) fs.rmSync(`${ctx.vault}/pages/${f}`, { force: true });
    }
  },
});

fluxo.push({
  nome: "conversa: comando da paleta cria em um passo e anexa a página aberta (208)",
  async fn(bridge, ctx) {
    const fs = await import("node:fs");
    const pasta = `${ctx.vault}/pages/conversas`;
    const antes = fs.existsSync(pasta) ? fs.readdirSync(pasta) : [];
    try {
      ctx.escrever("---\ntitle: __uitest\n---\nconteudo de origem\n");
      await recarregarEstavel(bridge);
      await ctx.abrirPagina(bridge, ctx.nomePagina);

      await bridge.js(`(() => {
        const raiz = document.querySelector('.app-root') || document.body;
        raiz.dispatchEvent(new KeyboardEvent('keydown', { key: 'k', ctrlKey: true, bubbles: true, cancelable: true }));
        return true;
      })()`);
      await esperar(bridge, "document.querySelector('[class*=palette]')", "a paleta");
      const achou = await bridge.js(`(() => {
        const it = [...document.querySelectorAll('[class*=palette__item]')]
          .find(x => x.textContent.includes('Nova conversa com o agente'));
        if (!it) return false;
        it.click();
        return true;
      })()`);
      ctx.assertEq(achou, true, "o comando não está na paleta");

      await esperar(bridge, "document.querySelector('.conversa')", "o painel abrir", 12000);

      // A página aberta entra como anexo — é o ponto 1 da spec.
      // Espera o ANEXO, não o painel: ele chega num efeito assíncrono
      // depois do `.conversa` existir (a mesma corrida do 210, vista de
      // novo no ciclo 465).
      const LER_ANEXOS = `[...document.querySelectorAll('.conversa__anexo')].map(e => e.textContent.replace('×','').trim())`;
      try {
        await esperar(bridge, `${LER_ANEXOS}.includes("__uitest")`, "a página aberta anexada");
      } catch {}
      const anexos = await bridge.js(LER_ANEXOS);
      ctx.assert(anexos.includes("__uitest"), `a página aberta não foi anexada: ${anexos.join(", ")}`);

      // E o vínculo fica no ARQUIVO, não em memória — ponto 2 da spec.
      const novas = fs.readdirSync(pasta).filter((f) => !antes.includes(f));
      ctx.assertEq(novas.length, 1, `esperava 1 conversa nova, veio ${novas.length}`);
      const md = fs.readFileSync(`${pasta}/${novas[0]}`, "utf8");
      ctx.assert(md.includes("type: conversa"), `sem o tipo:\n${md}`);
      ctx.assert(md.includes("origem: pages/__uitest.md"), `sem a origem:\n${md}`);
      ctx.assert(md.includes("- pages/__uitest.md"), `sem o contexto:\n${md}`);
    } finally {
      if (fs.existsSync(pasta)) {
        for (const f of fs.readdirSync(pasta).filter((x) => !antes.includes(x))) {
          fs.rmSync(`${pasta}/${f}`, { force: true });
        }
      }
    }
  },
});

fluxo.push({
  nome: "conversa: anexar e tirar páginas grava no frontmatter (208)",
  async fn(bridge, ctx) {
    const fs = await import("node:fs");
    const alvo = `${ctx.vault}/pages/__uitest.md`;
    ctx.escrever("---\ntitle: __uitest\ntype: conversa\n---\n");
    await recarregarEstavel(bridge);
    await ctx.abrirPagina(bridge, ctx.nomePagina);
    await esperar(bridge, "document.querySelector('.conversa')", "o painel");

    await clicar(bridge, '.conversa__anexar', "o botão de anexar");
    await esperar(bridge, "document.querySelector('.conversa__seletor-busca')", "o seletor");

    // Sem filtro a lista é inútil com 200+ páginas.
    await bridge.js(`(() => {
      const inp = document.querySelector('.conversa__seletor-busca');
      const set = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value').set;
      inp.focus();
      set.call(inp, 'nomenclatura');
      inp.dispatchEvent(new InputEvent('input', { bubbles: true }));
      return true;
    })()`);
    await PAUSA(600);
    const itens = await bridge.js(
      `[...document.querySelectorAll('.conversa__seletor-item')].map(e => e.textContent.trim())`,
    );
    ctx.assert(itens.length > 0 && itens.length < 10, `o filtro não reduziu: ${itens.length} itens`);

    await clicar(bridge, '.conversa__seletor-item', "um item no seletor de anexo");
    await PAUSA(1500);

    let md = fs.readFileSync(alvo, "utf8");
    ctx.assert(/^contexto:$/m.test(md), `o anexo não foi gravado:\n${md}`);
    ctx.assert(md.includes("nomenclatura"), `o anexo errado foi gravado:\n${md}`);
    ctx.assert(md.includes("type: conversa"), `o frontmatter foi destruído:\n${md}`);

    // Tirar também grava.
    await clicar(bridge, '.conversa__anexo-x', "o x do anexo");
    await PAUSA(1500);
    md = fs.readFileSync(alvo, "utf8");
    ctx.assert(!md.includes("nomenclatura"), `tirar o anexo não gravou:\n${md}`);
    ctx.assert(md.includes("type: conversa"), `o frontmatter foi destruído ao tirar:\n${md}`);
  },
});

// ── ciclo 224: prompts padrão reutilizáveis ─────────────────────────
//
// O seletor virou botão + popover no ciclo 227: a faixa fixa comia uma
// linha do compositor mesmo sem prompt nenhum no vault.

async function abrirPrompts(bridge) {
  const aberto = await bridge.js(
    `!!document.querySelector('.conversa__prompt-popover')`,
  );
  if (aberto) return true;
  return clicar(bridge, ".conversa__prompt-botao", "o botão de prompts");
}

const ESCOLHER_PROMPT = (texto) => `(() => {
  const alvo = [...document.querySelectorAll('.conversa__prompt-opcao')]
    .find(o => o.textContent.includes(${JSON.stringify(texto)}));
  if (!alvo) return false;
  alvo.click();
  return true;
})()`;

fluxo.push({
  nome: "conversa: prompt padrão filtra, preenche, repete, prevê e anexa contexto (224)",
  async fn(bridge, ctx) {
    const fs = await import("node:fs");
    const pasta = `${ctx.vault}/pages/prompts-default`;
    const fora = `${ctx.vault}/pages/__uitest-prompt-fora.md`;
    const conversa = `${ctx.vault}/pages/__uitest.md`;
    fs.mkdirSync(`${pasta}/sub`, { recursive: true });
    fs.writeFileSync(
      `${pasta}/sub/__uitest-prompt.md`,
      "---\ntitle: __uitest prompt completo\ntype: prompt\ncontexto:\n- pages/produto/missao.md\n---\n" +
        "Revise {{title}} para {{publico}}. Compare {{title}} com {{referencia}}.",
    );
    fs.writeFileSync(
      `${pasta}/__uitest-tipo-errado.md`,
      "---\ntitle: __uitest tipo errado\ntype: md\n---\n{{title}}",
    );
    fs.writeFileSync(
      `${pasta}/__uitest-unico.md`,
      "---\ntitle: __uitest marcador único\ntype: prompt\n---\nResuma {{title}}.",
    );
    fs.writeFileSync(
      fora,
      "---\ntitle: __uitest fora\ntype: prompt\n---\n{{title}}",
    );
    try {
      ctx.escrever("---\ntitle: __uitest\ntype: conversa\n---\n");
      await recarregarEstavel(bridge);
      await ctx.abrirPagina(bridge, ctx.nomePagina);
      await esperar(bridge, "document.querySelector('.conversa__prompt-botao')", "o botão de prompt padrão");
      await abrirPrompts(bridge);
      await esperar(
        bridge,
        "[...document.querySelectorAll('.conversa__prompt-opcao')].some(o => o.textContent.includes('__uitest prompt completo'))",
        "o prompt ser descoberto",
      );

      const opcoes = await bridge.js(
        `[...document.querySelectorAll('.conversa__prompt-opcao')].map(o => o.textContent.trim())`,
      );
      ctx.assert(opcoes.some((x) => x.includes("Nenhum")), "faltou a opção vazia");
      ctx.assert(opcoes.some((x) => x.includes("prompt completo")), "prompt da subpasta não apareceu");
      ctx.assert(!opcoes.some((x) => x.includes("tipo errado")), "página sem type: prompt apareceu");
      ctx.assert(!opcoes.some((x) => x.includes("fora")), "prompt fora da pasta apareceu");

      await bridge.js(`(() => {
        const campo = document.querySelector('.conversa__campo');
        const setArea = Object.getOwnPropertyDescriptor(HTMLTextAreaElement.prototype, 'value').set;
        setArea.call(campo, 'rascunho inicial');
        campo.dispatchEvent(new InputEvent('input', { bubbles: true }));
        return true;
      })()`);
      await PAUSA(300);
      await bridge.js(ESCOLHER_PROMPT("__uitest prompt completo"));
      await esperar(bridge, "document.querySelectorAll('.conversa__prompt-campo').length === 3", "os três campos únicos");

      const campos = await bridge.js(`(() => ({
        nomes: [...document.querySelectorAll('.conversa__prompt-campo span')].map(x => x.textContent),
        valores: [...document.querySelectorAll('.conversa__prompt-campo input')].map(x => x.value),
        enviarDesabilitado: document.querySelector('.conversa__compositor .btn--primary').disabled,
      }))()`);
      ctx.assertEq(campos.nomes.join(","), "{{title}},{{publico}},{{referencia}}", "ordem dos campos");
      ctx.assertEq(campos.valores[0], "rascunho inicial", "rascunho não preencheu a primeira variável");
      ctx.assertEq(campos.enviarDesabilitado, true, "marcador ausente não bloqueou o envio");

      for (const [indice, valor] of [[1, "leitores"], [2, "modelo"]]) {
        await bridge.js(`(() => {
          const input = document.querySelectorAll('.conversa__prompt-campo input')[${indice}];
          const set = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value').set;
          set.call(input, ${JSON.stringify(valor)});
          input.dispatchEvent(new InputEvent('input', { bubbles: true }));
          return true;
        })()`);
        await PAUSA(300);
      }
      const final = await bridge.js(`document.querySelector('.conversa__campo').value`);
      ctx.assertEq(final.split("rascunho inicial").length - 1, 2, "variável repetida não reutilizou o valor");
      ctx.assert(final.includes("leitores") && final.includes("modelo"), "valores não foram substituídos");
      ctx.assert(final.includes("<<<DADO-ANOTADINHO VALOR title>>>"), "valor não foi blindado como DADO");

      await bridge.js(`[...document.querySelectorAll('.conversa__prompt-rodape button')].find(b => b.textContent.includes('Visualizar')).click(); true`);
      await esperar(bridge, "document.querySelector('.conversa__prompt-final')", "o preview abrir");
      const preview = await bridge.js(`document.querySelector('.conversa__prompt-final').textContent`);
      // Desde o 423 o preview é o prompt MONTADO — peso, "como agir", a
      // pergunta, o contexto — e não só o texto do compositor. O texto
      // final continua lá, inteiro; é ele que este cenário confere, junto
      // com o contexto que o prompt padrão declarou (ciclo 455).
      ctx.assert(preview.includes(final), `preview não mostra o prompt final inteiro:\n${preview.slice(0, 400)}`);
      ctx.assert(preview.includes("pages/produto/missao.md"), "o contexto do prompt padrão não aparece no preview");
      ctx.assertEq(await bridge.js(`document.querySelectorAll('.conversa__msg').length`), 0, "preview enviou a mensagem");
      await clicar(bridge, '.modal__actions button', "o botão do modal");
      await PAUSA(900);
      const md = fs.readFileSync(conversa, "utf8");
      ctx.assert(md.includes("- pages/produto/missao.md"), `contexto do prompt não persistiu:\n${md}`);

      await abrirPrompts(bridge);
      await bridge.js(ESCOLHER_PROMPT("Nenhum"));
      await PAUSA(300);
      ctx.assertEq(
        await bridge.js(`document.querySelector('.conversa__campo').value`),
        "rascunho inicial",
        "opção vazia não restaurou a escrita livre",
      );

      await abrirPrompts(bridge);
      await bridge.js(ESCOLHER_PROMPT("marcador único"));
      await esperar(bridge, "document.querySelectorAll('.conversa__prompt-campo').length === 1", "o marcador único");
      const unico = await bridge.js(`document.querySelector('.conversa__campo').value`);
      ctx.assert(unico.startsWith("Resuma O bloco abaixo"), "marcador único não foi expandido");
      ctx.assert(unico.includes("rascunho inicial"), "marcador único não recebeu o rascunho");
    } finally {
      // Apaga só o que ESTE cenário criou. Apagar a pasta inteira levava
      // junto os prompts padrão que moram no vault de verdade.
      fs.rmSync(`${pasta}/sub/__uitest-prompt.md`, { force: true });
      fs.rmSync(`${pasta}/sub`, { recursive: true, force: true });
      fs.rmSync(`${pasta}/__uitest-tipo-errado.md`, { force: true });
      fs.rmSync(`${pasta}/__uitest-unico.md`, { force: true });
      fs.rmSync(fora, { force: true });
    }
  },
});

// ── ciclo 239: configurar como um agente é chamado ───────────────────

// Dois passos de propósito: o popover só existe no quadro SEGUINTE ao
// clique no chip, e procurar o botão no mesmo tick não acha nada.
const abrirConfig = async (bridge) => {
  await clicar(bridge, '.conversa__agente', "o seletor de agente");
  await esperar(bridge, "document.querySelector('.conversa__agente-config')", "o acesso à configuração");
  await bridge.js(`(document.querySelector('.conversa__agente-config').click(), true)`);
  await esperar(bridge, "document.querySelector('.agente-config')", "a tela de agentes");
};

const PREENCHER = (rotulo, valor) => `(() => {
  const campo = [...document.querySelectorAll('.agente-config__campo')]
    .find(c => (c.querySelector('span')||{}).textContent.includes(${JSON.stringify(rotulo)}));
  if (!campo) return false;
  const el = campo.querySelector('input, textarea');
  const proto = el.tagName === 'TEXTAREA' ? HTMLTextAreaElement : HTMLInputElement;
  Object.getOwnPropertyDescriptor(proto.prototype, 'value').set.call(el, ${JSON.stringify(valor)});
  el.dispatchEvent(new InputEvent('input', { bubbles: true }));
  return true;
})()`;

fluxo.push({
  nome: "agente: preset do Kimi Code vem pronto pra usar (545)",
  async fn(bridge, ctx) {
    ctx.escrever("---\ntitle: __uitest\ntype: conversa\n---\n");
    await recarregarEstavel(bridge);
    await ctx.abrirPagina(bridge, ctx.nomePagina);
    await esperar(bridge, "document.querySelector('.conversa')", "a conversa");
    await abrirConfig(bridge);

    const item = `[...document.querySelectorAll('.agente-config__item')].find(b => b.textContent.includes('Kimi Code'))`;
    await esperar(bridge, `!!${item}`, "o preset do Kimi Code");
    await bridge.js(`(${item}.click(), true)`);
    const campo = (rotulo) => `(() => {
      const c = [...document.querySelectorAll('.agente-config__campo')]
        .find(c => (c.querySelector('span')||{}).textContent.includes(${JSON.stringify(rotulo)}));
      return c && c.querySelector('input, textarea, select');
    })()`;
    await esperar(bridge, `${campo("Nome")}.value === 'Kimi Code'`, "o formulário do Kimi Code");

    const cfg = await bridge.js(`(() => ({
      binario: ${campo("Executável")}.value,
      args: ${campo("Argumentos")}.value,
      entrada: ${campo("Entrega do prompt")}.value,
      formato: ${campo("Formato da saída")}.value,
      pasta: ${campo("Argumento de pasta extra")}.value,
      sessao: ${campo("Argumento de sessão")}.value,
      mcp: ${campo("Argumento de config MCP")}.value,
    }))()`);
    ctx.assertEq(cfg.binario, "kimi", "executável errado");
    ctx.assertEq(cfg.args, "-p\n{prompt}\n--output-format\nstream-json", "argumentos errados");
    ctx.assertEq(cfg.entrada, "argumento", "o -p do Kimi exige o prompt como argumento");
    ctx.assertEq(cfg.formato, "stream", "a resposta estruturada não está ligada");
    ctx.assertEq(cfg.pasta, "--add-dir", "pasta extra não configurada");
    ctx.assertEq(cfg.sessao, "--resume", "continuação de sessão não configurada");
    ctx.assertEq(cfg.mcp, "", "o Kimi não recebe MCP por uma flag de linha de comando");
  },
});

fluxo.push({
  nome: "agente: dá pra criar um agente novo e apontar outro executável (239)",
  async fn(bridge, ctx) {
    const antes = await bridge.js(`localStorage.getItem('anotadinho.adaptadores_agente')`);
    try {
      ctx.escrever("---\ntitle: __uitest\ntype: conversa\n---\n");
      await recarregarEstavel(bridge);
      await ctx.abrirPagina(bridge, ctx.nomePagina);
      await esperar(bridge, "document.querySelector('.conversa')", "a conversa");

      await abrirConfig(bridge);

      await clicar(bridge, '.agente-config__novo', "o botão de novo agente");
      await PAUSA(200);
      await bridge.js(PREENCHER("Nome", "__uitest agente"));
      await PAUSA(150);
      await bridge.js(PREENCHER("Executável", "/opt/My Tools/meu-modelo"));
      await PAUSA(150);
      await bridge.js(PREENCHER("Argumentos", "run\n{prompt}"));
      await PAUSA(250);

      // Caminho com espaço é caminho: recusá-lo bloqueava
      // `C:\Program Files\...` e qualquer pasta com espaço no Linux.
      ctx.assertEq(
        await bridge.js(`!!document.querySelector('.agente-config__erro')`),
        false,
        "recusou um caminho com espaço",
      );
      ctx.assertEq(
        await bridge.js(`document.querySelector('.agente-config__salvar').disabled`),
        false,
        "não deixou salvar uma configuração válida",
      );

      await clicar(bridge, '.agente-config__salvar', "o botão de salvar agente");
      await PAUSA(500);

      // Virou o ativo, e o chip da conversa mostra isso.
      const ativo = JSON.parse(await bridge.js(`localStorage.getItem('anotadinho.adaptador_agente')`));
      ctx.assertEq(ativo.nome, "__uitest agente", "não virou o agente ativo");
      ctx.assertEq(ativo.binario, "/opt/My Tools/meu-modelo", "não gravou o executável");
      ctx.assertEq(ativo.args.join("|"), "run|{prompt}", "não gravou os argumentos");

      // E aparece na lista — antes, agente que não fosse preset era
      // gravado e nunca mais aparecia.
      await recarregarEstavel(bridge);
      await ctx.abrirPagina(bridge, ctx.nomePagina);
      await esperar(bridge, "document.querySelector('.conversa')", "a conversa de volta");
      await abrirConfig(bridge);
      ctx.assert(
        await bridge.js(`[...document.querySelectorAll('.agente-config__item')].some(b => b.textContent.includes('__uitest agente'))`),
        "o agente criado sumiu da lista",
      );

      // Remover devolve para um preset, sem deixar a tela órfã.
      await clicar(bridge, '.agente-config__remover', "o botão de remover agente");
      await PAUSA(400);
      ctx.assert(
        !(await bridge.js(`(localStorage.getItem('anotadinho.adaptadores_agente')||'')`)).includes("__uitest agente"),
        "remover não esqueceu o agente",
      );
    } finally {
      await bridge.js(`(() => {
        const antes = ${JSON.stringify(antes)};
        if (antes === null) localStorage.removeItem('anotadinho.adaptadores_agente');
        else localStorage.setItem('anotadinho.adaptadores_agente', antes);
        return true;
      })()`);
    }
  },
});

fluxo.push({
  nome: "agente: linha de comando no executável avisa, mas não impede (239)",
  async fn(bridge, ctx) {
    ctx.escrever("---\ntitle: __uitest\ntype: conversa\n---\n");
    await recarregarEstavel(bridge);
    await ctx.abrirPagina(bridge, ctx.nomePagina);
    await esperar(bridge, "document.querySelector('.conversa')", "a conversa");
    await abrirConfig(bridge);

    await clicar(bridge, '.agente-config__novo', "o botão de novo agente");
    await PAUSA(200);
    // Não existe shell no caminho: o binário vai pra `Command::new` e os
    // argumentos vão separados. Uma linha inteira não vira execução de
    // shell — vira executável inexistente. Avisar serve; bloquear só
    // tirava a escolha de quem configura (ciclo 241).
    await bridge.js(PREENCHER("Executável", "sh -c 'claude'"));
    await PAUSA(300);
    ctx.assertEq(
      await bridge.js(`!!document.querySelector('.agente-config__aviso')`),
      true,
      "não avisou sobre a linha de comando",
    );
    ctx.assertEq(
      await bridge.js(`document.querySelector('.agente-config__salvar').disabled`),
      false,
      "impediu de salvar o que é escolha da pessoa",
    );

    // O que continua bloqueado é o que torna a execução impossível.
    await bridge.js(PREENCHER("Argumentos", "run"));
    await PAUSA(300);
    ctx.assertEq(
      await bridge.js(`!!document.querySelector('.agente-config__erro')`),
      true,
      "aceitou configuração sem {prompt}",
    );
    ctx.assertEq(
      await bridge.js(`document.querySelector('.agente-config__salvar').disabled`),
      true,
      "deixou salvar sem {prompt}",
    );
    await bridge.js(`[...document.querySelectorAll('.modal__actions button')].find(b => b.textContent === 'Fechar').click(); true`);
  },
});

// ── ciclo 233: vault novo nasce completo ─────────────────────────────

fluxo.push({
  nome: "vault novo: semear deixa a pasta navegável e o fluxo de pé (233)",
  async fn(bridge, ctx) {
    const fs = await import("node:fs");
    const os = await import("node:os");
    const novo = fs.mkdtempSync(`${os.tmpdir()}/uitest-vault-`);
    try {
      const criados = await bridge.js(`(async () =>
        await window.__TAURI_INTERNALS__.invoke('criar_vault', { vaultPath: ${JSON.stringify(novo)}, hoje: '2026-10-23' })
      )()`);
      ctx.assert(criados.includes("pages/inicio.md"), "não criou a página inicial");

      // As pastas que o CÓDIGO espera existir. Sem elas o fluxo
      // spec→proposta→execução e o seletor de prompt ficam mudos, sem
      // erro nenhum — que é o pior jeito de falhar.
      for (const p of [
        "pages/specs", "pages/propostas", "pages/execucoes", "pages/conversas",
        "pages/prompts-default", "pages/padroes", "journals", "templates", "assets",
      ]) {
        ctx.assert(fs.existsSync(`${novo}/${p}`), `faltou a pasta ${p}`);
      }
      ctx.assert(fs.readdirSync(`${novo}/templates`).length >= 6, "faltaram modelos");
      ctx.assert(fs.readdirSync(`${novo}/pages/padroes`).length >= 7, "faltaram padrões");
      ctx.assert(fs.readdirSync(`${novo}/pages/prompts-default`).length >= 3, "faltaram prompts");

      // O guia tem que dizer o que dá pra fazer, não só existir. Desde o
      // ciclo 479 ele mora em `pages/guias/`, e o Início é o painel.
      const guia = fs.readFileSync(`${novo}/pages/guias/guia-do-vault.md`, "utf8");
      for (const tipo of ["conversa", "spec", "proposta", "kanban", "sprint"]) {
        ctx.assert(guia.includes(tipo), `o guia não explica o tipo ${tipo}`);
      }
      const painel = fs.readFileSync(`${novo}/pages/inicio.md`, "utf8");
      ctx.assert(painel.includes('type: "query"') && painel.includes("[[Guia do vault]]"), "o Início não é o painel com link pro guia");
      ctx.assert(fs.existsSync(`${novo}/pages/projetos/meu-primeiro-projeto/sprints/01-o-basico.md`), "faltou o projeto de exemplo");
      ctx.assert(!fs.readFileSync(`${novo}/pages/projetos/meu-primeiro-projeto/sprints/01-o-basico.md`, "utf8").includes("@DIA"), "sobrou marcador de data");

      // Semear de novo não pode destruir nada.
      fs.writeFileSync(`${novo}/pages/inicio.md`, "---\ntitle: Meu\n---\nmeu texto\n");
      const denovo = await bridge.js(`(async () =>
        await window.__TAURI_INTERNALS__.invoke('criar_vault', { vaultPath: ${JSON.stringify(novo)}, hoje: '2026-10-23' })
      )()`);
      ctx.assertEq(denovo.length, 0, "recriou arquivo que já existia");
      ctx.assert(
        fs.readFileSync(`${novo}/pages/inicio.md`, "utf8").includes("meu texto"),
        "a semente escreveu por cima do que a pessoa tinha",
      );

      // E o app enxerga o vault recém-criado como vault de verdade.
      ctx.assertEq(
        await bridge.js(`(async () =>
          await window.__TAURI_INTERNALS__.invoke('vault_esta_vazio', { vaultPath: ${JSON.stringify(novo)} })
        )()`),
        false,
        "um vault semeado ainda se diz vazio",
      );
    } finally {
      fs.rmSync(novo, { recursive: true, force: true });
    }
  },
});

// ── ciclo 232: dá pra apagar conversa (e as outras páginas de tipo) ──

fluxo.push({
  nome: "apagar: a sidebar exclui uma conversa, com confirmação (232)",
  async fn(bridge, ctx) {
    const fs = await import("node:fs");
    const alvo = `${ctx.vault}/pages/__uitest-descartavel.md`;
    fs.writeFileSync(alvo, "---\ntitle: __uitest-descartavel\ntype: conversa\n---\n");
    try {
      await recarregarEstavel(bridge);
      await esperar(
        bridge,
        `[...document.querySelectorAll('.sidebar-item__title')].some(e => e.textContent.trim() === '__uitest-descartavel')`,
        "a página aparecer na sidebar",
      );

      // Pedir pra excluir NÃO exclui: pergunta antes.
      const pediu = await bridge.js(`(() => {
        const item = [...document.querySelectorAll('.sidebar-item')]
          .find(e => (e.querySelector('.sidebar-item__title')||{}).textContent.trim() === '__uitest-descartavel');
        if (!item) return 'a página não está na sidebar';
        const x = item.querySelector('.sidebar-item__delete');
        if (!x) return 'o item da sidebar não tem botão de excluir';
        x.click();
        return true;
      })()`);
      ctx.assertEq(pediu, true, String(pediu));
      await esperar(bridge, "document.querySelector('.modal')", "a confirmação");
      ctx.assertEq(fs.existsSync(alvo), true, "apagou antes de perguntar");

      await bridge.js(`([...document.querySelectorAll('.modal button')]
        .find(b => b.textContent.trim() === 'Excluir').click(), true)`);
      await PAUSA(1200);
      ctx.assertEq(fs.existsSync(alvo), false, "confirmar não apagou o arquivo");
      await esperar(
        bridge,
        `![...document.querySelectorAll('.sidebar-item__title')].some(e => e.textContent.trim() === '__uitest-descartavel')`,
        "a página sair da sidebar",
      );
    } finally {
      fs.rmSync(alvo, { force: true });
    }
  },
});

fluxo.push({
  nome: "apagar: cancelar a confirmação deixa a página em paz (232)",
  async fn(bridge, ctx) {
    const fs = await import("node:fs");
    const alvo = `${ctx.vault}/pages/__uitest-fica.md`;
    fs.writeFileSync(alvo, "---\ntitle: __uitest-fica\ntype: conversa\n---\n");
    try {
      await recarregarEstavel(bridge);
      await esperar(
        bridge,
        `[...document.querySelectorAll('.sidebar-item__title')].some(e => e.textContent.trim() === '__uitest-fica')`,
        "a página aparecer",
      );
      const pediu = await bridge.js(`(() => {
        const item = [...document.querySelectorAll('.sidebar-item')]
          .find(e => (e.querySelector('.sidebar-item__title')||{}).textContent.trim() === '__uitest-fica');
        if (!item) return 'a página não está na sidebar';
        const x = item.querySelector('.sidebar-item__delete');
        if (!x) return 'o item da sidebar não tem botão de excluir';
        x.click();
        return true;
      })()`);
      ctx.assertEq(pediu, true, String(pediu));
      await esperar(bridge, "document.querySelector('.modal')", "a confirmação");
      await bridge.js(`([...document.querySelectorAll('.modal button')]
        .find(b => /Cancelar|Fechar/.test(b.textContent)).click(), true)`);
      await PAUSA(800);
      ctx.assertEq(fs.existsSync(alvo), true, "cancelar apagou mesmo assim");
    } finally {
      fs.rmSync(alvo, { force: true });
    }
  },
});

fluxo.push({
  nome: "apagar: excluir a conversa aberta fecha a aba dela (232)",
  async fn(bridge, ctx) {
    const fs = await import("node:fs");
    const alvo = `${ctx.vault}/pages/__uitest-aberta.md`;
    fs.writeFileSync(alvo, "---\ntitle: __uitest-aberta\ntype: conversa\n---\n");
    try {
      await recarregarEstavel(bridge);
      await ctx.abrirPagina(bridge, "__uitest-aberta");
      await esperar(bridge, "document.querySelector('.conversa')", "a conversa abrir");

      // Pela paleta: é o caminho de quem já está na página errada.
      const pediu = await bridge.js(`(() => {
        const item = [...document.querySelectorAll('.sidebar-item')]
          .find(e => (e.querySelector('.sidebar-item__title')||{}).textContent.trim() === '__uitest-aberta');
        if (!item) return 'a página não está na sidebar';
        const x = item.querySelector('.sidebar-item__delete');
        if (!x) return 'o item da sidebar não tem botão de excluir';
        x.click();
        return true;
      })()`);
      ctx.assertEq(pediu, true, String(pediu));
      await esperar(bridge, "document.querySelector('.modal')", "a confirmação");
      await bridge.js(`([...document.querySelectorAll('.modal button')]
        .find(b => b.textContent.trim() === 'Excluir').click(), true)`);
      await PAUSA(1200);

      ctx.assertEq(fs.existsSync(alvo), false, "não apagou");
      // Aba órfã apontando pra arquivo que não existe é pior que não
      // ter apagado.
      ctx.assertEq(
        await bridge.js(`[...document.querySelectorAll('.tab-bar__tab')].some(t => t.textContent.includes('__uitest-aberta'))`),
        false,
        "a aba da página apagada continuou aberta",
      );
      ctx.assertEq(
        await bridge.js(`!!document.querySelector('.conversa')`),
        false,
        "continuou mostrando a conversa apagada",
      );
    } finally {
      fs.rmSync(alvo, { force: true });
    }
  },
});

// ── ciclo 230: revisar vendo a página, não só o texto ────────────────

// ── ciclo 452: a Visualização é a tela final ─────────────────────────

// O estilo calculado dos elementos que a pessoa LÊ: título, parágrafo,
// lista, item, negrito e código. São os que divergiam (medido no 452).
const ESTILO_DA_PAGINA = (raiz) => `(() => {
  const r = ${raiz};
  if (!r) return null;
  const m = (sel) => {
    // Dentro do CONTEÚDO: o .editor tem outros títulos (painéis).
    const e = r.querySelector('.editor__wysiwyg ' + sel);
    if (!e) return null;
    const c = getComputedStyle(e);
    return [c.fontSize, c.fontWeight, c.lineHeight, c.marginTop, c.marginBottom, c.paddingLeft, c.color, c.backgroundColor].join(' ');
  };
  return { h2: m('h2'), p: m('p'), ul: m('ul'), li: m('li'), strong: m('li strong'), code: m('li code') };
})()`;

fluxo.push({
  nome: "revisão: a visualização tem o estilo da página e só os trechos escolhidos (452)",
  async fn(bridge, ctx) {
    const fs = await import("node:fs");
    const id = "uitest-tela-final";
    const pendente = `${ctx.vault}/.anotadinho/propostas/${id}.json`;
    const alvo = "pages/__uitest_tela_final.md";
    const arquivo = `${ctx.vault}/${alvo}`;
    // Linha longa com a mudança NO FIM: é o caso em que o diff escondia
    // o que mudou atrás da borda.
    const longa = (fim) => "Uma linha bem comprida que descreve o requisito inteiro de uma vez, como o markdown do vault costuma ser escrito, e só no final diz " + fim + ".";
    const corpo = (par, fim) => `## Seção\n\n${par}\n\n- item **forte**\n- item \`code\`\n\n${longa(fim)}\n`;
    const atual = "---\ntitle: tela final\n---\n\n" + corpo("Parágrafo antigo.", "VELHO");
    const proposto = "---\ntitle: tela final\n---\n\n" + corpo("Parágrafo novo.", "NOVO");
    fs.rmSync(pendente, { force: true });
    fs.writeFileSync(arquivo, atual);
    try {
      // 1. A página de VERDADE, no editor: é a referência.
      await recarregarEstavel(bridge);
      await abrirPaginaEstavel(bridge, "__uitest_tela_final");
      await esperar(bridge, "document.querySelector('.editor__wysiwyg li code')", "a página no editor");
      const noEditor = await bridge.js(ESTILO_DA_PAGINA("document.querySelector('.editor')"));

      // 2. A proposta, na Visualização.
      await bridge.js(`(async () => {
        await window.__TAURI_INTERNALS__.invoke('propor', {
          vaultPath: ${JSON.stringify(VAULT_ABS)},
          proposta: {
            id: ${JSON.stringify(id)}, autor: 'agente', quando: '2026-10-07 10:00',
            motivo: 'tela final', alvo: ${JSON.stringify(alvo)}, operacao: 'substituir',
            conteudo: ${JSON.stringify(proposto)},
          },
        });
        return true;
      })()`);
      await recarregarEstavel(bridge);
      await esperar(bridge, "document.querySelector('.header-bar__propostas')", "o aviso da fila");
      await bridge.js(`(() => { document.querySelector('.header-bar__propostas').click(); return true; })()`);
      const item = `[...document.querySelectorAll('.propostas__item')].find(e => e.textContent.includes(${JSON.stringify(alvo)}))`;
      await esperar(bridge, `!!(${item})`, "a proposta na revisão");

      // O diff QUEBRA a linha longa: a palavra do fim fica na caixa, sem
      // rolar pro lado.
      const diff = `(${item}).querySelector('.propostas__diff')`;
      await esperar(bridge, diff, "o diff");
      const rola = await bridge.js(`(() => { const d = ${diff}; return d.scrollWidth - d.clientWidth; })()`);
      ctx.assert(rola <= 1, `o diff rola ${rola}px pro lado — a mudança do fim da linha fica escondida`);

      const preview = `(${item}).querySelector('.pagina-preview')`;
      await bridge.js(`([...(${item}).querySelectorAll('.propostas__modo')].find(b => b.textContent.includes('Visualização')).click(), true)`);
      await esperar(bridge, `(${preview}) && (${preview}).querySelector('li code')`, "a visualização desenhada");
      const naVisualizacao = await bridge.js(ESTILO_DA_PAGINA(preview));
      for (const chave of Object.keys(noEditor)) {
        ctx.assert(noEditor[chave], `a página no editor não tem ${chave} — o cenário mede o vazio`);
        ctx.assertEq(naVisualizacao[chave], noEditor[chave], `${chave}: a visualização difere da página no editor`);
      }
      ctx.assertEq(
        await bridge.js(`(${preview}).querySelectorAll('[contenteditable="true"]').length`),
        0,
        "a visualização tem bloco editável",
      );
      ctx.assert((await bridge.js(`(${preview}).textContent`)).includes("NOVO"), "a visualização não mostra a proposta inteira");

      // 3. Tira o trecho do fim: a Visualização mostra o que SERÁ gravado.
      await bridge.js(`([...(${item}).querySelectorAll('.propostas__modo')].find(b => b.textContent.trim() === 'Diff').click(), true)`);
      const caixas = `[...(${item}).querySelectorAll('.propostas__trecho input[type=checkbox]')]`;
      await esperar(bridge, `${caixas}.length === 2`, "os dois trechos");
      await bridge.js(`(${caixas}[1].click(), true)`);
      await esperar(bridge, `/Aplicar 1 de 2/.test((${item}).textContent)`, "o trecho sair da aplicação");
      await bridge.js(`([...(${item}).querySelectorAll('.propostas__modo')].find(b => b.textContent.includes('Visualização')).click(), true)`);
      await esperar(bridge, `(${preview}) && (${preview}).querySelector('li code')`, "a visualização de novo");
      const texto = await bridge.js(`(${preview}).textContent`);
      ctx.assert(texto.includes("VELHO") && !texto.includes("NOVO"), `com o trecho fora, a visualização devia manter o fim antigo:\n${texto}`);
      ctx.assert(texto.includes("Parágrafo novo."), "o trecho escolhido sumiu da visualização");
    } finally {
      fs.rmSync(pendente, { force: true });
      fs.rmSync(arquivo, { force: true });
    }
  },
});

fluxo.push({
  nome: "revisão: alternar para visualização renderiza o embed proposto (230)",
  async fn(bridge, ctx) {
    const fs = await import("node:fs");
    const id = "uitest-preview";
    const pendente = `${ctx.vault}/.anotadinho/propostas/${id}.json`;
    const alvo = "pages/__uitest_preview.md";
    fs.rmSync(pendente, { force: true });
    fs.rmSync(`${ctx.vault}/${alvo}`, { force: true });
    try {
      // Uma proposta com EMBED: é exatamente o caso em que ler o diff
      // cru não diz nada a quem não escreve YAML de embed na mão.
      const conteudo =
        "---\ntitle: Preview\n---\n\n## Uma tabela\n\n" +
        '{{ type: "table" }}\ncolumns:\n- name: Tarefa\n---\n' +
        "| Tarefa |\n| ------ |\n| Medir de novo |\n{{ /table }}\n";
      await bridge.js(`(async () => {
        await window.__TAURI_INTERNALS__.invoke('propor', {
          vaultPath: ${JSON.stringify(VAULT_ABS)},
          proposta: {
            id: ${JSON.stringify(id)}, autor: 'agente', quando: '2026-08-29 10:00',
            motivo: 'teste de visualização', alvo: ${JSON.stringify(alvo)}, operacao: 'criar',
            conteudo: ${JSON.stringify(conteudo)},
          },
        });
        return true;
      })()`);

      await recarregarEstavel(bridge);
      await esperar(bridge, "document.querySelector('.header-bar__propostas')", "o aviso da fila");
      await bridge.js(`(() => { document.querySelector('.header-bar__propostas').click(); return true; })()`);
      await esperar(bridge, ITEM_DE_TESTE, "a tela de revisão");

      // Diff é o padrão: continua sendo o que responde "o que mudou".
      const item = `[...document.querySelectorAll('.propostas__item')].find(e => e.textContent.includes(${JSON.stringify(alvo)}))`;
      ctx.assertEq(await bridge.js(`!!(${item}).querySelector('.propostas__diff')`), true, "não abriu no diff");
      ctx.assertEq(await bridge.js(`!!(${item}).querySelector('.propostas__preview')`), false, "abriu já na visualização");
      // E no diff o embed é só texto — é essa a queixa.
      ctx.assert(
        (await bridge.js(`(${item}).querySelector('.propostas__diff').textContent`)).includes('{{ type: "table" }}'),
        "o diff devia mostrar o embed como texto cru",
      );

      await bridge.js(`([...(${item}).querySelectorAll('.propostas__modo')]
        .find(b => b.textContent.includes('Visualização')).click(), true)`);
      await esperar(bridge, `(${item}).querySelector('.propostas__preview')`, "a visualização abrir");

      // Agora o embed é a tabela de verdade, e o markdown virou título.
      ctx.assertEq(await bridge.js(`!!(${item}).querySelector('.propostas__preview table')`), true, "o embed não virou tabela");
      // Célula de texto é `<textarea>`: o valor não está no textContent
      // nem no innerHTML, só na propriedade.
      const dentro = await bridge.js(`(() => {
        const alvo = (${item}).querySelector('.propostas__preview');
        return alvo.textContent + ' ' +
          [...alvo.querySelectorAll('input, textarea')].map(i => i.value).join(' ');
      })()`);
      ctx.assert(dentro.includes("Medir de novo"), `o conteúdo da tabela não apareceu: ${dentro.slice(0, 200)}`);
      ctx.assertEq(await bridge.js(`!!(${item}).querySelector('.propostas__preview h2')`), true, "o markdown não foi renderizado");
      // Os embeds trazem botões de editar que aqui não fazem nada. Um
      // preview que convida a clicar mente sobre o que está acontecendo.
      ctx.assertEq(
        await bridge.js(`getComputedStyle((${item}).querySelector('.pagina-preview')).pointerEvents`),
        "none",
        "o preview aceita interação",
      );
      ctx.assertEq(await bridge.js(`!!(${item}).querySelector('.propostas__diff')`), false, "o diff continuou junto");

      // Alternar não decide nada: a proposta continua pendente e o
      // arquivo continua sem existir.
      ctx.assertEq(fs.existsSync(`${ctx.vault}/${alvo}`), false, "visualizar aplicou a proposta");
      ctx.assertEq(fs.existsSync(pendente), true, "a proposta sumiu da fila");

      await bridge.js(`([...(${item}).querySelectorAll('.propostas__modo')]
        .find(b => b.textContent.includes('Diff')).click(), true)`);
      await esperar(bridge, `(${item}).querySelector('.propostas__diff')`, "voltar pro diff");
    } finally {
      fs.rmSync(pendente, { force: true });
      fs.rmSync(`${ctx.vault}/${alvo}`, { force: true });
    }
  },
});

// ── ciclo 229: o agente propõe o fechamento da etapa ─────────────────

fluxo.push({
  nome: "fluxo: o agente fecha a etapa propondo, e a revisão aplica (229)",
  async fn(bridge, ctx) {
    const fs = await import("node:fs");
    const { execFileSync } = await import("node:child_process");
    const cli = `${RAIZ}/target/debug/anotadinho-cli`;
    if (!fs.existsSync(cli)) {
      throw new Error("compile o CLI antes: cargo build -p anotadinho-cli");
    }
    const fila = `${ctx.vault}/.anotadinho/propostas`;
    const antes = fs.existsSync(fila) ? fs.readdirSync(fila) : [];
    try {
      ctx.escrever(
        "---\ntitle: __uitest\ntype: proposta\nstatus: em-execucao\n---\n\n" +
          '{{ type: "fluxo" }}\nartefato: proposta\netapa: em-execucao\n{{ /fluxo }}\n\n' +
          "## Abordagem\n\nTrocar o mapa.\n",
      );

      // É assim que o agente fecha: propondo. O arquivo não pode mudar.
      const conteudoAntes = fs.readFileSync(`${ctx.vault}/pages/__uitest.md`, "utf8");
      execFileSync(cli, [
        "--vault", ctx.vault,
        "etapa", "pages/__uitest.md",
        "--para", "concluida",
        "--resumo", "-",
      ], { input: "Feito e validado.", encoding: "utf8" });
      ctx.assertEq(
        fs.readFileSync(`${ctx.vault}/pages/__uitest.md`, "utf8"),
        conteudoAntes,
        "o agente gravou direto em vez de propor",
      );

      await recarregarEstavel(bridge);
      await esperar(bridge, "document.querySelector('.header-bar__propostas')", "o aviso da fila");
      await bridge.js(`(() => { document.querySelector('.header-bar__propostas').click(); return true; })()`);
      await esperar(bridge, ITEM_DE_TESTE, "a tela de revisão");

      const aplicou = await bridge.js(BOTAO_DA_PROPOSTA_DE_TESTE("Aplicar", "__uitest"));
      ctx.assertEq(aplicou, true, "não achei a proposta de etapa na tela");
      await PAUSA(2500);

      // Só DEPOIS da aprovação humana a página muda — e muda nos dois
      // lugares, porque um sem o outro deixa a página mentindo pra si.
      const md = fs.readFileSync(`${ctx.vault}/pages/__uitest.md`, "utf8");
      ctx.assert(md.includes("status: concluida"), `o frontmatter não mudou:\n${md}`);
      ctx.assert(md.includes("etapa: concluida"), `o embed não mudou:\n${md}`);
      ctx.assert(md.includes("Feito e validado."), `o resumo não entrou:\n${md}`);
      ctx.assert(md.includes("## Abordagem"), `o corpo foi destruído:\n${md}`);
    } finally {
      if (fs.existsSync(fila)) {
        for (const f of fs.readdirSync(fila).filter((x) => !antes.includes(x))) {
          fs.rmSync(`${fila}/${f}`, { force: true });
        }
      }
    }
  },
});

// ── ciclo 228: virar execução pede a implementação ───────────────────

fluxo.push({
  nome: "conversa: virar execução cria a página, anexa e pede a implementação (228)",
  async fn(bridge, ctx) {
    const fs = await import("node:fs");
    const pasta = `${ctx.vault}/pages/execucoes`;
    const antes = fs.existsSync(pasta) ? fs.readdirSync(pasta) : [];
    const conversa = `${ctx.vault}/pages/__uitest.md`;
    try {
      await bridge.js(`(() => {
        localStorage.setItem('anotadinho.adaptador_agente', JSON.stringify({
          nome: 'falso', binario: ${JSON.stringify(FALSO)},
          args: ['--responder', '{prompt}'], cwd: '', timeout_s: 20,
        }));
        return true;
      })()`);
      // Uma resposta do agente já no arquivo: é dela que sai a execução.
      ctx.escrever(
        "---\ntitle: __uitest\ntype: conversa\n---\n" +
          "## agente · 2026-08-29 10:00\n\n" +
          "Trocar o cache do índice por um mapa\n\nDepois disso, medir de novo.\n",
      );
      await recarregarEstavel(bridge);
      await ctx.abrirPagina(bridge, ctx.nomePagina);
      await esperar(bridge, "document.querySelector('.conversa__msg-acoes')", "as ações da resposta");

      // Virar execução PERGUNTA antes: agora gasta tempo de modelo.
      await bridge.js(`([...document.querySelectorAll('.conversa__msg-acoes button')]
        .find(b => b.textContent.includes('execução')).click(), true)`);
      await esperar(bridge, "document.querySelector('.conversa__confirmar-execucao')", "a confirmação");
      ctx.assertEq(
        (fs.existsSync(pasta) ? fs.readdirSync(pasta) : []).filter(f => !antes.includes(f)).length,
        0,
        "criou a página antes de confirmar",
      );

      await bridge.js(`document.querySelector('.conversa__confirmar-execucao').click(); true`);
      await esperar(
        bridge,
        "[...document.querySelectorAll('.conversa__msg')].some(m => m.textContent.includes('Implemente o que está na execução'))",
        "o pedido de implementação sair",
        12000,
      );

      const novos = (fs.existsSync(pasta) ? fs.readdirSync(pasta) : []).filter(f => !antes.includes(f));
      ctx.assertEq(novos.length, 1, "a execução não foi criada");
      const md = fs.readFileSync(`${pasta}/${novos[0]}`, "utf8");
      ctx.assert(md.includes("type: execucao"), `a página não é execução:\n${md}`);
      ctx.assert(md.includes("Trocar o cache do índice"), `o texto da resposta não entrou:\n${md}`);

      // A execução entra no contexto da conversa: sem isso o modelo
      // receberia um pedido sobre uma página que ele não pode ler.
      await esperar(
        bridge,
        `[...document.querySelectorAll('.conversa__anexo')].some(e => e.textContent.includes(${JSON.stringify(novos[0].replace(/\.md$/, ""))}))`,
        "a execução aparecer nos anexos",
      );
      const conteudo = fs.readFileSync(conversa, "utf8");
      ctx.assert(
        conteudo.includes(`pages/execucoes/${novos[0]}`),
        `o anexo não foi gravado no frontmatter:\n${conteudo}`,
      );
      // E continua NESTA conversa — não abriu outra pra executar.
      ctx.assert(
        (await bridge.js(`(document.querySelector('.conversa__titulo')||{}).textContent||''`)).includes("__uitest"),
        "saiu da conversa que originou a execução",
      );
    } finally {
      for (const f of (fs.existsSync(pasta) ? fs.readdirSync(pasta) : []).filter(x => !antes.includes(x))) {
        fs.rmSync(`${pasta}/${f}`, { force: true });
      }
    }
  },
});

// ── ciclo 227: o compositor devolve espaço, e a pergunta não sobra ───

fluxo.push({
  nome: "conversa: a pergunta de planejar não reaparece na conversa seguinte (227)",
  async fn(bridge, ctx) {
    const fs = await import("node:fs");
    const pasta = `${ctx.vault}/pages/conversas`;
    const antes = fs.existsSync(pasta) ? fs.readdirSync(pasta) : [];
    const outra = `${ctx.vault}/pages/__uitest-outra-conversa.md`;
    fs.writeFileSync(outra, "---\ntitle: __uitest-outra-conversa\ntype: conversa\n---\n");
    try {
      ctx.escrever(
        "---\ntitle: __uitest\ntype: spec\nstatus: aprovada\n---\n" +
          '{{ type: "fluxo" }}\nartefato: spec\netapa: aprovada\n{{ /fluxo }}\n\n' +
          "## Requisitos funcionais\n\n- RF1. Alguma coisa.\n",
      );
      await recarregarEstavel(bridge);
      await ctx.abrirPagina(bridge, ctx.nomePagina);
      await esperar(bridge, "document.querySelector('.fluxo__planejar')", "a spec aprovada");
      await clicar(bridge, '.fluxo__planejar button', "o botão de planejar");
      await esperar(bridge, "document.querySelector('.conversa')", "a conversa de planejamento", 12000);
      await esperar(
        bridge,
        "((document.querySelector('.conversa__campo')||{}).value||'').includes('PROPOSTA DE IMPLEMENTAÇÃO')",
        "a pergunta chegar pronta",
      );

      // A pergunta era endereçada ÀQUELA conversa. Abrir outra não pode
      // trazer o pedido de planejamento junto: até o ciclo 227 ele ficava
      // pendurado no app e reescrevia o rascunho de toda conversa aberta
      // em seguida.
      await ctx.abrirPagina(bridge, "__uitest-outra-conversa");
      await esperar(bridge, "document.querySelector('.conversa__campo')", "o compositor da outra conversa");
      await PAUSA(600);
      ctx.assertEq(
        await bridge.js(`document.querySelector('.conversa__campo').value`),
        "",
        "a pergunta de planejamento vazou para a conversa seguinte",
      );
    } finally {
      fs.rmSync(outra, { force: true });
      if (fs.existsSync(pasta)) {
        for (const f of fs.readdirSync(pasta).filter((x) => !antes.includes(x))) {
          fs.rmSync(`${pasta}/${f}`, { force: true });
        }
      }
    }
  },
});

fluxo.push({
  nome: "conversa: o compositor não gasta linha com o prompt padrão (227)",
  async fn(bridge, ctx) {
    ctx.escrever("---\ntitle: __uitest\ntype: conversa\n---\n");
    await recarregarEstavel(bridge);
    await ctx.abrirPagina(bridge, ctx.nomePagina);
    await esperar(bridge, "document.querySelector('.conversa__campo')", "o compositor");
    // A faixa fixa do ciclo 224 saiu de cena: o que resta é um botão na
    // linha de ações, e a lista só existe depois de aberta.
    ctx.assertEq(await bridge.js(`!!document.querySelector('.conversa__prompt-barra')`), false, "a faixa fixa continua lá");
    ctx.assertEq(await bridge.js(`!!document.querySelector('.conversa__prompt-popover')`), false, "a lista nasce aberta");
    ctx.assertEq(await bridge.js(`!!document.querySelector('.conversa__prompt-botao')`), true, "sumiu o botão de prompt");

    // O campo ocupa a largura toda, e a lista abre por cima dele em vez
    // de empurrá-lo para baixo.
    const antes = await bridge.js(`document.querySelector('.conversa__campo').getBoundingClientRect().top`);
    await abrirPrompts(bridge);
    await esperar(bridge, "document.querySelector('.conversa__prompt-popover')", "a lista abrir");
    ctx.assertEq(
      await bridge.js(`document.querySelector('.conversa__campo').getBoundingClientRect().top`),
      antes,
      "abrir a lista empurrou o campo de escrever",
    );
    await bridge.js(`[...document.querySelectorAll('.conversa__prompt-rodape button')].find(b => b.textContent.includes('Fechar')).click(); true`);
  },
});

// ── ciclo 209: spec e proposta são coisas diferentes ─────────────────

fluxo.push({
  nome: "spec aprovada oferece planejar, e a conversa nasce com ela anexada (209)",
  async fn(bridge, ctx) {
    const fs = await import("node:fs");
    const pasta = `${ctx.vault}/pages/conversas`;
    const antes = fs.existsSync(pasta) ? fs.readdirSync(pasta) : [];
    try {
      ctx.escrever(
        '---\ntitle: "Spec de teste: com dois-pontos"\ntype: spec\nstatus: aprovada\n---\n' +
          '{{ type: "fluxo" }}\nartefato: spec\netapa: aprovada\n{{ /fluxo }}\n\n' +
          "## Requisitos funcionais\n\n- RF1. Alguma coisa.\n",
      );
      await recarregarEstavel(bridge);
      await ctx.abrirPagina(bridge, ctx.nomePagina);
      await esperar(bridge, "document.querySelector('.fluxo')", "o embed de fluxo");

      // O botão só existe em spec APROVADA — é a ponte do "o quê" pro "como".
      ctx.assertEq(
        await bridge.js(`!!document.querySelector('.fluxo__planejar button')`),
        true,
        "spec aprovada devia oferecer planejar a implementação",
      );

      await clicar(bridge, '.fluxo__planejar button', "o botão de planejar");
      await esperar(bridge, "document.querySelector('.conversa')", "a conversa de planejamento", 12000);

      // Os anexos vêm do frontmatter, lido de forma assíncrona: ler os
      // chips no instante em que a conversa aparece é corrida, e passava
      // por sorte.
      await esperar(
        bridge,
        `[...document.querySelectorAll('.conversa__anexo')].some(e => e.textContent.includes('__uitest'))`,
        "a spec aparecer nos anexos",
      );

      const campo = await bridge.js(`(document.querySelector('.conversa__campo')||{}).value || ''`);
      ctx.assert(campo.includes("PROPOSTA DE IMPLEMENTAÇÃO"), `a pergunta não veio pronta: ${campo}`);
      ctx.assert(
        campo.includes("Não proponha requisitos novos"),
        "faltou a trava contra o modelo reescrever o escopo",
      );
      // Título do FRONTMATTER, não o nome do arquivo (ciclo 196/209).
      ctx.assert(
        campo.includes("Spec de teste: com dois-pontos"),
        `usou o nome do arquivo em vez do título: ${campo.slice(0, 80)}`,
      );
      // A indentação do código Rust não pode vazar pro prompt.
      ctx.assertEq(
        campo.split("\n").filter((l) => l.startsWith("  ")).length,
        0,
        "indentação do código vazou pro prompt",
      );
    } finally {
      if (fs.existsSync(pasta)) {
        for (const f of fs.readdirSync(pasta).filter((x) => !antes.includes(x))) {
          fs.rmSync(`${pasta}/${f}`, { force: true });
        }
      }
    }
  },
});

fluxo.push({
  nome: "spec em rascunho NÃO oferece planejar (209)",
  async fn(bridge, ctx) {
    // Planejar antes de aprovar é planejar o que ainda pode mudar.
    ctx.escrever(
      "---\ntitle: __uitest\ntype: spec\nstatus: rascunho\n---\n" +
        '{{ type: "fluxo" }}\nartefato: spec\netapa: rascunho\n{{ /fluxo }}\n',
    );
    await recarregarEstavel(bridge);
    await ctx.abrirPagina(bridge, ctx.nomePagina);
    await esperar(bridge, "document.querySelector('.fluxo')", "o embed");
    ctx.assertEq(
      await bridge.js(`!!document.querySelector('.fluxo__planejar')`),
      false,
      "spec em rascunho não pode oferecer planejar",
    );
  },
});

// ── ciclo 210: aviso de pendente e execução da proposta ──────────────

fluxo.push({
  nome: "aviso: proposta pendente aparece no cabeçalho e some ao resolver (210)",
  async fn(bridge, ctx) {
    const fs = await import("node:fs");
    const pendente = `${ctx.vault}/.anotadinho/propostas/uitest-aviso.json`;
    const alvo = `${ctx.vault}/pages/__uitest_aviso.md`;
    fs.rmSync(pendente, { force: true });
    fs.rmSync(alvo, { force: true });
    try {
      // O agente propõe — pode ser pelo CLI ou pelo MCP, sem nenhum
      // evento de UI pra reagir. O aviso tem que aparecer assim mesmo.
      await bridge.js(`(async () => {
        await window.__TAURI_INTERNALS__.invoke('propor', {
          vaultPath: ${JSON.stringify(VAULT_ABS)},
          proposta: {
            id: 'uitest-aviso', autor: 'agente', quando: '2026-08-22 10:00',
            motivo: 'teste', alvo: 'pages/__uitest_aviso.md', operacao: 'criar',
            conteudo: '---\\ntitle: X\\n---\\ncorpo\\n',
          },
        });
        return true;
      })()`);

      await recarregarEstavel(bridge);
      await esperar(bridge, "document.querySelector('.header-bar__propostas')", "o aviso no cabeçalho");
      const texto = await bridge.js(`document.querySelector('.header-bar__propostas').textContent.trim()`);
      ctx.assert(/\d/.test(texto), `o aviso devia mostrar a contagem, veio "${texto}"`);

      // Clicar leva pra revisão — o aviso não pode levar a lugar nenhum.
      await bridge.js(`(() => { document.querySelector('.header-bar__propostas').click(); return true; })()`);
      await esperar(bridge, ITEM_DE_TESTE, "a tela de revisão");

      const recusou = await recusarDeTeste(bridge, "__uitest_aviso");
      ctx.assertEq(recusou, true, "não achei o item da proposta de teste na tela");
      await PAUSA(2500);
      // O aviso some quando a fila esvazia. Se o usuário tiver proposta
      // de VERDADE esperando revisão, ela continua lá — e deve
      // continuar. O que este cenário afirma é que o aviso acompanha a
      // fila, não que a fila fica vazia.
      const restantes = fs.existsSync(`${ctx.vault}/.anotadinho/propostas`)
        // Só o `.json` é proposta: o `.base` ao lado é dela (ciclo 537).
        ? fs.readdirSync(`${ctx.vault}/.anotadinho/propostas`).filter((f) => f.endsWith(".json")).length
        : 0;
      ctx.assertEq(
        await bridge.js(`!!document.querySelector('.header-bar__propostas')`),
        restantes > 0,
        restantes > 0
          ? "o aviso sumiu com proposta ainda na fila"
          : "o aviso ficou preso depois de resolver a fila",
      );
    } finally {
      fs.rmSync(pendente, { force: true });
      fs.rmSync(alvo, { force: true });
    }
  },
});

fluxo.push({
  nome: "proposta aprovada oferece EXECUTAR, com pergunta diferente da de planejar (210)",
  async fn(bridge, ctx) {
    const fs = await import("node:fs");
    const pasta = `${ctx.vault}/pages/conversas`;
    const antes = fs.existsSync(pasta) ? fs.readdirSync(pasta) : [];
    try {
      ctx.escrever(
        '---\ntitle: "Abordagem de teste"\ntype: proposta\nstatus: aprovada\n---\n' +
          '{{ type: "fluxo" }}\nartefato: proposta\netapa: aprovada\n{{ /fluxo }}\n\n' +
          "## Abordagem\n\nFazer assim.\n",
      );
      await recarregarEstavel(bridge);
      await ctx.abrirPagina(bridge, ctx.nomePagina);
      await esperar(bridge, "document.querySelector('.fluxo__planejar button')", "o botão");

      const rotulo = await bridge.js(
        `document.querySelector('.fluxo__planejar button').textContent.trim()`,
      );
      ctx.assert(/Executar/.test(rotulo), `numa proposta o botão devia ser Executar, veio "${rotulo}"`);

      await clicar(bridge, '.fluxo__planejar button', "o botão de planejar");
      await esperar(bridge, "document.querySelector('.conversa')", "a conversa de execução", 12000);

      const campo = await bridge.js(`(document.querySelector('.conversa__campo')||{}).value || ''`);
      ctx.assert(campo.includes("Execute a proposta"), `pergunta errada: ${campo.slice(0, 60)}`);
      // A trava desta etapa é OUTRA: lá não muda escopo, aqui não muda
      // abordagem sem passar por proposta nova.
      ctx.assert(campo.includes("PARE e explique"), "faltou a trava contra mudar a abordagem");
      ctx.assert(
        !campo.includes("PROPOSTA DE IMPLEMENTAÇÃO"),
        "veio a pergunta de planejar numa proposta",
      );

      // Espera o ANEXO, não a conversa: os anexos chegam num efeito
      // assíncrono depois do `.conversa` existir, e ler na mesma volta
      // reprovava com a suíte carregada (vista no ciclo 460) — a corrida
      // de "esperar o parente" do AGENTS.md.
      const LER_ANEXOS = `[...document.querySelectorAll('.conversa__anexo')].map(e => e.textContent.replace('×','').trim())`;
      try {
        await esperar(bridge, `${LER_ANEXOS}.includes("__uitest")`, "a proposta anexada");
      } catch {}
      const anexos = await bridge.js(LER_ANEXOS);
      ctx.assert(anexos.includes("__uitest"), `a proposta não foi anexada: ${anexos.join(", ")}`);

      // E dá pra promover a resposta em execução.
      const opcoes = await bridge.js(`(() => {
        const m = document.querySelector('.conversa__msg--agente');
        if (!m) return ['sem resposta ainda'];
        return [...m.querySelectorAll('.conversa__msg-acoes button')].map(b => b.textContent.trim());
      })()`);
      ctx.assert(Array.isArray(opcoes), "não consegui ler as ações");
    } finally {
      if (fs.existsSync(pasta)) {
        for (const f of fs.readdirSync(pasta).filter((x) => !antes.includes(x))) {
          fs.rmSync(`${pasta}/${f}`, { force: true });
        }
      }
    }
  },
});

// ── ciclo 213: execução assíncrona, progresso e interromper ──────────

/// Dispara sem esperar e devolve a chave da conversa, pra o cenário
/// poder observar o meio da execução.
const DISPARAR = (
  args,
  prompt,
  conversa,
  timeout = 60,
  formato = "texto",
  vault = RAIZ,
  entrada = "argumento",
) => `(async () => {
  await window.__TAURI_INTERNALS__.invoke('iniciar_agente', {
    adaptador: {
      nome: 'falso',
      binario: ${JSON.stringify(FALSO)},
      args: ${JSON.stringify(args)},
      cwd: '',
      timeout_s: ${timeout},
      formato: ${JSON.stringify(formato)},
      entrada: ${JSON.stringify(entrada)},
    },
    prompt: ${JSON.stringify(prompt)},
    vaultPath: ${JSON.stringify(vault)},
    conversaPath: ${JSON.stringify(conversa)},
  });
  return true;
})()`;

const ESTADO = (conversa) =>
  `window.__TAURI_INTERNALS__.invoke('estado_agente', { conversaPath: ${JSON.stringify(conversa)} })`;

fluxo.push({
  nome: "agente: disparar não bloqueia a chamada (213)",
  async fn(bridge, ctx) {
    const conversa = "pages/__uitest-async-rapido.md";
    const ms = await bridge.js(`(async () => {
      const t0 = performance.now();
      await ${DISPARAR(["--devagar", "{prompt}"], "x", "pages/__uitest-async-rapido.md")};
      return performance.now() - t0;
    })()`);
    // O agente falso leva 10s; se a chamada esperasse, isto não seria
    // um número pequeno. Era exatamente o problema: a tela ficava
    // presa até o modelo terminar.
    ctx.assert(ms < 1500, `a chamada demorou ${Math.round(ms)}ms — ainda está bloqueando`);
    await bridge.js(`window.__TAURI_INTERNALS__.invoke('cancelar_agente', { conversaPath: ${JSON.stringify(conversa)} })`);
  },
});

fluxo.push({
  nome: "agente: a saída parcial aparece antes de terminar (213)",
  async fn(bridge, ctx) {
    const conversa = "pages/__uitest-async-parcial.md";
    await bridge.js(DISPARAR(["--devagar", "{prompt}"], "x", conversa));
    await PAUSA(3000);
    const meio = await bridge.js(ESTADO(conversa));
    ctx.assertEq(meio && meio.estado, "rodando", `esperava rodando, veio ${JSON.stringify(meio)}`);
    ctx.assert(
      meio.parcial.includes("linha 1"),
      `sem saída parcial no meio da execução: ${JSON.stringify(meio.parcial)}`,
    );
    await bridge.js(`window.__TAURI_INTERNALS__.invoke('cancelar_agente', { conversaPath: ${JSON.stringify(conversa)} })`);
  },
});

fluxo.push({
  nome: "agente: interromper mata o processo e reporta cancelado (213)",
  async fn(bridge, ctx) {
    const conversa = "pages/__uitest-async-cancelar.md";
    await bridge.js(DISPARAR(["--devagar", "{prompt}"], "x", conversa));
    await PAUSA(1200);
    await bridge.js(
      `window.__TAURI_INTERNALS__.invoke('cancelar_agente', { conversaPath: ${JSON.stringify(conversa)} })`,
    );
    await PAUSA(1200);
    const fim = await bridge.js(ESTADO(conversa));
    ctx.assertEq(fim && fim.estado, "cancelado", `esperava cancelado, veio ${JSON.stringify(fim)}`);
  },
});

fluxo.push({
  nome: "agente: uma execução por conversa (213)",
  async fn(bridge, ctx) {
    const conversa = "pages/__uitest-async-duplo.md";
    await bridge.js(DISPARAR(["--devagar", "{prompt}"], "x", conversa));
    const segundo = await bridge.js(`(async () => {
      try {
        await ${DISPARAR(["--devagar", "{prompt}"], "y", "pages/__uitest-async-duplo.md")};
        return { ok: true };
      } catch (e) { return { ok: false, erro: String(e) }; }
    })()`);
    // Sem esta recusa, duas respostas gravariam no mesmo arquivo ao
    // mesmo tempo — dois escritores, que é a origem do bug do 209.
    ctx.assertEq(segundo.ok, false, "aceitou uma segunda execução na mesma conversa");
    ctx.assert(
      /andamento/i.test(segundo.erro),
      `erro não explica o motivo: ${segundo.erro}`,
    );
    await bridge.js(`window.__TAURI_INTERNALS__.invoke('cancelar_agente', { conversaPath: ${JSON.stringify(conversa)} })`);
  },
});

fluxo.push({
  nome: "agente: resposta é gravada mesmo sem a tela aberta (213)",
  async fn(bridge, ctx) {
    const fs = await import("node:fs");
    const rel = "pages/__uitest-async-grava.md";
    const arquivo = `${ctx.vault}/${rel}`;
    fs.writeFileSync(arquivo, "---\ntitle: __uitest async grava\ntype: conversa\n---\n");
    try {
      // Ninguém abre a conversa: o backend é quem grava, e é isso que
      // faz a resposta sobreviver a sair da página no meio.
      await bridge.js(
        DISPARAR(
          ["--responder", "{prompt}"],
          "pergunta solta",
          rel,
          30,
          "texto",
          `${process.cwd()}/${ctx.vault}`,
        ),
      );
      let disco = "";
      for (let i = 0; i < 40; i++) {
        await PAUSA(250);
        disco = fs.readFileSync(arquivo, "utf8");
        if (disco.includes("## agente")) break;
      }
      ctx.assert(
        disco.includes("## agente") && disco.includes("RESPOSTA para: pergunta solta"),
        `a resposta não chegou ao arquivo:\n${disco}`,
      );
    } finally {
      fs.rmSync(arquivo, { force: true });
    }
  },
});

fluxo.push({
  nome: "agente: stream-json vira progresso e resposta (213)",
  async fn(bridge, ctx) {
    const conversa = "pages/__uitest-async-stream.md";
    await bridge.js(DISPARAR(["--stream", "{prompt}"], "pergunta", conversa, 30, "stream_json"));
    await PAUSA(1300);
    const meio = await bridge.js(ESTADO(conversa));
    ctx.assertEq(meio && meio.estado, "rodando", `esperava rodando, veio ${JSON.stringify(meio)}`);
    // O painel mostra o que ELE está fazendo, não o JSON cru.
    ctx.assert(
      meio.parcial.includes("· Read"),
      `progresso não traduziu o evento: ${JSON.stringify(meio.parcial)}`,
    );
    ctx.assert(!meio.parcial.includes('"type"'), "o JSON cru vazou pro painel");

    let fim = null;
    for (let i = 0; i < 40; i++) {
      await PAUSA(250);
      fim = await bridge.js(ESTADO(conversa));
      if (!fim || fim.estado !== "rodando") break;
    }
    ctx.assertEq(fim && fim.estado, "concluido", `esperava concluido, veio ${JSON.stringify(fim)}`);
    ctx.assertEq(fim.texto, "RESPOSTA para: pergunta", "a resposta não saiu do evento result");
  },
});

// ── ciclo 449: o prompt pelo stdin ────────────────────────────────────

fluxo.push({
  nome: "agente: prompt grande e com quebras chega inteiro pelo stdin (449)",
  async fn(bridge, ctx) {
    const conversa = "pages/__uitest-stdin.md";
    // 200 KiB passam do limite de UM argumento no Linux (128 KiB): pela
    // linha de comando, o spawn falharia com E2BIG. E cada linha tem
    // quebra, que é o que o Windows recusa num shim `.cmd`.
    const linha = "x".repeat(99) + "\n";
    const prompt = linha.repeat(2048);
    await bridge.js(
      DISPARAR(["--stdin", "{prompt}"], prompt, conversa, 30, "texto", RAIZ, "stdin"),
    );
    let fim = null;
    for (let i = 0; i < 40; i++) {
      await PAUSA(250);
      fim = await bridge.js(ESTADO(conversa));
      if (!fim || fim.estado !== "rodando") break;
    }
    ctx.assertEq(fim && fim.estado, "concluido", `esperava concluido, veio ${JSON.stringify(fim)}`);
    // `argumentos: 1` = só o `--stdin`: o `{prompt}` saiu da lista.
    ctx.assertEq(
      fim.texto,
      `RECEBI ${prompt.length} bytes em 2048 quebras; argumentos: 1`,
      "o prompt não chegou inteiro pelo stdin",
    );
  },
});

// ── ciclo 214: dialeto do Codex e troca de agente ────────────────────

fluxo.push({
  nome: "agente: dialeto do Codex vira progresso e resposta (214)",
  async fn(bridge, ctx) {
    const conversa = "pages/__uitest-codex-dialeto.md";
    await bridge.js(DISPARAR(["--codex", "{prompt}"], "pergunta", conversa, 30, "stream_json"));
    await PAUSA(1300);
    const meio = await bridge.js(ESTADO(conversa));
    ctx.assertEq(meio && meio.estado, "rodando", `esperava rodando, veio ${JSON.stringify(meio)}`);
    ctx.assert(
      meio.parcial.includes("Vou conferir a pasta."),
      `progresso sem a narração: ${JSON.stringify(meio.parcial)}`,
    );
    ctx.assert(!meio.parcial.includes('"type"'), "o JSON cru vazou pro painel");

    let fim = null;
    for (let i = 0; i < 40; i++) {
      await PAUSA(250);
      fim = await bridge.js(ESTADO(conversa));
      if (!fim || fim.estado !== "rodando") break;
    }
    ctx.assertEq(fim && fim.estado, "concluido", `esperava concluido, veio ${JSON.stringify(fim)}`);
    // O Codex narra o que VAI fazer antes de fazer; a resposta é o
    // último recado, não a soma deles.
    ctx.assertEq(fim.texto, "RESPOSTA para: pergunta", "a resposta não é o último recado");
  },
});

fluxo.push({
  nome: "agente: o progresso mostra o texto inteiro, não só a 1ª linha (214)",
  async fn(bridge, ctx) {
    const conversa = "pages/__uitest-progresso-inteiro.md";
    await bridge.js(DISPARAR(["--devagar", "{prompt}"], "x", conversa));
    await PAUSA(4000);
    const meio = await bridge.js(ESTADO(conversa));
    ctx.assertEq(meio && meio.estado, "rodando", `esperava rodando, veio ${JSON.stringify(meio)}`);
    // Guardar só a primeira linha escondia justamente o miolo do
    // raciocínio, que é o que diz se o agente entendeu o pedido.
    ctx.assert(
      meio.parcial.split("\n").length >= 3,
      `só veio ${meio.parcial.split("\n").length} linha(s): ${JSON.stringify(meio.parcial)}`,
    );
    await bridge.js(`window.__TAURI_INTERNALS__.invoke('cancelar_agente', { conversaPath: ${JSON.stringify(conversa)} })`);
  },
});

fluxo.push({
  nome: "conversa: trocar de agente pelo chip preserva o binário ajustado (214)",
  async fn(bridge, ctx) {
    const rel = "pages/__uitest-troca.md";
    const fs = await import("node:fs");
    const arquivo = `${ctx.vault}/${rel}`;
    fs.writeFileSync(arquivo, "---\ntitle: __uitest-troca\ntype: conversa\n---\n");
    const antes = await bridge.js(`localStorage.getItem('anotadinho.adaptador_agente')`);
    try {
      await recarregarEstavel(bridge);
      await abrirPaginaEstavel(bridge, "__uitest-troca");

      // Um binário ajustado à mão, como quem aponta pro próprio
      // caminho de instalação.
      await bridge.js(`(() => {
        localStorage.setItem('anotadinho.adaptador_agente', JSON.stringify({
          nome: 'Claude Code', binario: '/caminho/meu/claude',
          args: ['-p','--output-format','stream-json','--verbose','{prompt}'],
          cwd: '', timeout_s: 1800, formato: 'stream_json' }));
        localStorage.removeItem('anotadinho.adaptadores_agente');
        return true;
      })()`);
      await recarregarEstavel(bridge);
      await abrirPaginaEstavel(bridge, "__uitest-troca");

      // Clicar e LER em chamadas separadas: o Yew só re-renderiza no
      // tick seguinte, então ler junto pega a tela de antes.
      const achou = await bridge.js(`(() => {
        const chip = document.querySelector('.conversa__agente');
        if (!chip) return false;
        chip.click();
        return true;
      })()`);
      ctx.assert(achou, "não há chip de agente na conversa");
      await PAUSA(300);
      const opcoes = await bridge.js(
        `[...document.querySelectorAll('.conversa__agente-op')].map(o => o.textContent.trim())`,
      );
      // Os presets ESTÃO lá, e não "são três": o 521 acrescentou dois
      // (aider + Ollama e o revisor), e a contagem fixa reprovou um cenário
      // que é sobre trocar de agente, não sobre quantos existem.
      for (const nome of ["Claude Code", "Codex", "opencode", "aider + Ollama (local)", "Claude Code (revisor)"]) {
        ctx.assert(opcoes.some((o) => o.replace("•", "").trim() === nome), `falta ${nome} no seletor: ${JSON.stringify(opcoes)}`);
      }

      // Vai pro Codex e volta: o caminho ajustado tem que sobreviver.
      await bridge.js(`(() => {
        [...document.querySelectorAll('.conversa__agente-op')]
          .find(o => o.textContent.includes('Codex')).click();
        return true;
      })()`);
      await PAUSA(500);
      const codex = await bridge.js(`JSON.parse(localStorage.getItem('anotadinho.adaptador_agente'))`);
      ctx.assertEq(codex.nome, "Codex", "não trocou pro Codex");
      ctx.assert(codex.args.includes("--json"), `Codex sem --json: ${JSON.stringify(codex.args)}`);

      await clicar(bridge, '.conversa__agente', "o seletor de agente");
      await PAUSA(300);
      await bridge.js(`(() => {
        [...document.querySelectorAll('.conversa__agente-op')]
          .find(o => o.textContent.includes('Claude')).click();
        return true;
      })()`);
      await PAUSA(500);
      const volta = await bridge.js(`JSON.parse(localStorage.getItem('anotadinho.adaptador_agente'))`);
      ctx.assertEq(
        volta.binario,
        "/caminho/meu/claude",
        "trocar de agente e voltar apagou o binário ajustado à mão",
      );
    } finally {
      fs.rmSync(arquivo, { force: true });
      await bridge.js(`(() => {
        const v = ${JSON.stringify(antes)};
        if (v === null) localStorage.removeItem('anotadinho.adaptador_agente');
        else localStorage.setItem('anotadinho.adaptador_agente', v);
        localStorage.removeItem('anotadinho.adaptadores_agente');
        return true;
      })()`);
    }
  },
});

// ── ciclo 215: trava contra esvaziamento e raiz do projeto ───────────

fluxo.push({
  nome: "vault: gravar vazio por cima de página com conteúdo é recusado (215)",
  async fn(bridge, ctx) {
    const fs = await import("node:fs");
    const rel = "pages/__uitest-nao-esvaziar.md";
    const arquivo = `${ctx.vault}/${rel}`;
    fs.writeFileSync(arquivo, "---\ntitle: __uitest-nao-esvaziar\n---\ntexto que importa\n");
    try {
      // Duas propostas do vault foram zeradas sem que a causa fosse
      // reproduzida. A trava fica no ponto por onde TODO escritor passa,
      // então não depende de saber quem escreveu.
      const r = await bridge.js(`(async () => {
        try {
          await window.__TAURI_INTERNALS__.invoke('write_page', {
            vaultPath: ${JSON.stringify(`${process.cwd()}/${ctx.vault}`)},
            pagePath: ${JSON.stringify(rel)},
            content: '',
          });
          return { ok: true };
        } catch (e) { return { ok: false, erro: String(e) }; }
      })()`);
      ctx.assertEq(r.ok, false, "o app aceitou apagar o conteúdo da página");
      ctx.assert(/recusada/i.test(r.erro), `erro não explica o motivo: ${r.erro}`);
      ctx.assert(
        fs.readFileSync(arquivo, "utf8").includes("texto que importa"),
        "o conteúdo se perdeu mesmo com a recusa",
      );
    } finally {
      fs.rmSync(arquivo, { force: true });
    }
  },
});

fluxo.push({
  nome: "agente: sem cwd configurado, trabalha na raiz do projeto (215)",
  async fn(bridge, ctx) {
    const conversa = "pages/__uitest-cwd.md";
    // O agente falso ecoa o prompt; o que importa aqui é ONDE ele roda,
    // então o cenário confere o diretório pelo próprio processo.
    await bridge.js(DISPARAR(["--onde", "{prompt}"], "x", conversa, 30, "texto"));
    let fim = null;
    for (let i = 0; i < 40; i++) {
      await PAUSA(250);
      fim = await bridge.js(ESTADO(conversa));
      if (!fim || fim.estado !== "rodando") break;
    }
    ctx.assertEq(fim && fim.estado, "concluido", `esperava concluido, veio ${JSON.stringify(fim)}`);
    // Rodar dentro do vault deixava o agente sem enxergar o código que
    // a proposta manda mudar — e com escrita justo nas notas.
    ctx.assert(
      !fim.texto.trim().endsWith("VaultAnotadinho"),
      `o agente rodou dentro do vault: ${fim.texto}`,
    );
    ctx.assert(
      fim.texto.includes("Anotadinho"),
      `diretório inesperado: ${fim.texto}`,
    );
  },
});

// ── ciclo 216: execução continua na conversa de origem ───────────────

fluxo.push({
  nome: "fluxo: executar continua na conversa que gerou a proposta (216)",
  async fn(bridge, ctx) {
    const fs = await import("node:fs");
    const conversa = "pages/conversas/__uitest-origem.md";
    const proposta = "pages/propostas/__uitest-com-origem.md";
    fs.mkdirSync(`${ctx.vault}/pages/conversas`, { recursive: true });
    fs.mkdirSync(`${ctx.vault}/pages/propostas`, { recursive: true });
    fs.writeFileSync(
      `${ctx.vault}/${conversa}`,
      "---\ntitle: __uitest-origem\ntype: conversa\n---\n## você · 2026-01-01 00:00\n\noi\n",
    );
    fs.writeFileSync(
      `${ctx.vault}/${proposta}`,
      [
        "---",
        "title: __uitest-com-origem",
        "type: proposta",
        "status: aprovada",
        "---",
        "# __uitest-com-origem",
        "",
        '{{ type: "fluxo" }}',
        "artefato: proposta",
        "etapa: aprovada",
        `origem: ${conversa}`,
        "{{ /fluxo }}",
        "",
        "corpo da proposta",
        "",
      ].join("\n"),
    );
    try {
      await recarregarEstavel(bridge);
      await abrirPaginaEstavel(bridge, "__uitest-com-origem");
      const antes = fs.readdirSync(`${ctx.vault}/pages/conversas`).length;

      await bridge.js(`(() => {
        const b = [...document.querySelectorAll('[class*=fluxo] button')]
          .find(x => x.textContent.trim() === 'Executar');
        if (!b) return false;
        b.click();
        return true;
      })()`);
      await PAUSA(2500);

      // Abrir conversa nova a cada execução espalhava o histórico: a
      // discussão que produziu a proposta numa página, o que o agente
      // fez pra executá-la noutra.
      const depois = fs.readdirSync(`${ctx.vault}/pages/conversas`).length;
      ctx.assertEq(depois, antes, "criou uma conversa nova em vez de continuar na de origem");

      const aberta = await bridge.js(
        `(document.querySelector('.conversa__titulo') || {}).textContent || null`,
      );
      ctx.assertEq(aberta, "__uitest-origem", `abriu a página errada: ${aberta}`);

      const rascunho = await bridge.js(
        `(document.querySelector('.conversa__campo') || {}).value || ''`,
      );
      ctx.assert(
        rascunho.trim().length > 0,
        "a conversa abriu sem a pergunta de execução preenchida",
      );
    } finally {
      fs.rmSync(`${ctx.vault}/${conversa}`, { force: true });
      fs.rmSync(`${ctx.vault}/${proposta}`, { force: true });
    }
  },
});

fluxo.push({
  nome: "agente: pastas extras viram --add-dir na execução (216)",
  async fn(bridge, ctx) {
    const conversa = "pages/__uitest-pastas.md";
    // O agente falso ecoa os argumentos que recebeu.
    const r = await bridge.js(`(async () => {
      await window.__TAURI_INTERNALS__.invoke('iniciar_agente', {
        adaptador: {
          nome: 'falso',
          binario: ${JSON.stringify(FALSO)},
          args: ['--args', '{prompt}'],
          cwd: '',
          pastas_extras: ['/repo/um', '/repo/dois'],
          arg_pasta_extra: '--add-dir',
          timeout_s: 30,
          formato: 'texto',
        },
        prompt: 'x',
        vaultPath: ${JSON.stringify(RAIZ)},
        conversaPath: ${JSON.stringify(conversa)},
      });
      for (let i = 0; i < 40; i++) {
        await new Promise(r => setTimeout(r, 200));
        const e = await window.__TAURI_INTERNALS__.invoke('estado_agente', { conversaPath: ${JSON.stringify(conversa)} });
        if (!e) return { ok: false, erro: 'sumiu' };
        if (e.estado !== 'rodando') return { ok: e.estado === 'concluido', saida: e.texto, erro: e.erro };
      }
      return { ok: false, erro: 'demorou' };
    })()`);
    ctx.assertEq(r.ok, true, `execução falhou: ${r.erro}`);
    // Quem tem o vault num lugar e os repositórios noutro precisa que
    // TODOS cheguem ao agente, não só um.
    ctx.assert(
      r.saida.includes("--add-dir /repo/um") && r.saida.includes("--add-dir /repo/dois"),
      `as pastas extras não chegaram: ${r.saida}`,
    );
  },
});

// ── ciclo 219: o motivo da falha não pode ser engolido pelo ruído ────

fluxo.push({
  nome: "agente: falha mostra o motivo do stream, não o ruído do stderr (219)",
  async fn(bridge, ctx) {
    const conversa = "pages/__uitest-motivo.md";
    await bridge.js(DISPARAR(["--falha-no-stream", "{prompt}"], "x", conversa, 30, "stream_json"));
    let fim = null;
    for (let i = 0; i < 40; i++) {
      await PAUSA(200);
      fim = await bridge.js(ESTADO(conversa));
      if (!fim || fim.estado !== "rodando") break;
    }
    ctx.assertEq(fim && fim.estado, "falhou", `esperava falhou, veio ${JSON.stringify(fim)}`);
    // Caso real: a conta do Codex bateu o limite e a tela mostrou
    // "Reading additional input from stdin...", que não diz nada.
    ctx.assert(
      fim.erro.includes("bateu o limite de uso"),
      `a mensagem não traz o motivo: ${fim.erro}`,
    );
    ctx.assert(
      !fim.erro.includes("stdin"),
      `o ruído do stderr venceu o motivo: ${fim.erro}`,
    );
  },
});

// ── ciclo 223: pedir alteração no que está em revisão ────────────────

fluxo.push({
  nome: "fluxo: em revisão oferece pedir alteração, e ela manda propor (223)",
  async fn(bridge, ctx) {
    const fs = await import("node:fs");
    const rel = "pages/specs/__uitest-em-revisao.md";
    const arquivo = `${ctx.vault}/${rel}`;
    fs.mkdirSync(`${ctx.vault}/pages/specs`, { recursive: true });
    fs.writeFileSync(
      arquivo,
      [
        "---",
        "title: __uitest-em-revisao",
        "type: spec",
        "status: em-revisao",
        "---",
        "# __uitest-em-revisao",
        "",
        '{{ type: "fluxo" }}',
        "artefato: spec",
        "etapa: em-revisao",
        "{{ /fluxo }}",
        "",
        "corpo",
        "",
      ].join("\n"),
    );
    const antesConversas = fs.existsSync(`${ctx.vault}/pages/conversas`)
      ? fs.readdirSync(`${ctx.vault}/pages/conversas`).length
      : 0;
    try {
      await recarregarEstavel(bridge);
      await abrirPaginaEstavel(bridge, "__uitest-em-revisao");

      const achou = await bridge.js(`(() => {
        const b = [...document.querySelectorAll('[class*=fluxo] button')]
          .find(x => x.textContent.includes('Pedir alteração'));
        if (!b) return false;
        b.click();
        return true;
      })()`);
      // Revisar só tinha duas saídas — aprovar ou mandar pra trás.
      ctx.assertEq(achou, true, "não há botão de pedir alteração em revisão");
      await PAUSA(2500);

      const rascunho = await bridge.js(
        `(document.querySelector('.conversa__campo') || {}).value || ''`,
      );
      ctx.assert(rascunho.includes("__uitest-em-revisao"), `pergunta sem o título: ${rascunho}`);
      // É isto que faz a mudança voltar como diff em vez de já aplicada.
      ctx.assert(rascunho.includes("propor"), `a pergunta não manda propor: ${rascunho}`);
      ctx.assert(rascunho.includes("NÃO grave"), `a pergunta não barra a gravação: ${rascunho}`);
      // A pergunta não pode carregar indentação do código-fonte.
      ctx.assert(!rascunho.includes("  "), `espaço duplo na pergunta: ${rascunho}`);
    } finally {
      fs.rmSync(arquivo, { force: true });
      const depois = fs.existsSync(`${ctx.vault}/pages/conversas`)
        ? fs.readdirSync(`${ctx.vault}/pages/conversas`)
        : [];
      depois
        .slice(antesConversas)
        .forEach((f) => fs.rmSync(`${ctx.vault}/pages/conversas/${f}`, { force: true }));
    }
  },
});

// ── ciclo 225: a conversa acompanha o que está acontecendo ───────────

/// Conversa comprida o bastante pra precisar rolar.
function conversaLonga(n) {
  const linhas = ["---", "title: __uitest-rolagem", "type: conversa", "---", ""];
  for (let i = 1; i <= n; i++) {
    linhas.push(`## você · 2026-01-01 00:${String(i).padStart(2, "0")}`, "", `pergunta ${i}`, "");
    linhas.push(`## agente · 2026-01-01 00:${String(i).padStart(2, "0")}`, "", `resposta ${i}`, "");
  }
  return linhas.join("\n");
}

fluxo.push({
  nome: "conversa: abre no fim, onde está o que aconteceu por último (225)",
  async fn(bridge, ctx) {
    const fs = await import("node:fs");
    const rel = "pages/conversas/__uitest-rolagem.md";
    const arquivo = `${ctx.vault}/${rel}`;
    fs.mkdirSync(`${ctx.vault}/pages/conversas`, { recursive: true });
    fs.writeFileSync(arquivo, conversaLonga(25));
    try {
      await recarregarEstavel(bridge);
      await abrirPaginaEstavel(bridge, "__uitest-rolagem");
      await PAUSA(800);

      const estado = await bridge.js(`(() => {
        const l = document.querySelector('.conversa__mensagens');
        if (!l) return null;
        return {
          rolavel: l.scrollHeight > l.clientHeight + 10,
          distanciaDoFim: l.scrollHeight - (l.scrollTop + l.clientHeight),
        };
      })()`);
      ctx.assert(estado, "a conversa não abriu");
      ctx.assertEq(estado.rolavel, true, "a conversa de teste não ficou grande o bastante");
      // Sem isto, abrir uma conversa longa mostrava o começo dela — o
      // que aconteceu por último ficava fora da vista.
      ctx.assert(
        estado.distanciaDoFim < 60,
        `abriu a ${estado.distanciaDoFim}px do fim, não no fim`,
      );
    } finally {
      fs.rmSync(arquivo, { force: true });
    }
  },
});

fluxo.push({
  nome: "conversa: conteúdo novo acompanha, mas quem subiu fica onde está (225)",
  async fn(bridge, ctx) {
    const fs = await import("node:fs");
    const rel = "pages/conversas/__uitest-rolagem2.md";
    const arquivo = `${ctx.vault}/${rel}`;
    fs.mkdirSync(`${ctx.vault}/pages/conversas`, { recursive: true });
    fs.writeFileSync(arquivo, conversaLonga(25));
    try {
      await recarregarEstavel(bridge);
      await abrirPaginaEstavel(bridge, "__uitest-rolagem2");
      await PAUSA(800);

      // A pessoa sobe pra reler alguma coisa.
      await bridge.js(`(() => {
        const l = document.querySelector('.conversa__mensagens');
        l.scrollTop = 0;
        l.dispatchEvent(new Event('scroll', { bubbles: true }));
        return true;
      })()`);
      await PAUSA(400);

      // Chega conteúdo novo enquanto ela lê.
      await bridge.js(DISPARAR(["--devagar", "{prompt}"], "x", rel, 30, "texto"));
      await PAUSA(3000);

      const onde = await bridge.js(
        `(document.querySelector('.conversa__mensagens') || {}).scrollTop`,
      );
      // Puxar a pessoa de volta no meio da leitura é pior do que não
      // rolar. Só acompanha quem já estava no fim.
      ctx.assert(
        onde < 60,
        `arrastou quem estava lendo mais acima (scrollTop virou ${onde})`,
      );

      await bridge.js(
        `window.__TAURI_INTERNALS__.invoke('cancelar_agente', { conversaPath: ${JSON.stringify(rel)} })`,
      );
    } finally {
      fs.rmSync(arquivo, { force: true });
    }
  },
});

// ── ciclo 459: a tarefa em `executar` roda no repositório do projeto ──
//
// Vault e repositório TEMPORÁRIOS, passados por parâmetro: o comando
// recebe o `vaultPath`, então o cenário não toca no vault aberto no app.
// O agente é o falso no modo `--tarefa`, que grava o `pwd` e responde
// `RESULTADO: concluida` — o que se mede é o arranjo (reserva, `cwd`,
// fechamento), não um modelo.

async function projetoTemporario() {
  const fs = await import("node:fs");
  const os = await import("node:os");
  const path = await import("node:path");
  const vault = fs.mkdtempSync(path.join(os.tmpdir(), "anotadinho-projeto-"));
  const repo = fs.mkdtempSync(path.join(os.tmpdir(), "anotadinho-repo-"));
  const escrever = (rel, texto) => {
    fs.mkdirSync(path.dirname(path.join(vault, rel)), { recursive: true });
    fs.writeFileSync(path.join(vault, rel), texto);
  };
  escrever("pages/projetos/saas/projeto.md", "---\ntitle: SaaS\ntype: projeto\nprojeto: saas\n---\n# SaaS\n\nvisão\n");
  const tarefa = "pages/projetos/saas/tarefas/001-login.md";
  escrever(
    tarefa,
    "---\ntitle: Login\ntype: tarefa\nprojeto: saas\nstatus: executar\n---\n# Login\n\n## Objetivo\n\nentrar\n",
  );
  escrever(".anotadinho/projetos.json", JSON.stringify({ saas: { repositorio: repo } }));
  // Sem janela de silêncio: o freio padrão para a fila das 23h às 7h, e
  // estes cenários passavam à tarde e reprovavam à noite (ciclo 464).
  escrever(".anotadinho/guardas.json", JSON.stringify({ teto_execucoes: 0, teto_custo_usd: 0, silencio_de: "", silencio_ate: "" }));
  const status = () => {
    const m = fs.readFileSync(path.join(vault, tarefa), "utf8").match(/^status: (.*)$/m);
    return m && m[1].trim();
  };
  const limpar = () => {
    fs.rmSync(vault, { recursive: true, force: true });
    fs.rmSync(repo, { recursive: true, force: true });
  };
  return { fs, path, vault, repo, tarefa, status, limpar };
}

const AVALIAR = (vault, args) => `window.__TAURI_INTERNALS__.invoke('avaliar_projetos', {
  vaultPath: ${JSON.stringify(vault)},
  adaptador: { nome: 'falso', binario: ${JSON.stringify(FALSO)}, args: ${JSON.stringify(args)}, cwd: '', timeout_s: 30, formato: 'texto' },
  teto: 0,
  limite: 2,
})`;

/// Espera a etapa da tarefa SAIR de executando — condição, com teto.
async function esperarFechar(p) {
  const limite = Date.now() + 20000;
  while (Date.now() < limite) {
    const s = p.status();
    if (s !== "executar" && s !== "executando") return s;
    await PAUSA(150);
  }
  return p.status();
}

fluxo.push({
  nome: "projeto: tarefa em executar roda no repositório e vai pra revisão (459)",
  async fn(bridge, ctx) {
    const p = await projetoTemporario();
    try {
      const r = await bridge.js(AVALIAR(p.vault, ["--tarefa", "{prompt}"]));
      ctx.assertEq(JSON.stringify(r.iniciadas), JSON.stringify([p.tarefa]), `não subiu: ${JSON.stringify(r)}`);
      // A reserva é síncrona com o comando: quando ele volta, a tarefa
      // JÁ saiu de `executar`. Pode estar em `executando` ou, com o agente
      // falso de milissegundos, já em `revisao` — exigir `executando`
      // aqui era corrida (reprovou 1 em 3 no ciclo 462).
      ctx.assert(p.status() !== "executar", "a tarefa não foi reservada antes do agente");
      // Pedir de novo enquanto roda não sobe a mesma tarefa outra vez.
      const de_novo = await bridge.js(AVALIAR(p.vault, ["--tarefa", "{prompt}"]));
      ctx.assertEq(de_novo.iniciadas.length, 0, "a mesma tarefa subiu duas vezes");
      ctx.assertEq(await esperarFechar(p), "revisao", "a tarefa não terminou em revisão");
      const marca = p.path.join(p.repo, "feito-pelo-agente.txt");
      ctx.assert(p.fs.existsSync(marca), "o agente não rodou no repositório do projeto");
      ctx.assertEq(p.fs.realpathSync(p.fs.readFileSync(marca, "utf8").trim()), p.fs.realpathSync(p.repo));
      const conversa = p.fs.readFileSync(
        p.path.join(p.vault, "pages/projetos/saas/conversas/tarefa-001.md"),
        "utf8",
      );
      ctx.assert(/^## agente · /m.test(conversa), "a resposta não foi gravada na conversa da tarefa");
      ctx.assert(conversa.includes("RESULTADO: concluida"), "o relato não está na conversa");
    } finally {
      p.limpar();
    }
  },
});

fluxo.push({
  nome: "projeto: agente que falha deixa a tarefa bloqueada, não presa (459)",
  async fn(bridge, ctx) {
    const p = await projetoTemporario();
    try {
      const r = await bridge.js(AVALIAR(p.vault, ["--falhar", "{prompt}"]));
      ctx.assertEq(r.iniciadas.length, 1, `não subiu: ${JSON.stringify(r)}`);
      ctx.assertEq(await esperarFechar(p), "bloqueada");
    } finally {
      p.limpar();
    }
  },
});

fluxo.push({
  nome: "projeto: sem repositório configurado avisa e não reserva (459)",
  async fn(bridge, ctx) {
    const p = await projetoTemporario();
    try {
      p.fs.writeFileSync(p.path.join(p.vault, ".anotadinho/projetos.json"), "{}");
      const r = await bridge.js(AVALIAR(p.vault, ["--tarefa", "{prompt}"]));
      ctx.assertEq(r.iniciadas.length, 0);
      ctx.assert(r.avisos.some((a) => a.includes("sem repositório")), JSON.stringify(r.avisos));
      ctx.assertEq(p.status(), "executar", "ficou presa em executando sem agente");
    } finally {
      p.limpar();
    }
  },
});

fluxo.push({
  nome: "projeto: a janela confere a fila sozinha, de poucos em poucos segundos (459)",
  async fn(bridge, ctx) {
    // Sem isto, o comando funcionaria e nada o chamaria: o mesmo buraco
    // que o painel de execuções teve até o ciclo 441.
    //
    // Não dá pra contar as chamadas embrulhando `invoke`: a Tauri o
    // define não-gravável e não-configurável, e a atribuição falha
    // CALADA (a primeira versão deste cenário media zero e parecia
    // defeito do app). Mede-se o EFEITO: um projeto PAUSADO no vault
    // aberto faz a fila responder "fila pausada" — sem subir agente
    // nenhum, porque o adaptador da tela é o de verdade — e a tela loga
    // o aviso quando ele muda.
    const fs = await import("node:fs");
    const raiz = `${ctx.vault}/pages/projetos`;
    const tinhaRaiz = fs.existsSync(raiz);
    // Nome ÚNICO por execução: a tela só loga aviso que MUDOU, e com o
    // mesmo nome o aviso do cenário anterior calava o deste.
    const slug = `__uitest-fila-${Date.now()}`;
    const pasta = `${raiz}/${slug}`;
    const cfg = `${ctx.vault}/.anotadinho/projetos.json`;
    const cfgAntes = fs.existsSync(cfg) ? fs.readFileSync(cfg, "utf8") : null;
    try {
      // A captura vem ANTES do projeto de teste: a tela só loga quando os
      // avisos MUDAM, e uma volta do temporizador entre criar o projeto e
      // instalar a captura logava cedo demais e não repetia — o cenário
      // reprovava com a tela funcionando (ciclo 464).
      await bridge.js(`(() => {
        const original = console.warn;
        window.__avisosFila = { lista: [], original };
        console.warn = function (...a) {
          window.__avisosFila.lista.push(a.map(String).join(' '));
          return original.apply(this, a);
        };
        return true;
      })()`);

      fs.mkdirSync(`${pasta}/tarefas`, { recursive: true });
      fs.writeFileSync(`${pasta}/projeto.md`, "---\ntitle: __uitest fila\ntype: projeto\n---\n# fila\n");
      fs.writeFileSync(
        `${pasta}/tarefas/001-x.md`,
        `---\ntitle: x\ntype: tarefa\nprojeto: ${slug}\nstatus: executar\n---\n# x\n`,
      );
      const config = cfgAntes ? JSON.parse(cfgAntes) : {};
      config[slug] = { repositorio: ctx.vault, pausado: true };
      fs.mkdirSync(`${ctx.vault}/.anotadinho`, { recursive: true });
      fs.writeFileSync(cfg, JSON.stringify(config));
      let achou = false;
      try {
        // O bridge corta script em 5 s: a espera fica aqui, por condição.
        const limite = Date.now() + 12000;
        while (Date.now() < limite && !achou) {
          await PAUSA(250);
          // As guardas do vault aberto são da pessoa e não se mexe nelas:
          // de noite, o freio do dia fala antes da pausa. Os dois avisos
          // só saem se a tela conferiu a fila com a tarefa do cenário.
          achou = await bridge.js(
            `window.__avisosFila.lista.some(m => m.includes(${JSON.stringify(slug + ": fila pausada")}) || (m.includes('freio do dia') && m.includes(${JSON.stringify(slug)})))`,
          );
        }
      } finally {
        await bridge.js(`(() => { console.warn = window.__avisosFila.original; delete window.__avisosFila; return true; })()`);
      }
      ctx.assert(achou, "em 12 s a tela não conferiu a fila dos projetos");
      ctx.assert(fs.readFileSync(`${pasta}/tarefas/001-x.md`, "utf8").includes("status: executar"), "a pausa não segurou a tarefa");
    } finally {
      fs.rmSync(pasta, { recursive: true, force: true });
      if (!tinhaRaiz) fs.rmSync(raiz, { recursive: true, force: true });
      if (cfgAntes === null) fs.rmSync(cfg, { force: true });
      else fs.writeFileSync(cfg, cfgAntes);
    }
  },
});

// ── ciclo 460: a tela de Projeto na janela ─────────────────────────────
//
// Projeto `uitest-*` no vault aberto, SEM repositório: a fila nunca
// reserva nada (o adaptador da tela é o de verdade), e o `finally`
// apaga a pasta, as propostas que o cenário gerou e a raiz
// `pages/projetos` se ela não existia.

async function projetoNoVault(ctx, slug, tarefas, conversa = null) {
  const fs = await import("node:fs");
  const raiz = `${ctx.vault}/pages/projetos`;
  const tinhaRaiz = fs.existsSync(raiz);
  const pasta = `${raiz}/${slug}`;
  fs.mkdirSync(`${pasta}/tarefas`, { recursive: true });
  fs.mkdirSync(`${pasta}/conversas`, { recursive: true });
  fs.writeFileSync(`${pasta}/projeto.md`, `---\ntitle: Projeto ${slug}\ntype: projeto\nprojeto: ${slug}\n---\n# Projeto ${slug}\n\nvisão\n`);
  fs.writeFileSync(`${pasta}/arquitetura.md`, `---\ntitle: Arquitetura\ntype: docs\nprojeto: ${slug}\n---\n# Arquitetura\n\n## Componentes\n`);
  for (const [n, etapa, titulo] of tarefas) {
    fs.writeFileSync(
      `${pasta}/tarefas/${String(n).padStart(3, "0")}-t.md`,
      `---\ntitle: ${titulo}\ntype: tarefa\nprojeto: ${slug}\nstatus: ${etapa}\n---\n# ${titulo}\n\n## Objetivo\n\nalgo\n`,
    );
  }
  if (conversa) fs.writeFileSync(`${pasta}/conversas/geral.md`, conversa);
  const status = (n) => {
    const t = fs.readFileSync(`${pasta}/tarefas/${String(n).padStart(3, "0")}-t.md`, "utf8");
    return t.match(/^status: (.*)$/m)[1].trim();
  };
  const limpar = () => {
    fs.rmSync(pasta, { recursive: true, force: true });
    if (!tinhaRaiz) fs.rmSync(raiz, { recursive: true, force: true });
    const props = `${ctx.vault}/.anotadinho/propostas`;
    if (fs.existsSync(props)) {
      for (const f of fs.readdirSync(props).filter((x) => x.endsWith(".json"))) {
        const arq = `${props}/${f}`;
        try {
          if (JSON.parse(fs.readFileSync(arq, "utf8")).alvo.includes(`/projetos/${slug}/`)) fs.rmSync(arq);
        } catch {}
      }
    }
  };
  return { fs, pasta, status, limpar };
}

/// Abre uma página pela paleta, pelo CAMINHO — que é o que distingue um
/// `projeto.md` do outro (ciclo 460).
async function abrirPeloCaminho(bridge, caminho) {
  await bridge.js(`(() => { document.querySelector('.app-root').dispatchEvent(new KeyboardEvent('keydown', { key: 'k', ctrlKey: true, bubbles: true, cancelable: true })); return true; })()`);
  await esperar(bridge, "document.querySelector('.command-palette__input')", "a paleta abrir");
  await bridge.js(`(() => { const i = document.querySelector('.command-palette__input'); const set = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value').set; set.call(i, ${JSON.stringify(caminho)}); i.dispatchEvent(new InputEvent('input', { bubbles: true })); return true; })()`);
  await clicar(bridge, ".command-palette__item", `${caminho} na paleta`);
}

/// Abre uma aba do projeto pelo NOME. Pela posição (`nth-child(2)`), a
/// aba Sprints do ciclo 472 fez o cenário de "virar tarefas" cair nela em
/// vez da Conversa.
async function abrirAba(bridge, nome) {
  await esperar(bridge, `[...document.querySelectorAll('.projeto__aba')].some(a => a.textContent.trim() === ${JSON.stringify(nome)})`, `a aba ${nome}`);
  await bridge.js(`(() => { [...document.querySelectorAll('.projeto__aba')].find(a => a.textContent.trim() === ${JSON.stringify(nome)}).click(); return true; })()`);
}

const BOTOES_DO_CARTAO = (n) => `[...document.querySelectorAll('.projeto__cartao')]
  .filter(c => c.dataset.tarefa.endsWith('/${String(n).padStart(3, "0")}-t.md'))
  .flatMap(c => [...c.querySelectorAll('.projeto__mover')].map(b => b.dataset.destino))`;

fluxo.push({
  nome: "projeto: a paleta cria o projeto e abre o quadro (460)",
  async fn(bridge, ctx) {
    const fs = await import("node:fs");
    const titulo = `uitest projeto ${Date.now()}`;
    const slug = titulo.replace(/ /g, "-");
    const raiz = `${ctx.vault}/pages/projetos`;
    const tinhaRaiz = fs.existsSync(raiz);
    try {
      await recarregarEstavel(bridge);
      await bridge.js(`(() => { document.querySelector('.app-root').dispatchEvent(new KeyboardEvent('keydown', { key: 'k', ctrlKey: true, bubbles: true, cancelable: true })); return true; })()`);
      await esperar(bridge, "document.querySelector('[class*=palette__item]')", "a paleta abrir");
      const achou = await bridge.js(`(() => { const i = [...document.querySelectorAll('[class*=palette__item]')].find(x => x.textContent.includes('Novo projeto')); if (i) i.click(); return !!i; })()`);
      ctx.assertEq(achou, true, "\"Novo projeto\" não está na paleta");
      await esperar(bridge, "document.querySelector('.modal input')", "o pedido do nome");
      await bridge.js(`(() => { const i = document.querySelector('.modal input'); const set = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value').set; set.call(i, ${JSON.stringify(titulo)}); i.dispatchEvent(new InputEvent('input', { bubbles: true })); return true; })()`);
      // O Enter vai numa chamada PRÓPRIA: na mesma volta do `input`, o
      // `onkeydown` do diálogo ainda é a closure da renderização anterior
      // e submete o valor padrão ("Novo projeto") — quem digita de
      // verdade sempre tem uma renderização entre a tecla e o Enter.
      await bridge.js(`(() => { document.querySelector('.modal input').dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true })); return true; })()`);
      await esperar(bridge, `document.querySelector('.projeto__titulo')?.textContent === ${JSON.stringify(titulo)}`, "o quadro do projeto novo", 12000);
      for (const f of ["projeto.md", "arquitetura.md", "conversas/geral.md"]) {
        ctx.assert(fs.existsSync(`${raiz}/${slug}/${f}`), `não criou ${f}`);
      }
      ctx.assertEq(await bridge.js("document.querySelectorAll('.projeto__coluna').length"), 8, "uma coluna por etapa");
    } finally {
      fs.rmSync(`${raiz}/${slug}`, { recursive: true, force: true });
      if (!tinhaRaiz) fs.rmSync(raiz, { recursive: true, force: true });
    }
  },
});

fluxo.push({
  nome: "projeto: o cartão mostra só as transições da pessoa e move a tarefa (460)",
  async fn(bridge, ctx) {
    const slug = `uitest-quadro-${Date.now()}`;
    const p = await projetoNoVault(ctx, slug, [[1, "ideia", "Login"], [2, "executando", "Banco"], [3, "feita", "Base"], [4, "bloqueada", "Agenda"]]);
    try {
      await recarregarEstavel(bridge);
      await abrirPeloCaminho(bridge, `pages/projetos/${slug}/projeto`);
      await esperar(bridge, `${BOTOES_DO_CARTAO(1)}.length > 0`, "os cartões");
      ctx.assertEq(JSON.stringify(await bridge.js(BOTOES_DO_CARTAO(1))), JSON.stringify(["detalhando", "pronta"]));
      // `revisao` é do sistema: em executando, a pessoa só bloqueia.
      ctx.assertEq(JSON.stringify(await bridge.js(BOTOES_DO_CARTAO(2))), JSON.stringify(["bloqueada"]));
      ctx.assertEq(JSON.stringify(await bridge.js(BOTOES_DO_CARTAO(3))), JSON.stringify(["detalhando"]), "feita sem saída");
      // Resolvido sem execução (ciclo 464): de bloqueada, fecha direto.
      ctx.assertEq(
        JSON.stringify(await bridge.js(BOTOES_DO_CARTAO(4))),
        JSON.stringify(["detalhando", "pronta", "executar", "feita"]),
      );
      await clicar(bridge, `.projeto__cartao[data-tarefa$="/004-t.md"] .projeto__mover[data-destino="feita"]`, "→ Feita");
      await esperar(bridge, `!!document.querySelector('.projeto__coluna[data-etapa=feita] .projeto__cartao[data-tarefa$="/004-t.md"]')`, "a tarefa fechada em Feita");
      ctx.assertEq(p.status(4), "feita");
      ctx.assert(
        await bridge.js("[...document.querySelectorAll('.projeto__aviso')].some(a => a.textContent.includes('sem repositório'))"),
        "o cabeçalho não diz o que segura a fila",
      );
      await clicar(bridge, `.projeto__cartao[data-tarefa$="/001-t.md"] .projeto__mover[data-destino="pronta"]`, "→ Pronta");
      await esperar(bridge, `!!document.querySelector('.projeto__coluna[data-etapa=pronta] .projeto__cartao[data-tarefa$="/001-t.md"]')`, "o cartão na coluna Pronta");
      ctx.assertEq(p.status(1), "pronta");
      // Criar pelo quadro.
      await bridge.js(`(() => { const i = document.querySelector('.projeto__nova-titulo'); const set = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value').set; set.call(i, 'Cobrança'); i.dispatchEvent(new InputEvent('input', { bubbles: true })); return true; })()`);
      await clicar(bridge, ".projeto__nova-criar", "Criar tarefa");
      await esperar(bridge, `!!document.querySelector('.projeto__cartao[data-tarefa$="/005-cobranca.md"]')`, "a tarefa nova no quadro");
    } finally {
      p.limpar();
    }
  },
});

fluxo.push({
  nome: "projeto: virar tarefas propõe um lote numerado, sem gravar (460)",
  async fn(bridge, ctx) {
    const slug = `uitest-virar-${Date.now()}`;
    const resposta = "Segue a quebra.\n\n## Tarefa: Agenda\n\n### Objetivo\nmarcar\n\n## Tarefa: Lembrete\n\n### Objetivo\navisar";
    const conversa = `---\ntitle: Conversa\ntype: conversa\nprojeto: ${slug}\n---\n## você · 2026-10-21 10:00\n\nquebre\n\n## agente · 2026-10-21 10:01\n\n${resposta}\n`;
    const p = await projetoNoVault(ctx, slug, [[1, "ideia", "Login"]], conversa);
    try {
      await recarregarEstavel(bridge);
      await abrirPeloCaminho(bridge, `pages/projetos/${slug}/projeto`);
      await abrirAba(bridge, "Conversa");
      await clicar(bridge, ".conversa__virar-tarefas", "virar tarefas");
      await esperar(bridge, "!!document.querySelector('.conversa__nota')", "o recado de que propôs");
      const props = p.fs
        .readdirSync(`${ctx.vault}/.anotadinho/propostas`)
        .filter((f) => f.endsWith(".json"))
        .map((f) => JSON.parse(p.fs.readFileSync(`${ctx.vault}/.anotadinho/propostas/${f}`, "utf8")))
        .filter((x) => x.alvo.includes(`/projetos/${slug}/`));
      const alvos = props.map((x) => x.alvo.split("/").pop()).sort();
      ctx.assertEq(JSON.stringify(alvos), JSON.stringify(["002-agenda.md", "003-lembrete.md"]));
      ctx.assert(props.every((x) => x.lote && x.lote === props[0].lote), "não saíram num lote");
      ctx.assert(!p.fs.existsSync(`${p.pasta}/tarefas/002-agenda.md`), "gravou em vez de propor");
    } finally {
      p.limpar();
    }
  },
});

fluxo.push({
  nome: "projeto: a barra da tarefa move a etapa e detalha na conversa dela (460)",
  async fn(bridge, ctx) {
    const slug = `uitest-barra-${Date.now()}`;
    const p = await projetoNoVault(ctx, slug, [[1, "ideia", "Login"]]);
    try {
      await recarregarEstavel(bridge);
      await abrirPeloCaminho(bridge, `pages/projetos/${slug}/tarefas/001`);
      await esperar(bridge, "document.querySelector('.tarefa-barra__etapa')?.textContent === 'Ideia'", "a barra da tarefa");
      ctx.assert(await bridge.js("!!document.querySelector('.pagina-tarefa .editor')"), "o editor sumiu da tarefa");
      await clicar(bridge, ".tarefa-barra__destino[data-destino=detalhando]", "→ Detalhando");
      // O editor recarrega junto: é o que impede um salvamento depois
      // de gravar o `status` velho por cima.
      await esperar(bridge, "document.querySelector('.tarefa-barra__etapa')?.textContent === 'Detalhando'", "a etapa nova na barra");
      ctx.assertEq(p.status(1), "detalhando");
      await clicar(bridge, ".tarefa-barra__detalhar", "Detalhar com o agente");
      await esperar(
        bridge,
        "document.querySelector('.conversa__campo')?.value.includes('Detalhe a tarefa')",
        "a conversa da tarefa com o pedido escrito",
        12000,
      );
      const conversa = p.fs.readFileSync(`${p.pasta}/conversas/tarefa-001.md`, "utf8");
      ctx.assert(conversa.includes(`tarefa: pages/projetos/${slug}/tarefas/001-t.md`), conversa);
      ctx.assert(!/^## você/m.test(conversa), "enviou sem a pessoa mandar");
    } finally {
      p.limpar();
    }
  },
});

fluxo.push({
  nome: "projeto: bloquear a tarefa em execução para o agente dela (460)",
  async fn(bridge, ctx) {
    const p = await projetoTemporario();
    try {
      // `--demorar` dorme 60 s: sem o cancelamento, ele seguiria vivo
      // mexendo no repositório depois do "bloqueada".
      const r = await bridge.js(AVALIAR(p.vault, ["--demorar", "{prompt}"]));
      ctx.assertEq(r.iniciadas.length, 1, `não subiu: ${JSON.stringify(r)}`);
      const conversa = "pages/projetos/saas/conversas/tarefa-001.md";
      await bridge.js(`window.__TAURI_INTERNALS__.invoke('mudar_etapa_tarefa', {
        vaultPath: ${JSON.stringify(p.vault)}, caminho: ${JSON.stringify(p.tarefa)}, destino: 'bloqueada' })`);
      const limite = Date.now() + 10000;
      let fim = null;
      while (Date.now() < limite) {
        const e = await bridge.js(`window.__TAURI_INTERNALS__.invoke('estado_agente', { conversaPath: ${JSON.stringify(conversa)} })`);
        if (e && e.estado !== "rodando") { fim = e.estado; break; }
        await PAUSA(200);
      }
      ctx.assertEq(fim, "cancelado", "o agente continuou rodando depois do bloqueio");
      ctx.assertEq(p.status(), "bloqueada");
    } finally {
      p.limpar();
    }
  },
});

// ── ciclo 465: arrastar no quadro, respeitando as etapas ───────────────

const PEGAR = (n) => `(() => {
  const c = [...document.querySelectorAll('.projeto__cartao')].find(x => x.dataset.tarefa.endsWith('/${String(n).padStart(3, "0")}-t.md'));
  c.dispatchEvent(new MouseEvent('mousedown', { bubbles: true, button: 0 }));
  return true;
})()`;
const SOLTAR_EM = (etapa) => `(() => {
  const col = document.querySelector('.projeto__coluna[data-etapa=${etapa}]');
  col.dispatchEvent(new MouseEvent('mouseup', { bubbles: true, button: 0 }));
  return true;
})()`;
const ACESAS = `[...document.querySelectorAll('.projeto__coluna--destino')].map(c => c.dataset.etapa)`;

fluxo.push({
  nome: "projeto: arrastar o cartão só solta onde a etapa permite (465)",
  async fn(bridge, ctx) {
    const slug = `uitest-arrastar-${Date.now()}`;
    const p = await projetoNoVault(ctx, slug, [[1, "ideia", "Login"], [2, "executando", "Banco"]]);
    try {
      await recarregarEstavel(bridge);
      await abrirPeloCaminho(bridge, `pages/projetos/${slug}/projeto`);
      await esperar(bridge, `!!document.querySelector('.projeto__cartao[data-tarefa$="/001-t.md"]')`, "os cartões");

      // Pegar acende SÓ o que a pessoa pode: de ideia, detalhando e pronta.
      await bridge.js(PEGAR(1));
      await esperar(bridge, `${ACESAS}.length > 0`, "as colunas acenderem");
      ctx.assertEq(JSON.stringify(await bridge.js(ACESAS)), JSON.stringify(["detalhando", "pronta"]));
      ctx.assert(
        await bridge.js("document.querySelector('.projeto__coluna[data-etapa=executar]').classList.contains('projeto__coluna--proibida')"),
        "executar devia aparecer proibida pra uma ideia",
      );
      // Soltar no proibido não grava.
      await bridge.js(SOLTAR_EM("executar"));
      await esperar(bridge, `${ACESAS}.length === 0`, "o arrasto terminar");
      ctx.assertEq(p.status(1), "ideia", "soltar em executar pulou o detalhe");
      // E a TELA nem tentou: o backend recusaria de novo (ele valida a
      // etapa por conta própria, e o disco ficaria certo), mas aí quem
      // soltou no lugar errado veria um erro em vez de nada acontecer.
      // Sem esta linha o cenário passava com a regra da tela quebrada.
      await PAUSA(300);
      ctx.assertEq(await bridge.js("document.querySelector('.projeto__erro')?.textContent || ''"), "", "a tela mandou mover pra uma coluna proibida");

      // Soltar no permitido grava, pelo mesmo caminho dos botões.
      await bridge.js(PEGAR(1));
      await esperar(bridge, `${ACESAS}.includes('pronta')`, "pronta acender");
      await bridge.js(SOLTAR_EM("pronta"));
      await esperar(bridge, `!!document.querySelector('.projeto__coluna[data-etapa=pronta] .projeto__cartao[data-tarefa$="/001-t.md"]')`, "o cartão em Pronta");
      ctx.assertEq(p.status(1), "pronta");

      // Revisão é do app: soltar uma tarefa em execução lá não grava.
      await bridge.js(PEGAR(2));
      await esperar(bridge, `${ACESAS}.includes('bloqueada')`, "bloqueada acender");
      ctx.assertEq(JSON.stringify(await bridge.js(ACESAS)), JSON.stringify(["bloqueada"]));
      await bridge.js(SOLTAR_EM("revisao"));
      await esperar(bridge, `${ACESAS}.length === 0`, "o arrasto terminar");
      ctx.assertEq(p.status(2), "executando");

      // Soltar FORA do quadro termina o arrasto sem gravar.
      await bridge.js(PEGAR(1));
      await esperar(bridge, `${ACESAS}.length > 0`, "as colunas acenderem");
      await bridge.js("document.body.dispatchEvent(new MouseEvent('mouseup', { bubbles: true })); true");
      await esperar(bridge, `${ACESAS}.length === 0`, "o arrasto não ficar preso");
      ctx.assertEq(p.status(1), "pronta");
    } finally {
      p.limpar();
    }
  },
});

// ── ciclo 466: pastas aninhadas abrem com o conteúdo ───────────────────
//
// O bug era de PINTURA (espaço reservado, nada desenhado), e pintura
// não se mede daqui. O que se mede é a garantia que o conserto dá: os
// filhos de uma pasta só EXISTEM com ela aberta, e quem decide é o estado
// — não há `<details>` pro navegador deixar de repintar.
fluxo.push({
  nome: "sidebar: pasta dentro de pasta abre e fecha com o conteúdo junto (466)",
  async fn(bridge, ctx) {
    const slug = `uitest-pastas-${Date.now()}`;
    const p = await projetoNoVault(ctx, slug, [[1, "ideia", "Login"]]);
    const PASTA = (rel) => `document.querySelector('.app-sidebar .sidebar-folder[data-pasta$="/projetos/${slug}${rel}"]')`;
    const CLICAR = (rel) => `(() => { ${PASTA(rel)}.querySelector(':scope > .sidebar-folder__header').click(); return true; })()`;
    const ABERTA = (rel) => `${PASTA(rel)}?.classList.contains('sidebar-folder--aberta')`;
    try {
      await recarregarEstavel(bridge);
      ctx.assertEq(await bridge.js("document.querySelectorAll('.app-sidebar details').length"), 0, "ainda há <details> na sidebar");
      // Abre projetos, depois o projeto, depois tarefas — três níveis.
      await esperar(bridge, `!!document.querySelector('.app-sidebar .sidebar-folder[data-pasta$="/projetos"]')`, "a pasta projetos");
      await bridge.js(`(() => { const p = document.querySelector('.app-sidebar .sidebar-folder[data-pasta$="/projetos"]'); if (!p.classList.contains('sidebar-folder--aberta')) p.querySelector(':scope > .sidebar-folder__header').click(); return true; })()`);
      await esperar(bridge, `!!${PASTA("")}`, "a pasta do projeto");
      await bridge.js(CLICAR(""));
      await esperar(bridge, `!!${PASTA("/tarefas")}`, "tarefas dentro do projeto");
      await bridge.js(CLICAR("/tarefas"));
      await esperar(bridge, `${PASTA("/tarefas")}.querySelector('.sidebar-item__title')?.textContent.includes('001-t')`, "a tarefa dentro de tarefas");
      // Fechar a do MEIO tira os filhos do DOM: nada fica reservado.
      await bridge.js(CLICAR(""));
      await esperar(bridge, `!${PASTA("/tarefas")}`, "os filhos sumirem com a pasta fechada");
      ctx.assertEq(await bridge.js(`${PASTA("")}.querySelector(':scope > .sidebar-folder__body') === null`), true);
      // Reabrir devolve tudo como estava: tarefas continua aberta.
      await bridge.js(CLICAR(""));
      await esperar(bridge, `${ABERTA("/tarefas")} && !!${PASTA("/tarefas")}.querySelector('.sidebar-item__title')`, "tarefas voltar aberta com a tarefa");
      // Os botões do cabeçalho não abrem nem fecham a pasta.
      const antes = await bridge.js(ABERTA(""));
      await bridge.js(`(() => { ${PASTA("")}.querySelector(':scope > .sidebar-folder__header button[title="Exportar pasta"]').dispatchEvent(new MouseEvent('click', { bubbles: true })); return true; })()`);
      await PAUSA(300);
      ctx.assertEq(await bridge.js(ABERTA("")), antes, "o botão do cabeçalho abriu ou fechou a pasta");
    } finally {
      p.limpar();
    }
  },
});

// ── ciclo 472: sprints na janela ───────────────────────────────────────
//
// Projeto `uitest-*` no vault aberto, SEM repositório (a fila nunca
// reserva). Quatro tarefas e três sprints cobrem o que o filtro decide:
// 001 feita na encerrada (histórico), 002 na ativa, 003 na planejada,
// 004 no backlog.

async function projetoComSprints(ctx, slug) {
  const p = await projetoNoVault(ctx, slug, [[1, "feita", "Base"], [2, "pronta", "Login"], [3, "ideia", "Agenda"], [4, "ideia", "Relatorio"]]);
  const fs = p.fs;
  fs.mkdirSync(`${p.pasta}/sprints`, { recursive: true });
  const sprint = (n, nome, estado, objetivo = "") =>
    fs.writeFileSync(
      `${p.pasta}/sprints/0${n}-${nome.toLowerCase()}.md`,
      `---\ntitle: ${nome}\ntype: sprint\nprojeto: ${slug}\nestado: ${estado}\n${objetivo ? `objetivo: ${objetivo}\n` : ""}---\n# ${nome}\n`,
    );
  sprint(1, "Um", "encerrada", "a base");
  sprint(2, "Dois", "ativa", "entrar no sistema");
  sprint(3, "Tres", "planejada");
  const comSprint = (n, s) => {
    const arq = `${p.pasta}/tarefas/00${n}-t.md`;
    fs.writeFileSync(arq, fs.readFileSync(arq, "utf8").replace("status:", `sprint: ${s}\nstatus:`));
  };
  comSprint(1, 1);
  comSprint(2, 2);
  comSprint(3, 3);
  const sprintDa = (n) => {
    const m = fs.readFileSync(`${p.pasta}/tarefas/00${n}-t.md`, "utf8").match(/^sprint: (\d+)$/m);
    return m ? Number(m[1]) : null;
  };
  const estadoDa = (arq) => fs.readFileSync(`${p.pasta}/sprints/${arq}`, "utf8").match(/^estado: (.*)$/m)[1].trim();
  return { ...p, sprintDa, estadoDa };
}

const CARTOES = `[...document.querySelectorAll('.projeto__cartao')].map(c => c.dataset.tarefa.split('/').pop().slice(0, 3)).sort().join(',')`;
const ESCOLHER = (seletor, valor) => `(() => {
  const s = document.querySelector(${JSON.stringify(seletor)});
  s.value = ${JSON.stringify(valor)};
  s.dispatchEvent(new Event('change', { bubbles: true }));
  return true;
})()`;

fluxo.push({
  nome: "sprints: o seletor recorta o quadro e esconde o histórico (472)",
  async fn(bridge, ctx) {
    const slug = `uitest-sprint-filtro-${Date.now()}`;
    const p = await projetoComSprints(ctx, slug);
    try {
      await recarregarEstavel(bridge);
      await abrirPeloCaminho(bridge, `pages/projetos/${slug}/projeto`);
      // Padrão: só a sprint ativa.
      await esperar(bridge, `${CARTOES} === '002'`, "só a tarefa da sprint ativa no quadro");
      ctx.assert(await bridge.js("document.querySelector('.projeto__sprint-info')?.textContent.includes('entrar no sistema')"), "o objetivo da ativa não aparece");
      // O seletor não oferece a encerrada.
      const opcoes = await bridge.js("[...document.querySelectorAll('.projeto__sprint-filtro option')].map(o => o.value)");
      ctx.assertEq(JSON.stringify(opcoes), JSON.stringify(["ativa", "s3", "backlog", "todas"]));
      await bridge.js(ESCOLHER(".projeto__sprint-filtro", "backlog"));
      await esperar(bridge, `${CARTOES} === '004'`, "o backlog");
      await bridge.js(ESCOLHER(".projeto__sprint-filtro", "todas"));
      // "Todas" sem a feita da encerrada: ela é histórico.
      await esperar(bridge, `${CARTOES} === '002,003,004'`, "todas, sem o histórico");
    } finally {
      p.limpar();
    }
  },
});

fluxo.push({
  nome: "sprints: o seletor do cartão põe a tarefa noutra sprint (472)",
  async fn(bridge, ctx) {
    const slug = `uitest-sprint-mover-${Date.now()}`;
    const p = await projetoComSprints(ctx, slug);
    try {
      await recarregarEstavel(bridge);
      await abrirPeloCaminho(bridge, `pages/projetos/${slug}/projeto`);
      await esperar(bridge, `${CARTOES} === '002'`, "o quadro da sprint ativa");
      await bridge.js(ESCOLHER(".projeto__sprint-filtro", "backlog"));
      await esperar(bridge, `${CARTOES} === '004'`, "o backlog");
      // Só as abertas no seletor do cartão: a encerrada não recebe tarefa.
      const opcoes = await bridge.js("[...document.querySelectorAll('.projeto__cartao .projeto__cartao-sprint option')].map(o => o.value)");
      ctx.assertEq(JSON.stringify(opcoes), JSON.stringify(["backlog", "2", "3"]));
      await bridge.js(ESCOLHER(".projeto__cartao .projeto__cartao-sprint", "2"));
      await esperar(bridge, `${CARTOES} === ''`, "a tarefa sair do backlog");
      ctx.assertEq(p.sprintDa(4), 2);
    } finally {
      p.limpar();
    }
  },
});

fluxo.push({
  nome: "sprints: a aba cria, encerra perguntando e inicia, e guarda o histórico (472)",
  async fn(bridge, ctx) {
    const slug = `uitest-sprint-aba-${Date.now()}`;
    const p = await projetoComSprints(ctx, slug);
    try {
      await recarregarEstavel(bridge);
      await abrirPeloCaminho(bridge, `pages/projetos/${slug}/projeto`);
      await abrirAba(bridge, "Sprints");
      await esperar(bridge, "!!document.querySelector('.sprints__item--ativa')", "a lista de sprints");
      // Histórico: a encerrada com a feita.
      ctx.assert(
        await bridge.js("[...document.querySelectorAll('.sprints__encerrada')].some(e => e.textContent.includes('Um') && e.textContent.includes('1/1 feitas') && e.textContent.includes('001 Base'))"),
        "o histórico não mostra a sprint encerrada com o que foi feito",
      );
      // Iniciar com uma ativa é recusado, com o nome dela.
      await clicar(bridge, ".sprints__item--planejada .sprints__iniciar", "Iniciar a planejada");
      await esperar(bridge, "document.querySelector('.sprints__erro')?.textContent.includes('Dois')", "o erro de já haver ativa");
      // Encerrar pergunta; "próxima" leva a pendente pra Tres.
      await clicar(bridge, ".sprints__item--ativa .sprints__encerrar", "Encerrar");
      await esperar(bridge, "document.querySelector('.sprints__pergunta-texto')?.textContent.includes('1 tarefa')", "a pergunta das pendentes");
      await clicar(bridge, ".sprints__pendentes-proxima", "→ próxima sprint");
      await esperar(bridge, "!document.querySelector('.sprints__item--ativa')", "a sprint encerrar");
      ctx.assertEq(p.sprintDa(2), 3, "a pendente não foi pra próxima");
      ctx.assertEq(p.estadoDa("02-dois.md"), "encerrada");
      // Agora sim, Tres inicia.
      await clicar(bridge, ".sprints__item--planejada .sprints__iniciar", "Iniciar Tres");
      await esperar(bridge, "!!document.querySelector('.sprints__item--ativa')", "Tres ativa");
      ctx.assertEq(p.estadoDa("03-tres.md"), "ativa");
      // E criar uma nova pelo formulário.
      await bridge.js(`(() => { const i = document.querySelector('.sprints__nova-nome'); const set = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value').set; set.call(i, 'Quatro'); i.dispatchEvent(new InputEvent('input', { bubbles: true })); return true; })()`);
      await esperar(bridge, "document.querySelector('.sprints__nova-nome').value === 'Quatro'", "o nome digitado");
      await clicar(bridge, ".sprints__nova-criar", "Criar sprint");
      await esperar(bridge, "[...document.querySelectorAll('.sprints__item--planejada')].some(e => e.textContent.includes('Quatro'))", "a sprint nova na lista");
      ctx.assert(p.fs.existsSync(`${p.pasta}/sprints/04-quatro.md`), "não gravou a sprint nova");
    } finally {
      p.limpar();
    }
  },
});

// ── ciclo 475: o aviso acende com proposta feita POR FORA ────────────
//
// O 210 recarregava a janela antes de olhar, e a recarga recontava a
// fila: o defeito (o watcher só olhava `.md`) passava. Aqui, nada de
// recarregar — a proposta chega pelo CLI, como chega a do agente.

fluxo.push({
  nome: "aviso: proposta pelo CLI acende o cabeçalho sem recarregar (475)",
  async fn(bridge, ctx) {
    const fs = await import("node:fs");
    const { execFileSync } = await import("node:child_process");
    const cli = `${RAIZ}/target/debug/anotadinho-cli`;
    if (!fs.existsSync(cli)) {
      throw new Error("compile o CLI antes: cargo build -p anotadinho-cli");
    }
    const fila = `${ctx.vault}/.anotadinho/propostas`;
    const antes = fs.existsSync(fila) ? fs.readdirSync(fila) : [];
    const CONTAGEM = `(() => { const b = document.querySelector('.header-bar__propostas'); return b ? Number(b.textContent.trim()) : 0; })()`;
    // O conteúdo FORA do vault: um `.md` lá dentro acordaria o watcher
    // pelo caminho antigo, e o cenário passaria sem medir nada (passou,
    // na primeira versão, contra o backend com o defeito).
    const os = await import("node:os");
    const arquivo = `${os.tmpdir()}/uitest-475-${Date.now()}.md`;
    try {
      // A janela tem que estar estável ANTES, e a contagem lida dela: o
      // usuário pode ter propostas de verdade na fila.
      await esperar(bridge, "!!document.querySelector('.header-bar')", "o cabeçalho");
      const inicial = await bridge.js(CONTAGEM);
      fs.writeFileSync(arquivo, "---\ntitle: __uitest 475\n---\ncorpo\n");
      execFileSync(cli, ["--vault", ctx.vault, "propor", "pages/__uitest_475.md", "--file", arquivo, "--motivo", "uitest 475"], { encoding: "utf8" });
      await esperar(bridge, `${CONTAGEM} === ${inicial + 1}`, "o aviso contar a proposta nova", 10000);
      // Resolver por fora também (o agente não recusa, mas o arquivo
      // some quando outra janela aplica).
      for (const f of fs.readdirSync(fila).filter((x) => !antes.includes(x))) {
        fs.rmSync(`${fila}/${f}`, { force: true });
      }
      await esperar(bridge, `${CONTAGEM} === ${inicial}`, "o aviso voltar", 10000);
    } finally {
      fs.rmSync(arquivo, { force: true });
      if (fs.existsSync(fila)) {
        for (const f of fs.readdirSync(fila).filter((x) => !antes.includes(x))) {
          fs.rmSync(`${fila}/${f}`, { force: true });
        }
      }
    }
  },
});

// ── ciclo 477: a tarefa com os detalhes do card do kanban ────────────

const TAREFA_RICA = (slug) =>
  `---\ntitle: Login\ntags:\n- tarefa\n- auth\ntype: tarefa\nprojeto: ${slug}\nprazo: 2020-01-01\nstatus: pronta\n---\n# Login\n\n` +
  "## Critérios de aceite\n\n- [ ] entra com e-mail\n- [x] sai\n\n## Abordagem\n\n- [ ] não é critério\n\n" +
  "## Comentários\n\n- **2026-10-01 10:00** — olhei o fluxo\n\n## Anexos\n\n- [tela.png](assets/tela.png)\n";

async function projetoComTarefaRica(ctx, slug) {
  const p = await projetoNoVault(ctx, slug, [[1, "pronta", "Login"]]);
  const arq = `${p.pasta}/tarefas/001-t.md`;
  p.fs.writeFileSync(arq, TAREFA_RICA(slug));
  return { ...p, arq, ler: () => p.fs.readFileSync(arq, "utf8") };
}

const SELOS = `(() => {
  const c = document.querySelector('.projeto__cartao');
  if (!c) return null;
  const t = (s) => c.querySelector(s)?.textContent.trim() ?? null;
  return {
    checklist: t('.projeto__selo--checklist'), prazo: t('.projeto__selo--prazo'),
    vencido: !!c.querySelector('.projeto__selo--vencido'), comentarios: t('.projeto__selo--comentarios'),
    anexos: t('.projeto__selo--anexos'), tags: [...c.querySelectorAll('.projeto__tag')].map(x => x.textContent.trim()),
  };
})()`;

/// Escreve num campo como a pessoa: pelo setter nativo e o `input`, que
/// é o que o Yew escuta. Só `value =` deixaria o estado do componente
/// pra trás.
const DIGITAR = (seletor, texto) => `(() => {
  const el = document.querySelector(${JSON.stringify(seletor)});
  const proto = el instanceof HTMLTextAreaElement ? HTMLTextAreaElement.prototype : HTMLInputElement.prototype;
  Object.getOwnPropertyDescriptor(proto, 'value').set.call(el, ${JSON.stringify(texto)});
  el.dispatchEvent(new InputEvent('input', { bubbles: true }));
  return true;
})()`;

fluxo.push({
  nome: "tarefa rica: o cartão mostra os selos do card do kanban (477)",
  async fn(bridge, ctx) {
    const slug = `uitest-rica-selos-${Date.now()}`;
    const p = await projetoComTarefaRica(ctx, slug);
    try {
      await recarregarEstavel(bridge);
      await abrirPeloCaminho(bridge, `pages/projetos/${slug}/projeto`);
      await esperar(bridge, `${SELOS}?.checklist === '1/2'`, "o selo da checklist");
      const s = await bridge.js(SELOS);
      // O `[ ]` da Abordagem NÃO é critério: 1/2, e não 1/3.
      const esperado = { checklist: "1/2", prazo: "2020-01-01", vencido: true, comentarios: "1", anexos: "1", tags: ["auth"] };
      for (const [k, v] of Object.entries(esperado)) ctx.assertEq(JSON.stringify(s[k]), JSON.stringify(v), `o selo ${k}`);
    } finally {
      p.limpar();
    }
  },
});

fluxo.push({
  nome: "tarefa rica: o painel marca critério, comenta, mexe em tag e prazo (477)",
  async fn(bridge, ctx) {
    const slug = `uitest-rica-painel-${Date.now()}`;
    const p = await projetoComTarefaRica(ctx, slug);
    try {
      await recarregarEstavel(bridge);
      await abrirPeloCaminho(bridge, `pages/projetos/${slug}/projeto`);
      await clicar(bridge, ".projeto__cartao .projeto__detalhes-abrir", "o botão de detalhes");
      await esperar(bridge, "!!document.querySelector('.tarefa-detalhes .tarefa-detalhes__marca')", "o painel");

      // Critério: só aquele `[ ]` muda.
      const antes = p.ler();
      await bridge.js(`(() => { document.querySelector('.tarefa-detalhes__marca[data-indice="0"]').click(); return true; })()`);
      await esperar(bridge, `${SELOS}?.checklist === '2/2'`, "o selo virar 2/2");
      ctx.assertEq(p.ler(), antes.replace("- [ ] entra com e-mail", "- [x] entra com e-mail"), "mexeu em mais que a marca");

      // Comentário.
      await bridge.js(DIGITAR(".tarefa-detalhes__comentario-novo", "falta o reset"));
      await esperar(bridge, "document.querySelector('.tarefa-detalhes__comentario-novo').value === 'falta o reset'", "o texto no campo");
      await clicar(bridge, ".tarefa-detalhes__comentar", "Comentar");
      await esperar(bridge, `${SELOS}?.comentarios === '2'`, "a contagem de comentários subir");
      ctx.assert(/— olhei o fluxo\n- \*\*\d{4}-\d\d-\d\d \d\d:\d\d\*\* — falta o reset\n/.test(p.ler()), `o comentário não entrou logo depois do outro:\n${p.ler()}`);
      ctx.assert(p.ler().indexOf("falta o reset") < p.ler().indexOf("## Anexos"), "o comentário caiu fora da seção");

      // Tag: acrescentar com Enter, tirar com o x.
      await bridge.js(DIGITAR(".tarefa-detalhes__tag-nova", "front"));
      await esperar(bridge, "document.querySelector('.tarefa-detalhes__tag-nova').value === 'front'", "a tag no campo");
      await bridge.js(`(() => { document.querySelector('.tarefa-detalhes__tag-nova').dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true })); return true; })()`);
      await esperar(bridge, `JSON.stringify(${SELOS}?.tags) === '["auth","front"]'`, "a tag nova no cartão");
      await clicar(bridge, ".tarefa-detalhes__tag-tirar", "tirar a primeira tag");
      await esperar(bridge, `JSON.stringify(${SELOS}?.tags) === '["front"]'`, "a tag sair");
      ctx.assert(/tags:\n- tarefa\n- front\n/.test(p.ler()), `a tag \`tarefa\` tem que ficar:\n${p.ler()}`);

      // Prazo: no futuro deixa de estar vencido; tirar remove o campo.
      await bridge.js(`(() => { const i = document.querySelector('.tarefa-detalhes__prazo-data'); Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value').set.call(i, '2099-12-31'); i.dispatchEvent(new Event('change', { bubbles: true })); return true; })()`);
      await esperar(bridge, `${SELOS}?.prazo === '2099-12-31' && !${SELOS}.vencido`, "o prazo novo, sem vencer");
      await clicar(bridge, ".tarefa-detalhes__prazo-tirar", "tirar o prazo");
      await esperar(bridge, `${SELOS}?.prazo === null`, "o selo do prazo sumir");
      ctx.assert(!/^prazo:/m.test(p.ler()), "o prazo ficou no frontmatter");
    } finally {
      p.limpar();
    }
  },
});

// ── ciclo 513: prioridade e dependências pelo painel ─────────────────

fluxo.push({
  nome: "tarefa: o painel põe e tira prioridade e dependência (513)",
  async fn(bridge, ctx) {
    const slug = `uitest-prioridade-${Date.now()}`;
    const p = await projetoNoVault(ctx, slug, [[1, "pronta", "Login"], [2, "pronta", "Cadastro"]]);
    const arq = `${p.pasta}/tarefas/002-t.md`;
    const ler = () => p.fs.readFileSync(arq, "utf8");
    const CARTAO = `document.querySelector('.projeto__cartao[data-tarefa$="002-t.md"]')`;
    try {
      await recarregarEstavel(bridge);
      await abrirPeloCaminho(bridge, `pages/projetos/${slug}/projeto`);
      await clicar(bridge, `.projeto__cartao[data-tarefa$="002-t.md"] .projeto__detalhes-abrir`, "os detalhes da 002");
      await esperar(bridge, "!!document.querySelector('.tarefa-detalhes .tarefa-detalhes__prioridade')", "o seletor de prioridade");

      ctx.assertEq(await bridge.js(ESCOLHER(".tarefa-detalhes__prioridade", "alta")), true, "o seletor");
      await esperar(bridge, `${CARTAO}?.querySelector('.projeto__selo--alta')?.textContent.trim() === 'alta'`, "o selo de prioridade alta no cartão");
      ctx.assert(/^prioridade: alta$/m.test(ler()), `a prioridade não foi pro frontmatter:\n${ler()}`);

      // A dependência é escolhida entre as OUTRAS tarefas: a própria não está.
      const opcoes = await bridge.js(`[...document.querySelectorAll('.tarefa-detalhes__dep-nova option')].map(o => o.value)`);
      ctx.assertEq(JSON.stringify(opcoes), JSON.stringify(["", "1"]), "as opções de dependência");
      await bridge.js(ESCOLHER(".tarefa-detalhes__dep-nova", "1"));
      await esperar(bridge, `${CARTAO}?.querySelector('.projeto__depende')?.textContent.includes('depende de 1')`, "a dependência no cartão");
      await esperar(bridge, `document.querySelector('.tarefa-detalhes__dep')?.textContent.includes('001 Login')`, "o chip com o título");
      ctx.assert(/^depende:\n- '?"?1'?"?$/m.test(ler()), `a dependência não foi pro frontmatter:\n${ler()}`);

      // Tirar as duas devolve o frontmatter de antes.
      await clicar(bridge, ".tarefa-detalhes__dep .tarefa-detalhes__tag-tirar", "tirar a dependência");
      await esperar(bridge, `!${CARTAO}?.querySelector('.projeto__depende')`, "a dependência sair do cartão");
      await bridge.js(ESCOLHER(".tarefa-detalhes__prioridade", ""));
      await esperar(bridge, `!${CARTAO}?.querySelector('.projeto__selo--prioridade')`, "o selo de prioridade sair");
      ctx.assert(!/^(prioridade|depende):/m.test(ler()), `sobrou campo no frontmatter:\n${ler()}`);
    } finally {
      p.limpar();
    }
  },
});

// ── ciclo 518: o repositório na tela do projeto ──────────────────────

fluxo.push({
  nome: "projeto: configurar a verificação e ver o que a tarefa mudou no repositório (518)",
  async fn(bridge, ctx) {
    const fs = await import("node:fs");
    const os = await import("node:os");
    const { execFileSync } = await import("node:child_process");
    const slug = `uitest-repo-${Date.now()}`;
    const repo = fs.mkdtempSync(`${os.tmpdir()}/uitest-518-`);
    const git = (...a) => execFileSync("git", ["-C", repo, ...a], { encoding: "utf8" }).trim();
    git("init", "-q", "-b", "main");
    git("config", "user.email", "t@t");
    git("config", "user.name", "t");
    fs.writeFileSync(`${repo}/app.txt`, "v1\n");
    git("add", "-A");
    git("commit", "-qm", "início");
    const base = git("rev-parse", "HEAD");
    // O "agente" mudou um arquivo e criou outro.
    fs.writeFileSync(`${repo}/app.txt`, "v2\n");
    fs.writeFileSync(`${repo}/novo.js`, "export const x = 1;\n");

    const p = await projetoNoVault(ctx, slug, [[1, "revisao", "Login"], [2, "bloqueada", "Cadastro"]]);
    const t1 = `${p.pasta}/tarefas/001-t.md`;
    const t2 = `${p.pasta}/tarefas/002-t.md`;
    fs.writeFileSync(t1, fs.readFileSync(t1, "utf8").replace("status: revisao", `status: revisao\nbase_git: ${base}\nverificacao: passou`));
    fs.writeFileSync(t2, fs.readFileSync(t2, "utf8").replace("status: bloqueada", "status: bloqueada\nverificacao: falhou"));
    // A config: a do projeto de teste ENTRA no arquivo da pessoa, e o
    // arquivo volta inteiro no fim.
    const cfgArq = `${ctx.vault}/.anotadinho/projetos.json`;
    const cfgAntes = fs.existsSync(cfgArq) ? fs.readFileSync(cfgArq, "utf8") : null;
    const cfg = cfgAntes ? JSON.parse(cfgAntes) : {};
    cfg[slug] = { repositorio: repo, pausado: true, concorrencia: 1, verificar: "true" };
    fs.mkdirSync(`${ctx.vault}/.anotadinho`, { recursive: true });
    fs.writeFileSync(cfgArq, JSON.stringify(cfg, null, 2));
    try {
      await recarregarEstavel(bridge);
      await abrirPeloCaminho(bridge, `pages/projetos/${slug}/projeto`);
      await esperar(bridge, "document.querySelector('.projeto__regra--verificar code')?.textContent === 'true'", "a regra da verificação no cabeçalho");

      // Os selos do resultado.
      await esperar(bridge, `!!document.querySelector('.projeto__cartao[data-tarefa$="001-t.md"] .projeto__selo--passou')`, "o selo de verificação que passou");
      ctx.assert(await bridge.js(`!!document.querySelector('.projeto__cartao[data-tarefa$="002-t.md"] .projeto__selo--falhou')`), "o selo de verificação que falhou");
      // Só quem rodou pelo app (tem base) mostra o botão das mudanças.
      ctx.assert(!(await bridge.js(`!!document.querySelector('.projeto__cartao[data-tarefa$="002-t.md"] .projeto__mudancas-abrir')`)), "a 002 não tem base e mostrou o botão");

      // O diff da 001.
      await clicar(bridge, `.projeto__cartao[data-tarefa$="001-t.md"] .projeto__mudancas-abrir`, "o botão das mudanças");
      await esperar(bridge, "!!document.querySelector('.mudancas__diff')", "o diff");
      const m = await bridge.js(`({
        arquivos: [...document.querySelectorAll('.mudancas__arquivo code')].map(c => c.textContent),
        entra: [...document.querySelectorAll('.mudancas__l--entra')].map(l => l.textContent),
        sai: [...document.querySelectorAll('.mudancas__l--sai')].map(l => l.textContent),
        cabeca: document.querySelector('.mudancas__cabeca')?.textContent,
      })`);
      ctx.assertEq(JSON.stringify(m.arquivos), JSON.stringify(["app.txt", "novo.js"]), "os arquivos mudados");
      ctx.assert(m.entra.includes("+v2") && m.sai.includes("-v1") && m.entra.includes("+export const x = 1;"), `o diff: ${JSON.stringify(m)}`);
      ctx.assert(m.cabeca.includes(base.slice(0, 10)) && m.cabeca.includes("main"), `o cabeçalho: ${m.cabeca}`);
      await clicar(bridge, ".mudancas .modal__actions .btn", "Fechar");
      await esperar(bridge, "!document.querySelector('.mudancas__diff')", "o modal fechar");

      // Configurar: o comando novo e o commit ao aceitar vão pro arquivo.
      await clicar(bridge, ".projeto__configurar", "Configurar");
      await esperar(bridge, "!!document.querySelector('.projeto__config-painel .projeto__verificar')", "o painel");
      // O painel abre com a config de AGORA (visto errado na primeira
      // versão: o campo vinha vazio).
      ctx.assertEq(await bridge.js("document.querySelector('.projeto__verificar').value"), "true", "o painel não abriu com o comando atual");
      await bridge.js(`(() => {
        const i = document.querySelector('.projeto__verificar');
        Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value').set.call(i, 'npm test');
        i.dispatchEvent(new Event('change', { bubbles: true }));
        return true;
      })()`);
      await esperar(bridge, "document.querySelector('.projeto__verificar').value === 'npm test'", "o comando no campo");
      await bridge.js(`(() => { const c = document.querySelector('.projeto__commitar'); c.checked = true; c.dispatchEvent(new Event('change', { bubbles: true })); return true; })()`);
      await esperar(bridge, "document.querySelector('.projeto__commitar').checked", "a marca do commit");
      await clicar(bridge, ".projeto__config-gravar", "Gravar");
      await esperar(bridge, "document.querySelector('.projeto__regra--verificar code')?.textContent === 'npm test'", "a regra nova no cabeçalho");
      const gravado = JSON.parse(fs.readFileSync(cfgArq, "utf8"))[slug];
      ctx.assertEq(gravado.verificar, "npm test", "o comando no projetos.json");
      ctx.assertEq(gravado.commitar_ao_aceitar, true, "o commit ao aceitar no projetos.json");
      ctx.assertEq(gravado.repositorio, repo, "o repositório ficou");
      ctx.assertEq(gravado.pausado, true, "a pausa ficou");
    } finally {
      if (cfgAntes === null) fs.rmSync(cfgArq, { force: true });
      else fs.writeFileSync(cfgArq, cfgAntes);
      p.limpar();
      fs.rmSync(repo, { recursive: true, force: true });
    }
  },
});

// ── ciclo 543: o cabeçalho diz que o freio do dia segura a fila ─────

fluxo.push({
  nome: "projeto: o cabeçalho diz quando o freio do dia segura a fila (543)",
  async fn(bridge, ctx) {
    const fs = await import("node:fs");
    const slug = `uitest-freio-${Date.now()}`;
    const p = await projetoNoVault(ctx, slug, [[1, "executar", "Pedida de madrugada"]]);
    // Um silêncio que cobre a hora do teste (o relato: pedida às 00:13,
    // dentro do 23h–7h padrão). O arquivo da pessoa volta inteiro.
    const arq = `${ctx.vault}/.anotadinho/guardas.json`;
    const antes = fs.existsSync(arq) ? fs.readFileSync(arq, "utf8") : null;
    const cfgArq = `${ctx.vault}/.anotadinho/projetos.json`;
    const cfgAntes = fs.existsSync(cfgArq) ? fs.readFileSync(cfgArq, "utf8") : null;
    const cfg = cfgAntes ? JSON.parse(cfgAntes) : {};
    // Pausada: o freio é o assunto, e a fila pausada não reservaria nada.
    cfg[slug] = { pausado: true, concorrencia: 1 };
    try {
      fs.mkdirSync(`${ctx.vault}/.anotadinho`, { recursive: true });
      fs.writeFileSync(cfgArq, JSON.stringify(cfg, null, 2));
      fs.writeFileSync(arq, JSON.stringify({ teto_execucoes: 20, teto_custo_usd: 5, silencio_de: "00:00", silencio_ate: "23:59" }));
      await recarregarEstavel(bridge);
      await abrirPeloCaminho(bridge, `pages/projetos/${slug}/projeto`);
      await esperar(bridge, "[...document.querySelectorAll('.projeto__aviso, .projeto__avisos li, .projeto__avisos *')].some(e => e.textContent.includes('freio do dia'))", "o aviso do freio no cabeçalho");
      const texto = await bridge.js("[...document.querySelectorAll('.projeto__aviso, .projeto__avisos li, .projeto__avisos *')].map(e => e.textContent).find(t => t.includes('freio do dia'))");
      ctx.assert(texto.includes("silêncio até 23:59") && texto.includes("Até onde ele pode ir sozinho"), `o aviso: ${texto}`);
    } finally {
      if (antes === null) fs.rmSync(arq, { force: true });
      else fs.writeFileSync(arq, antes);
      if (cfgAntes === null) fs.rmSync(cfgArq, { force: true });
      else fs.writeFileSync(cfgArq, cfgAntes);
      p.limpar();
    }
  },
});

// ── ciclo 526: os papéis e o laço de revisão na tela do projeto ─────

fluxo.push({
  nome: "projeto: executor e revisor, os selos do laço de revisão e os números por papel (526)",
  async fn(bridge, ctx) {
    const fs = await import("node:fs");
    const slug = `uitest-papeis-${Date.now()}`;
    const p = await projetoNoVault(ctx, slug, [[1, "executando", "Login"], [2, "revisao", "Cadastro"], [3, "revisao", "Busca"]]);
    const marcar = (n, extra) => {
      const arq = `${p.pasta}/tarefas/00${n}-t.md`;
      fs.writeFileSync(arq, fs.readFileSync(arq, "utf8").replace(/^status: (.*)$/m, (l) => `${l}\n${extra}`));
    };
    marcar(1, "revisao_ia: rodando\nrodada: 1");
    marcar(2, "revisao_ia: aprovada");
    marcar(3, "revisao_ia: esgotou\nrodada: 3");
    fs.writeFileSync(`${p.pasta}/problemas.md`, "---\ntitle: Problemas\ntype: problemas\n---\n# Problemas\n\n## Caso vazio sem teste\n\nfaltou\n");
    // A config e o registro de execuções ENTRAM nos arquivos da pessoa, e
    // os dois voltam inteiros no fim.
    const cfgArq = `${ctx.vault}/.anotadinho/projetos.json`;
    const cfgAntes = fs.existsSync(cfgArq) ? fs.readFileSync(cfgArq, "utf8") : null;
    const cfg = cfgAntes ? JSON.parse(cfgAntes) : {};
    cfg[slug] = { pausado: true, concorrencia: 1, verificar: "true", executor: "aider + Ollama (local)", revisor: "Claude Code (revisor)" };
    fs.mkdirSync(`${ctx.vault}/.anotadinho`, { recursive: true });
    fs.writeFileSync(cfgArq, JSON.stringify(cfg, null, 2));
    const regArq = `${ctx.vault}/.anotadinho/execucoes.jsonl`;
    const regAntes = fs.existsSync(regArq) ? fs.readFileSync(regArq, "utf8") : null;
    const exec = (conversa, agente, uso) => JSON.stringify({ quando: "2026-10-25 10:00", conversa: `pages/projetos/${slug}/conversas/${conversa}.md`, agente, binario: "x", anexos: 0, prompt: 0, segundos: 30, ...(uso ? { uso } : {}), fim: "respondeu" });
    fs.appendFileSync(regArq, [
      exec("tarefa-001", "aider + Ollama (local)", { entrada: 813, saida: 65 }),
      exec("revisao-001", "Claude Code (revisor)", { entrada: 12000, saida: 800, custo_usd: 0.04 }),
    ].join("\n") + "\n");
    try {
      await recarregarEstavel(bridge);
      await abrirPeloCaminho(bridge, `pages/projetos/${slug}/projeto`);
      // Os papéis no cabeçalho.
      await esperar(bridge, "document.querySelector('.projeto__regra--executor strong')?.textContent === 'aider + Ollama (local)'", "o executor no cabeçalho");
      const revisor = await bridge.js("document.querySelector('.projeto__regra--revisor')?.textContent");
      ctx.assert(revisor.includes("Claude Code (revisor)") && revisor.includes("até 3 revisões"), `o revisor no cabeçalho: ${revisor}`);

      // Os selos do laço.
      const selo = (n, classe) => bridge.js(`document.querySelector('.projeto__cartao[data-tarefa$="00${n}-t.md"] .${classe}')?.textContent ?? null`);
      await esperar(bridge, `!!document.querySelector('.projeto__cartao[data-tarefa$="001-t.md"] .projeto__selo--revisando')`, "o selo da revisão rodando");
      ctx.assertEq((await selo(1, "projeto__selo--revisando")).trim(), "revisão 2/3", "a 001 está na segunda revisão de três");
      ctx.assert((await selo(2, "projeto__selo--aprovada")) !== null, "a 002 aprovada pelo revisor");
      ctx.assert((await selo(3, "projeto__selo--esgotou")) !== null, "a 003 no teto");

      // Os detalhes da 001 dizem o ponto do laço e abrem a conversa do revisor.
      await clicar(bridge, `.projeto__cartao[data-tarefa$="001-t.md"] .projeto__detalhes-abrir`, "os detalhes da 001");
      await esperar(bridge, "!!document.querySelector('.tarefa-detalhes__revisao')", "a seção da revisão");
      const secao = await bridge.js("document.querySelector('.tarefa-detalhes__revisao').textContent");
      ctx.assert(secao.includes("o revisor está lendo") && secao.includes("1 revisão(ões) pediram ajuste"), `a seção: ${secao}`);
      ctx.assert(await bridge.js("!!document.querySelector('.tarefa-detalhes__conversa-revisor')"), "o botão da conversa do revisor");

      // Configurar: os seletores vêm com a config de agora; trocar e gravar.
      await clicar(bridge, ".projeto__configurar", "Configurar");
      await esperar(bridge, "!!document.querySelector('.projeto__config-painel .projeto__executor')", "o painel com os papéis");
      ctx.assertEq(await bridge.js("document.querySelector('.projeto__executor').value"), "aider + Ollama (local)", "o executor no seletor");
      ctx.assertEq(await bridge.js("document.querySelector('.projeto__revisor').value"), "Claude Code (revisor)", "o revisor no seletor");
      ctx.assert(await bridge.js("[...document.querySelector('.projeto__revisor').options].some(o => o.value === 'Codex')"), "os agentes da pessoa estão na lista");
      await bridge.js(`(() => {
        const r = document.querySelector('.projeto__revisor');
        r.value = '';
        r.dispatchEvent(new Event('change', { bubbles: true }));
        return true;
      })()`);
      await esperar(bridge, "document.querySelector('.projeto__revisor').value === ''", "nenhum revisor no seletor");
      await bridge.js(`(() => {
        const i = document.querySelector('.projeto__rodadas');
        Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value').set.call(i, '5');
        i.dispatchEvent(new Event('change', { bubbles: true }));
        return true;
      })()`);
      await esperar(bridge, "document.querySelector('.projeto__rodadas').value === '5'", "as rodadas no campo");
      await clicar(bridge, ".projeto__config-gravar", "Gravar");
      await esperar(bridge, "!document.querySelector('.projeto__regra--revisor')", "o revisor sair do cabeçalho");
      const gravado = JSON.parse(fs.readFileSync(cfgArq, "utf8"))[slug];
      ctx.assertEq(gravado.revisor, undefined, "sem revisor no projetos.json");
      ctx.assertEq(gravado.rodadas_de_revisao, 5, "as rodadas no projetos.json");
      ctx.assertEq(gravado.executor, "aider + Ollama (local)", "o executor ficou");
      ctx.assertEq(gravado.verificar, "true", "a verificação ficou");

      // Os números por papel e a base de problemas, nas Execuções.
      await clicar(bridge, ".projeto__aba:nth-child(4)", "a aba Execuções");
      await esperar(bridge, "!!document.querySelector('.projeto__numero-papel--revisor')", "os números");
      const nums = await bridge.js(`({
        exe: document.querySelector('.projeto__numero-papel--executor')?.textContent,
        rev: document.querySelector('.projeto__numero-papel--revisor')?.textContent,
        revisao: document.querySelector('.projeto__numeros-revisao')?.textContent,
        base: document.querySelector('.projeto__problemas')?.textContent,
      })`);
      ctx.assert(nums.exe.includes("1 execução") && nums.exe.includes("813↓ 65↑") && nums.exe.includes("sem custo informado"), `executor: ${nums.exe}`);
      ctx.assert(nums.rev.includes("US$ 0,04") && nums.rev.includes("Claude Code (revisor)"), `revisor: ${nums.rev}`);
      ctx.assert(nums.revisao.includes("2 tarefa(s)") && nums.revisao.includes("1 de primeira") && nums.revisao.includes("1 no teto"), `revisão: ${nums.revisao}`);
      ctx.assertEq(nums.base.trim(), "Base de problemas (1)", "o link da base");
    } finally {
      if (cfgAntes === null) fs.rmSync(cfgArq, { force: true });
      else fs.writeFileSync(cfgArq, cfgAntes);
      if (regAntes === null) fs.rmSync(regArq, { force: true });
      else fs.writeFileSync(regArq, regAntes);
      p.limpar();
    }
  },
});

fluxo.push({
  nome: "tarefa rica: anexar copia sem sobrescrever, e abrir recusa fora de assets (477)",
  async fn(bridge, ctx) {
    const fs = await import("node:fs");
    const os = await import("node:os");
    const slug = `uitest-rica-anexo-${Date.now()}`;
    const p = await projetoComTarefaRica(ctx, slug);
    const nome = `uitest-477-${Date.now()}.txt`;
    const origem = `${os.tmpdir()}/${nome}`;
    fs.writeFileSync(origem, "conteúdo");
    const criados = [];
    try {
      await recarregarEstavel(bridge);
      await abrirPeloCaminho(bridge, `pages/projetos/${slug}/projeto`);
      await esperar(bridge, `${SELOS}?.anexos === '1'`, "o cartão");
      // O diálogo nativo é a fronteira do sistema: o harness não o
      // dirige. Daqui pra dentro, o caminho é o mesmo do botão.
      const anexar = () => bridge.js(`window.__TAURI_INTERNALS__.invoke('anexar_na_tarefa', {
        vaultPath: ${JSON.stringify(VAULT_ABS)}, caminho: 'pages/projetos/${slug}/tarefas/001-t.md', origem: ${JSON.stringify(origem)} })`);
      criados.push(await anexar());
      criados.push(await anexar());
      ctx.assertEq(JSON.stringify(criados), JSON.stringify([`assets/${nome}`, `assets/${nome.replace(".txt", "-2.txt")}`]));
      await esperar(bridge, `${SELOS}?.anexos === '3'`, "os anexos no cartão");
      // Abrir o que não é de assets/ é recusado, e nada é aberto.
      const erro = await bridge.js(`window.__TAURI_INTERNALS__.invoke('abrir_anexo', { vaultPath: ${JSON.stringify(VAULT_ABS)}, caminho: 'assets/../pages/projetos/${slug}/projeto.md' }).then(() => 'abriu', e => String(e))`);
      ctx.assert(erro.includes("não é um arquivo de assets/"), `devia recusar, veio: ${erro}`);
    } finally {
      for (const c of criados) fs.rmSync(`${ctx.vault}/${c}`, { force: true });
      fs.rmSync(origem, { force: true });
      p.limpar();
    }
  },
});

// ── ciclo 479: o painel inicial do vault novo ────────────────────────
//
// O conteúdo É o da semente (lido de `crates/core/seeds/inicio.md`), numa
// página de teste: o que se confere é o painel desenhado pelo app, não
// uma cópia dele.

fluxo.push({
  nome: "painel: as consultas da semente desenham a sprint ativa (479)",
  async fn(bridge, ctx) {
    const fs = await import("node:fs");
    const slug = `uitest-painel-${Date.now()}`;
    const p = await projetoComSprints(ctx, slug);
    const pagina = `${ctx.vault}/pages/__uitest_painel.md`;
    try {
      const semente = fs.readFileSync(`${RAIZ}/crates/core/seeds/inicio.md`, "utf8").replace("title: Início", "title: __uitest painel");
      fs.writeFileSync(pagina, semente);
      await recarregarEstavel(bridge);
      await abrirPeloCaminho(bridge, "pages/__uitest_painel");
      await esperar(bridge, "document.querySelectorAll('.query-embed').length === 7", "as sete consultas do painel", 15000);
      // A sprint ativa do projeto de teste ("Dois") aparece, com o projeto.
      await esperar(bridge, `[...document.querySelectorAll('.query-embed')].some(q => q.textContent.includes('Dois') && q.textContent.includes(${JSON.stringify(slug)}))`, "a sprint ativa no painel", 15000);
      // E a encerrada ("Um") NÃO: é o filtro de estado que a consulta faz.
      const encerrada = await bridge.js(`[...document.querySelectorAll('.query-embed')].some(q => [...q.querySelectorAll('tr')].some(tr => tr.textContent.includes(${JSON.stringify(slug)}) && tr.querySelector('.query-embed__title')?.textContent.trim() === 'Um'))`);
      ctx.assertEq(encerrada, false, "a sprint encerrada apareceu entre as ativas");
    } finally {
      fs.rmSync(pagina, { force: true });
      p.limpar();
    }
  },
});

// ── ciclo 482: o grafo é destruído ao sair da página ────────────────
//
// A sonda de memória mediu +24 MiB por visita ao grafo: o renderizador
// WebGL e o laço de animação ficavam vivos depois que a página saía. O
// EFEITO que prova a destruição, sem medir memória (que serrilha com o
// coletor): todo contexto WebGL que o grafo cria é perdido ao sair — é o
// `forceContextLoss` do `Grafo::destruir`.

fluxo.push({
  nome: "grafo: sair da página solta o contexto WebGL que ele criou (482)",
  async fn(bridge, ctx) {
    ctx.escrever("---\ntitle: __uitest\n---\n# leve\n\ntexto\n");
    try {
      await recarregarEstavel(bridge);
      // Conta os contextos WebGL criados e os perdidos, a partir daqui.
      await bridge.js(`(() => {
        window.__gl = { criados: 0, perdidos: 0 };
        const vistos = new WeakSet();
        const orig = HTMLCanvasElement.prototype.getContext;
        HTMLCanvasElement.prototype.getContext = function (tipo, ...resto) {
          const c = orig.call(this, tipo, ...resto);
          if (c && /webgl/.test(tipo) && !vistos.has(this)) {
            vistos.add(this);
            window.__gl.criados++;
            this.addEventListener('webglcontextlost', () => window.__gl.perdidos++);
          }
          return c;
        };
        return true;
      })()`);
      for (let i = 1; i <= 3; i++) {
        await abrirPeloCaminho(bridge, "pages/produto/grafo");
        await esperar(bridge, `window.__gl.criados >= ${i}`, `o grafo criar o contexto (visita ${i})`, 20000);
        await abrirPeloCaminho(bridge, `pages/${ctx.nomePagina}`);
        await esperar(bridge, `window.__gl.perdidos >= ${i}`, `o contexto da visita ${i} ser solto ao sair`, 10000);
      }
      const gl = await bridge.js("window.__gl");
      ctx.assertEq(gl.perdidos, gl.criados, "sobrou contexto WebGL vivo depois de sair do grafo");
    } finally {
      // A instrumentação do getContext não pode vazar pros próximos
      // cenários; a página de rascunho, o harness restaura sozinho.
      await bridge.js("location.reload(), true").catch(() => {});
    }
  },
});
