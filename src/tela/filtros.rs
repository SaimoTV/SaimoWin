//! Os filtros do acervo, iguais aos da TV Box: a fileira "Filtrar o acervo" no
//! alto das páginas, os botões "Gênero: Todos" no alto da grade e o painel que
//! entra pela direita (`GradeActivity`, `Painel` e `filaFiltros`).

use super::{aceso, forte, normal, Icone, acento, SECUNDARIO, TEXTO};
use crate::{Aba, App, OrdemExtra};
use eframe::egui::{self, Align2, Color32, Pos2, Rect, Sense};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Filtro {
    Tipo,
    Genero,
    Ano,
    Idade,
    Nota,
    Colecao,
    Origem,
    Pais,
    Vistos,
    Ordem,
}

impl Filtro {
    pub fn nome(self) -> &'static str {
        match self {
            Filtro::Tipo => "Tipo",
            Filtro::Genero => "Gênero",
            Filtro::Ano => "Ano",
            Filtro::Idade => "Idade",
            Filtro::Nota => "Nota",
            Filtro::Colecao => "Coleção",
            Filtro::Origem => "Origem",
            Filtro::Pais => "País",
            Filtro::Vistos => "Assistidos",
            Filtro::Ordem => "Ordem",
        }
    }
}

/// Os países de produção que o filtro oferece (código do TMDB, nome).
pub const PAISES: [(&str, &str); 13] = [
    ("BR", "Brasil"), ("US", "Estados Unidos"), ("KR", "Coreia do Sul"), ("JP", "Japão"), ("GB", "Reino Unido"),
    ("FR", "França"), ("ES", "Espanha"), ("MX", "México"), ("IN", "Índia"), ("TR", "Turquia"), ("CN", "China"),
    ("DE", "Alemanha"), ("IT", "Itália"),
];

#[derive(Clone)]
enum Escolha {
    Tipo(Option<bool>),
    Genero(String),
    Ano(Option<(u32, u32)>, String),
    Idade(Option<i8>),
    Nota(u8),
    Colecao(Option<String>),
    Origem(Option<String>),
    Pais(Option<String>),
    Vistos(u8),
    Ordem(bool, Option<OrdemExtra>),
}

#[derive(Clone)]
struct Opcao {
    rotulo: String,
    detalhe: String,
    marcado: bool,
    escolha: Escolha,
}

/// O painel aberto.
pub struct Painel {
    titulo: &'static str,
    opcoes: Vec<Opcao>,
    foco: usize,
    /// Falta rolar até o item em foco.
    rolar: bool,
}

fn opcao(rotulo: impl Into<String>, marcado: bool, escolha: Escolha) -> Opcao {
    Opcao { rotulo: rotulo.into(), detalhe: String::new(), marcado, escolha }
}

impl App {
    /// Os filtros voltam ao começo: cada grade aberta é uma grade nova.
    pub(crate) fn limpar_filtros(&mut self) {
        self.genero.clear();
        self.busca_vod.clear();
        self.filtro_tipo = None;
        self.filtro_anos = None;
        self.filtro_idade = None;
        self.filtro_nota = 0;
        self.filtro_colecao = None;
        self.filtro_pais = None;
        self.filtro_vistos = 0;
        self.ordem_az = false;
        self.ordem_extra = None;
        if self.filtro_origem.is_some() {
            self.escolher_origem(None);
        }
    }

    /// A grade de um tipo (ou do acervo inteiro, no On Demand), já com o painel
    /// do filtro escolhido aberto.
    pub(crate) fn abrir_grade(&mut self, aba: Aba, filtro: Option<Filtro>) {
        self.abrir_secao(aba);
        self.limpar_filtros();
        self.explorar = true;
        self.foco_vod = 0;
        // As coleções precisam do acervo para contar os títulos; o painel abre
        // no quadro seguinte, quando a grade já existe.
        self.painel_pedido = filtro;
    }

    pub(crate) fn abrir_painel(&mut self, filtro: Filtro) {
        let opcoes = self.opcoes_do_filtro(filtro);
        let foco = opcoes.iter().position(|o| o.marcado).unwrap_or(0);
        self.painel_filtro = Some(Painel { titulo: filtro.nome(), opcoes, foco, rolar: true });
    }

