//! Testes de integração do binário `anotadinho-cli` — chama o binário
//! de verdade (via `assert_cmd`) contra um vault temporário, pra
//! garantir que o parsing de argumentos + saída no stdout/stderr/exit
//! code funcionam de ponta a ponta (não só a lógica de `anotadinho-ipc`,
//! que já tem seus próprios testes).

use std::fs;

use assert_cmd::Command;
use predicates::prelude::PredicateBooleanExt;
use tempfile::TempDir;

fn setup_vault() -> TempDir {
    let dir = TempDir::new().expect("cria temp dir");
    fs::create_dir_all(dir.path().join("pages")).unwrap();
    fs::create_dir_all(dir.path().join("pages/specs")).unwrap();
    fs::create_dir_all(dir.path().join("templates")).unwrap();
    fs::write(
        dir.path().join("pages/alpha.md"),
        "---\ntitle: Alpha\n---\nConteúdo da página alpha.\n",
    )
    .unwrap();
    fs::write(
        dir.path().join("pages/specs/minha-spec.md"),
        "---\ntitle: Minha Spec\nstatus: backlog\npriority: alta\ntags:\n- spec\n---\n# Minha Spec\n",
    )
    .unwrap();
    fs::write(
        dir.path().join("templates/spec.md"),
        "---\ntitle: {{title}}\nstatus: draft\n---\n# {{title}}\n",
    )
    .unwrap();
    dir
}

#[test]
fn list_pages_prints_one_line_per_page() {
    let dir = setup_vault();
    Command::cargo_bin("anotadinho-cli")
        .unwrap()
        .args(["--vault", dir.path().to_str().unwrap(), "list-pages"])
        .assert()
        .success()
        .stdout(predicates::str::contains("alpha"));
}

#[test]
fn list_pages_json_emits_valid_json() {
    let dir = setup_vault();
    let output = Command::cargo_bin("anotadinho-cli")
        .unwrap()
        .args(["--vault", dir.path().to_str().unwrap(), "--json", "list-pages"])
        .output()
        .unwrap();
    assert!(output.status.success());
    let parsed: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert!(parsed.is_array());
    assert_eq!(parsed[0]["title"], "alpha");
}

#[test]
fn read_prints_raw_content() {
    let dir = setup_vault();
    Command::cargo_bin("anotadinho-cli")
        .unwrap()
        .args(["--vault", dir.path().to_str().unwrap(), "read", "pages/alpha.md"])
        .assert()
        .success()
        .stdout(predicates::str::contains("Conteúdo da página alpha."));
}

#[test]
fn ver_desenha_a_estrutura_com_o_conteudo_dos_embeds() {
    // O que este teste prova é o porte: uma página com kanban sai
    // desenhada num terminal, sem DOM nenhum, pela MESMA árvore que a
    // janela navega. Até o ciclo 283 o embed era folha vazia e o
    // desenho parava na borda dele.
    let dir = setup_vault();
    fs::write(
        dir.path().join("pages/board.md"),
        "---\ntitle: Board\n---\n# Trabalho\n\n{{ type: \"kanban\" }}\ncolumns:\n- Backlog\nitems:\n- title: Card A\n  column: Backlog\n{{ /kanban }}\n\nfim\n",
    )
    .unwrap();

    Command::cargo_bin("anotadinho-cli")
        .unwrap()
        .args(["--vault", dir.path().to_str().unwrap(), "ver", "pages/board.md"])
        .assert()
        .success()
        .stdout(predicates::str::contains("h1 Trabalho"))
        .stdout(predicates::str::contains("[kanban]"))
        .stdout(predicates::str::contains("column Backlog"))
        .stdout(predicates::str::contains("card Card A"))
        .stdout(predicates::str::contains("¶ fim"));
}

#[test]
fn read_missing_page_fails_with_nonzero_exit() {
    let dir = setup_vault();
    Command::cargo_bin("anotadinho-cli")
        .unwrap()
        .args(["--vault", dir.path().to_str().unwrap(), "read", "pages/nao-existe.md"])
        .assert()
        .failure()
        .stderr(predicates::str::contains("erro:"));
}

#[test]
fn search_finds_page_by_content() {
    let dir = setup_vault();
    Command::cargo_bin("anotadinho-cli")
        .unwrap()
        .args(["--vault", dir.path().to_str().unwrap(), "search", "alpha"])
        .assert()
        .success()
        .stdout(predicates::str::contains("pages/alpha.md"));
}

#[test]
fn export_concatenates_pages() {
    let dir = setup_vault();
    Command::cargo_bin("anotadinho-cli")
        .unwrap()
        .args(["--vault", dir.path().to_str().unwrap(), "export"])
        .assert()
        .success()
        .stdout(predicates::str::contains("Conteúdo da página alpha."));
}

#[test]
fn list_templates_finds_template() {
    let dir = setup_vault();
    Command::cargo_bin("anotadinho-cli")
        .unwrap()
        .args(["--vault", dir.path().to_str().unwrap(), "list-templates"])
        .assert()
        .success()
        .stdout(predicates::str::contains("templates/spec.md"));
}

#[test]
fn list_pages_filters_by_folder() {
    let dir = setup_vault();
    let output = Command::cargo_bin("anotadinho-cli")
        .unwrap()
        .args(["--vault", dir.path().to_str().unwrap(), "list-pages", "--folder", "pages/specs"])
        .output()
        .unwrap();
    let stdout = String::from_utf8(output.stdout).unwrap();
    assert!(stdout.contains("minha-spec"));
    assert!(!stdout.contains("alpha"));
}

#[test]
fn list_pages_filters_by_tag() {
    let dir = setup_vault();
    let output = Command::cargo_bin("anotadinho-cli")
        .unwrap()
        .args(["--vault", dir.path().to_str().unwrap(), "list-pages", "--tag", "spec"])
        .output()
        .unwrap();
    let stdout = String::from_utf8(output.stdout).unwrap();
    assert!(stdout.contains("minha-spec"));
    assert!(!stdout.contains("alpha.md"));
}

#[test]
fn list_pages_filters_by_status_and_priority_combined() {
    let dir = setup_vault();
    let output = Command::cargo_bin("anotadinho-cli")
        .unwrap()
        .args([
            "--vault", dir.path().to_str().unwrap(), "list-pages",
            "--status", "backlog", "--priority", "alta",
        ])
        .output()
        .unwrap();
    let stdout = String::from_utf8(output.stdout).unwrap();
    assert!(stdout.contains("minha-spec"));

    let output_no_match = Command::cargo_bin("anotadinho-cli")
        .unwrap()
        .args(["--vault", dir.path().to_str().unwrap(), "list-pages", "--status", "done"])
        .output()
        .unwrap();
    assert!(String::from_utf8(output_no_match.stdout).unwrap().trim().is_empty());
}

#[test]
fn set_property_updates_existing_field_preserves_body() {
    let dir = setup_vault();
    Command::cargo_bin("anotadinho-cli")
        .unwrap()
        .args([
            "--vault", dir.path().to_str().unwrap(), "set-property",
            "pages/specs/minha-spec.md", "status", "in-progress",
        ])
        .assert()
        .success();
    let content = fs::read_to_string(dir.path().join("pages/specs/minha-spec.md")).unwrap();
    assert!(content.contains("status: in-progress"));
    assert!(content.contains("# Minha Spec"));
    assert!(!content.contains("status: backlog"));
}

