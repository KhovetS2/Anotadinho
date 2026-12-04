//! Ponte IPC entre o Yew (WASM) e o backend Tauri.
//!
//! Fornece funções async que chamam comandos Tauri via
//! `window.__TAURI_INTERNALS__.invoke()`.

pub use anotadinho_core::PageIndexEntry;
use serde::{Deserialize, Serialize};
use wasm_bindgen::JsCast;
use wasm_bindgen::JsValue;
use wasm_bindgen_futures::JsFuture;

/// Informações de um vault (retornadas pelo comando `get_vault_info`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VaultInfo {
    /// Path absoluto do vault.
    pub path: String,
    /// Nome do diretório.
    pub name: String,
}

/// Metadados de uma página listada.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PageMeta {
    /// Path relativo ao vault.
    pub path: String,
    /// Nome do arquivo (sem extensão).
    pub title: String,
    /// Seção (`pages` ou `journals`).
    pub section: String,
}

/// Uma linha de `git status --porcelain` (ciclo 103, somente leitura).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GitFileEntry {
    /// Path relativo ao vault.
    pub path: String,
    /// Status resumido: `M`/`A`/`D`/`R`/`??`.
    pub status: String,
}

/// Um commit do histórico de uma página (ciclo 117, somente leitura).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GitLogEntry {
    /// Hash curto do commit.
    pub hash: String,
    /// Data do commit (`YYYY-MM-DD`).
    pub date: String,
    /// Mensagem do commit.
    pub message: String,
}

fn get_invoke_fn() -> Result<js_sys::Function, JsValue> {
    let w = web_sys::window().ok_or_else(|| JsValue::from_str("no window"))?;
    let ipc = js_sys::Reflect::get(&w, &JsValue::from_str("__TAURI_INTERNALS__"))?;
    if ipc.is_undefined() {
        return Err(JsValue::from_str("__TAURI_INTERNALS__ not available"));
    }
    let invoke = js_sys::Reflect::get(&ipc, &JsValue::from_str("invoke"))?;
    invoke.dyn_into::<js_sys::Function>()
}

async fn tauri_invoke(cmd: &str, args: &JsValue) -> Result<JsValue, JsValue> {
    let invoke = get_invoke_fn()?;
    let promise_js = invoke.call2(&JsValue::null(), &JsValue::from_str(cmd), args)?;
    let promise: js_sys::Promise = promise_js.unchecked_into();
    JsFuture::from(promise).await
}

/// Argumentos de uma chamada IPC, montados em cadeia.
///
/// Existe porque as 48 funções deste módulo repetiam o mesmo bloco:
/// criar o objeto, `Reflect::set` de cada argumento com o mesmo
/// `map_err` e converter pra `JsValue`. Eram 46 `Object::new`, 72
/// `Reflect::set` e 94 `map_err` idênticos — e cada função nova copiava
/// o bloco de uma vizinha, o que fez as inconsistências abaixo se
/// espalharem por cópia.
#[derive(Default)]
struct Args(Option<js_sys::Object>);

impl Args {
    fn novo() -> Self {
        Self(Some(js_sys::Object::new()))
    }

    /// Argumento de texto — o caso de longe mais comum.
    fn texto(self, chave: &str, valor: &str) -> Self {
        self.bruto(chave, JsValue::from_str(valor))
    }

    /// Argumento que só entra quando existe.
    ///
    /// A diferença importa: mandar `folderPath: null` não é o mesmo que
    /// não mandar `folderPath`, e o backend distingue os dois.
    fn texto_opcional(self, chave: &str, valor: Option<&str>) -> Self {
        match valor {
            Some(v) => self.texto(chave, v),
            None => self,
        }
    }

    /// Argumento que vira JSON pelo `serde`.
    ///
    /// Falha de serialização derruba o argumento inteiro e a chamada
    /// segue sem ele, em vez de propagar: o backend recusa a chamada
    /// incompleta com a mensagem dele, que é mais útil pra quem lê do
    /// que um erro de serialização vazado da ponte.
    fn serde<T: Serialize + ?Sized>(self, chave: &str, valor: &T) -> Self {
        match serde_wasm_bindgen::to_value(valor) {
            Ok(v) => self.bruto(chave, v),
            Err(_) => self,
        }
    }

    fn bruto(self, chave: &str, valor: JsValue) -> Self {
        if let Some(obj) = &self.0 {
            // `Reflect::set` num objeto simples recém-criado não falha —
            // só falharia num objeto congelado ou num `Proxy`, e não há
            // nenhum dos dois aqui. Por isso o resultado é descartado em
            // vez de virar um `Result` que 48 funções teriam de carregar.
            let _ = js_sys::Reflect::set(obj, &JsValue::from_str(chave), &valor);
        }
        self
    }

    fn valor(self) -> JsValue {
        self.0.map(JsValue::from).unwrap_or_else(|| JsValue::from(js_sys::Object::new()))
    }
}

/// A mensagem de erro que o backend mandou, e não o `Debug` do `JsValue`.
///
/// Um comando Tauri que devolve `Err(String)` chega aqui como um
/// `JsValue` de string. `format!("{:?}", e)` nele produz
/// `JsValue("não consegui gravar: permissão negada")` — com as aspas, o
/// nome do tipo e os escapes — e isso ia PRA TELA. Oito das funções
/// tratavam isso direito e as outras não, então a mesma falha aparecia
/// legível ou como despejo de depuração dependendo de por onde tivesse
/// passado.
fn erro(cmd: &str, e: JsValue) -> String {
    e.as_string()
        .unwrap_or_else(|| format!("{cmd} falhou: {e:?}"))
}

/// Chama um comando e desserializa a resposta.
async fn chamar<T: serde::de::DeserializeOwned>(cmd: &str, args: Args) -> Result<T, String> {
    let r = tauri_invoke(cmd, &args.valor())
        .await
        .map_err(|e| erro(cmd, e))?;
    serde_wasm_bindgen::from_value(r).map_err(|e| format!("{cmd}: resposta ilegível ({e})"))
}

/// Chama um comando que responde com texto.
async fn chamar_texto(cmd: &str, args: Args) -> Result<String, String> {
    let r = tauri_invoke(cmd, &args.valor())
        .await
        .map_err(|e| erro(cmd, e))?;
    r.as_string()
        .ok_or_else(|| format!("{cmd}: a resposta não é texto"))
}

