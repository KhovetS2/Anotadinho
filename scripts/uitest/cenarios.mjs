// Cenários do harness. Cada um é uma REGRESSÃO que já aconteceu de
// verdade — o número do ciclo entre parênteses é onde ela apareceu.
//
// Convenção: o cenário cria a página de rascunho pelo disco
// (`ctx.escrever`), abre no app, mexe pelo DOM e confere. Nunca toca em
// página real do vault.

import { esperar, clicar, recarregarEstavel, abrirPaginaEstavel } from "./bridge.mjs";

const PAUSA = (ms) => new Promise((r) => setTimeout(r, ms));

/// Recarrega o webview e espera a sidebar voltar — usado quando o teste
/// criou um arquivo novo e precisa que a listagem enxergue.
async function recarregar(bridge) {
  await recarregarEstavel(bridge);
}

/// Põe o cursor no fim do primeiro contenteditable e digita.
const DIGITAR = (texto) => `(() => {
  const el = document.querySelector('.editor__bloco[contenteditable="true"]');
  if (!el) return false;
  el.focus();
  const r = document.createRange();
  r.selectNodeContents(el); r.collapse(false);
  const s = getSelection(); s.removeAllRanges(); s.addRange(r);
  document.execCommand('insertText', false, ${JSON.stringify(texto)});
  return true;
})()`;


/// Entra de verdade no modo de NAVEGAÇÃO a partir de um bloco.
///
/// Focar o bloco não basta desde o ciclo 194: focar é o que digitar faz,
/// e os atalhos de bloco passaram a exigir o modo — que vive no estado
/// do `app.rs`. O Escape a partir do texto é o caminho real.
const ENTRAR_EM_NAVEGACAO = (textoDoBloco) => `(() => {
  const alvo = [...document.querySelectorAll('[data-nav-block]')]
    .find(b => b.textContent.includes(${JSON.stringify("__ALVO__")}));
  alvo.focus();
  const r = document.createRange();
  r.selectNodeContents(alvo); r.collapse(false);
  const s = getSelection(); s.removeAllRanges(); s.addRange(r);
  alvo.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true, cancelable: true }));
  return true;
})()`.replace("__ALVO__", textoDoBloco);

const SALVAR = `(() => {
  // Trava de segurança (ciclo 197): só grava na página de RASCUNHO.
  // Um cenário que navegou pra uma página real e chamou Salvar
  // reescrevia o arquivo do usuário — aconteceu com
  // \`pages/exemplos/composicao.md\`, que voltou normalizado.
  const titulo = (document.querySelector('.editor__title') || {}).textContent || '';
  if (!titulo.includes('__uitest')) {
    throw new Error('Salvar bloqueado: a página aberta é "' + titulo + '", não a de teste');
  }
  const b = [...document.querySelectorAll('button')].find(b => b.textContent.trim().startsWith('Salvar'));
  if (b) b.click();
  return !!b;
})()`;

export const cenarios = [
  {
    nome: "menu / lista os 9 tipos de embed e insere o escolhido (148)",
    async fn(bridge, ctx) {
      ctx.escrever("---\ntitle: __uitest\n---\n\n");
      await recarregar(bridge);
      await ctx.abrirPagina(bridge, ctx.nomePagina);
      // `abrirPagina` espera o CABEÇALHO; os blocos nascem depois, num
      // efeito. Digitar antes disso é digitar no vazio, e era o que
      // deixava este cenário vermelho de vez em quando na suíte cheia.
      await ctx.esperar(bridge, "document.querySelector('.editor__bloco')", "o bloco existir");

      await bridge.js(DIGITAR("/"));
      await ctx.esperar(bridge, "document.querySelectorAll('.slash-menu__item').length > 0", "o menu / abrir");

      const itens = await bridge.js(
        `[...document.querySelectorAll('.slash-menu__item-label')].map(e => e.textContent)`,
      );
      for (const tipo of ["Kanban", "Calendário", "Tabela de Tarefas", "Destaque", "Colunas", "Galeria", "Consulta", "Cronograma", "Ações"]) {
        ctx.assert(itens.includes(tipo), `menu / sem o tipo "${tipo}" (veio: ${itens.join(", ")})`);
      }
      const comIcone = await bridge.js(
        `[...document.querySelectorAll('.slash-menu__item')].every(i => !!i.querySelector('svg.slash-menu__item-icon'))`,
      );
      ctx.assert(comIcone, "algum item do menu / ficou sem ícone");

      await bridge.js(
        `(() => { const i=[...document.querySelectorAll('.slash-menu__item')].find(x=>x.textContent.includes('Destaque')); i.click(); return true; })()`,
      );
      await ctx.esperar(bridge, "document.querySelector('.callout')", "o callout aparecer");
    },
  },

  {
    nome: "callout: editar o corpo e recarregar do disco preserva o markdown (151)",
    async fn(bridge, ctx) {
      ctx.escrever(
        '---\ntitle: __uitest\n---\n{{ type: "callout" }}\nvariant: info\ntitle: Nota\nbody: |\n  Original.\n{{ /callout }}\n',
      );
      await recarregar(bridge);
      await ctx.abrirPagina(bridge, ctx.nomePagina);
      await ctx.esperar(bridge, "document.querySelector('.callout')", "o callout renderizar");

      // Entra em edição e escreve markdown com pontuação que já quebrou
      // serialização montada à mão (ciclo 064).
      await clicar(bridge, '.embed-md', "o embed de markdown");
      await ctx.esperar(bridge, "document.querySelector('.embed-md__input')", "o campo de edição abrir");
      await bridge.js(`(() => {
        const ta = document.querySelector('.embed-md__input');
        const set = Object.getOwnPropertyDescriptor(HTMLTextAreaElement.prototype, 'value').set;
        set.call(ta, "Editado: com dois pontos\\n\\n- item\\n");
        ta.dispatchEvent(new Event('input', { bubbles: true }));
        ta.blur();
        return true;
      })()`);
      await ctx.esperar(bridge, "!document.querySelector('.embed-md__input')", "sair da edição");
      await bridge.js(SALVAR);
      await PAUSA(800);

      const disco = ctx.ler();
      ctx.assert(disco.includes("Editado: com dois pontos"), `o corpo não foi pro disco:\n${disco}`);
      ctx.assert(disco.includes("- item"), "a lista do corpo se perdeu");
      ctx.assert(disco.includes('{{ type: "callout" }}'), "o wrapper do embed se perdeu");
    },
  },

  {
    nome: "cronograma: arrastar a barra grava a data nova (155)",
    async fn(bridge, ctx) {
      // Datas RELATIVAS a hoje, não fixas.
      //
      // O cenário nasceu com `2026-08-10`/`14` cravados, o que
      // funcionou até a janela do cronograma (ancorada em hoje) passar
      // dessas datas — daí a barra deixou de ser desenhada e o cenário
      // ficou vermelho sozinho, sem ninguém ter mexido no código.
      const dia = (offset) => {
        const d = new Date();
        d.setDate(d.getDate() + offset);
        return d.toISOString().slice(0, 10);
      };
      ctx.escrever(
        `---\ntitle: __uitest\n---\n{{ type: "timeline" }}\nscale: month\nitems:\n- title: Etapa\n  start: ${dia(2)}\n  end: ${dia(6)}\n{{ /timeline }}\n`,
      );
      await recarregar(bridge);
      await ctx.abrirPagina(bridge, ctx.nomePagina);
      await ctx.esperar(bridge, "document.querySelector('.timeline__bar-item')", "a barra aparecer");

      // Regressão do ciclo 155: o mouseup lia um handle de use_state
      // congelado e commitava sempre 0 dias.
      const antes = await bridge.js(`document.querySelector('.timeline__bar-item').getAttribute('style')`);
      // O mousedown só marca o estado; os listeners de mousemove/mouseup
      // são registrados no efeito da renderização seguinte. Por isso o
      // arraste vai em DUAS chamadas com pausa no meio — num bloco só,
      // os eventos chegariam antes dos listeners existirem (e o teste
      // acusaria uma regressão que não existe).
      await bridge.js(`(() => {
        const bar = document.querySelector('.timeline__bar-item');
        const r = bar.getBoundingClientRect();
        window.__uitestDrag = { x: Math.round(r.left + r.width / 2), y: Math.round(r.top + r.height / 2),
          dia: document.querySelector('.timeline__track').getBoundingClientRect().width / 35 };
        bar.dispatchEvent(new MouseEvent('mousedown', { bubbles: true, clientX: window.__uitestDrag.x, clientY: window.__uitestDrag.y }));
        return true;
      })()`);
      await PAUSA(300);
      await bridge.js(`(() => {
        const d = window.__uitestDrag;
        const destino = Math.round(d.x + d.dia * 7);
        window.dispatchEvent(new MouseEvent('mousemove', { bubbles: true, clientX: d.x, clientY: d.y }));
        window.dispatchEvent(new MouseEvent('mousemove', { bubbles: true, clientX: destino, clientY: d.y }));
        window.dispatchEvent(new MouseEvent('mouseup', { bubbles: true, clientX: destino, clientY: d.y }));
        return true;
      })()`);
      await PAUSA(700);
      const depois = await bridge.js(`document.querySelector('.timeline__bar-item').getAttribute('style')`);
      ctx.assert(antes !== depois, "a barra não se moveu — o arraste não commitou");

      await bridge.js(SALVAR);
      await PAUSA(800);
      const disco = ctx.ler();
      ctx.assert(!disco.includes("start: 2026-08-10"), `a data velha continua no disco:\n${disco}`);
    },
  },

  {
    nome: "Escape fecha só o popup, sem desselecionar a página (161)",
    async fn(bridge, ctx) {
      ctx.escrever('---\ntitle: __uitest\n---\n{{ type: "query" }}\nview: list\n{{ /query }}\n');
      await recarregar(bridge);
      await ctx.abrirPagina(bridge, ctx.nomePagina);
      await ctx.esperar(bridge, "document.querySelector('.query-embed__btn')", "a consulta renderizar");

      await bridge.js(`(() => { document.querySelector('.query-embed__btn').click(); return true; })()`);
      await ctx.esperar(bridge, "document.querySelector('.query-settings')", "o modal abrir");
      await bridge.js(`(() => {
        const alvo = document.querySelector('.query-settings__input');
        alvo.focus();
        alvo.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }));
        return true;
      })()`);
      await PAUSA(600);

      const estado = await bridge.js(`({
        modal: !!document.querySelector('.modal-overlay'),
        pagina: !!document.querySelector('.query-embed'),
        vazio: document.body.textContent.includes('Selecione uma página na sidebar'),
      })`);
      ctx.assertEq(estado.modal, false, "o modal devia ter fechado");
      ctx.assertEq(estado.pagina, true, "a página não podia ter sido desselecionada junto");
      ctx.assertEq(estado.vazio, false, "caiu no estado vazio");
    },
  },

  {
    nome: "toolbar do embed não cobre nenhum controle do embed (166)",
    async fn(bridge, ctx) {
      ctx.escrever(
        '---\ntitle: __uitest\n---\n{{ type: "timeline" }}\nscale: month\nitems: []\n{{ /timeline }}\n\ntexto\n\n{{ type: "gallery" }}\ncolumns: 3\nsize: md\nitems: []\n{{ /gallery }}\n',
      );
      await recarregar(bridge);
      await ctx.abrirPagina(bridge, ctx.nomePagina);
      await ctx.esperar(bridge, "document.querySelectorAll('.embed-hover-wrapper').length >= 2", "os embeds renderizarem");

      const colisoes = await bridge.js(`(() => {
        const out = [];
        for (const w of document.querySelectorAll('.embed-hover-wrapper')) {
          const tb = w.querySelector('.embed-hover-wrapper__toolbar');
          if (!tb) continue;
          const t = tb.getBoundingClientRect();
          for (const b of w.querySelectorAll('button,input,select,[tabindex="0"]')) {
            if (tb.contains(b)) continue;
            const r = b.getBoundingClientRect();
            if (r.width === 0) continue;
            if (!(r.right < t.left || r.left > t.right || r.bottom < t.top || r.top > t.bottom)) {
              out.push((b.textContent || '').trim().slice(0, 20) || b.title || b.className);
            }
          }
        }
        return out;
      })()`);
      ctx.assertEq(colisoes.length, 0, `a toolbar está cobrindo controle(s): ${colisoes.join(", ")}`);
    },
  },

  {
    nome: "teclado: entra no embed, anda pelos controles e volta pro texto (165)",
    async fn(bridge, ctx) {
      ctx.escrever(
        '---\ntitle: __uitest\n---\ntexto antes\n\n{{ type: "callout" }}\nvariant: info\ntitle: Nota\nbody: |\n  Corpo.\n{{ /callout }}\n',
      );
      await recarregar(bridge);
      await ctx.abrirPagina(bridge, ctx.nomePagina);
      await ctx.esperar(bridge, "document.querySelector('.callout')", "o callout renderizar");

      const tecla = (k, ctrl = false) => `(() => {
        document.querySelector('.app-root').dispatchEvent(
          new KeyboardEvent('keydown', { key: ${JSON.stringify(k)}, ctrlKey: ${ctrl}, bubbles: true }));
        return true;
      })()`;

      await bridge.js(`(() => { document.querySelector('.editor__wysiwyg')?.focus(); return true; })()`);
      await bridge.js(tecla(".", true));
      // Espera por CONDIÇÃO e não por relógio (a regra do ciclo 198).
      //
      // Este cenário falhou uma vez na suíte inteira e passou isolado —
      // era o `PAUSA(400)` apostando que a máquina é rápida o bastante.
      // Numa rodada carregada não era, e o erro saía como "Ctrl+. não
      // entrou no embed", acusando o app de um defeito que não tinha.
      await ctx.esperar(
        bridge,
        `document.activeElement?.getAttribute('data-nav-parent')?.startsWith('embed-')`,
        "o Ctrl+. entrar no embed",
      );
      const dentro = await bridge.js(`({
        item: document.activeElement?.getAttribute('data-nav-item'),
        grupo: document.activeElement?.getAttribute('data-nav-parent'),
        destaque: document.activeElement?.classList?.contains('nav-mode__item-active'),
      })`);
      ctx.assert(dentro.grupo?.startsWith("embed-"), `Ctrl+. não entrou no embed (veio ${JSON.stringify(dentro)})`);
      ctx.assert(dentro.destaque, "o item focado não recebeu o indicador visual");

      await bridge.js(tecla("ArrowDown"));
      await ctx.esperar(
        bridge,
        `document.activeElement?.getAttribute('data-nav-item') !== ${JSON.stringify(dentro.item)}`,
        "a seta andar pro próximo controle",
      );
      const depois = await bridge.js(`document.activeElement?.getAttribute('data-nav-item')`);
      ctx.assert(depois && depois !== dentro.item, "a seta não andou pro próximo controle");

      // Desde o ciclo 174, Escape sai do embed pro nível dos BLOCOS
      // (com o próprio embed destacado), não direto pro texto — quem
      // entrou pelo teclado continua no teclado, sem perder o lugar.
      await bridge.js(tecla("Escape"));
      await ctx.esperar(
        bridge,
        `document.activeElement?.getAttribute('data-nav-parent') === 'editor-blocos'`,
        "o Escape voltar pro nível dos blocos",
      );
      const saiu = await bridge.js(`({
        grupo: document.activeElement?.getAttribute('data-nav-parent'),
        embed: !!document.activeElement?.getAttribute('data-nav-group')?.startsWith('embed-'),
        pagina: !!document.querySelector('.callout'),
      })`);
      ctx.assertEq(saiu.grupo, "editor-blocos", "Escape devia voltar pro nível dos blocos");
      ctx.assertEq(saiu.embed, true, "o embed de onde saímos devia ficar destacado");
      ctx.assertEq(saiu.pagina, true, "a página não podia fechar");
    },
  },

  {
    nome: "página aberta recarrega quando o arquivo muda no disco (173)",
    async fn(bridge, ctx) {
      ctx.escrever("---\ntitle: __uitest\n---\n\nconteudo original\n");
      await recarregar(bridge);
      await ctx.abrirPagina(bridge, ctx.nomePagina);
      await ctx.esperar(bridge, "document.body.textContent.includes('conteudo original')", "o conteúdo aparecer");

      // Simula o que o `anotadinho-cli` (ou um agente) faz por fora.
      ctx.escrever("---\ntitle: __uitest\n---\n\nescrito por fora\n");
      await ctx.esperar(
        bridge,
        "document.body.textContent.includes('escrito por fora')",
        "a página recarregar sozinha",
        15000,
      );
    },
  },
];

// ── ciclo 174: navegação por blocos ──────────────────────────────────

cenarios.push({
  nome: "blocos: setas andam pelo conteúdo, Enter edita texto e entra no embed (174)",
  async fn(bridge, ctx) {
    ctx.escrever(
      '---\ntitle: __uitest\n---\n# Titulo\n\nParagrafo um.\n\n{{ type: "callout" }}\nvariant: info\ntitle: Nota\nbody: |\n  Corpo.\n{{ /callout }}\n\nParagrafo dois.\n',
    );
    await recarregar(bridge);
    await ctx.abrirPagina(bridge, ctx.nomePagina);
    await ctx.esperar(bridge, "document.querySelector('.callout')", "a página renderizar");

    const blocos = await bridge.js(
      `[...document.querySelectorAll('[data-nav-parent="editor-blocos"]')].map(e => e.tagName.toLowerCase())`,
    );
    ctx.assert(blocos.length >= 4, `esperava título, 2 parágrafos e o embed como blocos; veio ${blocos.join(", ")}`);

    const tecla = (k, ctrl = false) => `(() => {
      document.querySelector('.app-root').dispatchEvent(
        new KeyboardEvent('keydown', { key: ${JSON.stringify(k)}, ctrlKey: ${ctrl}, bubbles: true }));
      return true;
    })()`;

    // Entra no nível de blocos pelo Escape a partir do texto.
    await bridge.js(`(() => {
      const el = document.querySelector('.editor__bloco[contenteditable="true"]');
      el.focus();
      const r = document.createRange(); r.selectNodeContents(el); r.collapse(true);
      const s = getSelection(); s.removeAllRanges(); s.addRange(r);
      el.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }));
      return true;
    })()`);
    await PAUSA(500);
    const noBloco = await bridge.js(`({
      destacado: !!document.querySelector('.nav-mode__item-active'),
      item: document.activeElement?.getAttribute('data-nav-item'),
      pagina: !!document.querySelector('.callout'),
    })`);
    ctx.assert(noBloco.destacado, "Escape no texto devia destacar o bloco (e não fechar a página)");
    ctx.assertEq(noBloco.pagina, true, "a página não podia ser desselecionada");

    // Anda até o embed e entra nele.
    let achouEmbed = false;
    for (let i = 0; i < 6 && !achouEmbed; i++) {
      await bridge.js(tecla("ArrowDown"));
      await PAUSA(200);
      achouEmbed = await bridge.js(
        `!!document.activeElement?.getAttribute('data-nav-group')?.startsWith('embed-')`,
      );
    }
    ctx.assert(achouEmbed, "as setas não chegaram no bloco do embed");

    await bridge.js(tecla("Enter"));
    await PAUSA(400);
    const dentro = await bridge.js(`document.activeElement?.getAttribute('data-nav-parent')`);
    ctx.assert(dentro?.startsWith("embed-"), `Enter devia descer pros controles do embed (veio ${dentro})`);

    // Escape volta pro nível de blocos, com o embed destacado.
    await bridge.js(tecla("Escape"));
    await PAUSA(400);
    const voltou = await bridge.js(`document.activeElement?.getAttribute('data-nav-parent')`);
    ctx.assertEq(voltou, "editor-blocos", "Escape devia voltar pro nível dos blocos");
  },
});

// ── ciclo 226: imagens persistidas e personalizáveis ───────────────

const PNG_IMAGEM_226 = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNkYPhfDwAChwGA60e6kgAAAABJRU5ErkJggg==";
const ARQUIVO_226 = (nome, tipo = "image/png") => `(() => { const bin=atob(${JSON.stringify(PNG_IMAGEM_226)}); const b=new Uint8Array(bin.length); for(let i=0;i<bin.length;i++)b[i]=bin.charCodeAt(i); return new File([b], ${JSON.stringify(nome)}, {type:${JSON.stringify(tipo)}}); })()`;

cenarios.push({
  nome: "imagens: drop múltiplo abre modal, personaliza e persiste sem blob (226)",
  async fn(bridge, ctx) {
    const fs = await import("node:fs");
    ctx.escrever("---\ntitle: __uitest\n---\ntexto\n");
    await recarregar(bridge); await ctx.abrirPagina(bridge, ctx.nomePagina);
    const antes = fs.existsSync(`${ctx.vault}/assets`) ? fs.readdirSync(`${ctx.vault}/assets`) : [];
    await bridge.js(`(() => { const alvo=document.querySelector('.editor__bloco'); alvo.focus(); const r=document.createRange();r.selectNodeContents(alvo);r.collapse(false);getSelection().removeAllRanges();getSelection().addRange(r); const dt=new DataTransfer();dt.items.add((${ARQUIVO_226("primeira.png")}));dt.items.add((${ARQUIVO_226("segunda.png")})); alvo.dispatchEvent(new DragEvent('dragover',{bubbles:true,cancelable:true,dataTransfer:dt})); alvo.dispatchEvent(new DragEvent('drop',{bubbles:true,cancelable:true,dataTransfer:dt})); return true;})()`);
    await ctx.esperar(bridge, "document.querySelectorAll('.image-modal__item').length===2", "o modal receber as duas imagens");
    // A ordem do arrasto tem que sobreviver até o modal: personalizar a
    // primeira e ver os campos irem parar na segunda seria pior do que
    // não personalizar.
    ctx.assertEq(
      await bridge.js("[...document.querySelectorAll('.image-modal__item strong')].map(e=>e.textContent).join(',')"),
      "primeira.png,segunda.png",
      "a ordem do lote não foi preservada",
    );
    for (const [indice, valor] of [
      [0, "Alt escolhido"],
      [1, "Legenda escolhida"],
      [3, "320"],
    ]) {
      await bridge.js(`(() => { const input=document.querySelectorAll('.image-modal__item')[0].querySelectorAll('input')[${indice}]; const set=Object.getOwnPropertyDescriptor(HTMLInputElement.prototype,'value').set;set.call(input,${JSON.stringify(valor)});input.dispatchEvent(new InputEvent('input',{bubbles:true}));return true;})()`);
      await PAUSA(100);
    }
    await bridge.js(`(() => { const s=document.querySelector('.image-modal__item:first-child select');s.value='center';s.dispatchEvent(new Event('change',{bubbles:true}));return true;})()`);
    await PAUSA(100);
    await bridge.js(`([...document.querySelectorAll('.modal__actions button')].find(b=>b.textContent.includes('Inserir')).click(), true)`);
    await ctx.esperar(bridge, "document.querySelectorAll('.editor figure.inserted-image').length===2", "as imagens serem inseridas");
    await bridge.js(SALVAR); await PAUSA(900);
    let novos = [];
    try {
      const depois = fs.readdirSync(`${ctx.vault}/assets`); novos = depois.filter(f => !antes.includes(f));
      ctx.assertEq(novos.length, 2, "cada imagem deve criar um asset novo");
      const md = ctx.ler() || "";
      ctx.assert(md.includes('<figure class="inserted-image inserted-image--center">'), `alinhamento não persistiu:\n${md}`);
      ctx.assert(md.includes('alt="Alt escolhido"') && md.includes('<figcaption>Legenda escolhida</figcaption>') && md.includes('width="320"'), `campos não persistiram:\n${md}`);
      ctx.assert(!md.includes('blob:'), `blob persistido:\n${md}`);
      await recarregar(bridge); await ctx.abrirPagina(bridge, ctx.nomePagina);
      await ctx.esperar(bridge, "document.querySelectorAll('.editor figure.inserted-image img').length===2", "as imagens reabrirem");
    } finally { novos.forEach(f => fs.rmSync(`${ctx.vault}/assets/${f}`, {force:true})); }
  },
});

