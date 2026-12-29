use std::cell::Cell;
use std::rc::Rc;

use foco::comandos::{Comando, Erro, Foco, Painel, Resposta, Sessao, TipoSessao};

const MINUTO: i64 = 60_000;
// 15/06/2026 15:00 UTC: longe da meia-noite em qualquer fuso das Américas.
const INICIO: i64 = 1_781_535_600_000;

struct Cena {
    foco: Foco,
    hora: Rc<Cell<i64>>,
    tarefa: String,
}

impl Cena {
    fn nova() -> Self {
        let hora = Rc::new(Cell::new(INICIO));
        let relogio = hora.clone();
        let foco = Foco::em_memoria_com_relogio(move || relogio.get()).unwrap();
        let tarefa = criar(&foco, "Editar álbum");
        Self { foco, hora, tarefa }
    }

    fn passar(&self, minutos: i64) {
        self.hora.set(self.hora.get() + minutos * MINUTO);
    }

    fn sessao(&self, comando: Comando) -> Sessao {
        match self.foco.executar(comando) {
            Ok(Resposta::Sessao(sessao)) => sessao,
            outra => panic!("resposta inesperada: {outra:?}"),
        }
    }

    fn pomodoro(&self) -> Sessao {
        self.sessao(Comando::IniciarPomodoro { tarefa_id: self.tarefa.clone() })
    }

    fn painel(&self) -> Painel {
        match self.foco.executar(Comando::ConsultarPainel) {
            Ok(Resposta::Painel(painel)) => painel,
            outra => panic!("resposta inesperada: {outra:?}"),
        }
    }
}

fn criar(foco: &Foco, titulo: &str) -> String {
    match foco.executar(Comando::CriarTarefa { titulo: titulo.into(), projeto_id: None, depois: false }) {
        Ok(Resposta::TarefaCriada(tarefa)) => tarefa.id,
        outra => panic!("resposta inesperada: {outra:?}"),
    }
}

#[test]
fn pomodoro_fica_ligado_a_tarefa_e_conta_o_tempo() {
    let cena = Cena::nova();
    let sessao = cena.pomodoro();
    assert_eq!(sessao.tipo, TipoSessao::Pomodoro);
    assert_eq!(sessao.tarefa_id.as_ref(), Some(&cena.tarefa));
    assert_eq!(sessao.planejada_ms, Some(25 * MINUTO));

    cena.passar(10);
    let atual = cena.painel().atual.unwrap();
    assert_eq!(atual.id, sessao.id);
    assert_eq!(atual.tarefa_titulo.as_deref(), Some("Editar álbum"));
    assert_eq!((atual.decorrido_ms, atual.restante_ms), (10 * MINUTO, Some(15 * MINUTO)));
}

#[test]
fn a_sessao_mostra_o_titulo_novo_da_tarefa() {
    let cena = Cena::nova();
    let sessao = cena.pomodoro();
    cena.passar(10);
    let (id, titulo) = (cena.tarefa.clone(), "Editar álbum da Ana".to_owned());
    cena.foco.executar(Comando::RenomearTarefa { id, titulo }).unwrap();
    let atual = cena.painel().atual.unwrap();
    assert_eq!((atual.id, atual.decorrido_ms), (sessao.id, 10 * MINUTO));
    assert_eq!(atual.tarefa_titulo.as_deref(), Some("Editar álbum da Ana"));
}

#[test]
fn tempo_pausado_nao_conta() {
    let cena = Cena::nova();
    cena.pomodoro();
    cena.passar(5);
    assert!(cena.sessao(Comando::PausarSessao).pausada);
    cena.passar(60);
    assert_eq!(cena.painel().atual.unwrap().decorrido_ms, 5 * MINUTO);
    assert!(!cena.sessao(Comando::RetomarSessao).pausada);
    cena.passar(3);
    cena.sessao(Comando::PausarSessao);
    cena.passar(7);
    cena.sessao(Comando::RetomarSessao);
    cena.passar(2);

    let encerrada = cena.sessao(Comando::EncerrarSessao);
    assert_eq!(encerrada.decorrido_ms, 10 * MINUTO);
    assert_eq!(encerrada.encerrada_em, Some(INICIO + 77 * MINUTO));
    assert!(!encerrada.completa);
}

