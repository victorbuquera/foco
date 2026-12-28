use std::collections::HashMap;

use rusqlite::{OptionalExtension, Row, params};
use serde::Serialize;
use uuid::Uuid;

use crate::comandos::{Erro, Foco};

/// Datas em milissegundos desde a época Unix (UTC).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Tarefa {
    pub id: String,
    pub pai_id: Option<String>,
    pub titulo: String,
    pub criada_em: i64,
    pub concluida_em: Option<i64>,
    pub subtarefas: Vec<Tarefa>,
}

const COLUNAS: &str = "id, pai_id, titulo, criada_em, concluida_em";
const ORDEM: &str = "concluida_em IS NOT NULL, posicao, rowid";

impl Foco {
    pub(crate) fn criar_tarefa(&self, pai_id: Option<&str>, titulo: &str) -> Result<Tarefa, Erro> {
        let titulo = titulo.trim();
        if titulo.is_empty() {
            return Err(Erro::TituloVazio);
        }
        if let Some(pai_id) = pai_id {
            if self.buscar_tarefa(pai_id)?.pai_id.is_some() {
                return Err(Erro::SubtarefaAninhada);
            }
            self.conn.execute("UPDATE tarefas SET concluida_em = NULL WHERE id = ?1", [pai_id])?;
        }
        let tarefa = Tarefa {
            id: Uuid::now_v7().to_string(),
            pai_id: pai_id.map(str::to_owned),
            titulo: titulo.to_owned(),
            criada_em: self.agora(),
            concluida_em: None,
            subtarefas: Vec::new(),
        };
        self.conn.execute(
            "INSERT INTO tarefas (id, pai_id, titulo, criada_em, posicao)
             VALUES (?1, ?2, ?3, ?4,
                     (SELECT coalesce(max(posicao) + 1, 0) FROM tarefas WHERE pai_id IS ?2))",
            params![tarefa.id, tarefa.pai_id, tarefa.titulo, tarefa.criada_em],
        )?;
        Ok(tarefa)
    }

    pub(crate) fn listar_tarefas(&self) -> Result<Vec<Tarefa>, Erro> {
        let mut consulta =
            self.conn.prepare_cached(&format!("SELECT {COLUNAS} FROM tarefas ORDER BY {ORDEM}"))?;
        let mut raizes = Vec::new();
        let mut filhas: HashMap<String, Vec<Tarefa>> = HashMap::new();
        for tarefa in consulta.query_map([], ler_tarefa)? {
            let tarefa = tarefa?;
            match &tarefa.pai_id {
                Some(pai_id) => filhas.entry(pai_id.clone()).or_default().push(tarefa),
                None => raizes.push(tarefa),
            }
        }
        for raiz in &mut raizes {
            raiz.subtarefas = filhas.remove(&raiz.id).unwrap_or_default();
        }
        Ok(raizes)
    }

    pub(crate) fn buscar_tarefa(&self, id: &str) -> Result<Tarefa, Erro> {
        let mut tarefa = self
            .conn
            .query_row(&format!("SELECT {COLUNAS} FROM tarefas WHERE id = ?1"), [id], ler_tarefa)
            .optional()?
            .ok_or(Erro::TarefaNaoEncontrada)?;
        let mut consulta = self
            .conn
            .prepare_cached(&format!("SELECT {COLUNAS} FROM tarefas WHERE pai_id = ?1 ORDER BY {ORDEM}"))?;
        tarefa.subtarefas = consulta.query_map([id], ler_tarefa)?.collect::<Result<_, _>>()?;
        Ok(tarefa)
    }

    pub(crate) fn concluir_tarefa(&self, id: &str) -> Result<Tarefa, Erro> {
        self.buscar_tarefa(id)?;
        self.encerrar_sessao_da_tarefa(id)?;
        self.conn.execute(
            "UPDATE tarefas SET concluida_em = ?2
             WHERE (id = ?1 OR pai_id = ?1) AND concluida_em IS NULL",
            params![id, self.agora()],
        )?;
        self.buscar_tarefa(id)
    }

    /// Só as principais, sem contar subtarefas.
    pub(crate) fn tarefas_concluidas(&self, de: i64, ate: i64) -> Result<u32, Erro> {
        let mut consulta = self.conn.prepare_cached(
            "SELECT count(*) FROM tarefas WHERE pai_id IS NULL AND concluida_em >= ?1 AND concluida_em < ?2",
        )?;
        Ok(consulta.query_row([de, ate], |linha| linha.get(0))?)
    }

    /// O id e o título das principais, na ordem em que foram concluídas.
    pub(crate) fn titulos_concluidos(&self, de: i64, ate: i64) -> Result<Vec<(String, String)>, Erro> {
        let mut consulta = self.conn.prepare_cached(
            "SELECT id, titulo FROM tarefas
             WHERE pai_id IS NULL AND concluida_em >= ?1 AND concluida_em < ?2 ORDER BY concluida_em, rowid",
        )?;
        let tarefas = consulta.query_map([de, ate], |linha| Ok((linha.get(0)?, linha.get(1)?)))?;
        Ok(tarefas.collect::<Result<_, _>>()?)
    }

    pub(crate) fn reabrir_tarefa(&self, id: &str) -> Result<Tarefa, Erro> {
        let tarefa = self.buscar_tarefa(id)?;
        self.conn.execute(
            "UPDATE tarefas SET concluida_em = NULL WHERE id IN (?1, ?2)",
            params![id, tarefa.pai_id],
        )?;
        self.buscar_tarefa(id)
    }

    pub(crate) fn mover_tarefa(&self, id: &str, posicao: usize) -> Result<Tarefa, Erro> {
        let tarefa = self.buscar_tarefa(id)?;
        let mut consulta = self
            .conn
            .prepare_cached(&format!("SELECT id FROM tarefas WHERE pai_id IS ?1 ORDER BY {ORDEM}"))?;
        let mut ids: Vec<String> =
            consulta.query_map([&tarefa.pai_id], |linha| linha.get(0))?.collect::<Result<_, _>>()?;
        ids.retain(|outro| outro != id);
        ids.insert(posicao.min(ids.len()), id.to_owned());

        let mut atualizar = self.conn.prepare_cached("UPDATE tarefas SET posicao = ?2 WHERE id = ?1")?;
        for (posicao, id) in ids.iter().enumerate() {
            atualizar.execute(params![id, posicao as i64])?;
        }
        Ok(tarefa)
    }

    pub(crate) fn excluir_tarefa(&self, id: &str) -> Result<(), Erro> {
        self.buscar_tarefa(id)?;
        self.encerrar_sessao_da_tarefa(id)?;
        self.conn.execute("DELETE FROM tarefas WHERE id = ?1", [id])?;
        Ok(())
    }
}

fn ler_tarefa(linha: &Row<'_>) -> rusqlite::Result<Tarefa> {
    Ok(Tarefa {
        id: linha.get("id")?,
        pai_id: linha.get("pai_id")?,
        titulo: linha.get("titulo")?,
        criada_em: linha.get("criada_em")?,
        concluida_em: linha.get("concluida_em")?,
        subtarefas: Vec::new(),
    })
}
