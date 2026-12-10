//! Filmes e séries: o mesmo acervo publicado que o Mac e o celular leem.
//!
//! O catálogo de origem tem 30 MB, então ele vem fatiado por letra (e as séries
//! em pedaços dentro da letra): nenhum download passa de uns 100 KB, e a tela
//! também navega por letra. Cada item guarda "base:resto" em vez do endereço
//! inteiro — as bases vêm no índice.

use std::sync::Mutex;

#[derive(Clone, Debug, Default)]
pub struct Gaveta {
    pub letra: String,
    pub filmes: usize,
}

#[derive(Clone, Debug)]
pub struct Filme {
    pub titulo: String,
    /// Só aparece depois do código (seção Extras).
    pub reservado: bool,
    /// "dub", "leg"… na ordem em que o catálogo publica.
    pub versoes: Vec<(String, Vec<String>)>,
}

#[derive(Clone, Debug)]
pub struct Serie {
    pub titulo: String,
    pub ano: String,
    pedaco: usize,
    pub episodios: usize,
    /// De que acervo veio: `None` o publicado, `Some(pasta)` o de uma lista
    /// do usuário (docs/listas-m3u.md).
    origem: Option<std::path::PathBuf>,
}

impl Serie {
    /// Constrói uma série vinda de catálogos/metadados de addons externos.
    pub fn de_addon(titulo: String, ano: String, episodios: usize) -> Self {
        Self {
            titulo,
            ano,
            pedaco: 0,
            episodios,
            origem: None,
        }
    }
}

#[derive(Clone, Debug)]
pub struct Episodio {
    pub temporada: u32,
    pub numero: u32,
    pub versao: String,
    pub urls: Vec<String>,
}

static BASES: Mutex<Vec<String>> = Mutex::new(Vec::new());

/// Endereço -> qualidade anunciada na lista de origem ("4k", "fhd"…), de `marcas.txt`.
/// Igual ao Mac: a fonte 4K vai primeiro e ganha o selo na troca de fontes.
static QUALIDADES: Mutex<Option<std::collections::HashMap<String, String>>> = Mutex::new(None);

/// A qualidade anunciada de uma fonte (ex.: "4k"), ou nada.
pub fn qualidade(url: &str) -> Option<String> {
    QUALIDADES.lock().unwrap().as_ref().and_then(|m| m.get(url).cloned())
}

/// Selo legível da qualidade: "4K", "Full HD", "HD", "SD" (igual em todos os apps).
pub fn selo(url: &str) -> Option<String> {
    let q = qualidade(url)?;
    Some(match q.as_str() {
        "4k" | "uhd" => "4K",
        "fhd" => "Full HD",
        "hd" => "HD",
        "sd" => "SD",
        "hdr" => "HDR",
        _ => return None,
    }.to_string())
}

/// Ajuste "Fontes 4K": placa de vídeo antiga não decodifica HEVC 4K e o filme engasga.
const ARQUIVO_4K_POR_ULTIMO: &str = "fontes_4k_por_ultimo.txt";

pub fn quatro_k_por_ultimo() -> bool {
    std::fs::read_to_string(crate::catalogo::pasta().join(ARQUIVO_4K_POR_ULTIMO))
        .map(|t| t.trim() == "1")
        .unwrap_or(false)
}

pub fn guardar_quatro_k_por_ultimo(ligado: bool) {
    let _ = std::fs::write(crate::catalogo::pasta().join(ARQUIVO_4K_POR_ULTIMO), if ligado { "1" } else { "0" });
}

/// Ordem de preferência, a mesma do Mac: 4K, FHD/HDR, sem marca (costuma ser 1080p), HD, SD.
/// Com "4K por último" ligado, o 4K vai para o fim e fica só de reserva.
fn posicao_da_qualidade(q: Option<&str>, quatro_k_no_fim: bool) -> u8 {
    match q {
        Some("4k") | Some("uhd") if quatro_k_no_fim => 5,
        Some("4k") | Some("uhd") => 0,
        Some("fhd") | Some("hdr") => 1,
        Some("hd") => 3,
        Some("sd") => 4,
        _ => 2,
    }
}

