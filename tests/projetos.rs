use foco::comandos::{Comando, Erro, Filtro, Foco, Projeto, Resposta, Tarefa};
use serde_json::json;

fn criar_projeto(foco: &Foco, nome: &str) -> Projeto {
    projeto(foco.executar(Comando::CriarProjeto { nome: nome.into() }))
}

fn projeto(resposta: Result<Resposta, Erro>) -> Projeto {
    match resposta {
        Ok(Resposta::Projeto(projeto)) => projeto,
        outra => panic!("resposta inesperada: {outra:?}"),
    }
}

fn listar_projetos(foco: &Foco) -> Vec<Projeto> {
    match foco.executar(Comando::ListarProjetos) {
        Ok(Resposta::Projetos(projetos)) => projetos,
        outra => panic!("resposta inesperada: {outra:?}"),
    }
}

fn tarefa(resposta: Result<Resposta, Erro>) -> Tarefa {
    match resposta {
        Ok(Resposta::TarefaCriada(tarefa) | Resposta::TarefaAtualizada(tarefa)) => tarefa,
        outra => panic!("resposta inesperada: {outra:?}"),
    }
}

fn criar_tarefa(foco: &Foco, titulo: &str, projeto: Option<&Projeto>) -> Tarefa {
    let projeto_id = projeto.map(|projeto| projeto.id.clone());
    tarefa(foco.executar(Comando::CriarTarefa { titulo: titulo.into(), projeto_id, depois: false }))
}

fn criar_subtarefa(foco: &Foco, pai: &Tarefa, titulo: &str) -> Tarefa {
    tarefa(foco.executar(Comando::CriarSubtarefa { tarefa_id: pai.id.clone(), titulo: titulo.into() }))
}

fn por_no_projeto(foco: &Foco, tarefa: &Tarefa, projeto: Option<&Projeto>) -> Result<Resposta, Erro> {
    let projeto_id = projeto.map(|projeto| projeto.id.clone());
    foco.executar(Comando::DefinirProjeto { tarefa_id: tarefa.id.clone(), projeto_id })
}

fn filtrar(foco: &Foco, projeto: Option<&Projeto>, texto: &str) -> Vec<String> {
    let filtro = Filtro { projeto_id: projeto.map(|projeto| projeto.id.clone()), texto: texto.into() };
    match foco.executar(Comando::ListarTarefas(filtro)) {
        Ok(Resposta::Tarefas(tarefas)) => tarefas.into_iter().map(|tarefa| tarefa.titulo).collect(),
        outra => panic!("resposta inesperada: {outra:?}"),
    }
}

#[test]
fn projeto_novo_ganha_uma_cor_que_ninguem_usa() {
    let foco = Foco::em_memoria().unwrap();
    let cores: Vec<_> = ["A", "B", "C"].map(|nome| criar_projeto(&foco, nome).cor).into();
    assert_eq!(cores, [0, 1, 2]);

    let do_meio = listar_projetos(&foco).remove(1);
    foco.executar(Comando::ExcluirProjeto { id: do_meio.id }).unwrap();
    assert_eq!(criar_projeto(&foco, "D").cor, 1);
}

#[test]
fn cor_se_repete_quando_todas_ja_foram_usadas() {
    let foco = Foco::em_memoria().unwrap();
    let cores: Vec<_> = (0..10).map(|n| criar_projeto(&foco, &format!("P{n}")).cor).collect();
    assert_eq!(cores, [0, 1, 2, 3, 4, 5, 6, 7, 0, 1]);
}

#[test]
fn lista_em_ordem_alfabetica_com_o_que_falta_em_cada_projeto() {
    let foco = Foco::em_memoria().unwrap();
    let site = criar_projeto(&foco, "site novo");
    let albuns = criar_projeto(&foco, " Álbuns ");
    criar_projeto(&foco, "Casamentos");
    let ana = criar_tarefa(&foco, "Álbum da Ana", Some(&albuns));
    criar_subtarefa(&foco, &ana, "Escolher a capa");
    let bia = criar_tarefa(&foco, "Álbum da Bia", Some(&albuns));
    criar_tarefa(&foco, "Página de preços", Some(&site));
    foco.executar(Comando::ConcluirTarefa { id: bia.id }).unwrap();

    let lista = listar_projetos(&foco);
    let resumo: Vec<_> = lista.iter().map(|projeto| (projeto.nome.as_str(), projeto.pendentes)).collect();
    assert_eq!(resumo, [("Álbuns", 1), ("Casamentos", 0), ("site novo", 1)]);
}

