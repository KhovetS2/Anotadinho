//! O ditado inteiro com as pontas falsas: um `whisper-cli` de mentira
//! (script) e um servidor de LLM de mentira (TCP). O que se confere é o que
//! atravessa cada fronteira: o WAV que o whisper recebe, os argumentos, o
//! pedido que vai pro LLM.

#![cfg(unix)]

use std::io::{Read, Write};
use std::os::unix::fs::PermissionsExt;
use std::path::Path;

use anotadinho_voz::interprete::LlmLocal;
use anotadinho_voz::{Acao, Audio, Config, Contexto, Destino, Ditado};

fn fala(taxa: u32) -> Audio {
    let n = taxa as usize;
    Audio { amostras: (0..n).map(|i| (i as f32 * 0.05).sin() * 0.4).collect(), taxa }
}

/// Um whisper-cli que guarda os argumentos e a taxa do WAV recebido, e
/// imprime como o de verdade (espaço na frente, marca de silêncio).
fn whisper_falso(dir: &Path) -> String {
    let exe = dir.join("whisper-cli");
    let registro = dir.join("chamada.txt");
    std::fs::write(
        &exe,
        format!(
            "#!/bin/sh\necho \"$@\" > {r}\nwav=$(echo \"$@\" | sed 's/.*-f \\([^ ]*\\).*/\\1/')\nod -An -tu4 -j24 -N4 \"$wav\" >> {r}\nprintf ' Criar uma tarefa\\n\\n[BLANK_AUDIO]\\n'\n",
            r = registro.display()
        ),
    )
    .unwrap();
    std::fs::set_permissions(&exe, std::fs::Permissions::from_mode(0o755)).unwrap();
    exe.to_string_lossy().into_owned()
}

fn com_modelo(dir: &Path) -> Config {
    let modelo = dir.join("ggml-teste.bin");
    std::fs::write(&modelo, b"modelo").unwrap();
    Config { modelo: modelo.to_string_lossy().into_owned(), ..Config::default() }
}

#[test]
fn whisper_recebe_16k_e_a_fala_vai_pro_destino() {
    let dir = tempfile::tempdir().unwrap();
    let exe = whisper_falso(dir.path());
    let config = com_modelo(dir.path());
    let d = Ditado::da_config(&config, dir.path(), Some(exe)).unwrap();
    let r = d.processar(&fala(48_000), &Contexto::para(Destino::Conversa)).unwrap();
    assert_eq!(r.texto, "Criar uma tarefa");
    assert_eq!(r.acoes, [Acao::Perguntar { prompt: "Criar uma tarefa".into() }]);
    assert!(r.por.contains("whisper (teste)") && r.por.contains("direto"), "{}", r.por);
    let chamada = std::fs::read_to_string(dir.path().join("chamada.txt")).unwrap();
    assert!(chamada.contains("-l pt") && chamada.contains("-nt") && chamada.contains("-np"), "{chamada}");
    assert!(chamada.contains("16000"), "o microfone grava a 48 kHz; o whisper tem que receber 16 kHz: {chamada}");
    // O WAV temporário não fica pra trás.
    let wav = chamada.split_whitespace().skip_while(|a| *a != "-f").nth(1).unwrap().to_string();
    assert!(!Path::new(&wav).exists(), "{wav} ficou no disco");
}

#[test]
fn silencio_falta_de_whisper_e_de_modelo_sao_ditos() {
    let dir = tempfile::tempdir().unwrap();
    let exe = whisper_falso(dir.path());
    let config = com_modelo(dir.path());
    let d = Ditado::da_config(&config, dir.path(), Some(exe.clone())).unwrap();
    let silencio = Audio { amostras: vec![0.0; 16_000], taxa: 16_000 };
    assert!(d.processar(&silencio, &Contexto::para(Destino::Editor)).unwrap_err().contains("não ouvi"));
    assert!(!dir.path().join("chamada.txt").exists(), "silêncio não chama o modelo");
    let erro = Ditado::da_config(&config, dir.path(), None).err().unwrap();
    assert!(erro.contains("whisper-cli"), "{erro}");
    let erro = Ditado::da_config(&Config::default(), dir.path(), Some(exe)).err().unwrap();
    assert!(erro.contains("baixar o modelo small-q5_1"), "{erro}");
}

#[test]
fn o_llm_pequeno_recebe_o_esquema_e_devolve_acoes() {
    let dir = tempfile::tempdir().unwrap();
    let exe = whisper_falso(dir.path());
    let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/v1", l.local_addr().unwrap());
    let pedido = std::thread::spawn(move || {
        let (mut s, _) = l.accept().unwrap();
        let mut lido = Vec::new();
        let mut buf = [0u8; 4096];
        // Lê até o corpo inteiro chegar (Content-Length).
        loop {
            let n = s.read(&mut buf).unwrap();
            lido.extend_from_slice(&buf[..n]);
            let texto = String::from_utf8_lossy(&lido).to_string();
            if let Some(i) = texto.find("\r\n\r\n") {
                let tam: usize = texto
                    .lines()
                    .find_map(|l| l.to_lowercase().strip_prefix("content-length:").map(|v| v.trim().parse().unwrap()))
                    .unwrap_or(0);
                if lido.len() >= i + 4 + tam {
                    break;
                }
            }
        }
        let conteudo = r#"{"acoes":[{"acao":"criar_tarefa","projeto":"anotadinho","titulo":"Revisar a sincronização"}]}"#;
        let corpo = serde_json::json!({ "choices": [{ "message": { "content": conteudo } }] }).to_string();
        write!(s, "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{corpo}", corpo.len()).unwrap();
        String::from_utf8_lossy(&lido).to_string()
    });
    let config = Config { interprete: Some(LlmLocal { url, modelo: "qwen".into() }), ..com_modelo(dir.path()) };
    let d = Ditado::da_config(&config, dir.path(), Some(exe)).unwrap();
    let mut ctx = Contexto::para(Destino::Conversa);
    ctx.projetos = vec!["anotadinho".into()];
    let r = d.processar(&fala(16_000), &ctx).unwrap();
    assert_eq!(r.acoes, [Acao::CriarTarefa { projeto: "anotadinho".into(), titulo: "Revisar a sincronização".into(), descricao: None }]);
    let pedido = pedido.join().unwrap();
    assert!(pedido.starts_with("POST /v1/chat/completions"), "{pedido}");
    assert!(pedido.contains("\"json_schema\"") && pedido.contains("criar_tarefa"), "o esquema vai no pedido");
    assert!(pedido.contains("Projetos: anotadinho."), "o contexto vai nas instruções");
    assert!(pedido.contains("Criar uma tarefa"), "a fala transcrita é a mensagem");
}
