//! O contrato de ferramentas do agente (ciclo 407).
//!
//! O conjunto do que um agente pode pedir ao Anotadinho é FECHADO e
//! declarado aqui, num lugar sem IO. Antes ele existia só como um
//! `json!` no servidor MCP do CLI — o que deixava o resto do programa
//! sem saber o que o agente alcança, e a pessoa sem onde ler isso.
//!
//! # Por que o contrato mora no núcleo
//!
//! Três leitores diferentes precisam da MESMA lista:
//!
//! - o servidor MCP, que publica as ferramentas pro agente;
//! - a UI (TUI e janela), que mostra à pessoa o que o agente pode fazer
//!   — é a resposta honesta pra "o que esse bicho consegue mexer?";
//! - o prompt, quando o agente não fala MCP e precisa da lista por
//!   escrito.
//!
//! Duas cópias divergiriam, e a que divergisse seria justamente a que a
//! pessoa lê. Uma só, aqui.
//!
//! # A invariante que a lista carrega
//!
//! Exatamente UMA ferramenta escreve — `propor` — e ela não grava
//! página: enfileira uma proposta pra revisão (ciclo 204), dentro das
//! permissões por pasta (ciclo 405). Isso é verificado em teste, pra
//! que crescer o contrato não abra escrita direta por descuido.

use serde_json::{json, Map, Value};

/// Tipo de um parâmetro, no vocabulário do JSON Schema.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tipo {
    Texto,
    Inteiro,
    ListaDeTexto,
    SimNao,
    /// Lista de `{antigo, novo}` (ciclo 537).
    ListaDeTrocas,
}

impl Tipo {
    fn nome_json(&self) -> &'static str {
        match self {
            Self::Texto => "string",
            Self::Inteiro => "integer",
            Self::ListaDeTexto | Self::ListaDeTrocas => "array",
            Self::SimNao => "boolean",
        }
    }

    /// Como aparece pra pessoa, na tela do contrato.
    pub fn rotulo(&self) -> &'static str {
        match self {
            Self::Texto => "texto",
            Self::Inteiro => "número",
            Self::ListaDeTexto => "lista de textos",
            Self::SimNao => "sim ou não",
            Self::ListaDeTrocas => "lista de trocas",
        }
    }
}

/// Um parâmetro de ferramenta.
#[derive(Debug, Clone, PartialEq)]
pub struct Parametro {
    pub nome: &'static str,
    pub tipo: Tipo,
    pub descricao: &'static str,
    pub obrigatorio: bool,
}

/// Uma ferramenta do contrato.
#[derive(Debug, Clone, PartialEq)]
pub struct Ferramenta {
    pub nome: &'static str,
    /// O que ela faz, na voz que o agente lê.
    pub descricao: &'static str,
    /// `true` só pra quem muda o vault — hoje apenas `propor`, e ainda
    /// assim passando por revisão humana.
    pub escreve: bool,
    pub parametros: &'static [Parametro],
}

impl Ferramenta {
    /// O `inputSchema` que o MCP espera.
    pub fn esquema(&self) -> Value {
        let mut props = Map::new();
        for p in self.parametros {
            let mut campo = Map::new();
            campo.insert("type".into(), json!(p.tipo.nome_json()));
            if p.tipo == Tipo::ListaDeTexto {
                campo.insert("items".into(), json!({ "type": "string" }));
            }
            if p.tipo == Tipo::ListaDeTrocas {
                campo.insert(
                    "items".into(),
                    json!({
                        "type": "object",
                        "properties": { "antigo": { "type": "string" }, "novo": { "type": "string" } },
                        "required": ["novo"],
                    }),
                );
            }
            if !p.descricao.is_empty() {
                campo.insert("description".into(), json!(p.descricao));
            }
            props.insert(p.nome.into(), Value::Object(campo));
        }
        let obrigatorios: Vec<&str> =
            self.parametros.iter().filter(|p| p.obrigatorio).map(|p| p.nome).collect();
        let mut esquema = Map::new();
        esquema.insert("type".into(), json!("object"));
        esquema.insert("properties".into(), Value::Object(props));
        if !obrigatorios.is_empty() {
            esquema.insert("required".into(), json!(obrigatorios));
        }
        Value::Object(esquema)
    }

