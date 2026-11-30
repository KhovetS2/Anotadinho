//! O markdown de uma mensagem da conversa, desenhado pra LER (ciclo 532).
//!
//! A página desenha o markdown pra editar: cada linha é uma unidade em que
//! o cursor pousa, e a tabela que não vem sozinha num bloco fica crua. Numa
//! resposta de agente isso é o caso comum (a tabela colada no "Segue a
//! comparação:"), e a resposta ficava ilegível. Aqui ninguém edita, então
//! nada se corta: célula e linha de código quebram.

use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

use crate::tema::{Realce, Tema};

/// Menor coluna que ainda se lê; abaixo disso a tabela vira ficha.
const COLUNA_MINIMA: usize = 6;

type Celulas = Vec<(char, Style)>;

enum Pedaco {
    Prosa(String),
    Tabela(Vec<String>),
}

/// As linhas do corpo de uma mensagem, já quebradas em `largura`.
pub(crate) fn corpo(texto: &str, tema: &Tema, largura: usize) -> Vec<Line<'static>> {
    let mut fora: Vec<Line<'static>> = Vec::new();
    for pedaco in separar(texto) {
        let linhas = match pedaco {
            Pedaco::Prosa(p) => prosa(&p, tema, largura),
            Pedaco::Tabela(t) => tabela(&t, tema, largura),
        };
        if linhas.is_empty() {
            continue;
        }
        if !fora.is_empty() {
            fora.push(Line::from(""));
        }
        fora.extend(linhas);
    }
    fora
}

/// A mensagem tem tabela? Então ela merece a largura toda.
pub(crate) fn tem_tabela(texto: &str) -> bool {
    separar(texto).iter().any(|p| matches!(p, Pedaco::Tabela(_)))
}

fn e_separador(linha: &str) -> bool {
    let linha = linha.trim();
    linha.starts_with('|')
        && celulas_da_linha(linha).iter().all(|c| c.contains('-') && c.chars().all(|ch| matches!(ch, '-' | ':')))
}

/// Separa as tabelas do resto, sem olhar dentro de cerca de código.
fn separar(texto: &str) -> Vec<Pedaco> {
    let linhas: Vec<&str> = texto.lines().collect();
    let mut fora = Vec::new();
    let mut prosa = String::new();
    let mut na_cerca = false;
    let mut i = 0;
    while i < linhas.len() {
        let l = linhas[i];
        if l.trim_start().starts_with("```") {
            na_cerca = !na_cerca;
        } else if !na_cerca && l.trim_start().starts_with('|') && linhas.get(i + 1).is_some_and(|s| e_separador(s)) {
            if !prosa.trim().is_empty() {
                fora.push(Pedaco::Prosa(std::mem::take(&mut prosa)));
            }
            prosa.clear();
            let mut tabela = Vec::new();
            while i < linhas.len() && linhas[i].trim_start().starts_with('|') {
                tabela.push(linhas[i].trim().to_string());
                i += 1;
            }
            fora.push(Pedaco::Tabela(tabela));
            continue;
        }
        prosa.push_str(l);
        prosa.push('\n');
        i += 1;
    }
    if !prosa.trim().is_empty() {
        fora.push(Pedaco::Prosa(prosa));
    }
    fora
}

/// Tudo que não é tabela: o mesmo desenho da página, com uma linha em
/// branco entre os blocos e o código sem perder o recuo.
fn prosa(texto: &str, tema: &Tema, largura: usize) -> Vec<Line<'static>> {
    use anotadinho_core::unidade::Tipo;
    let arvore = anotadinho_core::analise::analisar(texto);
    let mut fora = Vec::new();
    let mut bloco = None;
    for l in &crate::tela::linhas(&arvore) {
        if matches!(l.tipo, Tipo::Lista | Tipo::ListaOrdenada) {
            continue;
        }
        let deste = l.caminho.first().copied();
        if bloco.is_some() && bloco != deste {
            fora.push(Line::from(""));
        }
        bloco = deste;
        if let (Tipo::Codigo(lingua), false) = (&l.tipo, l.enfeite) {
            let fonte = arvore.em(&l.caminho).map(|u| u.texto.as_str()).unwrap_or("");
            fora.extend(codigo(fonte, lingua.as_deref(), l.nivel, largura, tema));
            continue;
        }
        // O `##` fica à vista na página porque ali se edita. Aqui o título
        // já se vê pelo estilo.
        let mut l = l.clone();
        if matches!(l.tipo, Tipo::Titulo(_)) {
            l.marca.clear();
        }
        let linha = super::linha_estilizada(&l, false, false, tema, largura);
        let marca = l.marca.clone();
        let recuo = 2 * l.nivel + if marca.trim().is_empty() { 0 } else { marca.chars().count() + 1 };
        fora.extend(super::quebrar_texto(linha, largura, recuo));
    }
    fora
}

