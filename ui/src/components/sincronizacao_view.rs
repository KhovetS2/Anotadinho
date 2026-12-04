//! A tela de sincronização na rede local (ciclo 541) — uma página
//! `type: sincronizacao`.
//!
//! Tudo o que ela mostra vem de `sync_painel`, relido de tempos em tempos:
//! quem está na rede muda sozinho, e a sincronização que outra máquina
//! puxou aparece aqui sem ninguém clicar.

use yew::prelude::*;

use crate::api;
use crate::components::icon::Icon;

#[derive(Properties, PartialEq, Clone)]
pub struct SincronizacaoViewProps {
    pub vault_path: String,
    /// Pra abrir uma cópia de conflito, ou a fila de propostas.
    #[prop_or_default]
    pub on_page_selected: Callback<api::PageMeta>,
}

fn valor(e: &InputEvent) -> String {
    let alvo: web_sys::HtmlInputElement = e.target_unchecked_into();
    alvo.value()
}

/// Uma linha por máquina, no tom de um aviso.
pub fn resumo(r: &api::RelatorioSync) -> String {
    let partes: Vec<String> = [
        (r.recebidos.len(), "recebido(s)"),
        (r.enviados.len(), "enviado(s)"),
        (r.apagados_aqui.len() + r.apagados_la.len(), "apagado(s)"),
        (r.mesclados.len(), "mesclado(s)"),
        (r.propostas.len(), "pra revisar em Propostas"),
        (r.conflitos.len(), "conflito(s)"),
        (r.adiados.len(), "adiado(s) pra próxima"),
    ]
    .into_iter()
    .filter(|(n, _)| *n > 0)
    .map(|(n, rotulo)| format!("{n} {rotulo}"))
    .collect();
    if partes.is_empty() {
        format!("{}: já estava igual", r.par)
    } else {
        format!("{}: {}", r.par, partes.join(", "))
    }
}

