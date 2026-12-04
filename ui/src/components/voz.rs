//! A voz na janela (ciclo 549): o botão de microfone e a configuração.
//!
//! O botão é autossuficiente: quem o põe na tela só diz pra onde a fala
//! vai (`destino`) e recebe o texto (`on_texto`). Gravar, mostrar o volume,
//! transcrever e explicar o que falta é tudo daqui — a conversa hoje, o
//! editor e o resto depois, sem repetir nada.

use yew::prelude::*;

use crate::api;
use crate::components::icon::Icon;
use crate::components::modal::Modal;

#[derive(Clone, Copy, PartialEq)]
enum Fase {
    Parado,
    Gravando,
    Transcrevendo,
}

#[derive(Properties, PartialEq, Clone)]
pub struct BotaoDeVozProps {
    /// "conversa" ou "editor".
    pub destino: AttrValue,
    #[prop_or_default]
    pub projeto: Option<String>,
    pub on_texto: Callback<String>,
    #[prop_or_default]
    pub disabled: bool,
}

/// O texto que vai pra tela: o da ação, se o intérprete decidiu uma de
/// texto; senão, o que foi ouvido. Ações de outro tipo (criar tarefa…)
/// ainda não se executam daqui — a fala vai como texto, e nada se perde.
fn texto_do_resultado(r: &api::ResultadoVoz) -> String {
    r.acoes
        .iter()
        .find_map(|a| a.markdown.clone().or_else(|| a.prompt.clone()))
        .unwrap_or_else(|| r.texto.clone())
}

