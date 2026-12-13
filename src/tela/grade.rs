//! A grade de A a Z (`GradeActivity` da TV Box), os Favoritos e os Ajustes.
//!
//! A grade é o "Todos de A a Z" de cada tipo: as capas em quantas colunas
//! couberem, com a busca, a ordem (mais novos ou de A a Z) e os gêneros em
//! pílulas. Favoritos e o +18 usam a mesma grade.

use super::paginas::{self, cartao_de_titulo, desenhar_cartao, medidas, Tipo, ESPACO, MARGEM};
use super::{aceso, botao_redondo, forte, normal, pilula, rotulo_de_secao, Icone, acento, FUNDO, SECUNDARIO, TEXTO};
use crate::{legendas, Aba, App, Destino, OrdemExtra};
use eframe::egui::{self, Align2, Pos2, Rect, Sense};

/// O nome da grade que está aberta.
fn titulo(app: &App) -> String {
    match app.aba {
        Aba::Favoritos => "Favoritos".into(),
        Aba::Extras => "+18".into(),
        aba => {
            let (nome, ..) = paginas::categoria(aba);
            if app.genero.is_empty() { format!("{nome} de A a Z") } else { format!("{nome}: {}", app.genero) }
        }
    }
}

pub fn grade_tela(app: &mut App, ui: &mut egui::Ui) {
    let area = ui.max_rect();
    let conteudo = area.shrink2(egui::vec2(MARGEM + 6.0, 0.0));
    let mut topo = conteudo.top() + 14.0;

    // Cabeçalho: voltar à página do tipo, o nome, a busca.
    let cabecalho = Rect::from_min_size(Pos2::new(conteudo.left(), topo), egui::vec2(conteudo.width(), 52.0));
    ui.scope_builder(egui::UiBuilder::new().max_rect(cabecalho).layout(egui::Layout::left_to_right(egui::Align::Center)), |ui| {
        if app.aba.de_tipo() && botao_redondo(ui, Icone::Voltar, 44.0, "Voltar (Esc)", false).clicked() {
            app.explorar = false;
            app.foco_vod = 0;
        }
        ui.add_space(8.0);
        ui.label(egui::RichText::new(titulo(app)).font(forte(32.0)).color(TEXTO));
        ui.add_space(10.0);
        let total = app.itens_na_tela().len();
        if total > 0 {
            ui.label(egui::RichText::new(format!("{total} títulos")).font(normal(15.0)).color(SECUNDARIO));
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let largura = (ui.available_width() * 0.45).clamp(200.0, 380.0);
            let dica = match app.aba {
                Aba::Series | Aba::Animes | Aba::Doramas => "Buscar série",
                Aba::Favoritos => "Buscar nos favoritos",
                _ => "Buscar filme",
            };
            if super::campo_de_busca(ui, &mut app.busca_vod, dica, "busca-acervo", largura, 44.0).changed() {
                app.foco_vod = 0;
            }
        });
    });
    topo = cabecalho.bottom() + 12.0;

    // Ordem e gêneros, como a régua da grade da TV Box.
    let filtros = Rect::from_min_size(Pos2::new(conteudo.left(), topo), egui::vec2(conteudo.width(), 38.0));
    let mut escolhido: Option<String> = None;
    let mut letra: Option<String> = None;
    ui.scope_builder(egui::UiBuilder::new().max_rect(filtros), |ui| {
        egui::ScrollArea::horizontal()
            .id_salt("filtros-da-grade")
            .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    // As letras sobraram só no +18: o resto lista o acervo
                    // inteiro a partir do índice de busca.
                    if app.aba == Aba::Extras {
                        for (l, quantos) in app.gavetas.iter().map(|g| (g.letra.clone(), g.filmes)).collect::<Vec<_>>() {
                            if pilula(ui, None, &l, l == app.letra, 34.0).on_hover_text(format!("{quantos} títulos")).clicked() {
                                letra = Some(l);
                            }
                        }
                        ui.add_space(12.0);
                    } else if app.aba != Aba::Favoritos {
                        let extra = app.ordem_extra;
                        if pilula(ui, Some(Icone::Historico), "Mais novos", !app.ordem_az && extra.is_none(), 34.0).clicked() {
                            app.ordem_az = false;
                            app.ordem_extra = None;
                            app.foco_vod = 0;
                        }
                        if pilula(ui, Some(Icone::Ordenar), "A a Z", app.ordem_az && extra.is_none(), 34.0).clicked() {
                            app.ordem_az = true;
                            app.ordem_extra = None;
                            app.foco_vod = 0;
                        }
                        if !app.info.vazio() {
                            if pilula(ui, None, "Populares", extra == Some(OrdemExtra::Populares), 34.0).clicked() {
                                app.ordem_extra = Some(OrdemExtra::Populares);
                                app.foco_vod = 0;
                            }
                            if pilula(ui, None, "Mais bem avaliados", extra == Some(OrdemExtra::Melhores), 34.0).clicked() {
                                app.ordem_extra = Some(OrdemExtra::Melhores);
                                app.foco_vod = 0;
                            }
                        }
                        ui.add_space(12.0);
                    }
                    // Só depois que o arquivo de gêneros chega: oferecer um
                    // filtro que devolve vazio é pior que não oferecer.
                    if !app.generos.todos.is_empty() {
                        if pilula(ui, None, "Todos os gêneros", app.genero.is_empty(), 34.0).clicked() {
                            escolhido = Some(String::new());
                        }
                        for nome in app.generos.todos.clone() {
                            if pilula(ui, None, &nome, app.genero == nome, 34.0).clicked() {
                                escolhido = Some(if app.genero == nome { String::new() } else { nome });
                            }
                        }
                    }
                });
            });
    });
    if let Some(l) = letra {
        app.busca_vod.clear();
        app.abrir_letra(l);
    }
    if let Some(novo) = escolhido {
        app.genero = novo;
        app.foco_vod = 0;
    }
    topo = filtros.bottom() + 10.0;

    // Ano, idade e nota (detalhes.txt), numa segunda régua.
    if !app.info.vazio() && !matches!(app.aba, Aba::Favoritos | Aba::Extras) {
        let segunda = Rect::from_min_size(Pos2::new(conteudo.left(), topo), egui::vec2(conteudo.width(), 38.0));
        ui.scope_builder(egui::UiBuilder::new().max_rect(segunda), |ui| {
            egui::ScrollArea::horizontal()
                .id_salt("filtros-detalhes")
                .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 8.0;
                        let mut mudou = false;
                        if pilula(ui, None, "Todos os anos", app.filtro_anos.is_none(), 34.0).clicked() {
                            app.filtro_anos = None;
                            mudou = true;
                        }
                        for (rotulo, faixa) in faixas_de_ano() {
                            let ativo = app.filtro_anos == Some(faixa);
                            if pilula(ui, None, &rotulo, ativo, 34.0).clicked() {
                                app.filtro_anos = if ativo { None } else { Some(faixa) };
                                app.rotulo_anos = rotulo.clone();
                                mudou = true;
                            }
                        }
                        ui.add_space(12.0);
                        for (rotulo, idade) in [("Livre", 0i8), ("Até 10", 10), ("Até 12", 12), ("Até 14", 14), ("Até 16", 16)] {
                            let ativo = app.filtro_idade == Some(idade);
                            if pilula(ui, None, rotulo, ativo, 34.0).on_hover_text("Classificação indicativa").clicked() {
                                app.filtro_idade = if ativo { None } else { Some(idade) };
                                mudou = true;
                            }
                        }
                        ui.add_space(12.0);
                        for nota in [6u8, 7, 8] {
                            let ativo = app.filtro_nota == nota;
                            if pilula(ui, Some(Icone::Estrela), &format!("{nota}+"), ativo, 34.0).on_hover_text("Nota mínima").clicked() {
                                app.filtro_nota = if ativo { 0 } else { nota };
                                mudou = true;
                            }
                        }
                        // Origem: Saimo, cada lista da pessoa, cada add-on.
                        let opcoes = app.opcoes_de_origem();
                        if !opcoes.is_empty() {
                            ui.add_space(12.0);
                            for (id, nome) in opcoes {
                                let ativo = app.filtro_origem.as_deref() == Some(id.as_str());
                                if pilula(ui, None, &nome, ativo, 34.0).on_hover_text("Origem: o que você colocou").clicked() {
                                    app.escolher_origem(if ativo { None } else { Some(id) });
                                    mudou = true;
                                }
                            }
                        }
                        ui.add_space(12.0);
                        for (rotulo, valor) in [("Já assisti", 1u8), ("Não assisti", 2)] {
                            let ativo = app.filtro_vistos == valor;
                            if pilula(ui, None, rotulo, ativo, 34.0).on_hover_text("Assistidos").clicked() {
                                app.filtro_vistos = if ativo { 0 } else { valor };
                                mudou = true;
                            }
                        }
                        if mudou {
                            app.foco_vod = 0;
                        }
                    });
                });
        });
        topo = segunda.bottom() + 10.0;
    }

    // Coleções (colecoes.txt): Marvel, DC, Star Wars, Pixar, Netflix, temas.
    if !app.franquias.vazio() && !matches!(app.aba, Aba::Favoritos | Aba::Extras | Aba::Animes | Aba::Doramas) {
        let terceira = Rect::from_min_size(Pos2::new(conteudo.left(), topo), egui::vec2(conteudo.width(), 38.0));
        ui.scope_builder(egui::UiBuilder::new().max_rect(terceira), |ui| {
            egui::ScrollArea::horizontal()
                .id_salt("filtros-colecoes")
                .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 8.0;
                        let mut escolhida: Option<Option<String>> = None;
                        if pilula(ui, None, "Todas as coleções", app.filtro_colecao.is_none(), 34.0).clicked() {
                            escolhida = Some(None);
                        }
                        let mut grupo = String::new();
                        for f in app.franquias.filtros.clone() {
                            if f.grupo != grupo {
                                ui.add_space(12.0);
                                grupo = f.grupo.clone();
                            }
                            let ativo = app.filtro_colecao.as_deref() == Some(f.id.as_str());
                            if pilula(ui, None, &f.rotulo, ativo, 34.0).on_hover_text(&f.grupo).clicked() {
                                escolhida = Some(if ativo { None } else { Some(f.id.clone()) });
                            }
                        }
                        if let Some(c) = escolhida {
                            app.filtro_colecao = c;
                            app.foco_vod = 0;
                        }
                    });
                });
        });
        topo = terceira.bottom() + 10.0;
    }

    let lista = Rect::from_min_max(Pos2::new(area.left(), topo), area.max);
    ui.scope_builder(egui::UiBuilder::new().max_rect(lista), |ui| grade(app, ui));
}