#[test]
fn encerrar_pausada_grava_a_hora_da_pausa() {
    let cena = Cena::nova();
    cena.pomodoro();
    cena.passar(5);
    cena.sessao(Comando::PausarSessao);
    cena.passar(60);
    let encerrada = cena.sessao(Comando::EncerrarSessao);
    assert_eq!(encerrada.encerrada_em, Some(INICIO + 5 * MINUTO));
    assert_eq!(encerrada.decorrido_ms, 5 * MINUTO);
    assert!(!encerrada.pausada);
}

#[test]
fn sessao_termina_sozinha_no_tempo_planejado() {
    let cena = Cena::nova();
    let sessao = cena.pomodoro();
    cena.passar(300);

    let painel = cena.painel();
    assert_eq!(painel.atual, None);
    let ultima = painel.ultima.unwrap();
    assert_eq!(ultima.id, sessao.id);
    assert_eq!(ultima.encerrada_em, Some(INICIO + 25 * MINUTO));
    assert!(ultima.completa);
    assert_eq!(painel.pomodoros_hoje, 1);
    assert_eq!(painel.foco_hoje_ms, 25 * MINUTO);
}

#[test]
fn bloco_usa_a_duracao_escolhida() {
    let cena = Cena::nova();
    let bloco = |minutos| Comando::IniciarBloco { tarefa_id: cena.tarefa.clone(), minutos };
    for minutos in [0, 481] {
        assert!(matches!(cena.foco.executar(bloco(minutos)), Err(Erro::DuracaoInvalida)));
    }
    let sessao = cena.sessao(bloco(90));
    assert_eq!((sessao.tipo, sessao.planejada_ms), (TipoSessao::Bloco, Some(90 * MINUTO)));
    cena.passar(90);
    let painel = cena.painel();
    assert_eq!((painel.pomodoros_hoje, painel.foco_hoje_ms), (0, 90 * MINUTO));
}

#[test]
fn cronometro_conta_para_cima_sem_limite_ate_encerrar() {
    let cena = Cena::nova();
    let sessao = cena.sessao(Comando::IniciarCronometro { tarefa_id: cena.tarefa.clone() });
    assert_eq!((sessao.tipo, sessao.planejada_ms), (TipoSessao::Cronometro, None));
    assert_eq!(sessao.tarefa_id.as_ref(), Some(&cena.tarefa));

    cena.passar(500);
    let atual = cena.painel().atual.unwrap();
    assert_eq!((atual.id, atual.decorrido_ms, atual.restante_ms), (sessao.id.clone(), 500 * MINUTO, None));

    let encerrada = cena.sessao(Comando::EncerrarSessao);
    assert_eq!(encerrada.encerrada_em, Some(INICIO + 500 * MINUTO));
    let painel = cena.painel();
    assert_eq!(painel.atual, None);
    assert_eq!(painel.ultima, Some(encerrada));
    assert_eq!((painel.pomodoros_hoje, painel.foco_hoje_ms), (0, 500 * MINUTO));
}

#[test]
fn cronometro_desconta_as_pausas() {
    let cena = Cena::nova();
    cena.sessao(Comando::IniciarCronometro { tarefa_id: cena.tarefa.clone() });
    cena.passar(10);
    cena.sessao(Comando::PausarSessao);
    cena.passar(30);
    cena.sessao(Comando::RetomarSessao);
    cena.passar(5);
    cena.sessao(Comando::PausarSessao);
    cena.passar(60);
    let encerrada = cena.sessao(Comando::EncerrarSessao);
    assert_eq!(encerrada.decorrido_ms, 15 * MINUTO);
    assert_eq!(encerrada.encerrada_em, Some(INICIO + 45 * MINUTO));
}

#[test]
fn cronometro_segue_as_regras_das_outras_sessoes() {
    let cena = Cena::nova();
    let cronometro = |id: &str| Comando::IniciarCronometro { tarefa_id: id.into() };
    assert!(matches!(cena.foco.executar(cronometro("nao-existe")), Err(Erro::TarefaNaoEncontrada)));
    cena.sessao(cronometro(&cena.tarefa));
    assert!(matches!(cena.foco.executar(cronometro(&cena.tarefa)), Err(Erro::SessaoEmAndamento)));

    cena.passar(3);
    cena.foco.executar(Comando::ConcluirTarefa { id: cena.tarefa.clone() }).unwrap();
    assert_eq!(cena.painel().ultima.unwrap().decorrido_ms, 3 * MINUTO);
    assert!(matches!(cena.foco.executar(cronometro(&cena.tarefa)), Err(Erro::TarefaConcluida)));
}