    /// A ferramenta inteira no formato do `tools/list` do MCP.
    pub fn para_mcp(&self) -> Value {
        json!({ "name": self.nome, "description": self.descricao, "inputSchema": self.esquema() })
    }

    /// Assinatura de uma linha, pra tela e pra prompt:
    /// `propor(path, conteudo, [motivo])`.
    pub fn assinatura(&self) -> String {
        let args: Vec<String> = self
            .parametros
            .iter()
            .map(|p| if p.obrigatorio { p.nome.to_string() } else { format!("[{}]", p.nome) })
            .collect();
        format!("{}({})", self.nome, args.join(", "))
    }
}

const P_PATH: Parametro = Parametro {
    nome: "path",
    tipo: Tipo::Texto,
    descricao: "Path relativo ao vault",
    obrigatorio: true,
};

/// O contrato. Fechado: crescer esta lista é uma decisão de projeto, não
/// um efeito colateral de outra mudança.
pub const CONTRATO: &[Ferramenta] = &[
    Ferramenta {
        nome: "listar_paginas",
        descricao: "Lista as páginas do vault com título, path e seção.",
        escreve: false,
        parametros: &[],
    },
    Ferramenta {
        nome: "ler_pagina",
        descricao: "Lê o markdown de uma página.",
        escreve: false,
        parametros: &[P_PATH],
    },
    Ferramenta {
        nome: "buscar",
        descricao: "Busca full-text no vault. Resultados de dentro de embeds vêm com a origem (ex: 'Kanban · coluna Backlog').",
        escreve: false,
        parametros: &[Parametro {
            nome: "termo",
            tipo: Tipo::Texto,
            descricao: "",
            obrigatorio: true,
        }],
    },
    Ferramenta {
        nome: "consultar",
        descricao: "Recorte do vault por filtro — o MESMO motor do embed de consulta. Ex: from='pages/specs', where=['status=rascunho'].",
        escreve: false,
        parametros: &[
            Parametro { nome: "from", tipo: Tipo::Texto, descricao: "", obrigatorio: false },
            Parametro {
                nome: "where",
                tipo: Tipo::ListaDeTexto,
                descricao: "",
                obrigatorio: false,
            },
            Parametro { nome: "limit", tipo: Tipo::Inteiro, descricao: "", obrigatorio: false },
        ],
    },
    Ferramenta {
        nome: "onde_posso_escrever",
        descricao: "As pastas em que propor é aceito, e as proibidas. Consulte ANTES de propor: fora delas a proposta é recusada na hora.",
        escreve: false,
        parametros: &[],
    },
    Ferramenta {
        nome: "propor",
        descricao: "PROPÕE uma escrita pra revisão humana. Não grava a página: a mudança só é aplicada depois que a pessoa vê o diff e aprova. Em página que existe, mande `trechos` (só o que muda), todos os da mesma página numa chamada; `conteudo` é pra página nova ou reescrita inteira. Chamadas pra mesma página se somam numa proposta só.",
        escreve: true,
        parametros: &[
            P_PATH,
            Parametro {
                nome: "conteudo",
                tipo: Tipo::Texto,
                descricao: "Markdown completo da página. Mande `conteudo` OU `trechos`",
                obrigatorio: false,
            },
            Parametro {
                nome: "trechos",
                tipo: Tipo::ListaDeTrocas,
                descricao: "Trocas em ordem: `antigo` é copiado exato da página e tem que aparecer uma vez só; `novo` entra no lugar. `antigo` vazio acrescenta no fim",
                obrigatorio: false,
            },
            Parametro {
                nome: "refazer",
                tipo: Tipo::SimNao,
                descricao: "Com `conteudo`: substitui a proposta pendente desta página em vez de somar a ela",
                obrigatorio: false,
            },
            Parametro {
                nome: "motivo",
                tipo: Tipo::Texto,
                descricao: "Por que esta mudança",
                obrigatorio: false,
            },
            Parametro {
                nome: "lote",
                tipo: Tipo::Texto,
                descricao: "Nome do lote: propostas com o mesmo lote são UMA decisão, aplicadas juntas ou nenhuma. Use quando a mudança atravessa páginas.",
                obrigatorio: false,
            },
        ],
    },
    Ferramenta {
        nome: "propor_mudanca",
        descricao: "PROPÕE mover ou renomear uma página, pra revisão humana. Como `propor`, não executa: a mudança só acontece depois que a pessoa aprova. Use quando reorganizar o vault, não pra trocar conteúdo.",
        escreve: true,
        parametros: &[
            Parametro {
                nome: "de",
                tipo: Tipo::Texto,
                descricao: "Página que sai, relativa ao vault",
                obrigatorio: true,
            },
            Parametro {
                nome: "para",
                tipo: Tipo::Texto,
                descricao: "Caminho novo, relativo ao vault",
                obrigatorio: true,
            },
            Parametro {
                nome: "motivo",
                tipo: Tipo::Texto,
                descricao: "Por que esta mudança",
                obrigatorio: false,
            },
            Parametro {
                nome: "lote",
                tipo: Tipo::Texto,
                descricao: "Nome do lote, pra mover várias páginas numa decisão só.",
                obrigatorio: false,
            },
        ],
    },
    // ── Projeto (ciclo 471): ver e montar sem adivinhar frontmatter. ──
    Ferramenta {
        nome: "ver_projeto",
        descricao: "O estado de um projeto: sprints (com a ativa), tarefas com etapa e sprint, config e avisos. Sem `projeto`, lista os projetos e devolve o MODELO de plano que `propor_plano_de_projeto` aceita — comece por aqui pra montar a base de um projeto.",
        escreve: false,
        parametros: &[Parametro {
            nome: "projeto",
            tipo: Tipo::Texto,
            descricao: "Slug do projeto (a pasta em pages/projetos)",
            obrigatorio: false,
        }],
    },
    Ferramenta {
        nome: "propor_plano_de_projeto",
        descricao: "PROPÕE o projeto inteiro (projeto, arquitetura, sprints e tarefas) de um plano YAML no formato do modelo de `ver_projeto()`, num lote só, pra revisão humana. Nada é gravado: a pessoa aplica o lote. Num projeto que já existe, só acrescenta sprints e tarefas, numeradas depois das que existem.",
        escreve: true,
        parametros: &[
            Parametro {
                nome: "plano",
                tipo: Tipo::Texto,
                descricao: "O plano em YAML. Campos desconhecidos são recusados com o nome do campo",
                obrigatorio: true,
            },
            Parametro { nome: "motivo", tipo: Tipo::Texto, descricao: "Por que este plano", obrigatorio: false },
        ],
    },
    Ferramenta {
        nome: "propor_sprint",
        descricao: "PROPÕE uma sprint nova, planejada, pra revisão humana. Iniciar e encerrar sprints é decisão da pessoa.",
        escreve: true,
        parametros: &[
            Parametro { nome: "projeto", tipo: Tipo::Texto, descricao: "Slug do projeto", obrigatorio: true },
            Parametro { nome: "nome", tipo: Tipo::Texto, descricao: "Nome da sprint", obrigatorio: true },
            Parametro { nome: "objetivo", tipo: Tipo::Texto, descricao: "O que ela entrega", obrigatorio: false },
            Parametro { nome: "inicio", tipo: Tipo::Texto, descricao: "AAAA-MM-DD", obrigatorio: false },
            Parametro { nome: "fim", tipo: Tipo::Texto, descricao: "AAAA-MM-DD", obrigatorio: false },
        ],
    },
    Ferramenta {
        nome: "propor_tarefa",
        descricao: "PROPÕE uma tarefa nova, em `ideia`, pra revisão humana — opcionalmente já numa sprint. O corpo segue as quatro seções: Objetivo, Critérios de aceite, Abordagem, Fora de escopo.",
        escreve: true,
        parametros: &[
            Parametro { nome: "projeto", tipo: Tipo::Texto, descricao: "Slug do projeto", obrigatorio: true },
            Parametro { nome: "titulo", tipo: Tipo::Texto, descricao: "Título da tarefa", obrigatorio: true },
            Parametro {
                nome: "corpo",
                tipo: Tipo::Texto,
                descricao: "Markdown com as quatro seções (## Objetivo, ## Critérios de aceite, ## Abordagem, ## Fora de escopo). Omitido: o esqueleto",
                obrigatorio: false,
            },
            Parametro { nome: "sprint", tipo: Tipo::Texto, descricao: "Nome ou número da sprint. Omitido: backlog", obrigatorio: false },
            Parametro { nome: "tags", tipo: Tipo::ListaDeTexto, descricao: "Tags da tarefa", obrigatorio: false },
            Parametro { nome: "prazo", tipo: Tipo::Texto, descricao: "Prazo, AAAA-MM-DD", obrigatorio: false },
            Parametro {
                nome: "lote",
                tipo: Tipo::Texto,
                descricao: "Nome do lote, pra várias tarefas numa decisão só",
                obrigatorio: false,
            },
        ],
    },
    Ferramenta {
        nome: "propor_renumeracao",
        descricao: "PROPÕE trocar o número de uma tarefa de projeto (duas com o mesmo número, ou reordenar), pra revisão humana. Aplicada, leva junto a conversa da tarefa, `depende:` e links. Não use `propor_mudanca` nem edite o arquivo pra isso.",
        escreve: true,
        parametros: &[
            Parametro { nome: "tarefa", tipo: Tipo::Texto, descricao: "Caminho da página da tarefa", obrigatorio: true },
            Parametro { nome: "numero", tipo: Tipo::Inteiro, descricao: "Número novo. Omitido: o próximo livre", obrigatorio: false },
            Parametro { nome: "motivo", tipo: Tipo::Texto, descricao: "Por que", obrigatorio: false },
            Parametro { nome: "lote", tipo: Tipo::Texto, descricao: "Nome do lote, pra várias trocas numa decisão só", obrigatorio: false },
        ],
    },
    Ferramenta {
        nome: "propostas_pendentes",
        descricao: "Lista o que já foi proposto e ainda aguarda revisão.",
        escreve: false,
        parametros: &[],
    },
];

