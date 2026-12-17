//! O que a pessoa personaliza e viaja na conta (SaimoPlayer/docs/personalizado-na-conta.md):
//! guias de programação (EPG) próprios, listas editadas no site e o ajuste dos canais regionais.

use crate::catalogo::{Canal, Fonte};
use serde_json::{json, Value};
use std::collections::HashMap;

fn agora() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0)
}

fn arquivo() -> std::path::PathBuf {
    crate::catalogo::pasta().join("personalizado.json")
}

fn ler() -> serde_json::Map<String, Value> {
    std::fs::read_to_string(arquivo())
        .ok()
        .and_then(|t| serde_json::from_str::<Value>(&t).ok())
        .and_then(|v| v.as_object().cloned())
        .unwrap_or_default()
}

fn gravar(m: serde_json::Map<String, Value>) {
    let _ = std::fs::write(arquivo(), Value::Object(m).to_string());
}

fn lista(m: &serde_json::Map<String, Value>, k: &str) -> Vec<Value> {
    m.get(k).and_then(Value::as_array).cloned().unwrap_or_default()
}

fn texto<'a>(v: &'a Value, k: &str) -> &'a str {
    v.get(k).and_then(Value::as_str).unwrap_or("")
}
fn em(v: &Value) -> i64 {
    v.get("em").and_then(Value::as_i64).unwrap_or(0)
}

// MARK: EPG próprio

pub fn epgs() -> Vec<(String, String)> {
    lista(&ler(), "epgs").iter().map(|e| (texto(e, "url").to_string(), texto(e, "nome").to_string())).collect()
}

/// Endereços de guia da pessoa; entram na frente dos feeds do Saimo.
pub fn urls_de_epg() -> Vec<String> {
    epgs().into_iter().map(|(u, _)| u).collect()
}

pub fn adicionar_epg(url: &str, nome: &str) -> bool {
    let u = url.trim();
    if !(u.starts_with("http://") || u.starts_with("https://")) || u.len() > 1000 {
        return false;
    }
    let mut m = ler();
    let mut l: Vec<Value> = lista(&m, "epgs").into_iter().filter(|e| texto(e, "url") != u).collect();
    if l.len() >= 20 {
        return false;
    }
    l.push(json!({"url": u, "nome": nome.trim().chars().take(80).collect::<String>(), "em": agora()}));
    m.insert("epgs".into(), json!(l));
    gravar(m);
    true
}

pub fn remover_epg(url: &str) {
    let mut m = ler();
    let l: Vec<Value> = lista(&m, "epgs").into_iter().filter(|e| texto(e, "url") != url).collect();
    let mut r: Vec<Value> = lista(&m, "epgsRemovidos").into_iter().filter(|e| texto(e, "url") != url).collect();
    r.push(json!({"url": url, "em": agora()}));
    m.insert("epgs".into(), json!(l));
    m.insert("epgsRemovidos".into(), json!(r));
    gravar(m);
}

// MARK: Listas editadas

pub fn editadas() -> Vec<Value> {
    lista(&ler(), "editadas")
}

pub fn remover_editada(id: &str) {
    let mut m = ler();
    let l: Vec<Value> = lista(&m, "editadas").into_iter().filter(|e| texto(e, "id") != id).collect();
    let mut r: Vec<Value> = lista(&m, "editadasRemovidas").into_iter().filter(|e| texto(e, "id") != id).collect();
    r.push(json!({"id": id, "em": agora()}));
    m.insert("editadas".into(), json!(l));
    m.insert("editadasRemovidas".into(), json!(r));
    gravar(m);
}

/// Canais das listas editadas: o `group-title` é a seção do canal.
pub fn canais_editados() -> Vec<Canal> {
    editadas().iter().flat_map(|l| ler_m3u(texto(l, "texto"))).collect()
}

fn atributo(l: &str, k: &str) -> String {
    let marca = format!("{k}=\"");
    l.find(&marca).map(|i| l[i + marca.len()..].chars().take_while(|c| *c != '"').collect()).unwrap_or_default()
}

