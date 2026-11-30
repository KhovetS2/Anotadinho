//! A tela de escolher o vault (ciclo 535), a mesma do primeiro início da
//! janela: os recentes, abrir uma pasta e criar um vault novo.
//!
//! Antes, sem `--vault` e sem último vault, a TUI saía com uma mensagem
//! pedindo o caminho na linha de comando.
//!
//! Aqui só há estado e desenho; quem abre e cria é o `main`, que fala com
//! o disco. É o que deixa a tela testável sem vault nenhum.

use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Paragraph};
use ratatui::Frame;

use crate::componentes::Campo;
use crate::tema::{Realce, Tema};

/// Quantos vaults a lista de recentes guarda.
pub const MAXIMO_DE_RECENTES: usize = 8;

/// Põe `vault` no topo dos recentes, sem repetir.
pub fn lembrar(recentes: &mut Vec<String>, vault: &str) {
    recentes.retain(|r| r != vault);
    recentes.insert(0, vault.to_string());
    recentes.truncate(MAXIMO_DE_RECENTES);
}

/// O que a pessoa pediu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Pedido {
    /// Abrir o vault desta pasta.
    Abrir(String),
    /// Preparar um vault novo nesta pasta.
    Criar(String),
    /// Sair sem abrir nada.
    Sair,
}

/// A tela.
#[derive(Debug, Default)]
pub struct TelaDeVault {
    /// Os vaults abertos antes, do mais novo ao mais velho.
    pub recentes: Vec<String>,
    /// A linha acesa: os recentes, depois "abrir" e "criar".
    pub selecionado: usize,
    /// Digitando um caminho: se é pra criar, e o que já foi escrito.
    pub campo: Option<(bool, Campo)>,
    /// Por que o último pedido não deu certo.
    pub erro: Option<String>,
}

impl TelaDeVault {
    /// A tela com estes recentes.
    pub fn nova(recentes: Vec<String>) -> Self {
        Self { recentes, ..Self::default() }
    }

    /// Uma tecla. `completar` devolve o caminho com a pasta completada.
    pub fn tecla(&mut self, tecla: &str, completar: impl Fn(&str) -> String) -> Option<Pedido> {
        if let Some((criar, campo)) = &mut self.campo {
            match tecla {
                "Escape" => {
                    self.campo = None;
                    self.erro = None;
                }
                "Tab" => *campo = Campo::com(completar(&campo.texto)),
                "Enter" => {
                    let caminho = campo.texto.trim().to_string();
                    if !caminho.is_empty() {
                        return Some(if *criar { Pedido::Criar(caminho) } else { Pedido::Abrir(caminho) });
                    }
                }
                outra => {
                    campo.tecla(outra);
                    self.erro = None;
                }
            }
            return None;
        }
        let abrir = self.recentes.len();
        let criar = abrir + 1;
        match tecla {
            "j" | "ArrowDown" => self.selecionado = (self.selecionado + 1).min(criar),
            "k" | "ArrowUp" => self.selecionado = self.selecionado.saturating_sub(1),
            "q" | "Escape" | "Ctrl+c" => return Some(Pedido::Sair),
            "a" => self.digitar(false),
            "c" => self.digitar(true),
            "Enter" if self.selecionado < abrir => return Some(Pedido::Abrir(self.recentes[self.selecionado].clone())),
            "Enter" => self.digitar(self.selecionado == criar),
            _ => {}
        }
        None
    }

    fn digitar(&mut self, criar: bool) {
        self.campo = Some((criar, Campo::com("~/")));
        self.erro = None;
    }

    /// Texto colado vai pro campo.
    pub fn colar(&mut self, texto: &str) {
        if let Some((_, campo)) = &mut self.campo {
            let limpo = texto.trim();
            // Colar um caminho inteiro por cima do `~/` inicial.
            if campo.texto == "~/" && (limpo.starts_with('/') || limpo.starts_with('~') || limpo.get(1..2) == Some(":")) {
                *campo = Campo::com(limpo);
            } else {
                campo.inserir(limpo);
            }
        }
    }
}

