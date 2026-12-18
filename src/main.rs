//! Saimo TV para Windows.
//!
//! Aplicativo nativo: a janela, a lista e o letreiro são desenhados pela GPU
//! (egui sobre OpenGL) e o vídeo é do mpv, que desenha no mesmo framebuffer.
//! Não há navegador nem página HTML em lugar nenhum.
//!
//! A lista é a mesma dos outros aplicativos, baixada do repositório publicado.

// Sem console preto atrás da janela quando alguém abre pelo Explorer.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod dlna;
mod regionais;
mod personalizado;
mod addons_canais;
mod acessibilidade;
mod abertura;
mod diagnostico;
mod atualizacao;
mod filtro_lista;
mod fontes_desativadas;
mod fonte_preferida;
mod destaques;
mod generos;
mod info_titulos;
mod categorias_vod;
mod colecoes_vod;
mod novelinhas;
mod ficha;
mod catalogo;
mod cofre;
mod protegido;
mod mpv;
mod progresso;
mod remocoes;
mod pulos;
mod radios;
mod legendas;
mod midia;
mod bateria;
mod connect;
mod controle;
mod rede;
mod listas;
mod minhas_listas;
mod brilho;
mod classificar;
mod acervo_lista;
mod minhas_listas_tela;
mod addons;
mod addons_tela;
mod debrid;
mod motor_torrent;
mod qr;
mod xtream;
mod seletor;
mod sincronia;
mod perfis;
mod estatisticas;
mod estilo_legenda;
mod novos_episodios;
mod tema;
mod conta;
mod telemetria;

use catalogo::Canal;
use eframe::egui;
use std::collections::HashMap;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::time::{Duration, Instant};

pub const VERSAO: &str = env!("CARGO_PKG_VERSION");
pub const AGENTE: &str =
    "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/126.0 Safari/537.36";
/// Código que revela os canais restritos, o mesmo dos outros aplicativos.
/// Uma fonte que não abre neste tempo está fora: vai para a próxima.
const ESPERA_DA_FONTE: Duration = Duration::from_secs(14);
const SUMIR_LETREIRO: Duration = Duration::from_secs(6);

/// Fabricante, placa e versão do OpenGL, para o `inicio.txt`.
fn gl_info(cc: &eframe::CreationContext<'_>) -> String {
    use eframe::glow::HasContext;
    let Some(gl) = cc.gl.as_ref() else { return "sem contexto OpenGL".into() };
    unsafe {
        format!(
            "{} | {} | OpenGL {}",
            gl.get_parameter_string(eframe::glow::VENDOR),
            gl.get_parameter_string(eframe::glow::RENDERER),
            gl.get_parameter_string(eframe::glow::VERSION)
        )
    }
}

/// Identifica a placa de vídeo ativa (NVIDIA, AMD ou Intel) pelo contexto OpenGL.
fn detectar_gpu(cc: &eframe::CreationContext<'_>) -> &'static str {
    use eframe::glow::HasContext;
    let Some(gl) = cc.gl.as_ref() else { return "GPU" };
    let info = unsafe {
        format!(
            "{} {}",
            gl.get_parameter_string(eframe::glow::VENDOR),
            gl.get_parameter_string(eframe::glow::RENDERER)
        )
        .to_ascii_lowercase()
    };
    if info.contains("nvidia") || info.contains("geforce") || info.contains("rtx") || info.contains("gtx") || info.contains("quadro") {
        "NVIDIA GPU"
    } else if info.contains("amd") || info.contains("radeon") || info.contains("ati ") {
        "AMD Radeon GPU"
    } else if info.contains("intel") || info.contains("arc") || info.contains("iris") || info.contains("uhd") {
        "Intel GPU"
    } else {
        "GPU"
    }
}

/// Enquanto o app está aberto o Windows não apaga a tela, não liga a proteção de tela nem
/// dorme (era o relato de quem deixava um filme ou o menu aberto). Vale para esta thread, a da
/// interface, e some sozinho quando o app fecha.
#[cfg(windows)]
fn manter_tela_acesa() {
    use windows::Win32::System::Power::{SetThreadExecutionState, ES_CONTINUOUS, ES_DISPLAY_REQUIRED, ES_SYSTEM_REQUIRED};
    unsafe {
        SetThreadExecutionState(ES_CONTINUOUS | ES_DISPLAY_REQUIRED | ES_SYSTEM_REQUIRED);
    }
}

#[cfg(not(windows))]
fn manter_tela_acesa() {}

fn main() -> eframe::Result<()> {
    diagnostico::iniciar();
    novos_episodios::iniciar();
    // Se o app cair, a causa fica em falhas.txt (pasta de dados do app, com
    // as últimas ocorrências): sem console no Windows, sem isto um "fechou
    // sozinho" chegava sem pista nenhuma.
    let padrao = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let caminho = catalogo::pasta().join("falhas.txt");
        let antes = std::fs::read_to_string(&caminho).unwrap_or_default();
        let antes: String = antes.chars().rev().take(20_000).collect::<Vec<_>>().into_iter().rev().collect();
        let quando = chrono::Local::now().format("%Y-%m-%d %H:%M:%S");
        let _ = std::fs::write(&caminho, format!("{antes}[{quando}] versão {} — {info}\n", env!("CARGO_PKG_VERSION")));
        diagnostico::etapa(&format!("pânico: {info}"));
        padrao(info);
    }));
    let mut janela = egui::ViewportBuilder::default()
        .with_title("Saimo TV")
        .with_inner_size([1280.0, 720.0])
        .with_min_inner_size([800.0, 480.0]);
    // No Linux o painel e o Wayland ligam a janela ao saimo-tv.desktop por este
    // nome, e é de lá que sai o ícone da barra de tarefas.
    #[cfg(target_os = "linux")]
    {
        janela = janela.with_app_id("saimo-tv");
        if let Ok(img) = image::load_from_memory(include_bytes!("../assets/logo.png")) {
            let img = img.to_rgba8();
            let (width, height) = img.dimensions();
            janela = janela.with_icon(egui::IconData { rgba: img.into_raw(), width, height });
        }
    }
    if std::env::var("SAIMO_FOTO").is_ok() {
        // Foto de teste: abre sem tomar o foco de quem está usando a máquina.
        janela = janela.with_active(false);
        // SAIMO_FOTO_TAMANHO=LxA: fotografa a janela nesse tamanho (telas pequenas).
        if let Some((l, a)) = std::env::var("SAIMO_FOTO_TAMANHO").ok().and_then(|v| {
            let (l, a) = v.split_once('x')?;
            Some((l.parse::<f32>().ok()?, a.parse::<f32>().ok()?))
        }) {
            janela = janela.with_inner_size([l, a]).with_min_inner_size([l.min(800.0), a.min(480.0)]);
        }
    }
    let opcoes = eframe::NativeOptions {
        viewport: janela,
        ..Default::default()
    };
    let software = gl_software::preparar();
    diagnostico::etapa(if software { "criando a janela e o contexto OpenGL (por software, Mesa)" } else { "criando a janela e o contexto OpenGL" });
    let resultado = eframe::run_native("Saimo TV", opcoes, Box::new(|cc| Ok(Box::new(App::novo(cc)))));
    if let Err(e) = &resultado {
        // Placa ou driver sem OpenGL 2 (ex.: o adaptador básico da Microsoft):
        // abre de novo com o OpenGL por software que vai junto (pasta mesa).
        if !software && gl_software::relancar(&e.to_string()) {
            return Ok(());
        }
        diagnostico::erro_fatal(&e.to_string());
    }
    resultado
}

/// OpenGL por software (Mesa llvmpipe, `mesa\opengl32.dll` ao lado do .exe) para
/// computadores sem OpenGL de verdade: lá o eframe não cria o contexto ("glutin
/// error: extension to create ES context with wgl is not present") e o app não
/// abria. Carregar a DLL do Mesa antes da janela faz o glutin usá-la no lugar
/// da do Windows. Fica marcado em `gl-software.txt` por 7 dias (depois tenta a
/// placa de novo: o driver pode ter sido atualizado).
mod gl_software {
    #[cfg(windows)]
    fn dll() -> Option<std::path::PathBuf> {
        let p = std::env::current_exe().ok()?.parent()?.join("mesa").join("opengl32.dll");
        p.exists().then_some(p)
    }

    #[cfg(windows)]
    fn marca() -> std::path::PathBuf {
        crate::catalogo::pasta().join("gl-software.txt")
    }

    /// Carrega o Mesa se o computador precisa dele. Devolve se carregou.
    pub fn preparar() -> bool {
        #[cfg(windows)]
        {
            let pedido = std::env::var("SAIMO_GL_SOFTWARE").is_ok();
            let marcado = std::fs::metadata(marca())
                .and_then(|m| m.modified())
                .is_ok_and(|t| t.elapsed().map(|d| d.as_secs() < 7 * 24 * 3600).unwrap_or(true));
            if !(pedido || marcado) {
                return false;
            }
            let Some(caminho) = dll() else { return false };
            // llvmpipe (CPU): o que funciona em qualquer máquina, até sem driver de vídeo.
            if std::env::var("GALLIUM_DRIVER").is_err() {
                std::env::set_var("GALLIUM_DRIVER", "llvmpipe");
            }
            // A biblioteca fica carregada até o fim (o glutin pega a já carregada pelo nome).
            // LOAD_WITH_ALTERED_SEARCH_PATH: as DLLs de que o Mesa depende (libgallium_wgl.dll) vêm da pasta dele.
            match unsafe { libloading::os::windows::Library::load_with_flags(&caminho, libloading::os::windows::LOAD_WITH_ALTERED_SEARCH_PATH) } {
                Ok(lib) => {
                    std::mem::forget(lib);
                    true
                }
                Err(e) => {
                    crate::diagnostico::etapa(&format!("Mesa não carregou: {e}"));
                    false
                }
            }
        }
        #[cfg(not(windows))]
        false
    }

    /// Falhou o OpenGL da placa: marca e abre o app de novo, já com o Mesa.
    pub fn relancar(erro: &str) -> bool {
        #[cfg(windows)]
        {
            let e = erro.to_lowercase();
            if !(e.contains("glutin") || e.contains("opengl") || e.contains("wgl") || e.contains("context")) {
                return false;
            }
            if dll().is_none() {
                return false;
            }
            let _ = std::fs::write(marca(), erro);
            crate::diagnostico::etapa("sem OpenGL na placa: abrindo de novo com o Mesa");
            let Ok(exe) = std::env::current_exe() else { return false };
            std::process::Command::new(exe).args(std::env::args().skip(1)).spawn().is_ok()
        }
        #[cfg(not(windows))]
        {
            let _ = erro;
            false
        }
    }
}

/// Recados que chegam das threads de fundo.
enum Recado {
    Catalogo(Vec<Canal>),
    /// Canais dos addons de TV (catálogos que não são filme nem série).
    CanaisDeAddon(Vec<Canal>),
    /// O addon respondeu com o vídeo do canal pedido (endereço stremio-canal:...).
    CanalDeAddonPronto(String),
    Restritos(Vec<Canal>),
    /// O resultado do teste dos endereços da janela de listas (true = abriu).
    ListasTestadas(Vec<(listas::Lista, bool)>),
    /// Terminou um download de "Minhas listas": a lista (se já existia), o erro
    /// (se houve) e se foi a atualização automática, que não incomoda ninguém.
    MinhasListas { id: Option<String>, erro: Option<minhas_listas::Erro>, silencioso: bool },
    /// A agenda com os placares; `None` quando a agenda não veio.
    Eventos(Option<Vec<eventos::Jogo>>),
    Logo(String, egui::ColorImage),
    /// O pedido da imagem saiu da fila antes de ser baixado: pode ser pedido de novo.
    LogoEsquecido(String),
    Atualizacao(atualizacao::Versao),
    Guia,
    Gavetas(Vec<vod::Gaveta>),
    Filmes(String, Vec<vod::Filme>),
    Series(String, Vec<vod::Serie>),
    Colecao(Aba, Vec<(vod::Serie, Vec<vod::Episodio>)>),
    Destaques(Vec<destaques::Fila>),
    Generos(generos::Generos),
    Categorias(categorias_vod::CategoriasVod),
    Colecoes(colecoes_vod::ColecoesVod),
    Novelinhas(novelinhas::Novelinhas),
    Info(info_titulos::InfoDosTitulos),
    Episodios(String, Vec<vod::Episodio>),
    Acervo(Vec<vod::Achado>),
    /// A lista de servidores desligados mudou: a lista de canais muda junto.
    FontesDesativadas,
    /// A ficha de um título chegou: sinopse, duração, gêneros e elenco.
    Ficha(String, bool, Option<ficha::Ficha>),
    /// Os trabalhos de um ator, como o TMDB os devolve. O cruzamento com o
    /// acervo é feito na thread do desenho, que é onde o índice está.
    Filmografia(u32, Vec<ficha::Credito>),
    /// As sugestões do TMDB para o título da ficha aberta (saga e recomendações),
    /// também cruzadas com o acervo na thread do desenho.
    Sugestoes(String, bool, Vec<ficha::Credito>),
    /// A busca por nome de pessoa: o termo e, de cada pessoa achada, o nome e
    /// os trabalhos dela no TMDB.
    BuscaPessoas(String, Vec<(String, Vec<ficha::Credito>)>),
    /// As TVs DLNA que responderam na rede.
    DlnaTvs(Vec<dlna::Aparelho>),
    /// O catálogo do add-on escolhido em Origem: o id e as obras.
    ObrasDaOrigem(String, Vec<addons_tela::ObraAddon>),
    /// Resultado de mandar um vídeo para a TV: a TV (se aceitou) e o aviso.
    DlnaTocou(Option<dlna::Aparelho>, String),
    /// As legendas do OpenSubtitles para o título que está tocando.
    Legendas(String, Vec<legendas::Opcao>),
    /// O arquivo de uma legenda foi baixado (ou não).
    LegendaPronta(String, legendas::Opcao, Option<std::path::PathBuf>),
    /// Quem é o ator aberto: foto, biografia, de onde é.
    Perfil(u32, Option<ficha::Perfil>),
    /// Onde pular no que está tocando, pelo TheIntroDB.
    Marcas(String, pulos::Marcas),
    /// A lista de rádios publicada.
    Radios(Vec<radios::Radio>),
    /// A ficha do título em destaque chegou (fica guardada no `ficha`).
    FichaDoDestaque,
    /// Os episódios de uma temporada, pelo TMDB (ficam guardados no `ficha`).
    Temporada,
    /// A procura pedida nos Ajustes não achou versão nova.
    SemAtualizacao,
    /// Resultado de adicionar um addon Stremio em segundo plano.
    AddonAdicionado(Result<addons::AddonInstalado, String>),
    /// Filas de descoberta TMDB + catálogos dos addons.
    DescobertaAddons(Vec<addons_tela::FilaDescoberta>),
    /// Resultados de busca TMDB + catálogos dos addons.
    BuscaAddons(String, Vec<addons_tela::ObraAddon>),
    /// Temporadas/episódios montados para série via TMDB ou addon `/meta`.
    SerieAddonEpisodios(String, Option<u32>, Option<String>, Option<String>, Vec<vod::Episodio>),
    /// Streams retornados pelos addons ativos.
    StreamsAddon(u64, Vec<addons::AddonStream>),
    /// Resolução (direta ou Debrid) de um stream selecionado.
    StreamResolvido {
        id: u64,
        stream: addons::AddonStream,
        resultado: Result<debrid::StreamResolvido, String>,
    },
    /// Avanço automático (ou seleção) do próximo episódio via addons + bingeGroup.
    ProximoEpisodioAddon {
        serie: String,
        episodio: vod::Episodio,
        lista: Vec<vod::Episodio>,
        tmdb: Option<u32>,
        imdb: Option<String>,
        extra_id: Option<String>,
        stream_resolvido: Option<(addons::AddonStream, debrid::StreamResolvido)>,
        todas: Vec<addons::AddonStream>,
    },
}

/// Ordem da grade pelos detalhes do TMDB.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub enum OrdemExtra {
    Populares,
    Melhores,
}

/// O que ocupa a área principal: o vídeo, ou uma das seções do acervo —
/// como no Mac, onde o acervo abre por cima do player.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Aba {
    Canais,
    /// A porta de entrada do acervo: fileiras de capa, no lugar da grade.
    Inicio,
    Filmes,
    Series,
    Animes,
    Doramas,
    /// Do categorias.txt: misturam filmes e séries, em fileiras.
    Novelas,
    Kids,
    /// As minisséries em pé da RedeFlix.
    Novelinhas,
    Favoritos,
    Extras,
    Eventos,
    /// As quatro categorias juntas, como o On Demand da TV Box.
    OnDemand,
    Radios,
    Buscar,
    /// Apoie o Saimo TV: doação por Pix direto (QR code ou copia e cola).
    Apoie,
    Ajustes,
}

impl Aba {
    /// As páginas de um tipo do acervo, que abrem em fileiras e têm a grade
    /// de A a Z por dentro.
    pub fn de_tipo(self) -> bool {
        matches!(self, Aba::Filmes | Aba::Series | Aba::Animes | Aba::Doramas)
    }

    /// A categoria do categorias.txt de cada seção que vem dele.
    pub fn categoria_vod(self) -> Option<&'static str> {
        match self {
            Aba::Animes => Some("anime"),
            Aba::Doramas => Some("dorama"),
            Aba::Novelas => Some("novela"),
            Aba::Kids => Some("kids"),
            _ => None,
        }
    }

    /// As seções que mostram filmes (e não séries).
    pub fn de_filmes(self) -> bool {
        matches!(self, Aba::Filmes | Aba::Favoritos | Aba::Extras)
    }
}

/// Um cartão da grade: o nome, o que vai escrito embaixo dele, e a letra onde
/// mora o endereço — que só é baixada quando alguém abre o título.
#[derive(Clone, Debug)]
pub struct ItemNaTela {
    pub titulo: String,
    pub detalhe: String,
    pub serie: bool,
    pub letra: String,
}

/// Quantas capas grandes ficam na memória: bem mais que as de uma tela
/// cheia, e ainda assim uns 200 MB no máximo.
const MAXIMO_DE_CAPAS: usize = 280;

/// De quanto em quanto tempo a tela de Eventos busca a agenda de novo, com a
/// tela aberta e o app na frente. A agenda do monitor é cobrada por pedido.
const ATUALIZAR_EVENTOS: Duration = Duration::from_secs(180);
/// Ao abrir a tela, busca na hora se a última busca tem mais que isto.
const EVENTOS_AO_ABRIR: Duration = Duration::from_secs(60);

/// Para onde o "Assistir" da ficha leva.
///
/// Um título da grade vai pelo caminho de sempre (`abrir_item`); um destaque
/// da tela inicial, pelo dele — que sabe achar anime e dorama nas coleções.
#[derive(Clone)]
pub enum Destino {
    Item(ItemNaTela),
    /// Um destaque publicado: a fila e a posição dele em `filas`.
    Fileira(usize, usize),
    /// Título vindo da descoberta TMDB ou catálogo de addon.
    ObraAddon(addons_tela::ObraAddon),
}

/// O que está tocando quando não é canal: filme ou episódio.
pub struct TocandoVod {
    pub titulo: String,
    pub urls: Vec<String>,
    pub fonte: usize,
    pub desde: Instant,
    pub confirmado: bool,
    /// Quando é episódio: a série, o número e a lista para achar o seguinte.
    pub episodio: Option<EpisodioTocando>,
    /// Abertura, recapitulação e créditos, quando o TheIntroDB conhece.
    pub marcas: Option<pulos::Marcas>,
    /// Legendas do OpenSubtitles, a escolhida (com o arquivo baixado) e o atraso.
    pub legendas: Vec<legendas::Opcao>,
    pub legenda_escolhida: Option<(legendas::Opcao, String)>,
    pub legenda_atraso: f64,
    pub legenda_aviso: Option<String>,
    /// A última posição vista (posição, duração): no fim o mpv já não diz.
    pub visto: (f64, f64),
    /// O cartão do próximo episódio: quando subiu, e se foi dispensado.
    pub proximo_desde: Option<Instant>,
    pub proximo_dispensado: bool,
    /// Cabeçalhos HTTP do stream (`proxyHeaders.request`), usados ao trocar fonte.
    pub cabecalhos: Vec<(String, String)>,
    /// `behaviorHints.bingeGroup` e origem do addon para o próximo episódio.
    pub binge_group: Option<String>,
    pub addon_id: Option<String>,
    pub addon_tmdb: Option<u32>,
    pub addon_imdb: Option<String>,
    pub addon_extra_id: Option<String>,
}

#[derive(Clone)]
pub struct EpisodioTocando {
    pub serie: String,
    pub temporada: u32,
    pub numero: u32,
    pub versao: String,
    pub lista: Vec<vod::Episodio>,
}

impl EpisodioTocando {
    /// O episódio seguinte, de preferência na mesma versão (dublado/legendado).
    pub fn seguinte(&self) -> Option<vod::Episodio> {
        let agora = (self.temporada, self.numero);
        let chave = self
            .lista
            .iter()
            .map(|e| (e.temporada, e.numero))
            .filter(|k| *k > agora)
            .min()?;
        let candidatos: Vec<&vod::Episodio> =
            self.lista.iter().filter(|e| (e.temporada, e.numero) == chave).collect();
        candidatos
            .iter()
            .find(|e| e.versao == self.versao)
            .or_else(|| candidatos.first())
            .map(|e| (*e).clone())
    }
}

/// Quanto tempo o cartão do próximo episódio espera antes de seguir sozinho.
pub const ESPERA_DO_PROXIMO: Duration = Duration::from_secs(10);

/// A rádio no ar: toca no mesmo mpv do vídeo, só com o som.
pub struct TocandoRadio {
    pub nome: String,
    pub url: String,
    pub logo: Option<String>,
    pub desde: Instant,
    pub confirmado: bool,
}

pub struct Tocando {
    pub canal: usize,
    pub fonte: usize,
    pub desde: Instant,
    pub confirmado: bool,
    /// Quantas fontes já falharam nesta sintonia (a volta acaba quando todas falharam).
    pub falhas: usize,
    /// 0 na primeira volta pelas fontes; 1 na segunda, a última.
    pub volta: u8,
}

struct App {
    /// A fonte em que a série no ar vem tocando; vale só para esta sessão.
    fonte_preferida: Option<fonte_preferida::Memoria>,
    mpv: Option<std::sync::Arc<mpv::Mpv>>,
    erro_do_mpv: Option<String>,
    canais: Vec<Canal>,
    restritos: Vec<Canal>,
    liberado: bool,
    favoritos: Vec<String>,
    busca: String,
    foco: usize,
    tocando: Option<Tocando>,
    lista_aberta: bool,
    letreiro_ate: Instant,
    digitado: String,
    digitado_em: Instant,
    volume: i32,
    mudo: bool,
    pausado: bool,
    logos: HashMap<String, Option<egui::TextureHandle>>,
    /// Chave no mapa, endereço e o lado máximo em pixels.
    pedidos_de_logo: Vec<(String, String, u32)>,
    /// As capas grandes na ordem em que chegaram, para soltar as mais antigas.
    ordem_das_capas: std::collections::VecDeque<String>,
    recados: Receiver<Recado>,
    emissor: Sender<Recado>,
    nova_versao: Option<atualizacao::Versao>,
    ultima_checagem: Instant,
    aviso: Option<(String, Instant)>,
    /// Quadros seguidos em que o desenho da tela caiu (ver `ui`).
    quadros_com_falha: u8,
    aba: Aba,
    pip: bool,
    pub sempre_acima: bool,
    pub voz_nitida: bool,
    tamanho_antes_pip: Option<egui::Vec2>,
    posicao_antes_pip: Option<egui::Pos2>,
    tamanho_pip: Option<egui::Vec2>,
    guia_aberto: bool,
    /// A lista publicada como ela chegou, sem nada peneirado: é dela que a
    /// lista visível é remontada quando um servidor é religado.
    publicados: Vec<Canal>,
    gavetas: Vec<vod::Gaveta>,
    letra: String,
    filmes: Vec<vod::Filme>,
    series: Vec<vod::Serie>,
    serie_aberta: Option<vod::Serie>,
    episodios: Vec<vod::Episodio>,
    episodios_colecao: HashMap<String, Vec<vod::Episodio>>,
    /// As fileiras publicadas, baixadas uma vez por abertura do programa.
    filas: Vec<destaques::Fila>,
    /// Os gêneros publicados, e o escolhido na régua (vazio = todos).
    generos: generos::Generos,
    genero: String,
    /// Em qual fileira o teclado está. A coluna é o `foco_vod` de sempre.
    foco_fila: usize,
    carregando_vod: bool,
    /// Todo o acervo só com nome, tipo e letra: é dele que a grade se serve.
    acervo: Vec<vod::Achado>,
    /// O título que espera a letra dele terminar de chegar para abrir.
    abrir_ao_chegar: Option<(String, bool)>,
    /// Série aberta pelo "Continue assistindo": toca o episódio assim que a
    /// lista chegar.
    pub continuar_direto: Option<String>,
    favoritos_vod: Vec<String>,
    /// Id do TMDB de cada favorito ("titulo\tid"): o nome muda quando as
    /// fontes mudam, o id não.
    favoritos_ids: Vec<String>,
    /// Busca do acervo, separada da busca de canais da barra lateral.
    busca_vod: String,
    quadro: u32,
    ultimo_pulo: Option<Instant>,
    /// Colunas da grade na última pintura, para as setas andarem por linha.
    pub colunas_vod: usize,
    ultimo_progresso: Instant,
    foco_vod: usize,
    tocando_vod: Option<TocandoVod>,
    /// Até quando a barra de controles fica à vista; mexer o mouse renova.
    controles_ate: Instant,
    /// Quando as fileiras do On Demand foram conferidas por novidade pela última vez.
    filas_conferidas: Instant,
    /// O primeiro botão da fileira do player (o seta para baixo leva o foco para ele).
    pub(crate) primeiro_botao_player: Option<egui::Id>,
    ajuda_aberta: bool,
    velocidade: f32,
    preencher: bool,
    pub upscaling: u8,
    pub audio_inteligente: bool,
    pub zero_delay: u8,
    /// Altura do vídeo que está tocando (para desligar o deband em vídeo que já é do tamanho do alvo).
    altura_do_video: u32,
    pub gpu_nome: &'static str,
    ultimo_mouse: Option<egui::Pos2>,
    /// Já voltou ao último canal nesta abertura: a lista recarrega e não pode
    /// arrancar a pessoa do que ela escolheu depois.
    retomou_canal: bool,
    /// As fileiras já foram pedidas: Filmes e Séries também as usam.
    carregando_filas: bool,
    /// O título cuja ficha está aberta: nome, se é série e o detalhe do cartão.
    pub ficha_aberta: Option<(String, bool)>,
    /// Para onde o "Assistir" da ficha aberta leva.
    pub ficha_destino: Option<Destino>,
    /// A ficha já baixada do título aberto, quando chegou.
    pub ficha: Option<ficha::Ficha>,
    /// Enquanto o pedido não volta, a janela mostra que está a caminho.
    pub ficha_carregando: bool,
    /// O ator aberto dentro da ficha, e o que ele tem no acervo.
    pub ficha_ator: Option<(u32, String)>,
    /// A foto pequena do elenco, que já está carregada: aparece na hora.
    pub ficha_ator_foto: Option<String>,
    pub perfil: Option<ficha::Perfil>,
    pub filmografia: Vec<ficha::Trabalho>,
    pub filmografia_carregando: bool,
    /// "Você também pode gostar" da ficha aberta: só o que existe no acervo.
    pub sugestoes: Vec<ficha::Trabalho>,
    pub eventos: Vec<eventos::Jogo>,
    pub eventos_carregados: bool,
    /// A última busca da agenda falhou: a tela diz, e tenta de novo.
    pub eventos_erro: bool,
    /// Quando a agenda foi pedida da última vez, e se ainda está a caminho.
    eventos_pedidos: Option<Instant>,
    buscando_eventos: bool,
    /// A tela de Eventos acabou de abrir: vale o prazo curto (`EVENTOS_AO_ABRIR`).
    eventos_ao_abrir: bool,
    /// Sobe a cada recado com dados novos (acervo, letra, gêneros, fileiras):
    /// é parte da chave dos caches da grade e das fileiras.
    pub versao_dados: u64,
    /// A grade montada da última vez e a chave com que foi montada. Montar
    /// filtra e ordena o acervo inteiro (trinta mil nomes); feito a cada
    /// quadro, deixava o acervo arrastado, e com um canal tocando por trás
    /// eram sessenta vezes por segundo.
    cache_itens: std::cell::RefCell<Option<(u64, std::rc::Rc<Vec<ItemNaTela>>)>>,
    /// As capas pedidas e ainda não baixadas, as mais novas no fim.
    fila_de_imagens: std::sync::Arc<FilaDeImagens>,
    /// O canal que estava no ar quando a pessoa foi para o acervo: o acervo
    /// cobre a tela inteira e o canal parava de tocar por trás; na volta ao
    /// "Ao vivo" ele recomeça.
    canal_parado: Option<String>,
    /// Multi tela: a tela que não está em foco. A em foco é sempre `mpv` e
    /// `tocando`, então teclado, lista, fontes e faixa valem para ela sem
    /// mudar nada; trocar o foco é trocar as duas de lugar.
    pub outra_tela: Option<OutraTela>,
    /// Na multi tela, a tela em foco é a da direita.
    pub foco_a_direita: bool,
    /// Setas, OK e Voltar do controle do celular esperando o próximo quadro:
    /// entram pelo `raw_input_hook` como teclas de verdade, para valer também
    /// a navegação de foco do egui (Eventos, Rádios, Ajustes, abas), igual ao
    /// teclado físico.
    pub teclas_do_celular: Vec<egui::Key>,
    /// Ajustes não tem foco próprio: a primeira seta do celular foca a
    /// primeira linha, e daí as setas andam com o foco do egui.
    pub focar_primeira_linha: bool,
    /// O mpv da segunda tela entre um uso e outro: subir um mpv custa.
    mpv_reserva: Option<std::sync::Arc<mpv::Mpv>>,
    /// Animes e doramas já baixados nesta abertura: voltar à seção não
    /// baixa a coleção de novo.
    colecoes: HashMap<u8, Vec<(vod::Serie, Vec<vod::Episodio>)>>,
    /// As séries da letra, guardadas enquanto uma coleção ocupa `series`.
    /// Sem isto, ir a Animes e voltar a Séries deixava a lista da coleção no
    /// lugar, e abrir uma série ficava esperando uma letra que nunca vinha.
    series_da_letra: Option<Vec<vod::Serie>>,
    /// O quadro de "tocando agora" do Windows.
    midia: midia::Midia,
    /// Na página de um tipo, a grade de A a Z está aberta (no lugar das fileiras).
    pub explorar: bool,
    /// A grade em ordem alfabética, em vez dos mais novos primeiro.
    pub ordem_az: bool,
    /// Ordem por popularidade ou nota (detalhes.txt), no lugar de ano e A a Z.
    pub ordem_extra: Option<OrdemExtra>,
    /// Filtros da grade: faixa de anos, idade máxima (0 = Livre) e nota mínima.
    pub filtro_anos: Option<(u32, u32)>,
    pub rotulo_anos: String,
    pub filtro_idade: Option<i8>,
    pub filtro_nota: u8,
    /// 0 todos, 1 só os já assistidos, 2 só os não assistidos.
    pub filtro_vistos: u8,
    pub info: info_titulos::InfoDosTitulos,
    /// Animes, doramas, novelas e kids do acervo (categorias.txt).
    pub categorias: categorias_vod::CategoriasVod,
    /// Franquias, estúdios e canais, temas (colecoes.txt) e a escolhida na grade.
    pub franquias: colecoes_vod::ColecoesVod,
    pub filtro_colecao: Option<String>,
    /// Origem: None (tudo), "saimo", "lista:<id>" ou "addon:<endereço do manifesto>".
    pub filtro_origem: Option<String>,
    /// "Todo o acervo": só filmes, só séries ou os dois.
    pub filtro_tipo: Option<bool>,
    pub filtro_pais: Option<String>,
    /// O painel de filtro aberto e o que a fileira "Filtrar o acervo" pediu.
    pub(crate) painel_filtro: Option<tela::Painel>,
    pub(crate) painel_pedido: Option<tela::Filtro>,
    /// O catálogo do add-on escolhido em Origem (chega pela rede).
    pub obras_da_origem: Vec<addons_tela::ObraAddon>,
    /// As opções de Origem, relidas no máximo a cada 2 s (a lista de listas
    /// mora em disco e o menu é desenhado a cada quadro).
    opcoes_origem: std::cell::RefCell<Option<(Instant, Vec<(String, String)>)>>,
    /// As minisséries em pé da RedeFlix (novelinhas.txt).
    pub novelinhas: novelinhas::Novelinhas,
    /// A novelinha tocando agora: (id, episódio em que começou).
    pub novelinha_tocando: Option<(String, u32)>,
    /// O que o destaque do topo das páginas mostra: o cartão em foco.
    pub heroi: Option<tela::Heroi>,
    /// Fichas já pedidas para o destaque, para não pedir duas vezes.
    fichas_pedidas: std::collections::HashSet<String>,
    /// Temporadas já pedidas ao TMDB (id, número).
    temporadas_pedidas: std::collections::HashSet<(u32, u32)>,
    pub radios: Vec<radios::Radio>,
    buscando_radios: bool,
    pub radio: Option<TocandoRadio>,
    colecoes_pedidas: bool,
    /// No player, o painel de episódios aberto.
    pub episodios_no_player: bool,
    /// Na página da série, a temporada escolhida.
    pub temporada_aberta: u32,
    /// O campo da busca pede o teclado no próximo quadro.
    pub pedir_foco_na_busca: bool,
    /// A abertura animada, enquanto está na tela.
    abertura: Option<abertura::Abertura>,
    /// A tela de perfis ("Quem está assistindo?"), quando aberta.
    pub perfis_tela: Option<tela::perfis::Estado>,
    /// No perfil Kids os Ajustes pedem o código; já digitado nesta visita aos Ajustes.
    pub ajustes_liberados: bool,
    /// Última mudança na lista de perfis já mandada ao celular.
    perfis_mandados: u64,
    /// Os pedidos do Saimo Connect (o celular como controle remoto).
    connect: Receiver<connect::Pedido>,
    /// Celulares esperando o "Permitir": o cliente, o nome e desde quando.
    pub aprovacoes: std::collections::VecDeque<(u64, String, Instant)>,
    /// Conta Saimo (opcional): sessão, QR e sincronia pela internet.
    pub conta: conta::Conta,
    /// Boas-vindas (conta ou sem login) por cima de tudo, na primeira abertura sem conta.
    pub boas_vindas: bool,
    /// A janela "Endereço das listas", quando aberta.
    pub dialogo_listas: Option<listas::Dialogo>,
    /// "Minhas listas": a janela, os dados das listas, os canais delas e o que está baixando.
    pub minhas_dialogo: Option<minhas_listas_tela::Dialogo>,
    /// Janela dos canais regionais (primeira vez ou Ajustes > Reprodução).
    pub regionais_aberto: bool,
    /// Janela dos guias próprios e listas editadas, e o endereço que está sendo digitado.
    pub guias_aberto: bool,
    pub guia_digitado: String,
    /// Todas as praças da lista, antes de agrupar ou esconder.
    pub todas_pracas: Vec<String>,
    pub minhas_meta: Vec<minhas_listas::Lista>,
    minhas: Vec<Canal>,
    do_addon: Vec<Canal>,
    /// Filtro do Ao vivo: a lista escolhida ("" = todas) e de onde vem cada canal.
    pub filtro_lista: String,
    origens: Vec<filtro_lista::Origem>,
    /// Quais addons (e quando) deram a lista de canais acima: muda ao ligar/desligar addon.
    addon_canais_chave: String,
    addon_canais_em: Instant,
    /// Sintonia esperando o addon responder: (endereço, canal, fonte, nova).
    addon_pendente: Option<(String, usize, usize, bool)>,
    pub minhas_ocupadas: Vec<String>,
    pub minhas_adicionando: bool,
    /// Quando o estado foi publicado para os celulares pela última vez.
    connect_publicado: Instant,
    /// O filme ou episódio que o celular mandou abrir, a caminho.
    remoto: controle::Remoto,
    /// Diálogo de configuração "Addons e Debrid" (com QR Code na porta 8999).
    pub addons_dialogo: Option<addons_tela::DialogoAddons>,
    /// Seletor de fontes (streams) de addons Stremio + Debrid.
    pub seletor_addon: Option<addons_tela::SeletorStreams>,
    /// Fileiras de descoberta TMDB + catálogos dos addons ativos.
    pub descoberta_addons: Vec<addons_tela::FilaDescoberta>,
    descoberta_pedida: bool,
    pub busca_addons_resultados: Vec<addons_tela::ObraAddon>,
    pub busca_addons_carregando: bool,
    busca_addons_ultima: String,
    /// Busca por nome de ator/diretor: o termo pedido, quando mudou (espera o
    /// termo parar) e o que veio — cada pessoa com o que ela tem no acervo.
    busca_pessoas_ultima: String,
    /// Transmitir por DLNA: as TVs achadas (None = ainda procurando), a que está
    /// tocando o que mandamos e o aviso da última tentativa.
    pub dlna_tvs: Option<Vec<dlna::Aparelho>>,
    pub dlna_conectado: Option<dlna::Aparelho>,
    pub dlna_aviso: Option<String>,
    dlna_procurado_em: Option<Instant>,
    busca_pessoas_mudou: Option<Instant>,
    pub busca_pessoas_termo: String,
    pub busca_pessoas: Vec<(String, Vec<ficha::Credito>)>,
    obras_addons_cache: HashMap<String, addons_tela::ObraAddon>,
    id_seletor_addon: u64,
    proximo_addon_em_curso: bool,
}

