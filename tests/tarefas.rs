use foco::comandos::{Comando, Erro, Filtro, Foco, Repeticao, Resposta, Tarefa};
use serde_json::json;

fn criar(foco: &Foco, titulo: &str) -> Tarefa {
    match foco.executar(Comando::CriarTarefa { titulo: titulo.into(), projeto_id: None, depois: false }) {
        Ok(Resposta::TarefaCriada(tarefa)) => tarefa,
        outra => panic!("resposta inesperada: {outra:?}"),
    }
}

fn criar_sub(foco: &Foco, pai: &Tarefa, titulo: &str) -> Tarefa {
    let comando = Comando::CriarSubtarefa { tarefa_id: pai.id.clone(), titulo: titulo.into() };
    match foco.executar(comando) {
        Ok(Resposta::TarefaCriada(tarefa)) => tarefa,
        outra => panic!("resposta inesperada: {outra:?}"),
    }
}

fn listar(foco: &Foco) -> Vec<Tarefa> {
    match foco.executar(Comando::ListarTarefas(Filtro::default())) {
        Ok(Resposta::Tarefas(tarefas)) => tarefas,
        outra => panic!("resposta inesperada: {outra:?}"),
    }
}

fn titulos(tarefas: &[Tarefa]) -> Vec<&str> {
    tarefas.iter().map(|t| t.titulo.as_str()).collect()
}

fn concluir(foco: &Foco, id: &str) -> Tarefa {
    match foco.executar(Comando::ConcluirTarefa { id: id.into() }) {
        Ok(Resposta::TarefaAtualizada(tarefa)) => tarefa,
        outra => panic!("resposta inesperada: {outra:?}"),
    }
}

fn renomear(foco: &Foco, id: &str, titulo: &str) -> Result<Tarefa, Erro> {
    match foco.executar(Comando::RenomearTarefa { id: id.into(), titulo: titulo.into() })? {
        Resposta::TarefaAtualizada(tarefa) => Ok(tarefa),
        outra => panic!("resposta inesperada: {outra:?}"),
    }
}

fn mover(foco: &Foco, id: &str, posicao: usize) {
    foco.executar(Comando::MoverTarefa { id: id.into(), posicao }).unwrap();
}

#[test]
fn subtarefas_aparecem_dentro_da_tarefa() {
    let foco = Foco::em_memoria().unwrap();
    let pai = criar(&foco, "Casamento");
    criar_sub(&foco, &pai, "Separar fotos");
    let sub = criar_sub(&foco, &pai, " Editar ");

    assert_eq!(sub.pai_id, Some(pai.id));
    let lista = listar(&foco);
    assert_eq!(titulos(&lista), ["Casamento"]);
    assert_eq!(titulos(&lista[0].subtarefas), ["Separar fotos", "Editar"]);
}

#[test]
fn recusa_subtarefa_invalida() {
    let foco = Foco::em_memoria().unwrap();
    let pai = criar(&foco, "Casamento");
    let sub = criar_sub(&foco, &pai, "Editar");
    let tentar = |tarefa_id: &str, titulo: &str| {
        foco.executar(Comando::CriarSubtarefa { tarefa_id: tarefa_id.into(), titulo: titulo.into() })
    };

    assert!(matches!(tentar(&pai.id, " "), Err(Erro::TituloVazio)));
    assert!(matches!(tentar("nao-existe", "x"), Err(Erro::TarefaNaoEncontrada)));
    assert!(matches!(tentar(&sub.id, "x"), Err(Erro::SubtarefaAninhada)));
}

#[test]
fn concluir_tarefa_conclui_as_subtarefas_e_vai_para_o_fim() {
    let foco = Foco::em_memoria().unwrap();
    let a = criar(&foco, "A");
    criar_sub(&foco, &a, "A1");
    criar(&foco, "B");

    let concluida = concluir(&foco, &a.id);
    assert!(concluida.concluida_em.is_some());
    assert!(concluida.subtarefas[0].concluida_em.is_some());
    assert_eq!(titulos(&listar(&foco)), ["B", "A"]);
}

#[test]
fn concluir_subtarefa_nao_conclui_a_tarefa() {
    let foco = Foco::em_memoria().unwrap();
    let a = criar(&foco, "A");
    let sub = criar_sub(&foco, &a, "A1");

    assert!(concluir(&foco, &sub.id).concluida_em.is_some());
    assert!(listar(&foco)[0].concluida_em.is_none());
}

