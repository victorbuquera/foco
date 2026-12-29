use std::cell::Cell;
use std::path::PathBuf;
use std::rc::Rc;

use foco::comandos::{Ajustes, Comando, Dia, Erro, Foco, Repeticao, Resposta};
use serde_json::json;

const MINUTO: i64 = 60_000;
const DIA: i64 = 24 * 60 * MINUTO;
const LEITURA: i64 = 3_000;
// 15/06/2026 15:00 UTC: longe da meia-noite em qualquer fuso das Américas.
const INICIO: i64 = 1_781_535_600_000;

type Janela = (&'static str, &'static str);
const PHOTOSHOP: Janela = ("Adobe Photoshop 2026", "album-ana.psd @ 50% (RGB/8)");
const YOUTUBE: Janela = ("Brave Browser", "(3) Making of - YouTube - Brave");
const WHATSAPP: Janela = ("WhatsApp", "WhatsApp");

/// Um cofre só do teste, apagado no fim.
struct Cofre(PathBuf);

impl Cofre {
    fn novo() -> Self {
        let cofre = Self(std::env::temp_dir().join(format!("foco-cofre-{}", uuid::Uuid::now_v7())));
        std::fs::create_dir_all(cofre.0.join("Diário")).unwrap();
        cofre
    }

    fn nota(&self, data: &str) -> PathBuf {
        self.0.join("Diário").join(format!("{data}.md"))
    }

    fn ler(&self, data: &str) -> String {
        std::fs::read_to_string(self.nota(data)).unwrap()
    }

    fn escrever(&self, data: &str, texto: &str) {
        std::fs::write(self.nota(data), texto).unwrap();
    }

    fn notas(&self) -> Vec<String> {
        let nome = |nota: std::io::Result<std::fs::DirEntry>| nota.unwrap().file_name().into_string().unwrap();
        let mut notas: Vec<_> = std::fs::read_dir(self.0.join("Diário")).unwrap().map(nome).collect();
        notas.sort();
        notas
    }
}

impl Drop for Cofre {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

struct Cena {
    foco: Foco,
    hora: Rc<Cell<i64>>,
}

impl Cena {
    fn com(cofre: &Cofre) -> Self {
        let hora = Rc::new(Cell::new(INICIO));
        let relogio = hora.clone();
        let foco = Foco::em_memoria_com_relogio(move || relogio.get()).unwrap().com_cofre(&cofre.0);
        let cena = Self { foco, hora };
        cena.executar(Comando::IniciarRastreio);
        cena
    }

    fn passar(&self, ms: i64) {
        self.hora.set(self.hora.get() + ms);
    }

    fn executar(&self, comando: Comando) -> Resposta {
        self.foco.executar(comando).unwrap()
    }

    fn gravar(&self) -> Vec<String> {
        match self.executar(Comando::GravarResumos) {
            Resposta::ResumosGravados { dias } => dias,
            outra => panic!("resposta inesperada: {outra:?}"),
        }
    }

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
        match self.executar(Comando::CriarTarefa { titulo: titulo.into(), projeto_id: None, depois: false }) {
            Resposta::TarefaCriada(tarefa) => tarefa.id,
            outra => panic!("resposta inesperada: {outra:?}"),
        }
    }

    fn focar(&self, tarefa_id: &str, duracao: i64) {
        self.executar(Comando::IniciarCronometro { tarefa_id: tarefa_id.into() });
        self.passar(duracao);
        self.executar(Comando::EncerrarSessao);
    }

    /// Um hábito já feito hoje.
    fn habito_feito(&self, nome: &str) {
        let Resposta::Habito(habito) = self.executar(Comando::CriarHabito { nome: nome.into() }) else {
            unreachable!()
        };
        self.executar(Comando::MarcarHabito { id: habito.id, feito: true, data: None });
    }

    fn concluir(&self, id: &str) {
        self.executar(Comando::ConcluirTarefa { id: id.into() });
    }

    /// O horário local de agora, que muda com o fuso de quem roda o teste.
    fn horario(&self) -> String {
        let Resposta::Dia(Dia { inicio, .. }) = self.executar(Comando::ConsultarDia) else { unreachable!() };
        let minutos = (self.hora.get() - inicio) / MINUTO;
        format!("{}:{:02}", minutos / 60, minutos % 60)
    }
}

