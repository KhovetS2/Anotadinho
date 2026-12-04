//! Trocas por trecho e mescla de três vias (ciclo 537).
//!
//! Proposta com a página inteira tem um defeito: três pedidos escritos em
//! cima da mesma foto do disco se apagam, e só o último sobrevive. Aqui
//! moram os dois remédios: dizer SÓ o trecho que muda, e juntar duas
//! versões que partiram da mesma base.

use serde::{Deserialize, Serialize};

/// Uma troca: `antigo` sai, `novo` entra. `antigo` vazio acrescenta no fim.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Troca {
    #[serde(default)]
    pub antigo: String,
    pub novo: String,
}

/// Aplica as trocas em ordem. Ou entram todas, ou nenhuma.
///
/// O trecho antigo precisa aparecer UMA vez: com duas ocorrências não há
/// como saber qual o agente quis, e escolher a primeira edita o lugar errado.
pub fn aplicar_trocas(texto: &str, trocas: &[Troca]) -> Result<String, String> {
    if trocas.is_empty() {
        return Err("nenhum trecho na proposta".into());
    }
    // Página gravada no Windows tem `\r\n`; o agente escreve `\n`.
    let crlf = texto.contains("\r\n");
    let adaptar = |s: &str| {
        if crlf {
            s.replace("\r\n", "\n").replace('\n', "\r\n")
        } else {
            s.to_string()
        }
    };
    let mut atual = texto.to_string();
    for (i, t) in trocas.iter().enumerate() {
        let mut antigo = adaptar(&t.antigo);
        let mut novo = adaptar(&t.novo);
        if antigo.is_empty() {
            if !atual.is_empty() && !atual.ends_with('\n') {
                atual.push_str(&adaptar("\n"));
            }
            atual.push_str(&novo);
            continue;
        }
        let mut vezes = atual.matches(&antigo).count();
        // Bloco `|` do YAML termina em quebra de linha, e a última linha da
        // página pode não ter nenhuma.
        if vezes == 0 && antigo.ends_with('\n') {
            let curto = antigo.trim_end_matches(['\r', '\n']).to_string();
            if atual.ends_with(&curto) {
                antigo = curto;
                novo = novo.trim_end_matches(['\r', '\n']).to_string();
                vezes = atual.matches(&antigo).count();
            }
        }
        let inicio: String = t.antigo.trim().chars().take(60).collect();
        match vezes {
            1 => atual = atual.replacen(&antigo, &novo, 1),
            0 => return Err(format!("trecho {}: não achei na página: \"{inicio}\"", i + 1)),
            n => {
                return Err(format!(
                    "trecho {}: \"{inicio}\" aparece {n} vezes — inclua linhas vizinhas até ficar único",
                    i + 1
                ))
            }
        }
    }
    Ok(atual)
}

/// Um pedaço trocado: as linhas `inicio..fim` da base viram `novas`.
#[derive(Debug, PartialEq)]
struct Pedaco<'a> {
    inicio: usize,
    fim: usize,
    novas: Vec<&'a str>,
}

fn pedacos<'a>(base: &[&str], outro: &[&'a str]) -> Vec<Pedaco<'a>> {
    let (n, m) = (base.len(), outro.len());
    let mut lcs = vec![vec![0usize; m + 1]; n + 1];
    for i in (0..n).rev() {
        for j in (0..m).rev() {
            lcs[i][j] = if base[i] == outro[j] { lcs[i + 1][j + 1] + 1 } else { lcs[i + 1][j].max(lcs[i][j + 1]) };
        }
    }
    let mut fora = Vec::new();
    let mut aberto: Option<Pedaco<'a>> = None;
    let (mut i, mut j) = (0, 0);
    while i < n || j < m {
        if i < n && j < m && base[i] == outro[j] {
            fora.extend(aberto.take());
            i += 1;
            j += 1;
            continue;
        }
        let p = aberto.get_or_insert(Pedaco { inicio: i, fim: i, novas: Vec::new() });
        if i < n && (j == m || lcs[i + 1][j] >= lcs[i][j + 1]) {
            i += 1;
            p.fim = i;
        } else {
            p.novas.push(outro[j]);
            j += 1;
        }
    }
    fora.extend(aberto);
    fora
}

