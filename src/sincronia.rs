//! Sincronia do Saimo Connect com o celular: onde parou em filmes e
//! episódios, títulos favoritos, canais favoritos, os dois endereços das
//! listas e as listas adicionadas. Mesmo formato da TV Box (`{"t":"dados"}`):
//!
//!   progresso:  {tipo:"f"|"s", titulo, ano, letra, temporada, episodio, pos, dur, em}
//!               pos e dur em milissegundos; em = quando foi visto (ms desde 1970)
//!   favTitulos: {tipo, titulo, ano, letra}
//!   favCanais:  nome do canal
//!   listas:     {canais, filmes, em, minhas: [{nome, link}]}
//!
//! Progresso: vale o mais recente. Favoritos: união. Endereços: vale o
//! escolhido por último; quem nunca escolheu fica com o que o outro escolheu.
//! Listas adicionadas: união pelo link. Remoções (remocoes.rs) viajam junto:
//! o que foi tirado num aparelho não volta pela união (só se entrar de novo depois).

use crate::{connect, listas, minhas_listas, progresso, App};
use serde_json::{json, Value};

/// "Série · T1 E2" -> ("Série", 1, 2).
fn episodio(chave: &str) -> Option<(String, u32, u32)> {
    let (serie, resto) = chave.rsplit_once(" · T")?;
    let (t, e) = resto.split_once(" E")?;
    Some((serie.to_string(), t.parse().ok()?, e.parse().ok()?))
}

/// "Nome (2020)" -> ("Nome", "2020").
fn separar_ano(nome: &str) -> (String, String) {
    if let Some(abre) = nome.strip_suffix(')').and_then(|s| s.rfind(" (").map(|i| (s, i))) {
        let (s, i) = abre;
        let ano = &s[i + 2..];
        if ano.len() == 4 && ano.chars().all(|c| c.is_ascii_digit()) {
            return (s[..i].to_string(), ano.to_string());
        }
    }
    (nome.to_string(), String::new())
}

fn agora_ms() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0)
}

/// A letra do arquivo do acervo onde o título mora.
fn letra(titulo: &str) -> String {
    match titulo.chars().next().map(|c| c.to_ascii_uppercase()) {
        Some(c) if c.is_ascii_uppercase() => c.to_string(),
        _ => "#".into(),
    }
}

impl App {
    /// Onde parou, títulos e canais favoritos de um perfil, no formato do pacote (lidos da pasta dele).
    fn campos_de(&self, id: &str) -> (Vec<Value>, Vec<Value>, Vec<String>) {
        let achado = |titulo: &str| self.acervo.iter().find(|a| a.titulo == titulo);
        let reg = crate::remocoes::ler(id);
        let mut lista = Vec::new();
        for (chave, pos, dur, em) in crate::perfis::progresso_de(id) {
            if pos <= 0.0 {
                continue;
            }
            let (tipo, titulo, ano, temporada, numero) = match episodio(&chave) {
                Some((serie, t, e)) => {
                    let (titulo, ano) = separar_ano(&serie);
                    ("s", titulo, ano, t, e)
                }
                None => ("f", chave.clone(), String::new(), 0, 0),
            };
            if crate::remocoes::titulo_removido(&reg.prog, tipo, &titulo, &ano, em) {
                continue;
            }
            let letra = achado(&titulo).map(|a| a.letra.clone()).unwrap_or_else(|| letra(&titulo));
            lista.push(json!({
                "tipo": tipo, "titulo": titulo, "ano": ano, "letra": letra,
                "temporada": temporada, "episodio": numero,
                "pos": (pos * 1000.0).round() as i64, "dur": (dur * 1000.0).round() as i64, "em": em,
            }));
        }
        let fav_titulos: Vec<Value> = crate::perfis::ler_lista_de(id, "favoritos-vod.txt")
            .iter()
            .map(|t| {
                let a = achado(t);
                let mut o = json!({
                    "tipo": if a.is_some_and(|a| a.serie) { "s" } else { "f" },
                    "titulo": t,
                    "ano": a.map(|a| a.ano.clone()).unwrap_or_default(),
                    "letra": a.map(|a| a.letra.clone()).unwrap_or_else(|| letra(t)),
                });
                if let Some(em) = reg.fav_em.get(t) {
                    o["em"] = json!(em);
                }
                o
            })
            .collect();
        (lista, fav_titulos, crate::perfis::ler_lista_de(id, "favoritos.txt"))
    }