/// As capas, só as linhas à vista.
fn grade(app: &mut App, ui: &mut egui::Ui) {
    let itens = app.itens_na_tela();
    let total = itens.len();
    let area = ui.max_rect();
    if total == 0 && !crate::vod::tem_acervo() && !crate::addons::tem_ativo() && app.aba != Aba::Favoritos {
        let aviso = match app.aba {
            Aba::Series => "Nenhuma série. Informe o endereço da lista de filmes e séries em Ajustes > Listas.",
            Aba::Animes => "Nenhum anime. Informe o endereço da lista de filmes e séries em Ajustes > Listas.",
            Aba::Doramas => "Nenhum dorama. Informe o endereço da lista de filmes e séries em Ajustes > Listas.",
            _ => "Nenhum filme. Informe o endereço da lista de filmes e séries em Ajustes > Listas.",
        };
        super::vazio_com_atalho(app, ui, area.center() - egui::vec2(0.0, 60.0), aviso);
        return;
    }
    if app.carregando_vod && total == 0 {
        ui.painter().text(area.center() - egui::vec2(0.0, 60.0), Align2::CENTER_CENTER, "Carregando…", normal(17.0), SECUNDARIO);
        return;
    }
    if total == 0 {
        let aviso = match app.aba {
            Aba::Favoritos => "Nenhum favorito ainda. Marque com S, com o botão direito ou na ficha.",
            Aba::Extras => "Nenhum título extra nesta letra.",
            _ if !app.busca_vod.trim().is_empty() => "Nenhum título com esse nome.",
            _ if !app.genero.is_empty() => "Nenhum título desse gênero.",
            _ => "Acervo a caminho…",
        };
        ui.painter().text(area.center() - egui::vec2(0.0, 60.0), Align2::CENTER_CENTER, aviso, normal(17.0), SECUNDARIO);
        return;
    }
    let (moldura, _) = medidas(Tipo::Capa);
    let util = area.width() - 2.0 * MARGEM;
    let colunas = (((util + ESPACO) / (moldura.x + ESPACO)).floor() as usize).max(1);
    app.colunas_vod = colunas;
    // A sobra fica dividida entre as colunas: a grade ocupa a largura toda.
    let passo_x = if colunas > 1 { (util - moldura.x) / (colunas - 1) as f32 } else { 0.0 };
    let linhas = total.div_ceil(colunas);
    let foco = app.foco_vod.min(total - 1);
    let andou = ui.input(|i| {
        i.key_pressed(egui::Key::ArrowDown) || i.key_pressed(egui::Key::ArrowUp)
            || i.key_pressed(egui::Key::ArrowLeft) || i.key_pressed(egui::Key::ArrowRight)
    }) && !ui.memory(|m| m.focused().is_some());

    let mut acao: Option<(usize, bool)> = None;
    egui::ScrollArea::vertical()
        .id_salt(("grade", app.aba as u8))
        .auto_shrink([false, false])
        .show_rows(ui, moldura.y + ESPACO, linhas + 1, |ui, faixa| {
            for linha in faixa {
                let (linha_rect, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), moldura.y + ESPACO), Sense::hover());
                for coluna in 0..colunas {
                    let indice = linha * colunas + coluna;
                    if indice >= total {
                        break;
                    }
                    let item = itens[indice].clone();
                    let rect = Rect::from_min_size(
                        Pos2::new(linha_rect.left() + MARGEM + coluna as f32 * passo_x, linha_rect.top()),
                        moldura,
                    );
                    let cartao = cartao_de_titulo(app, item, None);
                    let resposta = desenhar_cartao(app, ui, rect, &cartao, Tipo::Capa, indice == foco, egui::Id::new(("grade-cartao", indice)));
                    if indice == foco && andou {
                        ui.scroll_to_rect(rect, None);
                    }
                    if resposta.hovered() && ui.input(|i| i.pointer.delta() != egui::Vec2::ZERO) {
                        app.foco_vod = indice;
                    }
                    if resposta.clicked() {
                        acao = Some((indice, false));
                    }
                    if resposta.secondary_clicked() {
                        acao = Some((indice, true));
                    }
                }
            }
        });

    if let Some((indice, favoritar)) = acao {
        app.foco_vod = indice;
        let item = itens[indice].clone();
        if favoritar {
            app.favoritar_vod(item.titulo);
        } else {
            app.abrir_ficha(item.titulo.clone(), item.serie, Destino::Item(item));
        }
    }
}