/// A segunda tela da multi tela: outro mpv, outro canal, sem som.
pub struct OutraTela {
    pub mpv: std::sync::Arc<mpv::Mpv>,
    pub tocando: Option<Tocando>,
}

/// Os pedidos de imagem esperando um dos poucos baixadores.
///
/// Era uma thread por capa: rolando a grade, centenas baixavam e
/// decodificavam ao mesmo tempo e a interface engasgava. Agora são poucas, e
/// a última capa pedida sai primeiro — é a que está na tela; a que ficou para
/// trás na rolagem é esquecida e volta a ser pedida se reaparecer.
#[derive(Default)]
struct FilaDeImagens {
    pedidos: std::sync::Mutex<std::collections::VecDeque<(String, String, u32)>>,
    chegou: std::sync::Condvar,
}

/// Quantas imagens baixam e decodificam ao mesmo tempo.
const BAIXADORES_DE_IMAGEM: usize = 6;
/// Pedidos além disto são os mais velhos, de capas que já saíram da tela.
const MAXIMO_NA_FILA_DE_IMAGENS: usize = 120;

/// Baixa catálogo e restritos do endereço de canais; no-op sem endereço.
fn buscar_canais(emissor: &std::sync::mpsc::Sender<Recado>) {
    if listas::canais().is_none() {
        return;
    }
    for (arquivo, monta) in [
        ("catalogo.txt", Recado::Catalogo as fn(Vec<Canal>) -> Recado),
        ("restritos.txt", Recado::Restritos as fn(Vec<Canal>) -> Recado),
    ] {
        let emissor = emissor.clone();
        std::thread::spawn(move || {
            if let Some(lista) = catalogo::baixar(arquivo) {
                let _ = emissor.send(monta(lista));
            }
        });
    }
}

/// Baixa o índice, a busca e os gêneros do endereço de filmes; no-op sem endereço.
fn buscar_filmes(emissor: &std::sync::mpsc::Sender<Recado>) {
    if !vod::tem_acervo() {
        return;
    }
    // O índice do acervo é pequeno e dá as bases dos endereços; sem ele
    // nenhum filme abre.
    let emissor = emissor.clone();
    std::thread::spawn(move || {
        // Sempre: uma lista removida tira letras que não voltam do zero.
        let _ = emissor.send(Recado::Gavetas(vod::indice()));
        // O índice de busca são uns 800 KB para trinta mil títulos:
        // procurar no acervo inteiro sem baixar o acervo.
        let _ = emissor.send(Recado::Acervo(vod::busca()));
        // Os gêneros vêm do mesmo lugar, e só servem para a régua do
        // acervo: podem chegar depois de tudo.
        let lidos = generos::baixar();
        if !lidos.vazio() {
            let _ = emissor.send(Recado::Generos(lidos));
        }
        // Ano, nota e classificação: os filtros da grade.
        let info = info_titulos::baixar();
        if !info.vazio() {
            let _ = emissor.send(Recado::Info(info));
        }
        // Animes, doramas, novelas e kids do acervo, e as novelinhas.
        let categorias = categorias_vod::baixar();
        if !categorias.vazio() {
            let _ = emissor.send(Recado::Categorias(categorias));
        }
        // Marvel, DC, Star Wars, Pixar, Netflix... (filtro "Coleção" da grade).
        let colecoes = colecoes_vod::baixar();
        if !colecoes.vazio() {
            let _ = emissor.send(Recado::Colecoes(colecoes));
        }
        let novelinhas = novelinhas::baixar();
        if !novelinhas.lista.is_empty() {
            let _ = emissor.send(Recado::Novelinhas(novelinhas));
        }
    });
}

impl App {
    fn novo(cc: &eframe::CreationContext<'_>) -> Self {
        let (emissor, recados) = channel();
        diagnostico::etapa(&format!("janela e OpenGL prontos ({})", gl_info(cc)));
        tela::aplicar_estilo(&cc.egui_ctx);

        // NVIDIA: o `auto-copy-safe` tenta o NVDEC (CUDA) primeiro, e com o driver 617.42 numa RTX 3070
        // o libmpv caía (acesso inválido no talloc) poucos segundos depois de abrir um título. Nas
        // GeForce a decodificação vai pelo D3D11, que não passa pelo CUDA.
        if detectar_gpu(cc) == "NVIDIA GPU" {
            mpv::preferir_hwdec("d3d11va-copy");
        }
        // AMD Radeon: com a decodificação pela GPU o quadro saía todo azul (relatos de vários
        // usuários, qualquer título). Decodifica no processador, que sempre mostra a imagem.
        // Quem quiser tentar a GPU grava `hwdec.txt` na pasta de dados com um destes valores:
        // auto-copy-safe, d3d11va-copy, dxva2-copy ou no.
        if detectar_gpu(cc) == "AMD Radeon GPU" {
            mpv::preferir_hwdec("no");
        }
        if let Ok(texto) = std::fs::read_to_string(catalogo::pasta().join("hwdec.txt")) {
            match texto.trim() {
                "auto-copy-safe" => mpv::preferir_hwdec("auto-copy-safe"),
                "d3d11va-copy" => mpv::preferir_hwdec("d3d11va-copy"),
                "dxva2-copy" => mpv::preferir_hwdec("dxva2-copy"),
                "no" => mpv::preferir_hwdec("no"),
                _ => {}
            }
        }
        manter_tela_acesa();
        diagnostico::etapa(&format!("decodificação por hardware pedida: {}", mpv::hwdec_pedido()));
        let (mpv, erro_do_mpv) = match mpv::Mpv::novo(&caminho_do_mpv()) {
            Ok(m) => (Some(std::sync::Arc::new(m)), None),
            Err(e) => (None, Some(e)),
        };
        diagnostico::etapa(&match &erro_do_mpv {
            None => "mpv carregado".to_string(),
            Some(e) => format!("mpv NÃO carregou: {e}"),
        });

        telemetria::iniciar();
        if let Some(queda) = diagnostico::queda_anterior() {
            telemetria::quebra(queda);
        }

        // Caches de lista de versões anteriores saem uma vez só.
        listas::migrar();
        let canais = catalogo::em_cache("catalogo.txt");
        let restritos = catalogo::em_cache("restritos.txt");
        let favoritos = ler_favoritos();

        // Lista publicada e versão nova, sem segurar a abertura. Sem endereço
        // de canais não há pedido nenhum.
        buscar_canais(&emissor);
        {
            let emissor = emissor.clone();
            std::thread::spawn(move || {
                if let Some(v) = atualizacao::procurar() {
                    let _ = emissor.send(Recado::Atualizacao(v));
                }
            });
        }
        {
            // Os servidores desligados no painel: confere de dez em dez
            // minutos, mas só vai à rede quando a lista guardada passou de uma
            // hora (ver `fontes_desativadas::VALIDADE_S`).
            let emissor = emissor.clone();
            std::thread::spawn(move || loop {
                if fontes_desativadas::atualizar() {
                    let _ = emissor.send(Recado::FontesDesativadas);
                }
                std::thread::sleep(std::time::Duration::from_secs(600));
            });
        }
        buscar_filmes(&emissor);

        let mut app = App {
            mpv,
            erro_do_mpv,
            canais: canais.clone(),
            restritos,
            liberado: false,
            favoritos,
            busca: String::new(),
            foco: 0,
            tocando: None,
            lista_aberta: true,
            letreiro_ate: Instant::now(),
            digitado: String::new(),
            digitado_em: Instant::now(),
            volume: 100,
            mudo: false,
            pausado: false,
            logos: HashMap::new(),
            pedidos_de_logo: Vec::new(),
            ordem_das_capas: std::collections::VecDeque::new(),
            recados,
            emissor,
            nova_versao: None,
            ultima_checagem: Instant::now(),
            aviso: None,
            quadros_com_falha: 0,
            aba: Aba::Canais,
            pip: false,
            sempre_acima: false,
            voz_nitida: false,
            tamanho_antes_pip: None,
            posicao_antes_pip: None,
            tamanho_pip: None,
            guia_aberto: false,
            publicados: canais.clone(),
            gavetas: Vec::new(),
            letra: "A".into(),
            filmes: Vec::new(),
            series: Vec::new(),
            serie_aberta: None,
            episodios: Vec::new(),
            episodios_colecao: HashMap::new(),
            filas: Vec::new(),
            generos: generos::Generos::default(),
            genero: String::new(),
            foco_fila: 0,
            carregando_vod: false,
            acervo: Vec::new(),
            abrir_ao_chegar: None,
            continuar_direto: None,
            favoritos_vod: ler_lista("favoritos-vod.txt"),
            favoritos_ids: ler_lista("favoritos-vod-ids.txt"),
            busca_vod: String::new(),
            quadro: 0,
            ultimo_pulo: None,
            colunas_vod: 5,
            ultimo_progresso: Instant::now(),
            foco_vod: 0,
            fonte_preferida: None,
            tocando_vod: None,
            controles_ate: Instant::now() + Duration::from_secs(6),
            filas_conferidas: Instant::now().checked_sub(Duration::from_secs(120)).unwrap_or_else(Instant::now),
            primeiro_botao_player: None,
            ajuda_aberta: false,
            velocidade: 1.0,
            preencher: false,
            altura_do_video: 0,
            upscaling: std::fs::read_to_string(catalogo::pasta().join("upscaling.txt"))
                .ok()
                .and_then(|s| s.trim().parse::<u8>().ok())
                .filter(|&v| v <= 2)
                .unwrap_or(0),
            audio_inteligente: std::fs::read_to_string(catalogo::pasta().join("audio_inteligente.txt"))
                .ok()
                .map(|s| s.trim() != "0")
                .unwrap_or(true),
            // 3.5.7: Zero Delay vem desligado; quem estava com ele ligado volta ao desligado uma vez.
            zero_delay: if catalogo::pasta().join("zero_delay_off_v1.txt").exists() {
                std::fs::read_to_string(catalogo::pasta().join("zero_delay.txt"))
                    .ok()
                    .and_then(|s| s.trim().parse::<u8>().ok())
                    .unwrap_or(0)
            } else {
                let _ = std::fs::write(catalogo::pasta().join("zero_delay_off_v1.txt"), "1");
                let _ = std::fs::write(catalogo::pasta().join("zero_delay.txt"), "0");
                0
            },
            gpu_nome: detectar_gpu(cc),
            ultimo_mouse: None,
            retomou_canal: false,
            carregando_filas: false,
            ficha_aberta: None,
            ficha_destino: None,
            ficha: None,
            ficha_carregando: false,
            ficha_ator: None,
            ficha_ator_foto: None,
            perfil: None,
            filmografia: Vec::new(),
            filmografia_carregando: false,
            sugestoes: Vec::new(),
            eventos: Vec::new(),
            eventos_carregados: false,
            eventos_erro: false,
            eventos_pedidos: None,
            buscando_eventos: false,
            eventos_ao_abrir: true,
            versao_dados: 0,
            cache_itens: std::cell::RefCell::new(None),
            fila_de_imagens: std::sync::Arc::new(FilaDeImagens::default()),
            canal_parado: None,
            outra_tela: None,
            foco_a_direita: false,
            teclas_do_celular: Vec::new(),
            focar_primeira_linha: false,
            mpv_reserva: None,
            colecoes: HashMap::new(),
            series_da_letra: None,
            midia: if diagnostico::nivel() >= 2 { midia::Midia::desligada() } else { midia::Midia::nova(cc) },
            abertura: abertura::Abertura::nova(&caminho_do_mpv()),
            perfis_tela: None,
            ajustes_liberados: false,
            perfis_mandados: perfis::MUDOU.load(std::sync::atomic::Ordering::Relaxed),
            explorar: false,
            ordem_az: false,
            ordem_extra: None,
            filtro_anos: None,
            rotulo_anos: String::new(),
            filtro_idade: None,
            filtro_nota: 0,
            filtro_vistos: 0,
            info: info_titulos::InfoDosTitulos::default(),
            categorias: categorias_vod::CategoriasVod::default(),
            franquias: colecoes_vod::ColecoesVod::default(),
            filtro_colecao: None,
            filtro_origem: None,
            filtro_tipo: None,
            filtro_pais: None,
            painel_filtro: None,
            painel_pedido: None,
            obras_da_origem: Vec::new(),
            opcoes_origem: std::cell::RefCell::new(None),
            novelinhas: novelinhas::Novelinhas::default(),
            novelinha_tocando: None,
            heroi: None,
            fichas_pedidas: std::collections::HashSet::new(),
            temporadas_pedidas: std::collections::HashSet::new(),
            radios: radios::locais(),
            buscando_radios: false,
            radio: None,
            colecoes_pedidas: false,
            episodios_no_player: false,
            temporada_aberta: 0,
            pedir_foco_na_busca: false,
            connect: if diagnostico::nivel() >= 3 {
                std::sync::mpsc::channel().1
            } else {
                connect::iniciar(cc.egui_ctx.clone())
            },
            aprovacoes: std::collections::VecDeque::new(),
            conta: conta::Conta::carregar(),
            boas_vindas: tela::janelas::precisa_boas_vindas(conta::Conta::carregar().logado()),
            dialogo_listas: None,
            minhas_dialogo: None,
            regionais_aberto: false,
            guias_aberto: false,
            guia_digitado: String::new(),
            todas_pracas: Vec::new(),
            minhas_meta: minhas_listas::listar(),
            minhas: minhas_listas::canais_ativos(),
            do_addon: Vec::new(),
            filtro_lista: ler_lista("filtro-de-lista.txt").into_iter().next().unwrap_or_default(),
            origens: Vec::new(),
            addon_canais_chave: String::new(),
            addon_canais_em: Instant::now(),
            addon_pendente: None,
            minhas_ocupadas: Vec::new(),
            minhas_adicionando: false,
            connect_publicado: Instant::now(),
            remoto: controle::Remoto::default(),
            addons_dialogo: None,
            seletor_addon: None,
            descoberta_addons: Vec::new(),
            descoberta_pedida: false,
            busca_addons_resultados: Vec::new(),
            busca_addons_carregando: false,
            busca_addons_ultima: String::new(),
            busca_pessoas_ultima: String::new(),
            dlna_tvs: None,
            dlna_conectado: None,
            dlna_aviso: None,
            dlna_procurado_em: None,
            busca_pessoas_mudou: None,
            busca_pessoas_termo: String::new(),
            busca_pessoas: Vec::new(),
            obras_addons_cache: addons_tela::carregar_obras_salvas(),
            id_seletor_addon: 0,
            proximo_addon_em_curso: false,
        };
        app.ligar_baixadores_de_imagem(&cc.egui_ctx);
        app.reordenar();
        if app.upscaling > 0 {
            app.aplicar_upscaling();
        }
        app.aplicar_audio_inteligente();
        app.aplicar_zero_delay();
        // Só para conferir telas fora do Windows: SAIMO_ABA=inicio|filmes|series.
        if let Ok(aba) = std::env::var("SAIMO_ABA") {
            match aba.as_str() {
                "inicio" => app.abrir_secao(Aba::Inicio),
                "ondemand" => app.abrir_secao(Aba::OnDemand),
                "filmes" => app.abrir_secao(Aba::Filmes),
                "series" => app.abrir_secao(Aba::Series),
                "radios" => app.abrir_secao(Aba::Radios),
                "buscar" => app.abrir_secao(Aba::Buscar),
                "ajustes" => app.abrir_secao(Aba::Ajustes),
                "apoie" => app.abrir_secao(Aba::Apoie),
                "eventos" => app.abrir_secao(Aba::Eventos),
                _ => {}
            }
        } else {
            // Como no Mac e na TV Box: o app abre na tela inicial, com
            // Continue assistindo, Ao vivo agora e os destaques.
            app.abrir_secao(Aba::Inicio);
        }
        // Minhas listas: aparecem já na abertura (sem rede) e as com mais de 12 h
        // são baixadas de novo em segundo plano, sem avisar ninguém se falhar.
        if !app.minhas.is_empty() {
            app.reordenar();
        }
        for id in minhas_listas::vencidas() {
            app.minhas_atualizar(&id, true);
        }
        app
    }

    /// A lista que está na tela: catálogo (mais os restritos quando liberados),
    /// na ordem das seções, filtrada pela busca.
    pub fn visiveis(&self) -> Vec<usize> {
        let busca = catalogo::chave_de_ordem(self.busca.trim());
        let da_lista = self.origens.iter().find(|o| o.id == self.filtro_lista);
        self.canais
            .iter()
            .enumerate()
            .filter(|(_, c)| da_lista.is_none_or(|o| o.tem(c)))
            .filter(|(_, c)| {
                busca.is_empty()
                    || catalogo::chave_de_ordem(&c.nome).contains(&busca)
                    || catalogo::chave_de_ordem(c.secao()).contains(&busca)
            })
            .map(|(i, _)| i)
            .collect()
    }

    /// As listas que dá para escolher no Ao vivo (vazio quando só há uma).
    pub fn opcoes_de_lista(&self) -> Vec<(String, String)> {
        self.origens.iter().map(|o| (o.id.clone(), o.nome.clone())).collect()
    }

    pub fn escolher_lista(&mut self, id: String) {
        gravar_lista("filtro-de-lista.txt", std::slice::from_ref(&id));
        self.filtro_lista = id;
        if let Some(primeiro) = self.visiveis().first() {
            self.foco = *primeiro;
        }
    }

