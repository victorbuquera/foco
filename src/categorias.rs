use rusqlite::{OptionalExtension, params};
use rusqlite::types::{Assign, FromSql, FromSqlError, FromSqlResult, ToSql, ValueRef};
use serde::{Deserialize, Serialize};

use crate::comandos::{Erro, Foco};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Categoria {
    Trabalho,
    Distracao,
    /// Aparece na linha do tempo, mas não muda a nota.
    Neutro,
    /// Nunca é registrado.
    Ignorado,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Regra {
    /// Nome do app ou do site.
    pub nome: String,
    pub categoria: Categoria,
}

impl ToSql for Categoria {
    fn to_sql(&self, destino: Assign<'_>) -> rusqlite::Result<()> {
        let texto = match self {
            Categoria::Trabalho => "trabalho",
            Categoria::Distracao => "distracao",
            Categoria::Neutro => "neutro",
            Categoria::Ignorado => "ignorado",
        };
        texto.to_sql(destino)
    }
}

impl FromSql for Categoria {
    fn column_result(valor: ValueRef<'_>) -> FromSqlResult<Self> {
        match valor.as_str()? {
            "trabalho" => Ok(Categoria::Trabalho),
            "distracao" => Ok(Categoria::Distracao),
            "neutro" => Ok(Categoria::Neutro),
            "ignorado" => Ok(Categoria::Ignorado),
            _ => Err(FromSqlError::InvalidType),
        }
    }
}

impl Foco {
    pub(crate) fn listar_categorias(&self) -> Result<Vec<Regra>, Erro> {
        let mut consulta =
            self.conn.prepare_cached("SELECT nome, categoria FROM categorias ORDER BY nome COLLATE NOCASE")?;
        let regras = consulta
            .query_map([], |linha| Ok(Regra { nome: linha.get(0)?, categoria: linha.get(1)? }))?;
        Ok(regras.collect::<Result<_, _>>()?)
    }

    /// Sem regra própria, um site segue a do navegador. Por isso vale a última janela em que o nome apareceu.
    pub(crate) fn categoria_atual(&self, nome: &str) -> Result<Categoria, Erro> {
        let regras = self.listar_categorias()?;
        if let Some(regra) = regras.iter().find(|regra| igual(&regra.nome, nome)) {
            return Ok(regra.categoria);
        }
        let janela: Option<(String, String)> = self
            .conn
            .prepare_cached(
                "SELECT programa, titulo FROM atividades WHERE nome = ?1 ORDER BY encerrada_em DESC LIMIT 1",
            )?
            .query_row([nome], |linha| Ok((linha.get(0)?, linha.get(1)?)))
            .optional()?;
        Ok(janela.map_or(Categoria::Neutro, |(programa, titulo)| classificar(&regras, &programa, &titulo).1))
    }

    pub(crate) fn definir_categoria(&self, nome: &str, categoria: Categoria) -> Result<Vec<Regra>, Erro> {
        let nome = nome.trim();
        if nome.is_empty() {
            return Err(Erro::NomeVazio);
        }
        let existente = self.buscar_regra(nome)?;
        self.conn.execute(
            "INSERT INTO categorias (nome, categoria) VALUES (?1, ?2)
             ON CONFLICT (nome) DO UPDATE SET categoria = excluded.categoria",
            params![existente.as_deref().unwrap_or(nome), categoria],
        )?;
        self.reclassificar(categoria == Categoria::Ignorado)?;
        self.listar_categorias()
    }

    pub(crate) fn remover_categoria(&self, nome: &str) -> Result<Vec<Regra>, Erro> {
        let nome = self.buscar_regra(nome.trim())?.ok_or(Erro::CategoriaNaoEncontrada)?;
        self.conn.execute("DELETE FROM categorias WHERE nome = ?1", [nome])?;
        self.reclassificar(false)?;
        self.listar_categorias()
    }

    /// Nome como está gravado, sem diferenciar maiúsculas; o SQLite só faz isso com letras sem acento.
    fn buscar_regra(&self, nome: &str) -> Result<Option<String>, Erro> {
        let mut nomes = self.listar_categorias()?.into_iter().map(|regra| regra.nome);
        Ok(nomes.find(|existente| igual(existente, nome)))
    }
}

const SEPARADORES: [&str; 8] = [" - ", " – ", " — ", " | ", " • ", " · ", " / ", " : "];
const NAVEGADORES: [&str; 6] = ["Brave", "Chrome", "Edge", "Firefox", "Opera", "Vivaldi"];
/// Nomes curtos, como "X", aparecem dentro de muitos títulos: só valem quando são o nome inteiro.
const NOME_CURTO: usize = 2;

/// Nome com que a janela aparece na linha do tempo e a categoria dela.
pub(crate) fn classificar(regras: &[Regra], programa: &str, titulo: &str) -> (String, Categoria) {
    let partes = partes(sem_sinais(titulo));
    let textos = [&[programa], &partes[..]].concat();
    let cita = |nome: &str| textos.iter().any(|texto| posicao(texto, nome).is_some());
    if let Some(regra) = regras.iter().find(|r| r.categoria == Categoria::Ignorado && cita(&r.nome)) {
        return (regra.nome.clone(), regra.categoria);
    }

    let do_programa = regra_em(regras, programa);
    if !NAVEGADORES.iter().any(|navegador| posicao(programa, navegador).is_some()) {
        return match do_programa {
            Some(regra) => (regra.nome.clone(), regra.categoria),
            None => (programa.split(" - ").next().unwrap_or(programa).into(), Categoria::Neutro),
        };
    }

    // O nome do site costuma ser a última parte. Nas outras, só vale se for exatamente o nome:
    // "Como crescer no Instagram - Blog" fala do Instagram, mas não é o Instagram.
    let site = partes.last().and_then(|ultima| regra_em(regras, ultima)).or_else(|| {
        partes.iter().rev().find_map(|parte| regras.iter().find(|regra| igual(parte, &regra.nome)))
    });
    match site {
        Some(regra) => (regra.nome.clone(), regra.categoria),
        None => (
            partes.last().copied().unwrap_or(programa).into(),
            do_programa.map_or(Categoria::Neutro, |regra| regra.categoria),
        ),
    }
}

/// Contador de avisos e símbolo de progresso mudam a toda hora no começo do título, e a janela é a mesma.
pub(crate) fn sem_sinais(titulo: &str) -> &str {
    let simbolo = |c: char| c == '*' || c.is_whitespace() || !c.is_ascii() && !c.is_alphanumeric();
    let titulo = titulo.trim_start_matches(simbolo).trim_end();
    titulo
        .strip_prefix('(')
        .and_then(|resto| resto.split_once(") "))
        .filter(|(numero, _)| !numero.is_empty() && numero.chars().all(|c| c.is_ascii_digit() || c == '+'))
        .map_or(titulo, |(_, resto)| resto.trim())
}

/// Divide o título nos separadores e tira o nome do navegador do fim.
fn partes(titulo: &str) -> Vec<&str> {
    let mut partes = vec![titulo];
    for separador in SEPARADORES {
        partes = partes.into_iter().flat_map(|parte| parte.split(separador)).collect();
    }
    let mut partes: Vec<_> = partes.into_iter().map(str::trim).filter(|parte| !parte.is_empty()).collect();
    partes.pop_if(|ultima| NAVEGADORES.iter().any(|navegador| posicao(ultima, navegador).is_some()));
    // As páginas do Reddit terminam com o nome da comunidade, não do site.
    if let Some(ultima) = partes.last_mut().filter(|ultima| ultima.starts_with("r/")) {
        *ultima = "Reddit";
    }
    partes
}

/// A regra mais específica citada no texto. No empate, a última: "Adobe Photoshop Lightroom" é o Lightroom.
fn regra_em<'a>(regras: &'a [Regra], texto: &str) -> Option<&'a Regra> {
    regras
        .iter()
        .filter_map(|regra| Some(((regra.nome.chars().count(), posicao(texto, &regra.nome)?), regra)))
        .max_by_key(|(peso, _)| *peso)
        .map(|(_, regra)| regra)
}

