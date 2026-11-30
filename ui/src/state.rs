//! Estado global da aplicação.
//!
//! Mantém o vault atual, nome do vault, e persiste no localStorage
//! via `gloo-storage` para reabrir automaticamente na próxima sessão.

use gloo_storage::Storage;
use serde::{Deserialize, Serialize};

const KEY_VAULT_PATH: &str = "anotadinho.vault_path";
const KEY_VAULT_NAME: &str = "anotadinho.vault_name";
const KEY_AUTOSAVE_ENABLED: &str = "anotadinho.autosave_enabled";
const KEY_HOME_PAGE_PREFIX: &str = "anotadinho.home_page::";
const KEY_VIM_MODE_ENABLED: &str = "anotadinho.vim_mode_enabled";
const KEY_VIM_KEYMAP: &str = "anotadinho.vim_keymap";
const KEY_GLOBAL_KEYMAP: &str = "anotadinho.global_keymap";
const KEY_NAV_MODE_ENABLED: &str = "anotadinho.nav_mode_enabled";

/// Mapa de teclas do modo Normal do vim mode — cada ação tem UMA tecla
/// configurável. `delete_line`/`yank_line` são especiais: pressionar a
/// tecla configurada DUAS vezes seguidas confirma a ação (mesmo padrão
/// mnemônico do vim `dd`/`yy`, mas sobre a tecla que o usuário escolher,
/// não fixo em "d"/"y").
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct VimKeymap {
    pub left: String,
    pub down: String,
    pub up: String,
    pub right: String,
    pub word_forward: String,
    pub word_backward: String,
    pub line_start: String,
    pub line_end: String,
    pub doc_start: String,
    pub doc_end: String,
    pub insert_before: String,
    pub insert_after: String,
    pub open_below: String,
    pub open_above: String,
    pub delete_char: String,
    pub delete_line: String,
    pub yank_line: String,
    pub paste: String,
    pub undo: String,
}

impl Default for VimKeymap {
    fn default() -> Self {
        Self {
            left: "h".into(),
            down: "j".into(),
            up: "k".into(),
            right: "l".into(),
            word_forward: "w".into(),
            word_backward: "b".into(),
            line_start: "0".into(),
            line_end: "$".into(),
            doc_start: "g".into(),
            doc_end: "G".into(),
            insert_before: "i".into(),
            insert_after: "a".into(),
            open_below: "o".into(),
            open_above: "O".into(),
            delete_char: "x".into(),
            delete_line: "d".into(),
            yank_line: "y".into(),
            paste: "p".into(),
            undo: "u".into(),
        }
    }
}

impl VimKeymap {
    /// Lista `(rótulo, campo)` — usada pela tela de configuração de
    /// atalhos pra iterar todas as ações sem repetir os nomes na UI.
    pub fn labeled_fields(&self) -> Vec<(&'static str, &str)> {
        vec![
            ("Esquerda", &self.left),
            ("Baixo", &self.down),
            ("Cima", &self.up),
            ("Direita", &self.right),
            ("Palavra seguinte", &self.word_forward),
            ("Palavra anterior", &self.word_backward),
            ("Início da linha", &self.line_start),
            ("Fim da linha", &self.line_end),
            ("Início do documento", &self.doc_start),
            ("Fim do documento", &self.doc_end),
            ("Inserir antes do cursor", &self.insert_before),
            ("Inserir depois do cursor", &self.insert_after),
            ("Nova linha abaixo", &self.open_below),
            ("Nova linha acima", &self.open_above),
            ("Apagar caractere", &self.delete_char),
            ("Apagar linha (2x)", &self.delete_line),
            ("Copiar linha (2x)", &self.yank_line),
            ("Colar", &self.paste),
            ("Desfazer", &self.undo),
        ]
    }

    /// Atualiza o campo correspondente ao rótulo (mesmos rótulos de
    /// `labeled_fields`). Não faz nada se o rótulo não existir.
    pub fn set_by_label(&mut self, label: &str, key: String) {
        match label {
            "Esquerda" => self.left = key,
            "Baixo" => self.down = key,
            "Cima" => self.up = key,
            "Direita" => self.right = key,
            "Palavra seguinte" => self.word_forward = key,
            "Palavra anterior" => self.word_backward = key,
            "Início da linha" => self.line_start = key,
            "Fim da linha" => self.line_end = key,
            "Início do documento" => self.doc_start = key,
            "Fim do documento" => self.doc_end = key,
            "Inserir antes do cursor" => self.insert_before = key,
            "Inserir depois do cursor" => self.insert_after = key,
            "Nova linha abaixo" => self.open_below = key,
            "Nova linha acima" => self.open_above = key,
            "Apagar caractere" => self.delete_char = key,
            "Apagar linha (2x)" => self.delete_line = key,
            "Copiar linha (2x)" => self.yank_line = key,
            "Colar" => self.paste = key,
            "Desfazer" => self.undo = key,
            _ => {}
        }
    }
}