// MARK: - Ajustes

/// Uma linha dos Ajustes (`item_painel`): o nome e o valor embaixo, e o bloco
/// branco no foco.
fn linha(ui: &mut egui::Ui, nome: &str, valor: &str, icone: Icone) -> egui::Response {
    let largura = ui.available_width();
    let (rect, resposta) = ui.allocate_exact_size(egui::vec2(largura, 72.0), Sense::click());
    let t = aceso(ui, resposta.id, resposta.hovered());
    let pintor = ui.painter();
    if t > 0.01 {
        pintor.rect_filled(rect, 12.0, egui::Color32::WHITE.gamma_multiply(t));
    }
    let tinta = TEXTO.lerp_to_gamma(FUNDO, t);
    let sub = SECUNDARIO.lerp_to_gamma(FUNDO.gamma_multiply(0.75), t);
    super::icones::pintar(pintor, icone, Pos2::new(rect.left() + 30.0, rect.center().y), 24.0, if t > 0.5 { FUNDO } else { acento() });
    pintor.text(Pos2::new(rect.left() + 60.0, rect.top() + 14.0), Align2::LEFT_TOP, nome, forte(18.0), tinta);
    pintor.text(Pos2::new(rect.left() + 60.0, rect.top() + 40.0), Align2::LEFT_TOP, valor, normal(15.0), sub);
    resposta.on_hover_cursor(egui::CursorIcon::PointingHand)
}