/// Chama um comando que responde com um booleano.
///
/// Resposta ausente ou de outro tipo vira `padrao` em vez de erro: os
/// usos disto perguntam sobre o ESTADO da janela, e uma janela que não
/// sabe dizer se está maximizada não é motivo pra derrubar a interface.
async fn chamar_bool(cmd: &str, args: Args, padrao: bool) -> Result<bool, String> {
    let r = tauri_invoke(cmd, &args.valor())
        .await
        .map_err(|e| erro(cmd, e))?;
    Ok(r.as_bool().unwrap_or(padrao))
}

/// Chama um comando que pode responder com nada.
///
/// `null`/`undefined` viram `None` — é como um diálogo cancelado e uma
/// execução inexistente chegam aqui, e nenhum dos dois é erro.
async fn chamar_opcional<T: serde::de::DeserializeOwned>(
    cmd: &str,
    args: Args,
) -> Result<Option<T>, String> {
    let r = tauri_invoke(cmd, &args.valor())
        .await
        .map_err(|e| erro(cmd, e))?;
    if r.is_null() || r.is_undefined() {
        return Ok(None);
    }
    serde_wasm_bindgen::from_value(r).map_err(|e| format!("{cmd}: resposta ilegível ({e})"))
}

/// Chama um comando cujo retorno não interessa.
async fn chamar_sem_retorno(cmd: &str, args: Args) -> Result<(), String> {
    tauri_invoke(cmd, &args.valor())
        .await
        .map(|_| ())
        .map_err(|e| erro(cmd, e))
}

/// Abre o dialog nativo de seleção de pasta via comando Tauri.
pub async fn open_folder_dialog() -> Result<Option<String>, String> {
    chamar_opcional("open_vault_dialog", Args::novo()).await
}

/// Obtém informações do vault a partir do path.
pub async fn get_vault_info(path: &str) -> Result<VaultInfo, String> {

    chamar("get_vault_info", Args::novo().texto("path", path)).await
}

/// Lista todas as páginas `.md` do vault.
pub async fn list_pages(vault_path: &str) -> Result<Vec<PageMeta>, String> {

    chamar("list_pages", Args::novo().texto("vaultPath", vault_path)).await
}

/// Varredura única do vault (ciclo 150): metadados de TODAS as páginas
/// numa chamada só — frontmatter, properties `chave:: valor` do corpo,
/// tags e alvos de wikilink.
///
/// Use isto no lugar de `list_pages()` + `read_page()` em laço sempre
/// que a informação necessária for metadado: o laço faz uma travessia
/// WASM↔Tauri por página, carregando o arquivo inteiro em cada uma.
pub async fn scan_vault(vault_path: &str) -> Result<Vec<PageIndexEntry>, String> {

    chamar("scan_vault", Args::novo().texto("vaultPath", vault_path)).await
}

/// Lê o conteúdo bruto de uma página.
pub async fn read_page(vault_path: &str, page_path: &str) -> Result<String, String> {

    chamar_texto("read_page", Args::novo().texto("vaultPath", vault_path).texto("pagePath", page_path)).await
}

/// A página pronta pra virar contexto (ciclo 414): o espelho de
/// `anotadinho_ipc::PaginaExpandida` — o `ui` compila pra WASM e não
/// depende do crate de IO.
#[derive(Debug, Clone, serde::Deserialize)]
pub struct PaginaExpandida {
    /// O texto com as transclusões resolvidas.
    pub texto: String,
    /// As páginas que vieram junto.
    #[serde(default)]
    pub trazidas: Vec<String>,
    /// O que não deu pra trazer, com o motivo.
    #[serde(default)]
    pub avisos: Vec<String>,
}

/// A página pronta pra virar contexto (ciclo 414): transclusões
/// resolvidas, mais o que veio junto e o que não deu pra trazer.
pub async fn ler_para_contexto(
    vault_path: &str,
    page_path: &str,
) -> Result<PaginaExpandida, String> {
    chamar("ler_para_contexto", Args::novo().texto("vaultPath", vault_path).texto("pagePath", page_path)).await
}

/// Controles da janela (ciclo 180) — a barra de título é do próprio
/// app, então minimizar/maximizar/fechar passam por aqui.
pub async fn window_minimize() -> Result<(), String> {
    chamar_sem_retorno("window_minimize", Args::novo()).await
}

/// Alterna maximizado e devolve o estado NOVO.
pub async fn window_toggle_maximize() -> Result<bool, String> {
    chamar_bool("window_toggle_maximize", Args::novo(), false).await
}

/// Fecha a janela.
pub async fn window_close() -> Result<(), String> {
    chamar_sem_retorno("window_close", Args::novo()).await
}

/// Começa a redimensionar pela borda indicada (`n`, `s`, `w`, `e`,
/// `nw`, `ne`, `sw`, `se`).
pub async fn window_start_resize(direcao: &str) -> Result<(), String> {
    chamar_sem_retorno("window_start_resize", Args::novo().texto("direcao", direcao)).await
}

/// Se a janela está maximizada agora.
pub async fn window_is_maximized() -> Result<bool, String> {
    chamar_bool("window_is_maximized", Args::novo(), false).await
}

/// Conteúdo + marca de versão do arquivo (ciclo 173).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct VersionedPage {
    /// Markdown cru.
    pub content: String,
    /// Marca de versão (`None` = arquivo não existe).
    pub version: Option<String>,
}

/// Lê a página junto da marca de versão — usar sempre que o conteúdo
/// lido vá ser EDITADO e regravado depois.
pub async fn read_page_versioned(
    vault_path: &str,
    page_path: &str,
) -> Result<VersionedPage, String> {
    chamar(
        "read_page_versioned",
        Args::novo()
            .texto("vaultPath", vault_path)
            .texto("pagePath", page_path),
    )
    .await
}

/// Grava só se o arquivo ainda estiver na versão `expected_version`.
/// Devolve a versão nova; erro começando com `CONFLITO: ` quando alguém
/// escreveu por fora desde a leitura.
pub async fn write_page_checked(
    vault_path: &str,
    page_path: &str,
    content: &str,
    expected_version: Option<&str>,
) -> Result<String, String> {
    // A mensagem de erro que sobe daqui é lida por quem chama (a trava
    // de esvaziamento do ciclo 248, o prefixo `CONFLITO: ` do 173), e
    // por isso ela precisa chegar limpa. Era esta a única função que
    // tratava isso; hoje é `erro()` que trata, pra todas.
    let result: String = chamar_texto(
        "write_page_checked",
        Args::novo()
            .texto("vaultPath", vault_path)
            .texto("pagePath", page_path)
            .texto("content", content)
            .texto_opcional("expectedVersion", expected_version),
    )
    .await?;
    Ok(result)
}