#[function_component(BotaoDeVoz)]
pub fn botao_de_voz(props: &BotaoDeVozProps) -> Html {
    let fase = use_state(|| Fase::Parado);
    let erro = use_state(|| None::<String>);
    let nivel = use_state(|| (0.0f32, 0.0f32));
    let config_aberta = use_state(|| false);

    // Enquanto grava, o volume e o tempo, pra a pessoa ver que está ouvindo.
    {
        let (fase_v, nivel) = (*fase, nivel.clone());
        use_effect_with(fase_v, move |f| {
            let intervalo = (*f == Fase::Gravando).then(|| {
                gloo_timers::callback::Interval::new(200, move || {
                    let nivel = nivel.clone();
                    wasm_bindgen_futures::spawn_local(async move {
                        if let Ok(p) = api::voz_painel(false).await {
                            nivel.set((p.segundos, p.nivel));
                        }
                    });
                })
            });
            move || drop(intervalo)
        });
    }

    let clicar = {
        let (fase, erro, on_texto, destino, projeto) = (fase.clone(), erro.clone(), props.on_texto.clone(), props.destino.clone(), props.projeto.clone());
        Callback::from(move |_: MouseEvent| {
            let (fase, erro, on_texto, destino, projeto) = (fase.clone(), erro.clone(), on_texto.clone(), destino.clone(), projeto.clone());
            match *fase {
                Fase::Parado => wasm_bindgen_futures::spawn_local(async move {
                    match api::voz_gravar().await {
                        Ok(()) => {
                            erro.set(None);
                            fase.set(Fase::Gravando);
                        }
                        Err(e) => erro.set(Some(e)),
                    }
                }),
                Fase::Gravando => {
                    fase.set(Fase::Transcrevendo);
                    wasm_bindgen_futures::spawn_local(async move {
                        match api::voz_parar(&destino, projeto.as_deref()).await {
                            Ok(r) => {
                                erro.set(None);
                                on_texto.emit(texto_do_resultado(&r));
                            }
                            Err(e) => erro.set(Some(e)),
                        }
                        fase.set(Fase::Parado);
                    });
                }
                Fase::Transcrevendo => {}
            }
        })
    };

    let cancelar = {
        let fase = fase.clone();
        Callback::from(move |_: MouseEvent| {
            let fase = fase.clone();
            wasm_bindgen_futures::spawn_local(async move {
                let _ = api::voz_cancelar().await;
                fase.set(Fase::Parado);
            });
        })
    };

    let (titulo, classe) = match *fase {
        Fase::Parado => ("Ditar: clique, fale e clique de novo", None),
        Fase::Gravando => ("Parar e transcrever", Some("voz__botao--gravando")),
        Fase::Transcrevendo => ("Transcrevendo…", Some("voz__botao--ocupado")),
    };
    let (segundos, volume) = *nivel;

    html! {
        <div class="voz" data-nav-group="voz">
            <button class={classes!("btn", "btn--ghost", "btn--sm", "voz__botao", classe)} type="button"
                title={titulo} aria-label={titulo} data-nav-item="true"
                disabled={props.disabled || *fase == Fase::Transcrevendo}
                onclick={clicar}>
                <Icon name="mic" />
                if *fase == Fase::Gravando {
                    <span class="voz__tempo">{ format!("{segundos:.0}s") }</span>
                    // O volume como largura: dá pra ver que o microfone ouve.
                    <span class="voz__nivel"><span class="voz__nivel-barra" style={format!("width: {:.0}%", (volume * 300.0).min(100.0))}></span></span>
                }
                if *fase == Fase::Transcrevendo {
                    <span class="voz__tempo">{ "…" }</span>
                }
            </button>
            if *fase == Fase::Gravando {
                <button class="btn btn--ghost btn--xs voz__cancelar" type="button" data-nav-item="true"
                    title="Descartar a gravação" onclick={cancelar}>
                    <Icon name="x" />
                </button>
            }
            if let Some(e) = (*erro).clone() {
                <div class="voz__erro" role="alert">
                    <span class="voz__erro-texto">{ e }</span>
                    <button class="btn btn--ghost btn--xs voz__configurar" type="button" data-nav-item="true"
                        onclick={{ let a = config_aberta.clone(); Callback::from(move |_: MouseEvent| a.set(true)) }}>
                        { "Configurar voz" }
                    </button>
                    <button class="btn btn--ghost btn--xs" type="button" data-nav-item="true" title="Fechar"
                        onclick={{ let e = erro.clone(); Callback::from(move |_: MouseEvent| e.set(None)) }}>
                        <Icon name="x" />
                    </button>
                </div>
            }
            if *config_aberta {
                <VozModal on_close={{
                    let (a, e) = (config_aberta.clone(), erro.clone());
                    Callback::from(move |_| { a.set(false); e.set(None); })
                }} />
            }
        </div>
    }
}

#[derive(Properties, PartialEq, Clone)]
pub struct VozModalProps {
    pub on_close: Callback<()>,
}