cenarios.push({
  nome: "imagens: drop não-imagem e paste de texto não alteram o editor (226)",
  async fn(bridge, ctx) {
    ctx.escrever("---\ntitle: __uitest\n---\ntexto\n"); await recarregar(bridge); await ctx.abrirPagina(bridge, ctx.nomePagina);
    // Espera o BLOCO, não só a página: `abrirPagina` volta quando a
    // aba abriu, e o editor ainda está renderizando. Tocar no que
    // não existe estoura em `alvo.focus` — a mesma corrida do ciclo
    // 277, numa forma que a varredura de lá não pegava, porque o
    // `querySelector` e o uso estão em instruções diferentes.
    await ctx.esperar(bridge, "document.querySelector('.editor__bloco')", "o bloco do editor");
    const result = await bridge.js(`(() => { const alvo=document.querySelector('.editor__bloco'); const dt=new DataTransfer();dt.items.add(new File(['abc'],'x.txt',{type:'text/plain'}));alvo.dispatchEvent(new DragEvent('drop',{bubbles:true,cancelable:true,dataTransfer:dt})); const texto=new DataTransfer();texto.setData('text/plain','normal');const ev=new ClipboardEvent('paste',{bubbles:true,cancelable:true,clipboardData:texto});alvo.dispatchEvent(ev);return {modal:!!document.querySelector('.image-modal'),cancelado:ev.defaultPrevented};})()`);
    ctx.assertEq(result.modal, false, "arquivo não-imagem abriu o modal"); ctx.assertEq(result.cancelado, false, "paste de texto foi interceptado");
  },
});

cenarios.push({
  nome: "imagens: paste grava direto e undo remove a referência (226)",
  async fn(bridge, ctx) {
    const fs = await import("node:fs"); ctx.escrever("---\ntitle: __uitest\n---\ntexto\n"); await recarregar(bridge); await ctx.abrirPagina(bridge, ctx.nomePagina);
    // Espera o BLOCO, não só a página: `abrirPagina` volta quando a
    // aba abriu, e o editor ainda está renderizando. Tocar no que
    // não existe estoura em `alvo.focus` — a mesma corrida do ciclo
    // 277, numa forma que a varredura de lá não pegava, porque o
    // `querySelector` e o uso estão em instruções diferentes.
    await ctx.esperar(bridge, "document.querySelector('.editor__bloco')", "o bloco do editor");
    const antes = fs.existsSync(`${ctx.vault}/assets`) ? fs.readdirSync(`${ctx.vault}/assets`) : [];
    await bridge.js(`(() => {const alvo=document.querySelector('.editor__bloco');alvo.focus();const r=document.createRange();r.selectNodeContents(alvo);r.collapse(false);getSelection().removeAllRanges();getSelection().addRange(r);const dt=new DataTransfer();dt.items.add((${ARQUIVO_226("colada.png")}));alvo.dispatchEvent(new ClipboardEvent('paste',{bubbles:true,cancelable:true,clipboardData:dt}));return true;})()`);
    await ctx.esperar(bridge, "document.querySelector('.editor figure.inserted-image')", "o paste inserir diretamente");
    await bridge.js(`document.querySelector('.editor__bloco').dispatchEvent(new KeyboardEvent('keydown',{key:'z',ctrlKey:true,bubbles:true,cancelable:true}));true`); await PAUSA(500);
    ctx.assertEq(await bridge.js("!!document.querySelector('.editor figure.inserted-image')"), false, "undo não removeu a inserção");
    const depois = fs.readdirSync(`${ctx.vault}/assets`); depois.filter(f=>!antes.includes(f)).forEach(f=>fs.rmSync(`${ctx.vault}/assets/${f}`,{force:true}));
  },
});

cenarios.push({
  nome: "imagens: cancelar o modal não grava asset nem toca no editor (226)",
  async fn(bridge, ctx) {
    const fs = await import("node:fs");
    ctx.escrever("---\ntitle: __uitest\n---\ntexto\n");
    await recarregar(bridge); await ctx.abrirPagina(bridge, ctx.nomePagina);
    // Espera o BLOCO, não só a página: `abrirPagina` volta quando a
    // aba abriu, e o editor ainda está renderizando. Tocar no que
    // não existe estoura em `alvo.focus` — a mesma corrida do ciclo
    // 277, numa forma que a varredura de lá não pegava, porque o
    // `querySelector` e o uso estão em instruções diferentes.
    await ctx.esperar(bridge, "document.querySelector('.editor__bloco')", "o bloco do editor");
    await ctx.esperar(bridge, "document.querySelector('.editor__bloco')", "o bloco");
    const antes = fs.existsSync(`${ctx.vault}/assets`) ? fs.readdirSync(`${ctx.vault}/assets`) : [];
    await bridge.js(`(() => { const alvo=document.querySelector('.editor__bloco'); alvo.focus(); const r=document.createRange();r.selectNodeContents(alvo);r.collapse(false);getSelection().removeAllRanges();getSelection().addRange(r); const dt=new DataTransfer();dt.items.add((${ARQUIVO_226("descartada.png")})); alvo.dispatchEvent(new DragEvent('drop',{bubbles:true,cancelable:true,dataTransfer:dt})); return true;})()`);
    await ctx.esperar(bridge, "document.querySelectorAll('.image-modal__item').length===1", "o modal abrir");
    await bridge.js(`([...document.querySelectorAll('.modal__actions button')].find(b=>b.textContent.includes('Cancelar')).click(), true)`);
    await ctx.esperar(bridge, "!document.querySelector('.image-modal')", "o modal fechar");
    // O asset só nasce ao confirmar: desistir não pode deixar lixo em
    // `assets/`, senão cada arrasto arrependido vira arquivo órfão.
    const depois = fs.existsSync(`${ctx.vault}/assets`) ? fs.readdirSync(`${ctx.vault}/assets`) : [];
    ctx.assertEq(depois.filter(f => !antes.includes(f)).length, 0, "cancelar gravou asset");
    ctx.assertEq(await bridge.js("!!document.querySelector('.editor figure.inserted-image')"), false, "cancelar inseriu imagem");
  },
});

cenarios.push({
  nome: "imagens: arquivo que mente o tipo é recusado e nada é inserido (226)",
  async fn(bridge, ctx) {
    const fs = await import("node:fs");
    ctx.escrever("---\ntitle: __uitest\n---\ntexto\n");
    await recarregar(bridge); await ctx.abrirPagina(bridge, ctx.nomePagina);
    // Espera o BLOCO, não só a página: `abrirPagina` volta quando a
    // aba abriu, e o editor ainda está renderizando. Tocar no que
    // não existe estoura em `alvo.focus` — a mesma corrida do ciclo
    // 277, numa forma que a varredura de lá não pegava, porque o
    // `querySelector` e o uso estão em instruções diferentes.
    await ctx.esperar(bridge, "document.querySelector('.editor__bloco')", "o bloco do editor");
    const antes = fs.existsSync(`${ctx.vault}/assets`) ? fs.readdirSync(`${ctx.vault}/assets`) : [];
    // Diz `image/png` no nome e no tipo, mas o conteúdo não é PNG. Quem
    // decide é o byte mágico no backend, não a extensão — é o que impede
    // um arquivo qualquer de entrar em `assets/` com cara de imagem.
    await bridge.js(`(() => { const alvo=document.querySelector('.editor__bloco'); alvo.focus(); const r=document.createRange();r.selectNodeContents(alvo);r.collapse(false);getSelection().removeAllRanges();getSelection().addRange(r); const dt=new DataTransfer();dt.items.add(new File(['isto nao e um png'],'mentirosa.png',{type:'image/png'})); alvo.dispatchEvent(new DragEvent('drop',{bubbles:true,cancelable:true,dataTransfer:dt})); return true;})()`);
    await ctx.esperar(bridge, "document.querySelectorAll('.image-modal__item').length===1", "o modal abrir");
    await bridge.js(`([...document.querySelectorAll('.modal__actions button')].find(b=>b.textContent.includes('Inserir')).click(), true)`);
    await ctx.esperar(bridge, "!!document.querySelector('.image-modal__error')", "o erro aparecer no modal");
    ctx.assertEq(await bridge.js("!!document.querySelector('.editor figure.inserted-image')"), false, "imagem inválida foi inserida");
    const depois = fs.existsSync(`${ctx.vault}/assets`) ? fs.readdirSync(`${ctx.vault}/assets`) : [];
    ctx.assertEq(depois.filter(f => !antes.includes(f)).length, 0, "imagem inválida virou asset");
    await bridge.js(`([...document.querySelectorAll('.modal__actions button')].find(b=>b.textContent.includes('Cancelar')).click(), true)`);
  },
});

// ── ciclo 234: barra flutuante de formatação ─────────────────────────

// Seleciona um trecho do primeiro bloco por índice de CARACTERE, sem
// supor a estrutura: depois de marcar algo, o primeiro filho do bloco
// deixa de ser um nó de texto e passa a ser o `<strong>`.
const SELECIONAR = (de, ate) => `(() => {
  const bloco = document.querySelector('.editor__bloco');
  const textos = [];
  (function andar(no) {
    if (no.nodeType === Node.TEXT_NODE) { textos.push(no); return; }
    for (const f of no.childNodes) andar(f);
  })(bloco);
  const r = document.createRange();
  let pos = 0, comecou = false;
  for (const t of textos) {
    const fim = pos + t.length;
    if (!comecou && ${de} >= pos && ${de} <= fim) { r.setStart(t, ${de} - pos); comecou = true; }
    if (comecou && ${ate} >= pos && ${ate} <= fim) { r.setEnd(t, ${ate} - pos); break; }
    pos = fim;
  }
  const s = getSelection();
  s.removeAllRanges();
  s.addRange(r);
  // Sem disparar selectionchange na mão: quem tem que acordar a barra
  // é o evento NATIVO, o único que existe quando a pessoa seleciona
  // com o mouse.
  return true;
})()`;

const CLICAR_MARCA = (titulo) => `(() => {
  const b = [...document.querySelectorAll('.selecao-barra__botao')]
    .find(x => x.title === ${JSON.stringify(titulo)});
  if (!b) return false;
  b.dispatchEvent(new MouseEvent('click', { bubbles: true, cancelable: true }));
  return true;
})()`;

cenarios.push({
  nome: "formatação: a barra só aparece com texto selecionado no editor (234)",
  async fn(bridge, ctx) {
    ctx.escrever("---\ntitle: __uitest\n---\ntexto para marcar\n");
    await recarregar(bridge);
    await ctx.abrirPagina(bridge, ctx.nomePagina);
    await ctx.esperar(bridge, "document.querySelector('.editor__bloco')", "o bloco");

    ctx.assertEq(await bridge.js("!!document.querySelector('.selecao-barra')"), false, "a barra nasce visível");
    await bridge.js(SELECIONAR(0, 5));
    await ctx.esperar(bridge, "document.querySelector('.selecao-barra')", "a barra aparecer");

    // Some quando a seleção esvazia — barra pendurada sem seleção
    // aplicaria marca em lugar nenhum.
    await bridge.js("getSelection().removeAllRanges(); document.dispatchEvent(new Event('selectionchange')); true");
    await ctx.esperar(bridge, "!document.querySelector('.selecao-barra')", "a barra sumir");
  },
});

cenarios.push({
  nome: "formatação: negrito pela barra sobrevive ao salvar (234)",
  async fn(bridge, ctx) {
    ctx.escrever("---\ntitle: __uitest\n---\ntexto para marcar\n");
    await recarregar(bridge);
    await ctx.abrirPagina(bridge, ctx.nomePagina);
    await ctx.esperar(bridge, "document.querySelector('.editor__bloco')", "o bloco");

    await bridge.js(SELECIONAR(0, 5));
    await ctx.esperar(bridge, "document.querySelector('.selecao-barra')", "a barra");
    ctx.assertEq(await bridge.js(CLICAR_MARCA("Negrito")), true, "não achei o botão de negrito");
    await PAUSA(400);
    ctx.assertEq(await bridge.js("!!document.querySelector('.editor__bloco strong')"), true, "não virou negrito no DOM");

    // O que interessa é o ARQUIVO: marca que o html_to_md não sabe
    // devolver some sozinha no autosave, três segundos depois.
    await bridge.js(SALVAR);
    await PAUSA(900);
    const md = ctx.ler() || "";
    ctx.assert(md.includes("**texto**"), `o negrito não chegou ao arquivo:\n${md}`);
    ctx.assert(md.includes("para marcar"), `o resto do texto se perdeu:\n${md}`);
  },
});

cenarios.push({
  nome: "formatação: clicar de novo na mesma marca tira ela (234)",
  async fn(bridge, ctx) {
    ctx.escrever("---\ntitle: __uitest\n---\ntexto para marcar\n");
    await recarregar(bridge);
    await ctx.abrirPagina(bridge, ctx.nomePagina);
    await ctx.esperar(bridge, "document.querySelector('.editor__bloco')", "o bloco");

    await bridge.js(SELECIONAR(0, 5));
    await ctx.esperar(bridge, "document.querySelector('.selecao-barra')", "a barra");
    await bridge.js(CLICAR_MARCA("Itálico"));
    await PAUSA(400);
    ctx.assertEq(await bridge.js("!!document.querySelector('.editor__bloco em')"), true, "não virou itálico");

    await bridge.js(CLICAR_MARCA("Itálico"));
    await PAUSA(400);
    ctx.assertEq(await bridge.js("!!document.querySelector('.editor__bloco em')"), false, "a marca não saiu");

    await bridge.js(SALVAR);
    await PAUSA(900);
    const md = ctx.ler() || "";
    ctx.assert(!md.includes("*texto*"), `o itálico ficou no arquivo:\n${md}`);
    ctx.assert(md.includes("texto para marcar"), `o texto se perdeu:\n${md}`);
  },
});

// ── ciclo 235: cor, realce e faxina do HTML ──────────────────────────

const ABRIR_CORES = `(() => {
  const b = [...document.querySelectorAll('.selecao-barra__botao')].find(x => x.title === 'Cor e realce');
  if (!b) return false;
  b.dispatchEvent(new MouseEvent('click', { bubbles: true, cancelable: true }));
  return true;
})()`;

const PINTAR = (classe) => `(() => {
  const b = [...document.querySelectorAll('.selecao-barra__amostra')]
    .find(x => x.className.includes(${JSON.stringify(classe)}));
  if (!b) return false;
  b.dispatchEvent(new MouseEvent('click', { bubbles: true, cancelable: true }));
  return true;
})()`;

cenarios.push({
  nome: "formatação: a barra aparece também em página COM embed (234)",
  async fn(bridge, ctx) {
    // Numa página com embed o editor não tem raiz única: cada segmento
    // de markdown é seu próprio `.editor__wysiwyg`. A primeira versão da
    // barra pedia a raiz, e por isso não aparecia em NENHUMA página com
    // embed — que é onde mora quase todo conteúdo do vault.
    ctx.escrever(
      "---\ntitle: __uitest\n---\ntexto antes do embed\n\n" +
        '{{ type: "fluxo" }}\nartefato: spec\netapa: rascunho\n{{ /fluxo }}\n\n' +
        "texto depois\n",
    );
    await recarregar(bridge);
    await ctx.abrirPagina(bridge, ctx.nomePagina);
    await ctx.esperar(bridge, "document.querySelector('.fluxo')", "o embed");
    await ctx.esperar(bridge, "document.querySelector('.editor__bloco')", "o bloco");

    await bridge.js(SELECIONAR(0, 5));
    await ctx.esperar(bridge, "document.querySelector('.selecao-barra')", "a barra na página com embed");
    ctx.assertEq(await bridge.js(CLICAR_MARCA("Negrito")), true, "não achei o botão");
    await PAUSA(400);
    await bridge.js(SALVAR);
    await PAUSA(900);
    const md = ctx.ler() || "";
    ctx.assert(md.includes("**texto**"), `o negrito não chegou ao arquivo:\n${md}`);
    // E o embed continua inteiro: marcar texto num segmento não pode
    // mexer no segmento vizinho.
    ctx.assert(md.includes('{{ type: "fluxo" }}') && md.includes("etapa: rascunho"),
      `o embed foi danificado:\n${md}`);
  },
});

cenarios.push({
  nome: "cor: pintar pela paleta chega ao arquivo como classe do tema (235)",
  async fn(bridge, ctx) {
    ctx.escrever("---\ntitle: __uitest\n---\ntexto para pintar\n");
    await recarregar(bridge);
    await ctx.abrirPagina(bridge, ctx.nomePagina);
    await ctx.esperar(bridge, "document.querySelector('.editor__bloco')", "o bloco");

    await bridge.js(SELECIONAR(0, 5));
    await ctx.esperar(bridge, "document.querySelector('.selecao-barra')", "a barra");
    await bridge.js(ABRIR_CORES);
    await ctx.esperar(bridge, "document.querySelector('.selecao-barra__paleta')", "a paleta");
    ctx.assertEq(await bridge.js(PINTAR("cor--ambar")), true, "não achei a amostra");
    await PAUSA(400);

    await bridge.js(SALVAR);
    await PAUSA(900);
    const md = ctx.ler() || "";
    // Classe do tema, não hex: a cor escolhida no escuro tem que
    // continuar legível no claro.
    ctx.assert(md.includes('<span class="cor--ambar">texto</span>'), `a cor não chegou ao arquivo:\n${md}`);
    ctx.assert(md.includes("para pintar"), `o resto se perdeu:\n${md}`);

    // E sobrevive a reabrir + editar, que é onde ela morria antes: o
    // `<span>` caía no braço genérico do html_to_md e virava texto puro.
    await recarregar(bridge);
    await ctx.abrirPagina(bridge, ctx.nomePagina);
    await ctx.esperar(bridge, "document.querySelector('.editor__bloco .cor--ambar')", "a cor reabrir");
    await bridge.js(SALVAR);
    await PAUSA(900);
    ctx.assert((ctx.ler() || "").includes('cor--ambar'), "a cor sumiu no segundo salvamento");
  },
});

cenarios.push({
  nome: "cor: realce é independente da cor da letra (235)",
  async fn(bridge, ctx) {
    ctx.escrever("---\ntitle: __uitest\n---\ntexto para pintar\n");
    await recarregar(bridge);
    await ctx.abrirPagina(bridge, ctx.nomePagina);
    await ctx.esperar(bridge, "document.querySelector('.editor__bloco')", "o bloco");

    await bridge.js(SELECIONAR(0, 5));
    await ctx.esperar(bridge, "document.querySelector('.selecao-barra')", "a barra");
    await bridge.js(ABRIR_CORES);
    await ctx.esperar(bridge, "document.querySelector('.selecao-barra__paleta')", "a paleta");
    // A paleta continua aberta depois de pintar — reabrir aqui a
    // fecharia, e o segundo clique cairia no vazio.
    ctx.assertEq(await bridge.js(PINTAR("cor--azul")), true, "não achei a cor de texto");
    await PAUSA(300);
    ctx.assertEq(await bridge.js(PINTAR("fundo--ambar")), true, "não achei o realce");
    await PAUSA(400);

    await bridge.js(SALVAR);
    await PAUSA(900);
    const md = ctx.ler() || "";
    // Pintar o fundo não pode apagar a cor da letra, e nem aninhar um
    // span dentro do outro a cada clique.
    ctx.assert(md.includes("cor--azul") && md.includes("fundo--ambar"), `perdeu uma das duas:\n${md}`);
    ctx.assertEq((md.match(/<span/g) || []).length, 1, `aninhou spans:\n${md}`);
  },
});

cenarios.push({
  nome: "html: script numa página não chega ao DOM, e a checklist continua (235)",
  async fn(bridge, ctx) {
    // Um `.md` do vault pode vir de git, de sincronização ou de um
    // agente: é conteúdo de terceiros.
    ctx.escrever(
      "---\ntitle: __uitest\n---\n" +
        "antes\n\n" +
        '<script>window.__invadiu = true;</script>\n\n' +
        '<img src="x.png" onerror="window.__invadiu = true;">\n\n' +
        "- [ ] uma tarefa\n- [x] outra\n",
    );
    await recarregar(bridge);
    await ctx.abrirPagina(bridge, ctx.nomePagina);
    await ctx.esperar(bridge, "document.querySelector('.editor__bloco')", "o bloco");
    await PAUSA(600);

    ctx.assertEq(await bridge.js("!!window.__invadiu"), false, "o script rodou");
    ctx.assertEq(await bridge.js("!!document.querySelector('.editor script')"), false, "o script entrou no DOM");
    ctx.assertEq(
      await bridge.js(`[...document.querySelectorAll('.editor img')].some(i => i.getAttribute('onerror'))`),
      false,
      "o onerror sobreviveu",
    );
    // E a faxina não pode comer conteúdo legítimo: a caixinha da
    // checklist é um <input type=checkbox>.
    ctx.assert(
      await bridge.js(`document.querySelectorAll('.editor input[type=checkbox]').length >= 2`),
      "a faxina comeu as caixinhas da checklist",
    );
  },
});

// ── ciclo 240: a barra continua servindo depois de cada clique ───────

cenarios.push({
  nome: "formatação: reselecionar e clicar de novo TIRA a marca, não aninha (240)",
  async fn(bridge, ctx) {
    ctx.escrever("---\ntitle: __uitest\n---\ntexto para marcar\n");
    await recarregar(bridge);
    await ctx.abrirPagina(bridge, ctx.nomePagina);
    await ctx.esperar(bridge, "document.querySelector('.editor__bloco')", "o bloco");

    await bridge.js(SELECIONAR(0, 5));
    await ctx.esperar(bridge, "document.querySelector('.selecao-barra')", "a barra");
    await bridge.js(CLICAR_MARCA("Negrito"));
    await PAUSA(400);

    // Desfaz a seleção e seleciona de novo — é o gesto real: a pessoa
    // marca, clica fora, muda de ideia e volta.
    await bridge.js("getSelection().removeAllRanges(); true");
    await ctx.esperar(bridge, "!document.querySelector('.selecao-barra')", "a barra sumir");
    await bridge.js(SELECIONAR(0, 5));
    await ctx.esperar(bridge, "document.querySelector('.selecao-barra')", "a barra voltar");
    await bridge.js(CLICAR_MARCA("Negrito"));
    await PAUSA(400);

    // Reselecionar arrastando faz o range começar FORA do <strong>, e a
    // busca pelo ancestral comum não achava a marca: o clique aninhava
    // outra, e depois não saía mais.
    ctx.assertEq(await bridge.js("document.querySelectorAll('.editor__bloco strong').length"), 0,
      "a marca não saiu na segunda passagem");
    await bridge.js(SALVAR);
    await PAUSA(900);
    const md = ctx.ler() || "";
    ctx.assert(!md.includes("**"), `sobrou marca no arquivo:\n${md}`);
    ctx.assert(md.includes("texto para marcar"), `o texto se perdeu:\n${md}`);
  },
});

