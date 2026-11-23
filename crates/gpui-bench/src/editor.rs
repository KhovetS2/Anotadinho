//! Modelo de edição sobre a `Page` do `core` — sem nada de GPUI, pra poder
//! ser testado sozinho e pra o custo medido ser o da VISTA, não do modelo.
//!
//! O modelo é o MESMO do app (`Page`/`Block`, `MarkdownCodec`): o ponto do
//! protótipo é que os dois lados trabalhem sobre a mesma coisa. O que muda
//! é quem desenha e quem recebe a tecla.

use anotadinho_core::{
    block::{Block, BlockKind},
    markdown::MarkdownCodec,
    page::Page,
};
use anotadinho_vault::io::VaultIo;
use std::ops::Range;

/// O que a vista precisa invalidar depois de uma operação.
///
/// A lista de altura variável guarda a altura medida de cada item; se o
/// conteúdo muda e ela não é avisada, mostra o item cortado ou com folga.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Mudanca {
    /// O bloco `ix` mudou de conteúdo ou de modo (foco ganha/perde o cru).
    Bloco(usize),
    /// `antigos` itens a partir de `de` viraram `novos`.
    Splice { de: usize, antigos: usize, novos: usize },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Caret {
    pub bloco: usize,
    /// Offset em bytes, sempre em fronteira de caractere.
    pub byte: usize,
}

pub struct Editor {
    pub page: Page,
    pub caret: Caret,
    /// Âncora da seleção por blocos (Shift+seta), ou `None`.
    pub ancora: Option<usize>,
}

impl Editor {
    pub fn de_markdown(texto: &str) -> anyhow::Result<Self> {
        let page = MarkdownCodec::parse(texto)?;
        Ok(Self { page, caret: Caret { bloco: 0, byte: 0 }, ancora: None })
    }

    pub fn n(&self) -> usize {
        self.page.blocks.len()
    }

    pub fn conteudo(&self, ix: usize) -> &str {
        &self.page.blocks[ix].content
    }

    /// Blocos da seleção atual, inclusive os dois extremos.
    pub fn selecao(&self) -> Option<Range<usize>> {
        let a = self.ancora?;
        let (i, f) = (a.min(self.caret.bloco), a.max(self.caret.bloco));
        (i != f).then_some(i..f + 1)
    }

    pub fn selecionados(&self) -> usize {
        self.selecao().map_or(0, |r| r.len())
    }

    pub fn colocar_caret_no_fim(&mut self, ix: usize) {
        self.caret = Caret { bloco: ix, byte: self.page.blocks[ix].content.len() };
        self.ancora = None;
    }

    fn tira_selecao(&mut self) {
        self.ancora = None;
    }

    pub fn inserir(&mut self, texto: &str) -> Vec<Mudanca> {
        self.tira_selecao();
        let Caret { bloco, byte } = self.caret;
        self.page.blocks[bloco].content.insert_str(byte, texto);
        self.caret.byte += texto.len();
        vec![Mudanca::Bloco(bloco)]
    }

    pub fn apagar_atras(&mut self) -> Vec<Mudanca> {
        self.tira_selecao();
        let Caret { bloco, byte } = self.caret;
        if byte > 0 {
            let s = &mut self.page.blocks[bloco].content;
            let ant = s[..byte].char_indices().next_back().map_or(0, |(i, _)| i);
            s.replace_range(ant..byte, "");
            self.caret.byte = ant;
            return vec![Mudanca::Bloco(bloco)];
        }
        if bloco == 0 {
            return vec![];
        }
        // Início do bloco: cola no anterior. É o gesto que perde texto se o
        // caret ficar no lugar errado, então o caret vai pra emenda.
        let atual = self.page.blocks.remove(bloco);
        let ant = &mut self.page.blocks[bloco - 1];
        let emenda = ant.content.len();
        ant.content.push_str(&atual.content);
        self.caret = Caret { bloco: bloco - 1, byte: emenda };
        vec![Mudanca::Splice { de: bloco - 1, antigos: 2, novos: 1 }]
    }

    pub fn apagar_frente(&mut self) -> Vec<Mudanca> {
        self.tira_selecao();
        let Caret { bloco, byte } = self.caret;
        let len = self.page.blocks[bloco].content.len();
        if byte < len {
            let s = &mut self.page.blocks[bloco].content;
            let prox = s[byte..].char_indices().nth(1).map_or(len, |(i, _)| byte + i);
            s.replace_range(byte..prox, "");
            return vec![Mudanca::Bloco(bloco)];
        }
        if bloco + 1 >= self.n() {
            return vec![];
        }
        let seguinte = self.page.blocks.remove(bloco + 1);
        self.page.blocks[bloco].content.push_str(&seguinte.content);
        vec![Mudanca::Splice { de: bloco, antigos: 2, novos: 1 }]
    }

    pub fn enter(&mut self) -> Vec<Mudanca> {
        self.tira_selecao();
        let Caret { bloco, byte } = self.caret;
        // Em código, Enter é quebra de linha dentro do bloco, não bloco novo.
        if matches!(self.page.blocks[bloco].kind, BlockKind::Code(_)) {
            return self.inserir("\n");
        }
        let resto = self.page.blocks[bloco].content.split_off(byte);
        let mut novo = Block::new(resto);
        // Lista continua lista; o resto vira nota, como no app.
        if self.page.blocks[bloco].kind == BlockKind::List {
            novo.kind = BlockKind::List;
        }
        novo.depth = self.page.blocks[bloco].depth;
        self.page.blocks.insert(bloco + 1, novo);
        self.caret = Caret { bloco: bloco + 1, byte: 0 };
        vec![Mudanca::Splice { de: bloco, antigos: 1, novos: 2 }]
    }

