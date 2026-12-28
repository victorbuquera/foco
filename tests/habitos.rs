use std::cell::Cell;
use std::rc::Rc;

use foco::comandos::{Comando, Erro, Foco, Habito, Resposta};
use serde_json::json;

const DIA: i64 = 24 * 60 * 60_000;
// Segunda-feira, 15/06/2026, 15:00 UTC: longe da meia-noite em qualquer fuso das Américas.
const INICIO: i64 = 1_781_535_600_000;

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

    fn passar_dias(&self, dias: i64) {
        self.hora.set(self.hora.get() + dias * DIA);
    }

    fn habito(&self, comando: Comando) -> Habito {
        match self.foco.executar(comando).unwrap() {
            Resposta::Habito(habito) => habito,
            outra => panic!("resposta inesperada: {outra:?}"),
        }
    }

    fn criar(&self, nome: &str) -> String {
        self.habito(Comando::CriarHabito { nome: nome.into() }).id
    }

    fn marcar(&self, id: &str, feito: bool) -> Habito {
        self.habito(Comando::MarcarHabito { id: id.into(), feito, data: None })
    }

    fn marcar_em(&self, id: &str, data: &str, feito: bool) -> Result<Resposta, Erro> {
        self.foco.executar(Comando::MarcarHabito { id: id.into(), feito, data: Some(data.into()) })
    }

    fn listar(&self) -> Vec<Habito> {
        match self.foco.executar(Comando::ListarHabitos).unwrap() {
            Resposta::Habitos(habitos) => habitos,
            outra => panic!("resposta inesperada: {outra:?}"),
        }
    }

    /// Sequência atual e recorde.
    fn dias_seguidos(&self) -> (u32, u32) {
        let habito = self.listar().remove(0);
        (habito.sequencia, habito.recorde)
    }
}

#[test]
fn habito_novo_comeca_do_zero() {
    let cena = Cena::nova();
    let treinar = cena.habito(Comando::CriarHabito { nome: " Treinar ".into() });
    assert_eq!((treinar.nome.as_str(), treinar.feito_hoje), ("Treinar", false));
    assert_eq!((treinar.sequencia, treinar.recorde), (0, 0));

    let dias: Vec<_> = treinar.ultimos_dias.iter().map(|dia| (dia.data.as_str(), dia.dia_da_semana)).collect();
    assert_eq!((dias.len(), dias[0], dias[6]), (7, ("2026-06-09", 2), ("2026-06-15", 1)));
    assert!(treinar.ultimos_dias.iter().all(|dia| !dia.feito));
    assert_eq!(cena.listar(), [treinar]);
}

#[test]
fn sequencia_cresce_e_hoje_nao_a_quebra_antes_de_acabar() {
    let cena = Cena::nova();
    let id = cena.criar("Treinar");
    assert_eq!(cena.marcar(&id, true).sequencia, 1);
    cena.passar_dias(1);
    assert_eq!(cena.dias_seguidos(), (1, 1), "hoje ainda dá tempo");
    let habito = cena.marcar(&id, true);
    assert_eq!((habito.sequencia, habito.feito_hoje), (2, true));
    let feitos: Vec<_> = habito.ultimos_dias.iter().map(|dia| dia.feito).collect();
    assert_eq!(feitos, [false, false, false, false, false, true, true]);

    cena.passar_dias(2);
    assert_eq!(cena.dias_seguidos(), (0, 2), "ontem ficou sem fazer");
}

#[test]
fn sequencia_nova_nao_apaga_o_recorde() {
    let cena = Cena::nova();
    let id = cena.criar("Treinar");
    for _ in 0..3 {
        cena.marcar(&id, true);
        cena.passar_dias(1);
    }
    cena.passar_dias(1);
    cena.marcar(&id, true);
    assert_eq!(cena.dias_seguidos(), (1, 3));
}

#[test]
fn marcar_o_dia_esquecido_emenda_a_sequencia() {
    let cena = Cena::nova();
    let id = cena.criar("Treinar");
    cena.marcar(&id, true);
    cena.passar_dias(2);
    cena.marcar(&id, true);
    assert_eq!(cena.dias_seguidos(), (1, 1));

    cena.marcar_em(&id, "2026-06-16", true).unwrap();
    assert_eq!(cena.dias_seguidos(), (3, 3));
    cena.marcar_em(&id, "2026-06-16", false).unwrap();
    assert_eq!(cena.dias_seguidos(), (1, 1));
}

#[test]
fn sequencia_atravessa_o_mes_e_o_ano() {
    let cena = Cena::nova();
    let id = cena.criar("Treinar");
    for data in ["2025-12-30", "2025-12-31", "2026-01-01", "2026-02-28", "2026-03-01"] {
        cena.marcar_em(&id, data, true).unwrap();
    }
    assert_eq!(cena.dias_seguidos(), (0, 3));
}