fn encurtar(caminho: &str, cabe: usize) -> String {
    let n = caminho.chars().count();
    if n <= cabe {
        return caminho.to_string();
    }
    format!("…{}", caminho.chars().skip(n + 1 - cabe.max(1)).collect::<String>())
}

/// Desenha a tela, centrada.
pub fn desenhar(f: &mut Frame, tela: &TelaDeVault, tema: &Tema) {
    let area = f.area();
    f.render_widget(Block::default().style(tema.estilo(Realce::Fundo)), area);
    let apagado = Style::default().fg(tema.var("text-muted"));
    let texto = Style::default().fg(tema.var("text-primary"));
    let largura = area.width.saturating_sub(4).min(76);
    let item = |i: usize, rotulo: String, detalhe: &str| -> Line<'static> {
        let aceso = tela.campo.is_none() && tela.selecionado == i;
        let estilo = if aceso { tema.estilo(Realce::Cursor) } else { texto };
        Line::from(vec![
            Span::styled(if aceso { " ▸ " } else { "   " }, estilo),
            Span::styled(rotulo, estilo),
            Span::styled(format!("  {detalhe}"), apagado),
        ])
    };

    let mut linhas = vec![
        Line::from(Span::styled(" Anotadinho", texto.add_modifier(Modifier::BOLD))),
        Line::from(Span::styled(" Escolha o vault: a pasta onde moram as suas notas.", apagado)),
        Line::from(""),
    ];
    if !tela.recentes.is_empty() {
        linhas.push(Line::from(Span::styled(" VAULTS RECENTES", apagado.add_modifier(Modifier::BOLD))));
        for (i, caminho) in tela.recentes.iter().enumerate() {
            let nome = caminho.trim_end_matches(['/', '\\']).rsplit(['/', '\\']).next().unwrap_or(caminho);
            // O fim do caminho é o que distingue um vault do outro: o que
            // não cabe sai do começo.
            let cabe = (largura as usize).saturating_sub(nome.chars().count() + 8);
            linhas.push(item(i, nome.to_string(), &encurtar(caminho, cabe)));
        }
        linhas.push(Line::from(""));
    }
    let n = tela.recentes.len();
    linhas.push(item(n, "Abrir vault".into(), "uma pasta que já tem notas  (a)"));
    linhas.push(item(n + 1, "Criar vault novo".into(), "prepara a estrutura numa pasta  (c)"));
    linhas.push(Line::from(""));
    if let Some((criar, campo)) = &tela.campo {
        linhas.push(Line::from(Span::styled(
            if *criar { " Onde criar o vault:" } else { " Pasta do vault:" },
            texto,
        )));
        let mut spans = vec![Span::raw(" ")];
        spans.extend(campo.spans(texto, "", tema));
        linhas.push(Line::from(spans));
        linhas.push(Line::from(Span::styled(" Enter confirma · Tab completa a pasta · Esc volta", apagado)));
    } else {
        linhas.push(Line::from(Span::styled(" j k escolhem · Enter abre · q sai", apagado)));
    }
    if let Some(erro) = &tela.erro {
        linhas.push(Line::from(""));
        linhas.push(Line::from(Span::styled(format!(" {erro}"), Style::default().fg(tema.var("error")))));
    }
    linhas.push(Line::from(""));
    linhas.push(Line::from(Span::styled(" Sem servidor. A sincronização é manual: git, pendrive ou cópia da pasta.", apagado)));

    let altura = (linhas.len() as u16 + 2).min(area.height);
    let caixa = Rect::new(
        area.x + area.width.saturating_sub(largura) / 2,
        area.y + area.height.saturating_sub(altura) / 2,
        largura,
        altura,
    );
    let borda = Block::default().borders(Borders::ALL).border_style(tema.estilo(Realce::Borda));
    f.render_widget(Paragraph::new(linhas).wrap(ratatui::widgets::Wrap { trim: false }).block(borda), caixa);
}

