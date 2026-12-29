use std::cell::Cell;
use std::rc::Rc;

use foco::comandos::{Comando, Dia, Erro, Filtro, Foco, Repeticao, Resposta, Tarefa};
use serde_json::json;

const HORA: i64 = 60 * 60_000;
const DIA: i64 = 24 * HORA;
// Segunda-feira, 15/06/2026, 15:00 UTC: longe da meia-noite em qualquer fuso das Américas.
const INICIO: i64 = 1_781_535_600_000;

const TODO_DIA: &[u32] = &[0, 1, 2, 3, 4, 5, 6];

struct Cena {
    foco: Foco,
    hora: Rc<Cell<i64>>,
}

impl Cena {
    fn nova() -> Self {
        let hora = Rc::new(Cell::new(INICIO));
        let relogio = hora.clone();
        Self { foco: Foco::em_memoria_com_relogio(move || relogio.get()).unwrap(), hora }
    }

    fn passar(&self, ms: i64) {
        self.hora.set(self.hora.get() + ms);
    }

    fn executar(&self, comando: Comando) -> Resposta {
        self.foco.executar(comando).unwrap()
    }

    fn tarefa(&self, comando: Comando) -> Tarefa {
        match self.executar(comando) {
            Resposta::TarefaCriada(tarefa) | Resposta::TarefaAtualizada(tarefa) => tarefa,
            outra => panic!("resposta inesperada: {outra:?}"),
        }
    }

    fn criar(&self, titulo: &str) -> Tarefa {
        self.tarefa(Comando::CriarTarefa { titulo: titulo.into(), projeto_id: None, depois: false })
    }

    fn criar_sub(&self, pai: &Tarefa, titulo: &str) -> Tarefa {
        self.tarefa(Comando::CriarSubtarefa { tarefa_id: pai.id.clone(), titulo: titulo.into() })
    }

    fn repetir(&self, tarefa: &Tarefa, repeticao: Option<Repeticao>) -> Result<Resposta, Erro> {
        self.foco.executar(Comando::DefinirRepeticao { tarefa_id: tarefa.id.clone(), repeticao })
    }

    /// Uma tarefa que volta nesses dias da semana.
    fn que_volta(&self, titulo: &str, dias: &[u32]) -> Tarefa {
        let tarefa = self.criar(titulo);
        self.repetir(&tarefa, Some(Repeticao::DiasDaSemana(dias.into()))).unwrap();
        tarefa
    }

    fn concluir(&self, tarefa: &Tarefa) -> Tarefa {
        self.tarefa(Comando::ConcluirTarefa { id: tarefa.id.clone() })
    }

    fn listar(&self) -> Vec<Tarefa> {
        match self.executar(Comando::ListarTarefas(Filtro::default())) {
            Resposta::Tarefas(tarefas) => tarefas,
            outra => panic!("resposta inesperada: {outra:?}"),
        }
    }

    fn pendentes(&self) -> Vec<String> {
        let tarefas = self.listar().into_iter().filter(|tarefa| tarefa.concluida_em.is_none());
        tarefas.map(|tarefa| tarefa.titulo).collect()
    }

    fn concluidas_hoje(&self) -> u32 {
        match self.executar(Comando::ConsultarPainel) {
            Resposta::Painel(painel) => painel.concluidas_hoje,
            outra => panic!("resposta inesperada: {outra:?}"),
        }
    }

    /// A meia-noite local, tantos dias depois de hoje.
    fn meia_noite_em(&self, dias: i64) -> i64 {
        match self.executar(Comando::ConsultarDia) {
            Resposta::Dia(Dia { inicio, .. }) => inicio + dias * DIA,
            outra => panic!("resposta inesperada: {outra:?}"),
        }
    }
}