#[test]
fn grava_o_resumo_do_dia_que_terminou() {
    let cofre = Cofre::novo();
    let cena = Cena::com(&cofre);
    let (album, orcamentos) = (cena.tarefa("Álbum da Ana"), cena.tarefa("Responder orçamentos"));
    let cartao = cena.tarefa("Comprar cartão SD");
    let de = cena.horario();
    cena.executar(Comando::IniciarPomodoro { tarefa_id: album });
    cena.passar(25 * MINUTO);
    cena.focar(&orcamentos, 35 * MINUTO);
    cena.concluir(&orcamentos);
    cena.concluir(&cartao);
    cena.ver(PHOTOSHOP, 60 * MINUTO);
    let ate = cena.horario();
    cena.ver(YOUTUBE, 30 * MINUTO);
    cena.ver(WHATSAPP, 10 * MINUTO);

    cena.passar(DIA);
    assert_eq!(cena.gravar(), ["2026-06-15"]);
    assert_eq!(
        cofre.ler("2026-06-15"),
        format!(
            "# 2026-06-15

## Resumo do Foco

- **Foco:** 2h, com 1 pomodoro
- **Nota de foco:** 80 de 100, com 30min de distração
- **Melhor trecho:** {de} a {ate}, com 2h de foco

### Tarefas concluídas

- Responder orçamentos (35min de foco)
- Comprar cartão SD

### Em andamento

- Álbum da Ana (25min de foco)

### Onde o tempo foi

- Photoshop: 1h
- YouTube: 30min (distração)
- WhatsApp: 10min (neutro)
"
        )
    );
}

#[test]
fn acrescenta_no_fim_sem_mexer_no_que_ja_esta_na_nota() {
    for (existente, separacao) in [("## Ideias\n\n- Ensaio na praia\n\n---\n[[🏠 Início]]\n", "\n"), ("solto", "\n\n")] {
        let cofre = Cofre::novo();
        cofre.escrever("2026-06-15", existente);
        let cena = Cena::com(&cofre);
        cena.concluir(&cena.tarefa("Entregar álbum"));
        cena.passar(DIA);
        cena.gravar();

        let nota = cofre.ler("2026-06-15");
        let acrescentado = nota.strip_prefix(existente).expect("o que já estava na nota continua igual");
        assert!(acrescentado.starts_with(&format!("{separacao}## Resumo do Foco\n")), "{acrescentado:?}");
    }
}

#[test]
fn nota_vazia_ganha_o_titulo() {
    let cofre = Cofre::novo();
    cofre.escrever("2026-06-15", "");
    let cena = Cena::com(&cofre);
    cena.concluir(&cena.tarefa("Entregar álbum"));
    cena.passar(DIA);
    cena.gravar();
    assert!(cofre.ler("2026-06-15").starts_with("# 2026-06-15\n\n## Resumo do Foco\n"));
}

#[test]
fn o_dia_de_hoje_espera_acabar() {
    let cofre = Cofre::novo();
    let cena = Cena::com(&cofre);
    cena.focar(&cena.tarefa("Tratar fotos"), 60 * MINUTO);
    assert!(cena.gravar().is_empty());
    assert!(cofre.notas().is_empty());
}

#[test]
fn grava_cada_dia_uma_vez_so() {
    let cofre = Cofre::novo();
    let cena = Cena::com(&cofre);
    cena.focar(&cena.tarefa("Tratar fotos"), 60 * MINUTO);
    cena.passar(DIA);
    cena.gravar();

    cofre.escrever("2026-06-15", "apaguei o resumo de propósito");
    assert!(cena.gravar().is_empty());
    assert_eq!(cofre.ler("2026-06-15"), "apaguei o resumo de propósito");
}

#[test]
fn ao_abrir_grava_os_dias_que_faltaram_e_pula_os_vazios() {
    let cofre = Cofre::novo();
    let cena = Cena::com(&cofre);
    let tarefa = cena.tarefa("Tratar fotos");
    cena.focar(&tarefa, 60 * MINUTO);
    cena.passar(3 * DIA);
    cena.focar(&tarefa, 30 * MINUTO);
    cena.passar(2 * DIA);

    assert_eq!(cena.gravar(), ["2026-06-15", "2026-06-18"]);
    assert_eq!(cofre.notas(), ["2026-06-15.md", "2026-06-18.md"]);
    assert!(cofre.ler("2026-06-18").contains("- **Foco:** 30min\n"));
}

