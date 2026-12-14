//! Filtro do Ao vivo: todas as listas ou só uma que a pessoa colocou (a lista
//! principal, uma de "Minhas listas" ou um addon de canais). Mesma regra dos
//! outros apps.

use std::collections::HashSet;

use crate::catalogo::Canal;

pub struct Origem {
    pub id: String,
    pub nome: String,
    fontes: HashSet<String>,
    /// A lista principal é o que não veio de nenhuma das outras.
    principal: bool,
}

impl Origem {
    pub fn tem(&self, canal: &Canal) -> bool {
        let fonte = canal.fontes.first().map(|f| f.url.as_str()).unwrap_or_default();
        self.fontes.contains(fonte) != self.principal
    }
}

/// As listas que têm canal na tela. Vazio quando só há uma: não há o que filtrar.
pub fn origens(canais: &[Canal], minhas: &[crate::minhas_listas::Lista]) -> Vec<Origem> {
    let mut outras = Vec::new();
    for l in minhas.iter().filter(|l| l.ativa) {
        outras.push((format!("l:{}", l.id), l.nome.clone(), crate::minhas_listas::fontes_de(&l.id)));
    }
    for a in crate::addons::ativos() {
        let prefixo = crate::addons_canais::prefixo_de(&a.manifest.id);
        let fontes = canais
            .iter()
            .filter_map(|c| c.fontes.first())
            .filter(|f| f.url.starts_with(&prefixo))
            .map(|f| f.url.clone())
            .collect();
        outras.push((format!("a:{}", a.manifest.id), a.manifest.name.clone(), fontes));
    }
    let de_fora: HashSet<String> = outras.iter().flat_map(|(_, _, f)| f.iter().cloned()).collect();
    let mut todas = vec![Origem { id: "principal".into(), nome: "Lista principal".into(), fontes: de_fora, principal: true }];
    todas.extend(outras.into_iter().map(|(id, nome, fontes)| Origem { id, nome, fontes, principal: false }));
    todas.retain(|o| canais.iter().any(|c| o.tem(c)));
    if todas.len() < 2 {
        todas.clear();
    }
    todas
}