#[test]
fn set_property_adds_new_key_without_touching_others() {
    let dir = setup_vault();
    Command::cargo_bin("anotadinho-cli")
        .unwrap()
        .args([
            "--vault", dir.path().to_str().unwrap(), "set-property",
            "pages/specs/minha-spec.md", "owner", "elis",
        ])
        .assert()
        .success();
    let content = fs::read_to_string(dir.path().join("pages/specs/minha-spec.md")).unwrap();
    assert!(content.contains("owner: elis"));
    assert!(content.contains("status: backlog"));
    assert!(content.contains("priority: alta"));
}

#[test]
fn new_from_template_creates_page_and_prints_path() {
    let dir = setup_vault();
    let output = Command::cargo_bin("anotadinho-cli")
        .unwrap()
        .args([
            "--vault",
            dir.path().to_str().unwrap(),
            "new-from-template",
            "templates/spec.md",
            "Minha Spec",
        ])
        .output()
        .unwrap();
    assert!(output.status.success());
    let printed_path = String::from_utf8(output.stdout).unwrap().trim().to_string();
    assert_eq!(printed_path, "pages/minha-spec.md");
    let content = fs::read_to_string(dir.path().join(&printed_path)).unwrap();
    assert!(content.contains("title: Minha Spec"));
    assert!(content.contains("# Minha Spec"));
}

// ── embed (ciclo 157) ────────────────────────────────────────────────

/// Vault com uma página que tem markdown ao redor de DOIS embeds — é o
/// entorno que precisa sobreviver a toda escrita.
fn setup_embed_vault() -> TempDir {
    let dir = TempDir::new().expect("cria temp dir");
    fs::create_dir_all(dir.path().join("pages")).unwrap();
    fs::write(
        dir.path().join("pages/painel.md"),
        concat!(
            "---\ntitle: Painel\n---\n",
            "# Antes\n\n",
            "Texto que não pode sumir.\n\n",
            "{{ type: \"kanban\" }}\n",
            "columns:\n- Backlog\n- Done\n",
            "items:\n- title: Card 1\n  column: Backlog\n",
            "{{ /kanban }}\n\n",
            "Texto do meio.\n\n",
            "{{ type: \"calendar\" }}\n",
            "entries:\n- date: '2026-08-01'\n  title: Evento\n",
            "{{ /calendar }}\n\n",
            "Texto do fim.\n",
        ),
    )
    .unwrap();
    dir
}

fn cli(dir: &TempDir) -> Command {
    let mut cmd = Command::cargo_bin("anotadinho-cli").unwrap();
    cmd.args(["--vault", dir.path().to_str().unwrap()]);
    cmd
}

#[test]
fn embed_list_mostra_indice_tipo_e_resumo() {
    let dir = setup_embed_vault();
    cli(&dir)
        .args(["embed", "list", "pages/painel.md"])
        .assert()
        .success()
        .stdout(predicates::str::contains("0\tkanban"))
        .stdout(predicates::str::contains("1\tcalendar"))
        .stdout(predicates::str::contains("1 card(s)"));
}

#[test]
fn embed_get_devolve_o_conteudo_do_embed() {
    let dir = setup_embed_vault();
    cli(&dir)
        .args(["embed", "get", "pages/painel.md", "1"])
        .assert()
        .success()
        .stdout(predicates::str::contains("title: Evento"));
}

#[test]
fn embed_get_seguido_de_set_e_idempotente() {
    // Regressão de formatação: o mesmo tipo de bug dos ciclos 076/078/111
    // — se `set` normalizasse diferente do que `get` devolve, toda
    // escrita de agente sujaria o `git diff` de graça (ou pior, cresceria
    // o arquivo com uma linha em branco a cada rodada).
    //
    // A primeira escrita normaliza o arquivo (aspas de YAML, espaçamento
    // do wrapper) — isso é esperado, qualquer escrita pelo app faz o
    // mesmo. O que este teste garante é que da segunda em diante NADA
    // muda.
    let dir = setup_embed_vault();
    let page = dir.path().join("pages/painel.md");

    let roundtrip = |dir: &TempDir| {
        let out = cli(dir)
            .args(["embed", "get", "pages/painel.md", "0"])
            .output()
            .unwrap();
        let tmp = dir.path().join("body.yaml");
        fs::write(&tmp, out.stdout).unwrap();
        cli(dir)
            .args([
                "embed", "set", "pages/painel.md", "0", "--file",
                tmp.to_str().unwrap(),
            ])
            .assert()
            .success();
    };

    roundtrip(&dir);
    let normalized = fs::read_to_string(&page).unwrap();
    roundtrip(&dir);
    assert_eq!(fs::read_to_string(&page).unwrap(), normalized);
    // E o entorno continua lá depois das duas rodadas.
    assert!(normalized.contains("Texto que não pode sumir."));
    assert!(normalized.contains("Texto do fim."));
}

#[test]
fn embed_add_card_preserva_o_markdown_ao_redor() {
    let dir = setup_embed_vault();
    cli(&dir)
        .args([
            "embed", "add-card", "pages/painel.md", "0", "--column", "Done",
            "--title", "Card do agente",
        ])
        .assert()
        .success();

    let content = fs::read_to_string(dir.path().join("pages/painel.md")).unwrap();
    assert!(content.contains("Card do agente"));
    assert!(content.contains("title: Painel"), "frontmatter sumiu");
    assert!(content.contains("Texto que não pode sumir."));
    assert!(content.contains("Texto do meio."));
    assert!(content.contains("Texto do fim."));
    assert!(content.contains("title: Evento"), "o outro embed foi afetado");
}

#[test]
fn embed_add_event_no_calendario() {
    let dir = setup_embed_vault();
    cli(&dir)
        .args([
            "embed", "add-event", "pages/painel.md", "1", "--date", "2026-09-09",
            "--title", "Reunião",
        ])
        .assert()
        .success();
    let content = fs::read_to_string(dir.path().join("pages/painel.md")).unwrap();
    assert!(content.contains("2026-09-09"));
    assert!(content.contains("Reunião"));
}

#[test]
fn embed_add_card_em_tipo_errado_falha_sem_tocar_no_arquivo() {
    let dir = setup_embed_vault();
    let page = dir.path().join("pages/painel.md");
    let before = fs::read_to_string(&page).unwrap();

    cli(&dir)
        .args([
            "embed", "add-card", "pages/painel.md", "1", "--column", "Done",
            "--title", "X",
        ])
        .assert()
        .failure()
        .stderr(predicates::str::contains("kanban"));

    assert_eq!(fs::read_to_string(&page).unwrap(), before);
}

#[test]
fn embed_add_card_em_coluna_inexistente_falha() {
    let dir = setup_embed_vault();
    cli(&dir)
        .args([
            "embed", "add-card", "pages/painel.md", "0", "--column", "Nope",
            "--title", "X",
        ])
        .assert()
        .failure()
        .stderr(predicates::str::contains("não existe"));
}

