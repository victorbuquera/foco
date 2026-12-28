use rusqlite::params;
use serde::Serialize;
use uuid::Uuid;

use crate::comandos::{Erro, Foco};
use crate::projetos::nome_livre;
use crate::resumo::Data;

const DIAS_VISIVEIS: u32 = 7;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Habito {
    pub id: String,
    pub nome: String,
    pub feito_hoje: bool,
    /// Dias seguidos. Hoje entra quando for feito e, até acabar, não quebra a sequência.
    pub sequencia: u32,
    pub recorde: u32,
    /// Os últimos sete, do mais antigo até hoje.
    pub ultimos_dias: Vec<DiaDoHabito>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct DiaDoHabito {
    /// Como em "2026-12-27".
    pub data: String,
    /// De 0, domingo, a 6, sábado.
    pub dia_da_semana: u32,
    pub feito: bool,
}

impl Foco {
    pub(crate) fn criar_habito(&self, nome: &str) -> Result<Habito, Erro> {
        let existentes = self.listar_habitos()?;
        let nome = nome_livre(nome, existentes.iter().map(|outro| outro.nome.as_str()))?;
        let id = Uuid::now_v7().to_string();
        self.conn.execute(
            "INSERT INTO habitos (id, nome, criado_em) VALUES (?1, ?2, ?3)",
            params![id, nome, self.agora()],
        )?;
        self.buscar_habito(&id)
    }

    pub(crate) fn listar_habitos(&self) -> Result<Vec<Habito>, Erro> {
        let ultimos_dias = self.ultimos_dias(DIAS_VISIVEIS)?;
        let mut consulta = self.conn.prepare_cached("SELECT id, nome FROM habitos ORDER BY criado_em, rowid")?;
        let habitos = consulta.query_map([], |linha| Ok((linha.get(0)?, linha.get(1)?)))?;
        habitos.map(|habito| self.ler_habito(habito?, &ultimos_dias)).collect()
    }

    pub(crate) fn marcar_habito(&self, id: &str, feito: bool, data: Option<&str>) -> Result<Habito, Erro> {
        self.buscar_habito(id)?;
        let hoje = self.ultimos_dias(1)?.remove(0).texto;
        let dia = data.unwrap_or(&hoje);
        let ja_chegou: bool =
            self.conn.query_row("SELECT date(?1) IS ?1 AND ?1 <= ?2", [dia, &hoje], |linha| linha.get(0))?;
        if !ja_chegou {
            return Err(Erro::DataInvalida);
        }
        let sql = if feito {
            "INSERT OR IGNORE INTO habitos_feitos (habito_id, dia) VALUES (?1, ?2)"
        } else {
            "DELETE FROM habitos_feitos WHERE habito_id = ?1 AND dia = ?2"
        };
        self.conn.execute(sql, [id, dia])?;
        self.buscar_habito(id)
    }

    pub(crate) fn renomear_habito(&self, id: &str, nome: &str) -> Result<Habito, Erro> {
        self.buscar_habito(id)?;
        let existentes = self.listar_habitos()?;
        let outros = existentes.iter().filter(|outro| outro.id != id);
        let nome = nome_livre(nome, outros.map(|outro| outro.nome.as_str()))?;
        self.conn.execute("UPDATE habitos SET nome = ?2 WHERE id = ?1", [id, &nome])?;
        self.buscar_habito(id)
    }

    pub(crate) fn excluir_habito(&self, id: &str) -> Result<(), Erro> {
        self.buscar_habito(id)?;
        self.conn.execute("DELETE FROM habitos WHERE id = ?1", [id])?;
        Ok(())
    }

    /// Os nomes dos que foram feitos nesse dia.
    pub(crate) fn habitos_do_dia(&self, dia: &Data) -> Result<Vec<String>, Erro> {
        let mut consulta = self.conn.prepare_cached(
            "SELECT nome FROM habitos JOIN habitos_feitos ON habito_id = id WHERE dia = ?1
             ORDER BY criado_em, habitos.rowid",
        )?;
        Ok(consulta.query_map([&dia.texto], |linha| linha.get(0))?.collect::<Result<_, _>>()?)
    }

    fn buscar_habito(&self, id: &str) -> Result<Habito, Erro> {
        let mut habitos = self.listar_habitos()?.into_iter();
        habitos.find(|habito| habito.id == id).ok_or(Erro::HabitoNaoEncontrado)
    }

    /// `ultimos_dias` termina hoje.
    fn ler_habito(&self, (id, nome): (String, String), ultimos_dias: &[Data]) -> Result<Habito, Erro> {
        let hoje = &ultimos_dias[ultimos_dias.len() - 1].texto;
        let mut consulta = self.conn.prepare_cached(
            "SELECT CAST(julianday(?2) - julianday(dia) AS INTEGER) FROM habitos_feitos
             WHERE habito_id = ?1 ORDER BY dia DESC",
        )?;
        let dias_atras =
            consulta.query_map([&id, hoje], |linha| linha.get(0))?.collect::<Result<Vec<i64>, _>>()?;
        let mut trechos = dias_atras.chunk_by(|a, b| a + 1 == *b).map(|trecho| (trecho[0], trecho.len() as u32));
        let recorde = trechos.clone().map(|(_, dias)| dias).max().unwrap_or(0);
        let sequencia = trechos.next().filter(|(ultimo, _)| *ultimo <= 1).map_or(0, |(_, dias)| dias);

        Ok(Habito {
            id,
            nome,
            feito_hoje: dias_atras.contains(&0),
            sequencia,
            recorde,
            ultimos_dias: (0..ultimos_dias.len() as i64)
                .rev()
                .zip(ultimos_dias)
                .map(|(atras, dia)| DiaDoHabito {
                    data: dia.texto.clone(),
                    dia_da_semana: dia.dia_da_semana,
                    feito: dias_atras.contains(&atras),
                })
                .collect(),
        })
    }
}
