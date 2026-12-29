use std::cell::Cell;
use std::rc::Rc;

use foco::comandos::{Categoria, Comando, Dia, Erro, Faixa, Foco, Painel, Resposta, Resumo, Sequencia};
use serde_json::json;

const SEGUNDO: i64 = 1_000;
const MINUTO: i64 = 60 * SEGUNDO;
const HORA: i64 = 60 * MINUTO;
const DIA: i64 = 24 * HORA;
const FAIXA: i64 = 10 * MINUTO;
const LEITURA: i64 = 3 * SEGUNDO;
// 15/06/2026 15:00 UTC: longe da meia-noite em qualquer fuso das Américas.
const INICIO: i64 = 1_781_535_600_000;

type Janela = (&'static str, &'static str);
const PHOTOSHOP: Janela = ("Adobe Photoshop 2026", "album-ana.psd @ 50% (RGB/8)");
const YOUTUBE: Janela = ("Brave Browser", "(3) Making of - YouTube - Brave");
const WHATSAPP: Janela = ("WhatsApp", "WhatsApp");

struct Cena {
    foco: Foco,
    hora: Rc<Cell<i64>>,
}

impl Cena {
    /// Com o relógio no mesmo horário de `INICIO`, tantos dias antes.
    fn dias_antes(dias: i64) -> Self {
        let hora = Rc::new(Cell::new(INICIO - dias * DIA));
        let relogio = hora.clone();
        let cena = Self { foco: Foco::em_memoria_com_relogio(move || relogio.get()).unwrap(), hora };
        cena.executar(Comando::IniciarRastreio);
        cena
    }

    fn nova() -> Self {
        Self::dias_antes(0)
    }

    fn passar(&self, ms: i64) {
        self.hora.set(self.hora.get() + ms);
    }

    fn ir_para(&self, instante: i64) {
        self.hora.set(instante);
    }

    fn executar(&self, comando: Comando) -> Resposta {
        self.foco.executar(comando).unwrap()
    }

    /// Mantém a janela na frente pelo tempo dado, lendo no ritmo do app.
    fn ver(&self, (programa, titulo): Janela, duracao: i64) {
        let ler = || {
            let comando =
                Comando::RegistrarJanela { programa: programa.into(), titulo: titulo.into(), parado_ms: 0 };
            self.executar(comando);
        };
        ler();
        for _ in 0..duracao / LEITURA {
            self.passar(LEITURA);
            ler();
        }
    }

    fn tarefa(&self, titulo: &str) -> String {
        self.criada(Comando::CriarTarefa { titulo: titulo.into(), projeto_id: None, depois: false })
    }

    fn subtarefa(&self, tarefa_id: &str, titulo: &str) -> String {
        self.criada(Comando::CriarSubtarefa { tarefa_id: tarefa_id.into(), titulo: titulo.into() })
    }

    fn criada(&self, comando: Comando) -> String {
        match self.executar(comando) {
            Resposta::TarefaCriada(tarefa) => tarefa.id,
            outra => panic!("resposta inesperada: {outra:?}"),
        }
    }

    /// Foca sem o rastreio ver nada.
    fn focar(&self, tarefa_id: &str, duracao: i64) {
        self.executar(Comando::IniciarCronometro { tarefa_id: tarefa_id.into() });
        self.passar(duracao);
        self.executar(Comando::EncerrarSessao);
    }

    fn pomodoro(&self, tarefa_id: &str) {
        self.executar(Comando::IniciarPomodoro { tarefa_id: tarefa_id.into() });
        self.passar(25 * MINUTO);
        self.executar(Comando::ConsultarPainel);
    }

    fn resumo(&self, dias: u32) -> Resumo {
        match self.executar(Comando::ConsultarResumo { dias }) {
            Resposta::Resumo(resumo) => resumo,
            outra => panic!("resposta inesperada: {outra:?}"),
        }
    }

    fn sequencia(&self) -> Sequencia {
        match self.executar(Comando::ConsultarSequencia) {
            Resposta::Sequencia(sequencia) => sequencia,
            outra => panic!("resposta inesperada: {outra:?}"),
        }
    }