    fn opcoes_do_filtro(&self, filtro: Filtro) -> Vec<Opcao> {
        match filtro {
            Filtro::Tipo => [(None, "Filmes e séries"), (Some(false), "Filmes"), (Some(true), "Séries")]
                .into_iter()
                .map(|(v, r)| opcao(r, self.filtro_tipo == v, Escolha::Tipo(v)))
                .collect(),
            Filtro::Genero => std::iter::once(opcao("Todos", self.genero.is_empty(), Escolha::Genero(String::new())))
                .chain(self.generos.todos.iter().map(|g| opcao(g.clone(), &self.genero == g, Escolha::Genero(g.clone()))))
                .collect(),
            Filtro::Ano => std::iter::once(opcao("Todos", self.filtro_anos.is_none(), Escolha::Ano(None, String::new())))
                .chain(super::grade::faixas_de_ano().into_iter().map(|(r, faixa)| {
                    opcao(r.clone(), self.filtro_anos == Some(faixa), Escolha::Ano(Some(faixa), r))
                }))
                .collect(),
            Filtro::Idade => std::iter::once(opcao("Todos", self.filtro_idade.is_none(), Escolha::Idade(None)))
                .chain([0i8, 10, 12, 14, 16].into_iter().map(|i| {
                    opcao(rotulo_de_idade(i), self.filtro_idade == Some(i), Escolha::Idade(Some(i)))
                }))
                .collect(),
            Filtro::Nota => [0u8, 6, 7, 8]
                .into_iter()
                .map(|n| opcao(rotulo_de_nota(n), self.filtro_nota == n, Escolha::Nota(n)))
                .collect(),
            Filtro::Colecao => {
                // Só as que têm algum título nesta grade, com quantos.
                let base = self.titulos_da_grade();
                let todas = opcao("Todas", self.filtro_colecao.is_none(), Escolha::Colecao(None));
                std::iter::once(todas)
                    .chain(self.franquias.filtros.iter().filter_map(|f| {
                        let n = base.iter().filter(|(t, serie)| self.franquias.tem(t, *serie, &f.id)).count();
                        (n > 0).then(|| Opcao {
                            rotulo: f.rotulo.clone(),
                            detalhe: format!("{} · {n}", f.grupo),
                            marcado: self.filtro_colecao.as_deref() == Some(f.id.as_str()),
                            escolha: Escolha::Colecao(Some(f.id.clone())),
                        })
                    }))
                    .collect()
            }
            Filtro::Origem => std::iter::once(opcao("Tudo", self.filtro_origem.is_none(), Escolha::Origem(None)))
                .chain(self.opcoes_de_origem().into_iter().map(|(id, nome)| Opcao {
                    detalhe: if id == "saimo" {
                        "Acervo do Saimo"
                    } else if id.starts_with("lista:") {
                        "Lista que você adicionou"
                    } else {
                        "Addon que você instalou"
                    }
                    .into(),
                    rotulo: nome,
                    marcado: self.filtro_origem.as_deref() == Some(id.as_str()),
                    escolha: Escolha::Origem(Some(id)),
                }))
                .collect(),
            Filtro::Pais => std::iter::once(opcao("Todos", self.filtro_pais.is_none(), Escolha::Pais(None)))
                .chain(PAISES.iter().map(|(codigo, nome)| {
                    opcao(*nome, self.filtro_pais.as_deref() == Some(codigo), Escolha::Pais(Some(codigo.to_string())))
                }))
                .collect(),
            Filtro::Vistos => [(0u8, "Todos"), (1, "Só os que já assisti"), (2, "Só os que não assisti")]
                .into_iter()
                .map(|(v, r)| opcao(r, self.filtro_vistos == v, Escolha::Vistos(v)))
                .collect(),
            Filtro::Ordem => {
                let mut ordens = vec![(false, None, "Mais novos"), (true, None, "A–Z")];
                if !self.info.vazio() {
                    ordens.push((false, Some(OrdemExtra::Melhores), "Mais bem avaliados"));
                    ordens.push((false, Some(OrdemExtra::Populares), "Mais populares"));
                }
                ordens
                    .into_iter()
                    .map(|(az, extra, r)| {
                        let marcado = self.ordem_extra == extra && (extra.is_some() || self.ordem_az == az);
                        opcao(r, marcado, Escolha::Ordem(az, extra))
                    })
                    .collect()
            }
        }
    }

    fn aplicar_escolha(&mut self, escolha: Escolha) {
        match escolha {
            Escolha::Tipo(v) => self.filtro_tipo = v,
            Escolha::Genero(g) => self.genero = g,
            Escolha::Ano(faixa, rotulo) => {
                self.filtro_anos = faixa;
                self.rotulo_anos = rotulo;
            }
            Escolha::Idade(v) => self.filtro_idade = v,
            Escolha::Nota(v) => self.filtro_nota = v,
            Escolha::Colecao(v) => self.filtro_colecao = v,
            Escolha::Origem(v) => self.escolher_origem(v),
            Escolha::Pais(v) => self.filtro_pais = v,
            Escolha::Vistos(v) => self.filtro_vistos = v,
            Escolha::Ordem(az, extra) => {
                self.ordem_az = az;
                self.ordem_extra = extra;
            }
        }
        self.foco_vod = 0;
    }

