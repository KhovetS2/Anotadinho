//! As páginas de tipo que não são documento (ciclo 346): `type: tags`,
//! `type: assets` e `type: propostas`, como a `TagsPage`, a `AssetsPage` e
//! a `PropostasView` da janela.
//!
//! Elas mostram o VAULT, não o arquivo: as tags dos embeds e as páginas
//! onde aparecem, os arquivos de `assets/` e se alguma página usa, as
//! propostas que o agente deixou pra revisar. Ler isso é I/O, então a tela
//! abre "Carregando..." e pede ao `main` os dados ([`Pedido::CarregarEspecial`]).
//!
//! Teclas: `j`/`k` passam pelos itens; nas tags, `h`/`l` passam pelas
//! páginas e `Enter` abre; nos assets, `x` (ou `dd`) exclui; nas propostas,
//! `a` aplica, `r` recusa, `v` troca Diff/Visualização e `Ctrl+D`/`Ctrl+U`
//! rolam uma proposta comprida. `R` recarrega.

use std::collections::BTreeSet;

use anotadinho_core::diff::LinhaDiff;
use anotadinho_core::proposta::{Operacao, Proposta};
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Paragraph};
use ratatui::Frame;

use super::modais::{Modal, Pedido};
use super::{Estado, Foco};
use crate::tema::{misturar, Realce, Tema};

/// Qual das telas.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TipoEspecial {
    Tags,
    Assets,
    Propostas,
    /// `type: kanban` de página inteira (ciclo 353): os itens `- ` da
    /// própria página com `column::`.
    Kanban,
    /// `type: table` de página inteira: as páginas com `status::` ou
    /// `priority::`.
    Tarefas,
    /// `type: graph` (ciclo 361): as conexões por wikilink, em lista — o
    /// grafo 3D da janela, lido no terminal.
    Grafo,
    /// `type: projeto` (ciclo 461): as tarefas por etapa, a fila e o
    /// repositório — a `ProjetoView` da janela.
    Projeto,
}

impl TipoEspecial {
    /// O tipo pelo `type:` do frontmatter.
    pub fn do_frontmatter(frontmatter: &str) -> Option<Self> {
        let tipo = frontmatter
            .lines()
            .find_map(|l| l.strip_prefix("type:"))
            .map(|v| v.trim().trim_matches('"').trim_matches('\''))?;
        match tipo {
            "tags" => Some(Self::Tags),
            "assets" => Some(Self::Assets),
            "propostas" => Some(Self::Propostas),
            "kanban" => Some(Self::Kanban),
            "table" => Some(Self::Tarefas),
            "graph" => Some(Self::Grafo),
            "projeto" => Some(Self::Projeto),
            _ => None,
        }
    }

    /// Onde a página fica quando a barra de comandos precisa criar.
    pub fn pagina(self) -> (&'static str, &'static str) {
        match self {
            Self::Tags => ("pages/tags.md", "Tags"),
            Self::Assets => ("pages/assets.md", "Assets"),
            Self::Propostas => ("pages/propostas.md", "Propostas"),
            Self::Kanban => ("pages/kanban.md", "Kanban"),
            Self::Tarefas => ("pages/tarefas.md", "Tarefas"),
            Self::Grafo => ("pages/grafo.md", "Grafo"),
            // Projeto não se abre pela barra como página única: cada um
            // mora na própria pasta, e quem cria é "Novo projeto…".
            Self::Projeto => ("pages/projetos.md", "Projetos"),
        }
    }
}

/// Um arquivo de `assets/`.
#[derive(Debug, Clone, PartialEq)]
pub struct Asset {
    pub path: String,
    pub tamanho: u64,
    /// Alguma página cita o caminho ou o nome do arquivo.
    pub usado: bool,
}

/// Uma proposta e o conteúdo atual da página alvo.
#[derive(Debug, Clone, PartialEq)]
pub struct PropostaNaTela {
    pub proposta: Proposta,
    pub atual: String,
}

/// O que o `main` leu do vault.
#[derive(Debug, Clone, PartialEq)]
pub enum Dados {
    /// Tag → (caminho, título) das páginas.
    Tags(Vec<(String, Vec<(String, String)>)>),
    Assets(Vec<Asset>),
    Propostas(Vec<PropostaNaTela>),
    /// As colunas (chave, rótulo) e os títulos dos cartões de cada uma.
    Kanban(Vec<(String, String, Vec<String>)>),
    Tarefas(Vec<Tarefa>),
    /// Cada página (caminho, título) e as vizinhas, a mais ligada primeiro.
    Grafo(Vec<(String, String, Vec<(String, String)>)>),
    Projeto(ProjetoNaTela),
}

/// O que a tela de um projeto mostra (ciclo 461): o mesmo
/// `EstadoDoProjeto` que a janela recebe, montado pelo `main`.
#[derive(Debug, Clone, PartialEq)]
pub struct ProjetoNaTela {
    pub projeto: anotadinho_core::projeto::Projeto,
    pub config: anotadinho_core::projeto::ConfigProjeto,
    /// As do QUADRO: o recorte do `filtro` (ciclo 473). É sobre estas que
    /// o cursor anda.
    pub tarefas: Vec<anotadinho_core::projeto::Tarefa>,
    pub avisos: Vec<String>,
    /// Todas as tarefas do projeto: as dependências olham estas, porque
    /// uma tarefa da sprint pode depender de uma do backlog.
    pub todas: Vec<anotadinho_core::projeto::Tarefa>,
    pub sprints: Vec<anotadinho_core::sprint::Sprint>,
    pub filtro: anotadinho_core::sprint::Filtro,
    /// `AAAA-MM-DD` de quando foi lido (ciclo 478), pra o prazo vencido.
    /// Vazio nunca vence: é o que os testes sem relógio veem.
    pub hoje: String,
    /// Quantos problemas a base do projeto tem (ciclo 525), ou `None`
    /// quando a página ainda não existe — o `main` lê.
    pub problemas: Option<usize>,
    /// As conversas do revisor que existem no disco (ciclo 525): o item
    /// "Abrir a conversa do revisor" só aparece quando há o que abrir.
    pub conversas_do_revisor: Vec<String>,
}

/// Largura mínima de uma coluna do quadro do projeto, em caracteres: o
/// número e um título curto ainda cabem.
const LARGURA_MINIMA_DA_COLUNA: usize = 22;
/// Linhas de um cartão: até duas de título, a da dependência e o respiro
/// até o próximo. FIXA, mesmo quando o título cabe numa linha: com
/// alturas diferentes, as linhas das colunas lado a lado deixariam de
/// alinhar.
const ALTURA_DO_CARTAO: usize = 4;

/// O título em até duas linhas de `n` caracteres, quebrando na palavra
/// (como o cartão da janela), com "…" no que não couber.
fn titulo_em_duas_linhas(titulo: &str, n: usize) -> (String, String) {
    let mut linhas: Vec<String> = vec![String::new()];
    for palavra in titulo.split_whitespace() {
        let atual = linhas.last_mut().expect("começa com uma");
        let cabe = if atual.is_empty() { palavra.chars().count() <= n } else { atual.chars().count() + 1 + palavra.chars().count() <= n };
        if cabe {
            if !atual.is_empty() {
                atual.push(' ');
            }
            atual.push_str(palavra);
        } else {
            linhas.push(palavra.chars().take(n).collect());
        }
    }
    let primeira = linhas.first().cloned().unwrap_or_default();
    let mut segunda = linhas.get(1).cloned().unwrap_or_default();
    if linhas.len() > 2 {
        let mut s: String = segunda.chars().take(n.saturating_sub(1)).collect();
        s.push('…');
        segunda = s;
    }
    (primeira, segunda)
}

impl ProjetoNaTela {
    /// A tela a partir do estado lido, com o filtro padrão (a sprint ativa).
    pub fn novo(
        projeto: anotadinho_core::projeto::Projeto,
        config: anotadinho_core::projeto::ConfigProjeto,
        todas: Vec<anotadinho_core::projeto::Tarefa>,
        avisos: Vec<String>,
        sprints: Vec<anotadinho_core::sprint::Sprint>,
    ) -> Self {
        Self {
            projeto,
            config,
            tarefas: Vec::new(),
            avisos,
            todas,
            sprints,
            filtro: Default::default(),
            hoje: String::new(),
            problemas: None,
            conversas_do_revisor: Vec::new(),
        }
            .com_filtro(Default::default())
    }

    /// Recorta o quadro pelo `filtro`. A regra é do núcleo, a mesma da
    /// janela.
    pub fn com_filtro(mut self, filtro: anotadinho_core::sprint::Filtro) -> Self {
        self.filtro = filtro;
        self.tarefas = anotadinho_core::sprint::tarefas_do_quadro(&self.todas, &self.sprints, filtro).into_iter().cloned().collect();
        self
    }

    /// As tarefas de uma etapa, por número: a ordem de cima pra baixo
    /// numa coluna, a mesma do quadro da janela.
    pub fn da_coluna(&self, etapa: anotadinho_core::projeto::EtapaTarefa) -> Vec<&anotadinho_core::projeto::Tarefa> {
        let mut v: Vec<_> = self.tarefas.iter().filter(|t| t.etapa == etapa).collect();
        v.sort_by_key(|t| (t.numero, t.caminho.clone()));
        v
    }

    /// Onde cada tarefa está no quadro (coluna, linha), na ordem de
    /// `na_ordem` — a mesma do `selecionado`.
    fn posicoes(&self) -> Vec<(usize, usize)> {
        let etapas = anotadinho_core::projeto::EtapaTarefa::all();
        self.na_ordem()
            .iter()
            .map(|t| {
                let col = etapas.iter().position(|e| *e == t.etapa).unwrap_or(0);
                let lin = self.da_coluna(t.etapa).iter().position(|x| x.caminho == t.caminho).unwrap_or(0);
                (col, lin)
            })
            .collect()
    }

    /// O vizinho de `atual` na direção pedida, pela geometria do quadro
    /// (ciclo 468) — `core::espacial`, a mesma regra dos embeds da janela.
    ///
    /// As caixas são as do quadro LÓGICO (todas as colunas lado a lado),
    /// não as da tela: quem está fora da janela de colunas continua
    /// alcançável, e a janela desliza atrás do cursor. A altura conta em
    /// dobro porque a célula do terminal tem o dobro da altura que de
    /// largura: sem isso, "logo abaixo" ficaria mais longe que "duas
    /// colunas ao lado".
    pub fn vizinho(&self, atual: usize, direcao: anotadinho_core::espacial::Direcao) -> Option<usize> {
        use anotadinho_core::espacial::{vizinho, Caixa};
        let caixa = |(c, l): (usize, usize)| {
            Caixa::nova(
                (c * (LARGURA_MINIMA_DA_COLUNA + 1)) as f64,
                (l * ALTURA_DO_CARTAO * 2) as f64,
                LARGURA_MINIMA_DA_COLUNA as f64,
                ((ALTURA_DO_CARTAO - 1) * 2) as f64,
            )
        };
        let posicoes = self.posicoes();
        let daqui = caixa(*posicoes.get(atual)?);
        let candidatos: Vec<Caixa> = posicoes.iter().map(|p| caixa(*p)).collect();
        vizinho(&daqui, &candidatos, direcao)
    }

    /// As tarefas na ordem do quadro (etapa, depois número): é a ordem do
    /// `j`/`k` e a do desenho, que precisam ser a MESMA, senão o cursor
    /// aceso não é a tarefa que o número move.
    pub fn na_ordem(&self) -> Vec<&anotadinho_core::projeto::Tarefa> {
        let posicao = |e: anotadinho_core::projeto::EtapaTarefa| {
            anotadinho_core::projeto::EtapaTarefa::all().iter().position(|x| *x == e).unwrap_or(0)
        };
        let mut v: Vec<_> = self.tarefas.iter().collect();
        v.sort_by_key(|t| (posicao(t.etapa), t.numero, t.caminho.clone()));
        v
    }
}

/// As conexões do vault, como o `montar` do grafo da janela: um
/// `[[wikilink]]` pro título de outra página liga as duas, nos dois
/// sentidos, uma vez só.
pub fn grafo_do_indice(indice: &[anotadinho_core::index::PageIndexEntry]) -> Dados {
    use std::collections::{BTreeSet, HashMap};
    let por_titulo: HashMap<String, usize> = indice.iter().enumerate().map(|(i, p)| (p.title.to_lowercase(), i)).collect();
    let mut vizinhos: Vec<BTreeSet<usize>> = vec![BTreeSet::new(); indice.len()];
    for (i, p) in indice.iter().enumerate() {
        for alvo in &p.wikilinks {
            if let Some(&j) = por_titulo.get(&alvo.to_lowercase()) {
                if j != i {
                    vizinhos[i].insert(j);
                    vizinhos[j].insert(i);
                }
            }
        }
    }
    let mut nos: Vec<(String, String, Vec<(String, String)>)> = indice
        .iter()
        .enumerate()
        .map(|(i, p)| {
            let v = vizinhos[i].iter().map(|&j| (indice[j].path.clone(), indice[j].title.clone())).collect();
            (p.path.clone(), p.title.clone(), v)
        })
        .collect();
    nos.sort_by(|a, b| b.2.len().cmp(&a.2.len()).then_with(|| a.1.to_lowercase().cmp(&b.1.to_lowercase())));
    Dados::Grafo(nos)
}

/// Uma linha da tabela de tarefas.
#[derive(Debug, Clone, PartialEq)]
pub struct Tarefa {
    pub path: String,
    pub titulo: String,
    pub status: String,
    pub prioridade: String,
}

/// O quadro da página `type: kanban`, como o `Kanban` da janela: cada
/// `- ` é um cartão, `column:: x` diz a coluna (backlog se não diz) e
/// `title:: y` o título; as partes se separam por dois espaços.
pub fn kanban_da_pagina(texto: &str) -> Dados {
    let mut colunas: Vec<(String, String, Vec<String>)> = [
        ("backlog", "Backlog"),
        ("todo", "A Fazer"),
        ("doing", "Fazendo"),
        ("done", "Concluído"),
    ]
    .iter()
    .map(|(c, r)| (c.to_string(), r.to_string(), Vec::new()))
    .collect();
    for linha in texto.lines() {
        let Some(corpo) = linha.trim().strip_prefix("- ") else { continue };
        let (mut coluna, mut titulo) = ("backlog".to_string(), String::new());
        for parte in corpo.split("  ") {
            if let Some(v) = parte.strip_prefix("column:: ") {
                coluna = v.trim().to_string();
            } else if let Some(v) = parte.strip_prefix("title:: ") {
                titulo = v.trim().to_string();
            } else if parte.starts_with("id:: ") {
            } else if titulo.is_empty() {
                titulo = parte.to_string();
            }
        }
        if titulo.is_empty() {
            titulo = corpo.to_string();
        }
        // Coluna fora das quatro não aparece, como na janela.
        if let Some(c) = colunas.iter_mut().find(|c| c.0 == coluna) {
            c.2.push(titulo);
        }
    }
    Dados::Kanban(colunas)
}

/// A tabela de tarefas a partir de `(caminho, título, conteúdo)` das
/// páginas, como o `TaskTable` da janela.
pub fn tarefas_das_paginas(paginas: Vec<(String, String, String)>) -> Dados {
    Dados::Tarefas(
        paginas
            .into_iter()
            .filter_map(|(path, titulo, conteudo)| {
                let (mut status, mut prioridade) = ("-".to_string(), "-".to_string());
                for l in conteudo.lines() {
                    if let Some(v) = l.trim().strip_prefix("status:: ") {
                        status = v.trim().to_string();
                    }
                    if let Some(v) = l.trim().strip_prefix("priority:: ") {
                        prioridade = v.trim().to_string();
                    }
                }
                (status != "-" || prioridade != "-").then_some(Tarefa { path, titulo, status, prioridade })
            })
            .collect(),
    )
}