/// Prefixo do erro de conflito de escrita — o editor reconhece por ele.
pub const CONFLICT_PREFIX: &str = "CONFLITO: ";

/// Exclui uma página do vault.
pub async fn delete_page(vault_path: &str, page_path: &str) -> Result<(), String> {
    chamar_sem_retorno(
        "delete_page",
        Args::novo()
            .texto("vaultPath", vault_path)
            .texto("pagePath", page_path),
    )
    .await
}

/// Cria uma pasta (subdiretório) sob `pages/`.
pub async fn create_folder(vault_path: &str, folder_path: &str) -> Result<(), String> {
    chamar_sem_retorno(
        "create_folder",
        Args::novo()
            .texto("vaultPath", vault_path)
            .texto("folderPath", folder_path),
    )
    .await
}

/// Lista pastas (incluindo vazias) sob `pages/`.
pub async fn list_folders(vault_path: &str) -> Result<Vec<String>, String> {
    chamar("list_folders", Args::novo().texto("vaultPath", vault_path)).await
}

/// Move (renomeia) uma página — usado pra organizar em pastas.
pub async fn move_page(
    vault_path: &str,
    from_path: &str,
    to_path: &str,
) -> Result<PageMeta, String> {
    chamar("move_page", Args::novo().texto("vaultPath", vault_path).texto("fromPath", from_path).texto("toPath", to_path)).await
}

/// Cria página dentro de uma pasta.
pub async fn create_page_in_folder(
    vault_path: &str,
    folder_path: &str,
    title: &str,
    page_type: &str,
) -> Result<PageMeta, String> {
    chamar("create_page_in_folder", Args::novo().texto("vaultPath", vault_path).texto("folderPath", folder_path).texto("title", title).texto("pageType", page_type)).await
}

/// Lista arquivos modificados/não rastreados via `git status
/// --porcelain` (somente leitura). `None` se o vault não for um
/// repositório git ou `git` não estiver instalado — a UI deve tratar
/// isso como "não mostrar indicador", não como erro.
pub async fn git_status(vault_path: &str) -> Result<Option<Vec<GitFileEntry>>, String> {
    chamar("git_status", Args::novo().texto("vaultPath", vault_path)).await
}

/// Histórico de commits que tocaram uma página específica (ciclo 117,
/// somente leitura). `None` nas mesmas condições de `git_status`.
pub async fn git_log(
    vault_path: &str,
    page_path: &str,
) -> Result<Option<Vec<GitLogEntry>>, String> {
    chamar("git_log", Args::novo().texto("vaultPath", vault_path).texto("pagePath", page_path)).await
}

/// `git pull` — ação explícita do usuário (ciclo 119). Retorna a
/// saída do git em sucesso, ou `Err` com a mensagem de erro (conflito,
/// sem remote, etc) tal qual.
pub async fn git_pull(vault_path: &str) -> Result<String, String> {
    chamar_texto("git_pull", Args::novo().texto("vaultPath", vault_path)).await
}

/// `git add -A && commit -m <message> && push` — ação explícita do
/// usuário (ciclo 119).
pub async fn git_commit_and_push(vault_path: &str, message: &str) -> Result<String, String> {
    chamar_texto("git_commit_and_push", Args::novo().texto("vaultPath", vault_path).texto("message", message)).await
}

/// Concatena o markdown fonte de todas as páginas dentro de uma pasta
/// (recursivo) num dump único. `folder_path` vazio exporta o vault
/// inteiro (`pages/` + `journals/`).
pub async fn export_folder(vault_path: &str, folder_path: &str) -> Result<String, String> {
    chamar("export_folder", Args::novo().texto("vaultPath", vault_path).texto("folderPath", folder_path)).await
}

/// Lista templates em `templates/`.
pub async fn list_templates(vault_path: &str) -> Result<Vec<PageMeta>, String> {
    chamar("list_templates", Args::novo().texto("vaultPath", vault_path)).await
}

/// Cria página a partir de um template, substituindo `{{title}}`.
/// `folder_path` escolhe a pasta de destino (`None` = `pages/`) — usado
/// pelo embed de ações (ciclo 156) pra criar spec/decisão já na pasta
/// certa do esquema de agent-os.
pub async fn create_page_from_template(
    vault_path: &str,
    template_path: &str,
    title: &str,
    folder_path: Option<&str>,
) -> Result<PageMeta, String> {
    chamar(
        "create_page_from_template",
        Args::novo()
            .texto("vaultPath", vault_path)
            .texto("templatePath", template_path)
            .texto("title", title)
            .texto_opcional("folderPath", folder_path),
    )
    .await
}

/// Lista arquivos no diretório assets/.
pub async fn list_assets(vault_path: &str) -> Result<Vec<String>, String> {
    chamar("list_assets", Args::novo().texto("vaultPath", vault_path)).await
}

/// Copia um arquivo para assets/ e retorna o path relativo.
pub async fn copy_to_assets(vault_path: &str, source_path: &str) -> Result<String, String> {
    chamar_texto("copy_to_assets", Args::novo().texto("vaultPath", vault_path).texto("sourcePath", source_path)).await
}

/// Grava bytes (já em base64) em `assets/` com nome único — usado pelo
/// paste de imagem no editor (ciclo 118), sem arquivo de origem no
/// disco. `extension` sem o ponto (ex: `"png"`). Retorna o path
/// relativo do asset criado.
pub async fn save_pasted_asset(
    vault_path: &str,
    extension: &str,
    base64_data: &str,
) -> Result<String, String> {
    chamar_texto("save_pasted_asset", Args::novo().texto("vaultPath", vault_path).texto("extension", extension).texto("base64Data", base64_data)).await
}

/// Arquivo de imagem mantido em memória até a confirmação do modal.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImageAssetPayload {
    /// Nome original.
    #[serde(default)]
    pub name: String,
    /// Extensão validável.
    pub extension: String,
    /// Bytes em base64.
    pub base64_data: String,
}