/// Mapa de atalhos do app inteiro (ciclo 105) — cada ação tem UMA
/// tecla, sempre combinada com Ctrl/Cmd (mesma convenção de TODOS os
/// atalhos globais já existentes hoje: Ctrl+N, Ctrl+K, Ctrl+B, Ctrl+W,
/// Ctrl+S, Ctrl+Z). String vazia = sem atalho atribuído. Reusa o mesmo
/// `KeymapCaptureModal` genérico (ciclo 104) do `VimKeymap` — por isso
/// o valor capturado é só a tecla crua (`e.key()`), sem compor
/// modificador; o Ctrl é sempre implícito no DISPATCHER
/// (`app.rs::onkeydown`), nunca guardado no valor.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GlobalKeymap {
    pub new_page: String,
    pub new_folder: String,
    pub toggle_theme: String,
    pub toggle_sidebar: String,
    pub today: String,
    pub view_tags: String,
    pub view_assets: String,
    pub open_palette: String,
    pub save: String,
    pub close_tab: String,
    pub next_tab: String,
    pub prev_tab: String,
    pub undo: String,
    pub redo: String,
    pub toggle_vim_mode: String,
    /// Foca a sidebar pra navegar por teclado — ação já cadastrada
    /// aqui, mas o COMPORTAMENTO (destacar item + setas) só chega no
    /// ciclo 106. Sem tecla configurada nesta v1 (vazio).
    pub focus_sidebar: String,
    /// Mesma ideia de `focus_sidebar`, mas pro editor — comportamento
    /// completo é responsabilidade de ciclos futuros.
    pub focus_editor: String,
    /// Liga/desliga a CAPACIDADE do modo de navegação hierárquico
    /// (ciclo 133) — mesmo padrão de `toggle_vim_mode`. Enquanto
    /// ligado, a primeira seta pressionada fora de um campo de texto
    /// já inicia uma sessão de navegação (Enter/Backspace/Escape são
    /// fixos dentro da sessão, não remapeáveis aqui — ver
    /// `ui/src/nav_mode.rs`).
    pub toggle_nav_mode: String,
    /// Salta o foco pro PRÓXIMO embed inline da página e abre uma
    /// sessão de navegação dentro dele (ciclo 165) — é o caminho de
    /// teclado pra alcançar kanban/consulta/cronograma sem Tab às
    /// cegas por todos os botões do embed anterior.
    pub next_embed: String,
    /// Mesma coisa, pro embed anterior.
    pub prev_embed: String,
}

