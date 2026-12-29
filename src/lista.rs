//! Textos e posições da lista de tarefas.

use foco::comandos::{Dia, Repeticao};
use foco::texto::{duracao_curta, enumerar};
use slint::SharedString;

use crate::painel::{DIAS_CURTOS, DIAS_DA_SEMANA, mes_e_dia};

const MINUTO_MS: i64 = 60_000;
const DIA_MS: i64 = 24 * 60 * MINUTO_MS;
/// O que o menu de previsão oferece.
pub const ESTIMATIVAS_MIN: [u32; 12] = [10, 15, 25, 45, 60, 90, 120, 180, 240, 360, 480, 960];

/// Que dia é hoje no calendário local.
#[derive(Debug, Clone, Default)]
pub struct Hoje {
    /// Meia-noite, em milissegundos desde a época Unix.
    pub inicio: i64,
    /// Como em "2026-12-28".
    pub data: String,
    /// De 0, domingo, a 6, sábado.
    pub dia_da_semana: u32,
}

impl From<&Dia> for Hoje {
    fn from(dia: &Dia) -> Self {
        Self { inicio: dia.inicio, data: dia.data.clone(), dia_da_semana: dia.dia_da_semana }
    }
}

/// Como em "seg, qua e sex".
pub fn descrever_repeticao(repeticao: &Repeticao) -> String {
    match repeticao {
        Repeticao::DiaDoMes(dia) => format!("todo mês, dia {dia}"),
        Repeticao::DiasDaSemana(dias) => match dias[..] {
            [0, 1, 2, 3, 4, 5, 6] => "todo dia".into(),
            [1, 2, 3, 4, 5] => "seg a sex".into(),
            [dia] => todo(dia),
            _ => {
                // O domingo vai para o fim, para dar "sáb e dom".
                let em_ordem = (1..=7).map(|dia| dia % 7).filter(|dia| dias.contains(dia));
                enumerar(&em_ordem.map(|dia| DIAS_CURTOS[dia as usize]).collect::<Vec<_>>())
            }
        },
    }
}

/// Como em "volta na quarta" ou, a partir de uma semana, "volta em 28/01".
pub fn descrever_volta(volta_em: i64, hoje: &Hoje) -> String {
    // Arredonda porque o dia em que o horário de verão começa ou acaba não tem 24 horas.
    let dias = ((volta_em - hoje.inicio + DIA_MS / 2) / DIA_MS) as u32;
    if dias <= 1 {
        return "volta amanhã".into();
    }
    if dias < 7 {
        let dia = (hoje.dia_da_semana + dias) % 7;
        return format!("volta {} {}", if masculino(dia) { "no" } else { "na" }, nome(dia));
    }
    let (dia, mes) = daqui_a(dias as usize, &hoje.data);
    format!("volta em {dia:02}/{mes:02}")
}

/// O que o menu de repetição oferece, com os atalhos para o dia de hoje.
pub fn opcoes_de_repeticao(hoje: &Hoje) -> Vec<(String, Option<Repeticao>)> {
    let (_, dia) = mes_e_dia(&hoje.data);
    let toda_semana = todo(hoje.dia_da_semana).replacen('t', "T", 1);
    vec![
        ("Não se repete".into(), None),
        ("Todo dia".into(), Some(Repeticao::DiasDaSemana((0..7).collect()))),
        ("Segunda a sexta".into(), Some(Repeticao::DiasDaSemana((1..=5).collect()))),
        (toda_semana, Some(Repeticao::DiasDaSemana(vec![hoje.dia_da_semana]))),
        (format!("Todo mês, dia {dia}"), Some(Repeticao::DiaDoMes(dia as u32))),
    ]
}

pub fn opcoes_de_estimativa() -> Vec<SharedString> {
    let tempos = ESTIMATIVAS_MIN.map(|minutos| duracao_curta(i64::from(minutos) * MINUTO_MS).into());
    std::iter::once("Sem previsão".into()).chain(tempos).collect()
}

/// O real ao lado do previsto, como em "40min de 1h30".
pub fn descrever_tempo(foco_ms: i64, estimado_ms: i64) -> String {
    let previsto = duracao_curta(estimado_ms);
    if foco_ms < MINUTO_MS { format!("previsto {previsto}") } else { format!("{} de {previsto}", duracao_curta(foco_ms)) }
}