#[test]
fn recusa_nome_vazio_ou_repetido() {
    let foco = Foco::em_memoria().unwrap();
    let albuns = criar_projeto(&foco, "Álbuns");
    let casamentos = criar_projeto(&foco, "Casamentos");
    let criar = |nome: &str| foco.executar(Comando::CriarProjeto { nome: nome.into() });
    let renomear = |id: &str, nome: &str| {
        foco.executar(Comando::RenomearProjeto { id: id.into(), nome: nome.into() })
    };

    assert!(matches!(criar("  "), Err(Erro::NomeVazio)));
    assert!(matches!(criar("ALBUNS"), Err(Erro::NomeRepetido)));
    assert!(matches!(renomear(&casamentos.id, " "), Err(Erro::NomeVazio)));
    assert!(matches!(renomear(&casamentos.id, "álbuns"), Err(Erro::NomeRepetido)));
    assert_eq!(projeto(renomear(&albuns.id, "ÁLBUNS")).nome, "ÁLBUNS");
}

#[test]
fn renomeia_e_muda_a_cor() {
    let foco = Foco::em_memoria().unwrap();
    let id = criar_projeto(&foco, "Casamentos").id;
    foco.executar(Comando::RenomearProjeto { id: id.clone(), nome: " Casamentos 2027 ".into() }).unwrap();
    let mudado = projeto(foco.executar(Comando::MudarCorDoProjeto { id: id.clone(), cor: 5 }));
    assert_eq!((mudado.nome.as_str(), mudado.cor), ("Casamentos 2027", 5));
    assert_eq!(listar_projetos(&foco), [mudado]);

    let fora_da_paleta = foco.executar(Comando::MudarCorDoProjeto { id, cor: 8 });
    assert!(matches!(fora_da_paleta, Err(Erro::CorInvalida)));
}

#[test]
fn excluir_o_projeto_nao_apaga_as_tarefas() {
    let foco = Foco::em_memoria().unwrap();
    let albuns = criar_projeto(&foco, "Álbuns");
    criar_tarefa(&foco, "Álbum da Ana", Some(&albuns));

    let resposta = foco.executar(Comando::ExcluirProjeto { id: albuns.id.clone() }).unwrap();
    assert_eq!(resposta, Resposta::ProjetoExcluido { id: albuns.id });
    assert!(listar_projetos(&foco).is_empty());
    assert_eq!(filtrar(&foco, None, ""), ["Álbum da Ana"]);
}

#[test]
fn tarefa_nasce_no_projeto_muda_e_sai_dele() {
    let foco = Foco::em_memoria().unwrap();
    let (albuns, site) = (criar_projeto(&foco, "Álbuns"), criar_projeto(&foco, "Site"));
    let ana = criar_tarefa(&foco, "Álbum da Ana", Some(&albuns));
    assert_eq!(ana.projeto_id.as_ref(), Some(&albuns.id));

    assert_eq!(tarefa(por_no_projeto(&foco, &ana, Some(&site))).projeto_id, Some(site.id));
    assert_eq!(tarefa(por_no_projeto(&foco, &ana, None)).projeto_id, None);
}

#[test]
fn subtarefa_acompanha_o_projeto_da_tarefa() {
    let foco = Foco::em_memoria().unwrap();
    let albuns = criar_projeto(&foco, "Álbuns");
    let ana = criar_tarefa(&foco, "Álbum da Ana", Some(&albuns));
    let capa = criar_subtarefa(&foco, &ana, "Escolher a capa");
    assert_eq!(capa.projeto_id, None);
    assert!(matches!(por_no_projeto(&foco, &capa, Some(&albuns)), Err(Erro::SubtarefaAcompanha)));
}

#[test]
fn filtra_por_projeto_mantendo_a_ordem() {
    let foco = Foco::em_memoria().unwrap();
    let (albuns, site) = (criar_projeto(&foco, "Álbuns"), criar_projeto(&foco, "Site"));
    let feita = criar_tarefa(&foco, "Álbum da Bia", Some(&albuns));
    criar_tarefa(&foco, "Página de preços", Some(&site));
    criar_tarefa(&foco, "Álbum da Ana", Some(&albuns));
    criar_tarefa(&foco, "Comprar café", None);
    foco.executar(Comando::ConcluirTarefa { id: feita.id }).unwrap();

    assert_eq!(filtrar(&foco, Some(&albuns), ""), ["Álbum da Ana", "Álbum da Bia"]);
    assert_eq!(filtrar(&foco, Some(&site), ""), ["Página de preços"]);
    assert_eq!(filtrar(&foco, None, "").len(), 4);
}