/// O estado da tela.
#[derive(Debug, Clone, PartialEq)]
pub struct TelaEspecial {
    pub tipo: TipoEspecial,
    /// `None` enquanto carrega.
    pub dados: Option<Dados>,
    pub selecionado: usize,
    /// A página escolhida dentro da tag.
    pub chip: usize,
    /// As propostas em modo Visualização.
    pub visualizando: BTreeSet<String>,
    /// O trecho do diff sob o cursor, na proposta selecionada (ciclo 404).
    pub trecho: usize,
    /// Os trechos TIRADOS da aplicação, por `id#índice`.
    pub fora: BTreeSet<String>,
    /// As propostas marcadas pra ação em lote (ciclo 409).
    pub marcadas: BTreeSet<String>,
    /// Rolagem dentro do item selecionado.
    pub deslocamento: usize,
    /// O que o último quadro mostrou do item selecionado: a altura da
    /// tela e a faixa `[inicio, fim)` dele (ciclo 454). É a roda do mouse
    /// que precisa: ela rola o item até o fim e SÓ ENTÃO passa pro
    /// próximo, e o fim só se sabe desenhando.
    pub vista: std::cell::Cell<(usize, usize, usize)>,
    /// O erro da última ação.
    pub erro: Option<String>,
    /// Um `d` esperando o segundo.
    d_pendente: bool,
    /// A primeira coluna à vista no quadro do projeto (ciclo 468). Oito
    /// etapas não cabem: a janela de colunas desliza com o cursor, como o
    /// `overflow-x` do quadro da janela. `Cell` porque só o desenho sabe
    /// quantas cabem.
    pub primeira_coluna: std::cell::Cell<usize>,
    /// Onde cada cartão do quadro foi desenhado no último quadro (ciclo
    /// 514): linha (contando do topo da tela especial, sem rolagem),
    /// colunas `[x0, x1)` e a posição dele na ordem do `selecionado`.
    pub cartoes: std::cell::RefCell<Vec<(usize, usize, usize, usize)>>,
    /// O canto do conteúdo na tela e a rolagem do último quadro: o que
    /// traduz um clique em linha e coluna do desenho.
    pub origem: std::cell::Cell<(u16, u16, usize)>,
}

impl TelaEspecial {
    pub fn nova(tipo: TipoEspecial) -> Self {
        Self {
            tipo,
            dados: None,
            selecionado: 0,
            chip: 0,
            visualizando: BTreeSet::new(),
            trecho: 0,
            fora: BTreeSet::new(),
            marcadas: BTreeSet::new(),
            deslocamento: 0,
            vista: std::cell::Cell::new((0, 0, 0)),
            erro: None,
            d_pendente: false,
            primeira_coluna: std::cell::Cell::new(0),
            cartoes: std::cell::RefCell::new(Vec::new()),
            origem: std::cell::Cell::new((0, 0, 0)),
        }
    }

    fn total(&self) -> usize {
        match &self.dados {
            Some(Dados::Tags(t)) => t.len(),
            Some(Dados::Assets(a)) => a.len(),
            Some(Dados::Propostas(p)) => p.len(),
            Some(Dados::Kanban(c)) => c.get(self.chip).map_or(0, |c| c.2.len()),
            Some(Dados::Tarefas(t)) => t.len(),
            Some(Dados::Grafo(g)) => g.len(),
            Some(Dados::Projeto(p)) => p.tarefas.len(),
            None => 0,
        }
    }
}

/// Monta a lista de tags a partir do índice do vault, como
/// `scan_vault_tags` da janela.
pub fn tags_do_indice(indice: &[anotadinho_core::index::PageIndexEntry]) -> Dados {
    let mut mapa: std::collections::BTreeMap<String, Vec<(String, String)>> = Default::default();
    for p in indice {
        for t in &p.embed_tags {
            mapa.entry(t.clone()).or_default().push((p.path.clone(), p.title.clone()));
        }
    }
    Dados::Tags(mapa.into_iter().collect())
}

/// Decide "usado" pra cada asset olhando o texto de todas as páginas.
pub fn assets_com_uso(lista: Vec<(String, u64)>, paginas: &str) -> Dados {
    Dados::Assets(
        lista
            .into_iter()
            .map(|(path, tamanho)| {
                let nome = nome_do_arquivo(&path);
                let usado = paginas.contains(&path) || (!nome.is_empty() && paginas.contains(&nome));
                Asset { path, tamanho, usado }
            })
            .collect(),
    )
}

/// Os dados chegaram.
pub fn carregar(e: &mut Estado, dados: Dados) {
    let Some(t) = e.especial.as_mut() else { return };
    // O filtro sobrevive à releitura (ciclo 473): a tela se relê de 3 em 3
    // segundos, e voltar sozinha pra sprint ativa desfaria a escolha.
    let dados = match (&t.dados, dados) {
        (Some(Dados::Projeto(antes)), Dados::Projeto(depois)) => Dados::Projeto(depois.com_filtro(antes.filtro)),
        (_, d) => d,
    };
    // No projeto, o cursor segue a TAREFA, não a posição: a tela se
    // recarrega sozinha e a tarefa que a pessoa acabou de mover muda de
    // seção — pela posição, o cursor cairia noutra e o próximo número
    // moveria a tarefa errada. Calculado DEPOIS do recorte: o índice é
    // no quadro filtrado.
    let seguir = match (&t.dados, &dados) {
        (Some(Dados::Projeto(antes)), Dados::Projeto(depois)) => antes
            .na_ordem()
            .get(t.selecionado)
            .and_then(|sel| depois.na_ordem().iter().position(|x| x.caminho == sel.caminho)),
        _ => None,
    };
    t.dados = Some(dados);
    if let Some(i) = seguir {
        t.selecionado = i;
    }
    let total = t.total();
    t.selecionado = t.selecionado.min(total.saturating_sub(1));
    if t.tipo != TipoEspecial::Kanban {
        t.chip = 0;
    }
    t.deslocamento = 0;
}

fn nome_do_arquivo(path: &str) -> String {
    std::path::Path::new(path).file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default()
}

/// `1.2 KB`, como `format_size` da janela.
pub fn tamanho_legivel(bytes: u64) -> String {
    if bytes < 1024 {
        format!("{bytes} B")
    } else if bytes < 1024 * 1024 {
        format!("{:.1} KB", bytes as f64 / 1024.0)
    } else {
        format!("{:.1} MB", bytes as f64 / (1024.0 * 1024.0))
    }
}

/// Uma tecla na tela. Devolve se foi usada.
pub fn tecla(e: &mut Estado, tecla: &str) -> bool {
    let Some(t) = e.especial.as_mut() else { return false };
    let total = t.total();
    let d_antes = std::mem::take(&mut t.d_pendente);
    // No quadro do projeto, as quatro direções são GEOMETRIA (ciclo 468):
    // o `j` genérico andaria na ordem da lista, atravessando colunas.
    if t.tipo == TipoEspecial::Projeto && matches!(tecla, "j" | "k" | "h" | "l" | "ArrowDown" | "ArrowUp" | "ArrowLeft" | "ArrowRight") {
        use anotadinho_core::espacial::Direcao;
        let direcao = match tecla {
            "j" | "ArrowDown" => Direcao::Baixo,
            "k" | "ArrowUp" => Direcao::Cima,
            "h" | "ArrowLeft" => Direcao::Esquerda,
            _ => Direcao::Direita,
        };
        if let Some(Dados::Projeto(p)) = &t.dados {
            // Sem vizinho pra esse lado é BORDA: o cursor fica (navegacao).
            if let Some(i) = p.vizinho(t.selecionado, direcao) {
                t.selecionado = i;
                t.deslocamento = 0;
            }
        }
        return true;
    }
    match tecla {
        "j" | "ArrowDown" => {
            t.selecionado = (t.selecionado + 1).min(total.saturating_sub(1));
            t.trecho = 0;
            if t.tipo != TipoEspecial::Kanban {
                t.chip = 0;
            }
            t.deslocamento = 0;
        }
        "k" | "ArrowUp" => {
            t.selecionado = t.selecionado.saturating_sub(1);
            t.trecho = 0;
            if t.tipo != TipoEspecial::Kanban {
                t.chip = 0;
            }
            t.deslocamento = 0;
        }
        "g" | "Home" => {
            t.selecionado = 0;
            t.deslocamento = 0;
        }
        "G" | "End" => {
            t.selecionado = total.saturating_sub(1);
            t.deslocamento = 0;
        }
        "Ctrl+d" | "PageDown" => t.deslocamento += 10,
        "Ctrl+u" | "PageUp" => t.deslocamento = t.deslocamento.saturating_sub(10),
        "R" => {
            let tipo = t.tipo;
            e.pedidos.push(Pedido::CarregarEspecial(tipo));
        }
        "=" if t.tipo != TipoEspecial::Propostas => {
            super::edicao::abrir_propriedades(e);
        }
        _ => {
            let tipo = t.tipo;
            return match tipo {
                TipoEspecial::Tags => tecla_nas_tags(e, tecla),
                TipoEspecial::Assets => tecla_nos_assets(e, tecla, d_antes),
                TipoEspecial::Propostas => tecla_nas_propostas(e, tecla),
                TipoEspecial::Kanban => tecla_no_kanban(e, tecla),
                TipoEspecial::Tarefas => tecla_nas_tarefas(e, tecla),
                TipoEspecial::Grafo => tecla_no_grafo(e, tecla),
                TipoEspecial::Projeto => tecla_no_projeto(e, tecla),
            };
        }
    }
    true
}

fn tecla_nas_tags(e: &mut Estado, tecla: &str) -> bool {
    let Some(t) = e.especial.as_mut() else { return false };
    let Some(Dados::Tags(tags)) = &t.dados else { return false };
    let Some((_, paginas)) = tags.get(t.selecionado) else { return false };
    match tecla {
        "l" | "ArrowRight" | "w" => t.chip = (t.chip + 1).min(paginas.len().saturating_sub(1)),
        "h" | "ArrowLeft" | "b" => t.chip = t.chip.saturating_sub(1),
        "Enter" => {
            if let Some((path, _)) = paginas.get(t.chip) {
                e.pedidos.push(Pedido::AbrirPagina(path.clone()));
            }
        }
        _ => return false,
    }
    true
}

/// No grafo, `chip` 0 é a própria página e `k` a vizinha `k-1`.
fn tecla_no_grafo(e: &mut Estado, tecla: &str) -> bool {
    let Some(t) = e.especial.as_mut() else { return false };
    let Some(Dados::Grafo(nos)) = &t.dados else { return false };
    let Some((path, _, vizinhos)) = nos.get(t.selecionado) else { return false };
    match tecla {
        "l" | "ArrowRight" | "w" => t.chip = (t.chip + 1).min(vizinhos.len()),
        "h" | "ArrowLeft" | "b" => t.chip = t.chip.saturating_sub(1),
        "Enter" => {
            let alvo = if t.chip == 0 { Some(path) } else { vizinhos.get(t.chip - 1).map(|v| &v.0) };
            if let Some(p) = alvo {
                e.pedidos.push(Pedido::AbrirPagina(p.clone()));
            }
        }
        _ => return false,
    }
    true
}

fn tecla_no_kanban(e: &mut Estado, tecla: &str) -> bool {
    let Some(t) = e.especial.as_mut() else { return false };
    let Some(Dados::Kanban(colunas)) = &t.dados else { return false };
    let n = colunas.len();
    match tecla {
        "l" | "ArrowRight" => t.chip = (t.chip + 1).min(n.saturating_sub(1)),
        "h" | "ArrowLeft" => t.chip = t.chip.saturating_sub(1),
        _ => return false,
    }
    let cartoes = colunas.get(t.chip).map_or(0, |c| c.2.len());
    t.selecionado = t.selecionado.min(cartoes.saturating_sub(1));
    true
}

/// O filtro como chave de item (ciclo 473): a sprint pelo número.
pub fn filtro_em_texto(f: anotadinho_core::sprint::Filtro) -> String {
    use anotadinho_core::sprint::Filtro;
    match f {
        Filtro::SprintAtiva => "ativa".into(),
        Filtro::Backlog => "backlog".into(),
        Filtro::Todas => "todas".into(),
        Filtro::Sprint(n) => format!("s{n}"),
    }
}

/// O contrário de `filtro_em_texto`.
pub fn filtro_do_texto(s: &str) -> anotadinho_core::sprint::Filtro {
    use anotadinho_core::sprint::Filtro;
    match s {
        "backlog" => Filtro::Backlog,
        "todas" => Filtro::Todas,
        outro => outro.strip_prefix('s').and_then(|n| n.parse().ok()).map(Filtro::Sprint).unwrap_or(Filtro::SprintAtiva),
    }
}

/// O modal de detalhes da tarefa `caminho` (ciclo 478): o que o painel
/// lateral da janela mostra, como uma lista de escolhas.
pub fn menu_de_detalhes(e: &Estado, caminho: &str) -> Option<Modal> {
    use crate::componentes::Item;
    let Some(Dados::Projeto(p)) = e.especial.as_ref().and_then(|t| t.dados.as_ref()) else { return None };
    let t = p.todas.iter().find(|t| t.caminho == caminho)?;
    let c = &t.caminho;
    let mut itens = Vec::new();
    let (feitos, total) = t.progresso();
    for (i, item) in t.checklist.iter().enumerate() {
        let marca = if item.feito { "■" } else { "□" };
        let mut it = Item::novo(marca, item.texto.clone(), format!("item\u{0}{c}\u{0}{i}"));
        if i == 0 {
            it = it.com_detalhe(format!("{feitos}/{total} critérios"));
        }
        itens.push(it);
    }
    if t.checklist.is_empty() {
        itens.push(Item::novo(" ", "Nenhum critério: escreva-os na página", format!("pagina\u{0}{c}")));
    }
    itens.push(Item::novo("№", format!("Número: {:03}", t.numero), format!("numero\u{0}{c}")));
    let tags = t.tags.join(", ");
    itens.push(Item::novo("#", if tags.is_empty() { "Tags…".to_string() } else { format!("Tags: {tags}") }, format!("tags\u{0}{c}\u{0}{tags}")));
    let prazo = t.prazo.clone().unwrap_or_default();
    let rotulo_prazo = match (&t.prazo, t.vencida(&p.hoje)) {
        (Some(x), true) => format!("Prazo: {x} — vencido"),
        (Some(x), false) => format!("Prazo: {x}"),
        (None, _) => "Prazo…".to_string(),
    };
    itens.push(Item::novo(if t.vencida(&p.hoje) { "⚠" } else { "◷" }, rotulo_prazo, format!("prazo\u{0}{c}\u{0}{prazo}")));
    // Prioridade e dependências (ciclo 514), como o painel da janela (513).
    let prioridade = t.prioridade.clone().unwrap_or_default();
    let (marca, rotulo) = match prioridade.to_lowercase().as_str() {
        "alta" => ("↑", "Prioridade: alta".to_string()),
        "baixa" => ("↓", "Prioridade: baixa".to_string()),
        _ => ("·", "Prioridade: média".to_string()),
    };
    itens.push(Item::novo(marca, rotulo, format!("prioridade\u{0}{c}\u{0}{}", prioridade.to_lowercase())));
    let deps: Vec<String> = t.depende.iter().map(|d| nome_da_dependencia(&p.todas, &t.projeto, d)).collect();
    let rotulo_deps = if deps.is_empty() { "Depende de…".to_string() } else { format!("Depende de: {}", deps.join(", ")) };
    itens.push(Item::novo("↳", rotulo_deps, format!("depende\u{0}{c}")));
    for (i, com) in t.comentarios.iter().enumerate() {
        let mut primeira = com.texto.lines().next().unwrap_or("").to_string();
        // Mais de uma linha: o "…" diz que tem mais, e o Enter lê inteiro
        // (ciclo 503). A linha longa a lista já corta sozinha.
        if com.texto.trim().lines().count() > 1 {
            primeira.push_str(" …");
        }
        itens.push(Item::novo("✎", primeira, format!("comentario\u{0}{c}\u{0}{i}")).com_detalhe(com.quando.clone()));
    }
    itens.push(Item::novo("+", "Comentar…", format!("comentar\u{0}{c}")));
    for a in &t.anexos {
        itens.push(Item::novo("⊕", a.nome.clone(), format!("anexo\u{0}{}", a.caminho)).com_detalhe("abrir"));
    }
    itens.push(Item::novo("+", "Anexar arquivo…", format!("anexar\u{0}{c}")));
    // O repositório (ciclo 519): o branch e a base que o 517 guarda, e o
    // que a revisão precisa ler — o código e o resultado do teste.
    if let Some(b) = &t.branch_git {
        itens.push(Item::novo("⎇", format!("Branch: {b}"), format!("mudancas\u{0}{c}")));
    }
    let desde = t.base_git.as_deref().map(|b| format!("desde {}", b.chars().take(7).collect::<String>())).unwrap_or_else(|| "ainda não rodou".into());
    itens.push(Item::novo("±", "Ver mudanças no repositório", format!("mudancas\u{0}{c}")).com_detalhe(desde));
    let (marca, estado) = match t.verificacao.as_deref() {
        Some("passou") => ("✓", "passou"),
        Some("falhou") => ("✗", "falhou"),
        _ => ("·", "não rodou"),
    };
    itens.push(Item::novo(marca, "Ver a última verificação", format!("verificacao\u{0}{c}")).com_detalhe(estado));
    // A revisão pelo agente (ciclo 525): onde o laço está, e a conversa
    // onde o revisor explicou — o comentário traz só os ajustes.
    if let Some((marca, rotulo)) = revisao_legivel(t, p.config.rodadas_de_revisao) {
        itens.push(Item::novo(marca, rotulo, format!("info\u{0}{c}")));
    }
    let conversa = anotadinho_core::projeto::caminho_da_conversa_da_revisao(&t.projeto, t.numero);
    if p.conversas_do_revisor.contains(&conversa) {
        itens.push(Item::novo("⌕", "Abrir a conversa do revisor", format!("pagina\u{0}{conversa}")));
    }
    // A base de problemas (ciclo 523) é do projeto, mas é aqui que se
    // decide a tarefa: o erro que se repete está a um Enter.
    if let Some(n) = p.problemas {
        let base = anotadinho_core::projeto::caminho_dos_problemas(&t.projeto);
        itens.push(Item::novo("⚑", format!("Base de problemas ({n})"), format!("pagina\u{0}{base}")));
    }
    itens.push(Item::novo("▸", "Abrir a página da tarefa", format!("pagina\u{0}{c}")));
    Some(Modal::Escolha {
        titulo: format!("{:03} {}", t.numero, t.titulo),
        lista: crate::componentes::Lista::menu(itens),
        acao: super::modais::AcaoDaEscolha::DetalhesDaTarefa,
    })
}