#[test]
fn concluir_de_novo_mantem_a_data_original() {
    let hora = std::rc::Rc::new(std::cell::Cell::new(1_000));
    let relogio = hora.clone();
    let foco = Foco::em_memoria_com_relogio(move || relogio.get()).unwrap();
    let a = criar(&foco, "A");
    concluir(&foco, &a.id);
    hora.set(9_000);
    assert_eq!(concluir(&foco, &a.id).concluida_em, Some(1_000));
}

#[test]
fn reabrir_subtarefa_reabre_a_tarefa() {
    let foco = Foco::em_memoria().unwrap();
    let a = criar(&foco, "A");
    let a1 = criar_sub(&foco, &a, "A1");
    criar_sub(&foco, &a, "A2");
    concluir(&foco, &a.id);

    foco.executar(Comando::ReabrirTarefa { id: a1.id }).unwrap();
    let lista = listar(&foco);
    assert!(lista[0].concluida_em.is_none());
    assert_eq!(titulos(&lista[0].subtarefas), ["A1", "A2"]);
    assert!(lista[0].subtarefas[0].concluida_em.is_none());
    assert!(lista[0].subtarefas[1].concluida_em.is_some());
}

#[test]
fn criar_subtarefa_em_tarefa_concluida_reabre_a_tarefa() {
    let foco = Foco::em_memoria().unwrap();
    let a = criar(&foco, "A");
    concluir(&foco, &a.id);
    criar_sub(&foco, &a, "A1");
    assert!(listar(&foco)[0].concluida_em.is_none());
}

#[test]
fn move_tarefas_e_subtarefas() {
    let foco = Foco::em_memoria().unwrap();
    let a = criar(&foco, "A");
    let b = criar(&foco, "B");
    let c = criar(&foco, "C");
    criar_sub(&foco, &b, "B1");
    let b2 = criar_sub(&foco, &b, "B2");

    mover(&foco, &c.id, 0);
    assert_eq!(titulos(&listar(&foco)), ["C", "A", "B"]);
    mover(&foco, &c.id, 1);
    assert_eq!(titulos(&listar(&foco)), ["A", "C", "B"]);
    mover(&foco, &a.id, 99);
    assert_eq!(titulos(&listar(&foco)), ["C", "B", "A"]);

    mover(&foco, &b2.id, 0);
    let lista = listar(&foco);
    assert_eq!(titulos(&lista), ["C", "B", "A"]);
    assert_eq!(titulos(&lista[1].subtarefas), ["B2", "B1"]);

    criar(&foco, "D");
    assert_eq!(titulos(&listar(&foco)), ["C", "B", "A", "D"]);
}

#[test]
fn renomear_muda_so_o_titulo() {
    let foco = Foco::em_memoria().unwrap();
    let a = criar(&foco, "A");
    criar_sub(&foco, &a, "A1");
    criar(&foco, "B");
    let Ok(Resposta::Projeto(projeto)) = foco.executar(Comando::CriarProjeto { nome: "P".into() }) else {
        panic!("o projeto devia ter sido criado");
    };
    let tarefa_id = || a.id.clone();
    foco.executar(Comando::DefinirProjeto { tarefa_id: tarefa_id(), projeto_id: Some(projeto.id) }).unwrap();
    let repeticao = Some(Repeticao::DiaDoMes(5));
    foco.executar(Comando::DefinirRepeticao { tarefa_id: tarefa_id(), repeticao }).unwrap();
    concluir(&foco, &a.id);

    let mut esperadas = listar(&foco);
    assert_eq!(titulos(&esperadas), ["B", "A"]);
    esperadas[1].titulo = "Álbum da Ana".into();
    assert_eq!(renomear(&foco, &a.id, "  Álbum da Ana \n").unwrap(), esperadas[1]);
    assert_eq!(listar(&foco), esperadas);
}

#[test]
fn renomeia_subtarefas_e_aceita_titulos_repetidos() {
    let foco = Foco::em_memoria().unwrap();
    let a = criar(&foco, "A");
    criar_sub(&foco, &a, "A1");
    let a2 = criar_sub(&foco, &a, "A2");
    renomear(&foco, &a2.id, "A1").unwrap();
    let lista = listar(&foco);
    assert_eq!(titulos(&lista), ["A"]);
    assert_eq!(titulos(&lista[0].subtarefas), ["A1", "A1"]);
}

