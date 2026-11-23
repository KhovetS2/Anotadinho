//! Protótipo GPUI do Anotadinho, só pra comparar desempenho com o app Tauri/Yew.
//!
//! NÃO é o editor: é uma lista virtualizada de blocos (`uniform_list`, altura
//! fixa) sobre os mesmos `core`/`vault`, com um modo `--auto` que digita e
//! rola sozinho e imprime uma linha JSON. Mede o que o `--estresse` do harness
//! mede no app web — latência de tecla e de scroll numa página grande —, pra
//! os dois números poderem ser postos lado a lado.

use std::{
    ops::Range,
    time::{Duration, Instant},
};

use anotadinho_core::markdown::MarkdownCodec;
use anotadinho_vault::io::VaultIo;
use gpui::{
    div, prelude::*, px, rgb, size, App, Application, Bounds, Context, KeyDownEvent, ScrollStrategy,
    SharedString, UniformListScrollHandle, Window, WindowBounds, WindowOptions, uniform_list,
};

const ALTURA_LINHA: f32 = 24.0;

struct Config {
    blocos: usize,
    teclas: usize,
    rolagens: usize,
    auto: bool,
    vault: Option<String>,
    pagina: Option<String>,
}

fn ler_args() -> Config {
    let mut c = Config {
        blocos: 1200,
        teclas: 200,
        rolagens: 200,
        auto: false,
        vault: None,
        pagina: None,
    };
    let mut it = std::env::args().skip(1);
    while let Some(a) = it.next() {
        match a.as_str() {
            "--auto" => c.auto = true,
            "--blocos" => c.blocos = it.next().and_then(|v| v.parse().ok()).unwrap_or(c.blocos),
            "--teclas" => c.teclas = it.next().and_then(|v| v.parse().ok()).unwrap_or(c.teclas),
            "--rolagens" => {
                c.rolagens = it.next().and_then(|v| v.parse().ok()).unwrap_or(c.rolagens)
            }
            "--vault" => c.vault = it.next(),
            "--pagina" => c.pagina = it.next(),
            outro => eprintln!("argumento ignorado: {outro}"),
        }
    }
    c
}

/// Blocos da página real quando `--pagina` vem, repetidos até `n`; senão
/// parágrafos sintéticos de tamanho variado. Repetir mantém o custo de
/// layout comparável ao do app web na mesma contagem.
fn montar_blocos(c: &Config) -> Vec<String> {
    if let (Some(v), Some(p)) = (&c.vault, &c.pagina) {
        let texto = VaultIo::open(v).read_page(p).expect("ler a página");
        let base: Vec<String> = MarkdownCodec::parse(&texto)
            .expect("parse")
            .blocks
            .into_iter()
            .map(|b| b.content.lines().next().unwrap_or("").to_string())
            .collect();
        if !base.is_empty() {
            let n = c.blocos.max(base.len());
            return (0..n).map(|i| base[i % base.len()].clone()).collect();
        }
    }
    (0..c.blocos)
        .map(|i| {
            let fim = "palavra ".repeat(1 + i % 9);
            format!("Bloco {i}: {fim}de texto do parágrafo")
        })
        .collect()
}

#[derive(Clone, Copy, PartialEq)]
enum Fase {
    Teclas,
    Rolagem,
    Fim,
}

struct Bench {
    blocos: Vec<SharedString>,
    selecionado: usize,
    scroll: UniformListScrollHandle,
    focus: gpui::FocusHandle,
    // Medição
    inicio: Instant,
    primeiro_frame: Option<Duration>,
    fase: Fase,
    feitos: usize,
    teclas: Vec<Duration>,
    rolagens: Vec<Duration>,
    cfg_teclas: usize,
    cfg_rolagens: usize,
}

impl Bench {
    fn digitar(&mut self, ch: &str) {
        let i = self.selecionado;
        if let Some(b) = self.blocos.get_mut(i) {
            let mut s = b.to_string();
            s.push_str(ch);
            *b = s.into();
        }
    }

    /// Um passo: muda o estado, pede o frame e CRONOMETRA o `Window::draw`
    /// chamado à mão. O primeiro desenho que fiz usava `on_next_frame`, mas
    /// esse callback roda no INÍCIO do frame seguinte, antes do draw: o que ele
    /// media era o intervalo do vsync (16,68 ms cravados), não o custo de
    /// renderizar. Aqui o tempo é construir elementos + layout + pintar a cena
    /// em CPU; fica de fora o `present` (GPU e vsync), que no WSLg passa por
    /// `dzn` e não diz nada sobre o app.
    fn passo(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match self.fase {
            Fase::Teclas => self.digitar("a"),
            Fase::Rolagem => {
                let n = self.blocos.len();
                // Salto grande por passo: força o virtualizador a montar uma
                // janela nova a cada frame.
                let alvo = (self.feitos * 97) % n.max(1);
                self.scroll.scroll_to_item(alvo, ScrollStrategy::Top);
            }
            Fase::Fim => return,
        }
        cx.notify();
        let ent = cx.entity();
        // `defer` roda depois que o notify virou "view suja"; sem isso o draw
        // não refaria a view e mediria um frame vazio.
        window.defer(cx, move |window, cx| {
            let t0 = Instant::now();
            window.draw(cx).clear();
            let d = t0.elapsed();
            ent.update(cx, |this, cx| {
                match this.fase {
                    Fase::Teclas => this.teclas.push(d),
                    Fase::Rolagem => this.rolagens.push(d),
                    Fase::Fim => {}
                }
                this.feitos += 1;
                if this.fase == Fase::Teclas && this.feitos >= this.cfg_teclas {
                    this.fase = Fase::Rolagem;
                    this.feitos = 0;
                } else if this.fase == Fase::Rolagem && this.feitos >= this.cfg_rolagens {
                    this.fase = Fase::Fim;
                    this.relatar();
                    cx.quit();
                    return;
                }
                this.passo(window, cx);
            });
        });
    }

