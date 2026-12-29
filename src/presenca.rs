//! Há quanto tempo ninguém mexe no computador, contando as horas em que ele dormiu.

use std::cell::Cell;
use std::time::{SystemTime, UNIX_EPOCH};

/// O Foco confere várias vezes por segundo; um intervalo destes só acontece com o computador dormindo.
const SONO_MS: i64 = 30_000;

pub struct Presenca {
    conferida_em: Cell<i64>,
    /// Última vez em que o mouse ou o teclado se mexeram, até a última conferência.
    ultimo_sinal: Cell<i64>,
}

impl Presenca {
    pub fn nova() -> Self {
        Self::desde(agora())
    }

    fn desde(agora: i64) -> Self {
        Self { conferida_em: Cell::new(agora), ultimo_sinal: Cell::new(agora) }
    }

    pub fn ausente_ms(&self, parado_ms: i64) -> i64 {
        self.conferir(agora(), parado_ms)
    }

    fn conferir(&self, agora: i64, parado_ms: i64) -> i64 {
        // Quem acorda o computador mexe nele: o que vale é o último sinal de antes.
        let dormiu = agora - self.conferida_em.replace(agora) >= SONO_MS;
        let antes = self.ultimo_sinal.replace(agora - parado_ms);
        if dormiu { agora - antes } else { parado_ms }
    }
}

fn agora() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |desde| desde.as_millis() as i64)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn com_o_computador_acordado_vale_o_que_o_windows_diz() {
        let presenca = Presenca::desde(0);
        assert_eq!(presenca.conferir(250, 250), 250);
        assert_eq!(presenca.conferir(500, 0), 0);
    }

    #[test]
    fn o_sono_conta_desde_o_ultimo_sinal() {
        let presenca = Presenca::desde(0);
        presenca.conferir(10_000, 4_000);
        assert_eq!(presenca.conferir(3_600_000, 100), 3_594_000);
        assert_eq!(presenca.conferir(3_600_250, 350), 350);
    }
}