#[test]
fn tarefa_de_todo_dia_volta_na_virada_com_as_subtarefas() {
    let cena = Cena::nova();
    let backup = cena.que_volta("Backup dos cartões", TODO_DIA);
    cena.criar_sub(&backup, "Conferir as cópias");

    let concluida = cena.concluir(&backup);
    assert_eq!(concluida.concluida_em, Some(INICIO));
    assert_eq!(concluida.volta_em, Some(cena.meia_noite_em(1)));

    cena.hora.set(cena.meia_noite_em(1) - 1);
    assert!(cena.pendentes().is_empty());
    cena.passar(1);
    let voltou = &cena.listar()[0];
    assert_eq!((voltou.concluida_em, voltou.volta_em), (None, None));
    assert_eq!(voltou.subtarefas[0].concluida_em, None);
    assert_eq!(voltou.repeticao, Some(Repeticao::DiasDaSemana(TODO_DIA.into())));
}

#[test]
fn volta_so_no_proximo_dia_escolhido() {
    let cena = Cena::nova();
    let posts = cena.que_volta("Agendar posts", &[1, 4]);
    assert_eq!(cena.concluir(&posts).volta_em, Some(cena.meia_noite_em(3)), "de segunda para quinta");

    cena.passar(3 * DIA);
    assert_eq!(cena.pendentes(), ["Agendar posts"]);
    assert_eq!(cena.concluir(&posts).volta_em, Some(cena.meia_noite_em(4)), "de quinta para segunda");
}

#[test]
fn uma_vez_por_semana_volta_so_na_semana_seguinte() {
    let cena = Cena::nova();
    let revisao = cena.que_volta("Revisão da semana", &[1]);
    assert_eq!(cena.concluir(&revisao).volta_em, Some(cena.meia_noite_em(7)));
}

#[test]
fn dia_do_mes_que_nao_existe_cai_no_ultimo() {
    let cena = Cena::nova();
    let das = cena.criar("Pagar o DAS");
    cena.repetir(&das, Some(Repeticao::DiaDoMes(31))).unwrap();
    assert_eq!(cena.concluir(&das).volta_em, Some(cena.meia_noite_em(15)), "30 de junho");

    cena.passar(15 * DIA);
    assert_eq!(cena.pendentes(), ["Pagar o DAS"]);
    assert_eq!(cena.concluir(&das).volta_em, Some(cena.meia_noite_em(31)), "31 de julho");
}

#[test]
fn dia_do_mes_que_ja_passou_fica_para_o_mes_que_vem() {
    let cena = Cena::nova();
    let das = cena.criar("Pagar o DAS");
    cena.repetir(&das, Some(Repeticao::DiaDoMes(15))).unwrap();
    assert_eq!(cena.concluir(&das).volta_em, Some(cena.meia_noite_em(30)), "15 de julho");
}

#[test]
fn sem_concluir_continua_na_lista_e_nao_acumula() {
    let cena = Cena::nova();
    cena.que_volta("Backup dos cartões", TODO_DIA);
    cena.passar(5 * DIA);
    assert_eq!(cena.pendentes(), ["Backup dos cartões"]);
}

#[test]
fn cada_conclusao_conta_no_dia_dela() {
    let cena = Cena::nova();
    let backup = cena.que_volta("Backup dos cartões", TODO_DIA);
    cena.concluir(&backup);
    assert_eq!(cena.concluidas_hoje(), 1);

    cena.passar(DIA);
    assert_eq!(cena.concluidas_hoje(), 0);
    cena.passar(DIA);
    cena.concluir(&backup);
    assert_eq!(cena.concluidas_hoje(), 1);

    let Resposta::Resumo(resumo) = cena.executar(Comando::ConsultarResumo { dias: 4 }) else { unreachable!() };
    let por_dia: Vec<_> = resumo.dias.iter().map(|dia| dia.balanco.tarefas_concluidas).collect();
    assert_eq!(por_dia, [0, 1, 0, 1]);
}

#[test]
fn volta_para_o_mesmo_lugar_da_lista() {
    let cena = Cena::nova();
    cena.criar("Primeira");
    let backup = cena.que_volta("Backup dos cartões", TODO_DIA);
    cena.criar("Última");
    cena.concluir(&backup);
    assert_eq!(cena.pendentes(), ["Primeira", "Última"]);
    cena.passar(DIA);
    assert_eq!(cena.pendentes(), ["Primeira", "Backup dos cartões", "Última"]);
}

