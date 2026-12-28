//! O que o painel mostra: transforma as respostas do Foco em textos e desenhos.

use std::cell::Cell;
use std::ops::Range;
use std::rc::Rc;

use foco::comandos::{DiaDoResumo, Faixa, Resumo, Sequencia, TempoDaTarefa};
use slint::{ComponentHandle, PlatformError, SharedString, VecModel, Window};

use crate::interface::{
    BarraDeUso, BarraDoDia, ColunaDoDia, DadosDoPainel, DiaDoCalendario, HoraDoDia, JanelaPainel,
    LinhaDeTarefa, MesDoCalendario, ResumoDaConstancia, ResumoDeHoje, ResumoDoPeriodo, classe, duracao_curta,
    horario, sincronizar, tempo_de_uso,
};
use crate::lugar;

/// Em pixels lógicos; o bastante para ver tudo sem rolar.
const TAMANHO_DA_JANELA: [f32; 2] = [1120.0, 984.0];
const MINUTO_MS: i64 = 60_000;
const HORA_MS: i64 = 60 * MINUTO_MS;
const FAIXA_MS: i64 = 10 * MINUTO_MS;
const FAIXAS_POR_HORA: usize = 6;
/// Horas que aparecem mesmo sem nada registrado.
const HORAS_DO_DIA: Range<usize> = 8..18;
const TRECHO_MINIMO_MS: i64 = 25 * MINUTO_MS;
/// Diferenças menores que esta não querem dizer nada.
const EMPATE_MS: i64 = 5 * MINUTO_MS;
const ESCALA_MINIMA: i64 = 4;
const USOS: usize = 6;
const TAREFAS: usize = 5;
const DIAS_PARA_O_MELHOR_HORARIO: usize = 3;

const DIAS_DA_SEMANA: [&str; 7] = ["Domingo", "Segunda", "Terça", "Quarta", "Quinta", "Sexta", "Sábado"];
const DIAS_CURTOS: [&str; 7] = ["dom", "seg", "ter", "qua", "qui", "sex", "sáb"];
const MESES: [&str; 12] = [
    "janeiro", "fevereiro", "março", "abril", "maio", "junho", "julho", "agosto", "setembro", "outubro",
    "novembro", "dezembro",
];

/// A janela e as listas dela, mantidas entre atualizações para o Slint reaproveitar os elementos.
pub struct Quadro {
    pub janela: JanelaPainel,
    /// Depois da primeira vez, a janela abre onde foi deixada.
    ja_abriu: Cell<bool>,
    horas: Rc<VecModel<SharedString>>,
    colunas: Rc<VecModel<ColunaDoDia>>,
    barras: Rc<VecModel<BarraDoDia>>,
    usos: Rc<VecModel<BarraDeUso>>,
    horarios: Rc<VecModel<HoraDoDia>>,
    tarefas: Rc<VecModel<LinhaDeTarefa>>,
    calendario: Rc<VecModel<DiaDoCalendario>>,
    meses: Rc<VecModel<MesDoCalendario>>,
}

impl Quadro {
    pub fn novo() -> Result<Self, PlatformError> {
        let quadro = Self {
            janela: JanelaPainel::new()?,
            ja_abriu: Cell::new(false),
            horas: Rc::default(),
            colunas: Rc::default(),
            barras: Rc::default(),
            usos: Rc::default(),
            horarios: Rc::default(),
            tarefas: Rc::default(),
            calendario: Rc::default(),
            meses: Rc::default(),
        };
        let dados = quadro.janela.global::<DadosDoPainel>();
        dados.set_horas(quadro.horas.clone().into());
        dados.set_colunas(quadro.colunas.clone().into());
        dados.set_barras(quadro.barras.clone().into());
        dados.set_usos(quadro.usos.clone().into());
        dados.set_horarios(quadro.horarios.clone().into());
        dados.set_tarefas(quadro.tarefas.clone().into());
        dados.set_calendario(quadro.calendario.clone().into());
        dados.set_meses(quadro.meses.clone().into());
        Ok(quadro)
    }

    pub fn posicionar(&self, perto_de: &Window) {
        if !self.ja_abriu.replace(true) {
            lugar::centralizar(self.janela.window(), perto_de, TAMANHO_DA_JANELA);
        }
    }