fn nome_do_idioma(codigo: &str) -> &'static str {
    match codigo {
        "pob" => "Português (Brasil)",
        "por" => "Português (Portugal)",
        "eng" => "Inglês",
        "spa" => "Espanhol",
        _ => "Desligadas",
    }
}

pub fn ajustes(app: &mut App, ui: &mut egui::Ui) {
    let area = ui.max_rect().shrink2(egui::vec2(MARGEM + 14.0, 30.0));
    let esquerda = Rect::from_min_size(area.min, egui::vec2((area.width() * 0.36).min(420.0), area.height()));
    let direita = Rect::from_min_max(Pos2::new(esquerda.right() + 30.0, area.top()), area.max);

    ui.scope_builder(egui::UiBuilder::new().max_rect(esquerda), |ui| {
        ui.add_space(40.0);
        ui.label(egui::RichText::new("Ajustes").font(forte(48.0)).color(TEXTO));
        ui.add_space(14.0);
        ui.label(egui::RichText::new(format!("Saimo TV {}", crate::VERSAO)).font(normal(18.0)).color(SECUNDARIO));
        ui.label(egui::RichText::new(if cfg!(target_os = "linux") { "para Linux" } else { "para Windows" }).font(normal(18.0)).color(SECUNDARIO));
        ui.add_space(26.0);
        ui.label(
            egui::RichText::new("Seus favoritos, o que ficou pela metade e a última rádio ficam guardados neste computador.")
                .font(normal(15.0))
                .color(SECUNDARIO),
        );
        ui.add_space(6.0);
        ui.label(egui::RichText::new(crate::catalogo::pasta().display().to_string()).font(normal(13.0)).color(super::APAGADO));
    });

    let mut acao: Option<u8> = None;
    ui.scope_builder(egui::UiBuilder::new().max_rect(direita), |ui| {
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            ui.set_max_width(direita.width().min(760.0));
            ui.add_space(34.0);
            // Os grupos: a tela abre com a lista deles; Esc volta à lista.
            let id_grupo = egui::Id::new("ajustes.grupo");
            let mut grupo: Option<u8> = ui.ctx().data(|d| d.get_temp(id_grupo)).flatten();
            if grupo.is_some() && ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)) {
                grupo = None;
            }
            const GRUPOS: [(&str, &str); 8] = [
                ("Listas e conteúdo", "Endereços, Minhas listas, addons e Debrid"),
                ("Reprodução", "Preencher, nitidez, volume, atraso e velocidade"),
                ("Legendas", "Idioma, tamanho, cor, posição e fundo"),
                ("Aparência e acessibilidade", "Tamanho da tela, negrito, foco reforçado, cor e brilho"),
                ("Perfis e estatísticas", "Trocar, gerenciar, seu tempo e episódios novos"),
                ("Saimo Connect", "Controle pelo celular"),
                ("Aplicativo", "Atualização, atalhos e tela cheia"),
                ("Controle parental", "Conteúdo adulto e senha"),
            ];
            match grupo {
                None => {
                    if !crate::perfis::kids_ativo() {
                        let sem_conta = !app.conta.logado();
                        let r = egui::Frame::NONE
                            .stroke(if sem_conta { egui::Stroke::new(2.0, acento()) } else { egui::Stroke::NONE })
                            .corner_radius(14.0)
                            .show(ui, |ui| linha(ui, "Conta Saimo", &app.conta.resumo(), Icone::Mais))
                            .inner;
                        if std::mem::take(&mut app.focar_primeira_linha) {
                            r.request_focus();
                        }
                        if r.clicked() {
                            acao = Some(40);
                        }
                        ui.add_space(6.0);
                    }
                    for (n, (nome, sobre)) in GRUPOS.iter().enumerate() {
                        if n == 7 && crate::perfis::kids_ativo() {
                            continue;
                        }
                        let sobre = if n == 3 { format!("{} · agora: {}", sobre, crate::acessibilidade::resumo()) } else { sobre.to_string() };
                        let r = linha(ui, nome, &sobre, Icone::Mais);
                        if crate::perfis::kids_ativo() && n == 0 && std::mem::take(&mut app.focar_primeira_linha) {
                            r.request_focus();
                        }
                        if r.clicked() {
                            grupo = Some(n as u8);
                            app.focar_primeira_linha = true;
                        }
                    }
                }
                Some(g) => {
                    let voltar = linha(ui, &format!("‹  {}", GRUPOS[g as usize].0), "Voltar à lista de ajustes (Esc)", Icone::Fechar);
                    if std::mem::take(&mut app.focar_primeira_linha) {
                        voltar.request_focus();
                    }
                    if voltar.clicked() {
                        grupo = None;
                    }
                    ui.add_space(14.0);
                }
            }
            if grupo == Some(0) {
                rotulo_de_secao(ui, "Listas");
                ui.add_space(4.0);
                let mostra = |l: Option<String>| l.unwrap_or_else(|| "Desligada".to_string());
                if linha(ui, "Lista de canais", &mostra(crate::listas::canais()), Icone::Link)
                    .on_hover_text("Ver, editar ou apagar o endereço")
                    .clicked()
                {
                    acao = Some(9);
                }
                if linha(ui, "Lista de filmes e séries", &mostra(crate::listas::filmes()), Icone::Link)
                    .on_hover_text("Ver, editar ou apagar o endereço")
                    .clicked()
                {
                    acao = Some(9);
                }
                ui.add_space(18.0);
                rotulo_de_secao(ui, "Minhas listas");
                ui.add_space(4.0);
                let resumo = match app.minhas_meta.len() {
                    0 => "Cole o link de uma lista .m3u. Ela fica só neste aparelho.".to_string(),
                    1 => format!("1 lista · {} canais", app.minhas_meta[0].canais),
                    n => format!("{n} listas · {} canais", app.minhas_meta.iter().map(|l| l.canais).sum::<usize>()),
                };
                if linha(ui, "Minhas listas", &resumo, Icone::Link).on_hover_text("Adicionar, atualizar ou remover listas .m3u").clicked() {
                    acao = Some(12);
                }
                ui.add_space(18.0);
                rotulo_de_secao(ui, "Addons e Debrid (Stremio)");
                ui.add_space(4.0);
                let qtd_addons = crate::addons::todos().len();
                let ativos_addons = crate::addons::ativos().len();
                let debrid_ativo = crate::debrid::config().tem_ativo();
                let resumo_addons = match (qtd_addons, debrid_ativo) {
                    (0, false) => "Nenhum addon instalado · clique para configurar ou escanear QR Code".to_string(),
                    (0, true) => "Debrid configurado · adicione um addon Stremio (/manifest.json)".to_string(),
                    (n, false) => format!("{ativos_addons} de {n} addons ativos · clique para gerenciar"),
                    (n, true) => format!("{ativos_addons} de {n} addons ativos · Debrid ligado"),
                };
                if linha(ui, "Addons e Debrid", &resumo_addons, Icone::Mais)
                    .on_hover_text("Instalar addons Stremio por URL/QR Code e configurar chaves TorBox / Real-Debrid / AllDebrid / Premiumize")
                    .clicked()
                {
                    acao = Some(13);
                }
            }
            if grupo == Some(1) {
                rotulo_de_secao(ui, "Reprodução");
                ui.add_space(4.0);
                let primeira = linha(ui, "Preencher a tela", if app.preencher { "Ligado: corta as bordas, sem faixas pretas" } else { "Desligado: o vídeo inteiro, com faixas se preciso" }, Icone::Preencher);
                if primeira.clicked() {
                    acao = Some(0);
                }
                if linha(ui, "Super Resolução (Upscaling)", &app.rotulo_upscaling(), Icone::TelaCheia).clicked() {
                    acao = Some(7);
                }
                if linha(ui, "Áudio Inteligente", if app.audio_inteligente { "Ligado: normaliza e equilibra o volume de todos os canais" } else { "Desligado: áudio original da transmissão" }, Icone::Som).clicked() {
                    acao = Some(10);
                }
                if linha(ui, "Zero Delay (Menor Atraso)", &app.rotulo_zero_delay(), Icone::Velocidade).clicked() {
                    acao = Some(11);
                }
                if linha(ui, "Velocidade dos filmes e séries", &format!("{}×", app.velocidade), Icone::Velocidade).clicked() {
                    acao = Some(1);
                }
                if linha(ui, "Som", &if app.mudo { "Sem som".to_string() } else { format!("Volume {}%", app.volume) }, if app.mudo { Icone::Mudo } else { Icone::Som }).clicked() {
                    acao = Some(2);
                }
            }
            if grupo == Some(2) {
                rotulo_de_secao(ui, "Legendas");
                ui.add_space(4.0);
                let idioma = legendas::idioma_guardado();
                if linha(ui, "Idioma preferido", nome_do_idioma(&idioma), Icone::Legendas).on_hover_text("Liga sozinha a primeira legenda deste idioma").clicked() {
                    acao = Some(3);
                }
                let est = crate::estilo_legenda::estilo();
                if linha(ui, "Tamanho da legenda", crate::estilo_legenda::TAMANHOS[est.tamanho].0, Icone::Teclado).clicked() {
                    crate::estilo_legenda::proximo_tamanho();
                }
                if linha(ui, "Cor da legenda", crate::estilo_legenda::CORES[est.cor].0, Icone::Estrela).clicked() {
                    crate::estilo_legenda::proxima_cor();
                }
                if linha(ui, "Posição da legenda", crate::estilo_legenda::POSICOES[est.posicao].0, Icone::Ajustes).clicked() {
                    crate::estilo_legenda::proxima_posicao();
                }
                if linha(ui, "Fundo da legenda", if est.fundo { "Com fundo" } else { "Sem fundo" }, Icone::Tocar).clicked() {
                    crate::estilo_legenda::alternar_fundo();
                }
            }
            if grupo == Some(3) {
                acessibilidade(ui);
                ui.add_space(18.0);
                rotulo_de_secao(ui, "Aparência");
                ui.add_space(4.0);
                if linha(ui, "Cor do app", crate::tema::CORES[crate::tema::indice()].0, Icone::Estrela).clicked() {
                    crate::tema::proximo();
                }
                let b = crate::brilho::valor();
                let desc = if b >= 100 { "100% (normal) · clique diminui 25%".to_string() } else { format!("{b}% · clique muda · em 0% qualquer tecla volta") };
                if linha(ui, "Brilho do app", &desc, Icone::TelaCheia).clicked() {
                    acao = Some(24);
                }
            }
            if grupo == Some(4) {
                rotulo_de_secao(ui, "Perfis");
                ui.add_space(4.0);
                let ativo = crate::perfis::ativo();
                let resumo = format!("{}{} · {} perfil(is)", ativo.nome, if ativo.kids { " (Kids)" } else { "" }, crate::perfis::todos().len());
                if linha(ui, "Trocar de perfil", &resumo, Icone::Mais).clicked() {
                    acao = Some(20);
                }
                if linha(ui, "Gerenciar perfis", "Criar, editar, avatares e perfil Kids (até 10)", Icone::Mais).clicked() {
                    acao = Some(21);
                }
                ui.add_space(18.0);
                rotulo_de_secao(ui, "Estatísticas");
                ui.add_space(4.0);
                linha(ui, "Seu tempo no Saimo", &crate::estatisticas::resumo(), Icone::Estrela);
                if linha(ui, "Séries favoritas com episódio novo", &crate::novos_episodios::resumo(), Icone::Estrela).clicked() {
                    crate::novos_episodios::dispensar_todos();
                }
            }
            if grupo == Some(5) {
                rotulo_de_secao(ui, "Saimo Connect");
                ui.add_space(4.0);
                let onde = match (crate::connect::ativo(), crate::connect::ip_local()) {
                    (true, Some(ip)) => format!("No ar em {ip}:{}: o app Saimo do celular acha este computador na mesma rede", crate::connect::porta()),
                    (true, None) => "No ar, mas sem rede local: ligue o computador ao Wi-Fi ou ao cabo".to_string(),
                    (false, _) => format!("Fora do ar: a porta {} está ocupada por outro programa", crate::connect::porta()),
                };
                linha(ui, "Controle pelo celular", &onde, Icone::Cast).on_hover_text(
                    "Se o Windows perguntar sobre o Firewall, permita em redes privadas: sem isso o celular não acha o computador",
                );
                let autorizados = crate::connect::quantos_autorizados();
                let resumo = match autorizados {
                    0 => "Nenhum celular autorizado".to_string(),
                    1 => "1 celular autorizado · clique para esquecer".to_string(),
                    n => format!("{n} celulares autorizados · clique para esquecer"),
                };
                if linha(ui, "Esquecer todos os celulares", &resumo, Icone::Fechar).clicked() {
                    acao = Some(8);
                }
            }
            if grupo == Some(6) {
                rotulo_de_secao(ui, "Aplicativo");
                ui.add_space(4.0);
                if linha(ui, "Procurar atualização", &format!("Você está na versão {}", crate::VERSAO), Icone::Baixar).clicked() {
                    acao = Some(4);
                }
                if linha(ui, "Atalhos do teclado", "H ou F1 mostra todos", Icone::Teclado).clicked() {
                    acao = Some(5);
                }
                if linha(ui, "Tela cheia", "F ou F11 · Esc sai", Icone::TelaCheia).clicked() {
                    acao = Some(6);
                }
            }
            if grupo == Some(7) && !crate::perfis::kids_ativo() {
            // Controle parental: no fim, separado e discreto. No Kids não aparece.
                ui.add_space(30.0);
                ui.scope(|ui| {
                    ui.set_opacity(0.7);
                    rotulo_de_secao(ui, "Controle parental");
                    ui.add_space(4.0);
                    let estado = if app.adulto_liberado() { "Liberado · clique para bloquear" } else { "Bloqueado · clique para liberar com a senha" };
                    if linha(ui, "Conteúdo adulto", estado, Icone::Mais).clicked() {
                        acao = Some(22);
                    }
                    let senha = if crate::perfis::senha_padrao() { "Ainda com a senha de fábrica" } else { "Senha própria" };
                    if linha(ui, "Trocar a senha", senha, Icone::Mais).clicked() {
                        acao = Some(23);
                    }
                    parental(app, ui);
                });
            }
            ui.ctx().data_mut(|d| d.insert_temp(id_grupo, grupo));
            ui.add_space(40.0);
        });
    });
    match acao {
        Some(0) => app.alternar_preencher(),
        Some(7) => app.alternar_upscaling(),
        Some(10) => app.alternar_audio_inteligente(),
        Some(11) => app.alternar_zero_delay(),
        Some(1) => {
            let ordem = [1.0, 1.25, 1.5, 2.0, 0.75];
            let atual = ordem.iter().position(|v| *v == app.velocidade).unwrap_or(0);
            app.definir_velocidade(ordem[(atual + 1) % ordem.len()]);
        }
        Some(2) => app.alternar_mudo(),
        Some(3) => {
            let ordem = ["", "pob", "por", "eng", "spa"];
            let atual = ordem.iter().position(|c| *c == legendas::idioma_guardado()).unwrap_or(0);
            legendas::guardar_idioma(ordem[(atual + 1) % ordem.len()]);
        }
        Some(9) => app.abrir_dialogo_listas(),
        Some(12) => app.abrir_minhas_listas(),
        Some(13) => app.addons_dialogo = Some(crate::addons_tela::DialogoAddons::novo()),
        Some(4) => app.procurar_atualizacao_agora(),
        Some(5) => app.ajuda_aberta = true,
        Some(6) => app.alternar_tela_cheia(ui.ctx()),
        // 100 -> 75 -> 50 -> 25 -> 0 -> 100.
        Some(24) => {
            let b = crate::brilho::valor() as i64;
            crate::brilho::definir(if b <= 0 { 100 } else { (b - 25).max(0) });
        }
        Some(20) => {
            app.perfis_tela = Some(super::perfis::Estado::novo(false, false));
        }
        Some(21) => {
            app.perfis_tela = Some(super::perfis::Estado::novo(false, true));
        }
        Some(22) => {
            if app.adulto_liberado() {
                app.definir_liberado(false);
            } else {
                ui.ctx().data_mut(|d| d.insert_temp(egui::Id::new("parental"), (1u8, String::new(), String::new(), String::new())));
            }
        }
        Some(23) => {
            ui.ctx().data_mut(|d| d.insert_temp(egui::Id::new("parental"), (2u8, String::new(), String::new(), String::new())));
        }
        Some(40) => app.conta.abrir(),
        Some(8) => {
            crate::connect::esquecer_todos();
            app.aviso = Some(("Celulares esquecidos. Na próxima conexão o computador vai perguntar de novo.".into(), std::time::Instant::now()));
        }
        _ => {}
    }
}