#[test]
fn so_existe_uma_sessao_por_vez() {
    let cena = Cena::nova();
    cena.pomodoro();
    let outra = Comando::IniciarPomodoro { tarefa_id: cena.tarefa.clone() };
    assert!(matches!(cena.foco.executar(outra), Err(Erro::SessaoEmAndamento)));
    assert!(matches!(cena.foco.executar(Comando::IniciarDescanso), Err(Erro::SessaoEmAndamento)));
}

#[test]
fn recusa_comandos_fora_de_hora() {
    let cena = Cena::nova();
    for comando in [Comando::PausarSessao, Comando::RetomarSessao, Comando::EncerrarSessao] {
        assert!(matches!(cena.foco.executar(comando), Err(Erro::SemSessao)));
    }
    let sem_tarefa = Comando::IniciarPomodoro { tarefa_id: "nao-existe".into() };
    assert!(matches!(cena.foco.executar(sem_tarefa), Err(Erro::TarefaNaoEncontrada)));

    cena.foco.executar(Comando::ConcluirTarefa { id: cena.tarefa.clone() }).unwrap();
    let concluida = Comando::IniciarPomodoro { tarefa_id: cena.tarefa.clone() };
    assert!(matches!(cena.foco.executar(concluida), Err(Erro::TarefaConcluida)));
}

#[test]
fn pausar_e_retomar_duas_vezes_nao_muda_nada() {
    let cena = Cena::nova();
    cena.pomodoro();
    cena.passar(5);
    cena.sessao(Comando::PausarSessao);
    cena.passar(5);
    assert_eq!(cena.sessao(Comando::PausarSessao).decorrido_ms, 5 * MINUTO);
    cena.sessao(Comando::RetomarSessao);
    cena.passar(1);
    assert_eq!(cena.sessao(Comando::RetomarSessao).decorrido_ms, 6 * MINUTO);
}

#[test]
fn quarto_pomodoro_sugere_descanso_longo() {
    let cena = Cena::nova();
    for feitos in 1..=4 {
        cena.pomodoro();
        cena.passar(25);
        let painel = cena.painel();
        assert_eq!(painel.pomodoros_hoje, feitos);
        assert_eq!(painel.descanso_sugerido_min, if feitos == 4 { 15 } else { 5 });
    }
    let descanso = cena.sessao(Comando::IniciarDescanso);
    assert_eq!((descanso.tipo, descanso.tarefa_id), (TipoSessao::Descanso, None));
    assert_eq!(descanso.planejada_ms, Some(15 * MINUTO));
    cena.passar(15);
    assert_eq!(cena.painel().foco_hoje_ms, 100 * MINUTO);
}

#[test]
fn painel_zera_no_dia_seguinte() {
    let cena = Cena::nova();
    cena.pomodoro();
    cena.passar(25);
    cena.foco.executar(Comando::ConcluirTarefa { id: cena.tarefa.clone() }).unwrap();
    assert_eq!((cena.painel().pomodoros_hoje, cena.painel().concluidas_hoje), (1, 1));
    cena.passar(24 * 60);
    let painel = cena.painel();
    assert_eq!((painel.pomodoros_hoje, painel.foco_hoje_ms, painel.concluidas_hoje), (0, 0, 0));
}

#[test]
fn concluir_ou_excluir_a_tarefa_encerra_a_sessao() {
    let cena = Cena::nova();
    let sub = Comando::CriarSubtarefa { tarefa_id: cena.tarefa.clone(), titulo: "Capa".into() };
    let Ok(Resposta::TarefaCriada(sub)) = cena.foco.executar(sub) else { panic!() };

    cena.sessao(Comando::IniciarPomodoro { tarefa_id: sub.id });
    cena.passar(4);
    cena.foco.executar(Comando::ConcluirTarefa { id: cena.tarefa.clone() }).unwrap();
    let painel = cena.painel();
    assert_eq!(painel.atual, None);
    assert_eq!(painel.ultima.unwrap().decorrido_ms, 4 * MINUTO);

    let outra = criar(&cena.foco, "Outra");
    cena.sessao(Comando::IniciarPomodoro { tarefa_id: outra.clone() });
    cena.passar(6);
    cena.foco.executar(Comando::ExcluirTarefa { id: outra }).unwrap();
    let painel = cena.painel();
    assert_eq!(painel.atual, None);
    let ultima = painel.ultima.unwrap();
    assert_eq!((ultima.tarefa_id, ultima.decorrido_ms), (None, 6 * MINUTO));
    assert_eq!(painel.foco_hoje_ms, 10 * MINUTO);
}