pub fn ler_m3u(t: &str) -> Vec<Canal> {
    let mut saida: Vec<Canal> = Vec::new();
    let mut indice: HashMap<String, usize> = HashMap::new();
    let (mut nome, mut grupo, mut logo) = (String::new(), String::new(), String::new());
    for bruta in t.lines() {
        let l = bruta.trim();
        if l.is_empty() {
            continue;
        }
        if l.starts_with("#EXTINF") {
            nome = l.rsplit_once(',').map(|(_, n)| n.trim().to_string()).unwrap_or_default();
            grupo = atributo(l, "group-title");
            logo = atributo(l, "tvg-logo");
            continue;
        }
        if l.starts_with('#') || !(l.starts_with("http://") || l.starts_with("https://") || l.starts_with("stremio-canal:")) {
            continue;
        }
        let n = if nome.is_empty() { l.to_string() } else { nome.clone() };
        let fonte = Fonte { url: l.to_string(), qualidade: None, nome: None, referer: None, agente: None, chave: None };
        if let Some(&i) = indice.get(&n.to_lowercase()) {
            if !saida[i].fontes.iter().any(|f| f.url == l) {
                saida[i].fontes.push(fonte);
            }
        } else {
            let g = grupo.to_lowercase();
            let adulto = ["adult", "xxx", "+18", "18+", "porn", "sexy"].iter().any(|p| g.contains(p));
            indice.insert(n.to_lowercase(), saida.len());
            saida.push(Canal {
                nome: n,
                logo: if logo.is_empty() { None } else { Some(logo.clone()) },
                categoria: Some(if adulto { "Adulto".to_string() } else if grupo.is_empty() { "Minhas listas".to_string() } else { grupo.clone() }),
                fontes: vec![fonte],
            });
        }
        nome.clear();
        grupo.clear();
        logo.clear();
    }
    saida
}

// MARK: Pacote da conta

pub fn pacote() -> serde_json::Map<String, Value> {
    let m = ler();
    let mut s = serde_json::Map::new();
    let r_em = crate::regionais::em();
    if r_em > 0 {
        s.insert(
            "regionais".into(),
            json!({"modo": crate::regionais::modo().id(), "escolhidos": crate::regionais::escolhidos(), "em": r_em}),
        );
    }
    for (k, v) in [("epgs", "epgs"), ("epgsRemovidos", "epgsRemovidos"), ("editadas", "editadas"), ("editadasRemovidas", "editadasRemovidas")] {
        let l = lista(&m, v);
        if !l.is_empty() {
            s.insert(k.into(), json!(l));
        }
    }
    s
}

fn juntar(m: &mut serde_json::Map<String, Value>, chave: &str, chegou: Option<&Vec<Value>>, rem_chave: &str, rem_chegou: Option<&Vec<Value>>, id: &str) -> bool {
    let mut rem: HashMap<String, i64> = HashMap::new();
    for r in lista(m, rem_chave).iter().chain(rem_chegou.into_iter().flatten()) {
        let k = texto(r, id).to_string();
        if !k.is_empty() {
            let e = rem.entry(k).or_insert(0);
            *e = (*e).max(em(r));
        }
    }
    let antes = lista(m, chave);
    let mut mapa: Vec<Value> = antes.clone();
    for o in chegou.into_iter().flatten() {
        let k = texto(o, id);
        if k.is_empty() {
            continue;
        }
        match mapa.iter().position(|x| texto(x, id) == k) {
            Some(i) => {
                if em(o) > em(&mapa[i]) {
                    mapa[i] = o.clone();
                }
            }
            None => mapa.push(o.clone()),
        }
    }
    mapa.retain(|x| rem.get(texto(x, id)).map_or(true, |r| *r < em(x)));
    let rems: Vec<Value> = rem.iter().map(|(k, v)| json!({id: k, "em": v})).collect();
    m.insert(rem_chave.into(), json!(rems));
    let mudou = mapa != antes;
    m.insert(chave.into(), json!(mapa));
    mudou
}

/// Junta o que veio da conta; true se algo que muda canais ou guia mudou.
pub fn aplicar(msg: &Value) -> bool {
    let mut mudou = false;
    if let Some(r) = msg.get("regionais").filter(|v| v.is_object()) {
        mudou |= crate::regionais::aplicar_da_conta(r);
    }
    let mut m = ler();
    let arr = |k: &str| msg.get(k).and_then(Value::as_array);
    mudou |= juntar(&mut m, "epgs", arr("epgs"), "epgsRemovidos", arr("epgsRemovidos"), "url");
    mudou |= juntar(&mut m, "editadas", arr("editadas"), "editadasRemovidas", arr("editadasRemovidas"), "id");
    gravar(m);
    mudou
}
