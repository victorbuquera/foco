use std::cell::Cell;
use std::rc::Rc;

use foco::comandos::{Atividade, Categoria, Comando, Dia, Erro, Foco, Painel, Regra, Resposta, TipoSessao, Uso};

const SEGUNDO: i64 = 1_000;
const MINUTO: i64 = 60 * SEGUNDO;
const HORA: i64 = 60 * MINUTO;
const LEITURA: i64 = 3 * SEGUNDO;
// 15/06/2026 15:00 UTC: longe da meia-noite em qualquer fuso das Américas.
const INICIO: i64 = 1_781_535_600_000;

type Janela = (&'static str, &'static str);
const PHOTOSHOP: Janela = ("Adobe Photoshop 2026", "album-ana.psd @ 50% (RGB/8)");
const YOUTUBE: Janela = ("Brave Browser", "(3) Making of - YouTube - Brave");
const DESCONHECIDO: Janela = ("SketchUp", "estudio.skp");

struct Cena {
    foco: Foco,
    hora: Rc<Cell<i64>>,
}

impl Cena {
    fn desligada() -> Self {
        let hora = Rc::new(Cell::new(INICIO));
        let relogio = hora.clone();
        Self { foco: Foco::em_memoria_com_relogio(move || relogio.get()).unwrap(), hora }
    }

    fn nova() -> Self {
        let cena = Self::desligada();
        cena.executar(Comando::IniciarRastreio);
        cena
    }

    fn passar(&self, ms: i64) {
        self.hora.set(self.hora.get() + ms);
    }

    fn executar(&self, comando: Comando) -> Resposta {
        self.foco.executar(comando).unwrap()
    }

    fn registrar(&self, (programa, titulo): Janela, parado_ms: i64) -> Option<Atividade> {
        let comando = Comando::RegistrarJanela { programa: programa.into(), titulo: titulo.into(), parado_ms };
        match self.executar(comando) {
            Resposta::Atividade(atividade) => atividade,
            outra => panic!("resposta inesperada: {outra:?}"),
        }
    }

