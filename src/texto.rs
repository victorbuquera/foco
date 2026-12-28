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

/// Serve para comparar sem diferenciar maiúsculas nem acentos.
pub(crate) fn simplificar(texto: &str) -> String {
    let sem_acento = |letra: char| match letra {
        'á' | 'à' | 'â' | 'ã' | 'ä' => 'a',
        'é' | 'è' | 'ê' | 'ë' => 'e',
        'í' | 'ì' | 'î' | 'ï' => 'i',
        'ó' | 'ò' | 'ô' | 'õ' | 'ö' => 'o',
        'ú' | 'ù' | 'û' | 'ü' => 'u',
        'ç' => 'c',
        'ñ' => 'n',
        _ => letra,
    };
    let acento_solto = |letra: &char| ('\u{300}'..='\u{36f}').contains(letra);
    texto.chars().flat_map(char::to_lowercase).filter(|letra| !acento_solto(letra)).map(sem_acento).collect()
}

/// Como em "a, b e c".
pub fn enumerar(itens: &[impl AsRef<str>]) -> String {
    let itens: Vec<&str> = itens.iter().map(AsRef::as_ref).collect();
    match itens.split_last() {
        Some((ultimo, antes @ [_, ..])) => format!("{} e {ultimo}", antes.join(", ")),
        _ => itens.concat(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uso_curto_nao_aparece_como_zero() {
        assert_eq!(tempo_de_uso(59_000), "menos de 1min");
        assert_eq!(tempo_de_uso(125_000), "2min");
    }

    #[test]
    fn simplificar_tira_maiusculas_e_acentos() {
        assert_eq!(simplificar("Álbum da ANA: São João, Açaí"), "album da ana: sao joao, acai");
        assert_eq!(simplificar("cafe\u{301}"), "cafe", "acento digitado à parte");
    }

    #[test]
    fn enumerar_poe_o_e_so_no_fim() {
        assert_eq!(enumerar(&["ler"]), "ler");
        assert_eq!(enumerar(&["ler", "treinar"]), "ler e treinar");
        assert_eq!(enumerar(&["ler", "treinar", "meditar"]), "ler, treinar e meditar");
    }
}