    /// Janela dos canais regionais: escolhe o modo e, em "escolher", marca as praças.
    fn janela_regionais(&mut self, ctx: &egui::Context) {
        if !self.regionais_aberto {
            return;
        }
        let mut fechar = false;
        let mut mudou = false;
        egui::Window::new("Canais regionais")
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                ui.label("Globo, SBT, Record e Band têm um canal para cada praça. Como você prefere ver?");
                ui.add_space(6.0);
                let atual = regionais::modo();
                for m in regionais::Modo::TODOS {
                    if ui.selectable_label(atual == m, m.titulo()).on_hover_text(m.detalhe()).clicked() {
                        if m == regionais::Modo::Escolher && regionais::escolhidos().is_empty() {
                            regionais::definir_escolhidos(&self.todas_pracas);
                        }
                        regionais::definir_modo(m);
                        mudou = true;
                    }
                }
                if atual == regionais::Modo::Escolher {
                    ui.separator();
                    let mut marcados = regionais::escolhidos();
                    let mut alterou = false;
                    egui::ScrollArea::vertical().max_height(260.0).show(ui, |ui| {
                        for n in &self.todas_pracas {
                            let mut on = marcados.contains(n);
                            if ui.checkbox(&mut on, n).changed() {
                                if on { marcados.push(n.clone()); } else { marcados.retain(|x| x != n); }
                                alterou = true;
                            }
                        }
                    });
                    if alterou {
                        regionais::definir_escolhidos(&marcados);
                        mudou = true;
                    }
                }
                ui.add_space(6.0);
                if ui.button("Pronto").clicked() {
                    fechar = true;
                }
            });
        if fechar {
            self.regionais_aberto = false;
            regionais::definir_modo(regionais::modo());
        }
        if mudou || fechar {
            self.reordenar();
            self.mandar_dados();
        }
    }

    /// Guias de programação próprios (XMLTV) e listas editadas no site; vão com a conta.
    fn janela_guias(&mut self, ctx: &egui::Context) {
        if !self.guias_aberto {
            return;
        }
        let mut fechar = false;
        let mut mudou = false;
        egui::Window::new("Guias e listas editadas")
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                ui.label("Guias XMLTV próprios valem na frente dos do Saimo. Listas editadas no site aparecem aqui.");
                for (url, nome) in personalizado::epgs() {
                    ui.horizontal(|ui| {
                        ui.label(if nome.is_empty() { url.clone() } else { format!("{nome} · {url}") });
                        if ui.button("Remover").clicked() {
                            personalizado::remover_epg(&url);
                            mudou = true;
                        }
                    });
                }
                for l in personalizado::editadas() {
                    let id = l.get("id").and_then(|v| v.as_str()).unwrap_or("").to_string();
                    let nome = l.get("nome").and_then(|v| v.as_str()).unwrap_or("Lista editada").to_string();
                    let n = personalizado::ler_m3u(l.get("texto").and_then(|v| v.as_str()).unwrap_or("")).len();
                    ui.horizontal(|ui| {
                        ui.label(format!("{nome} · editada no site · {n} canais"));
                        if ui.button("Remover").clicked() {
                            personalizado::remover_editada(&id);
                            mudou = true;
                        }
                    });
                }
                ui.separator();
                ui.add(egui::TextEdit::singleline(&mut self.guia_digitado).hint_text("https://…/guia.xml").desired_width(360.0));
                if ui.button("Adicionar guia").clicked() && personalizado::adicionar_epg(&self.guia_digitado, "") {
                    self.guia_digitado.clear();
                    mudou = true;
                }
                if ui.button("Fechar").clicked() {
                    fechar = true;
                }
            });
        if fechar {
            self.guias_aberto = false;
        }
        if mudou {
            self.recarregar_minhas();
            self.mandar_dados();
        }
    }

    fn reordenar(&mut self) {
        let atual = self.tocando.as_ref().and_then(|t| self.canais.get(t.canal)).map(|c| c.nome.clone());
        // Sempre da lista publicada: peneirar a que já está na tela faria o
        // servidor religado não voltar nunca, porque suas fontes já teriam
        // sido jogadas fora.
        let mut lista = fontes_desativadas::peneirar_canais(self.publicados.clone());
        if self.liberado {
            let ja: Vec<String> = lista.iter().map(|c| c.nome.clone()).collect();
            lista.extend(
                fontes_desativadas::peneirar_canais(self.restritos.clone())
                    .into_iter()
                    .filter(|r| !ja.contains(&r.nome)),
            );
        } else {
            lista.retain(|c| c.secao() != "Adulto");
        }
        // Os canais do usuário: os restritos (seção "Adulto") só depois do desbloqueio.
        for c in &self.minhas {
            if self.liberado || c.secao() != "Adulto" {
                lista.push(c.clone());
            }
        }
        // Canais dos addons de TV; nome repetido ganha o nome do addon.
        if !self.do_addon.is_empty() {
            let mut usados: std::collections::HashSet<String> = lista.iter().map(|c| c.nome.clone()).collect();
            for c in &self.do_addon {
                let mut c = c.clone();
                if usados.contains(&c.nome) {
                    c.nome = format!("{} ({})", c.nome, c.secao());
                }
                usados.insert(c.nome.clone());
                lista.push(c);
            }
        }
        self.todas_pracas = regionais::pracas(&lista);
        lista = regionais::aplicar(lista);
        catalogo::ordenar(&mut lista, &self.favoritos);
        self.origens = filtro_lista::origens(&lista, &self.minhas_meta);
        self.canais = lista;
        if let Some(nome) = atual {
            if let Some(novo) = self.canais.iter().position(|c| c.nome == nome) {
                if let Some(t) = self.tocando.as_mut() {
                    t.canal = novo;
                }
            }
        }
        self.foco = self.foco.min(self.canais.len().saturating_sub(1));
    }

    // MARK: - Minhas listas

    pub fn abrir_minhas_listas(&mut self) {
        self.minhas_dialogo = Some(minhas_listas_tela::Dialogo::novo());
    }

    /// Relê do disco as listas e seus canais e remonta a lista da tela.
    fn recarregar_minhas(&mut self) {
        let tocando = self.tocando.as_ref().and_then(|t| self.canais.get(t.canal)).map(|c| c.nome.clone());
        let era_minha = tocando.as_ref().is_some_and(|n| self.minhas.iter().any(|c| &c.nome == n));
        self.minhas_meta = minhas_listas::listar();
        self.minhas = minhas_listas::canais_ativos();
        self.reordenar();
        // Os filmes e séries das listas (docs/listas-m3u.md) entram no acervo.
        self.gavetas.clear();
        buscar_filmes(&self.emissor);
        let letra = std::mem::take(&mut self.letra);
        if !letra.is_empty() {
            self.abrir_letra(letra);
        }
        if era_minha && tocando.is_some_and(|n| !self.canais.iter().any(|c| c.nome == n)) {
            self.parar_o_que_toca();
        }
    }

    fn minhas_em_fundo(&mut self, id: Option<String>, silencioso: bool, trabalho: impl FnOnce() -> Result<(), minhas_listas::Erro> + Send + 'static) {
        match &id {
            Some(i) => self.minhas_ocupadas.push(i.clone()),
            None => {
                self.minhas_adicionando = true;
                self.minhas_ocupadas.push(String::new());
            }
        }
        let emissor = self.emissor.clone();
        std::thread::spawn(move || {
            let erro = trabalho().err();
            let _ = emissor.send(Recado::MinhasListas { id, erro, silencioso });
        });
    }

    /// Adiciona pelo link. O erro de link ruim volta na hora; o resto, pelo recado.
    pub fn minhas_adicionar(&mut self, link: &str, nome: &str) -> Result<(), minhas_listas::Erro> {
        if !link.get(..7).is_some_and(|p| p.eq_ignore_ascii_case("http://")) && !link.get(..8).is_some_and(|p| p.eq_ignore_ascii_case("https://")) {
            return Err(minhas_listas::Erro::Esquema);
        }
        if self.minhas_adicionando {
            return Ok(());
        }
        if self.minhas_meta.len() >= minhas_listas::MAXIMO_DE_LISTAS {
            return Err(minhas_listas::Erro::Limite);
        }
        let (link, nome) = (link.to_string(), nome.to_string());
        self.minhas_em_fundo(None, false, move || minhas_listas::adicionar(&link, &nome));
        Ok(())
    }

    /// Abre o seletor de arquivo (numa thread) e adiciona a lista escolhida. Cancelar não muda nada.
    pub fn minhas_adicionar_arquivo(&mut self, nome: &str) -> Result<(), minhas_listas::Erro> {
        if self.minhas_adicionando {
            return Ok(());
        }
        if self.minhas_meta.len() >= minhas_listas::MAXIMO_DE_LISTAS {
            return Err(minhas_listas::Erro::Limite);
        }
        let nome = nome.to_string();
        self.minhas_em_fundo(None, false, move || match seletor::escolher_lista() {
            Some(c) => minhas_listas::adicionar_arquivo(&c, &nome),
            None => Ok(()),
        });
        Ok(())
    }

    pub fn minhas_atualizar(&mut self, id: &str, silencioso: bool) {
        if self.minhas_ocupadas.iter().any(|i| i == id) {
            return;
        }
        let alvo = id.to_string();
        let de_arquivo = self.minhas_meta.iter().any(|l| l.id == id && l.link.is_none());
        if de_arquivo {
            // Lista de arquivo: "Atualizar" pede o arquivo de novo (nunca roda sozinho).
            if silencioso {
                return;
            }
            self.minhas_em_fundo(Some(alvo.clone()), false, move || match seletor::escolher_lista() {
                Some(c) => minhas_listas::atualizar_arquivo(&alvo, &c),
                None => Ok(()),
            });
            return;
        }
        self.minhas_em_fundo(Some(id.to_string()), silencioso, move || minhas_listas::atualizar(&alvo));
    }

    /// Salvar da edição: só o nome na hora; link novo é baixado em segundo plano.
    pub fn minhas_editar(&mut self, id: &str, link: Option<&str>, nome: &str) -> Result<(), minhas_listas::Erro> {
        let atual = self.minhas_meta.iter().find(|l| l.id == id).and_then(|l| l.link.clone());
        match link.map(str::trim) {
            Some(novo) if Some(novo) != atual.as_deref() => {
                if !novo.get(..7).is_some_and(|p| p.eq_ignore_ascii_case("http://")) && !novo.get(..8).is_some_and(|p| p.eq_ignore_ascii_case("https://")) {
                    return Err(minhas_listas::Erro::Esquema);
                }
                if self.minhas_ocupadas.iter().any(|i| i == id) {
                    return Ok(());
                }
                let (alvo, novo, nome) = (id.to_string(), novo.to_string(), nome.to_string());
                self.minhas_em_fundo(Some(alvo.clone()), false, move || minhas_listas::trocar_link(&alvo, &novo, &nome));
            }
            _ => {
                minhas_listas::renomear(id, nome);
                self.recarregar_minhas();
                self.mandar_dados();
                if let Some(d) = self.minhas_dialogo.as_mut() {
                    d.sair_da_edicao();
                }
            }
        }
        Ok(())
    }

    pub fn minhas_alternar(&mut self, id: &str) {
        let ativa = self.minhas_meta.iter().find(|l| l.id == id).map(|l| l.ativa).unwrap_or(true);
        minhas_listas::definir_ativa(id, !ativa);
        self.recarregar_minhas();
    }

    pub fn minhas_remover(&mut self, id: &str) {
        minhas_listas::remover(id);
        self.recarregar_minhas();
    }

    fn minhas_prontas(&mut self, id: Option<String>, erro: Option<minhas_listas::Erro>, silencioso: bool) {
        match &id {
            Some(i) => {
                if let Some(p) = self.minhas_ocupadas.iter().position(|x| x == i) {
                    self.minhas_ocupadas.remove(p);
                }
            }
            None => {
                self.minhas_adicionando = false;
                if let Some(p) = self.minhas_ocupadas.iter().position(|x| x.is_empty()) {
                    self.minhas_ocupadas.remove(p);
                }
            }
        }
        match erro {
            None => {
                if let Some(d) = self.minhas_dialogo.as_mut() {
                    if id.is_none() {
                        d.link.clear();
                        d.nome.clear();
                        d.erro = None;
                    } else if d.editando.is_some() && d.editando == id {
                        d.sair_da_edicao();
                    }
                }
                self.recarregar_minhas();
                self.mandar_dados();
            }
            Some(e) if !silencioso => minhas_listas_tela::mostrar_erro(self, e),
            Some(_) => {}
        }
    }

    // MARK: - Endereço das listas

    /// Abre a janela "Endereço das listas" pelos Ajustes.
    pub fn abrir_dialogo_listas(&mut self) {
        self.dialogo_listas = Some(listas::Dialogo::novo());
    }

    /// Salvar da janela. Cada campo é normalizado; os preenchidos são testados
    /// fora da thread do desenho, a não ser com `sem_teste` ("Salvar mesmo assim").
    pub fn salvar_listas(&mut self, sem_teste: bool) {
        let Some(d) = self.dialogo_listas.as_mut() else { return };
        let mut alvos: Vec<(listas::Lista, Option<String>)> = Vec::new();
        let mut falhas = Vec::new();
        for (lista, texto) in [(listas::Lista::Canais, d.canais.clone()), (listas::Lista::Filmes, d.filmes.clone())] {
            match listas::normalizar(&texto) {
                Ok(base) => alvos.push((lista, base)),
                Err(_) => falhas.push(lista),
            }
        }
        if !falhas.is_empty() {
            d.fase = listas::Fase::Falhou;
            d.falhas = falhas;
            d.invalido = true;
            return;
        }
        d.invalido = false;
        let a_testar: Vec<(listas::Lista, String)> = alvos
            .iter()
            .filter_map(|(l, b)| b.clone().map(|b| (*l, b)))
            .collect();
        if sem_teste || a_testar.is_empty() {
            self.aplicar_listas(alvos);
            return;
        }
        d.fase = listas::Fase::Testando;
        d.falhas.clear();
        let emissor = self.emissor.clone();
        std::thread::spawn(move || {
            let resultado = a_testar.iter().map(|(l, b)| (*l, listas::testar(*l, b))).collect();
            let _ = emissor.send(Recado::ListasTestadas(resultado));
        });
    }

    fn listas_testadas(&mut self, resultado: Vec<(listas::Lista, bool)>) {
        let Some(d) = self.dialogo_listas.as_mut() else { return };
        if d.fase != listas::Fase::Testando {
            return;
        }
        let falhas: Vec<listas::Lista> = resultado.iter().filter(|(_, ok)| !ok).map(|(l, _)| *l).collect();
        if !falhas.is_empty() {
            d.fase = listas::Fase::Falhou;
            d.falhas = falhas;
            return;
        }
        let alvos = [(listas::Lista::Canais, d.canais.clone()), (listas::Lista::Filmes, d.filmes.clone())]
            .into_iter()
            .filter_map(|(l, t)| listas::normalizar(&t).ok().map(|b| (l, b)))
            .collect();
        self.aplicar_listas(alvos);
    }

    /// Guarda os endereços, apaga os dados do que mudou ou foi apagado e recarrega.
    fn aplicar_listas(&mut self, alvos: Vec<(listas::Lista, Option<String>)>) {
        self.dialogo_listas = None;
        for (lista, base) in alvos {
            let mudou = listas::endereco(lista) != base;
            if mudou {
                listas::apagar_dados(lista);
                match lista {
                    listas::Lista::Canais => self.esvaziar_canais(),
                    listas::Lista::Filmes => self.esvaziar_filmes(),
                }
            }
            listas::guardar(lista, base.as_deref());
            if base.is_some() {
                match lista {
                    listas::Lista::Canais => buscar_canais(&self.emissor),
                    listas::Lista::Filmes => {
                        buscar_filmes(&self.emissor);
                        if matches!(self.aba, Aba::Inicio | Aba::OnDemand | Aba::Buscar) || self.aba.de_tipo() {
                            self.carregando_filas = true;
                            let emissor = self.emissor.clone();
                            std::thread::spawn(move || {
                                let _ = emissor.send(Recado::Destaques(destaques::filas()));
                            });
                        }
                    }
                }
            }
        }
        // Reabre a seção atual: ela pede de novo o que lhe faltar.
        let aba = self.aba;
        if aba != Aba::Ajustes && aba != Aba::Canais {
            self.abrir_secao(aba);
        }
        self.aviso = Some(("Listas atualizadas".into(), Instant::now()));
        // Escolha feita aqui: vale na sincronia com o celular (quem aplica o
        // que veio de lá grava o horário de lá logo depois).
        listas::definir_escolhidos_em(
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0),
        );
        self.mandar_dados();
    }

    /// Volta ao estado vazio dos canais: lista, guia, rádios e o que tocava.
    fn esvaziar_canais(&mut self) {
        self.parar_o_que_toca();
        self.canal_parado = None;
        self.publicados.clear();
        self.restritos.clear();
        self.canais.clear();
        self.radios.clear();
        self.foco = 0;
        epg::limpar();
    }

    /// Volta ao estado vazio dos filmes e séries.
    fn esvaziar_filmes(&mut self) {
        if self.tocando_vod.is_some() {
            self.parar_o_que_toca();
        }
        vod::esquecer();
        self.gavetas.clear();
        self.filmes.clear();
        self.series.clear();
        self.serie_aberta = None;
        self.episodios.clear();
        self.episodios_colecao.clear();
        self.filas.clear();
        self.generos = generos::Generos::default();
        self.genero.clear();
        self.acervo.clear();
        self.colecoes.clear();
        self.colecoes_pedidas = false;
        self.series_da_letra = None;
        self.carregando_vod = false;
        self.carregando_filas = false;
        self.heroi = None;
        self.letra = "A".into();
        self.foco_vod = 0;
        self.foco_fila = 0;
        self.versao_dados = self.versao_dados.wrapping_add(1);
    }

    /// Manda montar o guia com a lista que está na tela.
    fn pedir_guia(&self) {
        let canais = self.canais.clone();
        let emissor = self.emissor.clone();
        epg::carregar(canais, move || {
            let _ = emissor.send(Recado::Guia);
        });
    }

    fn trocar_lista(&mut self, base: Vec<Canal>, restrita: bool) {
        if restrita {
            self.restritos = base;
        } else {
            // A lista de canais visíveis é montada a cada reordenação; esta
            // é a publicada pura, e guardá-la evita duplicar restrito a cada
            // recarga.
            self.publicados = base;
        }
        self.reordenar();
        self.pedir_guia();
        self.voltar_ao_ultimo_canal();
    }

    /// Abre no canal que estava no ar quando o programa fechou, como a TV.
    fn voltar_ao_ultimo_canal(&mut self) {
        if self.retomou_canal || self.tocando.is_some() || self.tocando_vod.is_some() || self.mpv.is_none() {
            return;
        }
        // Com a abertura na frente o canal esperaria por trás dela, com som:
        // volta quando ela sair (`cuidar_da_abertura`).
        if self.abertura.as_ref().is_some_and(|a| a.cobrindo()) {
            return;
        }
        let Some(nome) = ler_lista("ultimo-canal.txt").into_iter().next() else {
            self.retomou_canal = true;
            return;
        };
        // A restrita chega depois: espera por ela se o canal é de lá.
        let Some(indice) = self.canais.iter().position(|c| c.nome == nome) else { return };
        self.retomou_canal = true;
        self.foco = indice;
        // Abrindo na tela inicial, o canal não toca escondido atrás dela: fica
        // guardado e entra quando a pessoa vai ao Ao vivo.
        if self.aba != Aba::Canais {
            self.canal_parado = Some(nome);
            return;
        }
        self.tocar(indice, 0, true);
    }

    // MARK: - Filmes e séries

    /// Troca a letra do acervo e busca as duas listas dela.
    pub fn abrir_letra(&mut self, letra: String) {
        if self.letra == letra && !self.filmes.is_empty() {
            return;
        }
        self.letra = letra.clone();
        self.filmes.clear();
        self.series.clear();
        self.serie_aberta = None;
        self.episodios.clear();
        self.foco_vod = 0;
        self.carregando_vod = true;
        let liberado = self.liberado;
        for serie in [false, true] {
            let emissor = self.emissor.clone();
            let letra = letra.clone();
            std::thread::spawn(move || {
                let recado = if serie {
                    Recado::Series(letra.clone(), vod::series(&letra))
                } else {
                    let mut lista = vod::filmes(&letra);
                    // Os reservados só existem depois do código, como os canais.
                    if liberado {
                        lista.extend(vod::reservados(&letra));
                        lista.sort_by(|a, b| {
                            catalogo::chave_de_ordem(&a.titulo).cmp(&catalogo::chave_de_ordem(&b.titulo))
                        });
                    }
                    Recado::Filmes(letra.clone(), lista)
                };
                let _ = emissor.send(recado);
            });
        }
    }

    fn mostrar_colecao(&mut self, lista: Vec<(vod::Serie, Vec<vod::Episodio>)>) {
        self.episodios_colecao = lista.iter()
            .map(|(serie, episodios)| (serie.titulo.clone(), episodios.clone()))
            .collect();
        self.series = lista.into_iter().map(|(serie, _)| serie).collect();
        self.carregando_vod = false;
    }

    fn abrir_serie(&mut self, serie: vod::Serie) {
        self.serie_aberta = Some(serie.clone());
        self.episodios.clear();
        self.temporada_aberta = 0;
        // A página da série tem o fundo, a nota e a sinopse da ficha.
        self.pedir_ficha_do_destaque(&serie.titulo, true);
        if let Some(lista) = self.episodios_colecao.get(&serie.titulo).cloned() {
            self.episodios = lista;
            self.carregando_vod = false;
            return;
        }
        self.carregando_vod = true;
        let emissor = self.emissor.clone();
        let letra = self.letra.clone();
        std::thread::spawn(move || {
            let lista = vod::episodios(&letra, &serie);
            let _ = emissor.send(Recado::Episodios(serie.titulo.clone(), lista));
        });
    }

    fn tocar_vod(&mut self, titulo: String, urls: Vec<String>, fonte: usize, nova: bool) {
        self.tocar_vod_com_cabecalhos(titulo, urls, fonte, nova, None);
    }

    fn tocar_vod_com_cabecalhos(
        &mut self,
        titulo: String,
        urls: Vec<String>,
        fonte: usize,
        nova: bool,
        cabecalhos_novos: Option<Vec<(String, String)>>,
    ) {
        // Trocar de filme fecha a conta do anterior antes de perder a posição.
        self.guardar_progresso(true);
        // Filme ocupa a janela inteira e tem som próprio; o canal parado
        // para ir ao acervo não volta por cima dele.
        self.sair_da_multi_tela();
        self.canal_parado = None;
        self.radio = None;
        self.episodios_no_player = false;
        let Some(mpv) = self.mpv.as_ref() else {
            // Sem o reprodutor (libmpv-2.dll faltando ou bloqueada): antes voltava
            // calado para a tela anterior. A aba de canais explica o que fazer.
            self.aba = Aba::Canais;
            return;
        };
        let Some(url) = urls.get(fonte).cloned() else {
            telemetria::caiu("vod", &titulo, urls.len());
            self.aviso = Some((format!("{titulo}: nenhuma fonte abriu"), Instant::now()));
            self.tocando_vod = None;
            return;
        };
        // Trocar de fonte do mesmo título mantém o episódio, as marcas e a
        // legenda escolhida — que segue junto para o arquivo novo.
        let anterior = self.tocando_vod.take().filter(|t| t.titulo == titulo);
        let legenda = anterior.as_ref().and_then(|t| t.legenda_escolhida.as_ref().map(|(_, c)| c.clone()));
        let cabecalhos = cabecalhos_novos.unwrap_or_else(|| {
            anterior.as_ref().map(|t| t.cabecalhos.clone()).unwrap_or_default()
        });
        mpv.tocar_com_opcoes(&url, None, None, legenda.as_deref(), &cabecalhos);
        mpv.pausa(false);
        self.pausado = false;
        self.tocando = None;
        telemetria::comecou("vod", &titulo, &url, fonte + 1, nova);
        let (
            episodio,
            marcas,
            legendas,
            legenda_escolhida,
            binge_group,
            addon_id,
            addon_tmdb,
            addon_imdb,
            addon_extra_id,
        ) = anterior
            .map(|t| {
                (
                    t.episodio,
                    t.marcas,
                    t.legendas,
                    t.legenda_escolhida,
                    t.binge_group,
                    t.addon_id,
                    t.addon_tmdb,
                    t.addon_imdb,
                    t.addon_extra_id,
                )
            })
            .unwrap_or((None, None, Vec::new(), None, None, None, None, None, None));
        self.novelinha_tocando = None;
        self.tocando_vod = Some(TocandoVod {
            titulo,
            urls,
            fonte,
            desde: Instant::now(),
            confirmado: false,
            episodio,
            marcas,
            legendas,
            legenda_escolhida,
            legenda_atraso: 0.0,
            legenda_aviso: None,
            visto: (0.0, 0.0),
            proximo_desde: None,
            proximo_dispensado: false,
            cabecalhos,
            binge_group,
            addon_id,
            addon_tmdb,
            addon_imdb,
            addon_extra_id,
        });
        self.letreiro_ate = Instant::now() + SUMIR_LETREIRO;
        self.aba = Aba::Canais;
        self.mostrar_controles();
    }

    fn tocar_episodio(&mut self, serie: &str, episodio: vod::Episodio, lista: Vec<vod::Episodio>) {
        if episodio.urls.is_empty() && (addons::tem_ativo() || self.obra_addon_conhecida(serie).is_some()) {
            self.abrir_seletor_addons_episodio(serie, episodio, lista);
            return;
        }
        addons_tela::marcar_visto_por_addon(serie, false);
        let titulo = format!("{} · T{} E{}", serie, episodio.temporada, episodio.numero);
        let urls = self.fontes_preferidas(serie, &episodio.urls);
        // Some antes de tocar: senão a troca de título apagaria o episódio.
        self.tocando_vod = None;
        self.tocar_vod(titulo.clone(), urls, 0, true);
        let Some(t) = self.tocando_vod.as_mut() else { return };
        t.episodio = Some(EpisodioTocando {
            serie: serie.to_string(),
            temporada: episodio.temporada,
            numero: episodio.numero,
            versao: episodio.versao.clone(),
            lista,
        });
        let tmdb = self.id_tmdb_de(serie, true);
        self.pedir_legendas(titulo.clone(), tmdb, true, episodio.temporada, episodio.numero);
        self.pedir_marcas(titulo, tmdb, episodio.temporada, episodio.numero);
        self.pedir_logo(serie, true);
    }

    /// Guarda a fonte que está de fato no ar (a escolhida, a de fábrica ou a
    /// que o player desceu sozinho) e devolve as do próximo episódio da série
    /// com a de sempre na frente. Noutra série, ou sem nada lembrado, a lista
    /// segue como veio.
    fn fontes_preferidas(&mut self, serie: &str, urls: &[String]) -> Vec<String> {
        if self.fonte_preferida.as_ref().map(|m| m.serie != serie).unwrap_or(false) {
            self.fonte_preferida = None;
        }
        if let Some(t) = self.tocando_vod.as_ref() {
            if let (Some(ep), Some(url)) = (t.episodio.as_ref(), t.urls.get(t.fonte)) {
                if ep.serie == serie {
                    // A posição é na lista do próprio episódio, não na reordenada.
                    let posicao = ep
                        .lista
                        .iter()
                        .find(|e| e.temporada == ep.temporada && e.numero == ep.numero && e.versao == ep.versao)
                        .and_then(|e| e.urls.iter().position(|u| u == url))
                        .unwrap_or(t.fonte);
                    self.fonte_preferida = Some(fonte_preferida::Memoria {
                        serie: serie.to_string(),
                        host: fonte_preferida::host(url),
                        posicao,
                    });
                }
            }
        }
        match self.fonte_preferida.as_ref() {
            Some(m) => fonte_preferida::ordenar(urls, &m.host, m.posicao),
            None => urls.to_vec(),
        }
    }

    /// Toca um filme e já pede as legendas dele.
    fn tocar_filme(&mut self, titulo: String, urls: Vec<String>) {
        diagnostico::etapa(&format!("filme: {titulo} ({} fontes)", urls.len()));
        self.fonte_preferida = None;
        addons_tela::marcar_visto_por_addon(&titulo, false);
        self.tocar_vod(titulo.clone(), urls, 0, true);
        let tmdb = self.id_tmdb_de(&titulo, false);
        self.pedir_legendas(titulo.clone(), tmdb, false, 0, 0);
        self.pedir_logo(&titulo, false);
    }

    /// Busca as legendas numa thread; chegam pelo recado. Se a pessoa já
    /// escolhera um idioma antes, a primeira versão dele liga sozinha.
    fn pedir_legendas(&self, titulo: String, tmdb: Option<u32>, serie: bool, temporada: u32, numero: u32) {
        if tmdb.is_none() && !addons::tem_ativo() {
            return;
        }
        let emissor = self.emissor.clone();
        std::thread::spawn(move || {
            let base = match tmdb {
                Some(id) => legendas::buscar(id, serie, temporada, numero),
                None => Vec::new(),
            };
            let lista = if addons::tem_ativo() {
                let tipo = if serie { "series" } else { "movie" };
                let extras = addons::buscar_subtitles(
                    tipo,
                    tmdb,
                    None,
                    if serie { Some(temporada) } else { None },
                    if serie { Some(numero) } else { None },
                    None,
                    None,
                    None,
                );
                legendas::mesclar_com_addons(base, &[], &extras)
            } else {
                base
            };
            if !lista.is_empty() {
                let _ = emissor.send(Recado::Legendas(titulo, lista));
            }
        });
    }

    /// A pessoa escolheu uma legenda: baixa o arquivo e liga no mpv.
    pub fn escolher_legenda(&mut self, opcao: legendas::Opcao) {
        let Some(t) = self.tocando_vod.as_mut() else { return };
        t.legenda_aviso = Some("Baixando a legenda…".to_string());
        let (titulo, emissor) = (t.titulo.clone(), self.emissor.clone());
        std::thread::spawn(move || {
            let caminho = legendas::baixar(&opcao);
            let _ = emissor.send(Recado::LegendaPronta(titulo, opcao, caminho));
        });
    }

    pub fn desligar_legendas(&mut self) {
        if let Some(mpv) = self.mpv.as_ref() {
            mpv.escolher_faixa("sub", None);
        }
        if let Some(t) = self.tocando_vod.as_mut() {
            t.legenda_escolhida = None;
            t.legenda_aviso = None;
        }
        legendas::guardar_idioma("");
    }

    /// Soma (ou tira) segundos do atraso da legenda escolhida ou embutida.
    pub fn ajustar_atraso_legenda(&mut self, delta: f64) {
        let Some(t) = self.tocando_vod.as_mut() else { return };
        t.legenda_atraso = ((t.legenda_atraso + delta) * 100.0).round() / 100.0;
        if let Some(mpv) = self.mpv.as_ref() {
            mpv.atraso_da_legenda(t.legenda_atraso);
        }
    }

    /// Volta o atraso da legenda para a sincronia original (0,0 s).
    pub fn zerar_atraso_legenda(&mut self) {
        let Some(t) = self.tocando_vod.as_mut() else { return };
        t.legenda_atraso = 0.0;
        if let Some(mpv) = self.mpv.as_ref() {
            mpv.atraso_da_legenda(0.0);
        }
    }

    /// Liga ou desliga o áudio inteligente (diálogos mais nítidos).
    pub fn alternar_voz_nitida(&mut self) {
        self.voz_nitida = !self.voz_nitida;
        if let Some(mpv) = self.mpv.as_ref() {
            mpv.voz_nitida(self.voz_nitida);
        }
    }

    /// Mantém a janela do player sempre à frente das outras janelas.
    pub fn alternar_sempre_acima(&mut self, ctx: &egui::Context) {
        self.sempre_acima = !self.sempre_acima;
        let nivel = if self.pip || self.sempre_acima {
            egui::viewport::WindowLevel::AlwaysOnTop
        } else {
            egui::viewport::WindowLevel::Normal
        };
        ctx.send_viewport_cmd(egui::ViewportCommand::WindowLevel(nivel));
    }

    /// Busca as marcas de pular numa thread; chegam pelo recado.
    fn pedir_marcas(&self, titulo: String, tmdb: Option<u32>, temporada: u32, numero: u32) {
        let Some(tmdb) = tmdb else { return };
        let emissor = self.emissor.clone();
        std::thread::spawn(move || {
            if let Some(marcas) = pulos::buscar(tmdb, temporada, numero) {
                let _ = emissor.send(Recado::Marcas(titulo, marcas));
            }
        });
    }

    /// O trecho que dá para pular agora, se houver.
    pub fn pulo_na_tela(&self) -> Option<pulos::Trecho> {
        let t = self.tocando_vod.as_ref()?;
        let (posicao, duracao) = t.visto;
        t.marcas.as_ref()?.em(posicao, duracao).cloned()
    }

    pub fn pular_trecho(&mut self) {
        let Some(trecho) = self.pulo_na_tela() else { return };
        let duracao = self.tocando_vod.as_ref().map(|t| t.visto.1).unwrap_or(0.0);
        match trecho.fim {
            Some(fim) => self.ir_para(fim),
            // Até o fim do vídeo: é o mesmo que acabar.
            None => self.ir_para((duracao - 1.0).max(0.0)),
        }
    }

    /// O episódio seguinte, quando o cartão dele está à vista.
    pub fn proximo_na_tela(&self) -> Option<(vod::Episodio, u64)> {
        let t = self.tocando_vod.as_ref()?;
        let desde = t.proximo_desde?;
        if t.proximo_dispensado {
            return None;
        }
        let seguinte = t.episodio.as_ref()?.seguinte()?;
        let resta = ESPERA_DO_PROXIMO.saturating_sub(desde.elapsed()).as_secs() + 1;
        Some((seguinte, resta))
    }

    pub fn tocar_proximo(&mut self) -> bool {
        if self.novelinha_tocando.is_some() {
            if let Some(mpv) = self.mpv.as_ref() {
                mpv.playlist_proximo(true);
                return true;
            }
        }
        let Some(t) = self.tocando_vod.as_ref() else { return false };
        let Some(ep) = t.episodio.clone() else { return false };
        let Some(seguinte) = ep.seguinte() else { return false };
        if !seguinte.urls.is_empty() {
            progresso::terminou(&t.titulo);
            self.tocar_episodio(&ep.serie, seguinte, ep.lista);
            return true;
        }
        let obra = self.obra_addon_conhecida(&ep.serie);
        let tmdb = t.addon_tmdb.or_else(|| obra.as_ref().and_then(|o| o.tmdb_id)).or_else(|| self.id_tmdb_de(&ep.serie, true));
        let imdb = t.addon_imdb.clone().or_else(|| obra.as_ref().and_then(|o| o.imdb_id.clone()));
        let extra_id = t.addon_extra_id.clone().or_else(|| obra.as_ref().and_then(|o| o.addon_id.clone()));
        if tmdb.is_none() && imdb.is_none() && extra_id.is_none() && !addons::tem_ativo() {
            return false;
        }
        if self.proximo_addon_em_curso {
            return false;
        }
        self.proximo_addon_em_curso = true;
        progresso::terminou(&t.titulo);
        self.aviso = Some((
            format!("{} · T{} E{}: buscando fonte…", ep.serie, seguinte.temporada, seguinte.numero),
            Instant::now(),
        ));
        let binge = t.binge_group.clone();
        let addon_pref = t.addon_id.clone();
        let emissor = self.emissor.clone();
        std::thread::spawn(move || {
            let streams = addons::buscar_streams(
                "series",
                tmdb,
                imdb.as_deref(),
                extra_id.as_deref(),
                Some(seguinte.temporada),
                Some(seguinte.numero),
            );
            let mut resolvido = None;
            if let Some(ref bg) = binge {
                if let Some(escolhido) = addons::selecionar_por_binge_group(&streams, bg, addon_pref.as_deref()) {
                    if let Ok(res) = debrid::resolver_stream(escolhido) {
                        resolvido = Some((escolhido.clone(), res));
                    }
                }
            }
            let _ = emissor.send(Recado::ProximoEpisodioAddon {
                serie: ep.serie,
                episodio: seguinte,
                lista: ep.lista,
                tmdb,
                imdb,
                extra_id,
                stream_resolvido: resolvido,
                todas: streams,
            });
        });
        true
    }

    pub fn dispensar_proximo(&mut self) {
        if let Some(t) = self.tocando_vod.as_mut() {
            t.proximo_dispensado = true;
        }
    }

    /// Enter com o botão de pular ou o cartão do próximo à vista.
    fn acao_na_tela(&mut self) -> bool {
        if self.pulo_na_tela().is_some() {
            self.pular_trecho();
            return true;
        }
        if self.proximo_na_tela().is_some() {
            return self.tocar_proximo();
        }
        false
    }

    /// Posição, cartão do próximo episódio e a volta sozinha, a cada quadro.
    fn acompanhar_vod(&mut self) {
        let Some(mpv) = self.mpv.as_ref() else { return };
        let visto = mpv.posicao();
        let Some(t) = self.tocando_vod.as_mut() else { return };
        if !t.confirmado {
            return;
        }
        if let Some(v) = visto {
            t.visto = v;
        }
        let (posicao, duracao) = t.visto;
        let tem_seguinte = t.episodio.as_ref().and_then(|e| e.seguinte()).is_some();
        if !tem_seguinte || t.proximo_dispensado {
            return;
        }
        // Os créditos marcados; sem marca, os últimos 30 s de um episódio.
        let creditos = t
            .marcas
            .as_ref()
            .and_then(|m| m.creditos())
            .unwrap_or(if duracao > 300.0 { duracao - 30.0 } else { f64::MAX });
        if posicao >= creditos && t.proximo_desde.is_none() {
            t.proximo_desde = Some(Instant::now());
        } else if posicao < creditos - 5.0 {
            // Voltou para antes dos créditos: o cartão some.
            t.proximo_desde = None;
        }
        let venceu = t.proximo_desde.map(|d| d.elapsed() >= ESPERA_DO_PROXIMO).unwrap_or(false);
        if venceu && !self.pausado && !self.proximo_addon_em_curso {
            self.tocar_proximo();
        }
    }

    /// O cartão de série do "Continue assistindo" toca direto, como na TV Box:
    /// o episódio em que parou ou, se ele acabou, o seguinte.
    fn tocar_continuacao(&mut self) {
        let Some(nome) = self.continuar_direto.clone() else { return };
        match self.serie_aberta.as_ref() {
            // Ainda esperando a letra da série chegar.
            None if self.abrir_ao_chegar.is_some() => return,
            Some(s) if s.titulo == nome => {}
            _ => {
                self.continuar_direto = None;
                return;
            }
        }
        // `carregando_vod` não serve aqui: a lista da letra o desliga antes de os
        // episódios chegarem. Enquanto a página for a mesma, espera.
        if self.episodios.is_empty() {
            return;
        }
        self.continuar_direto = None;
        let Some(parado) = progresso::onde_parou_na_serie(&nome) else { return };
        let Some((_, temporada, numero)) = progresso::episodio_da_chave(&parado.chave) else { return };
        let atual = EpisodioTocando {
            serie: nome.clone(),
            temporada,
            numero,
            versao: String::new(),
            lista: self.episodios.clone(),
        };
        let episodio = if parado.terminado {
            atual.seguinte()
        } else {
            self.episodios.iter().find(|e| e.temporada == temporada && e.numero == numero).cloned()
        };
        // Sem o episódio, fica a página da série.
        let Some(episodio) = episodio else { return };
        self.temporada_aberta = episodio.temporada;
        self.tocar_episodio(&nome, episodio, atual.lista);
    }

    /// Grava onde o filme parou. `agora` força, em vez de esperar os 15 s.
    pub fn guardar_progresso(&mut self, agora: bool) {
        if !agora && self.ultimo_progresso.elapsed() < Duration::from_secs(15) {
            return;
        }
        self.ultimo_progresso = Instant::now();
        let (Some(filme), Some(mpv)) = (self.tocando_vod.as_ref(), self.mpv.as_ref()) else { return };
        if !filme.confirmado {
            return;
        }
        if let Some((posicao, duracao)) = mpv.posicao() {
            // A retomada ainda não saltou: gravar o começo apagaria o ponto.
            let saltando = filme.desde.elapsed() < Duration::from_secs(30)
                && progresso::onde_parou(&filme.titulo).is_some_and(|m| m.posicao > posicao + 30.0);
            if saltando && posicao < 60.0 {
                return;
            }
            progresso::salvar(&filme.titulo, posicao, duracao);
            estatisticas::tocando();
            if agora {
                self.mandar_dados();
            }
        }
    }

    /// Volta ao ponto em que parou, quando há um.
    fn retomar(&mut self) {
        let (Some(filme), Some(mpv)) = (self.tocando_vod.as_ref(), self.mpv.as_ref()) else { return };
        let Some(marca) = progresso::onde_parou(&filme.titulo) else { return };
        mpv.ir_para(marca.posicao);
        let minutos = (marca.posicao / 60.0).round() as i64;
        self.aviso = Some((format!("continuando de {minutos} min"), Instant::now()));
    }

    /// Abre a ficha de um título: sinopse, duração, gêneros e elenco.
    ///
    /// O pedido vai para uma thread; enquanto não volta, a janela já está no
    /// ar dizendo que está a caminho. Sem id do TMDB não há o que pedir — e é
    /// melhor dizer isso do que abrir uma janela que nunca preenche.
    pub fn abrir_ficha(&mut self, titulo: String, serie: bool, destino: Destino) {
        self.ficha_destino = Some(destino);
        self.ficha_ator = None;
        self.filmografia.clear();
        self.ficha = ficha::conhecida(&titulo, serie);
        self.ficha_aberta = Some((titulo.clone(), serie));
        self.pedir_sugestoes(&titulo, serie, self.id_tmdb_de(&titulo, serie));
        if self.ficha.is_some() {
            self.ficha_carregando = false;
            return;
        }
        let Some(id) = self.id_tmdb_de(&titulo, serie) else {
            self.ficha_carregando = false;
            return;
        };
        self.ficha_carregando = true;
        let emissor = self.emissor.clone();
        std::thread::spawn(move || {
            let achada = ficha::baixar(&titulo, serie, id);
            let _ = emissor.send(Recado::Ficha(titulo, serie, achada));
        });
    }

    /// Pede ao TMDB o que sugerir para o título da ficha (saga e recomendações).
    /// A fileira aparece quando a resposta chega; sem id não há o que pedir.
    fn pedir_sugestoes(&mut self, titulo: &str, serie: bool, id: Option<u32>) {
        self.sugestoes.clear();
        let Some(id) = id else { return };
        let titulo = titulo.to_string();
        let emissor = self.emissor.clone();
        std::thread::spawn(move || {
            let _ = emissor.send(Recado::Sugestoes(titulo, serie, ficha::sugestoes_de(id, serie)));
        });
    }

    /// Abre, dentro da ficha, quem é o ator e o que ele tem neste acervo.
    pub fn abrir_ator(&mut self, id: u32, nome: String, foto: Option<String>) {
        self.ficha_ator = Some((id, nome));
        self.ficha_ator_foto = foto;
        self.perfil = None;
        self.filmografia.clear();
        self.filmografia_carregando = true;
        // A rede vai para threads; o cruzamento com o acervo é feito na
        // volta, aqui, que é onde o índice e as fichas moram.
        let emissor = self.emissor.clone();
        std::thread::spawn(move || {
            let _ = emissor.send(Recado::Filmografia(id, ficha::creditos_de(id)));
        });
        let emissor = self.emissor.clone();
        std::thread::spawn(move || {
            let _ = emissor.send(Recado::Perfil(id, ficha::perfil(id)));
        });
    }

    /// "Assistir" na ficha: fecha a ficha e segue pelo caminho do título.
    pub fn assistir_da_ficha(&mut self) {
        let destino = self.ficha_destino.take();
        self.fechar_ficha();
        match destino {
            Some(Destino::Item(item)) => self.abrir_item(item),
            Some(Destino::Fileira(fila, indice)) => tela::seguir_destaque(self, fila, indice),
            Some(Destino::ObraAddon(obra)) => self.assistir_obra_addon(obra),
            None => {}
        }
    }

    pub fn atualizar_descoberta_addons(&mut self) {
        if !addons::tem_ativo() {
            self.descoberta_addons.clear();
            self.descoberta_pedida = false;
            return;
        }
        self.descoberta_pedida = true;
        let emissor = self.emissor.clone();
        std::thread::spawn(move || {
            let filas = addons_tela::montar_descoberta();
            let _ = emissor.send(Recado::DescobertaAddons(filas));
        });
    }

    /// Procura TVs DLNA (no máximo a cada 20 s; o menu chama ao abrir).
    pub fn procurar_tvs_dlna(&mut self) {
        if self.dlna_procurado_em.is_some_and(|t| t.elapsed() < Duration::from_secs(20)) {
            return;
        }
        self.dlna_procurado_em = Some(Instant::now());
        if self.dlna_tvs.as_ref().is_none_or(|l| l.is_empty()) {
            self.dlna_tvs = None;
        }
        let emissor = self.emissor.clone();
        std::thread::spawn(move || {
            let _ = emissor.send(Recado::DlnaTvs(dlna::procurar(3)));
        });
    }

    /// Manda o que está tocando para a TV. Fonte que só abre com cabeçalho do app
    /// (referer, agente) não vai: a TV não consegue mandar; tenta as outras.
    pub fn transmitir_dlna(&mut self, tv: dlna::Aparelho) {
        let (titulo, urls): (String, Vec<String>) = if let Some(v) = self.tocando_vod.as_ref() {
            let mut urls = v.urls.clone();
            let n = v.fonte.min(urls.len().saturating_sub(1));
            urls.rotate_left(n);
            (v.titulo.clone(), urls)
        } else if let Some(t) = self.tocando.as_ref() {
            let Some(canal) = self.canais.get(t.canal) else { return };
            let mut fontes: Vec<&catalogo::Fonte> = canal.fontes.iter().collect();
            let n = t.fonte.min(fontes.len().saturating_sub(1));
            fontes.rotate_left(n);
            let urls = fontes.into_iter().filter(|f| f.referer.is_none() && f.agente.is_none()).map(|f| f.url.clone()).collect();
            (canal.nome.clone(), urls)
        } else {
            return;
        };
        self.dlna_aviso = Some(format!("Abrindo em {}…", tv.nome));
        let emissor = self.emissor.clone();
        std::thread::spawn(move || {
            let ok = urls.iter().take(3).any(|u| dlna::tocar(&tv, u, &titulo));
            let aviso = if ok { format!("Tocando em {}", tv.nome) } else { format!("{} não aceitou este vídeo. Tente outra fonte.", tv.nome) };
            let _ = emissor.send(Recado::DlnaTocou(ok.then_some(tv), aviso));
        });
    }

    pub fn parar_dlna(&mut self) {
        if let Some(tv) = self.dlna_conectado.take() {
            self.dlna_aviso = None;
            std::thread::spawn(move || dlna::parar(&tv));
        }
    }

    /// As origens que a pessoa pode escolher: Saimo (se ligado), cada lista dela
    /// com filmes/séries e cada add-on ativo. Vazio sem lista nem add-on.
    pub fn opcoes_de_origem(&self) -> Vec<(String, String)> {
        if let Some((quando, opcoes)) = self.opcoes_origem.borrow().as_ref() {
            if quando.elapsed() < Duration::from_secs(2) {
                return opcoes.clone();
            }
        }
        let opcoes = self.opcoes_de_origem_lidas();
        *self.opcoes_origem.borrow_mut() = Some((Instant::now(), opcoes.clone()));
        opcoes
    }

    fn opcoes_de_origem_lidas(&self) -> Vec<(String, String)> {
        let listas: Vec<_> = minhas_listas::listar().into_iter().filter(|l| l.ativa && (l.filmes > 0 || l.series > 0)).collect();
        let ativos = addons::ativos();
        if listas.is_empty() && ativos.is_empty() {
            return Vec::new();
        }
        let mut out = Vec::new();
        if listas::filmes().is_some() {
            out.push(("saimo".to_string(), "Saimo".to_string()));
        }
        for l in listas {
            out.push((format!("lista:{}", l.id), l.nome.clone()));
        }
        for a in ativos {
            out.push((format!("addon:{}", addons_tela::id_do_addon(&a)), a.manifest.name.clone()));
        }
        out
    }

    /// Escolhe a origem; um add-on pede o catálogo dele.
    pub fn escolher_origem(&mut self, origem: Option<String>) {
        self.filtro_origem = origem.clone();
        self.obras_da_origem.clear();
        self.foco_vod = 0;
        if let Some(id) = origem.and_then(|o| o.strip_prefix("addon:").map(str::to_string)) {
            let emissor = self.emissor.clone();
            std::thread::spawn(move || {
                let obras = addons_tela::obras_do_addon(&id, None);
                let _ = emissor.send(Recado::ObrasDaOrigem(format!("addon:{id}"), obras));
            });
        }
    }

    /// Busca por nome de pessoa (TMDB), como no Mac e na TV Box: só com o termo
    /// parado há meio segundo e com quatro letras ou mais; o cruzamento com o
    /// acervo é feito quando a resposta chega.
    fn cuidar_da_busca_de_pessoas(&mut self, ctx: &egui::Context) {
        if self.aba != Aba::Buscar {
            return;
        }
        let q = self.busca_vod.trim().to_string();
        if q == self.busca_pessoas_ultima {
            return;
        }
        let agora = Instant::now();
        let desde = *self.busca_pessoas_mudou.get_or_insert(agora);
        if agora.duration_since(desde) < Duration::from_millis(500) {
            ctx.request_repaint_after(Duration::from_millis(520) - agora.duration_since(desde));
            return;
        }
        self.busca_pessoas_mudou = None;
        self.busca_pessoas_ultima = q.clone();
        if q.chars().count() < 4 {
            self.busca_pessoas.clear();
            self.busca_pessoas_termo.clear();
            return;
        }
        let emissor = self.emissor.clone();
        std::thread::spawn(move || {
            let pessoas: Vec<(String, Vec<ficha::Credito>)> = ficha::pessoas_com_nome(&q)
                .into_iter()
                .map(|(id, nome)| (nome, ficha::creditos_de(id)))
                .collect();
            let _ = emissor.send(Recado::BuscaPessoas(q, pessoas));
        });
    }

    fn cuidar_dos_addons(&mut self) {
        // Canais dos addons de TV: ao mudar os addons ligados e a cada 20 min.
        let chave: String = addons::ativos().iter().map(|a| format!("{}|{};", a.manifest.id, a.transport_url)).collect();
        if chave != self.addon_canais_chave || self.addon_canais_em.elapsed() > Duration::from_secs(20 * 60) {
            self.addon_canais_chave = chave;
            self.addon_canais_em = Instant::now();
            let emissor = self.emissor.clone();
            std::thread::spawn(move || {
                let _ = emissor.send(Recado::CanaisDeAddon(addons_canais::canais()));
            });
        }
        if addons::tem_ativo() && !self.descoberta_pedida {
            self.atualizar_descoberta_addons();
        }
        if self.aba == Aba::Buscar && addons::tem_ativo() {
            let q = self.busca_vod.trim().to_string();
            if q != self.busca_addons_ultima {
                self.busca_addons_ultima = q.clone();
                if q.chars().count() < 2 {
                    self.busca_addons_resultados.clear();
                    self.busca_addons_carregando = false;
                } else {
                    self.busca_addons_carregando = true;
                    let emissor = self.emissor.clone();
                    std::thread::spawn(move || {
                        let itens = addons_tela::buscar_obras(&q);
                        let _ = emissor.send(Recado::BuscaAddons(q, itens));
                    });
                }
            }
        }
    }

    fn guardar_obra_addon(&mut self, obra: &addons_tela::ObraAddon) {
        self.obras_addons_cache.insert(obra.titulo.clone(), obra.clone());
        addons_tela::salvar_obras_salvas(&self.obras_addons_cache);
    }

    pub fn obra_addon_conhecida(&self, titulo: &str) -> Option<addons_tela::ObraAddon> {
        if let Some(o) = self.obras_addons_cache.get(titulo) {
            return Some(o.clone());
        }
        let alvo = catalogo::chave_de_ordem(titulo);
        self.obras_addons_cache
            .values()
            .find(|o| catalogo::chave_de_ordem(&o.titulo) == alvo)
            .cloned()
    }

    pub fn id_tmdb_de(&self, titulo: &str, serie: bool) -> Option<u32> {
        self.generos.id(titulo, serie).or_else(|| {
            self.obra_addon_conhecida(titulo)
                .filter(|o| o.serie == serie)
                .and_then(|o| o.tmdb_id)
        })
    }

    pub fn abrir_obra_addon(&mut self, obra: addons_tela::ObraAddon) {
        self.guardar_obra_addon(&obra);
        self.ficha_destino = Some(Destino::ObraAddon(obra.clone()));
        self.ficha_ator = None;
        self.filmografia.clear();
        self.ficha = ficha::conhecida(&obra.titulo, obra.serie);
        self.ficha_aberta = Some((obra.titulo.clone(), obra.serie));
        self.pedir_sugestoes(&obra.titulo, obra.serie, obra.tmdb_id);
        if self.ficha.is_some() {
            self.ficha_carregando = false;
            return;
        }
        self.ficha_carregando = true;
        let emissor = self.emissor.clone();
        std::thread::spawn(move || {
            let mut tmdb = obra.tmdb_id;
            if tmdb.is_none() {
                if let Some(ref im) = obra.imdb_id {
                    tmdb = addons::imdb_para_tmdb(im, Some(obra.serie)).map(|(id, _)| id);
                }
            }
            let mut achada = tmdb.and_then(|id| ficha::baixar(&obra.titulo, obra.serie, id));
            if achada.is_none() {
                let meta_id = obra
                    .addon_id
                    .clone()
                    .or_else(|| obra.imdb_id.clone())
                    .or_else(|| tmdb.map(|id| format!("tmdb:{id}")));
                if let Some(mid) = meta_id {
                    if let Some(meta) = addons::buscar_meta(&obra.tipo_stremio, &mid) {
                        let f = addons::ficha_de_meta(&meta);
                        ficha::registrar(&obra.titulo, obra.serie, f.clone());
                        achada = Some(f);
                    }
                }
            }
            if achada.is_none() && (!obra.sinopse.is_empty() || obra.capa.is_some() || obra.fundo.is_some()) {
                let f = ficha::Ficha {
                    sinopse: obra.sinopse.clone(),
                    frase: String::new(),
                    duracao: None,
                    classificacao: None,
                    nota: 0.0,
                    ano: obra.detalhe.clone(),
                    generos: Vec::new(),
                    assinatura: String::new(),
                    roteiro: String::new(),
                    produtora: String::new(),
                    elenco: Vec::new(),
                    capa: obra.capa.clone(),
                    fundo: obra.fundo.clone().or_else(|| obra.capa.clone()),
                    temporadas: None,
                    logo: None,
                };
                ficha::registrar(&obra.titulo, obra.serie, f.clone());
                achada = Some(f);
            }
            let _ = emissor.send(Recado::Ficha(obra.titulo, obra.serie, achada));
        });
    }

    pub fn assistir_obra_addon(&mut self, obra: addons_tela::ObraAddon) {
        self.guardar_obra_addon(&obra);
        if obra.serie {
            self.serie_aberta = Some(vod::Serie::de_addon(obra.titulo.clone(), obra.detalhe.clone(), 0));
            self.episodios.clear();
            self.temporada_aberta = 0;
            self.carregando_vod = true;
            self.pedir_ficha_do_destaque(&obra.titulo, true);
            let emissor = self.emissor.clone();
            std::thread::spawn(move || {
                let mut tmdb = obra.tmdb_id;
                let mut imdb = obra.imdb_id.clone();
                if tmdb.is_none() {
                    if let Some(ref im) = imdb {
                        tmdb = addons::imdb_para_tmdb(im, Some(true)).map(|(id, _)| id);
                    }
                }
                if imdb.is_none() {
                    if let Some(tid) = tmdb {
                        imdb = addons::tmdb_para_imdb(tid, true);
                    }
                }
                let mut episodios = Vec::new();
                let meta_id = obra
                    .addon_id
                    .clone()
                    .or_else(|| imdb.clone())
                    .or_else(|| tmdb.map(|id| format!("tmdb:{id}")));
                if let Some(mid) = meta_id {
                    if let Some(meta) = addons::buscar_meta(&obra.tipo_stremio, &mid) {
                        for v in meta.videos {
                            if v.episode > 0 {
                                episodios.push(vod::Episodio {
                                    temporada: v.season.max(1),
                                    numero: v.episode,
                                    versao: String::new(),
                                    urls: Vec::new(),
                                });
                            }
                        }
                    }
                }
                if episodios.is_empty() {
                    if let Some(tid) = tmdb {
                        let temps = addons::temporadas_por_tmdb(tid);
                        for temp in temps {
                            for ep in ficha::temporada(tid, temp) {
                                episodios.push(vod::Episodio {
                                    temporada: temp,
                                    numero: ep.numero,
                                    versao: String::new(),
                                    urls: Vec::new(),
                                });
                            }
                        }
                    }
                }
                episodios.sort_by_key(|e| (e.temporada, e.numero));
                episodios.dedup_by_key(|e| (e.temporada, e.numero));
                let _ = emissor.send(Recado::SerieAddonEpisodios(
                    obra.titulo,
                    tmdb,
                    imdb,
                    obra.addon_id,
                    episodios,
                ));
            });
            return;
        }
        self.abrir_seletor_addons(
            obra.titulo.clone(),
            obra.titulo,
            false,
            None,
            None,
            obra.tmdb_id,
            obra.imdb_id,
            obra.addon_id,
            Vec::new(),
        );
    }

    pub fn abrir_fontes_addons_da_ficha(&mut self) {
        if let Some(Destino::ObraAddon(obra)) = self.ficha_destino.clone() {
            self.fechar_ficha();
            self.assistir_obra_addon(obra);
            return;
        }
        let Some((titulo, serie)) = self.ficha_aberta.clone() else { return };
        let tmdb_id = self.id_tmdb_de(&titulo, serie);
        let obra = addons_tela::ObraAddon {
            titulo,
            detalhe: String::new(),
            serie,
            capa: self.ficha.as_ref().and_then(|f| f.capa.clone()),
            fundo: self.ficha.as_ref().and_then(|f| f.fundo.clone()),
            sinopse: self.ficha.as_ref().map(|f| f.sinopse.clone()).unwrap_or_default(),
            tmdb_id,
            imdb_id: None,
            addon_id: None,
            tipo_stremio: if serie { "series" } else { "movie" }.to_string(),
        };
        self.fechar_ficha();
        self.assistir_obra_addon(obra);
    }

    fn abrir_seletor_addons_episodio(
        &mut self,
        serie: &str,
        episodio: vod::Episodio,
        lista: Vec<vod::Episodio>,
    ) {
        let obra = self.obra_addon_conhecida(serie);
        let tmdb = obra
            .as_ref()
            .and_then(|o| o.tmdb_id)
            .or_else(|| self.id_tmdb_de(serie, true));
        let imdb = obra.as_ref().and_then(|o| o.imdb_id.clone());
        let extra = obra.as_ref().and_then(|o| o.addon_id.clone());
        let titulo_exibicao = format!("{} · T{} E{}", serie, episodio.temporada, episodio.numero);
        self.abrir_seletor_addons(
            titulo_exibicao,
            serie.to_string(),
            true,
            Some(episodio.temporada),
            Some(episodio.numero),
            tmdb,
            imdb,
            extra,
            lista,
        );
    }

    #[allow(clippy::too_many_arguments)]
    pub fn abrir_seletor_addons(
        &mut self,
        titulo_exibicao: String,
        serie_nome: String,
        serie: bool,
        temporada: Option<u32>,
        episodio: Option<u32>,
        tmdb_id: Option<u32>,
        imdb_id: Option<String>,
        extra_id: Option<String>,
        lista_episodios: Vec<vod::Episodio>,
    ) {
        self.id_seletor_addon = self.id_seletor_addon.wrapping_add(1);
        let id = self.id_seletor_addon;
        let ativo = addons::tem_ativo();
        self.seletor_addon = Some(addons_tela::SeletorStreams {
            titulo_exibicao,
            serie_nome,
            serie,
            temporada,
            episodio,
            tmdb_id,
            imdb_id: imdb_id.clone(),
            extra_id: extra_id.clone(),
            lista_episodios,
            carregando: ativo,
            resolvendo: false,
            streams: Vec::new(),
            erro: if ativo {
                None
            } else {
                Some("Nenhum addon ativo configurado. Abra 'Addons e Debrid' para instalar.".into())
            },
            aviso_sem_debrid: false,
        });
        if !ativo {
            return;
        }
        let emissor = self.emissor.clone();
        let tipo = if serie { "series" } else { "movie" };
        std::thread::spawn(move || {
            let streams = addons::buscar_streams(
                tipo,
                tmdb_id,
                imdb_id.as_deref(),
                extra_id.as_deref(),
                temporada,
                episodio,
            );
            let _ = emissor.send(Recado::StreamsAddon(id, streams));
        });
    }

    pub fn resolver_e_tocar_addon_stream(&mut self, stream: addons::AddonStream) {
        let Some(sel) = self.seletor_addon.as_mut() else { return };
        if stream.e_torrent() && !debrid::config().tem_ativo() && !motor_torrent::disponivel() {
            sel.erro = Some(debrid::AVISO_SEM_CHAVE.into());
            sel.aviso_sem_debrid = true;
            return;
        }
        sel.resolvendo = true;
        sel.erro = None;
        sel.aviso_sem_debrid = false;
        let id = self.id_seletor_addon;
        let emissor = self.emissor.clone();
        std::thread::spawn(move || {
            let res = debrid::resolver_stream(&stream);
            let _ = emissor.send(Recado::StreamResolvido {
                id,
                stream,
                resultado: res,
            });
        });
    }

    #[allow(clippy::too_many_arguments)]
    fn tocar_addon_stream_resolvido(
        &mut self,
        titulo_exibicao: String,
        serie_nome: String,
        serie: bool,
        temporada: Option<u32>,
        episodio: Option<u32>,
        tmdb_id: Option<u32>,
        imdb_id: Option<String>,
        extra_id: Option<String>,
        lista_episodios: Vec<vod::Episodio>,
        stream: addons::AddonStream,
        resolvido: debrid::StreamResolvido,
    ) {
        if !serie {
            self.fonte_preferida = None;
        }
        addons_tela::marcar_visto_por_addon(if serie { &serie_nome } else { &titulo_exibicao }, true);
        self.tocando_vod = None;
        self.tocar_vod_com_cabecalhos(
            titulo_exibicao.clone(),
            vec![resolvido.url],
            0,
            true,
            Some(resolvido.cabecalhos),
        );
        if let Some(t) = self.tocando_vod.as_mut() {
            t.binge_group = stream.behavior_hints.binge_group.clone();
            t.addon_id = if stream.addon_id.is_empty() {
                None
            } else {
                Some(stream.addon_id.clone())
            };
            t.addon_tmdb = tmdb_id;
            t.addon_imdb = imdb_id.clone();
            t.addon_extra_id = extra_id;
            if serie {
                t.episodio = Some(EpisodioTocando {
                    serie: serie_nome.clone(),
                    temporada: temporada.unwrap_or(1),
                    numero: episodio.unwrap_or(1),
                    versao: String::new(),
                    lista: lista_episodios,
                });
            }
        }
        self.pedir_legendas_addon(
            titulo_exibicao.clone(),
            serie,
            tmdb_id,
            imdb_id,
            temporada,
            episodio,
            &stream,
        );
        if serie {
            self.pedir_marcas(
                titulo_exibicao,
                tmdb_id,
                temporada.unwrap_or(1),
                episodio.unwrap_or(1),
            );
            self.pedir_logo(&serie_nome, true);
        } else {
            self.pedir_logo(&serie_nome, false);
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn pedir_legendas_addon(
        &self,
        titulo: String,
        serie: bool,
        tmdb_id: Option<u32>,
        imdb_id: Option<String>,
        temporada: Option<u32>,
        episodio: Option<u32>,
        stream: &addons::AddonStream,
    ) {
        let inline = stream.subtitles.clone();
        let vhash = stream.behavior_hints.video_hash.clone();
        let vsize = stream.behavior_hints.video_size;
        let fname = stream.behavior_hints.filename.clone();
        if tmdb_id.is_none() && imdb_id.is_none() && inline.is_empty() && !addons::tem_ativo() {
            return;
        }
        let emissor = self.emissor.clone();
        std::thread::spawn(move || {
            let mut base = match tmdb_id {
                Some(id) => legendas::buscar(id, serie, temporada.unwrap_or(0), episodio.unwrap_or(0)),
                None => Vec::new(),
            };
            let tipo = if serie { "series" } else { "movie" };
            let extras = if addons::tem_ativo() {
                addons::buscar_subtitles(
                    tipo,
                    tmdb_id,
                    imdb_id.as_deref(),
                    temporada,
                    episodio,
                    vhash.as_deref(),
                    vsize,
                    fname.as_deref(),
                )
            } else {
                Vec::new()
            };
            base = legendas::mesclar_com_addons(base, &inline, &extras);
            if !base.is_empty() {
                let _ = emissor.send(Recado::Legendas(titulo, base));
            }
        });
    }

    /// Fecha a ficha e solta as imagens grandes dela: o fundo tem 1280 pixels
    /// e ficaria na memória de vídeo para sempre a cada ficha aberta.
    pub fn fechar_ficha(&mut self) {
        self.ficha_aberta = None;
        self.ficha_ator = None;
        self.perfil = None;
        self.filmografia.clear();
        self.sugestoes.clear();
        self.logos.retain(|chave, _| !chave.starts_with("1280|") && !chave.starts_with("632|"));
    }

    /// Favorito pelo nome ou, se o nome mudou nas fontes, pelo id do TMDB.
    pub fn eh_favorito_vod(&self, titulo: &str, serie: bool) -> bool {
        if self.favoritos_vod.iter().any(|f| f == titulo) {
            return true;
        }
        let Some(id) = self.generos.id(titulo, serie) else { return false };
        self.favoritos_ids.iter().any(|l| {
            l.split_once('\t').and_then(|(_, i)| i.parse::<u32>().ok()) == Some(id)
        })
    }

    /// Acha no acervo de hoje um título guardado antes (favorito, "continuar"):
    /// o nome exato, o nome sem acento/caixa/pontuação/ano, ou o id do TMDB.
    pub fn achar_no_acervo(&self, nome: &str) -> Option<&vod::Achado> {
        if let Some(a) = self.acervo.iter().find(|a| a.titulo == nome) {
            return Some(a);
        }
        let k = catalogo::chave_de_ordem(&generos::sem_ano(nome));
        if !k.is_empty() {
            if let Some(a) = self.acervo.iter().find(|a| catalogo::chave_de_ordem(&generos::sem_ano(&a.titulo)) == k) {
                return Some(a);
            }
        }
        [false, true].into_iter().find_map(|serie| {
            let id = self.generos.id(nome, serie)?;
            self.acervo.iter().find(|a| a.serie == serie && self.generos.id(&a.titulo, serie) == Some(id))
        })
    }

    pub fn favoritar_vod(&mut self, titulo: String) {
        let removido = if let Some(pos) = self.favoritos_vod.iter().position(|f| *f == titulo) {
            self.favoritos_vod.remove(pos);
            self.favoritos_ids.retain(|l| l.split('\t').next() != Some(titulo.as_str()));
            true
        } else {
            self.favoritos_vod.push(titulo.clone());
            let serie = self.acervo.iter().find(|a| a.titulo == titulo).is_some_and(|a| a.serie);
            if let Some(id) = self.generos.id(&titulo, serie) {
                self.favoritos_ids.push(format!("{titulo}\t{id}"));
            }
            false
        };
        gravar_lista("favoritos-vod-ids.txt", &self.favoritos_ids);
        let a = self.acervo.iter().find(|a| a.titulo == titulo);
        let tipo = if a.is_some_and(|a| a.serie) { "s" } else { "f" };
        let ano = a.map(|a| a.ano.clone()).unwrap_or_default();
        remocoes::anotar_favorito(tipo, &titulo, &ano, removido);
        gravar_lista("favoritos-vod.txt", &self.favoritos_vod);
        self.mandar_dados();
    }

    /// A capa do título: devolve o que já se sabe e manda procurar o resto.
    /// A capa de um título.
    ///
    /// O endereço vem da ficha publicada, resolvida pelo id do TMDB — não mais
    /// de uma busca por nome feita aqui, que era lenta e trocava filmes de nome
    /// igual. Quem não tem ficha fica sem capa, e a tela põe uma marca no
    /// lugar.
    pub fn capa(&mut self, titulo: &str, serie: bool) -> Option<egui::TextureHandle> {
        let endereco = self.endereco_da_capa(titulo, serie)?;
        // 342 pixels, o tamanho que o arquivo de fichas publica: a capa era
        // reduzida a 96, o tamanho das logos de canal, e ficava borrada num
        // cartão de 150x225 — pior ainda em tela com escala de 150%.
        self.imagem(&endereco, 342)
    }

    /// A ficha publicada primeiro; sem ela, a capa que veio com a fileira de
    /// destaque (animes e doramas quase nunca têm ficha).
    pub fn endereco_da_capa(&self, titulo: &str, serie: bool) -> Option<String> {
        match self.generos.capa(titulo, serie) {
            Some(url) => Some(url.to_string()),
            None => self
                .filas
                .iter()
                .flat_map(|f| &f.itens)
                .find(|i| i.titulo == titulo && i.serie() == serie && !i.capa.is_empty())
                .map(|i| i.capa.clone()),
        }
    }

    /// O quadro de "tocando agora" do Windows: canal com a logo e o programa
    /// do guia, filme e série com a capa. Os botões dele só pausam filme e
    /// série — o `alternar_pausa` já recusa pausar o ao vivo.
    fn cuidar_da_midia(&mut self) {
        for botao in self.midia.botoes() {
            let querer_pausa = botao == midia::Botao::Pausar;
            if self.tocando_vod.is_some() && self.pausado != querer_pausa {
                self.alternar_pausa();
            }
        }
        let canal = self.tocando.as_ref().and_then(|t| self.canais.get(t.canal));
        let titulo = match (self.tocando_vod.as_ref(), canal, self.radio.as_ref()) {
            (Some(t), _, _) => Some(t.titulo.as_str()),
            (None, Some(c), _) => Some(c.nome.as_str()),
            (None, None, Some(r)) => Some(r.nome.as_str()),
            _ => None,
        };
        // A ficha da série, no episódio; a do filme, no filme.
        let obra = self.tocando_vod.as_ref().map(|t| match t.episodio.as_ref() {
            Some(e) => (e.serie.as_str(), true),
            None => (t.titulo.as_str(), false),
        });
        let logo = obra.and_then(|(nome, serie)| ficha::logo(nome, serie));
        if self.midia.em_dia(titulo, logo.as_deref(), self.pausado) {
            return;
        }
        let no_ar = match (self.tocando_vod.as_ref(), canal) {
            (Some(t), _) => {
                let imagem = logo.or_else(|| obra.and_then(|(nome, serie)| self.endereco_da_capa(nome, serie)));
                Some(midia::NoAr { titulo: t.titulo.clone(), subtitulo: "Saimo TV".into(), imagem, ao_vivo: false })
            }
            (None, Some(c)) => Some(midia::NoAr {
                titulo: c.nome.clone(),
                subtitulo: epg::agora_e_depois(&c.nome).map(|(p, _)| p.titulo).unwrap_or_else(|| "Saimo TV".into()),
                imagem: c.logo.clone(),
                ao_vivo: true,
            }),
            _ => self.radio.as_ref().map(|r| midia::NoAr {
                titulo: r.nome.clone(),
                subtitulo: "Rádio ao vivo".into(),
                imagem: r.logo.clone(),
                ao_vivo: true,
            }),
        };
        self.midia.mostrar(no_ar, self.pausado);
    }

    /// Busca a ficha do que começou a tocar, só pela logo do quadro de
    /// "tocando agora"; até ela chegar (ou sem ela), vai a capa.
    fn pedir_logo(&self, titulo: &str, serie: bool) {
        if ficha::conhecida(titulo, serie).is_some() {
            return;
        }
        let Some(id) = self.id_tmdb_de(titulo, serie) else { return };
        let titulo = titulo.to_string();
        std::thread::spawn(move || {
            ficha::baixar(&titulo, serie, id);
        });
    }

    fn proxima_fonte_vod(&mut self, motivo: &str) {
        let Some(t) = self.tocando_vod.as_ref() else { return };
        let (titulo, fonte, urls) = (t.titulo.clone(), t.fonte, t.urls.clone());
        telemetria::falhou("vod", &titulo, urls.get(fonte).map(String::as_str).unwrap_or(""), fonte + 1, motivo);
        if fonte + 1 >= urls.len() {
            telemetria::caiu("vod", &titulo, urls.len());
            telemetria::parou();
            self.aviso = Some((format!("{titulo}: nenhuma das {} fontes abriu", urls.len()), Instant::now()));
            self.tocando_vod = None;
            if let Some(mpv) = self.mpv.as_ref() {
                mpv.parar();
            }
            return;
        }
        self.aviso = Some((format!("{titulo}: trocando para a fonte {}", fonte + 2), Instant::now()));
        self.tocar_vod(titulo, urls, fonte + 1, false);
    }

    pub fn tocar(&mut self, canal: usize, fonte: usize, nova: bool) {
        self.novelinha_tocando = None;
        self.radio = None;
        self.fonte_preferida = None;
        let Some(mpv) = self.mpv.as_ref() else { return };
        let Some(c) = self.canais.get(canal) else { return };
        // Sintonia nova começa pela fonte que tocou da última vez.
        let fonte = if nova && fonte == 0 {
            let urls: Vec<&str> = c.fontes.iter().map(|f| f.url.as_str()).collect();
            fonte_preferida::do_canal(&c.nome, &urls).unwrap_or(0)
        } else {
            fonte
        };
        let Some(f) = c.fontes.get(fonte) else {
            telemetria::caiu("live", &c.nome, c.fontes.len());
            self.aviso = Some((format!("{}: nenhuma fonte abriu", c.nome), Instant::now()));
            self.tocando = None;
            return;
        };
        // Canal de addon: o vídeo é pedido ao addon agora (o link vence rápido).
        let mut f = f.clone();
        if addons_canais::eh_canal(&f.url) {
            match addons_canais::resolvidas(&f.url) {
                Some(prontas) => match prontas.into_iter().next() {
                    Some(v) => f = v,
                    None => {
                        self.aviso = Some((format!("{}: o addon não tem vídeo agora", c.nome), Instant::now()));
                        self.tocando = None;
                        return;
                    }
                },
                None => {
                    let url = f.url.clone();
                    self.aviso = Some((format!("{}: carregando…", c.nome), Instant::now()));
                    self.addon_pendente = Some((url.clone(), canal, fonte, nova));
                    let emissor = self.emissor.clone();
                    std::thread::spawn(move || {
                        addons_canais::resolver(&url);
                        let _ = emissor.send(Recado::CanalDeAddonPronto(url));
                    });
                    return;
                }
            }
        }
        let f = &f;
        mpv.tocar_ao_vivo(&f.url, f.referer.as_deref(), f.agente.as_deref());
        mpv.pausa(false);
        self.pausado = false;
        telemetria::comecou("live", &c.nome, &f.url, fonte + 1, nova);
        self.tocando = Some(Tocando { canal, fonte, desde: Instant::now(), confirmado: false, falhas: 0, volta: 0 });
        self.letreiro_ate = Instant::now() + SUMIR_LETREIRO;
    }

    fn proxima_fonte(&mut self, motivo: &str) {
        let Some(t) = self.tocando.as_ref() else { return };
        // Só conta como "vinha tocando" depois de um minuto: lista que toca uns
        // segundos e acaba (aviso de manutenção) não merece ser reaberta.
        let confirmado = t.confirmado && t.desde.elapsed() > Duration::from_secs(60);
        let (canal, fonte, falhas, volta) = (t.canal, t.fonte, t.falhas, t.volta);
        let (nome, url, total) = {
            let Some(c) = self.canais.get(canal) else { return };
            (c.nome.clone(), c.fontes.get(fonte).map(|f| f.url.clone()).unwrap_or_default(), c.fontes.len())
        };
        telemetria::falhou("live", &nome, &url, fonte + 1, motivo);
        // A fonte vinha tocando e caiu: é reaberta (um tropeço da rede não é
        // motivo para trocar); se nem reabrir, aí sim desce para a seguinte.
        if confirmado {
            self.aviso = Some((format!("{nome}: reconectando…"), Instant::now()));
            self.tocar(canal, fonte, false);
            return;
        }
        let falhas = falhas + 1;
        if falhas >= total && volta == 0 {
            // Todas falharam uma vez: mais uma volta, que a rede pode ter
            // piscado, antes de desistir.
            self.aviso = Some((format!("{nome}: tentando as fontes de novo…"), Instant::now()));
            self.tocar(canal, (fonte + 1) % total, false);
            if let Some(t) = self.tocando.as_mut() {
                t.volta = 1;
            }
            return;
        }
        if falhas >= total {
            telemetria::caiu("live", &nome, total);
            telemetria::parou();
            self.aviso = Some((format!("{nome}: nenhuma das {total} fontes abriu"), Instant::now()));
            self.tocando = None;
            if let Some(mpv) = self.mpv.as_ref() {
                mpv.parar();
            }
            return;
        }
        let proxima = (fonte + 1) % total;
        self.aviso = Some((format!("{nome}: trocando para a fonte {}", proxima + 1), Instant::now()));
        self.tocar(canal, proxima, false);
        if let Some(t) = self.tocando.as_mut() {
            t.falhas = falhas;
            t.volta = volta;
        }
    }

    fn cuidar_do_mpv(&mut self, ctx: &egui::Context) {
        let avisos: Vec<mpv::Aviso> = self.mpv.as_ref().map(|m| m.avisos().collect()).unwrap_or_default();
        for aviso in avisos {
            if let Some(r) = self.radio.as_mut() {
                match aviso {
                    mpv::Aviso::Tocando => r.confirmado = true,
                    mpv::Aviso::Falhou | mpv::Aviso::Fim => {
                        self.aviso = Some((format!("{}: a rádio está fora do ar", r.nome), Instant::now()));
                        self.radio = None;
                    }
                }
                continue;
            }
            if self.tocando_vod.is_some() {
                match aviso {
                    mpv::Aviso::Tocando => {
                        if let Some(t) = self.tocando_vod.as_mut() {
                            if !t.confirmado {
                                t.confirmado = true;
                                let (titulo, fonte, ms) =
                                    (t.titulo.clone(), t.fonte, t.desde.elapsed().as_millis());
                                let url = t.urls.get(fonte).cloned().unwrap_or_default();
                                telemetria::tocou("vod", &titulo, &url, fonte + 1, ms);
                                self.retomar();
                                progresso::comecou(&titulo);
                            }
                        }
                    }
                    mpv::Aviso::Falhou => self.proxima_fonte_vod("mpv: erro na fonte"),
                    // Filme que termina é fim mesmo; canal que termina é fonte caindo.
                    mpv::Aviso::Fim => {
                        let (acabou, visto) = self
                            .tocando_vod
                            .as_ref()
                            .map(|t| (t.confirmado, t.visto))
                            .unwrap_or((false, (0.0, 0.0)));
                        // "Terminar" nos primeiros segundos é fonte quebrada, não
                        // fim de filme: tenta a próxima em vez de fechar.
                        let cedo = visto.0 < 30.0 || (visto.1 > 0.0 && visto.1 < 120.0);
                        if acabou && cedo {
                            self.proxima_fonte_vod(&format!("terminou em {} s", visto.0 as u64));
                        } else if acabou && self.tocar_proximo() {
                            // Série: o episódio seguinte já está a caminho.
                        } else if acabou {
                            // Chegou ao fim: nada a retomar da próxima vez.
                            if let Some(filme) = self.tocando_vod.as_ref() {
                                progresso::esquecer(&filme.titulo);
                                progresso::finalizar_serie(&filme.titulo);
                            }
                            telemetria::parou();
                            self.tocando_vod = None;
                            self.lista_aberta = true;
                        } else {
                            self.proxima_fonte_vod("a fonte não abriu");
                        }
                    }
                }
                continue;
            }
            if aviso == mpv::Aviso::Tocando {
                static LOGADO: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
                if !LOGADO.swap(true, std::sync::atomic::Ordering::Relaxed) {
                    if let Some(mpv) = self.mpv.as_ref() {
                        diagnostico::etapa(&format!(
                            "mpv tocando; decodificação em uso: {}",
                            mpv.ler("hwdec-current").unwrap_or_else(|| "?".into())
                        ));
                    }
                }
            }
            match aviso {
                mpv::Aviso::Tocando => {
                    if let Some(t) = self.tocando.as_mut() {
                        if !t.confirmado {
                            t.confirmado = true;
                            let ms = t.desde.elapsed().as_millis();
                            let (canal, fonte) = (t.canal, t.fonte);
                            self.retomou_canal = true;
                            if let Some(c) = self.canais.get(canal) {
                                gravar_lista("ultimo-canal.txt", std::slice::from_ref(&c.nome));
                                let url = c.fontes.get(fonte).map(|f| f.url.clone()).unwrap_or_default();
                                fonte_preferida::lembrar_do_canal(&c.nome, &url);
                                telemetria::tocou("live", &c.nome, &url, fonte + 1, ms);
                            }
                        }
                    }
                }
                mpv::Aviso::Falhou => self.proxima_fonte("mpv: erro na fonte"),
                mpv::Aviso::Fim => self.proxima_fonte("a transmissão terminou"),
            }
        }
        // Fonte que nunca abre não manda erro nenhum: o relógio é quem decide.
        let estourou = self
            .tocando
            .as_ref()
            .map(|t| !t.confirmado && t.desde.elapsed() > ESPERA_DA_FONTE)
            .unwrap_or(false);
        if estourou {
            self.proxima_fonte("a fonte não abriu em 14 s");
        }
        let estourou_vod = self
            .tocando_vod
            .as_ref()
            .map(|t| !t.confirmado && t.desde.elapsed() > ESPERA_DA_FONTE)
            .unwrap_or(false);
        if estourou_vod {
            self.proxima_fonte_vod("a fonte não abriu em 14 s");
        }
        if self.radio.as_ref().is_some_and(|r| !r.confirmado && r.desde.elapsed() > ESPERA_DA_FONTE) {
            let nome = self.radio.as_ref().map(|r| r.nome.clone()).unwrap_or_default();
            self.aviso = Some((format!("{nome}: a rádio não abriu"), Instant::now()));
            self.parar_radio();
        }
        self.cuidar_da_outra_tela();
        let outra_no_ar = self.outra_tela.as_ref().is_some_and(|o| o.tocando.is_some());
        if self.tocando.is_some() || self.tocando_vod.is_some() || outra_no_ar || self.radio.is_some() {
            ctx.request_repaint_after(Duration::from_millis(16));
        }
        self.acompanhar_vod();
        self.contar_video();
        self.guardar_progresso(false);
        self.tocar_continuacao();
    }

    /// O monitor só conta o tempo com o vídeo andando de verdade.
    fn contar_video(&mut self) {
        let rodando = self.tocando.as_ref().map(|t| t.confirmado).unwrap_or(false)
            || self.tocando_vod.as_ref().map(|t| t.confirmado).unwrap_or(false);
        let (carregando, qualidade) = match (rodando, self.mpv.as_ref()) {
            (true, Some(mpv)) => {
                let pulando = mpv.ler("seeking").as_deref() == Some("yes");
                if pulando {
                    self.ultimo_pulo = Some(Instant::now());
                }
                let carregando = pulando || mpv.ler("paused-for-cache").as_deref() == Some("yes");
                // A altura só muda quando troca a variante: não precisa ler todo quadro.
                let qualidade = if self.quadro.is_multiple_of(120) {
                    let altura = mpv.ler("height").and_then(|h| h.parse::<u32>().ok()).filter(|h| *h > 0);
                    if let Some(h) = altura {
                        if h != self.altura_do_video {
                            self.altura_do_video = h;
                            Self::deband_pela_altura(mpv, self.upscaling, h);
                        }
                    }
                    altura.map(|h| format!("{h}p"))
                } else {
                    None
                };
                (carregando, qualidade)
            }
            _ => (false, None),
        };
        self.quadro = self.quadro.wrapping_add(1);
        // Carregar logo depois de pular para outro ponto do filme é normal, não travamento.
        let pulou = self.ultimo_pulo.map(|t| t.elapsed() < Duration::from_secs(3)).unwrap_or(false);
        telemetria::video(rodando, self.pausado, carregando, pulou, qualidade);
        if !self.busca.trim().is_empty() {
            telemetria::busca(0, &self.busca, !self.visiveis().is_empty());
        }
    }

    fn cuidar_dos_recados(&mut self, ctx: &egui::Context) {
        let focada = ctx.input(|i| i.viewport().focused.unwrap_or(true));
        if self.conta.janela_em_foco && !focada {
            // Foi para outro programa: o que mudou (ex.: o ponto do filme) vai já.
            self.enviar_conta_se_mudou();
        }
        self.conta.janela_em_foco = focada;
        self.passo_da_conta();
        let mut chegou_algo = false;
        while let Ok(recado) = self.recados.try_recv() {
            chegou_algo = true;
            if !matches!(recado, Recado::Logo(..) | Recado::LogoEsquecido(_) | Recado::FichaDoDestaque | Recado::Temporada) {
                self.versao_dados = self.versao_dados.wrapping_add(1);
            }
            match recado {
                Recado::LogoEsquecido(chave) => {
                    if matches!(self.logos.get(&chave), Some(None)) {
                        self.logos.remove(&chave);
                    }
                }
                Recado::Catalogo(lista) => self.trocar_lista(lista, false),
                Recado::Restritos(lista) => self.trocar_lista(lista, true),
                Recado::ListasTestadas(resultado) => self.listas_testadas(resultado),
                Recado::MinhasListas { id, erro, silencioso } => self.minhas_prontas(id, erro, silencioso),
                Recado::Eventos(lidos) => {
                    self.buscando_eventos = false;
                    self.eventos_carregados = true;
                    // Falha de rede não apaga a agenda que já estava na tela.
                    self.eventos_erro = lidos.is_none();
                    if let Some(jogos) = lidos {
                        self.eventos = jogos;
                    }
                }
                Recado::Logo(url, imagem) => {
                    let textura = ctx.load_texture(&url, imagem, egui::TextureOptions::LINEAR);
                    if url.starts_with("342|") {
                        self.ordem_das_capas.push_back(url.clone());
                        // Cada capa em 342 pixels ocupa uns 700 KB. Rolando o
                        // acervo inteiro isso cresceria sem fim; as mais
                        // antigas saem e voltam da rede se aparecerem de novo.
                        while self.ordem_das_capas.len() > MAXIMO_DE_CAPAS {
                            if let Some(velha) = self.ordem_das_capas.pop_front() {
                                self.logos.remove(&velha);
                            }
                        }
                    }
                    self.logos.insert(url, Some(textura));
                }
                Recado::Atualizacao(v) => self.nova_versao = Some(v),
                Recado::SemAtualizacao => {
                    self.aviso = Some((format!("Você já está na versão mais nova ({VERSAO})"), Instant::now()));
                }
                Recado::Guia | Recado::FichaDoDestaque | Recado::Temporada => {}
                Recado::Radios(lista) => {
                    self.buscando_radios = false;
                    self.radios = lista;
                }
                Recado::Gavetas(lista) => self.gavetas = lista,
                Recado::Acervo(lista) => self.acervo = lista,
                Recado::FontesDesativadas => {
                    self.reordenar();
                    self.pedir_guia();
                }
                Recado::Ficha(titulo, serie, achada) => {
                    // A janela pode ter sido fechada, ou trocada de título,
                    // enquanto o pedido corria: só vale a resposta do aberto.
                    if self.ficha_aberta.as_ref() == Some(&(titulo, serie)) {
                        self.ficha = achada;
                        self.ficha_carregando = false;
                    }
                }
                Recado::Filmografia(ator, creditos) => {
                    if self.ficha_ator.as_ref().map(|(id, _)| *id) == Some(ator) {
                        self.filmografia = ficha::no_acervo(&creditos, &self.generos, &self.acervo);
                        self.filmografia_carregando = false;
                    }
                }
                Recado::Sugestoes(titulo, serie, creditos) => {
                    // Só vale para a ficha que continua aberta.
                    if self.ficha_aberta.as_ref() == Some(&(titulo, serie)) {
                        self.sugestoes = ficha::no_acervo(&creditos, &self.generos, &self.acervo);
                        self.sugestoes.truncate(20);
                    }
                }
                Recado::Legendas(titulo, lista) => {
                    let idioma = legendas::idioma_guardado();
                    let automatica = lista.iter().find(|o| o.idioma == idioma).cloned();
                    if let Some(t) = self.tocando_vod.as_mut().filter(|t| t.titulo == titulo) {
                        t.legendas = lista;
                        if !idioma.is_empty() && t.legenda_escolhida.is_none() {
                            if let Some(o) = automatica {
                                self.escolher_legenda(o);
                            }
                        }
                    }
                }
                Recado::LegendaPronta(titulo, opcao, caminho) => {
                    if let (Some(t), Some(mpv)) = (
                        self.tocando_vod.as_mut().filter(|t| t.titulo == titulo),
                        self.mpv.as_ref(),
                    ) {
                        match caminho {
                            Some(c) => {
                                let c = c.to_string_lossy().to_string();
                                mpv.legenda_externa(&c, &opcao.rotulo, opcao.idioma.get(..2).unwrap_or(&opcao.idioma));
                                mpv.atraso_da_legenda(0.0);
                                legendas::guardar_idioma(&opcao.idioma);
                                t.legenda_escolhida = Some((opcao, c));
                                t.legenda_atraso = 0.0;
                                t.legenda_aviso = None;
                            }
                            None => {
                                t.legenda_aviso = Some("Não foi possível baixar esta legenda. Tente outra versão.".to_string());
                            }
                        }
                    }
                }
                Recado::Marcas(titulo, marcas) => {
                    if let Some(t) = self.tocando_vod.as_mut().filter(|t| t.titulo == titulo) {
                        t.marcas = Some(marcas);
                    }
                }
                Recado::Perfil(ator, perfil) => {
                    if self.ficha_ator.as_ref().map(|(id, _)| *id) == Some(ator) {
                        self.perfil = perfil;
                    }
                }
                Recado::Filmes(letra, lista) => {
                    if letra == self.letra {
                        self.filmes = lista;
                        self.carregando_vod = false;
                        self.abrir_o_que_esperava();
                    }
                }
                Recado::Series(letra, lista) => {
                    if letra == self.letra && matches!(self.aba, Aba::Animes | Aba::Doramas) {
                        // A letra chegou com uma coleção na tela: fica para a volta.
                        self.series_da_letra = Some(lista);
                    } else if letra == self.letra {
                        self.series = lista;
                        self.carregando_vod = false;
                        self.abrir_o_que_esperava();
                    }
                }
                Recado::Info(info) => {
                    self.info = info;
                }
                Recado::Generos(lidos) => {
                    self.generos = lidos;
                }
                Recado::Categorias(lidas) => {
                    self.categorias = lidas;
                    self.versao_dados = self.versao_dados.wrapping_add(1);
                }
                Recado::Colecoes(lidas) => {
                    self.franquias = lidas;
                    self.versao_dados = self.versao_dados.wrapping_add(1);
                }
                Recado::Novelinhas(lidas) => {
                    self.novelinhas = lidas;
                    self.versao_dados = self.versao_dados.wrapping_add(1);
                }
                Recado::Destaques(lista) => {
                    self.filas = lista;
                    self.carregando_filas = false;
                    if self.aba == Aba::Inicio {
                        self.carregando_vod = false;
                    }
                }
                Recado::Colecao(aba, lista) => {
                    // Lista vazia é falha de rede: não fica guardada.
                    if !lista.is_empty() {
                        self.colecoes.insert(aba as u8, lista.clone());
                    }
                    if self.aba == aba {
                        self.mostrar_colecao(lista);
                    }
                }
                Recado::Episodios(serie, lista) => {
                    if self.serie_aberta.as_ref().map(|s| s.titulo == serie).unwrap_or(false) {
                        self.episodios = lista;
                        self.carregando_vod = false;
                    }
                }
                Recado::CanaisDeAddon(l) => {
                    self.do_addon = l;
                    self.reordenar();
                }
                Recado::CanalDeAddonPronto(url) => {
                    if let Some((u, canal, fonte, nova)) = self.addon_pendente.take() {
                        if u == url {
                            self.tocar(canal, fonte, nova);
                        } else {
                            self.addon_pendente = Some((u, canal, fonte, nova));
                        }
                    }
                }
                Recado::AddonAdicionado(res) => {
                    if let Some(d) = self.addons_dialogo.as_mut() {
                        d.adicionando = false;
                        match &res {
                            Ok(a) => {
                                d.url_nova.clear();
                                d.status = Some((true, format!("Addon '{}' instalado.", a.manifest.name)));
                            }
                            Err(e) => {
                                d.status = Some((false, e.clone()));
                            }
                        }
                    }
                    if res.is_ok() {
                        self.atualizar_descoberta_addons();
                        self.mandar_dados();
                    }
                }
                Recado::DescobertaAddons(filas) => {
                    self.descoberta_addons = filas;
                    self.carregando_vod = false;
                }
                Recado::DlnaTvs(tvs) => self.dlna_tvs = Some(tvs),
                Recado::ObrasDaOrigem(id, obras) => {
                    if self.filtro_origem.as_deref() == Some(id.as_str()) {
                        self.obras_da_origem = obras;
                    }
                }
                Recado::DlnaTocou(tv, aviso) => {
                    if tv.is_some() {
                        self.dlna_conectado = tv;
                    }
                    self.dlna_aviso = Some(aviso);
                }
                Recado::BuscaPessoas(consulta, pessoas) => {
                    if consulta == self.busca_vod.trim() {
                        // O cruzamento com o acervo é feito ao montar a página:
                        // as fichas (ids do TMDB) podem chegar depois.
                        self.busca_pessoas = pessoas;
                        self.busca_pessoas_termo = consulta;
                    }
                }
                Recado::BuscaAddons(consulta, itens) => {
                    if consulta == self.busca_vod.trim() {
                        self.busca_addons_resultados = itens;
                        self.busca_addons_carregando = false;
                    }
                }
                Recado::SerieAddonEpisodios(serie, tmdb, imdb, extra_id, lista) => {
                    if let Some(o) = self.obras_addons_cache.get_mut(&serie) {
                        if tmdb.is_some() {
                            o.tmdb_id = tmdb;
                        }
                        if imdb.is_some() {
                            o.imdb_id = imdb;
                        }
                        if extra_id.is_some() {
                            o.addon_id = extra_id;
                        }
                        addons_tela::salvar_obras_salvas(&self.obras_addons_cache);
                    }
                    if let Some(s) = self.serie_aberta.as_mut().filter(|s| s.titulo == serie) {
                        s.episodios = lista.len();
                        self.episodios = lista;
                        self.carregando_vod = false;
                    }
                }
                Recado::StreamsAddon(id, streams) => {
                    if id == self.id_seletor_addon {
                        if let Some(sel) = self.seletor_addon.as_mut() {
                            sel.carregando = false;
                            if streams.is_empty() {
                                sel.erro = Some("Nenhuma fonte retornada pelos addons ativos.".into());
                            }
                            sel.streams = streams;
                        }
                    }
                }
                Recado::StreamResolvido { id, stream, resultado } => {
                    if id == self.id_seletor_addon {
                        match resultado {
                            Ok(resolvido) => {
                                if let Some(sel) = self.seletor_addon.take() {
                                    self.tocar_addon_stream_resolvido(
                                        sel.titulo_exibicao,
                                        sel.serie_nome,
                                        sel.serie,
                                        sel.temporada,
                                        sel.episodio,
                                        sel.tmdb_id,
                                        sel.imdb_id,
                                        sel.extra_id,
                                        sel.lista_episodios,
                                        stream,
                                        resolvido,
                                    );
                                }
                            }
                            Err(err) => {
                                let sem_debrid = err == debrid::AVISO_SEM_CHAVE;
                                if let Some(sel) = self.seletor_addon.as_mut() {
                                    sel.resolvendo = false;
                                    sel.erro = Some(err);
                                    sel.aviso_sem_debrid = sem_debrid;
                                }
                            }
                        }
                    }
                }
                Recado::ProximoEpisodioAddon {
                    serie,
                    episodio,
                    lista,
                    tmdb,
                    imdb,
                    extra_id,
                    stream_resolvido,
                    todas,
                } => {
                    self.proximo_addon_em_curso = false;
                    let titulo_exibicao = format!("{} · T{} E{}", serie, episodio.temporada, episodio.numero);
                    if let Some((stream, resolvido)) = stream_resolvido {
                        self.tocar_addon_stream_resolvido(
                            titulo_exibicao,
                            serie,
                            true,
                            Some(episodio.temporada),
                            Some(episodio.numero),
                            tmdb,
                            imdb,
                            extra_id,
                            lista,
                            stream,
                            resolvido,
                        );
                    } else {
                        self.id_seletor_addon = self.id_seletor_addon.wrapping_add(1);
                        self.seletor_addon = Some(addons_tela::SeletorStreams {
                            titulo_exibicao,
                            serie_nome: serie,
                            serie: true,
                            temporada: Some(episodio.temporada),
                            episodio: Some(episodio.numero),
                            tmdb_id: tmdb,
                            imdb_id: imdb,
                            extra_id,
                            lista_episodios: lista,
                            carregando: false,
                            resolvendo: false,
                            erro: if todas.is_empty() {
                                Some("Nenhuma fonte encontrada para o próximo episódio.".into())
                            } else {
                                None
                            },
                            streams: todas,
                            aviso_sem_debrid: false,
                        });
                    }
                }
            }
        }
        // Sem isto, a lista só redesenharia no próximo movimento do mouse — e a
        // capa que acabou de chegar ficaria invisível até lá.
        if chegou_algo || !self.pedidos_de_logo.is_empty() {
            ctx.request_repaint_after(Duration::from_millis(200));
        }
        if self.ultima_checagem.elapsed() > Duration::from_secs(3600) {
            self.ultima_checagem = Instant::now();
            let emissor = self.emissor.clone();
            std::thread::spawn(move || {
                if let Some(v) = atualizacao::procurar() {
                    let _ = emissor.send(Recado::Atualizacao(v));
                }
            });
        }
        telemetria::no_relogio();
    }


    /// Uma imagem da rede, reduzida para caber em `lado` pixels.
    ///
    /// O carregador era só para logo de canal, e reduzia tudo a 96 pixels —
    /// uma capa grande na ficha ficaria borrada. O tamanho entra na chave, então
    /// a mesma capa pode existir pequena na grade e grande na ficha.
    pub fn imagem(&mut self, url: &str, lado: u32) -> Option<egui::TextureHandle> {
        let chave = if lado == 96 { url.to_string() } else { format!("{lado}|{url}") };
        if let Some(guardado) = self.logos.get(&chave) {
            return guardado.clone();
        }
        self.logos.insert(chave.clone(), None);
        self.pedidos_de_logo.push((chave, url.to_string(), lado));
        None
    }

    fn baixar_logos_pendentes(&mut self) {
        let novos = std::mem::take(&mut self.pedidos_de_logo);
        if novos.is_empty() {
            return;
        }
        let mut pedidos = self.fila_de_imagens.pedidos.lock().unwrap();
        pedidos.extend(novos);
        while pedidos.len() > MAXIMO_NA_FILA_DE_IMAGENS {
            if let Some((chave, _, _)) = pedidos.pop_front() {
                let _ = self.emissor.send(Recado::LogoEsquecido(chave));
            }
        }
        drop(pedidos);
        self.fila_de_imagens.chegou.notify_all();
    }

    /// Sobe os baixadores de imagem, que vivem enquanto o programa viver.
    fn ligar_baixadores_de_imagem(&self, ctx: &egui::Context) {
        for _ in 0..BAIXADORES_DE_IMAGEM {
            let fila = self.fila_de_imagens.clone();
            let emissor = self.emissor.clone();
            let ctx = ctx.clone();
            std::thread::spawn(move || loop {
                let (chave, url, lado) = {
                    let mut pedidos = fila.pedidos.lock().unwrap();
                    loop {
                        // A mais nova primeiro: é a que está na tela agora.
                        if let Some(pedido) = pedidos.pop_back() {
                            break pedido;
                        }
                        pedidos = fila.chegou.wait(pedidos).unwrap();
                    }
                };
                let cores = rede::bytes(&url, 8 * 1024 * 1024)
                    .and_then(|bytes| image::load_from_memory(&bytes).ok())
                    .map(|imagem| {
                        let imagem = imagem.thumbnail(lado, lado).to_rgba8();
                        let tamanho = [imagem.width() as usize, imagem.height() as usize];
                        egui::ColorImage::from_rgba_unmultiplied(tamanho, imagem.as_raw())
                    });
                // A que não veio fica sem imagem, como antes: pedir de novo a
                // cada quadro só martelaria um endereço quebrado.
                let Some(cores) = cores else { continue };
                if emissor.send(Recado::Logo(chave, cores)).is_err() {
                    return;
                }
                ctx.request_repaint();
            });
        }
    }

    fn teclado(&mut self, ctx: &egui::Context) {
        let (eventos, texto_digitado, mouse) = ctx.input(|i| {
            (
                i.events.clone(),
                i.events
                    .iter()
                    .filter_map(|e| match e {
                        egui::Event::Text(t) => Some(t.clone()),
                        _ => None,
                    })
                    .collect::<String>(),
                i.pointer.hover_pos(),
            )
        });
        // Mexer o mouse traz os controles de volta, como no Mac.
        if mouse.is_some() && mouse != self.ultimo_mouse {
            self.ultimo_mouse = mouse;
            self.mostrar_controles();
        }
        // Só campo de texto conta como escrevendo: um botão em foco (setas do
        // controle do celular em Ajustes) não pode perder o foco na seta.
        let escrevendo = ctx.text_edit_focused();

        // Número de canal, e o código que revela a lista restrita.
        if !escrevendo && self.aba == Aba::Canais {
            for c in texto_digitado.chars().filter(|c| c.is_ascii_digit()) {
                self.digito(c);
            }
            if texto_digitado.contains('?') {
                self.ajuda_aberta = !self.ajuda_aberta;
            }
        }
        if !self.digitado.is_empty() && self.digitado_em.elapsed() > Duration::from_millis(1200) {
            let digitado = std::mem::take(&mut self.digitado);
            // A senha do controle parental (padrão 0000, trocável nos Ajustes); no Kids nunca libera.
            if digitado.len() == 4 && perfis::conferir_senha(&digitado) {
                self.definir_liberado(!self.liberado);
            } else if let Ok(numero) = digitado.parse::<usize>() {
                if numero >= 1 && numero <= self.canais.len() {
                    self.tocar(numero - 1, 0, true);
                    self.foco = numero - 1;
                }
            }
        }

        for evento in eventos {
            let egui::Event::Key { key, pressed: true, modifiers, .. } = evento else { continue };
            // Com a busca aberta as letras são texto; só as teclas de sair e de
            // descer para a lista passam.
            if escrevendo && !matches!(key, egui::Key::Escape | egui::Key::Enter | egui::Key::ArrowDown) {
                continue;
            }
            if escrevendo && matches!(key, egui::Key::Escape | egui::Key::Enter | egui::Key::ArrowDown) {
                ctx.memory_mut(|m| m.request_focus(egui::Id::NULL));
                if key != egui::Key::Enter {
                    continue;
                }
            }
            self.tecla(ctx, key, modifiers);
        }
    }

    /// Um número de canal sendo digitado (pelo teclado ou pelo controle do
    /// celular); o código que revela a lista restrita passa por aqui também.
    pub fn digito(&mut self, c: char) {
        if self.digitado_em.elapsed() > Duration::from_millis(1500) {
            self.digitado.clear();
        }
        self.digitado.push(c);
        self.digitado_em = Instant::now();
    }

    /// O que cada tecla faz. O controle remoto do celular passa por aqui
    /// também, com as mesmas teclas.
    pub fn tecla(&mut self, ctx: &egui::Context, key: egui::Key, modifiers: egui::Modifiers) {
        if self.painel_filtro.is_some() {
            self.tecla_no_painel(key);
            return;
        }
        // Enter com o botão de pular à vista faz o que o botão diz; Esc
        // dispensa o cartão do próximo episódio.
        if self.aba == Aba::Canais && self.tocando_vod.is_some() {
            // Setas no filme/série, como na TV Box: na barra (nada com foco)
            // esquerda/direita mexem no tempo; a seta para baixo leva o foco aos
            // botões (Legendas, Episódios…), onde esquerda/direita só andam entre
            // eles (o egui move o foco) e a seta para cima volta para a barra.
            if matches!(key, egui::Key::ArrowLeft | egui::Key::ArrowRight | egui::Key::ArrowUp | egui::Key::ArrowDown) {
                let focado = ctx.memory(|m| m.focused()).is_some();
                self.mostrar_controles();
                if focado {
                    if key == egui::Key::ArrowUp {
                        if let Some(id) = ctx.memory(|m| m.focused()) {
                            ctx.memory_mut(|m| m.surrender_focus(id));
                        }
                    }
                    return;
                }
                match key {
                    egui::Key::ArrowDown => {
                        if let Some(id) = self.primeiro_botao_player {
                            ctx.memory_mut(|m| m.request_focus(id));
                        }
                        return;
                    }
                    egui::Key::ArrowUp => return,
                    _ => {} // esquerda/direita: o tempo, mais abaixo
                }
            }
            // Botão com foco: Enter/Espaço é dele (o egui clica), não do player nem da lista.
            if matches!(key, egui::Key::Enter | egui::Key::Space) && ctx.memory(|m| m.focused()).is_some() {
                self.mostrar_controles();
                return;
            }
            if key == egui::Key::Enter && self.acao_na_tela() {
                return;
            }
            if key == egui::Key::Escape && self.proximo_na_tela().is_some() {
                self.dispensar_proximo();
                return;
            }
        }
        match key {
            egui::Key::Space => self.alternar_pausa(),
            egui::Key::F if modifiers.ctrl => {
                ctx.memory_mut(|m| m.request_focus(egui::Id::new("busca-canais")));
                self.lista_aberta = true;
            }
            egui::Key::F | egui::Key::F11 => self.alternar_tela_cheia(ctx),
            egui::Key::F1 | egui::Key::H => self.ajuda_aberta = !self.ajuda_aberta,
            egui::Key::G => {
                self.guia_aberto = !self.guia_aberto;
                self.abrir_secao(Aba::Canais);
            }
            egui::Key::L => self.lista_aberta = !self.lista_aberta,
            egui::Key::M => self.alternar_mudo(),
            egui::Key::Plus | egui::Key::Equals => self.mudar_volume(5),
            egui::Key::Minus => self.mudar_volume(-5),
            egui::Key::PageUp => self.pular_canal(-1),
            egui::Key::PageDown => self.pular_canal(1),
            egui::Key::D if self.aba == Aba::Canais => {
                if self.outra_tela.is_some() {
                    self.sair_da_multi_tela();
                } else {
                    self.entrar_na_multi_tela();
                }
            }
            egui::Key::T if self.outra_tela.is_some() => self.trocar_tela_em_foco(),
            egui::Key::P => self.alternar_janelinha(ctx),
            egui::Key::E if self.aba == Aba::Canais && self.tocando_vod.as_ref().is_some_and(|t| t.episodio.is_some()) => {
                self.episodios_no_player = !self.episodios_no_player;
            }
            egui::Key::Tab => {
                // A ordem do menu do topo, como na TV Box.
                let proxima = match self.aba {
                    Aba::Buscar => Aba::Inicio,
                    Aba::Inicio => Aba::Canais,
                    Aba::Canais => Aba::Eventos,
                    Aba::Eventos => Aba::OnDemand,
                    Aba::OnDemand | Aba::Filmes | Aba::Series | Aba::Animes | Aba::Doramas => Aba::Favoritos,
                    Aba::Favoritos => Aba::Radios,
                    Aba::Radios => Aba::Ajustes,
                    _ => Aba::Buscar,
                };
                self.abrir_secao(proxima);
            }
            egui::Key::Escape => {
                if self.regionais_aberto {
                    self.regionais_aberto = false;
                    regionais::definir_modo(regionais::modo());
                } else if self.seletor_addon.is_some() {
                    self.seletor_addon = None;
                } else if self.addons_dialogo.is_some() {
                    self.addons_dialogo = None;
                } else if self.minhas_dialogo.is_some() {
                    self.minhas_dialogo = None;
                } else if self.dialogo_listas.is_some() {
                    self.dialogo_listas = None;
                } else if self.ficha_aberta.is_some() {
                    if self.ficha_ator.is_some() {
                        self.ficha_ator = None;
                        self.filmografia.clear();
                    } else {
                        self.fechar_ficha();
                    }
                } else if self.ajuda_aberta {
                    self.ajuda_aberta = false;
                } else if self.episodios_no_player {
                    self.episodios_no_player = false;
                } else if self.serie_aberta.is_some() {
                    self.serie_aberta = None;
                } else if self.explorar && (self.aba.de_tipo() || self.aba == Aba::OnDemand) {
                    self.explorar = false;
                    self.foco_vod = 0;
                } else if matches!(self.aba, Aba::Filmes | Aba::Series | Aba::Animes | Aba::Doramas) {
                    // Página de um tipo: volta ao On Demand, de onde ela abriu.
                    self.abrir_secao(Aba::OnDemand);
                } else if self.aba != Aba::Canais {
                    self.abrir_secao(Aba::Canais);
                } else if self.guia_aberto {
                    self.guia_aberto = false;
                } else if ctx.input(|i| i.viewport().fullscreen.unwrap_or(false)) {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(false));
                } else {
                    self.lista_aberta = !self.lista_aberta;
                }
            }
            _ if self.aba != Aba::Canais => self.tecla_no_acervo(key),
            // Ao vivo com a lista fechada, o padrão da TV Box: cima/baixo trocam
            // de canal, esquerda abre a lista (no canal no ar) e direita, o guia.
            egui::Key::ArrowDown | egui::Key::ArrowUp if self.tocando_vod.is_none() && !self.lista_aberta && !self.guia_aberto => {
                self.pular_canal(if key == egui::Key::ArrowDown { 1 } else { -1 });
                self.mostrar_controles();
            }
            egui::Key::ArrowLeft if self.tocando_vod.is_none() && !self.lista_aberta => {
                if let Some(i) = self.tocando.as_ref().map(|t| t.canal) {
                    self.foco = i;
                }
                self.guia_aberto = false;
                self.lista_aberta = true;
            }
            egui::Key::ArrowRight if self.tocando_vod.is_none() && !self.lista_aberta => {
                self.guia_aberto = !self.guia_aberto;
            }
            egui::Key::ArrowDown | egui::Key::ArrowUp => {
                let visiveis = self.visiveis();
                let atual = visiveis.iter().position(|i| *i == self.foco).unwrap_or(0);
                let novo = if key == egui::Key::ArrowDown {
                    (atual + 1).min(visiveis.len().saturating_sub(1))
                } else {
                    atual.saturating_sub(1)
                };
                if let Some(i) = visiveis.get(novo) {
                    self.foco = *i;
                    self.lista_aberta = true;
                }
            }
            egui::Key::Enter => {
                let foco = self.foco;
                if self.visiveis().contains(&foco) {
                    self.tocar(foco, 0, true);
                }
            }
            // Com a lista aberta, ←/→ trocam de categoria (tela/aovivo.rs); a
            // fonte se troca pelo menu de fontes dos controles.
            egui::Key::ArrowRight => {
                if self.tocando_vod.is_some() {
                    self.avancar(10.0);
                }
            }
            egui::Key::ArrowLeft => {
                if self.tocando_vod.is_some() {
                    self.avancar(-10.0);
                }
            }
            egui::Key::S => {
                if let Some(canal) = self.canais.get(self.foco).map(|c| c.nome.clone()) {
                    self.favoritar(canal);
                }
            }
            _ => {}
        }
    }

    /// Setas, Enter e estrela dentro das fileiras da tela inicial.
    ///
    /// Esquerda e direita andam dentro da fileira; cima e baixo trocam de
    /// fileira mantendo a coluna, que é como toda TV se comporta e como a
    /// pessoa espera depois de dois segundos mexendo.
    fn tecla_nas_fileiras(&mut self, key: egui::Key) {
        let tamanhos = tela::tamanho_das_filas(self);
        if tamanhos.is_empty() {
            return;
        }
        self.foco_fila = self.foco_fila.min(tamanhos.len() - 1);
        let nesta = tamanhos[self.foco_fila];
        match key {
            egui::Key::ArrowRight => {
                self.foco_vod = (self.foco_vod + 1).min(nesta.saturating_sub(1));
            }
            egui::Key::ArrowLeft => self.foco_vod = self.foco_vod.saturating_sub(1),
            egui::Key::ArrowDown => {
                if self.foco_fila + 1 < tamanhos.len() {
                    self.foco_fila += 1;
                    self.foco_vod = self.foco_vod.min(tamanhos[self.foco_fila].saturating_sub(1));
                }
            }
            egui::Key::ArrowUp => {
                if self.foco_fila > 0 {
                    self.foco_fila -= 1;
                    self.foco_vod = self.foco_vod.min(tamanhos[self.foco_fila].saturating_sub(1));
                }
            }
            egui::Key::Enter => tela::abrir_em_foco_na_fileira(self),
            egui::Key::S => tela::favoritar_em_foco_na_fileira(self),
            // I abre a ficha: sinopse, duração, gêneros e elenco, sem abrir
            // o filme para descobrir do que ele trata.
            egui::Key::I => tela::ficha_em_foco_na_fileira(self),
            _ => {}
        }
    }

    /// Setas, Enter e estrela dentro da grade do acervo.
    fn tecla_no_acervo(&mut self, key: egui::Key) {
        if self.aba == Aba::Ajustes || (self.aba == Aba::Buscar && self.busca_vod.trim().is_empty()) {
            return;
        }
        if self.serie_aberta.is_none() && tela::em_fileiras(self) {
            self.tecla_nas_fileiras(key);
            return;
        }
        let colunas = self.colunas_vod.max(1);
        let total = self.itens_do_acervo();
        match key {
            egui::Key::ArrowRight => self.foco_vod = (self.foco_vod + 1).min(total.saturating_sub(1)),
            egui::Key::ArrowLeft => self.foco_vod = self.foco_vod.saturating_sub(1),
            egui::Key::ArrowDown => {
                let passo = if self.serie_aberta.is_some() { 1 } else { colunas };
                self.foco_vod = (self.foco_vod + passo).min(total.saturating_sub(1));
            }
            egui::Key::ArrowUp => {
                let passo = if self.serie_aberta.is_some() { 1 } else { colunas };
                self.foco_vod = self.foco_vod.saturating_sub(passo);
            }
            egui::Key::Enter => self.abrir_do_acervo(),
            egui::Key::S => {
                if let Some(titulo) = self.titulo_em_foco() {
                    self.favoritar_vod(titulo);
                }
            }
            // I abre a ficha: sinopse, duração, gêneros e elenco, sem abrir
            // o filme para descobrir do que ele trata.
            egui::Key::I => {
                if let Some(item) = self.itens_na_tela().get(self.foco_vod).cloned() {
                    self.abrir_ficha(item.titulo.clone(), item.serie, Destino::Item(item));
                }
            }
            _ => {}
        }
    }

    /// O que a grade mostra: um título, o bastante para desenhar o cartão, e a
    /// letra onde mora o endereço dele.
    ///
    /// O acervo é publicado por letra porque são 30 MB, mas o índice de busca
    /// tem os trinta mil nomes em 800 KB — então a grade lista tudo a partir
    /// dele e só baixa a letra quando alguém abre um título. O 18+ fica de
    /// fora: ele não entra no índice, e continua vindo uma letra por vez.
    pub fn itens_na_tela(&self) -> std::rc::Rc<Vec<ItemNaTela>> {
        let chave = self.chave_da_grade();
        if let Some((guardada, itens)) = self.cache_itens.borrow().as_ref() {
            if *guardada == chave {
                return itens.clone();
            }
        }
        let itens = std::rc::Rc::new(self.montar_itens());
        *self.cache_itens.borrow_mut() = Some((chave, itens.clone()));
        itens
    }

    /// Tudo de que a grade depende, resumido num número: mudou um, remonta.
    fn chave_da_grade(&self) -> u64 {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        self.versao_dados.hash(&mut h);
        (self.aba as u8).hash(&mut h);
        self.busca_vod.hash(&mut h);
        self.genero.hash(&mut h);
        self.letra.hash(&mut h);
        self.liberado.hash(&mut h);
        self.ordem_az.hash(&mut h);
        self.ordem_extra.hash(&mut h);
        self.filtro_anos.hash(&mut h);
        self.filtro_idade.hash(&mut h);
        self.filtro_nota.hash(&mut h);
        self.filtro_colecao.hash(&mut h);
        self.filtro_origem.hash(&mut h);
        self.filtro_tipo.hash(&mut h);
        self.filtro_pais.hash(&mut h);
        self.obras_da_origem.len().hash(&mut h);
        self.filtro_vistos.hash(&mut h);
        if self.filtro_vistos != 0 { progresso::versao().hash(&mut h); }
        self.info.vazio().hash(&mut h);
        self.favoritos_vod.hash(&mut h);
        (self.acervo.len(), self.filmes.len(), self.series.len()).hash(&mut h);
        h.finish()
    }

    fn montar_itens(&self) -> Vec<ItemNaTela> {
        let busca = catalogo::chave_de_ordem(self.busca_vod.trim());
        let serie = matches!(self.aba, Aba::Series | Aba::Animes | Aba::Doramas);

        // Origem = um add-on: a grade é o catálogo dele ("addon" na letra
        // avisa o `abrir_item` que o título abre pela ficha do add-on).
        if self.filtro_origem.as_deref().is_some_and(|o| o.starts_with("addon:")) {
            return self
                .obras_da_origem
                .iter()
                .filter(|o| o.serie == serie)
                .filter(|o| busca.is_empty() || catalogo::chave_de_ordem(&o.titulo).contains(&busca))
                .map(|o| ItemNaTela { titulo: o.titulo.clone(), detalhe: o.detalhe.clone(), serie: o.serie, letra: "addon".into() })
                .collect();
        }

        // Coleções e 18+ já estão inteiros na memória; o resto vem do índice.
        if matches!(self.aba, Aba::Animes | Aba::Doramas) {
            let itens = self
                .series_na_tela()
                .into_iter()
                .filter(|s| self.passa_filtros(&s.titulo, true, &s.ano))
                .map(|s| {
                    let ano = if s.ano.is_empty() { String::new() } else { format!("{} · ", s.ano) };
                    ItemNaTela {
                        detalhe: format!("{ano}{} episódios", s.episodios),
                        titulo: s.titulo,
                        serie: true,
                        letra: self.letra.clone(),
                    }
                })
                .collect();
            return self.ordenar_itens(itens, &busca);
        }
        if self.aba == Aba::Extras {
            return self
                .filmes_na_tela()
                .into_iter()
                .map(|f| ItemNaTela {
                    detalhe: f.versoes.iter().map(|(v, _)| v.to_uppercase()).collect::<Vec<_>>().join(" · "),
                    titulo: f.titulo,
                    serie: false,
                    letra: self.letra.clone(),
                })
                .collect();
        }

        let itens: Vec<ItemNaTela> = self.acervo
            .iter()
            .filter(|a| match self.aba {
                Aba::Favoritos => true,
                Aba::OnDemand => self.filtro_tipo.is_none_or(|s| s == a.serie),
                _ => a.serie == serie,
            })
            // Nome sem nenhuma letra nem número ("(2024)") é lixo da lista de
            // origem: abria a grade como primeiro cartão, sem capa.
            .filter(|a| tem_nome(&a.titulo))
            .filter(|a| self.aba != Aba::Favoritos || self.eh_favorito_vod(&a.titulo, a.serie))
            .filter(|a| busca.is_empty() || catalogo::chave_de_ordem(&a.titulo).contains(&busca))
            .filter(|a| self.generos.tem(&a.titulo, a.serie, &self.genero))
            .filter(|a| self.passa_filtros(&a.titulo, a.serie, &a.ano))
            .filter(|a| self.filtro_origem.as_ref().is_none_or(|o| &a.origem == o))
            .map(|a| ItemNaTela {
                titulo: a.titulo.clone(),
                detalhe: a.ano.clone(),
                serie: a.serie,
                letra: a.letra.clone(),
            })
            .collect();
        let mut itens = itens;
        // O mesmo filme em duas pastas ("A Guerra dos Mundos" e "A Guerra dos
        // Mundos (2025)") aparece uma vez só. Nos favoritos fica como foi marcado.
        if self.aba != Aba::Favoritos {
            let mut vistos = std::collections::HashSet::new();
            itens.retain(|i| {
                let ano = self.info.de(&i.titulo, i.serie).map(|d| d.ano).filter(|a| *a > 0).unwrap_or_else(|| ano_do_item(i));
                vistos.insert((i.serie, sem_ano_no_fim(&catalogo::chave_de_ordem(&i.titulo)), ano))
            });
        }
        self.ordenar_itens(itens, &busca)
    }

    fn ordenar_itens(&self, mut itens: Vec<ItemNaTela>, busca: &str) -> Vec<ItemNaTela> {
        if let Some(o) = self.ordem_extra {
            itens.sort_by_cached_key(|i| {
                let d = self.info.de(&i.titulo, i.serie).unwrap_or_default();
                let valor = match o {
                    OrdemExtra::Populares => d.popularidade,
                    OrdemExtra::Melhores => (d.nota * 10.0) as u32,
                };
                (std::cmp::Reverse(valor), catalogo::chave_de_ordem(&i.titulo))
            });
            return itens;
        }
        // Sem busca, o mais novo primeiro: é o que a pessoa procura ao abrir
        // Filmes, e não "#Alive" só porque "#" vem antes de "A".
        let simbolo = |i: &ItemNaTela| !i.titulo.chars().next().is_some_and(|c| c.is_alphanumeric());
        if busca.is_empty() && self.ordem_az {
            itens.sort_by_cached_key(|i| (simbolo(i), catalogo::chave_de_ordem(&i.titulo)));
        } else if busca.is_empty() {
            // A chave de cada um calculada uma vez só: no sort_by ela era
            // refeita a cada comparação, centenas de milhares de vezes.
            itens.sort_by_cached_key(|i| {
                let ano = self.info.de(&i.titulo, i.serie).map(|d| d.ano).filter(|a| *a > 0).unwrap_or_else(|| ano_do_item(i));
                (simbolo(i), std::cmp::Reverse(ano), catalogo::chave_de_ordem(&i.titulo))
            });
        }
        itens
    }

    /// Os títulos que esta grade tem antes dos filtros (para contar as coleções).
    pub(crate) fn titulos_da_grade(&self) -> Vec<(String, bool)> {
        if matches!(self.aba, Aba::Animes | Aba::Doramas) {
            return self.series.iter().map(|s| (s.titulo.clone(), true)).collect();
        }
        let serie = self.aba == Aba::Series;
        self.acervo
            .iter()
            .filter(|a| self.aba == Aba::OnDemand || a.serie == serie)
            .map(|a| (a.titulo.clone(), a.serie))
            .collect()
    }

    /// O título passa nos filtros de ano, idade e nota da grade?
    fn passa_filtros(&self, titulo: &str, serie: bool, ano_do_indice: &str) -> bool {
        if self.filtro_vistos != 0 && progresso::foi_assistido(titulo, serie) != (self.filtro_vistos == 1) {
            return false;
        }
        if let Some(c) = &self.filtro_colecao {
            if !self.franquias.tem(titulo, serie, c) {
                return false;
            }
        }
        if self.filtro_anos.is_none() && self.filtro_idade.is_none() && self.filtro_nota == 0 && self.filtro_pais.is_none() {
            return true;
        }
        let d = self.info.de(titulo, serie);
        if let Some((de, ate)) = self.filtro_anos {
            let ano = d.map(|d| d.ano).filter(|a| *a > 0)
                .or_else(|| ano_do_indice.get(..4).and_then(|a| a.parse().ok()))
                .unwrap_or(0);
            if ano < de || ano > ate {
                return false;
            }
        }
        if let Some(max) = self.filtro_idade {
            if !d.is_some_and(|d| d.idade >= 0 && d.idade <= max) {
                return false;
            }
        }
        if self.filtro_nota > 0 && !d.is_some_and(|d| d.nota >= self.filtro_nota as f32) {
            return false;
        }
        if let Some(p) = &self.filtro_pais {
            if !d.is_some_and(|d| d.pais == p.as_bytes()) {
                return false;
            }
        }
        true
    }

    /// Abre um título da grade: a letra dele pode ainda não ter chegado, e aí
    /// a abertura fica esperando o recado com a lista.
    /// O clique num cartão do "Continue assistindo": filme toca; série toca o
    /// episódio. Anime e dorama moram nas coleções, fora do índice por letra.
    pub fn abrir_continuacao(&mut self, item: ItemNaTela) {
        self.continuar_direto = item.serie.then(|| item.titulo.clone());
        let da_colecao = self.colecoes.values().flatten().find(|(s, _)| item.serie && s.titulo == item.titulo).cloned();
        if let Some((serie, episodios)) = da_colecao {
            self.episodios_colecao.insert(serie.titulo.clone(), episodios);
            self.foco_vod = 0;
            self.abrir_serie(serie);
            return;
        }
        self.abrir_item(item);
    }

    pub fn abrir_item(&mut self, item: ItemNaTela) {
        if item.letra == "addon" {
            if let Some(obra) = self.obras_da_origem.iter().find(|o| o.titulo == item.titulo && o.serie == item.serie).cloned() {
                self.abrir_obra_addon(obra);
            }
            return;
        }
        // Letra igual com a lista vazia (a tela inicial a esvazia ao trocar de
        // aba) também precisa pedir de novo: senão o título fica esperando uma
        // lista que nunca chega e o "Assistir" de um destaque não faz nada.
        let sem_lista = if item.serie { self.series.is_empty() } else { self.filmes.is_empty() };
        if (self.letra != item.letra || sem_lista) && self.aba != Aba::Extras && !matches!(self.aba, Aba::Animes | Aba::Doramas) {
            self.abrir_letra(item.letra.clone());
        }
        if item.serie {
            if let Some(s) = self.series.iter().find(|s| s.titulo == item.titulo).cloned() {
                self.foco_vod = 0;
                self.abrir_serie(s);
                return;
            }
        } else if let Some(f) = self.filmes.iter().find(|f| f.titulo == item.titulo).cloned() {
            if let Some((_, urls)) = f.versoes.first().cloned() {
                self.tocar_filme(f.titulo, urls);
            }
            return;
        }
        diagnostico::etapa(&format!("título pedido, esperando a letra {}: {}", item.letra, item.titulo));
        self.abrir_ao_chegar = Some((item.titulo, item.serie));
        self.carregando_vod = true;
    }

    /// Chamado quando a lista de uma letra chega: se alguém estava esperando
    /// um título dela, abre agora.
    fn abrir_o_que_esperava(&mut self) {
        let Some((titulo, serie)) = self.abrir_ao_chegar.clone() else { return };
        if serie {
            if let Some(s) = self.series.iter().find(|s| s.titulo == titulo).cloned() {
                self.abrir_ao_chegar = None;
                self.foco_vod = 0;
                self.abrir_serie(s);
            }
        } else if let Some(f) = self.filmes.iter().find(|f| f.titulo == titulo).cloned() {
            self.abrir_ao_chegar = None;
            if let Some((_, urls)) = f.versoes.first().cloned() {
                self.tocar_filme(f.titulo, urls);
            }
        }
    }

    /// Filmes da seção aberta, já filtrados pela busca e pela seção.
    pub fn filmes_na_tela(&self) -> Vec<vod::Filme> {
        // A lista de gêneros guarda o título como o acervo o escreve, sem o
        // ano que às vezes vem colado no nome.

        let busca = catalogo::chave_de_ordem(self.busca_vod.trim());
        self.filmes
            .iter()
            .filter(|f| match self.aba {
                Aba::Favoritos => self.eh_favorito_vod(&f.titulo, false),
                Aba::Extras => f.reservado,
                _ => !f.reservado || self.liberado,
            })
            .filter(|f| busca.is_empty() || catalogo::chave_de_ordem(&f.titulo).contains(&busca))
            .filter(|f| self.generos.tem(&f.titulo, false, &self.genero))
            .cloned()
            .collect()
    }

    pub fn series_na_tela(&self) -> Vec<vod::Serie> {
        let busca = catalogo::chave_de_ordem(self.busca_vod.trim());
        self.series
            .iter()
            .filter(|s| self.aba != Aba::Favoritos || self.eh_favorito_vod(&s.titulo, true))
            .filter(|s| busca.is_empty() || catalogo::chave_de_ordem(&s.titulo).contains(&busca))
            .filter(|s| self.generos.tem(&s.titulo, true, &self.genero))
            .cloned()
            .collect()
    }

    fn itens_do_acervo(&self) -> usize {
        if self.serie_aberta.is_none() && tela::em_fileiras(self) {
            return tela::tamanho_das_filas(self).get(self.foco_fila).copied().unwrap_or(0);
        }
        if self.serie_aberta.is_some() {
            self.episodios.len()
        } else {
            self.itens_na_tela().len()
        }
    }

    fn titulo_em_foco(&self) -> Option<String> {
        self.itens_na_tela().get(self.foco_vod).map(|i| i.titulo.clone())
    }

    /// Enter no acervo: toca o filme ou o episódio, ou abre a série.
    pub fn abrir_do_acervo(&mut self) {
        if let Some(serie) = self.serie_aberta.clone() {
            let Some(episodio) = self.episodios.get(self.foco_vod).cloned() else { return };
            let lista = self.episodios.clone();
            self.tocar_episodio(&serie.titulo, episodio, lista);
            return;
        }
        // O título abre a ficha, como no celular e na TV Box: saber do que o
        // filme trata antes de gastar dois minutos abrindo a fonte.
        if let Some(item) = self.itens_na_tela().get(self.foco_vod).cloned() {
            self.abrir_ficha(item.titulo.clone(), item.serie, Destino::Item(item));
        }
    }

    // MARK: - Eventos

    /// Com a tela de Eventos aberta e o app na frente, a agenda é buscada ao
    /// abrir (se a última tem mais de um minuto) e de novo a cada três: o
    /// placar anda. App no fundo ou minimizado não busca nada.
    fn cuidar_dos_eventos(&mut self, ctx: &egui::Context) {
        if self.aba != Aba::Eventos {
            return;
        }
        let na_frente = ctx.input(|i| {
            i.viewport().focused.unwrap_or(true) && !i.viewport().minimized.unwrap_or(false)
        });
        // Voltar a ter foco gera um quadro novo, e aí a conta recomeça.
        if !na_frente {
            return;
        }
        // Abrir a tela só adianta a busca se a última tem mais de um minuto;
        // senão segue o ritmo normal.
        if self.eventos_ao_abrir && self.eventos_pedidos.is_some_and(|q| q.elapsed() < EVENTOS_AO_ABRIR) {
            self.eventos_ao_abrir = false;
        }
        let prazo = if self.eventos_ao_abrir { EVENTOS_AO_ABRIR } else { ATUALIZAR_EVENTOS };
        let falta = self
            .eventos_pedidos
            .map(|quando| prazo.saturating_sub(quando.elapsed()))
            .unwrap_or(Duration::ZERO);
        // Sem isto, a próxima busca (e a troca de grupo de quem começou) só
        // aconteceria no próximo movimento do mouse.
        ctx.request_repaint_after(falta.max(Duration::from_secs(1)));
        if !falta.is_zero() || self.buscando_eventos {
            return;
        }
        // Canal adulto não entra na agenda.
        let canais: Vec<(String, Option<String>)> = self
            .canais
            .iter()
            .filter(|c| c.secao() != "Adulto")
            .map(|c| (c.nome.clone(), c.logo.clone()))
            .collect();
        // A lista de canais ainda não chegou: sem ela não há jogo para mostrar.
        if canais.is_empty() {
            return;
        }
        self.eventos_pedidos = Some(Instant::now());
        self.eventos_ao_abrir = false;
        self.buscando_eventos = true;
        let emissor = self.emissor.clone();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let _ = emissor.send(Recado::Eventos(eventos::buscar(&canais)));
            ctx.request_repaint();
        });
    }

    /// Os jogos da tela de Eventos, na ordem em que aparecem.
    pub fn jogos_na_tela(&self) -> Vec<(usize, Vec<eventos::Jogo>)> {
        eventos::agrupar(&self.eventos, eventos::agora(), &self.busca_vod)
    }

    /// O cartão do jogo abre o canal ao vivo, como a lista de canais.
    pub fn abrir_jogo(&mut self, canal: &str) {
        let Some(indice) = self.canais.iter().position(|c| c.nome == canal) else {
            self.aviso = Some((format!("{canal} não está na lista agora"), Instant::now()));
            return;
        };
        self.foco = indice;
        self.tocar(indice, 0, true);
        self.abrir_secao(Aba::Canais);
    }

    // MARK: - Comandos da barra

    pub fn mostrar_controles(&mut self) {
        self.controles_ate = Instant::now() + Duration::from_secs(3);
    }

    pub fn controles_visiveis(&self) -> bool {
        Instant::now() < self.controles_ate || self.pausado
    }

    pub fn alternar_pausa(&mut self) {
        // Ao vivo não pausa: só filme e série param.
        self.pausado = self.tocando_vod.is_some() && !self.pausado;
        if let Some(mpv) = self.mpv.as_ref() {
            mpv.pausa(self.pausado);
        }
        self.mostrar_controles();
    }

    pub fn alternar_mudo(&mut self) {
        self.mudo = !self.mudo;
        self.ajustar_som_das_telas();
        self.mostrar_controles();
    }

    pub fn definir_volume(&mut self, valor: i32) {
        self.volume = valor.clamp(0, 130);
        self.ajustar_som_das_telas();
    }

    /// Canal vizinho na lista que está na tela; -1 é o de cima.
    pub fn pular_canal(&mut self, passo: i64) {
        let visiveis = self.visiveis();
        if visiveis.is_empty() {
            return;
        }
        let atual = self
            .tocando
            .as_ref()
            .and_then(|t| visiveis.iter().position(|i| *i == t.canal))
            .unwrap_or(0) as i64;
        let novo = (atual + passo).rem_euclid(visiveis.len() as i64) as usize;
        let canal = visiveis[novo];
        self.foco = canal;
        self.tocar(canal, 0, true);
    }

    /// A janelinha por cima de tudo, sem moldura. É de uma tela só.
    pub fn alternar_janelinha(&mut self, ctx: &egui::Context) {
        self.sair_da_multi_tela();
        self.pip = !self.pip;
        let nivel = if self.pip || self.sempre_acima { egui::viewport::WindowLevel::AlwaysOnTop } else { egui::viewport::WindowLevel::Normal };
        ctx.send_viewport_cmd(egui::ViewportCommand::WindowLevel(nivel));
        ctx.send_viewport_cmd(egui::ViewportCommand::Decorations(!self.pip));
        if self.pip {
            self.lista_aberta = false;
            // Salvar tamanho e posição antes do PiP
            if let Some(ret) = ctx.input(|i| i.viewport().inner_rect) {
                self.tamanho_antes_pip = Some(ret.size());
                self.posicao_antes_pip = Some(ret.min);
            }
            // A escala da janela grande ficaria enorme na pequena.
            ctx.set_zoom_factor(1.0);
            // Libera o tamanho mínimo para permitir redimensionar janelinha pequena (sem isso o Windows trava em 800x480):
            ctx.send_viewport_cmd(egui::ViewportCommand::MinInnerSize([200.0, 112.0].into()));
            let tamanho_janelinha = self.tamanho_pip.unwrap_or_else(|| [400.0, 225.0].into());
            ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(tamanho_janelinha));
        } else {
            // Lembrar o tamanho que o usuário redimensionou no PiP para a próxima vez:
            if let Some(ret) = ctx.input(|i| i.viewport().inner_rect) {
                self.tamanho_pip = Some(ret.size());
            }
            // Restaura o tamanho mínimo da janela grande:
            ctx.send_viewport_cmd(egui::ViewportCommand::MinInnerSize([800.0, 480.0].into()));
            let tamanho = self.tamanho_antes_pip.take().unwrap_or_else(|| [1280.0, 720.0].into());
            ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(tamanho));
            if let Some(pos) = self.posicao_antes_pip.take() {
                ctx.send_viewport_cmd(egui::ViewportCommand::OuterPosition(pos));
            }
        }
    }

    /// Gerencia redimensionamento por bordas/cantos, duplo clique para restaurar,
    /// controles sobrepostos em hover e arrasto da janelinha PiP.
    pub fn interacao_janelinha_pip(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let rect = ctx.content_rect();
        let pintor = ui.painter();

        // Borda sutil de 1px para destacar a janelinha PiP contra qualquer fundo
        pintor.rect_stroke(
            rect,
            0.0,
            egui::Stroke::new(1.0, egui::Color32::from_white_alpha(45)),
            egui::StrokeKind::Inside,
        );

        let hover_pos = ctx.input(|i| i.pointer.hover_pos());
        let Some(p) = hover_pos else { return };
        if !rect.contains(p) {
            return;
        }

        // 1. Áreas dos botões de controle na janelinha
        let barra_top = egui::Rect::from_min_size(rect.min, egui::vec2(rect.width(), 34.0));
        let ret_fechar = egui::Rect::from_min_size(
            egui::pos2(rect.right() - 32.0, rect.top() + 4.0),
            egui::vec2(26.0, 26.0),
        );
        let ret_restaurar = egui::Rect::from_min_size(
            egui::pos2(rect.right() - 62.0, rect.top() + 4.0),
            egui::vec2(26.0, 26.0),
        );
        let ret_play = egui::Rect::from_center_size(rect.center(), egui::vec2(44.0, 44.0));

        // Sempre desenhar a barra superior e os controles se o mouse estiver sobre a janelinha
        pintor.rect_filled(barra_top, 0.0, egui::Color32::from_black_alpha(150));

        let hover_fechar = ret_fechar.contains(p);
        let hover_restaurar = ret_restaurar.contains(p);
        let hover_play = ret_play.contains(p);

        // Botão Fechar
        if hover_fechar {
            pintor.rect_filled(ret_fechar, 6.0, egui::Color32::from_rgb(220, 50, 50));
        } else {
            pintor.rect_filled(ret_fechar, 6.0, egui::Color32::from_black_alpha(60));
        }
        pintor.text(
            ret_fechar.center(),
            egui::Align2::CENTER_CENTER,
            "✕",
            tela::forte(13.0),
            egui::Color32::WHITE,
        );

        // Botão Restaurar
        if hover_restaurar {
            pintor.rect_filled(ret_restaurar, 6.0, egui::Color32::from_white_alpha(60));
        } else {
            pintor.rect_filled(ret_restaurar, 6.0, egui::Color32::from_black_alpha(60));
        }
        pintor.text(
            ret_restaurar.center(),
            egui::Align2::CENTER_CENTER,
            "⤢",
            tela::forte(15.0),
            egui::Color32::WHITE,
        );

        // Botão Play/Pause
        if hover_play {
            pintor.circle_filled(ret_play.center(), 22.0, egui::Color32::from_black_alpha(180));
            pintor.circle_stroke(ret_play.center(), 22.0, egui::Stroke::new(1.5, tela::acento()));
        } else {
            pintor.circle_filled(ret_play.center(), 20.0, egui::Color32::from_black_alpha(130));
        }
        let icone_play = if self.pausado { "▶" } else { "⏸" };
        pintor.text(
            ret_play.center(),
            egui::Align2::CENTER_CENTER,
            icone_play,
            tela::forte(16.0),
            if hover_play { tela::acento() } else { egui::Color32::from_white_alpha(200) },
        );

        // 2. Interações diretas com os botões (tem prioridade absoluta sobre bordas de resize)
        if hover_fechar {
            ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
            if ui.input(|i| i.pointer.button_clicked(egui::PointerButton::Primary)) {
                self.alternar_janelinha(ctx);
                self.parar_o_que_toca();
            }
            return;
        }

        if hover_restaurar {
            ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
            if ui.input(|i| i.pointer.button_clicked(egui::PointerButton::Primary)) {
                self.alternar_janelinha(ctx);
            }
            return;
        }

        if hover_play {
            ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
            if ui.input(|i| i.pointer.button_clicked(egui::PointerButton::Primary)) {
                self.alternar_pausa();
            }
            return;
        }

        // 3. Duplo clique no corpo da janela restaura ao tamanho normal
        if ui.input(|i| i.pointer.button_double_clicked(egui::PointerButton::Primary)) {
            self.alternar_janelinha(ctx);
            return;
        }

        // 4. Detecção de bordas e cantos para redimensionamento
        const BORDA: f32 = 8.0;
        const CANTO: f32 = 20.0;

        let em_cima = p.y < rect.top() + BORDA;
        let em_baixo = p.y > rect.bottom() - BORDA;
        let na_esquerda = p.x < rect.left() + BORDA;
        let na_direita = p.x > rect.right() - BORDA;

        let perto_topo = p.y < rect.top() + CANTO;
        let perto_base = p.y > rect.bottom() - CANTO;
        let perto_esq = p.x < rect.left() + CANTO;
        let perto_dir = p.x > rect.right() - CANTO;

        let mut direcao_resize = None;
        let mut cursor_resize = None;

        if (na_direita || em_baixo) && perto_dir && perto_base {
            direcao_resize = Some(egui::viewport::ResizeDirection::SouthEast);
            cursor_resize = Some(egui::CursorIcon::ResizeSouthEast);
        } else if (na_esquerda || em_baixo) && perto_esq && perto_base {
            direcao_resize = Some(egui::viewport::ResizeDirection::SouthWest);
            cursor_resize = Some(egui::CursorIcon::ResizeSouthWest);
        } else if (na_direita || em_cima) && perto_dir && perto_topo {
            direcao_resize = Some(egui::viewport::ResizeDirection::NorthEast);
            cursor_resize = Some(egui::CursorIcon::ResizeNorthEast);
        } else if (na_esquerda || em_cima) && perto_esq && perto_topo {
            direcao_resize = Some(egui::viewport::ResizeDirection::NorthWest);
            cursor_resize = Some(egui::CursorIcon::ResizeNorthWest);
        } else if na_direita {
            direcao_resize = Some(egui::viewport::ResizeDirection::East);
            cursor_resize = Some(egui::CursorIcon::ResizeEast);
        } else if na_esquerda {
            direcao_resize = Some(egui::viewport::ResizeDirection::West);
            cursor_resize = Some(egui::CursorIcon::ResizeWest);
        } else if em_baixo {
            direcao_resize = Some(egui::viewport::ResizeDirection::South);
            cursor_resize = Some(egui::CursorIcon::ResizeSouth);
        } else if em_cima {
            direcao_resize = Some(egui::viewport::ResizeDirection::North);
            cursor_resize = Some(egui::CursorIcon::ResizeNorth);
        }

        // 5. Iniciar redimensionamento ou arrasto da janela
        if let Some(direcao) = direcao_resize {
            if let Some(cursor) = cursor_resize {
                ctx.set_cursor_icon(cursor);
            }
            // Disparar APENAS no clique inicial (button_pressed), nunca continuamente durante drag
            if ui.input(|i| i.pointer.button_pressed(egui::PointerButton::Primary)) {
                ctx.send_viewport_cmd(egui::ViewportCommand::BeginResize(direcao));
            }
        } else {
            // Se clicou no corpo da janela (fora de botões e bordas de resize), arrasta a janela.
            // Disparar APENAS no clique inicial para não cancelar nem conflitar com o redimensionamento do Windows.
            if ui.input(|i| i.pointer.button_pressed(egui::PointerButton::Primary)) {
                ctx.send_viewport_cmd(egui::ViewportCommand::StartDrag);
            }
        }
    }

    /// O voltar do player: para o filme (guardando onde parou) e volta à
    /// página de onde ele saiu — a da série, no episódio.
    pub fn voltar_do_player(&mut self) {
        let serie = self.tocando_vod.as_ref().and_then(|t| t.episodio.as_ref()).map(|e| e.serie.clone());
        let destino = if serie.is_some() { Aba::Series } else { Aba::Filmes };
        self.abrir_secao(destino);
        if let Some(nome) = serie {
            if let Some(s) = self.series.iter().find(|s| s.titulo == nome).cloned() {
                self.foco_vod = 0;
                self.abrir_serie(s);
            }
        }
    }

    /// Outro episódio da mesma série, escolhido no painel do player.
    pub fn trocar_de_episodio(&mut self, episodio: vod::Episodio) {
        let Some(ep) = self.tocando_vod.as_ref().and_then(|t| t.episodio.clone()) else { return };
        self.tocar_episodio(&ep.serie, episodio, ep.lista);
    }

    pub fn alternar_tela_cheia(&self, ctx: &egui::Context) {
        let cheia = ctx.input(|i| i.viewport().fullscreen.unwrap_or(false));
        ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(!cheia));
    }

    /// Avança ou volta no filme (segundos negativos voltam).
    pub fn avancar(&mut self, segundos: f64) {
        let Some(mpv) = self.mpv.as_ref() else { return };
        if let Some((posicao, duracao)) = mpv.posicao() {
            mpv.ir_para((posicao + segundos).clamp(0.0, duracao - 1.0));
        }
        self.mostrar_controles();
    }

    pub fn ir_para(&mut self, segundos: f64) {
        if let Some(mpv) = self.mpv.as_ref() {
            mpv.ir_para(segundos);
        }
    }

    pub fn definir_velocidade(&mut self, velocidade: f32) {
        self.velocidade = velocidade;
        if let Some(mpv) = self.mpv.as_ref() {
            mpv.definir("speed", &format!("{velocidade}"));
        }
        self.aviso = Some((format!("velocidade {velocidade}×"), Instant::now()));
    }

    /// Preencher a tela corta as bordas em vez de deixar faixas pretas.
    pub fn alternar_preencher(&mut self) {
        self.preencher = !self.preencher;
        if let Some(mpv) = self.mpv.as_ref() {
            mpv.definir("panscan", if self.preencher { "1.0" } else { "0.0" });
        }
    }

    pub fn rotulo_upscaling(&self) -> String {
        match self.upscaling {
            1 => format!("Nitidez HD ({} · 720p → Full HD)", self.gpu_nome),
            2 => format!("Super Resolução Ultra ({} · até 4K)", self.gpu_nome),
            _ => "Desligado".to_string(),
        }
    }

    pub fn alternar_upscaling(&mut self) {
        self.upscaling = (self.upscaling + 1) % 3;
        let _ = std::fs::write(catalogo::pasta().join("upscaling.txt"), self.upscaling.to_string());
        self.aplicar_upscaling();
        if let Some(mpv) = self.mpv.as_ref() {
            Self::deband_pela_altura(mpv, self.upscaling, self.altura_do_video);
        }
        self.aviso = Some((format!("Super Resolução: {}", self.rotulo_upscaling()), Instant::now()));
    }

    pub fn aplicar_upscaling(&self) {
        if let Some(mpv) = self.mpv.as_ref() {
            Self::configurar_upscaling_mpv(mpv, self.upscaling);
        }
        if let Some(outra) = self.outra_tela.as_ref() {
            Self::configurar_upscaling_mpv(&outra.mpv, self.upscaling);
        }
    }

    pub fn alternar_audio_inteligente(&mut self) {
        self.audio_inteligente = !self.audio_inteligente;
        let _ = std::fs::write(
            catalogo::pasta().join("audio_inteligente.txt"),
            if self.audio_inteligente { "1" } else { "0" },
        );
        self.aplicar_audio_inteligente();
        let rotulo = if self.audio_inteligente { "Ligado" } else { "Desligado" };
        self.aviso = Some((format!("Áudio Inteligente: {rotulo}"), Instant::now()));
    }

    pub fn aplicar_audio_inteligente(&self) {
        if let Some(mpv) = self.mpv.as_ref() {
            Self::configurar_audio_inteligente_mpv(mpv, self.audio_inteligente);
        }
        if let Some(outra) = self.outra_tela.as_ref() {
            Self::configurar_audio_inteligente_mpv(&outra.mpv, self.audio_inteligente);
        }
    }

    fn configurar_audio_inteligente_mpv(mpv: &mpv::Mpv, ativo: bool) {
        if ativo {
            // Dynamic Audio Normalizer (dynaudnorm) com filtro de 150ms e limite de pico a 0.95
            mpv.definir("af", "lavfi=[dynaudnorm=f=150:g=15:m=12:p=0.95]");
        } else {
            mpv.definir("af", "");
        }
    }

    pub fn rotulo_zero_delay(&self) -> String {
        match self.zero_delay {
            1 => "Equilibrado (Recomendado · Menor atraso)".to_string(),
            2 => "Agressivo (Ultra Ao Vivo · Máximo tempo real)".to_string(),
            _ => "Desligado".to_string(),
        }
    }

    pub fn alternar_zero_delay(&mut self) {
        self.zero_delay = (self.zero_delay + 1) % 3;
        let _ = std::fs::write(catalogo::pasta().join("zero_delay.txt"), self.zero_delay.to_string());
        self.aplicar_zero_delay();
        self.aviso = Some((format!("Zero Delay: {}", self.rotulo_zero_delay()), Instant::now()));
    }

    pub fn aplicar_zero_delay(&self) {
        if let Some(mpv) = self.mpv.as_ref() {
            Self::configurar_zero_delay_mpv(mpv, self.zero_delay);
        }
        if let Some(outra) = self.outra_tela.as_ref() {
            Self::configurar_zero_delay_mpv(&outra.mpv, self.zero_delay);
        }
    }

    fn configurar_zero_delay_mpv(mpv: &mpv::Mpv, modo: u8) {
        match modo {
            1 => {
                // Equilibrado: perfil de baixa latência com buffer seguro anti-travamento
                mpv.definir("profile", "low-latency");
                mpv.definir("cache", "yes");
                mpv.definir("cache-secs", "3");
                mpv.definir("demuxer-readahead-secs", "3");
                mpv.definir("demuxer-lavf-o", "");
            }
            2 => {
                // Agressivo (Ultra): sem cache intermediário e fflags nobuffer
                mpv.definir("profile", "low-latency");
                mpv.definir("cache", "no");
                mpv.definir("demuxer-readahead-secs", "1");
                mpv.definir("demuxer-lavf-o", "fflags=+nobuffer");
            }
            _ => {
                // Desligado: padrão clássico do mpv
                mpv.definir("profile", "default");
                mpv.definir("cache", "yes");
                mpv.definir("cache-secs", "15");
                mpv.definir("demuxer-readahead-secs", "10");
                mpv.definir("demuxer-lavf-o", "");
            }
        }
    }

    fn configurar_upscaling_mpv(mpv: &mpv::Mpv, modo: u8) {
        // Nunca usa filtros de CPU (vf=lavfi=[unsharp=...]): todo o upscaling
        // e nitidez CAS rodam 100% nos shaders da GPU (NVIDIA, AMD e Intel).
        mpv.definir("vf", "");
        match modo {
            1 => {
                // Só roda ampliando vídeo abaixo de 1080p (HOOKED = vídeo, OUTPUT = tamanho na janela).
                let shader = Self::garantir_shader_gpu("saimo_cas_hd.glsl", "0.55", "HOOKED.h 1080 < OUTPUT.h HOOKED.h > *");
                mpv.definir("scale", "spline36");
                mpv.definir("cscale", "spline36");
                mpv.definir("dscale", "mitchell");
                mpv.definir("scale-antiring", "0.80");
                mpv.definir("cscale-antiring", "0.80");
                mpv.definir("sigmoid-upscaling", "yes");
                mpv.definir("deband", "yes");
                mpv.definir("deband-iterations", "1");
                mpv.definir("deband-threshold", "32");
                mpv.definir("glsl-shaders", &shader);
            }
            2 => {
                // Só roda quando a imagem é de fato ampliada: num filme 4K o shader de 9 amostras em
                // cada quadro 4K não acrescenta nada e fazia travar.
                let shader = Self::garantir_shader_gpu("saimo_fsr_ultra.glsl", "0.85", "OUTPUT.h HOOKED.h >");
                mpv.definir("scale", "ewa_lanczossharp");
                mpv.definir("cscale", "ewa_lanczossharp");
                mpv.definir("dscale", "mitchell");
                mpv.definir("scale-antiring", "0.85");
                mpv.definir("cscale-antiring", "0.85");
                mpv.definir("correct-downscaling", "yes");
                mpv.definir("linear-downscaling", "yes");
                mpv.definir("sigmoid-upscaling", "yes");
                mpv.definir("deband", "yes");
                mpv.definir("deband-iterations", "2");
                mpv.definir("deband-threshold", "36");
                mpv.definir("glsl-shaders", &shader);
            }
            _ => {
                mpv.definir("glsl-shaders", "");
                mpv.definir("scale", "bilinear");
                mpv.definir("cscale", "bilinear");
                mpv.definir("scale-antiring", "0.0");
                mpv.definir("cscale-antiring", "0.0");
                mpv.definir("deband", "no");
            }
        }
    }

    /// O deband roda na resolução do vídeo: num filme que já chega na altura do alvo (4K no modo
    /// 4K, 1080p no modo HD) ele só gasta a placa a cada quadro. Desliga ali e volta quando o vídeo
    /// for menor.
    fn deband_pela_altura(mpv: &mpv::Mpv, modo: u8, altura: u32) {
        if modo == 0 || altura == 0 {
            return;
        }
        let alvo = if modo == 2 { 2160 } else { 1080 };
        mpv.definir("deband", if altura >= alvo { "no" } else { "yes" });
    }

    /// Grava o shader GLSL de Super Resolução em luminância com trava anti-halo
    /// para execução direta nas placas de vídeo NVIDIA, AMD e Intel via libmpv.
    fn garantir_shader_gpu(nome: &str, nitidez: &str, quando: &str) -> String {
        let caminho = catalogo::pasta().join(nome);
        let codigo = format!(
            r#"//!HOOK MAIN
//!BIND HOOKED
//!WHEN {quando}
//!DESC Saimo GPU Luminance Anti-Ringing CAS ({nitidez})

float saimo_luma(vec3 rgb) {{
    return dot(rgb, vec3(0.2126, 0.7152, 0.0722));
}}

vec4 hook() {{
    vec4 center = HOOKED_tex(HOOKED_pos);
    vec3 c = center.rgb;
    vec3 n = HOOKED_texOff(vec2( 0.0, -1.0)).rgb;
    vec3 s = HOOKED_texOff(vec2( 0.0,  1.0)).rgb;
    vec3 w = HOOKED_texOff(vec2(-1.0,  0.0)).rgb;
    vec3 e = HOOKED_texOff(vec2( 1.0,  0.0)).rgb;
    vec3 nw = HOOKED_texOff(vec2(-1.0, -1.0)).rgb;
    vec3 ne = HOOKED_texOff(vec2( 1.0, -1.0)).rgb;
    vec3 sw = HOOKED_texOff(vec2(-1.0,  1.0)).rgb;
    vec3 se = HOOKED_texOff(vec2( 1.0,  1.0)).rgb;

    float lc = saimo_luma(c);
    float ln = saimo_luma(n);
    float ls = saimo_luma(s);
    float lw = saimo_luma(w);
    float le = saimo_luma(e);
    float lnw = saimo_luma(nw);
    float lne = saimo_luma(ne);
    float lsw = saimo_luma(sw);
    float lse = saimo_luma(se);

    float mn4 = min(min(ln, ls), min(lw, le));
    float mx4 = max(max(ln, ls), max(lw, le));
    float mnDiag = min(min(lnw, lne), min(lsw, lse));
    float mxDiag = max(max(lnw, lne), max(lsw, lse));
    float mnL = 0.5 * (mn4 + min(mn4, min(mnDiag, lc)));
    float mxL = 0.5 * (mx4 + max(mx4, max(mxDiag, lc)));

    float contrast = mxL - mnL;
    float noiseGate = smoothstep(0.015, 0.055, contrast);

    float amp = clamp(min(mnL, 1.0 - mxL) / max(mxL, 1e-4), 0.0, 1.0);
    amp = sqrt(amp);

    float peak = -1.0 / mix(8.0, 5.0, {nitidez});
    float wt = amp * peak * noiseGate;
    float diagWt = wt * 0.25;

    float sumW = 1.0 + 4.0 * wt + 4.0 * diagWt;
    float sharpL = (lc + (ln + ls + lw + le) * wt + (lnw + lne + lsw + lse) * diagWt) / max(sumW, 1e-4);

    sharpL = clamp(sharpL, mnL, mxL);
    float delta = sharpL - lc;
    return vec4(clamp(c + vec3(delta), 0.0, 1.0), center.a);
}}
"#
        );
        let _ = std::fs::write(&caminho, codigo);
        caminho.to_string_lossy().into_owned()
    }

    pub fn escolher_fonte(&mut self, fonte: usize) {
        if let Some(canal) = self.tocando.as_ref().map(|t| t.canal) {
            self.tocar(canal, fonte, false);
        } else if let Some(filme) = self.tocando_vod.as_ref() {
            let (titulo, urls) = (filme.titulo.clone(), filme.urls.clone());
            self.tocar_vod(titulo, urls, fonte, false);
        }
    }

    /// Conteúdo adulto (controle parental): liberar ou esconder.
    pub fn definir_liberado(&mut self, liberar: bool) {
        self.liberado = liberar && !perfis::kids_ativo();
        let aviso = if self.liberado { "conteúdo adulto liberado" } else { "conteúdo adulto bloqueado" };
        self.aviso = Some((aviso.into(), Instant::now()));
        self.reordenar();
        let letra = self.letra.clone();
        self.letra.clear();
        self.abrir_letra(letra);
        if !self.liberado && self.aba == Aba::Extras {
            self.abrir_secao(Aba::Filmes);
        }
    }

    pub fn adulto_liberado(&self) -> bool {
        self.liberado
    }

    pub fn abrir_secao(&mut self, aba: Aba) {
        // Saiu dos Ajustes: no Kids eles voltam a pedir o código.
        if aba != Aba::Ajustes {
            self.ajustes_liberados = false;
        }
        if self.aba == aba {
            return;
        }
        if aba == Aba::Canais {
            self.retomar_canal_parado();
        } else if self.aba == Aba::Canais {
            self.parar_o_que_toca();
        }
        let colecao = |a: Aba| matches!(a, Aba::Animes | Aba::Doramas);
        if colecao(aba) && !colecao(self.aba) {
            self.series_da_letra = Some(std::mem::take(&mut self.series));
        } else if !colecao(aba) && colecao(self.aba) {
            if let Some(series) = self.series_da_letra.take() {
                self.series = series;
            }
            self.episodios_colecao.clear();
        }
        self.aba = aba;
        self.painel_filtro = None;
        self.painel_pedido = None;
        self.busca_vod.clear();
        self.foco_vod = 0;
        self.serie_aberta = None;
        self.foco_fila = 0;
        self.explorar = false;
        self.heroi = None;
        self.episodios_no_player = false;
        // As fileiras de destaque abrem as páginas do acervo e a busca.
        let com_destaques = matches!(aba, Aba::Inicio | Aba::OnDemand | Aba::Buscar | Aba::Novelas | Aba::Kids) || aba.de_tipo();
        if com_destaques && self.filas.is_empty() && !self.carregando_filas {
            self.carregando_filas = true;
            let emissor = self.emissor.clone();
            std::thread::spawn(move || {
                let _ = emissor.send(Recado::Destaques(destaques::filas()));
            });
        } else if com_destaques && !self.carregando_filas && self.filas_conferidas.elapsed() > Duration::from_secs(60) {
            // Já tem o que mostrar: confere novidade por trás e só troca se mudou.
            self.filas_conferidas = Instant::now();
            let emissor = self.emissor.clone();
            std::thread::spawn(move || {
                if let Some(novas) = destaques::novidades() {
                    let _ = emissor.send(Recado::Destaques(novas));
                }
            });
        }
        if com_destaques && addons::tem_ativo() && !self.descoberta_pedida {
            self.atualizar_descoberta_addons();
        }
        if matches!(aba, Aba::Inicio | Aba::OnDemand) {
            if self.filas.is_empty() && self.descoberta_addons.is_empty() {
                self.carregando_vod = true;
            }
            // Os cartões de Animes e Doramas do On Demand contam os títulos
            // das coleções: elas vêm por trás, sem trocar de seção.
            if aba == Aba::OnDemand {
                self.pedir_colecoes();
            }
            return;
        }
        if aba == Aba::Radios {
            self.buscar_radios();
            return;
        }
        if matches!(aba, Aba::Buscar | Aba::Ajustes | Aba::Novelas | Aba::Kids | Aba::Novelinhas) {
            return;
        }
        if matches!(aba, Aba::Animes | Aba::Doramas) {
            if let Some(lista) = self.colecoes.get(&(aba as u8)).cloned() {
                self.mostrar_colecao(lista);
                return;
            }
            self.series.clear();
            self.episodios_colecao.clear();
            self.carregando_vod = true;
            let emissor = self.emissor.clone();
            std::thread::spawn(move || {
                let tipo = if aba == Aba::Animes { "animes" } else { "doramas" };
                let _ = emissor.send(Recado::Colecao(aba, vod::colecao(tipo)));
            });
            return;
        }
        if aba == Aba::Eventos {
            // Volta para a tela: a agenda é buscada de novo na hora, se a
            // última busca tem mais de um minuto.
            self.eventos_ao_abrir = true;
            return;
        }
        if aba != Aba::Canais && self.filmes.is_empty() && self.series.is_empty() {
            let letra = self.letra.clone();
            self.letra.clear();
            self.abrir_letra(letra);
        }
    }

    /// A coleção de animes ou de doramas, quando já chegou.
    pub fn colecao(&self, aba: Aba) -> Option<&Vec<(vod::Serie, Vec<vod::Episodio>)>> {
        self.colecoes.get(&(aba as u8))
    }

    /// Quais coleções já chegaram: parte da chave das fileiras.
    pub fn colecoes_carregadas(&self) -> (usize, usize) {
        (
            self.colecao(Aba::Animes).map(|l| l.len()).unwrap_or(0),
            self.colecao(Aba::Doramas).map(|l| l.len()).unwrap_or(0),
        )
    }

    /// "Procurar atualização" dos Ajustes: a mesma procura de toda hora, já.
    pub fn procurar_atualizacao_agora(&mut self) {
        self.aviso = Some(("Procurando versão nova…".into(), Instant::now()));
        let emissor = self.emissor.clone();
        std::thread::spawn(move || {
            let _ = emissor.send(match atualizacao::procurar() {
                Some(v) => Recado::Atualizacao(v),
                None => Recado::SemAtualizacao,
            });
        });
    }

    pub fn buscando_radios(&self) -> bool {
        self.buscando_radios
    }

    /// Baixa animes e doramas que ainda não estão guardados, sem mostrá-los.
    fn pedir_colecoes(&mut self) {
        if self.colecoes_pedidas {
            return;
        }
        self.colecoes_pedidas = true;
        for aba in [Aba::Animes, Aba::Doramas] {
            if self.colecoes.contains_key(&(aba as u8)) {
                continue;
            }
            let emissor = self.emissor.clone();
            std::thread::spawn(move || {
                let tipo = if aba == Aba::Animes { "animes" } else { "doramas" };
                let _ = emissor.send(Recado::Colecao(aba, vod::colecao(tipo)));
            });
        }
    }

    // MARK: - Rádios

    /// A lista do repositório por trás; a guardada já está na tela.
    fn buscar_radios(&mut self) {
        if self.buscando_radios {
            return;
        }
        self.buscando_radios = true;
        let emissor = self.emissor.clone();
        std::thread::spawn(move || {
            if let Some(lista) = radios::baixar() {
                let _ = emissor.send(Recado::Radios(lista));
            }
        });
    }

    /// Toca a rádio no mpv do vídeo, só com o som. O que tocava para.
    /// Uma novelinha: os episódios numa playlist do mpv, do primeiro (ou do
    /// que se pede) até o fim. O vídeo em pé fica centralizado, com faixas
    /// pretas dos lados; no fim de um episódio o seguinte entra sozinho.
    pub fn tocar_novelinha(&mut self, id: &str, ep: u32) {
        let Some(n) = self.novelinhas.por_id(id).cloned() else { return };
        let Some(lista) = self.novelinhas.playlist(&n, ep) else {
            self.aviso = Some(("Não consegui montar a lista de episódios".into(), Instant::now()));
            return;
        };
        self.sair_da_multi_tela();
        if self.tocando_vod.is_some() {
            self.guardar_progresso(true);
            self.tocando_vod = None;
        }
        self.parar_radio();
        self.tocando = None;
        self.canal_parado = None;
        let Some(mpv) = self.mpv.as_ref() else {
            self.aviso = Some(("O player não abriu".into(), Instant::now()));
            return;
        };
        mpv.tocar(&lista.to_string_lossy(), None, None);
        mpv.pausa(false);
        self.pausado = false;
        self.novelinha_tocando = Some((n.id.clone(), ep.max(1)));
        self.aviso = Some((format!("{} · episódio {} de {} · N passa ao próximo", n.titulo, ep.max(1), n.episodios), Instant::now()));
        self.versao_dados = self.versao_dados.wrapping_add(1);
        self.abrir_secao(Aba::Canais);
    }

    pub fn tocar_radio(&mut self, radio: radios::Radio) {
        self.novelinha_tocando = None;
        self.sair_da_multi_tela();
        if self.tocando_vod.is_some() {
            self.guardar_progresso(true);
            self.tocando_vod = None;
        }
        self.tocando = None;
        self.canal_parado = None;
        let Some(mpv) = self.mpv.as_ref() else {
            self.aviso = Some(("O player não abriu: a rádio não tem como tocar".into(), Instant::now()));
            return;
        };
        mpv.tocar_ao_vivo(&radio.url, None, None);
        mpv.pausa(false);
        self.pausado = false;
        radios::ouviu(&radio.nome);
        self.versao_dados = self.versao_dados.wrapping_add(1);
        self.radio = Some(TocandoRadio {
            nome: radio.nome,
            url: radio.url,
            logo: radio.logo,
            desde: Instant::now(),
            confirmado: false,
        });
    }

    pub fn parar_radio(&mut self) {
        if self.radio.take().is_some() {
            if let Some(mpv) = self.mpv.as_ref() {
                mpv.parar();
            }
        }
    }

    // MARK: - Fichas do destaque

    /// Pede a ficha de um título para o destaque do topo, uma vez só.
    pub fn pedir_ficha_do_destaque(&mut self, titulo: &str, serie: bool) {
        if ficha::conhecida(titulo, serie).is_some() {
            return;
        }
        let chave = format!("{serie}|{titulo}");
        if !self.fichas_pedidas.insert(chave) {
            return;
        }
        let Some(id) = self.id_tmdb_de(titulo, serie) else { return };
        let (titulo, emissor) = (titulo.to_string(), self.emissor.clone());
        std::thread::spawn(move || {
            ficha::baixar(&titulo, serie, id);
            let _ = emissor.send(Recado::FichaDoDestaque);
        });
    }

    /// Os episódios de uma temporada pelo TMDB: nome, sinopse e imagem.
    pub fn pedir_temporada(&mut self, serie: &str, temporada: u32) -> Option<Vec<ficha::EpisodioTmdb>> {
        let id = self.id_tmdb_de(serie, true)?;
        if let Some(lista) = ficha::temporada_conhecida(id, temporada) {
            return Some(lista);
        }
        if self.temporadas_pedidas.insert((id, temporada)) {
            let emissor = self.emissor.clone();
            std::thread::spawn(move || {
                ficha::temporada(id, temporada);
                let _ = emissor.send(Recado::Temporada);
            });
        }
        None
    }

    /// O acervo cobre a tela inteira: o que estava tocando para de vez, em
    /// vez de seguir por trás gastando rede, processador e som.
    fn parar_o_que_toca(&mut self) {
        self.sair_da_multi_tela();
        if self.tocando_vod.is_some() {
            self.guardar_progresso(true);
            self.tocando_vod = None;
        } else if let Some(t) = self.tocando.take() {
            self.canal_parado = self.canais.get(t.canal).map(|c| c.nome.clone());
        } else {
            return;
        }
        telemetria::parou();
        if let Some(mpv) = self.mpv.as_ref() {
            mpv.parar();
        }
    }

    /// Volta ao canal que `parar_o_que_toca` parou, se nada mais começou.
    fn retomar_canal_parado(&mut self) {
        let Some(nome) = self.canal_parado.take() else { return };
        if self.tocando.is_some() || self.tocando_vod.is_some() {
            return;
        }
        if let Some(indice) = self.canais.iter().position(|c| c.nome == nome) {
            self.foco = indice;
            self.tocar(indice, 0, true);
        }
    }

    // MARK: - Multi tela

    /// Abre a segunda tela. A tela nova fica em foco, vazia, com a lista
    /// aberta: o próximo canal escolhido vai para ela. A que já tocava segue
    /// à esquerda, sem som.
    pub fn entrar_na_multi_tela(&mut self) {
        if self.outra_tela.is_some() || self.mpv.is_none() {
            return;
        }
        if self.tocando_vod.is_some() {
            self.aviso = Some(("A multi tela é para os canais ao vivo".into(), Instant::now()));
            return;
        }
        let nova = match self.mpv_reserva.take() {
            Some(mpv) => mpv,
            None => match mpv::Mpv::novo(&caminho_do_mpv()) {
                Ok(mpv) => std::sync::Arc::new(mpv),
                Err(erro) => {
                    telemetria::erro(erro);
                    self.aviso = Some(("Não deu para abrir a segunda tela".into(), Instant::now()));
                    return;
                }
            },
        };
        let Some(antiga) = self.mpv.replace(nova) else { return };
        let tocando = self.tocando.take();
        self.outra_tela = Some(OutraTela { mpv: antiga, tocando });
        self.foco_a_direita = true;
        self.aplicar_upscaling();
        self.aplicar_audio_inteligente();
        self.aplicar_zero_delay();
        self.ajustar_som_das_telas();
        self.aba = Aba::Canais;
        self.lista_aberta = true;
        self.guia_aberto = false;
        self.aviso = Some(("Multi tela: escolha o canal da segunda tela".into(), Instant::now()));
    }

    /// Fecha a tela que não está em foco; a em foco ocupa a janela de novo.
    pub fn sair_da_multi_tela(&mut self) {
        let Some(outra) = self.outra_tela.take() else { return };
        outra.mpv.parar();
        self.mpv_reserva = Some(outra.mpv);
        self.foco_a_direita = false;
        // Uma tela só: o som do Connect volta para ela (a não ser que o
        // celular tenha calado o computador).
        if connect::tv_audio() != "mute" {
            connect::definir_tv_audio("0");
        }
        self.ajustar_som_das_telas();
    }

    /// Põe em foco a outra tela: o som, o teclado e a lista passam para ela.
    pub fn trocar_tela_em_foco(&mut self) {
        let Some(outra) = self.outra_tela.as_mut() else { return };
        let Some(atual) = self.mpv.as_mut() else { return };
        std::mem::swap(atual, &mut outra.mpv);
        std::mem::swap(&mut self.tocando, &mut outra.tocando);
        self.foco_a_direita = !self.foco_a_direita;
        if let Some(t) = self.tocando.as_ref() {
            self.foco = t.canal;
        }
        // O som segue a tela em foco, a não ser que um celular esteja ouvindo
        // uma delas e tenha escolhido qual fica aqui (ou calado o computador).
        if !connect::som_no_celular() && connect::tv_audio() != "mute" {
            connect::definir_tv_audio(if self.foco_a_direita { "1" } else { "0" });
        }
        self.ajustar_som_das_telas();
        self.letreiro_ate = Instant::now() + SUMIR_LETREIRO;
    }

    /// Só uma tela tem som: duas transmissões falando juntas não servem a
    /// ninguém. É a em foco; com um celular ouvindo pelo Saimo Connect, a que
    /// ele escolheu para ficar aqui ("0" a da esquerda, "1" a da direita), e
    /// nenhuma quando ele calou o computador.
    fn ajustar_som_das_telas(&self) {
        let escolha = connect::tv_audio();
        let (foco, outra) = match (escolha.as_str(), self.outra_tela.is_some()) {
            ("mute", _) => (false, false),
            (_, false) => (true, false),
            (lado, true) if connect::som_no_celular() => {
                let foco_e = if self.foco_a_direita { "1" } else { "0" };
                (lado == foco_e, lado != foco_e)
            }
            _ => (true, false),
        };
        if let Some(mpv) = self.mpv.as_ref() {
            mpv.volume(self.volume);
            mpv.mudo(self.mudo || !foco);
        }
        if let Some(o) = self.outra_tela.as_ref() {
            o.mpv.volume(self.volume);
            o.mpv.mudo(self.mudo || !outra);
        }
    }

    /// A tela fora de foco cuida das fontes dela como a principal: a que não
    /// abre ou cai dá lugar à seguinte do mesmo canal.
    fn cuidar_da_outra_tela(&mut self) {
        let Some(outra) = self.outra_tela.as_mut() else { return };
        let avisos: Vec<mpv::Aviso> = outra.mpv.avisos().collect();
        let mut trocar = avisos.iter().any(|a| matches!(a, mpv::Aviso::Falhou | mpv::Aviso::Fim));
        if avisos.contains(&mpv::Aviso::Tocando) {
            if let Some(t) = outra.tocando.as_mut() {
                t.confirmado = true;
            }
        }
        if let Some(t) = outra.tocando.as_ref() {
            trocar |= !t.confirmado && t.desde.elapsed() > ESPERA_DA_FONTE;
        }
        if !trocar {
            return;
        }
        let Some(t) = outra.tocando.take() else { return };
        let Some(canal) = self.canais.get(t.canal) else { return };
        match canal.fontes.get(t.fonte + 1) {
            Some(fonte) => {
                outra.mpv.tocar_ao_vivo(&fonte.url, fonte.referer.as_deref(), fonte.agente.as_deref());
                outra.tocando = Some(Tocando { canal: t.canal, fonte: t.fonte + 1, desde: Instant::now(), confirmado: false, falhas: 0, volta: 0 });
                self.ajustar_som_das_telas();
            }
            None => {
                outra.mpv.parar();
                self.aviso = Some((format!("{}: nenhuma fonte abriu na outra tela", canal.nome), Instant::now()));
            }
        }
    }

    fn mudar_volume(&mut self, passo: i32) {
        self.volume = (self.volume + passo).clamp(0, 130);
        self.ajustar_som_das_telas();
        self.aviso = Some((format!("volume {}%", self.volume), Instant::now()));
    }

    pub fn favoritar(&mut self, canal: String) {
        let removido = if let Some(pos) = self.favoritos.iter().position(|f| *f == canal) {
            self.favoritos.remove(pos);
            true
        } else {
            self.favoritos.push(canal.clone());
            false
        };
        remocoes::anotar_canal(&canal, removido);
        gravar_favoritos(&self.favoritos);
        self.reordenar();
        self.mandar_dados();
    }
}

