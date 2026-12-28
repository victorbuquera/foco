use rusqlite::{OptionalExtension, params};
use serde::Serialize;
use uuid::Uuid;

use crate::categorias::{Categoria, classificar, sem_sinais};
use crate::comandos::{Erro, Foco};
use crate::resumo::Data;
use crate::sessoes::TipoSessao;

/// Janela que ficou na frente. O título só existe neste computador.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Atividade {
    pub id: String,
    pub sessao_id: String,
    pub programa: String,
    pub titulo: String,
    /// Site ou programa, como aparece na tela.
    pub nome: String,
    pub categoria: Categoria,
    pub iniciada_em: i64,
    pub encerrada_em: i64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Trecho {
    pub nome: String,
    pub categoria: Categoria,
    pub iniciado_em: i64,
    pub encerrado_em: i64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Uso {
    pub nome: String,
    pub categoria: Categoria,
    pub total_ms: i64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Dia {
    /// Meia-noite local, em milissegundos desde a época Unix.
    pub inicio: i64,
    /// Como em "2026-12-27".
    pub data: String,
    /// De 0, domingo, a 6, sábado.
    pub dia_da_semana: u32,
    pub rastreando: bool,
    /// De 0 a 100: a parte de foco no tempo de foco e distração. Nula sem nada para medir.
    pub nota: Option<u32>,
    pub foco_ms: i64,
    pub distracao_ms: i64,
    pub neutro_ms: i64,
    /// Em ordem de horário.
    pub trechos: Vec<Trecho>,
    /// Total por site ou programa, do maior para o menor.
    pub usos: Vec<Uso>,
}

pub(crate) struct Totais {
    pub foco_ms: i64,
    pub distracao_ms: i64,
    pub neutro_ms: i64,
}

/// Leituras mais espaçadas que isto não se emendam: no meio houve pausa ou uma janela não registrada.
const FOLGA_MS: i64 = 5_000;
/// Sem mouse nem teclado por este tempo, ninguém está no computador.
const AUSENCIA_MS: i64 = 5 * 60_000;
/// Vídeo se assiste sem mexer em nada, então a distração espera mais.
const AUSENCIA_ASSISTINDO_MS: i64 = 30 * 60_000;

const MARCAS_DE_JANELA_ANONIMA: [&str; 8] = [
    "InPrivate",
    "Navegação privativa",
    "Private Browsing",
    "(Privado)",
    "(Private)",
    "(Modo anônimo)",
    "(Modo de navegação anônima)",
    "(Incognito)",
];

impl Foco {
    pub(crate) fn ligar_rastreio(&self, ativo: bool) -> Result<bool, Erro> {
        self.guardar_ajuste("rastreio", if ativo { "ligado" } else { "pausado" })?;
        Ok(ativo)
    }

    fn rastreando(&self) -> Result<bool, Erro> {
        self.ajuste_ligado("rastreio")
    }

    pub(crate) fn registrar_janela(
        &self,
        programa: &str,
        titulo: &str,
        parado_ms: i64,
    ) -> Result<Option<Atividade>, Erro> {
        let titulo = sem_sinais(titulo);
        if !self.rastreando()? || anonimo(titulo) {
            return Ok(None);
        }
        let (nome, categoria) = classificar(&self.listar_categorias()?, programa, titulo);
        let ausencia_ms =
            if categoria == Categoria::Distracao { AUSENCIA_ASSISTINDO_MS } else { AUSENCIA_MS };
        if categoria == Categoria::Ignorado || parado_ms >= ausencia_ms {
            return Ok(None);
        }
        let em_andamento = self.sessao_atual()?.filter(|sessao| !sessao.pausada);
        if em_andamento.as_ref().is_some_and(|sessao| sessao.tipo == TipoSessao::Descanso) {
            return Ok(None);
        }

        let agora = self.agora();
        let hoje = self.inicio_do_dia()?;
        let ultima =
            self.ultima_atividade()?.filter(|(ultima, _)| (hoje..=agora).contains(&ultima.encerrada_em));
        let sessao_id = match (em_andamento, &ultima) {
            (Some(sessao), _) => sessao.id,
            (None, Some((ultima, TipoSessao::Automatica))) if agora - ultima.encerrada_em <= AUSENCIA_MS => {
                ultima.sessao_id.clone()
            }
            _ => self.abrir_sessao_automatica(agora)?,
        };

        let mut continuada = None;
        if let Some((mut ultima, _)) = ultima
            && ultima.sessao_id == sessao_id
            && agora - ultima.encerrada_em <= FOLGA_MS
        {
            // O tempo desde a leitura anterior é da janela que já estava na frente.
            self.conn
                .execute("UPDATE atividades SET encerrada_em = ?2 WHERE id = ?1", params![ultima.id, agora])?;
            ultima.encerrada_em = agora;
            continuada = Some(ultima).filter(|ultima| ultima.programa == programa && ultima.titulo == titulo);
        }
        let atividade = match continuada {
            Some(continuada) => continuada,
            None => {
                let nova = Atividade {
                    id: Uuid::now_v7().to_string(),
                    sessao_id,
                    programa: programa.into(),
                    titulo: titulo.into(),
                    nome,
                    categoria,
                    iniciada_em: agora,
                    encerrada_em: agora,
                };
                self.conn.execute(
                    "INSERT INTO atividades
                        (id, sessao_id, programa, titulo, nome, categoria, iniciada_em, encerrada_em, automatica)
                     SELECT ?1, id, ?3, ?4, ?5, ?6, ?7, ?7, tipo = 'automatica' FROM sessoes WHERE id = ?2",
                    params![nova.id, nova.sessao_id, programa, titulo, nova.nome, categoria, agora],
                )?;
                nova
            }
        };
        self.conn.execute(
            "UPDATE sessoes SET encerrada_em = ?2 WHERE id = ?1 AND tipo = 'automatica'",
            params![atividade.sessao_id, agora],
        )?;
        Ok(Some(atividade))
    }

    pub(crate) fn consultar_dia(&self) -> Result<Dia, Erro> {
        let Data { inicio, texto: data, dia_da_semana, .. } = self.ultimos_dias(1)?.remove(0);
        let Totais { foco_ms, distracao_ms, neutro_ms } = self.totais_de_hoje()?;
        Ok(Dia {
            inicio,
            data,
            dia_da_semana,
            rastreando: self.rastreando()?,
            nota: nota(foco_ms, distracao_ms),
            foco_ms,
            distracao_ms,
            neutro_ms,
            trechos: self.trechos_desde(inicio)?,
            usos: self.usos(inicio, i64::MAX)?,
        })
    }

    pub(crate) fn totais_de_hoje(&self) -> Result<Totais, Erro> {
        self.totais(self.inicio_do_dia()?, i64::MAX)
    }

    /// Do que terminou no intervalo; a sessão aberta conta até agora ou até a pausa.
    /// Nas sessões iniciadas à mão, tudo é foco, menos o que o rastreio viu de distração.
    pub(crate) fn totais(&self, de: i64, ate: i64) -> Result<Totais, Erro> {
        let mut consulta = self.conn.prepare_cached(
            "SELECT coalesce(sum(max(coalesce(encerrada_em, pausada_em, ?3) - iniciada_em - pausado_ms, 0)), 0)
             FROM sessoes
             WHERE tipo NOT IN ('descanso', 'automatica')
               AND ((encerrada_em >= ?1 AND encerrada_em < ?2)
                    OR (encerrada_em IS NULL
                        AND coalesce(pausada_em, ?3) >= ?1 AND coalesce(pausada_em, ?3) < ?2))",
        )?;
        let em_sessao_ms: i64 =
            consulta.query_row(params![de, ate, self.agora()], |linha| linha.get(0))?;
        // Somas filtradas em vez de GROUP BY, que ordenaria todas as linhas antes de somar.
        let mut consulta = self.conn.prepare_cached(
            "SELECT sum(ms) FILTER (WHERE automatica AND categoria = 'trabalho'),
                    sum(ms) FILTER (WHERE automatica AND categoria = 'neutro'),
                    sum(ms) FILTER (WHERE automatica AND categoria = 'distracao'),
                    sum(ms) FILTER (WHERE NOT automatica AND categoria = 'distracao')
             FROM (SELECT automatica, categoria, encerrada_em - iniciada_em AS ms FROM atividades
                   WHERE encerrada_em >= ?1 AND encerrada_em < ?2)",
        )?;
        let [trabalho_ms, neutro_ms, distracao_ms, distracao_em_sessao_ms] = consulta
            .query_row([de, ate], |linha| {
                Ok([linha.get::<_, Option<i64>>(0)?, linha.get(1)?, linha.get(2)?, linha.get(3)?])
            })?
            .map(|soma| soma.unwrap_or(0));

        Ok(Totais {
            foco_ms: (em_sessao_ms - distracao_em_sessao_ms).max(0) + trabalho_ms,
            distracao_ms: distracao_em_sessao_ms + distracao_ms,
            neutro_ms,
        })
    }

    /// Aplica as regras atuais ao que foi registrado hoje; os dias anteriores ficam como estavam.
    pub(crate) fn reclassificar(&self, apagar_ignorados: bool) -> Result<(), Erro> {
        let regras = self.listar_categorias()?;
        let hoje = self.inicio_do_dia()?;
        let mut consulta = self.conn.prepare(
            "SELECT programa, titulo, max(encerrada_em) >= ?1 FROM atividades
             GROUP BY programa, titulo HAVING ?2 OR max(encerrada_em) >= ?1",
        )?;
        let janelas: Vec<(String, String, bool)> = consulta
            .query_map(params![hoje, apagar_ignorados], |l| Ok((l.get(0)?, l.get(1)?, l.get(2)?)))?
            .collect::<Result<_, _>>()?;
        for (programa, titulo, de_hoje) in janelas {
            let (nome, categoria) = classificar(&regras, &programa, &titulo);
            if categoria == Categoria::Ignorado {
                self.conn.execute(
                    "DELETE FROM atividades WHERE programa = ?1 AND titulo = ?2",
                    params![programa, titulo],
                )?;
            } else if de_hoje {
                self.conn.execute(
                    "UPDATE atividades SET nome = ?3, categoria = ?4
                     WHERE programa = ?1 AND titulo = ?2 AND encerrada_em >= ?5",
                    params![programa, titulo, nome, categoria, hoje],
                )?;
            }
        }
        self.conn.execute(
            "DELETE FROM sessoes WHERE tipo = 'automatica'
             AND NOT EXISTS (SELECT 1 FROM atividades WHERE sessao_id = sessoes.id)",
            [],
        )?;
        Ok(())
    }

    pub(crate) fn inicio_do_dia(&self) -> Result<i64, Erro> {
        Ok(self.conn.query_row(
            "SELECT unixepoch(?1 / 1000, 'unixepoch', 'localtime', 'start of day', 'utc') * 1000",
            [self.agora()],
            |linha| linha.get(0),
        )?)
    }

    fn trechos_desde(&self, inicio: i64) -> Result<Vec<Trecho>, Erro> {
        let mut consulta = self.conn.prepare_cached(
            "SELECT nome, CASE WHEN categoria = 'neutro' AND NOT automatica THEN 'trabalho' ELSE categoria END,
                    iniciada_em, encerrada_em
             FROM atividades WHERE encerrada_em >= ?1 AND encerrada_em > iniciada_em
             ORDER BY iniciada_em, rowid",
        )?;
        let linhas = consulta.query_map([inicio], |linha| {
            Ok(Trecho {
                nome: linha.get(0)?,
                categoria: linha.get(1)?,
                iniciado_em: linha.get(2)?,
                encerrado_em: linha.get(3)?,
            })
        })?;
        let mut trechos: Vec<Trecho> = Vec::new();
        for trecho in linhas {
            let trecho = trecho?;
            match trechos.last_mut() {
                Some(ultimo)
                    if ultimo.nome == trecho.nome
                        && ultimo.categoria == trecho.categoria
                        && trecho.iniciado_em - ultimo.encerrado_em <= FOLGA_MS =>
                {
                    ultimo.encerrado_em = trecho.encerrado_em;
                }
                _ => trechos.push(trecho),
            }
        }
        Ok(trechos)
    }

    pub(crate) fn usos(&self, de: i64, ate: i64) -> Result<Vec<Uso>, Erro> {
        let mut consulta = self.conn.prepare_cached(
            "SELECT nome, categoria, sum(encerrada_em - iniciada_em) AS total FROM atividades
             WHERE encerrada_em >= ?1 AND encerrada_em < ?2
             GROUP BY nome, categoria HAVING total > 0 ORDER BY total DESC, nome",
        )?;
        let usos = consulta.query_map([de, ate], |linha| {
            Ok(Uso { nome: linha.get(0)?, categoria: linha.get(1)?, total_ms: linha.get(2)? })
        })?;
        Ok(usos.collect::<Result<_, _>>()?)
    }

    fn abrir_sessao_automatica(&self, agora: i64) -> Result<String, Erro> {
        let id = Uuid::now_v7().to_string();
        // Nasce encerrada, e cada leitura empurra o fim: assim não impede de iniciar um Pomodoro
        // nem fica aberta se o app for fechado de repente.
        self.conn.execute(
            "INSERT INTO sessoes (id, tipo, iniciada_em, encerrada_em) VALUES (?1, 'automatica', ?2, ?2)",
            params![id, agora],
        )?;
        Ok(id)
    }

    /// Com o tipo da sessão em que ela está.
    fn ultima_atividade(&self) -> Result<Option<(Atividade, TipoSessao)>, Erro> {
        let mut consulta = self.conn.prepare_cached(
            "SELECT a.*, s.tipo AS tipo_da_sessao FROM atividades a JOIN sessoes s ON s.id = a.sessao_id
             ORDER BY a.rowid DESC LIMIT 1",
        )?;
        let ultima = consulta
            .query_row([], |linha| {
                let atividade = Atividade {
                    id: linha.get("id")?,
                    sessao_id: linha.get("sessao_id")?,
                    programa: linha.get("programa")?,
                    titulo: linha.get("titulo")?,
                    nome: linha.get("nome")?,
                    categoria: linha.get("categoria")?,
                    iniciada_em: linha.get("iniciada_em")?,
                    encerrada_em: linha.get("encerrada_em")?,
                };
                Ok((atividade, linha.get("tipo_da_sessao")?))
            })
            .optional()?;
        Ok(ultima)
    }
}

/// Segunda barreira: quem lê a janela já descarta as anônimas antes de chegar aqui.
fn anonimo(titulo: &str) -> bool {
    let titulo = titulo.to_lowercase();
    MARCAS_DE_JANELA_ANONIMA.iter().any(|marca| titulo.contains(&marca.to_lowercase()))
}

pub(crate) fn nota(foco_ms: i64, distracao_ms: i64) -> Option<u32> {
    let total = foco_ms + distracao_ms;
    (total > 0).then(|| (foco_ms as f64 / total as f64 * 100.0).round() as u32)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::comandos::Comando;
    use std::cell::Cell;
    use std::rc::Rc;

    const MINUTO: i64 = 60_000;

    fn cena() -> (Foco, Rc<Cell<i64>>) {
        let hora = Rc::new(Cell::new(1_781_535_600_000));
        let relogio = hora.clone();
        let foco = Foco::em_memoria_com_relogio(move || relogio.get()).unwrap();
        foco.executar(Comando::IniciarRastreio).unwrap();
        (foco, hora)
    }

    fn ver(foco: &Foco, hora: &Cell<i64>, programa: &str, minutos: i64) {
        let comando = Comando::RegistrarJanela { programa: programa.into(), titulo: "x".into(), parado_ms: 0 };
        for _ in 0..=minutos * 20 {
            foco.executar(comando.clone()).unwrap();
            hora.set(hora.get() + 3_000);
        }
    }

    fn sessoes(foco: &Foco) -> Vec<(String, i64)> {
        let mut consulta =
            foco.conn.prepare("SELECT tipo, encerrada_em - iniciada_em FROM sessoes ORDER BY rowid").unwrap();
        consulta.query_map([], |l| Ok((l.get(0)?, l.get(1)?))).unwrap().map(Result::unwrap).collect()
    }

    #[test]
    fn rastreio_grava_na_tabela_de_sessoes() {
        let (foco, hora) = cena();
        ver(&foco, &hora, "Adobe Photoshop 2026", 10);
        ver(&foco, &hora, "Discord", 5);
        // As duas janelas são um período só no computador: a segunda leitura de 3 s emenda na primeira.
        assert_eq!(sessoes(&foco), [("automatica".into(), 15 * MINUTO + 3_000)]);
    }

    #[test]
    fn ausencia_longa_comeca_outra_sessao_automatica() {
        let (foco, hora) = cena();
        ver(&foco, &hora, "Adobe Photoshop 2026", 10);
        hora.set(hora.get() + 60 * MINUTO);
        ver(&foco, &hora, "Adobe Photoshop 2026", 5);
        assert_eq!(sessoes(&foco), [("automatica".into(), 10 * MINUTO), ("automatica".into(), 5 * MINUTO)]);
    }

    #[test]
    fn ignorar_o_unico_app_da_sessao_apaga_a_sessao() {
        let (foco, hora) = cena();
        ver(&foco, &hora, "SketchUp", 5);
        let comando = Comando::DefinirCategoria { nome: "SketchUp".into(), categoria: Categoria::Ignorado };
        foco.executar(comando).unwrap();
        assert_eq!(sessoes(&foco), []);
    }
}