    fn dia(&self) -> Dia {
        match self.executar(Comando::ConsultarDia) {
            Resposta::Dia(dia) => dia,
            outra => panic!("resposta inesperada: {outra:?}"),
        }
    }

    fn painel(&self) -> Painel {
        match self.executar(Comando::ConsultarPainel) {
            Resposta::Painel(painel) => painel,
            outra => panic!("resposta inesperada: {outra:?}"),
        }
    }

    /// As faixas de hoje que têm alguma coisa, com a posição contada a partir de `INICIO`.
    fn faixas(&self) -> Vec<(i64, Faixa)> {
        let primeira = (INICIO - self.dia().inicio) / FAIXA;
        let faixas = self.resumo(1).faixas;
        assert_eq!(faixas.len(), 144);
        let vazia = Faixa::default();
        (0..).zip(faixas).filter(|(_, f)| *f != vazia).map(|(i, f)| (i - primeira, f)).collect()
    }
}

fn faixa(foco: i64, distracao: i64, neutro: i64, nome: &str) -> Faixa {
    Faixa {
        foco_ms: foco * MINUTO,
        distracao_ms: distracao * MINUTO,
        neutro_ms: neutro * MINUTO,
        nome: Some(nome.into()),
    }
}

#[test]
fn hoje_tem_os_mesmos_numeros_das_outras_abas() {
    let cena = Cena::nova();
    let tarefa = cena.tarefa("Editar álbum");
    cena.ver(PHOTOSHOP, 12 * MINUTO);
    cena.ver(YOUTUBE, 4 * MINUTO);
    cena.executar(Comando::IniciarPomodoro { tarefa_id: tarefa.clone() });
    cena.ver(PHOTOSHOP, 20 * MINUTO);
    cena.ver(YOUTUBE, 3 * MINUTO);
    cena.ver(WHATSAPP, 3 * MINUTO);
    cena.executar(Comando::ConcluirTarefa { id: tarefa });
    cena.tarefa("Responder clientes");

    let (resumo, dia, painel) = (cena.resumo(7), cena.dia(), cena.painel());
    let hoje = &resumo.dias.last().unwrap().balanco;
    assert_eq!(
        (hoje.foco_ms, hoje.distracao_ms, hoje.neutro_ms, hoje.nota),
        (dia.foco_ms, dia.distracao_ms, dia.neutro_ms, dia.nota)
    );
    assert_eq!(hoje.foco_ms, painel.foco_hoje_ms);
    assert_eq!((hoje.pomodoros, hoje.tarefas_concluidas), (painel.pomodoros_hoje, painel.concluidas_hoje));
    assert_eq!((hoje.pomodoros, hoje.tarefas_concluidas, resumo.tarefas_pendentes), (1, 1, 1));
    assert_eq!(resumo.decorrido_hoje_ms, cena.hora.get() - dia.inicio);
}

#[test]
fn faixas_dividem_o_dia_de_dez_em_dez_minutos() {
    let cena = Cena::nova();
    cena.ver(PHOTOSHOP, 15 * MINUTO);
    cena.ver(YOUTUBE, 3 * MINUTO);
    cena.ver(WHATSAPP, 6 * MINUTO);
    assert_eq!(
        cena.faixas(),
        [
            (0, faixa(10, 0, 0, "Photoshop")),
            (1, faixa(5, 3, 2, "Photoshop")),
            (2, faixa(0, 0, 4, "WhatsApp")),
        ]
    );
}

#[test]
fn sessao_sem_rastreio_aparece_nas_faixas_com_o_nome_da_tarefa() {
    let cena = Cena::nova();
    cena.focar(&cena.tarefa("Editar álbum"), 14 * MINUTO);
    assert_eq!(cena.faixas(), [(0, faixa(10, 0, 0, "Editar álbum")), (1, faixa(4, 0, 0, "Editar álbum"))]);
}

