//! Listas cifradas (SaimoCatalogos/docs/listas-cifradas.md), como no TV Box.
//!
//! Um endereço de listas que publica `c/k` é lido cifrado: o pedido de
//! `base + arquivo` vira o arquivo opaco em `base + c/`, aberto aqui. Endereço
//! sem `c/k` (lista de terceiro) segue como sempre. A chave deste app entra no
//! build (`build.rs`, partida em três) e não existe no código-fonte.

use aes_gcm::aead::{Aead, KeyInit, Payload};
use aes_gcm::{Aes256Gcm, Key, Nonce};
use hmac::{Hmac, Mac};
use std::collections::{HashMap, HashSet};
use std::io::Read;
use std::sync::Mutex;

include!(concat!(env!("OUT_DIR"), "/chaves.rs"));

const ENVELOPE: &[u8] = b"SXK1";
const ARQUIVO: &[u8] = b"SX1\0";
const ENTRADA: usize = 4 + 12 + 64 + 16;

#[derive(Clone, Copy)]
pub struct Chaves {
    dados: [u8; 32],
    nomes: [u8; 32],
}

/// As três partes só se juntam aqui.
fn chave_do_app() -> [u8; 32] {
    let (a, b, c) = (std::hint::black_box(&PARTE_A), std::hint::black_box(&PARTE_B), std::hint::black_box(&PARTE_C));
    std::array::from_fn(|i| c[i] ^ a[31 - i] ^ b[(i * 7 + 3) % 32].rotate_left(3))
}

fn abrir(chave: &[u8; 32], bytes: &[u8], aad: &[u8]) -> Option<Vec<u8>> {
    if bytes.len() < 12 {
        return None;
    }
    Aes256Gcm::new(Key::<Aes256Gcm>::from_slice(chave))
        .decrypt(Nonce::from_slice(&bytes[..12]), Payload { msg: &bytes[12..], aad })
        .ok()
}

/// O envelope `c/k`: as chaves das listas, se houver uma entrada deste app.
pub fn abrir_envelope(bytes: &[u8], id: &str, chave: &[u8; 32]) -> Option<Chaves> {
    if bytes.len() < 5 || !bytes.starts_with(ENVELOPE) {
        return None;
    }
    let entrada = (0..bytes[4] as usize)
        .filter_map(|i| bytes.get(5 + i * ENTRADA..5 + (i + 1) * ENTRADA))
        .find(|e| &e[..4] == id.as_bytes())?;
    let carga = abrir(chave, &entrada[4..], format!("SXK1{id}").as_bytes())?;
    Some(Chaves { dados: carga.get(..32)?.try_into().ok()?, nomes: carga.get(32..64)?.try_into().ok()? })
}

/// Nome do arquivo em `c/` para o caminho da lista (ex.: `catalogo.txt`).
pub fn nome_opaco(chaves: &Chaves, caminho: &str) -> String {
    let mut mac = <Hmac<sha2::Sha256> as Mac>::new_from_slice(&chaves.nomes).expect("HMAC aceita qualquer chave");
    mac.update(caminho.as_bytes());
    mac.finalize().into_bytes()[..16].iter().map(|b| format!("{b:02x}")).collect()
}

/// Abre um arquivo de `c/`. `None` se foi alterado ou trocado por outro.
pub fn abrir_arquivo(chaves: &Chaves, caminho: &str, bytes: &[u8]) -> Option<String> {
    let gz = abrir(&chaves.dados, bytes.strip_prefix(ARQUIVO)?, caminho.as_bytes())?;
    let mut texto = String::new();
    flate2::read::GzDecoder::new(gz.as_slice()).read_to_string(&mut texto).ok()?;
    Some(texto)
}

/// Endereços ainda não escolhidos que vão ser testados.
static CANDIDATAS: Mutex<Option<HashSet<String>>> = Mutex::new(None);
/// O que cada endereço respondeu no `c/k`, até o programa fechar.
static BASES: Mutex<Option<HashMap<String, Option<Chaves>>>> = Mutex::new(None);

pub fn candidata(base: &str) {
    CANDIDATAS.lock().unwrap().get_or_insert_default().insert(base.to_string());
}

/// O endereço de listas do pedido e o caminho dentro dele.
fn separar(url: &str) -> Option<(String, String)> {
    let mut bases: Vec<String> = [crate::listas::canais(), crate::listas::filmes()].into_iter().flatten().collect();
    bases.extend(CANDIDATAS.lock().unwrap().iter().flatten().cloned());
    let base = bases.into_iter().find(|b| url.starts_with(b.as_str()))?;
    let caminho = sem_codificacao(&url[base.len()..]);
    let aberto = caminho.is_empty() || caminho == "versao.json" || caminho == "apoiadores.txt" || caminho.starts_with("c/");
    (!aberto).then_some((base, caminho))
}