/// Busca pelo nome que o agente chamou.
pub fn por_nome(nome: &str) -> Option<&'static Ferramenta> {
    CONTRATO.iter().find(|f| f.nome == nome)
}

/// Como o agente alcança o vault, pra entrar no prompt (ciclo 425).
///
/// Sem isto, o agente que a TUI e a janela disparam recebe o texto da
/// conversa e mais nada: não sabe onde o vault está, nem que existe um
/// jeito de propor. Ele respondia como um chat — e a proposta, que é a
/// razão de o fluxo existir, dependia de a pessoa configurar o MCP por
/// fora e o modelo adivinhar.
///
/// Os dois caminhos são ditos porque servem a agentes diferentes: quem
/// fala MCP usa as ferramentas; quem só tem shell chama o CLI. O texto é
/// curto de propósito — instrução longa compete com a pergunta.
pub fn como_agir(vault: &str) -> String {
    let mut t = String::from("# Como agir neste vault\n\n");
    t.push_str(&format!(
        "O vault está em {vault}. Pra LER e PROPOR, use o servidor MCP do Anotadinho (se estiver ligado) ou o CLI dele: `anotadinho-cli --vault {vault} <comando>`.\n\n"
    ));
    t.push_str("Você NÃO escreve página: a única escrita é propor, e o que você propõe só entra depois que a pessoa revisa o diff e aprova.\n\n");
    // Ciclo 537: três propostas de página inteira se apagavam.
    t.push_str("Em página que já existe, proponha só os trechos que mudam (`trechos` no MCP; `propor <pagina> --trechos <arquivo>` no CLI, uma lista YAML de `antigo` e `novo`), todos os da mesma página de uma vez. Pedidos pra mesma página se somam numa proposta só.\n\n");
    // Projetos (ciclo 471): sem isto, "monte este projeto" virava páginas
    // escritas na mão com o frontmatter adivinhado.
    t.push_str("Pra montar a base de um projeto (projeto, arquitetura, sprints, tarefas), não escreva as páginas na mão: chame `ver_projeto()` pra ver o modelo de plano e depois `propor_plano_de_projeto` — ou, pelo CLI, `projeto modelo-de-plano` e `projeto montar --file`.\n\n");
    t.push_str(&em_texto());
    t
}