/// Abre o seletor nativo e lê as imagens escolhidas sem gravá-las no vault.
pub async fn pick_images() -> Result<Vec<ImageAssetPayload>, String> {
    chamar("pick_images", Args::novo()).await
}

/// Lê imagens do disco por caminho (ciclo 245).
///
/// O arrasto vindo do sistema entrega `text/uri-list`, não `File`: não há
/// bytes no navegador, só o caminho, e o webview não abre `file://`.
pub async fn ler_imagens_locais(caminhos: &[String]) -> Result<Vec<ImageAssetPayload>, String> {
    chamar("ler_imagens_locais", Args::novo().serde("caminhos", caminhos)).await
}

/// Publica um lote de assets; o backend desfaz arquivos parciais em erro.
pub async fn save_image_assets(
    vault_path: &str,
    images: &[ImageAssetPayload],
) -> Result<Vec<String>, String> {
    chamar(
        "save_image_assets",
        Args::novo()
            .texto("vaultPath", vault_path)
            .serde("images", images),
    )
    .await
}

/// Lê um arquivo do vault (ex: `assets/x.png`, `assets/x.pdf`) como
/// uma `data:` URL (ciclo 121) — necessário porque um `src`/`href`
/// relativo cru resolve contra a origem do webview, não contra a
/// pasta real do vault no disco.
pub async fn read_asset_data_url(vault_path: &str, asset_path: &str) -> Result<String, String> {
    chamar_texto("read_asset_data_url", Args::novo().texto("vaultPath", vault_path).texto("assetPath", asset_path)).await
}

/// Metadados de um arquivo em `assets/`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AssetInfo {
    /// Path relativo ao vault.
    pub path: String,
    /// Tamanho em bytes.
    pub size: u64,
}

/// Lista arquivos em assets/ com tamanho.
pub async fn list_assets_info(vault_path: &str) -> Result<Vec<AssetInfo>, String> {
    chamar("list_assets_info", Args::novo().texto("vaultPath", vault_path)).await
}

/// Remove um arquivo de assets/.
pub async fn delete_asset(vault_path: &str, asset_path: &str) -> Result<(), String> {
    chamar_sem_retorno(
        "delete_asset",
        Args::novo()
            .texto("vaultPath", vault_path)
            .texto("assetPath", asset_path),
    )
    .await
}

/// Busca texto no conteúdo de todas as páginas.
pub async fn search_content(
    vault_path: &str,
    query: &str,
) -> Result<Vec<anotadinho_core::embed::SearchHit>, String> {
    chamar("search_content", Args::novo().texto("vaultPath", vault_path).texto("query", query)).await
}

/// Verifica se houve mudanças no vault desde a última verificação.
pub async fn check_changes(vault_path: &str) -> Result<bool, String> {
    chamar_bool("check_changes", Args::novo().texto("vaultPath", vault_path), false).await
}

/// Abre ou cria o journal do dia.
pub async fn open_today_journal(vault_path: &str) -> Result<PageMeta, String> {

    chamar("open_today_journal", Args::novo().texto("vaultPath", vault_path)).await
}

/// Cria uma nova página em pages/.
pub async fn create_page(vault_path: &str, title: &str) -> Result<PageMeta, String> {
    create_page_with_type(vault_path, title, "md").await
}

/// Cria pagina com tipo especifico (md, kanban, calendar, table).
pub async fn create_page_with_type(
    vault_path: &str,
    title: &str,
    page_type: &str,
) -> Result<PageMeta, String> {

    chamar("create_page_with_type", Args::novo().texto("vaultPath", vault_path).texto("title", title).texto("pageType", page_type)).await
}

/// Grava o conteúdo de uma página no disco.
pub async fn criar_pagina_nova(vault_path: &str, page_path: &str, content: &str) -> Result<String, String> {
    chamar_texto(
        "criar_pagina_nova",
        Args::novo()
            .texto("vaultPath", vault_path)
            .texto("pagePath", page_path)
            .texto("content", content),
    )
    .await
}

pub async fn write_page(vault_path: &str, page_path: &str, content: &str) -> Result<(), String> {
    chamar_sem_retorno(
        "write_page",
        Args::novo()
            .texto("vaultPath", vault_path)
            .texto("pagePath", page_path)
            .texto("content", content),
    )
    .await
}

/// Dispara o agente e volta na hora (ciclo 213).
///
/// Não espera a resposta: quem acompanha é `estado_agente`. É o que
/// permite sair da conversa no meio de uma execução longa sem matar o
/// processo nem perder o que ele responder.
/// O que aconteceu com o envio (ciclo 429): subiu, ou entrou na fila.
#[derive(Debug, Clone, PartialEq, serde::Deserialize)]
#[serde(tag = "estado", rename_all = "snake_case")]
pub enum StatusEnvio {
    Rodando,
    NaFila {
        posicao: usize,
    },
}

pub async fn iniciar_agente(
    adaptador: &anotadinho_core::agente::Adaptador,
    prompt: &str,
    vault_path: &str,
    conversa_path: &str,
    limite: usize,
) -> Result<StatusEnvio, String> {
    chamar(
        "iniciar_agente",
        Args::novo()
            .serde("adaptador", adaptador)
            .texto("prompt", prompt)
            .texto("vaultPath", vault_path)
            .texto("conversaPath", conversa_path)
            .serde("limite", &limite),
    )
    .await
}

/// Como está a execução desta conversa.
///
/// `None` = não há nenhuma, ou o resultado já foi entregue. O backend
/// devolve um estado terminal UMA vez só: quem pergunta é quem grava a
/// resposta, então repetir faria a mesma resposta entrar duas vezes.
pub async fn estado_agente(
    conversa_path: &str,
) -> Result<Option<anotadinho_core::agente::EstadoJob>, String> {
    chamar_opcional("estado_agente", Args::novo().texto("conversaPath", conversa_path)).await
}

/// Interrompe a execução desta conversa.
pub async fn cancelar_agente(conversa_path: &str) -> Result<(), String> {
    chamar_sem_retorno("cancelar_agente", Args::novo().texto("conversaPath", conversa_path)).await
}

/// Abre o seletor de pasta e devolve o caminho escolhido (ciclo 216).
pub async fn escolher_pasta() -> Result<Option<String>, String> {
    chamar_opcional("escolher_pasta", Args::novo()).await
}