#[test]
fn embed_indice_fora_do_intervalo_falha_com_mensagem_clara() {
    let dir = setup_embed_vault();
    cli(&dir)
        .args(["embed", "get", "pages/painel.md", "9"])
        .assert()
        .failure()
        .stderr(predicates::str::contains("2 embed(s)"));
}

#[test]
fn embed_add_row_valida_a_quantidade_de_colunas() {
    let dir = TempDir::new().unwrap();
    fs::create_dir_all(dir.path().join("pages")).unwrap();
    fs::write(
        dir.path().join("pages/tab.md"),
        concat!(
            "---\ntitle: Tab\n---\n",
            "{{ type: \"table\" }}\n",
            "| Tarefa | Status |\n| --- | --- |\n| API | done |\n",
            "{{ /table }}\n",
        ),
    )
    .unwrap();

    cli(&dir)
        .args(["embed", "add-row", "pages/tab.md", "0", "--values", "só um"])
        .assert()
        .failure()
        .stderr(predicates::str::contains("2 coluna(s)"));

    cli(&dir)
        .args(["embed", "add-row", "pages/tab.md", "0", "--values", "UI, doing"])
        .assert()
        .success();
    let content = fs::read_to_string(dir.path().join("pages/tab.md")).unwrap();
    assert!(content.contains("| UI | doing |"));
}

// ── query (ciclo 158) ────────────────────────────────────────────────

/// Vault com specs em estados diferentes + uma página com um embed de
/// consulta declarado, pro `--from-embed`.
fn setup_query_vault() -> TempDir {
    let dir = TempDir::new().expect("cria temp dir");
    fs::create_dir_all(dir.path().join("pages/specs")).unwrap();
    fs::create_dir_all(dir.path().join("pages/produto")).unwrap();
    fs::write(
        dir.path().join("pages/specs/a.md"),
        "---\ntitle: Spec A\nstatus: backlog\npriority: alta\npeso: 3\ntags:\n- spec\n---\n",
    )
    .unwrap();
    fs::write(
        dir.path().join("pages/specs/b.md"),
        "---\ntitle: Spec B\nstatus: done\npriority: baixa\npeso: 10\ntags:\n- spec\n- api\n---\n",
    )
    .unwrap();
    fs::write(
        dir.path().join("pages/specs/c.md"),
        "---\ntitle: Spec C\ntags:\n- spec\n---\n",
    )
    .unwrap();
    fs::write(
        dir.path().join("pages/produto/painel.md"),
        concat!(
            "---\ntitle: Painel\n---\n",
            "{{ type: \"query\" }}\n",
            "from: pages/specs\nwhere:\n- field: status\n  op: eq\n  value: backlog\n",
            "{{ /query }}\n",
        ),
    )
    .unwrap();
    dir
}

#[test]
fn query_filtra_por_pasta_e_condicao() {
    let dir = setup_query_vault();
    cli(&dir)
        .args(["query", "--from", "pages/specs", "--where", "status=backlog"])
        .assert()
        .success()
        .stdout(predicates::str::contains("pages/specs/a.md"))
        .stdout(predicates::str::contains("pages/specs/b.md").not());
}

#[test]
fn query_neq_inclui_pagina_sem_o_campo() {
    // O trabalho não classificado (spec sem `status`) é justamente o que
    // não pode sumir de "o que ainda não está pronto".
    let dir = setup_query_vault();
    cli(&dir)
        .args(["query", "--from", "pages/specs", "--where", "status!=done"])
        .assert()
        .success()
        .stdout(predicates::str::contains("pages/specs/a.md"))
        .stdout(predicates::str::contains("pages/specs/c.md"))
        .stdout(predicates::str::contains("pages/specs/b.md").not());
}

#[test]
fn query_operadores_de_existencia_contem_e_numerico() {
    let dir = setup_query_vault();
    cli(&dir)
        .args(["query", "--where", "priority?"])
        .assert()
        .success()
        .stdout(predicates::str::contains("pages/specs/c.md").not());

    cli(&dir)
        .args(["query", "--where", "title~spec b"])
        .assert()
        .success()
        .stdout(predicates::str::contains("pages/specs/b.md"));

    // Alfabeticamente "10" < "5"; numericamente 10 > 5.
    cli(&dir)
        .args(["query", "--where", "peso>5"])
        .assert()
        .success()
        .stdout(predicates::str::contains("pages/specs/b.md"))
        .stdout(predicates::str::contains("pages/specs/a.md").not());
}

#[test]
fn query_ordena_e_limita() {
    let dir = setup_query_vault();
    let out = cli(&dir)
        .args(["query", "--from", "pages/specs", "--sort", "peso", "--desc", "--limit", "1"])
        .output()
        .unwrap();
    let stdout = String::from_utf8(out.stdout).unwrap();
    assert_eq!(stdout.lines().count(), 1);
    assert!(stdout.contains("pages/specs/b.md"), "esperava o maior peso primeiro: {stdout}");
}

#[test]
fn query_tag_em_and() {
    let dir = setup_query_vault();
    let out = cli(&dir)
        .args(["query", "--tag", "spec", "--tag", "api"])
        .output()
        .unwrap();
    let stdout = String::from_utf8(out.stdout).unwrap();
    assert_eq!(stdout.lines().count(), 1);
    assert!(stdout.contains("pages/specs/b.md"));
}

#[test]
fn query_condicao_malformada_falha_com_mensagem_util() {
    let dir = setup_query_vault();
    cli(&dir)
        .args(["query", "--where", "status"])
        .assert()
        .failure()
        .stderr(predicates::str::contains("condição inválida"));
}

#[test]
fn query_from_embed_roda_a_consulta_declarada_na_pagina() {
    // O agente executa exatamente a view que o humano configurou.
    let dir = setup_query_vault();
    cli(&dir)
        .args(["query", "--from-embed", "pages/produto/painel.md:0"])
        .assert()
        .success()
        .stdout(predicates::str::contains("pages/specs/a.md"))
        .stdout(predicates::str::contains("pages/specs/b.md").not());
}

#[test]
fn query_from_embed_em_tipo_errado_falha() {
    let dir = setup_embed_vault();
    cli(&dir)
        .args(["query", "--from-embed", "pages/painel.md:0"])
        .assert()
        .failure()
        .stderr(predicates::str::contains("kanban"));
}

#[test]
fn query_json_usa_o_schema_do_indice() {
    let dir = setup_query_vault();
    let out = cli(&dir)
        .args(["--json", "query", "--from", "pages/specs", "--where", "status=backlog"])
        .output()
        .unwrap();
    let parsed: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert!(parsed.is_array());
    assert_eq!(parsed[0]["path"], "pages/specs/a.md");
    assert_eq!(parsed[0]["title"], "Spec A");
    assert_eq!(parsed[0]["properties"]["priority"], "alta");
}

