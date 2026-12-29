use foco::comandos::{Comando, Erro, Filtro, Foco, Resposta, Tarefa};
use serde_json::json;

fn criar(foco: &Foco, titulo: &str) -> Tarefa {
    match foco.executar(Comando::CriarTarefa { titulo: titulo.into(), projeto_id: None, depois: false }) {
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

#[test]
fn banco_novo_nao_tem_tarefas() {
    let foco = Foco::em_memoria().unwrap();
    assert!(listar(&foco).is_empty());
}

#[test]
fn lista_tarefas_na_ordem_de_criacao() {
    let foco = Foco::em_memoria().unwrap();
    let primeira = criar(&foco, "Estudar Rust");
    let segunda = criar(&foco, "Responder e-mails");
    assert_eq!(listar(&foco), vec![primeira, segunda]);
}

#[test]
fn remove_espacos_em_volta_do_titulo() {
    let foco = Foco::em_memoria().unwrap();
    assert_eq!(criar(&foco, "  Estudar Rust \n").titulo, "Estudar Rust");
}

#[test]
fn recusa_titulo_em_branco() {
    let foco = Foco::em_memoria().unwrap();
    let resultado = foco.executar(Comando::CriarTarefa { titulo: "   ".into(), projeto_id: None, depois: false });
    assert!(matches!(resultado, Err(Erro::TituloVazio)));
    assert!(listar(&foco).is_empty());
}

#[test]
fn tarefas_continuam_no_banco_depois_de_reabrir() {
    let pasta = std::env::temp_dir().join(format!("foco-teste-{}", uuid::Uuid::now_v7()));
    let caminho = pasta.join("foco.db");

    let criada = criar(&Foco::abrir(&caminho).unwrap(), "Persistir");
    let relidas = listar(&Foco::abrir(&caminho).unwrap());

    std::fs::remove_dir_all(&pasta).unwrap();
    assert_eq!(relidas, vec![criada]);
}

#[test]
fn comandos_podem_ser_chamados_por_json() {
    let foco = Foco::em_memoria().unwrap();

    let criar = serde_json::from_value(json!({"comando": "criar_tarefa", "titulo": "Via MCP"}));
    let resposta = foco.executar(criar.unwrap()).unwrap();
    let resposta = serde_json::to_value(resposta).unwrap();
    assert_eq!(resposta["tipo"], "tarefa_criada");
    assert_eq!(resposta["dados"]["titulo"], "Via MCP");

    let listar = serde_json::from_value(json!({"comando": "listar_tarefas"}));
    let resposta = foco.executar(listar.unwrap()).unwrap();
    let resposta = serde_json::to_value(resposta).unwrap();
    assert_eq!(resposta["tipo"], "tarefas");
    assert_eq!(resposta["dados"][0]["titulo"], "Via MCP");
}