/// Os dois pedaços disputam o mesmo lugar da base.
fn batem(a: &Pedaco, b: &Pedaco) -> bool {
    let insercao = |p: &Pedaco| p.inicio == p.fim;
    match (insercao(a), insercao(b)) {
        // Duas inserções no mesmo ponto não têm ordem certa.
        (true, true) => a.inicio == b.inicio,
        (true, false) => a.inicio > b.inicio && a.inicio < b.fim,
        (false, true) => b.inicio > a.inicio && b.inicio < a.fim,
        (false, false) => a.inicio < b.fim && b.inicio < a.fim,
    }
}

/// Junta o que `a` e `b` mudaram em cima de `base`. `None` quando mudaram
/// o mesmo lugar de jeitos diferentes: quem decide aí é uma pessoa.
pub fn mesclar(base: &str, a: &str, b: &str) -> Option<String> {
    if a == b || b == base {
        return Some(a.to_string());
    }
    if a == base {
        return Some(b.to_string());
    }
    // Sem a quebra no fim, "x" e "x\n" contariam como linhas diferentes.
    let fechar = |s: &str| if s.is_empty() || s.ends_with('\n') { s.to_string() } else { format!("{s}\n") };
    let (base, a, b) = (fechar(base), fechar(a), fechar(b));
    let linhas: Vec<&str> = base.split_inclusive('\n').collect();
    let la: Vec<&str> = a.split_inclusive('\n').collect();
    let lb: Vec<&str> = b.split_inclusive('\n').collect();
    let mut todos = pedacos(&linhas, &la);
    for p in pedacos(&linhas, &lb) {
        if todos.contains(&p) {
            continue;
        }
        if todos.iter().any(|q| batem(q, &p)) {
            return None;
        }
        todos.push(p);
    }
    // Inserção vem antes da troca que começa na mesma linha.
    todos.sort_by_key(|p| (p.inicio, p.fim));
    let mut out = String::new();
    let mut i = 0;
    for p in todos {
        out.extend(linhas[i..p.inicio].iter().copied());
        out.extend(p.novas.iter().copied());
        i = p.fim;
    }
    out.extend(linhas[i..].iter().copied());
    Some(out)
}