    pub fn mostrar(&self, resumo: &Resumo) {
        let dados = self.janela.global::<DadosDoPainel>();
        dados.set_hoje(resumir_hoje(resumo));
        dados.set_periodo(resumir_periodo(resumo));
        let (horas, colunas) = desenhar_faixas(resumo);
        sincronizar(&self.horas, horas);
        sincronizar(&self.colunas, colunas);
        sincronizar(&self.barras, desenhar_dias(&resumo.dias));
        sincronizar(&self.usos, desenhar_usos(resumo));
        sincronizar(&self.horarios, desenhar_horarios(resumo));
        sincronizar(&self.tarefas, resumo.tarefas.iter().take(TAREFAS).map(desenhar_tarefa).collect());
    }

    pub fn mostrar_sequencia(&self, sequencia: &Sequencia) {
        self.janela.global::<DadosDoPainel>().set_constancia(resumir_constancia(sequencia));
        let (dias, meses) = desenhar_calendario(sequencia);
        sincronizar(&self.calendario, dias);
        sincronizar(&self.meses, meses);
    }
}

fn resumir_hoje(resumo: &Resumo) -> ResumoDeHoje {
    let hoje = resumo.dias.last().expect("o resumo sempre inclui hoje");
    let foco_ms = hoje.balanco.foco_ms;
    let (ritmo, acima_da_media) = match resumo.media_ate_agora_ms {
        None => (String::new(), false),
        Some(media) if (foco_ms - media).abs() < EMPATE_MS => ("Na sua média até esta hora".into(), true),
        Some(media) => {
            let acima = foco_ms > media;
            let lado = if acima { "acima" } else { "abaixo" };
            let diferenca = duracao_curta((foco_ms - media).abs());
            (format!("{diferenca} {lado} da sua média até esta hora"), acima)
        }
    };
    let trecho = melhor_trecho(&resumo.faixas);
    let primeira = horas_visiveis(resumo).start * FAIXAS_POR_HORA;
    ResumoDeHoje {
        data: data_por_extenso(&hoje.data, hoje.dia_da_semana).into(),
        foco: duracao_curta(foco_ms).into(),
        ritmo: ritmo.into(),
        acima_da_media,
        nota: hoje.balanco.nota.map(|nota| nota.to_string()).unwrap_or_default().into(),
        parte_de_foco: hoje.balanco.nota.unwrap_or_default() as f32 / 100.0,
        pomodoros: hoje.balanco.pomodoros as i32,
        tarefas_feitas: hoje.balanco.tarefas_concluidas as i32,
        tarefas: (hoje.balanco.tarefas_concluidas + resumo.tarefas_pendentes) as i32,
        melhor_trecho: trecho.as_ref().map(|(_, texto)| texto.into()).unwrap_or_default(),
        trecho_inicio: trecho.as_ref().map_or(0, |(faixas, _)| (faixas.start - primeira) as i32),
        trecho_colunas: trecho.as_ref().map_or(0, |(faixas, _)| faixas.len() as i32),
    }
}

/// As faixas seguidas com foco em pelo menos metade do tempo que somam mais foco.
fn melhor_trecho(faixas: &[Faixa]) -> Option<(Range<usize>, String)> {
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
    let (faixas, foco_ms) = melhor;
    (foco_ms >= TRECHO_MINIMO_MS).then(|| {
        let (de, ate) = (horario_da_faixa(faixas.start), horario_da_faixa(faixas.end));
        (faixas, format!("Melhor trecho: {de} a {ate}, {} de foco", duracao_curta(foco_ms)))
    })
}

fn focada(faixa: &Faixa) -> bool {
    faixa.foco_ms >= FAIXA_MS / 2
}

fn horario_da_faixa(posicao: usize) -> String {
    horario(posicao as i64 * FAIXA_MS)
}

fn horas_visiveis(resumo: &Resumo) -> Range<usize> {
    let usada = |faixa: &Faixa| faixa.foco_ms + faixa.distracao_ms + faixa.neutro_ms > 0;
    let agora = ((resumo.decorrido_hoje_ms / HORA_MS) as usize).min(23);
    let primeira = resumo.faixas.iter().position(usada).map_or(agora, |faixa| faixa / FAIXAS_POR_HORA);
    let ultima = resumo.faixas.iter().rposition(usada).map_or(agora, |faixa| faixa / FAIXAS_POR_HORA);
    primeira.min(agora).min(HORAS_DO_DIA.start)..(ultima.max(agora) + 1).max(HORAS_DO_DIA.end)
}