    /// Setas, Enter e Esc com o painel aberto.
    pub(crate) fn tecla_no_painel(&mut self, key: egui::Key) {
        let Some(p) = self.painel_filtro.as_mut() else { return };
        match key {
            egui::Key::ArrowDown => {
                p.foco = (p.foco + 1).min(p.opcoes.len().saturating_sub(1));
                p.rolar = true;
            }
            egui::Key::ArrowUp => {
                p.foco = p.foco.saturating_sub(1);
                p.rolar = true;
            }
            egui::Key::Enter => {
                let escolha = p.opcoes.get(p.foco).map(|o| o.escolha.clone());
                self.painel_filtro = None;
                if let Some(e) = escolha {
                    self.aplicar_escolha(e);
                }
            }
            egui::Key::Escape | egui::Key::Backspace | egui::Key::ArrowRight => self.painel_filtro = None,
            _ => {}
        }
    }

    /// Os filtros que a grade aberta oferece, na ordem da TV Box.
    fn filtros_da_grade(&self) -> Vec<Filtro> {
        let fechada = matches!(self.aba, Aba::Favoritos | Aba::Extras);
        let colecao_propria = matches!(self.aba, Aba::Animes | Aba::Doramas);
        let com_detalhes = !self.info.vazio() && !fechada;
        [
            (Filtro::Tipo, self.aba == Aba::OnDemand),
            (Filtro::Genero, !self.generos.todos.is_empty() && !fechada),
            (Filtro::Ano, com_detalhes),
            (Filtro::Idade, com_detalhes),
            (Filtro::Nota, com_detalhes),
            (Filtro::Colecao, !self.franquias.vazio() && !fechada),
            (Filtro::Origem, !fechada && !colecao_propria && !self.opcoes_de_origem().is_empty()),
            (Filtro::Pais, com_detalhes),
            (Filtro::Vistos, self.aba != Aba::Extras),
            (Filtro::Ordem, true),
        ]
        .into_iter()
        .filter_map(|(f, sim)| sim.then_some(f))
        .collect()
    }

    /// O que está escolhido, como aparece no botão.
    fn valor_do_filtro(&self, filtro: Filtro) -> String {
        match filtro {
            Filtro::Tipo => match self.filtro_tipo {
                None => "Filmes e séries".into(),
                Some(false) => "Filmes".into(),
                Some(true) => "Séries".into(),
            },
            Filtro::Genero if !self.genero.is_empty() => self.genero.clone(),
            Filtro::Ano if self.filtro_anos.is_some() => self.rotulo_anos.clone(),
            Filtro::Idade => self.filtro_idade.map(rotulo_de_idade).unwrap_or_else(|| "Todos".into()),
            Filtro::Nota => rotulo_de_nota(self.filtro_nota),
            Filtro::Colecao => self
                .filtro_colecao
                .as_deref()
                .and_then(|id| self.franquias.filtros.iter().find(|f| f.id == id))
                .map(|f| f.rotulo.clone())
                .unwrap_or_else(|| "Todas".into()),
            Filtro::Origem => self
                .filtro_origem
                .as_ref()
                .and_then(|o| self.opcoes_de_origem().into_iter().find(|(id, _)| id == o).map(|(_, n)| n))
                .unwrap_or_else(|| "Tudo".into()),
            Filtro::Pais => PAISES
                .iter()
                .find(|(c, _)| self.filtro_pais.as_deref() == Some(c))
                .map(|(_, n)| n.to_string())
                .unwrap_or_else(|| "Todos".into()),
            Filtro::Vistos => match self.filtro_vistos {
                1 => "Só assistidos".into(),
                2 => "Não assistidos".into(),
                _ => "Todos".into(),
            },
            Filtro::Ordem => match self.ordem_extra {
                Some(OrdemExtra::Melhores) => "Mais bem avaliados".into(),
                Some(OrdemExtra::Populares) => "Mais populares".into(),
                None if self.ordem_az => "A–Z".into(),
                None => "Mais novos".into(),
            },
            _ => "Todos".into(),
        }
    }
}

fn rotulo_de_idade(i: i8) -> String {
    if i == 0 { "Livre".into() } else { format!("Até {i} anos") }
}

fn rotulo_de_nota(n: u8) -> String {
    if n == 0 { "Qualquer".into() } else { format!("{n} ou mais") }
}