#[test]
fn marcar_duas_vezes_conta_uma_e_desmarcar_desfaz() {
    let cena = Cena::nova();
    let id = cena.criar("Treinar");
    cena.marcar(&id, true);
    assert_eq!(cena.marcar(&id, true).sequencia, 1);
    let desmarcado = cena.marcar(&id, false);
    assert_eq!((desmarcado.feito_hoje, desmarcado.sequencia, desmarcado.recorde), (false, 0, 0));
    assert!(!cena.marcar(&id, false).feito_hoje);
}

#[test]
fn recusa_dia_que_ainda_nao_chegou_ou_nao_existe() {
    let cena = Cena::nova();
    let id = cena.criar("Treinar");
    for data in ["2026-06-16", "2026-02-30", "15/06/2026", "now", "2026-6-1", ""] {
        assert!(matches!(cena.marcar_em(&id, data, true), Err(Erro::DataInvalida)), "{data}");
    }
    assert_eq!(cena.dias_seguidos(), (0, 0));
}

#[test]
fn relogio_que_volta_um_dia_nao_atrapalha() {
    let cena = Cena::nova();
    let id = cena.criar("Treinar");
    cena.marcar(&id, true);
    cena.passar_dias(-1);
    assert!(!cena.listar()[0].feito_hoje);
    assert_eq!(cena.marcar(&id, true).sequencia, 2);
}

#[test]
fn lista_na_ordem_de_criacao_e_cada_um_tem_a_propria_sequencia() {
    let cena = Cena::nova();
    let treinar = cena.criar("Treinar");
    cena.criar("Ler");
    cena.marcar(&treinar, true);
    let habitos = cena.listar();
    let resumo: Vec<_> = habitos.iter().map(|habito| (habito.nome.as_str(), habito.sequencia)).collect();
    assert_eq!(resumo, [("Treinar", 1), ("Ler", 0)]);
}

#[test]
fn renomear_mantem_a_sequencia_e_excluir_apaga_so_ele() {
    let cena = Cena::nova();
    let (treinar, ler) = (cena.criar("Treinar"), cena.criar("Ler"));
    cena.marcar(&treinar, true);
    let renomeado = cena.habito(Comando::RenomearHabito { id: treinar.clone(), nome: " Treinar pernas ".into() });
    assert_eq!((renomeado.nome.as_str(), renomeado.sequencia), ("Treinar pernas", 1));

    let resposta = cena.foco.executar(Comando::ExcluirHabito { id: treinar.clone() }).unwrap();
    assert_eq!(resposta, Resposta::HabitoExcluido { id: treinar });
    assert_eq!(cena.listar().iter().map(|habito| &habito.id).collect::<Vec<_>>(), [&ler]);
}

#[test]
fn recusa_nome_vazio_repetido_e_habito_que_nao_existe() {
    let cena = Cena::nova();
    let (treinar, id) = (cena.criar("Meditação"), || "nao-existe".to_owned());
    let criar = |nome: &str| cena.foco.executar(Comando::CriarHabito { nome: nome.into() });
    assert!(matches!(criar(" "), Err(Erro::NomeVazio)));
    assert!(matches!(criar("meditacao"), Err(Erro::NomeRepetido)));
    let igual = Comando::RenomearHabito { id: treinar, nome: "meditação".into() };
    assert_eq!(cena.habito(igual).nome, "meditação");

    for comando in [
        Comando::MarcarHabito { id: id(), feito: true, data: None },
        Comando::RenomearHabito { id: id(), nome: "X".into() },
        Comando::ExcluirHabito { id: id() },
    ] {
        assert!(matches!(cena.foco.executar(comando), Err(Erro::HabitoNaoEncontrado)));
    }
}

#[test]
fn habitos_funcionam_por_json() {
    let cena = Cena::nova();
    let executar = |comando: serde_json::Value| {
        let resposta = cena.foco.executar(serde_json::from_value(comando).unwrap()).unwrap();
        serde_json::to_value(resposta).unwrap()
    };
    let id = &executar(json!({"comando": "criar_habito", "nome": "Treinar"}))["dados"]["id"];
    executar(json!({"comando": "marcar_habito", "id": id, "feito": true, "data": "2026-06-14"}));
    let marcado = executar(json!({"comando": "marcar_habito", "id": id, "feito": true}));
    assert_eq!((&marcado["tipo"], &marcado["dados"]["sequencia"]), (&json!("habito"), &json!(2)));
    assert_eq!(
        marcado["dados"]["ultimos_dias"][6],
        json!({"data": "2026-06-15", "dia_da_semana": 1, "feito": true})
    );
    executar(json!({"comando": "renomear_habito", "id": id, "nome": "Correr"}));
    assert_eq!(executar(json!({"comando": "listar_habitos"}))["dados"][0]["nome"], "Correr");
    executar(json!({"comando": "excluir_habito", "id": id}));
}
