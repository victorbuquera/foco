use std::collections::HashMap;
use std::ops::Range;

use rusqlite::params;
use serde::Serialize;

use crate::categorias::Categoria;
use crate::comandos::{Erro, Foco};
use crate::rastreio::{Totais, Uso, nota};
use crate::sessoes::POMODORO_COMPLETO;
use crate::texto::horario;

/// Medidas de um dia ou de vários, com as mesmas regras de `Dia` e `Painel`.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Balanco {
    pub foco_ms: i64,
    pub distracao_ms: i64,
    pub neutro_ms: i64,
    /// De 0 a 100: a parte de foco no tempo de foco e distração. Nula sem nada para medir.
    pub nota: Option<u32>,
    /// Só os que foram até o fim.
    pub pomodoros: u32,
    /// Só tarefas principais, sem contar subtarefas.
    pub tarefas_concluidas: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct DiaDoResumo {
    /// Como em "2026-12-27".
    pub data: String,
    /// De 0, domingo, a 6, sábado.
    pub dia_da_semana: u32,
    #[serde(flatten)]
    pub balanco: Balanco,
}

/// Dez minutos do dia.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Faixa {
    pub foco_ms: i64,
    pub distracao_ms: i64,
    pub neutro_ms: i64,
    /// O app ou site que ficou mais tempo na frente ou, sem rastreio, a tarefa em foco.
    pub nome: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct TempoDaTarefa {
    pub id: String,
    pub titulo: String,
    pub concluida: bool,
    pub foco_ms: i64,
    pub pomodoros: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Resumo {
    /// Do mais antigo até hoje.
    pub dias: Vec<DiaDoResumo>,
    pub total: Balanco,
    /// Foco nos dias anteriores, em igual número e até esta mesma hora. Nulo se o Foco ainda não era usado.
    pub foco_anterior_ms: Option<i64>,
    /// Foco do período por hora do dia, de 0h a 23h.
    pub horas_ms: Vec<i64>,
    /// Total por site ou programa, do maior para o menor.
    pub usos: Vec<Uso>,
    /// Só as principais, com o tempo das subtarefas junto, da que levou mais tempo para a que levou menos.
    pub tarefas: Vec<TempoDaTarefa>,
    /// O dia de hoje, da meia-noite à meia-noite.
    pub faixas: Vec<Faixa>,
    /// Tempo desde a meia-noite.
    pub decorrido_hoje_ms: i64,
    /// Quanto de foco costuma haver até esta hora: a média dos últimos 7 dias, só entre os que tiveram foco.
    pub media_ate_agora_ms: Option<i64>,
    /// Só as de hoje, sem as que ficaram para depois.
    pub tarefas_pendentes: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct FocoDoDia {
    pub data: String,
    pub dia_da_semana: u32,
    pub foco_ms: i64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Sequencia {
    /// Dias seguidos com pelo menos 25 minutos de foco. Hoje entra quando chega lá e, até acabar, não quebra a
    /// sequência.
    pub atual: u32,
    pub recorde: u32,
    /// Zero quando hoje já conta.
    pub falta_hoje_ms: i64,
    /// As últimas 26 semanas, do dia mais antigo até hoje.
    pub calendario: Vec<FocoDoDia>,
}

/// Um dia do calendário local, da meia-noite de `inicio` até a de `fim`.
pub(crate) struct Data {
    /// Como em "2026-12-27".
    pub texto: String,
    pub dia_da_semana: u32,
    pub inicio: i64,
    pub fim: i64,
}

const DIA_MS: i64 = 24 * 60 * 60_000;
const FAIXA_MS: i64 = 10 * 60_000;
const FAIXAS_POR_HORA: usize = 6;
const FAIXAS_POR_DIA: usize = 24 * FAIXAS_POR_HORA;
const PERIODO_MAXIMO: u32 = 366;
const DIAS_DA_MEDIA: usize = 7;
const DIAS_DO_CALENDARIO: u32 = 26 * 7;
/// Um relógio errado no passado não pode fazer o histórico parecer ter milhares de dias.
const HISTORICO_MAXIMO: u32 = 3_660;
/// O tempo de um pomodoro já faz o dia contar na sequência.
const FOCO_MINIMO_MS: i64 = 25 * 60_000;
const TRECHO_MINIMO_MS: i64 = 25 * 60_000;

impl Resumo {
    /// O melhor trecho de foco de hoje: as posições em `faixas` e o foco que somam.
    pub fn melhor_trecho(&self) -> Option<(Range<usize>, i64)> {
        melhor_trecho(&self.faixas)
    }
}

impl Foco {
    pub(crate) fn consultar_resumo(&self, dias: u32) -> Result<Resumo, Erro> {
        if !(1..=PERIODO_MAXIMO).contains(&dias) {
            return Err(Erro::PeriodoInvalido);
        }
        let agora = self.agora();
        let dias = dias as usize;
        let datas = self.ultimos_dias((2 * dias).max(DIAS_DA_MEDIA + 1) as u32)?;
        let periodo = &datas[datas.len() - dias..];

        let mut resumidos = Vec::with_capacity(dias);
        for data in periodo {
            resumidos.push(DiaDoResumo {
                data: data.texto.clone(),
                dia_da_semana: data.dia_da_semana,
                balanco: self.balanco(data.inicio, data.fim)?,
            });
        }

        let recentes = &datas[datas.len() - dias.max(DIAS_DA_MEDIA + 1)..];
        let mut faixas = recentes.iter().map(|data| self.faixas(data)).collect::<Result<Vec<_>, _>>()?;
        let mut horas_ms = vec![0; 24];
        for (posicao, faixa) in faixas[recentes.len() - dias..].iter().flat_map(|dia| dia.iter().enumerate()) {
            horas_ms[posicao / FAIXAS_POR_HORA] += faixa.foco_ms;
        }
        let hoje = faixas.pop().expect("o período tem ao menos o dia de hoje");
        let da_media = &faixas[faixas.len() - DIAS_DA_MEDIA..];
        let decorrido_hoje_ms = agora - periodo[dias - 1].inicio;

        Ok(Resumo {
            total: somar(resumidos.iter().map(|dia| &dia.balanco)),
            dias: resumidos,
            foco_anterior_ms: self.foco_anterior(&datas[datas.len() - 2 * dias], agora - dias as i64 * DIA_MS)?,
            horas_ms,
            usos: self.usos(periodo[0].inicio, i64::MAX)?,
            tarefas: self.tempo_por_tarefa(periodo[0].inicio, i64::MAX)?,
            faixas: hoje,
            decorrido_hoje_ms,
            media_ate_agora_ms: media_ate(da_media, decorrido_hoje_ms),
            tarefas_pendentes: self.conn.query_row(
                "SELECT count(*) FROM tarefas WHERE pai_id IS NULL AND concluida_em IS NULL AND NOT depois",
                [],
                |linha| linha.get(0),
            )?,
        })
    }

    pub(crate) fn consultar_sequencia(&self) -> Result<Sequencia, Erro> {
        let mut dias = vec![];
        for data in self.historico()? {
            let foco_ms = self.totais(data.inicio, data.fim)?.foco_ms;
            dias.push(FocoDoDia { data: data.texto, dia_da_semana: data.dia_da_semana, foco_ms });
        }

        let hoje_ms = dias.last().map_or(0, |dia| dia.foco_ms);
        let (mut atual, mut recorde) = (0, 0);
        for (posicao, dia) in dias.iter().enumerate() {
            if dia.foco_ms >= FOCO_MINIMO_MS {
                atual += 1;
            } else if posicao + 1 < dias.len() {
                atual = 0;
            }
            recorde = recorde.max(atual);
        }
        Ok(Sequencia {
            atual,
            recorde,
            falta_hoje_ms: (FOCO_MINIMO_MS - hoje_ms).max(0),
            calendario: dias.split_off(dias.len() - DIAS_DO_CALENDARIO as usize),
        })
    }

    /// Do primeiro dia de uso até hoje, e nunca menos que o calendário.
    pub(crate) fn historico(&self) -> Result<Vec<Data>, Erro> {
        let primeiro: Option<i64> = self.conn.query_row(
            "SELECT min(quando) FROM (SELECT min(iniciada_em) AS quando FROM sessoes
                                      UNION ALL SELECT min(concluida_em) FROM tarefas
                                      UNION ALL SELECT min(concluida_em) FROM conclusoes)",
            [],
            |linha| linha.get(0),
        )?;
        let dias = primeiro.map_or(0, |primeiro| (self.agora() - primeiro) / DIA_MS + 2);
        self.ultimos_dias(dias.clamp(DIAS_DO_CALENDARIO.into(), HISTORICO_MAXIMO.into()) as u32)
    }

    /// Do mais antigo até hoje.
    pub(crate) fn ultimos_dias(&self, quantos: u32) -> Result<Vec<Data>, Erro> {
        let mut consulta = self.conn.prepare_cached(
            "WITH RECURSIVE atras(n) AS (SELECT ?2 - 1 UNION ALL SELECT n - 1 FROM atras WHERE n > 0),
             dias(dia) AS (
                 SELECT datetime(?1 / 1000, 'unixepoch', 'localtime', 'start of day', (-n) || ' days') FROM atras
             )
             SELECT date(dia), CAST(strftime('%w', dia) AS INTEGER),
                    unixepoch(dia, 'utc') * 1000, unixepoch(dia, '+1 day', 'utc') * 1000
             FROM dias ORDER BY dia",
        )?;
        let dias = consulta.query_map(params![self.agora(), quantos], |linha| {
            Ok(Data {
                texto: linha.get(0)?,
                dia_da_semana: linha.get(1)?,
                inicio: linha.get(2)?,
                fim: linha.get(3)?,
            })
        })?;
        Ok(dias.collect::<Result<_, _>>()?)
    }

    pub(crate) fn balanco(&self, de: i64, ate: i64) -> Result<Balanco, Erro> {
        let Totais { foco_ms, distracao_ms, neutro_ms } = self.totais(de, ate)?;
        Ok(Balanco {
            foco_ms,
            distracao_ms,
            neutro_ms,
            nota: nota(foco_ms, distracao_ms),
            pomodoros: self.pomodoros(de, ate)?,
            tarefas_concluidas: self.tarefas_concluidas(de, ate)?,
        })
    }

    /// Nulo se o Foco começou a ser usado depois do primeiro dia: comparar com dias sem registro enganaria.
    fn foco_anterior(&self, primeiro: &Data, ate: i64) -> Result<Option<i64>, Erro> {
        let ja_usava: bool = self.conn.query_row(
            "SELECT EXISTS (SELECT 1 FROM sessoes WHERE iniciada_em < ?1)",
            [primeiro.fim],
            |linha| linha.get(0),
        )?;
        if ja_usava { Ok(Some(self.totais(primeiro.inicio, ate)?.foco_ms)) } else { Ok(None) }
    }

    pub(crate) fn tempo_por_tarefa(&self, de: i64, ate: i64) -> Result<Vec<TempoDaTarefa>, Erro> {
        let mut consulta = self.conn.prepare_cached(&format!(
            "SELECT raiz.id, raiz.titulo, raiz.concluida_em IS NOT NULL,
                    sum(max(coalesce(encerrada_em, pausada_em, ?3) - iniciada_em - pausado_ms, 0)
                        - (SELECT coalesce(sum(a.encerrada_em - a.iniciada_em), 0) FROM atividades a
                           WHERE a.sessao_id = s.id AND a.categoria = 'distracao')) AS foco_ms,
                    coalesce(sum({POMODORO_COMPLETO}), 0)
             FROM sessoes s
             JOIN tarefas t ON t.id = s.tarefa_id
             JOIN tarefas raiz ON raiz.id = coalesce(t.pai_id, t.id)
             WHERE tipo NOT IN ('descanso', 'automatica')
               AND coalesce(encerrada_em, pausada_em, ?3) >= ?1 AND coalesce(encerrada_em, pausada_em, ?3) < ?2
             GROUP BY raiz.id HAVING foco_ms > 0 ORDER BY foco_ms DESC, raiz.titulo"
        ))?;
        let tarefas = consulta.query_map([de, ate, self.agora()], |linha| {
            Ok(TempoDaTarefa {
                id: linha.get(0)?,
                titulo: linha.get(1)?,
                concluida: linha.get(2)?,
                foco_ms: linha.get(3)?,
                pomodoros: linha.get(4)?,
            })
        })?;
        Ok(tarefas.collect::<Result<_, _>>()?)
    }

    pub(crate) fn faixas(&self, dia: &Data) -> Result<Vec<Faixa>, Erro> {
        let mut faixas = vec![Faixa::default(); FAIXAS_POR_DIA];
        let mut nomes = vec![HashMap::<String, i64>::new(); FAIXAS_POR_DIA];
        // Cada faixa só tem dez minutos: o que o rastreio viu fora das sessões ocupa a parte dele.
        let mut livre_ms = [FAIXA_MS; FAIXAS_POR_DIA];
        let mut distracao_nas_sessoes = HashMap::<String, [i64; FAIXAS_POR_DIA]>::new();

        let mut consulta = self.conn.prepare_cached(
            "SELECT sessao_id, automatica, categoria, nome, iniciada_em, encerrada_em FROM atividades
             WHERE encerrada_em >= ?1 AND encerrada_em < ?2",
        )?;
        let mut linhas = consulta.query([dia.inicio, dia.fim])?;
        while let Some(linha) = linhas.next()? {
            let (sessao_id, automatica): (String, bool) = (linha.get(0)?, linha.get(1)?);
            let (categoria, nome): (Categoria, String) = (linha.get(2)?, linha.get(3)?);
            dia.repartir(linha.get(4)?, linha.get(5)?, |posicao, ms| {
                *nomes[posicao].entry(nome.clone()).or_default() += ms;
                let faixa = &mut faixas[posicao];
                match categoria {
                    Categoria::Distracao => faixa.distracao_ms += ms,
                    Categoria::Trabalho if automatica => faixa.foco_ms += ms,
                    Categoria::Neutro if automatica => faixa.neutro_ms += ms,
                    _ => {}
                }
                if automatica {
                    livre_ms[posicao] -= ms;
                } else if categoria == Categoria::Distracao {
                    let da_sessao = distracao_nas_sessoes.entry(sessao_id.clone());
                    da_sessao.or_insert([0; FAIXAS_POR_DIA])[posicao] += ms;
                }
            });
        }

        let mut consulta = self.conn.prepare_cached(
            "SELECT s.id, t.titulo, s.iniciada_em, coalesce(s.encerrada_em, s.pausada_em, ?3), s.pausado_ms
             FROM sessoes s LEFT JOIN tarefas t ON t.id = s.tarefa_id
             WHERE s.tipo NOT IN ('descanso', 'automatica')
               AND (s.encerrada_em > ?1 OR s.encerrada_em IS NULL) AND s.iniciada_em < ?2",
        )?;
        let mut linhas = consulta.query([dia.inicio, dia.fim, self.agora()])?;
        while let Some(linha) = linhas.next()? {
            let (id, tarefa): (String, Option<String>) = (linha.get(0)?, linha.get(1)?);
            let (inicio, fim, pausado_ms): (i64, i64, i64) = (linha.get(2)?, linha.get(3)?, linha.get(4)?);
            let mut partes = Vec::new();
            dia.repartir(inicio, fim, |posicao, ms| partes.push((posicao, ms.min(livre_ms[posicao]).max(0))));
            // A hora da pausa não é gravada, só a duração, então ela sai por igual da sessão toda.
            let total_ms = partes.iter().map(|(_, ms)| ms).sum::<i64>().max(1);
            let contado_ms = (fim - inicio - pausado_ms).clamp(0, total_ms);
            let distracao = distracao_nas_sessoes.get(&id);
            for (posicao, ms) in partes {
                let foco_ms = ms * contado_ms / total_ms - distracao.map_or(0, |distracao| distracao[posicao]);
                let faixa = &mut faixas[posicao];
                faixa.foco_ms += foco_ms.max(0);
                if foco_ms > 0 {
                    faixa.nome.clone_from(&tarefa);
                }
            }
        }

        for (faixa, nomes) in faixas.iter_mut().zip(nomes) {
            let usados = nomes.into_iter().filter(|(_, ms)| *ms > 0);
            if let Some((nome, _)) = usados.max_by(|a, b| (a.1, &b.0).cmp(&(b.1, &a.0))) {
                faixa.nome = Some(nome);
            }
        }
        Ok(faixas)
    }
}

impl Data {
    /// Entrega a parte do intervalo que cai em cada faixa do dia.
    fn repartir(&self, inicio: i64, fim: i64, mut entregar: impl FnMut(usize, i64)) {
        let (mut inicio, fim) = (inicio.max(self.inicio), fim.min(self.fim));
        while inicio < fim {
            let posicao = (inicio - self.inicio) / FAIXA_MS;
            let proxima = (self.inicio + (posicao + 1) * FAIXA_MS).min(fim);
            // No dia em que o horário de verão acaba há 25 horas: a última fica na última faixa.
            entregar((posicao as usize).min(FAIXAS_POR_DIA - 1), proxima - inicio);
            inicio = proxima;
        }
    }
}

/// As faixas seguidas com foco em pelo menos metade do tempo que somam mais foco.
pub(crate) fn melhor_trecho(faixas: &[Faixa]) -> Option<(Range<usize>, i64)> {
    let focada = |faixa: &Faixa| faixa.foco_ms >= FAIXA_MS / 2;
    let mut inicio = 0;
    let mut melhor = (0..0, 0);
    for trecho in faixas.chunk_by(|a, b| focada(a) == focada(b)) {
        let fim = inicio + trecho.len();
        let foco_ms = trecho.iter().map(|faixa| faixa.foco_ms).sum();
        if focada(&trecho[0]) && foco_ms > melhor.1 {
            melhor = (inicio..fim, foco_ms);
        }
        inicio = fim;
    }
    Some(melhor).filter(|(_, foco_ms)| *foco_ms >= TRECHO_MINIMO_MS)
}

/// A hora em que começa a faixa dessa posição.
pub fn horario_da_faixa(posicao: usize) -> String {
    horario(posicao as i64 * FAIXA_MS)
}

fn somar<'a>(balancos: impl Iterator<Item = &'a Balanco>) -> Balanco {
    let mut total = Balanco::default();
    for balanco in balancos {
        total.foco_ms += balanco.foco_ms;
        total.distracao_ms += balanco.distracao_ms;
        total.neutro_ms += balanco.neutro_ms;
        total.pomodoros += balanco.pomodoros;
        total.tarefas_concluidas += balanco.tarefas_concluidas;
    }
    total.nota = nota(total.foco_ms, total.distracao_ms);
    total
}

fn media_ate(dias: &[Vec<Faixa>], desde_a_meia_noite: i64) -> Option<i64> {
    let com_foco: Vec<_> = dias.iter().filter(|dia| dia.iter().any(|faixa| faixa.foco_ms > 0)).collect();
    let ate_agora = |dia: &Vec<Faixa>| -> i64 {
        let parte = |posicao: usize| (desde_a_meia_noite - posicao as i64 * FAIXA_MS).clamp(0, FAIXA_MS);
        dia.iter().enumerate().map(|(posicao, faixa)| faixa.foco_ms * parte(posicao) / FAIXA_MS).sum()
    };
    let total: i64 = com_foco.iter().map(|dia| ate_agora(dia)).sum();
    (!com_foco.is_empty()).then(|| total / com_foco.len() as i64)
}
