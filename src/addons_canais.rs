//! Canais ao vivo de addons Stremio: catálogos cujo tipo não é filme nem série
//! ("tv", "channel", "events", "sport"...), como o Fenix TV. Entram no Ao vivo
//! como uma lista a mais (seção com o nome do addon) e o vídeo só é pedido ao
//! addon na hora de sintonizar (/stream/<tipo>/<id>.json): esses links vencem
//! rápido. Mesma regra do TV Box (AddonsCanais.kt), do Mac, do site e das TVs.

use crate::addons::{self, AddonInstalado, CatalogDef};
use crate::catalogo::{Canal, Fonte};
use std::collections::{HashMap, HashSet};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

pub const PREFIXO: &str = "stremio-canal:";
const TIPOS_DO_ACERVO: [&str; 4] = ["movie", "series", "anime", "other"];
const PAGINAS: usize = 10;
const VALIDADE_VIDEO: Duration = Duration::from_secs(90);

pub fn eh_canal(url: &str) -> bool {
    url.starts_with(PREFIXO)
}

fn catalogos(a: &AddonInstalado) -> Vec<&CatalogDef> {
    a.manifest
        .catalogs
        .iter()
        .filter(|c| {
            !c.id.is_empty()
                && !TIPOS_DO_ACERVO.contains(&c.tipo.to_lowercase().as_str())
                && !c.extra.iter().any(|e| e.is_required)
        })
        .collect()
}

fn categoria(a: &AddonInstalado, c: &CatalogDef) -> String {
    let n = c.name.clone().unwrap_or_default();
    let n = n.trim();
    if n.is_empty() || n.eq_ignore_ascii_case(a.manifest.name.trim()) {
        a.manifest.name.clone()
    } else {
        format!("{} · {n}", a.manifest.name)
    }
}

fn codificar(s: &str) -> String {
    s.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => (b as char).to_string(),
            _ => format!("%{b:02X}"),
        })
        .collect()
}

fn decodificar(s: &str) -> String {
    let b = s.as_bytes();
    let mut saida = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            if let Ok(v) = u8::from_str_radix(&s[i + 1..i + 3], 16) {
                saida.push(v);
                i += 3;
                continue;
            }
        }
        saida.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&saida).into_owned()
}

/// O começo do endereço dos canais de um addon.
pub fn prefixo_de(manifest_id: &str) -> String {
    format!("{PREFIXO}{}/", codificar(manifest_id))
}

/// Os canais de todos os addons ligados que têm catálogo de canais. Rede: rodar fora da tela.
pub fn canais() -> Vec<Canal> {
    canais_de(&addons::ativos())
}

fn canais_de(lista: &[AddonInstalado]) -> Vec<Canal> {
    let mut saida = Vec::new();
    let mut vistos = HashSet::new();
    for a in lista {
        let Ok(base) = addons::normalizar_url(&a.transport_url) else { continue };
        for cat in catalogos(a) {
            for p in 0..PAGINAS {
                let extra = (p > 0).then(|| format!("skip={}", p * 100));
                let url = addons::url_catalog(&base, &cat.tipo, &cat.id, extra.as_deref());
                let Some(json) = crate::rede::json(&url) else { break };
                let metas = json.get("metas").and_then(|m| m.as_array()).cloned().unwrap_or_default();
                let mut novos = 0;
                for m in &metas {
                    let id = m.get("id").and_then(|v| v.as_str()).unwrap_or("").trim().to_string();
                    let nome = m.get("name").and_then(|v| v.as_str()).unwrap_or("");
                    let linhas: Vec<&str> = nome.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
                    if id.is_empty() || linhas.is_empty() {
                        continue;
                    }
                    let tipo = m.get("type").and_then(|v| v.as_str()).filter(|t| !t.is_empty()).unwrap_or(&cat.tipo);
                    let url = format!("{PREFIXO}{}/{}/{}", codificar(&a.manifest.id), codificar(tipo), codificar(&id));
                    if !vistos.insert(url.clone()) {
                        continue;
                    }
                    novos += 1;
                    let logo = ["logo", "poster"]
                        .iter()
                        .filter_map(|k| m.get(*k).and_then(|v| v.as_str()))
                        .find(|u| u.starts_with("http"))
                        .map(str::to_string);
                    let detalhe = linhas[1..].join(" · ");
                    saida.push(Canal {
                        nome: linhas[0].to_string(),
                        logo,
                        categoria: Some(categoria(a, cat)),
                        fontes: vec![Fonte {
                            url,
                            qualidade: None,
                            nome: (!detalhe.is_empty()).then_some(detalhe),
                            referer: None,
                            agente: None,
                            chave: None,
                        }],
                    });
                }
                if metas.len() < 50 || novos == 0 {
                    break;
                }
            }
        }
    }
    saida
}