impl App {
    /// A abertura animada. Devolve `true` enquanto ela cobre a janela: aí o
    /// app não é desenhado nem ouve o teclado — a tecla que pula a abertura
    /// não pode, de quebra, trocar de canal.
    fn cuidar_da_abertura(&mut self, ctx: &egui::Context) -> bool {
        let Some(a) = self.abertura.as_mut() else { return false };
        let cobria = a.cobrindo();
        if cobria {
            let pulou = ctx.input(|i| {
                i.pointer.any_click()
                    || i.events.iter().any(|e| matches!(e, egui::Event::Key { pressed: true, .. }))
            });
            if pulou {
                a.pular();
            }
        }
        let segue = a.andar();
        let cobrindo = a.cobrindo();
        ctx.request_repaint();
        if cobrindo {
            tela::abertura(ctx, a.mpv.clone().filter(|_| a.com_quadro()), a.veu());
            return true;
        }
        if !segue {
            self.abertura = None;
        }
        if cobria {
            // Saiu da frente agora: o último canal, que esperava, entra.
            self.voltar_ao_ultimo_canal();
        }
        false
    }
}

/// Se o programa foi aberto de dentro do ZIP, sem descompactar.
///
/// Clicando no executável dentro da janela do compactador, o Windows copia só
/// ele para uma pasta temporária e deixa o resto para trás — a libmpv-2.dll
/// fica no ZIP, e o vídeo não tem como abrir. O caminho denuncia: ele passa
/// por uma pasta que termina em ".zip", dentro do Temp do usuário.
///
///   C:\Users\...\AppData\Local\Temp\<código>_SaimoTV-Windows.zip\SaimoTV\
///
/// Vale a pena reconhecer isso em vez de só dizer que falta um arquivo: quem
/// abriu assim não fez nada de errado, e a saída é uma frase, não uma caçada.
pub fn aberto_de_dentro_do_zip() -> bool {
    let Ok(exe) = std::env::current_exe() else { return false };
    let Some(pasta) = exe.parent() else { return false };
    let caminho = pasta.to_string_lossy().to_ascii_lowercase();
    let dentro_de_zip = pasta
        .ancestors()
        .filter_map(|p| p.file_name())
        .any(|nome| nome.to_string_lossy().to_ascii_lowercase().ends_with(".zip"));
    // O Temp sozinho não basta: há quem descompacte ali de propósito.
    dentro_de_zip || caminho.contains("\\temp\\") && caminho.contains(".zip")
}