#[test]
fn sessao_continua_depois_de_reabrir_o_banco() {
    let pasta = std::env::temp_dir().join(format!("foco-teste-{}", uuid::Uuid::now_v7()));
    let caminho = pasta.join("foco.db");
    {
        let foco = Foco::abrir(&caminho).unwrap();
        let tarefa_id = criar(&foco, "Persistir");
        foco.executar(Comando::IniciarPomodoro { tarefa_id }).unwrap();
        foco.executar(Comando::PausarSessao).unwrap();
    }
    let resposta = Foco::abrir(&caminho).unwrap().executar(Comando::ConsultarPainel).unwrap();
    std::fs::remove_dir_all(&pasta).unwrap();
    let Resposta::Painel(painel) = resposta else { panic!() };
    assert!(painel.atual.unwrap().pausada);
}

#[test]
fn sessao_pausada_ontem_nao_entra_no_foco_de_hoje() {
    let cena = Cena::nova();
    cena.pomodoro();
    cena.passar(10);
    cena.sessao(Comando::PausarSessao);
    assert_eq!(cena.painel().foco_hoje_ms, 10 * MINUTO);

    cena.passar(24 * 60);
    assert_eq!(cena.painel().foco_hoje_ms, 0);
    cena.sessao(Comando::RetomarSessao);
    cena.passar(5);
    assert_eq!(cena.painel().foco_hoje_ms, 15 * MINUTO);
}

fn ausente(cena: &Cena, parado_ms: i64) -> Option<Sessao> {
    match cena.foco.executar(Comando::PausarPorAusencia { parado_ms }) {
        Ok(Resposta::Ausencia(sessao)) => sessao,
        outra => panic!("resposta inesperada: {outra:?}"),
    }
}

#[test]
fn sair_do_computador_pausa_desde_a_saida() {
    let cena = Cena::nova();
    cena.pomodoro();
    cena.passar(12);
    assert_eq!(ausente(&cena, 5 * MINUTO - 1), None);
    let pausada = ausente(&cena, 5 * MINUTO).unwrap();
    assert!(pausada.pausada);
    assert_eq!(pausada.decorrido_ms, 7 * MINUTO);
    assert_eq!(ausente(&cena, 6 * MINUTO), None);

    cena.passar(30);
    cena.sessao(Comando::RetomarSessao);
    cena.passar(3);
    assert_eq!(cena.sessao(Comando::EncerrarSessao).decorrido_ms, 10 * MINUTO);
}

#[test]
fn a_ausencia_nunca_desconta_antes_do_comeco_nem_da_ultima_pausa() {
    let cena = Cena::nova();
    cena.sessao(Comando::IniciarCronometro { tarefa_id: cena.tarefa.clone() });
    cena.passar(2);
    cena.sessao(Comando::PausarSessao);
    cena.passar(20);
    cena.sessao(Comando::RetomarSessao);
    assert_eq!(ausente(&cena, 60 * MINUTO).unwrap().decorrido_ms, 0);
}

#[test]
fn com_o_computador_dormindo_a_sessao_para_quando_ele_dormiu() {
    let cena = Cena::nova();
    cena.pomodoro();
    cena.passar(120);
    let pausada = ausente(&cena, 110 * MINUTO).unwrap();
    assert_eq!((pausada.pausada, pausada.decorrido_ms), (true, 10 * MINUTO));
}

#[test]
fn a_sessao_que_acabou_antes_da_saida_fica_completa() {
    let cena = Cena::nova();
    cena.pomodoro();
    cena.passar(60);
    assert_eq!(ausente(&cena, 20 * MINUTO), None);
    assert!(cena.painel().ultima.unwrap().completa);

    // Cinco minutos lendo, sem tocar em nada: o bloco acaba, não pausa.
    cena.sessao(Comando::IniciarBloco { tarefa_id: cena.tarefa.clone(), minutos: 5 });
    cena.hora.set(cena.hora.get() + 5 * MINUTO - 20);
    assert_eq!(ausente(&cena, 5 * MINUTO), None);
    assert!(!cena.painel().atual.unwrap().pausada);
}

