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
/// Sem mouse nem teclado por este tempo, ninguém está no computador.
pub const AUSENCIA_MS: i64 = 5 * MINUTO_MS;
/// Quem começou a sessão e só ficou olhando para a tela termina junto com o prazo da ausência.
const FOLGA_DO_FIM_MS: i64 = 1_000;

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
    /// Desde quando, se está pausada.
    pub pausada_em: Option<i64>,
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
    /// Para onde ir quando a sessão acaba. Nulo com uma em andamento.
    pub depois_da_sessao: Option<Continuacao>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Continuacao {
    /// A da última sessão de foco, se ainda está por fazer.
    pub mesma_tarefa: Option<String>,
    /// A pendente de hoje que vem depois dela na lista, voltando ao começo no fim.
    pub proxima: Option<Proxima>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Proxima {
    pub id: String,
    pub titulo: String,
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

    /// Pausa no momento em que o usuário saiu, `parado_ms` atrás. Nula se não havia o que pausar.
    /// O descanso continua: é para sair do computador mesmo.
    pub(crate) fn pausar_por_ausencia(&self, parado_ms: i64) -> Result<Option<Sessao>, Erro> {
        let desde = self.agora() - parado_ms;
        let pausadas = self.conn.execute(
            "UPDATE sessoes SET pausada_em = max(?1, iniciada_em + pausado_ms)
             WHERE encerrada_em IS NULL AND pausada_em IS NULL AND tipo <> 'descanso' AND ?2 >= ?3
               AND (planejada_ms IS NULL
                    OR (iniciada_em + pausado_ms + planejada_ms > ?1
                        AND abs(iniciada_em + pausado_ms + planejada_ms - ?4) > ?5))",
            params![desde, parado_ms, AUSENCIA_MS, self.agora(), FOLGA_DO_FIM_MS],
        )?;
        if pausadas == 0 {
            self.encerrar_sessao_vencida()?;
            return Ok(None);
        }
        let sessao = self.exigir_sessao()?;
        // O que o rastreio viu nesses minutos foi uma tela sem ninguém na frente.
        self.conn.execute("DELETE FROM atividades WHERE sessao_id = ?1 AND iniciada_em >= ?2", params![
            sessao.id, desde
        ])?;
        self.conn.execute(
            "UPDATE atividades SET encerrada_em = ?2 WHERE sessao_id = ?1 AND encerrada_em > ?2",
            params![sessao.id, desde],
        )?;
        Ok(Some(sessao))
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
        let atual = self.sessao_atual()?;
        Ok(Painel {
            depois_da_sessao: if atual.is_none() { Some(self.continuacao()?) } else { None },
            atual,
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

    fn continuacao(&self) -> Result<Continuacao, Erro> {
        let ultima: Option<(String, Option<String>, bool)> = self
            .conn
            .prepare_cached(
                "SELECT t.id, t.pai_id, t.concluida_em IS NULL FROM sessoes s JOIN tarefas t ON t.id = s.tarefa_id
                 WHERE s.rowid = (SELECT rowid FROM sessoes WHERE tipo NOT IN ('descanso', 'automatica')
                                  ORDER BY iniciada_em DESC, rowid DESC LIMIT 1)",
            )?
            .query_row([], |linha| Ok((linha.get(0)?, linha.get(1)?, linha.get(2)?)))
            .optional()?;
        let Some((id, pai_id, pendente)) = ultima else {
            return Ok(Continuacao { mesma_tarefa: None, proxima: self.vizinha(None, "")? });
        };
        let proxima = match &pai_id {
            Some(pai) => match self.vizinha(Some(pai), &id)? {
                Some(irma) => Some(irma),
                None => self.vizinha(None, pai)?,
            },
            None => self.vizinha(None, &id)?,
        };
        Ok(Continuacao { mesma_tarefa: Some(id).filter(|_| pendente), proxima })
    }

    /// A próxima por fazer entre as irmãs de `id`.
    fn vizinha(&self, pai_id: Option<&str>, id: &str) -> Result<Option<Proxima>, Erro> {
        let mut consulta = self.conn.prepare_cached(
            "SELECT id, titulo FROM tarefas
             WHERE pai_id IS ?1 AND id <> ?2 AND concluida_em IS NULL AND NOT depois
             ORDER BY posicao < coalesce((SELECT posicao FROM tarefas WHERE id = ?2), 0), posicao, id LIMIT 1",
        )?;
        let ler = |linha: &rusqlite::Row<'_>| Ok(Proxima { id: linha.get(0)?, titulo: linha.get(1)? });
        Ok(consulta.query_row(params![pai_id, id], ler).optional()?)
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
        // Quem começa uma tarefa de depois resolveu fazê-la hoje.
        self.conn.execute(
            "UPDATE tarefas SET depois = 0
             WHERE depois AND id = (SELECT coalesce(pai_id, id) FROM tarefas WHERE id = ?1)",
            [tarefa_id],
        )?;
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
                    pausada_em: linha.get("pausada_em")?,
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
