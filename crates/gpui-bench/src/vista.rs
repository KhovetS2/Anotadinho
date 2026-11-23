//! A vista GPUI sobre o `Editor`: lista de altura VARIÁVEL (`list`, não
//! `uniform_list`), texto que quebra linha, tipos de bloco e marcas inline.
//!
//! Versão anterior usava `uniform_list` com linha de 24px sem quebra: o
//! GPUI saía favorecido porque nunca media o texto. Aqui cada bloco é medido
//! pelo layout de texto de verdade.

use std::{cell::Cell, ops::Range, rc::Rc};

use anotadinho_core::{
    block::BlockKind,
    inline::{trechos, Marca},
};
use gpui::{
    div, hsla, list, prelude::*, px, rgb, AnyElement, Context, FocusHandle, FontStyle, FontWeight,
    HighlightStyle, KeyDownEvent, ListAlignment, ListState, SharedString, StrikethroughStyle,
    StyledText, UnderlineStyle, Window,
};

use crate::editor::{Editor, Mudanca};

const CARET: &str = "▏";

pub struct Vista {
    pub ed: Editor,
    pub lista: ListState,
    pub foco: FocusHandle,
    /// Quantos itens a lista pediu pra desenhar. Sem isto um cenário de
    /// rolagem pode "passar" medindo uma lista que não desenhou nada.
    pub desenhados: Rc<Cell<usize>>,
}

impl Vista {
    pub fn nova(ed: Editor, cx: &mut Context<Self>) -> Self {
        let n = ed.n();
        Self {
            ed,
            // Overdraw de 200px: o mesmo tipo de folga que a lista virtual do
            // app deixa fora da janela.
            lista: ListState::new(n, ListAlignment::Top, px(200.)),
            foco: cx.focus_handle(),
            desenhados: Rc::new(Cell::new(0)),
        }
    }

    /// Troca a página inteira (um cenário novo parte de página limpa).
    pub fn carregar(&mut self, ed: Editor, cx: &mut Context<Self>) {
        let n = ed.n();
        self.ed = ed;
        self.lista.reset(n);
        cx.notify();
    }

    pub fn aplicar(&mut self, mudancas: Vec<Mudanca>, cx: &mut Context<Self>) {
        for m in mudancas {
            match m {
                Mudanca::Bloco(ix) => self.lista.splice(ix..ix + 1, 1),
                Mudanca::Splice { de, antigos, novos } => self.lista.splice(de..de + antigos, novos),
            }
        }
        // Mantém o caret à vista, como o editor faz ao digitar.
        self.lista.scroll_to_reveal_item(self.ed.caret.bloco);
        cx.notify();
    }

    pub fn tecla(&mut self, ev: &KeyDownEvent, cx: &mut Context<Self>) {
        // `--sabotar`: prova que as conferências de efeito reprovam quando o
        // gesto não faz nada. Teto que nunca reprovou não vale nada (ciclo 259).
        if crate::SABOTAR.load(std::sync::atomic::Ordering::Relaxed) {
            return;
        }
        let k = &ev.keystroke;
        let shift = k.modifiers.shift;
        let m = match k.key.as_str() {
            "enter" => self.ed.enter(),
            "backspace" => self.ed.apagar_atras(),
            "delete" => self.ed.apagar_frente(),
            "left" => self.ed.esquerda(shift),
            "right" => self.ed.direita(shift),
            "up" => self.ed.vertical(-1, shift),
            "down" => self.ed.vertical(1, shift),
            "home" => self.ed.inicio(),
            "end" => self.ed.fim(),
            _ => match &k.key_char {
                Some(c) if !k.modifiers.control && !k.modifiers.platform && !k.modifiers.alt => {
                    self.ed.inserir(c)
                }
                _ => return,
            },
        };
        cx.stop_propagation();
        self.aplicar(m, cx);
    }
}