/// A pasta de onde o programa está rodando, para mostrar no aviso.
pub fn pasta_do_programa() -> String {
    std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(|p| p.display().to_string()))
        .unwrap_or_default()
}

/// No Windows a biblioteca vai no pacote, ao lado do executável. No Linux vale
/// a que veio no pacote (AppImage: `lib/` ao lado do programa) e, sem ela, a do
/// sistema, achada pelo próprio carregador. O AppImage leva a libmpv.so.1 do
/// Ubuntu 22.04, para rodar também em distros mais velhas. No Mac (só para testar a interface
/// antes de publicar) vale a do Homebrew.
pub fn caminho_do_mpv() -> std::path::PathBuf {
    if let Ok(escolhido) = std::env::var("SAIMO_MPV") {
        return std::path::PathBuf::from(escolhido);
    }
    if cfg!(target_os = "linux") {
        let do_pacote = std::env::current_exe().ok().and_then(|exe| {
            let pasta = exe.parent()?.to_path_buf();
            ["../lib", "lib", "."]
                .iter()
                .flat_map(|sub| ["libmpv.so.2", "libmpv.so.1"].map(|nome| pasta.join(sub).join(nome)))
                .find(|p| p.exists())
        });
        // Nome sem pasta: o dlopen procura onde o sistema guarda as bibliotecas
        // (libmpv2 no Debian/Ubuntu/Fedora; libmpv.so.1 nas distros mais velhas).
        return do_pacote.unwrap_or_else(|| {
            let sistema = ["libmpv.so.2", "libmpv.so.1", "libmpv.so"];
            let achada = sistema.iter().find(|nome| unsafe { libloading::Library::new(**nome) }.is_ok());
            std::path::PathBuf::from(achada.copied().unwrap_or("libmpv.so.2"))
        });
    }
    if cfg!(windows) {
        std::env::current_exe()
            .ok()
            .and_then(|exe| exe.parent().map(|p| p.join("libmpv-2.dll")))
            .unwrap_or_else(|| std::path::PathBuf::from("libmpv-2.dll"))
    } else {
        [
            "/opt/homebrew/lib/libmpv.dylib",
            "/opt/homebrew/opt/mpv/lib/libmpv.dylib",
            "/usr/local/lib/libmpv.dylib",
        ]
            .iter()
            .map(std::path::PathBuf::from)
            .find(|p| p.exists())
            .unwrap_or_else(|| std::path::PathBuf::from("libmpv.dylib"))
    }
}

