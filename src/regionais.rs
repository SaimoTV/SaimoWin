//! Canais regionais das redes Globo, SBT, Record e Band (contrato em docs/canais-regionais.md).
//!
//! Três jeitos de ver: `Todos` (cada praça no seu canal), `Escolher` (só as praças marcadas) e
//! `Agrupar` (padrão): um canal por rede, com as praças como fontes, cada uma com o nome da praça.

use crate::catalogo::Canal;
use std::collections::HashMap;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Modo {
    Todos,
    Escolher,
    Agrupar,
}

impl Modo {
    pub const TODOS: [Modo; 3] = [Modo::Agrupar, Modo::Todos, Modo::Escolher];

    pub fn id(self) -> &'static str {
        match self {
            Modo::Todos => "todos",
            Modo::Escolher => "escolher",
            Modo::Agrupar => "agrupar",
        }
    }
    pub fn titulo(self) -> &'static str {
        match self {
            Modo::Todos => "Ver todos os canais regionais",
            Modo::Escolher => "Escolher quais ver",
            Modo::Agrupar => "Agrupar por rede (recomendado)",
        }
    }
    pub fn detalhe(self) -> &'static str {
        match self {
            Modo::Todos => "Cada praça aparece como um canal.",
            Modo::Escolher => "Você marca as praças que quer na lista.",
            Modo::Agrupar => "Um canal por rede; as praças viram fontes, com o nome de cada uma.",
        }
    }
}

const REDES: [&str; 4] = ["Globo", "SBT", "Record", "Band"];
const NAO_REGIONAL: [&str; 13] = [
    "news", "sports", "sport", "play", "filmes", "kids", "mais", "series", "novelas", "cine", "noticias", "plus", "msc",
];
const ETIQUETAS: [&str; 7] = ["hd", "fhd", "sd", "4k", "uhd", "h265", "hevc"];

fn arquivo() -> std::path::PathBuf {
    crate::catalogo::pasta().join("canais-regionais.txt")
}

/// Formato: linha 1 = modo, linha 2 = "perguntado" (0/1), demais = praças marcadas.
fn ler() -> (Modo, bool, Vec<String>) {
    let texto = std::fs::read_to_string(arquivo()).unwrap_or_default();
    let mut linhas = texto.lines();
    let modo = match linhas.next().unwrap_or("") {
        "todos" => Modo::Todos,
        "escolher" => Modo::Escolher,
        _ => Modo::Agrupar,
    };
    let perguntado = linhas.next() == Some("1");
    (modo, perguntado, linhas.map(str::to_string).filter(|l| !l.is_empty()).collect())
}

fn gravar(modo: Modo, perguntado: bool, escolhidos: &[String]) {
    let mut s = format!("{}\n{}\n", modo.id(), if perguntado { "1" } else { "0" });
    for e in escolhidos {
        s.push_str(e);
        s.push('\n');
    }
    let _ = std::fs::write(arquivo(), s);
}

pub fn modo() -> Modo {
    ler().0
}
pub fn perguntado() -> bool {
    ler().1
}
pub fn escolhidos() -> Vec<String> {
    ler().2
}
fn arquivo_em() -> std::path::PathBuf {
    crate::catalogo::pasta().join("canais-regionais-em.txt")
}
/// Quando o ajuste mudou (ms): decide qual lado vale na conta.
pub fn em() -> i64 {
    std::fs::read_to_string(arquivo_em()).ok().and_then(|t| t.trim().parse().ok()).unwrap_or(0)
}
fn marcar(em: i64) {
    let _ = std::fs::write(arquivo_em(), em.to_string());
}
fn agora() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0)
}
pub fn definir_modo(m: Modo) {
    let (_, _, e) = ler();
    gravar(m, true, &e);
    marcar(agora());
}
pub fn definir_escolhidos(e: &[String]) {
    let (m, p, _) = ler();
    gravar(m, p, e);
    marcar(agora());
}
/// Ajuste que veio da conta: vale se for mais novo que o daqui.
pub fn aplicar_da_conta(r: &serde_json::Value) -> bool {
    let novo = r.get("em").and_then(serde_json::Value::as_i64).unwrap_or(0);
    let modo = match r.get("modo").and_then(serde_json::Value::as_str) {
        Some("todos") => Modo::Todos,
        Some("escolher") => Modo::Escolher,
        Some("agrupar") => Modo::Agrupar,
        _ => return false,
    };
    if novo <= em() {
        return false;
    }
    let esc: Vec<String> = r.get("escolhidos").and_then(serde_json::Value::as_array)
        .map(|a| a.iter().filter_map(|x| x.as_str().map(str::to_string)).collect()).unwrap_or_default();
    gravar(modo, true, &esc);
    marcar(novo);
    true
}