#[test]
fn nas_sessoes_a_distracao_sai_do_foco_da_faixa() {
    let cena = Cena::nova();
    cena.executar(Comando::IniciarPomodoro { tarefa_id: cena.tarefa("Editar álbum") });
    cena.ver(PHOTOSHOP, 5 * MINUTO);
    cena.ver(YOUTUBE, 3 * MINUTO);
    cena.ver(WHATSAPP, 2 * MINUTO);
    assert_eq!(cena.faixas(), [(0, faixa(7, 3, 0, "Photoshop"))]);
}

#[test]
fn pausa_nao_vira_foco_nas_faixas() {
    let cena = Cena::nova();
    let tarefa_id = cena.tarefa("Editar álbum");
    cena.executar(Comando::PausarRastreio);
    cena.executar(Comando::IniciarCronometro { tarefa_id });
    cena.passar(10 * MINUTO);
    cena.executar(Comando::PausarSessao);
    cena.passar(10 * MINUTO);
    cena.executar(Comando::RetomarSessao);
    cena.passar(10 * MINUTO);
    let foco: i64 = cena.faixas().iter().map(|(_, faixa)| faixa.foco_ms).sum();
    assert_eq!(foco, 20 * MINUTO);
}

#[test]
fn o_que_o_rastreio_ve_na_pausa_nao_conta_duas_vezes() {
    let cena = Cena::nova();
    cena.executar(Comando::IniciarCronometro { tarefa_id: cena.tarefa("Editar álbum") });
    cena.ver(PHOTOSHOP, 10 * MINUTO);
    cena.executar(Comando::PausarSessao);
    cena.ver(YOUTUBE, 10 * MINUTO);
    cena.executar(Comando::RetomarSessao);
    cena.ver(PHOTOSHOP, 10 * MINUTO);
    assert_eq!(
        cena.faixas(),
        [(0, faixa(10, 0, 0, "Photoshop")), (1, faixa(0, 10, 0, "YouTube")), (2, faixa(10, 0, 0, "Photoshop"))]
    );
}

#[test]
fn periodo_tem_um_item_por_dia_ate_hoje() {
    let cena = Cena::dias_antes(2);
    let tarefa = cena.tarefa("Editar álbum");
    cena.pomodoro(&tarefa);
    cena.ver(YOUTUBE, 5 * MINUTO);
    cena.executar(Comando::ConcluirTarefa { id: tarefa });
    cena.ir_para(INICIO);
    cena.focar(&cena.tarefa("Outra"), 40 * MINUTO);

    let resumo = cena.resumo(7);
    let foco: Vec<_> = resumo.dias.iter().map(|dia| dia.balanco.foco_ms / MINUTO).collect();
    assert_eq!(foco, [0, 0, 0, 0, 25, 0, 40]);
    let datas: Vec<_> = resumo.dias.iter().map(|dia| (dia.data.as_str(), dia.dia_da_semana)).collect();
    assert_eq!(datas[4..], [("2026-06-13", 6), ("2026-06-14", 0), ("2026-06-15", 1)]);

    let anteontem = &resumo.dias[4].balanco;
    assert_eq!((anteontem.pomodoros, anteontem.tarefas_concluidas), (1, 1));
    assert_eq!((anteontem.distracao_ms, anteontem.nota), (5 * MINUTO, Some(83)));
    let total = &resumo.total;
    assert_eq!((total.foco_ms, total.distracao_ms), (65 * MINUTO, 5 * MINUTO));
    assert_eq!((total.nota, total.pomodoros, total.tarefas_concluidas), (Some(93), 1, 1));
}

#[test]
fn compara_com_o_periodo_anterior_ate_a_mesma_hora() {
    let cena = Cena::dias_antes(13);
    let tarefa = cena.tarefa("Editar álbum");
    cena.focar(&tarefa, 30 * MINUTO);
    // Uma semana atrás: 20 minutos antes desta hora e 60 depois, que ainda não valem.
    cena.ir_para(INICIO - 7 * DIA - 30 * MINUTO);
    cena.focar(&tarefa, 20 * MINUTO);
    cena.ir_para(INICIO - 7 * DIA + HORA);
    cena.focar(&tarefa, 60 * MINUTO);
    cena.ir_para(INICIO);
    assert_eq!(cena.resumo(7).foco_anterior_ms, Some(50 * MINUTO));
}