impl Default for GlobalKeymap {
    fn default() -> Self {
        Self {
            // Atalhos que já existiam hoje — MESMA tecla, pra não mudar
            // nada sem o usuário mexer (Ctrl+P como alias de Ctrl+K foi
            // descontinuado: v1 é uma tecla por ação, ver Notas do
            // ciclo 105).
            new_page: "n".into(),
            open_palette: "k".into(),
            toggle_sidebar: "b".into(),
            next_tab: "w".into(),
            save: "s".into(),
            undo: "z".into(),
            // Ctrl+Shift+Z (refazer) não é representável neste esquema
            // de "uma tecla + Ctrl implícito" — Ctrl+Y é a convenção
            // alternativa de "refazer" mais comum (Word/VSCode/etc).
            redo: "y".into(),
            // Ciclo 130: as 10 ações abaixo nasceram sem tecla (ciclo
            // 105 preferiu não arriscar uma colisão escolhida às
            // pressas) — preenchidas agora com um mapeamento pensado
            // pra quem já usa neovim no dia a dia (motivado pelo pedido
            // do usuário; ver a config real dele — `harpoon.lua`,
            // `neo-tree.lua`, `bufferline.lua`, `keymaps.lua` — usada
            // como referência pras escolhas abaixo). Evita
            // deliberadamente 'a'/'c'/'v'/'x' (select-all/copy/paste/
            // cut nativos do editor de texto — colidiriam de verdade
            // dentro do `contenteditable`, diferente de atalhos tipo
            // Ctrl+N/Ctrl+F que só existem em CHROME de navegador, que
            // o WebView do Tauri não tem).
            //
            // "f" = Folder — mesma inicial do rótulo em português
            // ("nova pasta") e do conceito em si.
            new_folder: "f".into(),
            // "t" = Theme.
            toggle_theme: "t".into(),
            // "d" = Day — jornal/página do dia.
            today: "d".into(),
            // "g" = taG — mnemônico mais fraco (letras óbvias já
            // ocupadas), mas livre e fácil de lembrar por associação.
            view_tags: "g".into(),
            // "u" = sem mnemônico forte disponível pra "Assets" nesse
            // alfabeto já quase todo ocupado — só a letra livre que
            // sobrou, documentado aqui pra não parecer acidental.
            view_assets: "u".into(),
            // "q" = mesmo "q" do `:q` do vim (fecha o buffer/janela
            // atual) — a aba aqui é o equivalente mais próximo de um
            // buffer.
            close_tab: "q".into(),
            // "h" = mesma semântica de "esquerda/voltar" do `h` de
            // movimento do vim (par conceitual do `next_tab` = "w",
            // não literalmente h/l porque "w" já era o padrão
            // existente antes deste ciclo).
            prev_tab: "h".into(),
            // "m" = Modal (vim mode é edição modal).
            toggle_vim_mode: "m".into(),
            // "e" = Explorer — o `<C-n>` do neovim do usuário abre o
            // Neo-tree (árvore de arquivos); "n" já está ocupado aqui
            // por "Nova página", então usa o mnemônico em inglês do
            // que a árvore DE FATO é (um "explorer" de arquivos) em
            // vez da tecla literal dele.
            focus_sidebar: "e".into(),
            // "l" = tecla EXATA que o usuário já usa no próprio
            // `keymaps.lua` pra "mover o foco pra janela da direita"
            // (`<C-l>` → `<C-w><C-l>`) — no Anotadinho, sidebar fica à
            // esquerda e o editor à direita, mesma geometria mental.
            focus_editor: "l".into(),
            // "." e "," = o par de "avançar/voltar" mais neutro que
            // sobrou (o alfabeto já estava quase todo ocupado) e que
            // não colide com edição de texto dentro do
            // `contenteditable`, diferente de qualquer letra.
            next_embed: ".".into(),
            prev_embed: ",".into(),
            // "j" — "r" (ciclo 133) foi trocado por causa de um bug
            // real relatado pelo usuário: Ctrl+R não disparava o
            // atalho, quase certamente porque o WebKitGTK (motor do
            // Tauri no Linux) já reserva Ctrl+R pra "recarregar" a
            // nível de engine, antes até de chegar no JS da página —
            // diferente do Ctrl+N (testado nesta mesma sessão e
            // confirmado inofensivo) porque "recarregar" é uma
            // convenção de fato universal de qualquer coisa baseada
            // em WebView/browser, não só chrome de navegador. "j" não
            // tem convenção conhecida nesse nível nem colide com
            // atalhos nativos de edição de texto (cut/copy/paste/
            // select-all/bold/italic/underline — ver comentário do
            // `new_folder` acima); conexão fraca com "j" = baixo no
            // vim, ao menos soa como "mover/navegar".
            toggle_nav_mode: "j".into(),
        }
    }
}

impl GlobalKeymap {
    /// Lista `(rótulo, tecla)` — mesmo papel de `VimKeymap::labeled_fields`.
    pub fn labeled_fields(&self) -> Vec<(&'static str, &str)> {
        vec![
            ("Nova página", &self.new_page),
            ("Nova pasta", &self.new_folder),
            ("Alternar tema", &self.toggle_theme),
            ("Alternar sidebar", &self.toggle_sidebar),
            ("Ir pra Hoje", &self.today),
            ("Ver Tags", &self.view_tags),
            ("Ver Assets", &self.view_assets),
            ("Abrir paleta de comandos", &self.open_palette),
            ("Salvar", &self.save),
            ("Fechar aba atual", &self.close_tab),
            ("Próxima aba", &self.next_tab),
            ("Aba anterior", &self.prev_tab),
            ("Desfazer", &self.undo),
            ("Refazer", &self.redo),
            ("Alternar vim mode", &self.toggle_vim_mode),
            ("Focar sidebar", &self.focus_sidebar),
            ("Focar editor", &self.focus_editor),
            ("Alternar modo de navegação", &self.toggle_nav_mode),
            ("Próximo embed", &self.next_embed),
            ("Embed anterior", &self.prev_embed),
        ]
    }

