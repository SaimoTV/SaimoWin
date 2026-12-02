//! Tocador de torrent embutido: toca fonte de addon que só tem `infoHash`, sem
//! depender de Debrid (como o Stremio faz).
//!
//! O motor é a biblioteca `saimo-torrent` (Rust, librqbit), dentro do próprio
//! executável. Ele abre um servidor só em 127.0.0.1 e o mpv toca
//! `http://127.0.0.1:<porta>/tocar?m=<magnet>&f=<arquivo>` como um link comum:
//! baixa primeiro o trecho que o player pede (inclusive ao avançar) e o resto
//! depois. Ao fechar cada filme, `/parar` apaga o que baixou.

use std::sync::{Mutex, OnceLock};

/// Porta do motor, depois de ligado (uma vez por execução do app).
fn porta() -> &'static Mutex<Option<u16>> {
    static P: OnceLock<Mutex<Option<u16>>> = OnceLock::new();
    P.get_or_init(|| Mutex::new(None))
}

pub fn disponivel() -> bool {
    true
}

/// Liga o motor numa thread do próprio app. Antes ele era o saimo-torrent.exe,
/// aberto escondido ao lado do app: um segundo executável assim é o que os
/// antivírus marcavam como trojan genérico (3.5.4).
fn iniciar() -> Result<u16, String> {
    let mut guarda = porta().lock().unwrap();
    if let Some(p) = *guarda {
        return Ok(p);
    }
    let pasta = std::env::temp_dir().join("SaimoTV").join("torrent");
    let p = saimo_torrent::iniciar_em_segundo_plano(pasta, 8192)
        .map_err(|e| format!("Não foi possível iniciar o motor de torrent: {e:#}"))?;
    *guarda = Some(p);
    Ok(p)
}

fn escapar(texto: &str) -> String {
    texto
        .bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => (b as char).to_string(),
            _ => format!("%{b:02X}"),
        })
        .collect()
}

/// Endereço local para o mpv tocar o torrent.
pub fn endereco(magnet: &str, file_idx: Option<usize>) -> Result<String, String> {
    let porta = iniciar()?;
    let mut url = format!("http://127.0.0.1:{porta}/tocar?m={}", escapar(magnet));
    if let Some(f) = file_idx {
        url.push_str(&format!("&f={f}"));
    }
    Ok(url)
}

pub fn eh_endereco_do_motor(url: &str) -> bool {
    url.starts_with("http://127.0.0.1:") && url.contains("/tocar?m=")
}

/// O filme fechou: apaga o que baixou. O motor continua no ar.
pub fn limpar() {
    let porta = *porta().lock().unwrap();
    if let Some(p) = porta {
        std::thread::spawn(move || {
            let _ = ureq_parar(p);
        });
    }
}

fn ureq_parar(porta: u16) -> std::io::Result<()> {
    use std::io::{Read, Write};
    let mut s = std::net::TcpStream::connect(("127.0.0.1", porta))?;
    s.set_read_timeout(Some(std::time::Duration::from_secs(5)))?;
    s.write_all(b"GET /parar HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n\r\n")?;
    let mut lixo = Vec::new();
    let _ = s.read_to_end(&mut lixo);
    Ok(())
}