fn guardados() -> &'static Mutex<HashMap<String, (Instant, Vec<Fonte>)>> {
    static G: OnceLock<Mutex<HashMap<String, (Instant, Vec<Fonte>)>>> = OnceLock::new();
    G.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Vídeos já resolvidos há pouco para este canal (sem rede).
pub fn resolvidas(url: &str) -> Option<Vec<Fonte>> {
    let g = guardados().lock().ok()?;
    g.get(url).filter(|(em, _)| em.elapsed() < VALIDADE_VIDEO).map(|(_, f)| f.clone())
}

/// Pede ao addon os vídeos do canal agora: só link direto (link externo e torrent ficam fora). Rede.
pub fn resolver(url: &str) -> Vec<Fonte> {
    if let Some(f) = resolvidas(url) {
        return f;
    }
    resolver_com(&addons::ativos(), url)
}

fn resolver_com(lista: &[AddonInstalado], url: &str) -> Vec<Fonte> {
    let partes: Vec<String> = url.trim_start_matches(PREFIXO).split('/').map(decodificar).collect();
    if partes.len() != 3 {
        return Vec::new();
    }
    let Some(a) = lista.iter().find(|a| a.manifest.id == partes[0]) else { return Vec::new() };
    let Ok(base) = addons::normalizar_url(&a.transport_url) else { return Vec::new() };
    let Some(json) = crate::rede::json(&addons::url_stream(&base, &partes[1], &partes[2])) else { return Vec::new() };
    let mut saida = Vec::new();
    for s in json.get("streams").and_then(|v| v.as_array()).cloned().unwrap_or_default() {
        let Some(u) = s.get("url").and_then(|v| v.as_str()).map(str::trim).filter(|u| u.starts_with("http")) else {
            continue;
        };
        let cab = s.pointer("/behaviorHints/proxyHeaders/request");
        let pegar = |k: &str| cab.and_then(|c| c.get(k)).and_then(|v| v.as_str()).map(str::to_string);
        let titulo = s
            .get("title")
            .or_else(|| s.get("name"))
            .and_then(|v| v.as_str())
            .and_then(|t| t.lines().next())
            .map(|t| t.trim().to_string());
        saida.push(Fonte {
            url: u.to_string(),
            qualidade: None,
            nome: titulo.filter(|t| !t.is_empty()),
            referer: pegar("Referer").or_else(|| pegar("referer")),
            agente: pegar("User-Agent").or_else(|| pegar("user-agent")),
            chave: None,
        });
    }
    if let Ok(mut g) = guardados().lock() {
        g.insert(url.to_string(), (Instant::now(), saida.clone()));
    }
    saida
}

#[cfg(test)]
mod testes {
    use super::*;

    /// Rede: `SAIMO_ADDON_TESTE=<manifest.json> cargo test addons_canais -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn canais_e_video_de_um_addon_de_tv() {
        let Ok(url) = std::env::var("SAIMO_ADDON_TESTE") else { return };
        let transport_url = addons::normalizar_url(&url).unwrap();
        let json = crate::rede::json(&format!("{}/manifest.json", transport_url.trim_end_matches('/'))).unwrap();
        let manifest: addons::Manifest = serde_json::from_value(json).unwrap();
        let a = AddonInstalado { transport_url, enabled: true, order: 0, added_at: 0, manifest };
        let canais = canais_de(std::slice::from_ref(&a));
        println!("canais: {}", canais.len());
        assert!(canais.len() > 50);
        let futura = canais.iter().find(|c| c.nome == "Canal Futura").expect("Canal Futura");
        println!("seção: {}", futura.secao());
        let fontes = resolver_com(std::slice::from_ref(&a), &futura.fontes[0].url);
        println!("fontes: {} {:?}", fontes.len(), fontes.first().map(|f| &f.url[..30]));
        assert!(!fontes.is_empty());
    }
}