#[test]
fn list_pages_e_query_concordam_no_mesmo_filtro() {
    // Paridade: `list-pages --status` passou a delegar pro mesmo motor
    // (ciclo 158) — se divergir, uma das duas está mentindo pro agente.
    let dir = setup_query_vault();
    let list = cli(&dir)
        .args(["list-pages", "--folder", "pages/specs", "--status", "backlog"])
        .output()
        .unwrap();
    let query = cli(&dir)
        .args(["query", "--from", "pages/specs", "--where", "status=backlog"])
        .output()
        .unwrap();
    let list_paths: Vec<&str> = String::from_utf8_lossy(&list.stdout)
        .lines()
        .filter_map(|l| l.split('\t').nth(2))
        .map(|s| Box::leak(s.to_string().into_boxed_str()) as &str)
        .collect();
    let query_paths: Vec<&str> = String::from_utf8_lossy(&query.stdout)
        .lines()
        .filter_map(|l| l.split('\t').next())
        .map(|s| Box::leak(s.to_string().into_boxed_str()) as &str)
        .collect();
    assert_eq!(list_paths, query_paths);
    assert_eq!(list_paths, vec!["pages/specs/a.md"]);
}

// ── ciclo 162: frontmatter sem campo nulo ────────────────────────────

#[test]
fn set_property_nao_introduz_chave_nova_no_frontmatter() {
    let dir = setup_vault();
    cli(&dir)
        .args(["set-property", "pages/specs/minha-spec.md", "status", "done"])
        .assert()
        .success();
    let conteudo = fs::read_to_string(dir.path().join("pages/specs/minha-spec.md")).unwrap();
    assert!(conteudo.contains("status: done"), "{conteudo}");
    assert!(!conteudo.contains("null"), "gravou campo nulo:\n{conteudo}");
    assert!(!conteudo.contains("created:"), "inventou campo:\n{conteudo}");
    assert!(conteudo.contains("# Minha Spec"), "o corpo se perdeu:\n{conteudo}");
}

// ── ciclo 169: agrupamento e agregados ───────────────────────────────

#[test]
fn query_agrupa_e_agrega() {
    let dir = setup_query_vault();
    let out = cli(&dir)
        .args([
            "query", "--from", "pages/specs", "--group-by", "status",
            "--aggregate", "count", "--aggregate", "sum:peso",
        ])
        .output()
        .unwrap();
    let stdout = String::from_utf8(out.stdout).unwrap();
    assert!(stdout.contains("# backlog (1)"), "{stdout}");
    assert!(stdout.contains("# done (1)"), "{stdout}");
    // A spec sem status vira o próprio grupo, no fim.
    assert!(stdout.contains("# sem status (1)"), "{stdout}");
    let pos_sem = stdout.find("# sem status").unwrap();
    let pos_done = stdout.find("# done").unwrap();
    assert!(pos_done < pos_sem, "o grupo sem campo devia vir por último:\n{stdout}");
    assert!(stdout.contains("soma peso: 3"), "agregado de soma errado:\n{stdout}");
}

#[test]
fn query_agregado_invalido_falha_com_mensagem_util() {
    let dir = setup_query_vault();
    cli(&dir)
        .args(["query", "--aggregate", "mediana:peso"])
        .assert()
        .failure()
        .stderr(predicates::str::contains("agregado inválido"));

    cli(&dir)
        .args(["query", "--aggregate", "sum"])
        .assert()
        .failure()
        .stderr(predicates::str::contains("precisa de um campo"));
}

// ── ciclo 176: id de bloco ───────────────────────────────────────────

#[test]
fn read_com_id_de_bloco_devolve_so_aquela_linha() {
    let dir = setup_vault();
    fs::write(
        dir.path().join("pages/blocos.md"),
        "---\ntitle: Blocos\n---\nprimeira linha\nsegunda linha ^alvo1\nterceira linha\n",
    )
    .unwrap();

    cli(&dir)
        .args(["read", "pages/blocos.md^alvo1"])
        .assert()
        .success()
        .stdout(predicates::str::contains("segunda linha"))
        .stdout(predicates::str::contains("primeira linha").not())
        .stdout(predicates::str::contains("^alvo1").not());
}

#[test]
fn read_com_id_inexistente_falha() {
    let dir = setup_vault();
    cli(&dir)
        .args(["read", "pages/alpha.md^naoexiste"])
        .assert()
        .failure()
        .stderr(predicates::str::contains("não tem o bloco"));
}

// ── ciclo 189: validação semântica de embed ──────────────────────────

/// Página com um cronograma válido, pra os testes partirem de um estado
/// bom e checarem o que acontece ao TENTAR piorá-lo.
fn vault_com_cronograma() -> tempfile::TempDir {
    let dir = setup_vault();
    fs::write(
        dir.path().join("pages/crono.md"),
        "---\ntitle: Crono\n---\n\n{{ type: \"timeline\" }}\nscale: month\nitems:\n- title: Etapa\n  start: '2026-08-03'\n  end: '2026-08-10'\n{{ /timeline }}\n",
    )
    .unwrap();
    dir
}

#[test]
fn check_nao_reclama_de_pagina_sa() {
    let dir = vault_com_cronograma();
    cli(&dir)
        .args(["embed", "check", "pages/crono.md"])
        .assert()
        .success()
        .stdout(predicates::str::contains("nenhum problema"));
}

#[test]
fn set_recusa_intervalo_invertido_e_nao_grava() {
    let dir = vault_com_cronograma();
    cli(&dir)
        .args(["embed", "set", "pages/crono.md", "0"])
        .write_stdin("scale: month\nitems:\n- title: Etapa\n  start: '2026-08-20'\n  end: '2026-08-03'\n")
        .assert()
        .failure()
        .stderr(predicates::str::contains("vem antes de start"));

    // O arquivo tem que continuar exatamente como estava.
    let disco = fs::read_to_string(dir.path().join("pages/crono.md")).unwrap();
    assert!(disco.contains("start: '2026-08-03'"), "{disco}");
    assert!(!disco.contains("2026-08-20"), "gravou mesmo recusando:\n{disco}");
}

#[test]
fn forcar_grava_mesmo_com_erro() {
    let dir = vault_com_cronograma();
    cli(&dir)
        .args(["embed", "--forcar", "set", "pages/crono.md", "0"])
        .write_stdin("scale: month\nitems:\n- title: Etapa\n  start: '2026-08-20'\n  end: '2026-08-03'\n")
        .assert()
        .success()
        .stderr(predicates::str::contains("vem antes de start"));

    let disco = fs::read_to_string(dir.path().join("pages/crono.md")).unwrap();
    assert!(disco.contains("2026-08-20"), "--forcar devia ter gravado:\n{disco}");
}

#[test]
fn check_falha_no_que_ja_esta_no_disco() {
    let dir = setup_vault();
    fs::write(
        dir.path().join("pages/ruim.md"),
        "---\ntitle: Ruim\n---\n\n{{ type: \"actions\" }}\nbuttons:\n- label: X\n  action: rodar-shell\n{{ /actions }}\n",
    )
    .unwrap();
    cli(&dir)
        .args(["embed", "check", "pages/ruim.md"])
        .assert()
        .failure()
        .stdout(predicates::str::contains("rodar-shell"));
}