fn ordenar_por_qualidade(urls: &mut [String]) {
    let mapa = QUALIDADES.lock().unwrap();
    let Some(mapa) = mapa.as_ref() else { return };
    let no_fim = quatro_k_por_ultimo();
    urls.sort_by_key(|u| posicao_da_qualidade(mapa.get(u).map(|s| s.as_str()), no_fim));
}

/// Lê as marcas de qualidade uma vez, depois das bases (os endereços vêm como "base:id").
fn ler_marcas() {
    if QUALIDADES.lock().unwrap().is_some() {
        return;
    }
    let Some(texto) = arquivo_publico("marcas.txt") else { return };
    let mut mapa = std::collections::HashMap::new();
    for linha in texto.lines() {
        let Some((chave, q)) = linha.split_once('\t') else { continue };
        if let Some(endereco) = montar(chave.trim()) {
            mapa.insert(endereco, q.trim().to_lowercase());
        }
    }
    *QUALIDADES.lock().unwrap() = Some(mapa);
}

/// Esquece as bases em memória (o endereço de filmes mudou ou foi apagado).
pub fn esquecer() {
    BASES.lock().unwrap().clear();
}

fn pasta() -> std::path::PathBuf {
    let pasta = crate::catalogo::pasta().join("vod");
    let _ = std::fs::create_dir_all(&pasta);
    pasta
}

/// O índice sempre da rede quando ela responde: cada filme guarda o número da
/// base, então um índice velho com as bases noutra ordem manda todo mundo para
/// o servidor errado. São menos de um kilobyte.
pub fn indice() -> Vec<Gaveta> {
    let mut gavetas = indice_publicado();
    // As listas do usuário somam as contagens de cada letra.
    for (_, pasta) in crate::minhas_listas::acervos_ativos() {
        let Ok(texto) = crate::protegido::ler(pasta.join("indice.txt")) else { continue };
        for linha in texto.lines() {
            let campos: Vec<&str> = linha.split('\t').collect();
            if campos.len() < 3 || campos[0].is_empty() {
                continue;
            }
            let n = campos[1].parse::<usize>().unwrap_or(0) + campos[2].parse::<usize>().unwrap_or(0);
            match gavetas.iter_mut().find(|g| g.letra == campos[0]) {
                Some(g) => g.filmes += n,
                None => gavetas.push(Gaveta { letra: campos[0].to_string(), filmes: n }),
            }
        }
    }
    // "#" primeiro, depois A-Z, como no índice publicado.
    gavetas.sort_by_key(|g| if g.letra == "#" { String::new() } else { g.letra.clone() });
    gavetas
}

/// Há filmes e séries para mostrar (o acervo publicado ou o de alguma lista)?
pub fn tem_acervo() -> bool {
    crate::listas::filmes().is_some() || !crate::minhas_listas::acervos_ativos().is_empty()
}

fn indice_publicado() -> Vec<Gaveta> {
    // Sem endereço de filmes não há pedido de rede nem acervo.
    let Some(base) = crate::listas::filmes() else { return Vec::new() };
    let texto = crate::rede::texto(&format!("{base}indice.txt")).or_else(|| {
        crate::protegido::ler(pasta().join("indice.txt")).ok()
    });
    let Some(texto) = texto else { return Vec::new() };

    let mut bases = Vec::new();
    let mut gavetas = Vec::new();
    for linha in texto.lines() {
        if let Some(resto) = linha.strip_prefix("base:") {
            if let Some((_numero, endereco)) = resto.trim().split_once(' ') {
                bases.push(endereco.trim().to_string());
            }
            continue;
        }
        let campos: Vec<&str> = linha.split('\t').collect();
        if campos.len() >= 3 && !campos[0].is_empty() {
            gavetas.push(Gaveta {
                letra: campos[0].to_string(),
                filmes: campos[1].parse().unwrap_or(0),
            });
        }
    }
    if !bases.is_empty() {
        // Bases novas invalidam as fatias guardadas: elas apontam por número.
        let marca = pasta().join("bases.txt");
        let atual = bases.join("\n");
        let bases_mudaram = crate::protegido::ler(&marca).map(|a| a != atual).unwrap_or(false);
        // O índice muda a cada atualização do acervo (as contagens de cada
        // letra): as fatias e as fichas guardadas são de antes, e sem isto o
        // título novo nunca aparecia, nem a capa dele.
        let indice_mudou = crate::protegido::ler(pasta().join("indice.txt"))
            .map(|a| a != texto)
            .unwrap_or(false);
        if bases_mudaram || indice_mudou {
            limpar_fatias();
        }
        let _ = crate::protegido::gravar(&marca, &atual);
        let _ = crate::protegido::gravar(pasta().join("indice.txt"), &texto);
        *BASES.lock().unwrap() = bases;
        ler_marcas();
    }
    gavetas
}