/// A caixa de código da página corta a linha comprida com `…`. Aqui ela só
/// serve quando tudo cabe; senão, o código quebra.
fn codigo(fonte: &str, lingua: Option<&str>, nivel: usize, largura: usize, tema: &Tema) -> Vec<Line<'static>> {
    let linhas = crate::codigo::linhas_de(fonte);
    let folga = 2 * nivel + 6;
    if linhas.iter().all(|l| l.width() + folga <= largura) {
        return crate::codigo::desenhar(fonte, lingua, nivel, largura, usize::MAX / 2, tema);
    }
    let estilo = tema.estilo(Realce::Codigo);
    let recuo = " ".repeat(2 * nivel);
    linhas
        .iter()
        .flat_map(|l| {
            let cabe = largura.saturating_sub(recuo.len()).max(1);
            let letras: Vec<char> = l.chars().collect();
            let mut partes = vec![String::new()];
            let mut usado = 0;
            for c in letras {
                let w = c.width().unwrap_or(0);
                if usado + w > cabe {
                    partes.push(String::new());
                    usado = 0;
                }
                usado += w;
                partes.last_mut().expect("começa com uma").push(c);
            }
            partes.into_iter().map(|p| Line::from(vec![Span::raw(recuo.clone()), Span::styled(p, estilo)])).collect::<Vec<_>>()
        })
        .collect()
}

/// As células de uma linha `| a | b |`, respeitando o `\|`.
fn celulas_da_linha(linha: &str) -> Vec<String> {
    let miolo = linha.trim();
    let miolo = miolo.strip_prefix('|').unwrap_or(miolo);
    let mut fora = vec![String::new()];
    let mut letras = miolo.chars().peekable();
    while let Some(c) = letras.next() {
        match c {
            '\\' if letras.peek() == Some(&'|') => {
                fora.last_mut().expect("começa com uma").push('|');
                letras.next();
            }
            '|' => fora.push(String::new()),
            _ => fora.last_mut().expect("começa com uma").push(c),
        }
    }
    // O `|` que fecha a linha não abre coluna.
    if fora.len() > 1 && fora.last().is_some_and(|u| u.trim().is_empty()) && miolo.trim_end().ends_with('|') {
        fora.pop();
    }
    fora.into_iter().map(|c| c.trim().to_string()).collect()
}

/// O markdown de dentro de uma célula, sem os marcadores.
fn estilizar(celula: &str, base: Style, tema: &Tema) -> Celulas {
    let limpa = celula.replace("<br/>", " ").replace("<br />", " ").replace("<br>", " ");
    anotadinho_core::inline::trechos(&limpa)
        .iter()
        .flat_map(|t| {
            let estilo = super::estilo_do_trecho(&t.marcas, base, tema);
            t.texto.chars().map(move |c| (c, estilo)).collect::<Vec<_>>()
        })
        .collect()
}

fn largura_de(celulas: &[(char, Style)]) -> usize {
    celulas.iter().map(|(c, _)| c.width().unwrap_or(0)).sum()
}

/// Quebra por palavra, medindo em colunas do terminal.
fn quebrar(texto: &[(char, Style)], largura: usize) -> Vec<Celulas> {
    let largura = largura.max(2);
    let mut fora: Vec<Celulas> = vec![Vec::new()];
    for (i, palavra) in texto.split(|(c, _)| *c == ' ').enumerate() {
        let linha = fora.last_mut().expect("começa com uma");
        let espaco = usize::from(i > 0 && !linha.is_empty());
        if !linha.is_empty() && largura_de(linha) + espaco + largura_de(palavra) > largura {
            fora.push(Vec::new());
        } else if espaco == 1 {
            linha.push((' ', palavra.first().map_or_else(Style::default, |p| p.1)));
        }
        for &(c, estilo) in palavra {
            let linha = fora.last_mut().expect("começa com uma");
            if largura_de(linha) + c.width().unwrap_or(0) > largura {
                fora.push(Vec::new());
            }
            fora.last_mut().expect("começa com uma").push((c, estilo));
        }
    }
    fora
}

fn spans(celulas: Celulas) -> Vec<Span<'static>> {
    let mut fora: Vec<(String, Style)> = Vec::new();
    for (c, estilo) in celulas {
        match fora.last_mut() {
            Some((texto, e)) if *e == estilo => texto.push(c),
            _ => fora.push((c.to_string(), estilo)),
        }
    }
    fora.into_iter().map(|(t, e)| Span::styled(t, e)).collect()
}

#[derive(Clone, Copy)]
enum Lado {
    Esquerda,
    Centro,
    Direita,
}