/// A configuração da voz: o whisper, o modelo (com download), o idioma, o
/// microfone e o intérprete opcional. Grava em `voz.json` da máquina.
#[function_component(VozModal)]
pub fn voz_modal(props: &VozModalProps) -> Html {
    let painel = use_state(|| None::<api::PainelVoz>);
    let rascunho = use_state(|| None::<api::ConfigVoz>);
    let erro = use_state(|| None::<String>);
    let salvo = use_state(|| false);

    {
        let (painel, rascunho, erro) = (painel.clone(), rascunho.clone(), erro.clone());
        use_effect_with((), move |_| {
            let carregar = move |com_mics: bool| {
                let (painel, rascunho, erro) = (painel.clone(), rascunho.clone(), erro.clone());
                wasm_bindgen_futures::spawn_local(async move {
                    match api::voz_painel(com_mics).await {
                        Ok(p) => {
                            if rascunho.is_none() {
                                rascunho.set(Some(p.config.clone()));
                            }
                            // Os microfones só vêm na primeira leitura.
                            let p = match (&*painel, com_mics) {
                                (Some(antes), false) => api::PainelVoz { microfones: antes.microfones.clone(), ..p },
                                _ => p,
                            };
                            painel.set(Some(p));
                        }
                        Err(e) => erro.set(Some(e)),
                    }
                });
            };
            carregar(true);
            // O download mostra o progresso relendo o painel.
            let intervalo = gloo_timers::callback::Interval::new(1_000, move || carregar(false));
            move || drop(intervalo)
        });
    }

    let (Some(p), Some(c)) = ((*painel).clone(), (*rascunho).clone()) else {
        return html! {
            <Modal title="Voz" open={true} on_close={props.on_close.reform(|_| ())}>
                <p class="voz-config__dica">{ (*erro).clone().unwrap_or_else(|| "Carregando…".into()) }</p>
            </Modal>
        };
    };

    let mudar = {
        let (rascunho, salvo) = (rascunho.clone(), salvo.clone());
        move |f: fn(&mut api::ConfigVoz, String)| {
            let (rascunho, salvo) = (rascunho.clone(), salvo.clone());
            Callback::from(move |e: Event| {
                let valor = e.target_unchecked_into::<web_sys::HtmlInputElement>().value();
                let mut c = (*rascunho).clone().unwrap_or_default();
                f(&mut c, valor);
                rascunho.set(Some(c));
                salvo.set(false);
            })
        }
    };

    let salvar = {
        let (rascunho, painel, erro, salvo) = (rascunho.clone(), painel.clone(), erro.clone(), salvo.clone());
        Callback::from(move |_: MouseEvent| {
            let Some(c) = (*rascunho).clone() else { return };
            let (painel, erro, salvo) = (painel.clone(), erro.clone(), salvo.clone());
            wasm_bindgen_futures::spawn_local(async move {
                match api::voz_configurar(&c).await {
                    Ok(p) => {
                        painel.set(Some(p));
                        erro.set(None);
                        salvo.set(true);
                    }
                    Err(e) => erro.set(Some(e)),
                }
            });
        })
    };

    let baixar = {
        let erro = erro.clone();
        move |nome: String| {
            let erro = erro.clone();
            Callback::from(move |_: MouseEvent| {
                let (erro, nome) = (erro.clone(), nome.clone());
                wasm_bindgen_futures::spawn_local(async move {
                    if let Err(e) = api::voz_baixar(&nome).await {
                        erro.set(Some(e));
                    }
                });
            })
        }
    };

    let interprete = c.interprete.clone().unwrap_or_default();

    html! {
        <Modal title="Voz" open={true} on_close={props.on_close.reform(|_| ())}>
            <div class="voz-config" data-nav-group="voz-config">
                <p class={classes!("voz-config__estado", p.falta.is_none().then_some("voz-config__estado--pronto"))}>
                    { p.falta.clone().unwrap_or_else(|| "Pronto pra ditar.".into()) }
                </p>

                <section class="voz-config__secao">
                    <h4 class="voz-config__titulo">{ "Transcrição (whisper.cpp)" }</h4>
                    <label class="voz-config__campo">
                        <span>{ "Programa" }</span>
                        <input class="input input--sm voz-config__executavel" data-nav-item="true"
                            placeholder={p.whisper.clone().unwrap_or_else(|| "whisper-cli (procura ao lado do app e no PATH)".into())}
                            value={c.executavel.clone().unwrap_or_default()}
                            onchange={mudar(|c, v| c.executavel = Some(v).filter(|v| !v.trim().is_empty()))} />
                    </label>
                    <label class="voz-config__campo">
                        <span>{ "Idioma" }</span>
                        <input class="input input--sm voz-config__idioma" data-nav-item="true" value={c.idioma.clone()}
                            title="pt, en, es… ou auto" onchange={mudar(|c, v| c.idioma = v.trim().to_string())} />
                    </label>
                    if !p.microfones.is_empty() {
                        <label class="voz-config__campo">
                            <span>{ "Microfone" }</span>
                            <select class="input input--sm" data-nav-item="true"
                                onchange={mudar(|c, v| c.microfone = Some(v).filter(|v| !v.is_empty()))}>
                                <option value="" selected={c.microfone.is_none()}>{ "Padrão do sistema" }</option>
                                { for p.microfones.iter().map(|m| html! {
                                    <option value={m.clone()} selected={c.microfone.as_deref() == Some(m.as_str())}>{ m }</option>
                                }) }
                            </select>
                        </label>
                    }
                </section>

                <section class="voz-config__secao">
                    <h4 class="voz-config__titulo">{ "Modelo" }</h4>
                    <ul class="voz-config__modelos">
                        { for p.modelos.iter().map(|m| {
                            let escolhido = c.modelo == m.nome;
                            let baixando = p.baixando.as_ref().filter(|b| b.0 == m.nome);
                            let escolher = {
                                let (rascunho, salvo, nome) = (rascunho.clone(), salvo.clone(), m.nome.clone());
                                Callback::from(move |_: Event| {
                                    let mut c = (*rascunho).clone().unwrap_or_default();
                                    c.modelo = nome.clone();
                                    rascunho.set(Some(c));
                                    salvo.set(false);
                                })
                            };
                            html! {
                                <li class="voz-config__modelo" data-modelo={m.nome.clone()}>
                                    <label class="voz-config__modelo-nome">
                                        <input type="radio" name="voz-modelo" checked={escolhido} onchange={escolher} data-nav-item="true" />
                                        <strong>{ &m.nome }</strong>
                                        <span class="voz-config__dica">{ format!("{} MB · {}", m.megabytes, m.descricao) }</span>
                                    </label>
                                    { match baixando {
                                        Some((_, b, t)) => html! {
                                            <span class="voz-config__progresso">{ match t {
                                                Some(t) if *t > 0 => format!("{}%", b * 100 / t),
                                                _ => format!("{} MB", b / 1_000_000),
                                            } }</span>
                                        },
                                        None if m.baixado => html! { <span class="badge">{ "baixado" }</span> },
                                        None => html! {
                                            <button class="btn btn--ghost btn--xs voz-config__baixar" type="button" data-nav-item="true"
                                                disabled={p.baixando.is_some()} onclick={baixar(m.nome.clone())}>{ "Baixar" }</button>
                                        },
                                    } }
                                </li>
                            }
                        }) }
                    </ul>
                    if let Some(e) = &p.erro_do_download {
                        <p class="voz-config__erro">{ e }</p>
                    }
                </section>

                <section class="voz-config__secao">
                    <h4 class="voz-config__titulo">{ "Intérprete (opcional)" }</h4>
                    <p class="voz-config__dica">{ "Um LLM pequeno local, num servidor compatível com a API da OpenAI (llama-server, Ollama), que reescreve a fala antes de ela entrar. Vazio: a fala entra como foi dita." }</p>
                    <label class="voz-config__campo">
                        <span>{ "Endereço" }</span>
                        <input class="input input--sm" data-nav-item="true" placeholder="http://127.0.0.1:8080/v1"
                            value={interprete.url.clone()}
                            onchange={mudar(|c, v| {
                                let modelo = c.interprete.as_ref().map(|i| i.modelo.clone()).unwrap_or_default();
                                c.interprete = Some(v.trim().to_string()).filter(|v| !v.is_empty()).map(|url| api::LlmLocal { url, modelo });
                            })} />
                    </label>
                    if c.interprete.is_some() {
                        <label class="voz-config__campo">
                            <span>{ "Modelo" }</span>
                            <input class="input input--sm" data-nav-item="true" placeholder="qwen3.5-4b" value={interprete.modelo.clone()}
                                onchange={mudar(|c, v| if let Some(i) = c.interprete.as_mut() { i.modelo = v.trim().to_string() })} />
                        </label>
                    }
                </section>

                if let Some(e) = (*erro).clone() {
                    <p class="voz-config__erro">{ e }</p>
                }
                <div class="modal__actions">
                    if *salvo { <span class="voz-config__dica">{ "Salvo." }</span> }
                    <button class="btn btn--primary btn--sm voz-config__salvar" type="button" data-nav-item="true" onclick={salvar}>{ "Salvar" }</button>
                </div>
            </div>
        </Modal>
    }
}
