//! Pra onde os atalhos da lateral levam (ciclo 533).
//!
//! "Kanban" não é uma página: pode haver várias. A regra aprovada é a
//! última daquele tipo que a pessoa abriu; sem ela, a criada mais
//! recentemente; sem nenhuma, oferecer criar.

use std::collections::BTreeMap;

use anotadinho_core::index::PageIndexEntry;

/// A página de um atalho "por tipo". `None` = não há nenhuma.
pub fn destino<'a>(
    tipo: &str,
    ultimos: &BTreeMap<String, String>,
    paginas: &'a [PageIndexEntry],
) -> Option<&'a PageIndexEntry> {
    let do_tipo = |p: &&PageIndexEntry| p.page_type == tipo && !p.path.starts_with("templates/");
    if let Some(ultimo) = ultimos.get(tipo) {
        if let Some(p) = paginas.iter().filter(do_tipo).find(|p| &p.path == ultimo) {
            return Some(p);
        }
    }
    // O vault não guarda quando o arquivo mudou; vale o `created`, e o
    // caminho desempata (conversa tem o carimbo no nome).
    paginas.iter().filter(do_tipo).max_by_key(|p| (p.properties.get("created"), &p.path))
}

/// O `type:` do frontmatter; sem ele, página de texto.
pub fn tipo_da_pagina(texto: &str) -> String {
    let (frontmatter, _) = anotadinho_core::MarkdownCodec::split_frontmatter_text(texto);
    frontmatter
        .lines()
        .find_map(|l| l.strip_prefix("type:"))
        .map(|v| v.trim().trim_matches(['"', '\'']).to_string())
        .filter(|v| !v.is_empty())
        .unwrap_or_else(|| "md".to_string())
}

#[cfg(test)]
mod testes {
    use super::*;

    fn pagina(path: &str, texto: &str) -> PageIndexEntry {
        PageIndexEntry::from_content(path, path, "pages", texto)
    }

    #[test]
    fn a_ultima_aberta_vence_senao_a_criada_por_ultimo() {
        let paginas = vec![
            pagina("pages/b.md", "---\ntype: kanban\ncreated: 2026-01-01\n---\n"),
            pagina("pages/a.md", "---\ntype: kanban\ncreated: 2026-05-01\n---\n"),
            pagina("templates/t.md", "---\ntype: kanban\ncreated: 2027-01-01\n---\n"),
            pagina("pages/nota.md", "texto\n"),
        ];
        let mut ultimos = BTreeMap::new();
        assert_eq!(destino("kanban", &ultimos, &paginas).unwrap().path, "pages/a.md");
        ultimos.insert("kanban".into(), "pages/b.md".into());
        assert_eq!(destino("kanban", &ultimos, &paginas).unwrap().path, "pages/b.md");
        // A última foi apagada.
        ultimos.insert("kanban".into(), "pages/sumiu.md".into());
        assert_eq!(destino("kanban", &ultimos, &paginas).unwrap().path, "pages/a.md");
        assert!(destino("graph", &ultimos, &paginas).is_none());
        assert_eq!(destino("md", &ultimos, &paginas).unwrap().path, "pages/nota.md");
        assert_eq!(tipo_da_pagina("---\ntype: \"conversa\"\n---\n"), "conversa");
        assert_eq!(tipo_da_pagina("sem nada"), "md");
    }
}
