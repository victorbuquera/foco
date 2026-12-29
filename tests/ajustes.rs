use foco::comandos::{Ajustes, Comando, Foco, Resposta};
use serde_json::json;

fn ajustes(foco: &Foco, comando: Comando) -> Ajustes {
    match foco.executar(comando) {
        Ok(Resposta::Ajustes(ajustes)) => ajustes,
        outra => panic!("resposta inesperada: {outra:?}"),
    }
}

#[test]
fn iniciar_com_o_windows_nasce_desligado() {
    let foco = Foco::em_memoria().unwrap();
    assert!(!ajustes(&foco, Comando::ConsultarAjustes).iniciar_com_windows);
}

#[test]
fn resumo_no_obsidian_nasce_ligado_e_fica_como_o_usuario_deixou() {
    let foco = Foco::em_memoria().unwrap();
    assert!(ajustes(&foco, Comando::ConsultarAjustes).resumo_no_obsidian);
    assert!(!ajustes(&foco, Comando::DefinirResumoNoObsidian { ligado: false }).resumo_no_obsidian);
    assert!(!ajustes(&foco, Comando::ConsultarAjustes).resumo_no_obsidian);
    assert!(ajustes(&foco, Comando::DefinirResumoNoObsidian { ligado: true }).resumo_no_obsidian);
}

#[test]
fn iniciar_com_o_windows_fica_guardado_ate_desligar() {
    let pasta = std::env::temp_dir().join(format!("foco-teste-{}", uuid::Uuid::now_v7()));
    let caminho = pasta.join("foco.db");

    let mudado = ajustes(&Foco::abrir(&caminho).unwrap(), Comando::DefinirInicioComWindows { ligado: true });
    let reaberto = Foco::abrir(&caminho).unwrap();
    let relido = ajustes(&reaberto, Comando::ConsultarAjustes);
    ajustes(&reaberto, Comando::DefinirInicioComWindows { ligado: false });
    let desligado = ajustes(&reaberto, Comando::ConsultarAjustes);

    drop(reaberto);
    std::fs::remove_dir_all(&pasta).unwrap();
    assert_eq!([mudado, relido].map(|a| a.iniciar_com_windows), [true, true]);
    assert!(!desligado.iniciar_com_windows);
}

#[test]
fn ajustes_podem_ser_mudados_por_json() {
    let foco = Foco::em_memoria().unwrap();
    let comando = json!({"comando": "definir_inicio_com_windows", "ligado": true});
    let resposta = foco.executar(serde_json::from_value(comando).unwrap()).unwrap();
    assert_eq!(
        serde_json::to_value(resposta).unwrap(),
        json!({"tipo": "ajustes", "dados": {
            "iniciar_com_windows": true,
            "resumo_no_obsidian": true,
            "pasta_do_diario": null,
            "estilo_do_timer": "barrinha",
            "painel_aberto": true,
        }})
    );
}