/// Liga ou desliga um dia da semana. `dias` tem um bit por dia, a partir do domingo.
pub fn alternar_dia(dias: i32, dia: i32) -> Option<Repeticao> {
    let dias = dias ^ 1 << dia;
    let ligados: Vec<u32> = (0..7).filter(|dia| dias >> dia & 1 == 1).collect();
    (!ligados.is_empty()).then_some(Repeticao::DiasDaSemana(ligados))
}

/// Traduz a posição na lista filtrada para a posição entre todas, contando com quem o filtro esconde.
pub fn posicao_na_lista_toda(todas: &[SharedString], visiveis: &[SharedString], posicao: usize) -> usize {
    // Ocupar o lugar da vizinha deixa a tarefa logo depois dela, ao descer, ou logo antes, ao subir.
    let vizinha = visiveis.get(posicao).or(visiveis.last());
    vizinha.and_then(|vizinha| todas.iter().position(|outra| outra == vizinha)).unwrap_or(posicao)
}

/// O id que está a `passo` lugares do atual, sem passar das pontas.
pub fn vizinho<'a>(ids: &'a [SharedString], atual: &str, passo: isize) -> Option<&'a SharedString> {
    let ultimo = ids.len().checked_sub(1)?;
    let indice = match ids.iter().position(|id| id == atual) {
        Some(indice) => indice.saturating_add_signed(passo).min(ultimo),
        None if passo > 0 => 0,
        None => ultimo,
    };
    ids.get(indice)
}

fn nome(dia_da_semana: u32) -> String {
    DIAS_DA_SEMANA[dia_da_semana as usize].to_lowercase()
}

fn masculino(dia_da_semana: u32) -> bool {
    matches!(dia_da_semana, 0 | 6)
}

fn todo(dia_da_semana: u32) -> String {
    format!("{} {}", if masculino(dia_da_semana) { "todo" } else { "toda" }, nome(dia_da_semana))
}