/// O nome de uma dependência: o número e o título da tarefa citada,
/// quando é um número do projeto; senão, como está escrita.
fn nome_da_dependencia(todas: &[anotadinho_core::projeto::Tarefa], projeto: &str, d: &str) -> String {
    match d.trim().parse::<u32>().ok().and_then(|n| todas.iter().find(|t| t.numero == n && t.projeto == projeto)) {
        Some(t) => format!("{:03} {}", t.numero, t.titulo),
        None => d.to_string(),
    }
}

/// As dependências da tarefa, como estão na tela.
pub fn dependencias_da(e: &Estado, caminho: &str) -> Option<Vec<String>> {
    let Some(Dados::Projeto(p)) = e.especial.as_ref().and_then(|t| t.dados.as_ref()) else { return None };
    p.todas.iter().find(|t| t.caminho == caminho).map(|t| t.depende.clone())
}

/// Muda a tarefa na tela antes de o disco confirmar (como o critério do
/// 478): a releitura de 3 s acerta o que o disco disser.
pub fn mudar_na_tela(e: &mut Estado, caminho: &str, f: impl Fn(&mut anotadinho_core::projeto::Tarefa)) {
    let Some(Dados::Projeto(p)) = e.especial.as_mut().and_then(|t| t.dados.as_mut()) else { return };
    for lista in [&mut p.todas, &mut p.tarefas] {
        if let Some(t) = lista.iter_mut().find(|t| t.caminho == caminho) {
            f(t);
        }
    }
}

/// As outras tarefas do projeto, cada uma marcada se esta depende dela
/// (ciclo 514). Enter liga ou desliga; Esc volta.
pub fn menu_de_dependencias(e: &Estado, caminho: &str, selecionado: usize) -> Option<Modal> {
    use crate::componentes::Item;
    let Some(Dados::Projeto(p)) = e.especial.as_ref().and_then(|t| t.dados.as_ref()) else { return None };
    let t = p.todas.iter().find(|t| t.caminho == caminho)?;
    let itens: Vec<Item> = p
        .todas
        .iter()
        .filter(|o| o.caminho != t.caminho && o.projeto == t.projeto)
        .map(|o| {
            let marcada = t.depende.iter().any(|d| d.trim() == o.numero.to_string());
            Item::novo(if marcada { "■" } else { "□" }, format!("{:03} {}", o.numero, o.titulo), format!("{caminho}\u{0}{}", o.numero)).com_detalhe(o.etapa.label().to_lowercase())
        })
        .collect();
    if itens.is_empty() {
        return None;
    }
    let mut lista = crate::componentes::Lista::menu(itens);
    lista.selecionado = selecionado.min(lista.itens.len().saturating_sub(1));
    Some(Modal::Escolha {
        titulo: format!("{:03} depende de… (Enter marca)", t.numero),
        lista,
        acao: super::modais::AcaoDaEscolha::DependenciasDaTarefa,
    })
}

/// Quando e o texto inteiro do comentário `i` da tarefa (ciclo 503).
pub fn comentario_da_tarefa(e: &Estado, caminho: &str, i: usize) -> Option<(String, String)> {
    let Some(Dados::Projeto(p)) = e.especial.as_ref().and_then(|t| t.dados.as_ref()) else { return None };
    let c = p.todas.iter().find(|t| t.caminho == caminho)?.comentarios.get(i)?;
    Some((c.quando.clone(), c.texto.clone()))
}

/// As datas de uma sprint como a aba Sprints da janela as escreve.
pub fn datas_da_sprint(s: &anotadinho_core::sprint::Sprint) -> String {
    match (&s.inicio, &s.fim) {
        (Some(i), Some(f)) => format!("{i} → {f}"),
        (Some(i), None) => format!("desde {i}"),
        (None, Some(f)) => format!("até {f}"),
        (None, None) => String::new(),
    }
}

/// O cabeçalho de uma sprint no menu `S` (ciclo 503): nome, estado, datas
/// e objetivo, o que a linha da janela mostra.
fn rotulo_da_sprint(s: &anotadinho_core::sprint::Sprint) -> String {
    let mut r = format!("{} · {}", s.nome, s.estado.label().to_lowercase());
    let datas = datas_da_sprint(s);
    if !datas.is_empty() {
        r.push_str(&format!(" · {datas}"));
    }
    if !s.objetivo.is_empty() {
        r.push_str(&format!(" — {}", s.objetivo));
    }
    r
}

/// O menu `S` do projeto (ciclos 473 e 503): cada sprint com o cabeçalho
/// (datas e objetivo) e, embaixo, o que dá pra fazer com ela.
fn menu_de_sprints(p: &ProjetoNaTela) -> Modal {
    use crate::componentes::Item;
    use anotadinho_core::sprint::EstadoSprint;
    let mut itens = Vec::new();
    let proxima = p.sprints.iter().filter(|s| s.estado == EstadoSprint::Planejada).min_by_key(|s| s.numero);
    let mut ordem: Vec<&anotadinho_core::sprint::Sprint> = p.sprints.iter().collect();
    ordem.sort_by_key(|s| (s.estado != EstadoSprint::Ativa, s.estado == EstadoSprint::Encerrada, s.numero));
    // Um agrupamento pro menu todo (ciclo 474), e não uma varredura do
    // projeto por sprint.
    let por_sprint = anotadinho_core::sprint::PorSprint::novo(&p.todas);
    for s in ordem {
        let (feitas, total) = por_sprint.resumo(s.numero);
        let resumo = format!("{feitas}/{total} feitas");
        let icone = match s.estado {
            EstadoSprint::Ativa => "●",
            EstadoSprint::Planejada => "○",
            EstadoSprint::Encerrada => "✓",
        };
        // A aberta abre a página dela; a encerrada, as feitas nela.
        let chave = if s.estado == EstadoSprint::Encerrada { "historico" } else { "sprint" };
        itens.push(Item::novo(icone, rotulo_da_sprint(s), format!("{chave}\u{0}{}", s.caminho)).com_detalhe(resumo));
        match s.estado {
            EstadoSprint::Ativa => {
                // A pergunta do encerramento, feita como escolha: cada
                // destino é um item, e escolher É responder.
                let rotulo_proxima = match proxima {
                    Some(n) => format!("  Encerrar \"{}\" — pendentes → {}", s.nome, n.nome),
                    None => format!("  Encerrar \"{}\" — pendentes → próxima (não há planejada)", s.nome),
                };
                itens.push(Item::novo("■", rotulo_proxima, format!("encerrar-proxima\u{0}{}", s.caminho)));
                itens.push(Item::novo("■", format!("  Encerrar \"{}\" — pendentes → backlog", s.nome), format!("encerrar-backlog\u{0}{}", s.caminho)));
            }
            EstadoSprint::Planejada => {
                itens.push(Item::novo("▶", format!("  Iniciar \"{}\"", s.nome), format!("iniciar\u{0}{}", s.caminho)));
            }
            EstadoSprint::Encerrada => {}
        }
    }
    itens.push(Item::novo("+", "Nova sprint…", format!("nova\u{0}{}", p.projeto.slug)));
    Modal::Escolha {
        titulo: format!("Sprints — {}", p.projeto.titulo),
        lista: crate::componentes::Lista::menu(itens),
        acao: super::modais::AcaoDaEscolha::SprintsDoProjeto,
    }
}

/// As tarefas FEITAS na sprint encerrada deste caminho (ciclo 503), como o
/// histórico da janela: o que a sprint entregou. Enter abre a tarefa.
pub fn feitas_da_sprint(e: &Estado, caminho: &str) -> Option<Modal> {
    use crate::componentes::Item;
    let Some(Dados::Projeto(p)) = e.especial.as_ref().and_then(|t| t.dados.as_ref()) else { return None };
    let s = p.sprints.iter().find(|s| s.caminho == caminho)?;
    let por_sprint = anotadinho_core::sprint::PorSprint::novo(&p.todas);
    let mut feitas: Vec<&anotadinho_core::projeto::Tarefa> = por_sprint
        .tarefas(s.numero)
        .iter()
        .copied()
        .filter(|t| t.etapa == anotadinho_core::projeto::EtapaTarefa::Feita)
        .collect();
    feitas.sort_by_key(|t| t.numero);
    let mut itens: Vec<Item> = feitas.iter().map(|t| Item::novo("✓", format!("{:03} {}", t.numero, t.titulo), t.caminho.clone())).collect();
    if itens.is_empty() {
        // Sem feita, a página da sprint: é onde está o porquê.
        itens.push(Item::novo(" ", "Nenhuma tarefa feita nesta sprint — Enter abre a sprint", s.caminho.clone()));
    }
    let datas = datas_da_sprint(s);
    let mut titulo = format!("{} (encerrada)", s.nome);
    if !datas.is_empty() {
        titulo.push_str(&format!(" · {datas}"));
    }
    Some(Modal::Escolha { titulo, lista: crate::componentes::Lista::menu(itens), acao: super::modais::AcaoDaEscolha::AbrirPagina })
}

/// Troca a marca do item na tela, antes do disco (ciclo 478): o modal
/// fica aberto e mostra a marca nova na hora. A releitura que vem depois
/// é a palavra final.
pub fn alternar_item_na_tela(e: &mut Estado, caminho: &str, indice: usize) {
    let Some(Dados::Projeto(p)) = e.especial.as_mut().and_then(|t| t.dados.as_mut()) else { return };
    for lista in [&mut p.todas, &mut p.tarefas] {
        if let Some(item) = lista.iter_mut().find(|t| t.caminho == caminho).and_then(|t| t.checklist.get_mut(indice)) {
            item.feito = !item.feito;
        }
    }
}

/// A tarefa aberta no editor, se a página é `type: tarefa` (ciclo 502).
///
/// Lida do texto do disco a cada pedido, e não guardada na abertura: a
/// etapa muda por fora (o agente, a outra janela, o quadro), e a releitura
/// de 3 s troca o `texto_da_pagina` — a barra acompanha sem ninguém
/// lembrar de atualizá-la.
pub fn tarefa_aberta(e: &Estado) -> Option<anotadinho_core::projeto::Tarefa> {
    if e.conversa.is_some() || e.especial.is_some() {
        return None;
    }
    let caminho = &e.paginas.get(e.pagina)?.path;
    anotadinho_core::projeto::Tarefa::ler(caminho, e.texto_da_pagina.as_deref()?)
}

/// Detalhar com o agente só onde a janela oferece (`tarefa_barra.rs`): a
/// tarefa que ainda está sendo pensada, ou a que travou. Pronta pra frente,
/// o pedido de detalhar reabriria o que já foi combinado.
pub fn detalhavel(etapa: anotadinho_core::projeto::EtapaTarefa) -> bool {
    use anotadinho_core::projeto::EtapaTarefa;
    matches!(etapa, EtapaTarefa::Ideia | EtapaTarefa::Detalhando | EtapaTarefa::Bloqueada)
}

/// A faixa da tarefa sobre o editor (ciclo 502), como a `TarefaBarra` da
/// janela: projeto, etapa e as transições da pessoa; embaixo, as teclas.
/// Vazia fora de uma tarefa.
pub fn barra_da_tarefa(e: &Estado, w: usize) -> Vec<Line<'static>> {
    use anotadinho_core::projeto::{EtapaTarefa, Quem};
    let Some(t) = tarefa_aberta(e) else { return Vec::new() };
    let tema = &e.tema;
    let apagado = Style::default().fg(tema.var("text-muted"));
    let texto = Style::default().fg(tema.var("text-primary"));
    let destaque = Style::default().fg(tema.var("accent-blue"));
    // A cor da etapa, a mesma do cabeçalho da coluna no quadro.
    let cor = match t.etapa {
        EtapaTarefa::Executando | EtapaTarefa::Executar => tema.var("accent-blue"),
        EtapaTarefa::Revisao => tema.var("accent-purple"),
        EtapaTarefa::Feita => tema.var("success"),
        EtapaTarefa::Bloqueada => tema.var("error"),
        _ => tema.var("text-muted"),
    };
    let mut l1 = vec![
        Span::styled(format!(" ▤ {} ", t.projeto), destaque),
        Span::styled(format!("› {:03} {}  ", t.numero, t.titulo), texto.add_modifier(Modifier::BOLD)),
        Span::styled(format!(" {} ", t.etapa.label()), Style::default().fg(tema.var("bg-base")).bg(cor).add_modifier(Modifier::BOLD)),
    ];
    match t.verificacao.as_deref() {
        Some("passou") => l1.push(Span::styled(" ✓teste", Style::default().fg(tema.var("success")))),
        Some("falhou") => l1.push(Span::styled(" ✗teste", Style::default().fg(tema.var("error")))),
        _ => {}
    }
    if let Some((selo, cor)) = selo_da_revisao(&t, teto_do_projeto(e, &t.projeto), tema) {
        l1.push(Span::styled(format!(" {selo}"), Style::default().fg(cor)));
    }
    for d in t.etapa.proximas_para(Quem::Humano) {
        l1.push(Span::styled(format!("   → {}", d.label()), destaque));
    }
    let mut dicas = vec!["Alt+e mover"];
    if detalhavel(t.etapa) {
        dicas.push("Alt+a detalhar com o agente");
    }
    dicas.extend(["Alt+c conversa da tarefa", "Alt+m mudanças", "Alt+p projeto", ": Tarefa…"]);
    let l2 = Line::from(Span::styled(format!(" {}", dicas.join(" · ")), apagado));
    vec![
        cortar_linha(Line::from(l1), w),
        cortar_linha(l2, w),
        Line::from(Span::styled("─".repeat(w), Style::default().fg(tema.var("border")))),
    ]
}