    pub(crate) fn pacote_de_dados(&self) -> Value {
        // Os campos de sempre levam o perfil principal: apps sem perfis seguem funcionando.
        let (lista, fav_titulos, fav_canais) = self.campos_de(crate::perfis::PRINCIPAL);
        let perfis: Vec<Value> = crate::perfis::para_pacote()
            .into_iter()
            .map(|mut p| {
                let id = p["id"].as_str().unwrap_or_default().to_string();
                let (pr, ft, fc) = self.campos_de(&id);
                p["progresso"] = json!(pr);
                p["favTitulos"] = json!(ft);
                p["favCanais"] = json!(fc);
                crate::remocoes::anexar(&mut p, &crate::remocoes::ler(&id));
                p
            })
            .collect();
        let reg_listas = crate::remocoes::ler_listas();
        let minhas: Vec<Value> = minhas_listas::listar()
            .into_iter()
            .filter_map(|l| {
                l.link.map(|link| {
                    let mut o = json!({"nome": l.nome, "link": link});
                    if let Some(em) = reg_listas.em.get(&link) {
                        o["em"] = json!(em);
                    }
                    o
                })
            })
            .collect();
        let mut pacote = montar_pacote(
            lista,
            fav_titulos,
            fav_canais,
            minhas,
            crate::addons::para_connect(),
            &crate::debrid::config(),
        );
        pacote["perfis"] = json!(perfis);
        pacote["addonsRemovidos"] = json!(crate::addons::removidos_para_pacote());
        pacote["perfisRemovidos"] = json!(crate::perfis::remocoes_para_pacote());
        if !reg_listas.rem.is_empty() {
            pacote["listas"]["minhasRemovidas"] = json!(reg_listas.rem);
        }
        pacote
    }

    /// Manda a sincronia ao celular conectado.
    pub(crate) fn mandar_dados(&self) {
        if connect::tem_celular() {
            connect::enviar_dados(&self.pacote_de_dados());
        }
    }

