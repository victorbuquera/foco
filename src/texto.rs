//! Tempos do jeito que aparecem na tela e no Obsidian.

const MINUTO_MS: i64 = 60_000;

pub fn duracao_curta(ms: i64) -> String {
    let minutos = ms / MINUTO_MS;
    match (minutos / 60, minutos % 60) {
        (0, minutos) => format!("{minutos}min"),
        (horas, 0) => format!("{horas}h"),
        (horas, minutos) => format!("{horas}h{minutos:02}"),
    }
}

pub fn tempo_de_uso(ms: i64) -> String {
    if (1..MINUTO_MS).contains(&ms) { "menos de 1min".into() } else { duracao_curta(ms) }
}

pub fn horario(desde_a_meia_noite_ms: i64) -> String {
    let minutos = desde_a_meia_noite_ms / MINUTO_MS;
    format!("{}:{:02}", minutos / 60, minutos % 60)
}

pub fn contar(quantos: u32, um: &str, varios: &str) -> String {
    format!("{quantos} {}", if quantos == 1 { um } else { varios })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uso_curto_nao_aparece_como_zero() {
        assert_eq!(tempo_de_uso(59_000), "menos de 1min");
        assert_eq!(tempo_de_uso(125_000), "2min");
    }
}
