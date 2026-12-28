//! O app inteiro, usado pelo teclado em janelas que não aparecem.

use std::sync::atomic::{AtomicU32, Ordering};

use slint::platform::software_renderer::{MinimalSoftwareWindow, RepaintBufferType};
use slint::platform::{
    Key, Platform, PointerEventButton, WindowAdapter, WindowEvent, set_platform, update_timers_and_animations,
};
use slint::{LogicalPosition, PhysicalSize, PlatformError, SharedString, Window};

use super::*;

const HORA: i64 = 60 * 60_000;
const DIA: i64 = 24 * HORA;

struct SemTela;

impl Platform for SemTela {
    fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, PlatformError> {
        Ok(MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer))
    }
}

struct Uso {
    app: Rc<App>,
    hora: Rc<Cell<i64>>,
}

impl Uso {
    fn novo() -> Self {
        static BANCOS: AtomicU32 = AtomicU32::new(0);

        // Cada teste roda numa thread, e o Slint guarda uma plataforma por thread.
        let _ = set_platform(Box::new(SemTela));
        let numero = BANCOS.fetch_add(1, Ordering::Relaxed);
        let banco = std::env::temp_dir().join(format!("foco-telas-{}-{numero}", std::process::id()));
        let instancia = Instancia::unica(&banco, false).unwrap().unwrap();
        // 15/06/2026, uma segunda-feira, 12:00 UTC.
        let hora = Rc::new(Cell::new(1_781_524_800_000));
        let relogio = hora.clone();
        let foco = Foco::em_memoria_com_relogio(move || relogio.get()).unwrap();
        let app = App::novo(foco, instancia, false).unwrap();
        app.principal.window().set_size(PhysicalSize::new(420, 740));
        app.flutuante.window().set_size(PhysicalSize::new(472, 92));
        app.principal.show().unwrap();
        let uso = Self { app, hora };
        uso.desenhar();
        uso
    }

    fn com_tarefas(titulos: &[&str]) -> Self {
        let uso = Self::novo();
        for titulo in titulos {
            uso.criar(titulo, None);
        }
        uso
    }

    fn criar(&self, titulo: &str, projeto: Option<&str>) {
        let projeto_id = projeto.map(|nome| self.projeto(nome).to_string());
        self.fazer(Comando::CriarTarefa { titulo: titulo.into(), projeto_id });
    }

    fn criar_subtarefa(&self, tarefa: &str, titulo: &str) {
        self.fazer(Comando::CriarSubtarefa { tarefa_id: self.id(tarefa).into(), titulo: titulo.into() });
    }

    fn criar_projeto(&self, nome: &str) {
        self.fazer(Comando::CriarProjeto { nome: nome.into() });
    }

    fn criar_habito(&self, nome: &str) {
        self.fazer(Comando::CriarHabito { nome: nome.into() });
    }

    fn fazer(&self, comando: Comando) {
        assert!(self.app.fazer(comando), "{}", self.app.principal.get_erro());
        self.desenhar();
    }

    /// Os elementos da tela só existem depois de desenhados.
    fn desenhar(&self) {
        update_timers_and_animations();
        for janela in [self.app.principal.window(), self.app.flutuante.window()] {
            if janela.is_visible() {
                janela.take_snapshot().unwrap();
            }
        }
        update_timers_and_animations();
    }

    fn apertar(&self, tecla: impl Into<SharedString>) {
        self.apertar_em(self.app.principal.window(), tecla);
    }

    fn apertar_em(&self, janela: &Window, tecla: impl Into<SharedString>) {
        let text = tecla.into();
        janela.dispatch_event(WindowEvent::KeyPressed { text: text.clone() });
        janela.dispatch_event(WindowEvent::KeyReleased { text });
        self.desenhar();
    }

    /// Fica com a tecla apertada até o teclado repetir.
    fn segurar(&self, tecla: impl Into<SharedString>) {
        let text = tecla.into();
        let janela = self.app.principal.window();
        janela.dispatch_event(WindowEvent::KeyPressed { text: text.clone() });
        for _ in 0..5 {
            janela.dispatch_event(WindowEvent::KeyPressRepeated { text: text.clone() });
            self.desenhar();
        }
        janela.dispatch_event(WindowEvent::KeyReleased { text });
        self.desenhar();
    }

    fn com(&self, modificadores: &[Key], tecla: impl Into<SharedString>) {
        self.com_em(self.app.principal.window(), modificadores, tecla);
    }

    fn com_em(&self, janela: &Window, modificadores: &[Key], tecla: impl Into<SharedString>) {
        for modificador in modificadores {
            janela.dispatch_event(WindowEvent::KeyPressed { text: (*modificador).into() });
        }
        self.apertar_em(janela, tecla);
        for modificador in modificadores {
            janela.dispatch_event(WindowEvent::KeyReleased { text: (*modificador).into() });
        }
    }

