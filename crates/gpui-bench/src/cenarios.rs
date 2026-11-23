//! Os cenários de `scripts/uitest/estresse.mjs` refeitos no GPUI, com o mesmo
//! corpo de página e o mesmo gesto — e, como a lição do ciclo 259 manda, cada
//! um CONFERE O EFEITO além do tempo. Um cenário que mede zero elemento em
//! zero milissegundo passa com folga e não prova nada.
//!
//! A tecla entra por `Window::dispatch_keystroke`: percorre o mesmo caminho
//! de um evento de teclado (dispatch tree → handler → modelo), não uma
//! chamada direta ao modelo.

use std::{
    cell::RefCell,
    collections::VecDeque,
    path::PathBuf,
    rc::Rc,
    time::{Duration, Instant},
};

use anotadinho_vault::io::VaultIo;
use gpui::{App, Entity, Keystroke, ListOffset, Window, px};

use crate::{editor::Editor, vista::Vista};

/// O mesmo `corpoGrande` do estresse.mjs: variado de propósito (títulos,
/// listas, citação, código, wikilink), porque mil parágrafos iguais não
/// exercitam o que uma página de verdade exercita.
pub fn corpo_grande(n: usize) -> String {
    let mut l = Vec::new();
    for i in 0..n {
        l.push(match i % 6 {
            0 => format!("## Seção {i}"),
            1 => format!("Parágrafo {i} com **negrito**, `código` e [[Página {}]].", i % 40),
            2 => format!("- item {i}\n- item {i}.2\n- item {i}.3"),
            3 => format!("> citação {i}"),
            4 => "```rust\nfn f() -> u32 { 1 }\n```".to_string(),
            _ => format!("Texto simples número {i}."),
        });
    }
    l.join("\n\n") + "\n"
}

