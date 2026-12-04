//! Áudio em memória: mono, `f32` entre -1 e 1, numa taxa qualquer.
//!
//! O microfone grava na taxa dele (quase sempre 48 kHz, às vezes estéreo),
//! e o whisper quer 16 kHz mono. A conversão mora aqui, em Rust, pra não
//! depender de ffmpeg na máquina de ninguém.

/// Um trecho de áudio mono.
#[derive(Debug, Clone, PartialEq)]
pub struct Audio {
    pub amostras: Vec<f32>,
    /// Amostras por segundo.
    pub taxa: u32,
}

/// A taxa que o whisper espera.
pub const TAXA_DO_WHISPER: u32 = 16_000;

impl Audio {
    /// Junta os canais de um áudio intercalado (`e d e d …`) num só.
    pub fn de_intercalado(dados: &[f32], canais: u16, taxa: u32) -> Self {
        let canais = canais.max(1) as usize;
        let amostras = dados.chunks(canais).map(|q| q.iter().sum::<f32>() / q.len() as f32).collect();
        Self { amostras, taxa }
    }

    pub fn segundos(&self) -> f32 {
        if self.taxa == 0 {
            return 0.0;
        }
        self.amostras.len() as f32 / self.taxa as f32
    }

    /// Na taxa pedida, por interpolação linear. Pra fala basta: o que se
    /// perde acima de 8 kHz não é o que o reconhecimento usa.
    pub fn na_taxa(&self, taxa: u32) -> Self {
        if self.taxa == taxa || self.amostras.is_empty() || self.taxa == 0 {
            return Self { amostras: self.amostras.clone(), taxa: if self.taxa == 0 { taxa } else { self.taxa } };
        }
        let razao = self.taxa as f64 / taxa as f64;
        let n = ((self.amostras.len() as f64) / razao).floor() as usize;
        let ultima = self.amostras.len() - 1;
        let amostras = (0..n)
            .map(|i| {
                let pos = i as f64 * razao;
                let a = pos.floor() as usize;
                let b = (a + 1).min(ultima);
                let t = (pos - a as f64) as f32;
                self.amostras[a.min(ultima)] * (1.0 - t) + self.amostras[b] * t
            })
            .collect();
        Self { amostras, taxa }
    }

    /// Volume médio (RMS), de 0 a 1.
    pub fn nivel(&self) -> f32 {
        nivel(&self.amostras)
    }

    /// Quase nada além de ruído: não vale chamar o modelo. O whisper, com
    /// silêncio, inventa frases ("Obrigado por assistir") — melhor dizer
    /// que não ouviu nada.
    pub fn silencio(&self) -> bool {
        self.segundos() < 0.3 || self.amostras.iter().fold(0.0f32, |m, a| m.max(a.abs())) < 0.01
    }

    /// WAV PCM 16-bit, o formato que o `whisper-cli` lê sem conversor.
    pub fn wav(&self) -> Vec<u8> {
        let dados = (self.amostras.len() * 2) as u32;
        let mut b = Vec::with_capacity(44 + dados as usize);
        b.extend_from_slice(b"RIFF");
        b.extend_from_slice(&(36 + dados).to_le_bytes());
        b.extend_from_slice(b"WAVEfmt ");
        b.extend_from_slice(&16u32.to_le_bytes());
        b.extend_from_slice(&1u16.to_le_bytes()); // PCM
        b.extend_from_slice(&1u16.to_le_bytes()); // mono
        b.extend_from_slice(&self.taxa.to_le_bytes());
        b.extend_from_slice(&(self.taxa * 2).to_le_bytes());
        b.extend_from_slice(&2u16.to_le_bytes());
        b.extend_from_slice(&16u16.to_le_bytes());
        b.extend_from_slice(b"data");
        b.extend_from_slice(&dados.to_le_bytes());
        for a in &self.amostras {
            b.extend_from_slice(&((a.clamp(-1.0, 1.0) * i16::MAX as f32) as i16).to_le_bytes());
        }
        b
    }