/// Como `mesclar`, mas sem desistir: o que não disputa lugar entra nas
/// duas saídas, e cada trecho disputado sai como `a` o escreveu na
/// primeira e como `b` o escreveu na segunda (ciclo 546).
///
/// É o que deixa o conflito da sincronização virar proposta: a página
/// fica com a primeira, a proposta leva a segunda, e o diff entre as duas
/// mostra SÓ o que precisa de decisão. Com a versão inteira de lá, o diff
/// também desfaria as mudanças daqui que não brigavam com nada.
pub fn mesclar_lados(base: &str, a: &str, b: &str) -> (String, String) {
    if let Some(m) = mesclar(base, a, b) {
        return (m.clone(), m);
    }
    let fechar = |s: &str| if s.is_empty() || s.ends_with('\n') { s.to_string() } else { format!("{s}\n") };
    let (base, a, b) = (fechar(base), fechar(a), fechar(b));
    let linhas: Vec<&str> = base.split_inclusive('\n').collect();
    let la: Vec<&str> = a.split_inclusive('\n').collect();
    let lb: Vec<&str> = b.split_inclusive('\n').collect();
    // (pedaço, é de a, é de b): o pedaço igual nos dois vale pros dois.
    let mut todos: Vec<(Pedaco, bool, bool)> = pedacos(&linhas, &la).into_iter().map(|p| (p, true, false)).collect();
    for p in pedacos(&linhas, &lb) {
        match todos.iter_mut().find(|(q, _, _)| *q == p) {
            Some(t) => t.2 = true,
            None => todos.push((p, false, true)),
        }
    }
    // Grupos de pedaços que se tocam, transitivamente: um trecho de `b`
    // pode cobrir dois de `a`, e os três decidem juntos.
    let n = todos.len();
    let mut grupo: Vec<usize> = (0..n).collect();
    fn raiz(g: &mut [usize], i: usize) -> usize {
        let mut r = i;
        while g[r] != r {
            r = g[r];
        }
        g[i] = r;
        r
    }
    for i in 0..n {
        for j in i + 1..n {
            let lados_diferentes = (todos[i].1 && !todos[i].2 && todos[j].2 && !todos[j].1)
                || (todos[i].2 && !todos[i].1 && todos[j].1 && !todos[j].2);
            if lados_diferentes && batem(&todos[i].0, &todos[j].0) {
                let (ri, rj) = (raiz(&mut grupo, i), raiz(&mut grupo, j));
                grupo[ri] = rj;
            }
        }
    }
    // Cada grupo vira um trecho só, com as linhas como cada lado o deixa.
    let aplicar = |inicio: usize, fim: usize, ps: &[&Pedaco], fora: &mut String| {
        let mut ps = ps.to_vec();
        ps.sort_by_key(|p| (p.inicio, p.fim));
        let mut i = inicio;
        for p in ps {
            fora.extend(linhas[i..p.inicio].iter().copied());
            fora.extend(p.novas.iter().copied());
            i = p.fim;
        }
        fora.extend(linhas[i..fim].iter().copied());
    };
    let mut trechos: Vec<(usize, usize, String, String)> = Vec::new();
    let raizes: Vec<usize> = (0..n).map(|i| raiz(&mut grupo, i)).collect();
    let mut vistos = std::collections::BTreeSet::new();
    for r in raizes.iter().copied() {
        if !vistos.insert(r) {
            continue;
        }
        let membros: Vec<&(Pedaco, bool, bool)> = (0..n).filter(|&i| raizes[i] == r).map(|i| &todos[i]).collect();
        let inicio = membros.iter().map(|m| m.0.inicio).min().unwrap_or(0);
        let fim = membros.iter().map(|m| m.0.fim).max().unwrap_or(0);
        let (mut sa, mut sb) = (String::new(), String::new());
        // Sozinho no grupo é pedaço sem disputa: vale pros dois lados.
        let sozinho = membros.len() == 1;
        let de_a: Vec<&Pedaco> = membros.iter().filter(|m| m.1 || sozinho).map(|m| &m.0).collect();
        let de_b: Vec<&Pedaco> = membros.iter().filter(|m| m.2 || sozinho).map(|m| &m.0).collect();
        aplicar(inicio, fim, &de_a, &mut sa);
        aplicar(inicio, fim, &de_b, &mut sb);
        trechos.push((inicio, fim, sa, sb));
    }
    trechos.sort_by_key(|t| (t.0, t.1));
    let (mut oa, mut ob) = (String::new(), String::new());
    let mut i = 0;
    for (inicio, fim, sa, sb) in trechos {
        let comum: String = linhas[i..inicio].concat();
        oa.push_str(&comum);
        ob.push_str(&comum);
        oa.push_str(&sa);
        ob.push_str(&sb);
        i = fim;
    }
    let resto: String = linhas[i..].concat();
    oa.push_str(&resto);
    ob.push_str(&resto);
    (oa, ob)
}