#[test]
fn reabrir_na_mao_desfaz_a_conclusao() {
    let cena = Cena::nova();
    let backup = cena.que_volta("Backup dos cartões", TODO_DIA);
    let copias = cena.criar_sub(&backup, "Conferir as cópias");
    for reabrir in [
        Comando::ReabrirTarefa { id: backup.id.clone() },
        Comando::ReabrirTarefa { id: copias.id },
        Comando::CriarSubtarefa { tarefa_id: backup.id.clone(), titulo: "Guardar os cartões".into() },
    ] {
        cena.concluir(&backup);
        cena.executar(reabrir);
        let tarefa = &cena.listar()[0];
        assert_eq!((tarefa.concluida_em, tarefa.volta_em), (None, None));
        assert_eq!(cena.concluidas_hoje(), 0);
    }
    cena.passar(DIA);
    let Resposta::Resumo(resumo) = cena.executar(Comando::ConsultarResumo { dias: 2 }) else { unreachable!() };
    assert_eq!(resumo.total.tarefas_concluidas, 0);
}

#[test]
fn mudar_a_repeticao_de_uma_tarefa_concluida_muda_quando_ela_volta() {
    let cena = Cena::nova();
    let backup = cena.criar("Backup dos cartões");
    assert_eq!(cena.concluir(&backup).volta_em, None);

    cena.repetir(&backup, Some(Repeticao::DiasDaSemana(vec![3]))).unwrap();
    assert_eq!(cena.listar()[0].volta_em, Some(cena.meia_noite_em(2)));
    cena.repetir(&backup, None).unwrap();
    assert_eq!((cena.listar()[0].volta_em, cena.listar()[0].repeticao.clone()), (None, None));
    cena.passar(7 * DIA);
    assert!(cena.pendentes().is_empty());
}

#[test]
fn dias_repetidos_ou_fora_de_ordem_sao_arrumados() {
    let cena = Cena::nova();
    let posts = cena.que_volta("Agendar posts", &[5, 1, 5]);
    assert_eq!(cena.listar()[0].repeticao, Some(Repeticao::DiasDaSemana(vec![1, 5])));
    cena.repetir(&posts, Some(Repeticao::DiaDoMes(10))).unwrap();
    assert_eq!(cena.listar()[0].repeticao, Some(Repeticao::DiaDoMes(10)));
}

#[test]
fn recusa_repeticao_que_nao_da_para_cumprir() {
    let cena = Cena::nova();
    let backup = cena.criar("Backup dos cartões");
    let copias = cena.criar_sub(&backup, "Conferir as cópias");
    for repeticao in [
        Repeticao::DiasDaSemana(vec![]),
        Repeticao::DiasDaSemana(vec![1, 7]),
        Repeticao::DiaDoMes(0),
        Repeticao::DiaDoMes(32),
    ] {
        assert!(matches!(cena.repetir(&backup, Some(repeticao)), Err(Erro::RepeticaoInvalida)));
    }
    let na_subtarefa = cena.repetir(&copias, Some(Repeticao::DiaDoMes(1)));
    assert!(matches!(na_subtarefa, Err(Erro::SubtarefaAcompanha)));
    assert_eq!(cena.listar()[0].repeticao, None);
}

#[test]
fn excluir_a_tarefa_apaga_tambem_as_conclusoes_antigas() {
    let cena = Cena::nova();
    let backup = cena.que_volta("Backup dos cartões", TODO_DIA);
    cena.concluir(&backup);
    cena.passar(DIA);
    cena.executar(Comando::ExcluirTarefa { id: backup.id });
    let Resposta::Resumo(resumo) = cena.executar(Comando::ConsultarResumo { dias: 2 }) else { unreachable!() };
    assert_eq!(resumo.total.tarefas_concluidas, 0);
}

#[test]
fn repeticao_funciona_por_json() {
    let cena = Cena::nova();
    let id = cena.criar("Backup dos cartões").id;
    for repeticao in [json!({"dias_da_semana": [1, 2, 3, 4, 5]}), json!({"dia_do_mes": 28}), json!(null)] {
        let comando = json!({"comando": "definir_repeticao", "tarefa_id": id, "repeticao": repeticao});
        let resposta = cena.executar(serde_json::from_value(comando).unwrap());
        assert_eq!(serde_json::to_value(resposta).unwrap()["dados"]["repeticao"], repeticao);
    }
}