/// O nome de cada hora e seis colunas para cada uma.
fn desenhar_faixas(resumo: &Resumo) -> (Vec<SharedString>, Vec<ColunaDoDia>) {
    let horas = horas_visiveis(resumo);
    let parte = |ms: i64| ms as f32 / FAIXA_MS as f32;
    let colunas = (horas.start * FAIXAS_POR_HORA..horas.end * FAIXAS_POR_HORA).map(|posicao| {
        let faixa = &resumo.faixas[posicao];
        let passou = (posicao as i64) * FAIXA_MS < resumo.decorrido_hoje_ms;
        ColunaDoDia {
            foco: parte(faixa.foco_ms),
            distracao: parte(faixa.distracao_ms),
            neutro: parte(faixa.neutro_ms),
            passou,
            detalhe: if passou { descrever_faixa(posicao, faixa).into() } else { SharedString::default() },
        }
    });
    let colunas = colunas.collect();
    (horas.map(|hora| format!("{hora}h").into()).collect(), colunas)
}

fn descrever_faixa(posicao: usize, faixa: &Faixa) -> String {
    let tempos = [
        (faixa.foco_ms, "de foco"),
        (faixa.distracao_ms, "de distração"),
        (faixa.neutro_ms, "neutro"),
    ];
    let quando = format!("{} a {}", horario_da_faixa(posicao), horario_da_faixa(posicao + 1));
    let (maior_ms, do_que) = tempos.into_iter().max_by_key(|(ms, _)| *ms).unwrap_or_default();
    if maior_ms == 0 {
        return format!("{quando}, nada registrado");
    }
    // O rastreio lê a janela a cada poucos segundos, então dez minutos cheios medem um pouco menos.
    let arredondar = |ms: i64| ms + MINUTO_MS / 2;
    let mut textos: Vec<_> = tempos
        .into_iter()
        .filter(|(ms, _)| arredondar(*ms) >= MINUTO_MS)
        .map(|(ms, do_que)| format!("{} {do_que}", duracao_curta(arredondar(ms))))
        .collect();
    if textos.is_empty() {
        textos.push(format!("menos de 1min {do_que}"));
    }
    let nome = faixa.nome.as_ref().map(|nome| format!(", {nome}")).unwrap_or_default();
    format!("{quando}{nome}: {}", textos.join(", "))
}

fn resumir_periodo(resumo: &Resumo) -> ResumoDoPeriodo {
    let total = &resumo.total;
    let medido_ms = (total.foco_ms + total.distracao_ms + total.neutro_ms).max(1);
    let parte = |ms: i64| ms as f32 / medido_ms as f32;
    let maior_ms =
        resumo.dias.iter().map(|dia| dia.balanco.foco_ms + dia.balanco.distracao_ms).max().unwrap_or(0);
    ResumoDoPeriodo {
        dias: resumo.dias.len() as i32,
        foco: duracao_curta(total.foco_ms).into(),
        nota: total.nota.map(|nota| nota.to_string()).unwrap_or_default().into(),
        pomodoros: total.pomodoros as i32,
        tarefas: total.tarefas_concluidas as i32,
        media: media_por_dia(&resumo.dias).into(),
        comparacao: comparar(resumo).into(),
        escala: ((maior_ms + HORA_MS - 1) / HORA_MS).max(ESCALA_MINIMA) as i32,
        distracao: duracao_curta(total.distracao_ms).into(),
        neutro: duracao_curta(total.neutro_ms).into(),
        parte_de_foco: parte(total.foco_ms),
        parte_de_distracao: parte(total.distracao_ms),
        parte_neutra: parte(total.neutro_ms),
        outros_usos: outros_usos(resumo).into(),
        melhor_horario: melhor_horario(resumo).map(entre_horas).unwrap_or_default().into(),
    }
}

fn media_por_dia(dias: &[DiaDoResumo]) -> String {
    let anteriores = &dias[..dias.len() - 1];
    let com_foco: Vec<_> = anteriores.iter().map(|dia| dia.balanco.foco_ms).filter(|ms| *ms > 0).collect();
    if com_foco.is_empty() {
        return String::new();
    }
    let media_ms = com_foco.iter().sum::<i64>() / com_foco.len() as i64;
    format!("Média de {} por dia com foco", duracao_curta(media_ms))
}

fn comparar(resumo: &Resumo) -> String {
    let Some(anterior_ms) = resumo.foco_anterior_ms else { return String::new() };
    let dias = resumo.dias.len();
    let diferenca_ms = resumo.total.foco_ms - anterior_ms;
    if diferenca_ms.abs() < EMPATE_MS {
        return format!("Igual aos {dias} dias anteriores");
    }
    let lado = if diferenca_ms > 0 { "mais" } else { "menos" };
    format!("{} a {lado} que nos {dias} dias anteriores", duracao_curta(diferenca_ms.abs()))
}

