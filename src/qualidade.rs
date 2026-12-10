//! Qualidade preferida: um ajuste só, guardado no aparelho, que decide qual
//! fonte abre primeiro em filmes, séries, canais ao vivo e addons.
//!
//! A escolha é um teto: abre a melhor fonte que não passa dela; as que passam
//! ficam de reserva, da mais próxima para a mais distante. Em "Automática"
//! nada muda em relação ao comportamento de sempre.

use std::sync::atomic::{AtomicU8, Ordering};

const ARQUIVO: &str = "qualidade_preferida.txt";
const SEM_LER: u8 = u8::MAX;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Preferida {
    Automatica,
    QuatroK,
    FullHd,
    Hd,
    Sd,
}

/// A marca de qualidade de uma fonte, venha de onde vier.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Marca {
    QuatroK,
    FullHd,
    Hdr,
    Hd,
    Sd,
}

impl Preferida {
    const TODAS: [Preferida; 5] = [Self::Automatica, Self::QuatroK, Self::FullHd, Self::Hd, Self::Sd];

    pub fn nome(self) -> &'static str {
        match self {
            Self::Automatica => "Automática",
            Self::QuatroK => "4K",
            Self::FullHd => "Full HD",
            Self::Hd => "HD",
            Self::Sd => "SD",
        }
    }

    fn codigo(self) -> &'static str {
        match self {
            Self::Automatica => "auto",
            Self::QuatroK => "4k",
            Self::FullHd => "fhd",
            Self::Hd => "hd",
            Self::Sd => "sd",
        }
    }

    fn do_codigo(texto: &str) -> Self {
        Self::TODAS.into_iter().find(|p| p.codigo() == texto.trim()).unwrap_or(Self::Automatica)
    }

    pub fn seguinte(self) -> Self {
        Self::TODAS[(self as usize + 1) % Self::TODAS.len()]
    }

    /// Ordem de uma fonte nesta preferência: quanto menor, antes.
    pub fn posicao(self, marca: Option<Marca>) -> (u8, u8) {
        let teto = match self {
            // A ordem de sempre: 4K, FHD/HDR, sem marca, HD, SD.
            Self::Automatica => {
                return match marca {
                    Some(Marca::QuatroK) => (0, 0),
                    Some(Marca::FullHd) | Some(Marca::Hdr) => (1, 0),
                    None => (2, 0),
                    Some(Marca::Hd) => (3, 0),
                    Some(Marca::Sd) => (4, 0),
                };
            }
            Self::QuatroK => 4,
            Self::FullHd => 3,
            Self::Hd => 2,
            Self::Sd => 1,
        };
        // Sem marca costuma ser 1080p. HDR costuma ser HEVC de 10 bits, tão
        // pesado quanto o 4K: abaixo do teto 4K ele conta como 4K.
        let (nivel, desempate) = match marca {
            Some(Marca::QuatroK) => (4, 0),
            Some(Marca::Hdr) if teto < 4 => (4, 1),
            Some(Marca::Hdr) => (3, 1),
            Some(Marca::FullHd) => (3, 0),
            None => (3, 2),
            Some(Marca::Hd) => (2, 0),
            Some(Marca::Sd) => (1, 0),
        };
        if nivel <= teto {
            (0, (teto - nivel) * 3 + desempate)
        } else {
            (1, (nivel - teto) * 3 + desempate)
        }
    }
}

/// Lê a marca de um texto livre: "4k", "FHD · 1920x1080", "HD · 1280x720",
/// "Full HD", "1080p", o nome de um stream de addon…
pub fn marca(texto: &str) -> Option<Marca> {
    let t = texto.to_lowercase().replace("full hd", "fhd");
    let palavras: Vec<&str> = t.split(|c: char| !c.is_alphanumeric()).filter(|p| !p.is_empty()).collect();
    let tem = |opcoes: &[&str]| palavras.iter().any(|p| opcoes.contains(p));
    if tem(&["4k", "uhd", "2160p", "2160"]) {
        Some(Marca::QuatroK)
    } else if tem(&["hdr", "hdr10"]) {
        Some(Marca::Hdr)
    } else if tem(&["fhd", "1080p", "1080i", "1080", "1920x1080"]) {
        Some(Marca::FullHd)
    } else if tem(&["hd", "720p", "720", "1280x720"]) {
        Some(Marca::Hd)
    } else if tem(&["sd", "576p", "576i", "480p", "360p", "720x576"]) {
        Some(Marca::Sd)
    } else {
        None
    }
}

static ATUAL: AtomicU8 = AtomicU8::new(SEM_LER);