fn tabela(linhas: &[String], tema: &Tema, largura: usize) -> Vec<Line<'static>> {
    let borda = Style::default().fg(tema.var("border"));
    let texto = Style::default().fg(tema.var("text-primary"));
    let cabecalho = celulas_da_linha(&linhas[0]);
    let n = cabecalho.len();
    let lados: Vec<Lado> = celulas_da_linha(&linhas[1])
        .iter()
        .map(|c| match (c.starts_with(':'), c.ends_with(':')) {
            (true, true) => Lado::Centro,
            (false, true) => Lado::Direita,
            _ => Lado::Esquerda,
        })
        .collect();
    let fileira_de = |celulas: Vec<String>, base: Style| -> Vec<Celulas> {
        (0..n).map(|i| estilizar(celulas.get(i).map(String::as_str).unwrap_or(""), base, tema)).collect()
    };
    let cab = fileira_de(cabecalho, texto.add_modifier(Modifier::BOLD));
    let corpo: Vec<Vec<Celulas>> = linhas[2..].iter().map(|l| fileira_de(celulas_da_linha(l), texto)).collect();

    let mut larguras: Vec<usize> = (0..n)
        .map(|i| std::iter::once(&cab).chain(&corpo).map(|f| largura_de(&f[i])).max().unwrap_or(0).max(1))
        .collect();
    // Cada coluna gasta o texto mais ` │`; e há a borda da esquerda.
    let disponivel = largura.saturating_sub(3 * n + 1);
    while larguras.iter().sum::<usize>() > disponivel {
        let maior = larguras.iter().enumerate().filter(|(_, w)| **w > COLUNA_MINIMA).max_by_key(|(_, w)| **w);
        let Some((i, _)) = maior else {
            return fichas(&cab, &corpo, tema, largura);
        };
        larguras[i] -= 1;
    }

    let regua = |a: &str, m: &str, z: &str| -> Line<'static> {
        let meio: Vec<String> = larguras.iter().map(|w| "─".repeat(w + 2)).collect();
        Line::from(Span::styled(format!("{a}{}{z}", meio.join(m)), borda))
    };
    let fileira = |f: &[Celulas]| -> Vec<Line<'static>> {
        let partes: Vec<Vec<Celulas>> = f.iter().zip(&larguras).map(|(c, w)| quebrar(c, *w)).collect();
        let altura = partes.iter().map(Vec::len).max().unwrap_or(1);
        (0..altura)
            .map(|k| {
                let mut linha = vec![Span::styled("│", borda)];
                for (i, w) in larguras.iter().enumerate() {
                    let pedaco = partes[i].get(k).cloned().unwrap_or_default();
                    let sobra = w.saturating_sub(largura_de(&pedaco));
                    let antes = match lados.get(i).copied().unwrap_or(Lado::Esquerda) {
                        Lado::Esquerda => 0,
                        Lado::Centro => sobra / 2,
                        Lado::Direita => sobra,
                    };
                    linha.push(Span::raw(" ".repeat(antes + 1)));
                    linha.extend(spans(pedaco));
                    linha.push(Span::raw(" ".repeat(sobra - antes + 1)));
                    linha.push(Span::styled("│", borda));
                }
                Line::from(linha)
            })
            .collect()
    };
    let desenhadas: Vec<Vec<Line<'static>>> = corpo.iter().map(|f| fileira(f)).collect();
    // Com célula quebrada, sem régua não se sabe onde a fileira acaba.
    let quebrou = desenhadas.iter().any(|f| f.len() > 1);
    let mut fora = vec![regua("┌", "┬", "┐")];
    fora.extend(fileira(&cab));
    fora.push(regua("├", "┼", "┤"));
    for (i, f) in desenhadas.into_iter().enumerate() {
        if quebrou && i > 0 {
            fora.push(regua("├", "┼", "┤"));
        }
        fora.extend(f);
    }
    fora.push(regua("└", "┴", "┘"));
    fora
}

/// Colunas demais pra largura: uma ficha `coluna: valor` por fileira.
fn fichas(cab: &[Celulas], corpo: &[Vec<Celulas>], tema: &Tema, largura: usize) -> Vec<Line<'static>> {
    let borda = Style::default().fg(tema.var("border"));
    let mut fora = Vec::new();
    for (i, fileira) in corpo.iter().enumerate() {
        if i > 0 {
            fora.push(Line::from(Span::styled("─".repeat(largura), borda)));
        }
        for (nome, valor) in cab.iter().zip(fileira) {
            let mut linha = nome.clone();
            let estilo = Style::default().fg(tema.var("text-muted"));
            linha.extend([(':', estilo), (' ', estilo)]);
            linha.extend(valor.iter().copied());
            fora.extend(quebrar(&linha, largura).into_iter().map(|p| Line::from(spans(p))));
        }
    }
    fora
}