    /// Atualiza o campo correspondente ao rótulo. Não faz nada se o
    /// rótulo não existir.
    pub fn set_by_label(&mut self, label: &str, key: String) {
        match label {
            "Nova página" => self.new_page = key,
            "Nova pasta" => self.new_folder = key,
            "Alternar tema" => self.toggle_theme = key,
            "Alternar sidebar" => self.toggle_sidebar = key,
            "Ir pra Hoje" => self.today = key,
            "Ver Tags" => self.view_tags = key,
            "Ver Assets" => self.view_assets = key,
            "Abrir paleta de comandos" => self.open_palette = key,
            "Salvar" => self.save = key,
            "Fechar aba atual" => self.close_tab = key,
            "Próxima aba" => self.next_tab = key,
            "Aba anterior" => self.prev_tab = key,
            "Desfazer" => self.undo = key,
            "Refazer" => self.redo = key,
            "Alternar vim mode" => self.toggle_vim_mode = key,
            "Focar sidebar" => self.focus_sidebar = key,
            "Focar editor" => self.focus_editor = key,
            "Alternar modo de navegação" => self.toggle_nav_mode = key,
            "Próximo embed" => self.next_embed = key,
            "Embed anterior" => self.prev_embed = key,
            _ => {}
        }
    }
}

/// Ação de editor disparada de fora dele (GlobalKeymap, ciclo 105) —
/// usada como "ponte" pra `App` conseguir mandar Salvar/Desfazer/Refazer
/// pro `Editor` mesmo quando o foco de teclado não está dentro do
/// contenteditable (onde o atalho local — Ctrl+S/Ctrl+Z — já funciona
/// direto, sem precisar dessa ponte).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum GlobalEditorAction {
    /// Salva a página atual.
    Save,
    /// Desfaz a última edição.
    Undo,
    /// Refaz a última edição desfeita.
    Redo,
}

/// Estado da aplicação.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct AppState {
    /// Vault aberto (None = nenhum).
    pub vault_path: Option<String>,
    /// Nome do vault (nome do diretório).
    pub vault_name: Option<String>,
}

impl AppState {
    /// Cria um estado novo vazio.
    pub fn new() -> Self {
        Self::default()
    }
}

/// Salva o path do vault no localStorage.
pub fn save_vault_path(path: &str) {
    let _ = gloo_storage::LocalStorage::set(KEY_VAULT_PATH, path);
}

/// Carrega o path do vault do localStorage.
pub fn load_vault_path() -> Option<String> {
    gloo_storage::LocalStorage::get(KEY_VAULT_PATH).ok()
}

/// Salva o nome do vault no localStorage.
pub fn save_vault_name(name: &str) {
    let _ = gloo_storage::LocalStorage::set(KEY_VAULT_NAME, name);
}

/// Carrega o nome do vault do localStorage.
pub fn load_vault_name() -> Option<String> {
    gloo_storage::LocalStorage::get(KEY_VAULT_NAME).ok()
}

/// Extrai o nome do diretório de um path.
pub fn extract_name_from_path(path: &str) -> String {
    std::path::Path::new(path)
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| "vault".to_string())
}

/// Remove vault path/name do localStorage.
pub fn clear_vault() {
    let _ = gloo_storage::LocalStorage::delete(KEY_VAULT_PATH);
    let _ = gloo_storage::LocalStorage::delete(KEY_VAULT_NAME);
}

/// Salva a preferência de salvamento automático no localStorage.
pub fn save_autosave_enabled(enabled: bool) {
    let _ = gloo_storage::LocalStorage::set(KEY_AUTOSAVE_ENABLED, enabled);
}

/// Carrega a preferência de salvamento automático (padrão: ativado — sem
/// isso o usuário perdia edições ao trocar de página sem salvar antes).
pub fn load_autosave_enabled() -> bool {
    gloo_storage::LocalStorage::get(KEY_AUTOSAVE_ENABLED).unwrap_or(true)
}

/// Chave de storage da página inicial — por vault (cada vault tem a sua
/// própria página de início, guardadas separadamente pelo path do vault).
fn key_home_page(vault_path: &str) -> String {
    format!("{}{}", KEY_HOME_PAGE_PREFIX, vault_path)
}

/// Marca `page_path` como a página inicial deste vault — aberta
/// automaticamente ao abrir o vault (ver `App`).
pub fn save_home_page(vault_path: &str, page_path: &str) {
    let _ = gloo_storage::LocalStorage::set(key_home_page(vault_path), page_path);
}

/// Path da página inicial deste vault, se alguma tiver sido definida.
pub fn load_home_page(vault_path: &str) -> Option<String> {
    gloo_storage::LocalStorage::get(key_home_page(vault_path)).ok()
}

/// Remove a página inicial deste vault.
pub fn clear_home_page(vault_path: &str) {
    let _ = gloo_storage::LocalStorage::delete(key_home_page(vault_path));
}

/// A última página aberta de cada tipo neste vault (ciclo 533), pros
/// atalhos da lateral.
pub fn load_ultimos(vault_path: &str) -> std::collections::BTreeMap<String, String> {
    gloo_storage::LocalStorage::get(format!("anotadinho.ultimos::{vault_path}")).unwrap_or_default()
}