fn igual(a: &str, b: &str) -> bool {
    a.to_lowercase() == b.to_lowercase()
}

/// Onde o nome aparece no texto como palavra inteira, sem diferenciar maiúsculas.
fn posicao(texto: &str, nome: &str) -> Option<usize> {
    let (texto, nome) = (texto.to_lowercase(), nome.to_lowercase());
    if nome.chars().count() <= NOME_CURTO {
        return (texto == nome).then_some(0);
    }
    let fora_de_palavra = |vizinho: Option<char>| !vizinho.is_some_and(char::is_alphanumeric);
    texto.match_indices(&nome).map(|(inicio, _)| inicio).find(|&inicio| {
        fora_de_palavra(texto[..inicio].chars().next_back())
            && fora_de_palavra(texto[inicio + nome.len()..].chars().next())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ver(programa: &str, titulo: &str) -> (String, Categoria) {
        classificar(&Foco::em_memoria().unwrap().listar_categorias().unwrap(), programa, titulo)
    }

    #[track_caller]
    fn site(titulo: &str, nome: &str, categoria: Categoria) {
        assert_eq!(ver("Brave Browser", titulo), (nome.into(), categoria), "{titulo}");
    }

    #[test]
    fn reconhece_o_site_pelo_titulo_do_navegador() {
        site("(3) Making of - YouTube - Brave", "YouTube", Categoria::Distracao);
        site("Fulano (@fulano) • Fotos e vídeos do Instagram - Brave", "Instagram", Categoria::Distracao);
        site("(20+) Facebook - Brave", "Facebook", Categoria::Distracao);
        site("Página inicial / X - Brave", "X", Categoria::Distracao);
        site("Qual lente comprar? : r/fotografia - Brave", "Reddit", Categoria::Distracao);
        site("Caixa de entrada (5) - fulano@gmail.com - Gmail - Brave", "Gmail", Categoria::Trabalho);
        site("Orçamentos - Planilhas Google - Brave", "Planilhas Google", Categoria::Trabalho);
        site("GitHub - slint-ui/slint: UI toolkit - Brave", "GitHub", Categoria::Trabalho);
    }

    #[test]
    fn o_que_pisca_no_comeco_do_titulo_nao_faz_parte_dele() {
        for sinal in ["(3)", "(20+)", "⠂", "✳", "●", "*", "🔴 (3)"] {
            assert_eq!(sem_sinais(&format!("{sinal} Fase 2")), "Fase 2", "{sinal}");
        }
        for titulo in ["[Teste] Painel", "#fotografia", "Álbum (2)", "É hoje", "(sem título)"] {
            assert_eq!(sem_sinais(titulo), titulo);
        }
        assert_eq!(sem_sinais("⠂"), "");
    }

    #[test]
    fn falar_de_um_site_nao_e_estar_nele() {
        site("Como crescer no Instagram - Rock Content - Brave", "Rock Content", Categoria::Neutro);
        site("baixar vídeo do YouTube - Pesquisa Google - Brave", "Pesquisa Google", Categoria::Neutro);
        site("Oferta de Xbox Series X - Loja - Brave", "Loja", Categoria::Neutro);
    }

    #[test]
    fn reconhece_o_programa_pelo_nome() {
        let programa = |programa, titulo| ver(programa, titulo);
        assert_eq!(programa("Adobe Photoshop 2026", "a.psd"), ("Photoshop".into(), Categoria::Trabalho));
        // É assim que o Lightroom Classic se apresenta ao Windows.
        assert_eq!(
            programa("Adobe Photoshop Lightroom Classic", "Catálogo"),
            ("Lightroom".into(), Categoria::Trabalho)
        );
        assert_eq!(programa("WhatsApp.Root", "WhatsApp"), ("WhatsApp".into(), Categoria::Neutro));
        assert_eq!(programa("WYD", "WYD"), ("WYD".into(), Categoria::Distracao));
        assert_eq!(programa("SketchUp", "casa.skp"), ("SketchUp".into(), Categoria::Neutro));
    }

    #[test]
    fn titulo_so_vale_como_site_no_navegador() {
        assert_eq!(ver("Visual Studio Code", "youtube.rs - YouTube").1, Categoria::Trabalho);
    }

    #[test]
    fn ignorado_vale_em_qualquer_parte_do_titulo() {
        assert_eq!(ver("Brave Browser", "Nubank - Extrato de junho - Brave").1, Categoria::Ignorado);
        assert_eq!(ver("Bitwarden", "Cofre").1, Categoria::Ignorado);
        // Dentro do YouTube, mas o título cita o banco: na dúvida, não olha.
        assert_eq!(ver("Brave Browser", "Conta Nubank - YouTube - Brave").1, Categoria::Ignorado);
    }

    #[test]
    fn regra_mais_especifica_vence() {
        let mut regras = Foco::em_memoria().unwrap().listar_categorias().unwrap();
        regras.push(Regra { nome: "YouTube Studio".into(), categoria: Categoria::Trabalho });
        assert_eq!(
            classificar(&regras, "Brave Browser", "Painel do canal - YouTube Studio - Brave"),
            ("YouTube Studio".into(), Categoria::Trabalho)
        );
    }

    #[test]
    fn navegador_sem_titulo_aparece_com_o_proprio_nome() {
        assert_eq!(ver("Brave Browser", ""), ("Brave Browser".into(), Categoria::Neutro));
    }
}