#[derive(Clone)]
pub enum Acao {
    Tecla(&'static str),
    /// Pula pra `pct`% da página (item = n * pct / 100).
    Salto(usize),
    Salvar,
}

pub struct Cenario {
    pub nome: &'static str,
    pub corpo: fn() -> String,
    pub prepara: fn(&mut Editor),
    pub acoes: Vec<Acao>,
    pub verifica: fn(&Vista, &Resultado) -> Result<String, String>,
}

#[derive(Default, Clone)]
pub struct Resultado {
    pub nome: &'static str,
    pub blocos: usize,
    /// Montar o modelo + primeiro frame (build + layout + paint, sem present).
    pub abrir_ms: f64,
    pub dispatch: Vec<Duration>,
    pub draw: Vec<Duration>,
    /// Salvar: recompor markdown + gravar.
    pub salvar_ms: f64,
    pub bytes_antes: usize,
    pub bytes_depois: usize,
    pub boot_ms: f64,
    pub efeito: String,
    pub erro: Option<String>,
}

pub fn lista() -> Vec<Cenario> {
    vec![
        Cenario {
            nome: "abrir página de 1200 blocos",
            corpo: || corpo_grande(1200),
            prepara: |_| {},
            acoes: vec![],
            verifica: |v, r| {
                let n = v.lista.item_count();
                if n < 500 || v.desenhados.get() == 0 {
                    return Err(format!("{n} itens na lista, {} desenhados", v.desenhados.get()));
                }
                let _ = r;
                Ok(format!("{n} itens, {} desenhados no 1º frame", v.desenhados.get()))
            },
        },
        Cenario {
            nome: "60 teclas no último bloco (1200 blocos)",
            corpo: || corpo_grande(1200),
            prepara: |e| e.colocar_caret_no_fim(e.n() - 1),
            acoes: vec![Acao::Tecla("x"); 60],
            verifica: |v, _| {
                let c = v.ed.conteudo(v.ed.n() - 1);
                let xs = c.chars().rev().take_while(|c| *c == 'x').count();
                (xs == 60).then(|| format!("último bloco terminou com {xs} x")).ok_or(format!("só {xs} x entraram"))
            },
        },
        Cenario {
            nome: "salvar página de 1200 blocos",
            corpo: || corpo_grande(1200),
            prepara: |e| e.colocar_caret_no_fim(5),
            acoes: vec![Acao::Salvar],
            verifica: |_, r| {
                if r.bytes_depois as f64 > r.bytes_antes as f64 * 0.9 {
                    Ok(format!("{} → {} bytes", r.bytes_antes, r.bytes_depois))
                } else {
                    Err(format!("a gravação encolheu de {} pra {}", r.bytes_antes, r.bytes_depois))
                }
            },
        },
        Cenario {
            nome: "estender seleção por 300 blocos (Shift+↓)",
            corpo: || corpo_grande(1200),
            prepara: |e| e.caret = crate::editor::Caret { bloco: 0, byte: 0 },
            acoes: vec![Acao::Tecla("shift-down"); 300],
            verifica: |v, _| {
                let n = v.ed.selecionados();
                (n > 100).then(|| format!("{n} blocos selecionados")).ok_or(format!("a seleção parou em {n}"))
            },
        },
        Cenario {
            nome: "rolar até o fim em 40 saltos",
            corpo: || corpo_grande(1200),
            prepara: |_| {},
            acoes: (1..=40).map(|i| Acao::Salto(i * 100 / 40)).collect(),
            verifica: |v, _| {
                let topo = v.lista.logical_scroll_top().item_ix;
                (topo > 0).then(|| format!("terminou no item {topo}")).ok_or("nada rolou".to_string())
            },
        },
        Cenario {
            nome: "digitar no fim de um parágrafo de 200 mil caracteres",
            corpo: || "a".repeat(200_000) + "\n",
            prepara: |e| e.colocar_caret_no_fim(0),
            acoes: vec![Acao::Tecla("f"); 10],
            verifica: |v, _| {
                let n = v.ed.conteudo(0).len();
                (n >= 200_010).then(|| format!("{n} caracteres")).ok_or(format!("o bloco perdeu texto: {n}"))
            },
        },
    ]
}

struct Estado {
    vista: Entity<Vista>,
    fila: VecDeque<Cenario>,
    atual: Option<Cenario>,
    res: Resultado,
    feitos: Vec<Resultado>,
    i: usize,
    vault: Rc<VaultIo>,
    dir: PathBuf,
    inicio_processo: Instant,
}

pub fn rodar(window: &mut Window, cx: &mut App, vista: Entity<Vista>, inicio: Instant) {
    let dir = std::env::temp_dir().join(format!("gpui-bench-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("tmp");
    let est = Rc::new(RefCell::new(Estado {
        vista,
        fila: lista().into(),
        atual: None,
        res: Resultado::default(),
        feitos: vec![],
        i: 0,
        vault: Rc::new(VaultIo::open(&dir)),
        dir,
        inicio_processo: inicio,
    }));
    proximo_cenario(window, cx, est);
}

fn proximo_cenario(window: &mut Window, cx: &mut App, est: Rc<RefCell<Estado>>) {
    let Some(c) = est.borrow_mut().fila.pop_front() else {
        imprimir(&est.borrow());
        let _ = std::fs::remove_dir_all(&est.borrow().dir);
        cx.quit();
        return;
    };
    let t0 = Instant::now();
    let md = format!("---\ntitle: __uitest\n---\n{}", (c.corpo)());
    let mut ed = Editor::de_markdown(&md).expect("parse");
    (c.prepara)(&mut ed);
    {
        let mut e = est.borrow_mut();
        let boot = if e.feitos.is_empty() { e.inicio_processo.elapsed().as_secs_f64() * 1000.0 } else { 0.0 };
        e.res = Resultado { nome: c.nome, blocos: ed.n(), boot_ms: boot, ..Default::default() };
        e.i = 0;
        // A página vai pro disco ANTES de medir, pra "salvar" regravar uma
        // página que existe, e pra o tamanho de antes ser o do arquivo.
        let bytes = md.len();
        e.vault.write_page_checked("p.md", &md, None).expect("gravar");
        e.res.bytes_antes = bytes;
        e.atual = Some(c);
    }
    let vista = est.borrow().vista.clone();
    vista.update(cx, |v, cx| {
        v.desenhados.set(0);
        v.carregar(ed, cx);
    });
    window.focus(&vista.read(cx).foco.clone());
    // O frame inicial é medido depois do notify virar view suja.
    window.defer(cx, move |window, cx| {
        let t1 = Instant::now();
        window.draw(cx).clear();
        let draw1 = t1.elapsed();
        // `abrir_ms` = parse + carregar + primeiro draw numa janela JÁ aberta.
        // O boot do processo (janela, GPU, shaders) é outra medida: ver
        // `boot_ms`, que só o primeiro cenário carrega.
        est.borrow_mut().res.abrir_ms = t0.elapsed().as_secs_f64() * 1000.0;
        let _ = draw1;
        passo(window, cx, est);
    });
}

fn passo(window: &mut Window, cx: &mut App, est: Rc<RefCell<Estado>>) {
    let acao = {
        let e = est.borrow();
        e.atual.as_ref().unwrap().acoes.get(e.i).cloned()
    };
    let Some(acao) = acao else {
        return fechar(window, cx, est);
    };
    let vista = est.borrow().vista.clone();
    match acao {
        Acao::Tecla(k) => {
            let ks = Keystroke::parse(k).expect("keystroke");
            let t = Instant::now();
            window.dispatch_keystroke(ks, cx);
            est.borrow_mut().res.dispatch.push(t.elapsed());
        }
        Acao::Salto(pct) => {
            let t = Instant::now();
            vista.update(cx, |v, cx| {
                let item = v.ed.n() * pct / 100;
                v.lista.scroll_to(ListOffset { item_ix: item.min(v.ed.n() - 1), offset_in_item: px(0.) });
                cx.notify();
            });
            est.borrow_mut().res.dispatch.push(t.elapsed());
        }
        Acao::Salvar => {
            let t = Instant::now();
            let (v, caminho) = (est.borrow().vault.clone(), "p.md");
            let bytes = vista.read(cx).ed.salvar(&v, caminho).expect("salvar");
            let mut e = est.borrow_mut();
            e.res.salvar_ms = t.elapsed().as_secs_f64() * 1000.0;
            e.res.bytes_depois = bytes;
            e.i += 1;
            drop(e);
            return passo(window, cx, est);
        }
    }
    // O draw é um passo separado pra rodar DEPOIS dos efeitos (notify →
    // view suja); no mesmo fôlego o draw reaproveitaria a view antiga e
    // mediria um frame vazio.
    window.defer(cx, move |window, cx| {
        let t = Instant::now();
        window.draw(cx).clear();
        let mut e = est.borrow_mut();
        e.res.draw.push(t.elapsed());
        e.i += 1;
        drop(e);
        passo(window, cx, est);
    });
}

fn fechar(window: &mut Window, cx: &mut App, est: Rc<RefCell<Estado>>) {
    let vista = est.borrow().vista.clone();
    {
        let mut e = est.borrow_mut();
        let c = e.atual.take().unwrap();
        let r = e.res.clone();
        let v = vista.read(cx);
        // Um cenário que mede draws sem a lista ter montado item nenhum
        // mede o nada (ciclo 259): confere antes do efeito próprio.
        let desenhou = v.desenhados.get() > 0;
        match (c.verifica)(v, &r) {
            Ok(_) if !desenhou => e.res.erro = Some("a lista não desenhou nenhum item".into()),
            Ok(txt) => e.res.efeito = txt,
            Err(m) => e.res.erro = Some(m),
        }
        let r = e.res.clone();
        e.feitos.push(r);
    }
    proximo_cenario(window, cx, est);
}

fn pct(v: &mut [f64], p: f64) -> f64 {
    if v.is_empty() {
        return 0.0;
    }
    v.sort_by(|a, b| a.partial_cmp(b).unwrap());
    v[((v.len() - 1) as f64 * p).round() as usize]
}

fn imprimir(e: &Estado) {
    let mut falhou = false;
    for r in &e.feitos {
        let ms = |d: &Duration| d.as_secs_f64() * 1000.0;
        let mut por_acao: Vec<f64> = r.dispatch.iter().zip(&r.draw).map(|(a, b)| ms(a) + ms(b)).collect();
        let total: f64 = por_acao.iter().sum::<f64>().max(0.0);
        let disp: f64 = r.dispatch.iter().map(ms).sum::<f64>().max(0.0);
        let drw: f64 = r.draw.iter().map(ms).sum::<f64>().max(0.0);
        println!(
            "{{\"stack\":\"gpui\",\"cenario\":{:?},\"blocos\":{},\"boot_ms\":{:.0},\"abrir_ms\":{:.1},\"acoes\":{},\
\"total_ms\":{:.1},\"dispatch_total_ms\":{:.1},\"draw_total_ms\":{:.1},\"acao_p50_ms\":{:.2},\
\"acao_p95_ms\":{:.2},\"acao_max_ms\":{:.2},\"salvar_ms\":{:.1},\"ok\":{},\"efeito\":{:?}}}",
            r.nome,
            r.blocos,
            r.boot_ms,
            r.abrir_ms,
            por_acao.len(),
            total,
            disp,
            drw,
            pct(&mut por_acao, 0.5),
            pct(&mut por_acao, 0.95),
            pct(&mut por_acao, 1.0),
            r.salvar_ms,
            r.erro.is_none(),
            r.erro.clone().unwrap_or(r.efeito.clone()),
        );
        falhou |= r.erro.is_some();
    }
    println!("rss_mb={:.1}", crate::rss_mb());
    if falhou {
        eprintln!("✗ algum cenário não confirmou o efeito");
    }
}
