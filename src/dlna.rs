//! Transmitir por DLNA/UPnP para TVs e aparelhos da rede (Samsung, LG, Sony,
//! Philips, TCL, Xbox, Kodi...), sem biblioteca: SSDP acha quem tem o serviço
//! AVTransport, a descrição XML dá o nome e o endereço de controle, e dois
//! pedidos SOAP (SetAVTransportURI + Play) põem o vídeo para tocar. A TV busca
//! o vídeo direto da fonte; o computador não fica no meio.
//!
//! Mesmo protocolo no Mac (`Dlna.swift`) e no celular (`Dlna.kt`). Tudo aqui
//! bloqueia: chamar numa thread.

use std::collections::BTreeSet;
use std::net::UdpSocket;
use std::time::{Duration, Instant};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Aparelho {
    /// O LOCATION do SSDP: único por aparelho.
    pub id: String,
    pub nome: String,
    pub modelo: String,
    /// Onde mandar os comandos SOAP do AVTransport.
    pub controle: String,
}

impl Aparelho {
    pub fn rotulo(&self) -> String {
        if self.modelo.is_empty() { self.nome.clone() } else { format!("{} · {}", self.nome, self.modelo) }
    }
}

/// Os aparelhos que responderam ao M-SEARCH, com a descrição já lida.
pub fn procurar(segundos: u64) -> Vec<Aparelho> {
    let mut achados: Vec<Aparelho> = std::thread::scope(|s| {
        let tarefas: Vec<_> = ssdp(segundos).into_iter().map(|local| s.spawn(move || descrever(&local))).collect();
        tarefas.into_iter().filter_map(|t| t.join().ok().flatten()).collect()
    });
    achados.sort_by_key(|a| a.nome.to_lowercase());
    achados.dedup_by(|a, b| a.controle == b.controle);
    achados
}

fn ssdp(segundos: u64) -> BTreeSet<String> {
    let mut locais = BTreeSet::new();
    let Ok(s) = UdpSocket::bind("0.0.0.0:0") else { return locais };
    let _ = s.set_multicast_ttl_v4(4);
    let _ = s.set_read_timeout(Some(Duration::from_millis(300)));
    for _ in 0..2 {
        for st in ["urn:schemas-upnp-org:service:AVTransport:1", "urn:schemas-upnp-org:device:MediaRenderer:1"] {
            let msg = format!("M-SEARCH * HTTP/1.1\r\nHOST: 239.255.255.250:1900\r\nMAN: \"ssdp:discover\"\r\nMX: 2\r\nST: {st}\r\n\r\n");
            let _ = s.send_to(msg.as_bytes(), "239.255.255.250:1900");
        }
    }
    let fim = Instant::now() + Duration::from_secs(segundos);
    let mut buf = [0u8; 4096];
    while Instant::now() < fim {
        let Ok((n, _)) = s.recv_from(&mut buf) else { continue };
        for linha in String::from_utf8_lossy(&buf[..n]).split("\r\n") {
            if let Some((chave, valor)) = linha.split_once(':') {
                if chave.trim().eq_ignore_ascii_case("location") {
                    locais.insert(valor.trim().to_string());
                }
            }
        }
    }
    locais
}

fn tag<'a>(nome: &str, texto: &'a str) -> Option<&'a str> {
    let abre = format!("<{nome}>");
    let a = texto.find(&abre)? + abre.len();
    let b = a + texto[a..].find(&format!("</{nome}>"))?;
    Some(texto[a..b].trim())
}

fn agente() -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(8)))
        .http_status_as_error(false)
        .user_agent("Saimo TV")
        .build()
        .into()
}

fn descrever(local: &str) -> Option<Aparelho> {
    // TVs antigas (Samsung 2015) às vezes respondem 200 com o corpo vazio, ou
    // demoram a aceitar a conexão: tenta de novo.
    let mut xml = String::new();
    for tentativa in 0..3 {
        if xml.contains("<service>") {
            break;
        }
        if tentativa > 0 {
            std::thread::sleep(Duration::from_millis(400));
        }
        xml = agente().get(local).call().ok().and_then(|r| r.into_body().read_to_string().ok()).unwrap_or_default();
    }
    let mut controle = None;
    let mut resto = xml.as_str();
    while let (Some(a), Some(b)) = (resto.find("<service>"), resto.find("</service>")) {
        if b < a {
            resto = &resto[b + 10..];
            continue;
        }
        let bloco = &resto[a..b];
        if bloco.contains("AVTransport") {
            controle = tag("controlURL", bloco).map(str::to_string);
            break;
        }
        resto = &resto[b + 10..];
    }
    let controle = controle?;
    let base = tag("URLBase", &xml).filter(|b| b.starts_with("http")).unwrap_or(local);
    let url = juntar(base, &controle);
    let host = local.split("://").nth(1).and_then(|r| r.split(['/', ':']).next()).unwrap_or("TV").to_string();
    let nome = tag("friendlyName", &xml).map(desfazer).unwrap_or(host);
    let modelo = tag("modelName", &xml).map(desfazer).unwrap_or_default();
    Some(Aparelho { id: local.to_string(), modelo: if modelo == nome { String::new() } else { modelo }, nome, controle: url })
}