#[test]
fn busca_sem_diferenciar_maiusculas_acentos_nem_a_ordem_das_palavras() {
    let foco = Foco::em_memoria().unwrap();
    let albuns = criar_projeto(&foco, "Álbuns");
    let ana = criar_tarefa(&foco, "Álbum da Ana", Some(&albuns));
    criar_subtarefa(&foco, &ana, "Correção de cor");
    criar_tarefa(&foco, "Orçamento da Ana", None);
    criar_tarefa(&foco, "Comprar café", None);

    assert_eq!(filtrar(&foco, None, "ALBUM"), ["Álbum da Ana"]);
    assert_eq!(filtrar(&foco, None, "ana orçam"), ["Orçamento da Ana"]);
    assert_eq!(filtrar(&foco, None, " ana "), ["Álbum da Ana", "Orçamento da Ana"]);
    assert_eq!(filtrar(&foco, Some(&albuns), "ana"), ["Álbum da Ana"]);
    assert_eq!(filtrar(&foco, None, "correcao"), ["Álbum da Ana"], "acha pela subtarefa");
    assert!(filtrar(&foco, None, "casamento").is_empty());
}

#[test]
fn projeto_que_nao_existe_da_erro_e_nao_muda_nada() {
    let foco = Foco::em_memoria().unwrap();
    let ana = criar_tarefa(&foco, "Álbum da Ana", None);
    let id = || "nao-existe".to_owned();
    for comando in [
        Comando::RenomearProjeto { id: id(), nome: "X".into() },
        Comando::MudarCorDoProjeto { id: id(), cor: 1 },
        Comando::ExcluirProjeto { id: id() },
        Comando::CriarTarefa { titulo: "X".into(), projeto_id: Some(id()), depois: false },
        Comando::DefinirProjeto { tarefa_id: ana.id.clone(), projeto_id: Some(id()) },
    ] {
        assert!(matches!(foco.executar(comando), Err(Erro::ProjetoNaoEncontrado)));
    }
    assert_eq!(filtrar(&foco, None, ""), ["Álbum da Ana"]);
}

#[test]
fn projetos_e_filtros_funcionam_por_json() {
    let foco = Foco::em_memoria().unwrap();
    let executar = |comando: serde_json::Value| {
        let resposta = foco.executar(serde_json::from_value(comando.clone()).unwrap());
        serde_json::to_value(resposta.unwrap_or_else(|erro| panic!("{comando}: {erro}"))).unwrap()
    };

    let criado = executar(json!({"comando": "criar_projeto", "nome": "Álbuns"}));
    assert_eq!(criado["tipo"], "projeto");
    let id = &criado["dados"]["id"];
    let tarefa = executar(json!({"comando": "criar_tarefa", "titulo": "Álbum da Ana", "projeto_id": id}));
    executar(json!({"comando": "criar_tarefa", "titulo": "Comprar café"}));

    let listar = |filtro: serde_json::Value| executar(filtro)["dados"].as_array().unwrap().len();
    assert_eq!(listar(json!({"comando": "listar_tarefas"})), 2);
    assert_eq!(listar(json!({"comando": "listar_tarefas", "projeto_id": id})), 1);
    assert_eq!(listar(json!({"comando": "listar_tarefas", "texto": "cafe"})), 1);

    executar(json!({"comando": "mudar_cor_do_projeto", "id": id, "cor": 3}));
    executar(json!({"comando": "renomear_projeto", "id": id, "nome": "Álbuns 2027"}));
    executar(json!({"comando": "definir_projeto", "tarefa_id": tarefa["dados"]["id"], "projeto_id": null}));
    assert_eq!(
        executar(json!({"comando": "listar_projetos"})),
        json!({"tipo": "projetos", "dados": [{"id": id, "nome": "Álbuns 2027", "cor": 3, "pendentes": 0}]})
    );
    executar(json!({"comando": "excluir_projeto", "id": id}));
}