/// Completa a última pasta de `digitado` com o que `listar` achar na de
/// cima: o trecho comum a todas as candidatas, e `/` quando só há uma.
pub fn completar_caminho(digitado: &str, listar: impl Fn(&str) -> Vec<String>) -> String {
    let Some(corte) = digitado.rfind(['/', '\\']) else { return digitado.to_string() };
    let (pai, comeco) = digitado.split_at(corte + 1);
    let candidatas: Vec<String> = listar(pai)
        .into_iter()
        .filter(|n| n.starts_with(comeco) && (comeco.starts_with('.') || !n.starts_with('.')))
        .collect();
    let Some(primeira) = candidatas.first() else { return digitado.to_string() };
    let mut comum = primeira.clone();
    for c in &candidatas {
        while !c.starts_with(&comum) {
            comum.pop();
        }
    }
    let barra = if candidatas.len() == 1 { &digitado[corte..=corte] } else { "" };
    format!("{pai}{comum}{barra}")
}

#[cfg(test)]
mod testes {
    use super::*;
    use ratatui::backend::TestBackend;
    use ratatui::Terminal;

    fn desenho(tela: &TelaDeVault) -> String {
        let mut term = Terminal::new(TestBackend::new(90, 30)).unwrap();
        term.draw(|f| desenhar(f, tela, &Tema::novo("anotadinho"))).unwrap();
        term.backend().buffer().content().iter().map(|c| c.symbol()).collect()
    }

    #[test]
    fn mostra_recentes_e_abre_o_escolhido() {
        let mut t = TelaDeVault::nova(vec!["/home/ana/notas".into(), "/home/ana/outro".into()]);
        let d = desenho(&t);
        for esperado in ["VAULTS RECENTES", "notas", "Abrir vault", "Criar vault novo"] {
            assert!(d.contains(esperado), "faltou {esperado}: {d}");
        }
        t.tecla("j", str::to_string);
        assert_eq!(t.tecla("Enter", str::to_string), Some(Pedido::Abrir("/home/ana/outro".into())));
    }

    #[test]
    fn sem_recentes_da_pra_digitar_e_criar() {
        let mut t = TelaDeVault::nova(Vec::new());
        assert!(!desenho(&t).contains("RECENTES"));
        assert_eq!(t.tecla("j", str::to_string), None);
        assert_eq!(t.tecla("Enter", str::to_string), None);
        // `q` digitado é texto, não sair.
        for c in ["q", "1"] {
            assert_eq!(t.tecla(c, str::to_string), None);
        }
        assert_eq!(t.tecla("Enter", str::to_string), Some(Pedido::Criar("~/q1".into())));
        t.tecla("Escape", str::to_string);
        assert_eq!(t.tecla("q", str::to_string), Some(Pedido::Sair));
        t.tecla("a", str::to_string);
        t.colar("/tmp/v\n");
        assert_eq!(t.tecla("Enter", str::to_string), Some(Pedido::Abrir("/tmp/v".into())));
    }

    #[test]
    fn completa_a_pasta_e_lembra_sem_repetir() {
        let listar = |_: &str| vec!["notas".to_string(), "notebooks".to_string(), ".oculta".to_string()];
        assert_eq!(completar_caminho("~/no", listar), "~/not");
        assert_eq!(completar_caminho("~/nota", listar), "~/notas/");
        assert_eq!(completar_caminho("~/x", listar), "~/x");
        assert_eq!(encurtar("/um/caminho/comprido", 10), "…/comprido");
        assert_eq!(encurtar("/curto", 10), "/curto");
        let mut r = vec!["a".to_string(), "b".to_string()];
        lembrar(&mut r, "b");
        assert_eq!(r, ["b", "a"]);
    }
}