    fn ctrl(&self, tecla: impl Into<SharedString>) {
        self.com(&[Key::Control], tecla);
    }

    /// Passa por alguns botões e campos, na ordem do Tab.
    fn tab(&self, vezes: usize) {
        for _ in 0..vezes {
            self.apertar(Key::Tab);
        }
    }

    fn digitar(&self, texto: &str) {
        for letra in texto.chars() {
            self.apertar(letra);
        }
    }

    fn clicar(&self, x: f32, y: f32) {
        let (position, button) = (LogicalPosition::new(x, y), PointerEventButton::Left);
        let janela = self.app.principal.window();
        janela.dispatch_event(WindowEvent::PointerMoved { position });
        janela.dispatch_event(WindowEvent::PointerPressed { position, button });
        janela.dispatch_event(WindowEvent::PointerReleased { position, button });
        self.desenhar();
    }

    fn ir(&self, vista: Vista) {
        self.app.principal.global::<Navegacao>().invoke_ir(vista);
        self.desenhar();
    }

    fn vista(&self) -> Vista {
        self.app.principal.global::<Navegacao>().get_vista()
    }

    fn tarefas(&self) -> Tarefas<'_> {
        self.app.principal.global::<Tarefas>()
    }

    fn projetos(&self) -> Projetos<'_> {
        self.app.principal.global::<Projetos>()
    }

    fn habitos(&self) -> Habitos<'_> {
        self.app.principal.global::<Habitos>()
    }

    fn todas(&self) -> Vec<ItemTarefa> {
        self.app.pendentes.iter().chain(self.app.concluidas.iter()).collect()
    }

    fn id(&self, titulo: &str) -> SharedString {
        let tarefas = self.todas();
        let subtarefas = tarefas.iter().flat_map(|t| t.subtarefas.iter()).map(|sub| (sub.titulo, sub.id));
        let mut itens = tarefas.iter().map(|t| (t.titulo.clone(), t.id.clone())).chain(subtarefas);
        itens.find(|(outro, _)| outro == titulo).expect("essa tarefa não está na tela").1
    }

    fn tarefa(&self, titulo: &str) -> ItemTarefa {
        self.todas().into_iter().find(|t| t.titulo == titulo).expect("essa tarefa não está na tela")
    }

    fn projeto(&self, nome: &str) -> SharedString {
        self.projetos().get_lista().iter().find(|p| p.nome == nome).expect("esse projeto não existe").id
    }

    fn habito(&self, nome: &str) -> ItemHabito {
        self.habitos().get_lista().iter().find(|h| h.nome == nome).expect("esse hábito não existe")
    }

    fn filtrar(&self, projeto: &str) {
        let id = if projeto.is_empty() { SharedString::new() } else { self.projeto(projeto) };
        self.projetos().invoke_filtrar(id);
        self.desenhar();
    }

    fn pendentes(&self) -> Vec<String> {
        self.app.pendentes.iter().map(|tarefa| tarefa.titulo.into()).collect()
    }

    fn concluidas(&self) -> Vec<String> {
        self.app.concluidas.iter().map(|tarefa| tarefa.titulo.into()).collect()
    }

    /// O título de quem está com o contorno do teclado.
    fn escolhida(&self) -> String {
        let teclado = self.app.principal.global::<Teclado>();
        let id = self.tarefas().get_escolhida();
        if !teclado.get_na_janela() || !teclado.get_em_uso() || id.is_empty() {
            return String::new();
        }
        let tarefas = self.todas();
        let subtarefas = tarefas.iter().flat_map(|t| t.subtarefas.iter()).map(|sub| (sub.id, sub.titulo));
        let mut itens = tarefas.iter().map(|t| (t.id.clone(), t.titulo.clone())).chain(subtarefas);
        itens.find(|(outro, _)| *outro == id).map(|(_, titulo)| titulo.into()).unwrap_or_default()
    }

    fn fase(&self) -> Fase {
        self.app.principal.global::<Timer>().get_estado().fase
    }
}

const TODAS_AS_VISTAS: [Vista; 7] = [
    Vista::Hoje,
    Vista::Registro,
    Vista::Categorias,
    Vista::Ajustes,
    Vista::Projetos,
    Vista::Habitos,
    Vista::Atalhos,
];

#[test]
fn ctrl_n_leva_ao_campo_de_qualquer_tela() {
    let uso = Uso::novo();
    for vista in TODAS_AS_VISTAS {
        uso.ir(vista);
        uso.ctrl("n");
        assert_eq!(uso.vista(), Vista::Hoje);
        uso.digitar("a");
        uso.apertar(Key::Return);
    }
    assert_eq!(uso.pendentes().len(), TODAS_AS_VISTAS.len());
}