#[test]
fn tarefa_concluida_depois_aparece_em_andamento_no_dia_em_que_ainda_nao_estava() {
    let cofre = Cofre::novo();
    let cena = Cena::com(&cofre);
    let tarefa = cena.tarefa("Tratar fotos");
    cena.focar(&tarefa, 60 * MINUTO);
    cena.passar(DIA);
    cena.concluir(&tarefa);
    cena.passar(DIA);
    cena.gravar();

    assert!(cofre.ler("2026-06-15").contains("### Em andamento\n\n- Tratar fotos (1h de foco)\n"));
    assert!(cofre.ler("2026-06-16").contains("### Tarefas concluídas\n\n- Tratar fotos\n"));
}

#[test]
fn tarefa_que_se_repete_aparece_em_cada_dia_em_que_foi_concluida() {
    let cofre = Cofre::novo();
    let cena = Cena::com(&cofre);
    let backup = cena.tarefa("Backup dos cartões");
    let repeticao = Some(Repeticao::DiasDaSemana(vec![0, 1, 2, 3, 4, 5, 6]));
    cena.executar(Comando::DefinirRepeticao { tarefa_id: backup.clone(), repeticao });
    for _ in 0..2 {
        cena.concluir(&backup);
        cena.passar(DIA);
    }
    assert_eq!(cena.gravar(), ["2026-06-15", "2026-06-16"]);
    for data in ["2026-06-15", "2026-06-16"] {
        assert!(cofre.ler(data).contains("### Tarefas concluídas\n\n- Backup dos cartões\n"));
    }
}

#[test]
fn conclusao_antiga_de_tarefa_que_ja_voltou_nao_se_perde() {
    let cofre = Cofre::novo();
    let cena = Cena::com(&cofre);
    let backup = cena.tarefa("Backup dos cartões");
    let repeticao = Some(Repeticao::DiaDoMes(1));
    cena.executar(Comando::DefinirRepeticao { tarefa_id: backup.clone(), repeticao });
    cena.concluir(&backup);
    cena.passar(200 * DIA);
    assert_eq!(cena.gravar(), ["2026-06-15"]);
}

#[test]
fn habitos_feitos_entram_no_resumo() {
    let cofre = Cofre::novo();
    let cena = Cena::com(&cofre);
    for nome in ["Treinar", "Ler #20", "Meditar"] {
        cena.habito_feito(nome);
    }
    cena.executar(Comando::CriarHabito { nome: "Dormir cedo".into() });
    cena.passar(DIA);
    assert_eq!(cena.gravar(), ["2026-06-15"]);
    assert!(cofre.ler("2026-06-15").contains("\n- **Hábitos:** Treinar, Ler \\#20 e Meditar\n"));
}

#[test]
fn nota_que_ja_tem_o_resumo_nao_ganha_outro() {
    let cofre = Cofre::novo();
    let existente = "# 2026-06-15\r\n\r\n## Resumo do Foco\r\n\r\n- **Foco:** 1h\r\n";
    cofre.escrever("2026-06-15", existente);
    let cena = Cena::com(&cofre);
    cena.focar(&cena.tarefa("Tratar fotos"), 60 * MINUTO);
    cena.passar(DIA);
    assert!(cena.gravar().is_empty());
    assert_eq!(cofre.ler("2026-06-15"), existente);
}

#[test]
fn desligado_nao_grava_e_ao_religar_os_dias_desligados_ficam_de_fora() {
    let cofre = Cofre::novo();
    let cena = Cena::com(&cofre);
    let tarefa = cena.tarefa("Tratar fotos");
    cena.executar(Comando::DefinirResumoNoObsidian { ligado: false });
    cena.focar(&tarefa, 60 * MINUTO);
    cena.passar(DIA);
    assert!(cena.gravar().is_empty());

    cena.focar(&tarefa, 60 * MINUTO);
    cena.executar(Comando::DefinirResumoNoObsidian { ligado: true });
    assert!(cena.gravar().is_empty());
    cena.passar(DIA);
    assert_eq!(cena.gravar(), ["2026-06-16"]);
}

#[test]
fn sem_a_pasta_avisa_e_tenta_de_novo_depois() {
    let cofre = Cofre::novo();
    let pasta = cofre.0.join("Diário");
    std::fs::remove_dir(&pasta).unwrap();
    let cena = Cena::com(&cofre);
    cena.focar(&cena.tarefa("Tratar fotos"), 60 * MINUTO);
    cena.passar(DIA);

    let erro = cena.foco.executar(Comando::GravarResumos).unwrap_err();
    assert!(matches!(erro, Erro::Obsidian { .. }), "{erro:?}");
    assert!(erro.to_string().contains("2026-06-15.md"), "{erro}");
    assert!(!pasta.exists());

    std::fs::create_dir(&pasta).unwrap();
    assert_eq!(cena.gravar(), ["2026-06-15"]);
}