fn limpar_fatias() {
    let Ok(arquivos) = std::fs::read_dir(pasta()) else { return };
    for arquivo in arquivos.flatten() {
        let nome = arquivo.file_name();
        let nome = nome.to_string_lossy();
        if nome != "bases.txt" && nome != "indice.txt" {
            let _ = std::fs::remove_file(arquivo.path());
        }
    }
}

/// "0:19927" vira o endereço inteiro. Sem a base conhecida, a fonte é
/// descartada: "0:19927" sozinho o player aceitaria como URL e só falharia na
/// hora de tocar.
fn montar(valor: &str) -> Option<String> {
    if valor.starts_with("http") {
        return Some(valor.to_string());
    }
    let (numero, resto) = valor.split_once(':')?;
    let bases = BASES.lock().unwrap();
    let base = bases.get(numero.trim().parse::<usize>().ok()?)?;
    Some(if resto.contains('.') { format!("{base}{resto}") } else { format!("{base}{resto}.mp4") })
}

fn gaveta_do_arquivo(letra: &str) -> String {
    if letra == "#" { "%23".to_string() } else { letra.to_string() }
}

/// O arquivo, do disco quando já foi baixado: o acervo muda de vez em quando e
/// nunca no meio de uma navegação.
/// O mesmo arquivo publicado que o resto do catálogo usa, para quem está fora
/// deste módulo — a lista de gêneros, por exemplo.
pub fn arquivo_publico(nome: &str) -> Option<String> {
    arquivo(nome)
}

/// O arquivo de um acervo: o publicado (`None`) ou o de uma lista.
fn arquivo_de(origem: Option<&std::path::Path>, nome: &str) -> Option<String> {
    match origem {
        None => arquivo(nome),
        Some(pasta) => crate::protegido::ler(pasta.join(crate::acervo_lista::nome_no_disco(nome))).ok(),
    }
}

/// O publicado e o de cada lista ativa.
fn origens() -> Vec<Option<std::path::PathBuf>> {
    let mut todas = vec![None];
    todas.extend(crate::minhas_listas::acervos_ativos().into_iter().map(|(_, p)| Some(p)));
    todas
}

fn arquivo(nome: &str) -> Option<String> {
    let base = crate::listas::filmes()?;
    let local = pasta().join(nome.replace("%23", "hash"));
    if let Ok(texto) = crate::protegido::ler(&local) {
        if !texto.is_empty() {
            return Some(texto);
        }
    }
    let texto = crate::rede::texto(&format!("{base}{nome}"))?;
    if let Some(pai) = local.parent() {
        let _ = std::fs::create_dir_all(pai);
    }
    let _ = crate::protegido::gravar(&local, &texto);
    Some(texto)
}

fn filmes_bruto(letra: &str) -> Vec<Filme> {
    ler_filmes(letra, "filmes")
}

/// Os títulos que só aparecem depois do código, no mesmo formato dos filmes.
fn reservados_bruto(letra: &str) -> Vec<Filme> {
    ler_filmes(letra, "reservado")
}