#[test]
fn os_atalhos_continuam_quando_o_campo_com_o_foco_some() {
    let uso = Uso::novo();
    uso.ctrl("n");
    uso.ctrl("2");
    assert_eq!(uso.vista(), Vista::Registro);
    uso.ctrl("1");
    assert_eq!(uso.vista(), Vista::Hoje);
}

#[test]
fn os_atalhos_continuam_quando_o_botao_acionado_pelo_teclado_some() {
    let uso = Uso::com_tarefas(&["Editar o álbum"]);
    uso.tarefas().invoke_focar(uso.id("Editar o álbum"));
    uso.desenhar();
    // Hoje, Registro, Painel, Ajustes, modo foco e Pausar, que dá lugar a Continuar.
    uso.tab(6);
    uso.apertar(Key::Space);
    assert_eq!(uso.fase(), Fase::Pausada);
    uso.ctrl("e");
    assert_eq!(uso.fase(), Fase::Ociosa);
}

#[test]
fn os_atalhos_continuam_quando_a_sessao_acaba_com_o_foco_num_botao_dela() {
    for com_a_janela_ativa in [true, false] {
        let uso = Uso::com_tarefas(&["Editar o álbum"]);
        let janela = uso.app.principal.window();
        uso.tarefas().invoke_focar(uso.id("Editar o álbum"));
        // Hoje, Registro, Painel, Ajustes, modo foco, Pausar e Encerrar, que some quando o tempo acaba.
        uso.tab(7);
        janela.dispatch_event(WindowEvent::WindowActiveChanged(com_a_janela_ativa));
        uso.hora.set(uso.hora.get() + HORA);
        uso.app.atualizar_painel().unwrap();
        uso.desenhar();
        assert_eq!(uso.fase(), Fase::Completa);
        janela.dispatch_event(WindowEvent::WindowActiveChanged(true));
        uso.ctrl("e");
        assert_eq!(uso.fase(), Fase::Ociosa, "janela ativa: {com_a_janela_ativa}");
    }
}

#[test]
fn botao_que_continua_na_tela_fica_com_o_foco() {
    let uso = Uso::novo();
    uso.ir(Vista::Ajustes);
    let ligado = || uso.app.principal.global::<Ajustes>().get_resumo_no_obsidian();
    assert!(ligado());
    // Hoje, Registro, Painel, Ajustes, início com o Windows, rastreio e o resumo.
    uso.tab(7);
    uso.apertar(Key::Space);
    assert!(!ligado());
    uso.apertar(Key::Space);
    assert!(ligado(), "o segundo Espaço devia cair no mesmo interruptor");
}

#[test]
fn as_setas_escolhem_e_o_espaco_conclui() {
    let uso = Uso::com_tarefas(&["Editar", "Exportar", "Enviar"]);
    assert_eq!(uso.escolhida(), "");
    uso.apertar(Key::DownArrow);
    assert_eq!(uso.escolhida(), "Editar");
    uso.apertar(Key::DownArrow);
    uso.apertar(Key::DownArrow);
    uso.apertar(Key::DownArrow);
    assert_eq!(uso.escolhida(), "Enviar");
    uso.apertar(Key::UpArrow);
    assert_eq!(uso.escolhida(), "Exportar");

    uso.apertar(Key::Space);
    assert_eq!(uso.pendentes(), ["Editar", "Enviar"]);
    assert_eq!(uso.escolhida(), "Enviar", "quem tomou o lugar dela");
    uso.apertar(Key::Space);
    assert_eq!(uso.escolhida(), "Editar", "sem ninguém depois, a última");
}

#[test]
fn a_lista_so_obedece_a_quem_esta_a_vista_como_escolhida() {
    let uso = Uso::com_tarefas(&["Editar"]);
    uso.apertar(Key::Space);
    uso.com(&[Key::Shift], Key::Delete);

    // Escolhida pelo mouse, sem o contorno.
    uso.tarefas().invoke_tocar(uso.id("Editar"));
    uso.apertar(Key::Space);
    uso.apertar(Key::Return);
    uso.com(&[Key::Shift], Key::Delete);
    assert_eq!(uso.pendentes(), ["Editar"]);
    assert_eq!(uso.tarefas().get_aberta(), "");

    // Escolhida pelo teclado, mas com o foco no campo.
    uso.apertar(Key::DownArrow);
    uso.ctrl("n");
    uso.digitar("a b");
    uso.com(&[Key::Shift], Key::Delete);
    assert_eq!(uso.pendentes(), ["Editar"]);

    // Escolhida e escondida pelo filtro.
    uso.criar_projeto("Estúdio");
    uso.apertar(Key::Escape);
    uso.apertar(Key::DownArrow);
    uso.filtrar("Estúdio");
    uso.apertar(Key::Space);
    uso.filtrar("");
    assert_eq!(uso.pendentes(), ["Editar"]);
}