/// Acessibilidade com prévia: as escolhas mudam só o exemplo; "Aplicar" leva ao app.
fn acessibilidade(ui: &mut egui::Ui) {
    let id = egui::Id::new("acess.rascunho");
    let aplicado = crate::acessibilidade::atual();
    let mut r: crate::acessibilidade::Escolha = ui.ctx().data(|d| d.get_temp(id)).unwrap_or(aplicado);
    rotulo_de_secao(ui, "Acessibilidade");
    ui.add_space(4.0);
    ui.label(egui::RichText::new("Escolha e veja no exemplo. Nada muda no app até Aplicar.").font(normal(14.0)).color(SECUNDARIO));
    ui.add_space(6.0);
    if linha(ui, "Tamanho da tela", &format!("{} · clique troca", crate::acessibilidade::NOMES[r.nivel]), Icone::TelaCheia).clicked() {
        r.nivel = (r.nivel + 1) % crate::acessibilidade::ESCALAS.len();
    }
    if linha(ui, "Texto em negrito", if r.negrito { "Ligado · letras mais grossas" } else { "Desligado" }, Icone::Teclado).clicked() {
        r.negrito = !r.negrito;
    }
    if linha(ui, "Foco reforçado", if r.foco_forte { "Ligado · contorno amarelo onde o controle está" } else { "Desligado" }, Icone::Estrela).clicked() {
        r.foco_forte = !r.foco_forte;
    }
    // A prévia: tamanhos relativos ao que a tela já usa.
    let k = crate::acessibilidade::ESCALAS[r.nivel] / crate::acessibilidade::escala();
    let fonte = |n: f32| if r.negrito { forte(n * k) } else { egui::FontId::proportional(n * k) };
    ui.add_space(8.0);
    egui::Frame::NONE.fill(egui::Color32::from_black_alpha(90)).stroke(egui::Stroke::new(1.0, super::APAGADO)).corner_radius(14.0).inner_margin(16.0).show(ui, |ui| {
        ui.label(egui::RichText::new("PRÉVIA").font(forte(12.0 * k)).color(acento()));
        ui.label(egui::RichText::new("Filmes em alta").font(forte(22.0 * k)).color(TEXTO));
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            for (i, (nome, sub)) in [("A Odisseia", "2026 · Aventura"), ("Série do domingo", "T2 · E5")].iter().enumerate() {
                ui.vertical(|ui| {
                    ui.set_width(150.0 * k);
                    let (capa, _) = ui.allocate_exact_size(egui::vec2(150.0 * k, 84.0 * k), egui::Sense::hover());
                    ui.painter().rect_filled(capa, 8.0, egui::Color32::from_rgb(110, 90, 230));
                    if i == 0 {
                        let cor = if r.foco_forte { egui::Color32::from_rgb(255, 212, 0) } else { acento() };
                        ui.painter().rect_stroke(capa.expand(3.0), 10.0, egui::Stroke::new(if r.foco_forte { 5.0 } else { 3.0 }, cor), egui::StrokeKind::Outside);
                    }
                    ui.label(egui::RichText::new(*nome).font(fonte(15.0)).color(TEXTO));
                    ui.label(egui::RichText::new(*sub).font(fonte(12.0)).color(SECUNDARIO));
                });
                ui.add_space(14.0);
            }
        });
        ui.add_space(6.0);
        ui.label(egui::RichText::new("Clique para abrir · botão direito para favoritar").font(fonte(13.0)).color(SECUNDARIO));
    });
    ui.add_space(8.0);
    let mudou = r != aplicado;
    if linha(ui, "Aplicar", if mudou { "Leva estas escolhas para o app inteiro" } else { "Nada mudou ainda" }, Icone::Tocar).clicked() && mudou {
        crate::tela::aplicar_estilo(ui.ctx());
        crate::acessibilidade::aplicar(ui.ctx(), r);
    }
    if linha(ui, "Desfazer", "Volta ao que está aplicado", Icone::Fechar).clicked() {
        r = crate::acessibilidade::atual();
    }
    if linha(ui, "Voltar ao padrão", "Normal, sem negrito, foco comum", Icone::Fechar).clicked() {
        r = crate::acessibilidade::Escolha::default();
    }
    ui.ctx().data_mut(|d| d.insert_temp(id, r));
}