// ── propostas (ciclo 204) ────────────────────────────────────────────

/// Propostas pendentes de revisão.
pub async fn listar_propostas(
    vault_path: &str,
) -> Result<Vec<anotadinho_core::proposta::Proposta>, String> {
    chamar("listar_propostas", Args::novo().texto("vaultPath", vault_path)).await
}

/// Aplica uma proposta e devolve o path escrito.
/// Aplica um lote inteiro — todas ou nenhuma (ciclo 428).
pub async fn aplicar_lote(vault_path: &str, lote: &str) -> Result<Vec<String>, String> {
    chamar("aplicar_lote", Args::novo().texto("vaultPath", vault_path).texto("lote", lote)).await
}

/// Descarta um lote inteiro (ciclo 428).
pub async fn recusar_lote(vault_path: &str, lote: &str) -> Result<usize, String> {
    chamar("recusar_lote", Args::novo().texto("vaultPath", vault_path).texto("lote", lote)).await
}

/// As guardas do trabalho automático (ciclo 434).
pub async fn ler_guardas(vault_path: &str) -> Result<anotadinho_core::guardas::Guardas, String> {
    chamar("ler_guardas", Args::novo().texto("vaultPath", vault_path)).await
}

pub async fn gravar_guardas(
    vault_path: &str,
    guardas: &anotadinho_core::guardas::Guardas,
) -> Result<(), String> {
    chamar_sem_retorno(
        "gravar_guardas",
        Args::novo().texto("vaultPath", vault_path).serde("guardas", guardas),
    )
    .await
}

/// O que está segurando o trabalho automático agora (ciclo 434).
pub async fn freio_do_dia(vault_path: &str) -> Result<anotadinho_core::guardas::Freio, String> {
    chamar("freio_do_dia", Args::novo().texto("vaultPath", vault_path)).await
}

/// Os gatilhos do vault (ciclo 431).
pub async fn ler_gatilhos(
    vault_path: &str,
) -> Result<Vec<anotadinho_core::gatilho::Gatilho>, String> {
    chamar("ler_gatilhos", Args::novo().texto("vaultPath", vault_path)).await
}

pub async fn gravar_gatilhos(
    vault_path: &str,
    gatilhos: &[anotadinho_core::gatilho::Gatilho],
) -> Result<(), String> {
    chamar_sem_retorno(
        "gravar_gatilhos",
        Args::novo().texto("vaultPath", vault_path).serde("gatilhos", gatilhos),
    )
    .await
}

/// Avalia os gatilhos e dispara os devidos; devolve os que dispararam.
pub async fn avaliar_gatilhos(
    vault_path: &str,
    adaptador: &anotadinho_core::agente::Adaptador,
    teto: usize,
    limite: usize,
) -> Result<Vec<String>, String> {
    chamar(
        "avaliar_gatilhos",
        Args::novo()
            .texto("vaultPath", vault_path)
            .serde("adaptador", adaptador)
            .serde("teto", &teto)
            .serde("limite", &limite),
    )
    .await
}

/// O que a checagem dos projetos fez (ciclo 459).
#[derive(Debug, Clone, PartialEq, Default, serde::Deserialize)]
pub struct ProjetosAvaliados {
    /// Tarefas cujo agente subiu agora.
    pub iniciadas: Vec<String>,
    /// Por que alguma tarefa em `executar` não saiu.
    pub avisos: Vec<String>,
}

/// Confere a fila dos projetos e sobe o agente das tarefas reservadas.
///
/// `opcoes` são os agentes da pessoa (ciclo 521): o projeto escolhe o
/// executor pelo nome, e é nesta lista que o nome é procurado.
pub async fn avaliar_projetos(
    vault_path: &str,
    adaptador: &anotadinho_core::agente::Adaptador,
    opcoes: &[anotadinho_core::agente::Adaptador],
    teto: usize,
    limite: usize,
) -> Result<ProjetosAvaliados, String> {
    chamar(
        "avaliar_projetos",
        Args::novo()
            .texto("vaultPath", vault_path)
            .serde("adaptador", adaptador)
            .serde("opcoes", &opcoes)
            .serde("teto", &teto)
            .serde("limite", &limite),
    )
    .await
}

// ── Projeto (ciclo 460) ───────────────────────────────────────────

/// O que `criar_projeto` fez.
#[derive(Debug, Clone, PartialEq, Default, serde::Deserialize)]
pub struct ProjetoCriado {
    /// Slug, que é o nome da pasta.
    pub slug: String,
    /// Páginas criadas agora.
    pub criadas: Vec<String>,
    /// Páginas que já existiam.
    pub existiam: Vec<String>,
}

/// Tudo que a tela de um projeto mostra.
#[derive(Debug, Clone, PartialEq, serde::Deserialize)]
pub struct EstadoDoProjeto {
    /// A página do projeto.
    pub projeto: anotadinho_core::projeto::Projeto,
    /// A config dele.
    pub config: anotadinho_core::projeto::ConfigProjeto,
    /// As tarefas, por número.
    pub tarefas: Vec<anotadinho_core::projeto::Tarefa>,
    /// O que segura a fila agora.
    pub avisos: Vec<String>,
    /// As sprints do projeto (ciclo 472). `default`: um backend de antes
    /// do 470 não manda o campo, e a tela tem que abrir mesmo assim.
    #[serde(default)]
    pub sprints: Vec<anotadinho_core::sprint::Sprint>,
}

pub async fn criar_projeto(vault_path: &str, titulo: &str, hoje: &str) -> Result<ProjetoCriado, String> {
    chamar(
        "criar_projeto",
        Args::novo().texto("vaultPath", vault_path).texto("titulo", titulo).texto("hoje", hoje),
    )
    .await
}

/// Um arquivo que a tarefa mudou (espelho de `ipc::repositorio::ArquivoMudado`).
#[derive(Debug, Clone, PartialEq, serde::Deserialize)]
pub struct ArquivoMudado {
    /// `M`, `A`, `D`, `R` ou `?`.
    pub estado: String,
    /// Relativo à raiz do repositório.
    pub caminho: String,
}