pub fn lembrar_ultimo(vault_path: &str, tipo: &str, path: &str) {
    let mut ultimos = load_ultimos(vault_path);
    ultimos.insert(tipo.to_string(), path.to_string());
    let _ = gloo_storage::LocalStorage::set(format!("anotadinho.ultimos::{vault_path}"), ultimos);
}

/// Salva se o vim mode está ativado.
pub fn save_vim_mode_enabled(enabled: bool) {
    let _ = gloo_storage::LocalStorage::set(KEY_VIM_MODE_ENABLED, enabled);
}

/// Carrega se o vim mode está ativado (padrão: desativado).
pub fn load_vim_mode_enabled() -> bool {
    gloo_storage::LocalStorage::get(KEY_VIM_MODE_ENABLED).unwrap_or(false)
}

/// Salva o mapa de teclas do vim mode.
pub fn save_vim_keymap(keymap: &VimKeymap) {
    let _ = gloo_storage::LocalStorage::set(KEY_VIM_KEYMAP, keymap);
}

/// Carrega o mapa de teclas do vim mode (padrão: teclas clássicas do vim).
pub fn load_vim_keymap() -> VimKeymap {
    gloo_storage::LocalStorage::get(KEY_VIM_KEYMAP).unwrap_or_default()
}

/// Salva se o modo de navegação hierárquico (ciclo 133) está ativado.
pub fn save_nav_mode_enabled(enabled: bool) {
    let _ = gloo_storage::LocalStorage::set(KEY_NAV_MODE_ENABLED, enabled);
}

/// Carrega se o modo de navegação está ativado (padrão: desativado).
pub fn load_nav_mode_enabled() -> bool {
    gloo_storage::LocalStorage::get(KEY_NAV_MODE_ENABLED).unwrap_or(false)
}

/// Salva o mapa de atalhos globais do app.
pub fn save_global_keymap(keymap: &GlobalKeymap) {
    let _ = gloo_storage::LocalStorage::set(KEY_GLOBAL_KEYMAP, keymap);
}

/// Carrega o mapa de atalhos globais do app (padrão: atalhos atuais).
pub fn load_global_keymap() -> GlobalKeymap {
    gloo_storage::LocalStorage::get(KEY_GLOBAL_KEYMAP).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn global_keymap_default_preserves_existing_shortcuts() {
        let km = GlobalKeymap::default();
        assert_eq!(km.new_page, "n");
        assert_eq!(km.open_palette, "k");
        assert_eq!(km.toggle_sidebar, "b");
        assert_eq!(km.next_tab, "w");
        assert_eq!(km.save, "s");
        assert_eq!(km.undo, "z");
    }

    #[test]
    fn global_keymap_default_binds_neovim_inspired_shortcuts() {
        // Ciclo 130: as ações que nasceram sem tecla (ciclo 105) agora
        // têm um default pensado pra quem já usa neovim — ver
        // comentários no `impl Default for GlobalKeymap` pra cada
        // mnemônico.
        let km = GlobalKeymap::default();
        assert_eq!(km.new_folder, "f");
        assert_eq!(km.toggle_theme, "t");
        assert_eq!(km.today, "d");
        assert_eq!(km.view_tags, "g");
        assert_eq!(km.view_assets, "u");
        assert_eq!(km.close_tab, "q");
        assert_eq!(km.prev_tab, "h");
        assert_eq!(km.toggle_vim_mode, "m");
        assert_eq!(km.focus_sidebar, "e");
        assert_eq!(km.focus_editor, "l");
        assert_eq!(km.toggle_nav_mode, "j");
    }

    #[test]
    fn global_keymap_default_has_no_duplicate_keys() {
        // Cada tecla do default tem que ser única — uma colisão faria
        // duas ações disparar juntas no mesmo Ctrl+tecla (o dispatcher
        // em `app.rs::onkeydown` para no primeiro `match` que bater).
        let km = GlobalKeymap::default();
        let keys: Vec<&str> = km.labeled_fields().into_iter().map(|(_, k)| k).collect();
        let mut sorted = keys.clone();
        sorted.sort();
        sorted.dedup();
        assert_eq!(sorted.len(), keys.len(), "teclas default duplicadas: {:?}", keys);
    }

    #[test]
    fn global_keymap_set_by_label_roundtrips_through_labeled_fields() {
        let mut km = GlobalKeymap::default();
        km.set_by_label("Nova pasta", "f".to_string());
        assert_eq!(km.new_folder, "f");
        let fields = km.labeled_fields();
        assert!(fields.iter().any(|(label, key)| *label == "Nova pasta" && *key == "f"));
    }

    #[test]
    fn global_keymap_set_by_label_unknown_label_is_noop() {
        let mut km = GlobalKeymap::default();
        let before = km.clone();
        km.set_by_label("Ação inexistente", "x".to_string());
        assert_eq!(km, before);
    }

    #[test]
    fn global_keymap_labeled_fields_cobre_todo_campo_configuravel() {
        // Conta explícita (em vez de um número solto): cada ação que dá
        // pra reconfigurar precisa aparecer no cheatsheet e no modal de
        // atalhos, e os dois leem daqui. Se um campo novo entrar sem
        // rótulo, ele fica invisível pro usuário — e este teste quebra.
        let km = GlobalKeymap::default();
        assert_eq!(km.labeled_fields().len(), 20);
        for (label, _) in km.labeled_fields() {
            let mut probe = GlobalKeymap::default();
            probe.set_by_label(label, "§".into());
            assert!(
                probe.labeled_fields().iter().any(|(l, v)| *l == label && *v == "§"),
                "rótulo {label} não tem par em set_by_label"
            );
        }
    }
}