/// O contrato por escrito, pra colar em prompt de agente que não fala
/// MCP (ciclo 407).
pub fn em_texto() -> String {
    let mut s = String::from("Ferramentas do vault (só estas):\n");
    for f in CONTRATO {
        let marca = if f.escreve { " [escreve, passa por revisão]" } else { "" };
        s.push_str(&format!("- {}{marca} — {}\n", f.assinatura(), f.descricao));
    }
    s
}

#[cfg(test)]
mod testes {
    use super::*;

    /// A invariante do ciclo 204 escrita como teste: NADA muda o vault
    /// sem passar por revisão.
    ///
    /// Era "uma única ferramenta escreve" até o ciclo 438, quando mover
    /// uma página virou proposta também. O que protege o vault nunca foi
    /// a quantidade de ferramentas — é o fato de toda escrita virar fila
    /// de aprovação.
    #[test]
    fn nada_escreve_sem_passar_por_revisao() {
        let escrevem: Vec<&str> = CONTRATO.iter().filter(|f| f.escreve).map(|f| f.nome).collect();
        // As três de projeto (ciclo 471) entram pela mesma porta: propõem.
        assert_eq!(escrevem, ["propor", "propor_mudanca", "propor_plano_de_projeto", "propor_sprint", "propor_tarefa", "propor_renumeracao"]);
        for nome in escrevem {
            let f = por_nome(nome).unwrap();
            assert!(f.nome.starts_with("propor"), "quem escreve, propõe: {}", f.nome);
            let d = f.descricao.to_lowercase();
            assert!(
                d.contains("revisão humana") || d.contains("depois que a pessoa aprova"),
                "a descrição de {} precisa dizer que passa por revisão: {}",
                f.nome,
                f.descricao
            );
        }
        // E nenhuma ferramenta promete gravar direto.
        for f in CONTRATO {
            assert!(f.nome != "escrever" && f.nome != "gravar", "{}", f.nome);
        }
    }