/// Corta a linha na largura, pedaço a pedaço: a faixa nunca quebra em
/// duas, senão empurraria o editor uma linha a mais do que a rolagem
/// contou.
fn cortar_linha(l: Line<'static>, w: usize) -> Line<'static> {
    let mut sobra = w;
    let mut fora = Vec::new();
    for s in l.spans {
        if sobra == 0 {
            break;
        }
        let pedaco: String = s.content.chars().take(sobra).collect();
        sobra -= pedaco.chars().count();
        fora.push(Span::styled(pedaco, s.style));
    }
    Line::from(fora)
}

/// O selo do laço de revisão (ciclo 525), o mesmo no cartão e na faixa
/// da tarefa. Durante o laço a tarefa fica em `executando` — sem o selo,
/// "revisando" e "executando" eram o mesmo cartão azul, e a pessoa não
/// via que o revisor tinha devolvido. Na revisão, como o revisor saiu: é
/// o que a pessoa lê antes de decidir.
///
/// `teto` é o `rodadas_de_revisao` do projeto. A `rodada` da tarefa conta
/// as revisões que já PEDIRAM ajuste, então a que roda agora é a próxima.
pub fn selo_da_revisao(x: &anotadinho_core::projeto::Tarefa, teto: u32, tema: &Tema) -> Option<(String, Color)> {
    use anotadinho_core::projeto::EtapaTarefa;
    use anotadinho_core::revisor::estado;
    let e = x.revisao_ia.as_deref()?;
    match (x.etapa, e) {
        (EtapaTarefa::Executando, estado::PENDENTE | estado::RODANDO) => {
            Some((format!("⟳ revisão {}/{}", x.rodada + 1, teto.max(1)), tema.var("accent-purple")))
        }
        (EtapaTarefa::Executando, estado::AJUSTES | estado::REFAZENDO) => Some(("↺ ajustes".into(), tema.var("warning"))),
        (EtapaTarefa::Revisao, estado::APROVADA) => Some(("✓rev".into(), tema.var("success"))),
        (EtapaTarefa::Revisao, estado::ESGOTOU) => Some(("⚠teto".into(), tema.var("warning"))),
        (EtapaTarefa::Revisao, estado::FALHOU) => Some(("?rev".into(), tema.var("error"))),
        _ => None,
    }
}

/// O estado da revisão pelo agente como se fala (ciclo 525), pros
/// detalhes da tarefa. `None` quando o revisor nunca passou por ela.
pub fn revisao_legivel(x: &anotadinho_core::projeto::Tarefa, teto: u32) -> Option<(&'static str, String)> {
    use anotadinho_core::revisor::estado;
    let teto = teto.max(1);
    let ajustes = match x.rodada {
        0 => String::new(),
        1 => " · 1 ajuste pedido".to_string(),
        n => format!(" · {n} ajustes pedidos"),
    };
    let (marca, o_que) = match x.revisao_ia.as_deref() {
        Some(estado::PENDENTE) => ("⟳", format!("esperando a vez (revisão {}/{teto})", x.rodada + 1)),
        Some(estado::RODANDO) => ("⟳", format!("revisando (revisão {}/{teto})", x.rodada + 1)),
        Some(estado::AJUSTES) => ("↺", format!("pediu ajustes — o executor refaz (rodada {}/{teto})", x.rodada)),
        Some(estado::REFAZENDO) => ("↺", format!("o executor está refazendo (rodada {}/{teto})", x.rodada)),
        Some(estado::APROVADA) => ("✓", format!("aprovada{ajustes}")),
        Some(estado::ESGOTOU) => ("⚠", format!("ainda pede ajustes, e as {teto} rodadas acabaram")),
        Some(estado::FALHOU) => ("?", format!("sem veredito — o revisor não rodou ou não disse{ajustes}")),
        Some(outro) => ("·", format!("{outro}{ajustes}")),
        // A pessoa já moveu (o estado sai, a rodada fica de histórico).
        None if x.rodada > 0 => ("·", ajustes.trim_start_matches(" · ").to_string()),
        None => return None,
    };
    Some((marca, format!("Revisão pelo agente: {o_que}")))
}

/// O teto de rodadas do projeto da tarefa. Sem config gravada, o padrão:
/// é o que o laço usa nesse caso.
pub fn teto_do_projeto(e: &Estado, projeto: &str) -> u32 {
    e.configs_dos_projetos.get(projeto).map(|c| c.rodadas_de_revisao).unwrap_or(anotadinho_core::projeto::RODADAS_PADRAO)
}

/// A linha de selos do cartão (ciclo 478): dependência, critérios, prazo,
/// comentários, anexos e tags — o que a janela mostra em `.projeto__selos`.
/// Cada pedaço com o seu estilo: o prazo vencido e a dependência
/// pendente acendem.
fn selos_do_cartao(
    x: &anotadinho_core::projeto::Tarefa,
    hoje: &str,
    dependencia_pendente: bool,
    teto: u32,
    tema: &Tema,
    base: Style,
) -> Vec<(String, Style)> {
    let mut fora: Vec<(String, Style)> = Vec::new();
    // O laço de revisão primeiro (ciclo 525): é o que muda enquanto se
    // olha, e a coluna corta os últimos selos.
    if let Some((selo, cor)) = selo_da_revisao(x, teto, tema) {
        fora.push((selo, base.fg(cor)));
    }
    let atencao = base.fg(tema.var("warning"));
    let estilo_dep = if dependencia_pendente { atencao } else { base };
    let (feitos, total) = x.progresso();
    if total > 0 {
        fora.push((format!("✓{feitos}/{total}"), if feitos == total { base.fg(tema.var("success")) } else { base }));
    }
    // A verificação do repositório (ciclo 519): o que separa "o teste
    // passou" de "o agente disse que passou", à vista no quadro.
    match x.verificacao.as_deref() {
        Some("passou") => fora.push(("✓teste".into(), base.fg(tema.var("success")))),
        Some("falhou") => fora.push(("✗teste".into(), base.fg(tema.var("error")))),
        _ => {}
    }
    // A prioridade só quando foge da média (514, como o selo do 513).
    match x.prioridade.as_deref().map(str::to_lowercase).as_deref() {
        Some("alta") => fora.push(("↑alta".into(), base.fg(tema.var("warning")))),
        Some("baixa") => fora.push(("↓baixa".into(), base.fg(tema.var("text-muted")))),
        _ => {}
    }
    if let Some(p) = &x.prazo {
        // Só mês e dia: a coluna tem uns vinte caracteres.
        let curto = p.get(5..).unwrap_or(p).to_string();
        let vencida = x.vencida(hoje);
        fora.push((format!("{}{curto}", if vencida { "⚠" } else { "◷" }), if vencida { base.fg(tema.var("error")) } else { base }));
    }
    if !x.comentarios.is_empty() {
        fora.push((format!("✎{}", x.comentarios.len()), base));
    }
    if !x.anexos.is_empty() {
        fora.push((format!("⊕{}", x.anexos.len()), base));
    }
    for t in &x.tags {
        fora.push((format!("#{t}"), base.fg(tema.var("accent-blue"))));
    }
    // A dependência na frente. Sozinha, por extenso, como antes do 478:
    // `↳2` só se entende quando divide a linha com os selos.
    if !x.depende.is_empty() {
        let dep = if fora.is_empty() {
            format!("↳ depende de {}", x.depende.join(", "))
        } else {
            format!("↳{}", x.depende.join(","))
        };
        fora.insert(0, (dep, estilo_dep));
    }
    fora
}

/// Troca o filtro do quadro do projeto aberto, sem IO (ciclo 473).
pub fn trocar_filtro_do_projeto(e: &mut Estado, filtro: anotadinho_core::sprint::Filtro) {
    let Some(t) = e.especial.as_mut() else { return };
    let Some(Dados::Projeto(p)) = t.dados.take() else { return };
    let sel = p.na_ordem().get(t.selecionado).map(|x| x.caminho.clone());
    let novo = p.com_filtro(filtro);
    // O cursor fica na mesma tarefa se ela continua no recorte; senão, no
    // começo.
    t.selecionado = sel.and_then(|c| novo.na_ordem().iter().position(|x| x.caminho == c)).unwrap_or(0);
    t.dados = Some(Dados::Projeto(novo));
}

/// As teclas do projeto (ciclo 461). Os números movem a tarefa
/// selecionada pela transição daquele número — as mesmas que a janela
/// mostra como botão, e na mesma ordem.
fn tecla_no_projeto(e: &mut Estado, tecla: &str) -> bool {
    use anotadinho_core::projeto::{self, Quem};
    let Some(t) = e.especial.as_ref() else { return false };
    let Some(Dados::Projeto(p)) = &t.dados else { return false };
    let sel = p.na_ordem().get(t.selecionado).map(|x| (*x).clone());
    let slug = p.projeto.slug.clone();
    let config = p.config.clone();
    let pedido = match tecla {
        d if d.len() == 1 && d.chars().all(|c| c.is_ascii_digit()) => {
            let Some(s) = sel else { return false };
            let destinos = s.etapa.proximas_para(Quem::Humano);
            let n: usize = d.parse().unwrap_or(0);
            let Some(destino) = n.checked_sub(1).and_then(|i| destinos.get(i)).copied() else { return false };
            Pedido::MoverTarefa { caminho: s.caminho, destino }
        }
        "Enter" => Pedido::AbrirPagina(sel.map(|s| s.caminho).unwrap_or_else(|| p.projeto.caminho.clone())),
        "d" => match sel {
            Some(s) => Pedido::DetalharTarefa(s.caminho),
            None => return false,
        },
        // ── Sprints (ciclo 473) ──
        "s" => {
            let itens = anotadinho_core::sprint::Filtro::opcoes(&p.sprints)
                .into_iter()
                .map(|f| {
                    let marca = if f == p.filtro { "●" } else { " " };
                    crate::componentes::Item::novo(marca, f.rotulo(&p.sprints), filtro_em_texto(f))
                })
                .collect();
            e.modal = Some(Modal::Escolha {
                titulo: "O que o quadro mostra".into(),
                lista: crate::componentes::Lista::menu(itens),
                acao: super::modais::AcaoDaEscolha::FiltroDoProjeto,
            });
            return true;
        }
        "m" => {
            let Some(x) = sel else { return false };
            let mut itens = vec![crate::componentes::Item::novo(
                if x.sprint.is_none() { "●" } else { " " },
                "Backlog",
                format!("{}\u{0}backlog", x.caminho),
            )];
            for s in p.sprints.iter().filter(|s| s.estado != anotadinho_core::sprint::EstadoSprint::Encerrada) {
                itens.push(
                    crate::componentes::Item::novo(
                        if x.sprint == Some(s.numero) { "●" } else { " " },
                        format!("{} · {}", s.nome, s.estado.label().to_lowercase()),
                        format!("{}\u{0}{}", x.caminho, s.numero),
                    ),
                );
            }
            e.modal = Some(Modal::Escolha {
                titulo: format!("Sprint de {:03} {}", x.numero, x.titulo),
                lista: crate::componentes::Lista::menu(itens),
                acao: super::modais::AcaoDaEscolha::SprintDaTarefa,
            });
            return true;
        }
        "v" => {
            let Some(x) = sel else { return false };
            if let Some(m) = menu_de_detalhes(e, &x.caminho) {
                e.modal = Some(m);
            }
            return true;
        }
        "S" => {
            let m = menu_de_sprints(p);
            e.modal = Some(m);
            return true;
        }
        "c" => Pedido::AbrirPagina(projeto::caminho_da_conversa_geral(&slug)),
        // A aba Execuções da janela (ciclo 501): só as deste projeto.
        "x" => Pedido::ListarExecucoesDoProjeto { slug, titulo: p.projeto.titulo.clone() },
        "a" => Pedido::AbrirPagina(projeto::caminho_da_arquitetura(&slug)),
        "p" => Pedido::GravarConfigDoProjeto { slug, config: projeto::ConfigProjeto { pausado: !config.pausado, ..config } },
        "n" => {
            e.modal = Some(Modal::Entrada {
                titulo: "Título da tarefa nova".into(),
                campo: crate::componentes::Campo::default(),
                acao: super::modais::AcaoDaEntrada::NovaTarefa(slug),
            });
            return true;
        }
        // O repositório e o que confere o trabalho nele (ciclo 519): um
        // formulário só, porque a verificação, o branch e o commit não têm
        // sentido sem o repositório — e o `o` era onde a pessoa já ia.
        "o" => {
            super::modais::abrir_config_do_projeto(e, &slug, &config);
            return true;
        }
        // A revisão do código (ciclo 519): o que a tarefa mudou desde a
        // base. Maiúsculo porque `d` já é detalhar com o agente.
        "D" => match sel {
            Some(s) => Pedido::MudancasDaTarefa(s.caminho),
            None => return false,
        },
        _ => return false,
    };
    e.pedidos.push(pedido);
    true
}

fn tecla_nas_tarefas(e: &mut Estado, tecla: &str) -> bool {
    let Some(t) = e.especial.as_mut() else { return false };
    let Some(Dados::Tarefas(lista)) = &t.dados else { return false };
    match tecla {
        // `s` gira a ordem, como clicar no cabeçalho da coluna.
        "s" => {
            t.chip = (t.chip + 1) % 3;
            t.selecionado = 0;
        }
        "Enter" => {
            if let Some(path) = tarefas_ordenadas(lista, t.chip).get(t.selecionado).map(|x| x.path.clone()) {
                e.pedidos.push(Pedido::AbrirPagina(path));
            }
        }
        _ => return false,
    }
    true
}

/// As tarefas na ordem escolhida: título, status ou prioridade.
fn tarefas_ordenadas(lista: &[Tarefa], ordem: usize) -> Vec<&Tarefa> {
    let mut v: Vec<&Tarefa> = lista.iter().collect();
    match ordem {
        1 => v.sort_by(|a, b| a.status.cmp(&b.status)),
        2 => v.sort_by(|a, b| a.prioridade.cmp(&b.prioridade)),
        _ => v.sort_by(|a, b| a.titulo.cmp(&b.titulo)),
    }
    v
}

fn tecla_nos_assets(e: &mut Estado, tecla: &str, d_antes: bool) -> bool {
    let Some(t) = e.especial.as_mut() else { return false };
    let Some(Dados::Assets(assets)) = &t.dados else { return false };
    let Some(a) = assets.get(t.selecionado) else { return false };
    match tecla {
        "d" if !d_antes => t.d_pendente = true,
        "x" | "Delete" | "d" => {
            e.modal = Some(Modal::Confirmar {
                titulo: "Excluir asset".into(),
                mensagem: format!("Excluir \"{}\"? Isso não pode ser desfeito.", nome_do_arquivo(&a.path)),
                acao: Pedido::ExcluirAsset(a.path.clone()),
            });
        }
        _ => return false,
    }
    true
}

fn tecla_nas_propostas(e: &mut Estado, tecla: &str) -> bool {
    let Some(t) = e.especial.as_mut() else { return false };
    let Some(Dados::Propostas(lista)) = &t.dados else { return false };
    let Some(na_tela) = lista.get(t.selecionado).cloned() else { return false };
    let p = na_tela.proposta.clone();
    let diff = p.diff(&na_tela.atual);
    let trechos = anotadinho_core::diff::trechos(&diff);
    let escolhidos: Vec<bool> = (0..trechos.len()).map(|i| !t.fora.contains(&format!("{}#{i}", p.id))).collect();
    let aceitos = escolhidos.iter().filter(|x| **x).count();
    match tecla {
        // Andar pelos trechos e tirar/pôr um deles (ciclo 404).
        "l" | "ArrowRight" | "Tab" => t.trecho = (t.trecho + 1).min(trechos.len().saturating_sub(1)),
        "h" | "ArrowLeft" => t.trecho = t.trecho.saturating_sub(1),
        " " | "x" if !trechos.is_empty() => {
            let chave = format!("{}#{}", p.id, t.trecho.min(trechos.len() - 1));
            if !t.fora.remove(&chave) {
                t.fora.insert(chave);
            }
        }
        // Marcar pra agir em lote (ciclo 409): revisar uma por uma e
        // decidir todas de uma vez é o caminho de quem acumulou fila.
        "m" => {
            if !t.marcadas.remove(&p.id) {
                t.marcadas.insert(p.id.clone());
            }
            let n = t.marcadas.len();
            e.aviso = Some(if n == 0 { "nenhuma marcada".into() } else { format!("{n} marcada(s)") });
        }
        "M" => {
            if t.marcadas.len() == lista.len() {
                t.marcadas.clear();
                e.aviso = Some("desmarquei todas".into());
            } else {
                t.marcadas = lista.iter().map(|x| x.proposta.id.clone()).collect();
                e.aviso = Some(format!("{} marcada(s)", t.marcadas.len()));
            }
        }
        // Com marcadas, `a` e `r` valem pra elas — e só inteiras: um
        // lote não é lugar de escolher trecho.
        // Proposta de lote (ciclo 420): a decisão é do lote inteiro —
        // aplicar três de quatro deixa o vault num estado que ninguém
        // propôs.
        "a" | "Enter" if p.lote.is_some() && t.marcadas.is_empty() => {
            let lote = p.lote.clone().unwrap_or_default();
            let alvos: Vec<String> = lista
                .iter()
                .filter(|x| x.proposta.lote.as_deref() == Some(lote.as_str()))
                .map(|x| x.proposta.alvo.clone())
                .collect();
            e.modal = Some(Modal::Confirmar {
                titulo: format!("Aplicar o lote {lote}"),
                mensagem: format!("Gravar as {} página(s) juntas: {}?", alvos.len(), alvos.join(", ")),
                acao: Pedido::DecidirLote { lote, aplicar: true, motivo: String::new() },
            });
        }
        "r" if p.lote.is_some() && t.marcadas.is_empty() => {
            let lote = p.lote.clone().unwrap_or_default();
            e.modal = Some(Modal::Entrada {
                titulo: format!("Recusar o lote {lote} — por quê?"),
                campo: crate::componentes::Campo::default(),
                acao: super::modais::AcaoDaEntrada::MotivoDaRecusaDoLote(lote),
            });
        }
        "a" | "Enter" if !t.marcadas.is_empty() => {
            let ids: Vec<String> = lista
                .iter()
                .map(|x| x.proposta.id.clone())
                .filter(|id| t.marcadas.contains(id))
                .collect();
            let alvos: Vec<String> = lista
                .iter()
                .filter(|x| t.marcadas.contains(&x.proposta.id))
                .map(|x| x.proposta.alvo.clone())
                .collect();
            e.modal = Some(Modal::Confirmar {
                titulo: format!("Aplicar {} proposta(s)", ids.len()),
                mensagem: format!("Gravar inteiras: {}?", alvos.join(", ")),
                acao: Pedido::DecidirVarias { ids, aplicar: true, motivo: String::new() },
            });
        }
        "r" if !t.marcadas.is_empty() => {
            let ids: Vec<String> = lista
                .iter()
                .map(|x| x.proposta.id.clone())
                .filter(|id| t.marcadas.contains(id))
                .collect();
            e.modal = Some(Modal::Entrada {
                titulo: format!("Recusar {} proposta(s) — por quê?", ids.len()),
                campo: crate::componentes::Campo::default(),
                acao: super::modais::AcaoDaEntrada::MotivoDaRecusaVarias(ids),
            });
        }
        "A" if !trechos.is_empty() => {
            let ids: Vec<String> = lista.iter().map(|x| x.proposta.id.clone()).collect();
            t.fora.retain(|c| !ids.iter().any(|id| c.starts_with(&format!("{id}#"))));
            e.aviso = Some("todos os trechos de volta".into());
        }
        "v" => {
            if !t.visualizando.remove(&p.id) {
                t.visualizando.insert(p.id.clone());
            }
            t.deslocamento = 0;
        }
        "a" | "Enter" if aceitos == 0 && !trechos.is_empty() => {
            e.aviso = Some("nenhum trecho escolhido: espaço põe de volta".into());
        }
        "a" | "Enter" => {
            let parcial = aceitos < trechos.len();
            let acao = if parcial {
                Pedido::AplicarPropostaParcial {
                    id: p.id.clone(),
                    conteudo: anotadinho_core::diff::aplicar_trechos(&diff, &trechos, &escolhidos),
                    aceitos,
                    de: trechos.len(),
                }
            } else {
                Pedido::DecidirProposta { id: p.id.clone(), aplicar: true, motivo: String::new() }
            };
            e.modal = Some(Modal::Confirmar {
                titulo: if parcial { "Aplicar os trechos escolhidos".into() } else { "Aplicar proposta".to_string() },
                mensagem: if parcial {
                    format!("Gravar {} com {aceitos} de {} trecho(s) da proposta de {}?", p.alvo, trechos.len(), p.autor)
                } else {
                    format!(
                        "{} {} com o conteúdo proposto por {}?",
                        if p.operacao == Operacao::Criar { "Criar" } else { "Substituir" },
                        p.alvo,
                        p.autor
                    )
                },
                acao,
            });
        }
        // Editar antes de aplicar (ciclo 411): a revisão que quase
        // aceita, mas quer trocar uma frase, não precisa mais recusar e
        // pedir de novo.
        "e" => {
            super::modais::editar_proposta(e, &p.id, &p.alvo, &p.conteudo);
        }
        // Recusar pede o motivo (ciclo 404): ele entra no registro.
        "r" => {
            e.modal = Some(Modal::Entrada {
                titulo: format!("Recusar {} — por quê? (Enter sem texto recusa sem motivo)", p.alvo),
                campo: crate::componentes::Campo::default(),
                acao: super::modais::AcaoDaEntrada::MotivoDaRecusa(p.id.clone()),
            });
        }
        _ => return false,
    }
    true
}

// ---------------------------------------------------------------------
// Desenho
// ---------------------------------------------------------------------

/// Desenha a tela no painel de conteúdo.
pub fn desenhar(f: &mut Frame, e: &Estado, area: Rect) {
    let Some(t) = &e.especial else { return };
    let tema = &e.tema;
    let no_foco = e.foco == Foco::Conteudo;
    let dica = match t.tipo {
        TipoEspecial::Tags => " j k tag · h l página · Enter abre · R recarrega ".to_string(),
        TipoEspecial::Assets => " j k · x exclui · R recarrega ".to_string(),
        TipoEspecial::Propostas => " j k proposta · h l trecho · espaço tira · a aplica · r recusa · v visualização ".to_string(),
        TipoEspecial::Kanban => " h l coluna · j k cartão ".to_string(),
        TipoEspecial::Tarefas => " j k · Enter abre · s ordena ".to_string(),
        TipoEspecial::Grafo => " j k página · h l conexão · Enter abre ".to_string(),
        TipoEspecial::Projeto => {
            // `s m S` juntos (ciclo 501): com o `x`, o "? atalhos" do fim
            // já não cabia em 140 colunas — e ele é quem leva ao resto.
            // Desde o 514 o rodapé se ajusta à largura: num terminal de 80
            // colunas ele era cortado no meio, e o "? atalhos" sumia.
            let faixa = faixa_das_transicoes(t);
            let faixa = faixa.trim().trim_end_matches('·').trim().to_string();
            let mut itens: Vec<&str> = vec!["h j k l"];
            if !faixa.is_empty() {
                itens.push(&faixa);
            }
            itens.extend(["Enter", "v detalhes", "D mudanças", "n nova", "s m S sprints", "c conversa", "x execuções", "? atalhos"]);
            let aviso = e.aviso.as_ref().or(t.erro.as_ref()).map_or(0, |a| a.chars().count() + 3);
            dica_que_cabe(&itens, (area.width as usize).saturating_sub(2 + aviso))
        }
    };
    let mut borda = Block::default()
        .borders(Borders::ALL)
        .border_style(if no_foco { tema.estilo(Realce::BordaFoco) } else { tema.estilo(Realce::Borda) })
        .style(tema.estilo(Realce::Fundo))
        .title_bottom(Line::from(Span::styled(dica, tema.estilo(Realce::Dica))));
    if let Some(aviso) = e.aviso.as_ref().or(t.erro.as_ref()) {
        borda = borda.title_bottom(Line::from(Span::styled(format!(" {aviso} "), tema.estilo(Realce::BadgeAtencao))).right_aligned());
    }
    let dentro = borda.inner(area);
    f.render_widget(borda, area);
    let w = dentro.width as usize;
    if w < 20 || dentro.height < 4 {
        return;
    }
    let titulo = e.paginas.get(e.pagina).map(|p| p.title.clone()).unwrap_or_default();
    let (linhas, faixas) = linhas_da_tela(t, &titulo, tema, w, no_foco);
    let altura = dentro.height as usize;
    if let Some(&(inicio, fim)) = faixas.get(t.selecionado) {
        t.vista.set((altura, inicio, fim));
    }
    let topo = match faixas.get(t.selecionado) {
        Some(&(_, fim)) if fim <= altura => 0,
        Some(&(inicio, fim)) => (inicio.saturating_sub(1) + t.deslocamento).min(fim.saturating_sub(1)),
        None => 0,
    }
    .min(linhas.len().saturating_sub(altura));
    t.origem.set((dentro.x, dentro.y, topo));
    let visiveis: Vec<Line<'static>> = linhas.into_iter().skip(topo).take(altura).collect();
    f.render_widget(Paragraph::new(visiveis), dentro);
}

/// Um clique no quadro do projeto (ciclo 514), como na janela: o cartão
/// fora da seleção fica selecionado; o já selecionado abre a tarefa.
/// `false` é "não caiu num cartão".
pub fn clicar(e: &mut Estado, coluna: u16, linha: u16) -> bool {
    let Some(t) = e.especial.as_mut() else { return false };
    if t.tipo != TipoEspecial::Projeto {
        return false;
    }
    let (x0, y0, topo) = t.origem.get();
    let (Some(dx), Some(dy)) = (coluna.checked_sub(x0), linha.checked_sub(y0)) else { return false };
    let (dx, lin) = (dx as usize, dy as usize + topo);
    let alvo = t.cartoes.borrow().iter().find(|(l, a, b, _)| *l == lin && dx >= *a && dx < *b).map(|c| c.3);
    let Some(i) = alvo else { return false };
    e.foco = Foco::Conteudo;
    if t.selecionado == i {
        tecla(e, "Enter");
    } else {
        t.selecionado = i;
        t.deslocamento = 0;
    }
    true
}

/// Do quanto a faixa da tarefa selecionada cabe numa linha só (514): o
/// título mais as quatro transições da bloqueada.
const LARGURA_DA_FAIXA_NUMA_LINHA: usize = 100;

/// Um rodapé de teclas na largura dada (ciclo 514): tira do fim pro
/// começo o que não cabe, mas o ÚLTIMO item (o "? atalhos", que leva ao
/// resto) fica sempre.
pub fn dica_que_cabe(itens: &[&str], largura: usize) -> String {
    let montar = |v: &[&str]| format!(" {} ", v.join(" · "));
    let mut v: Vec<&str> = itens.to_vec();
    while v.len() > 2 && montar(&v).chars().count() > largura {
        v.remove(v.len() - 2);
    }
    montar(&v)
}

/// Os pedaços numa linha de `w`, cortando com `…` o que passa (514): sem
/// a marca, o pedaço cortado parecia inteiro.
pub(super) fn caber(spans: Vec<Span<'static>>, w: usize) -> Line<'static> {
    let mut usado = 0usize;
    let mut cortada: Vec<Span<'static>> = Vec::new();
    for sp in spans {
        let n = sp.content.chars().count();
        if usado + n > w {
            cortada.push(Span::styled(com_reticencias(&sp.content, w.saturating_sub(usado)), sp.style));
            break;
        }
        usado += n;
        cortada.push(sp);
    }
    Line::from(cortada)
}

/// `s` cortado em `n` caracteres, com `…` quando cortou.
pub(super) fn com_reticencias(s: &str, n: usize) -> String {
    if s.chars().count() <= n {
        return s.to_string();
    }
    let mut c: String = s.chars().take(n.saturating_sub(1)).collect();
    c.push('…');
    c
}

/// `s` quebrado em linhas de até `n` caracteres, nas palavras, com
/// `recuo` na frente das continuações.
pub(super) fn quebrar(s: &str, n: usize, recuo: &str) -> Vec<String> {
    let n = n.max(10);
    let mut fora: Vec<String> = Vec::new();
    let mut atual = String::new();
    for palavra in s.split(' ') {
        let cabe = atual.chars().count() + palavra.chars().count() + usize::from(!atual.is_empty()) <= n;
        if !cabe && !atual.is_empty() {
            fora.push(std::mem::take(&mut atual));
            atual.push_str(recuo);
        }
        if !atual.is_empty() && !atual.ends_with(' ') {
            atual.push(' ');
        }
        atual.push_str(palavra);
    }
    if !atual.trim().is_empty() {
        fora.push(atual);
    }
    fora
}

/// Os números que movem a tarefa selecionada, pro rodapé (ciclo 501):
/// " 1-4 etapa ·" na bloqueada, " 1 etapa ·" na executando, nada sem
/// tarefa ou sem transição. O "1-3" fixo mentia em metade das etapas — e
/// é justamente na bloqueada, a de 4, que se procura a saída.
fn faixa_das_transicoes(t: &TelaEspecial) -> String {
    let Some(Dados::Projeto(p)) = &t.dados else { return String::new() };
    let n = p
        .na_ordem()
        .get(t.selecionado)
        .map_or(0, |x| x.etapa.proximas_para(anotadinho_core::projeto::Quem::Humano).len());
    match n {
        0 => String::new(),
        1 => " 1 etapa ·".into(),
        n => format!(" 1-{n} etapa ·"),
    }
}

/// Um passo da roda do mouse numa tela especial (ciclo 454): rola o item
/// selecionado enquanto ele tiver o que mostrar, e depois passa pro
/// vizinho — uma proposta longa se lê inteira antes de a roda pular pra
/// seguinte.
pub fn rolar(e: &mut Estado, desce: bool) {
    const PASSO: usize = 3;
    let Some(t) = e.especial.as_mut() else { return };
    let (altura, inicio, fim) = t.vista.get();
    // A mesma conta do `desenhar`: item que cabe começa no topo e não
    // rola; o que não cabe rola até a última linha dele tocar o pé.
    let base = inicio.saturating_sub(1);
    let maximo = if fim <= altura { 0 } else { fim.saturating_sub(altura + base) };
    if desce && t.deslocamento < maximo {
        t.deslocamento = (t.deslocamento + PASSO).min(maximo);
    } else if !desce && t.deslocamento > 0 {
        t.deslocamento = t.deslocamento.saturating_sub(PASSO);
    } else {
        tecla(e, if desce { "j" } else { "k" });
    }
}

/// As linhas da tela e, pra cada item, a faixa de linhas `[inicio, fim)`
/// que ele ocupa — a rolagem segue o item selecionado.
pub fn linhas_da_tela(t: &TelaEspecial, pagina: &str, tema: &Tema, w: usize, no_foco: bool) -> (Vec<Line<'static>>, Vec<(usize, usize)>) {
    let texto = Style::default().fg(tema.var("text-primary"));
    let apagado = Style::default().fg(tema.var("text-muted"));
    let mut fora: Vec<Line<'static>> = Vec::new();
    // O cabeçalho da página tipada (ciclo 360), como o `TypedPageHeader`
    // da janela: o título dela e "Propriedades" (`=`). A revisão de
    // propostas não tem, lá também não.
    // No projeto, o título dele: o arquivo de TODO projeto é
    // `projeto.md`, e o cabeçalho diria "projeto" em todos (ciclo 461).
    let pagina = match &t.dados {
        Some(Dados::Projeto(p)) => p.projeto.titulo.as_str(),
        _ => pagina,
    };
    if t.tipo != TipoEspecial::Propostas && !pagina.is_empty() {
        let esquerda = format!(" {pagina}");
        let direita = "✲ Propriedades  = ";
        fora.push(Line::from(vec![
            Span::styled(esquerda.clone(), Style::default().fg(tema.var("accent-blue")).add_modifier(Modifier::BOLD)),
            Span::raw(" ".repeat(w.saturating_sub(esquerda.chars().count() + direita.chars().count()))),
            Span::styled(direita, apagado),
        ]));
        fora.push(Line::from(Span::styled("─".repeat(w), Style::default().fg(tema.var("border")))));
    }
    let mut faixas = Vec::new();
    let (titulo, direita) = match (&t.tipo, &t.dados) {
        (TipoEspecial::Tags, _) => ("Tags", String::new()),
        (TipoEspecial::Assets, _) => ("Assets", String::new()),
        (TipoEspecial::Propostas, Some(Dados::Propostas(p))) => ("Propostas do agente", format!("{} pendente(s) ", p.len())),
        (TipoEspecial::Propostas, _) => ("Propostas do agente", String::new()),
        (TipoEspecial::Kanban, _) => ("Kanban", String::new()),
        (TipoEspecial::Tarefas, Some(Dados::Tarefas(l))) => ("Tarefas", format!("{} ", l.len())),
        (TipoEspecial::Tarefas, _) => ("Tarefas", String::new()),
        (TipoEspecial::Grafo, Some(Dados::Grafo(g))) => (
            "Grafo de conexões",
            format!("{} páginas · {} ligações ", g.len(), g.iter().map(|n| n.2.len()).sum::<usize>() / 2),
        ),
        (TipoEspecial::Grafo, _) => ("Grafo de conexões", String::new()),
        (TipoEspecial::Projeto, Some(Dados::Projeto(p))) => ("Projeto", format!("{} tarefa(s) ", p.tarefas.len())),
        (TipoEspecial::Projeto, _) => ("Projeto", String::new()),
    };
    let esquerda = format!(" {titulo}");
    fora.push(Line::from(vec![
        Span::styled(esquerda.clone(), texto.add_modifier(Modifier::BOLD)),
        Span::raw(" ".repeat(w.saturating_sub(esquerda.chars().count() + direita.chars().count()))),
        Span::styled(direita, apagado),
    ]));
    let Some(dados) = &t.dados else {
        fora.push(Line::default());
        fora.push(Line::from(Span::styled(" Carregando...", apagado)));
        return (fora, faixas);
    };
    match dados {
        Dados::Tags(tags) => {
            fora.push(Line::default());
            if tags.is_empty() {
                fora.extend(paragrafo(
                    "Nenhuma tag encontrada. Adicione tags em cards de kanban ou eventos de calendário.",
                    apagado,
                    w,
                ));
            }
            let nomes: Vec<String> = tags.iter().map(|(n, _)| n.clone()).collect();
            for (i, (tag, paginas)) in tags.iter().enumerate() {
                let sel = no_foco && i == t.selecionado;
                let inicio = fora.len();
                fora.extend(grupo_de_tag(tema, &nomes, tag, paginas, sel.then_some(t.chip), i == t.selecionado, w));
                faixas.push((inicio, fora.len()));
            }
        }
        Dados::Assets(assets) => {
            let total: u64 = assets.iter().map(|a| a.tamanho).sum();
            let nao_usados = assets.iter().filter(|a| !a.usado).count();
            fora.push(Line::from(Span::styled(
                format!(" {} arquivos · {} · {} não referenciados", assets.len(), tamanho_legivel(total), nao_usados),
                apagado,
            )));
            fora.push(Line::default());
            if assets.is_empty() {
                fora.push(Line::from(Span::styled(" Nenhum arquivo em assets/ ainda.", apagado)));
            } else {
                let antes = fora.len();
                fora.extend(tabela_de_assets(t, tema, assets, w, no_foco, antes, &mut faixas));
            }
        }
        Dados::Grafo(nos) => {
            fora.push(Line::default());
            if nos.iter().all(|n| n.2.is_empty()) {
                fora.extend(paragrafo("Nenhuma conexão ainda. Ligue páginas com [[Título]] e elas aparecem aqui.", apagado, w));
            }
            for (i, (_, titulo, vizinhos)) in nos.iter().enumerate() {
                let sel = no_foco && i == t.selecionado;
                let inicio = fora.len();
                fora.extend(no_do_grafo(tema, titulo, vizinhos, sel.then_some(t.chip), i == t.selecionado, w));
                faixas.push((inicio, fora.len()));
            }
        }
        Dados::Kanban(colunas) => {
            fora.push(Line::default());
            fora.extend(quadro_kanban(t, tema, colunas, w, no_foco));
        }
        Dados::Projeto(p) => {
            let antes = fora.len();
            fora.extend(tela_do_projeto(t, tema, p, w, no_foco, antes, &mut faixas));
        }
        Dados::Tarefas(lista) => {
            fora.push(Line::default());
            if lista.is_empty() {
                fora.extend(paragrafo("Nenhuma tarefa encontrada. Use 'status::' e 'priority::' nas páginas.", apagado, w));
            } else {
                let antes = fora.len();
                fora.extend(tabela_de_tarefas(t, tema, lista, w, no_foco, antes, &mut faixas));
            }
        }
        Dados::Propostas(lista) => {
            fora.push(Line::from(Span::styled("─".repeat(w), Style::default().fg(tema.var("border")))));
            if lista.is_empty() {
                fora.extend(paragrafo(
                    "Nada pendente. O agente grava aqui em vez de escrever no vault; o que ele propuser aparece nesta tela pra você aprovar.",
                    apagado,
                    w,
                ));
            }
            for (i, p) in lista.iter().enumerate() {
                let inicio = fora.len();
                let visualizar = t.visualizando.contains(&p.proposta.id);
                let cursor_do_trecho = (i == t.selecionado && no_foco).then_some(t.trecho);
                fora.extend(cartao_da_proposta(tema, p, visualizar, i == t.selecionado, no_foco, w, cursor_do_trecho, &t.fora, t.marcadas.contains(&p.proposta.id), t.marcadas.len()));
                faixas.push((inicio, fora.len()));
            }
        }
    }
    (fora, faixas)
}

fn paragrafo(texto: &str, estilo: Style, w: usize) -> Vec<Line<'static>> {
    super::quebrar_texto(Line::from(Span::styled(format!(" {texto}"), estilo)), w.saturating_sub(1), 1)
}

/// Uma caixa com contorno arredondado em volta de `miolo`, com fundo de
/// superfície — o `.tags-page__group` e o `.propostas__item`.
fn caixa(tema: &Tema, miolo: Vec<Line<'static>>, w: usize, cor_da_borda: Color) -> Vec<Line<'static>> {
    let fundo = tema.var("bg-surface");
    let borda = Style::default().fg(cor_da_borda).bg(fundo);
    let dentro = w.saturating_sub(4);
    let mut fora = vec![Line::from(Span::styled(format!("╭{}╮", "─".repeat(w.saturating_sub(2))), borda))];
    for l in miolo {
        let mut usado = 0;
        let mut spans = vec![Span::styled("│ ", borda)];
        for s in l.spans {
            let resto = dentro.saturating_sub(usado);
            if resto == 0 {
                break;
            }
            let conteudo: String = s.content.chars().take(resto).collect();
            usado += conteudo.chars().count();
            let estilo = if s.style.bg.is_none() { s.style.bg(fundo) } else { s.style };
            spans.push(Span::styled(conteudo, estilo));
        }
        spans.push(Span::styled(" ".repeat(dentro.saturating_sub(usado)), Style::default().bg(fundo)));
        spans.push(Span::styled(" │", borda));
        fora.push(Line::from(spans));
    }
    fora.push(Line::from(Span::styled(format!("╰{}╯", "─".repeat(w.saturating_sub(2))), borda)));
    fora
}

fn cor_da_borda(tema: &Tema, selecionado: bool, no_foco: bool) -> Color {
    match (selecionado, no_foco) {
        (true, true) => tema.var("accent-blue"),
        (true, false) => misturar(tema.var("accent-blue"), tema.var("bg-base"), 0.45),
        _ => tema.var("border"),
    }
}

/// Pílulas quebrando na largura; `marcada` ganha o estilo de cursor.
fn pilulas(itens: Vec<(String, Style)>, largura: usize) -> Vec<Line<'static>> {
    let mut linhas: Vec<Line<'static>> = Vec::new();
    let mut atual: Vec<Span<'static>> = Vec::new();
    let mut usado = 0;
    for (rotulo, estilo) in itens {
        let n = rotulo.chars().count() + 2;
        if usado > 0 && usado + 1 + n > largura {
            linhas.push(Line::from(std::mem::take(&mut atual)));
            usado = 0;
        }
        if usado > 0 {
            atual.push(Span::raw(" "));
            usado += 1;
        }
        atual.push(Span::styled(format!(" {rotulo} "), estilo));
        usado += n;
    }
    if !atual.is_empty() {
        linhas.push(Line::from(atual));
    }
    linhas
}

fn grupo_de_tag(
    tema: &Tema,
    nomes: &[String],
    tag: &str,
    paginas: &[(String, String)],
    chip: Option<usize>,
    selecionado: bool,
    w: usize,
) -> Vec<Line<'static>> {
    let classe = anotadinho_core::embed::badge_class(nomes, tag);
    let papel = super::papel_do_badge(classe.trim_start_matches("badge")).unwrap_or(Realce::BadgeInfo);
    let mut miolo = vec![Line::from(vec![
        Span::styled(format!(" {tag} "), tema.pilula(papel)),
        Span::raw(" "),
        Span::styled(paginas.len().to_string(), Style::default().fg(tema.var("text-muted"))),
    ])];
    let chip_normal = Style::default().bg(tema.var("bg-elevated")).fg(tema.var("text-primary"));
    miolo.extend(pilulas(
        paginas
            .iter()
            .enumerate()
            .map(|(i, (_, titulo))| {
                (titulo.clone(), if chip == Some(i) { tema.estilo(Realce::Cursor) } else { chip_normal })
            })
            .collect(),
        w.saturating_sub(4),
    ));
    caixa(tema, miolo, w, cor_da_borda(tema, selecionado, chip.is_some()))
}