#[test]
fn sem_o_periodo_anterior_inteiro_nao_compara() {
    let cena = Cena::dias_antes(9);
    cena.focar(&cena.tarefa("Editar álbum"), 30 * MINUTO);
    cena.ir_para(INICIO);
    assert_eq!(cena.resumo(7).foco_anterior_ms, None);
}

#[test]
fn media_so_conta_dias_com_foco_e_ate_esta_hora() {
    let cena = Cena::dias_antes(5);
    let tarefa = cena.tarefa("Editar álbum");
    cena.ir_para(INICIO - 5 * DIA - HORA);
    cena.focar(&tarefa, 40 * MINUTO);
    cena.ir_para(INICIO - 2 * DIA - 10 * MINUTO);
    // Metade antes e metade depois desta hora.
    cena.focar(&tarefa, 20 * MINUTO);
    cena.ir_para(INICIO);
    assert_eq!(cena.resumo(7).media_ate_agora_ms, Some(25 * MINUTO));
    assert_eq!(cena.resumo(1).media_ate_agora_ms, Some(25 * MINUTO));
}

#[test]
fn sem_dias_anteriores_nao_ha_media() {
    let cena = Cena::nova();
    cena.focar(&cena.tarefa("Editar álbum"), 30 * MINUTO);
    assert_eq!(cena.resumo(7).media_ate_agora_ms, None);
}

#[test]
fn horas_somam_o_foco_de_todos_os_dias_do_periodo() {
    let cena = Cena::dias_antes(1);
    let tarefa = cena.tarefa("Editar álbum");
    cena.focar(&tarefa, 50 * MINUTO);
    cena.ir_para(INICIO);
    cena.focar(&tarefa, 70 * MINUTO);

    let hora = ((INICIO - cena.dia().inicio) / HORA) as usize;
    let horas = cena.resumo(7).horas_ms;
    assert_eq!(horas.len(), 24);
    assert_eq!((horas[hora], horas[hora + 1]), (110 * MINUTO, 10 * MINUTO));
    assert_eq!(horas.iter().sum::<i64>(), 120 * MINUTO);
}

#[test]
fn tarefas_juntam_as_subtarefas_e_vem_da_maior_para_a_menor() {
    let cena = Cena::nova();
    let album = cena.tarefa("Editar álbum");
    let capa = cena.subtarefa(&album, "Capa");
    let site = cena.tarefa("Atualizar site");
    cena.tarefa("Sem foco nenhum");
    cena.focar(&site, 30 * MINUTO);
    cena.executar(Comando::ConcluirTarefa { id: site });
    cena.pomodoro(&album);
    cena.pomodoro(&capa);
    cena.executar(Comando::IniciarCronometro { tarefa_id: album });
    cena.ver(PHOTOSHOP, 6 * MINUTO);
    cena.ver(YOUTUBE, 4 * MINUTO);

    let tarefas = cena.resumo(7).tarefas;
    let resumidas: Vec<_> =
        tarefas.iter().map(|t| (t.titulo.as_str(), t.foco_ms / MINUTO, t.pomodoros, t.concluida)).collect();
    assert_eq!(resumidas, [("Editar álbum", 56, 2, false), ("Atualizar site", 30, 0, true)]);
}

#[test]
fn usos_somam_o_periodo_inteiro() {
    let cena = Cena::dias_antes(3);
    cena.ver(PHOTOSHOP, 6 * MINUTO);
    cena.ir_para(INICIO);
    cena.ver(YOUTUBE, 7 * MINUTO);
    cena.ver(PHOTOSHOP, 2 * MINUTO);

    let usos = cena.resumo(7).usos;
    let usos: Vec<_> = usos.iter().map(|u| (u.nome.as_str(), u.categoria, u.total_ms / MINUTO)).collect();
    assert_eq!(usos, [("Photoshop", Categoria::Trabalho, 8), ("YouTube", Categoria::Distracao, 7)]);
    assert_eq!(cena.resumo(1).usos.len(), 2);
}