/// Guarda de regressão da checagem que o próprio `add-row` já fazia
/// antes do ciclo 189 — não é a validação nova que barra aqui. A regra
/// nova de "número de células diferente do de colunas" só é alcançável
/// por construção direta (o pulldown-cmark completa linha curta ao
/// parsear), e está coberta em `core::embed`.
#[test]
fn add_row_com_numero_errado_de_valores_nao_grava() {
    let dir = setup_vault();
    fs::write(
        dir.path().join("pages/tab.md"),
        "---\ntitle: Tab\n---\n\n{{ type: \"table\" }}\ncolumns:\n- name: A\n- name: B\n---\n| A | B |\n| - | - |\n| 1 | 2 |\n{{ /table }}\n",
    )
    .unwrap();
    let antes = fs::read_to_string(dir.path().join("pages/tab.md")).unwrap();

    cli(&dir)
        .args(["embed", "add-row", "pages/tab.md", "0", "--values", "so-uma"])
        .assert()
        .failure();

    assert_eq!(
        fs::read_to_string(dir.path().join("pages/tab.md")).unwrap(),
        antes,
        "arquivo mudou apesar da recusa"
    );
}

#[test]
fn aviso_nao_bloqueia_a_gravacao() {
    let dir = setup_vault();
    fs::write(
        dir.path().join("pages/destaque.md"),
        "---\ntitle: D\n---\n\n{{ type: \"callout\" }}\nvariant: info\ntitle: Tem titulo\nbody: |\n  corpo\n{{ /callout }}\n",
    )
    .unwrap();
    // Callout sem título e sem corpo é AVISO, não erro.
    cli(&dir)
        .args(["embed", "set", "pages/destaque.md", "0"])
        .write_stdin("variant: info\ntitle: ''\nbody: ''\n")
        .assert()
        .success()
        .stderr(predicates::str::contains("aviso:"));
}

// ── ciclo 205: servidor MCP ──────────────────────────────────────────

/// Manda linhas JSON-RPC no stdin do servidor e devolve as respostas.
fn mcp(dir: &tempfile::TempDir, pedidos: &[serde_json::Value]) -> Vec<serde_json::Value> {
    let entrada = pedidos
        .iter()
        .map(|p| p.to_string())
        .collect::<Vec<_>>()
        .join("\n");
    let saida = cli(dir).arg("mcp").write_stdin(entrada).output().unwrap();
    String::from_utf8_lossy(&saida.stdout)
        .lines()
        .filter(|l| !l.trim().is_empty())
        .map(|l| serde_json::from_str(l).expect("resposta não é JSON"))
        .collect()
}

#[test]
fn mcp_responde_o_handshake() {
    let dir = setup_vault();
    let r = mcp(&dir, &[serde_json::json!({"jsonrpc":"2.0","id":1,"method":"initialize"})]);
    assert_eq!(r.len(), 1);
    assert_eq!(r[0]["result"]["serverInfo"]["name"], "anotadinho");
    assert!(r[0]["result"]["capabilities"]["tools"].is_object());
}

#[test]
fn mcp_lista_as_ferramentas_e_a_unica_escrita_e_propor() {
    // A garantia do ciclo: um agente conectado aqui NÃO consegue gravar
    // página. Se alguém acrescentar uma ferramenta de escrita direta,
    // este teste reprova.
    let dir = setup_vault();
    let r = mcp(&dir, &[serde_json::json!({"jsonrpc":"2.0","id":1,"method":"tools/list"})]);
    let nomes: Vec<String> = r[0]["result"]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["name"].as_str().unwrap().to_string())
        .collect();
    assert!(nomes.contains(&"propor".to_string()));
    for proibida in ["escrever", "escrever_pagina", "write_page", "apagar", "deletar"] {
        assert!(
            !nomes.contains(&proibida.to_string()),
            "ferramenta de escrita direta exposta: {proibida}"
        );
    }
}

#[test]
fn mcp_le_uma_pagina() {
    let dir = setup_vault();
    let r = mcp(
        &dir,
        &[serde_json::json!({"jsonrpc":"2.0","id":1,"method":"tools/call",
            "params":{"name":"ler_pagina","arguments":{"path":"pages/alpha.md"}}})],
    );
    let texto = r[0]["result"]["content"][0]["text"].as_str().unwrap();
    assert!(texto.contains("---"), "{texto}");
}

#[test]
fn mcp_propor_nao_escreve_a_pagina() {
    let dir = setup_vault();
    let r = mcp(
        &dir,
        &[serde_json::json!({"jsonrpc":"2.0","id":1,"method":"tools/call",
            "params":{"name":"propor","arguments":{
                "path":"pages/vinda-do-mcp.md",
                "conteudo":"---\ntitle: X\n---\ncorpo\n",
                "motivo":"teste"}}})],
    );
    let texto = r[0]["result"]["content"][0]["text"].as_str().unwrap();
    assert!(texto.contains("NÃO foi escrita"), "{texto}");
    assert!(
        !dir.path().join("pages/vinda-do-mcp.md").exists(),
        "o MCP escreveu a página sem revisão"
    );
    assert!(dir.path().join(".anotadinho/propostas").exists());
}

#[test]
fn mcp_propor_fora_do_vault_e_recusado() {
    let dir = setup_vault();
    let r = mcp(
        &dir,
        &[serde_json::json!({"jsonrpc":"2.0","id":1,"method":"tools/call",
            "params":{"name":"propor","arguments":{"path":"../fora.md","conteudo":"x"}}})],
    );
    assert_eq!(r[0]["result"]["isError"], true);
    let texto = r[0]["result"]["content"][0]["text"].as_str().unwrap();
    assert!(texto.contains("fora do vault"), "{texto}");
}

#[test]
fn mcp_json_quebrado_nao_derruba_o_servidor() {
    // Um agente com bug de serialização não pode matar a sessão: o
    // servidor responde o erro e segue atendendo.
    let dir = setup_vault();
    let entrada = "{ isto nao e json\n{\"jsonrpc\":\"2.0\",\"id\":2,\"method\":\"ping\"}";
    let saida = cli(&dir).arg("mcp").write_stdin(entrada).output().unwrap();
    let linhas: Vec<&str> = String::from_utf8_lossy(&saida.stdout)
        .lines()
        .filter(|l| !l.trim().is_empty())
        .map(|l| Box::leak(l.to_string().into_boxed_str()) as &str)
        .collect();
    assert_eq!(linhas.len(), 2, "esperava erro + resposta do ping");
    assert!(linhas[0].contains("JSON inválido"), "{}", linhas[0]);
    assert!(linhas[1].contains("\"id\":2"), "{}", linhas[1]);
}

#[test]
fn mcp_notificacao_sem_id_nao_gera_resposta() {
    // Manda notificação, uma requisição normal.
    let dir = setup_vault();
    let entrada = "{\"jsonrpc\":\"2.0\",\"method\":\"notifications/initialized\"}\n\
                   {\"jsonrpc\":\"2.0\",\"id\":7,\"method\":\"ping\"}";
    let saida = cli(&dir).arg("mcp").write_stdin(entrada).output().unwrap();
    let n = String::from_utf8_lossy(&saida.stdout)
        .lines()
        .filter(|l| !l.trim().is_empty())
        .count();
    assert_eq!(n, 1, "notificação não pode receber resposta");
}

#[test]
fn mcp_ferramenta_desconhecida_devolve_erro_legivel() {
    let dir = setup_vault();
    let r = mcp(
        &dir,
        &[serde_json::json!({"jsonrpc":"2.0","id":1,"method":"tools/call",
            "params":{"name":"inventada","arguments":{}}})],
    );
    assert_eq!(r[0]["result"]["isError"], true);
}