/// O controlURL pode vir absoluto, com "/" (relativo ao host) ou relativo à pasta.
fn juntar(base: &str, caminho: &str) -> String {
    if caminho.starts_with("http") {
        return caminho.to_string();
    }
    let (esquema, resto) = base.split_once("://").unwrap_or(("http", base));
    let host = resto.split('/').next().unwrap_or(resto);
    if let Some(c) = caminho.strip_prefix('/') {
        format!("{esquema}://{host}/{c}")
    } else {
        let pasta = base.rsplit_once('/').map(|(p, _)| p).unwrap_or(base);
        format!("{pasta}/{caminho}")
    }
}

/// Manda o vídeo e dá Play. `true` se a TV aceitou.
pub fn tocar(a: &Aparelho, url: &str, titulo: &str) -> bool {
    // Algumas TVs recusam vídeo novo com outro tocando: Stop antes (erro ignorado).
    acao(&a.controle, "Stop", "<InstanceID>0</InstanceID>");
    let meta = didl(titulo, url);
    acao(
        &a.controle,
        "SetAVTransportURI",
        &format!("<InstanceID>0</InstanceID><CurrentURI>{}</CurrentURI><CurrentURIMetaData>{}</CurrentURIMetaData>", xml(url), xml(&meta)),
    ) && acao(&a.controle, "Play", "<InstanceID>0</InstanceID><Speed>1</Speed>")
}

pub fn parar(a: &Aparelho) {
    acao(&a.controle, "Stop", "<InstanceID>0</InstanceID>");
}

fn acao(controle: &str, nome: &str, corpo: &str) -> bool {
    let envelope = format!(
        "<?xml version=\"1.0\" encoding=\"utf-8\"?><s:Envelope xmlns:s=\"http://schemas.xmlsoap.org/soap/envelope/\" \
         s:encodingStyle=\"http://schemas.xmlsoap.org/soap/encoding/\"><s:Body><u:{nome} xmlns:u=\"urn:schemas-upnp-org:service:AVTransport:1\">\
         {corpo}</u:{nome}></s:Body></s:Envelope>"
    );
    agente()
        .post(controle)
        .header("Content-Type", "text/xml; charset=\"utf-8\"")
        .header("SOAPAction", &format!("\"urn:schemas-upnp-org:service:AVTransport:1#{nome}\""))
        .send(&envelope)
        .map(|r| r.status().is_success())
        .unwrap_or(false)
}

/// Metadados DIDL-Lite: várias TVs (Samsung, LG) só tocam com eles e com o tipo certo.
pub fn didl(titulo: &str, url: &str) -> String {
    let caminho = url.split('?').next().unwrap_or(url).to_lowercase();
    let tipo = if url.contains("m3u8") {
        "application/vnd.apple.mpegurl"
    } else if caminho.ends_with(".ts") || caminho.contains("/live/") {
        "video/mp2t"
    } else if caminho.ends_with(".mkv") {
        "video/x-matroska"
    } else if caminho.ends_with(".avi") {
        "video/x-msvideo"
    } else {
        "video/mp4"
    };
    format!(
        "<DIDL-Lite xmlns=\"urn:schemas-upnp-org:metadata-1-0/DIDL-Lite/\" xmlns:dc=\"http://purl.org/dc/elements/1.1/\" \
         xmlns:upnp=\"urn:schemas-upnp-org:metadata-1-0/upnp/\"><item id=\"0\" parentID=\"-1\" restricted=\"1\"><dc:title>{}</dc:title>\
         <upnp:class>object.item.videoItem</upnp:class><res protocolInfo=\"http-get:*:{tipo}:*\">{}</res></item></DIDL-Lite>",
        xml(titulo),
        xml(url)
    )
}

fn xml(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

fn desfazer(s: &str) -> String {
    s.replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&apos;", "'").replace("&amp;", "&")
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn didl_escapa_e_escolhe_o_tipo() {
        let d = didl("A & <B>", "http://x/live/a.ts?b=1&c=2");
        assert!(d.contains("A &amp; &lt;B&gt;"));
        assert!(d.contains("video/mp2t"));
        assert!(d.contains("b=1&amp;c=2"));
        assert!(didl("x", "http://x/a.m3u8").contains("application/vnd.apple.mpegurl"));
    }

    #[test]
    fn junta_o_controle() {
        assert_eq!(juntar("http://1.2.3.4:7676/smp_11_", "/smp_19_"), "http://1.2.3.4:7676/smp_19_");
        assert_eq!(juntar("http://1.2.3.4:80/dev/desc.xml", "ctl/av"), "http://1.2.3.4:80/dev/ctl/av");
        assert_eq!(juntar("http://a/", "http://b/c"), "http://b/c");
    }

    /// Na rede de verdade (não toca nada): `cargo test acha_tv -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn acha_tv_na_rede() {
        let tvs = procurar(3);
        eprintln!("DLNA: {tvs:?}");
        assert!(!tvs.is_empty());
    }
}