    #[test]
    fn o_esquema_declara_tipos_e_obrigatorios() {
        let propor = por_nome("propor").unwrap();
        let e = propor.esquema();
        assert_eq!(e["type"], "object");
        assert_eq!(e["properties"]["conteudo"]["type"], "string");
        assert_eq!(e["required"], json!(["path"]));
        assert_eq!(e["properties"]["trechos"]["items"]["required"], json!(["novo"]));
        assert_eq!(e["properties"]["refazer"]["type"], "boolean");
        // Opcional não entra em `required`.
        assert!(!e["required"].as_array().unwrap().iter().any(|v| v == "motivo"));
        // Lista vira array com itens de texto.
        let consultar = por_nome("consultar").unwrap().esquema();
        assert_eq!(consultar["properties"]["where"]["items"]["type"], "string");
        assert!(consultar.get("required").is_none());
        // Sem parâmetro, o esquema fica vazio mas válido.
        let listar = por_nome("listar_paginas").unwrap().esquema();
        assert_eq!(listar["properties"], json!({}));
    }

    #[test]
    fn a_assinatura_e_o_texto_servem_pra_prompt() {
        assert_eq!(por_nome("propor").unwrap().assinatura(), "propor(path, [conteudo], [trechos], [refazer], [motivo], [lote])");
        assert_eq!(por_nome("listar_paginas").unwrap().assinatura(), "listar_paginas()");
        let texto = em_texto();
        assert!(texto.contains("propor(path, [conteudo], [trechos], [refazer], [motivo], [lote]) [escreve, passa por revisão]"));
        assert!(texto.contains("ler_pagina(path)"));
        assert!(texto.lines().count() == CONTRATO.len() + 1);
    }

    #[test]
    fn nome_desconhecido_nao_existe() {
        assert!(por_nome("apagar_vault").is_none());
    }

    #[test]
    fn como_agir_diz_o_vault_o_cli_e_o_limite() {
        let t = como_agir("/home/eu/vault");
        assert!(t.contains("/home/eu/vault"), "{t}");
        assert!(t.contains("anotadinho-cli --vault /home/eu/vault"), "{t}");
        // A regra que protege o vault vai junto, não só a lista.
        assert!(t.contains("só entra depois que a pessoa revisa"), "{t}");
        assert!(t.contains("propor(path, [conteudo], [trechos], [refazer], [motivo], [lote])"), "{t}");
        // Curto: instrução longa compete com a pergunta.
        assert!(t.lines().count() < 25, "{} linhas", t.lines().count());
    }
}