// ── ciclo 229: o agente propõe o fechamento da etapa ─────────────────

/// Uma página de fluxo em execução, pronta pra ser fechada.
fn vault_com_execucao() -> TempDir {
    let dir = setup_vault();
    fs::create_dir_all(dir.path().join("pages/propostas")).unwrap();
    fs::write(
        dir.path().join("pages/propostas/cache.md"),
        "---\ntitle: Cache do índice\ntype: proposta\nstatus: em-execucao\n---\n\n\
         {{ type: \"fluxo\" }}\nartefato: proposta\netapa: em-execucao\n{{ /fluxo }}\n\n\
         ## Abordagem\n\nTrocar o mapa.\n",
    )
    .unwrap();
    dir
}

#[test]
fn etapa_propoe_em_vez_de_gravar() {
    let dir = vault_com_execucao();
    let alvo = dir.path().join("pages/propostas/cache.md");
    let antes = fs::read_to_string(&alvo).unwrap();

    Command::cargo_bin("anotadinho-cli")
        .unwrap()
        .args([
            "--vault",
            dir.path().to_str().unwrap(),
            "etapa",
            "pages/propostas/cache.md",
            "--para",
            "concluida",
        ])
        .assert()
        .success();

    // A garantia que sustenta o acoplamento com modelos: o arquivo NÃO
    // muda. O que muda é a fila de revisão.
    assert_eq!(fs::read_to_string(&alvo).unwrap(), antes, "o agente gravou direto");
    let fila = dir.path().join(".anotadinho/propostas");
    // O `.base` ao lado (ciclo 537) não é proposta.
    let pendentes: Vec<_> = fs::read_dir(&fila)
        .unwrap()
        .filter_map(Result::ok)
        .filter(|e| e.path().extension().is_some_and(|x| x == "json"))
        .collect();
    assert_eq!(pendentes.len(), 1, "a proposta não entrou na fila");
    let json = fs::read_to_string(pendentes[0].path()).unwrap();
    assert!(json.contains("concluida"), "a proposta não leva a etapa nova:\n{json}");
}

#[test]
fn etapa_recusa_pulo_invalido_e_nao_enfileira() {
    let dir = setup_vault();
    fs::write(
        dir.path().join("pages/specs/rascunho.md"),
        "---\ntitle: R\nstatus: rascunho\n---\n\n\
         {{ type: \"fluxo\" }}\nartefato: spec\netapa: rascunho\n{{ /fluxo }}\n",
    )
    .unwrap();

    Command::cargo_bin("anotadinho-cli")
        .unwrap()
        .args([
            "--vault",
            dir.path().to_str().unwrap(),
            "etapa",
            "pages/specs/rascunho.md",
            "--para",
            "concluida",
        ])
        .assert()
        .failure()
        .stderr(predicates::str::contains("em-revisao"));

    assert!(
        !dir.path().join(".anotadinho/propostas").exists()
            || fs::read_dir(dir.path().join(".anotadinho/propostas")).unwrap().count() == 0,
        "pulo inválido virou proposta"
    );
}

#[test]
fn etapa_desconhecida_diz_quais_existem() {
    let dir = vault_com_execucao();
    Command::cargo_bin("anotadinho-cli")
        .unwrap()
        .args([
            "--vault",
            dir.path().to_str().unwrap(),
            "etapa",
            "pages/propostas/cache.md",
            "--para",
            "quase-la",
        ])
        .assert()
        .failure()
        .stderr(predicates::str::contains("em-execucao"));
}

// ── ciclo 236: o mapa do vault numa chamada ──────────────────────────

#[test]
fn contexto_diz_onde_as_coisas_moram_e_o_que_espera_revisao() {
    let dir = TempDir::new().unwrap();
    let raiz = dir.path().to_str().unwrap();
    Command::cargo_bin("anotadinho-cli")
        .unwrap()
        .args(["--vault", raiz, "init"])
        .assert()
        .success();

    Command::cargo_bin("anotadinho-cli")
        .unwrap()
        .args(["--vault", raiz, "contexto"])
        .assert()
        .success()
        // Um vault recém-semeado já tem o que orientar: as pastas do
        // fluxo, os padrões pra anexar e os prompts disponíveis.
        .stdout(predicates::str::contains("pages/padroes"))
        .stdout(predicates::str::contains("pages/prompts-default"))
        .stdout(predicates::str::contains("Prompts padrão"))
        .stdout(predicates::str::contains("nada pendente"));
}

#[test]
fn contexto_mostra_a_etapa_de_cada_artefato() {
    let dir = TempDir::new().unwrap();
    let raiz = dir.path().to_str().unwrap();
    fs::create_dir_all(dir.path().join("pages/specs")).unwrap();
    fs::write(
        dir.path().join("pages/specs/uma.md"),
        "---\ntitle: Uma spec\ntype: spec\nstatus: em-revisao\n---\n",
    )
    .unwrap();

    Command::cargo_bin("anotadinho-cli")
        .unwrap()
        .args(["--vault", raiz, "contexto"])
        .assert()
        .success()
        .stdout(predicates::str::contains("em-revisao"))
        .stdout(predicates::str::contains("Uma spec"));
}

/// A suíte de avaliação (ciclo 413) roda de ponta a ponta com o agente
/// de mentira: o arranjo inteiro — prompt com o contrato, proposta pela
/// porta de sempre, permissão por pasta — sem gastar token.
///
/// Se este teste quebrar, o que quebrou foi o ARRANJO, não uma tarefa.
#[test]
fn a_suite_de_avaliacao_passa_com_o_agente_falso() {
    let raiz = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").canonicalize().unwrap();
    let tarefas = raiz.join("avaliacao/tarefas-falso.json");
    // `.sh` fora do Windows, `.cmd` nele (ele não executa shebang). O
    // prompt da suíte tem quebras de linha, que um `.cmd` não aceita como
    // argumento: no Windows ele vai pelo stdin.
    let agente = raiz.join("scripts/uitest").join(anotadinho_core::agente::script_do_agente_falso(cfg!(windows)));
    let cli = assert_cmd::cargo::cargo_bin("anotadinho-cli");
    let mut comando = Command::cargo_bin("anotadinho-cli").unwrap();
    comando.env("ANOTADINHO_CLI", &cli).args([
        "--vault",
        "/tmp",
        "avaliar",
        "--tarefas",
        tarefas.to_str().unwrap(),
        "--agente",
        agente.to_str().unwrap(),
        "--arg=--propor",
        "--arg",
        "{prompt}",
        "--timeout-s",
        "30",
    ]);
    if cfg!(windows) {
        comando.arg("--prompt-por-stdin");
    }
    let saida = comando.output().expect("roda a suíte");
    let texto = String::from_utf8_lossy(&saida.stdout);
    assert!(saida.status.success(), "{texto}{}", String::from_utf8_lossy(&saida.stderr));
    assert!(texto.contains("2/2 tarefas passaram"), "{texto}");
}

// ── projeto e tarefa (ciclo 458) ─────────────────────────────────────

fn cli_em(dir: &TempDir) -> Command {
    let mut c = Command::cargo_bin("anotadinho-cli").unwrap();
    c.args(["--vault", dir.path().to_str().unwrap()]);
    c
}