/// A linha de botões no alto da grade: "Gênero: Todos ▾".
pub(super) fn barra(app: &mut App, ui: &mut egui::Ui) {
    if let Some(f) = app.painel_pedido.take() {
        app.abrir_painel(f);
    }
    let mut abrir = None;
    egui::ScrollArea::horizontal()
        .id_salt("filtros-da-grade")
        .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 10.0;
                for filtro in app.filtros_da_grade() {
                    let rotulo = format!("{}: {}  ⏷", filtro.nome(), app.valor_do_filtro(filtro));
                    if super::pilula(ui, None, &rotulo, false, 40.0).clicked() {
                        abrir = Some(filtro);
                    }
                }
            });
        });
    if let Some(f) = abrir {
        app.abrir_painel(f);
    }
}

/// O painel pela direita: o escuro atrás fecha, como o VOLTAR da TV.
pub(super) fn painel(app: &mut App, ctx: &egui::Context) {
    // A grade saiu de cena (outra aba, um título aberto): o painel vai junto.
    if app.serie_aberta.is_some() || app.ficha_aberta.is_some() || app.tocando_vod.is_some() {
        app.painel_filtro = None;
    }
    let Some(p) = app.painel_filtro.as_mut() else { return };
    let tela = ctx.content_rect();
    let largura = (tela.width() * 0.4).clamp(320.0, 520.0);
    let mut fechar = false;
    let mut escolhida = None;
    egui::Area::new(egui::Id::new("painel-de-filtro"))
        .order(egui::Order::Foreground)
        .fixed_pos(tela.min)
        .show(ctx, |ui| {
            let fundo = ui.allocate_rect(tela, Sense::click());
            ui.painter().rect_filled(tela, 0.0, Color32::from_black_alpha(90));
            let folha = Rect::from_min_max(Pos2::new(tela.right() - largura, tela.top()), tela.max);
            ui.painter().rect_filled(folha, 0.0, Color32::from_rgba_unmultiplied(17, 23, 34, 247));
            // A folha engole os cliques: só o escuro fecha.
            ui.interact(folha, egui::Id::new("folha-do-painel"), Sense::click());
            if fundo.clicked() {
                fechar = true;
            }
            let dentro = folha.shrink2(egui::vec2(24.0, 24.0));
            ui.scope_builder(egui::UiBuilder::new().max_rect(dentro), |ui| {
                ui.label(egui::RichText::new(p.titulo).font(forte(26.0)).color(TEXTO));
                ui.add_space(14.0);
                egui::ScrollArea::vertical().id_salt("opcoes-do-painel").auto_shrink([false, false]).show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 4.0;
                    for (i, o) in p.opcoes.iter().enumerate() {
                        let altura = if o.detalhe.is_empty() { 46.0 } else { 58.0 };
                        let (r, resposta) = ui.allocate_exact_size(egui::vec2(ui.available_width(), altura), Sense::click());
                        if resposta.hovered() && ui.input(|i| i.pointer.delta() != egui::Vec2::ZERO) {
                            p.foco = i;
                        }
                        // A linha em foco fica branca, como na TV.
                        let t = aceso(ui, resposta.id, p.foco == i);
                        let focada = p.foco == i;
                        ui.painter().rect_filled(r, 12.0, Color32::from_white_alpha((18.0 + 222.0 * t) as u8));
                        let tinta = if focada { Color32::from_rgb(12, 16, 24) } else { TEXTO };
                        let apoio = if focada { Color32::from_rgb(70, 76, 90) } else { SECUNDARIO };
                        let x = r.left() + 18.0;
                        if o.detalhe.is_empty() {
                            ui.painter().text(Pos2::new(x, r.center().y), Align2::LEFT_CENTER, &o.rotulo, normal(17.0), tinta);
                        } else {
                            ui.painter().text(Pos2::new(x, r.top() + 19.0), Align2::LEFT_CENTER, &o.rotulo, normal(17.0), tinta);
                            ui.painter().text(Pos2::new(x, r.top() + 40.0), Align2::LEFT_CENTER, &o.detalhe, normal(13.0), apoio);
                        }
                        if o.marcado {
                            let marca = Rect::from_center_size(Pos2::new(r.right() - 26.0, r.center().y), egui::vec2(20.0, 20.0));
                            super::icones::pintar(ui.painter(), Icone::Certo, marca.center(), marca.width(), if focada { tinta } else { acento() });
                        }
                        if focada && p.rolar {
                            ui.scroll_to_rect(r, None);
                        }
                        if resposta.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                            escolhida = Some(o.escolha.clone());
                        }
                    }
                    p.rolar = false;
                });
            });
        });
    if fechar || escolhida.is_some() {
        app.painel_filtro = None;
    }
    if let Some(e) = escolhida {
        app.aplicar_escolha(e);
    }
}