#[test]
fn recusa_renomear_para_um_titulo_em_branco() {
    let foco = Foco::em_memoria().unwrap();
    let a = criar(&foco, "A");
    assert!(matches!(renomear(&foco, &a.id, " \n"), Err(Erro::TituloVazio)));
    assert_eq!(listar(&foco), [a]);
}

#[test]
fn excluir_tarefa_leva_as_subtarefas_junto() {
    let foco = Foco::em_memoria().unwrap();
    let a = criar(&foco, "A");
    let a1 = criar_sub(&foco, &a, "A1");
    criar_sub(&foco, &a, "A2");

    foco.executar(Comando::ExcluirTarefa { id: a1.id }).unwrap();
    assert_eq!(titulos(&listar(&foco)[0].subtarefas), ["A2"]);
    foco.executar(Comando::ExcluirTarefa { id: a.id }).unwrap();
    assert!(listar(&foco).is_empty());
}

#[test]
fn comandos_com_id_inexistente_dao_erro() {
    let foco = Foco::em_memoria().unwrap();
    let id = || "nao-existe".to_owned();
    for comando in [
        Comando::ConcluirTarefa { id: id() },
        Comando::ReabrirTarefa { id: id() },
        Comando::RenomearTarefa { id: id(), titulo: "X".into() },
        Comando::MoverTarefa { id: id(), posicao: 0 },
        Comando::ExcluirTarefa { id: id() },
    ] {
        assert!(matches!(foco.executar(comando), Err(Erro::TarefaNaoEncontrada)));
    }
}

#[test]
fn comandos_novos_funcionam_por_json() {
    let foco = Foco::em_memoria().unwrap();
    let a = criar(&foco, "A");
    for comando in [
        json!({"comando": "criar_subtarefa", "tarefa_id": a.id, "titulo": "A1"}),
        json!({"comando": "renomear_tarefa", "id": a.id, "titulo": "A2"}),
        json!({"comando": "mover_tarefa", "id": a.id, "posicao": 0}),
        json!({"comando": "iniciar_pomodoro", "tarefa_id": a.id}),
        json!({"comando": "pausar_sessao"}),
        json!({"comando": "retomar_sessao"}),
        json!({"comando": "encerrar_sessao"}),
        json!({"comando": "iniciar_bloco", "tarefa_id": a.id, "minutos": 60}),
        json!({"comando": "encerrar_sessao"}),
        json!({"comando": "iniciar_cronometro", "tarefa_id": a.id}),
        json!({"comando": "concluir_tarefa", "id": a.id}),
        json!({"comando": "iniciar_descanso"}),
        json!({"comando": "consultar_painel"}),
        json!({"comando": "reabrir_tarefa", "id": a.id}),
        json!({"comando": "excluir_tarefa", "id": a.id}),
    ] {
        let resposta = foco.executar(serde_json::from_value(comando.clone()).unwrap());
        let resposta = resposta.unwrap_or_else(|erro| panic!("{comando}: {erro}"));
        serde_json::to_value(resposta).unwrap();
    }
}

fn desfazer(foco: &Foco) -> Result<Tarefa, Erro> {
    match foco.executar(Comando::DesfazerExclusao)? {
        Resposta::TarefaAtualizada(tarefa) => Ok(tarefa),
        outra => panic!("resposta inesperada: {outra:?}"),
    }
}

fn excluir(foco: &Foco, id: &str) {
    foco.executar(Comando::ExcluirTarefa { id: id.into() }).unwrap();
}

#[test]
fn desfazer_traz_a_tarefa_como_estava() {
    let foco = Foco::em_memoria().unwrap();
    let a = criar(&foco, "A");
    let a1 = criar_sub(&foco, &a, "A1");
    criar_sub(&foco, &a, "A2");
    criar(&foco, "B");
    concluir(&foco, &a1.id);
    foco.executar(Comando::DefinirEstimativa { tarefa_id: a.id.clone(), minutos: Some(90) }).unwrap();
    let antes = listar(&foco);

    excluir(&foco, &a.id);
    assert_eq!(titulos(&listar(&foco)), ["B"]);
    assert_eq!(desfazer(&foco).unwrap(), antes[0]);
    assert_eq!(listar(&foco), antes);
    assert!(matches!(desfazer(&foco), Err(Erro::NadaParaDesfazer)));
}