fn caminho() -> std::path::PathBuf {
    crate::catalogo::pasta().join(ARQUIVO)
}

/// A preferência guardada; o arquivo é lido uma vez só.
pub fn preferida() -> Preferida {
    let i = ATUAL.load(Ordering::Relaxed);
    if i != SEM_LER {
        return Preferida::TODAS[i as usize];
    }
    let p = std::fs::read_to_string(caminho()).map(|t| Preferida::do_codigo(&t)).unwrap_or(Preferida::Automatica);
    ATUAL.store(p as u8, Ordering::Relaxed);
    p
}

pub fn guardar(p: Preferida) {
    ATUAL.store(p as u8, Ordering::Relaxed);
    let _ = std::fs::write(caminho(), p.codigo());
}

/// Põe na frente de cada canal as fontes da preferência. Em "Automática" a
/// ordem da lista fica como veio.
pub fn ordenar_canais(canais: &mut [crate::catalogo::Canal]) {
    let p = preferida();
    if p == Preferida::Automatica {
        return;
    }
    for c in canais {
        c.fontes.sort_by_key(|f| p.posicao(f.qualidade.as_deref().and_then(marca)));
    }
}

/// A fonte lembrada de um canal só vale se for tão boa, para a preferência,
/// quanto a primeira da lista (a troca automática por falha também é lembrada).
pub fn lembrada_vale(canal: &crate::catalogo::Canal, i: usize) -> bool {
    let p = preferida();
    if p == Preferida::Automatica {
        return true;
    }
    let faixa = |i: usize| canal.fontes.get(i).map(|f| p.posicao(f.qualidade.as_deref().and_then(marca)));
    faixa(i) == faixa(0)
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn le_os_rotulos_das_listas() {
        for (texto, esperada) in [
            ("4k", Some(Marca::QuatroK)),
            ("uhd", Some(Marca::QuatroK)),
            ("2160p", Some(Marca::QuatroK)),
            ("fhd", Some(Marca::FullHd)),
            ("FHD · 1920x1080", Some(Marca::FullHd)),
            ("Full HD", Some(Marca::FullHd)),
            ("1080p", Some(Marca::FullHd)),
            ("hdr", Some(Marca::Hdr)),
            ("HD", Some(Marca::Hd)),
            ("HD · 1280x720", Some(Marca::Hd)),
            ("720p", Some(Marca::Hd)),
            ("SD · 720x576", Some(Marca::Sd)),
            ("576i", Some(Marca::Sd)),
            ("Torrentio\n4K HDR", Some(Marca::QuatroK)),
            ("Qualidade não informada", None),
            ("", None),
        ] {
            assert_eq!(marca(texto), esperada, "{texto:?}");
        }
    }

    fn ordem(p: Preferida) -> Vec<Option<Marca>> {
        use Marca::*;
        let mut v = vec![Some(Sd), Some(QuatroK), None, Some(FullHd), Some(Hd)];
        v.sort_by_key(|m| p.posicao(*m));
        v
    }

    #[test]
    fn automatica_mantem_a_ordem_de_sempre() {
        use Marca::*;
        assert_eq!(ordem(Preferida::Automatica), [Some(QuatroK), Some(FullHd), None, Some(Hd), Some(Sd)]);
        // FHD e HDR continuam empatados: vale a ordem da lista.
        assert_eq!(Preferida::Automatica.posicao(Some(Hdr)), Preferida::Automatica.posicao(Some(FullHd)));
    }

    #[test]
    fn a_preferencia_e_um_teto() {
        use Marca::*;
        assert_eq!(ordem(Preferida::QuatroK), [Some(QuatroK), Some(FullHd), None, Some(Hd), Some(Sd)]);
        assert_eq!(ordem(Preferida::FullHd), [Some(FullHd), None, Some(Hd), Some(Sd), Some(QuatroK)]);
        assert_eq!(ordem(Preferida::Hd), [Some(Hd), Some(Sd), Some(FullHd), None, Some(QuatroK)]);
        assert_eq!(ordem(Preferida::Sd), [Some(Sd), Some(Hd), Some(FullHd), None, Some(QuatroK)]);
        assert!(Preferida::FullHd.posicao(Some(Hd)) < Preferida::FullHd.posicao(Some(Hdr)));
    }

    #[test]
    fn o_ajuste_percorre_as_opcoes_e_volta() {
        let mut p = Preferida::Automatica;
        for esperado in ["4K", "Full HD", "HD", "SD", "Automática"] {
            p = p.seguinte();
            assert_eq!(p.nome(), esperado);
            assert_eq!(Preferida::do_codigo(p.codigo()), p);
        }
    }
}
