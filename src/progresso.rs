//! Onde cada filme e episódio parou.
//!
//! A chave é o título (e, na série, temporada e episódio), não o endereço: o
//! mesmo episódio vem de fontes diferentes, e trocar de fonte não pode fazer
//! recomeçar do zero. Fica gravado em disco de propósito — voltar ao ponto em
//! que se parou não é enfeite.

use std::collections::HashMap;
use std::sync::Mutex;

/// Menos de um minuto não é "onde parou", é ter aberto e desistido.
const MINIMO: f64 = 60.0;
/// A dois minutos do fim está visto: retomar ali só irrita.
const SOBRA: f64 = 120.0;

#[derive(Clone, Copy, Debug)]
pub struct Marca {
    pub posicao: f64,
    pub duracao: f64,
}

static MARCAS: Mutex<Option<HashMap<String, (f64, f64)>>> = Mutex::new(None);
/// Sobe a cada marca gravada ou apagada: quem guarda uma lista montada com
/// as marcas (a fileira "Continue assistindo") sabe quando refazê-la.
static VERSAO: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

pub fn versao() -> u64 {
    VERSAO.load(std::sync::atomic::Ordering::Relaxed)
}

fn arquivo() -> std::path::PathBuf {
    crate::perfis::caminho("progresso.json")
}

fn marcas() -> std::sync::MutexGuard<'static, Option<HashMap<String, (f64, f64)>>> {
    let mut guarda = MARCAS.lock().unwrap();
    if guarda.is_none() {
        let lido = std::fs::read_to_string(arquivo())
            .ok()
            .and_then(|t| serde_json::from_str::<HashMap<String, (f64, f64)>>(&t).ok())
            .unwrap_or_default();
        *guarda = Some(lido);
    }
    guarda
}

/// Quando cada marca foi gravada (ms desde 1970): na sincronia pelo Saimo
/// Connect vale a mais recente. Arquivo à parte para não mudar o formato do
/// `progresso.json` que as versões anteriores gravaram.
static QUANDO: Mutex<Option<HashMap<String, i64>>> = Mutex::new(None);

fn arquivo_quando() -> std::path::PathBuf {
    crate::perfis::caminho("progresso-quando.json")
}

fn quando() -> std::sync::MutexGuard<'static, Option<HashMap<String, i64>>> {
    let mut guarda = QUANDO.lock().unwrap();
    if guarda.is_none() {
        let lido = std::fs::read_to_string(arquivo_quando())
            .ok()
            .and_then(|t| serde_json::from_str::<HashMap<String, i64>>(&t).ok())
            .unwrap_or_default();
        *guarda = Some(lido);
    }
    guarda
}

fn gravar_quando() {
    let guarda = quando();
    if let Some(mapa) = guarda.as_ref() {
        if let Ok(texto) = serde_json::to_string(mapa) {
            let _ = std::fs::write(arquivo_quando(), texto);
        }
    }
}

fn agora_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

/// Tudo o que está pela metade, com o horário: (título, posição, duração, quando).
pub fn todas() -> Vec<(String, f64, f64, i64)> {
    let lista: Vec<(String, f64, f64)> = {
        let guarda = marcas();
        guarda.as_ref().map(|m| m.iter().map(|(t, (p, d))| (t.clone(), *p, *d)).collect()).unwrap_or_default()
    };
    let q = quando();
    let q = q.as_ref();
    lista
        .into_iter()
        .map(|(t, p, d)| {
            let em = q.and_then(|m| m.get(&t)).copied().unwrap_or(0);
            (t, p, d, em)
        })
        .collect()
}

/// Marca vinda de outro aparelho: entra se for mais recente que a daqui.
pub fn importar(titulo: &str, posicao: f64, duracao: f64, em: i64) -> bool {
    if titulo.is_empty() || !(posicao > 0.0) {
        return false;
    }
    let local = quando().as_ref().and_then(|m| m.get(titulo)).copied().unwrap_or(0);
    let existe = marcas().as_ref().is_some_and(|m| m.contains_key(titulo));
    if existe && local >= em {
        return false;
    }
    marcas().as_mut().unwrap().insert(titulo.to_string(), (posicao, duracao.max(0.0)));
    quando().as_mut().unwrap().insert(titulo.to_string(), em);
    gravar();
    gravar_quando();
    true
}

fn gravar() {
    VERSAO.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let guarda = marcas();
    if let Some(mapa) = guarda.as_ref() {
        if let Ok(texto) = serde_json::to_string(mapa) {
            let _ = std::fs::write(arquivo(), texto);
        }
    }
}