/// Conferência visual sem depender de quem está na frente da tela:
/// `SAIMO_FOTO=arquivo.png` salva a própria janela depois de alguns segundos e
/// fecha. `SAIMO_FOTO_TELA` escolhe o que mostrar (filmes, series, eventos, guia,
/// atalhos). Não faz nada sem a variável.
fn foto_de_teste(app: &mut App, ctx: &egui::Context) {
    let Ok(destino) = std::env::var("SAIMO_FOTO") else { return };
    static INICIO: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();
    static PEDIDA: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    let inicio = *INICIO.get_or_init(Instant::now);
    ctx.request_repaint_after(Duration::from_millis(200));

    let espera = std::env::var("SAIMO_FOTO_ESPERA").ok().and_then(|v| v.parse().ok()).unwrap_or(18);
    // SAIMO_FOTO_TECLAS=Right,Right,Down: uma tecla por segundo, a partir de
    // dois segundos depois de escolher a tela (conferir navegação sem teclado).
    if let Ok(teclas) = std::env::var("SAIMO_FOTO_TECLAS") {
        static APERTADAS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let lista: Vec<&str> = teclas.split(',').map(str::trim).filter(|t| !t.is_empty()).collect();
        let antes: u64 = std::env::var("SAIMO_FOTO_ANTES").ok().and_then(|v| v.parse().ok()).unwrap_or(3);
        let feitas = APERTADAS.load(std::sync::atomic::Ordering::SeqCst);
        if feitas < lista.len() && inicio.elapsed() > Duration::from_secs(antes + 2 + feitas as u64) {
            if let Some(key) = egui::Key::from_name(lista[feitas]) {
                ctx.input_mut(|i| {
                    i.events.push(egui::Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers: Default::default() });
                    i.keys_down.insert(key);
                });
            }
            APERTADAS.store(feitas + 1, std::sync::atomic::Ordering::SeqCst);
        }
    }
    // SAIMO_FOTO_ORIGEM=saimo|lista:<id>|addon:<manifesto>: o filtro Origem, logo depois da tela.
    static ORIGEM_POSTA: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    if let Ok(o) = std::env::var("SAIMO_FOTO_ORIGEM") {
        let antes: u64 = std::env::var("SAIMO_FOTO_ANTES").ok().and_then(|v| v.parse().ok()).unwrap_or(3);
        if inicio.elapsed() > Duration::from_secs(antes + 2) && !ORIGEM_POSTA.swap(true, std::sync::atomic::Ordering::SeqCst) {
            app.escolher_origem(Some(o));
        }
    }
    static ESCOLHIDA: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    let antes = std::env::var("SAIMO_FOTO_ANTES").ok().and_then(|v| v.parse().ok()).unwrap_or(3);
    if inicio.elapsed() > Duration::from_secs(antes) && !ESCOLHIDA.swap(true, std::sync::atomic::Ordering::SeqCst) {
        if std::env::var("SAIMO_FOTO_SEM_LISTAS").is_ok() {
            // Só para fotografar o estado vazio: desliga as duas listas.
            app.aplicar_listas(vec![(listas::Lista::Canais, None), (listas::Lista::Filmes, None)]);
        }
        // SAIMO_FOTO_LISTA=<link>: adiciona uma lista de teste antes da foto.
        if let Ok(link) = std::env::var("SAIMO_FOTO_LISTA") {
            if let Err(e) = app.minhas_adicionar(&link, "Lista de teste") {
                eprintln!("lista de teste: {e:?}");
            }
        }
        // SAIMO_FOTO_LIMPO: sem boas-vindas nem caixa da conta por cima.
        if std::env::var("SAIMO_FOTO_LIMPO").is_ok() {
            app.boas_vindas = false;
            app.conta.aberta = false;
        }
        match std::env::var("SAIMO_FOTO_TELA").unwrap_or_default().as_str() {
            "inicio" => app.abrir_secao(Aba::Inicio),
            "perfis" => app.perfis_tela = Some(tela::perfis::Estado::novo(false, false)),
            "perfis-gerenciar" => app.perfis_tela = Some(tela::perfis::Estado::novo(false, true)),
            "ondemand" => app.abrir_secao(Aba::OnDemand),
            "filmes" => app.abrir_secao(Aba::Filmes),
            "series" => app.abrir_secao(Aba::Series),
            "tudo" => app.abrir_grade(Aba::OnDemand, None),
            "filtro" => app.abrir_grade(Aba::OnDemand, Some(tela::Filtro::Colecao)),
            "explorar" => {
                app.abrir_secao(Aba::Filmes);
                app.explorar = true;
            }
            "eventos" => app.abrir_secao(Aba::Eventos),
            "radios" => app.abrir_secao(Aba::Radios),
            "favoritos" => app.abrir_secao(Aba::Favoritos),
            "buscar" => {
                app.boas_vindas = false;
                app.conta.aberta = false;
                // SAIMO_FOTO_FILMES=https://…/: acervo só para a foto.
                if let Ok(base) = std::env::var("SAIMO_FOTO_FILMES") {
                    app.aplicar_listas(vec![(listas::Lista::Filmes, Some(base))]);
                }
                app.abrir_secao(Aba::Buscar);
                app.busca_vod = std::env::var("SAIMO_FOTO_BUSCA").unwrap_or_else(|_| "amor".into());
            }
            "ajustes" => app.abrir_secao(Aba::Ajustes),
            "boas-vindas" => {
                app.abrir_secao(Aba::Ajustes);
                app.boas_vindas = true;
            }
            "conta" => {
                app.abrir_secao(Aba::Ajustes);
                app.conta.abrir();
            }
            "conta-senha" => {
                app.abrir_secao(Aba::Ajustes);
                app.conta.abrir();
                app.conta.com_senha = true;
                app.conta.email_form = std::env::var("SAIMO_FOTO_EMAIL").unwrap_or_default();
                app.conta.senha_form = std::env::var("SAIMO_FOTO_SENHA").unwrap_or_default();
                if !app.conta.senha_form.is_empty() {
                    app.conta.entrar_com_senha(std::env::var("SAIMO_FOTO_CRIAR").is_ok());
                }
            }
            "minhas-listas" => {
                app.boas_vindas = false;
                app.abrir_secao(Aba::Ajustes);
                app.abrir_minhas_listas();
            }
            "favoritos-vazio" => app.abrir_secao(Aba::Favoritos),
            "aovivo" => {
                app.boas_vindas = false;
                // SAIMO_FOTO_CANAIS=https://…/: lista de canais só para a foto.
                if let Ok(base) = std::env::var("SAIMO_FOTO_CANAIS") {
                    app.aplicar_listas(vec![(listas::Lista::Canais, Some(base))]);
                }
                app.abrir_secao(Aba::Canais);
                app.conta.aberta = false;
                app.lista_aberta = true;
            }
            "aovivo-busca" => {
                app.lista_aberta = true;
                app.busca = std::env::var("SAIMO_FOTO_BUSCA").unwrap_or_default();
            }
            "aovivo-sem-lista" => app.lista_aberta = false,
            "serie" => {
                let titulo = std::env::var("SAIMO_FOTO_TITULO").unwrap_or_else(|_| "Ted Lasso".into());
                if let Some(a) = app.acervo.iter().find(|a| a.titulo == titulo && a.serie).cloned() {
                    app.abrir_secao(Aba::Series);
                    app.abrir_item(ItemNaTela { titulo: a.titulo, detalhe: a.ano, serie: true, letra: a.letra });
                }
            }
            "player" => {
                // Só a cara do player, sem vídeo: um episódio de mentira.
                app.boas_vindas = false;
                app.conta.aberta = false;
                app.aba = Aba::Canais;
                app.lista_aberta = false;
                app.tocando_vod = Some(TocandoVod {
                    titulo: "Ted Lasso · T1 E2".into(),
                    urls: vec!["https://exemplo/video.m3u8".into()],
                    fonte: 0,
                    desde: Instant::now(),
                    confirmado: true,
                    episodio: Some(EpisodioTocando { serie: "Ted Lasso".into(), temporada: 1, numero: 2, versao: "dub".into(),
                        lista: (1..=10).map(|n| vod::Episodio { temporada: 1, numero: n, versao: "dub".into(), urls: Vec::new() }).collect() }),
                    marcas: None,
                    legendas: Vec::new(),
                    legenda_escolhida: None,
                    legenda_atraso: 0.0,
                    legenda_aviso: None,
                    visto: (0.0, 0.0),
                    proximo_desde: None,
                    proximo_dispensado: false,
                    cabecalhos: Vec::new(),
                    binge_group: None,
                    addon_id: None,
                    addon_tmdb: None,
                    addon_imdb: None,
                    addon_extra_id: None,
                });
                app.episodios_no_player = std::env::var("SAIMO_FOTO_EPISODIOS").is_ok();
                app.pedir_ficha_do_destaque("Ted Lasso", true);
            }
            "guia" => app.guia_aberto = true,
            "atalhos" => app.ajuda_aberta = true,
            "ficha" => {
                app.abrir_secao(Aba::Inicio);
                let titulo = std::env::var("SAIMO_FOTO_TITULO").unwrap_or_else(|_| "Ted Lasso".into());
                let serie = std::env::var("SAIMO_FOTO_FILME").is_err();
                let item = ItemNaTela { titulo: titulo.clone(), detalhe: String::new(), serie, letra: String::new() };
                app.abrir_ficha(titulo, serie, Destino::Item(item));
            }
            _ => {}
        }
    }
    if inicio.elapsed() > Duration::from_secs(espera) {
        app.mostrar_controles();
        if !PEDIDA.swap(true, std::sync::atomic::Ordering::SeqCst) {
            ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(egui::UserData::default()));
        }
    }
    let imagem = ctx.input(|i| {
        i.events.iter().find_map(|e| match e {
            egui::Event::Screenshot { image, .. } => Some(image.clone()),
            _ => None,
        })
    });
    if let Some(imagem) = imagem {
        let [w, h] = imagem.size;
        let bytes: Vec<u8> = imagem.pixels.iter().flat_map(|c| c.to_array()).collect();
        if let Some(buffer) = image::RgbaImage::from_raw(w as u32, h as u32, bytes) {
            let _ = buffer.save(&destino);
        }
        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
    }
}