    fn muda_foco(&mut self, de: usize) -> Vec<Mudanca> {
        // O bloco que perdeu e o que ganhou o foco trocam entre cru e
        // renderizado, então mudam de altura.
        let para = self.caret.bloco;
        if de == para {
            vec![]
        } else {
            vec![Mudanca::Bloco(de), Mudanca::Bloco(para)]
        }
    }

    pub fn esquerda(&mut self, shift: bool) -> Vec<Mudanca> {
        if !shift {
            self.tira_selecao();
        }
        let de = self.caret.bloco;
        let Caret { bloco, byte } = self.caret;
        if byte > 0 {
            let ant = self.conteudo(bloco)[..byte].char_indices().next_back().map_or(0, |(i, _)| i);
            self.caret.byte = ant;
        } else if bloco > 0 {
            self.caret = Caret { bloco: bloco - 1, byte: self.conteudo(bloco - 1).len() };
        }
        self.muda_foco(de)
    }

    pub fn direita(&mut self, shift: bool) -> Vec<Mudanca> {
        if !shift {
            self.tira_selecao();
        }
        let de = self.caret.bloco;
        let Caret { bloco, byte } = self.caret;
        let s = self.conteudo(bloco);
        if byte < s.len() {
            self.caret.byte = s[byte..].char_indices().nth(1).map_or(s.len(), |(i, _)| byte + i);
        } else if bloco + 1 < self.n() {
            self.caret = Caret { bloco: bloco + 1, byte: 0 };
        }
        self.muda_foco(de)
    }

    /// Cima/baixo andam de BLOCO em bloco (sem conhecer a quebra visual
    /// da linha, que é da vista). Com Shift, estendem a seleção por blocos.
    pub fn vertical(&mut self, delta: isize, shift: bool) -> Vec<Mudanca> {
        let de = self.caret.bloco;
        if shift {
            self.ancora.get_or_insert(de);
        } else {
            self.tira_selecao();
        }
        let para = (de as isize + delta).clamp(0, self.n() as isize - 1) as usize;
        let s = self.conteudo(para);
        let mut byte = self.caret.byte.min(s.len());
        while !s.is_char_boundary(byte) {
            byte -= 1;
        }
        self.caret = Caret { bloco: para, byte };
        self.muda_foco(de)
    }

    pub fn inicio(&mut self) -> Vec<Mudanca> {
        self.tira_selecao();
        self.caret.byte = 0;
        vec![]
    }

    pub fn fim(&mut self) -> Vec<Mudanca> {
        self.tira_selecao();
        self.caret.byte = self.conteudo(self.caret.bloco).len();
        vec![]
    }

    /// Recompõe o markdown e grava pelo mesmo caminho do app.
    pub fn salvar(&self, vault: &VaultIo, caminho: &str) -> anyhow::Result<usize> {
        let md = MarkdownCodec::serialize(&self.page)?;
        vault.write_page_checked(caminho, &md, None)?;
        Ok(md.len())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ed(md: &str) -> Editor {
        Editor::de_markdown(&format!("---\ntitle: t\n---\n{md}")).unwrap()
    }

    #[test]
    fn digita_e_apaga_com_acento() {
        let mut e = ed("a\n\nb\n");
        e.colocar_caret_no_fim(0);
        e.inserir("ç");
        assert_eq!(e.conteudo(0), "aç");
        e.apagar_atras();
        assert_eq!(e.conteudo(0), "a");
    }

    #[test]
    fn enter_divide_e_backspace_junta_sem_perder_texto() {
        let mut e = ed("abcd\n");
        e.caret = Caret { bloco: 0, byte: 2 };
        let m = e.enter();
        assert_eq!(m, vec![Mudanca::Splice { de: 0, antigos: 1, novos: 2 }]);
        assert_eq!((e.conteudo(0), e.conteudo(1)), ("ab", "cd"));
        assert_eq!(e.caret, Caret { bloco: 1, byte: 0 });
        e.apagar_atras();
        assert_eq!(e.n(), 1);
        assert_eq!(e.conteudo(0), "abcd");
        assert_eq!(e.caret, Caret { bloco: 0, byte: 2 });
    }

    #[test]
    fn enter_em_codigo_quebra_linha_no_mesmo_bloco() {
        let mut e = ed("```rust\nfn f() {}\n```\n");
        e.colocar_caret_no_fim(0);
        e.enter();
        assert_eq!(e.n(), 1);
        assert!(e.conteudo(0).ends_with('\n'));
    }

    #[test]
    fn shift_seta_estende_a_selecao_por_blocos() {
        let mut e = ed("a\n\nb\n\nc\n\nd\n");
        for _ in 0..3 {
            e.vertical(1, true);
        }
        assert_eq!(e.selecionados(), 4);
        e.vertical(1, false);
        assert_eq!(e.selecionados(), 0);
    }

    #[test]
    fn salvar_regrava_o_que_foi_digitado() {
        let dir = std::env::temp_dir().join(format!("gpui-bench-t-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let v = VaultIo::open(&dir);
        let mut e = ed("um\n\ndois\n");
        e.colocar_caret_no_fim(1);
        e.inserir("!!");
        e.salvar(&v, "p.md").unwrap();
        assert!(v.read_page("p.md").unwrap().contains("dois!!"));
        let _ = std::fs::remove_dir_all(dir);
    }
}