fn tabela_de_assets(
    t: &TelaEspecial,
    tema: &Tema,
    assets: &[Asset],
    w: usize,
    no_foco: bool,
    antes: usize,
    faixas: &mut Vec<(usize, usize)>,
) -> Vec<Line<'static>> {
    let apagado = Style::default().fg(tema.var("text-muted"));
    let texto = Style::default().fg(tema.var("text-primary"));
    // Tamanho, uso e o botão têm largura fixa; o arquivo leva o resto.
    let (col_tam, col_uso, col_botao) = (10, 12, 9);
    let col_arq = w.saturating_sub(col_tam + col_uso + col_botao + 1).max(8);
    let celula = |s: &str, n: usize| -> String {
        let mut c: String = s.chars().take(n.saturating_sub(1)).collect();
        let falta = n.saturating_sub(c.chars().count());
        c.push_str(&" ".repeat(falta));
        c
    };
    let mut fora = vec![
        Line::from(vec![
            Span::styled(format!(" {}", celula("Arquivo", col_arq)), apagado.add_modifier(Modifier::BOLD)),
            Span::styled(celula("Tamanho", col_tam), apagado.add_modifier(Modifier::BOLD)),
            Span::styled(celula("Uso", col_uso), apagado.add_modifier(Modifier::BOLD)),
        ]),
        Line::from(Span::styled("─".repeat(w), Style::default().fg(tema.var("border")))),
    ];
    // As faixas contam do começo da tela.
    let base = antes + fora.len();
    for (i, a) in assets.iter().enumerate() {
        let sel = i == t.selecionado;
        let fundo = if sel && no_foco { Some(tema.var("bg-elevated")) } else { None };
        let com = |s: Style| if let Some(f) = fundo { s.bg(f) } else { s };
        let (rotulo, papel) = if a.usado { ("usado", Realce::BadgeSucesso) } else { ("não usado", Realce::BadgeAtencao) };
        let marca = if sel && no_foco { "▌" } else { " " };
        let mut spans = vec![
            Span::styled(marca, com(Style::default().fg(tema.var("accent-blue")))),
            Span::styled(celula(&a.path, col_arq), com(texto)),
            Span::styled(celula(&tamanho_legivel(a.tamanho), col_tam), com(apagado)),
            Span::styled(format!(" {rotulo} "), tema.pilula(papel)),
            Span::styled(" ".repeat(col_uso.saturating_sub(rotulo.chars().count() + 2)), com(Style::default())),
        ];
        let botao = Style::default().fg(tema.var("error"));
        spans.push(Span::styled(
            if sel && no_foco { " Excluir x" } else { " Excluir  " },
            com(if sel && no_foco { botao.add_modifier(Modifier::BOLD) } else { botao }),
        ));
        faixas.push((base + i, base + i + 1));
        fora.push(Line::from(spans));
    }
    fora
}

