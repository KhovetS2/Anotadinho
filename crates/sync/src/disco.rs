//! Ler e escrever o vault do jeito que a sincronização precisa.

use std::path::Path;

use anotadinho_core::sincronia::{fora_da_sincronia, Manifesto};

/// O manifesto do vault agora: todo arquivo comum que sincroniza.
///
/// Link simbólico fica de fora: seguir um poderia sincronizar uma pasta
/// inteira de fora do vault.
pub fn varrer(raiz: &Path) -> Result<Manifesto, String> {
    if !raiz.is_dir() {
        return Err(format!("{} não é uma pasta", raiz.display()));
    }
    let mut m = Manifesto::new();
    let it = walkdir::WalkDir::new(raiz).follow_links(false).into_iter().filter_entry(|e| {
        let rel = relativo(raiz, e.path());
        rel.is_empty() || !fora_da_sincronia(&if e.file_type().is_dir() { format!("{rel}/") } else { rel })
    });
    for e in it {
        let e = e.map_err(|e| format!("lendo o vault: {e}"))?;
        if !e.file_type().is_file() {
            continue;
        }
        let rel = relativo(raiz, e.path());
        let bytes = std::fs::read(e.path()).map_err(|err| format!("{rel}: {err}"))?;
        m.insert(rel, crate::cripto::hash(&bytes));
    }
    Ok(m)
}

fn relativo(raiz: &Path, p: &Path) -> String {
    p.strip_prefix(raiz)
        .unwrap_or(p)
        .components()
        .map(|c| c.as_os_str().to_string_lossy().to_string())
        .collect::<Vec<_>>()
        .join("/")
}

/// O hash do arquivo como está agora, `None` se não existe.
pub fn hash_atual(raiz: &Path, caminho: &str) -> Option<String> {
    std::fs::read(raiz.join(caminho)).ok().map(|b| crate::cripto::hash(&b))
}

/// Escreve inteiro ou nada: o app aberto não pode ler meio arquivo.
pub fn escrever(raiz: &Path, caminho: &str, bytes: &[u8]) -> Result<(), String> {
    let destino = raiz.join(caminho);
    if let Some(pai) = destino.parent() {
        std::fs::create_dir_all(pai).map_err(|e| format!("{caminho}: {e}"))?;
    }
    let tmp = raiz.join(format!("{caminho}.sync-tmp"));
    std::fs::write(&tmp, bytes).map_err(|e| format!("{caminho}: {e}"))?;
    std::fs::rename(&tmp, &destino).map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        format!("{caminho}: {e}")
    })
}

/// Apaga e leva junto as pastas que ficaram vazias, até a raiz.
pub fn apagar(raiz: &Path, caminho: &str) -> Result<(), String> {
    let alvo = raiz.join(caminho);
    std::fs::remove_file(&alvo).map_err(|e| format!("{caminho}: {e}"))?;
    let mut pasta = alvo.parent();
    while let Some(p) = pasta {
        if p == raiz || std::fs::remove_dir(p).is_err() {
            break;
        }
        pasta = p.parent();
    }
    Ok(())
}