cenarios.push({
  nome: "formatação: a seleção sobrevive a aplicar e a tirar (240)",
  async fn(bridge, ctx) {
    ctx.escrever("---\ntitle: __uitest\n---\ntexto para marcar\n");
    await recarregar(bridge);
    await ctx.abrirPagina(bridge, ctx.nomePagina);
    await ctx.esperar(bridge, "document.querySelector('.editor__bloco')", "o bloco");

    await bridge.js(SELECIONAR(0, 5));
    await ctx.esperar(bridge, "document.querySelector('.selecao-barra')", "a barra");

    // Quem marcou uma palavra costuma querer marcar outra coisa nela em
    // seguida. Perder a seleção obriga a selecionar de novo a cada clique.
    await bridge.js(CLICAR_MARCA("Negrito"));
    await PAUSA(400);
    ctx.assertEq(await bridge.js("getSelection().toString()"), "texto", "a seleção se perdeu ao aplicar");

    await bridge.js(CLICAR_MARCA("Itálico"));
    await PAUSA(400);
    ctx.assertEq(await bridge.js("getSelection().toString()"), "texto", "a seleção se perdeu na segunda marca");

    await bridge.js(CLICAR_MARCA("Negrito"));
    await PAUSA(400);
    ctx.assertEq(await bridge.js("getSelection().toString()"), "texto", "a seleção se perdeu ao TIRAR");
    ctx.assertEq(await bridge.js("!!document.querySelector('.selecao-barra')"), true, "a barra sumiu");

    await bridge.js(SALVAR);
    await PAUSA(900);
    const md = ctx.ler() || "";
    ctx.assert(md.includes("*texto*") && !md.includes("**texto**"),
      `devia ter sobrado só o itálico:\n${md}`);
  },
});

cenarios.push({
  nome: "formatação: a paleta de cor não reaparece aberta na seleção seguinte (240)",
  async fn(bridge, ctx) {
    ctx.escrever("---\ntitle: __uitest\n---\ntexto para marcar\n");
    await recarregar(bridge);
    await ctx.abrirPagina(bridge, ctx.nomePagina);
    await ctx.esperar(bridge, "document.querySelector('.editor__bloco')", "o bloco");

    await bridge.js(SELECIONAR(0, 5));
    await ctx.esperar(bridge, "document.querySelector('.selecao-barra')", "a barra");
    await bridge.js(ABRIR_CORES);
    await ctx.esperar(bridge, "document.querySelector('.selecao-barra__paleta')", "a paleta");

    await bridge.js("getSelection().removeAllRanges(); true");
    await ctx.esperar(bridge, "!document.querySelector('.selecao-barra')", "a barra sumir");
    await bridge.js(SELECIONAR(6, 10));
    await ctx.esperar(bridge, "document.querySelector('.selecao-barra')", "a barra voltar");

    // Uma paleta aberta por cima do texto, de uma interação que a pessoa
    // nem lembra, atrapalha em vez de ajudar.
    ctx.assertEq(await bridge.js("!!document.querySelector('.selecao-barra__paleta')"), false,
      "a paleta voltou aberta");
  },
});

cenarios.push({
  nome: "imagens: a inserida aparece na hora, sem precisar recarregar (242)",
  async fn(bridge, ctx) {
    const fs = await import("node:fs");
    ctx.escrever("---\ntitle: __uitest\n---\ntexto\n");
    await recarregar(bridge); await ctx.abrirPagina(bridge, ctx.nomePagina);
    await ctx.esperar(bridge, "document.querySelector('.editor__bloco')", "o bloco");
    const antes = fs.existsSync(`${ctx.vault}/assets`) ? fs.readdirSync(`${ctx.vault}/assets`) : [];
    let novos = [];
    try {
      await bridge.js(`(() => { const alvo=document.querySelector('.editor__bloco'); alvo.focus(); const r=document.createRange();r.selectNodeContents(alvo);r.collapse(false);getSelection().removeAllRanges();getSelection().addRange(r); const dt=new DataTransfer();dt.items.add((${ARQUIVO_226("agora.png")})); alvo.dispatchEvent(new DragEvent('drop',{bubbles:true,cancelable:true,dataTransfer:dt})); return true;})()`);
      await ctx.esperar(bridge, "document.querySelectorAll('.image-modal__item').length===1", "o modal");
      await bridge.js(`([...document.querySelectorAll('.modal__actions button')].find(b=>b.textContent.includes('Inserir')).click(), true)`);
      await ctx.esperar(bridge, "document.querySelector('.editor figure.inserted-image img')", "a imagem entrar");

      // O `src` inserido é relativo (`assets/x.png`) e o webview não
      // resolve isso: a imagem ficava em branco até alguém recarregar.
      await ctx.esperar(
        bridge,
        "document.querySelector('.editor figure.inserted-image img').src.startsWith('data:')",
        "a imagem ser resolvida na hora",
      );
      // E o caminho relativo continua guardado, senão o markdown levaria
      // a data URL inteira para o arquivo.
      ctx.assert(
        (await bridge.js("document.querySelector('.editor figure.inserted-image img').getAttribute('data-asset-src')") || "").startsWith("assets/"),
        "perdeu o caminho relativo do asset",
      );

      await bridge.js(SALVAR); await PAUSA(900);
      const md = ctx.ler() || "";
      ctx.assert(!md.includes("data:image"), `a data URL vazou pro arquivo:\n${md.slice(0, 300)}`);
      ctx.assert(md.includes('src="assets/'), `o caminho do asset não foi gravado:\n${md}`);
      novos = fs.readdirSync(`${ctx.vault}/assets`).filter(f => !antes.includes(f));
    } finally {
      novos.forEach(f => fs.rmSync(`${ctx.vault}/assets/${f}`, { force: true }));
    }
  },
});

cenarios.push({
  nome: "offline: nada de script ou estilo vem da internet (243)",
  async fn(bridge, ctx) {
    // Um app de notas locais que precisa de conexão pra desenhar um
    // diagrama não é local. E script de terceiro entrando na janela a
    // cada abertura é superfície que não se controla.
    const externos = await bridge.js(`(() => {
      const url = (e) => e.getAttribute('src') || e.getAttribute('href') || '';
      return [...document.querySelectorAll('script[src], link[href]')]
        .map(url)
        .filter(u => /^(https?:)?\\/\\//.test(u));
    })()`);
    ctx.assertEq(externos.length, 0, `veio de fora: ${externos.join(", ")}`);

    // E continuam funcionando vindo de casa. Desde o 486 elas só são
    // lidas quando a página precisa: abre uma que precisa das duas, e
    // confere de novo, agora com os scripts injetados na conta.
    ctx.escrever("---\ntitle: __uitest\n---\n\n```rust\nfn main() {}\n```\n\n```mermaid\ngraph TD\n  A --> B\n```\n");
    await recarregar(bridge);
    await abrirPaginaEstavel(bridge, ctx.nomePagina);
    await ctx.esperar(bridge, "typeof window.mermaid === 'object' && typeof window.hljs === 'object'", "mermaid e highlight.js carregarem", 10000);
    const injetados = await bridge.js(`[...document.querySelectorAll('script[data-biblioteca]')].map(s => s.getAttribute('src'))`);
    ctx.assert(injetados.length >= 2 && injetados.every(u => u.startsWith("/")), `scripts injetados fora de casa: ${injetados.join(", ")}`);
  },
});

// ── ciclo 485: o bloco mermaid salvo é desenhado ─────────────────────

cenarios.push({
  nome: "mermaid: a fence salva vira desenho, e o arquivo não muda (485)",
  async fn(bridge, ctx) {
    // Até o 484 só `typeof window.mermaid` era conferido (cenário 243):
    // a biblioteca carregava, e nenhum diagrama salvo era desenhado.
    const FONTE = "graph TD\n  A[Começo] --> B[Fim]";
    ctx.escrever(`---\ntitle: __uitest\n---\n\nAntes do diagrama.\n\n\`\`\`mermaid\n${FONTE}\n\`\`\`\n\nDepois do diagrama.\n`);
    await recarregar(bridge);
    await abrirPaginaEstavel(bridge, ctx.nomePagina);

    const PRE = "document.querySelector('.editor__wysiwyg pre.editor__bloco--mermaid')";
    const DESENHO = `getComputedStyle(${PRE}, '::after').backgroundImage`;
    await esperar(bridge, `${PRE}?.classList.contains('editor__bloco--mermaid-desenhado')`, "o diagrama desenhar", 10000);
    ctx.assertEq(await bridge.js("typeof mermaid.initialize"), "function", "mermaid.initialize foi sobrescrita");
    const desenho = await bridge.js(DESENHO);
    ctx.assert(desenho.startsWith('url("data:image/svg+xml'), `o ::after não tem o desenho: ${desenho.slice(0, 80)}`);
    // O SVG traz os rótulos: é a prova de que desenhou ESTE diagrama.
    ctx.assert(decodeURIComponent(desenho).includes("Começo"), "o desenho não tem o rótulo do diagrama");
    ctx.assert(await bridge.js(`${PRE}.getBoundingClientRect().height > 40`), "o bloco desenhado não tem altura");
    // Fora de foco, só o desenho; o texto do bloco é só o código.
    ctx.assertEq(await bridge.js(`getComputedStyle(${PRE}.querySelector('code')).display`), "none", "o código aparece com o bloco fora de foco");
    // O `<code>` do markdown termina em `\n`; o que importa é que o bloco
    // não tem NADA além dele (os rótulos do SVG não estão no texto).
    ctx.assertEq(await bridge.js(`${PRE}.textContent`), FONTE + "\n", "o texto do bloco não é só o código");
    // RF9 do construtor (487): sem ligadura, `-->` aparece como digitado.
    ctx.assertEq(await bridge.js(`getComputedStyle(${PRE}.querySelector('code')).fontVariantLigatures`), "none", "o código mermaid aparece com ligaduras");

    // Salvar com outra edição na página: a fence volta igual.
    await bridge.js(`(() => {
      const p = [...document.querySelectorAll('.editor__wysiwyg p')].find(p => p.textContent.includes('Antes do diagrama'));
      p.focus();
      const r = document.createRange(); r.selectNodeContents(p); r.collapse(false);
      const s = getSelection(); s.removeAllRanges(); s.addRange(r);
      document.execCommand('insertText', false, ' Editado.');
      return true;
    })()`);
    await bridge.js(SALVAR);
    const ate = Date.now() + 5000;
    while (Date.now() < ate && !(ctx.ler() || "").includes("Editado.")) await PAUSA(100);
    const md = ctx.ler() || "";
    ctx.assert(md.includes("Editado."), `o save não aconteceu:\n${md}`);
    ctx.assert(md.includes("```mermaid\n" + FONTE + "\n```"), `a fence mudou no save:\n${md}`);
    ctx.assert(!/mermaid-|editor__bloco|data:image|<svg/.test(md), `estado de tela vazou pro arquivo:\n${md}`);

    // Selecionar o desenho não mostra o código (491): ele fica desenhado,
    // marcado, com o botão do construtor ao lado — e o que se digitasse
    // iria pro código escondido, então nada entra.
    await bridge.js(`(() => { ${PRE}.focus(); return true; })()`);
    await esperar(bridge, `${PRE}.classList.contains('editor__bloco--mermaid-editando')`, "o bloco ficar selecionado");
    ctx.assertEq(await bridge.js(`getComputedStyle(${PRE}.querySelector('code')).display`), "none", "selecionar o desenho mostrou o código");
    ctx.assert(await bridge.js(`getComputedStyle(${PRE}, '::after').backgroundImage.startsWith('url(')`), "selecionar o desenho escondeu o desenho");
    await esperar(bridge, "getComputedStyle(document.querySelector('.construtor-mermaid__abrir')).display !== 'none'", "o botão do construtor aparecer");
    await bridge.js(`(() => { document.execCommand('insertText', false, 'XYZ'); return true; })()`);
    ctx.assertEq(await bridge.js(`${PRE}.textContent`), FONTE + "\n", "digitar no desenho selecionado mudou o código escondido");
    // Enter no desenho abre o construtor.
    await bridge.js(`(() => { ${PRE}.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true, cancelable: true })); return true; })()`);
    await esperar(bridge, "document.querySelector('.construtor-mermaid [data-nav-item=construtor-mermaid-cancelar]')", "o Enter abrir o construtor");
    await bridge.js("document.querySelector('[data-nav-item=construtor-mermaid-cancelar]').click(), true");
    await esperar(bridge, "!document.querySelector('.modal.construtor-mermaid')", "o construtor fechar");

    // Mudar o código e sair do bloco redesenha.
    await bridge.js(`(() => { ${PRE}.focus(); ${PRE}.querySelector('code').textContent = "graph TD\\n  A[Começo] --> C[Novo]"; ${PRE}.blur(); return true; })()`);
    await esperar(bridge, `decodeURIComponent(${DESENHO}).includes('Novo')`, "o diagrama redesenhar com o código novo", 10000);

    // Erro de sintaxe: a mensagem aparece, e o código fica à vista.
    await bridge.js(`(() => { ${PRE}.focus(); ${PRE}.querySelector('code').textContent = "graph TD\\n  A -->"; ${PRE}.blur(); return true; })()`);
    await esperar(bridge, `${PRE}.hasAttribute('data-mermaid-erro')`, "o erro aparecer", 10000);
    ctx.assert(await bridge.js(`${PRE}.getAttribute('data-mermaid-erro').startsWith('Diagrama com erro')`), "a mensagem de erro não é a do bloco");
    ctx.assert(await bridge.js(`getComputedStyle(${PRE}.querySelector('code')).display !== 'none'`), "com erro, o código sumiu");
    // O mermaid 10 pendura um rascunho no <body> a cada erro.
    ctx.assertEq(await bridge.js("document.querySelectorAll('body > [id^=dmermaid-]').length"), 0, "sobrou rascunho do mermaid no body");
  },
});

// ── ciclo 486: as bibliotecas pesadas só carregam quando precisam ─────

cenarios.push({
  nome: "bibliotecas: uma nota sem código, diagrama nem grafo não lê nenhuma (486)",
  async fn(bridge, ctx) {
    // O 484 mediu ~79 MiB só por as três estarem carregadas. O reload dá
    // um documento novo: o que estiver aqui depois dele foi lido AGORA.
    ctx.escrever("---\ntitle: __uitest\n---\n\nSó texto.\n\n- e uma lista\n");
    await recarregar(bridge);
    await abrirPaginaEstavel(bridge, ctx.nomePagina);
    const globais = `JSON.stringify(['mermaid', 'ForceGraph3D', 'hljs'].filter(g => typeof window[g] !== 'undefined'))`;
    ctx.assertEq(await bridge.js(globais), "[]", "biblioteca lida numa nota que não precisa dela");
    ctx.assertEq(await bridge.js("document.querySelectorAll('script[src*=\"mermaid\"], script[src*=\"force-graph\"], script[src*=\"highlight\"]').length"), 0, "o <script> de uma biblioteca está na página");

    // Um bloco de código lê só o highlight; e ele realça.
    ctx.escrever("---\ntitle: __uitest\n---\n\n```rust\nfn main() {}\n```\n");
    await recarregar(bridge);
    await abrirPaginaEstavel(bridge, ctx.nomePagina);
    await ctx.esperar(bridge, "document.querySelector('pre code')?.classList.contains('hljs')", "o bloco ser realçado", 10000);
    ctx.assertEq(await bridge.js(globais), '["hljs"]', "um bloco de código leu outra biblioteca além do highlight");
    // Uma vez só, mesmo com o render chamando o realce várias vezes.
    ctx.assertEq(await bridge.js("document.querySelectorAll('script[data-biblioteca=\"hljs\"]').length"), 1, "o highlight foi injetado mais de uma vez");
  },
});

// ── ciclo 488: o construtor mermaid ─────────────────────────────────

/// Escreve no `<textarea>` do construtor como a digitação faria: o valor
/// pelo setter nativo (o Yew controla o `value`) e o `input` em seguida.
const CODIGO_DO_CONSTRUTOR = (texto) => `(() => {
  const t = document.querySelector('.construtor-mermaid__codigo');
  Object.getOwnPropertyDescriptor(HTMLTextAreaElement.prototype, 'value').set.call(t, ${JSON.stringify(texto)});
  t.dispatchEvent(new InputEvent('input', { bubbles: true }));
  return true;
})()`;
const ABA_DO_CONSTRUTOR = (nome) => `(() => { [...document.querySelectorAll('.construtor-mermaid__aba')].find(a => a.textContent.trim() === ${JSON.stringify(nome)}).click(); return true; })()`;
const CTRL_ENTER_NO_BLOCO = (n) => `(() => {
  const pre = document.querySelectorAll('.editor__wysiwyg pre.editor__bloco--mermaid')[${n}];
  pre.focus();
  pre.querySelector('code').dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', ctrlKey: true, bubbles: true, cancelable: true }));
  return true;
})()`;

cenarios.push({
  nome: "construtor: o mermaid aceita tudo o que o construtor escreve (488)",
  async fn(bridge, ctx) {
    // Os testes do núcleo provam que o NOSSO leitor entende o NOSSO
    // escritor. Quem tem que entender é o mermaid: as amostras (exemplos +
    // diagramas gerados com texto difícil) passam pelo `mermaid.parse`.
    // Na primeira rodada, 29 de 164 reprovaram aqui.
    const { execFileSync } = await import("node:child_process");
    const { mkdtempSync, readFileSync, rmSync } = await import("node:fs");
    const { join } = await import("node:path");
    const { tmpdir } = await import("node:os");
    const dir = mkdtempSync(join(tmpdir(), "anotadinho-amostras-"));
    try {
      const destino = join(dir, "amostras.json");
      execFileSync("cargo", ["test", "-q", "-p", "anotadinho-core", "--lib", "diagrama::tests::amostras", "--", "--ignored"], {
        env: { ...process.env, ANOTADINHO_AMOSTRAS: destino },
        stdio: "ignore",
      });
      const { codigos, rotulos } = JSON.parse(readFileSync(destino, "utf8"));
      ctx.assert(codigos.length > 100, `poucas amostras: ${codigos.length}`);
      await bridge.js(`(() => { if (!window.mermaid && !document.querySelector('script[data-biblioteca=mermaid]')) { const s = document.createElement('script'); s.src = '/mermaid.min.js'; s.dataset.biblioteca = 'mermaid'; document.head.append(s); } return true; })()`);
      await ctx.esperar(bridge, "typeof window.mermaid === 'object'", "o mermaid carregar", 15000);
      const falhas = await bridge.js(`(async () => {
        const falhas = [];
        for (const c of ${JSON.stringify(codigos)}) {
          try { await mermaid.parse(c); } catch (e) { falhas.push(c + '\\n  → ' + String(e.message || e).split('\\n')[0]); }
        }
        return falhas;
      })()`);
      ctx.assertEq(falhas.length, 0, `o mermaid recusou ${falhas.length} de ${codigos.length}:\n${falhas.slice(0, 3).join("\n---\n")}`);
      // E o DESENHO mostra o texto como digitado: passar no parse não
      // basta (no nome de estado, `#58;` passava e aparecia escrito).
      // Com a configuração do app, que é a da prévia e do bloco.
      const errados = await bridge.js(`(async () => {
        mermaid.initialize({ startOnLoad: false, securityLevel: 'strict', theme: 'base', flowchart: { htmlLabels: false } });
        const errados = [];
        for (const [n, { codigo, texto }] of ${JSON.stringify(rotulos)}.entries()) {
          const r = await mermaid.render('rot' + n + '-' + Date.now(), codigo);
          const d = new DOMParser().parseFromString(r.svg, 'image/svg+xml');
          const w = d.createTreeWalker(d.documentElement, NodeFilter.SHOW_TEXT);
          let visto = '';
          while (w.nextNode()) if (w.currentNode.parentElement?.tagName !== 'style') visto += w.currentNode.textContent + '\\n';
          // O mermaid quebra o rótulo em um <tspan> por palavra: compara
          // sem os espaços, dos dois lados.
          const sem = (t) => t.replace(/\\s+/g, '');
          if (!sem(visto).includes(sem(texto))) errados.push(texto + '  ←  ' + codigo.split('\\n').slice(0, 4).join(' / '));
        }
        return errados;
      })()`);
      ctx.assertEq(errados.length, 0, `o desenho não mostra o texto como digitado (${errados.length} de ${rotulos.length}):\n${errados.slice(0, 4).join("\n")}`);
    } finally {
      rmSync(dir, { recursive: true, force: true });
    }
  },
});

