//! Arquivos com endereços (fontes, listas, add-ons, contas) ficam cifrados na
//! pasta do programa: quem abrir `%APPDATA%\SaimoTV` não lê link nenhum.
//!
//! Formato atual: texto `SAIMO2:` + base64(nonce (12 bytes) + ChaCha20-Poly1305).
//! O formato antigo (`SAIMO\x01` + bytes crus) ainda abre. Texto e não bytes crus: antivírus
//! de comportamento (Kaspersky "Inspetor do Sistema") tratava como sequestro de arquivos um
//! programa que regrava muitos arquivos com bytes aleatórios e acusava "PDM:Trojan.Win32.Generic". A chave é
//! sorteada na primeira vez e guardada em `chave.bin`; no Windows ela é
//! protegida pela conta do usuário (DPAPI), então o arquivo não serve em
//! outro usuário nem em outro computador. Arquivo antigo, em texto puro, é
//! lido normalmente e passa a ser cifrado na próxima gravação.

use chacha20poly1305::aead::{Aead, AeadCore, KeyInit, OsRng};
use chacha20poly1305::{ChaCha20Poly1305, Key, Nonce};
use std::io;
use std::path::Path;
use std::sync::OnceLock;

const MARCA: &[u8] = b"SAIMO\x01";
const MARCA_TEXTO: &[u8] = b"SAIMO2:";
const TAM_NONCE: usize = 12;

static CHAVE: OnceLock<[u8; 32]> = OnceLock::new();

fn chave() -> [u8; 32] {
    *CHAVE.get_or_init(carregar_chave)
}

fn carregar_chave() -> [u8; 32] {
    let caminho = crate::catalogo::pasta().join("chave.bin");
    if let Ok(bytes) = std::fs::read(&caminho) {
        if let Some(k) = abrir_chave(&bytes) {
            return k;
        }
    }
    let nova: [u8; 32] = ChaCha20Poly1305::generate_key(&mut OsRng).into();
    if let Some(envelope) = guardar_chave(&nova) {
        let _ = std::fs::write(&caminho, envelope);
    }
    nova
}

#[cfg(windows)]
fn guardar_chave(k: &[u8; 32]) -> Option<Vec<u8>> {
    dpapi::proteger(k)
}

#[cfg(windows)]
fn abrir_chave(b: &[u8]) -> Option<[u8; 32]> {
    dpapi::abrir(b)?.try_into().ok()
}

#[cfg(not(windows))]
fn guardar_chave(k: &[u8; 32]) -> Option<Vec<u8>> {
    Some(k.to_vec())
}

#[cfg(not(windows))]
fn abrir_chave(b: &[u8]) -> Option<[u8; 32]> {
    b.try_into().ok()
}

#[cfg(windows)]
mod dpapi {
    use windows::Win32::Foundation::{LocalFree, HLOCAL};
    use windows::Win32::Security::Cryptography::{CryptProtectData, CryptUnprotectData, CRYPT_INTEGER_BLOB};

    fn blob(d: &[u8]) -> CRYPT_INTEGER_BLOB {
        CRYPT_INTEGER_BLOB { cbData: d.len() as u32, pbData: d.as_ptr() as *mut u8 }
    }

    fn copiar_e_liberar(saida: CRYPT_INTEGER_BLOB) -> Vec<u8> {
        let v = unsafe { std::slice::from_raw_parts(saida.pbData, saida.cbData as usize) }.to_vec();
        unsafe { let _ = LocalFree(Some(HLOCAL(saida.pbData as *mut _))); }
        v
    }

    pub fn proteger(dados: &[u8]) -> Option<Vec<u8>> {
        let entrada = blob(dados);
        let mut saida = CRYPT_INTEGER_BLOB::default();
        unsafe { CryptProtectData(&entrada, None, None, None, None, 0, &mut saida).ok()? };
        Some(copiar_e_liberar(saida))
    }

    pub fn abrir(dados: &[u8]) -> Option<Vec<u8>> {
        let entrada = blob(dados);
        let mut saida = CRYPT_INTEGER_BLOB::default();
        unsafe { CryptUnprotectData(&entrada, None, None, None, None, 0, &mut saida).ok()? };
        Some(copiar_e_liberar(saida))
    }
}

/// Cifra `texto` no formato do arquivo.
pub fn cifrar(texto: &[u8]) -> Vec<u8> {
    let k = chave();
    let cifra = ChaCha20Poly1305::new(Key::from_slice(&k));
    let nonce = ChaCha20Poly1305::generate_nonce(&mut OsRng);
    let Ok(corpo) = cifra.encrypt(&nonce, texto) else { return texto.to_vec() };
    let mut bruto = Vec::with_capacity(TAM_NONCE + corpo.len());
    bruto.extend_from_slice(&nonce);
    bruto.extend_from_slice(&corpo);
    let mut out = MARCA_TEXTO.to_vec();
    out.extend_from_slice(base64(&bruto).as_bytes());
    out
}

const ALFABETO: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