/// O dia e o mês, `dias` depois da data.
fn daqui_a(dias: usize, data: &str) -> (usize, usize) {
    let mut ano: usize = data[..4].parse().expect("data do Foco é ISO");
    let (mut mes, mut dia) = mes_e_dia(data);
    dia += dias;
    loop {
        let bissexto = ano % 4 == 0 && (ano % 100 != 0 || ano % 400 == 0);
        let ultimo = match mes {
            2 => 28 + usize::from(bissexto),
            4 | 6 | 9 | 11 => 30,
            _ => 31,
        };
        if dia <= ultimo {
            return (dia, mes);
        }
        dia -= ultimo;
        (ano, mes) = if mes == 12 { (ano + 1, 1) } else { (ano, mes + 1) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Repeticao::{DiaDoMes, DiasDaSemana};

    const HORA_MS: i64 = 60 * 60_000;

    fn segunda(data: &str) -> Hoje {
        Hoje { inicio: 1_798_426_800_000, data: data.into(), dia_da_semana: 1 }
    }

    fn ids(nomes: &str) -> Vec<SharedString> {
        nomes.split_whitespace().map(Into::into).collect()
    }

    #[test]
    fn o_tempo_real_aparece_ao_lado_do_previsto() {
        assert_eq!(descrever_tempo(59_999, 90 * MINUTO_MS), "previsto 1h30");
        assert_eq!(descrever_tempo(40 * MINUTO_MS, 90 * MINUTO_MS), "40min de 1h30");
        assert_eq!(descrever_tempo(120 * MINUTO_MS, 60 * MINUTO_MS), "2h de 1h");
        assert_eq!(opcoes_de_estimativa().len(), ESTIMATIVAS_MIN.len() + 1);
    }

    #[test]
    fn repeticao_em_poucas_palavras() {
        for (repeticao, esperado) in [
            (DiasDaSemana(vec![0, 1, 2, 3, 4, 5, 6]), "todo dia"),
            (DiasDaSemana(vec![1, 2, 3, 4, 5]), "seg a sex"),
            (DiasDaSemana(vec![5]), "toda sexta"),
            (DiasDaSemana(vec![6]), "todo sábado"),
            (DiasDaSemana(vec![1, 3, 5]), "seg, qua e sex"),
            (DiasDaSemana(vec![0, 6]), "sáb e dom"),
            (DiaDoMes(28), "todo mês, dia 28"),
        ] {
            assert_eq!(descrever_repeticao(&repeticao), esperado);
        }
    }

    #[test]
    fn volta_diz_o_dia_do_jeito_que_se_fala() {
        let hoje = segunda("2026-12-28");
        let volta = |ms: i64| descrever_volta(hoje.inicio + ms, &hoje);
        assert_eq!(volta(DIA_MS), "volta amanhã");
        assert_eq!(volta(2 * DIA_MS), "volta na quarta");
        assert_eq!(volta(5 * DIA_MS), "volta no sábado");
        assert_eq!(volta(6 * DIA_MS), "volta no domingo");
        assert_eq!(volta(7 * DIA_MS), "volta em 04/01");
        assert_eq!(volta(31 * DIA_MS), "volta em 28/01");
    }

    #[test]
    fn horario_de_verao_nao_muda_o_dia_da_volta() {
        let hoje = segunda("2026-12-28");
        assert_eq!(descrever_volta(hoje.inicio + DIA_MS + HORA_MS, &hoje), "volta amanhã");
        assert_eq!(descrever_volta(hoje.inicio + 2 * DIA_MS - HORA_MS, &hoje), "volta na quarta");
    }

    #[test]
    fn volta_conta_os_dias_de_fevereiro() {
        let volta = |data: &str, dias: i64| {
            let hoje = segunda(data);
            descrever_volta(hoje.inicio + dias * DIA_MS, &hoje)
        };
        assert_eq!(volta("2027-01-30", 31), "volta em 02/03");
        assert_eq!(volta("2028-02-20", 10), "volta em 01/03", "2028 é bissexto");
        assert_eq!(volta("2027-04-24", 7), "volta em 01/05");
    }

    #[test]
    fn opcoes_de_repeticao_partem_de_hoje() {
        let opcoes = opcoes_de_repeticao(&segunda("2026-12-07"));
        assert_eq!(
            opcoes,
            [
                ("Não se repete".to_owned(), None),
                ("Todo dia".to_owned(), Some(DiasDaSemana(vec![0, 1, 2, 3, 4, 5, 6]))),
                ("Segunda a sexta".to_owned(), Some(DiasDaSemana(vec![1, 2, 3, 4, 5]))),
                ("Toda segunda".to_owned(), Some(DiasDaSemana(vec![1]))),
                ("Todo mês, dia 7".to_owned(), Some(DiaDoMes(7))),
            ]
        );
    }

    #[test]
    fn alternar_mexe_so_no_dia_escolhido() {
        assert_eq!(alternar_dia(0, 3), Some(DiasDaSemana(vec![3])));
        assert_eq!(alternar_dia(0b00_1010, 5), Some(DiasDaSemana(vec![1, 3, 5])));
        assert_eq!(alternar_dia(0b10_1010, 3), Some(DiasDaSemana(vec![1, 5])));
        assert_eq!(alternar_dia(0b10, 1), None, "sem nenhum dia, deixa de se repetir");
    }

    #[test]
    fn mover_na_lista_filtrada_para_ao_lado_de_quem_aparece() {
        // O filtro esconde as minúsculas.
        let (todas, visiveis) = (ids("A b C d E"), ids("A C E"));
        let mover = |id: &str, posicao: usize| {
            let posicao = posicao_na_lista_toda(&todas, &visiveis, posicao);
            let mut lista: Vec<_> = todas.iter().filter(|outra| *outra != id).map(|t| t.as_str()).collect();
            lista.insert(posicao, id);
            lista.join(" ")
        };
        assert_eq!(mover("A", 1), "b C A d E");
        assert_eq!(mover("A", 2), "b C d E A");
        assert_eq!(mover("E", 1), "A b E C d");
        assert_eq!(mover("E", 0), "E A b C d");
        assert_eq!(mover("C", 1), "A b C d E", "no mesmo lugar");
    }

    #[test]
    fn sem_filtro_a_posicao_e_a_mesma() {
        let todas = ids("a b c d");
        for posicao in 0..4 {
            assert_eq!(posicao_na_lista_toda(&todas, &todas, posicao), posicao);
        }
    }

    #[test]
    fn setas_andam_sem_passar_das_pontas() {
        let lista = ids("a b c");
        let andar = |atual: &str, passo: isize| vizinho(&lista, atual, passo).unwrap().as_str();
        assert_eq!(andar("a", 1), "b");
        assert_eq!(andar("c", 1), "c");
        assert_eq!(andar("b", -1), "a");
        assert_eq!(andar("a", -1), "a");
        assert_eq!(andar("sumiu", 1), "a", "sem ninguém escolhido, começa pela ponta");
        assert_eq!(andar("sumiu", -1), "c");
        assert_eq!(vizinho(&[], "a", 1), None);
    }
}