fn ler_filmes(letra: &str, prefixo: &str) -> Vec<Filme> {
    let nome = format!("{prefixo}-{}.txt", gaveta_do_arquivo(letra));
    // Os reservados são só do acervo publicado.
    let fontes = if prefixo == "filmes" { origens() } else { vec![None] };
    let mut saida: Vec<Filme> = Vec::new();
    let mut varias = false;
    for (i, origem) in fontes.iter().enumerate() {
        let Some(texto) = arquivo_de(origem.as_deref(), &nome) else { continue };
        let lidos = ler_filmes_do_texto(&texto, prefixo);
        if i == 0 || saida.is_empty() {
            saida.extend(lidos);
            continue;
        }
        varias = true;
        // O mesmo título em outro acervo: as fontes dele viram reserva.
        for f in lidos {
            match saida.iter_mut().find(|s| s.titulo == f.titulo) {
                Some(s) => {
                    for (v, urls) in f.versoes {
                        match s.versoes.iter_mut().find(|(sv, _)| *sv == v) {
                            Some((_, su)) => su.extend(urls.into_iter().filter(|u| !su.contains(u)).collect::<Vec<_>>()),
                            None => s.versoes.push((v, urls)),
                        }
                    }
                }
                None => saida.push(f),
            }
        }
    }
    if varias {
        saida.sort_by(|a, b| crate::catalogo::chave_de_ordem(&a.titulo).cmp(&crate::catalogo::chave_de_ordem(&b.titulo)));
    }
    saida
}

fn ler_filmes_do_texto(texto: &str, prefixo: &str) -> Vec<Filme> {
    texto
        .lines()
        .filter_map(|linha| {
            let campos: Vec<&str> = linha.split('\t').collect();
            if campos.len() < 2 || campos[0].is_empty() {
                return None;
            }
            let versoes: Vec<(String, Vec<String>)> = campos[1..]
                .iter()
                .filter_map(|parte| {
                    let (versao, lista) = parte.split_once('=')?;
                    let mut urls = crate::fontes_desativadas::peneirar(
                        lista.split(',').filter_map(montar).collect(),
                    );
                    ordenar_por_qualidade(&mut urls);
                    if urls.is_empty() {
                        None
                    } else {
                        Some((versao.to_string(), urls))
                    }
                })
                .collect();
            if versoes.is_empty() {
                return None;
            }
            Some(Filme { titulo: campos[0].to_string(), reservado: prefixo == "reservado", versoes })
        })
        .collect()
}

fn series_bruto(letra: &str) -> Vec<Serie> {
    let nome = format!("series-{}.txt", gaveta_do_arquivo(letra));
    let mut saida = Vec::new();
    for origem in origens() {
        let Some(texto) = arquivo_de(origem.as_deref(), &nome) else { continue };
        saida.extend(texto.lines().filter_map(|linha| {
            let campos: Vec<&str> = linha.split('\t').collect();
            if campos.len() < 4 || campos[0].is_empty() {
                return None;
            }
            Some(Serie {
                titulo: campos[0].to_string(),
                ano: campos[1].to_string(),
                pedaco: campos[2].parse().unwrap_or(0),
                episodios: campos[3].parse().unwrap_or(0),
                origem: origem.clone(),
            })
        }));
    }
    saida
}