/// Texto visível + realces de um bloco renderizado (marcadores escondidos).
fn texto_e_realces(src: &str) -> (String, Vec<(Range<usize>, HighlightStyle)>) {
    let mut texto = String::with_capacity(src.len());
    let mut realces = Vec::new();
    for t in trechos(src) {
        let ini = texto.len();
        texto.push_str(&t.texto);
        let mut h = HighlightStyle::default();
        let mut tem = false;
        for m in &t.marcas {
            tem = true;
            match m {
                Marca::Negrito => h.font_weight = Some(FontWeight::BOLD),
                Marca::Italico => h.font_style = Some(FontStyle::Italic),
                Marca::Tachado => {
                    h.strikethrough = Some(StrikethroughStyle { thickness: px(1.), color: None })
                }
                Marca::Codigo => {
                    h.background_color = Some(hsla(0., 0., 1., 0.10));
                    h.color = Some(hsla(0.08, 0.7, 0.75, 1.));
                }
                Marca::Link | Marca::Wikilink => {
                    h.color = Some(hsla(0.58, 0.8, 0.7, 1.));
                    h.underline = Some(UnderlineStyle {
                        thickness: px(1.),
                        color: None,
                        wavy: false,
                    });
                }
                // Cores da paleta: o protótipo não implementa — contadas
                // como fora de escopo no README.
                Marca::Cor(_) | Marca::Fundo(_) | Marca::CorLivre(..) => {}
            }
        }
        if tem && texto.len() > ini {
            realces.push((ini..texto.len(), h));
        }
    }
    (texto, realces)
}

/// Um bloco como elemento.
fn bloco(ed: &Editor, ix: usize) -> AnyElement {
    let b = &ed.page.blocks[ix];
    let focado = ed.caret.bloco == ix;
    let selecionado = ed.selecao().is_some_and(|r| r.contains(&ix));

    let (texto, realces): (String, _) = if focado {
        // Bloco em edição mostra o fonte cru com o caret, como o app mostra os
        // marcadores quando o cursor entra.
        let mut s = b.content.clone();
        s.insert_str(ed.caret.byte.min(s.len()), CARET);
        (s, Vec::new())
    } else if matches!(b.kind, BlockKind::Code(_)) {
        (b.content.clone(), Vec::new())
    } else {
        texto_e_realces(&b.content)
    };

    let prefixo = match &b.kind {
        BlockKind::List if !focado => "•  ",
        BlockKind::Task if !focado => "☐  ",
        _ => "",
    };
    let (texto, realces) = if prefixo.is_empty() {
        (texto, realces)
    } else {
        let d = prefixo.len();
        (
            format!("{prefixo}{texto}"),
            realces.into_iter().map(|(r, h)| (r.start + d..r.end + d, h)).collect(),
        )
    };

    let estilizado = StyledText::new(SharedString::from(texto)).with_highlights(realces);

    let mut el = div()
        .id(ix)
        .w_full()
        .px_4()
        .py_1()
        .text_color(rgb(0xdddddd))
        .when(selecionado, |d| d.bg(hsla(0.6, 0.6, 0.5, 0.25)))
        .when(focado && !selecionado, |d| d.bg(hsla(0., 0., 1., 0.04)))
        .ml(px((b.depth as f32) * 16.));
    el = match &b.kind {
        BlockKind::Heading(n) => {
            let el = el.font_weight(FontWeight::BOLD).mt_2();
            match n {
                1 => el.text_2xl(),
                2 => el.text_xl(),
                _ => el.text_lg(),
            }
        }
        BlockKind::Quote => el.border_l_2().border_color(rgb(0x666666)).pl_3().italic(),
        BlockKind::Code(_) => el
            .font_family("monospace")
            .bg(hsla(0., 0., 0., 0.35))
            .whitespace_normal()
            .text_sm(),
        _ => el,
    };
    el.child(estilizado).into_any_element()
}

impl Render for Vista {
    fn render(&mut self, _w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let ent = cx.entity();
        let desenhados = self.desenhados.clone();
        div()
            .id("raiz")
            .key_context("Bench")
            .track_focus(&self.foco)
            .on_key_down(cx.listener(|this, ev: &KeyDownEvent, _w, cx| this.tecla(ev, cx)))
            .size_full()
            .bg(rgb(0x1e1e1e))
            .child(
                list(self.lista.clone(), move |ix, _w, cx| {
                    desenhados.set(desenhados.get() + 1);
                    bloco(&ent.read(cx).ed, ix)
                })
                .size_full(),
            )
    }
}