fn cartao_da_proposta(
    tema: &Tema,
    p: &PropostaNaTela,
    visualizar: bool,
    selecionado: bool,
    no_foco: bool,
    w: usize,
    cursor_do_trecho: Option<usize>,
    fora_da_aplicacao: &BTreeSet<String>,
    // `marcada`: esta proposta entra no lote (ciclo 409); `em_lote`:
    // quantas marcadas na tela — com marcadas, os botões mudam.
    marcada: bool,
    em_lote: usize,
) -> Vec<Line<'static>> {
    let proposta = &p.proposta;
    let apagado = Style::default().fg(tema.var("text-muted"));
    let texto = Style::default().fg(tema.var("text-primary"));
    let dentro = w.saturating_sub(4);
    let (op, papel) = match proposta.operacao {
        Operacao::Criar => ("CRIAR", Realce::BadgeSucesso),
        Operacao::Substituir => ("SUBSTITUIR", Realce::BadgeAtencao),
        Operacao::Mover => ("MOVER", Realce::BadgeAtencao),
    };
    let esquerda = vec![
        Span::styled(if marcada { "◉ " } else { "  " }.to_string(), Style::default().fg(tema.var("accent-blue"))),
        Span::styled(format!(" {op} "), tema.pilula(papel)),
        // O lote na frente do alvo (ciclo 420): quem decide precisa ver
        // que aquela página não vem sozinha.
        Span::styled(
            proposta.lote.as_ref().map(|l| format!(" ⛓ {l} ")).unwrap_or_default(),
            Style::default().fg(tema.var("accent-purple")),
        ),
        Span::raw(" "),
        Span::styled(
            match &proposta.origem {
                // Mover é a única em que o alvo sozinho não conta a
                // história: de onde ela sai é metade da mudança.
                Some(de) if proposta.operacao == Operacao::Mover => format!("{de} → {}", proposta.alvo),
                _ => proposta.alvo.clone(),
            },
            Style::default().fg(tema.var("text-primary")).add_modifier(Modifier::BOLD),
        ),
        Span::raw("  "),
        Span::styled(format!("ϟ {}", proposta.autor), Style::default().fg(tema.var("accent-purple"))),
    ];
    let usado: usize = esquerda.iter().map(|s| s.content.chars().count()).sum();
    let mut topo = esquerda;
    topo.push(Span::raw(" ".repeat(dentro.saturating_sub(usado + proposta.quando.chars().count()))));
    topo.push(Span::styled(proposta.quando.clone(), apagado));
    let mut miolo = vec![Line::from(topo)];
    // O veredito do revisor (ciclo 436), antes do diff: é o que muda a
    // atenção com que se lê o resto.
    if let Some(r) = &proposta.revisao {
        use anotadinho_core::proposta::Veredito;
        let cor = match r.veredito {
            Veredito::Aprova => tema.var("success"),
            Veredito::Ressalva => tema.var("warning"),
            Veredito::Recusa => tema.var("error"),
        };
        miolo.push(Line::from(vec![
            Span::styled(format!(" revisor: {} ", r.veredito.rotulo()), Style::default().fg(cor).add_modifier(Modifier::BOLD)),
            Span::styled(format!("· {} · {}", r.agente, r.quando), apagado),
        ]));
        for l in super::quebrar_texto(Line::from(Span::styled(r.notas.clone(), apagado)), dentro, 1) {
            miolo.push(l);
        }
    }
    if !proposta.motivo.trim().is_empty() {
        miolo.extend(super::quebrar_texto(Line::from(Span::styled(proposta.motivo.clone(), texto)), dentro, 0));
    }
    let linhas = proposta.diff(&p.atual);
    let (removidas, adicionadas) = anotadinho_core::diff::contar(&linhas);
    let resumo = format!("{removidas} linha(s) removida(s) · {adicionadas} adicionada(s)");
    let modo = |rotulo: &str, atual: bool| {
        if atual {
            Span::styled(format!(" {rotulo} "), Style::default().bg(tema.var("bg-elevated")).fg(tema.var("text-primary")).add_modifier(Modifier::BOLD))
        } else {
            Span::styled(format!(" {rotulo} "), apagado)
        }
    };
    let modos = vec![modo("Diff", !visualizar), modo("Visualização", visualizar)];
    let largura_modos: usize = modos.iter().map(|s| s.content.chars().count()).sum();
    // Sem espaço pros dois na mesma linha, os modos descem (ciclo 453):
    // cortados, viravam "Visualizaç" — e o modo atual é justamente o que
    // diz o que a pessoa está olhando.
    if resumo.chars().count() + 1 + largura_modos <= dentro {
        let mut linha_modo = vec![Span::styled(resumo.clone(), apagado)];
        linha_modo.push(Span::raw(" ".repeat(dentro.saturating_sub(resumo.chars().count() + largura_modos))));
        linha_modo.extend(modos);
        miolo.push(Line::from(linha_modo));
    } else {
        miolo.extend(super::quebrar_texto(Line::from(Span::styled(resumo.clone(), apagado)), dentro, 0));
        miolo.push(Line::from(modos));
    }
    let trechos = anotadinho_core::diff::trechos(&linhas);
    let esta_fora = |k: usize| fora_da_aplicacao.contains(&format!("{}#{k}", proposta.id));
    if visualizar {
        // A página que SERÁ gravada (ciclo 453): com trechos tirados, sem
        // eles. Era o conteúdo inteiro, e "Aplicar 1 de 3" gravava uma
        // página que a Visualização não tinha mostrado.
        let escolhidos: Vec<bool> = (0..trechos.len()).map(|k| !esta_fora(k)).collect();
        let conteudo = if escolhidos.iter().all(|x| *x) {
            proposta.conteudo.clone()
        } else {
            anotadinho_core::diff::aplicar_trechos(&linhas, &trechos, &escolhidos)
        };
        let (_, corpo) = anotadinho_core::MarkdownCodec::split_frontmatter_text(&conteudo);
        miolo.extend(pagina_renderizada(corpo, tema, dentro));
    } else {
        let sai = Style::default().fg(tema.var("text-primary")).bg(misturar(tema.var("error"), tema.var("bg-surface"), 0.16));
        let entra = Style::default().fg(tema.var("text-primary")).bg(misturar(tema.var("success"), tema.var("bg-surface"), 0.16));
        // Cada trecho ganha cabeçalho: dá pra tirar um e aplicar o resto
        // (ciclo 404).
        // O realce fino (ciclo 410): numa troca de linha, a PALAVRA que
        // mudou fica mais forte que o resto. Sem isto, uma linha longa
        // em que mudou uma data pinta inteira, e a pessoa relê tudo pra
        // achar o quê.
        let mut par_de: std::collections::HashMap<usize, usize> = std::collections::HashMap::new();
        for t in &trechos {
            for (i, j) in anotadinho_core::diff::pares_do_trecho(&linhas, t) {
                par_de.insert(i, j);
                par_de.insert(j, i);
            }
        }
        let forte = |base: Style, cor: &str| base.bg(misturar(tema.var(cor), tema.var("bg-surface"), 0.42)).add_modifier(Modifier::BOLD);
        for (i, l) in linhas.iter().enumerate() {
            let k = trechos.iter().position(|t| i >= t.inicio && i < t.fim);
            if let Some(k) = k.filter(|k| trechos[*k].inicio == i) {
                let t = &trechos[k];
                let rotulo = format!(
                    " trecho {}/{} · −{} +{} {} ",
                    k + 1,
                    trechos.len(),
                    t.removidas,
                    t.adicionadas,
                    if esta_fora(k) { "· FORA (espaço põe)" } else { "· espaço tira" }
                );
                let estilo = match (cursor_do_trecho == Some(k), esta_fora(k)) {
                    (true, _) => tema.estilo(Realce::Cursor).add_modifier(Modifier::BOLD),
                    (false, true) => apagado.add_modifier(Modifier::DIM),
                    (false, false) => apagado,
                };
                miolo.push(Line::from(Span::styled(rotulo, estilo)));
            }
            let dentro_de_fora = k.is_some_and(esta_fora);
            let (marca, estilo) = match l {
                LinhaDiff::Igual { .. } => (" ", apagado),
                _ if dentro_de_fora => (if matches!(l, LinhaDiff::Removida { .. }) { "-" } else { "+" }, apagado.add_modifier(Modifier::DIM)),
                LinhaDiff::Removida { .. } => ("-", sai),
                LinhaDiff::Adicionada { .. } => ("+", entra),
            };
            // Os pedaços da linha, quando ela tem par parecido.
            let pedacos = par_de.get(&i).filter(|_| l.mudou() && !dentro_de_fora).and_then(|&outra| {
                let (a, b) = (linhas[i.min(outra)].texto(), linhas[i.max(outra)].texto());
                anotadinho_core::diff::diff_palavras(a, b)
                    .map(|(lado_a, lado_b)| if i < outra { lado_a } else { lado_b })
            });
            let mut spans = vec![Span::styled(marca.to_string(), estilo)];
            match pedacos {
                Some(pedacos) => {
                    let realcado = forte(estilo, if matches!(l, LinhaDiff::Removida { .. }) { "error" } else { "success" });
                    for pedaco in pedacos {
                        spans.push(Span::styled(pedaco.texto, if pedaco.mudou { realcado } else { estilo }));
                    }
                }
                None => spans.push(Span::styled(l.texto().to_string(), estilo)),
            }
            // A linha QUEBRA na largura do cartão (ciclo 453). Era cortada:
            // numa linha longa de markdown, o `-` e o `+` saíam idênticos,
            // porque o que mudou ficava depois da borda — e a pessoa
            // aprovava sem ter visto a mudança. A continuação ganha recuo
            // de uma coluna, no lugar do sinal, pra não parecer outra
            // linha do diff.
            let pintar = l.mudou() && !dentro_de_fora;
            for mut pedaco in super::quebrar_texto(Line::from(spans), dentro, 1) {
                if pintar {
                    // O recuo nasce sem estilo; numa linha que mudou, o
                    // fundo tem que seguir até a borda, senão a continuação
                    // parece outra linha.
                    for sp in pedaco.spans.iter_mut().filter(|sp| sp.style == Style::default()) {
                        sp.style = estilo;
                    }
                    let usado: usize = pedaco.spans.iter().map(|sp| sp.content.chars().count()).sum();
                    pedaco.spans.push(Span::styled(" ".repeat(dentro.saturating_sub(usado)), estilo));
                }
                miolo.push(pedaco);
            }
        }
    }
    miolo.push(Line::default());
    let primario = tema.estilo(Realce::Cursor).add_modifier(Modifier::BOLD);
    let fantasma = Style::default().fg(tema.var("text-primary")).bg(tema.var("bg-elevated"));
    let n_trechos = anotadinho_core::diff::trechos(&linhas).len();
    let de_fora = (0..n_trechos).filter(|k| fora_da_aplicacao.contains(&format!("{}#{k}", proposta.id))).count();
    let rotulo_aplicar = if de_fora > 0 {
        format!(" Aplicar {} de {n_trechos} a ", n_trechos - de_fora)
    } else {
        " Aplicar a ".to_string()
    };
    // Com propostas marcadas, `a`/`r` valem pro lote — o botão diz isso
    // em vez de mentir que age só nesta (ciclo 409).
    let (rotulo_aplicar, rotulo_recusar, dica) = if em_lote > 0 {
        (
            format!(" Aplicar {em_lote} marcada(s) a "),
            format!(" Recusar {em_lote} r "),
            " m marca/desmarca · M todas ".to_string(),
        )
    } else {
        match &proposta.lote {
            // No lote não há trecho a escolher: a decisão é do conjunto.
            Some(l) => (
                format!(" Aplicar o lote {l} a "),
                format!(" Recusar o lote r "),
                " a decisão vale pras páginas do lote ".to_string(),
            ),
            None => (
                rotulo_aplicar,
                " Recusar r ".to_string(),
                " Editar e · h l trecho · espaço tira/põe · m marca ".to_string(),
            ),
        }
    };
    // Os atalhos descem pra linha de baixo quando não cabem (ciclo 453):
    // cortados, perdiam justamente o fim — "espaço tira/põe", que é como
    // se escolhe o trecho.
    let botoes = rotulo_aplicar.chars().count() + rotulo_recusar.chars().count() + 2;
    if botoes + dica.chars().count() <= dentro {
        miolo.push(Line::from(vec![
            Span::styled(rotulo_aplicar, primario),
            Span::raw(" "),
            Span::styled(rotulo_recusar, fantasma),
            Span::raw(" "),
            Span::styled(dica, apagado),
        ]));
    } else {
        miolo.push(Line::from(vec![Span::styled(rotulo_aplicar, primario), Span::raw(" "), Span::styled(rotulo_recusar, fantasma)]));
        miolo.extend(super::quebrar_texto(Line::from(Span::styled(dica.trim().to_string(), apagado)), dentro, 0));
    }
    let mut fora = caixa(tema, miolo, w, cor_da_borda(tema, selecionado, no_foco));
    fora.push(Line::default());
    fora
}