/// A fração já vista, de 0 a 1. Zero quando a fonte não diz a duração: aí não
/// há barra a desenhar.
pub fn fracao(marca: &Marca) -> f32 {
    if marca.duracao <= 0.0 {
        return 0.0;
    }
    (marca.posicao / marca.duracao).clamp(0.0, 1.0) as f32
}

pub fn onde_parou(titulo: &str) -> Option<Marca> {
    let guarda = marcas();
    let (posicao, duracao) = guarda.as_ref()?.get(titulo).copied()?;
    Some(Marca { posicao, duracao })
}

/// Guarda a posição. Começo e fim apagam a marca em vez de gravá-la.
///
/// Duração 0 é "a fonte não diz quanto dura" — acontece com o HLS do
/// EmbedPlayer. Exigir a duração fazia o progresso nunca ser gravado nesses
/// filmes; sem ela dá para guardar onde parou do mesmo jeito, só não dá para
/// dizer quanto falta.
pub fn salvar(titulo: &str, posicao: f64, duracao: f64) {
    if titulo.is_empty() || !posicao.is_finite() || duracao < 0.0 {
        return;
    }
    let no_fim = duracao > 0.0 && posicao > duracao - SOBRA;
    if no_fim && duracao > 300.0 {
        crate::estatisticas::marcar_visto(titulo);
    }
    {
        let mut guarda = marcas();
        let mapa = guarda.as_mut().unwrap();
        if posicao < MINIMO || no_fim {
            if mapa.remove(titulo).is_none() {
                return;
            }
        } else {
            mapa.insert(titulo.to_string(), (posicao, duracao));
        }
    }
    quando().as_mut().unwrap().insert(titulo.to_string(), agora_ms());
    gravar_quando();
    gravar();
}

/// Marca como visto à mão: some do "Continue assistindo" e entra nas estatísticas.
pub fn marcar_visto(titulo: &str) {
    if titulo.is_empty() {
        return;
    }
    let tinha = marcas().as_mut().unwrap().remove(titulo).is_some();
    crate::estatisticas::marcar_visto(titulo);
    if tinha {
        quando().as_mut().unwrap().insert(titulo.to_string(), agora_ms());
        gravar_quando();
        gravar();
    }
}

/// Onde parou o último episódio visto de uma série.
///
/// A chave do episódio é "Série · T1 E2"; a do cartão é só o nome da série.
/// Sem isto o cartão de série nunca mostrava barra nenhuma.
pub fn onde_parou_na_serie(titulo: &str) -> Option<(String, Marca)> {
    let prefixo = format!("{titulo} · ");
    let guarda = marcas();
    let mapa = guarda.as_ref()?;
    let mut achados: Vec<(&String, &(f64, f64))> = mapa
        .iter()
        .filter(|(chave, _)| chave.starts_with(&prefixo))
        .collect();
    achados.sort_by(|a, b| a.0.cmp(b.0));
    let (chave, (posicao, duracao)) = achados.pop()?;
    Some((chave.clone(), Marca { posicao: *posicao, duracao: *duracao }))
}

/// O que dá para continuar, do mais recente para o mais antigo.
/// O que está em andamento, do mais recente para o mais antigo. Série aparece
/// uma vez só, no episódio assistido por último: cada episódio tem a sua marca
/// ("Série · T1 E3"), e antes a fileira mostrava vários da mesma série, em
/// ordem alfabética.
pub fn pendentes() -> Vec<(String, Marca)> {
    let lista: Vec<(String, Marca)> = {
        let guarda = marcas();
        let Some(mapa) = guarda.as_ref() else { return Vec::new() };
        mapa.iter()
            .map(|(titulo, (posicao, duracao))| (titulo.clone(), Marca { posicao: *posicao, duracao: *duracao }))
            .collect()
    };
    let momentos: HashMap<String, i64> = quando().as_ref().cloned().unwrap_or_default();
    let mut lista = lista;
    lista.sort_by(|a, b| {
        let qa = momentos.get(&a.0).copied().unwrap_or(0);
        let qb = momentos.get(&b.0).copied().unwrap_or(0);
        qb.cmp(&qa).then_with(|| b.0.cmp(&a.0))
    });
    let mut vistos = std::collections::HashSet::new();
    lista
        .into_iter()
        .filter(|(rotulo, _)| {
            let nome = rotulo.split(" · ").next().unwrap_or(rotulo).to_string();
            vistos.insert(nome)
        })
        .collect()
}

