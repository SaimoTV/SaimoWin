//! Coleções do acervo: franquias (Marvel, DC, Star Wars...), estúdios e canais
//! (Pixar, Netflix, HBO...) e temas. Vem de `colecoes.txt` (gerar_colecoes.py,
//! do TMDB): "filtro<TAB>id<TAB>grupo<TAB>rótulo" e depois "tipo<TAB>título<TAB>ids".

use std::collections::HashMap;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Filtro {
    pub id: String,
    pub grupo: String,
    pub rotulo: String,
}

#[derive(Default)]
pub struct ColecoesVod {
    pub filtros: Vec<Filtro>,
    mapa: HashMap<String, Vec<String>>,
}

impl ColecoesVod {
    pub fn vazio(&self) -> bool {
        self.filtros.is_empty()
    }

    pub fn tem(&self, titulo: &str, serie: bool, id: &str) -> bool {
        let p = if serie { "s|" } else { "f|" };
        let achou = self.mapa.get(&format!("{p}{titulo}")).or_else(|| {
            let t = titulo.trim_end();
            let i = t.rfind(" (")?;
            (t.ends_with(')') && t.len() - i == 7).then(|| self.mapa.get(&format!("{p}{}", &t[..i])))?
        });
        achou.is_some_and(|l| l.iter().any(|c| c == id))
    }
}

pub fn ler(texto: &str) -> ColecoesVod {
    let mut filtros = Vec::new();
    let mut mapa = HashMap::with_capacity(8_000);
    for linha in texto.lines() {
        if linha.starts_with('#') || linha.is_empty() {
            continue;
        }
        let c: Vec<&str> = linha.split('\t').collect();
        if c[0] == "filtro" && c.len() >= 4 {
            filtros.push(Filtro { id: c[1].to_string(), grupo: c[2].to_string(), rotulo: c[3].trim().to_string() });
            continue;
        }
        if c.len() < 3 || (c[0] != "f" && c[0] != "s") {
            continue;
        }
        let ids: Vec<String> = c[2].split(',').map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect();
        if !ids.is_empty() {
            mapa.insert(format!("{}|{}", c[0], c[1]), ids);
        }
    }
    ColecoesVod { filtros, mapa }
}

pub fn baixar() -> ColecoesVod {
    crate::vod::arquivo_publico("colecoes.txt").map(|t| ler(&t)).unwrap_or_default()
}

#[cfg(test)]
mod testes {
    #[test]
    fn le_filtros_e_titulos() {
        let c = super::ler("# x\nfiltro\tmarvel\tFranquias\tMarvel\nfiltro\tpixar\tEstúdios e canais\tPixar\nf\tHomem de Ferro (2008)\tmarvel\ns\tLoki\tmarvel,disneyplus\n");
        assert_eq!(c.filtros.len(), 2);
        assert!(c.tem("Homem de Ferro (2008)", false, "marvel"));
        assert!(c.tem("Loki", true, "marvel"));
        assert!(!c.tem("Loki", false, "marvel"));
        assert!(!c.tem("Loki", true, "pixar"));
    }
}