/// As quatro colunas lado a lado, como `.kanban__board`.
fn quadro_kanban(t: &TelaEspecial, tema: &Tema, colunas: &[(String, String, Vec<String>)], w: usize, no_foco: bool) -> Vec<Line<'static>> {
    let n = colunas.len().max(1);
    let largura = (w.saturating_sub(n + 1) / n).max(8);
    let altura = colunas.iter().map(|c| c.2.len()).max().unwrap_or(0).max(1);
    let superficie = tema.var("bg-surface");
    let elevado = tema.var("bg-elevated");
    let texto = Style::default().fg(tema.var("text-primary"));
    let apagado = Style::default().fg(tema.var("text-muted"));
    let celula = |s: &str, n: usize| -> String {
        let mut c: String = s.chars().take(n).collect();
        c.push_str(&" ".repeat(n.saturating_sub(c.chars().count())));
        c
    };
    let mut linhas: Vec<Vec<Span<'static>>> = vec![vec![Span::raw(" ")]; altura * 2 + 1];
    for (ci, (_, rotulo, cartoes)) in colunas.iter().enumerate() {
        let cab = format!(" {rotulo} ");
        let conta = format!("{} ", cartoes.len());
        linhas[0].push(Span::styled(cab.clone(), texto.bg(superficie).add_modifier(Modifier::BOLD)));
        linhas[0].push(Span::styled(
            format!("{}{conta}", " ".repeat(largura.saturating_sub(cab.chars().count() + conta.chars().count()))),
            apagado.bg(superficie),
        ));
        for k in 0..altura {
            let (l1, l2) = (1 + 2 * k, 2 + 2 * k);
            match cartoes.get(k) {
                Some(titulo) => {
                    let aceso = no_foco && ci == t.chip && k == t.selecionado;
                    let estilo = if aceso { tema.estilo(Realce::Cursor) } else { texto.bg(elevado) };
                    linhas[l1].push(Span::styled(" ", Style::default().bg(superficie)));
                    linhas[l1].push(Span::styled(celula(&format!(" {titulo}"), largura.saturating_sub(2)), estilo));
                    linhas[l1].push(Span::styled(" ", Style::default().bg(superficie)));
                }
                None => linhas[l1].push(Span::styled(" ".repeat(largura), Style::default().bg(superficie))),
            }
            linhas[l2].push(Span::styled(" ".repeat(largura), Style::default().bg(superficie)));
        }
        for l in linhas.iter_mut() {
            l.push(Span::raw(" "));
        }
    }
    linhas.into_iter().map(Line::from).collect()
}

/// O prazo da verificação como se fala: "15 min", "90 s".
pub fn prazo_legivel(segundos: u64) -> String {
    if segundos >= 60 && segundos % 60 == 0 {
        format!("{} min", segundos / 60)
    } else {
        format!("{segundos} s")
    }
}

/// A linha da verificação no cabeçalho do projeto (ciclo 519): o que
/// decide se "concluída" vale. Sem comando, diz isso em cor de atenção:
/// é a diferença entre o teste ter passado e o agente ter dito que passou.
fn linha_da_verificacao(c: &anotadinho_core::projeto::ConfigProjeto, tema: &Tema) -> Vec<Span<'static>> {
    let apagado = Style::default().fg(tema.var("text-muted"));
    let texto = Style::default().fg(tema.var("text-primary"));
    let mut l = match c.verificar.as_deref().map(str::trim).filter(|v| !v.is_empty()) {
        Some(v) => vec![
            Span::styled(" verificação ", apagado),
            Span::styled(format!("`{v}`"), texto),
            Span::styled(format!(" · prazo {}", prazo_legivel(c.prazo_da_verificacao)), apagado),
        ],
        None => vec![
            Span::styled(" sem verificação", tema.estilo(Realce::BadgeAtencao)),
            // O `o` dito aqui, e não no rodapé: lá ele empurrava pra fora
            // as teclas que se usam todo dia.
            Span::styled(" — vale o que o agente disser · o configura", apagado),
        ],
    };
    if c.branch_por_tarefa {
        l.push(Span::styled(" · branch por tarefa", Style::default().fg(tema.var("accent-blue"))));
    }
    if c.commitar_ao_aceitar {
        l.push(Span::styled(" · commit ao aceitar", Style::default().fg(tema.var("accent-blue"))));
    }
    l
}

/// A linha dos papéis no cabeçalho do projeto (ciclo 525): quem executa
/// e quem revisa. Nada quando é tudo padrão e sem revisor — é o projeto de
/// sempre, e uma linha a mais empurraria o quadro sem dizer nada.
fn linha_dos_papeis(c: &anotadinho_core::projeto::ConfigProjeto, tema: &Tema) -> Option<Vec<Span<'static>>> {
    let apagado = Style::default().fg(tema.var("text-muted"));
    let texto = Style::default().fg(tema.var("text-primary"));
    let (executor, revisor) = (c.nome_do_executor(), c.nome_do_revisor());
    if executor.is_none() && revisor.is_none() {
        return None;
    }
    let mut l = vec![Span::styled(" executor ", apagado)];
    match executor {
        Some(n) => l.push(Span::styled(n.to_string(), texto)),
        None => l.push(Span::styled("o padrão", apagado)),
    }
    match revisor {
        Some(n) => {
            l.push(Span::styled(" · revisor ", apagado));
            l.push(Span::styled(n.to_string(), Style::default().fg(tema.var("accent-purple"))));
            l.push(Span::styled(format!(" (até {} rodadas)", c.rodadas_de_revisao.max(1)), apagado));
        }
        // Sem revisor o trabalho vai direto pra pessoa: dito, pra não
        // parecer que alguém revisa.
        None => l.push(Span::styled(" · sem revisor — vai direto pra você", apagado)),
    }
    Some(l)
}

/// O relato da última verificação: o miolo da seção **Verificação** da
/// página da tarefa (ciclo 517), sem o título. `None` quando ainda não
/// rodou nenhuma.
pub fn relato_da_verificacao(texto: &str) -> Option<String> {
    // O frontmatter fica de fora: um comentário `# …` do YAML passaria
    // por título pro `extract_section`.
    let corpo = texto
        .strip_prefix("---\n")
        .and_then(|r| r.find("\n---\n").map(|i| &r[i + 5..]))
        .unwrap_or(texto);
    let secao = anotadinho_core::links::extract_section(corpo, "Verificação")?;
    let miolo = secao.split_once('\n').map_or("", |(_, r)| r).trim();
    (!miolo.is_empty()).then(|| miolo.to_string())
}

/// O aviso de uma mudança de etapa que o `ipc` recusou (ciclo 519). Ir
/// pra feita com `commitar_ao_aceitar` falha quando o commit falha (um
/// hook, a identidade do git), e a tarefa fica onde estava — então o aviso
/// diz pra onde NÃO foi, e o porquê numa linha só: a do rodapé não quebra.
pub fn aviso_de_mover(destino: anotadinho_core::projeto::EtapaTarefa, erro: &str) -> String {
    let uma: Vec<&str> = erro.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
    format!("não foi pra {}: {}", destino.label().to_lowercase(), uma.join(" · "))
}