fn aplicar_tudo(dir: &TempDir) {
    let saida = cli_em(dir).arg("propostas").output().unwrap();
    for linha in String::from_utf8_lossy(&saida.stdout).lines().filter(|l| l.contains('\t')) {
        let id = linha.split('\t').next().unwrap();
        cli_em(dir).args(["aplicar", id]).assert().success();
    }
}

#[test]
fn projeto_novo_propoe_num_lote_e_nao_grava() {
    let dir = setup_vault();
    cli_em(&dir).args(["projeto", "novo", "Meu SaaS: v1", "--slug", "saas"]).assert().success();
    // Nada no disco antes de aplicar: o CLI é o canal do agente.
    assert!(!dir.path().join("pages/projetos/saas/projeto.md").exists());
    let props: Vec<serde_json::Value> = serde_json::from_slice(
        &cli_em(&dir).args(["--json", "propostas"]).output().unwrap().stdout,
    )
    .unwrap();
    assert_eq!(props.len(), 3);
    assert!(props.iter().all(|p| p["lote"] == "projeto-saas"), "{props:?}");
    aplicar_tudo(&dir);
    assert!(dir.path().join("pages/projetos/saas/projeto.md").exists());
    // De novo: nada a propor, nada sobrescrito.
    cli_em(&dir)
        .args(["projeto", "novo", "Meu SaaS: v1", "--slug", "saas"])
        .assert()
        .success()
        .stdout(predicates::str::contains("já existe"));
}

#[test]
fn tarefa_nova_e_etapa_seguem_as_transicoes() {
    let dir = setup_vault();
    cli_em(&dir).args(["projeto", "novo", "SaaS", "--slug", "saas"]).assert().success();
    aplicar_tudo(&dir);
    cli_em(&dir).args(["tarefa", "nova", "saas", "Tela de login"]).assert().success();
    aplicar_tudo(&dir);
    let tarefa = "pages/projetos/saas/tarefas/001-tela-de-login.md";
    assert!(dir.path().join(tarefa).exists());
    // Pular o detalhe é recusado, e o erro diz pra onde dá.
    cli_em(&dir)
        .args(["tarefa", "etapa", tarefa, "--para", "executar"])
        .assert()
        .failure()
        .stderr(predicates::str::contains("pronta"));
    // `executando` é do sistema: nem pelo CLI.
    cli_em(&dir).args(["tarefa", "etapa", tarefa, "--para", "pronta"]).assert().success();
    aplicar_tudo(&dir);
    cli_em(&dir).args(["tarefa", "etapa", tarefa, "--para", "executar"]).assert().success();
    aplicar_tudo(&dir);
    cli_em(&dir).args(["tarefa", "etapa", tarefa, "--para", "executando"]).assert().failure();
    cli_em(&dir)
        .args(["projeto", "tarefas", "saas"])
        .assert()
        .success()
        .stdout(predicates::str::contains("executar"));
}

#[test]
fn tarefa_em_projeto_que_nao_existe_e_recusada() {
    let dir = setup_vault();
    cli_em(&dir).args(["tarefa", "nova", "fantasma", "x"]).assert().failure();
}

#[test]
fn contexto_lista_os_projetos_por_etapa() {
    let dir = setup_vault();
    cli_em(&dir).args(["projeto", "novo", "SaaS", "--slug", "saas"]).assert().success();
    aplicar_tudo(&dir);
    cli_em(&dir).args(["tarefa", "nova", "saas", "Login"]).assert().success();
    aplicar_tudo(&dir);
    cli_em(&dir)
        .arg("contexto")
        .assert()
        .success()
        .stdout(predicates::str::contains("## Projetos").and(predicates::str::contains("ideia 1")));
}

// ── sprints e plano de projeto (ciclo 470) ───────────────────────────

#[test]
fn modelo_de_plano_montar_aplicar_e_ver() {
    let dir = setup_vault();
    let modelo = cli_em(&dir).args(["projeto", "modelo-de-plano"]).output().unwrap();
    assert!(modelo.status.success());
    let plano = dir.path().join("plano.yaml");
    fs::write(&plano, &modelo.stdout).unwrap();
    cli_em(&dir).args(["projeto", "montar", "--file", plano.to_str().unwrap()]).assert().success();
    // Propõe, não grava.
    assert!(!dir.path().join("pages/projetos/agenda/projeto.md").exists());
    aplicar_tudo(&dir);
    let ver = cli_em(&dir).args(["--json", "projeto", "ver", "agenda"]).output().unwrap();
    let v: serde_json::Value = serde_json::from_slice(&ver.stdout).unwrap();
    assert_eq!(v["sprints"].as_array().unwrap().len(), 2);
    assert_eq!(v["tarefas"][1]["sprint"], 1, "{v}");
    assert_eq!(v["tarefas"][1]["depende"][0], "1");
}

#[test]
fn plano_com_campo_errado_diz_qual() {
    let dir = setup_vault();
    let plano = dir.path().join("plano.yaml");
    fs::write(&plano, "projeto:\n  titulo: X\n  descricao: errado\n").unwrap();
    cli_em(&dir)
        .args(["projeto", "montar", "--file", plano.to_str().unwrap()])
        .assert()
        .failure()
        .stderr(predicates::str::contains("descricao").and(predicates::str::contains("modelo-de-plano")));
}

#[test]
fn sprint_iniciar_encerrar_e_mover_tarefa_propondo() {
    let dir = setup_vault();
    cli_em(&dir).args(["projeto", "novo", "SaaS", "--slug", "saas"]).assert().success();
    aplicar_tudo(&dir);
    cli_em(&dir).args(["sprint", "nova", "saas", "Um", "--objetivo", "base"]).assert().success();
    aplicar_tudo(&dir);
    cli_em(&dir).args(["sprint", "nova", "saas", "Dois"]).assert().success();
    aplicar_tudo(&dir);
    cli_em(&dir).args(["tarefa", "nova", "saas", "Login", "--sprint", "um"]).assert().success();
    aplicar_tudo(&dir);
    let tarefa = "pages/projetos/saas/tarefas/001-login.md";
    assert!(fs::read_to_string(dir.path().join(tarefa)).unwrap().contains("sprint: 1"));
    cli_em(&dir).args(["sprint", "iniciar", "saas", "1"]).assert().success();
    aplicar_tudo(&dir);
    // A segunda ativa é recusada, com o nome da que está.
    cli_em(&dir).args(["sprint", "iniciar", "saas", "Dois"]).assert().failure().stderr(predicates::str::contains("Um"));
    // Sprint que não existe: o erro lista as que existem.
    cli_em(&dir).args(["tarefa", "sprint", tarefa, "Nada"]).assert().failure().stderr(predicates::str::contains("Dois (2"));
    cli_em(&dir).args(["sprint", "encerrar", "saas", "1", "--pendentes", "proxima"]).assert().success();
    aplicar_tudo(&dir);
    assert!(fs::read_to_string(dir.path().join(tarefa)).unwrap().contains("sprint: 2"));
    cli_em(&dir)
        .args(["sprint", "listar", "saas"])
        .assert()
        .success()
        .stdout(predicates::str::contains("encerrada  Um").and(predicates::str::contains("planejada  Dois")));
    // E pro backlog, tirando o campo.
    cli_em(&dir).args(["tarefa", "sprint", tarefa, "backlog"]).assert().success();
    aplicar_tudo(&dir);
    assert!(!fs::read_to_string(dir.path().join(tarefa)).unwrap().contains("sprint:"));
}