/// O "remover" do cartão do Continue assistindo: a série sai inteira (senão o
/// episódio anterior aparece no lugar) e a remoção é anotada para a sincronia
/// não trazer de volta.
pub fn tirar_do_continuar(chave: &str) {
    let (serie, nome) = match chave.split_once(" · T") {
        Some((s, _)) => (true, s.to_string()),
        None => (false, chave.to_string()),
    };
    let alvos: Vec<String> = if serie {
        let prefixo = format!("{nome} · ");
        marcas().as_ref().map(|m| m.keys().filter(|k| k.starts_with(&prefixo)).cloned().collect()).unwrap_or_default()
    } else {
        vec![chave.to_string()]
    };
    for k in alvos {
        esquecer(&k);
    }
    let (titulo, ano) = match nome.strip_suffix(')').and_then(|s| s.rfind(" (").map(|i| (s, i))) {
        Some((s, i)) if s[i + 2..].len() == 4 && s[i + 2..].chars().all(|c| c.is_ascii_digit()) => (s[..i].to_string(), s[i + 2..].to_string()),
        _ => (nome.clone(), String::new()),
    };
    crate::remocoes::anotar_continuar(if serie { "s" } else { "f" }, &titulo, &ano);
}

pub fn esquecer(titulo: &str) {
    {
        let mut guarda = marcas();
        guarda.as_mut().unwrap().remove(titulo);
    }
    {
        let mut q = quando();
        if let Some(mapa) = q.as_mut() {
            mapa.remove(titulo);
        }
    }
    gravar_quando();
    gravar();
}

/// "1 h 12 min" — o quanto falta.
pub fn falta(marca: &Marca) -> String {
    if marca.duracao <= 0.0 {
        // Sem duração, o que dá para dizer é onde parou.
        let visto = marca.posicao.max(0.0) as i64;
        let horas = visto / 3600;
        let minutos = (visto % 3600) / 60;
        return if horas > 0 {
            format!("parou em {horas} h {minutos:02} min")
        } else {
            format!("parou em {minutos} min")
        };
    }
    let restante = (marca.duracao - marca.posicao).max(0.0) as i64;
    let horas = restante / 3600;
    let minutos = (restante % 3600) / 60;
    if horas > 0 {
        format!("faltam {horas} h {minutos:02} min")
    } else {
        format!("faltam {minutos} min")
    }
}

/// Os títulos que a pessoa já assistiu, para o filtro "Assistidos" da grade: `f|título` dos
/// filmes vistos até o fim e `s|título` das séries com qualquer episódio tocado ou visto.
/// O título vai em minúsculas e sem o ano. Guardado e refeito só quando algo muda.
pub fn assistidos() -> std::sync::Arc<std::collections::HashSet<String>> {
    use std::collections::HashSet;
    use std::sync::Arc;
    static CACHE: Mutex<Option<(u64, usize, Arc<HashSet<String>>)>> = Mutex::new(None);
    let vistos = crate::estatisticas::vistos();
    let versao = versao();
    let mut guarda = CACHE.lock().unwrap();
    if let Some((v, n, conjunto)) = guarda.as_ref() {
        if *v == versao && *n == vistos.len() {
            return conjunto.clone();
        }
    }
    let mut conjunto = HashSet::new();
    let mut somar = |chave: &str| {
        // "Série · T1 E2" é episódio; sem o " · T" é filme.
        match chave.find(" · T") {
            Some(i) => conjunto.insert(format!("s|{}", base(&chave[..i]))),
            None => conjunto.insert(format!("f|{}", base(chave))),
        };
    };
    for v in &vistos {
        somar(v);
    }
    for (t, _, _, _) in todas() {
        // O que está pela metade só conta se for episódio de série.
        if t.contains(" · T") {
            somar(&t);
        }
    }
    let conjunto = Arc::new(conjunto);
    *guarda = Some((versao, vistos.len(), conjunto.clone()));
    conjunto
}

fn base(titulo: &str) -> String {
    let t = titulo.trim().to_lowercase();
    // Tira "(2019)" ou " 2019" do fim.
    let sem = t.trim_end_matches(')');
    let sem = sem.trim_end_matches(|c: char| c.is_ascii_digit());
    let digitos = &t.trim_end_matches(')')[sem.len()..];
    if digitos.len() == 4 && (digitos.starts_with("19") || digitos.starts_with("20")) {
        return sem.trim_end().trim_end_matches('(').trim_end().to_string();
    }
    t
}

/// O título (e se é série) já foi assistido?
pub fn foi_assistido(titulo: &str, serie: bool) -> bool {
    assistidos().contains(&format!("{}|{}", if serie { "s" } else { "f" }, base(titulo)))
}