// ── agente externo (ciclo 202) ───────────────────────────────────────

const CHAVE_ADAPTADOR: &str = "anotadinho.adaptador_agente";
/// Ajustes por agente, guardados na troca.
const CHAVE_ADAPTADORES: &str = "anotadinho.adaptadores_agente";

/// `"YYYY-MM-DD HH:MM"` — o carimbo das mensagens da conversa.
///
/// Fica aqui e não no core porque o core não tem relógio de propósito:
/// `js_sys::Date` no WASM e `std::time` fora dele.
pub fn agora_legivel() -> String {
    let d = js_sys::Date::new_0();
    format!(
        "{:04}-{:02}-{:02} {:02}:{:02}",
        d.get_full_year(),
        d.get_month() + 1,
        d.get_date(),
        d.get_hours(),
        d.get_minutes()
    )
}

/// Configuração do agente. Mora nas PREFERÊNCIAS, nunca no vault — uma
/// página que chegue de terceiro não pode escolher o que será executado.
pub fn load_adaptador() -> anotadinho_core::agente::Adaptador {
    let bruto = web_sys::window()
        .and_then(|w| w.local_storage().ok().flatten())
        .and_then(|s| s.get_item(CHAVE_ADAPTADOR).ok().flatten());
    bruto
        .and_then(|s| serde_json::from_str::<anotadinho_core::agente::Adaptador>(&s).ok())
        .unwrap_or_default()
        // Migração aplicada na LEITURA (ciclo 213): quem já usou o app
        // tem `timeout_s: 180` e os args antigos gravados no navegador,
        // e sem isto continuaria com o agente morto aos 3 minutos e sem
        // progresso em tempo real, sem ter como saber por quê.
        .migrado()
}

/// Grava a configuração do agente.
///
/// Grava em DOIS lugares: qual está ativo, e como aquele agente está
/// configurado. O segundo é o que faz trocar de agente e voltar não
/// apagar um caminho de binário ajustado à mão — sem isso, quem apontou
/// pro `~/.local/bin/claude` perderia o ajuste na primeira troca.
pub fn save_adaptador(a: &anotadinho_core::agente::Adaptador) {
    let Ok(json) = serde_json::to_string(a) else { return };
    let Some(store) = web_sys::window().and_then(|w| w.local_storage().ok().flatten()) else {
        return;
    };
    let _ = store.set_item(CHAVE_ADAPTADOR, &json);
    lembrar_adaptador(a);
}

/// Guarda como um agente está configurado, sem torná-lo o ativo.
///
/// Chamado com o agente que SAI, na troca. Sem isso só o recém-escolhido
/// era lembrado, e o ajuste do anterior — o caminho do binário que a
/// pessoa apontou — sumia na primeira ida e volta.
pub fn lembrar_adaptador(a: &anotadinho_core::agente::Adaptador) {
    let Some(store) = web_sys::window().and_then(|w| w.local_storage().ok().flatten()) else {
        return;
    };
    let mut conhecidos = adaptadores_conhecidos();
    conhecidos.retain(|c| c.nome != a.nome);
    conhecidos.push(a.clone());
    if let Ok(lista) = serde_json::to_string(&conhecidos) {
        let _ = store.set_item(CHAVE_ADAPTADORES, &lista);
    }
}

/// Como cada agente ficou configurado da última vez que foi usado.
pub fn adaptadores_conhecidos() -> Vec<anotadinho_core::agente::Adaptador> {
    web_sys::window()
        .and_then(|w| w.local_storage().ok().flatten())
        .and_then(|s| s.get_item(CHAVE_ADAPTADORES).ok().flatten())
        .and_then(|s| serde_json::from_str::<Vec<anotadinho_core::agente::Adaptador>>(&s).ok())
        .unwrap_or_default()
}

