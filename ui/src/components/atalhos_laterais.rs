//! A marca e os atalhos fixos do topo da lateral (ciclo 533).

use yew::prelude::*;

use crate::components::icon::Icon;

/// Cada atalho da lateral.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Atalho {
    Inicio,
    Editor,
    Kanban,
    Calendario,
    Grafo,
    Conversa,
    Propostas,
    Projeto,
    Painel,
    Tags,
    Assets,
    Sincronizacao,
    Configuracoes,
}

/// (atalho, id, ícone, rótulo) das duas seções.
const PRINCIPAIS: [(Atalho, &str, &str, &str); 8] = [
    (Atalho::Inicio, "inicio", "home", "Início"),
    (Atalho::Editor, "editor", "file-text", "Editor"),
    (Atalho::Kanban, "kanban", "columns", "Kanban"),
    (Atalho::Calendario, "calendario", "calendar", "Calendário"),
    (Atalho::Grafo, "grafo", "network", "Grafo"),
    (Atalho::Conversa, "conversa", "message-circle", "Conversa"),
    (Atalho::Propostas, "propostas", "check-square", "Propostas"),
    (Atalho::Projeto, "projeto", "layout", "Projeto"),
];
const SISTEMA: [(Atalho, &str, &str, &str); 5] = [
    (Atalho::Painel, "painel", "zap", "Painel do agente"),
    (Atalho::Tags, "tags", "list", "Tags"),
    (Atalho::Assets, "assets", "folder", "Assets"),
    (Atalho::Sincronizacao, "sincronizacao", "refresh", "Sincronização"),
    (Atalho::Configuracoes, "configuracoes", "settings", "Configurações"),
];

/// O atalho que representa a página aberta, pelo caminho e pelo tipo.
pub fn atalho_da_pagina(path: &str, tipo: &str, inicial: &str) -> Atalho {
    match (path, tipo) {
        _ if path == inicial => Atalho::Inicio,
        ("pages/propostas.md", _) => Atalho::Propostas,
        ("pages/agente.md", _) => Atalho::Painel,
        (_, "sincronizacao") => Atalho::Sincronizacao,
        (_, "kanban") => Atalho::Kanban,
        (_, "calendar") => Atalho::Calendario,
        (_, "graph") => Atalho::Grafo,
        (_, "conversa") => Atalho::Conversa,
        (_, "projeto") => Atalho::Projeto,
        (_, "tags") => Atalho::Tags,
        (_, "assets") => Atalho::Assets,
        _ => Atalho::Editor,
    }
}

#[derive(Properties, PartialEq, Clone)]
pub struct AtalhosProps {
    pub ativo: Option<Atalho>,
    #[prop_or_default]
    pub vault_name: Option<String>,
    #[prop_or_default]
    pub propostas_pendentes: usize,
    /// Só os ícones.
    #[prop_or_default]
    pub recolhida: bool,
    pub on_ir: Callback<Atalho>,
}

#[function_component(AtalhosLaterais)]
pub fn atalhos_laterais(props: &AtalhosProps) -> Html {
    let item = |(atalho, id, icone, rotulo): (Atalho, &'static str, &'static str, &'static str)| {
        let on_ir = props.on_ir.clone();
        let pendentes = if atalho == Atalho::Propostas { props.propostas_pendentes } else { 0 };
        html! {
            <button type="button" data-atalho={id} title={rotulo}
                class={classes!("atalhos__item", (props.ativo == Some(atalho)).then_some("atalhos__item--ativo"))}
                data-nav-item={format!("atalho-{id}")} data-nav-parent="atalhos"
                onclick={Callback::from(move |_: MouseEvent| on_ir.emit(atalho))}>
                <Icon name={icone} />
                if !props.recolhida {
                    <span class="atalhos__rotulo">{ rotulo }</span>
                    if pendentes > 0 {
                        <span class="atalhos__contagem">{ pendentes }</span>
                    }
                }
            </button>
        }
    };
    html! {
        <>
            if !props.recolhida {
                <div class="marca">
                    <span class="marca__logo"><Icon name="edit" /></span>
                    <span class="marca__nome">{ "Anotadinho" }</span>
                    <span class="marca__versao">{ concat!("v", env!("CARGO_PKG_VERSION")) }</span>
                    if let Some(vault) = &props.vault_name {
                        <span class="marca__vault" title={vault.clone()}>{ vault }</span>
                    }
                </div>
            }
            <nav class="atalhos" tabindex="0" data-nav-item="atalhos" data-nav-parent="root" data-nav-group="atalhos">
                { for PRINCIPAIS.into_iter().map(item) }
                if !props.recolhida {
                    <h3 class="atalhos__titulo">{ "Sistema" }</h3>
                }
                { for SISTEMA.into_iter().map(item) }
            </nav>
        </>
    }
}