/// `filmes-%23.txt` é o arquivo `filmes-#.txt`.
fn sem_codificacao(s: &str) -> String {
    let b = s.as_bytes();
    let mut saida = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        let hex = (b[i] == b'%').then(|| s.get(i + 1..i + 3)).flatten().and_then(|h| u8::from_str_radix(h, 16).ok());
        match hex {
            Some(v) => {
                saida.push(v);
                i += 3;
            }
            None => {
                saida.push(b[i]);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&saida).into_owned()
}

fn chaves_de(base: &str) -> Option<Chaves> {
    if let Some(c) = BASES.lock().unwrap().get_or_insert_default().get(base) {
        return *c;
    }
    let chaves = match crate::rede::baixar(&format!("{base}c/k")) {
        Ok(bytes) => abrir_envelope(&bytes, APP_ID, &chave_do_app()),
        // Endereço sem `c/k`: lista comum. Rede fora ou erro do servidor não
        // decide nada: pergunta de novo no próximo pedido.
        Err(Some(codigo)) if codigo < 500 => None,
        Err(_) => return None,
    };
    BASES.lock().unwrap().get_or_insert_default().insert(base.to_string(), chaves);
    chaves
}

/// `None`: o pedido não é de uma lista cifrada, segue como veio. `Some`: o
/// texto aberto, ou `None` se não deu para baixar ou abrir.
pub fn texto(url: &str) -> Option<Option<String>> {
    let (base, caminho) = separar(url)?;
    let chaves = chaves_de(&base)?;
    let endereco = format!("{base}c/{}", nome_opaco(&chaves, &caminho));
    Some(crate::rede::baixar(&endereco).ok().and_then(|b| abrir_arquivo(&chaves, &caminho, &b)))
}

/// O mesmo para o teste "o endereço responde?".
pub fn existe(url: &str) -> Option<bool> {
    texto(url).map(|t| t.is_some())
}

#[cfg(test)]
mod testes {
    use super::*;

    // Arquivos cifrados de verdade pelo cifrar_listas.mjs com chaves só de teste.
    const K: &[u8] = include_bytes!("cofre_teste/k");
    const TEXTO: &str = "primeira linha\nsegunda linha com acentos: ção\n";

    fn arquivo(chaves: &Chaves, caminho: &str) -> Vec<u8> {
        let nome = nome_opaco(chaves, caminho);
        std::fs::read(format!("{}/src/cofre_teste/{nome}", env!("CARGO_MANIFEST_DIR"))).unwrap()
    }

    #[test]
    fn abre_cada_arquivo_pelo_caminho() {
        let c = abrir_envelope(K, "a001", &[0x33; 32]).unwrap();
        for caminho in ["catalogo.txt", "filmes-#.txt"] {
            assert_eq!(abrir_arquivo(&c, caminho, &arquivo(&c, caminho)).as_deref(), Some(TEXTO));
        }
    }

    #[test]
    fn recusa_chave_errada_e_arquivo_trocado() {
        assert!(abrir_envelope(K, "a001", &[0x44; 32]).is_none());
        assert!(abrir_envelope(K, "zzzz", &[0x33; 32]).is_none());
        assert!(abrir_envelope(b"<html>", "a001", &[0x33; 32]).is_none());
        let c = abrir_envelope(K, "a001", &[0x33; 32]).unwrap();
        let mut certo = arquivo(&c, "catalogo.txt");
        assert!(abrir_arquivo(&c, "canais.txt", &certo).is_none());
        *certo.last_mut().unwrap() ^= 1;
        assert!(abrir_arquivo(&c, "catalogo.txt", &certo).is_none());
    }

    #[test]
    fn caminho_codificado() {
        assert_eq!(sem_codificacao("filmes-%23.txt"), "filmes-#.txt");
        assert_eq!(sem_codificacao("a%2"), "a%2");
    }

    /// Lê o que está publicado: `SAIMO_COFRE_BASE=https://…/ cargo test publicadas -- --ignored`.
    #[test]
    #[ignore]
    fn publicadas_abrem() {
        let base = std::env::var("SAIMO_COFRE_BASE").expect("SAIMO_COFRE_BASE");
        let arquivo = std::env::var("SAIMO_COFRE_ARQUIVO").unwrap_or_else(|_| "catalogo.txt".into());
        candidata(&base);
        let aberto = texto(&format!("{base}{arquivo}")).expect("sem c/k para este app").expect("não abriu");
        let claro = crate::rede::baixar(&format!("{base}{arquivo}")).map(|b| String::from_utf8_lossy(&b).into_owned()).ok();
        assert_eq!(Some(aberto), claro, "cifrado difere do aberto");
    }
}