#[test]
fn desfazer_de_novo_traz_as_anteriores() {
    let foco = Foco::em_memoria().unwrap();
    let a = criar(&foco, "A");
    let a1 = criar_sub(&foco, &a, "A1");
    criar_sub(&foco, &a, "A2");
    let b = criar(&foco, "B");
    let antes = listar(&foco);
    for id in [&a1.id, &a.id, &b.id] {
        excluir(&foco, id);
    }

    assert_eq!(desfazer(&foco).unwrap().titulo, "B");
    let volta = desfazer(&foco).unwrap();
    assert_eq!((volta.titulo.as_str(), titulos(&volta.subtarefas)), ("A", vec!["A2"]));
    assert_eq!(desfazer(&foco).unwrap().titulo, "A1");
    assert_eq!(listar(&foco), antes);
}

#[test]
fn desfazer_devolve_o_tempo_e_aceita_projeto_que_ja_nao_existe() {
    let hora = std::rc::Rc::new(std::cell::Cell::new(1_781_535_600_000));
    let relogio = hora.clone();
    let foco = Foco::em_memoria_com_relogio(move || relogio.get()).unwrap();
    let Ok(Resposta::Projeto(projeto)) = foco.executar(Comando::CriarProjeto { nome: "P".into() }) else {
        panic!("o projeto devia ter sido criado");
    };
    let a = criar(&foco, "A");
    let projeto_id = Some(projeto.id.clone());
    foco.executar(Comando::DefinirProjeto { tarefa_id: a.id.clone(), projeto_id }).unwrap();
    foco.executar(Comando::IniciarCronometro { tarefa_id: a.id.clone() }).unwrap();
    hora.set(hora.get() + 600_000);

    excluir(&foco, &a.id);
    foco.executar(Comando::ExcluirProjeto { id: projeto.id }).unwrap();
    let volta = desfazer(&foco).unwrap();
    assert_eq!((volta.projeto_id, volta.foco_ms), (None, 600_000));
}

#[test]
fn desfazer_a_subtarefa_de_uma_tarefa_concluida_a_traz_concluida() {
    let foco = Foco::em_memoria().unwrap();
    let a = criar(&foco, "A");
    let a1 = criar_sub(&foco, &a, "A1");
    excluir(&foco, &a1.id);
    concluir(&foco, &a.id);
    assert!(desfazer(&foco).unwrap().concluida_em.is_some());
}

#[test]
fn a_tarefa_vai_para_o_fim_da_lista_de_depois_e_volta() {
    let foco = Foco::em_memoria().unwrap();
    let a = criar(&foco, "A");
    criar(&foco, "B");
    let quando = |depois| {
        foco.executar(Comando::DefinirDepois { tarefa_id: a.id.clone(), depois }).unwrap();
        listar(&foco).into_iter().map(|t| (t.titulo, t.depois)).collect::<Vec<_>>()
    };
    assert_eq!(quando(true), [("B".into(), false), ("A".into(), true)]);
    assert_eq!(quando(false), [("B".into(), false), ("A".into(), false)]);

    let criada = foco.executar(Comando::CriarTarefa { titulo: "C".into(), projeto_id: None, depois: true });
    assert!(matches!(criada, Ok(Resposta::TarefaCriada(Tarefa { depois: true, .. }))));
    let sub = criar_sub(&foco, &a, "A1");
    let na_sub = foco.executar(Comando::DefinirDepois { tarefa_id: sub.id, depois: true });
    assert!(na_sub.is_err());
}

#[test]
fn a_estimativa_se_muda_se_tira_e_tem_limite() {
    let foco = Foco::em_memoria().unwrap();
    let a = criar(&foco, "A");
    assert_eq!((a.estimado_min, a.foco_ms), (None, 0));
    let definir = |minutos| foco.executar(Comando::DefinirEstimativa { tarefa_id: a.id.clone(), minutos });
    for minutos in [Some(90), None, Some(6_000)] {
        definir(minutos).unwrap();
        assert_eq!(listar(&foco)[0].estimado_min, minutos);
    }
    for minutos in [0, 6_001] {
        assert!(matches!(definir(Some(minutos)), Err(Erro::EstimativaInvalida)));
    }
}