// ── MCP: ver e montar projeto (ciclo 471) ────────────────────────────

fn chamada(id: u64, nome: &str, args: serde_json::Value) -> serde_json::Value {
    serde_json::json!({"jsonrpc":"2.0","id":id,"method":"tools/call","params":{"name":nome,"arguments":args}})
}

fn texto_da(r: &serde_json::Value) -> String {
    r["result"]["content"][0]["text"].as_str().unwrap_or_default().to_string()
}

#[test]
fn mcp_monta_um_projeto_do_modelo_ate_a_tarefa_na_sprint() {
    let dir = setup_vault();
    // 1. Sem projeto, `ver_projeto` ensina o formato.
    let r = mcp(&dir, &[chamada(1, "ver_projeto", serde_json::json!({}))]);
    let v: serde_json::Value = serde_json::from_str(&texto_da(&r[0])).unwrap();
    let modelo = v["modelo_de_plano"].as_str().unwrap().to_string();
    assert!(modelo.contains("sprints:"), "{modelo}");
    // 2. O plano vira um lote, sem gravar.
    let r = mcp(&dir, &[chamada(2, "propor_plano_de_projeto", serde_json::json!({ "plano": modelo }))]);
    let t = texto_da(&r[0]);
    assert!(t.contains("NADA foi gravado") && t.contains("7 proposta"), "{t}");
    assert!(!dir.path().join("pages/projetos/agenda/projeto.md").exists());
    aplicar_tudo(&dir);
    // 3. Com o projeto, o estado tem as sprints.
    let r = mcp(&dir, &[chamada(3, "ver_projeto", serde_json::json!({ "projeto": "agenda" }))]);
    let v: serde_json::Value = serde_json::from_str(&texto_da(&r[0])).unwrap();
    assert_eq!(v["sprints"].as_array().unwrap().len(), 2, "{v}");
    // 4. Tarefa nova na sprint, pelo nome.
    let r = mcp(&dir, &[chamada(4, "propor_tarefa", serde_json::json!({ "projeto": "agenda", "titulo": "Lembrete", "sprint": "Agendamento" }))]);
    assert!(texto_da(&r[0]).contains("NÃO foi gravada"), "{}", texto_da(&r[0]));
    aplicar_tudo(&dir);
    let md = fs::read_to_string(dir.path().join("pages/projetos/agenda/tarefas/003-lembrete.md")).unwrap();
    assert!(md.contains("sprint: 2"), "{md}");
    // 5. E uma sprint nova.
    let r = mcp(&dir, &[chamada(5, "propor_sprint", serde_json::json!({ "projeto": "agenda", "nome": "Pagamentos" }))]);
    assert!(texto_da(&r[0]).contains("NÃO foi gravada"));
}

#[test]
fn mcp_plano_errado_volta_como_erro_pro_agente() {
    let dir = setup_vault();
    let r = mcp(&dir, &[chamada(1, "propor_plano_de_projeto", serde_json::json!({ "plano": "projeto:\n  titulo: X\n  descricao: y\n" }))]);
    assert_eq!(r[0]["result"]["isError"], true, "{}", r[0]);
    assert!(texto_da(&r[0]).contains("descricao"));
}

/// Ciclo 537: o agente manda só o que muda, e três pedidos na mesma página
/// viram uma proposta.
#[test]
fn propor_por_trechos_soma_numa_proposta_so() {
    let dir = setup_vault();
    let alvo = "pages/specs/trechos.md";
    fs::write(dir.path().join(alvo), "---\ntitle: T\n---\num\ndois\ntrês\n").unwrap();
    let vault = dir.path().to_str().unwrap();
    let mut ids = Vec::new();
    for (antigo, novo) in [("um", "UM"), ("dois", "DOIS"), ("três", "TRÊS")] {
        let saida = Command::cargo_bin("anotadinho-cli")
            .unwrap()
            .args(["--vault", vault, "propor", alvo, "--trechos", "-"])
            .write_stdin(format!("- antigo: {antigo}\n  novo: {novo}\n"))
            .assert()
            .success();
        ids.push(String::from_utf8(saida.get_output().stdout.clone()).unwrap().trim().to_string());
    }
    assert!(ids.iter().all(|i| i == &ids[0]), "{ids:?}");
    Command::cargo_bin("anotadinho-cli")
        .unwrap()
        .args(["--vault", vault, "propor", alvo, "--trechos", "-"])
        .write_stdin("- antigo: nada disso\n  novo: x\n")
        .assert()
        .failure()
        .stderr(predicates::str::contains("não achei"));
    let json = fs::read_to_string(dir.path().join(format!(".anotadinho/propostas/{}.json", ids[0]))).unwrap();
    assert!(json.contains("UM\\nDOIS\\nTRÊS"), "{json}");
}

/// `voz` (ciclo 548) com as pastas num lugar temporário e um whisper-cli
/// de mentira: configurar, conferir o estado e ditar de um WAV.
#[cfg(unix)]
#[test]
fn voz_configura_e_dita_de_um_wav() {
    use std::os::unix::fs::PermissionsExt;
    let dir = setup_vault();
    let casa = TempDir::new().unwrap();
    let whisper = casa.path().join("whisper-cli");
    fs::write(&whisper, "#!/bin/sh\nprintf ' Criar uma tarefa\\n'\n").unwrap();
    fs::set_permissions(&whisper, fs::Permissions::from_mode(0o755)).unwrap();
    let modelo = casa.path().join("ggml-falso.bin");
    fs::write(&modelo, "m").unwrap();
    let voz = |args: &[&str]| {
        let mut c = cli(&dir);
        c.env("XDG_CONFIG_HOME", casa.path().join("cfg")).env("XDG_DATA_HOME", casa.path().join("dados")).arg("voz").args(args);
        c
    };
    voz(&["estado"]).assert().success().stdout(predicates::str::contains("falta"));
    voz(&["configurar", "--executavel", whisper.to_str().unwrap(), "--modelo", modelo.to_str().unwrap()]).assert().success();
    voz(&["estado"]).assert().success().stdout(predicates::str::contains("pronto pra ditar"));
    // Um segundo de "fala" (um seno) a 44,1 kHz estéreo: o CLI converte.
    let audio = anotadinho_voz::Audio::de_intercalado(
        &(0..88_200).map(|i| ((i / 2) as f32 * 0.05).sin() * 0.4).collect::<Vec<_>>(),
        2,
        44_100,
    );
    let wav = casa.path().join("fala.wav");
    fs::write(&wav, audio.wav()).unwrap();
    voz(&["ditar", "--arquivo", wav.to_str().unwrap(), "--conversa"])
        .assert()
        .success()
        .stdout(predicates::str::contains("Criar uma tarefa"))
        .stdout(predicates::str::contains(r#"{"acao":"perguntar","prompt":"Criar uma tarefa"}"#));
}