#[test]
fn tecla_segurada_vale_uma_vez() {
    let uso = Uso::com_tarefas(&["Editar", "Exportar", "Enviar"]);
    uso.apertar(Key::DownArrow);
    uso.segurar(Key::Space);
    assert_eq!(uso.pendentes(), ["Exportar", "Enviar"]);
    uso.segurar(Key::Return);
    assert_eq!(uso.tarefas().get_aberta(), uso.id("Exportar"));
}

#[test]
fn a_seta_segurada_anda_pela_lista() {
    let uso = Uso::com_tarefas(&["Editar", "Exportar", "Enviar"]);
    uso.segurar(Key::DownArrow);
    assert_eq!(uso.escolhida(), "Enviar");
}

#[test]
fn enter_abre_o_cartao_e_as_setas_entram_nele() {
    let uso = Uso::com_tarefas(&["Casamento", "Ensaio"]);
    uso.criar_subtarefa("Casamento", "Separar");
    uso.criar_subtarefa("Casamento", "Tratar");
    uso.apertar(Key::DownArrow);
    uso.apertar(Key::Return);
    uso.apertar(Key::DownArrow);
    assert_eq!(uso.escolhida(), "Separar");
    uso.apertar(Key::Space);
    assert_eq!(uso.escolhida(), "Tratar", "a concluída foi para o fim");
    assert_eq!(uso.tarefa("Casamento").feitas, 1);

    uso.apertar(Key::Return);
    assert_eq!(uso.escolhida(), "Casamento", "o Enter lá dentro fecha o cartão");
    uso.apertar(Key::DownArrow);
    assert_eq!(uso.escolhida(), "Ensaio");
}

#[test]
fn as_concluidas_entram_na_ordem_das_setas_quando_estao_a_vista() {
    let uso = Uso::com_tarefas(&["Editar", "Exportar"]);
    uso.apertar(Key::DownArrow);
    uso.apertar(Key::Space);
    uso.apertar(Key::DownArrow);
    assert_eq!(uso.escolhida(), "Exportar");

    uso.tarefas().set_mostrar_concluidas(true);
    uso.apertar(Key::DownArrow);
    assert_eq!(uso.escolhida(), "Editar");
    uso.apertar(Key::Space);
    assert_eq!(uso.pendentes().len(), 2, "o Espaço reabre");
}

#[test]
fn alt_com_seta_move_e_conta_com_quem_o_filtro_esconde() {
    let uso = Uso::novo();
    uso.criar_projeto("Estúdio");
    uso.criar("Site", Some("Estúdio"));
    uso.criar("Mercado", None);
    uso.criar("Contrato", Some("Estúdio"));
    uso.criar("Banco", None);

    uso.apertar(Key::DownArrow);
    uso.com(&[Key::Alt], Key::DownArrow);
    assert_eq!(uso.pendentes(), ["Mercado", "Site", "Contrato", "Banco"]);
    assert_eq!(uso.escolhida(), "Site");
    uso.com(&[Key::Alt], Key::UpArrow);
    uso.com(&[Key::Alt], Key::UpArrow);
    assert_eq!(uso.pendentes(), ["Site", "Mercado", "Contrato", "Banco"]);

    uso.filtrar("Estúdio");
    uso.com(&[Key::Alt], Key::DownArrow);
    assert_eq!(uso.pendentes(), ["Contrato", "Site"]);
    uso.filtrar("");
    assert_eq!(uso.pendentes(), ["Mercado", "Contrato", "Site", "Banco"]);
}

#[test]
fn alt_com_seta_move_a_subtarefa_dentro_da_tarefa() {
    let uso = Uso::com_tarefas(&["Casamento", "Ensaio"]);
    uso.criar_subtarefa("Casamento", "Separar");
    uso.criar_subtarefa("Casamento", "Tratar");
    uso.apertar(Key::DownArrow);
    uso.apertar(Key::Return);
    uso.apertar(Key::DownArrow);
    for _ in 0..2 {
        uso.com(&[Key::Alt], Key::DownArrow);
        let subtarefas: Vec<_> = uso.tarefa("Casamento").subtarefas.iter().map(|sub| sub.titulo).collect();
        assert_eq!(subtarefas, ["Tratar", "Separar"]);
        assert_eq!(uso.escolhida(), "Separar");
    }
    assert_eq!(uso.pendentes(), ["Casamento", "Ensaio"]);
}