#[cfg(test)]
mod testes {
    #[test]
    fn mesclar_lados_isola_so_o_trecho_disputado() {
        let base = "um\ndois\ntrês\nquatro\n";
        let a = "UM\ndois\nTRÊS aqui\nquatro\n";
        let b = "um\ndois\nTRÊS lá\nquatro\ncinco\n";
        let (pa, pb) = mesclar_lados(base, a, b);
        // O que não briga entra nos dois; só a linha três difere.
        assert_eq!(pa, "UM\ndois\nTRÊS aqui\nquatro\ncinco\n");
        assert_eq!(pb, "UM\ndois\nTRÊS lá\nquatro\ncinco\n");
        // Sem base comum, cada lado é a página inteira.
        assert_eq!(mesclar_lados("", "x\n", "y\n"), ("x\n".to_string(), "y\n".to_string()));
        // Mescla limpa: as duas saídas iguais.
        let (pa, pb) = mesclar_lados(base, "UM\ndois\ntrês\nquatro\n", "um\ndois\ntrês\nQUATRO\n");
        assert_eq!((pa.as_str(), pb.as_str()), ("UM\ndois\ntrês\nQUATRO\n", "UM\ndois\ntrês\nQUATRO\n"));
    }

    #[test]
    fn mesclar_lados_junta_trechos_encadeados_num_grupo() {
        // `b` troca as linhas 2–4 inteiras; `a` mexe na 2 e na 4.
        let base = "1\n2\n3\n4\n5\n";
        let a = "1\nA2\n3\nA4\n5\n";
        let b = "1\nB\n5\n";
        assert_eq!(mesclar_lados(base, a, b), (a.to_string(), b.to_string()));
    }

    use super::*;

    fn troca(antigo: &str, novo: &str) -> Troca {
        Troca { antigo: antigo.into(), novo: novo.into() }
    }

    #[test]
    fn as_trocas_entram_em_ordem_e_vazio_acrescenta() {
        let r = aplicar_trocas("um\ndois\ntrês\n", &[troca("dois", "DOIS"), troca("", "quatro\n")]).unwrap();
        assert_eq!(r, "um\nDOIS\ntrês\nquatro\n");
    }

    #[test]
    fn trecho_ausente_ou_ambiguo_derruba_tudo() {
        let erro = aplicar_trocas("a\na\n", &[troca("a", "b")]).unwrap_err();
        assert!(erro.contains("2 vezes"), "{erro}");
        let erro = aplicar_trocas("a\n", &[troca("a", "b"), troca("zzz", "y")]).unwrap_err();
        assert!(erro.contains("trecho 2") && erro.contains("zzz"), "{erro}");
        assert!(aplicar_trocas("a\n", &[]).is_err());
    }

    #[test]
    fn crlf_e_ultima_linha_sem_quebra() {
        assert_eq!(aplicar_trocas("a\r\nb\r\n", &[troca("a\nb\n", "a\nc\n")]).unwrap(), "a\r\nc\r\n");
        assert_eq!(aplicar_trocas("a\nfim", &[troca("fim\n", "FIM\n")]).unwrap(), "a\nFIM");
    }

    #[test]
    fn mescla_mudancas_em_lugares_diferentes() {
        let base = "um\ndois\ntrês\nquatro\n";
        let r = mesclar(base, "UM\ndois\ntrês\nquatro\n", "um\ndois\ntrês\nQUATRO\ncinco\n");
        assert_eq!(r.as_deref(), Some("UM\ndois\ntrês\nQUATRO\ncinco\n"));
        // Linhas vizinhas trocadas também convivem.
        assert_eq!(mesclar("a\nb\n", "A\nb\n", "a\nB\n").as_deref(), Some("A\nB\n"));
    }

    #[test]
    fn o_mesmo_lugar_mudado_de_dois_jeitos_nao_mescla() {
        assert_eq!(mesclar("a\nb\n", "a\nx\n", "a\ny\n"), None);
        assert_eq!(mesclar("a\n", "a\nx\n", "a\ny\n"), None);
        // A mesma mudança dos dois lados não é conflito.
        assert_eq!(mesclar("a\nb\n", "a\nx\n", "a\nx\n").as_deref(), Some("a\nx\n"));
    }
}