/// O que a tarefa mudou no repositório (espelho de
/// `ipc::repositorio::Mudancas`, ciclo 518).
#[derive(Debug, Clone, PartialEq, serde::Deserialize)]
pub struct Mudancas {
    /// O commit de onde a comparação parte.
    pub base: Option<String>,
    /// O branch de agora.
    pub branch: Option<String>,
    /// Os arquivos mudados.
    pub arquivos: Vec<ArquivoMudado>,
    /// O diff unificado.
    pub diff: String,
    /// Por que a comparação não é a de sempre (fora de git, base sumida).
    pub aviso: Option<String>,
}

/// O que a tarefa mudou no repositório do projeto (ciclo 518).
pub async fn mudancas_da_tarefa(vault_path: &str, caminho: &str) -> Result<Mudancas, String> {
    chamar("mudancas_da_tarefa", Args::novo().texto("vaultPath", vault_path).texto("caminho", caminho)).await
}

/// Manda a hora da tela: é o que deixa o cabeçalho dizer que o freio do
/// dia segura a fila (ciclo 543).
pub async fn estado_do_projeto(vault_path: &str, slug: &str) -> Result<EstadoDoProjeto, String> {
    chamar(
        "estado_do_projeto",
        Args::novo()
            .texto("vaultPath", vault_path)
            .texto("slug", slug)
            .texto("agora", &crate::state::agora_legivel()),
    )
    .await
}

pub async fn gravar_config_do_projeto(
    vault_path: &str,
    slug: &str,
    config: &anotadinho_core::projeto::ConfigProjeto,
) -> Result<(), String> {
    chamar_sem_retorno(
        "gravar_config_do_projeto",
        Args::novo().texto("vaultPath", vault_path).texto("slug", slug).serde("config", config),
    )
    .await
}

pub async fn criar_tarefa(vault_path: &str, slug: &str, titulo: &str, hoje: &str) -> Result<String, String> {
    chamar(
        "criar_tarefa",
        Args::novo().texto("vaultPath", vault_path).texto("slug", slug).texto("titulo", titulo).texto("hoje", hoje),
    )
    .await
}

pub async fn conversa_da_tarefa(vault_path: &str, caminho: &str) -> Result<String, String> {
    chamar("conversa_da_tarefa", Args::novo().texto("vaultPath", vault_path).texto("caminho", caminho)).await
}

pub async fn indice_do_projeto(vault_path: &str, slug: &str) -> Result<String, String> {
    chamar("indice_do_projeto", Args::novo().texto("vaultPath", vault_path).texto("slug", slug)).await
}

pub async fn propor_tarefas(vault_path: &str, slug: &str, resposta: &str, quando: &str) -> Result<Vec<String>, String> {
    chamar(
        "propor_tarefas",
        Args::novo()
            .texto("vaultPath", vault_path)
            .texto("slug", slug)
            .texto("resposta", resposta)
            .texto("quando", quando),
    )
    .await
}

pub async fn propor_arquitetura(vault_path: &str, slug: &str, texto: &str, quando: &str) -> Result<String, String> {
    chamar(
        "propor_arquitetura",
        Args::novo().texto("vaultPath", vault_path).texto("slug", slug).texto("texto", texto).texto("quando", quando),
    )
    .await
}

// ── Detalhes da tarefa (ciclo 477) ──────────────────────────────────

pub async fn tags_da_tarefa(vault_path: &str, caminho: &str, tags: &[String]) -> Result<(), String> {
    chamar_sem_retorno(
        "tags_da_tarefa",
        Args::novo().texto("vaultPath", vault_path).texto("caminho", caminho).serde("tags", &tags),
    )
    .await
}

pub async fn prazo_da_tarefa(vault_path: &str, caminho: &str, prazo: Option<&str>) -> Result<(), String> {
    chamar_sem_retorno(
        "prazo_da_tarefa",
        Args::novo().texto("vaultPath", vault_path).texto("caminho", caminho).serde("prazo", &prazo),
    )
    .await
}

/// O que a troca de número fez (ciclo 538).
#[derive(Debug, Clone, PartialEq, serde::Deserialize)]
pub struct Renumerada {
    pub caminho: String,
    pub numero: u32,
    pub avisos: Vec<String>,
}

pub async fn renumerar_tarefa(vault_path: &str, caminho: &str, numero: Option<u32>) -> Result<Renumerada, String> {
    chamar(
        "renumerar_tarefa",
        Args::novo().texto("vaultPath", vault_path).texto("caminho", caminho).serde("numero", &numero),
    )
    .await
}

/// Põe ou tira a prioridade da tarefa (ciclo 513).
pub async fn prioridade_da_tarefa(vault_path: &str, caminho: &str, prioridade: Option<&str>) -> Result<(), String> {
    chamar_sem_retorno(
        "prioridade_da_tarefa",
        Args::novo().texto("vaultPath", vault_path).texto("caminho", caminho).serde("prioridade", &prioridade),
    )
    .await
}

/// Troca as dependências da tarefa (ciclo 513).
pub async fn dependencias_da_tarefa(vault_path: &str, caminho: &str, depende: &[String]) -> Result<(), String> {
    chamar_sem_retorno(
        "dependencias_da_tarefa",
        Args::novo().texto("vaultPath", vault_path).texto("caminho", caminho).serde("depende", &depende),
    )
    .await
}

pub async fn alternar_item_da_tarefa(vault_path: &str, caminho: &str, indice: usize) -> Result<(), String> {
    chamar_sem_retorno(
        "alternar_item_da_tarefa",
        Args::novo().texto("vaultPath", vault_path).texto("caminho", caminho).serde("indice", &indice),
    )
    .await
}

pub async fn comentar_tarefa(vault_path: &str, caminho: &str, quando: &str, texto: &str) -> Result<(), String> {
    chamar_sem_retorno(
        "comentar_tarefa",
        Args::novo().texto("vaultPath", vault_path).texto("caminho", caminho).texto("quando", quando).texto("texto", texto),
    )
    .await
}

pub async fn anexar_na_tarefa(vault_path: &str, caminho: &str, origem: &str) -> Result<String, String> {
    chamar(
        "anexar_na_tarefa",
        Args::novo().texto("vaultPath", vault_path).texto("caminho", caminho).texto("origem", origem),
    )
    .await
}

pub async fn abrir_anexo(vault_path: &str, caminho: &str) -> Result<(), String> {
    chamar_sem_retorno("abrir_anexo", Args::novo().texto("vaultPath", vault_path).texto("caminho", caminho)).await
}