#[test]
fn shift_delete_exclui_e_delete_sozinho_nao() {
    let uso = Uso::com_tarefas(&["Editar", "Exportar"]);
    uso.apertar(Key::DownArrow);
    uso.apertar(Key::Delete);
    assert_eq!(uso.pendentes().len(), 2);
    uso.com(&[Key::Shift], Key::Delete);
    assert_eq!(uso.pendentes(), ["Exportar"]);
    assert_eq!(uso.escolhida(), "Exportar");
}

#[test]
fn ctrl_enter_foca_na_escolhida() {
    let uso = Uso::com_tarefas(&["Editar", "Exportar"]);
    uso.apertar(Key::DownArrow);
    uso.apertar(Key::DownArrow);
    uso.ctrl(Key::Return);
    assert_eq!(uso.fase(), Fase::Rodando);
    assert_eq!(uso.tarefas().get_em_foco(), uso.id("Exportar"));
}

#[test]
fn ctrl_shift_n_escreve_uma_subtarefa_na_escolhida() {
    let uso = Uso::com_tarefas(&["Casamento", "Ensaio"]);
    uso.apertar(Key::DownArrow);
    uso.apertar(Key::DownArrow);
    for titulo in ["Separar", "Tratar"] {
        uso.com(&[Key::Control, Key::Shift], "N");
        uso.digitar(titulo);
        uso.apertar(Key::Return);
        // Da segunda vez, a escolhida já é uma subtarefa.
        uso.apertar(Key::Escape);
        uso.apertar(Key::DownArrow);
    }
    let subtarefas: Vec<_> = uso.tarefa("Ensaio").subtarefas.iter().map(|sub| sub.titulo).collect();
    assert_eq!(subtarefas, ["Separar", "Tratar"]);
}

#[test]
fn ctrl_shift_n_sem_ninguem_escolhido_nao_faz_nada() {
    let uso = Uso::com_tarefas(&["Casamento"]);
    uso.com(&[Key::Control, Key::Shift], "N");
    assert_eq!(uso.tarefas().get_aberta(), "");
    // Um pedido de foco esquecido apareceria ao abrir o cartão.
    uso.apertar(Key::DownArrow);
    uso.apertar(Key::Return);
    assert_eq!(uso.escolhida(), "Casamento");
}

#[test]
fn ctrl_f_filtra_enquanto_escreve_e_esc_desfaz() {
    let uso = Uso::com_tarefas(&["Editar o álbum", "Responder a Ana", "Álbum da família"]);
    uso.fazer(Comando::ConcluirTarefa { id: uso.id("Álbum da família").into() });
    uso.ir(Vista::Ajustes);
    uso.ctrl("f");
    assert_eq!(uso.vista(), Vista::Hoje);
    uso.digitar("album");
    assert_eq!(uso.pendentes(), ["Editar o álbum"]);
    assert_eq!(uso.concluidas(), ["Álbum da família"]);

    uso.apertar(Key::DownArrow);
    uso.apertar(Key::DownArrow);
    assert_eq!(uso.escolhida(), "Álbum da família", "na busca, as concluídas também aparecem");

    uso.apertar(Key::Escape);
    assert!(!uso.tarefas().get_buscando());
    assert_eq!(uso.pendentes(), ["Editar o álbum", "Responder a Ana"]);
    uso.ctrl("n");
    uso.digitar("x");
    uso.apertar(Key::Return);
    assert_eq!(uso.pendentes().len(), 3);
}

#[test]
fn a_busca_continua_escrita_quando_a_tela_volta() {
    let uso = Uso::com_tarefas(&["Posts da semana", "Álbum da família"]);
    uso.ctrl("f");
    uso.digitar("alb");
    uso.ctrl("2");
    uso.ctrl("1");
    assert_eq!(uso.pendentes(), ["Álbum da família"]);
    uso.ctrl("f");
    uso.apertar(Key::End);
    uso.digitar("um");
    assert_eq!(uso.tarefas().get_busca(), "album");

    // Ctrl+F de novo já deixa escrever outra busca por cima.
    uso.ctrl("f");
    uso.digitar("posts");
    assert_eq!(uso.pendentes(), ["Posts da semana"]);
}

#[test]
fn tarefa_nova_fecha_a_busca_e_entra_no_projeto_filtrado() {
    let uso = Uso::com_tarefas(&["Mercado"]);
    uso.criar_projeto("Estúdio");
    uso.filtrar("Estúdio");
    assert!(uso.pendentes().is_empty());
    uso.ctrl("f");
    uso.digitar("zzz");
    uso.ctrl("n");
    uso.digitar("Site");
    uso.apertar(Key::Return);
    assert!(!uso.tarefas().get_buscando());
    assert_eq!(uso.pendentes(), ["Site"]);
    let site = uso.tarefa("Site");
    assert_eq!((site.projeto.as_str(), site.cor), ("Estúdio", 0));
    // O campo continua com o foco, para a próxima.
    uso.digitar("Contrato");
    uso.apertar(Key::Return);
    assert_eq!(uso.pendentes(), ["Site", "Contrato"]);
}