    /// Lê um WAV PCM de 16 bits ou float de 32, com quantos canais tiver.
    pub fn ler_wav(bytes: &[u8]) -> Result<Self, String> {
        if bytes.len() < 12 || &bytes[0..4] != b"RIFF" || &bytes[8..12] != b"WAVE" {
            return Err("não é um arquivo WAV".into());
        }
        let u16_em = |i: usize| u16::from_le_bytes([bytes[i], bytes[i + 1]]);
        let u32_em = |i: usize| u32::from_le_bytes([bytes[i], bytes[i + 1], bytes[i + 2], bytes[i + 3]]);
        let (mut formato, mut canais, mut taxa, mut bits) = (0u16, 0u16, 0u32, 0u16);
        let mut i = 12;
        while i + 8 <= bytes.len() {
            let tamanho = u32_em(i + 4) as usize;
            let corpo = i + 8;
            let fim = (corpo + tamanho).min(bytes.len());
            match &bytes[i..i + 4] {
                b"fmt " if tamanho >= 16 && corpo + 16 <= bytes.len() => {
                    formato = u16_em(corpo);
                    canais = u16_em(corpo + 2);
                    taxa = u32_em(corpo + 4);
                    bits = u16_em(corpo + 14);
                    // WAVE_FORMAT_EXTENSIBLE: o formato de verdade vem no subformato.
                    if formato == 0xFFFE && tamanho >= 26 && corpo + 26 <= bytes.len() {
                        formato = u16_em(corpo + 24);
                    }
                }
                b"data" => {
                    let dados = &bytes[corpo..fim];
                    let intercalado: Vec<f32> = match (formato, bits) {
                        (1, 16) => dados.chunks_exact(2).map(|c| i16::from_le_bytes([c[0], c[1]]) as f32 / 32768.0).collect(),
                        (3, 32) => dados.chunks_exact(4).map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect(),
                        _ => return Err(format!("WAV em formato que não sei ler (formato {formato}, {bits} bits)")),
                    };
                    if taxa == 0 || canais == 0 {
                        return Err("WAV sem cabeçalho de formato".into());
                    }
                    return Ok(Self::de_intercalado(&intercalado, canais, taxa));
                }
                _ => {}
            }
            // Pedaços de tamanho ímpar levam um byte de enchimento.
            i = corpo + tamanho + (tamanho & 1);
        }
        Err("WAV sem dados de áudio".into())
    }
}

/// RMS de um pedaço de amostras.
pub fn nivel(amostras: &[f32]) -> f32 {
    if amostras.is_empty() {
        return 0.0;
    }
    (amostras.iter().map(|a| a * a).sum::<f32>() / amostras.len() as f32).sqrt()
}

#[cfg(test)]
mod testes {
    use super::*;

    fn seno(taxa: u32, segundos: f32) -> Audio {
        let n = (taxa as f32 * segundos) as usize;
        Audio { amostras: (0..n).map(|i| (i as f32 * 440.0 * std::f32::consts::TAU / taxa as f32).sin() * 0.5).collect(), taxa }
    }

    #[test]
    fn wav_vai_e_volta_e_estereo_vira_mono() {
        let a = seno(16_000, 0.5);
        let lido = Audio::ler_wav(&a.wav()).unwrap();
        assert_eq!(lido.taxa, 16_000);
        assert_eq!(lido.amostras.len(), a.amostras.len());
        assert!(lido.amostras.iter().zip(&a.amostras).all(|(x, y)| (x - y).abs() < 1e-3));
        let estereo = Audio::de_intercalado(&[1.0, 0.0, 0.5, 0.5], 2, 48_000);
        assert_eq!(estereo.amostras, vec![0.5, 0.5]);
    }

    #[test]
    fn reamostrar_mantem_a_duracao() {
        let a = seno(48_000, 1.0).na_taxa(TAXA_DO_WHISPER);
        assert_eq!(a.taxa, 16_000);
        assert!((a.segundos() - 1.0).abs() < 0.01, "{}", a.segundos());
        assert!((a.nivel() - 0.5 / 2f32.sqrt()).abs() < 0.02, "o volume não muda: {}", a.nivel());
    }

    #[test]
    fn silencio_e_lixo_sao_reconhecidos() {
        assert!(Audio { amostras: vec![0.0; 16_000], taxa: 16_000 }.silencio());
        assert!(seno(16_000, 0.1).silencio(), "curto demais");
        assert!(!seno(16_000, 1.0).silencio());
        assert!(Audio::ler_wav(b"nada disso").is_err());
        let mut sem_dados = seno(16_000, 0.1).wav();
        sem_dados.truncate(36);
        assert!(Audio::ler_wav(&sem_dados).is_err());
    }
}