/// O ano que o item traz no detalhe ou colado no nome "(2024)".
fn ano_do_item(i: &ItemNaTela) -> u32 {
    i.detalhe
        .get(..4)
        .and_then(|a| a.parse::<u32>().ok())
        .or_else(|| {
            let t = i.titulo.trim_end();
            t.ends_with(')').then_some(t.len()).filter(|n| *n >= 6).and_then(|n| t.get(n - 5..n - 1)?.parse().ok())
        })
        // "Blade Runner 2049" não é de 2049.
        .filter(|a| (1900..=2027).contains(a))
        .unwrap_or(0)
}

/// O nome sem o "(2024)" do fim.
fn sem_ano_no_fim(t: &str) -> String {
    let t = t.trim_end();
    match t.rfind(" (") {
        Some(i) if t.ends_with(')') && t.len() - i == 7 => t[..i].to_string(),
        _ => t.to_string(),
    }
}

fn ler_favoritos() -> Vec<String> {
    ler_lista("favoritos.txt")
}

fn gravar_favoritos(favoritos: &[String]) {
    gravar_lista("favoritos.txt", favoritos);
}

/// Lista de texto do programa; as de perfil (favoritos, último canal...) vêm da pasta do perfil ativo.
pub fn ler_lista(nome: &str) -> Vec<String> {
    std::fs::read_to_string(perfis::caminho(nome))
        .map(|t| t.lines().map(str::to_string).filter(|l| !l.is_empty()).collect())
        .unwrap_or_default()
}