/// As opções pra escolher, com os ajustes de quem já foi usado.
///
/// A lista de presets é a fonte da ordem e dos nomes; o que a pessoa
/// mexeu ganha por cima. Depois deles vêm os agentes que a própria
/// pessoa criou (ciclo 239) — antes esta função só olhava para os
/// presets, então um agente novo era gravado e nunca mais aparecia.
pub fn opcoes_de_agente() -> Vec<anotadinho_core::agente::Adaptador> {
    let conhecidos = adaptadores_conhecidos();
    let ativo = load_adaptador();
    let presets = anotadinho_core::agente::Adaptador::presets();
    let nomes_de_preset: Vec<String> = presets.iter().map(|p| p.nome.clone()).collect();

    let mut opcoes: Vec<_> = presets
        .into_iter()
        .map(|preset| {
            if ativo.nome == preset.nome {
                return ativo.clone();
            }
            match conhecidos.iter().find(|c| c.nome == preset.nome) {
                // O ajuste do usuário vale, mas os args e o formato
                // vêm da migração: um preset que mudou de contrato
                // (como o Codex, que ganhou `--json`) não pode ficar
                // preso na versão velha só porque foi usado uma vez.
                Some(c) => c.clone().migrado(),
                None => preset,
            }
        })
        .collect();

    for c in conhecidos {
        if !nomes_de_preset.contains(&c.nome) {
            opcoes.push(if ativo.nome == c.nome { ativo.clone() } else { c });
        }
    }
    opcoes
}

/// Se este agente é um preset que veio com o app.
///
/// Preset não se apaga: some da lista e volta na próxima abertura, o que
/// pareceria bug. O que dá pra fazer com ele é voltar ao padrão.
pub fn e_preset(nome: &str) -> bool {
    anotadinho_core::agente::Adaptador::presets()
        .iter()
        .any(|p| p.nome == nome)
}

/// Esquece um agente criado pela pessoa.
pub fn remover_adaptador(nome: &str) {
    let Some(store) = web_sys::window().and_then(|w| w.local_storage().ok().flatten()) else {
        return;
    };
    let mut conhecidos = adaptadores_conhecidos();
    conhecidos.retain(|c| c.nome != nome);
    if let Ok(lista) = serde_json::to_string(&conhecidos) {
        let _ = store.set_item(CHAVE_ADAPTADORES, &lista);
    }
}

// ── Aparência (ciclo 253) ────────────────────────────────────────────

const KEY_APARENCIA: &str = "anotadinho.aparencia";

/// Os temas do redesign (ciclo 530).
pub const TEMA_PADRAO: &str = "anotadinho";
pub const TEMA_PADRAO_CLARO: &str = "anotadinho-claro";

/// O tema escolhido é um dos claros?
pub fn tema_e_claro(tema: &str) -> bool {
    matches!(tema, "claro" | "papel" | TEMA_PADRAO_CLARO)
}

/// O tema que vale na tela, dado o escolhido e o alternador sol/lua.
///
/// O par do redesign vai e volta nos dois sentidos: sem o caminho de
/// volta, quem escolhesse o claro na Aparência apertaria a lua e
/// continuaria no claro, com o ícone dizendo o contrário.
pub fn tema_na_tela(escolhido: &str, claro: bool) -> &str {
    match (escolhido, claro) {
        (TEMA_PADRAO, true) => TEMA_PADRAO_CLARO,
        (TEMA_PADRAO_CLARO, false) => TEMA_PADRAO,
        (t, true) if !tema_e_claro(t) => "claro",
        (t, _) => t,
    }
}

/// As três escolhas de aparência, juntas num registro só.
///
/// Preferência do APP, não conteúdo (RNF2 da spec): mora no
/// `localStorage`, nunca no vault. Um tema no vault viraria diff em toda
/// máquina que abrisse a mesma pasta.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Aparencia {
    /// Id do tema — vira `data-theme` no `<html>`.
    pub tema: String,
    /// Id da cor de destaque, ou vazio pra usar a do tema.
    pub destaque: String,
    /// Id do estilo de botão — vira `data-botoes` no `<html>`.
    pub botoes: String,
    /// Teto de tokens estimados do contexto (ciclo 423, como na TUI);
    /// `0` desliga o aviso e a poda.
    #[serde(default = "teto_padrao")]
    pub teto_de_contexto: usize,
    /// Quantas execuções do agente rodam em paralelo (ciclo 429); o
    /// resto espera na fila. `0` = sem limite.
    #[serde(default = "limite_padrao")]
    pub limite_de_agentes: usize,
}

fn limite_padrao() -> usize {
    anotadinho_core::fila::LIMITE_PADRAO
}

fn teto_padrao() -> usize {
    40_000
}

