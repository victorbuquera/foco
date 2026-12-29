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
    /// Fora da lista de hoje. As subtarefas acompanham a principal.
    pub depois: bool,
    /// Quanto o usuário acha que ela vai levar.
    pub estimado_min: Option<u32>,
    /// Quanto já levou, com o das subtarefas junto. Na que se repete, só desde que voltou para a lista.
    pub foco_ms: i64,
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

const ESTIMATIVA_MAXIMA_MIN: u32 = 6_000;
const COLUNAS: &str = "id, pai_id, titulo, criada_em, concluida_em, projeto_id, dias_da_semana, dia_do_mes,
                       volta_em, depois, estimado_min";
const ORDEM: &str = "concluida_em IS NOT NULL, posicao, rowid";
/// Cada vez que uma tarefa principal foi concluída, mesmo que ela já tenha voltado para a lista.
const CONCLUSOES: &str =
    "(SELECT id AS tarefa_id, concluida_em FROM tarefas WHERE pai_id IS NULL AND concluida_em IS NOT NULL
      UNION ALL SELECT tarefa_id, concluida_em FROM conclusoes)";

impl Foco {
    pub(crate) fn criar_tarefa(
        &self,
        titulo: &str,
        projeto_id: Option<&str>,
        depois: bool,
    ) -> Result<Tarefa, Erro> {
        if let Some(projeto_id) = projeto_id {
            self.buscar_projeto(projeto_id)?;
        }
        self.inserir_tarefa(titulo, None, projeto_id, depois)
    }

    pub(crate) fn criar_subtarefa(&self, pai_id: &str, titulo: &str) -> Result<Tarefa, Erro> {
        if self.buscar_tarefa(pai_id)?.pai_id.is_some() {
            return Err(Erro::SubtarefaAninhada);
        }
        let subtarefa = self.inserir_tarefa(titulo, Some(pai_id), None, false)?;
        self.reabrir_tarefa(pai_id)?;
        Ok(subtarefa)
    }

