//! Arquivos com endereços (fontes, listas, add-ons, contas) ficam cifrados na
//! pasta do programa: quem abrir `%APPDATA%\SaimoTV` não lê link nenhum.
//!
//! Formato: `SAIMO\x01` + nonce (12 bytes) + ChaCha20-Poly1305. A chave é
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
    let mut out = Vec::with_capacity(MARCA.len() + TAM_NONCE + corpo.len());
    out.extend_from_slice(MARCA);
    out.extend_from_slice(&nonce);
    out.extend_from_slice(&corpo);
    out
}

/// Abre o que `cifrar` fez; o que não tem a marca (arquivo antigo) volta como está.
pub fn decifrar(bytes: &[u8]) -> Option<Vec<u8>> {
    let Some(resto) = bytes.strip_prefix(MARCA) else { return Some(bytes.to_vec()) };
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

/// Como `std::fs::write`, gravando cifrado.
pub fn gravar(caminho: impl AsRef<Path>, dados: impl AsRef<[u8]>) -> io::Result<()> {
    std::fs::write(caminho, cifrar(dados.as_ref()))
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn cifra_e_abre_sem_deixar_o_texto_a_vista() {
        let texto = "fonte: https://exemplo.com/canal.m3u8";
        let c = cifrar(texto.as_bytes());
        assert!(c.starts_with(MARCA));
        assert!(!String::from_utf8_lossy(&c).contains("exemplo.com"));
        assert_eq!(decifrar(&c).unwrap(), texto.as_bytes());
    }

    #[test]
    fn arquivo_antigo_em_texto_puro_ainda_abre() {
        assert_eq!(decifrar(b"link antigo").unwrap(), b"link antigo");
    }

    #[test]
    fn corpo_alterado_nao_abre() {
        let mut c = cifrar(b"abc");
        let n = c.len();
        c[n - 1] ^= 1;
        assert!(decifrar(&c).is_none());
    }
}