fn desenhar_dias(dias: &[DiaDoResumo]) -> Vec<BarraDoDia> {
    let poucos = dias.len() <= 7;
    let barra = |(posicao, dia): (usize, &DiaDoResumo)| {
        let faltam = dias.len() - 1 - posicao;
        let rotulo = match faltam {
            0 => "hoje".into(),
            _ if poucos => DIAS_CURTOS[dia.dia_da_semana as usize].into(),
            // Uma segunda colada em hoje encavalaria os dois nomes.
            2.. if dia.dia_da_semana == 1 => {
                let (mes, numero) = mes_e_dia(&dia.data);
                format!("{numero}/{mes}")
            }
            _ => String::new(),
        };
        let valor =
            if poucos && dia.balanco.foco_ms > 0 { duracao_curta(dia.balanco.foco_ms) } else { String::new() };
        BarraDoDia {
            rotulo: rotulo.into(),
            valor: valor.into(),
            foco: dia.balanco.foco_ms as f32 / HORA_MS as f32,
            distracao: dia.balanco.distracao_ms as f32 / HORA_MS as f32,
            hoje: faltam == 0,
            detalhe: descrever_dia(dia).into(),
        }
    };
    dias.iter().enumerate().map(barra).collect()
}

fn descrever_dia(dia: &DiaDoResumo) -> String {
    let balanco = &dia.balanco;
    let mut textos = vec![];
    if balanco.foco_ms > 0 {
        textos.push(format!("{} de foco", tempo_de_uso(balanco.foco_ms)));
    }
    if balanco.distracao_ms > 0 {
        textos.push(format!("{} de distração", tempo_de_uso(balanco.distracao_ms)));
    }
    if balanco.pomodoros > 0 {
        textos.push(contar(balanco.pomodoros, "pomodoro", "pomodoros"));
    }
    if balanco.tarefas_concluidas > 0 {
        textos.push(contar(balanco.tarefas_concluidas, "tarefa", "tarefas"));
    }
    if textos.is_empty() {
        textos.push("nada registrado".into());
    }
    format!("{}: {}", data_curta(&dia.data, dia.dia_da_semana), textos.join(", "))
}

fn desenhar_usos(resumo: &Resumo) -> Vec<BarraDeUso> {
    let maior_ms = resumo.usos.first().map_or(1, |uso| uso.total_ms);
    let uso = |uso: &foco::comandos::Uso| BarraDeUso {
        nome: uso.nome.as_str().into(),
        tempo: tempo_de_uso(uso.total_ms).into(),
        parte: uso.total_ms as f32 / maior_ms as f32,
        classe: classe(uso.categoria),
    };
    resumo.usos.iter().take(USOS).map(uso).collect()
}

fn outros_usos(resumo: &Resumo) -> String {
    let outros = resumo.usos.get(USOS..).unwrap_or_default();
    if outros.is_empty() {
        return String::new();
    }
    let total_ms = outros.iter().map(|uso| uso.total_ms).sum();
    format!("e mais {}, somando {}", outros.len(), tempo_de_uso(total_ms))
}

fn desenhar_tarefa(tarefa: &TempoDaTarefa) -> LinhaDeTarefa {
    LinhaDeTarefa {
        titulo: tarefa.titulo.as_str().into(),
        tempo: tempo_de_uso(tarefa.foco_ms).into(),
        pomodoros: tarefa.pomodoros as i32,
        concluida: tarefa.concluida,
    }
}

fn desenhar_horarios(resumo: &Resumo) -> Vec<HoraDoDia> {
    let maior_ms = resumo.horas_ms.iter().copied().max().unwrap_or(0).max(1);
    let melhor = melhor_horario(resumo).unwrap_or_default();
    let hora = |(hora, ms): (usize, &i64)| {
        let foco = if *ms > 0 { format!("{} de foco", tempo_de_uso(*ms)) } else { "sem foco".into() };
        HoraDoDia {
            parte: *ms as f32 / maior_ms as f32,
            destaque: melhor.contains(&hora),
            detalhe: format!("{hora}h a {}h: {foco}", hora + 1).into(),
        }
    };
    resumo.horas_ms.iter().enumerate().map(hora).collect()
}

/// As duas horas seguidas com mais foco. Com poucos dias, seria só coincidência.
fn melhor_horario(resumo: &Resumo) -> Option<Range<usize>> {
    let dias_com_foco = resumo.dias.iter().filter(|dia| dia.balanco.foco_ms > 0).count();
    if dias_com_foco < DIAS_PARA_O_MELHOR_HORARIO {
        return None;
    }
    let somas = resumo.horas_ms.windows(2).map(|horas| horas[0] + horas[1]);
    let (inicio, _) = somas.enumerate().max_by_key(|&(inicio, soma)| (soma, std::cmp::Reverse(inicio)))?;
    Some(inicio..inicio + 2)
}

