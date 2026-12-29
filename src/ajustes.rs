use std::path::PathBuf;

use rusqlite::OptionalExtension;
use serde::{Deserialize, Serialize};

use crate::comandos::{Erro, Foco};
use crate::inicializacao::Inicializacao;

/// O timer que fica por cima das outras janelas no modo foco.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EstiloDoTimer {
    #[default]
    Barrinha,
    /// Menor, no alto da tela.
    Pilula,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Ajustes {
    /// Verdadeiro só quando o Windows vai mesmo abrir o Foco: desativado no Gerenciador de Tarefas, é falso.
    pub iniciar_com_windows: bool,
    pub resumo_no_obsidian: bool,
    /// Onde ficam as notas de cada dia. Nula sem cofre e sem nenhuma escolhida.
    pub pasta_do_diario: Option<PathBuf>,
    pub estilo_do_timer: EstiloDoTimer,
    /// Os números ao lado das tarefas. Nasce aberto.
    pub painel_aberto: bool,
}

const LIGADO: &str = "ligado";
const DESLIGADO: &str = "desligado";
const INICIAR_COM_WINDOWS: &str = "iniciar_com_windows";
const ESTILO_DO_TIMER: &str = "estilo_do_timer";
const PILULA: &str = "pilula";
const PAINEL_ABERTO: &str = "painel_aberto";

impl Foco {
    pub(crate) fn consultar_ajustes(&self) -> Result<Ajustes, Erro> {
        let no_windows = self.inicializacao.as_ref().is_none_or(Inicializacao::ligada);
        Ok(Ajustes {
            iniciar_com_windows: self.ajuste_ligado(INICIAR_COM_WINDOWS)? && no_windows,
            resumo_no_obsidian: self.resumo_no_obsidian()?,
            pasta_do_diario: self.pasta_do_diario()?,
            estilo_do_timer: match self.ajuste(ESTILO_DO_TIMER)?.as_deref() {
                Some(PILULA) => EstiloDoTimer::Pilula,
                _ => EstiloDoTimer::Barrinha,
            },
            painel_aberto: self.ajuste(PAINEL_ABERTO)?.as_deref() != Some(DESLIGADO),
        })
    }

    pub(crate) fn definir_estilo_do_timer(&self, estilo: EstiloDoTimer) -> Result<Ajustes, Erro> {
        let valor = match estilo {
            EstiloDoTimer::Barrinha => "barrinha",
            EstiloDoTimer::Pilula => PILULA,
        };
        self.guardar_ajuste(ESTILO_DO_TIMER, valor)?;
        self.consultar_ajustes()
    }

    pub(crate) fn definir_painel_aberto(&self, aberto: bool) -> Result<Ajustes, Erro> {
        self.guardar_ajuste(PAINEL_ABERTO, if aberto { LIGADO } else { DESLIGADO })?;
        self.consultar_ajustes()
    }

    pub(crate) fn definir_inicio_com_windows(&self, ligado: bool) -> Result<Ajustes, Erro> {
        self.guardar_ajuste(INICIAR_COM_WINDOWS, if ligado { LIGADO } else { DESLIGADO })?;
        // Por último: se o Windows recusar, a transação desfaz a preferência.
        if let Some(inicializacao) = &self.inicializacao {
            inicializacao.definir(ligado).map_err(Erro::Inicializacao)?;
        }
        self.consultar_ajustes()
    }

    pub(crate) fn guardar_ajuste(&self, chave: &str, valor: &str) -> Result<(), Erro> {
        self.conn.execute(
            "INSERT INTO ajustes (chave, valor) VALUES (?1, ?2)
             ON CONFLICT (chave) DO UPDATE SET valor = excluded.valor",
            [chave, valor],
        )?;
        Ok(())
    }

    pub(crate) fn ajuste(&self, chave: &str) -> Result<Option<String>, Erro> {
        let sql = "SELECT valor FROM ajustes WHERE chave = ?1";
        Ok(self.conn.query_row(sql, [chave], |linha| linha.get(0)).optional()?)
    }

    pub(crate) fn ajuste_ligado(&self, chave: &str) -> Result<bool, Erro> {
        Ok(self.ajuste(chave)?.as_deref() == Some(LIGADO))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::comandos::{Comando, Resposta};
    use crate::inicializacao::tests::Raiz;

    fn definir(foco: &Foco, ligado: bool) -> Result<bool, Erro> {
        match foco.executar(Comando::DefinirInicioComWindows { ligado })? {
            Resposta::Ajustes(ajustes) => Ok(ajustes.iniciar_com_windows),
            outra => panic!("resposta inesperada: {outra:?}"),
        }
    }

    fn consultar(foco: &Foco) -> bool {
        match foco.executar(Comando::ConsultarAjustes) {
            Ok(Resposta::Ajustes(ajustes)) => ajustes.iniciar_com_windows,
            outra => panic!("resposta inesperada: {outra:?}"),
        }
    }

    #[test]
    fn ligar_poe_o_foco_na_inicializacao_e_desligar_tira() {
        let raiz = Raiz::nova();
        let foco = Foco::em_memoria().unwrap().com_inicializacao(raiz.com_este_programa());
        let no_windows = raiz.com_este_programa();
        assert!(!consultar(&foco));
        assert!(!no_windows.ligada());

        assert!(definir(&foco, true).unwrap());
        assert!(no_windows.ligada());

        assert!(!definir(&foco, false).unwrap());
        assert!(!no_windows.ligada());
    }

    #[test]
    fn o_estilo_do_timer_comeca_na_barrinha_e_fica_guardado() {
        let foco = Foco::em_memoria().unwrap();
        assert_eq!(foco.consultar_ajustes().unwrap().estilo_do_timer, EstiloDoTimer::Barrinha);
        for estilo in [EstiloDoTimer::Pilula, EstiloDoTimer::Barrinha] {
            foco.executar(Comando::DefinirEstiloDoTimer { estilo }).unwrap();
            assert_eq!(foco.consultar_ajustes().unwrap().estilo_do_timer, estilo);
        }
    }

    #[test]
    fn o_painel_nasce_aberto_e_fica_como_o_usuario_deixou() {
        let foco = Foco::em_memoria().unwrap();
        assert!(foco.consultar_ajustes().unwrap().painel_aberto);
        for aberto in [false, true] {
            foco.executar(Comando::DefinirPainelAberto { aberto }).unwrap();
            assert_eq!(foco.consultar_ajustes().unwrap().painel_aberto, aberto);
        }
    }

    #[test]
    fn mostra_desligado_quando_a_entrada_some_do_windows() {
        let raiz = Raiz::nova();
        let foco = Foco::em_memoria().unwrap().com_inicializacao(raiz.com_este_programa());
        definir(&foco, true).unwrap();
        raiz.com_este_programa().definir(false).unwrap();
        assert!(!consultar(&foco));
    }

    #[test]
    fn se_o_windows_recusar_a_preferencia_nao_muda() {
        // O nome de uma chave vai até 255 letras.
        let recusada = Inicializacao::em(&"x".repeat(300), &std::env::current_exe().unwrap());
        let foco = Foco::em_memoria().unwrap().com_inicializacao(recusada);
        assert!(matches!(definir(&foco, true), Err(Erro::Inicializacao(_))));
        assert!(!foco.ajuste_ligado(INICIAR_COM_WINDOWS).unwrap());
    }
}