#[test]
fn titulos_nao_viram_links_nem_etiquetas_no_cofre() {
    let cofre = Cofre::novo();
    let cena = Cena::com(&cofre);
    cena.concluir(&cena.tarefa("Ver #casamento em [[Ana]]\n## R$500 *já*"));
    cena.passar(DIA);
    cena.gravar();
    let nota = cofre.ler("2026-06-15");
    assert!(nota.contains("\n- Ver \\#casamento em \\[\\[Ana\\]\\] \\#\\# R\\$500 \\*já\\*\n"), "{nota}");
}

#[test]
fn sem_cofre_nao_grava_nem_reclama() {
    let foco = Foco::em_memoria().unwrap();
    let resposta = foco.executar(serde_json::from_value(json!({"comando": "gravar_resumos"})).unwrap()).unwrap();
    assert_eq!(
        serde_json::to_value(resposta).unwrap(),
        json!({"tipo": "resumos_gravados", "dados": {"dias": []}})
    );
}

fn pasta_do_diario(cena: &Cena, comando: Comando) -> Option<PathBuf> {
    match cena.executar(comando) {
        Resposta::Ajustes(Ajustes { pasta_do_diario, .. }) => pasta_do_diario,
        outra => panic!("resposta inesperada: {outra:?}"),
    }
}

#[test]
fn a_pasta_escolhida_recebe_os_proximos_resumos() {
    let (antigo, novo) = (Cofre::novo(), Cofre::novo());
    let cena = Cena::com(&antigo);
    assert_eq!(pasta_do_diario(&cena, Comando::ConsultarAjustes), Some(antigo.0.join("Diário")));
    let tarefa = cena.tarefa("Tratar fotos");
    cena.focar(&tarefa, 60 * MINUTO);
    cena.passar(DIA);
    cena.gravar();

    let pasta = novo.0.join("Diário");
    let mudada = pasta_do_diario(&cena, Comando::DefinirPastaDoDiario { pasta: pasta.clone() });
    assert_eq!(mudada, Some(pasta.clone()));
    assert_eq!(pasta_do_diario(&cena, Comando::ConsultarAjustes), Some(pasta));
    cena.focar(&tarefa, 60 * MINUTO);
    cena.passar(DIA);
    assert_eq!(cena.gravar(), ["2026-06-16"]);
    assert_eq!(antigo.notas(), ["2026-06-15.md"]);
    assert_eq!(novo.notas(), ["2026-06-16.md"]);
}

#[test]
fn escolher_a_pasta_recupera_o_resumo_que_falhou() {
    let (antigo, novo) = (Cofre::novo(), Cofre::novo());
    let cena = Cena::com(&antigo);
    cena.focar(&cena.tarefa("Tratar fotos"), 60 * MINUTO);
    cena.passar(DIA);
    std::fs::remove_dir(antigo.0.join("Diário")).unwrap();
    assert!(cena.foco.executar(Comando::GravarResumos).is_err());

    cena.executar(Comando::DefinirPastaDoDiario { pasta: novo.0.join("Diário") });
    assert_eq!(cena.gravar(), ["2026-06-15"]);
}

#[test]
fn pasta_que_nao_existe_ou_relativa_nao_muda_nada() {
    let cofre = Cofre::novo();
    let cena = Cena::com(&cofre);
    for pasta in [cofre.0.join("Outra"), "src".into(), "".into()] {
        let erro = cena.foco.executar(Comando::DefinirPastaDoDiario { pasta }).unwrap_err();
        assert!(matches!(erro, Erro::PastaNaoEncontrada(_)), "{erro:?}");
    }
    assert_eq!(pasta_do_diario(&cena, Comando::ConsultarAjustes), Some(cofre.0.join("Diário")));
}

#[test]
fn sem_cofre_a_pasta_escolhida_basta() {
    let cofre = Cofre::novo();
    let foco = Foco::em_memoria().unwrap();
    let comando = json!({"comando": "definir_pasta_do_diario", "pasta": cofre.0});
    let Resposta::Ajustes(ajustes) = foco.executar(serde_json::from_value(comando).unwrap()).unwrap() else {
        unreachable!()
    };
    assert_eq!(ajustes.pasta_do_diario.as_ref(), Some(&cofre.0));
}