impl Default for Aparencia {
    fn default() -> Self {
        Self {
            tema: TEMA_PADRAO.into(),
            destaque: String::new(),
            botoes: "arredondado".into(),
            teto_de_contexto: teto_padrao(),
            limite_de_agentes: limite_padrao(),
        }
    }
}

/// Um tema oferecido pela tela de aparência.
///
/// `amostra` são as três cores que a prévia mostra (fundo, texto,
/// destaque) — é o que deixa escolher SEM aplicar (RF2).
pub struct TemaOferecido {
    pub id: &'static str,
    pub nome: &'static str,
    pub amostra: [&'static str; 3],
}

/// Os temas disponíveis.
///
/// Todos foram escolhidos com contraste de leitura suficiente entre
/// texto e fundo (RNF1) — não é possível escolher uma combinação
/// ilegível porque não existe uma na lista. Tema escrito pelo usuário é
/// fora de escopo justamente por isso: aí a garantia acabaria.
pub const TEMAS: &[TemaOferecido] = &[
    // O padrão (ciclo 530).
    TemaOferecido {
        id: TEMA_PADRAO,
        nome: "Anotadinho",
        amostra: ["#101317", "#EAECF2", "#8689F4"],
    },
    TemaOferecido {
        id: TEMA_PADRAO_CLARO,
        nome: "Anotadinho claro",
        amostra: ["#F5F5F3", "#1B1D22", "#5B5CDA"],
    },
    TemaOferecido {
        id: "mocha",
        nome: "Catppuccin Mocha",
        amostra: ["#1E1E2E", "#CDD6F4", "#89B4FA"],
    },
    TemaOferecido {
        id: "escuro",
        nome: "Escuro",
        amostra: ["#272930", "#E4E8F5", "#00B5FF"],
    },
    TemaOferecido {
        id: "claro",
        nome: "Claro",
        amostra: ["#FFFFFF", "#21232A", "#00B5FF"],
    },
    TemaOferecido {
        id: "papel",
        nome: "Papel",
        amostra: ["#F6F1E7", "#2B2924", "#A2612F"],
    },
    TemaOferecido {
        id: "contraste",
        nome: "Alto contraste",
        amostra: ["#000000", "#FFFFFF", "#4DD2FF"],
    },
];

/// Cores de destaque, aplicáveis por cima de qualquer tema (RF3).
pub const DESTAQUES: &[(&str, &str, &str)] = &[
    ("azul", "Azul", "#00B5FF"),
    ("roxo", "Roxo", "#9327FF"),
    ("verde", "Verde", "#1FA97C"),
    ("ambar", "Âmbar", "#DB7E21"),
    ("rosa", "Rosa", "#E7418C"),
];

/// A cor do texto sobre um destaque escolhido (ciclo 539): a que contrasta
/// mais, pela luminância relativa do WCAG.
pub fn texto_sobre(hex: &str) -> &'static str {
    let canal = |i: usize| {
        let v = hex.get(i..i + 2).and_then(|p| u8::from_str_radix(p, 16).ok()).unwrap_or(0) as f32 / 255.0;
        if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
    };
    let l = 0.2126 * canal(1) + 0.7152 * canal(3) + 0.0722 * canal(5);
    // Onde o contraste com preto passa o com branco.
    if l > 0.179 { "black" } else { "white" }
}

#[cfg(test)]
mod testes_do_destaque {
    #[test]
    fn o_texto_sobre_o_destaque_contrasta() {
        assert_eq!(super::texto_sobre("#9327FF"), "white");
        assert_eq!(super::texto_sobre("#DB7E21"), "black");
        assert_eq!(super::texto_sobre("#FFFFFF"), "black");
        assert_eq!(super::texto_sobre("#000000"), "white");
    }
}

/// Estilos de botão (RF4).
pub const BOTOES: &[(&str, &str)] = &[
    ("arredondado", "Arredondado"),
    ("reto", "Reto"),
    ("pilula", "Pílula"),
];

pub fn load_aparencia() -> Aparencia {
    // Migra a preferência antiga (`anotadinho.theme` = light/dark), pra
    // quem já tinha escolhido claro não voltar pro escuro sozinho.
    if let Ok(a) = gloo_storage::LocalStorage::get::<Aparencia>(KEY_APARENCIA) {
        return a;
    }
    let antigo: Option<String> = gloo_storage::LocalStorage::get("anotadinho.theme").ok();
    Aparencia {
        tema: if antigo.as_deref() == Some("light") {
            TEMA_PADRAO_CLARO.into()
        } else {
            TEMA_PADRAO.into()
        },
        ..Default::default()
    }
}

pub fn save_aparencia(a: &Aparencia) {
    let _ = gloo_storage::LocalStorage::set(KEY_APARENCIA, a);
}