fn gravar_lista(nome: &str, itens: &[String]) {
    let _ = std::fs::write(perfis::caminho(nome), itens.join("\n"));
}

/// A janela abre com 1280×720 pontos; num notebook de 1366×768 com escala de
/// 125% ou 150% isso passa do tamanho da tela e a parte de baixo (onde ficam os
/// botões) some para fora. Nos primeiros quadros, se não couber, maximiza.
fn janela_cabe_na_tela(ctx: &egui::Context) {
    static FEITO: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    static QUADROS: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    if FEITO.load(std::sync::atomic::Ordering::Relaxed) || std::env::var("SAIMO_FOTO").is_ok() {
        return;
    }
    let n = QUADROS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let (monitor, janela) = ctx.input(|i| (i.viewport().monitor_size, i.viewport().outer_rect));
    if let (Some(m), Some(j)) = (monitor, janela) {
        FEITO.store(true, std::sync::atomic::Ordering::Relaxed);
        if j.width() > m.x || j.height() > m.y - 40.0 || j.min.y < 0.0 || j.max.y > m.y {
            ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(true));
        }
    } else if n > 30 {
        FEITO.store(true, std::sync::atomic::Ordering::Relaxed);
    }
}

impl eframe::App for App {
    fn raw_input_hook(&mut self, _ctx: &egui::Context, raw_input: &mut egui::RawInput) {
        for key in self.teclas_do_celular.drain(..) {
            for pressed in [true, false] {
                raw_input.events.push(egui::Event::Key {
                    key,
                    physical_key: None,
                    pressed,
                    repeat: false,
                    modifiers: egui::Modifiers::NONE,
                });
            }
        }
    }

    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        if self.abertura.is_some() {
            let [r, g, b] = abertura::MARINHO;
            return [r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0, 1.0];
        }
        [0.0, 0.0, 0.0, 1.0]
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = &ui.ctx().clone();
        {
            static PRIMEIRO: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
            if !PRIMEIRO.swap(true, std::sync::atomic::Ordering::Relaxed) {
                diagnostico::etapa("primeiro quadro desenhado");
            }
        }
        janela_cabe_na_tela(ctx);
        brilho::antes_do_quadro(ctx);
        self.cuidar_dos_recados(ctx);
        self.cuidar_dos_addons();
        self.cuidar_da_busca_de_pessoas(ctx);
        self.cuidar_dos_eventos(ctx);
        self.cuidar_do_mpv(ctx);
        self.cuidar_do_connect(ctx);
        self.cuidar_da_midia();
        if self.cuidar_da_abertura(ctx) {
            self.baixar_logos_pendentes();
            return;
        }
        // Com 2 ou mais perfis, a partida pergunta quem está assistindo.
        if !self.boas_vindas && perfis::deve_escolher_ao_abrir() {
            perfis::marcar_escolhido();
            self.perfis_tela = Some(tela::perfis::Estado::novo(true, false));
        }
        // Perfil criado, editado ou apagado: o celular conectado fica com os mesmos perfis.
        let mudou = perfis::MUDOU.load(std::sync::atomic::Ordering::Relaxed);
        if mudou != self.perfis_mandados {
            self.perfis_mandados = mudou;
            self.mandar_dados();
        }
        self.janela_regionais(ctx);
        self.janela_guias(ctx);
        if self.perfis_tela.is_none() {
            self.teclado(ctx);
        }
        self.baixar_logos_pendentes();

        foto_de_teste(self, ctx);
        // Um erro de programação ao desenhar uma tela (um corte de texto no meio
        // de uma letra acentuada, uma conta fora da lista) não pode fechar o
        // app: o pânico dentro do laço de eventos do Windows aborta o processo
        // sem aviso. Aqui o quadro é descartado, a queda vai para falhas.txt e o
        // app volta para a tela principal; só se ela também cair é que o erro sobe.
        let desenho = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| tela::desenhar(self, ui)));
        brilho::desenhar(ctx);
        match desenho {
            Ok(()) => self.quadros_com_falha = 0,
            Err(erro) => {
                self.quadros_com_falha = self.quadros_com_falha.saturating_add(1);
                diagnostico::etapa(&format!("tela {:?} caiu ao desenhar (quadro {})", self.aba, self.quadros_com_falha));
                if self.quadros_com_falha >= 3 {
                    std::panic::resume_unwind(erro);
                }
                let destino = if self.aba == Aba::Canais { Aba::Inicio } else { Aba::Canais };
                self.explorar = false;
                self.serie_aberta = None;
                self.ficha_aberta = None;
                self.aba = destino;
                self.aviso = Some(("Essa tela teve um problema e foi fechada. Já anotamos o erro.".into(), Instant::now()));
                ctx.request_repaint();
            }
        }
        if let Some(a) = self.abertura.as_ref() {
            tela::veu_da_abertura(ctx, a.veu());
        }

        if self.pip {
            self.interacao_janelinha_pip(ui, ctx);
        }

        // Capa e logo pedidos durante o desenho só chegam no quadro seguinte:
        // sem este pedido de redesenho, a lista ficaria parada até alguém mexer.
        if !self.pedidos_de_logo.is_empty() {
            ctx.request_repaint_after(Duration::from_millis(120));
        }
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.guardar_progresso(true);
        // Fechou o app com mudança não enviada: manda antes de sair (no máximo 5 s).
        if self.conta.logado() {
            let pacote = self.pacote_de_dados();
            self.conta.enviar_ao_fechar(pacote);
        }
        telemetria::fechando();
        diagnostico::encerrar();
    }
}

mod epg;
mod vod;
mod tela;
mod eventos;


/// Um nome de título de verdade tem algo além do ano entre parênteses.
pub fn tem_nome(titulo: &str) -> bool {
    let sem_ano = match titulo.rfind(" (") {
        Some(i) if titulo.ends_with(')') => &titulo[..i],
        _ if titulo.starts_with('(') && titulo.ends_with(')') => "",
        _ => titulo,
    };
    sem_ano.chars().any(|c| c.is_alphanumeric())
}

#[cfg(test)]
mod testes_nome {
    #[test]
    fn so_ano_nao_e_nome() {
        assert!(!super::tem_nome("(2024)"));
        assert!(super::tem_nome("#Alive (2020)"));
        assert!(super::tem_nome("1917"));
    }
}