#[test]
fn as_setas_do_lado_trocam_o_projeto() {
    let uso = Uso::novo();
    uso.criar_projeto("Estúdio");
    uso.criar_projeto("Casa");
    uso.criar("Site", Some("Estúdio"));
    uso.criar("Pintar", Some("Casa"));
    let nome = || uso.projetos().get_nome_do_filtro();
    uso.apertar(Key::LeftArrow);
    assert_eq!(nome(), "");
    uso.apertar(Key::RightArrow);
    assert_eq!((nome().as_str(), uso.pendentes()), ("Casa", vec!["Pintar".into()]));
    uso.apertar(Key::RightArrow);
    uso.apertar(Key::RightArrow);
    assert_eq!((nome().as_str(), uso.pendentes()), ("Estúdio", vec!["Site".into()]));
    uso.apertar(Key::LeftArrow);
    uso.apertar(Key::LeftArrow);
    assert_eq!((nome().as_str(), uso.pendentes().len()), ("", 2));
}

#[test]
fn excluir_o_projeto_filtrado_mostra_todas_de_novo() {
    let uso = Uso::com_tarefas(&["Mercado"]);
    uso.criar_projeto("Estúdio");
    uso.criar("Site", Some("Estúdio"));
    uso.filtrar("Estúdio");
    uso.projetos().invoke_excluir(uso.projeto("Estúdio"));
    assert_eq!(uso.pendentes(), ["Mercado", "Site"]);
    assert_eq!(uso.projetos().get_filtro(), "");
    assert_eq!(uso.tarefa("Site").projeto, "");
}

#[test]
fn a_contagem_do_dia_nao_muda_com_o_filtro() {
    let uso = Uso::com_tarefas(&["Mercado", "Banco"]);
    uso.criar_projeto("Estúdio");
    uso.criar("Site", Some("Estúdio"));
    uso.filtrar("Estúdio");
    assert_eq!(uso.projetos().get_pendentes(), 3);
    assert_eq!(uso.projetos().get_lista().row_data(0).unwrap().pendentes, 1);
}

#[test]
fn esc_desfaz_um_passo_por_vez() {
    let uso = Uso::com_tarefas(&["Casamento"]);
    uso.criar_subtarefa("Casamento", "Separar");
    uso.apertar(Key::DownArrow);
    uso.apertar(Key::Return);
    uso.apertar(Key::DownArrow);
    uso.ctrl("n");
    uso.digitar("rascunho");
    uso.apertar(Key::Escape);
    assert_eq!(uso.escolhida(), "Separar", "do campo para a lista");
    uso.apertar(Key::Escape);
    assert_eq!(uso.tarefas().get_aberta(), "");
    assert_eq!(uso.escolhida(), "Casamento", "a subtarefa saiu da tela");
    uso.apertar(Key::Escape);
    assert_eq!(uso.escolhida(), "");
}

#[test]
fn esc_volta_das_telas_de_dentro_e_f1_abre_e_fecha_os_atalhos() {
    let uso = Uso::novo();
    for vista in [Vista::Projetos, Vista::Habitos] {
        uso.ir(vista);
        uso.apertar(Key::Escape);
        assert_eq!(uso.vista(), Vista::Hoje);
    }
    uso.ir(Vista::Ajustes);
    uso.ir(Vista::Categorias);
    uso.apertar(Key::F1);
    assert_eq!(uso.vista(), Vista::Atalhos);
    uso.apertar(Key::F1);
    assert_eq!(uso.vista(), Vista::Categorias);
    uso.apertar(Key::F1);
    uso.apertar(Key::Escape);
    uso.apertar(Key::Escape);
    assert_eq!(uso.vista(), Vista::Ajustes);
    uso.apertar(Key::Escape);
    assert_eq!(uso.vista(), Vista::Ajustes);
}

#[test]
fn as_teclas_da_lista_so_valem_na_tela_dela() {
    let uso = Uso::com_tarefas(&["Editar"]);
    uso.apertar(Key::DownArrow);
    uso.ctrl("2");
    uso.apertar(Key::Space);
    uso.com(&[Key::Shift], Key::Delete);
    assert_eq!(uso.pendentes(), ["Editar"]);
    uso.ctrl("1");
    assert_eq!(uso.escolhida(), "Editar", "na volta, continua escolhida");
}