    /// Mantém a janela na frente pelo tempo dado, lendo no ritmo do app.
    fn ver(&self, janela: Janela, duracao: i64) {
        self.registrar(janela, 0);
        for _ in 0..duracao / LEITURA {
            self.passar(LEITURA);
            self.registrar(janela, 0);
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

    fn classificar(&self, nome: &str, categoria: Categoria) -> Vec<Regra> {
        match self.executar(Comando::DefinirCategoria { nome: nome.into(), categoria }) {
            Resposta::Categorias(regras) => regras,
            outra => panic!("resposta inesperada: {outra:?}"),
        }
    }

    fn tarefa(&self) -> String {
        match self.executar(Comando::CriarTarefa { titulo: "Editar álbum".into(), projeto_id: None, depois: false }) {
            Resposta::TarefaCriada(tarefa) => tarefa.id,
            outra => panic!("resposta inesperada: {outra:?}"),
        }
    }
}

fn resumo(dia: &Dia) -> Vec<(&str, Categoria, i64)> {
    dia.trechos.iter().map(|t| (t.nome.as_str(), t.categoria, t.encerrado_em - t.iniciado_em)).collect()
}

#[test]
fn o_dia_diz_a_data_e_o_dia_da_semana() {
    let dia = Cena::desligada().dia();
    assert_eq!((dia.data.as_str(), dia.dia_da_semana), ("2026-06-15", 1));
}

#[test]
fn so_registra_depois_de_iniciar() {
    let cena = Cena::desligada();
    assert!(!cena.dia().rastreando);
    assert_eq!(cena.registrar(PHOTOSHOP, 0), None);

    assert_eq!(cena.executar(Comando::IniciarRastreio), Resposta::Rastreio { ativo: true });
    assert!(cena.dia().rastreando);
    assert_eq!(cena.registrar(PHOTOSHOP, 0).unwrap().nome, "Photoshop");
}

#[test]
fn linha_do_tempo_separa_trabalho_de_distracao() {
    let cena = Cena::nova();
    cena.ver(PHOTOSHOP, 9 * MINUTO);
    cena.ver(YOUTUBE, 3 * MINUTO);

    let dia = cena.dia();
    assert_eq!(
        resumo(&dia),
        [("Photoshop", Categoria::Trabalho, 9 * MINUTO), ("YouTube", Categoria::Distracao, 3 * MINUTO)]
    );
    assert_eq!(dia.trechos[0].iniciado_em, INICIO);
    assert_eq!((dia.foco_ms, dia.distracao_ms, dia.neutro_ms), (9 * MINUTO, 3 * MINUTO, 0));
    assert_eq!(dia.nota, Some(75));
}

#[test]
fn sem_nada_registrado_nao_ha_nota() {
    assert_eq!(Cena::nova().dia().nota, None);
}

#[test]
fn trocar_de_arquivo_no_mesmo_app_nao_quebra_o_trecho() {
    let cena = Cena::nova();
    cena.ver(PHOTOSHOP, MINUTO);
    cena.ver((PHOTOSHOP.0, "album-bia.psd @ 100% (RGB/8)"), MINUTO);
    assert_eq!(resumo(&cena.dia()), [("Photoshop", Categoria::Trabalho, 2 * MINUTO)]);
}

#[test]
fn pausado_nao_registra_nem_conta_o_intervalo() {
    let cena = Cena::nova();
    cena.ver(PHOTOSHOP, 6 * MINUTO);
    assert_eq!(cena.executar(Comando::PausarRastreio), Resposta::Rastreio { ativo: false });
    cena.ver(YOUTUBE, 10 * MINUTO);
    assert_eq!(resumo(&cena.dia()), [("Photoshop", Categoria::Trabalho, 6 * MINUTO)]);

    cena.executar(Comando::IniciarRastreio);
    cena.ver(PHOTOSHOP, MINUTO);
    assert_eq!(cena.dia().foco_ms, 7 * MINUTO);
}

#[test]
fn app_ignorado_nao_entra() {
    let cena = Cena::nova();
    assert_eq!(cena.registrar(("Bitwarden", "Cofre"), 0), None);

    cena.classificar("SketchUp", Categoria::Ignorado);
    cena.ver(DESCONHECIDO, MINUTO);
    assert_eq!(cena.dia().trechos, []);
}

#[test]
fn site_ignorado_nao_entra() {
    let cena = Cena::nova();
    assert_eq!(cena.registrar(("Brave Browser", "Extrato | Nubank - Brave"), 0), None);
}

#[test]
fn passar_a_ignorar_apaga_o_que_ja_estava_registrado() {
    let cena = Cena::nova();
    cena.ver(DESCONHECIDO, MINUTO);
    cena.passar(24 * HORA);
    cena.ver(DESCONHECIDO, MINUTO);
    cena.ver(PHOTOSHOP, MINUTO);

    cena.classificar("SketchUp", Categoria::Ignorado);
    assert_eq!(resumo(&cena.dia()), [("Photoshop", Categoria::Trabalho, MINUTO)]);
    cena.passar(-24 * HORA);
    assert!(!resumo(&cena.dia()).iter().any(|(nome, ..)| *nome == "SketchUp"));
}

#[test]
fn janela_anonima_nao_entra_mesmo_que_chegue_ao_comando() {
    let cena = Cena::nova();
    for titulo in [
        "Presente — [InPrivate] — Microsoft\u{200b} Edge",
        "Presente - Brave (Privado)",
        "Presente - Google Chrome (Modo anônimo)",
        "Presente — Navegação privativa do Mozilla Firefox",
        "Presente — Mozilla Firefox Private Browsing",
    ] {
        assert_eq!(cena.registrar(("Brave Browser", titulo), 0), None, "{titulo}");
    }
    assert_eq!(cena.dia().trechos, []);
}

#[test]
fn sem_categoria_aparece_mas_nao_muda_a_nota() {
    let cena = Cena::nova();
    cena.ver(PHOTOSHOP, MINUTO);
    cena.ver(DESCONHECIDO, 5 * MINUTO);
    let dia = cena.dia();
    assert_eq!(resumo(&dia)[1], ("SketchUp", Categoria::Neutro, 5 * MINUTO));
    assert_eq!((dia.nota, dia.neutro_ms), (Some(100), 5 * MINUTO));
}

#[test]
fn mudar_a_categoria_vale_para_o_dia_todo_mas_nao_para_ontem() {
    let cena = Cena::nova();
    cena.ver(DESCONHECIDO, MINUTO);
    cena.passar(24 * HORA);
    cena.ver(DESCONHECIDO, 2 * MINUTO);

    cena.classificar("sketchup", Categoria::Trabalho);
    assert_eq!((cena.dia().foco_ms, cena.dia().neutro_ms), (2 * MINUTO, 0));
    cena.passar(-24 * HORA);
    // O relógio voltou: a consulta de "hoje" passa a incluir os dois dias.
    assert_eq!((cena.dia().foco_ms, cena.dia().neutro_ms), (2 * MINUTO, MINUTO));
}

#[test]
fn usos_somam_o_dia_do_maior_para_o_menor() {
    let cena = Cena::nova();
    cena.ver(YOUTUBE, 2 * MINUTO);
    cena.ver(PHOTOSHOP, 5 * MINUTO);
    cena.ver(YOUTUBE, MINUTO);
    let uso = |nome: &str, categoria, minutos| Uso { nome: nome.into(), categoria, total_ms: minutos * MINUTO };
    assert_eq!(
        cena.dia().usos,
        [uso("Photoshop", Categoria::Trabalho, 5), uso("YouTube", Categoria::Distracao, 3)]
    );
}

#[test]
fn longe_do_computador_para_de_contar() {
    let cena = Cena::nova();
    assert!(cena.registrar(PHOTOSHOP, 5 * MINUTO - 1).is_some());
    assert_eq!(cena.registrar(PHOTOSHOP, 5 * MINUTO), None);
}

#[test]
fn assistir_video_sem_mexer_no_mouse_continua_contando() {
    let cena = Cena::nova();
    assert!(cena.registrar(YOUTUBE, 20 * MINUTO).is_some());
    assert_eq!(cena.registrar(YOUTUBE, 30 * MINUTO), None);
}

#[test]
fn computador_suspenso_nao_vira_trabalho() {
    let cena = Cena::nova();
    cena.ver(PHOTOSHOP, MINUTO);
    cena.passar(2 * HORA);
    cena.ver(PHOTOSHOP, MINUTO);
    assert_eq!(cena.dia().foco_ms, 2 * MINUTO);
    assert_eq!(cena.dia().trechos.len(), 2);
}

#[test]
fn cada_dia_comeca_do_zero() {
    let cena = Cena::nova();
    cena.ver(YOUTUBE, MINUTO);
    cena.passar(24 * HORA);
    assert_eq!((cena.dia().trechos, cena.dia().nota), (vec![], None));
}

#[test]
fn rastreio_nao_atrapalha_as_sessoes_manuais() {
    let cena = Cena::nova();
    let tarefa_id = cena.tarefa();
    cena.ver(PHOTOSHOP, MINUTO);
    assert_eq!((cena.painel().atual, cena.painel().ultima), (None, None));

    cena.executar(Comando::IniciarPomodoro { tarefa_id });
    cena.ver(PHOTOSHOP, MINUTO);
    assert_eq!(cena.painel().atual.unwrap().tipo, TipoSessao::Pomodoro);
}

#[test]
fn trabalho_durante_o_pomodoro_nao_conta_em_dobro() {
    let cena = Cena::nova();
    let tarefa_id = cena.tarefa();
    cena.ver(PHOTOSHOP, 10 * MINUTO);
    cena.executar(Comando::IniciarPomodoro { tarefa_id });
    cena.ver(PHOTOSHOP, 25 * MINUTO);
    cena.ver(PHOTOSHOP, 5 * MINUTO);

    assert_eq!(cena.painel().foco_hoje_ms, 40 * MINUTO);
    assert_eq!(cena.dia().foco_ms, 40 * MINUTO);
}

#[test]
fn distracao_no_pomodoro_desconta_das_horas_focadas() {
    let cena = Cena::nova();
    let tarefa_id = cena.tarefa();
    cena.executar(Comando::IniciarPomodoro { tarefa_id });
    cena.ver(PHOTOSHOP, 15 * MINUTO);
    cena.ver(YOUTUBE, 5 * MINUTO);

    let dia = cena.dia();
    assert_eq!((dia.foco_ms, dia.distracao_ms, dia.nota), (15 * MINUTO, 5 * MINUTO, Some(75)));
    assert_eq!(cena.painel().foco_hoje_ms, 15 * MINUTO);
}

#[test]
fn app_sem_categoria_no_pomodoro_conta_como_foco() {
    let cena = Cena::nova();
    let tarefa_id = cena.tarefa();
    cena.executar(Comando::IniciarPomodoro { tarefa_id });
    cena.ver(DESCONHECIDO, 10 * MINUTO);

    let dia = cena.dia();
    assert_eq!(resumo(&dia), [("SketchUp", Categoria::Trabalho, 10 * MINUTO)]);
    assert_eq!((dia.foco_ms, dia.neutro_ms), (10 * MINUTO, 0));
    assert_eq!(dia.usos[0].categoria, Categoria::Neutro);
}

#[test]
fn com_o_pomodoro_pausado_o_rastreio_segue_por_conta_propria() {
    let cena = Cena::nova();
    let tarefa_id = cena.tarefa();
    cena.executar(Comando::IniciarPomodoro { tarefa_id });
    cena.ver(PHOTOSHOP, 5 * MINUTO);
    cena.executar(Comando::PausarSessao);
    cena.ver(YOUTUBE, 5 * MINUTO);
    let dia = cena.dia();
    assert_eq!((dia.foco_ms, dia.distracao_ms), (5 * MINUTO, 5 * MINUTO));
}

#[test]
fn descanso_nao_e_vigiado() {
    let cena = Cena::nova();
    cena.executar(Comando::IniciarDescanso);
    cena.ver(YOUTUBE, 4 * MINUTO);
    assert_eq!((cena.dia().trechos, cena.dia().nota), (vec![], None));
}

#[test]
fn lista_de_categorias_ja_vem_pronta_e_e_editavel() {
    let cena = Cena::desligada();
    let Resposta::Categorias(prontas) = cena.executar(Comando::ListarCategorias) else { panic!() };
    let categoria = |regras: &[Regra], nome: &str| regras.iter().find(|r| r.nome == nome).map(|r| r.categoria);
    assert_eq!(categoria(&prontas, "Lightroom"), Some(Categoria::Trabalho));
    assert_eq!(categoria(&prontas, "YouTube"), Some(Categoria::Distracao));
    assert_eq!(categoria(&prontas, "Bitwarden"), Some(Categoria::Ignorado));

    let regras = cena.classificar(" youtube ", Categoria::Trabalho);
    assert_eq!(regras.len(), prontas.len(), "mudar não duplica");
    assert_eq!(categoria(&regras, "YouTube"), Some(Categoria::Trabalho));

    let remover = Comando::RemoverCategoria { nome: "YouTube".into() };
    let Resposta::Categorias(regras) = cena.executar(remover.clone()) else { panic!() };
    assert_eq!(categoria(&regras, "YouTube"), None);
    assert!(matches!(cena.foco.executar(remover), Err(Erro::CategoriaNaoEncontrada)));
    let vazia = Comando::DefinirCategoria { nome: "  ".into(), categoria: Categoria::Trabalho };
    assert!(matches!(cena.foco.executar(vazia), Err(Erro::NomeVazio)));
}

#[test]
fn categoria_atual_e_a_que_o_nome_teria_se_aparecesse_agora() {
    let cena = Cena::nova();
    let atual = |nome: &str| match cena.executar(Comando::ConsultarCategoria { nome: nome.into() }) {
        Resposta::Categoria(categoria) => categoria,
        outra => panic!("resposta inesperada: {outra:?}"),
    };
    cena.ver(("Brave Browser", "Como vender mais - Blog de Teste - Brave"), MINUTO);
    cena.ver(DESCONHECIDO, MINUTO);
    cena.passar(3 * 24 * 60 * MINUTO);
    assert_eq!(atual("Blog de Teste"), Categoria::Neutro);
    cena.classificar("Brave Browser", Categoria::Trabalho);
    assert_eq!(atual("Blog de Teste"), Categoria::Trabalho, "sem regra própria, segue a do navegador");
    cena.classificar("Blog de Teste", Categoria::Distracao);
    assert_eq!(atual("blog de teste"), Categoria::Distracao);
    assert_eq!((atual("SketchUp"), atual("Nunca visto")), (Categoria::Neutro, Categoria::Neutro));
}

#[test]
fn rastreio_continua_ligado_ao_reabrir_o_app() {
    let pasta = std::env::temp_dir().join(format!("foco-teste-{}", std::process::id()));
    let banco = pasta.join("foco.db");
    Foco::abrir(&banco).unwrap().executar(Comando::IniciarRastreio).unwrap();
    let resposta = Foco::abrir(&banco).unwrap().executar(Comando::ConsultarDia).unwrap();
    std::fs::remove_dir_all(&pasta).unwrap();
    assert!(matches!(resposta, Resposta::Dia(dia) if dia.rastreando));
}

#[test]
fn comandos_do_rastreio_chegam_em_json() {
    let ler = |json: &str| serde_json::from_str::<Comando>(json).unwrap();
    assert_eq!(ler(r#"{"comando":"iniciar_rastreio"}"#), Comando::IniciarRastreio);
    assert_eq!(ler(r#"{"comando":"pausar_rastreio"}"#), Comando::PausarRastreio);
    assert_eq!(ler(r#"{"comando":"consultar_dia"}"#), Comando::ConsultarDia);
    assert_eq!(
        ler(r#"{"comando":"definir_categoria","nome":"Canva","categoria":"trabalho"}"#),
        Comando::DefinirCategoria { nome: "Canva".into(), categoria: Categoria::Trabalho }
    );
    let resposta = Resposta::Rastreio { ativo: true };
    assert_eq!(
        serde_json::to_string(&resposta).unwrap(),
        r#"{"tipo":"rastreio","dados":{"ativo":true}}"#
    );
}