fn entre_horas(horas: Range<usize>) -> String {
    let de = if horas.start < 2 { "Da" } else { "Das" };
    format!("{de} {}h às {}h", horas.start, horas.end)
}

fn resumir_constancia(sequencia: &Sequencia) -> ResumoDaConstancia {
    let faltam = (sequencia.falta_hoje_ms + MINUTO_MS - 1) / MINUTO_MS;
    let falta_hoje =
        if faltam == 0 { "Hoje já conta".into() } else { format!("{faltam}min para hoje contar") };
    ResumoDaConstancia {
        sequencia: sequencia.atual as i32,
        recorde: sequencia.recorde as i32,
        falta_hoje: falta_hoje.into(),
    }
}

/// Uma coluna por semana, começando no domingo, e o nome do mês sobre a semana do dia 1º.
fn desenhar_calendario(sequencia: &Sequencia) -> (Vec<DiaDoCalendario>, Vec<MesDoCalendario>) {
    let (mut dias, mut meses) = (vec![], vec![]);
    let mut semana = 0;
    for (posicao, dia) in sequencia.calendario.iter().enumerate() {
        if dia.dia_da_semana == 0 && posicao > 0 {
            semana += 1;
        }
        let (mes, numero) = mes_e_dia(&dia.data);
        if numero == 1 {
            let nome: String = MESES[mes - 1].chars().take(3).collect();
            meses.push(MesDoCalendario { semana, nome: nome.into() });
        }
        let foco =
            if dia.foco_ms > 0 { format!("{} de foco", tempo_de_uso(dia.foco_ms)) } else { "sem foco".into() };
        dias.push(DiaDoCalendario {
            semana,
            dia: dia.dia_da_semana as i32,
            nivel: match dia.foco_ms / MINUTO_MS {
                _ if dia.foco_ms == 0 => 0,
                ..25 => 1,
                ..120 => 2,
                ..240 => 3,
                ..360 => 4,
                _ => 5,
            },
            hoje: posicao + 1 == sequencia.calendario.len(),
            detalhe: format!("{}: {foco}", data_curta(&dia.data, dia.dia_da_semana)).into(),
        });
    }
    (dias, meses)
}

fn data_por_extenso(data: &str, dia_da_semana: u32) -> String {
    let (mes, dia) = mes_e_dia(data);
    format!("{}, {dia} de {}", DIAS_DA_SEMANA[dia_da_semana as usize], MESES[mes - 1])
}

/// Cabe no topo de um cartão junto com os números do dia.
fn data_curta(data: &str, dia_da_semana: u32) -> String {
    let (mes, dia) = mes_e_dia(data);
    let nome: String = DIAS_DA_SEMANA[dia_da_semana as usize].chars().take(3).collect();
    format!("{nome}, {dia}/{mes}")
}

/// De uma data como "2026-12-27".
fn mes_e_dia(data: &str) -> (usize, usize) {
    let mut numeros = data.split('-').skip(1).map(|numero| numero.parse().expect("data do Foco é ISO"));
    let mut proximo = || numeros.next().expect("data do Foco tem mês e dia");
    (proximo(), proximo())
}