#[test]
fn o_timer_obedece_ao_teclado_nas_duas_janelas() {
    let uso = Uso::com_tarefas(&["Editar"]);
    uso.ctrl("p");
    uso.ctrl("m");
    assert!(uso.app.principal.window().is_visible(), "sem sessão, não há modo foco");

    uso.apertar(Key::DownArrow);
    uso.ctrl(Key::Return);
    uso.ctrl("p");
    assert_eq!(uso.fase(), Fase::Pausada);
    uso.ctrl("p");
    assert_eq!(uso.fase(), Fase::Rodando);

    uso.ctrl("m");
    let flutuante = uso.app.flutuante.window();
    assert!(flutuante.is_visible() && !uso.app.principal.window().is_visible());
    let fase = || uso.app.flutuante.global::<Timer>().get_estado().fase;
    uso.com_em(flutuante, &[Key::Control], "p");
    assert_eq!(fase(), Fase::Pausada);
    uso.com_em(flutuante, &[Key::Control], "m");
    assert!(uso.app.principal.window().is_visible() && !flutuante.is_visible());

    uso.ctrl("m");
    uso.com_em(flutuante, &[Key::Control], "e");
    assert_eq!(uso.fase(), Fase::Ociosa);
    assert!(uso.app.principal.window().is_visible());
}

#[test]
fn o_modo_foco_vai_para_a_barra_de_tarefas_e_volta() {
    let uso = Uso::com_tarefas(&["Editar"]);
    let (principal, flutuante) = (uso.app.principal.window(), uso.app.flutuante.window());
    uso.tarefas().invoke_focar(uso.id("Editar"));
    uso.ctrl("m");

    // Pausar, Encerrar, Concluir e Minimizar.
    for _ in 0..4 {
        uso.apertar_em(flutuante, Key::Tab);
    }
    uso.apertar_em(flutuante, Key::Space);
    assert!(flutuante.is_minimized());
    assert!(flutuante.is_visible() && !principal.is_visible(), "minimizar não é sair do modo foco");
    assert_eq!(uso.fase(), Fase::Rodando);

    // Aberto pela bandeja, o Foco mostra a janela inteira, e o timer não pode voltar minimizado depois.
    uso.app.abrir().unwrap();
    uso.desenhar();
    assert!(principal.is_visible() && !flutuante.is_visible());
    uso.ctrl("m");
    assert!(flutuante.is_visible() && !flutuante.is_minimized());
}

#[test]
fn ctrl_e_fecha_o_aviso_de_sessao_completa() {
    let uso = Uso::com_tarefas(&["Editar"]);
    uso.apertar(Key::DownArrow);
    uso.ctrl(Key::Return);
    uso.hora.set(uso.hora.get() + HORA);
    uso.app.atualizar_painel().unwrap();
    assert_eq!(uso.fase(), Fase::Completa);
    uso.ctrl("e");
    assert_eq!(uso.fase(), Fase::Ociosa);
}

#[test]
fn o_menu_de_repeticao_e_os_dias_mudam_a_tarefa() {
    let uso = Uso::com_tarefas(&["Postar"]);
    let id = uso.id("Postar");
    let tarefas = uso.tarefas();
    let opcoes: Vec<_> = tarefas.get_repeticoes().iter().collect();
    assert_eq!(opcoes[..4], ["Não se repete", "Todo dia", "Segunda a sexta", "Toda segunda"]);

    tarefas.invoke_escolher_repeticao(id.clone(), 2);
    let postar = uso.tarefa("Postar");
    assert_eq!((postar.repete.as_str(), postar.dias_da_semana), ("seg a sex", 0b0111110));
    tarefas.invoke_alternar_dia(id.clone(), postar.dias_da_semana, 3);
    assert_eq!(uso.tarefa("Postar").repete, "seg, ter, qui e sex");

    tarefas.invoke_escolher_repeticao(id.clone(), 4);
    tarefas.invoke_mudar_dia_do_mes(id.clone(), 5);
    let postar = uso.tarefa("Postar");
    assert_eq!((postar.repete.as_str(), postar.dia_do_mes), ("todo mês, dia 5", 5));

    tarefas.invoke_alternar(id.clone(), true);
    assert_eq!(uso.tarefa("Postar").volta, "volta em 05/07");
    tarefas.invoke_escolher_repeticao(id, 0);
    let postar = uso.tarefa("Postar");
    assert_eq!((postar.repete.as_str(), postar.volta.as_str(), postar.dia_do_mes), ("", "", 0));
}

#[test]
fn o_menu_de_projeto_muda_a_tarefa() {
    let uso = Uso::com_tarefas(&["Site"]);
    uso.criar_projeto("Casa");
    uso.criar_projeto("Estúdio");
    let tarefas = uso.tarefas();
    tarefas.invoke_definir_projeto(uso.id("Site"), uso.projeto("Estúdio"));
    let site = uso.tarefa("Site");
    assert_eq!((site.projeto.as_str(), site.cor, site.projeto_id), ("Estúdio", 1, uso.projeto("Estúdio")));
    tarefas.invoke_definir_projeto(uso.id("Site"), "".into());
    assert_eq!(uso.tarefa("Site").projeto_id, "");
}