cenarios.push({
  nome: "construtor: /mermaid abre o modal, e Inserir põe o bloco desenhado (488)",
  async fn(bridge, ctx) {
    ctx.escrever("---\ntitle: __uitest\n---\n\nPrimeiro parágrafo.\n");
    await recarregar(bridge);
    await abrirPaginaEstavel(bridge, ctx.nomePagina);
    // O `/` só abre o menu no começo ou depois de espaço.
    await bridge.js(DIGITAR(" /"));
    await ctx.esperar(bridge, "document.querySelectorAll('.slash-menu__item').length > 0", "o menu / abrir");
    await bridge.js(`(() => { [...document.querySelectorAll('.slash-menu__item')].find(i => i.querySelector('.slash-menu__item-label')?.textContent === 'Diagrama').click(); return true; })()`);
    await ctx.esperar(bridge, "document.querySelector('.construtor-mermaid')", "o construtor abrir");
    ctx.assertEq(await bridge.js("document.querySelector('.construtor-mermaid__aba--ativa')?.textContent.trim()"), "Construtor", "o diagrama novo devia abrir no construtor");
    // Trocar o tipo troca o exemplo; a prévia desenha.
    await bridge.js(`(() => { [...document.querySelectorAll('.construtor-mermaid__tipo')].find(t => t.textContent.trim() === 'Sequência').click(); return true; })()`);
    await ctx.esperar(bridge, "document.querySelector('.construtor-mermaid__tipo--ativo')?.textContent.trim() === 'Sequência'", "o tipo trocar");
    await ctx.esperar(bridge, "document.querySelector('.construtor-mermaid__previa-imagem')?.src.startsWith('data:image/svg+xml')", "a prévia desenhar", 10000);
    await bridge.js(ABA_DO_CONSTRUTOR("Código"));
    await ctx.esperar(bridge, "document.querySelector('.construtor-mermaid__codigo')?.value.startsWith('sequenceDiagram')", "o código do exemplo de sequência");
    ctx.assertEq(await bridge.js("getComputedStyle(document.querySelector('.construtor-mermaid__codigo')).fontVariantLigatures"), "none", "o código do construtor tem ligaduras");
    await bridge.js("document.querySelector('.construtor-mermaid__aplicar').click(), true");
    await ctx.esperar(bridge, "!document.querySelector('.construtor-mermaid')", "o modal fechar");
    await ctx.esperar(bridge, "document.querySelector('.editor__wysiwyg pre.editor__bloco--mermaid-desenhado')", "o bloco inserido desenhar", 10000);
    await bridge.js(SALVAR);
    const ate = Date.now() + 5000;
    while (Date.now() < ate && !(ctx.ler() || "").includes("sequenceDiagram")) await PAUSA(100);
    const md = ctx.ler() || "";
    ctx.assert(/```mermaid\nsequenceDiagram\n[\s\S]*\n```/.test(md), `o bloco não chegou no arquivo:\n${md}`);
    ctx.assert(md.includes("Primeiro parágrafo.") && !/Primeiro parágrafo\. ?\//.test(md), `o parágrafo de onde veio o / mudou:\n${md}`);
  },
});

cenarios.push({
  nome: "construtor: editar troca só aquele bloco, e abrir e aplicar sem mexer não muda nada (488)",
  async fn(bridge, ctx) {
    const UM = "graph TD\n  A[Um] --> B";
    const DOIS = "graph LR\n  C[Dois] --> D";
    const ARQUIVO = `---\ntitle: __uitest\n---\n\n\`\`\`mermaid\n${UM}\n\`\`\`\n\n\`\`\`mermaid\n${DOIS}\n\`\`\`\n`;
    ctx.escrever(ARQUIVO);
    await recarregar(bridge);
    await abrirPaginaEstavel(bridge, ctx.nomePagina);
    await ctx.esperar(bridge, "document.querySelectorAll('.editor__wysiwyg pre.editor__bloco--mermaid-desenhado').length === 2", "os dois diagramas desenharem", 10000);

    // O botão aparece com o bloco em edição, e abre o construtor DELE.
    await bridge.js(`(() => { document.querySelectorAll('.editor__wysiwyg pre.editor__bloco--mermaid')[1].focus(); return true; })()`);
    await ctx.esperar(bridge, "getComputedStyle(document.querySelector('.construtor-mermaid__abrir')).display !== 'none'", "o botão Editar no construtor aparecer");
    ctx.assert(!(await bridge.js("!!document.querySelector('.editor__wysiwyg .construtor-mermaid__abrir')")), "o botão está dentro do editor: entraria no markdown");
    await bridge.js("document.querySelector('.construtor-mermaid__abrir').click(), true");
    await ctx.esperar(bridge, "document.querySelector('.construtor-mermaid')", "o construtor abrir");
    await bridge.js(ABA_DO_CONSTRUTOR("Código"));
    await ctx.esperar(bridge, "document.querySelector('.construtor-mermaid__codigo')", "a aba código");
    ctx.assertEq(await bridge.js("document.querySelector('.construtor-mermaid__codigo').value"), DOIS, "o construtor abriu com outro código");
    // Aplicar sem mexer: nada muda, nem o "não salvo" (RF8).
    await bridge.js("document.querySelector('.construtor-mermaid__aplicar').click(), true");
    await ctx.esperar(bridge, "!document.querySelector('.construtor-mermaid')", "o modal fechar");
    ctx.assert(!(await bridge.js("!!document.querySelector('.editor__dirty')")), "aplicar sem mexer marcou a página como não salva");

    // Pelo teclado (Ctrl+Enter), muda o segundo; o primeiro fica.
    await bridge.js(CTRL_ENTER_NO_BLOCO(1));
    await ctx.esperar(bridge, "document.querySelector('.construtor-mermaid')", "Ctrl+Enter abrir o construtor");
    await bridge.js(ABA_DO_CONSTRUTOR("Código"));
    await ctx.esperar(bridge, "document.querySelector('.construtor-mermaid__codigo')", "a aba código");
    await bridge.js(CODIGO_DO_CONSTRUTOR("graph LR\n  C[Dois] --> E[Novo]"));
    await bridge.js("document.querySelector('.construtor-mermaid__aplicar').click(), true");
    await ctx.esperar(bridge, "!document.querySelector('.construtor-mermaid')", "o modal fechar");
    await ctx.esperar(bridge, "decodeURIComponent(getComputedStyle(document.querySelectorAll('.editor__wysiwyg pre.editor__bloco--mermaid')[1], '::after').backgroundImage).includes('Novo')", "o segundo redesenhar", 10000);
    await bridge.js(SALVAR);
    const ate = Date.now() + 5000;
    while (Date.now() < ate && !(ctx.ler() || "").includes("E[Novo]")) await PAUSA(100);
    const md = ctx.ler() || "";
    ctx.assert(md.includes("```mermaid\n" + UM + "\n```"), `o primeiro bloco mudou:\n${md}`);
    ctx.assert(md.includes("```mermaid\ngraph LR\n  C[Dois] --> E[Novo]\n```"), `o segundo não foi trocado:\n${md}`);
    ctx.assertEq((md.match(/```mermaid/g) || []).length, 2, `devia haver dois blocos:\n${md}`);
  },
});

cenarios.push({
  nome: "construtor: diagrama fora do modelo abre no código, com o motivo (488)",
  async fn(bridge, ctx) {
    ctx.escrever("---\ntitle: __uitest\n---\n\n```mermaid\ngraph TD\n  subgraph S\n  A --> B\n  end\n```\n");
    await recarregar(bridge);
    await abrirPaginaEstavel(bridge, ctx.nomePagina);
    await ctx.esperar(bridge, "document.querySelector('.editor__wysiwyg pre.editor__bloco--mermaid-desenhado')", "o diagrama desenhar", 10000);
    await bridge.js(CTRL_ENTER_NO_BLOCO(0));
    await ctx.esperar(bridge, "document.querySelector('.construtor-mermaid')", "o construtor abrir");
    ctx.assertEq(await bridge.js("document.querySelector('.construtor-mermaid__aba--ativa')?.textContent.trim()"), "Código", "devia abrir na aba Código");
    ctx.assert(await bridge.js("[...document.querySelectorAll('.construtor-mermaid__aba')].find(a => a.textContent.trim() === 'Construtor').disabled"), "a aba Construtor devia estar indisponível");
    const aviso = await bridge.js("document.querySelector('.construtor-mermaid__aviso')?.textContent || ''");
    ctx.assert(aviso.includes("linha 2") && aviso.includes("subgraph"), `o aviso não diz o motivo: ${aviso}`);
    await bridge.js("document.querySelector('.construtor-mermaid .btn--ghost[data-nav-item=construtor-mermaid-cancelar]').click(), true");
    await ctx.esperar(bridge, "!document.querySelector('.construtor-mermaid')", "o modal fechar");
  },
});

// ── ciclo 489: formulários de sequência e gantt ─────────────────────

/// Abre o construtor de um diagrama novo pelo `/mermaid` e escolhe o tipo.
async function construtorNovo(bridge, ctx, tipo) {
  ctx.escrever("---\ntitle: __uitest\n---\n\nAntes.\n");
  await recarregar(bridge);
  await abrirPaginaEstavel(bridge, ctx.nomePagina);
  await bridge.js(DIGITAR(" /"));
  await ctx.esperar(bridge, "document.querySelectorAll('.slash-menu__item').length > 0", "o menu / abrir");
  await bridge.js(`(() => { [...document.querySelectorAll('.slash-menu__item')].find(i => i.querySelector('.slash-menu__item-label')?.textContent === 'Diagrama').click(); return true; })()`);
  await ctx.esperar(bridge, "document.querySelector('.construtor-mermaid')", "o construtor abrir");
  await bridge.js(`(() => { [...document.querySelectorAll('.construtor-mermaid__tipo')].find(t => t.textContent.trim() === ${JSON.stringify(tipo)}).click(); return true; })()`);
  await ctx.esperar(bridge, `document.querySelector('.construtor-mermaid__tipo--ativo')?.textContent.trim() === ${JSON.stringify(tipo)}`, "o tipo trocar");
  await ctx.esperar(bridge, "document.querySelector('.construtor-mermaid__form, .construtor-mermaid__grafo')", "o editor do tipo aparecer");
}

/// O código que o construtor tem agora, pela aba Código e de volta.
async function codigoDoConstrutor(bridge, ctx) {
  await bridge.js(ABA_DO_CONSTRUTOR("Código"));
  await ctx.esperar(bridge, "document.querySelector('.construtor-mermaid__codigo')", "a aba código");
  const c = await bridge.js("document.querySelector('.construtor-mermaid__codigo').value");
  await bridge.js(ABA_DO_CONSTRUTOR("Construtor"));
  await ctx.esperar(bridge, "document.querySelector('.construtor-mermaid__form, .construtor-mermaid__grafo')", "o editor do tipo voltar");
  return c;
}

const ESCREVER_NO_CAMPO = (seletor, texto) => `(() => {
  const i = ${seletor};
  Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value').set.call(i, ${JSON.stringify(texto)});
  i.dispatchEvent(new InputEvent('input', { bubbles: true }));
  return true;
})()`;
const ESCOLHER_NO_SELECT = (seletor, valor) => `(() => {
  const s = ${seletor};
  s.value = ${JSON.stringify(valor)};
  s.dispatchEvent(new Event('change', { bubbles: true }));
  return true;
})()`;

/// Espera a prévia desenhar SEM erro e devolve o texto do desenho.
async function previaSemErro(bridge, ctx, contem) {
  try {
    await ctx.esperar(bridge, `(() => { const i = document.querySelector('.construtor-mermaid__previa-imagem'); return !!i && decodeURIComponent(i.src).includes(${JSON.stringify(contem)}); })()`, `a prévia desenhar com "${contem}"`, 10000);
  } catch (e) {
    // O que a prévia TINHA: sem isto, a falha não diz se foi erro do
    // mermaid ou texto diferente do esperado.
    const visto = await bridge.js(`(() => {
      const erro = document.querySelector('.construtor-mermaid__previa-erro');
      if (erro) return 'erro: ' + erro.textContent;
      const i = document.querySelector('.construtor-mermaid__previa-imagem');
      if (!i) return 'sem imagem';
      const d = new DOMParser().parseFromString(decodeURIComponent(i.src.split(',').slice(1).join(',')), 'image/svg+xml');
      return 'rótulos: ' + [...d.querySelectorAll('text, tspan')].map(t => t.textContent.trim()).filter(Boolean).join(' | ');
    })()`);
    throw new Error(`${e.message}\n      prévia: ${visto}`);
  }
  ctx.assert(!(await bridge.js("!!document.querySelector('.construtor-mermaid__previa-erro')")), "a prévia mostrou erro");
}

cenarios.push({
  nome: "construtor: o formulário de sequência monta o diagrama (489)",
  async fn(bridge, ctx) {
    await construtorNovo(bridge, ctx, "Sequência");
    const NOME = "[data-nav-item='construtor-seq-part-0-nome']";
    await bridge.js(ESCREVER_NO_CAMPO(`document.querySelector("${NOME}")`, "Cliente; chefe"));
    await previaSemErro(bridge, ctx, "Cliente; chefe");
    const itens = () => bridge.js("document.querySelectorAll('[data-nav-group=construtor-seq-itens] > li').length");
    const antes = await itens();
    await bridge.js("document.querySelector('[data-nav-item=construtor-seq-nova-msg]').click(), true");
    await ctx.esperar(bridge, `document.querySelectorAll('[data-nav-group=construtor-seq-itens] > li').length === ${antes + 1}`, "a mensagem nova entrar");
    // A mensagem nova é a última: vira resposta e sobe uma posição.
    const ultima = antes;
    await bridge.js(ESCOLHER_NO_SELECT(`document.querySelector("[data-nav-item='construtor-seq-item-${ultima}-seta']")`, "-->>"));
    await bridge.js(ESCREVER_NO_CAMPO(`document.querySelector("[data-nav-item='construtor-seq-item-${ultima}-texto']")`, "obrigado: até"));
    await bridge.js(`document.querySelector("[data-nav-item='construtor-seq-itens-${ultima}-subir']").click(), true`);
    await previaSemErro(bridge, ctx, "obrigado: até");
    // O participante citado não se apaga: a mensagem apontaria pro nada.
    ctx.assert(await bridge.js("document.querySelector(\"[data-nav-item='construtor-seq-part-0-apagar']\").disabled"), "deu pra apagar um participante citado");
    const codigo = await codigoDoConstrutor(bridge, ctx);
    ctx.assert(codigo.includes("as Cliente#59; chefe"), `o nome não foi escapado:\n${codigo}`);
    const linhas = codigo.split("\n");
    const resposta = linhas.findIndex(l => l.includes("-->>") && l.includes("obrigado: até"));
    ctx.assert(resposta > 0, `a resposta não está no código:\n${codigo}`);
    ctx.assert(resposta < linhas.length - 2, `a resposta devia ter subido uma posição:\n${codigo}`);
    await bridge.js("document.querySelector('.construtor-mermaid__aplicar').click(), true");
    await ctx.esperar(bridge, "document.querySelector('.editor__wysiwyg pre.editor__bloco--mermaid-desenhado')", "o bloco desenhar", 10000);
    await bridge.js(SALVAR);
    const ate = Date.now() + 5000;
    while (Date.now() < ate && !(ctx.ler() || "").includes("obrigado")) await PAUSA(100);
    ctx.assert((ctx.ler() || "").includes(codigo.trimEnd()), `o arquivo não tem o código do construtor:\n${ctx.ler()}`);
  },
});

cenarios.push({
  nome: "construtor: o formulário de gantt monta dependência pelo nome e ignora duração inválida (489)",
  async fn(bridge, ctx) {
    await construtorNovo(bridge, ctx, "Gantt");
    await bridge.js("document.querySelector('[data-nav-item=construtor-gantt-s0-nova]').click(), true");
    await ctx.esperar(bridge, "document.querySelectorAll('[data-nav-group=construtor-gantt-s0] > li').length === 3", "a tarefa nova entrar");
    const T = (campo) => `document.querySelector("[data-nav-item='construtor-gantt-s0-t2-${campo}']")`;
    await bridge.js(ESCREVER_NO_CAMPO(T("nome"), "Revisar"));
    // Depender de "Fazer", que não tem id: ganha um sozinho.
    await bridge.js(ESCOLHER_NO_SELECT(T("inicio"), "depois"));
    await ctx.esperar(bridge, `!!${T("dep")}`, "a escolha da dependência");
    await bridge.js(ESCOLHER_NO_SELECT(T("dep"), "0:1"));
    // Duração no meio da digitação não entra; a completa, sim.
    await bridge.js(ESCREVER_NO_CAMPO(T("duracao"), "2"));
    await PAUSA(400);
    ctx.assert(await bridge.js("!document.querySelector('.construtor-mermaid__aba:disabled')"), "uma duração incompleta tornou o diagrama ilegível");
    await bridge.js(ESCREVER_NO_CAMPO(T("duracao"), "2w"));
    await bridge.js(`(() => { const c = ${T("crit")}; c.checked = true; c.dispatchEvent(new Event('change', { bubbles: true })); return true; })()`);
    await previaSemErro(bridge, ctx, "Revisar");
    const codigo = await codigoDoConstrutor(bridge, ctx);
    ctx.assert(/Fazer :t1, after a1, 5d/.test(codigo), `"Fazer" devia ganhar o id t1:\n${codigo}`);
    ctx.assert(/Revisar :crit, after t1, 2w/.test(codigo), `a tarefa nova não saiu como montada:\n${codigo}`);
  },
});

cenarios.push({
  nome: "construtor: Aplicar logo depois de digitar leva a última edição (489)",
  async fn(bridge, ctx) {
    // O `use_state` capturado no closure fica congelado (AGENTS.md): sem
    // render entre o input e o clique, o "Aplicar" levaria o código velho.
    ctx.escrever("---\ntitle: __uitest\n---\n\n```mermaid\ngraph TD\n  A --> B\n```\n");
    await recarregar(bridge);
    await abrirPaginaEstavel(bridge, ctx.nomePagina);
    await ctx.esperar(bridge, "document.querySelector('.editor__wysiwyg pre.editor__bloco--mermaid-desenhado')", "o diagrama desenhar", 10000);
    await bridge.js(CTRL_ENTER_NO_BLOCO(0));
    await ctx.esperar(bridge, "document.querySelector('.construtor-mermaid')", "o construtor abrir");
    await bridge.js(ABA_DO_CONSTRUTOR("Código"));
    await ctx.esperar(bridge, "document.querySelector('.construtor-mermaid__codigo')", "a aba código");
    await bridge.js(`(() => {
      const t = document.querySelector('.construtor-mermaid__codigo');
      Object.getOwnPropertyDescriptor(HTMLTextAreaElement.prototype, 'value').set.call(t, "graph TD\\n  A --> Ultima");
      t.dispatchEvent(new InputEvent('input', { bubbles: true }));
      document.querySelector('.construtor-mermaid__aplicar').click();
      return true;
    })()`);
    await ctx.esperar(bridge, "!document.querySelector('.construtor-mermaid')", "o modal fechar");
    ctx.assertEq(await bridge.js("document.querySelector('.editor__wysiwyg pre.editor__bloco--mermaid code').textContent"), "graph TD\n  A --> Ultima\n", "o Aplicar levou o código de antes da última edição");
  },
});

// ── ciclo 490: o canvas de fluxograma e estados ─────────────────────
//
// Os eventos de ponteiro aqui são SINTÉTICOS: provam a lógica depois do
// gesto (o que vira modelo e código), não o arraste de verdade no WebKitGTK
// (padrão "fronteira-do-sistema"). O arraste real fica pra conferência à mão.

/// Centro, na tela, da forma do nó `chave` no canvas.
const CENTRO_DO_NO = (chave) => `(() => {
  const g = document.querySelector('.construtor-canvas [data-chave="${chave}"]');
  const r = g.firstElementChild.getBoundingClientRect();
  return [r.left + r.width / 2, r.top + r.height / 2];
})()`;
/// Um gesto: apertar em `alvo` (seletor), mover e soltar em [x, y] da tela.
const GESTO = (seletorDoAlvo, ate) => `(() => {
  const alvo = document.querySelector(${JSON.stringify(seletorDoAlvo)});
  const r = alvo.getBoundingClientRect();
  const svg = document.querySelector('.construtor-canvas');
  const ev = (tipo, x, y, el) => el.dispatchEvent(new PointerEvent(tipo, { bubbles: true, cancelable: true, clientX: x, clientY: y, pointerId: 1, button: 0, isPrimary: true, pointerType: 'mouse' }));
  const [x0, y0] = [r.left + r.width / 2, r.top + r.height / 2];
  const [x1, y1] = ${JSON.stringify("__ATE__")};
  ev('pointerdown', x0, y0, alvo);
  for (let k = 1; k <= 5; k++) ev('pointermove', x0 + (x1 - x0) * k / 5, y0 + (y1 - y0) * k / 5, svg);
  ev('pointerup', x1, y1, svg);
  return true;
})()`.replace('"__ATE__"', ate);
const TECLA_NO_CANVAS = (seletor, tecla) => `(() => {
  const el = document.querySelector(${JSON.stringify(seletor)});
  el.focus();
  el.dispatchEvent(new KeyboardEvent('keydown', { key: ${JSON.stringify(tecla)}, bubbles: true, cancelable: true }));
  return true;
})()`;

cenarios.push({
  nome: "construtor: no canvas do fluxograma, arrastar guarda a posição e puxar pela alça liga (490)",
  async fn(bridge, ctx) {
    await construtorNovo(bridge, ctx, "Fluxograma");
    await ctx.esperar(bridge, "document.querySelectorAll('.construtor-canvas [data-chave]').length === 4", "os 4 nós do exemplo no canvas");

    // Arrastar A uns 150 px pra direita e 120 pra baixo.
    const [ax, ay] = await bridge.js(CENTRO_DO_NO("A"));
    await bridge.js(GESTO('.construtor-canvas [data-chave="A"] rect', `[${ax + 150}, ${ay + 120}]`));
    let codigo = await codigoDoConstrutor(bridge, ctx);
    const pos = codigo.match(/%% anotadinho-posicoes: (\{.*\})/);
    ctx.assert(pos, `o arraste não guardou posição:\n${codigo}`);
    const a = JSON.parse(pos[1]).A;
    ctx.assert(a && a[0] > 200 && a[1] > 80, `a posição de A não andou: ${pos[1]}`);

    // Puxar da alça de D até C: ligação D --> C, já selecionada.
    const [cx, cy] = await bridge.js(CENTRO_DO_NO("C"));
    await bridge.js(GESTO('.construtor-canvas [data-chave="D"] .construtor-canvas__alca', `[${cx}, ${cy}]`));
    await ctx.esperar(bridge, "document.querySelector('[data-nav-item=construtor-painel-rotulo]')", "a ligação nova ficar selecionada");
    await bridge.js(ESCREVER_NO_CAMPO("document.querySelector('[data-nav-item=construtor-painel-rotulo]')", "de novo (talvez)"));

    // Pelo teclado: L em B, L em D liga B --> D.
    await bridge.js(TECLA_NO_CANVAS('.construtor-canvas [data-chave="B"]', "l"));
    await bridge.js(TECLA_NO_CANVAS('.construtor-canvas [data-chave="D"]', "l"));

    // Um nó novo, apagado pelo Delete.
    await bridge.js("document.querySelector('[data-nav-item=construtor-fluxo-novo-no]').click(), true");
    await ctx.esperar(bridge, "!!document.querySelector('.construtor-canvas [data-chave=\"N1\"]')", "o nó novo aparecer");
    await bridge.js(TECLA_NO_CANVAS('.construtor-canvas [data-chave="N1"]', "Delete"));
    await ctx.esperar(bridge, "!document.querySelector('.construtor-canvas [data-chave=\"N1\"]')", "o Delete apagar o nó");

    codigo = await codigoDoConstrutor(bridge, ctx);
    ctx.assert(codigo.includes('D -->|"de novo (talvez)"| C'), `a ligação puxada não saiu com o rótulo:\n${codigo}`);
    ctx.assert(codigo.includes("B --> D"), `a ligação pelo teclado não saiu:\n${codigo}`);
    ctx.assert(!codigo.includes("N1"), `o nó apagado ficou no código:\n${codigo}`);
    await previaSemErro(bridge, ctx, "talvez");

    // Inserir e reabrir: o canvas volta com A onde foi deixado.
    await bridge.js("document.querySelector('.construtor-mermaid__aplicar').click(), true");
    await ctx.esperar(bridge, "document.querySelector('.editor__wysiwyg pre.editor__bloco--mermaid-desenhado')", "o bloco desenhar", 10000);
    await bridge.js(CTRL_ENTER_NO_BLOCO(0));
    await ctx.esperar(bridge, "document.querySelector('.construtor-canvas [data-chave=\"A\"]')", "o canvas reabrir");
    const x = await bridge.js(`+document.querySelector('.construtor-canvas [data-chave="A"] rect').getAttribute('x')`);
    ctx.assertEq(x, a[0] - 66, "A não voltou pra onde foi arrastado");
    await bridge.js("document.querySelector('[data-nav-item=construtor-mermaid-cancelar]').click(), true");
  },
});

// ── ciclo 491: o canvas é uma vista sobre um plano sem borda ─────────

/// O viewBox do canvas como [x, y, largura, altura].
const VIEWBOX = "document.querySelector('.construtor-canvas').getAttribute('viewBox').split(' ').map(Number)";

cenarios.push({
  nome: "construtor: fluxograma comprido cabe no canvas, e o fundo arrasta a vista (491)",
  async fn(bridge, ctx) {
    // O diagrama do print: oito passos, com volta. Até o 490 as camadas
    // além de 400 unidades eram presas na borda e se empilhavam.
    const FONTE = [
      "flowchart TD",
      "  A[Ideia] --> B[Detalhando]", "  B --> C[Pronta]", "  C --> D{Executar?}",
      "  D -->|não| C", "  D -->|sim| E[Executando]", "  E --> F[Revisão]",
      "  E -->|parou| G[Bloqueada]", "  F --> H[Feita]", "  F -->|voltou| B",
    ].join("\n");
    ctx.escrever(`---\ntitle: __uitest\n---\n\n\`\`\`mermaid\n${FONTE}\n\`\`\`\n`);
    await recarregar(bridge);
    await abrirPaginaEstavel(bridge, ctx.nomePagina);
    await esperar(bridge, "document.querySelector('.editor__wysiwyg pre.editor__bloco--mermaid-desenhado')", "o diagrama desenhar", 10000);
    await bridge.js(CTRL_ENTER_NO_BLOCO(0));
    await esperar(bridge, "document.querySelectorAll('.construtor-canvas [data-chave]').length === 8", "os 8 nós no canvas");

    // Todos dentro da área visível do canvas, e nenhum em cima do outro.
    const caixas = await bridge.js(`(() => {
      const svg = document.querySelector('.construtor-canvas').getBoundingClientRect();
      return [...document.querySelectorAll('.construtor-canvas [data-chave]')].map(g => {
        const r = g.firstElementChild.getBoundingClientRect();
        return { chave: g.dataset.chave, dentro: r.left >= svg.left - 1 && r.right <= svg.right + 1 && r.top >= svg.top - 1 && r.bottom <= svg.bottom + 1, r: [r.left, r.top, r.right, r.bottom] };
      });
    })()`);
    const fora = caixas.filter((c) => !c.dentro).map((c) => c.chave);
    ctx.assert(fora.length === 0, `nós fora do canvas: ${fora.join(", ")}`);
    const cruza = (a, b) => a[0] < b[2] && b[0] < a[2] && a[1] < b[3] && b[1] < a[3];
    for (let i = 0; i < caixas.length; i++)
      for (let j = i + 1; j < caixas.length; j++)
        ctx.assert(!cruza(caixas[i].r, caixas[j].r), `${caixas[i].chave} e ${caixas[j].chave} um em cima do outro`);

    // Arrastar o fundo anda a vista, sem selecionar nada nem mexer no código.
    const antes = await bridge.js(VIEWBOX);
    const codigo = await codigoDoConstrutor(bridge, ctx);
    await bridge.js(`(() => {
      const svg = document.querySelector('.construtor-canvas');
      const r = svg.getBoundingClientRect();
      const ev = (tipo, x, y) => svg.dispatchEvent(new PointerEvent(tipo, { bubbles: true, cancelable: true, clientX: x, clientY: y, pointerId: 1, button: 0, isPrimary: true, pointerType: 'mouse' }));
      const [x0, y0] = [r.left + 8, r.top + 8];
      ev('pointerdown', x0, y0);
      for (let k = 1; k <= 5; k++) ev('pointermove', x0 + 12 * k, y0 + 10 * k);
      ev('pointerup', x0 + 60, y0 + 50);
      svg.dispatchEvent(new MouseEvent('click', { bubbles: true, clientX: x0 + 60, clientY: y0 + 50 }));
      return true;
    })()`);
    const depois = await bridge.js(VIEWBOX);
    ctx.assert(depois[0] < antes[0] && depois[1] < antes[1], `o fundo arrastado não andou a vista: ${antes} → ${depois}`);
    ctx.assertEq(depois[2], antes[2], "arrastar o fundo mudou o zoom");
    ctx.assertEq(await codigoDoConstrutor(bridge, ctx), codigo, "arrastar o fundo mudou o código");

    // Ctrl+roda aproxima; + e − também; Ajustar volta a enquadrar tudo.
    await bridge.js(`(() => {
      const svg = document.querySelector('.construtor-canvas');
      const r = svg.getBoundingClientRect();
      svg.dispatchEvent(new WheelEvent('wheel', { bubbles: true, cancelable: true, ctrlKey: true, deltaY: -100, clientX: r.left + r.width / 2, clientY: r.top + r.height / 2 }));
      return true;
    })()`);
    const perto = await bridge.js(VIEWBOX);
    ctx.assert(perto[2] < depois[2], `Ctrl+roda não aproximou: ${depois} → ${perto}`);
    // A roda sozinha é da rolagem do painel (492): o canvas não a segura,
    // e a vista não anda.
    const rodaLivre = await bridge.js(`(() => {
      const svg = document.querySelector('.construtor-canvas');
      const r = svg.getBoundingClientRect();
      return svg.dispatchEvent(new WheelEvent('wheel', { bubbles: true, cancelable: true, deltaY: 120, clientX: r.left + r.width / 2, clientY: r.top + r.height / 2 }));
    })()`);
    ctx.assert(rodaLivre, "o canvas segurou a roda sem Ctrl: a rolagem do modal trava em cima dele");
    ctx.assertEq(JSON.stringify(await bridge.js(VIEWBOX)), JSON.stringify(perto), "a roda sem Ctrl andou a vista");
    // Uma rolagem por painel: o modal não rola, e Aplicar fica à vista.
    ctx.assert(await bridge.js(`(() => {
      const m = document.querySelector('.modal.construtor-mermaid');
      const b = document.querySelector('.construtor-mermaid__aplicar').getBoundingClientRect();
      return m.scrollHeight <= m.clientHeight + 1 && b.bottom <= m.getBoundingClientRect().bottom && b.bottom <= innerHeight;
    })()`), "o modal rola por inteiro, ou o Aplicar ficou fora da tela");
    await bridge.js("document.querySelector('[data-nav-item=construtor-canvas-afastar]').click(), true");
    ctx.assert((await bridge.js(VIEWBOX))[2] > perto[2], "o − não afastou");
    await bridge.js("document.querySelector('[data-nav-item=construtor-canvas-ajustar]').click(), true");
    ctx.assertEq(JSON.stringify(await bridge.js(VIEWBOX)), JSON.stringify(antes), "Ajustar não voltou ao enquadramento");

    // A prévia rola em vez de cortar: a caixa não passa da altura dela.
    await previaSemErro(bridge, ctx, "Bloqueada");
    ctx.assert(await bridge.js(`(() => {
      const p = document.querySelector('.construtor-mermaid__previa');
      const img = p.querySelector('img');
      return img.getBoundingClientRect().top >= p.getBoundingClientRect().top - 1;
    })()`), "a prévia corta o topo do diagrama");
    await bridge.js("document.querySelector('[data-nav-item=construtor-mermaid-cancelar]').click(), true");
  },
});

// ── ciclo 493: o Ctrl+S global não salva de novo a aba que abre ───────

cenarios.push({
  nome: "editor: um Ctrl+S antigo não grava a página da aba que acabou de abrir (493)",
  async fn(bridge, ctx) {
    const fs = await import("node:fs");
    const outra = `${ctx.vault}/pages/__uitest_outra_aba.md`;
    try {
      ctx.escrever("---\ntitle: __uitest\n---\n\nUma página com corpo.\n");
      fs.writeFileSync(outra, "---\ntitle: __uitest_outra_aba\n---\n\nA outra aba.\n");
      await recarregar(bridge);
      // Abrir a partir da aba fixa (a 1) cria aba nova; de outra aba,
      // troca a página nela. Assim ficam as duas páginas em duas abas.
      const ABA_FIXA = "(document.querySelector('.tab-bar__tab--fixed .tab-bar__tab-title') || document.querySelector('.tab-bar__tab--fixed')).click(), true";
      await abrirPaginaEstavel(bridge, ctx.nomePagina);
      await bridge.js(ABA_FIXA);
      await abrirPaginaEstavel(bridge, "__uitest_outra_aba");
      // O título da aba vem com o número dela na frente ("2__uitest").
      const ABAS = "[...document.querySelectorAll('.tab-bar__tab-title')].map(t => t.textContent.trim().replace(/^\\d+/, ''))";
      try {
        await esperar(bridge, `${ABAS}.filter(t => t.startsWith('__uitest')).length === 2`, "as duas abas");
      } catch (e) {
        throw new Error(`${e.message} — abas: ${JSON.stringify(await bridge.js(ABAS))}`);
      }
      const antes = ctx.ler();

      // Ctrl+S com o foco fora do texto vai pro atalho global do app.
      await bridge.js(`(() => {
        const p = document.querySelector('.app-main-panel');
        p.focus();
        p.dispatchEvent(new KeyboardEvent('keydown', { key: 's', code: 'KeyS', ctrlKey: true, bubbles: true, cancelable: true }));
        return true;
      })()`);
      // Voltar pra outra aba remonta o editor. Até o 492, a montagem via o
      // Ctrl+S antigo e salvava com o DOM ainda vazio.
      await bridge.js(`(() => {
        const t = [...document.querySelectorAll('.tab-bar__tab')].find(t => t.querySelector('.tab-bar__tab-title')?.textContent.trim().replace(/^\\d+/, '') === ${JSON.stringify(ctx.nomePagina)});
        t.querySelector('.tab-bar__tab-title').click();
        return true;
      })()`);
      await esperar(bridge, `document.querySelector('.editor__title')?.textContent === ${JSON.stringify(ctx.nomePagina)}`, "a primeira aba voltar");
      await esperar(bridge, "document.querySelector('.editor__wysiwyg')?.textContent.includes('Uma página com corpo')", "o conteúdo carregar");
      // O save espúrio saía logo na montagem; a página já carregou depois dele.
      await PAUSA(800);
      const recusa = await bridge.js("[...document.querySelectorAll('*')].some(e => e.children.length === 0 && /gravação recusada/.test(e.textContent))");
      ctx.assert(!recusa, "a aba que abriu tentou se gravar (gravação recusada na tela)");
      ctx.assertEq(ctx.ler(), antes, "a página da aba que abriu foi regravada");
    } finally {
      fs.rmSync(outra, { force: true });
    }
  },
});

cenarios.push({
  nome: "construtor: no canvas dos estados, o início só sai e o fim só chega (490)",
  async fn(bridge, ctx) {
    await construtorNovo(bridge, ctx, "Estados");
    await ctx.esperar(bridge, "!!document.querySelector('.construtor-canvas [data-chave=\"[*]inicio\"]')", "o início no canvas");
    ctx.assert(!(await bridge.js("!!document.querySelector('.construtor-canvas [data-chave=\"[*]fim\"] .construtor-canvas__alca')")), "o fim tem alça: daria pra sair dele");
    // Do início direto pro fim não é transição: nada acontece.
    const [fx, fy] = await bridge.js(CENTRO_DO_NO("[*]fim"));
    const antes = await codigoDoConstrutor(bridge, ctx);
    await bridge.js(GESTO('.construtor-canvas [data-chave="[*]inicio"] .construtor-canvas__alca', `[${fx}, ${fy}]`));
    ctx.assertEq(await codigoDoConstrutor(bridge, ctx), antes, "início → fim virou transição");
    // Um estado novo, renomeado, ligado do início.
    await bridge.js("document.querySelector('[data-nav-item=construtor-estados-novo]').click(), true");
    await ctx.esperar(bridge, "document.querySelector('[data-nav-item=construtor-painel-texto]')", "o estado novo selecionado");
    await bridge.js(ESCREVER_NO_CAMPO("document.querySelector('[data-nav-item=construtor-painel-texto]')", "Em revisão: final"));
    const [ex, ey] = await bridge.js(CENTRO_DO_NO("E1"));
    await bridge.js(GESTO('.construtor-canvas [data-chave="[*]inicio"] .construtor-canvas__alca', `[${ex}, ${ey}]`));
    const codigo = await codigoDoConstrutor(bridge, ctx);
    ctx.assert(codigo.includes('state "Em revisão: final" as E1'), `o estado novo não saiu:\n${codigo}`);
    ctx.assert(codigo.includes("[*] --> E1"), `a transição do início não saiu:\n${codigo}`);
    await previaSemErro(bridge, ctx, "Em revisão: final");
    await bridge.js("document.querySelector('[data-nav-item=construtor-mermaid-cancelar]').click(), true");
  },
});

// ── ciclo 244: tirar a marca só do trecho selecionado ────────────────

cenarios.push({
  nome: "formatação: tirar negrito de uma palavra não desmarca a frase (244)",
  async fn(bridge, ctx) {
    ctx.escrever("---\ntitle: __uitest\n---\numa frase inteira aqui\n");
    await recarregar(bridge);
    await ctx.abrirPagina(bridge, ctx.nomePagina);
    await ctx.esperar(bridge, "document.querySelector('.editor__bloco')", "o bloco");

    // A frase toda em negrito.
    await bridge.js(SELECIONAR(0, 22));
    await ctx.esperar(bridge, "document.querySelector('.selecao-barra')", "a barra");
    await bridge.js(CLICAR_MARCA("Negrito"));
    await PAUSA(400);

    // Agora só a palavra "frase" (4..9).
    await bridge.js(SELECIONAR(4, 9));
    await ctx.esperar(bridge, "document.querySelector('.selecao-barra')", "a barra de novo");
    await bridge.js(CLICAR_MARCA("Negrito"));
    await PAUSA(400);

    // O que se pede ao clicar em negrito com uma palavra selecionada é
    // sobre AQUELA palavra: as bordas continuam em negrito.
    await bridge.js(SALVAR);
    await PAUSA(900);
    const md = ctx.ler() || "";
    // As bordas continuam em negrito, e o espaço fica FORA da marca:
    // `**uma **` não é markdown válido.
    ctx.assert(md.includes("**uma** frase **inteira aqui**"), `resultado inesperado:\n${md}`);
    // O texto continua inteiro, e "frase" ficou de fora do negrito.
    ctx.assert(md.includes("uma") && md.includes("frase") && md.includes("inteira aqui"),
      `o texto se perdeu:\n${md}`);
    const dom = await bridge.js(`document.querySelector('.editor__bloco').innerHTML`);
    ctx.assertEq(await bridge.js(`document.querySelectorAll('.editor__bloco strong').length`), 2,
      `devia sobrar negrito nas duas bordas: ${dom}`);
    ctx.assert(!(await bridge.js(`[...document.querySelectorAll('.editor__bloco strong')].some(s => s.textContent.includes('frase'))`)),
      `a palavra continuou em negrito: ${dom}`);
  },
});

cenarios.push({
  nome: "formatação: marcar por cima de marca parcial não fragmenta (244)",
  async fn(bridge, ctx) {
    ctx.escrever("---\ntitle: __uitest\n---\numa frase inteira aqui\n");
    await recarregar(bridge);
    await ctx.abrirPagina(bridge, ctx.nomePagina);
    await ctx.esperar(bridge, "document.querySelector('.editor__bloco')", "o bloco");

    await bridge.js(SELECIONAR(0, 9));
    await ctx.esperar(bridge, "document.querySelector('.selecao-barra')", "a barra");
    await bridge.js(CLICAR_MARCA("Negrito"));
    await PAUSA(400);

    // Selecionar dali até o fim e clicar de novo deve dar UM trecho, não
    // dois grudados que o markdown renderizaria torto.
    await bridge.js(SELECIONAR(4, 22));
    await ctx.esperar(bridge, "document.querySelector('.selecao-barra')", "a barra de novo");
    await bridge.js(CLICAR_MARCA("Negrito"));
    await PAUSA(400);

    ctx.assertEq(await bridge.js(`document.querySelectorAll('.editor__bloco strong').length`), 1,
      "fragmentou em vez de estender");
    await bridge.js(SALVAR);
    await PAUSA(900);
    ctx.assert((ctx.ler() || "").includes("**uma frase inteira aqui**"), `não estendeu:\n${ctx.ler()}`);
  },
});

cenarios.push({
  nome: "cor: tirar a cor de uma palavra preserva a cor das bordas (244)",
  async fn(bridge, ctx) {
    ctx.escrever("---\ntitle: __uitest\n---\numa frase inteira aqui\n");
    await recarregar(bridge);
    await ctx.abrirPagina(bridge, ctx.nomePagina);
    await ctx.esperar(bridge, "document.querySelector('.editor__bloco')", "o bloco");

    await bridge.js(SELECIONAR(0, 22));
    await ctx.esperar(bridge, "document.querySelector('.selecao-barra')", "a barra");
    await bridge.js(ABRIR_CORES);
    await ctx.esperar(bridge, "document.querySelector('.selecao-barra__paleta')", "a paleta");
    await bridge.js(PINTAR("cor--ambar"));
    await PAUSA(400);

    // Pinta só "frase" de outra cor: as bordas têm que continuar âmbar.
    await bridge.js(SELECIONAR(4, 9));
    await ctx.esperar(bridge, "document.querySelector('.selecao-barra')", "a barra de novo");
    await bridge.js(ABRIR_CORES);
    await ctx.esperar(bridge, "document.querySelector('.selecao-barra__paleta')", "a paleta de novo");
    await bridge.js(PINTAR("cor--azul"));
    await PAUSA(500);

    await bridge.js(SALVAR);
    await PAUSA(900);
    const md = ctx.ler() || "";
    ctx.assert(md.includes("cor--azul"), `a cor nova não entrou:\n${md}`);
    ctx.assertEq((md.match(/cor--ambar/g) || []).length, 2, `as bordas perderam a cor de antes:\n${md}`);
    ctx.assert(md.includes("uma") && md.includes("frase") && md.includes("inteira aqui"),
      `o texto se perdeu:\n${md}`);
  },
});

// ── ciclo 245: arrastar imagem não pode derrubar o app ───────────────

cenarios.push({
  nome: "imagens: soltar fora do editor não navega o webview pro arquivo (245)",
  async fn(bridge, ctx) {
    ctx.escrever("---\ntitle: __uitest\n---\ntexto\n");
    await recarregar(bridge);
    await ctx.abrirPagina(bridge, ctx.nomePagina);
    await ctx.esperar(bridge, "document.querySelector('.editor__bloco')", "o bloco");

    // Um `drop` que ninguém trata tem comportamento padrão: o webview
    // NAVEGA para o arquivo solto, a página do app é substituída e a
    // janela fica em branco pra sempre. Aconteceu de verdade — a janela
    // acabou em `file:///home/.../anotadinho-icon.png`.
    const r = await bridge.js(`(() => {
      const dt = new DataTransfer();
      dt.items.add((${ARQUIVO_226("solta-fora.png")}));
      const eventos = ['dragover', 'drop'].map(tipo => {
        const ev = new DragEvent(tipo, { bubbles: true, cancelable: true, dataTransfer: dt });
        document.querySelector('.sidebar-section').dispatchEvent(ev);
        return { tipo, barrado: ev.defaultPrevented };
      });
      return eventos;
    })()`);
    for (const e of r) {
      ctx.assertEq(e.barrado, true, `${e.tipo} fora do editor não foi barrado`);
    }
    // E o app continua no ar, que é o ponto.
    // `file:` é o sintoma (a janela navegou pro arquivo solto). Exigir
    // `http` só valia no dev: o app INSTALADO serve de `tauri://localhost`
    // e reprovava sem o defeito (ciclo 482).
    ctx.assert(await bridge.js("!location.href.startsWith('file:')"), "o webview saiu do app");
    ctx.assert(await bridge.js("!!document.querySelector('.editor__bloco')"), "o editor sumiu");
  },
});

cenarios.push({
  nome: "imagens: arquivo sem tipo MIME é aceito pela extensão (245)",
  async fn(bridge, ctx) {
    ctx.escrever("---\ntitle: __uitest\n---\ntexto\n");
    await recarregar(bridge);
    await ctx.abrirPagina(bridge, ctx.nomePagina);
    await ctx.esperar(bridge, "document.querySelector('.editor__bloco')", "o bloco");

    // No arrasto vindo do SISTEMA o WebKitGTK costuma entregar o arquivo
    // com `type` vazio. A checagem `type.startsWith('image/')` recusava a
    // imagem em silêncio: o modal nem abria, e parecia que arrastar não
    // fazia nada.
    await bridge.js(`(() => {
      const bin = atob(${JSON.stringify(PNG_IMAGEM_226)});
      const b = new Uint8Array(bin.length);
      for (let i = 0; i < bin.length; i++) b[i] = bin.charCodeAt(i);
      const semTipo = new File([b], 'sem-tipo.png', { type: '' });
      const alvo = document.querySelector('.editor__bloco');
      alvo.focus();
      const r = document.createRange();
      r.selectNodeContents(alvo); r.collapse(false);
      getSelection().removeAllRanges(); getSelection().addRange(r);
      const dt = new DataTransfer();
      dt.items.add(semTipo);
      alvo.dispatchEvent(new DragEvent('drop', { bubbles: true, cancelable: true, dataTransfer: dt }));
      return true;
    })()`);
    await ctx.esperar(bridge, "document.querySelectorAll('.image-modal__item').length===1", "o modal abrir mesmo sem tipo");
    await bridge.js(`([...document.querySelectorAll('.modal__actions button')].find(b=>b.textContent.includes('Cancelar')).click(), true)`);
  },
});

cenarios.push({
  nome: "imagens: arrasto do sistema chega como caminho, e mesmo assim insere (245)",
  async fn(bridge, ctx) {
    const fs = await import("node:fs");
    const os = await import("node:os");
    // É ASSIM que o arrasto vindo de fora chega no WebKitGTK: sem `File`
    // nenhum, só `text/uri-list` com o caminho. A sonda na janela de
    // verdade mostrou exatamente isto — `files: 0`, `types:
    // ["text/uri-list", "text/html"]` —, e era por isso que arrastar não
    // inseria nada.
    const origem = `${os.tmpdir()}/uitest imagem ${Date.now()}.png`;
    fs.writeFileSync(origem, Buffer.from(PNG_IMAGEM_226, "base64"));
    const antes = fs.existsSync(`${ctx.vault}/assets`) ? fs.readdirSync(`${ctx.vault}/assets`) : [];
    let novos = [];
    try {
      ctx.escrever("---\ntitle: __uitest\n---\ntexto\n");
      await recarregar(bridge);
      await ctx.abrirPagina(bridge, ctx.nomePagina);
      await ctx.esperar(bridge, "document.querySelector('.editor__bloco')", "o bloco");

      // O nome tem espaço de propósito: a URI vem com %20, e sem decodificar
      // o backend procuraria um arquivo que não existe.
      const uri = "file://" + origem.split("/").map(encodeURIComponent).join("/");
      await bridge.js(`(() => {
        const alvo = document.querySelector('.editor__bloco');
        alvo.focus();
        const r = document.createRange();
        r.selectNodeContents(alvo); r.collapse(false);
        getSelection().removeAllRanges(); getSelection().addRange(r);
        const dt = new DataTransfer();
        dt.setData('text/uri-list', ${JSON.stringify(uri)});
        alvo.dispatchEvent(new DragEvent('drop', { bubbles: true, cancelable: true, dataTransfer: dt }));
        return true;
      })()`);

      await ctx.esperar(bridge, "document.querySelectorAll('.image-modal__item').length===1", "o modal abrir pelo caminho");
      await bridge.js(`([...document.querySelectorAll('.modal__actions button')].find(b=>b.textContent.includes('Inserir')).click(), true)`);
      await ctx.esperar(bridge, "document.querySelector('.editor figure.inserted-image img')", "a imagem entrar");

      await bridge.js(SALVAR);
      await PAUSA(900);
      const md = ctx.ler() || "";
      ctx.assert(md.includes('src="assets/'), `não gravou o asset:\n${md}`);
      novos = fs.readdirSync(`${ctx.vault}/assets`).filter(f => !antes.includes(f));
      ctx.assertEq(novos.length, 1, "devia ter criado um asset");
    } finally {
      fs.rmSync(origem, { force: true });
      novos.forEach(f => fs.rmSync(`${ctx.vault}/assets/${f}`, { force: true }));
    }
  },
});

cenarios.push({
  nome: "imagens: caminho vindo no text/html do gerenciador de arquivos (246)",
  async fn(bridge, ctx) {
    const fs = await import("node:fs");
    const os = await import("node:os");
    // Como o gerenciador de arquivos REALMENTE entrega, medido por sonda
    // num arrasto de verdade: `text/uri-list` anunciado e VAZIO, e o
    // caminho dentro do `text/html`, como texto de uma âncora. Nenhum
    // evento sintético anterior reproduzia isso — por isso o gesto
    // falhava com a suíte inteira verde.
    const origem = `${os.tmpdir()}/uitest via html ${Date.now()}.png`;
    fs.writeFileSync(origem, Buffer.from(PNG_IMAGEM_226, "base64"));
    const antes = fs.existsSync(`${ctx.vault}/assets`) ? fs.readdirSync(`${ctx.vault}/assets`) : [];
    let novos = [];
    try {
      ctx.escrever("---\ntitle: __uitest\n---\ntexto\n");
      await recarregar(bridge);
      await ctx.abrirPagina(bridge, ctx.nomePagina);
      await ctx.esperar(bridge, "document.querySelector('.editor__bloco')", "o bloco");

      const uri = "file://" + origem.split("/").map(encodeURIComponent).join("/");
      const html = `<a style="color: rgb(255, 255, 255);">${uri}</a>`;
      await bridge.js(`(() => {
        const alvo = document.querySelector('.editor__bloco');
        alvo.focus();
        const r = document.createRange();
        r.selectNodeContents(alvo); r.collapse(false);
        getSelection().removeAllRanges(); getSelection().addRange(r);
        const dt = new DataTransfer();
        dt.setData('text/uri-list', '');
        dt.setData('text/html', ${JSON.stringify(html)});
        alvo.dispatchEvent(new DragEvent('drop', { bubbles: true, cancelable: true, dataTransfer: dt }));
        return true;
      })()`);

      await ctx.esperar(bridge, "document.querySelectorAll('.image-modal__item').length===1", "o modal abrir pelo html");
      await bridge.js(`([...document.querySelectorAll('.modal__actions button')].find(b=>b.textContent.includes('Inserir')).click(), true)`);
      await ctx.esperar(bridge, "document.querySelector('.editor figure.inserted-image img')", "a imagem entrar");

      await bridge.js(SALVAR);
      await PAUSA(900);
      ctx.assert((ctx.ler() || "").includes('src="assets/'), "não gravou o asset");
      novos = fs.readdirSync(`${ctx.vault}/assets`).filter(f => !antes.includes(f));
      ctx.assertEq(novos.length, 1, "devia ter criado um asset");
    } finally {
      fs.rmSync(origem, { force: true });
      novos.forEach(f => fs.rmSync(`${ctx.vault}/assets/${f}`, { force: true }));
    }
  },
});

// ── ciclo 167: operar kanban e cronograma pelo teclado ───────────────

cenarios.push({
  nome: "teclado: Alt+setas movem card do kanban e barra do cronograma (167)",
  async fn(bridge, ctx) {
    ctx.escrever(
      '---\ntitle: __uitest\n---\n{{ type: "kanban" }}\ncolumns:\n- Todo\n- Done\nitems:\n- title: Card A\n  column: Todo\n{{ /kanban }}\n',
    );
    await recarregar(bridge);
    await ctx.abrirPagina(bridge, ctx.nomePagina);
    await ctx.esperar(bridge, "document.querySelector('.kanban__card')", "o board renderizar");

    // Alt+→ leva o card pra coluna seguinte. Sem Alt a seta navega.
    await bridge.js(`(() => {
      const card = document.querySelector('.kanban__card');
      card.focus();
      card.dispatchEvent(new KeyboardEvent('keydown', { key: 'ArrowRight', altKey: true, bubbles: true }));
      return true;
    })()`);
    await PAUSA(600);

    const colunas = await bridge.js(`[...document.querySelectorAll('.kanban__column')].map(c => ({
      titulo: c.querySelector('.kanban__col-title')?.textContent,
      cards: [...c.querySelectorAll('.kanban__card-title')].map(t => t.textContent),
    }))`);
    const done = colunas.find((c) => c.titulo === "Done");
    ctx.assert(done?.cards.includes("Card A"), `o card não mudou de coluna: ${JSON.stringify(colunas)}`);

    await bridge.js(SALVAR);
    await PAUSA(800);
    ctx.assert(ctx.ler().includes("column: Done"), "a coluna nova não foi pro disco");
  },
});

// ── ciclo 168: editar propriedade direto na consulta ─────────────────

cenarios.push({
  nome: "consulta: editar o campo na linha grava e some do recorte (168)",
  async fn(bridge, ctx) {
    // Uma spec de teste em backlog + uma consulta que só mostra backlog:
    // ao mudar o status pela linha, a página tem que SAIR da lista.
    const spec = "pages/__uitest-spec.md";
    const { writeFileSync, unlinkSync, existsSync } = await import("node:fs");
    const { join } = await import("node:path");
    const specPath = join(ctx.vault, spec);
    writeFileSync(specPath, "---\ntitle: Spec de teste\nstatus: backlog\n---\n# Spec\n");
    try {
      ctx.escrever(
        '---\ntitle: __uitest\n---\n{{ type: "query" }}\nwhere:\n- field: status\n  op: eq\n  value: backlog\nview: list\ncolumns:\n- status\n{{ /query }}\n',
      );
      await recarregar(bridge);
      await ctx.abrirPagina(bridge, ctx.nomePagina);
      await ctx.esperar(
        bridge,
        "document.body.textContent.includes('Spec de teste')",
        "a spec aparecer no recorte",
      );

      const abriu = await bridge.js(`(() => {
        const linha = [...document.querySelectorAll('.query-embed__row')]
          .find(r => r.textContent.includes('Spec de teste'));
        if (!linha) return 'a spec não virou linha do recorte';
        const campo = linha.querySelector('.query-embed__editavel');
        if (!campo) return 'a linha não tem campo editável';
        campo.click();
        return true;
      })()`);
      ctx.assertEq(abriu, true, String(abriu));
      await ctx.esperar(bridge, "document.querySelector('.query-embed__editar')", "o campo abrir");
      await bridge.js(`(() => {
        const inp = document.querySelector('.query-embed__editar');
        const set = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value').set;
        inp.focus();
        set.call(inp, 'done');
        inp.dispatchEvent(new Event('input', { bubbles: true }));
        inp.blur();
        return true;
      })()`);

      try {
        await ctx.esperar(
          bridge,
          "![...document.querySelectorAll('.query-embed__row')].some(r => r.textContent.includes('Spec de teste'))",
          "a spec sair do recorte depois de mudar o status",
          12000,
        );
      } catch (e) {
        const msg = await bridge.js(`document.querySelector('.query-embed__erro')?.textContent || null`);
        throw new Error(msg ? `${e.message}\n  o embed reportou: ${msg}` : e.message);
      }
      const conteudo = (await import("node:fs")).readFileSync(specPath, "utf8");
      ctx.assert(conteudo.includes("status: done"), `o status novo não foi pro disco:\n${conteudo}`);
    } finally {
      if (existsSync(specPath)) unlinkSync(specPath);
    }
  },
});

// ── ciclo 169: agrupamento e agregados ───────────────────────────────

// ── ciclo 217: leitura de consultas ──────────────────────────────────

cenarios.push({
  nome: "consulta: tabela alinhada, badges e janela virtualizada (217)",
  async fn(bridge, ctx) {
    const { mkdirSync, writeFileSync, rmSync } = await import("node:fs");
    const { join } = await import("node:path");
    const pasta = join(ctx.vault, "pages/__uitest-query");
    mkdirSync(pasta, { recursive: true });
    try {
      for (let i = 0; i < 101; i++) {
        writeFileSync(join(pasta, `q-${i}.md`), `---\ntitle: Consulta ${i}\npriority: alta\ntype: spec\n---\n# ${i}\n`);
      }
      ctx.escrever(
        '---\ntitle: __uitest\n---\n{{ type: "query" }}\nfrom: pages/__uitest-query\nview: table\ncolumns:\n- priority\n- type\nmax_height: 84\n{{ /query }}\n',
      );
      await recarregar(bridge);
      await ctx.abrirPagina(bridge, ctx.nomePagina);
      await ctx.esperar(bridge, "document.querySelectorAll('.query-embed__row').length > 0", "a primeira janela da consulta renderizar");

      const inicio = await bridge.js(`(() => {
        const area = document.querySelector('.query-embed__results');
        const th = document.querySelector('.query-embed__table th:nth-child(2)');
        const td = document.querySelector('.query-embed__table td:nth-child(2)');
        const chips = [...document.querySelectorAll('.query-embed__chip')];
        return { altura: area.getBoundingClientRect().height, rola: area.scrollHeight > area.clientHeight,
          alinhado: Math.abs(th.getBoundingClientRect().left - td.getBoundingClientRect().left) < 1,
          poucos: document.querySelectorAll('.query-embed__row').length < 30,
          cor: chips.length > 1 && chips[0].className === chips[2].className };
      })()`);
      ctx.assert(inicio.altura <= 84.5, `a área passou da altura configurada: ${inicio.altura}`);
      ctx.assert(inicio.rola, "a consulta longa devia rolar internamente");
      ctx.assert(inicio.alinhado, "o valor da coluna priority não alinhou com o cabeçalho");
      ctx.assert(inicio.poucos, "a virtualização montou linhas demais no DOM");
      ctx.assert(inicio.cor, "o mesmo valor de propriedade não recebeu o mesmo badge");

      // Índices montados antes de rolar: a janela precisa MUDAR, não só
      // conter o último item — que, na ordem do índice, pode já estar no
      // primeiro recorte.
      const antes = await bridge.js(`(() => [...document.querySelectorAll('[data-query-index]')].map((e) => +e.dataset.queryIndex))()`);
      await bridge.js(`(() => { const area = document.querySelector('.query-embed__results'); area.scrollTop = area.scrollHeight; area.dispatchEvent(new Event('scroll', { bubbles: true })); return true; })()`);
      await ctx.esperar(bridge, "[...document.querySelectorAll('[data-query-index]')].some((e) => +e.dataset.queryIndex === 100)", "a janela virtualizada alcançar o último resultado");

      const fim = await bridge.js(`(() => {
        const indices = [...document.querySelectorAll('[data-query-index]')].map((e) => +e.dataset.queryIndex);
        const area = document.querySelector('.query-embed__results');
        return { primeiro: Math.min(...indices), total: indices.length,
          altura: area.getBoundingClientRect().height };
      })()`);
      ctx.assert(fim.primeiro > Math.min(...antes), `a janela não avançou: começou em ${Math.min(...antes)} e continua em ${fim.primeiro}`);
      ctx.assert(fim.total < 30, `a virtualização montou linhas demais depois de rolar: ${fim.total}`);
      ctx.assert(fim.altura <= 84.5, `a área cresceu depois de rolar: ${fim.altura}`);
    } finally {
      rmSync(pasta, { recursive: true, force: true });
    }
  },
});

cenarios.push({
  nome: "consulta agrupada: cabeçalho por valor, contagem e recolher (169)",
  async fn(bridge, ctx) {
    ctx.escrever(
      '---\ntitle: __uitest\n---\n{{ type: "query" }}\nfrom: pages\ngroup_by: type\naggregate:\n- op: count\nview: list\n{{ /query }}\n',
    );
    await recarregar(bridge);
    await ctx.abrirPagina(bridge, ctx.nomePagina);
    await ctx.esperar(bridge, "document.querySelectorAll('.query-embed__grupo').length > 1", "os grupos aparecerem");

    const grupos = await bridge.js(`[...document.querySelectorAll('.query-embed__grupo')].map(g => ({
      nome: g.querySelector('.query-embed__grupo-nome')?.textContent,
      total: g.querySelector('.query-embed__grupo-total')?.textContent,
    }))`);
    ctx.assert(grupos.length >= 2, `esperava mais de um grupo; veio ${JSON.stringify(grupos)}`);
    ctx.assert(
      grupos.every((g) => Number(g.total) > 0),
      `todo grupo devia ter contagem: ${JSON.stringify(grupos)}`,
    );

    const linhasAntes = await bridge.js(`document.querySelectorAll('.query-embed__row').length`);
    await clicar(bridge, '.query-embed__grupo', "o grupo da consulta");
    await PAUSA(600);
    const linhasDepois = await bridge.js(`document.querySelectorAll('.query-embed__row').length`);
    ctx.assert(linhasDepois < linhasAntes, "recolher o grupo devia esconder as linhas dele");

    // O estado de recolhido é persistido no YAML do embed.
    await bridge.js(SALVAR);
    await PAUSA(800);
    ctx.assert(ctx.ler().includes("collapsed:"), `o recolhido não foi pro disco:\n${ctx.ler()}`);
  },
});

// ── ciclo 170: transclusão ───────────────────────────────────────────

cenarios.push({
  nome: "transclusão: embute a página alvo, a seção pedida e barra o ciclo (170)",
  async fn(bridge, ctx) {
    const { writeFileSync, unlinkSync, existsSync } = await import("node:fs");
    const { join } = await import("node:path");
    const alvo = join(ctx.vault, "pages/__uitest-alvo.md");
    writeFileSync(
      alvo,
      "---\ntitle: Alvo de teste\n---\n# Um\ntexto do um\n\n## Dois\ntexto do dois\n\n## Tres\ntexto do tres\n",
    );
    try {
      ctx.escrever(
        "---\ntitle: __uitest\n---\nantes\n\n![[Alvo de teste]]\n\n![[Alvo de teste#Dois]]\n\n![[__uitest]]\n\n![[Nao Existe]]\n",
      );
      await recarregar(bridge);
      await ctx.abrirPagina(bridge, ctx.nomePagina);
      await ctx.esperar(
        bridge,
        "document.querySelectorAll('.transclusao__corpo, .transclusao__vazia').length >= 4",
        "as transclusões resolverem",
      );

      const blocos = await bridge.js(`[...document.querySelectorAll('.transclusao')].map(t => ({
        origem: t.querySelector('.transclusao__origem')?.textContent || null,
        texto: (t.textContent || '').trim().slice(0, 80),
      }))`);

      ctx.assert(blocos[0].texto.includes("texto do um"), `a página inteira não entrou: ${JSON.stringify(blocos[0])}`);
      ctx.assert(blocos[0].texto.includes("texto do dois"), "faltou o resto da página");

      ctx.assert(blocos[1].texto.includes("texto do dois"), `a seção não entrou: ${JSON.stringify(blocos[1])}`);
      ctx.assert(!blocos[1].texto.includes("texto do tres"), "a seção pegou conteúdo além dela");
      ctx.assert(blocos[1].origem?.includes("Dois"), "o cabeçalho devia dizer qual seção");

      ctx.assert(blocos[2].texto.includes("não pode transcluir ela mesma"), "auto-transclusão devia ser barrada");
      ctx.assert(blocos[3].texto.includes("não existe ainda"), "alvo inexistente devia avisar");

      // O `.md` não muda por transcluir.
      ctx.assert(ctx.ler().includes("![[Alvo de teste]]"), "o markdown original foi alterado");
    } finally {
      if (existsSync(alvo)) unlinkSync(alvo);
    }
  },
});

// ── ciclo 163: configurar botão de ação pela interface ───────────────

cenarios.push({
  nome: "ações: configurar botão pelo modal grava no YAML (163)",
  async fn(bridge, ctx) {
    ctx.escrever(
      '---\ntitle: __uitest\n---\n{{ type: "actions" }}\nlayout: row\nbuttons: []\n{{ /actions }}\n',
    );
    await recarregar(bridge);
    await ctx.abrirPagina(bridge, ctx.nomePagina);
    await ctx.esperar(bridge, "document.querySelector('.actions-embed__add')", "o embed de ações renderizar");

    await bridge.js(`(() => { document.querySelector('.actions-embed__add').click(); return true; })()`);
    await ctx.esperar(bridge, "document.querySelector('.query-settings')", "o modal abrir");

    // Só os campos da ação escolhida aparecem: `open-page` não mostra
    // template/pasta/campo/valor.
    const rotulos = await bridge.js(
      `[...document.querySelectorAll('.query-settings__label')].map(l => l.textContent)`,
    );
    ctx.assert(rotulos.includes("Página"), `faltou o campo da ação escolhida: ${rotulos.join(", ")}`);
    ctx.assert(!rotulos.includes("Template"), `campo de outra ação apareceu: ${rotulos.join(", ")}`);

    await bridge.js(`(() => {
      const label = document.querySelector('.query-settings__input');
      const set = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value').set;
      set.call(label, 'Ir pro alvo');
      label.dispatchEvent(new Event('change', { bubbles: true }));
      return true;
    })()`);
    await PAUSA(500);
    await bridge.js(`(() => {
      const sel = [...document.querySelectorAll('.query-settings__select')].pop();
      const set = Object.getOwnPropertyDescriptor(HTMLSelectElement.prototype, 'value').set;
      set.call(sel, sel.options[1].value);
      sel.dispatchEvent(new Event('change', { bubbles: true }));
      return true;
    })()`);
    await PAUSA(600);

    await bridge.js(`(() => {
      document.querySelector('.modal-overlay .modal')
        .dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }));
      return true;
    })()`);
    await PAUSA(500);

    const botoes = await bridge.js(
      `[...document.querySelectorAll('.actions-embed__btn')].map(b => b.textContent.trim())`,
    );
    ctx.assert(botoes.some((b) => b.includes("Ir pro alvo")), `o botão não foi criado: ${botoes.join(", ")}`);

    await bridge.js(SALVAR);
    await PAUSA(800);
    const disco = ctx.ler();
    ctx.assert(disco.includes("Ir pro alvo"), `o botão não foi pro disco:\n${disco}`);
    ctx.assert(disco.includes("action: open-page"), `a ação não foi pro disco:\n${disco}`);
  },
});

// ── ciclo 176: id de bloco sob demanda ───────────────────────────────

cenarios.push({
  nome: "bloco: copiar referência grava ^id só naquela linha (176)",
  async fn(bridge, ctx) {
    ctx.escrever("---\ntitle: __uitest\n---\nprimeira linha\n\nsegunda linha\n\nterceira linha\n");
    await recarregar(bridge);
    await ctx.abrirPagina(bridge, ctx.nomePagina);
    await ctx.esperar(bridge, "document.querySelectorAll('[data-nav-block]').length >= 3", "os blocos aparecerem");

    // Entra em navegação no segundo bloco e pede a referência com "c".
    await bridge.js(ENTRAR_EM_NAVEGACAO("segunda linha"));
    await ctx.esperar(bridge, "document.querySelector('.editor__modo--navegacao')", "o modo virar NAVEGAÇÃO");
    await bridge.js(`(() => {
      const alvo = document.querySelector('.nav-mode__item-active') || document.activeElement;
      alvo.dispatchEvent(new KeyboardEvent('keydown', { key: 'c', bubbles: true, cancelable: true }));
      return true;
    })()`);
    await PAUSA(700);
    await bridge.js(SALVAR);
    await PAUSA(900);

    const disco = ctx.ler();
    ctx.assert(disco && disco.trim().length > 0, `o arquivo ficou vazio depois de salvar: ${JSON.stringify(disco)}`);
    const linhas = disco.split("\n");
    const comId = linhas.filter((l) => /\s\^[a-z0-9-]+$/.test(l));
    ctx.assertEq(comId.length, 1, `só a linha referenciada podia ganhar id:\n${disco}`);
    ctx.assert(comId[0].includes("segunda linha"), `o id foi pra linha errada:\n${disco}`);

    // O id é metadado: fica no DOM (senão sumiria do arquivo no próximo
    // salvamento, que recompõe o markdown a partir dele), mas sempre
    // dentro de `.bloco-id`, que o CSS deixa discreto — nunca solto no
    // meio do texto.
    const marcas = await bridge.js(`(() => {
      const editor = document.querySelector('.editor__wysiwyg');
      const dentroDeSpan = [...editor.querySelectorAll('.bloco-id')].map(s => s.textContent).join('');
      const todoTexto = editor.textContent || '';
      const forasoltos = todoTexto.split('^').length - 1 - (dentroDeSpan.split('^').length - 1);
      return { emSpan: dentroDeSpan, soltos: forasoltos };
    })()`);
    ctx.assert(marcas.emSpan.includes("^"), "o id devia estar num .bloco-id");
    ctx.assertEq(marcas.soltos, 0, "nenhum ^ pode ficar solto no texto");

    // Pedir de novo não gera id novo (idempotente).
    await bridge.js(`(() => {
      const alvo = [...document.querySelectorAll('[data-nav-block]')].find(b => b.textContent.includes('segunda linha'));
      alvo.focus();
      alvo.dispatchEvent(new KeyboardEvent('keydown', { key: 'c', bubbles: true }));
      return true;
    })()`);
    await PAUSA(700);
    await bridge.js(SALVAR);
    await PAUSA(900);
    const depois = ctx.ler();
    ctx.assertEq(
      depois.split("\n").filter((l) => /\s\^[a-z0-9-]+$/.test(l)).length,
      1,
      `pedir a referência duas vezes duplicou id:\n${depois}`,
    );
  },
});

// ── ciclo 178: destaque das regiões no nav-mode ──────────────────────

cenarios.push({
  nome: "nav-mode: as 4 regiões de topo mostram destaque visível (178)",
  async fn(bridge, ctx) {
    ctx.escrever("---\ntitle: __uitest\n---\n\nconteudo\n");
    await recarregar(bridge);
    await ctx.abrirPagina(bridge, ctx.nomePagina);

    // Entra no nav-mode pelo nível das regiões.
    await bridge.js(`(() => {
      const root = document.querySelector('.app-root');
      root.focus();
      root.dispatchEvent(new KeyboardEvent('keydown', { key: 'ArrowDown', bubbles: true }));
      return true;
    })()`);
    await PAUSA(500);

    // Percorre as regiões e mede o destaque de cada uma. O editor era a
    // que não mostrava nada: os filhos dele têm fundo opaco e cobriam o
    // `background` e o `box-shadow: inset`.
    const vistas = {};
    for (let i = 0; i < 6; i++) {
      const atual = await bridge.js(`(() => {
        const el = document.querySelector('.nav-mode__item-active');
        if (!el) return null;
        const depois = getComputedStyle(el, '::after');
        const propria = getComputedStyle(el);
        return {
          item: el.getAttribute('data-nav-item'),
          raiz: el.getAttribute('data-nav-parent') === 'root',
          overlay: parseFloat(depois.borderTopWidth) || 0,
          sombra: propria.boxShadow !== 'none',
        };
      })()`);
      if (atual?.item) vistas[atual.item] = atual;
      await bridge.js(`(() => {
        document.querySelector('.app-root')
          .dispatchEvent(new KeyboardEvent('keydown', { key: 'ArrowDown', bubbles: true }));
        return true;
      })()`);
      await PAUSA(300);
    }

    for (const regiao of ["header", "sidebar", "tabbar", "editor"]) {
      const v = vistas[regiao];
      ctx.assert(v, `a região "${regiao}" não foi alcançada: ${Object.keys(vistas).join(", ")}`);
      ctx.assert(
        v.overlay > 0,
        `a região "${regiao}" ficou sem destaque desenhado por cima (overlay=${v.overlay})`,
      );
    }
  },
});

// ── ciclo 179: foco volta ao fechar o modal ──────────────────────────

cenarios.push({
  nome: "nav-mode: fechar modal devolve o foco e as setas voltam a andar (179)",
  async fn(bridge, ctx) {
    ctx.escrever(
      '---\ntitle: __uitest\n---\n{{ type: "actions" }}\nlayout: row\nbuttons:\n- label: Abrir\n  action: open-page\n  path: pages/__uitest.md\n{{ /actions }}\n',
    );
    await recarregar(bridge);
    await ctx.abrirPagina(bridge, ctx.nomePagina);
    await ctx.esperar(bridge, "document.querySelector('.actions-embed__add')", "o embed renderizar");

    const tecla = (k, ctrl = false) => `(() => {
      document.querySelector('.app-root').dispatchEvent(
        new KeyboardEvent('keydown', { key: ${JSON.stringify(k)}, ctrlKey: ${ctrl}, bubbles: true }));
      return true;
    })()`;

    await bridge.js(`(() => { document.querySelector('.editor__wysiwyg')?.focus(); return true; })()`);
    await bridge.js(tecla(".", true));
    await PAUSA(500);

    // Anda até o "+ ação" e abre o modal com Enter.
    for (let i = 0; i < 10; i++) {
      const atual = await bridge.js(`document.activeElement?.getAttribute('data-nav-item')`);
      if (atual === "actions-add") break;
      await bridge.js(tecla("ArrowRight"));
      await PAUSA(200);
    }
    const antes = await bridge.js(`document.activeElement?.getAttribute('data-nav-item')`);
    ctx.assertEq(antes, "actions-add", "não cheguei no botão de adicionar ação");

    await bridge.js(tecla("Enter"));
    await ctx.esperar(bridge, "document.querySelector('.modal-overlay')", "o modal abrir");

    await bridge.js(`(() => {
      document.querySelector('.modal-overlay .modal')
        .dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }));
      return true;
    })()`);
    await PAUSA(600);

    // O bug: o foco caía num <div> sem data-nav-item e o nav-mode
    // ficava mudo dali em diante.
    const depois = await bridge.js(`document.activeElement?.getAttribute('data-nav-item')`);
    ctx.assertEq(depois, "actions-add", "o foco não voltou pro botão que abriu o modal");

    await bridge.js(tecla("ArrowLeft"));
    await PAUSA(400);
    const andou = await bridge.js(`document.activeElement?.getAttribute('data-nav-item')`);
    ctx.assert(andou && andou !== "actions-add", `as setas não voltaram a andar (parou em ${andou})`);
  },
});

// ── ciclo 180: barra de título própria ───────────────────────────────

cenarios.push({
  nome: "janela: controles próprios no header e faixas de resize (180)",
  async fn(bridge, ctx) {
    ctx.escrever("---\ntitle: __uitest\n---\n\nconteudo\n");
    await recarregar(bridge);

    const chrome = await bridge.js(`({
      controles: [...document.querySelectorAll('.window-controls__btn')].map(b => b.title),
      faixas: document.querySelectorAll('.window-resize').length,
      arrasto: !!document.querySelector('header[data-tauri-drag-region]'),
    })`);
    ctx.assertEq(chrome.controles.length, 3, `esperava minimizar/maximizar/fechar: ${chrome.controles}`);
    ctx.assert(chrome.controles.includes("Fechar"), `faltou o botão de fechar: ${chrome.controles}`);
    ctx.assertEq(chrome.faixas, 8, "faltam faixas de redimensionar (8 direções)");
    ctx.assert(chrome.arrasto, "o header precisa ser área de arraste da janela");

    // A permissão é o que realmente faz o arraste funcionar: o conjunto
    // `core:default` do Tauri 2 NÃO inclui `allow-start-dragging`, então
    // o atributo existia e o arraste era negado em silêncio.
    const permissao = await bridge.js(`(async () => {
      try {
        await window.__TAURI_INTERNALS__.invoke('plugin:window|start_dragging', {});
        return { permitido: true };
      } catch (e) {
        return { permitido: false, erro: String(e) };
      }
    })()`);
    ctx.assert(
      permissao.permitido,
      `start_dragging está bloqueado — falta a permissão na capability: ${permissao.erro}`,
    );

    // O arraste tem que pegar na maior parte do header, não só num vão
    // entre dois botões.
    const cobertura = await bridge.js(`(() => {
      // A barra do topo é a das abas com os controles (ciclo 533).
      const h = document.querySelector('.app-topo');
      const r = h.getBoundingClientRect();
      const y = Math.round(r.top + r.height / 2);
      let arrastaveis = 0, total = 0;
      for (let frac = 0.02; frac < 1; frac += 0.04) {
        const el = document.elementFromPoint(Math.round(r.left + r.width * frac), y);
        total++;
        if (el && el.hasAttribute && el.hasAttribute('data-tauri-drag-region')) arrastaveis++;
      }
      return { arrastaveis, total };
    })()`);
    ctx.assert(
      cobertura.arrastaveis / cobertura.total > 0.5,
      `pouca área de arraste no header: ${cobertura.arrastaveis}/${cobertura.total}`,
    );

    // Maximizar e restaurar de verdade, pelo comando que o botão chama.
    // O comando volta assim que PEDE ao gerenciador de janelas; o estado
    // real só chega um quadro depois. Conferir na hora dá falso negativo
    // intermitente — daí o polling curto.
    const ciclo = await bridge.js(`(async () => {
      const eh = () => window.__TAURI_INTERNALS__.invoke('window_is_maximized', {});
      const aguardar = async (esperado) => {
        for (let i = 0; i < 30; i++) {
          if (await eh() === esperado) return esperado;
          await new Promise((r) => setTimeout(r, 50));
        }
        return await eh();
      };
      const inicio = await eh();
      const tamanho = () => innerWidth + 'x' + innerHeight;
      const tamanhoAntes = tamanho();
      const depois = await window.__TAURI_INTERNALS__.invoke('window_toggle_maximize', {});
      const conferido = await aguardar(depois);
      const tamanhoDepois = tamanho();
      await window.__TAURI_INTERNALS__.invoke('window_toggle_maximize', {});
      const final = await aguardar(inicio);
      return { inicio, depois, conferido, final, tamanhoAntes, tamanhoDepois, larguraAntes: parseInt(tamanhoAntes), tela: screen.availWidth };
    })()`);
    // O gerenciador IGNOROU o pedido (ciclo 455): nem o estado nem o
    // tamanho mudaram. Medido no Hyprland, com a janela encaixada em meia
    // tela (979×832 de 2048): o GTK diz "maximizada", e restaurar não
    // desfaz o encaixe. Isso é do gerenciador, não do app — mas também
    // não é um maximizar conferido.
    if (ciclo.conferido !== ciclo.depois && ciclo.tamanhoAntes === ciclo.tamanhoDepois) {
      ctx.naoSeAplica(
        `o gerenciador de janelas ignorou o pedido de ${ciclo.depois ? "maximizar" : "restaurar"} ` +
          `(estado e tamanho ${ciclo.tamanhoAntes} iguais depois) — janela encaixada num gerenciador em mosaico?`,
      );
    }
    // A outra cara do mesmo encaixe (medida em 2026-10-25, Hyprland): a
    // janela encaixada em meia tela (913 de 1838) é "maximizada" pro GTK;
    // pedir pra restaurar faz o gerenciador ESTICAR a janela, e o estado
    // continua "maximizada". O tamanho muda, então a regra de cima não
    // pega — mas é o mesmo gerenciador decidindo, não o app.
    if (ciclo.inicio === true && ciclo.conferido !== ciclo.depois && ciclo.larguraAntes < ciclo.tela * 0.9) {
      ctx.naoSeAplica(
        `a janela encaixada (${ciclo.tamanhoAntes} de ${ciclo.tela} de largura) é "maximizada" pro GTK, e o gerenciador ` +
          `respondeu ao restaurar esticando-a (${ciclo.tamanhoDepois}) — janela encaixada num gerenciador em mosaico?`,
      );
    }
    ctx.assertEq(ciclo.depois, !ciclo.inicio, "alternar devia inverter o estado");
    ctx.assertEq(ciclo.conferido, ciclo.depois, "o estado devolvido tem que bater com o real");
    ctx.assertEq(ciclo.final, ciclo.inicio, "a janela devia ter voltado como estava");

    // O ícone do botão acompanha o estado.
    const icone = await bridge.js(`(() => {
      const b = [...document.querySelectorAll('.window-controls__btn')][1];
      return b.title;
    })()`);
    ctx.assert(["Maximizar", "Restaurar"].includes(icone), `título inesperado no botão: ${icone}`);
  },
});

// ── ciclo 181: novo bloco pelo teclado ───────────────────────────────

cenarios.push({
  nome: "blocos: 'n' abre bloco novo com o menu / pronto (181)",
  async fn(bridge, ctx) {
    ctx.escrever("---\ntitle: __uitest\n---\nprimeira linha\n\nsegunda linha\n");
    await recarregar(bridge);
    await ctx.abrirPagina(bridge, ctx.nomePagina);
    await ctx.esperar(bridge, "document.querySelectorAll('[data-nav-block]').length >= 2", "os blocos aparecerem");

    // Entra no modo de navegação e pede um bloco novo.
    await bridge.js(ENTRAR_EM_NAVEGACAO("primeira"));
    await ctx.esperar(bridge, "document.querySelector('.editor__modo--navegacao')", "o modo virar NAVEGAÇÃO");
    await bridge.js(`(() => {
      const alvo = document.querySelector('.nav-mode__item-active') || document.activeElement;
      alvo.dispatchEvent(new KeyboardEvent('keydown', { key: 'n', bubbles: true, cancelable: true }));
      return true;
    })()`);
    await ctx.esperar(bridge, "document.querySelector('.slash-menu')", "o menu / abrir junto");

    // Ciclo 185: idem pro bloco de texto — foi aqui que o retângulo azul
    // apareceu preso na captura do usuário.
    ctx.assertEq(
      await bridge.js(`document.querySelectorAll('.nav-mode__item-active').length`),
      0,
      "o destaque do nav-mode devia ter saído ao entrar em digitação",
    );

    // O menu traz tudo que o `/` traz — inclusive os embeds.
    const itens = await bridge.js(
      `[...document.querySelectorAll('.slash-menu__item-label')].map(e => e.textContent)`,
    );
    ctx.assert(itens.includes("Kanban"), `o menu devia ter os embeds: ${itens.join(", ")}`);
    ctx.assert(itens.includes("Título 1"), `o menu devia ter os blocos de markdown: ${itens.join(", ")}`);

    // Escolher um item insere de verdade no bloco novo, sem tocar no
    // que já existia.
    await bridge.js(`(() => {
      const item = [...document.querySelectorAll('.slash-menu__item')].find(i => i.textContent.includes('Destaque'));
      item.click();
      return true;
    })()`);
    await ctx.esperar(bridge, "document.querySelector('.callout')", "o embed escolhido aparecer");

    await bridge.js(SALVAR);
    await PAUSA(900);
    const disco = ctx.ler();
    ctx.assert(disco.includes("primeira linha"), `o texto anterior se perdeu:\n${disco}`);
    ctx.assert(disco.includes("segunda linha"), `o texto seguinte se perdeu:\n${disco}`);
    ctx.assert(disco.includes('{{ type: "callout" }}'), `o embed novo não foi pro disco:\n${disco}`);
  },
});

// ── ciclo 184: 'n' sobre embed e Escape cancelando ───────────────────

cenarios.push({
  nome: "blocos: 'n' funciona sobre embed e Escape cancela sem deixar '/' (184)",
  async fn(bridge, ctx) {
    ctx.escrever(
      '---\ntitle: __uitest\n---\ntexto antes\n\n{{ type: "callout" }}\nvariant: info\ntitle: Nota\nbody: |\n  Corpo.\n{{ /callout }}\n',
    );
    await recarregar(bridge);
    await ctx.abrirPagina(bridge, ctx.nomePagina);
    await ctx.esperar(bridge, "document.querySelector('.callout')", "o embed renderizar");

    // 1) 'n' com um controle do EMBED focado abre bloco novo depois dele.
    await bridge.js(`(() => {
      const alvo = document.querySelector('[data-nav-parent^="embed-"]');
      alvo.focus();
      alvo.dispatchEvent(new KeyboardEvent('keydown', { key: 'n', bubbles: true }));
      return true;
    })()`);
    await ctx.esperar(bridge, "document.querySelector('.slash-menu')", "o menu / abrir a partir do embed");

    // Ciclo 185: abrir o bloco novo ENCERRA a sessão de nav-mode — o
    // destaque azul não pode ficar aceso no bloco de origem.
    ctx.assertEq(
      await bridge.js(`document.querySelectorAll('.nav-mode__item-active').length`),
      0,
      "o destaque do nav-mode devia ter saído ao entrar em digitação",
    );

    // 2) Escape cancela: fecha o menu E não deixa o "/" no texto.
    await bridge.js(`(() => {
      const alvo = document.activeElement.closest('.editor__wysiwyg') || document.querySelector('.editor__wysiwyg');
      alvo.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }));
      return true;
    })()`);
    await PAUSA(700);
    ctx.assertEq(
      await bridge.js(`!!document.querySelector('.slash-menu')`),
      false,
      "o menu devia ter fechado",
    );

    await bridge.js(SALVAR);
    await PAUSA(900);
    const disco = ctx.ler();
    ctx.assert(!/^\/\s*$/m.test(disco), `sobrou um "/" solto no arquivo:\n${disco}`);
    ctx.assert(disco.includes("texto antes"), `o texto se perdeu:\n${disco}`);
    ctx.assert(disco.includes('{{ type: "callout" }}'), `o embed se perdeu:\n${disco}`);
  },
});

// ── ciclo 186: desfazer que entende de blocos ────────────────────────

cenarios.push({
  nome: "desfazer: inserir embed logo depois de digitar volta um passo só (186)",
  async fn(bridge, ctx) {
    ctx.escrever("---\ntitle: __uitest\n---\nlinha base\n");
    await recarregar(bridge);
    await ctx.abrirPagina(bridge, ctx.nomePagina);
    await ctx.esperar(bridge, "document.querySelector('.editor__wysiwyg')", "o editor abrir");

    // Digita e, SEM esperar a janela de agrupamento fechar, insere um
    // embed. Era aqui que o estado pré-inserção sumia do histórico.
    await bridge.js(`(() => {
      const seg = document.querySelector('.editor__wysiwyg');
      const ed = seg.lastElementChild || seg;
      ed.focus();
      const r = document.createRange();
      r.selectNodeContents(ed);
      r.collapse(false);
      const s = getSelection(); s.removeAllRanges(); s.addRange(r);
      document.execCommand('insertText', false, ' editado');
      return true;
    })()`);
    await PAUSA(200);

    // Parágrafo novo + "/": o menu só abre com a barra no começo de uma
    // linha, igual ao uso real.
    await bridge.js(`(() => {
      document.execCommand('insertParagraph', false);
      document.execCommand('insertText', false, '/');
      return true;
    })()`);
    await ctx.esperar(bridge, "document.querySelector('.slash-menu')", "o menu / abrir");
    await bridge.js(`(() => {
      const item = [...document.querySelectorAll('.slash-menu__item')].find(i => i.textContent.includes('Destaque'));
      item.click();
      return true;
    })()`);
    await ctx.esperar(bridge, "document.querySelector('.callout')", "o embed aparecer");

    // Ctrl+Z: tem que tirar o embed e MANTER o texto digitado.
    await bridge.js(`(() => {
      document.querySelector('.editor__bloco[contenteditable="true"]')
        .dispatchEvent(new KeyboardEvent('keydown', { key: 'z', ctrlKey: true, bubbles: true }));
      return true;
    })()`);
    await PAUSA(900);
    ctx.assertEq(
      await bridge.js(`!!document.querySelector('.callout')`),
      false,
      "o embed devia ter sumido com o desfazer",
    );

    await bridge.js(SALVAR);
    await PAUSA(900);
    const disco = ctx.ler();
    ctx.assert(!disco.includes('{{ type: "callout" }}'), `o embed voltou pro disco:\n${disco}`);
    ctx.assert(
      disco.includes("linha base editado"),
      `desfazer comeu a digitação junto — devia ter voltado UM passo só:\n${disco}`,
    );
  },
});

// ── ciclo 188: busca que enxerga dentro dos embeds ───────────────────

cenarios.push({
  nome: "busca: resultado de dentro de embed diz o tipo e leva até ele (188)",
  async fn(bridge, ctx) {
    ctx.escrever(
      '---\ntitle: __uitest\n---\ntexto solto sem o termo\n\n' +
        '{{ type: "kanban" }}\ncolumns:\n- Backlog\n- Feito\nitems:\n' +
        '- title: Zarabatana singular\n  column: Feito\n{{ /kanban }}\n',
    );
    await recarregar(bridge);
    await ctx.abrirPagina(bridge, ctx.nomePagina);
    await ctx.esperar(bridge, "document.querySelector('.embed-kanban')", "o kanban renderizar");

    // Busca pela sidebar por um termo que SÓ existe dentro do embed.
    await bridge.js(`(() => {
      const campo = document.querySelector('input[placeholder*="Buscar"]');
      const setter = Object.getOwnPropertyDescriptor(window.HTMLInputElement.prototype, 'value').set;
      campo.focus();
      setter.call(campo, 'Zarabatana');
      // InputEvent, e nao Event: o handler do Yew e Callback<InputEvent>
      // e um Event simples nao chega nele.
      campo.dispatchEvent(new InputEvent('input', { bubbles: true }));
      return true;
    })()`);
    await ctx.esperar(
      bridge,
      "document.querySelector('.sidebar-item__origem')",
      "o resultado mostrar de que embed veio",
    );

    const origem = await bridge.js(`document.querySelector('.sidebar-item__origem').textContent`);
    ctx.assert(
      origem.includes("Kanban") && origem.includes("Feito"),
      `a origem devia dizer o tipo e a coluna, veio: ${origem}`,
    );

    // Clicar leva até o embed e destaca.
    await bridge.js(`(() => {
      document.querySelector('.sidebar-item__origem').closest('.sidebar-item').click();
      return true;
    })()`);
    await ctx.esperar(
      bridge,
      "document.querySelector('.busca-alvo')",
      "o embed do resultado ser destacado",
    );
    ctx.assertEq(
      await bridge.js(`document.querySelector('.busca-alvo').classList.contains('embed-kanban')`),
      true,
      "o destaque devia estar no kanban",
    );
  },
});

// ── ciclo 190: aviso de mudança externa ──────────────────────────────

/// Digita no fim do editor, deixando a página com edição pendente.
const DIGITAR_NO_FIM = (texto) => `(() => {
  const seg = document.querySelector('.editor__wysiwyg');
  const ed = seg.lastElementChild || seg;
  ed.focus();
  const r = document.createRange();
  r.selectNodeContents(ed);
  r.collapse(false);
  const s = getSelection(); s.removeAllRanges(); s.addRange(r);
  document.execCommand('insertText', false, ${JSON.stringify(texto)});
  return true;
})()`;

cenarios.push({
  nome: "conflito: barra de decisão com edição pendente, e o diff mostra os dois lados (190)",
  async fn(bridge, ctx) {
    ctx.escrever("---\ntitle: __uitest\n---\nlinha um\nlinha dois\nlinha tres\n");
    await recarregar(bridge);
    await ctx.abrirPagina(bridge, ctx.nomePagina);
    // O contêiner existe antes dos blocos: esperar por ele e digitar em
    // seguida é corrida, e aparecia como "a página não ficou suja".
    await ctx.esperar(bridge, "document.querySelector('.editor__bloco')", "o bloco existir");

    await bridge.js(DIGITAR_NO_FIM(" MEU TEXTO"));
    await ctx.esperar(bridge, "document.querySelector('.editor__dirty')", "a página ficar suja");

    // Alguém escreve no arquivo por fora — é o que o CLI faz.
    ctx.escrever("---\ntitle: __uitest\n---\nlinha um\nlinha dois DO DISCO\nlinha tres\n");
    await ctx.esperar(bridge, "document.querySelector('.conflito')", "a barra de conflito aparecer", 12000);

    const botoes = await bridge.js(
      `[...document.querySelectorAll('.conflito button')].map(b => b.textContent)`,
    );
    ctx.assertEq(botoes.length, 3, `a barra devia ter 3 ações, veio: ${botoes.join(" | ")}`);

    // O diff tem que mostrar OS DOIS lados — foi o bug achado na
    // validação: comparando `content_md` o texto digitado não aparecia.
    await bridge.js(`(() => { document.querySelector('.conflito button').click(); return true; })()`);
    await ctx.esperar(bridge, "document.querySelector('.conflito__l')", "o diff abrir");
    const linhas = await bridge.js(
      `[...document.querySelectorAll('.conflito__l')].map(e => e.textContent)`,
    );
    ctx.assert(
      linhas.some((l) => l.startsWith("-") && l.includes("MEU TEXTO")),
      `o diff devia mostrar o que EU escrevi: ${linhas.join(" | ")}`,
    );
    ctx.assert(
      linhas.some((l) => l.startsWith("+") && l.includes("DO DISCO")),
      `o diff devia mostrar o que veio do disco: ${linhas.join(" | ")}`,
    );

    // Recarregar traz o disco e limpa o estado de edição.
    await bridge.js(`(() => {
      [...document.querySelectorAll('.conflito button')]
        .find(b => b.textContent.includes('Recarregar')).click();
      return true;
    })()`);
    await PAUSA(1200);
    ctx.assertEq(await bridge.js(`!!document.querySelector('.conflito')`), false, "a barra devia sumir");
    ctx.assertEq(await bridge.js(`!!document.querySelector('.editor__dirty')`), false, "não devia sobrar edição pendente");
    const texto = await bridge.js(`document.querySelector('.editor__wysiwyg').innerText`);
    ctx.assert(texto.includes("DO DISCO"), `devia ter trazido o disco: ${texto}`);
    ctx.assert(!texto.includes("MEU TEXTO"), `devia ter descartado o meu: ${texto}`);
  },
});

cenarios.push({
  nome: "conflito: sem edição pendente recarrega sozinho, sem barra (190)",
  async fn(bridge, ctx) {
    ctx.escrever("---\ntitle: __uitest\n---\nantes\n");
    await recarregar(bridge);
    await ctx.abrirPagina(bridge, ctx.nomePagina);
    await ctx.esperar(bridge, "document.querySelector('.editor__wysiwyg')", "o editor abrir");

    ctx.escrever("---\ntitle: __uitest\n---\ndepois, vindo de fora\n");
    await ctx.esperar(
      bridge,
      "document.querySelector('.editor__wysiwyg').innerText.includes('vindo de fora')",
      "a página recarregar sozinha",
      12000,
    );
    ctx.assertEq(
      await bridge.js(`!!document.querySelector('.conflito')`),
      false,
      "sem edição pendente não deve pedir decisão nenhuma",
    );
  },
});

// ── ciclo 191: wikilink em código inline e clique por título ─────────

cenarios.push({
  nome: "wikilink: exemplo em código inline não vira link, e clique resolve por título do frontmatter (191)",
  async fn(bridge, ctx) {
    // `grafo.md` tem `title: Grafo do Vault` no frontmatter e nome de
    // ARQUIVO diferente — era exatamente o caso que não abria.
    ctx.escrever(
      "---\ntitle: __uitest\n---\n\n" +
        "A sintaxe `[[Página]]` cria um link.\n\n" +
        "Este é de verdade: [[Grafo do Vault]]\n",
    );
    await recarregar(bridge);
    await ctx.abrirPagina(bridge, ctx.nomePagina);
    await ctx.esperar(bridge, "document.querySelector('.editor__wysiwyg a')", "o link renderizar");

    const texto = await bridge.js(`document.querySelector('.editor__wysiwyg').innerText`);
    ctx.assert(
      texto.includes("[[Página]]"),
      `o exemplo em código inline devia continuar literal: ${texto}`,
    );
    ctx.assert(!texto.includes("anotadinho://"), `a URL interna vazou pra tela: ${texto}`);

    const links = await bridge.js(
      `[...document.querySelectorAll('.editor__wysiwyg a')].map(a => a.textContent)`,
    );
    ctx.assertEq(links.length, 1, `devia haver 1 link só, veio: ${links.join(" | ")}`);

    // Clicar abre a página cujo TÍTULO casa, mesmo com nome de arquivo
    // diferente.
    await clicar(bridge, '.editor__wysiwyg a', "o link no corpo");
    await ctx.esperar(
      bridge,
      `(document.querySelector('.editor__title')||{}).textContent === 'Grafo do Vault'`,
      "a página alvo abrir",
    );
  },
});

// ── ciclo 192: alias e barra literal no wikilink ─────────────────────

cenarios.push({
  nome: "wikilink: alias mostra o texto, aponta pro alvo e sobrevive à gravação (192)",
  async fn(bridge, ctx) {
    ctx.escrever(
      "---\ntitle: __uitest\n---\n\n" +
        "com alias: [[pages/produto/grafo.md|o grafo do vault]]\n\n" +
        "sem alias: [[Missão]]\n",
    );
    await recarregar(bridge);
    await ctx.abrirPagina(bridge, ctx.nomePagina);
    await ctx.esperar(bridge, "document.querySelector('.editor__wysiwyg a')", "os links renderizarem");

    const links = await bridge.js(
      `[...document.querySelectorAll('.editor__wysiwyg a')].map(a => a.textContent)`,
    );
    ctx.assertEq(links[0], "o grafo do vault", `o texto devia ser o alias, veio: ${links[0]}`);
    ctx.assertEq(links[1], "Missão", `sem alias o texto é o alvo, veio: ${links[1]}`);

    // Gravar NÃO pode perder o alvo — era o que acontecia antes: a
    // reconstrução usava só o texto visível e sobrava [[o grafo do vault]].
    await bridge.js(SALVAR);
    await PAUSA(900);
    const disco = ctx.ler();
    ctx.assert(
      disco.includes("[[pages/produto/grafo.md|o grafo do vault]]"),
      `o alias não sobreviveu à gravação:\n${disco}`,
    );
    ctx.assert(disco.includes("[[Missão]]"), `o link sem alias mudou:\n${disco}`);

    // E clicar leva pro alvo, não pro texto.
    await clicar(bridge, '.editor__wysiwyg a', "o link no corpo");
    await ctx.esperar(
      bridge,
      `(document.querySelector('.editor__title')||{}).textContent === 'Grafo do Vault'`,
      "o alvo do alias abrir",
    );
  },
});

cenarios.push({
  nome: "wikilink: arquivo com barra no nome abre escapado e também sem escape (192)",
  async fn(bridge, ctx) {
    // `|` é nome de arquivo válido no POSIX — este é o guardrail.
    const estranho = `${ctx.vault}/pages/com|barra.md`;
    const fs = await import("node:fs");
    fs.writeFileSync(estranho, "---\ntitle: Com Barra\n---\nsou o arquivo esquisito\n");
    try {
      ctx.escrever(
        "---\ntitle: __uitest\n---\n\n" +
          "escapado: [[com\\|barra]]\n\n" +
          "sem escape: [[com|barra]]\n",
      );
      await recarregar(bridge);
      await ctx.abrirPagina(bridge, ctx.nomePagina);
      await ctx.esperar(bridge, "document.querySelector('.editor__wysiwyg a')", "os links renderizarem");

      const textos = await bridge.js(
        `[...document.querySelectorAll('.editor__wysiwyg a')].map(a => a.textContent)`,
      );
      ctx.assertEq(textos[0], "com|barra", `escapado devia exibir o nome inteiro, veio: ${textos[0]}`);
      ctx.assertEq(textos[1], "barra", `sem escape a barra vira alias, veio: ${textos[1]}`);

      // O escapado abre.
      await bridge.js(`(() => { document.querySelectorAll('.editor__wysiwyg a')[0].click(); return true; })()`);
      await ctx.esperar(
        bridge,
        `(document.querySelector('.editor__title')||{}).textContent === 'Com Barra'`,
        "o alvo escapado abrir",
      );

      // E o SEM escape também, pela rede de segurança: o alvo "com" não
      // existe, então a string inteira é tentada antes de desistir.
      await ctx.abrirPagina(bridge, ctx.nomePagina);
      await ctx.esperar(bridge, "document.querySelector('.editor__wysiwyg a')", "voltar pra página de teste");
      await bridge.js(`(() => { document.querySelectorAll('.editor__wysiwyg a')[1].click(); return true; })()`);
      await ctx.esperar(
        bridge,
        `(document.querySelector('.editor__title')||{}).textContent === 'Com Barra'`,
        "a rede de segurança abrir o arquivo mesmo sem escape",
      );
    } finally {
      fs.rmSync(estranho, { force: true });
    }
  },
});

// ── ciclo 175: manipular bloco pelo teclado ──────────────────────────

/// Entra no modo de navegação de blocos com o primeiro bloco focado.
const FOCAR_PRIMEIRO_BLOCO = `(() => {
  const seg = document.querySelector('.editor__wysiwyg');
  const b = seg.children[0];
  b.focus();
  const ed = b;
  const r = document.createRange();
  r.selectNodeContents(b); r.collapse(false);
  const s = getSelection(); s.removeAllRanges(); s.addRange(r);
  ed.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }));
  return true;
})()`;

const TECLA_NO_BLOCO = (key, alt = false) => `(() => {
  const alvo = document.querySelector('.nav-mode__item-active') || document.activeElement;
  alvo.dispatchEvent(new KeyboardEvent('keydown', { key: ${JSON.stringify(key)}, altKey: ${alt}, bubbles: true }));
  return true;
})()`;

cenarios.push({
  nome: "blocos: mover, duplicar e apagar pelo teclado (175)",
  async fn(bridge, ctx) {
    ctx.escrever("---\ntitle: __uitest\n---\nalfa\n\nbeta\n\ngama\n");
    await recarregar(bridge);
    await ctx.abrirPagina(bridge, ctx.nomePagina);
    await ctx.esperar(bridge, "document.querySelector('.editor__wysiwyg')", "o editor abrir");

    const linhas = () =>
      bridge.js(`[...document.querySelectorAll('[data-nav-block]')].map(e => e.textContent.trim())`);

    await bridge.js(FOCAR_PRIMEIRO_BLOCO);
    await ctx.esperar(bridge, "document.querySelector('.nav-mode__item-active')", "o bloco ficar destacado");
    ctx.assertEq((await linhas()).join(","), "alfa,beta,gama", "estado inicial");

    // Desce o primeiro: alfa vai pro meio.
    await bridge.js(TECLA_NO_BLOCO("ArrowDown", true));
    await PAUSA(400);
    ctx.assertEq((await linhas()).join(","), "beta,alfa,gama", "Alt+↓ devia trocar com o de baixo");

    // Sobe de volta.
    await bridge.js(TECLA_NO_BLOCO("K"));
    await PAUSA(400);
    ctx.assertEq((await linhas()).join(","), "alfa,beta,gama", "K devia devolver pro topo");

    // Duplica.
    await bridge.js(TECLA_NO_BLOCO("y"));
    await PAUSA(400);
    ctx.assertEq((await linhas()).join(","), "alfa,alfa,beta,gama", "y devia duplicar logo abaixo");

    // Apaga a cópia (o foco ficou nela).
    await bridge.js(TECLA_NO_BLOCO("d"));
    await PAUSA(400);
    ctx.assertEq((await linhas()).join(","), "alfa,beta,gama", "d devia apagar o bloco focado");

    // E o foco continua num bloco, pra dar pra encadear.
    ctx.assertEq(
      await bridge.js(`!!document.querySelector('.nav-mode__item-active')`),
      true,
      "o foco não pode se perder depois de apagar",
    );

    // O disco tem que refletir a ordem final.
    await bridge.js(TECLA_NO_BLOCO("ArrowDown", true));
    await PAUSA(400);
    await bridge.js(SALVAR);
    await PAUSA(900);
    const disco = ctx.ler();
    const corpo = disco.split("---")[2].trim();
    ctx.assert(
      corpo.startsWith("beta"),
      `a reordenação não chegou no arquivo:\n${corpo}`,
    );
  },
});

cenarios.push({
  nome: "abrir uma página com conteúdo não dispara gravação vazia sozinha (248)",
  async fn(bridge, ctx) {
    // Reprodução do que apareceu de verdade: abrir QUALQUER página com
    // conteúdo real, sem tocar em nada, e esperar passar da janela do
    // autosave (3s) — nenhuma edição do usuário no meio. Se algo (troca
    // de página, reinjeção de segmento) disparar um `oninput` espúrio
    // com markdown vazio nesse intervalo, o autosave tentava gravar por
    // cima: o backend recusa (`recusar_esvaziamento`), mas o usuário via
    // o erro cru (`JsValue("...")`) sem ter feito nada.
    const conteudo = "Conteúdo real que não pode sumir sozinho.\n\nSegunda linha, só pra ter mais de um bloco.\n";
    ctx.escrever(`---\ntitle: __uitest\n---\n\n${conteudo}`);
    await recarregar(bridge);
    await ctx.abrirPagina(bridge, ctx.nomePagina);
    await ctx.esperar(bridge, "document.querySelector('.editor__bloco')", "o bloco existir");

    // 3s do debounce + folga pro round-trip com o backend.
    await PAUSA(4500);

    const erro = await bridge.js(`(() => {
      const el = document.querySelector('.editor__overlay--error');
      return el ? el.textContent : null;
    })()`);
    ctx.assert(!erro, `overlay de erro apareceu sem nenhuma edição: ${erro}`);

    const disco = ctx.ler();
    ctx.assert(
      disco.includes("Conteúdo real que não pode sumir sozinho."),
      `o conteúdo sumiu do disco sozinho:\n${disco}`,
    );
  },
});

cenarios.push({
  nome: "highlight.js não pode assar language-undefined no arquivo (249)",
  async fn(bridge, ctx) {
    // Dano real, encontrado em `pages/arquitetura.md`: uma fence sem
    // linguagem (```) voltou do disco como ```undefined. O highlight.js
    // roda EM CIMA do DOM editável e escreve `class="language-undefined"`
    // no `<code>` quando não reconhece a linguagem; o round-trip de
    // `html_to_md` lia essa classe como se fosse a linguagem do usuário
    // e a gravava. Uma vez no arquivo, nunca mais saía sozinho.
    ctx.escrever(
      `---\ntitle: __uitest\n---\n\ntexto antes\n\n\`\`\`\numa linha de código\n\`\`\`\n\ntexto depois\n`,
    );
    await recarregar(bridge);
    await ctx.abrirPagina(bridge, ctx.nomePagina);
    await ctx.esperar(bridge, "document.querySelector('pre code')", "o bloco de código existir");
    // O hljs roda depois do render (e, desde o 486, depois de a biblioteca
    // ser lida): sem esperar por ELE o teste passaria por ele não ter
    // mexido no DOM ainda, não por o conserto funcionar.
    await ctx.esperar(bridge, "document.querySelector('pre code')?.classList.contains('hljs')", "o highlight.js realçar o bloco", 10000);

    const classe = await bridge.js(
      `(document.querySelector('pre code') || {}).className || ''`,
    );

    // Uma edição qualquer, pra forçar o round-trip pelo `html_to_md`.
    await bridge.js(`(() => {
      const alvo = [...document.querySelectorAll('.editor__bloco')]
        .find(b => b.textContent.includes('texto depois'));
      alvo.focus();
      const r = document.createRange();
      r.selectNodeContents(alvo); r.collapse(false);
      const s = getSelection(); s.removeAllRanges(); s.addRange(r);
      document.execCommand('insertText', false, '!');
      return true;
    })()`);
    await PAUSA(400);
    await bridge.js(`(() => {
      const b = [...document.querySelectorAll('button')].find(b => b.textContent.trim().startsWith('Salvar'));
      if (b) b.click();
      return !!b;
    })()`);
    await PAUSA(1200);

    const disco = ctx.ler();
    ctx.assert(
      !/```undefined/.test(disco),
      `a classe do hljs (${classe}) virou linguagem no arquivo:\n${disco}`,
    );
    ctx.assert(
      disco.includes("uma linha de código"),
      `o conteúdo do bloco de código sumiu:\n${disco}`,
    );
  },
});

// ── Ciclo 250: a pilha de navegação e a página que ela abre ─────────

/// O que está focado agora, do jeito que o nav-mode enxerga.
const FOCO_NAV = `(() => {
  const a = document.activeElement;
  if (!a) return null;
  return {
    item: a.getAttribute('data-nav-item'),
    tag: a.tagName,
    texto: (a.textContent || '').trim().slice(0, 40),
    sessao: !!document.querySelector('.nav-mode__item-active'),
  };
})()`;

const TECLA_NO_FOCO = (key) => `(() => {
  document.activeElement.dispatchEvent(
    new KeyboardEvent('keydown', { key: ${JSON.stringify(key)}, bubbles: true, cancelable: true }));
  return true;
})()`;

/// Começa uma sessão de navegação na raiz, do jeito que o usuário
/// começa: a primeira seta com a capacidade ligada.
const COMECAR_NAVEGACAO = `(() => {
  const raiz = document.querySelector('.app-root');
  raiz.focus();
  raiz.dispatchEvent(new KeyboardEvent('keydown', { key: 'ArrowDown', bubbles: true, cancelable: true }));
  return true;
})()`;

/// Anda no nível atual até o item pedido (ou desiste).
const IR_ATE_O_ITEM = (item, passos = 6) => `(async () => {
  for (let i = 0; i < ${passos}; i++) {
    if (document.activeElement.getAttribute('data-nav-item') === ${JSON.stringify(item)}) return true;
    document.activeElement.dispatchEvent(
      new KeyboardEvent('keydown', { key: 'j', bubbles: true, cancelable: true }));
    await new Promise(r => setTimeout(r, 180));
  }
  return document.activeElement.getAttribute('data-nav-item') === ${JSON.stringify(item)};
})()`;

cenarios.push({
  nome: "navegação: hjkl anda onde as setas andam (250)",
  async fn(bridge, ctx) {
    ctx.escrever("---\ntitle: __uitest\n---\n\nalfa\n\nbeta\n");
    await recarregar(bridge);
    await ctx.abrirPagina(bridge, ctx.nomePagina);
    await ctx.esperar(bridge, "document.querySelector('.editor__bloco')", "o bloco existir");

    await bridge.js(COMECAR_NAVEGACAO);
    await PAUSA(400);
    const inicio = await bridge.js(FOCO_NAV);
    ctx.assert(inicio && inicio.sessao, "a sessão de navegação não começou");

    await bridge.js(TECLA_NO_FOCO("j"));
    await PAUSA(300);
    const depoisJ = await bridge.js(FOCO_NAV);
    ctx.assert(depoisJ.item !== inicio.item, `j não moveu (${inicio.item} → ${depoisJ.item})`);

    await bridge.js(TECLA_NO_FOCO("k"));
    await PAUSA(300);
    const depoisK = await bridge.js(FOCO_NAV);
    ctx.assertEq(depoisK.item, inicio.item, "k devia ter voltado pro item anterior");
  },
});

cenarios.push({
  nome: "navegação: Escape sobe UM nível por vez (250)",
  async fn(bridge, ctx) {
    ctx.escrever("---\ntitle: __uitest\n---\n\nalfa\n\nbeta\n");
    await recarregar(bridge);
    await ctx.abrirPagina(bridge, ctx.nomePagina);
    await ctx.esperar(bridge, "document.querySelector('.editor__bloco')", "o bloco existir");

    await bridge.js(COMECAR_NAVEGACAO);
    await PAUSA(400);
    await bridge.js(IR_ATE_O_ITEM("editor"));
    await PAUSA(200);
    await bridge.js(TECLA_NO_FOCO("Enter")); // desce pros blocos
    await PAUSA(500);
    const nosBlocos = await bridge.js(FOCO_NAV);
    ctx.assert(
      (nosBlocos.item || "").startsWith("bloco-"),
      `devia estar num bloco, está em ${nosBlocos.item}`,
    );

    // Primeiro Escape: sobe UM nível (blocos → raiz), sessão VIVA.
    // Antes ia direto pra raiz de qualquer profundidade, e a partir do
    // texto o handler do editor engolia a tecla — só Backspace subia.
    await bridge.js(TECLA_NO_FOCO("Escape"));
    await PAUSA(400);
    const esc1 = await bridge.js(FOCO_NAV);
    ctx.assert(esc1.sessao, "o primeiro Escape não podia encerrar a sessão");
    ctx.assert(
      !(esc1.item || "").startsWith("bloco-"),
      `o primeiro Escape devia ter saído dos blocos (ficou em ${esc1.item})`,
    );

    // Segundo Escape: na raiz, encerra.
    await bridge.js(TECLA_NO_FOCO("Escape"));
    await PAUSA(400);
    const esc2 = await bridge.js(FOCO_NAV);
    ctx.assert(!esc2.sessao, "o segundo Escape devia ter encerrado a sessão");
  },
});

cenarios.push({
  nome: "navegação: abrir página de dentro de um grupo pousa nos blocos dela (250)",
  async fn(bridge, ctx) {
    // O caminho relatado na spec: navegar até um embed de ações, entrar
    // nele, acionar um botão que abre outra página. A pilha ficava
    // apontando pro grupo do embed — que não existe mais na página nova
    // — e a próxima seta caía no resgate, cujo último recurso é a RAIZ:
    // o teclado terminava preso na barra superior.
    ctx.escrever(
      `---\ntitle: __uitest\n---\n\nalfa\n\n{{ type: "actions" }}\nbuttons:\n- label: Abrir arquitetura\n  action: open-page\n  path: pages/arquitetura.md\n{{ /actions }}\n`,
    );
    await recarregar(bridge);
    await ctx.abrirPagina(bridge, ctx.nomePagina);
    await ctx.esperar(bridge, "document.querySelector('.editor__bloco')", "o bloco existir");
    await ctx.esperar(bridge, "document.querySelector('[data-nav-group]')", "o embed existir");

    await bridge.js(COMECAR_NAVEGACAO);
    await PAUSA(400);
    await bridge.js(IR_ATE_O_ITEM("editor"));
    await bridge.js(TECLA_NO_FOCO("Enter"));
    await PAUSA(500);

    // Anda pelos blocos até o embed (o item que TAMBÉM é grupo).
    await bridge.js(`(async () => {
      for (let i = 0; i < 8; i++) {
        if (document.activeElement.hasAttribute('data-nav-group')) return true;
        document.activeElement.dispatchEvent(
          new KeyboardEvent('keydown', { key: 'j', bubbles: true, cancelable: true }));
        await new Promise(r => setTimeout(r, 180));
      }
      return false;
    })()`);
    await PAUSA(200);
    await bridge.js(TECLA_NO_FOCO("Enter")); // desce no embed
    await PAUSA(400);
    await bridge.js(TECLA_NO_FOCO("Enter")); // aciona o botão
    await PAUSA(2500);

    const titulo = await bridge.js(`(document.querySelector('.editor__title') || {}).textContent || ''`);
    ctx.assert(/arquitetura/i.test(titulo), `a página não abriu (título: "${titulo}")`);

    const foco = await bridge.js(FOCO_NAV);
    ctx.assert(
      (foco.item || "").startsWith("bloco-"),
      `o teclado devia ter pousado no conteúdo da página aberta, não em "${foco.item}"`,
    );
  },
});

// ── ciclo 445: transclusão pelo `/` em página COM embed ──────────────

cenarios.push({
  nome: "transclusão pelo /: aparece resolvida na hora, mesmo com embed na página (445)",
  async fn(bridge, ctx) {
    const { writeFileSync, unlinkSync, existsSync } = await import("node:fs");
    const { join } = await import("node:path");
    const alvo = join(ctx.vault, "pages/__uitest-alvo445.md");
    writeFileSync(alvo, "---\ntitle: Alvo 445\n---\n# Alvo\ntexto transcluido 445\n");
    try {
      // A página tem um EMBED: é o que muda o desenho do editor. Com
      // embed ele renderiza por SEGMENTO, e o ciclo 443 mandava resolver
      // a partir do `editor_ref` — que nesse caminho fica vazio. Dava
      // caixa criada e vazia: só depois de salvar e reabrir o conteúdo
      // aparecia, que foi exatamente o relato.
      ctx.escrever(
        '---\ntitle: __uitest\n---\nTexto antes.\n\n{{ type: "callout" }}\nvariant: info\ntitle: Nota\nbody: |\n  Corpo.\n{{ /callout }}\n\nTexto depois.\n',
      );
      await recarregar(bridge);
      await ctx.abrirPagina(bridge, ctx.nomePagina);
      await ctx.esperar(bridge, "document.querySelector('.callout')", "o embed renderizar");

      // Bloco novo e vazio no fim, que é onde o menu `/` abre.
      await bridge.js(`(() => {
        const eds = [...document.querySelectorAll('.editor__bloco[contenteditable="true"]')];
        const u = eds[eds.length - 1];
        u.focus();
        const r = document.createRange(); r.selectNodeContents(u); r.collapse(false);
        const s = getSelection(); s.removeAllRanges(); s.addRange(r);
        u.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', shiftKey: true, bubbles: true }));
        return true;
      })()`);
      await PAUSA(400);
      await bridge.js(`(() => {
        const a = document.activeElement;
        if (!a || !a.isContentEditable) return false;
        document.execCommand('insertText', false, '/');
        a.dispatchEvent(new InputEvent('input', { inputType: 'insertText', data: '/', bubbles: true }));
        return true;
      })()`);
      await ctx.esperar(bridge, "document.querySelectorAll('.slash-menu__item').length > 0", "o menu / abrir");

      await bridge.js(`(() => {
        const i = [...document.querySelectorAll('.slash-menu__item-label')]
          .find(e => e.textContent.trim() === 'Transclusão');
        (i.closest('button') || i).click();
        return true;
      })()`);
      await ctx.esperar(bridge, "document.querySelectorAll('.modal__select-item').length > 0", "a lista de páginas abrir");

      // A busca (ciclo 443) é o que torna a lista usável em vault grande
      // — e aqui é o que deixa o cenário escolher sem depender da ordem.
      await bridge.js(`(() => {
        const b = document.querySelector('.modal__busca');
        if (!b) return false;
        b.value = 'Alvo 445';
        b.dispatchEvent(new Event('input', { bubbles: true }));
        return true;
      })()`);
      await ctx.esperar(bridge, "document.querySelectorAll('.modal__select-item').length === 1", "a busca filtrar");
      await bridge.js(`(() => { document.querySelector('.modal__select-item').click(); return true; })()`);

      // NA HORA: sem salvar, sem reabrir.
      // Espera o CONTEÚDO, não só a marca: o atributo é posto antes de
      // o corpo chegar, e esperar por ele deixava o cenário verde por
      // sorte de milissegundo.
      await ctx.esperar(
        bridge,
        `(() => { const c = document.querySelector('.transclusao');
                  return !!c && c.getAttribute('data-transcluido') === '1'
                      && (c.textContent || '').includes('texto transcluido 445'); })()`,
        "a transclusão resolver logo depois de escolher",
        6000,
      );
      const caixa = await bridge.js(`(() => {
        const c = document.querySelector('.transclusao');
        return { texto: (c.textContent || '').trim().slice(0, 120),
                 embedVivo: !!document.querySelector('.callout') };
      })()`);
      ctx.assert(
        caixa.texto.includes("texto transcluido 445"),
        `a caixa ficou vazia depois de escolher: ${JSON.stringify(caixa)}`,
      );
      ctx.assertEq(caixa.embedVivo, true, "inserir a transclusão não podia derrubar o embed");
    } finally {
      if (existsSync(alvo)) unlinkSync(alvo);
    }
  },
});
