//! A mesma lista dos outros aplicativos, baixada do repositório publicado.
//!
//! Formato de `catalogo.txt`: uma chave por linha, `canal:` abre um canal,
//! `fonte:` acrescenta uma fonte, e referer/agente/chave pertencem à fonte
//! imediatamente acima. `restritos.txt` tem os canais que só aparecem depois do
//! código e vem no mesmo formato.

use std::path::PathBuf;

/// Ordem das seções, igual à do Mac, do TV Box e do site.
pub const ORDEM: [&str; 10] = [
    "TV Aberta", "Filmes e Séries", "Esportes", "Notícias", "Infantil",
    "Documentários", "Pluto TV", "24 Horas", "Variedades", "Adulto",
];

#[derive(Clone, Debug)]
pub struct Fonte {
    pub url: String,
    pub qualidade: Option<String>,
    /// O que diferencia a fonte das outras do canal ("Temporada 3"), quando o
    /// catálogo sabe; senão aparece o número.
    pub nome: Option<String>,
    pub referer: Option<String>,
    pub agente: Option<String>,
    /// Par KID:chave do ClearKey. O mpv não monta licença: a fonte é descartada.
    pub chave: Option<String>,
}

#[derive(Clone, Debug)]
pub struct Canal {
    pub nome: String,
    pub logo: Option<String>,
    pub categoria: Option<String>,
    pub fontes: Vec<Fonte>,
}

impl Canal {
    pub fn secao(&self) -> &str {
        match self.categoria.as_deref() {
            Some(c) if !c.is_empty() => c,
            _ => "Outros",
        }
    }
}

pub fn parse(texto: &str) -> Vec<Canal> {
    let mut canais: Vec<Canal> = Vec::new();
    for linha in texto.lines() {
        let linha = linha.trim();
        if linha.is_empty() || linha.starts_with('#') {
            continue;
        }
        let Some((campo, valor)) = linha.split_once(':') else { continue };
        let campo = campo.trim().to_lowercase();
        let valor = valor.trim();
        if valor.is_empty() {
            continue;
        }
        match campo.as_str() {
            "canal" => canais.push(Canal {
                nome: valor.to_string(),
                logo: None,
                categoria: None,
                fontes: Vec::new(),
            }),
            "logo" => {
                if let Some(c) = canais.last_mut() {
                    c.logo = Some(valor.to_string());
                }
            }
            "categoria" => {
                if let Some(c) = canais.last_mut() {
                    c.categoria = Some(valor.to_string());
                }
            }
            "fonte" => {
                if let Some(c) = canais.last_mut() {
                    c.fontes.push(Fonte {
                        url: valor.to_string(),
                        qualidade: None,
                        nome: None,
                        referer: None,
                        agente: None,
                        chave: None,
                    });
                }
            }
            "referer" | "agente" | "chave" | "qualidade" | "nome" => {
                if let Some(f) = canais.last_mut().and_then(|c| c.fontes.last_mut()) {
                    match campo.as_str() {
                        "referer" => f.referer = Some(valor.to_string()),
                        "agente" => f.agente = Some(valor.to_string()),
                        "qualidade" => f.qualidade = Some(valor.to_string()),
                        "nome" => f.nome = Some(valor.to_string()),
                        _ => f.chave = Some(valor.to_string()),
                    }
                }
            }
            _ => {}
        }
    }
    for canal in &mut canais {
        // ClearKey é DASH com licença, que o mpv não monta: a fonte não tocaria
        // e só atrasaria a troca para a próxima.
        canal.fontes.retain(|f| f.chave.is_none());
    }
    canais.retain(|c| !c.fontes.is_empty());
    canais
}

/// Ordena por seção e nome, como nos outros aplicativos, com os favoritos na
/// frente para não precisar procurar.
pub fn ordenar(canais: &mut [Canal], favoritos: &[String]) {
    canais.sort_by(|a, b| {
        let fav = |c: &Canal| !favoritos.iter().any(|f| f == &c.nome);
        let pos = |c: &Canal| ORDEM.iter().position(|o| *o == c.secao()).unwrap_or(ORDEM.len());
        fav(a)
            .cmp(&fav(b))
            .then(pos(a).cmp(&pos(b)))
            .then_with(|| chave_de_ordem(&a.nome).cmp(&chave_de_ordem(&b.nome)))
    });
}

/// "Ó" e "o" lado a lado: sem tirar o acento, a lista fica fora de ordem.
pub fn chave_de_ordem(texto: &str) -> String {
    texto
        .to_lowercase()
        .chars()
        .map(|c| match c {
            'á' | 'à' | 'â' | 'ã' | 'ä' => 'a',
            'é' | 'ê' | 'è' => 'e',
            'í' | 'ì' | 'î' => 'i',
            'ó' | 'ô' | 'õ' | 'ò' => 'o',
            'ú' | 'ù' | 'û' => 'u',
            'ç' => 'c',
            outro => outro,
        })
        .collect()
}

pub fn pasta() -> PathBuf {
    // Linux: ~/.local/share/SaimoTV (ou $XDG_DATA_HOME/SaimoTV), como os outros
    // programas do usuário.
    #[cfg(target_os = "linux")]
    let base = std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share")))
        .unwrap_or_else(std::env::temp_dir);
    #[cfg(not(target_os = "linux"))]
    let base = std::env::var("APPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|_| std::env::temp_dir());
    let pasta = base.join("SaimoTV");
    let _ = std::fs::create_dir_all(&pasta);
    pasta
}

/// Lê do disco o que foi baixado da última vez: a lista aparece na hora, mesmo
/// sem rede, e a rede só a substitui quando chega.
pub fn em_cache(arquivo: &str) -> Vec<Canal> {
    crate::protegido::ler(pasta().join(arquivo))
        .map(|t| parse(&t))
        .unwrap_or_default()
}

pub fn baixar(arquivo: &str) -> Option<Vec<Canal>> {
    // Sem endereço de canais não há pedido de rede.
    let url = format!("{}{arquivo}", crate::listas::canais()?);
    let texto = crate::rede::texto(&url)?;
    let canais = parse(&texto);
    if canais.is_empty() {
        return None;
    }
    let _ = crate::protegido::gravar(pasta().join(arquivo), &texto);
    Some(canais)
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn secao_vem_da_categoria_e_sem_ela_e_outros() {
        let texto = "canal: Globo\ncategoria: TV Aberta\nfonte: https://a/1.m3u8\ncanal: SporTV\nfonte: https://a/2.m3u8\n";
        let canais = parse(texto);
        assert_eq!(canais[0].secao(), "TV Aberta");
        assert_eq!(canais[1].secao(), "Outros");
    }
}