    fn inserir_tarefa(
        &self,
        titulo: &str,
        pai_id: Option<&str>,
        projeto_id: Option<&str>,
        depois: bool,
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
            depois,
            estimado_min: None,
            foco_ms: 0,
            subtarefas: Vec::new(),
        };
        self.conn.execute(
            "INSERT INTO tarefas (id, pai_id, titulo, criada_em, projeto_id, depois, posicao)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6,
                     (SELECT coalesce(max(posicao) + 1, 0) FROM tarefas WHERE pai_id IS ?2))",
            params![tarefa.id, tarefa.pai_id, tarefa.titulo, tarefa.criada_em, tarefa.projeto_id, depois],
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
        self.somar_foco(&mut raizes, None)?;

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
        self.somar_foco(std::slice::from_mut(&mut tarefa), Some(id))?;
        Ok(tarefa)
    }

    /// Preenche `foco_ms`. Com `id`, só procura o tempo dessa tarefa e das subtarefas dela.
    fn somar_foco(&self, tarefas: &mut [Tarefa], id: Option<&str>) -> Result<(), Erro> {
        let mut consulta = self.conn.prepare_cached(
            "SELECT t.id, sum(max(coalesce(encerrada_em, pausada_em, ?1) - iniciada_em - pausado_ms, 0)
                              - (SELECT coalesce(sum(a.encerrada_em - a.iniciada_em), 0) FROM atividades a
                                 WHERE a.sessao_id = s.id AND a.categoria = 'distracao'))
             FROM tarefas t JOIN sessoes s ON s.tarefa_id = t.id
             WHERE tipo NOT IN ('descanso', 'automatica') AND (?2 IS NULL OR t.id = ?2 OR t.pai_id = ?2)
               AND iniciada_em >= (SELECT coalesce(max(concluida_em), 0) FROM conclusoes
                                   WHERE tarefa_id = coalesce(t.pai_id, t.id))
             GROUP BY t.id",
        )?;
        let focos: HashMap<String, i64> = consulta
            .query_map(params![self.agora(), id], |linha| Ok((linha.get(0)?, linha.get(1)?)))?
            .collect::<Result<_, _>>()?;
        let foco = |tarefa: &Tarefa| focos.get(&tarefa.id).copied().unwrap_or(0).max(0);
        for tarefa in tarefas {
            for sub in &mut tarefa.subtarefas {
                sub.foco_ms = foco(sub);
            }
            tarefa.foco_ms = foco(tarefa) + tarefa.subtarefas.iter().map(|sub| sub.foco_ms).sum::<i64>();
        }
        Ok(())
    }

    /// Vai para o fim da outra lista.
    pub(crate) fn definir_depois(&self, id: &str, depois: bool) -> Result<Tarefa, Erro> {
        self.exigir_tarefa_principal(id)?;
        self.conn.execute(
            "UPDATE tarefas SET depois = ?2,
                    posicao = (SELECT max(posicao) + 1 FROM tarefas WHERE pai_id IS NULL)
             WHERE id = ?1 AND depois <> ?2",
            params![id, depois],
        )?;
        self.buscar_tarefa(id)
    }

    pub(crate) fn definir_estimativa(&self, id: &str, minutos: Option<u32>) -> Result<Tarefa, Erro> {
        self.exigir_tarefa_principal(id)?;
        if minutos.is_some_and(|minutos| !(1..=ESTIMATIVA_MAXIMA_MIN).contains(&minutos)) {
            return Err(Erro::EstimativaInvalida);
        }
        self.conn.execute("UPDATE tarefas SET estimado_min = ?2 WHERE id = ?1", params![id, minutos])?;
        self.buscar_tarefa(id)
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
        for guardar in [
            "INSERT INTO lotes SELECT id, (SELECT coalesce(max(lote), 0) + 1 FROM lotes) FROM tarefas
             WHERE id = ?1 OR pai_id = ?1",
            "INSERT INTO tarefas_excluidas SELECT * FROM tarefas WHERE id = ?1 OR pai_id = ?1",
            "INSERT INTO conclusoes_excluidas SELECT * FROM conclusoes WHERE tarefa_id = ?1",
            "INSERT INTO sessoes_soltas SELECT sessoes.id, tarefa_id FROM sessoes
             JOIN tarefas ON tarefas.id = tarefa_id WHERE tarefas.id = ?1 OR pai_id = ?1",
        ] {
            self.conn.execute(guardar, [id])?;
        }
        self.conn.execute("DELETE FROM tarefas WHERE id = ?1", [id])?;
        Ok(())
    }

    /// Traz de volta a última excluída, com as subtarefas, o histórico e o lugar na lista.
    pub(crate) fn desfazer_exclusao(&self) -> Result<Tarefa, Erro> {
        let id: Option<String> = self
            .conn
            .query_row(
                "SELECT id FROM tarefas_excluidas JOIN lotes ON tarefa_id = id
                 WHERE lote = (SELECT max(lote) FROM lotes)
                 ORDER BY pai_id IN (SELECT tarefa_id FROM lotes WHERE lote = (SELECT max(lote) FROM lotes))
                 LIMIT 1",
                [],
                |linha| linha.get(0),
            )
            .optional()?;
        let id = id.ok_or(Erro::NadaParaDesfazer)?;
        // O projeto pode ter sido excluído nesse meio-tempo, e a tarefa principal, concluída.
        self.conn.execute_batch(
            "UPDATE tarefas_excluidas SET projeto_id = NULL
                 WHERE projeto_id NOT IN (SELECT id FROM projetos);
             INSERT INTO tarefas SELECT * FROM tarefas_excluidas
                 WHERE id IN (SELECT tarefa_id FROM lotes WHERE lote = (SELECT max(lote) FROM lotes))
                 ORDER BY pai_id IS NOT NULL;
             UPDATE tarefas SET concluida_em = (SELECT concluida_em FROM tarefas pai WHERE pai.id = tarefas.pai_id)
                 WHERE concluida_em IS NULL AND id IN (SELECT tarefa_id FROM lotes);
             INSERT INTO conclusoes SELECT * FROM conclusoes_excluidas
                 WHERE tarefa_id IN (SELECT id FROM tarefas);
             UPDATE sessoes SET tarefa_id = solta.tarefa_id FROM sessoes_soltas AS solta
                 WHERE sessoes.id = solta.sessao_id AND solta.tarefa_id IN (SELECT id FROM tarefas);
             DELETE FROM tarefas_excluidas WHERE id IN (SELECT id FROM tarefas);
             DELETE FROM conclusoes_excluidas WHERE tarefa_id IN (SELECT id FROM tarefas);
             DELETE FROM sessoes_soltas WHERE tarefa_id IN (SELECT id FROM tarefas);
             DELETE FROM lotes WHERE tarefa_id IN (SELECT id FROM tarefas);",
        )?;
        self.buscar_tarefa(&id)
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
        depois: linha.get("depois")?,
        estimado_min: linha.get("estimado_min")?,
        foco_ms: 0,
        subtarefas: Vec::new(),
    })
}
