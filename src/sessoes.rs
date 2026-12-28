use rusqlite::types::{Assign, FromSql, FromSqlError, FromSqlResult, ToSql, ValueRef};
use rusqlite::{OptionalExtension, params};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::comandos::{Erro, Foco};

const MINUTO_MS: i64 = 60_000;
const POMODORO_MIN: u32 = 25;
const DESCANSO_CURTO_MIN: u32 = 5;
const DESCANSO_LONGO_MIN: u32 = 15;
const POMODOROS_POR_CICLO: u32 = 4;
const BLOCO_MAXIMO_MIN: u32 = 480;

pub(crate) const POMODORO_COMPLETO: &str =
    "tipo = 'pomodoro' AND encerrada_em - iniciada_em - pausado_ms >= planejada_ms";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TipoSessao {
    Pomodoro,
    Bloco,
    Cronometro,
    Descanso,
    /// Período no computador visto pelo rastreio, fora das sessões iniciadas à mão. Já nasce encerrada.
    Automatica,
}

impl ToSql for TipoSessao {
    fn to_sql(&self, destino: Assign<'_>) -> rusqlite::Result<()> {
        let texto = match self {
            TipoSessao::Pomodoro => "pomodoro",
            TipoSessao::Bloco => "bloco",
            TipoSessao::Cronometro => "cronometro",
            TipoSessao::Descanso => "descanso",
            TipoSessao::Automatica => "automatica",
        };
        texto.to_sql(destino)
    }
}

impl FromSql for TipoSessao {
    fn column_result(valor: ValueRef<'_>) -> FromSqlResult<Self> {
        match valor.as_str()? {
            "pomodoro" => Ok(TipoSessao::Pomodoro),
            "bloco" => Ok(TipoSessao::Bloco),
            "cronometro" => Ok(TipoSessao::Cronometro),
            "descanso" => Ok(TipoSessao::Descanso),
            "automatica" => Ok(TipoSessao::Automatica),
            _ => Err(FromSqlError::InvalidType),
        }
    }
}

/// `decorrido_ms` e `restante_ms` já descontam as pausas.
/// O cronômetro não tem duração planejada: `planejada_ms` e `restante_ms` são nulos e `completa` é falsa.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Sessao {
    pub id: String,
    pub tipo: TipoSessao,
    pub tarefa_id: Option<String>,
    pub tarefa_titulo: Option<String>,
    pub iniciada_em: i64,
    pub encerrada_em: Option<i64>,
    pub planejada_ms: Option<i64>,
    pub decorrido_ms: i64,
    pub restante_ms: Option<i64>,
    pub pausada: bool,
    pub completa: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Painel {
    pub atual: Option<Sessao>,
    pub ultima: Option<Sessao>,
    pub pomodoros_hoje: u32,
    /// Sessões de foco, sem a distração vista nelas, mais o trabalho visto pelo rastreio.
    pub foco_hoje_ms: i64,
    /// Só tarefas principais, sem contar subtarefas.
    pub concluidas_hoje: u32,
    pub descanso_sugerido_min: u32,
}

impl Foco {
    pub(crate) fn iniciar_pomodoro(&self, tarefa_id: &str) -> Result<Sessao, Erro> {
        self.exigir_tarefa_pendente(tarefa_id)?;
        self.iniciar(TipoSessao::Pomodoro, Some(tarefa_id), Some(POMODORO_MIN))
    }

    pub(crate) fn iniciar_bloco(&self, tarefa_id: &str, minutos: u32) -> Result<Sessao, Erro> {
        if !(1..=BLOCO_MAXIMO_MIN).contains(&minutos) {
            return Err(Erro::DuracaoInvalida);
        }
        self.exigir_tarefa_pendente(tarefa_id)?;
        self.iniciar(TipoSessao::Bloco, Some(tarefa_id), Some(minutos))
    }

    pub(crate) fn iniciar_cronometro(&self, tarefa_id: &str) -> Result<Sessao, Erro> {
        self.exigir_tarefa_pendente(tarefa_id)?;
        self.iniciar(TipoSessao::Cronometro, Some(tarefa_id), None)
    }

    pub(crate) fn iniciar_descanso(&self) -> Result<Sessao, Erro> {
        self.iniciar(TipoSessao::Descanso, None, Some(descanso_sugerido(self.pomodoros_hoje()?)))
    }

    pub(crate) fn pausar_sessao(&self) -> Result<Sessao, Erro> {
        let sessao = self.exigir_sessao()?;
        self.conn.execute(
            "UPDATE sessoes SET pausada_em = ?2 WHERE id = ?1 AND pausada_em IS NULL",
            params![sessao.id, self.agora()],
        )?;
        self.exigir_sessao()
    }

    pub(crate) fn retomar_sessao(&self) -> Result<Sessao, Erro> {
        let sessao = self.exigir_sessao()?;
        self.conn.execute(
            "UPDATE sessoes SET pausado_ms = pausado_ms + max(?2 - pausada_em, 0), pausada_em = NULL
             WHERE id = ?1 AND pausada_em IS NOT NULL",
            params![sessao.id, self.agora()],
        )?;
        self.exigir_sessao()
    }

    pub(crate) fn encerrar_sessao(&self) -> Result<Sessao, Erro> {
        let sessao = self.exigir_sessao()?;
        // Pausada, terminou quando parou; esquecida aberta, no fim do tempo planejado.
        self.conn.execute(
            "UPDATE sessoes
             SET encerrada_em = min(coalesce(pausada_em, ?2), coalesce(iniciada_em + pausado_ms + planejada_ms, ?2)),
                 pausada_em = NULL
             WHERE id = ?1",
            params![sessao.id, self.agora()],
        )?;
        self.buscar_sessao("s.id = ?2", Some(&sessao.id))?.ok_or(Erro::SemSessao)
    }