    /// Onde parou e favoritos do perfil aberto, vindos do celular.
    fn aplicar_campos(&mut self, msg: &Value) {
        let num = |v: &Value, campo: &str| v.get(campo).and_then(Value::as_f64).unwrap_or(0.0);
        let texto = |v: &Value, campo: &str| v.get(campo).and_then(Value::as_str).unwrap_or("").to_string();
        let reg = crate::remocoes::juntar(&crate::perfis::id_ativo(), msg);

        // O que foi removido em outro aparelho depois de entrar aqui sai daqui também.
        for (chave, _, _, em) in progresso::todas() {
            let (tipo, titulo, ano) = match episodio(&chave) {
                Some((serie, _, _)) => {
                    let (t, a) = separar_ano(&serie);
                    ("s", t, a)
                }
                None => ("f", chave.clone(), String::new()),
            };
            if crate::remocoes::titulo_removido(&reg.prog, tipo, &titulo, &ano, em) {
                progresso::esquecer(&chave);
            }
        }
        let fav_antes = self.favoritos_vod.len();
        let acervo = &self.acervo;
        self.favoritos_vod.retain(|t| {
            let a = acervo.iter().find(|a| &a.titulo == t);
            let tipo = if a.is_some_and(|a| a.serie) { "s" } else { "f" };
            !crate::remocoes::fav_removido(&reg, tipo, t, &a.map(|a| a.ano.clone()).unwrap_or_default())
        });
        let mut mudou_vod = self.favoritos_vod.len() != fav_antes;
        let canais_antes = self.favoritos.len();
        self.favoritos.retain(|n| !crate::remocoes::canal_removido(&reg, n));
        let mut mudou_canais = self.favoritos.len() != canais_antes;

        for p in msg.get("progresso").and_then(Value::as_array).into_iter().flatten() {
            let titulo = texto(p, "titulo");
            if titulo.is_empty() {
                continue;
            }
            let tipo_p = if texto(p, "tipo") == "s" { "s" } else { "f" };
            if crate::remocoes::titulo_removido(&reg.prog, tipo_p, &titulo, &texto(p, "ano"), num(p, "em") as i64) {
                continue;
            }
            let chave = if texto(p, "tipo") == "s" {
                let (t, e) = (num(p, "temporada") as u32, num(p, "episodio") as u32);
                if t == 0 || e == 0 {
                    continue;
                }
                // A série aqui é chamada pelo nome do acervo (com o ano quando ele tem).
                let serie = self.nome_da_serie(&titulo, &texto(p, "ano"));
                format!("{serie} · T{t} E{e}")
            } else {
                titulo
            };
            progresso::importar(&chave, num(p, "pos") / 1000.0, num(p, "dur") / 1000.0, num(p, "em") as i64);
        }

        for f in msg.get("favTitulos").and_then(Value::as_array).into_iter().flatten() {
            let titulo = texto(f, "titulo");
            let tipo_f = if texto(f, "tipo") == "s" { "s" } else { "f" };
            if crate::remocoes::titulo_removido(&reg.fav, tipo_f, &titulo, &texto(f, "ano"), num(f, "em") as i64) {
                continue;
            }
            if !titulo.is_empty() && !self.favoritos_vod.contains(&titulo) {
                self.favoritos_vod.push(titulo);
                mudou_vod = true;
            }
        }
        if mudou_vod {
            crate::gravar_lista("favoritos-vod.txt", &self.favoritos_vod);
        }

        for nome in msg.get("favCanais").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str) {
            if !nome.is_empty() && !self.favoritos.iter().any(|f| f == nome) && !crate::remocoes::canal_removido(&reg, nome) {
                self.favoritos.push(nome.to_string());
                mudou_canais = true;
            }
        }
        if mudou_canais {
            crate::gravar_lista("favoritos.txt", &self.favoritos);
            self.reordenar();
        }

    }

    /// A chave do progresso aqui ("Série (2020) · T1 E2" ou o título do filme).
    fn chave_de_progresso(&self, p: &Value) -> Option<String> {
        let num = |campo: &str| p.get(campo).and_then(Value::as_f64).unwrap_or(0.0);
        let texto = |campo: &str| p.get(campo).and_then(Value::as_str).unwrap_or("").to_string();
        let titulo = texto("titulo");
        if titulo.is_empty() {
            return None;
        }
        if texto("tipo") != "s" {
            return Some(titulo);
        }
        let (t, e) = (num("temporada") as u32, num("episodio") as u32);
        if t == 0 || e == 0 {
            return None;
        }
        let serie = self.nome_da_serie(&titulo, &texto("ano"));
        Some(format!("{serie} · T{t} E{e}"))
    }

    /// O nome da série no acervo daqui ("Dark (2017)"). Sem o ano (as TVs
    /// Samsung/LG não mandam), vale a série do acervo com esse título e
    /// qualquer ano; antes entrava "Dark", que não casava com nada.
    fn nome_da_serie(&self, titulo: &str, ano: &str) -> String {
        if !ano.is_empty() {
            let com_ano = format!("{titulo} ({ano})");
            if self.acervo.iter().any(|a| a.serie && a.titulo == com_ano) {
                return com_ano;
            }
            return titulo.to_string();
        }
        let prefixo = format!("{titulo} (");
        self.acervo
            .iter()
            .find(|a| a.serie && a.titulo.starts_with(&prefixo) && a.titulo.ends_with(')'))
            .map(|a| a.titulo.clone())
            .unwrap_or_else(|| titulo.to_string())
    }

    /// Onde parou e favoritos de um perfil que não está aberto: direto na pasta dele.
    fn aplicar_campos_em(&self, id: &str, msg: &Value) {
        let num = |v: &Value, campo: &str| v.get(campo).and_then(Value::as_f64).unwrap_or(0.0);
        let texto = |v: &Value, campo: &str| v.get(campo).and_then(Value::as_str).unwrap_or("").to_string();
        let reg = crate::remocoes::juntar(id, msg);
        crate::perfis::esquecer_progresso_de(id, |chave, em| {
            let (tipo, titulo, ano) = match episodio(chave) {
                Some((serie, _, _)) => {
                    let (t, a) = separar_ano(&serie);
                    ("s", t, a)
                }
                None => ("f", chave.to_string(), String::new()),
            };
            crate::remocoes::titulo_removido(&reg.prog, tipo, &titulo, &ano, em)
        });
        for p in msg.get("progresso").and_then(Value::as_array).into_iter().flatten() {
            let tipo_p = if texto(p, "tipo") == "s" { "s" } else { "f" };
            if crate::remocoes::titulo_removido(&reg.prog, tipo_p, &texto(p, "titulo"), &texto(p, "ano"), num(p, "em") as i64) {
                continue;
            }
            if let Some(chave) = self.chave_de_progresso(p) {
                crate::perfis::importar_progresso_de(id, &chave, num(p, "pos") / 1000.0, num(p, "dur") / 1000.0, num(p, "em") as i64);
            }
        }
        let mut vod = crate::perfis::ler_lista_de(id, "favoritos-vod.txt");
        let antes_de_tudo = vod.len();
        vod.retain(|t| {
            let a = self.acervo.iter().find(|a| &a.titulo == t);
            let tipo = if a.is_some_and(|a| a.serie) { "s" } else { "f" };
            !crate::remocoes::fav_removido(&reg, tipo, t, &a.map(|a| a.ano.clone()).unwrap_or_default())
        });
        let tirou = vod.len() != antes_de_tudo;
        let antes = vod.len();
        for f in msg.get("favTitulos").and_then(Value::as_array).into_iter().flatten() {
            let t = f.get("titulo").and_then(Value::as_str).unwrap_or("");
            let tipo_f = if texto(f, "tipo") == "s" { "s" } else { "f" };
            if crate::remocoes::titulo_removido(&reg.fav, tipo_f, t, &texto(f, "ano"), num(f, "em") as i64) {
                continue;
            }
            if !t.is_empty() && !vod.iter().any(|x| x == t) {
                vod.push(t.to_string());
            }
        }
        if tirou || vod.len() != antes {
            crate::perfis::gravar_lista_de(id, "favoritos-vod.txt", &vod);
        }
        let mut canais = crate::perfis::ler_lista_de(id, "favoritos.txt");
        let antes_de_tudo = canais.len();
        canais.retain(|n| !crate::remocoes::canal_removido(&reg, n));
        let tirou = canais.len() != antes_de_tudo;
        let antes = canais.len();
        for nome in msg.get("favCanais").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str) {
            if !nome.is_empty() && !canais.iter().any(|f| f == nome) && !crate::remocoes::canal_removido(&reg, nome) {
                canais.push(nome.to_string());
            }
        }
        if tirou || canais.len() != antes {
            crate::perfis::gravar_lista_de(id, "favoritos.txt", &canais);
        }
    }

    /// Junta o que veio do celular ao que o Windows tem.
    pub(crate) fn aplicar_dados(&mut self, msg: &Value) {
        let ativo = crate::perfis::id_ativo();
        if let Some(lista) = msg.get("perfis").and_then(Value::as_array) {
            let remotos: Vec<(crate::perfis::Perfil, &Value)> = lista
                .iter()
                .filter_map(|o| {
                    let id = o.get("id")?.as_str()?.to_string();
                    let codigo = o.get("codigo").and_then(Value::as_str).unwrap_or("").to_string();
                    // Kids sem código não existe.
                    let kids = o.get("kids").and_then(Value::as_bool).unwrap_or(false) && !codigo.is_empty();
                    let idade_max = kids.then(|| o.get("idadeMax").and_then(Value::as_f64).map(|i| i as i32).filter(|i| crate::perfis::FAIXAS.contains(i)).unwrap_or(12));
                    Some((
                        crate::perfis::Perfil {
                            id,
                            nome: o.get("nome").and_then(Value::as_str).unwrap_or("").to_string(),
                            avatar: o.get("avatar").and_then(Value::as_str).unwrap_or("").to_string(),
                            em: o.get("em").and_then(Value::as_f64).unwrap_or(0.0),
                            kids,
                            codigo,
                            idade_max,
                        },
                        o,
                    ))
                })
                .collect();
            let remocoes: Vec<crate::perfis::Remocao> = msg
                .get("perfisRemovidos")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(|r| Some(crate::perfis::Remocao { id: r.get("id")?.as_str()?.to_string(), em: r.get("em").and_then(Value::as_f64).unwrap_or(0.0) }))
                .collect();
            let existem = crate::perfis::mesclar(&remotos.iter().map(|(p, _)| p.clone()).collect::<Vec<_>>(), &remocoes);
            for (p, o) in &remotos {
                if !existem.contains(&p.id) {
                    continue;
                }
                if p.id == ativo {
                    self.aplicar_campos(o);
                } else {
                    self.aplicar_campos_em(&p.id, o);
                }
            }
        } else if ativo == crate::perfis::PRINCIPAL {
            // Celular sem perfis: os campos de sempre são do perfil principal.
            self.aplicar_campos(msg);
        } else {
            self.aplicar_campos_em(crate::perfis::PRINCIPAL, msg);
        }

        if let Some(l) = msg.get("listas") {
            self.aplicar_listas_recebidas(l);
        }
        let removidos = msg.get("addonsRemovidos").and_then(Value::as_array);
        if let Some(arr) = msg.get("addons").and_then(Value::as_array) {
            crate::addons::aplicar_do_connect(arr);
            crate::addons::juntar_removidos(removidos);
            self.atualizar_descoberta_addons();
        } else if removidos.is_some() && crate::addons::juntar_removidos(removidos) {
            self.atualizar_descoberta_addons();
        }
        if let Some(d) = msg.get("debrid").filter(|v| v.is_object()) {
            crate::debrid::aplicar_do_connect(d);
        }
    }

    fn aplicar_listas_recebidas(&mut self, l: &Value) {
        let ler = |campo: &str| -> Option<Option<String>> {
            let v = l.get(campo)?.as_str()?;
            Some(if v.is_empty() { None } else { listas::normalizar(v).ok().flatten() })
        };
        if let (Some(canais), Some(filmes)) = (ler("canais"), ler("filmes")) {
            let em = l.get("em").and_then(Value::as_i64).unwrap_or(0);
            let local = listas::escolhidos_em();
            let (mut c, mut f) = (listas::canais(), listas::filmes());
            if em > local {
                c = canais;
                f = filmes;
            } else if local == 0 {
                // Aqui nunca se escolheu nada: fica o que o outro escolheu (e um
                // endereço que o outro não tem não apaga o daqui).
                if canais.is_some() {
                    c = canais;
                }
                if filmes.is_some() {
                    f = filmes;
                }
            }
            if c != listas::canais() || f != listas::filmes() {
                self.aplicar_listas(vec![(listas::Lista::Canais, c), (listas::Lista::Filmes, f)]);
                listas::definir_escolhidos_em(if em > local { em } else { agora_ms() });
            }
        }
        let reg = crate::remocoes::juntar_listas(l.get("minhasRemovidas"));
        for x in minhas_listas::listar() {
            if x.link.as_deref().is_some_and(|link| crate::remocoes::lista_removida(&reg, link, None)) {
                minhas_listas::remover_sem_anotar(&x.id);
            }
        }
        let ja: Vec<String> = minhas_listas::listar().into_iter().filter_map(|x| x.link).collect();
        let novas: Vec<(String, String)> = l
            .get("minhas")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(|m| {
                let link = m.get("link").and_then(Value::as_str)?.trim().to_string();
                let nome = m.get("nome").and_then(Value::as_str).unwrap_or("").to_string();
                let em = m.get("em").and_then(Value::as_i64).unwrap_or(0);
                ((link.starts_with("http://") || link.starts_with("https://"))
                    && !ja.contains(&link)
                    && !crate::remocoes::lista_removida(&reg, &link, Some(em)))
                .then_some((link, nome))
            })
            .collect();
        if !novas.is_empty() && !self.minhas_adicionando {
            // Todas numa thread só, em sequência (o limite de listas vale).
            self.minhas_em_fundo(None, true, move || {
                for (link, nome) in novas {
                    let _ = minhas_listas::adicionar(&link, &nome);
                }
                Ok(())
            });
        }
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn le_a_chave_do_episodio() {
        assert_eq!(episodio("Ted Lasso · T1 E2"), Some(("Ted Lasso".into(), 1, 2)));
        assert_eq!(episodio("Matrix"), None);
    }

    #[test]
    fn separa_o_ano_do_nome() {
        assert_eq!(separar_ano("Dark (2017)"), ("Dark".into(), "2017".into()));
        assert_eq!(separar_ano("1984"), ("1984".into(), String::new()));
        assert_eq!(separar_ano("Nome (Dublado)"), ("Nome (Dublado)".into(), String::new()));
    }

    #[test]
    fn pacote_so_inclui_debrid_quando_sincronizar_connect_estiver_ligado() {
        let mut cfg = crate::debrid::ConfigDebrid::default();
        cfg.real_debrid.enabled = true;
        cfg.real_debrid.api_key = "segredo".into();

        let p_off = montar_pacote(vec![], vec![], vec![], vec![], vec![], &cfg);
        assert!(p_off.get("addons").is_some());
        assert!(p_off.get("debrid").is_none());

        cfg.sincronizar_connect = true;
        let p_on = montar_pacote(vec![], vec![], vec![], vec![], vec![], &cfg);
        assert_eq!(p_on["debrid"]["realDebrid"]["apiKey"], "segredo");
    }

    #[test]
    fn pacote_legado_sem_addons_preserva_addons_locais() {
        let base = std::env::temp_dir().join(format!("saimo-sync-test-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&base);
        let p_addons = base.join("addons.json");
        let p_debrid = base.join("debrid.json");
        let _ = std::fs::remove_file(&p_addons);
        let _ = std::fs::remove_file(&p_debrid);

        let m = crate::addons::parsear_manifesto(&json!({
            "id": "org.teste",
            "name": "Local",
            "version": "1.0.0",
            "types": ["movie"],
            "resources": ["stream"]
        }))
        .unwrap();
        crate::addons::adicionar_manifesto_em(&p_addons, "https://local.addon", m);

        let legado = json!({"t": "dados", "progresso": []});
        aplicar_addons_e_debrid_em(&legado, &p_addons, &p_debrid);
        let apos = crate::addons::carregar_em(&p_addons);
        assert_eq!(apos.len(), 1);
        assert_eq!(apos[0].transport_url, "https://local.addon");
        let _ = std::fs::remove_dir_all(&base);
    }
}

pub fn montar_pacote(
    progresso: Vec<Value>,
    fav_titulos: Vec<Value>,
    fav_canais: Vec<String>,
    minhas: Vec<Value>,
    addons: Vec<Value>,
    debrid: &crate::debrid::ConfigDebrid,
) -> Value {
    let mut obj = serde_json::Map::new();
    obj.insert("t".into(), json!("dados"));
    obj.insert("progresso".into(), json!(progresso));
    obj.insert("favTitulos".into(), json!(fav_titulos));
    obj.insert("favCanais".into(), json!(fav_canais));
    obj.insert(
        "listas".into(),
        json!({
            "canais": listas::canais().unwrap_or_default(),
            "filmes": listas::filmes().unwrap_or_default(),
            "em": listas::escolhidos_em(),
            "minhas": minhas,
        }),
    );
    obj.insert("addons".into(), json!(addons));
    for (k, v) in crate::personalizado::pacote() {
        obj.insert(k, v);
    }
    if debrid.sincronizar_connect {
        if let Ok(v) = serde_json::to_value(debrid) {
            obj.insert("debrid".into(), v);
        }
    }
    Value::Object(obj)
}

#[cfg(test)]
pub fn aplicar_addons_e_debrid_em(msg: &Value, caminho_addons: &std::path::Path, caminho_debrid: &std::path::Path) {
    if let Some(arr) = msg.get("addons").and_then(Value::as_array) {
        crate::addons::aplicar_do_connect_em(caminho_addons, arr);
    }
    if let Some(d) = msg.get("debrid").filter(|v| v.is_object()) {
        crate::debrid::aplicar_do_connect_em(caminho_debrid, d);
    }
}
