//! Fala transcrita → o que fazer com ela.
//!
//! Hoje a fala vai como veio (`Literal`): texto no editor, pergunta na
//! conversa. A interface existe pro passo seguinte — um LLM pequeno local
//! (`LlmLocal`, qualquer servidor compatível com a API da OpenAI:
//! `llama-server`, Ollama, LM Studio) que transforma "cria uma tarefa pra
//! revisar a sincronização" em `Acao::CriarTarefa`, ou reescreve a fala
//! como um bom prompt pro agente grande.
//!
//! As ações NUNCA gravam no vault direto: quem executa decide, e o caminho
//! esperado é o mesmo das ferramentas do agente — propor, pra revisão.

use serde::{Deserialize, Serialize};

/// Uma coisa a fazer, decidida a partir da fala.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "acao", rename_all = "snake_case")]
pub enum Acao {
    /// Texto (markdown, embeds inclusive) pra entrar onde o cursor está.
    Inserir { markdown: String },
    /// Pergunta ou pedido pro agente da conversa.
    Perguntar { prompt: String },
    CriarTarefa {
        projeto: String,
        titulo: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        descricao: Option<String>,
    },
    MoverTarefa { projeto: String, tarefa: u32, para: String },
    /// A fala é ambígua: em vez de adivinhar, perguntar de volta (a regra
    /// do projeto vale pra máquina também).
    Esclarecer { pergunta: String },
}

/// Pra onde a fala vai.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Destino {
    Editor,
    Conversa,
}

/// O que o intérprete precisa saber de onde a pessoa está.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Contexto {
    pub destino: Destino,
    #[serde(default)]
    pub projeto: Option<String>,
    #[serde(default)]
    pub pagina: Option<String>,
    /// Os projetos que existem e as etapas do quadro: um modelo pequeno
    /// erra menos escolhendo de uma lista do que inventando nome.
    #[serde(default)]
    pub projetos: Vec<String>,
    #[serde(default)]
    pub etapas: Vec<String>,
}

impl Contexto {
    pub fn para(destino: Destino) -> Self {
        Self { destino, projeto: None, pagina: None, projetos: Vec::new(), etapas: Vec::new() }
    }
}

/// Quem decide o que fazer com a fala.
pub trait Interprete: Send + Sync {
    fn nome(&self) -> String;
    fn interpretar(&self, fala: &str, ctx: &Contexto) -> Result<Vec<Acao>, String>;
}

/// A fala como veio.
pub struct Literal;

impl Interprete for Literal {
    fn nome(&self) -> String {
        "direto".into()
    }

    fn interpretar(&self, fala: &str, ctx: &Contexto) -> Result<Vec<Acao>, String> {
        let fala = fala.trim();
        if fala.is_empty() {
            return Ok(Vec::new());
        }
        Ok(vec![match ctx.destino {
            Destino::Editor => Acao::Inserir { markdown: fala.to_string() },
            Destino::Conversa => Acao::Perguntar { prompt: fala.to_string() },
        }])
    }
}

/// O esquema JSON da resposta: `{"acoes": [Acao…]}`. Vai no
/// `response_format` do servidor, que só deixa o modelo gerar o que casa
/// com ele — modelo pequeno sem esse trilho escreve JSON quebrado.
pub fn esquema() -> serde_json::Value {
    let texto = serde_json::json!({ "type": "string" });
    let acao = |nome: &str, campos: serde_json::Value, obrigatorios: &[&str]| {
        let mut props = campos.as_object().cloned().unwrap_or_default();
        props.insert("acao".into(), serde_json::json!({ "const": nome }));
        let mut req: Vec<&str> = vec!["acao"];
        req.extend_from_slice(obrigatorios);
        serde_json::json!({ "type": "object", "properties": props, "required": req, "additionalProperties": false })
    };
    serde_json::json!({
        "type": "object",
        "properties": {
            "acoes": {
                "type": "array",
                "items": { "anyOf": [
                    acao("inserir", serde_json::json!({ "markdown": texto }), &["markdown"]),
                    acao("perguntar", serde_json::json!({ "prompt": texto }), &["prompt"]),
                    acao("criar_tarefa", serde_json::json!({ "projeto": texto, "titulo": texto, "descricao": texto }), &["projeto", "titulo"]),
                    acao("mover_tarefa", serde_json::json!({ "projeto": texto, "tarefa": { "type": "integer" }, "para": texto }), &["projeto", "tarefa", "para"]),
                    acao("esclarecer", serde_json::json!({ "pergunta": texto }), &["pergunta"]),
                ]}
            }
        },
        "required": ["acoes"],
        "additionalProperties": false
    })
}

/// Lê a resposta do modelo, conferindo de novo: o esquema no servidor é
/// trilho, não garantia (um servidor pode ignorar `response_format`).
pub fn ler_acoes(json: &str) -> Result<Vec<Acao>, String> {
    #[derive(Deserialize)]
    struct Resposta {
        acoes: Vec<Acao>,
    }
    let r: Resposta = serde_json::from_str(json.trim()).map_err(|e| format!("o modelo respondeu fora do formato: {e}"))?;
    Ok(r.acoes)
}

