use rusqlite::params;
use serde::Serialize;
use uuid::Uuid;

use crate::comandos::{Erro, Foco};
use crate::tarefas::Tarefa;
use crate::texto::simplificar;

const CORES: u32 = 8;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Projeto {
    pub id: String,
    pub nome: String,
    /// Posição na paleta, de 0 a 7.
    pub cor: u32,
    /// Só tarefas principais, sem contar subtarefas.
    pub pendentes: u32,
}

impl Foco {
    pub(crate) fn criar_projeto(&self, nome: &str) -> Result<Projeto, Erro> {
        let existentes = self.listar_projetos()?;
        let vezes_usada = |cor: &u32| existentes.iter().filter(|outro| outro.cor == *cor).count();
        let projeto = Projeto {
            id: Uuid::now_v7().to_string(),
            nome: nome_livre(nome, existentes.iter().map(|outro| outro.nome.as_str()))?,
            cor: (0..CORES).min_by_key(vezes_usada).unwrap_or(0),
            pendentes: 0,
        };
        self.conn.execute(
            "INSERT INTO projetos (id, nome, cor, criado_em) VALUES (?1, ?2, ?3, ?4)",
            params![projeto.id, projeto.nome, projeto.cor, self.agora()],
        )?;
        Ok(projeto)
    }

    pub(crate) fn listar_projetos(&self) -> Result<Vec<Projeto>, Erro> {
        let mut consulta = self.conn.prepare_cached(
            "SELECT id, nome, cor,
                    (SELECT count(*) FROM tarefas WHERE projeto_id = projetos.id AND concluida_em IS NULL AND NOT depois)
             FROM projetos",
        )?;
        let projetos = consulta.query_map([], |linha| {
            Ok(Projeto {
                id: linha.get(0)?,
                nome: linha.get(1)?,
                cor: linha.get(2)?,
                pendentes: linha.get(3)?,
            })
        })?;
        let mut projetos = projetos.collect::<Result<Vec<_>, _>>()?;
        projetos.sort_by_cached_key(|projeto| simplificar(&projeto.nome));
        Ok(projetos)
    }

    pub(crate) fn renomear_projeto(&self, id: &str, nome: &str) -> Result<Projeto, Erro> {
        self.buscar_projeto(id)?;
        let existentes = self.listar_projetos()?;
        let outros = existentes.iter().filter(|outro| outro.id != id);
        let nome = nome_livre(nome, outros.map(|outro| outro.nome.as_str()))?;
        self.conn.execute("UPDATE projetos SET nome = ?2 WHERE id = ?1", [id, &nome])?;
        self.buscar_projeto(id)
    }

    pub(crate) fn mudar_cor_do_projeto(&self, id: &str, cor: u32) -> Result<Projeto, Erro> {
        self.buscar_projeto(id)?;
        if cor >= CORES {
            return Err(Erro::CorInvalida);
        }
        self.conn.execute("UPDATE projetos SET cor = ?2 WHERE id = ?1", params![id, cor])?;
        self.buscar_projeto(id)
    }

    pub(crate) fn excluir_projeto(&self, id: &str) -> Result<(), Erro> {
        self.buscar_projeto(id)?;
        self.conn.execute("DELETE FROM projetos WHERE id = ?1", [id])?;
        Ok(())
    }

    pub(crate) fn definir_projeto(&self, tarefa_id: &str, projeto_id: Option<&str>) -> Result<Tarefa, Erro> {
        self.exigir_tarefa_principal(tarefa_id)?;
        if let Some(projeto_id) = projeto_id {
            self.buscar_projeto(projeto_id)?;
        }
        self.conn.execute("UPDATE tarefas SET projeto_id = ?2 WHERE id = ?1", params![tarefa_id, projeto_id])?;
        self.buscar_tarefa(tarefa_id)
    }

    pub(crate) fn buscar_projeto(&self, id: &str) -> Result<Projeto, Erro> {
        let mut projetos = self.listar_projetos()?.into_iter();
        projetos.find(|projeto| projeto.id == id).ok_or(Erro::ProjetoNaoEncontrado)
    }
}

/// O nome sem espaços em volta, se nenhum dos outros for igual a ele.
pub(crate) fn nome_livre<'a>(nome: &str, mut outros: impl Iterator<Item = &'a str>) -> Result<String, Erro> {
    let nome = nome.trim();
    if nome.is_empty() {
        return Err(Erro::NomeVazio);
    }
    if outros.any(|outro| simplificar(outro) == simplificar(nome)) {
        return Err(Erro::NomeRepetido);
    }
    Ok(nome.to_owned())
}