fn sem_acento(c: char) -> char {
    match c {
        'á' | 'à' | 'â' | 'ã' | 'ä' => 'a',
        'é' | 'è' | 'ê' | 'ë' => 'e',
        'í' | 'ì' | 'î' | 'ï' => 'i',
        'ó' | 'ò' | 'ô' | 'õ' | 'ö' => 'o',
        'ú' | 'ù' | 'û' | 'ü' => 'u',
        'ç' => 'c',
        o => o,
    }
}

fn palavras(s: &str) -> Vec<String> {
    let norm: String = s
        .chars()
        .flat_map(char::to_lowercase)
        .map(sem_acento)
        .map(|c| if c.is_ascii_alphanumeric() { c } else { ' ' })
        .collect();
    norm.split_whitespace().map(str::to_string).collect()
}

/// (rede, praça) se o canal é regional de uma das quatro redes; praça vazia é o nacional.
pub fn regional(nome: &str) -> Option<(&'static str, String)> {
    let p = palavras(nome);
    let rede = *REDES.iter().find(|r| palavras(r).first() == p.first())?;
    let mut resto: Vec<String> = p.into_iter().skip(1).collect();
    while resto.last().is_some_and(|u| ETIQUETAS.contains(&u.as_str())) {
        resto.pop();
    }
    if resto.first().is_some_and(|s| NAO_REGIONAL.contains(&s.as_str())) {
        return None;
    }
    let mut original: Vec<&str> = nome.split_whitespace().skip(1).collect();
    while original.last().is_some_and(|u| ETIQUETAS.contains(&palavras(u).join("").as_str())) {
        original.pop();
    }
    Some((rede, original.join(" ")))
}

/// Nomes das praças (regionais com nome de praça), para a tela de escolha.
pub fn pracas(canais: &[Canal]) -> Vec<String> {
    let mut v: Vec<String> = canais
        .iter()
        .filter(|c| regional(&c.nome).is_some_and(|(_, p)| !p.is_empty()))
        .map(|c| c.nome.clone())
        .collect();
    v.sort_by_key(|n| n.to_lowercase());
    v.dedup();
    v
}

pub fn aplicar(canais: Vec<Canal>) -> Vec<Canal> {
    let (modo, _, marcados) = ler();
    match modo {
        Modo::Todos => canais,
        Modo::Escolher => canais
            .into_iter()
            .filter(|c| match regional(&c.nome) {
                Some((_, p)) if !p.is_empty() => marcados.contains(&c.nome),
                _ => true,
            })
            .collect(),
        Modo::Agrupar => agrupar(canais),
    }
}

fn agrupar(canais: Vec<Canal>) -> Vec<Canal> {
    let mut saida: Vec<Canal> = Vec::new();
    let mut posicao: HashMap<&'static str, usize> = HashMap::new();
    let mut grupos: HashMap<&'static str, Vec<(String, Canal)>> = HashMap::new();
    for c in canais {
        match regional(&c.nome) {
            None => saida.push(c),
            Some((rede, praca)) => {
                if !posicao.contains_key(rede) {
                    posicao.insert(rede, saida.len());
                    saida.push(c.clone());
                }
                grupos.entry(rede).or_default().push((praca, c));
            }
        }
    }
    for (rede, mut membros) in grupos {
        let peso = |p: &str| if p.is_empty() { 0 } else if palavras(p).join(" ") == "sp" { 1 } else { 2 };
        membros.sort_by(|a, b| peso(&a.0).cmp(&peso(&b.0)).then(a.1.nome.to_lowercase().cmp(&b.1.nome.to_lowercase())));
        let mut fontes = Vec::new();
        for (praca, c) in &membros {
            let rotulo = if praca.is_empty() { "Nacional".to_string() } else { praca.clone() };
            let n = c.fontes.len();
            for (i, f) in c.fontes.iter().enumerate() {
                let mut f = f.clone();
                f.nome = Some(if n > 1 { format!("{rotulo} · {}", i + 1) } else { rotulo.clone() });
                fontes.push(f);
            }
        }
        let Some(&i) = posicao.get(rede) else { continue };
        if fontes.is_empty() {
            continue;
        }
        saida[i] = Canal {
            nome: rede.to_string(),
            logo: membros.iter().find_map(|(_, c)| c.logo.clone()),
            categoria: membros.iter().find_map(|(_, c)| c.categoria.clone()),
            fontes,
        };
    }
    saida
}