/// Animes e doramas já vêm com todos os episódios no mesmo arquivo.
fn colecao_bruto(tipo: &str) -> Vec<(Serie, Vec<Episodio>)> {
    if tipo != "animes" && tipo != "doramas" {
        return Vec::new();
    }
    let Some(base) = crate::listas::filmes() else { return Vec::new() };
    let nome = format!("redeflix/links-{tipo}.txt");
    let local = pasta().join(&nome);
    let texto = crate::rede::texto(&format!("{base}{nome}")).inspect(|texto| {
        if let Some(pai) = local.parent() { let _ = std::fs::create_dir_all(pai); }
        let _ = crate::protegido::gravar(&local, texto);
    }).or_else(|| crate::protegido::ler(&local).ok());
    let Some(texto) = texto else {
        return Vec::new();
    };
    let mut saida = Vec::new();
    let mut identidade: Option<(String, String)> = None;
    let mut episodios = Vec::new();
    let concluir = |identidade: &mut Option<(String, String)>, episodios: &mut Vec<Episodio>,
                    saida: &mut Vec<(Serie, Vec<Episodio>)>| {
        let Some((titulo, ano)) = identidade.take() else { return };
        if episodios.is_empty() { return; }
        let lista = std::mem::take(episodios);
        saida.push((Serie { titulo, ano, pedaco: 0, episodios: lista.len(), origem: None }, lista));
    };
    for linha in texto.lines() {
        if let Some(cabecalho) = linha.strip_prefix('@') {
            concluir(&mut identidade, &mut episodios, &mut saida);
            let campos: Vec<&str> = cabecalho.split('\t').collect();
            identidade = campos.first().filter(|titulo| !titulo.is_empty()).map(|titulo| {
                ((*titulo).to_string(), campos.get(1).copied().unwrap_or("").to_string())
            });
            continue;
        }
        if identidade.is_none() { continue; }
        let campos: Vec<&str> = linha.split('\t').collect();
        if campos.len() < 4 { continue; }
        let mut urls = crate::fontes_desativadas::peneirar(campos[3].split(',').filter_map(montar).collect());
        if quatro_k_por_ultimo() {
            ordenar_por_qualidade(&mut urls);
        }
        if urls.is_empty() { continue; }
        episodios.push(Episodio {
            temporada: campos[0].parse().unwrap_or(0),
            numero: campos[1].parse().unwrap_or(0),
            versao: campos[2].to_string(), urls,
        });
    }
    concluir(&mut identidade, &mut episodios, &mut saida);
    saida
}

/// Episódios de uma série: baixa só o pedaço em que ela está.
pub fn episodios(letra: &str, serie: &Serie) -> Vec<Episodio> {
    let nome = format!("series-{}-{}.txt", gaveta_do_arquivo(letra), serie.pedaco);
    let Some(texto) = arquivo_de(serie.origem.as_deref(), &nome) else { return Vec::new() };
    let mut saida = Vec::new();
    let mut dentro = false;
    for linha in texto.lines() {
        if let Some(identidade) = linha.strip_prefix('@') {
            if dentro {
                break;
            }
            let campos: Vec<&str> = identidade.split('\t').collect();
            let chunk_ano = campos.get(1).copied().unwrap_or("");
            dentro = campos.first().copied().unwrap_or("") == serie.titulo
                && (chunk_ano == serie.ano || chunk_ano.is_empty() || serie.ano.is_empty());
            continue;
        }
        if !dentro {
            continue;
        }
        let campos: Vec<&str> = linha.split('\t').collect();
        if campos.len() < 4 {
            continue;
        }
        let mut urls = crate::fontes_desativadas::peneirar(campos[3].split(',').filter_map(montar).collect());
        if quatro_k_por_ultimo() {
            ordenar_por_qualidade(&mut urls);
        }
        if urls.is_empty() {
            continue;
        }
        saida.push(Episodio {
            temporada: campos[0].parse().unwrap_or(0),
            numero: campos[1].parse().unwrap_or(0),
            versao: campos[2].to_string(),
            urls,
        });
    }
    saida.sort_by_key(|e| (e.temporada, e.numero));
    saida
}

#[derive(Clone, Debug)]
pub struct Achado {
    pub titulo: String,
    pub serie: bool,
    pub letra: String,
    pub ano: String,
}

/// O acervo inteiro só com nome, tipo e letra (uns 800 KB para trinta mil
/// títulos): dá para procurar em tudo sem baixar tudo.
fn busca_bruto() -> Vec<Achado> {
    origens()
        .into_iter()
        .filter_map(|origem| arquivo_de(origem.as_deref(), "busca.txt"))
        .flat_map(|texto| busca_do_texto(&texto))
        .collect()
}