#[function_component(SincronizacaoView)]
pub fn sincronizacao_view(props: &SincronizacaoViewProps) -> Html {
    let painel = use_state(|| None::<api::PainelSync>);
    let erro = use_state(|| None::<String>);
    let aviso = use_state(|| None::<String>);
    let endereco = use_state(String::new);
    let codigo = use_state(String::new);
    // `Some` enquanto o nome está sendo editado.
    let nome = use_state(|| None::<String>);
    let ocupado = use_state(|| false);

    {
        let (painel, erro, vault) = (painel.clone(), erro.clone(), props.vault_path.clone());
        use_effect_with(vault.clone(), move |_| {
            let carregar = move || {
                let (painel, erro, vault) = (painel.clone(), erro.clone(), vault.clone());
                wasm_bindgen_futures::spawn_local(async move {
                    match api::sync_painel(&vault).await {
                        Ok(p) => painel.set(Some(p)),
                        Err(e) => erro.set(Some(e)),
                    }
                });
            };
            carregar();
            let intervalo = gloo_timers::callback::Interval::new(2_000, carregar);
            move || drop(intervalo)
        });
    }

    // Toda ação tem o mesmo jeito: roda, mostra o erro aqui, e relê.
    let rodar = {
        let (painel, erro, aviso, ocupado, vault) = (painel.clone(), erro.clone(), aviso.clone(), ocupado.clone(), props.vault_path.clone());
        move |futuro: std::pin::Pin<Box<dyn std::future::Future<Output = Result<Option<String>, String>>>>| {
            let (painel, erro, aviso, ocupado, vault) = (painel.clone(), erro.clone(), aviso.clone(), ocupado.clone(), vault.clone());
            ocupado.set(true);
            wasm_bindgen_futures::spawn_local(async move {
                match futuro.await {
                    Ok(texto) => {
                        erro.set(None);
                        aviso.set(texto);
                    }
                    Err(e) => erro.set(Some(e)),
                }
                if let Ok(p) = api::sync_painel(&vault).await {
                    painel.set(Some(p));
                }
                ocupado.set(false);
            });
        }
    };

    let Some(p) = (*painel).clone() else {
        return html! { <div class="sincronia"><p class="sincronia__dica">{ "Carregando…" }</p></div> };
    };
    let v = props.vault_path.clone();

    let configurar = {
        let (rodar, v) = (rodar.clone(), v.clone());
        Callback::from(move |(ligado, automatico): (bool, bool)| {
            let v = v.clone();
            rodar(Box::pin(async move { api::sync_configurar(&v, ligado, automatico).await.map(|_| None) }));
        })
    };
    let convidar = {
        let (rodar, v) = (rodar.clone(), v.clone());
        Callback::from(move |_: MouseEvent| {
            let v = v.clone();
            rodar(Box::pin(async move { api::sync_convidar(&v).await.map(|_| None) }));
        })
    };
    let cancelar = {
        let (rodar, v) = (rodar.clone(), v.clone());
        Callback::from(move |_: MouseEvent| {
            let v = v.clone();
            rodar(Box::pin(async move { api::sync_cancelar_convite(&v).await.map(|_| None) }));
        })
    };
    let parear = {
        let (rodar, v, endereco, codigo) = (rodar.clone(), v.clone(), endereco.clone(), codigo.clone());
        Callback::from(move |e: SubmitEvent| {
            e.prevent_default();
            let (v, end, cod, codigo) = (v.clone(), endereco.trim().to_string(), codigo.trim().to_string(), codigo.clone());
            if end.is_empty() || cod.is_empty() {
                return;
            }
            rodar(Box::pin(async move {
                let nome = api::sync_parear(&v, &end, &cod).await?;
                codigo.set(String::new());
                Ok(Some(format!("Pareado com {nome}. Agora é só sincronizar.")))
            }));
        })
    };
    let sincronizar = {
        let (rodar, v) = (rodar.clone(), v.clone());
        Callback::from(move |par: Option<String>| {
            let v = v.clone();
            rodar(Box::pin(async move {
                let rs = api::sync_agora(&v, par.as_deref()).await?;
                Ok(Some(rs.iter().map(resumo).collect::<Vec<_>>().join(" · ")))
            }));
        })
    };
    let esquecer = {
        let (rodar, v) = (rodar.clone(), v.clone());
        Callback::from(move |par: String| {
            let v = v.clone();
            rodar(Box::pin(async move { api::sync_esquecer(&v, &par).await.map(|_| None) }));
        })
    };
    let salvar_nome = {
        let (rodar, v, nome) = (rodar.clone(), v.clone(), nome.clone());
        Callback::from(move |e: SubmitEvent| {
            e.prevent_default();
            let Some(novo) = (*nome).clone() else { return };
            let (v, nome) = (v.clone(), nome.clone());
            rodar(Box::pin(async move {
                api::sync_renomear(&v, &novo).await?;
                nome.set(None);
                Ok(None)
            }));
        })
    };
    let abrir = props.on_page_selected.clone();
    // A fila de propostas é uma página; sem ela ainda, nasce como o atalho
    // da lateral a cria.
    let revisar = {
        let (abrir, vault) = (abrir.clone(), props.vault_path.clone());
        Callback::from(move |_: MouseEvent| {
            let (abrir, vault) = (abrir.clone(), vault.clone());
            wasm_bindgen_futures::spawn_local(async move {
                let path = "pages/propostas.md".to_string();
                if api::read_page(&vault, &path).await.is_err() {
                    let _ = api::write_page(&vault, &path, "---\ntitle: Propostas\ntype: propostas\ntags:\n- agent-os\n---\n").await;
                }
                abrir.emit(api::PageMeta { path, title: "Propostas".into(), section: "pages".into() });
            });
        })
    };
    let ocupado_agora = *ocupado || p.sincronizando;
    let (ligado, automatico) = (p.config.ligado, p.config.automatico);

    html! {
        <div class="sincronia" data-nav-group="sincronia">
            <header class="sincronia__topo">
                <h2 class="sincronia__titulo">{ "Sincronização na rede local" }</h2>
                <p class="sincronia__dica">
                    { "Sem servidor nem nuvem: as máquinas pareadas trocam o vault direto, cifrado. Quem mudou sozinho vence; os dois mudando o mesmo trecho deixam a outra versão ao lado, como cópia de conflito." }
                </p>
            </header>
            if let Some(e) = (*erro).clone().or(p.erro.clone()) {
                <p class="sincronia__erro">{ e }</p>
            }
            if let Some(a) = (*aviso).clone() {
                <p class="sincronia__aviso">{ a }</p>
            }

            <section class="sincronia__secao">
                <h3 class="sincronia__rotulo">{ "Esta máquina" }</h3>
                if let Some(n) = (*nome).clone() {
                    <form class="sincronia__linha" onsubmit={salvar_nome}>
                        <input class="input input--sm sincronia__nome-campo" type="text" value={n} data-nav-item="true" data-nav-parent="sincronia"
                            oninput={{ let nome = nome.clone(); Callback::from(move |e: InputEvent| nome.set(Some(valor(&e)))) }} />
                        <button class="btn btn--primary btn--sm" type="submit" data-nav-item="true" data-nav-parent="sincronia">{ "Salvar" }</button>
                        <button class="btn btn--ghost btn--sm" type="button" data-nav-item="true" data-nav-parent="sincronia"
                            onclick={{ let nome = nome.clone(); Callback::from(move |_: MouseEvent| nome.set(None)) }}>{ "Cancelar" }</button>
                    </form>
                } else {
                    <p class="sincronia__linha">
                        <strong class="sincronia__nome">{ &p.eu.nome }</strong>
                        <button class="btn btn--ghost btn--xs sincronia__renomear" type="button" title="O nome que as outras máquinas veem"
                            data-nav-item="true" data-nav-parent="sincronia"
                            onclick={{ let (nome, atual) = (nome.clone(), p.eu.nome.clone()); Callback::from(move |_: MouseEvent| nome.set(Some(atual.clone()))) }}>
                            <Icon name="edit" />
                        </button>
                        if let (Some(porta), true) = (p.porta, ligado) {
                            <span class="sincronia__endereco" title="O que digitar na outra máquina">
                                { format!("{}:{porta}", p.ip.clone().unwrap_or_else(|| "este-ip".into())) }
                            </span>
                        }
                    </p>
                }
                <label class="sincronia__opcao">
                    <input type="checkbox" class="checkbox sincronia__ligado" checked={ligado} data-nav-item="true" data-nav-parent="sincronia"
                        onchange={{ let c = configurar.clone(); Callback::from(move |_: Event| c.emit((!ligado, automatico && ligado))) }} />
                    <span>{ "Atender e aparecer na rede enquanto o app estiver aberto" }</span>
                </label>
                <label class={classes!("sincronia__opcao", (!ligado).then_some("sincronia__opcao--apagada"))}>
                    <input type="checkbox" class="checkbox sincronia__automatico" checked={automatico} disabled={!ligado}
                        data-nav-item="true" data-nav-parent="sincronia"
                        onchange={{ let c = configurar.clone(); Callback::from(move |_: Event| c.emit((ligado, !automatico))) }} />
                    <span>{ "Sincronizar sozinho com as máquinas pareadas que estiverem por perto" }</span>
                </label>
            </section>

            <section class="sincronia__secao">
                <h3 class="sincronia__rotulo">{ "Parear outra máquina" }</h3>
                if let Some((cod, segundos)) = p.convite.clone() {
                    <div class="sincronia__convite">
                        <span class="sincronia__codigo">{ cod }</span>
                        <span class="sincronia__dica">{ format!("Digite este código na outra máquina. Vale mais {} min, uma vez.", segundos.div_ceil(60)) }</span>
                        <button class="btn btn--ghost btn--sm" type="button" data-nav-item="true" data-nav-parent="sincronia" onclick={cancelar}>{ "Cancelar" }</button>
                    </div>
                } else {
                    <button class="btn btn--secondary btn--sm sincronia__convidar" type="button" disabled={ocupado_agora}
                        data-nav-item="true" data-nav-parent="sincronia" onclick={convidar}>
                        <Icon name="plus" />{ " Gerar código pra outra máquina entrar" }
                    </button>
                }
                <form class="sincronia__linha sincronia__parear" onsubmit={parear}>
                    <input class="input input--sm sincronia__parear-endereco" type="text" placeholder="IP da outra máquina (ex.: 192.168.0.12)"
                        value={(*endereco).clone()} data-nav-item="true" data-nav-parent="sincronia"
                        oninput={{ let e = endereco.clone(); Callback::from(move |ev: InputEvent| e.set(valor(&ev))) }} />
                    <input class="input input--sm sincronia__parear-codigo" type="text" placeholder="Código" value={(*codigo).clone()}
                        data-nav-item="true" data-nav-parent="sincronia"
                        oninput={{ let c = codigo.clone(); Callback::from(move |ev: InputEvent| c.set(valor(&ev))) }} />
                    <button class="btn btn--primary btn--sm" type="submit" disabled={ocupado_agora} data-nav-item="true" data-nav-parent="sincronia">{ "Parear" }</button>
                </form>
                if !p.vistos.iter().all(|x| x.pareado) {
                    <ul class="sincronia__lista">
                        { for p.vistos.iter().filter(|x| !x.pareado).map(|x| {
                            let (e, end) = (endereco.clone(), x.endereco.clone());
                            html! {
                                <li class="sincronia__item">
                                    <span class="sincronia__nome">{ &x.nome }</span>
                                    <span class="sincronia__endereco">{ &x.endereco }</span>
                                    <button class="btn btn--ghost btn--xs" type="button" data-nav-item="true" data-nav-parent="sincronia"
                                        title="Usa este endereço no formulário acima"
                                        onclick={Callback::from(move |_: MouseEvent| e.set(end.clone()))}>{ "Usar endereço" }</button>
                                </li>
                            }
                        }) }
                    </ul>
                }
            </section>

            <section class="sincronia__secao">
                <div class="sincronia__linha">
                    <h3 class="sincronia__rotulo">{ format!("Máquinas pareadas · {}", p.pares.len()) }</h3>
                    if !p.pares.is_empty() {
                        <button class="btn btn--primary btn--sm sincronia__agora" type="button" disabled={ocupado_agora}
                            data-nav-item="true" data-nav-parent="sincronia"
                            onclick={{ let s = sincronizar.clone(); Callback::from(move |_: MouseEvent| s.emit(None)) }}>
                            <Icon name="refresh" />{ if ocupado_agora { " Sincronizando…" } else { " Sincronizar agora" } }
                        </button>
                    }
                </div>
                if p.pares.is_empty() {
                    <p class="sincronia__dica">{ "Nenhuma ainda. Gere um código numa máquina e digite na outra." }</p>
                }
                <ul class="sincronia__lista">
                    { for p.pares.iter().map(|par| {
                        let (s, id) = (sincronizar.clone(), par.id.clone());
                        let (esq, id2) = (esquecer.clone(), par.id.clone());
                        html! {
                            <li class="sincronia__item" data-par={par.id.clone()}>
                                <span class={classes!("sincronia__ponto", par.perto.then_some("sincronia__ponto--perto"))}
                                    title={if par.perto { "Na rede agora" } else { "Não apareceu na rede" }} />
                                <span class="sincronia__nome">{ &par.nome }</span>
                                <span class="sincronia__endereco">{ par.endereco.clone().unwrap_or_else(|| "sem endereço".into()) }</span>
                                <span class="sincronia__dica">{ par.ultima.as_ref().map(|u| format!("última: {u}")).unwrap_or_else(|| "nunca sincronizou".into()) }</span>
                                <button class="btn btn--ghost btn--xs" type="button" disabled={ocupado_agora} data-nav-item="true" data-nav-parent="sincronia"
                                    onclick={Callback::from(move |_: MouseEvent| s.emit(Some(id.clone())))}>{ "Sincronizar" }</button>
                                <button class="btn btn--ghost btn--xs sincronia__esquecer" type="button" data-nav-item="true" data-nav-parent="sincronia"
                                    title="Apaga o segredo do par: pra voltar, pareie de novo"
                                    onclick={Callback::from(move |_: MouseEvent| esq.emit(id2.clone()))}>{ "Esquecer" }</button>
                            </li>
                        }
                    }) }
                </ul>
            </section>

            if p.ultimos.iter().any(|r| !r.propostas.is_empty()) {
                <section class="sincronia__secao sincronia__revisar">
                    <h3 class="sincronia__rotulo">{ "Para revisar" }</h3>
                    <p class="sincronia__dica">{ "As duas máquinas mudaram o mesmo trecho destas notas. A página ficou com a versão desta; a da outra está em Propostas, pra escolher trecho a trecho." }</p>
                    <ul class="sincronia__lista">
                        { for p.ultimos.iter().flat_map(|r| r.propostas.clone()).map(|c| html! {
                            <li class="sincronia__item sincronia__conflito">{ c }</li>
                        }) }
                    </ul>
                    <div>
                        <button class="btn btn--primary btn--sm sincronia__ir-revisar" type="button" data-nav-item="true" data-nav-parent="sincronia" onclick={revisar}>
                            { "Revisar em Propostas" }
                        </button>
                    </div>
                </section>
            }

            if p.ultimos.iter().any(|r| !r.conflitos.is_empty()) {
                <section class="sincronia__secao">
                    <h3 class="sincronia__rotulo">{ "Cópias de conflito" }</h3>
                    <p class="sincronia__dica">{ "A outra versão ficou ao lado da original. Junte o que quiser e apague a cópia." }</p>
                    <ul class="sincronia__lista">
                        { for p.ultimos.iter().flat_map(|r| r.conflitos.clone()).map(|c| {
                            let (abrir, caminho) = (abrir.clone(), c.clone());
                            let titulo = c.rsplit('/').next().unwrap_or(&c).trim_end_matches(".md").to_string();
                            html! {
                                <li class="sincronia__item">
                                    <button class="btn btn--ghost btn--xs sincronia__conflito" type="button" data-nav-item="true" data-nav-parent="sincronia"
                                        onclick={Callback::from(move |_: MouseEvent| abrir.emit(api::PageMeta { path: caminho.clone(), title: titulo.clone(), section: "pages".into() }))}>
                                        { c.clone() }
                                    </button>
                                </li>
                            }
                        }) }
                    </ul>
                </section>
            }
        </div>
    }
}