/// Faixas de ano do filtro: os três últimos anos, as décadas e antes de 1990.
pub(crate) fn faixas_de_ano() -> Vec<(String, (u32, u32))> {
    use chrono::Datelike;
    let atual = chrono::Local::now().year() as u32;
    let mut out: Vec<(String, (u32, u32))> = (0..3).map(|k| ((atual - k).to_string(), (atual - k, atual - k))).collect();
    let decada = atual / 10 * 10;
    if atual >= decada + 3 {
        out.push((format!("{decada}–{}", atual - 3), (decada, atual - 3)));
    }
    let mut d = decada - 10;
    while d >= 1990 {
        out.push((format!("Anos {d}"), (d, d + 9)));
        d -= 10;
    }
    out.push(("Antes de 1990".to_string(), (1, 1989)));
    out
}

/// O formulário do controle parental (liberar com a senha ou trocar a senha), quando aberto.
fn parental(app: &mut App, ui: &mut egui::Ui) {
    let id = egui::Id::new("parental");
    let Some((modo, mut senha, mut nova, mut aviso)) = ui.ctx().data(|d| d.get_temp::<(u8, String, String, String)>(id)) else {
        return;
    };
    let mut fechar = false;
    ui.horizontal(|ui| {
        ui.add(egui::TextEdit::singleline(&mut senha).password(true).hint_text(if modo == 2 { "Senha atual" } else { "Senha" }).desired_width(120.0));
        if modo == 2 {
            ui.add(egui::TextEdit::singleline(&mut nova).password(true).hint_text("Senha nova").desired_width(120.0));
        }
        if ui.button(if modo == 2 { "Trocar" } else { "Liberar" }).clicked() {
            if modo == 1 {
                if crate::perfis::conferir_senha(&senha) {
                    app.definir_liberado(true);
                    fechar = true;
                } else {
                    aviso = "Senha errada.".into();
                    senha.clear();
                }
            } else if !crate::perfis::conferir_senha(&senha) {
                aviso = "Senha atual errada.".into();
                senha.clear();
            } else if crate::perfis::trocar_senha(&senha, &nova) {
                fechar = true;
            } else {
                aviso = "A senha nova tem 4 números.".into();
            }
        }
        if ui.button("Cancelar").clicked() {
            fechar = true;
        }
        ui.label(egui::RichText::new(&aviso).color(egui::Color32::from_rgb(255, 179, 179)));
    });
    ui.ctx().data_mut(|d| {
        if fechar {
            d.remove::<(u8, String, String, String)>(id);
        } else {
            d.insert_temp(id, (modo, senha, nova, aviso));
        }
    });
}