/// O seletor de arquivo nativo; `None` se a pessoa cancelou.
pub async fn escolher_arquivo() -> Result<Option<String>, String> {
    chamar_opcional("escolher_arquivo", Args::novo()).await
}

// ── Sprints (ciclo 472) ─────────────────────────────────────────────

pub async fn criar_sprint(
    vault_path: &str,
    slug: &str,
    nome: &str,
    objetivo: &str,
    inicio: Option<&str>,
    fim: Option<&str>,
    hoje: &str,
) -> Result<String, String> {
    chamar(
        "criar_sprint",
        Args::novo()
            .texto("vaultPath", vault_path)
            .texto("slug", slug)
            .texto("nome", nome)
            .texto("objetivo", objetivo)
            .serde("inicio", &inicio)
            .serde("fim", &fim)
            .texto("hoje", hoje),
    )
    .await
}

pub async fn iniciar_sprint(vault_path: &str, caminho: &str) -> Result<(), String> {
    chamar_sem_retorno("iniciar_sprint", Args::novo().texto("vaultPath", vault_path).texto("caminho", caminho)).await
}

pub async fn encerrar_sprint(
    vault_path: &str,
    caminho: &str,
    destino: anotadinho_core::sprint::DestinoDasPendentes,
) -> Result<anotadinho_core::sprint::Encerramento, String> {
    chamar(
        "encerrar_sprint",
        Args::novo().texto("vaultPath", vault_path).texto("caminho", caminho).serde("destino", &destino),
    )
    .await
}

pub async fn mudar_sprint_da_tarefa(vault_path: &str, caminho: &str, sprint: Option<u32>) -> Result<(), String> {
    chamar_sem_retorno(
        "mudar_sprint_da_tarefa",
        Args::novo().texto("vaultPath", vault_path).texto("caminho", caminho).serde("sprint", &sprint),
    )
    .await
}

pub async fn mudar_etapa_tarefa(
    vault_path: &str,
    caminho: &str,
    destino: anotadinho_core::projeto::EtapaTarefa,
) -> Result<String, String> {
    chamar(
        "mudar_etapa_tarefa",
        Args::novo().texto("vaultPath", vault_path).texto("caminho", caminho).serde("destino", &destino),
    )
    .await
}

/// As permissões de escrita do agente (ciclo 427).
pub async fn ler_permissoes(
    vault_path: &str,
) -> Result<anotadinho_core::permissoes::Permissoes, String> {
    chamar("ler_permissoes", Args::novo().texto("vaultPath", vault_path)).await
}

pub async fn gravar_permissoes(
    vault_path: &str,
    permissoes: &anotadinho_core::permissoes::Permissoes,
) -> Result<(), String> {
    chamar_sem_retorno(
        "gravar_permissoes",
        Args::novo().texto("vaultPath", vault_path).serde("permissoes", permissoes),
    )
    .await
}

/// O registro de execuções do agente (ciclo 427).
pub async fn listar_execucoes(
    vault_path: &str,
) -> Result<Vec<anotadinho_core::execucao::Execucao>, String> {
    chamar("listar_execucoes", Args::novo().texto("vaultPath", vault_path)).await
}

/// O registro de decisões sobre propostas (ciclo 427).
pub async fn listar_decisoes(
    vault_path: &str,
) -> Result<Vec<anotadinho_core::decisao::Decisao>, String> {
    chamar("listar_decisoes", Args::novo().texto("vaultPath", vault_path)).await
}

/// Aplica a proposta com o conteúdo escolhido — trechos ou texto
/// editado (ciclo 424).
pub async fn aplicar_proposta_parcial(
    vault_path: &str,
    id: &str,
    conteudo: &str,
) -> Result<String, String> {
    chamar_texto(
        "aplicar_proposta_parcial",
        Args::novo().texto("vaultPath", vault_path).texto("id", id).texto("conteudo", conteudo),
    )
    .await
}

/// Registra a decisão tomada sobre uma proposta (ciclo 424).
pub async fn registrar_decisao(
    vault_path: &str,
    decisao: &anotadinho_core::decisao::Decisao,
) -> Result<(), String> {
    chamar_sem_retorno(
        "registrar_decisao",
        Args::novo().texto("vaultPath", vault_path).serde("decisao", decisao),
    )
    .await
}

pub async fn aplicar_proposta(vault_path: &str, id: &str) -> Result<String, String> {
    chamar_proposta("aplicar_proposta", vault_path, id).await
}

/// Descarta uma proposta.
/// Descarta uma proposta. Não devolve nada — e é por isso que NÃO passa
/// pelo `chamar_proposta`: ele exige texto na resposta, e o `null` de um
/// comando sem retorno virava "a resposta não é texto" DEPOIS de a
/// recusa já ter acontecido. O erro falso escondia a decisão que deveria
/// ter sido registrada (achado ao testar a janela, ciclo 439).
pub async fn recusar_proposta(vault_path: &str, id: &str) -> Result<(), String> {
    chamar_sem_retorno(
        "recusar_proposta",
        Args::novo().texto("vaultPath", vault_path).texto("id", id),
    )
    .await
}

async fn chamar_proposta(cmd: &str, vault_path: &str, id: &str) -> Result<String, String> {
    chamar_texto(cmd, Args::novo().texto("vaultPath", vault_path).texto("id", id)).await
}

/// Prepara uma pasta pra ser um vault (ciclo 233). Devolve os caminhos
/// criados; o que já existia é deixado em paz.
pub async fn criar_vault(vault_path: &str) -> Result<Vec<String>, String> {
    // O dia do frontend, como todo relógio da janela (ciclo 479).
    let agora = crate::state::agora_legivel();
    let hoje = agora.split(' ').next().unwrap_or("");
    chamar("criar_vault", Args::novo().texto("vaultPath", vault_path).texto("hoje", hoje)).await
}

/// A pasta aberta ainda não tem página nenhuma? (ciclo 233)
pub async fn vault_esta_vazio(vault_path: &str) -> Result<bool, String> {
    chamar("vault_esta_vazio", Args::novo().texto("vaultPath", vault_path)).await
}

// ── sincronização na rede local (ciclo 541) ─────────────────────────

#[derive(Debug, Clone, Default, PartialEq, serde::Deserialize)]
pub struct ConfigSync {
    pub ligado: bool,
    pub automatico: bool,
}