    pub(crate) fn encerrar_sessao_vencida(&self) -> Result<(), Erro> {
        if self.sessao_atual()?.is_some_and(|sessao| sessao.completa) {
            self.encerrar_sessao()?;
        }
        Ok(())
    }

    pub(crate) fn encerrar_sessao_da_tarefa(&self, id: &str) -> Result<(), Erro> {
        let ligada: bool = self.conn.query_row(
            "SELECT EXISTS (SELECT 1 FROM sessoes s JOIN tarefas t ON t.id = s.tarefa_id
                            WHERE s.encerrada_em IS NULL AND (t.id = ?1 OR t.pai_id = ?1))",
            [id],
            |linha| linha.get(0),
        )?;
        if ligada {
            self.encerrar_sessao()?;
        }
        Ok(())
    }

    pub(crate) fn consultar_painel(&self) -> Result<Painel, Erro> {
        let pomodoros_hoje = self.pomodoros_hoje()?;
        Ok(Painel {
            atual: self.sessao_atual()?,
            ultima: self.buscar_sessao(
                "?2 IS NULL AND s.encerrada_em IS NOT NULL AND s.tipo <> 'automatica'
                 ORDER BY s.encerrada_em DESC, s.rowid DESC LIMIT 1",
                None,
            )?,
            pomodoros_hoje,
            foco_hoje_ms: self.totais_de_hoje()?.foco_ms,
            concluidas_hoje: self.tarefas_concluidas(self.inicio_do_dia()?, i64::MAX)?,
            descanso_sugerido_min: descanso_sugerido(pomodoros_hoje),
        })
    }

    fn iniciar(
        &self,
        tipo: TipoSessao,
        tarefa_id: Option<&str>,
        minutos: Option<u32>,
    ) -> Result<Sessao, Erro> {
        if self.sessao_atual()?.is_some() {
            return Err(Erro::SessaoEmAndamento);
        }
        self.conn.execute(
            "INSERT INTO sessoes (id, tipo, tarefa_id, iniciada_em, planejada_ms) VALUES (?1, ?2, ?3, ?4, ?5)",
            params![
                Uuid::now_v7().to_string(),
                tipo,
                tarefa_id,
                self.agora(),
                minutos.map(|minutos| i64::from(minutos) * MINUTO_MS)
            ],
        )?;
        self.exigir_sessao()
    }

    fn exigir_tarefa_pendente(&self, id: &str) -> Result<(), Erro> {
        match self.buscar_tarefa(id)?.concluida_em {
            Some(_) => Err(Erro::TarefaConcluida),
            None => Ok(()),
        }
    }

    fn exigir_sessao(&self) -> Result<Sessao, Erro> {
        self.sessao_atual()?.ok_or(Erro::SemSessao)
    }

    pub(crate) fn sessao_atual(&self) -> Result<Option<Sessao>, Erro> {
        self.buscar_sessao("?2 IS NULL AND s.encerrada_em IS NULL", None)
    }

    fn pomodoros_hoje(&self) -> Result<u32, Erro> {
        self.pomodoros(self.inicio_do_dia()?, i64::MAX)
    }

    pub(crate) fn pomodoros(&self, de: i64, ate: i64) -> Result<u32, Erro> {
        let mut consulta = self.conn.prepare_cached(&format!(
            "SELECT count(*) FROM sessoes
             WHERE {POMODORO_COMPLETO} AND encerrada_em >= ?1 AND encerrada_em < ?2"
        ))?;
        Ok(consulta.query_row([de, ate], |linha| linha.get(0))?)
    }

    /// `filtro` é sempre um texto fixo deste arquivo; valores entram por `?2`.
    fn buscar_sessao(&self, filtro: &str, valor: Option<&str>) -> Result<Option<Sessao>, Erro> {
        let mut consulta = self.conn.prepare_cached(&format!(
            "SELECT s.*, t.titulo AS tarefa_titulo,
                    max(coalesce(s.encerrada_em, s.pausada_em, ?1) - s.iniciada_em - s.pausado_ms, 0)
                        AS decorrido_ms
             FROM sessoes s LEFT JOIN tarefas t ON t.id = s.tarefa_id
             WHERE {filtro}"
        ))?;
        let sessao = consulta
            .query_row(params![self.agora(), valor], |linha| {
                let planejada_ms: Option<i64> = linha.get("planejada_ms")?;
                let decorrido_ms: i64 = linha.get("decorrido_ms")?;
                Ok(Sessao {
                    id: linha.get("id")?,
                    tipo: linha.get("tipo")?,
                    tarefa_id: linha.get("tarefa_id")?,
                    tarefa_titulo: linha.get("tarefa_titulo")?,
                    iniciada_em: linha.get("iniciada_em")?,
                    encerrada_em: linha.get("encerrada_em")?,
                    planejada_ms,
                    decorrido_ms,
                    restante_ms: planejada_ms.map(|planejada| (planejada - decorrido_ms).max(0)),
                    pausada: linha.get::<_, Option<i64>>("pausada_em")?.is_some(),
                    completa: planejada_ms.is_some_and(|planejada| decorrido_ms >= planejada),
                })
            })
            .optional()?;
        Ok(sessao)
    }
}

fn descanso_sugerido(pomodoros_hoje: u32) -> u32 {
    if pomodoros_hoje > 0 && pomodoros_hoje.is_multiple_of(POMODOROS_POR_CICLO) {
        DESCANSO_LONGO_MIN
    } else {
        DESCANSO_CURTO_MIN
    }
}