#[test]
fn habitos_marcam_hoje_e_os_dias_esquecidos() {
    let uso = Uso::novo();
    let habitos = uso.habitos();
    assert!(habitos.invoke_criar("Alongar".into()));
    assert!(!habitos.invoke_criar("alongar".into()), "o nome já existe");
    let id = uso.habito("Alongar").id;
    habitos.invoke_marcar(id.clone(), true);
    habitos.invoke_marcar_dia(id.clone(), 5, true);
    let alongar = uso.habito("Alongar");
    assert_eq!((alongar.feito_hoje, alongar.sequencia, alongar.feitos), (true, 2, 0b1100000));
    // Hoje é segunda.
    assert_eq!(habitos.get_letras().iter().collect::<Vec<_>>(), ["T", "Q", "Q", "S", "S", "D", "S"]);

    habitos.invoke_marcar(id.clone(), false);
    let alongar = uso.habito("Alongar");
    assert_eq!((alongar.feito_hoje, alongar.sequencia, alongar.recorde), (false, 1, 1));
    habitos.invoke_excluir(id);
    assert_eq!(habitos.get_lista().row_count(), 0);
}

#[test]
fn a_barra_de_rolagem_nao_cobre_os_botoes_da_ponta() {
    let uso = Uso::com_tarefas(&["Uma tarefa entre várias"; 20]);
    uso.criar_habito("Alongar");
    // O lápis dos hábitos vai até a margem direita da janela.
    uso.clicar(400.0, 227.0);
    assert_eq!(uso.vista(), Vista::Habitos);
}

#[test]
fn na_virada_do_dia_a_tarefa_volta_e_o_habito_recomeca() {
    let uso = Uso::com_tarefas(&["Postar"]);
    uso.tarefas().invoke_escolher_repeticao(uso.id("Postar"), 1);
    uso.tarefas().invoke_alternar(uso.id("Postar"), true);
    uso.criar_habito("Alongar");
    uso.habitos().invoke_marcar(uso.habito("Alongar").id, true);
    uso.app.virar_o_dia().unwrap();
    assert!(uso.pendentes().is_empty() && uso.habito("Alongar").feito_hoje);

    uso.hora.set(uso.hora.get() + DIA);
    uso.app.virar_o_dia().unwrap();
    assert_eq!(uso.pendentes(), ["Postar"]);
    let alongar = uso.habito("Alongar");
    assert_eq!((alongar.feito_hoje, alongar.sequencia), (false, 1));
    assert_eq!(uso.tarefas().get_repeticoes().row_data(3).unwrap(), "Toda terça");
}

#[test]
fn renomear_grava_ao_sair_do_campo_e_desfaz_com_esc() {
    let uso = Uso::novo();
    uso.criar_projeto("Casa");
    uso.criar_projeto("Estúdio");
    let nomes = || uso.projetos().get_lista().iter().map(|p| p.nome.to_string()).collect::<Vec<_>>();
    let escrever_no_primeiro = |nome: &str| {
        uso.ir(Vista::Projetos);
        uso.app.principal.global::<Teclado>().set_destino(Destino::NovoProjeto);
        uso.desenhar();
        // Adicionar, a cor e o nome do primeiro projeto.
        uso.tab(3);
        uso.com(&[Key::Control], "a");
        uso.digitar(nome);
        assert_eq!(uso.app.principal.global::<Edicao>().get_id(), uso.projeto(&nomes()[0]));
    };

    escrever_no_primeiro("Reforma");
    uso.apertar(Key::Escape);
    uso.ctrl("1");
    assert_eq!(nomes(), ["Casa", "Estúdio"]);

    escrever_no_primeiro("Ateliê");
    uso.apertar(Key::Return);
    assert_eq!(nomes(), ["Ateliê", "Estúdio"]);

    // Trocar de tela com o nome pela metade também grava.
    escrever_no_primeiro("Bazar");
    uso.ctrl("1");
    assert_eq!(nomes(), ["Bazar", "Estúdio"]);

    // E fechar a janela também.
    escrever_no_primeiro("Aluguel");
    uso.app.principal.window().dispatch_event(WindowEvent::CloseRequested);
    assert_eq!(nomes(), ["Aluguel", "Estúdio"]);
    uso.app.principal.show().unwrap();

    escrever_no_primeiro("Estúdio");
    uso.apertar(Key::Tab);
    assert_eq!(nomes(), ["Aluguel", "Estúdio"]);
    assert!(!uso.app.principal.get_erro().is_empty());
}
