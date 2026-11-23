//! Fatia do Anotadinho em GPUI pra comparar desempenho com o app Tauri/Yew.
//! Ver o README: o que está coberto, o que não está e como ler os números.

mod cenarios;
mod editor;
mod vista;

use std::time::Instant;

use editor::Editor;
use gpui::{prelude::*, px, size, App, Application, Bounds, WindowBounds, WindowOptions};
use vista::Vista;

pub static SABOTAR: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// RSS em MB lido de /proc — a mesma grandeza que a medida de memória do app
/// web usa pro processo, pra não comparar RSS com heap de JS.
pub fn rss_mb() -> f64 {
    std::fs::read_to_string("/proc/self/status")
        .ok()
        .and_then(|s| {
            s.lines()
                .find(|l| l.starts_with("VmRSS:"))
                .and_then(|l| l.split_whitespace().nth(1)?.parse::<f64>().ok())
        })
        .map_or(0.0, |kb| kb / 1024.0)
}

fn main() {
    let inicio = Instant::now();
    let args: Vec<String> = std::env::args().skip(1).collect();
    SABOTAR.store(std::env::args().any(|a| a == "--sabotar"), std::sync::atomic::Ordering::Relaxed);
    let auto = args.iter().any(|a| a == "--auto");
    let pagina = args.iter().position(|a| a == "--pagina").and_then(|i| args.get(i + 1));
    let texto = match pagina {
        Some(p) => std::fs::read_to_string(p).expect("ler a página"),
        None => format!("---\ntitle: demo\n---\n{}", cenarios::corpo_grande(1200)),
    };
    let ed = Editor::de_markdown(&texto).expect("parse");

    Application::new().run(move |cx: &mut App| {
        let bounds = Bounds::centered(None, size(px(900.), px(700.)), cx);
        cx.open_window(
            WindowOptions { window_bounds: Some(WindowBounds::Windowed(bounds)), ..Default::default() },
            |window, cx| {
                let vista = cx.new(|cx| Vista::nova(ed, cx));
                window.focus(&vista.read(cx).foco.clone());
                if auto {
                    let v = vista.clone();
                    window.on_next_frame(move |window, cx| cenarios::rodar(window, cx, v, inicio));
                }
                vista
            },
        )
        .unwrap();
        cx.activate(true);
    });
}