#[test]
fn o_descanso_nao_pausa_com_a_ausencia() {
    let cena = Cena::nova();
    cena.sessao(Comando::IniciarDescanso);
    cena.passar(4);
    assert_eq!(ausente(&cena, 5 * MINUTO), None);
    assert!(!cena.painel().atual.unwrap().pausada);
}

#[test]
fn depois_da_sessao_vem_a_mesma_tarefa_ou_a_proxima_de_hoje() {
    let cena = Cena::nova();
    let continuar = || {
        let depois = cena.painel().depois_da_sessao.unwrap();
        (depois.mesma_tarefa, depois.proxima.map(|proxima| proxima.titulo))
    };
    assert_eq!(continuar(), (None, Some("Editar álbum".into())));

    let exportar = criar(&cena.foco, "Exportar");
    let guardada = criar(&cena.foco, "Guardada");
    cena.foco.executar(Comando::DefinirDepois { tarefa_id: guardada, depois: true }).unwrap();
    cena.pomodoro();
    assert_eq!(cena.painel().depois_da_sessao, None);
    cena.passar(25);
    assert_eq!(continuar(), (Some(cena.tarefa.clone()), Some("Exportar".into())));

    cena.sessao(Comando::IniciarBloco { tarefa_id: exportar.clone(), minutos: 5 });
    cena.foco.executar(Comando::ConcluirTarefa { id: exportar }).unwrap();
    assert_eq!(continuar(), (None, Some("Editar álbum".into())));
    cena.foco.executar(Comando::ConcluirTarefa { id: cena.tarefa.clone() }).unwrap();
    assert_eq!(continuar(), (None, None));
}

#[test]
fn a_proxima_passa_pelas_subtarefas_antes_de_sair_da_tarefa() {
    let cena = Cena::nova();
    criar(&cena.foco, "Exportar");
    let sub = |titulo: &str| {
        let comando = Comando::CriarSubtarefa { tarefa_id: cena.tarefa.clone(), titulo: titulo.into() };
        match cena.foco.executar(comando) {
            Ok(Resposta::TarefaCriada(tarefa)) => tarefa.id,
            outra => panic!("resposta inesperada: {outra:?}"),
        }
    };
    let (capa, miolo) = (sub("Capa"), sub("Miolo"));
    let proxima = || cena.painel().depois_da_sessao.unwrap().proxima.unwrap().titulo;
    for (id, esperada) in [(capa, "Miolo"), (miolo, "Exportar")] {
        cena.passar(1);
        cena.sessao(Comando::IniciarCronometro { tarefa_id: id.clone() });
        cena.foco.executar(Comando::ConcluirTarefa { id }).unwrap();
        assert_eq!(proxima(), esperada);
    }
}

#[test]
fn o_tempo_da_tarefa_soma_o_das_subtarefas_e_o_da_sessao_aberta() {
    let cena = Cena::nova();
    let comando = Comando::CriarSubtarefa { tarefa_id: cena.tarefa.clone(), titulo: "Capa".into() };
    let Ok(Resposta::TarefaCriada(sub)) = cena.foco.executar(comando) else { panic!("devia ter criado") };
    cena.pomodoro();
    cena.passar(10);
    cena.sessao(Comando::EncerrarSessao);
    cena.sessao(Comando::IniciarCronometro { tarefa_id: sub.id });
    cena.passar(7);
    let Ok(Resposta::Tarefas(tarefas)) = cena.foco.executar(Comando::ListarTarefas(Default::default())) else {
        panic!("devia ter listado");
    };
    assert_eq!((tarefas[0].foco_ms, tarefas[0].subtarefas[0].foco_ms), (17 * MINUTO, 7 * MINUTO));
}

#[test]
fn comecar_uma_tarefa_de_depois_a_traz_para_hoje() {
    let cena = Cena::nova();
    cena.foco.executar(Comando::DefinirDepois { tarefa_id: cena.tarefa.clone(), depois: true }).unwrap();
    cena.pomodoro();
    let Ok(Resposta::Tarefas(tarefas)) = cena.foco.executar(Comando::ListarTarefas(Default::default())) else {
        panic!("devia ter listado");
    };
    assert!(!tarefas[0].depois);
}