/// As instruções do modelo pequeno.
pub fn instrucoes(ctx: &Contexto) -> String {
    let mut s = String::from(
        "Você converte uma fala transcrita em ações para o Anotadinho, um editor de notas markdown com projetos e tarefas. \
Responda só o JSON pedido. Regras: \
'inserir' leva markdown bem formatado (títulos, listas, tarefas '- [ ]') com o conteúdo da fala, sem inventar; \
'perguntar' leva a fala reescrita como um pedido claro e completo para um assistente mais capaz; \
'criar_tarefa' e 'mover_tarefa' só com projeto e etapa que existam nas listas abaixo; \
se faltar informação ou houver ambiguidade, use 'esclarecer' em vez de adivinhar.\n",
    );
    s.push_str(&format!(
        "Destino: {}.\n",
        match ctx.destino {
            Destino::Editor => "o editor (o padrão é inserir)",
            Destino::Conversa => "a conversa com o agente (o padrão é perguntar)",
        }
    ));
    if let Some(p) = &ctx.projeto {
        s.push_str(&format!("Projeto atual: {p}.\n"));
    }
    if let Some(p) = &ctx.pagina {
        s.push_str(&format!("Página aberta: {p}.\n"));
    }
    if !ctx.projetos.is_empty() {
        s.push_str(&format!("Projetos: {}.\n", ctx.projetos.join(", ")));
    }
    if !ctx.etapas.is_empty() {
        s.push_str(&format!("Etapas: {}.\n", ctx.etapas.join(", ")));
    }
    s
}

/// Um LLM pequeno atrás de um servidor compatível com a API da OpenAI.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LlmLocal {
    /// Até a raiz da API: `http://127.0.0.1:8080/v1`.
    pub url: String,
    #[serde(default)]
    pub modelo: String,
}

impl Interprete for LlmLocal {
    fn nome(&self) -> String {
        if self.modelo.is_empty() { format!("LLM em {}", self.url) } else { format!("{} em {}", self.modelo, self.url) }
    }

    fn interpretar(&self, fala: &str, ctx: &Contexto) -> Result<Vec<Acao>, String> {
        if fala.trim().is_empty() {
            return Ok(Vec::new());
        }
        let corpo = serde_json::json!({
            "model": self.modelo,
            "temperature": 0,
            "messages": [
                { "role": "system", "content": instrucoes(ctx) },
                { "role": "user", "content": fala },
            ],
            "response_format": { "type": "json_schema", "json_schema": { "name": "acoes", "schema": esquema() } },
        });
        let url = format!("{}/chat/completions", self.url.trim_end_matches('/'));
        let resposta: serde_json::Value = ureq::post(&url)
            .timeout(std::time::Duration::from_secs(120))
            .send_json(corpo)
            .map_err(|e| format!("o LLM local não respondeu ({url}): {e}"))?
            .into_json()
            .map_err(|e| format!("resposta do LLM local ilegível: {e}"))?;
        let conteudo = resposta["choices"][0]["message"]["content"]
            .as_str()
            .ok_or_else(|| "o LLM local respondeu sem conteúdo".to_string())?;
        ler_acoes(conteudo)
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn literal_vai_pro_destino() {
        let fala = "  revisar a sincronização  ";
        assert_eq!(Literal.interpretar(fala, &Contexto::para(Destino::Editor)).unwrap(), [Acao::Inserir { markdown: "revisar a sincronização".into() }]);
        assert_eq!(Literal.interpretar(fala, &Contexto::para(Destino::Conversa)).unwrap(), [Acao::Perguntar { prompt: "revisar a sincronização".into() }]);
        assert!(Literal.interpretar(" ", &Contexto::para(Destino::Editor)).unwrap().is_empty());
    }

    #[test]
    fn as_acoes_tem_formato_fixo_e_o_esquema_cobre_todas() {
        let json = r#"{"acoes":[{"acao":"criar_tarefa","projeto":"anotadinho","titulo":"Revisar"},{"acao":"mover_tarefa","projeto":"anotadinho","tarefa":3,"para":"feita"}]}"#;
        let a = ler_acoes(json).unwrap();
        assert_eq!(a[0], Acao::CriarTarefa { projeto: "anotadinho".into(), titulo: "Revisar".into(), descricao: None });
        assert_eq!(a[1], Acao::MoverTarefa { projeto: "anotadinho".into(), tarefa: 3, para: "feita".into() });
        assert!(ler_acoes(r#"{"acoes":[{"acao":"apagar_tudo"}]}"#).is_err(), "ação desconhecida não passa");
        assert!(ler_acoes("não é json").is_err());
        let nomes: Vec<String> = esquema()["properties"]["acoes"]["items"]["anyOf"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v["properties"]["acao"]["const"].as_str().unwrap().to_string())
            .collect();
        for exemplo in [
            Acao::Inserir { markdown: String::new() },
            Acao::Perguntar { prompt: String::new() },
            Acao::CriarTarefa { projeto: String::new(), titulo: String::new(), descricao: None },
            Acao::MoverTarefa { projeto: String::new(), tarefa: 0, para: String::new() },
            Acao::Esclarecer { pergunta: String::new() },
        ] {
            let nome = serde_json::to_value(&exemplo).unwrap()["acao"].as_str().unwrap().to_string();
            assert!(nomes.contains(&nome), "o esquema não tem {nome}");
        }
    }

    #[test]
    fn instrucoes_levam_as_listas() {
        let mut c = Contexto::para(Destino::Conversa);
        c.projetos = vec!["anotadinho".into()];
        c.etapas = vec!["pronta".into(), "feita".into()];
        let i = instrucoes(&c);
        assert!(i.contains("Projetos: anotadinho.") && i.contains("Etapas: pronta, feita.") && i.contains("perguntar"));
    }
}