/// A tela do projeto (ciclo 461): cabeçalho com repositório, fila e
/// avisos; depois uma seção por etapa, na ordem do quadro. Lista, e não
/// colunas: oito colunas num terminal de 140 dariam ~16 caracteres por
/// cartão e cortariam todo título.
fn tela_do_projeto(
    t: &TelaEspecial,
    tema: &Tema,
    p: &ProjetoNaTela,
    w: usize,
    no_foco: bool,
    antes: usize,
    faixas: &mut Vec<(usize, usize)>,
) -> Vec<Line<'static>> {
    use anotadinho_core::projeto::{self, EtapaTarefa, Quem};
    let texto = Style::default().fg(tema.var("text-primary"));
    let apagado = Style::default().fg(tema.var("text-muted"));
    let destaque = Style::default().fg(tema.var("accent-blue"));
    let mut fora = Vec::new();
    // "repositório sem repositório" lia como erro de digitação (514).
    match p.config.repositorio.clone() {
        Some(repo) => fora.push(Line::from(vec![
            Span::styled(" repositório ", apagado),
            Span::styled(com_reticencias(&repo, w.saturating_sub(14)), texto),
        ])),
        None => fora.push(Line::from(vec![
            Span::styled(" repositório ", apagado),
            Span::styled("nenhum", tema.estilo(Realce::BadgeAtencao)),
            Span::styled(" · o escolhe", apagado),
        ])),
    }
    fora.push(caber(linha_da_verificacao(&p.config, tema), w));
    if let Some(l) = linha_dos_papeis(&p.config, tema) {
        fora.push(caber(l, w));
    }
    let executando = p.tarefas.iter().filter(|x| x.etapa == EtapaTarefa::Executando).count();
    let fila = if p.config.pausado { "pausada" } else { "ativa" };
    let mut linha_fila = vec![Span::styled(" fila ", apagado), Span::styled(fila, if p.config.pausado { tema.estilo(Realce::BadgeAtencao) } else { texto })];
    if executando > 0 {
        linha_fila.push(Span::styled(format!(" · {executando} executando"), destaque));
    }
    fora.push(Line::from(linha_fila));
    // A linha da sprint (ciclo 473): o que o quadro está mostrando.
    let mut linha_sprint = vec![Span::styled(" quadro ", apagado), Span::styled(p.filtro.rotulo(&p.sprints), destaque)];
    if p.filtro == anotadinho_core::sprint::Filtro::SprintAtiva {
        if let Some(a) = anotadinho_core::sprint::ativa(&p.sprints) {
            if !a.objetivo.is_empty() {
                linha_sprint.push(Span::styled(format!(" · {}", a.objetivo), apagado));
            }
            if let Some(f) = &a.fim {
                linha_sprint.push(Span::styled(format!(" · até {f}"), apagado));
            }
        }
    }
    linha_sprint.push(Span::styled(format!("  ({} de {} tarefas)", p.tarefas.len(), p.todas.len()), apagado));
    fora.push(caber(linha_sprint, w));
    // O aviso QUEBRA em vez de cortar (514): é o que diz por que a fila
    // não anda, e cortado em "sem repositório confi" não dizia.
    for a in &p.avisos {
        for l in quebrar(&format!("⚠ {a}"), w.saturating_sub(1), "  ").into_iter().map(|l| format!(" {l}")) {
            fora.push(Line::from(Span::styled(l, tema.estilo(Realce::BadgeAtencao))));
        }
    }
    // As dependências olham o projeto INTEIRO: a do backlog também segura.
    let indice = projeto::IndiceDeTarefas::novo(&p.todas);
    let ordem = p.na_ordem();
    let etapas = EtapaTarefa::all();
    let selecionada = ordem.get(t.selecionado).copied();

    // A linha da tarefa selecionada, FIXA sobre o quadro: é onde ficam as
    // transições numeradas — os botões do cartão na janela. Dentro do
    // cartão ela mudaria a altura de um só, e as linhas das colunas
    // deixariam de alinhar.
    fora.push(Line::default());
    match selecionada.filter(|_| no_foco) {
        Some(x) => {
            let destinos = x.etapa.proximas_para(Quem::Humano);
            let opcoes: Vec<String> = destinos.iter().enumerate().map(|(k, d)| format!("{} → {}", k + 1, d.label())).collect();
            let titulo = format!(" {:03} {}", x.numero, x.titulo);
            let transicoes = format!("   {}", opcoes.join("   "));
            // As transições são as teclas que movem a tarefa: numa linha
            // só quando cabem, senão na de baixo, inteiras (514). Cortadas
            // ao meio ("2 → D"), a pessoa não sabia pra onde ia o 2.
            //
            // A altura da faixa depende só da LARGURA, não da tarefa: se
            // mudasse com a seleção, o quadro pularia pra cima e pra baixo
            // a cada `l`. Larga, uma linha; estreita, o título e duas
            // linhas pras transições (a bloqueada tem quatro).
            if w >= LARGURA_DA_FAIXA_NUMA_LINHA {
                fora.push(Line::from(vec![
                    Span::styled(com_reticencias(&titulo, w.saturating_sub(transicoes.chars().count()).max(w / 3)), texto.add_modifier(Modifier::BOLD)),
                    Span::styled(transicoes, destaque),
                ]));
            } else {
                fora.push(Line::from(Span::styled(com_reticencias(&titulo, w), texto.add_modifier(Modifier::BOLD))));
                // Quebra por OPÇÃO, não por palavra: "2 → Detalhando" não
                // se parte, e o espaço entre elas continua o mesmo.
                let mut ls: Vec<String> = Vec::new();
                for o in &opcoes {
                    match ls.last_mut() {
                        Some(l) if l.chars().count() + 3 + o.chars().count() <= w => {
                            l.push_str("   ");
                            l.push_str(o);
                        }
                        _ => ls.push(format!("  {o}")),
                    }
                }
                ls.resize(2, String::new());
                for l in ls.into_iter().take(2) {
                    fora.push(Line::from(Span::styled(l, destaque)));
                }
            }
        }
        None => {
            fora.push(Line::from(Span::styled(" Tab entra no quadro", apagado)));
            if w < LARGURA_DA_FAIXA_NUMA_LINHA {
                fora.extend([Line::default(), Line::default()]);
            }
        }
    }

    // Quantas colunas cabem, e quais: a janela desliza pra o cursor ficar
    // dentro dela.
    let cabem = ((w + 1) / (LARGURA_MINIMA_DA_COLUNA + 1)).clamp(1, etapas.len());
    let largura = (w.saturating_sub(cabem + 1)) / cabem;
    let col_sel = selecionada.and_then(|x| etapas.iter().position(|e| *e == x.etapa)).unwrap_or(0);
    let mut primeira = t.primeira_coluna.get().min(etapas.len() - cabem);
    if col_sel < primeira {
        primeira = col_sel;
    } else if col_sel >= primeira + cabem {
        primeira = col_sel + 1 - cabem;
    }
    t.primeira_coluna.set(primeira);
    let antes_col = primeira;
    let depois_col = etapas.len() - (primeira + cabem);
    if antes_col > 0 || depois_col > 0 {
        let esq = if antes_col > 0 { format!(" ◂ {antes_col} etapa(s)") } else { String::new() };
        let dir = if depois_col > 0 { format!("{depois_col} etapa(s) ▸ ") } else { String::new() };
        fora.push(Line::from(vec![
            Span::styled(esq.clone(), apagado),
            Span::raw(" ".repeat(w.saturating_sub(esq.chars().count() + dir.chars().count()))),
            Span::styled(dir, apagado),
        ]));
    } else {
        fora.push(Line::default());
    }

    let visiveis = &etapas[primeira..primeira + cabem];
    let colunas: Vec<Vec<&projeto::Tarefa>> = visiveis.iter().map(|e| p.da_coluna(*e)).collect();
    let altura = colunas.iter().map(|c| c.len()).max().unwrap_or(0).max(1);
    let superficie = tema.var("bg-surface");
    let elevado = tema.var("bg-elevated");
    let celula = |s: &str, n: usize| -> String {
        let mut c: String = s.chars().take(n).collect();
        c.push_str(&" ".repeat(n.saturating_sub(c.chars().count())));
        c
    };

    // Cabeçalho das colunas, como `.projeto__coluna-titulo`: a etapa na
    // cor dela, e a contagem.
    let mut cab: Vec<Span<'static>> = vec![Span::raw(" ")];
    for (k, etapa) in visiveis.iter().enumerate() {
        let cor = match etapa {
            EtapaTarefa::Executando | EtapaTarefa::Executar => tema.var("accent-blue"),
            EtapaTarefa::Revisao => tema.var("accent-purple"),
            EtapaTarefa::Feita => tema.var("success"),
            EtapaTarefa::Bloqueada => tema.var("error"),
            _ => tema.var("text-muted"),
        };
        let nome = format!(" {}", etapa.label().to_uppercase());
        let conta = format!("{} ", colunas[k].len());
        cab.push(Span::styled(nome.clone(), Style::default().fg(cor).bg(superficie).add_modifier(Modifier::BOLD)));
        cab.push(Span::styled(
            format!("{}{conta}", " ".repeat(largura.saturating_sub(nome.chars().count() + conta.chars().count()))),
            apagado.bg(superficie),
        ));
        cab.push(Span::raw(" "));
    }
    fora.push(Line::from(cab));

    // Os cartões, linha a linha do quadro: cada cartão é título,
    // dependência e um respiro — como `.projeto__cartao`.
    let topo_do_quadro = antes + fora.len();
    let mut linhas: Vec<Vec<Span<'static>>> = vec![vec![Span::raw(" ")]; altura * ALTURA_DO_CARTAO];
    let mut cartoes = t.cartoes.borrow_mut();
    cartoes.clear();
    for (k, coluna) in colunas.iter().enumerate() {
        for r in 0..altura {
            let base = r * ALTURA_DO_CARTAO;
            match coluna.get(r) {
                Some(x) => {
                    // Onde o clique cai neste cartão (514): as três linhas
                    // dele, na faixa da coluna.
                    if let Some(i) = ordem.iter().position(|o| o.caminho == x.caminho) {
                        let x0 = 1 + k * (largura + 1);
                        for dl in 0..3 {
                            cartoes.push((topo_do_quadro + base + dl, x0, x0 + largura, i));
                        }
                    }
                    let aceso = no_foco && selecionada.is_some_and(|s| s.caminho == x.caminho);
                    let corpo = if aceso { tema.estilo(Realce::Cursor) } else { texto.bg(elevado) };
                    let numero = if aceso { corpo } else { apagado.bg(elevado) };
                    let dentro = largura.saturating_sub(2);
                    let (l1, l2) = titulo_em_duas_linhas(&x.titulo, dentro.saturating_sub(6));
                    linhas[base].push(Span::styled(" ", Style::default().bg(superficie)));
                    linhas[base].push(Span::styled(format!(" {:03} ", x.numero), numero));
                    linhas[base].push(Span::styled(celula(&l1, dentro.saturating_sub(5)), corpo));
                    linhas[base].push(Span::styled(" ", Style::default().bg(superficie)));
                    linhas[base + 1].push(Span::styled(" ", Style::default().bg(superficie)));
                    linhas[base + 1].push(Span::styled(celula(&format!("     {l2}"), dentro), corpo));
                    linhas[base + 1].push(Span::styled(" ", Style::default().bg(superficie)));
                    // A terceira linha era só a dependência, e quase sempre
                    // vazia: virou a dos selos (ciclo 478), com a
                    // dependência na frente quando há.
                    let pendente = !indice.pendentes(x).is_empty();
                    let base_selo = if aceso { corpo } else { apagado.bg(elevado) };
                    let selos = selos_do_cartao(x, &p.hoje, pendente && !aceso, p.config.rodadas_de_revisao, tema, base_selo);
                    linhas[base + 2].push(Span::styled(" ", Style::default().bg(superficie)));
                    let mut usado = 0usize;
                    let mut pedacos = vec![("  ".to_string(), base_selo)];
                    for (i, (s, st)) in selos.into_iter().enumerate() {
                        if i > 0 {
                            pedacos.push((" ".to_string(), base_selo));
                        }
                        pedacos.push((s, st));
                    }
                    for (s, st) in pedacos {
                        let cabe = dentro.saturating_sub(usado);
                        if cabe == 0 {
                            break;
                        }
                        let s: String = s.chars().take(cabe).collect();
                        usado += s.chars().count();
                        linhas[base + 2].push(Span::styled(s, st));
                    }
                    linhas[base + 2].push(Span::styled(" ".repeat(dentro.saturating_sub(usado)), base_selo));
                    linhas[base + 2].push(Span::styled(" ", Style::default().bg(superficie)));
                }
                None => {
                    for l in &mut linhas[base..base + 3] {
                        l.push(Span::styled(" ".repeat(largura), Style::default().bg(superficie)));
                    }
                }
            }
            linhas[base + 3].push(Span::styled(" ".repeat(largura), Style::default().bg(superficie)));
            for l in &mut linhas[base..base + ALTURA_DO_CARTAO] {
                l.push(Span::raw(" "));
            }
        }
    }
    fora.extend(linhas.into_iter().map(Line::from));

    // A faixa de cada tarefa, na ordem do `selecionado`: é o que a rolagem
    // vertical segue quando a coluna não cabe na tela.
    for (col, lin) in p.posicoes() {
        if (primeira..primeira + cabem).contains(&col) {
            let inicio = topo_do_quadro + lin * ALTURA_DO_CARTAO;
            faixas.push((inicio, inicio + ALTURA_DO_CARTAO - 1));
        } else {
            faixas.push((topo_do_quadro, topo_do_quadro + 1));
        }
    }
    if p.todas.is_empty() {
        fora.push(Line::from(Span::styled(" Nenhuma tarefa ainda. n cria uma; na conversa (c), \"virar tarefas\" propõe várias.", apagado)));
    } else if p.tarefas.is_empty() {
        // Vazio pelo RECORTE, não pelo projeto (ciclo 473): "nenhuma
        // tarefa ainda" com quatro no disco mandava a pessoa criar de novo.
        fora.push(Line::from(Span::styled(" Nada neste recorte. s troca o filtro; m põe uma tarefa numa sprint.", apagado)));
    }
    fora
}

/// A tabela de tarefas, com o status em badge como `.task-table`.
fn tabela_de_tarefas(t: &TelaEspecial, tema: &Tema, lista: &[Tarefa], w: usize, no_foco: bool, antes: usize, faixas: &mut Vec<(usize, usize)>) -> Vec<Line<'static>> {
    let apagado = Style::default().fg(tema.var("text-muted"));
    let texto = Style::default().fg(tema.var("text-primary"));
    let (col_status, col_prio) = (16, 12);
    let col_titulo = w.saturating_sub(col_status + col_prio + 2).max(8);
    let celula = |s: &str, n: usize| -> String {
        let mut c: String = s.chars().take(n.saturating_sub(1)).collect();
        c.push_str(&" ".repeat(n.saturating_sub(c.chars().count())));
        c
    };
    let seta = |i: usize| if t.chip == i { " ↓" } else { "" };
    let cab = apagado.add_modifier(Modifier::BOLD);
    let mut fora = vec![
        Line::from(vec![
            Span::styled(format!(" {}", celula(&format!("Título{}", seta(0)), col_titulo)), cab),
            Span::styled(celula(&format!("Status{}", seta(1)), col_status), cab),
            Span::styled(celula(&format!("Prioridade{}", seta(2)), col_prio), cab),
        ]),
        Line::from(Span::styled("─".repeat(w), Style::default().fg(tema.var("border")))),
    ];
    let base = antes + fora.len();
    for (i, x) in tarefas_ordenadas(lista, t.chip).into_iter().enumerate() {
        let sel = no_foco && i == t.selecionado;
        let fundo = |s: Style| if sel { s.bg(tema.var("bg-elevated")) } else { s };
        let papel = match x.status.as_str() {
            "done" | "concluido" => Realce::BadgeSucesso,
            "doing" | "em-andamento" => Realce::BadgeInfo,
            _ => Realce::BadgeAtencao,
        };
        fora.push(Line::from(vec![
            Span::styled(if sel { "▌" } else { " " }, fundo(Style::default().fg(tema.var("accent-blue")))),
            Span::styled(celula(&x.titulo, col_titulo), fundo(texto)),
            Span::styled(format!(" {} ", x.status), tema.pilula(papel)),
            Span::styled(" ".repeat(col_status.saturating_sub(x.status.chars().count() + 2)), fundo(Style::default())),
            Span::styled(celula(&x.prioridade, col_prio), fundo(texto)),
        ]));
        faixas.push((base + i, base + i + 1));
    }
    fora
}

/// Uma página do grafo: o título (que abre) e as vizinhas em pílulas.
fn no_do_grafo(tema: &Tema, titulo: &str, vizinhos: &[(String, String)], chip: Option<usize>, selecionado: bool, w: usize) -> Vec<Line<'static>> {
    let apagado = Style::default().fg(tema.var("text-muted"));
    let proprio = if chip == Some(0) {
        tema.estilo(Realce::Cursor).add_modifier(Modifier::BOLD)
    } else {
        Style::default().fg(tema.var("text-primary")).add_modifier(Modifier::BOLD)
    };
    let conta = match vizinhos.len() {
        0 => "sem conexões".to_string(),
        1 => "1 conexão".to_string(),
        n => format!("{n} conexões"),
    };
    let mut miolo = vec![Line::from(vec![Span::styled(format!(" {titulo} "), proprio), Span::raw(" "), Span::styled(conta, apagado)])];
    let chip_normal = Style::default().bg(tema.var("bg-elevated")).fg(tema.var("text-primary"));
    miolo.extend(pilulas(
        vizinhos
            .iter()
            .enumerate()
            .map(|(k, (_, t))| (format!("↔ {t}"), if chip == Some(k + 1) { tema.estilo(Realce::Cursor) } else { chip_normal }))
            .collect(),
        w.saturating_sub(4),
    ));
    caixa(tema, miolo, w, cor_da_borda(tema, selecionado, chip.is_some()))
}

/// A página desenhada pelo MESMO desenho da TUI (ciclo 399), como o
/// `PaginaPreview` da janela mostra a proposta renderizada — embeds
/// inclusive. Desenha num terminal de mentira da largura pedida e devolve
/// as linhas de dentro da borda, sem as vazias do fim.
pub fn pagina_renderizada(corpo: &str, tema: &Tema, largura: usize) -> Vec<Line<'static>> {
    use ratatui::backend::TestBackend;
    use ratatui::Terminal;
    let paginas = vec![anotadinho_ipc::PageMeta { path: "pages/visualizacao.md".into(), title: String::new(), section: "pages".into() }];
    let mut e = Estado::novo(paginas, anotadinho_core::analise::analisar(corpo));
    e.tema = tema.clone();
    e.preferencias.sidebar = false;
    e.foco = Foco::Paginas;
    // A trilha da sidebar recolhida ocupa 3 colunas (ciclo 400).
    const TRILHA: u16 = 3;
    let (w, h) = (largura as u16 + 2 + TRILHA, 300u16);
    let Ok(mut term) = Terminal::new(TestBackend::new(w, h)) else { return Vec::new() };
    if term.draw(|f| super::desenhar(f, &mut e)).is_err() {
        return Vec::new();
    }
    let buf = term.backend().buffer().clone();
    let mut linhas: Vec<Line<'static>> = Vec::new();
    for y in 1..h - 1 {
        let mut spans: Vec<Span<'static>> = Vec::new();
        let mut texto = String::new();
        let mut estilo: Option<Style> = None;
        for x in TRILHA + 1..w - 1 {
            let cel = &buf[(x, y)];
            let st = cel.style();
            if estilo != Some(st) {
                if let Some(s) = estilo {
                    spans.push(Span::styled(std::mem::take(&mut texto), s));
                }
                estilo = Some(st);
            }
            texto.push_str(cel.symbol());
        }
        if let Some(s) = estilo {
            spans.push(Span::styled(texto, s));
        }
        linhas.push(Line::from(spans));
    }
    while linhas.last().is_some_and(|l| l.spans.iter().all(|s| s.content.trim().is_empty())) {
        linhas.pop();
    }
    linhas
}