#[derive(Debug, Clone, Default, PartialEq, serde::Deserialize)]
pub struct DispositivoSync {
    pub id: String,
    pub nome: String,
}

#[derive(Debug, Clone, PartialEq, serde::Deserialize)]
pub struct ParSync {
    pub id: String,
    pub nome: String,
    pub endereco: Option<String>,
    pub ultima: Option<String>,
    pub perto: bool,
}

#[derive(Debug, Clone, PartialEq, serde::Deserialize)]
pub struct VistoSync {
    pub id: String,
    pub nome: String,
    pub endereco: String,
    pub pareado: bool,
}

#[derive(Debug, Clone, Default, PartialEq, serde::Deserialize)]
pub struct RelatorioSync {
    pub par: String,
    pub recebidos: Vec<String>,
    pub enviados: Vec<String>,
    pub apagados_aqui: Vec<String>,
    pub apagados_la: Vec<String>,
    pub mesclados: Vec<String>,
    /// Notas com trecho disputado: a versão de lá foi pra Propostas.
    #[serde(default)]
    pub propostas: Vec<String>,
    pub conflitos: Vec<String>,
    pub adiados: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq, serde::Deserialize)]
pub struct PainelSync {
    pub config: ConfigSync,
    pub eu: DispositivoSync,
    pub porta: Option<u16>,
    pub ip: Option<String>,
    pub convite: Option<(String, u64)>,
    pub pares: Vec<ParSync>,
    pub vistos: Vec<VistoSync>,
    pub ultimos: Vec<RelatorioSync>,
    pub erro: Option<String>,
    pub sincronizando: bool,
    pub atendidas: u64,
}

pub async fn sync_painel(vault_path: &str) -> Result<PainelSync, String> {
    chamar("sync_painel", Args::novo().texto("vaultPath", vault_path)).await
}

pub async fn sync_configurar(vault_path: &str, ligado: bool, automatico: bool) -> Result<PainelSync, String> {
    chamar("sync_configurar", Args::novo().texto("vaultPath", vault_path).serde("ligado", &ligado).serde("automatico", &automatico)).await
}

pub async fn sync_convidar(vault_path: &str) -> Result<String, String> {
    chamar("sync_convidar", Args::novo().texto("vaultPath", vault_path)).await
}

pub async fn sync_cancelar_convite(vault_path: &str) -> Result<(), String> {
    chamar_sem_retorno("sync_cancelar_convite", Args::novo().texto("vaultPath", vault_path)).await
}

pub async fn sync_parear(vault_path: &str, endereco: &str, codigo: &str) -> Result<String, String> {
    chamar("sync_parear", Args::novo().texto("vaultPath", vault_path).texto("endereco", endereco).texto("codigo", codigo)).await
}

pub async fn sync_agora(vault_path: &str, par: Option<&str>) -> Result<Vec<RelatorioSync>, String> {
    chamar("sync_agora", Args::novo().texto("vaultPath", vault_path).serde("par", &par)).await
}

pub async fn sync_esquecer(vault_path: &str, par: &str) -> Result<bool, String> {
    chamar("sync_esquecer", Args::novo().texto("vaultPath", vault_path).texto("par", par)).await
}

pub async fn sync_renomear(vault_path: &str, nome: &str) -> Result<PainelSync, String> {
    chamar("sync_renomear", Args::novo().texto("vaultPath", vault_path).texto("nome", nome)).await
}

// ── Voz (ciclo 549) ────────────────────────────────────────────────

#[derive(Debug, Clone, Default, PartialEq, serde::Deserialize, serde::Serialize)]
pub struct LlmLocal {
    pub url: String,
    #[serde(default)]
    pub modelo: String,
}

/// O espelho de `anotadinho_voz::Config`: vai e volta inteiro.
#[derive(Debug, Clone, Default, PartialEq, serde::Deserialize, serde::Serialize)]
pub struct ConfigVoz {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub executavel: Option<String>,
    pub modelo: String,
    pub idioma: String,
    #[serde(default)]
    pub threads: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub microfone: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub interprete: Option<LlmLocal>,
}

#[derive(Debug, Clone, PartialEq, serde::Deserialize)]
pub struct ModeloVoz {
    pub nome: String,
    pub megabytes: u32,
    pub descricao: String,
    pub baixado: bool,
}

#[derive(Debug, Clone, PartialEq, serde::Deserialize)]
pub struct PainelVoz {
    pub config: ConfigVoz,
    pub whisper: Option<String>,
    pub falta: Option<String>,
    pub modelos: Vec<ModeloVoz>,
    pub microfones: Vec<String>,
    pub gravando: bool,
    pub segundos: f32,
    pub nivel: f32,
    pub baixando: Option<(String, u64, Option<u64>)>,
    pub erro_do_download: Option<String>,
}

/// Uma ação decidida a partir da fala; o texto é o que importa aqui.
#[derive(Debug, Clone, PartialEq, serde::Deserialize)]
pub struct AcaoVoz {
    pub acao: String,
    #[serde(default)]
    pub markdown: Option<String>,
    #[serde(default)]
    pub prompt: Option<String>,
    #[serde(default)]
    pub pergunta: Option<String>,
}

#[derive(Debug, Clone, PartialEq, serde::Deserialize)]
pub struct ResultadoVoz {
    pub texto: String,
    pub acoes: Vec<AcaoVoz>,
    pub por: String,
}

pub async fn voz_painel(microfones: bool) -> Result<PainelVoz, String> {
    chamar("voz_painel", Args::novo().serde("microfones", &microfones)).await
}

pub async fn voz_configurar(config: &ConfigVoz) -> Result<PainelVoz, String> {
    chamar("voz_configurar", Args::novo().serde("config", config)).await
}

pub async fn voz_gravar() -> Result<(), String> {
    chamar_sem_retorno("voz_gravar", Args::novo()).await
}

pub async fn voz_cancelar() -> Result<(), String> {
    chamar_sem_retorno("voz_cancelar", Args::novo()).await
}

pub async fn voz_parar(destino: &str, projeto: Option<&str>) -> Result<ResultadoVoz, String> {
    chamar("voz_parar", Args::novo().texto("destino", destino).texto_opcional("projeto", projeto)).await
}

pub async fn voz_baixar(modelo: &str) -> Result<(), String> {
    chamar_sem_retorno("voz_baixar", Args::novo().texto("modelo", modelo)).await
}