#[test]
fn recusa_periodo_fora_do_limite() {
    let foco = Foco::em_memoria().unwrap();
    for dias in [0, 367] {
        assert!(matches!(foco.executar(Comando::ConsultarResumo { dias }), Err(Erro::PeriodoInvalido)));
    }
}

#[test]
fn sem_nada_registrado_o_resumo_vem_zerado() {
    let cena = Cena::nova();
    let resumo = cena.resumo(30);
    assert_eq!(resumo.dias.len(), 30);
    assert_eq!((resumo.total.foco_ms, resumo.total.nota), (0, None));
    assert!(resumo.usos.is_empty() && resumo.tarefas.is_empty());
    let Sequencia { atual, recorde, falta_hoje_ms, calendario } = cena.sequencia();
    assert_eq!((atual, recorde, falta_hoje_ms), (0, 0, 25 * MINUTO));
    assert!(calendario.iter().all(|dia| dia.foco_ms == 0));
    assert_eq!(calendario.last().unwrap().data, "2026-06-15");
}

/// Foca por tantos minutos em cada dia, do mais antigo até hoje.
fn com_foco_por_dia(minutos: &[i64]) -> Cena {
    let cena = Cena::dias_antes(minutos.len() as i64 - 1);
    let tarefa = cena.tarefa("Editar álbum");
    for (dias_atras, minutos) in (0..minutos.len() as i64).rev().zip(minutos) {
        cena.ir_para(INICIO - dias_atras * DIA);
        if *minutos > 0 {
            cena.focar(&tarefa, minutos * MINUTO);
        }
    }
    cena
}

#[test]
fn sequencia_conta_dias_seguidos_com_pelo_menos_um_pomodoro_de_foco() {
    let sequencia = com_foco_por_dia(&[60, 24, 25, 90, 30]).sequencia();
    assert_eq!((sequencia.atual, sequencia.recorde, sequencia.falta_hoje_ms), (3, 3, 0));
    let foco: Vec<_> = sequencia.calendario.iter().rev().take(5).map(|dia| dia.foco_ms / MINUTO).collect();
    assert_eq!(foco, [30, 90, 25, 24, 60]);
}

#[test]
fn hoje_so_quebra_a_sequencia_depois_que_acaba() {
    let sequencia = com_foco_por_dia(&[30, 30, 10]).sequencia();
    assert_eq!((sequencia.atual, sequencia.falta_hoje_ms), (2, 15 * MINUTO));
}

#[test]
fn um_dia_parado_zera_a_sequencia_mas_o_recorde_fica() {
    let sequencia = com_foco_por_dia(&[30, 30, 30, 0, 30, 0, 0]).sequencia();
    assert_eq!((sequencia.atual, sequencia.recorde), (0, 3));
}

#[test]
fn recorde_vale_mesmo_mais_antigo_que_o_calendario() {
    let mut minutos = vec![30, 30, 30, 30];
    minutos.resize(400, 0);
    let sequencia = com_foco_por_dia(&minutos).sequencia();
    assert_eq!(sequencia.recorde, 4);
    assert!(sequencia.calendario.iter().all(|dia| dia.foco_ms == 0));
}

#[test]
fn resumo_pode_ser_pedido_por_json() {
    let cena = Cena::nova();
    cena.focar(&cena.tarefa("Editar álbum"), 30 * MINUTO);
    let comando = json!({"comando": "consultar_resumo", "dias": 7});
    let resposta = serde_json::to_value(cena.executar(serde_json::from_value(comando).unwrap())).unwrap();
    assert_eq!(resposta["tipo"], "resumo");
    assert_eq!(resposta["dados"]["dias"][6]["data"], "2026-06-15");
    assert_eq!(resposta["dados"]["dias"][6]["foco_ms"], 30 * MINUTO);
    let comando = json!({"comando": "consultar_sequencia"});
    let resposta = serde_json::to_value(cena.executar(serde_json::from_value(comando).unwrap())).unwrap();
    assert_eq!((&resposta["tipo"], &resposta["dados"]["atual"]), (&json!("sequencia"), &json!(1)));
}