fn contar(quantos: u32, um: &str, varios: &str) -> String {
    format!("{quantos} {}", if quantos == 1 { um } else { varios })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::interface::Classe;
    use foco::comandos::{Balanco, Categoria, FocoDoDia, Uso};

    /// Um resumo vazio às 10:00 de um domingo, 27/12/2026.
    fn resumo(dias: usize) -> Resumo {
        let dia = |atras: usize| DiaDoResumo {
            data: if atras < 27 { format!("2026-12-{:02}", 27 - atras) } else { "2026-11-30".into() },
            dia_da_semana: ((35 - atras % 7) % 7) as u32,
            balanco: Balanco::default(),
        };
        Resumo {
            dias: (0..dias).rev().map(dia).collect(),
            total: Balanco::default(),
            foco_anterior_ms: None,
            horas_ms: vec![0; 24],
            usos: vec![],
            tarefas: vec![],
            faixas: vec![Faixa::default(); 144],
            decorrido_hoje_ms: 10 * HORA_MS,
            media_ate_agora_ms: None,
            tarefas_pendentes: 0,
        }
    }

    fn focar(resumo: &mut Resumo, faixas: Range<usize>, minutos: i64) {
        for faixa in &mut resumo.faixas[faixas] {
            faixa.foco_ms = minutos * MINUTO_MS;
            faixa.nome = Some("Photoshop".into());
        }
    }

    #[test]
    fn faixas_vao_das_8h_as_18h_ou_ate_onde_o_dia_for() {
        let horas = |resumo: &Resumo| {
            let (horas, colunas) = desenhar_faixas(resumo);
            assert_eq!(colunas.len(), horas.len() * 6);
            (horas[0].to_string(), horas[horas.len() - 1].to_string())
        };
        let mut resumo = resumo(7);
        assert_eq!(horas(&resumo), ("8h".into(), "17h".into()));
        focar(&mut resumo, 38..39, 5);
        assert_eq!(horas(&resumo), ("6h".into(), "17h".into()));
        resumo.decorrido_hoje_ms = 21 * HORA_MS + MINUTO_MS;
        assert_eq!(horas(&resumo), ("6h".into(), "21h".into()));
    }

    #[test]
    fn coluna_diz_o_horario_o_app_e_os_tempos() {
        let mut resumo = resumo(7);
        resumo.faixas[8 * 6 + 2] = Faixa {
            foco_ms: 7 * MINUTO_MS,
            distracao_ms: 2 * MINUTO_MS,
            neutro_ms: 20_000,
            nome: Some("Photoshop".into()),
        };
        let (_, colunas) = desenhar_faixas(&resumo);
        assert_eq!(colunas[2].detalhe, "8:20 a 8:30, Photoshop: 7min de foco, 2min de distração");
        assert_eq!((colunas[2].foco, colunas[2].distracao), (0.7, 0.2));
        assert_eq!(colunas[3].detalhe, "8:30 a 8:40, nada registrado");
        // São 10h: o que vem depois ainda não aconteceu.
        assert_eq!((colunas[11].passou, colunas[12].passou), (true, false));
        assert_eq!(colunas[12].detalhe, "");
    }

    #[test]
    fn melhor_trecho_e_o_mais_longo_com_foco_em_pelo_menos_metade_do_tempo() {
        let mut resumo = resumo(7);
        focar(&mut resumo, 48..51, 10);
        focar(&mut resumo, 51..52, 4);
        focar(&mut resumo, 52..57, 8);
        let hoje = resumir_hoje(&resumo);
        assert_eq!((hoje.trecho_inicio, hoje.trecho_colunas), (4, 5));
        assert_eq!(hoje.melhor_trecho, "Melhor trecho: 8:40 a 9:30, 40min de foco");
    }

    #[test]
    fn trecho_menor_que_um_pomodoro_nao_aparece() {
        let mut resumo = resumo(7);
        focar(&mut resumo, 48..50, 10);
        let hoje = resumir_hoje(&resumo);
        assert_eq!((hoje.trecho_colunas, hoje.melhor_trecho.as_str()), (0, ""));
    }

    #[test]
    fn hoje_compara_com_a_media_ate_esta_hora() {
        let ritmo = |foco: i64, media: Option<i64>| {
            let mut resumo = resumo(7);
            resumo.dias[6].balanco.foco_ms = foco * MINUTO_MS;
            resumo.media_ate_agora_ms = media.map(|media| media * MINUTO_MS);
            let hoje = resumir_hoje(&resumo);
            (hoje.ritmo.to_string(), hoje.acima_da_media)
        };
        assert_eq!(ritmo(92, Some(60)), ("32min acima da sua média até esta hora".into(), true));
        assert_eq!(ritmo(30, Some(100)), ("1h10 abaixo da sua média até esta hora".into(), false));
        assert_eq!(ritmo(62, Some(60)), ("Na sua média até esta hora".into(), true));
        assert_eq!(ritmo(30, None), ("".into(), false));
    }

    #[test]
    fn hoje_traz_a_data_a_nota_e_as_tarefas() {
        let mut resumo = resumo(7);
        resumo.tarefas_pendentes = 3;
        resumo.dias[6].balanco = Balanco {
            foco_ms: 252 * MINUTO_MS,
            nota: Some(83),
            pomodoros: 5,
            tarefas_concluidas: 4,
            ..Default::default()
        };
        let hoje = resumir_hoje(&resumo);
        assert_eq!((hoje.data.as_str(), hoje.foco.as_str()), ("Domingo, 27 de dezembro", "4h12"));
        assert_eq!((hoje.nota.as_str(), hoje.parte_de_foco), ("83", 0.83));
        assert_eq!((hoje.pomodoros, hoje.tarefas_feitas, hoje.tarefas), (5, 4, 7));
    }

    #[test]
    fn periodo_compara_com_os_dias_anteriores() {
        let comparacao = |foco: i64, anterior: Option<i64>| {
            let mut resumo = resumo(7);
            resumo.total.foco_ms = foco * MINUTO_MS;
            resumo.foco_anterior_ms = anterior.map(|anterior| anterior * MINUTO_MS);
            resumir_periodo(&resumo).comparacao.to_string()
        };
        assert_eq!(comparacao(730, Some(600)), "2h10 a mais que nos 7 dias anteriores");
        assert_eq!(comparacao(570, Some(600)), "30min a menos que nos 7 dias anteriores");
        assert_eq!(comparacao(603, Some(600)), "Igual aos 7 dias anteriores");
        assert_eq!(comparacao(600, None), "");
    }

    #[test]
    fn media_por_dia_ignora_os_dias_sem_foco_e_o_de_hoje_que_nao_acabou() {
        let mut resumo = resumo(7);
        resumo.dias[6].balanco.foco_ms = 10 * MINUTO_MS;
        assert_eq!(resumir_periodo(&resumo).media, "");
        for (indice, minutos) in [(1, 60), (4, 120)] {
            resumo.dias[indice].balanco.foco_ms = minutos * MINUTO_MS;
        }
        assert_eq!(resumir_periodo(&resumo).media, "Média de 1h30 por dia com foco");
    }

    #[test]
    fn partes_do_periodo_somam_a_barra_inteira() {
        let mut resumo = resumo(7);
        resumo.total = Balanco {
            foco_ms: 6 * HORA_MS,
            distracao_ms: 3 * HORA_MS,
            neutro_ms: HORA_MS,
            nota: Some(67),
            ..Default::default()
        };
        let periodo = resumir_periodo(&resumo);
        assert_eq!((periodo.parte_de_foco, periodo.parte_de_distracao, periodo.parte_neutra), (0.6, 0.3, 0.1));
        assert_eq!([periodo.foco, periodo.distracao, periodo.neutro], ["6h", "3h", "1h"]);
        assert_eq!(resumir_periodo(&self::resumo(7)).parte_de_foco, 0.0);
    }

    #[test]
    fn semana_mostra_o_nome_e_o_valor_de_cada_dia() {
        let mut resumo = resumo(7);
        resumo.dias[5].balanco = Balanco {
            foco_ms: 220 * MINUTO_MS,
            distracao_ms: 50 * MINUTO_MS,
            pomodoros: 6,
            tarefas_concluidas: 1,
            ..Default::default()
        };
        let barras = desenhar_dias(&resumo.dias);
        let rotulos: Vec<_> = barras.iter().map(|barra| barra.rotulo.as_str()).collect();
        assert_eq!(rotulos, ["seg", "ter", "qua", "qui", "sex", "sáb", "hoje"]);
        assert_eq!((barras[5].valor.as_str(), barras[4].valor.as_str()), ("3h40", ""));
        assert_eq!(barras[5].detalhe, "Sáb, 26/12: 3h40 de foco, 50min de distração, 6 pomodoros, 1 tarefa");
        assert_eq!(barras[4].detalhe, "Sex, 25/12: nada registrado");
        assert_eq!((barras[5].hoje, barras[6].hoje), (false, true));
    }

    #[test]
    fn mes_marca_so_as_segundas_e_hoje() {
        let barras = desenhar_dias(&resumo(28).dias);
        let rotulos: Vec<_> = barras.iter().map(|barra| barra.rotulo.as_str()).enumerate().collect();
        let marcados: Vec<_> = rotulos.into_iter().filter(|(_, rotulo)| *rotulo != "").collect();
        assert_eq!(marcados, [(0, "30/11"), (7, "7/12"), (14, "14/12"), (21, "21/12"), (27, "hoje")]);
        assert!(barras.iter().all(|barra| barra.valor == ""));
    }

    #[test]
    fn escala_dos_dias_tem_horas_inteiras_e_no_minimo_quatro() {
        let mut resumo = resumo(7);
        assert_eq!(resumir_periodo(&resumo).escala, 4);
        resumo.dias[2].balanco.foco_ms = 5 * HORA_MS;
        resumo.dias[2].balanco.distracao_ms = HORA_MS + 1;
        assert_eq!(resumir_periodo(&resumo).escala, 7);
    }

    #[test]
    fn usos_alem_do_sexto_viram_um_texto_so() {
        let mut resumo = resumo(7);
        let uso = |indice: i64| Uso {
            nome: format!("App {indice}"),
            categoria: Categoria::Distracao,
            total_ms: (10 - indice) * 10 * MINUTO_MS,
        };
        resumo.usos = (0..6).map(uso).collect();
        assert_eq!(resumir_periodo(&resumo).outros_usos, "");
        resumo.usos = (0..8).map(uso).collect();
        assert_eq!(resumir_periodo(&resumo).outros_usos, "e mais 2, somando 1h10");

        let usos = desenhar_usos(&resumo);
        assert_eq!(usos.len(), 6);
        let (nome, tempo) = ("App 5".into(), "50min".into());
        assert_eq!(usos[5], BarraDeUso { nome, tempo, parte: 0.5, classe: Classe::Distracao });
    }

    fn com_horas(dias_com_foco: usize) -> Resumo {
        let mut resumo = resumo(7);
        for dia in &mut resumo.dias[..dias_com_foco] {
            dia.balanco.foco_ms = HORA_MS;
        }
        for (hora, minutos) in [(9, 50), (10, 40), (14, 60), (20, 25)] {
            resumo.horas_ms[hora] = minutos * MINUTO_MS;
        }
        resumo
    }

    #[test]
    fn melhor_horario_sao_as_duas_horas_seguidas_com_mais_foco() {
        let resumo = com_horas(3);
        assert_eq!(melhor_horario(&resumo), Some(9..11));
        assert_eq!(resumir_periodo(&resumo).melhor_horario, "Das 9h às 11h");
        let horarios = desenhar_horarios(&resumo);
        assert_eq!(horarios.len(), 24);
        let destaques: Vec<_> = (0..).zip(&horarios).filter(|(_, h)| h.destaque).map(|(i, _)| i).collect();
        assert_eq!(destaques, [9, 10]);
        assert_eq!((horarios[14].parte, horarios[14].detalhe.as_str()), (1.0, "14h a 15h: 1h de foco"));
    }

    #[test]
    fn com_menos_de_tres_dias_de_foco_nao_ha_melhor_horario() {
        assert_eq!(melhor_horario(&com_horas(2)), None);
        assert_eq!(resumir_periodo(&com_horas(2)).melhor_horario, "");
    }

    #[test]
    fn calendario_tem_uma_coluna_por_semana_comecando_no_domingo() {
        let dia = |data: &str, dia_da_semana, minutos| FocoDoDia {
            data: data.into(),
            dia_da_semana,
            foco_ms: minutos * MINUTO_MS,
        };
        let calendario = vec![
            dia("2026-11-27", 5, 0),
            dia("2026-11-28", 6, 24),
            dia("2026-11-29", 0, 25),
            dia("2026-11-30", 1, 120),
            dia("2026-12-01", 2, 240),
            dia("2026-12-02", 3, 360),
        ];
        let (dias, meses) =
            desenhar_calendario(&Sequencia { atual: 3, recorde: 3, falta_hoje_ms: 0, calendario });
        let posicoes: Vec<_> = dias.iter().map(|dia| (dia.semana, dia.dia, dia.nivel)).collect();
        assert_eq!(posicoes, [(0, 5, 0), (0, 6, 1), (1, 0, 2), (1, 1, 3), (1, 2, 4), (1, 3, 5)]);
        assert_eq!(dias[3].detalhe, "Seg, 30/11: 2h de foco");
        assert_eq!(dias[0].detalhe, "Sex, 27/11: sem foco");
        assert_eq!((dias[4].hoje, dias[5].hoje), (false, true));
        let meses: Vec<_> = meses.iter().map(|mes| (mes.semana, mes.nome.as_str())).collect();
        assert_eq!(meses, [(1, "dez")]);
    }

    #[test]
    fn constancia_diz_quanto_falta_para_hoje_contar() {
        let falta = |segundos: i64| {
            let sequencia =
                Sequencia { atual: 12, recorde: 19, falta_hoje_ms: segundos * 1000, calendario: vec![] };
            resumir_constancia(&sequencia).falta_hoje.to_string()
        };
        assert_eq!(falta(0), "Hoje já conta");
        assert_eq!(falta(14 * 60 + 1), "15min para hoje contar");
        assert_eq!(falta(20), "1min para hoje contar");
    }

    #[test]
    fn faixa_com_poucos_segundos_nao_aparece_como_zero() {
        let mut resumo = resumo(7);
        resumo.faixas[48] =
            Faixa { distracao_ms: 12_000, nome: Some("YouTube".into()), ..Default::default() };
        let (_, colunas) = desenhar_faixas(&resumo);
        assert_eq!(colunas[0].detalhe, "8:00 a 8:10, YouTube: menos de 1min de distração");
    }
}