    fn relatar(&self) {
        fn pct(v: &[Duration], p: f64) -> f64 {
            if v.is_empty() {
                return 0.0;
            }
            let mut s: Vec<f64> = v.iter().map(|d| d.as_secs_f64() * 1000.0).collect();
            s.sort_by(|a, b| a.partial_cmp(b).unwrap());
            s[((s.len() - 1) as f64 * p).round() as usize]
        }
        println!(
            "{{\"stack\":\"gpui\",\"blocos\":{},\"primeiro_frame_ms\":{:.1},\
\"tecla_p50_ms\":{:.2},\"tecla_p95_ms\":{:.2},\"tecla_max_ms\":{:.2},\
\"scroll_p50_ms\":{:.2},\"scroll_p95_ms\":{:.2},\"scroll_max_ms\":{:.2},\"rss_mb\":{:.1}}}",
            self.blocos.len(),
            self.primeiro_frame.map_or(0.0, |d| d.as_secs_f64() * 1000.0),
            pct(&self.teclas, 0.5),
            pct(&self.teclas, 0.95),
            pct(&self.teclas, 1.0),
            pct(&self.rolagens, 0.5),
            pct(&self.rolagens, 0.95),
            pct(&self.rolagens, 1.0),
            rss_mb(),
        );
    }
}

/// RSS em MB lido de /proc — a mesma grandeza que a medida de memória do app
/// web usa pro processo, pra não comparar RSS com heap de JS.
fn rss_mb() -> f64 {
    std::fs::read_to_string("/proc/self/status")
        .ok()
        .and_then(|s| {
            s.lines()
                .find(|l| l.starts_with("VmRSS:"))
                .and_then(|l| l.split_whitespace().nth(1)?.parse::<f64>().ok())
        })
        .map_or(0.0, |kb| kb / 1024.0)
}

impl Render for Bench {
    fn render(&mut self, _w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let sel = self.selecionado;
        div()
            .id("raiz")
            .key_context("Bench")
            .track_focus(&self.focus)
            .on_key_down(cx.listener(|this, ev: &KeyDownEvent, _w, cx| {
                // Edição manual: só pra provar que dá pra digitar de verdade.
                if let Some(ch) = &ev.keystroke.key_char {
                    this.digitar(ch);
                    cx.notify();
                }
            }))
            .size_full()
            .bg(rgb(0x1e1e1e))
            .text_color(rgb(0xdddddd))
            .child(
                uniform_list(
                    "blocos",
                    self.blocos.len(),
                    cx.processor(move |this, range: Range<usize>, _w, cx| {
                        range
                            .map(|i| {
                                div()
                                    .id(i)
                                    .h(px(ALTURA_LINHA))
                                    .px_2()
                                    .overflow_hidden()
                                    .whitespace_nowrap()
                                    .when(i == sel, |d| d.bg(rgb(0x333a4a)))
                                    .on_click(cx.listener(move |this, _, _w, cx| {
                                        this.selecionado = i;
                                        cx.notify();
                                    }))
                                    .child(this.blocos[i].clone())
                            })
                            .collect()
                    }),
                )
                .size_full()
                .track_scroll(self.scroll.clone()),
            )
    }
}

fn main() {
    let inicio = Instant::now();
    let cfg = ler_args();
    let blocos: Vec<SharedString> = montar_blocos(&cfg).into_iter().map(Into::into).collect();
    let auto = cfg.auto;

    Application::new().run(move |cx: &mut App| {
        let bounds = Bounds::centered(None, size(px(900.), px(700.)), cx);
        cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                ..Default::default()
            },
            |window, cx| {
                let meio = blocos.len() / 2;
                let view = cx.new(|cx| Bench {
                    blocos,
                    selecionado: meio,
                    scroll: UniformListScrollHandle::new(),
                    focus: cx.focus_handle(),
                    inicio,
                    primeiro_frame: None,
                    fase: Fase::Teclas,
                    feitos: 0,
                    teclas: vec![],
                    rolagens: vec![],
                    cfg_teclas: cfg.teclas,
                    cfg_rolagens: cfg.rolagens,
                });
                let v = view.clone();
                window.focus(&view.read(cx).focus.clone());
                window.on_next_frame(move |window, cx| {
                    v.update(cx, |this, cx| {
                        this.primeiro_frame = Some(this.inicio.elapsed());
                        if auto {
                            // Leva o bloco editado pra dentro da janela antes de medir.
                            this.scroll.scroll_to_item(this.selecionado, ScrollStrategy::Center);
                            cx.notify();
                            let v2 = cx.entity();
                            window.on_next_frame(move |window, cx| {
                                v2.update(cx, |this, cx| this.passo(window, cx));
                            });
                        }
                    });
                });
                view
            },
        )
        .unwrap();
        cx.activate(true);
    });
}