fn busca_do_texto(texto: &str) -> Vec<Achado> {
    texto
        .lines()
        .filter_map(|linha| {
            let campos: Vec<&str> = linha.split('\t').collect();
            if campos.len() < 3 || campos[0].is_empty() {
                return None;
            }
            Some(Achado {
                titulo: campos[0].to_string(),
                serie: campos[1] == "s",
                letra: campos[2].to_string(),
                ano: campos.get(3).copied().unwrap_or("").to_string(),
            })
        })
        .collect()
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn quatro_k_vai_para_o_fim_so_quando_pedido() {
        let ordem = |no_fim: bool| {
            let mut q = [Some("sd"), Some("4k"), None, Some("fhd"), Some("hd")];
            q.sort_by_key(|q| posicao_da_qualidade(*q, no_fim));
            q
        };
        assert_eq!(ordem(false), [Some("4k"), Some("fhd"), None, Some("hd"), Some("sd")]);
        assert_eq!(ordem(true), [Some("fhd"), None, Some("hd"), Some("sd"), Some("4k")]);
    }

    #[test]
    #[ignore = "usa a rede"]
    fn le_o_acervo_publicado() {
        let gavetas = indice();
        println!("gavetas: {} | primeira: {:?}", gavetas.len(), gavetas.first());
        assert!(gavetas.len() > 20);

        let filmes = filmes("A");
        println!("filmes em A: {}", filmes.len());
        let exemplo = filmes.iter().find(|f| !f.versoes.is_empty()).expect("algum filme");
        println!("{} -> {:?}", exemplo.titulo, exemplo.versoes[0].1.first());
        assert!(exemplo.versoes[0].1[0].starts_with("http"));

        let series = series("A");
        let serie = series.first().expect("alguma série").clone();
        let episodios = episodios("A", &serie);
        println!("série {} ({} episódios no índice): {} lidos, 1º: {:?}",
                 serie.titulo, serie.episodios, episodios.len(),
                 episodios.first().map(|e| (e.temporada, e.numero, e.urls.first().cloned())));
        assert!(!episodios.is_empty());

        let tudo = busca();
        println!("acervo: {} títulos", tudo.len());
        assert!(tudo.len() > 10_000);
    }
}

// ---------- Perfil Kids: o filtro mora aqui, na leitura (contrato em SaimoPlayer/docs/perfis.md) ----------
// Só títulos com classificação conhecida de Livre até a faixa do perfil (`idade_max`, padrão 12; detalhes.txt); sem classificação, escondido.

static CLASSIFICACOES: std::sync::OnceLock<crate::info_titulos::InfoDosTitulos> = std::sync::OnceLock::new();

/// Liberado para o perfil ativo? Fora do Kids, sempre.
pub fn liberado_no_kids(titulo: &str, serie: Option<bool>) -> bool {
    if !crate::perfis::kids_ativo() {
        return true;
    }
    let info = CLASSIFICACOES.get_or_init(crate::info_titulos::baixar);
    let max = crate::perfis::ativo().faixa();
    let ok = |s: bool| info.de(titulo, s).is_some_and(|i| (0..=max).contains(&(i.idade as i32)));
    match serie {
        Some(s) => ok(s),
        None => ok(true) || ok(false),
    }
}

pub fn filmes(letra: &str) -> Vec<Filme> {
    filmes_bruto(letra).into_iter().filter(|f| liberado_no_kids(&f.titulo, Some(false))).collect()
}

pub fn reservados(letra: &str) -> Vec<Filme> {
    if crate::perfis::kids_ativo() {
        return Vec::new();
    }
    reservados_bruto(letra)
}

pub fn series(letra: &str) -> Vec<Serie> {
    series_bruto(letra).into_iter().filter(|s| liberado_no_kids(&s.titulo, Some(true))).collect()
}

pub fn colecao(tipo: &str) -> Vec<(Serie, Vec<Episodio>)> {
    colecao_bruto(tipo).into_iter().filter(|(s, _)| liberado_no_kids(&s.titulo, Some(true))).collect()
}

pub fn busca() -> Vec<Achado> {
    busca_bruto().into_iter().filter(|a| liberado_no_kids(&a.titulo, Some(a.serie))).collect()
}
