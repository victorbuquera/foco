use rusqlite::{Row, params};
use serde::{Deserialize, Serialize};

use crate::comandos::{Erro, Foco};
use crate::tarefas::Tarefa;

/// Em que dias uma tarefa concluída volta para a lista.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Repeticao {
    /// De 0, domingo, a 6, sábado.
    DiasDaSemana(Vec<u32>),
    /// De 1 a 31. Nos meses que não têm esse dia, o último.
    DiaDoMes(u32),
}

impl Repeticao {
    /// Nas colunas `dias_da_semana`, com um bit por dia, e `dia_do_mes`.
    fn em_colunas(&self) -> Result<(Option<u32>, Option<u32>), Erro> {
        match self {
            Repeticao::DiasDaSemana(dias) if !dias.is_empty() && dias.iter().all(|dia| *dia < 7) => {
                Ok((Some(dias.iter().fold(0, |bits, dia| bits | 1 << dia)), None))
            }
            Repeticao::DiaDoMes(dia @ 1..=31) => Ok((None, Some(*dia))),
            _ => Err(Erro::RepeticaoInvalida),
        }
    }

    pub(crate) fn ler(linha: &Row<'_>) -> rusqlite::Result<Option<Self>> {
        if let Some(bits) = linha.get::<_, Option<u32>>("dias_da_semana")? {
            return Ok(Some(Repeticao::DiasDaSemana((0..7).filter(|dia| bits >> dia & 1 == 1).collect())));
        }
        Ok(linha.get::<_, Option<u32>>("dia_do_mes")?.map(Repeticao::DiaDoMes))
    }
}

impl Foco {
    pub(crate) fn definir_repeticao(&self, id: &str, repeticao: Option<&Repeticao>) -> Result<Tarefa, Erro> {
        self.exigir_tarefa_principal(id)?;
        let (dias_da_semana, dia_do_mes) = repeticao.map_or(Ok((None, None)), Repeticao::em_colunas)?;
        self.conn.execute(
            "UPDATE tarefas SET dias_da_semana = ?2, dia_do_mes = ?3 WHERE id = ?1",
            params![id, dias_da_semana, dia_do_mes],
        )?;
        self.marcar_volta(id)?;
        self.buscar_tarefa(id)
    }

    /// Se a tarefa já foi concluída e se repete, ela volta na virada para o próximo dia escolhido.
    pub(crate) fn marcar_volta(&self, id: &str) -> Result<(), Erro> {
        self.conn.execute(
            "WITH RECURSIVE adiante(n) AS (SELECT 1 UNION ALL SELECT n + 1 FROM adiante WHERE n < 31),
             dias(dia) AS (
                 SELECT datetime(?2 / 1000, 'unixepoch', 'localtime', 'start of day', n || ' days') FROM adiante
             )
             UPDATE tarefas SET volta_em = (
                 SELECT unixepoch(dia, 'utc') * 1000 FROM dias
                 WHERE (dias_da_semana >> strftime('%w', dia)) & 1
                    OR CAST(strftime('%d', dia) AS INTEGER) = min(
                           dia_do_mes,
                           CAST(strftime('%d', dia, 'start of month', '+1 month', '-1 day') AS INTEGER)
                       )
                 ORDER BY dia LIMIT 1
             )
             WHERE id = ?1 AND concluida_em IS NOT NULL",
            params![id, self.agora()],
        )?;
        Ok(())
    }

    /// Devolve à lista de hoje as tarefas cujo dia chegou, com as subtarefas, e guarda a conclusão que elas tinham.
    pub(crate) fn trazer_tarefas_de_volta(&self) -> Result<(), Erro> {
        let agora = self.agora();
        let mut consulta =
            self.conn.prepare_cached("SELECT EXISTS (SELECT 1 FROM tarefas WHERE volta_em <= ?1)")?;
        if consulta.query_row([agora], |linha| linha.get(0))? {
            self.conn.execute(
                "INSERT INTO conclusoes (tarefa_id, concluida_em)
                 SELECT id, concluida_em FROM tarefas WHERE volta_em <= ?1",
                [agora],
            )?;
            self.conn.execute(
                "UPDATE tarefas SET concluida_em = NULL, volta_em = NULL, depois = 0
                 WHERE volta_em <= ?1 OR pai_id IN (SELECT id FROM tarefas WHERE volta_em <= ?1)",
                [agora],
            )?;
        }
        Ok(())
    }
}
