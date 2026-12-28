use std::collections::HashMap;

use rusqlite::{OptionalExtension, Row, params};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::comandos::{Erro, Foco};
use crate::repeticao::Repeticao;
use crate::texto::simplificar;

/// Datas em milissegundos desde a época Unix (UTC).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Tarefa {
    pub id: String,
    pub pai_id: Option<String>,
    pub titulo: String,
    pub criada_em: i64,
    pub concluida_em: Option<i64>,
    pub projeto_id: Option<String>,
    pub repeticao: Option<Repeticao>,
    /// Quando a tarefa que se repete, já concluída, volta para a lista.
    pub volta_em: Option<i64>,
    pub subtarefas: Vec<Tarefa>,
}

/// O que não for preenchido não filtra.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct Filtro {
    pub projeto_id: Option<String>,
    /// Palavras do título da tarefa ou das subtarefas, em qualquer ordem, sem diferenciar maiúsculas nem acentos.
    pub texto: String,
}

const COLUNAS: &str =
    "id, pai_id, titulo, criada_em, concluida_em, projeto_id, dias_da_semana, dia_do_mes, volta_em";
const ORDEM: &str = "concluida_em IS NOT NULL, posicao, rowid";
/// Cada vez que uma tarefa principal foi concluída, mesmo que ela já tenha voltado para a lista.
const CONCLUSOES: &str =
    "(SELECT id AS tarefa_id, concluida_em FROM tarefas WHERE pai_id IS NULL AND concluida_em IS NOT NULL
      UNION ALL SELECT tarefa_id, concluida_em FROM conclusoes)";

impl Foco {
    pub(crate) fn criar_tarefa(&self, titulo: &str, projeto_id: Option<&str>) -> Result<Tarefa, Erro> {
        if let Some(projeto_id) = projeto_id {
            self.buscar_projeto(projeto_id)?;
        }
        self.inserir_tarefa(titulo, None, projeto_id)
    }

    pub(crate) fn criar_subtarefa(&self, pai_id: &str, titulo: &str) -> Result<Tarefa, Erro> {
        if self.buscar_tarefa(pai_id)?.pai_id.is_some() {
            return Err(Erro::SubtarefaAninhada);
        }
        let subtarefa = self.inserir_tarefa(titulo, Some(pai_id), None)?;
        self.reabrir_tarefa(pai_id)?;
        Ok(subtarefa)
    }

    fn inserir_tarefa(
        &self,
        titulo: &str,
        pai_id: Option<&str>,
        projeto_id: Option<&str>,
    ) -> Result<Tarefa, Erro> {
        let titulo = preenchido(titulo)?;
        let tarefa = Tarefa {
            id: Uuid::now_v7().to_string(),
            pai_id: pai_id.map(str::to_owned),
            titulo: titulo.to_owned(),
            criada_em: self.agora(),
            concluida_em: None,
            projeto_id: projeto_id.map(str::to_owned),
            repeticao: None,
            volta_em: None,
            subtarefas: Vec::new(),
        };
        self.conn.execute(
            "INSERT INTO tarefas (id, pai_id, titulo, criada_em, projeto_id, posicao)
             VALUES (?1, ?2, ?3, ?4, ?5,
                     (SELECT coalesce(max(posicao) + 1, 0) FROM tarefas WHERE pai_id IS ?2))",
            params![tarefa.id, tarefa.pai_id, tarefa.titulo, tarefa.criada_em, tarefa.projeto_id],
        )?;
        Ok(tarefa)
    }

    pub(crate) fn listar_tarefas(&self, filtro: &Filtro) -> Result<Vec<Tarefa>, Erro> {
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

        if filtro.projeto_id.is_some() {
            raizes.retain(|tarefa| tarefa.projeto_id == filtro.projeto_id);
        }
        for palavra in simplificar(&filtro.texto).split_whitespace() {
            raizes.retain(|tarefa| {
                let mut textos = std::iter::once(tarefa).chain(&tarefa.subtarefas).map(|t| &t.titulo);
                textos.any(|titulo| simplificar(titulo).contains(palavra))
            });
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

    pub(crate) fn exigir_tarefa_principal(&self, id: &str) -> Result<(), Erro> {
        match self.buscar_tarefa(id)?.pai_id {
            Some(_) => Err(Erro::SubtarefaAcompanha),
            None => Ok(()),
        }
    }

    pub(crate) fn concluir_tarefa(&self, id: &str) -> Result<Tarefa, Erro> {
        self.buscar_tarefa(id)?;
        self.encerrar_sessao_da_tarefa(id)?;
        self.conn.execute(
            "UPDATE tarefas SET concluida_em = ?2
             WHERE (id = ?1 OR pai_id = ?1) AND concluida_em IS NULL",
            params![id, self.agora()],
        )?;
        self.marcar_volta(id)?;
        self.buscar_tarefa(id)
    }

    /// Só as principais, sem contar subtarefas.
    pub(crate) fn tarefas_concluidas(&self, de: i64, ate: i64) -> Result<u32, Erro> {
        let mut consulta = self.conn.prepare_cached(&format!(
            "SELECT count(*) FROM {CONCLUSOES} WHERE concluida_em >= ?1 AND concluida_em < ?2"
        ))?;
        Ok(consulta.query_row([de, ate], |linha| linha.get(0))?)
    }

    /// O id e o título das principais, na ordem em que foram concluídas.
    pub(crate) fn titulos_concluidos(&self, de: i64, ate: i64) -> Result<Vec<(String, String)>, Erro> {
        let mut consulta = self.conn.prepare_cached(&format!(
            "SELECT id, titulo FROM {CONCLUSOES} AS conclusao JOIN tarefas ON id = tarefa_id
             WHERE conclusao.concluida_em >= ?1 AND conclusao.concluida_em < ?2
             ORDER BY conclusao.concluida_em, tarefas.rowid"
        ))?;
        let tarefas = consulta.query_map([de, ate], |linha| Ok((linha.get(0)?, linha.get(1)?)))?;
        Ok(tarefas.collect::<Result<_, _>>()?)
    }

    pub(crate) fn reabrir_tarefa(&self, id: &str) -> Result<Tarefa, Erro> {
        let tarefa = self.buscar_tarefa(id)?;
        self.conn.execute(
            "UPDATE tarefas SET concluida_em = NULL, volta_em = NULL WHERE id IN (?1, ?2)",
            params![id, tarefa.pai_id],
        )?;
        self.buscar_tarefa(id)
    }

    pub(crate) fn renomear_tarefa(&self, id: &str, titulo: &str) -> Result<Tarefa, Erro> {
        self.buscar_tarefa(id)?;
        self.conn.execute("UPDATE tarefas SET titulo = ?2 WHERE id = ?1", [id, preenchido(titulo)?])?;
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

fn preenchido(titulo: &str) -> Result<&str, Erro> {
    match titulo.trim() {
        "" => Err(Erro::TituloVazio),
        titulo => Ok(titulo),
    }
}

fn ler_tarefa(linha: &Row<'_>) -> rusqlite::Result<Tarefa> {
    Ok(Tarefa {
        id: linha.get("id")?,
        pai_id: linha.get("pai_id")?,
        titulo: linha.get("titulo")?,
        criada_em: linha.get("criada_em")?,
        concluida_em: linha.get("concluida_em")?,
        projeto_id: linha.get("projeto_id")?,
        repeticao: Repeticao::ler(linha)?,
        volta_em: linha.get("volta_em")?,
        subtarefas: Vec::new(),
    })
}