fn base64(d: &[u8]) -> String {
    let mut s = String::with_capacity(d.len().div_ceil(3) * 4);
    for c in d.chunks(3) {
        let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        s.push(ALFABETO[(n >> 18 & 63) as usize] as char);
        s.push(ALFABETO[(n >> 12 & 63) as usize] as char);
        s.push(if c.len() > 1 { ALFABETO[(n >> 6 & 63) as usize] as char } else { '=' });
        s.push(if c.len() > 2 { ALFABETO[(n & 63) as usize] as char } else { '=' });
    }
    s
}

fn de_base64(t: &[u8]) -> Option<Vec<u8>> {
    let valor = |c: u8| -> Option<u32> {
        Some(match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => return None,
        } as u32)
    };
    let limpo: Vec<u8> = t.iter().copied().filter(|c| !c.is_ascii_whitespace()).collect();
    if limpo.len() % 4 != 0 {
        return None;
    }
    let mut out = Vec::with_capacity(limpo.len() / 4 * 3);
    for q in limpo.chunks(4) {
        let a = valor(q[0])?;
        let b = valor(q[1])?;
        out.push((a << 2 | b >> 4) as u8);
        if q[2] != b'=' {
            let c = valor(q[2])?;
            out.push(((b & 15) << 4 | c >> 2) as u8);
            if q[3] != b'=' {
                let d = valor(q[3])?;
                out.push(((c & 3) << 6 | d) as u8);
            }
        }
    }
    Some(out)
}

/// Abre o que `cifrar` fez; o que não tem a marca (arquivo antigo) volta como está.
pub fn decifrar(bytes: &[u8]) -> Option<Vec<u8>> {
    let convertido;
    let resto = if let Some(t) = bytes.strip_prefix(MARCA_TEXTO) {
        convertido = de_base64(t)?;
        &convertido[..]
    } else if let Some(r) = bytes.strip_prefix(MARCA) {
        r
    } else {
        return Some(bytes.to_vec());
    };
    if resto.len() < TAM_NONCE {
        return None;
    }
    let (nonce, corpo) = resto.split_at(TAM_NONCE);
    let k = chave();
    ChaCha20Poly1305::new(Key::from_slice(&k)).decrypt(Nonce::from_slice(nonce), corpo).ok()
}

/// Como `std::fs::read_to_string`, abrindo o arquivo cifrado.
pub fn ler(caminho: impl AsRef<Path>) -> io::Result<String> {
    let bytes = std::fs::read(caminho)?;
    let aberto = decifrar(&bytes).ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "arquivo protegido ilegível"))?;
    String::from_utf8(aberto).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))
}

/// Como `std::fs::write`, gravando cifrado. Conteúdo igual ao que já está no disco não é
/// regravado: regravar dezenas de arquivos sem mudança é o que antivírus vê como sequestro.
pub fn gravar(caminho: impl AsRef<Path>, dados: impl AsRef<[u8]>) -> io::Result<()> {
    let caminho = caminho.as_ref();
    let dados = dados.as_ref();
    if let Ok(atual) = std::fs::read(caminho) {
        if atual.starts_with(MARCA_TEXTO) && decifrar(&atual).as_deref() == Some(dados) {
            return Ok(());
        }
    }
    std::fs::write(caminho, cifrar(dados))
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn cifra_e_abre_sem_deixar_o_texto_a_vista() {
        let texto = "fonte: https://exemplo.com/canal.m3u8";
        let c = cifrar(texto.as_bytes());
        assert!(c.starts_with(MARCA_TEXTO));
        assert!(c.iter().all(|b| b.is_ascii_graphic()));
        assert!(!String::from_utf8_lossy(&c).contains("exemplo.com"));
        assert_eq!(decifrar(&c).unwrap(), texto.as_bytes());
    }

    #[test]
    fn arquivo_antigo_em_texto_puro_ainda_abre() {
        assert_eq!(decifrar(b"link antigo").unwrap(), b"link antigo");
    }

    #[test]
    fn corpo_alterado_nao_abre() {
        let mut c = cifrar(b"abcdefgh");
        let n = c.len();
        c[n - 3] = if c[n - 3] == b'A' { b'B' } else { b'A' };
        assert!(decifrar(&c).is_none());
    }

    #[test]
    fn formato_antigo_de_bytes_ainda_abre() {
        let k = chave();
        let cifra = ChaCha20Poly1305::new(Key::from_slice(&k));
        let nonce = ChaCha20Poly1305::generate_nonce(&mut OsRng);
        let corpo = cifra.encrypt(&nonce, b"velho".as_ref()).unwrap();
        let mut antigo = MARCA.to_vec();
        antigo.extend_from_slice(&nonce);
        antigo.extend_from_slice(&corpo);
        assert_eq!(decifrar(&antigo).unwrap(), b"velho");
    }

    #[test]
    fn base64_ida_e_volta() {
        for n in 0..40 {
            let d: Vec<u8> = (0..n).map(|i| (i * 37 + 11) as u8).collect();
            assert_eq!(de_base64(base64(&d).as_bytes()).unwrap(), d);
        }
    }
}
