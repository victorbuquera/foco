//! O app inteiro, usado pelo teclado em janelas que não aparecem.

use std::sync::atomic::{AtomicU32, Ordering};

use slint::platform::software_renderer::{MinimalSoftwareWindow, RepaintBufferType};
use slint::platform::{
    Key, Platform, PointerEventButton, WindowAdapter, WindowEvent, set_platform, update_timers_and_animations,
};
use slint::{LogicalPosition, PhysicalSize, PlatformError, SharedString, Window};

use foco::comandos::Repeticao;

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
        // A maioria dos testes é da coluna das tarefas, sozinha na janela.
        foco.executar(Comando::DefinirPainelAberto { aberto: false }).unwrap();
        let app = App::novo(foco, instancia).unwrap();
        app.principal.window().set_size(PhysicalSize::new(420, 740));
        app.flutuante.window().set_size(PhysicalSize::new(472, 92));
        app.pilula.window().set_size(PhysicalSize::new(340, 96));
        app.aviso.window().set_size(PhysicalSize::new(384, 140));
        app.anotar.window().set_size(PhysicalSize::new(520, 104));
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
        self.fazer(Comando::CriarTarefa { titulo: titulo.into(), projeto_id, depois: false });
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
        for janela in self.janelas() {
            if janela.is_visible() {
                janela.take_snapshot().unwrap();
            }
        }
        update_timers_and_animations();
    }

    fn janelas(&self) -> [&Window; 5] {
        let app = &self.app;
        [app.principal.window(), app.flutuante.window(), app.pilula.window(), app.aviso.window(), app.anotar.window()]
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
        let janela = self.app.principal.window();
        for letra in texto.chars() {
            let text = SharedString::from(letra);
            janela.dispatch_event(WindowEvent::KeyPressed { text: text.clone() });
            janela.dispatch_event(WindowEvent::KeyReleased { text });
        }
        self.desenhar();
    }

    fn clicar(&self, x: f32, y: f32) {
        let (position, button) = (LogicalPosition::new(x, y), PointerEventButton::Left);
        let janela = self.app.principal.window();
        janela.dispatch_event(WindowEvent::PointerMoved { position });
        janela.dispatch_event(WindowEvent::PointerPressed { position, button });
        janela.dispatch_event(WindowEvent::PointerReleased { position, button });
        self.desenhar();
    }

    /// Se há um cursor de texto nesta altura da janela. Nenhuma letra tem uma coluna clara tão alta.
    fn mostra_o_cursor(&self, meio: usize) -> bool {
        let foto = self.app.principal.window().take_snapshot().unwrap();
        let linhas: Vec<_> = foto.as_slice().chunks(foto.width() as usize).skip(meio - 7).take(14).collect();
        (0..linhas[0].len()).any(|x| linhas.iter().all(|linha| linha[x].r > 200))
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
        self.app.pendentes.iter().chain(self.app.depois.iter()).chain(self.app.concluidas.iter()).collect()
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

    fn subtarefas(&self, tarefa: &str) -> Vec<String> {
        self.tarefa(tarefa).subtarefas.iter().map(|sub| sub.titulo.into()).collect()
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
        assert_eq!(uso.subtarefas("Casamento"), ["Tratar", "Separar"]);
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
    assert_eq!(uso.subtarefas("Ensaio"), ["Separar", "Tratar"]);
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
fn f2_renomeia_a_tarefa_escolhida_sem_abrir_o_cartao() {
    let uso = Uso::com_tarefas(&["Editar", "Exportar"]);
    uso.apertar(Key::DownArrow);
    uso.apertar(Key::F2);
    uso.digitar(" o álbum");
    uso.apertar(Key::Return);
    assert_eq!(uso.pendentes(), ["Editar o álbum", "Exportar"]);
    assert_eq!(uso.tarefas().get_aberta(), "");

    // O teclado volta para a lista, na mesma tarefa.
    assert_eq!(uso.escolhida(), "Editar o álbum");
    uso.apertar(Key::Space);
    assert_eq!(uso.pendentes(), ["Exportar"]);

    uso.tarefas().set_mostrar_concluidas(true);
    uso.apertar(Key::DownArrow);
    uso.apertar(Key::F2);
    uso.digitar(" da Ana");
    uso.apertar(Key::Return);
    assert_eq!(uso.concluidas(), ["Editar o álbum da Ana"]);
}

#[test]
fn f2_renomeia_a_subtarefa_escolhida() {
    let uso = Uso::com_tarefas(&["Casamento"]);
    uso.criar_subtarefa("Casamento", "Separar");
    uso.criar_subtarefa("Casamento", "Tratar");
    uso.apertar(Key::DownArrow);
    uso.apertar(Key::Return);
    uso.apertar(Key::DownArrow);
    uso.apertar(Key::DownArrow);
    uso.apertar(Key::F2);
    uso.digitar(" as fotos");
    uso.apertar(Key::Return);
    assert_eq!(uso.pendentes(), ["Casamento"]);
    assert_eq!(uso.subtarefas("Casamento"), ["Separar", "Tratar as fotos"]);
    assert_eq!(uso.escolhida(), "Tratar as fotos");
}

#[test]
fn f2_sem_ninguem_escolhido_vale_para_o_cartao_aberto() {
    let uso = Uso::com_tarefas(&["Editar", "Exportar"]);
    uso.apertar(Key::F2);
    uso.clicar(100.0, 336.0);
    uso.apertar(Key::F2);
    uso.digitar(" hoje");
    uso.apertar(Key::Return);
    assert_eq!(uso.pendentes(), ["Editar", "Exportar hoje"]);
}

#[test]
fn clicar_no_titulo_abre_o_cartao_e_depois_renomeia() {
    let uso = Uso::com_tarefas(&["Editar"]);
    uso.criar_subtarefa("Editar", "Separar");
    uso.clicar(100.0, 269.0);
    assert_eq!(uso.tarefas().get_aberta(), uso.id("Editar"));

    // O cursor fica onde se clicou: antes da primeira letra e, na subtarefa, depois da última.
    uso.clicar(75.0, 269.0);
    uso.digitar("Não ");
    uso.apertar(Key::Return);
    uso.clicar(200.0, 318.0);
    uso.digitar(" as fotos");
    uso.apertar(Key::Return);
    assert_eq!(uso.pendentes(), ["Não Editar"]);
    assert_eq!(uso.subtarefas("Não Editar"), ["Separar as fotos"]);
    assert_eq!(uso.tarefas().get_aberta(), uso.id("Não Editar"));
}

#[test]
fn clicar_ao_lado_do_titulo_fecha_o_cartao() {
    let uso = Uso::com_tarefas(&["Editar"]);
    uso.clicar(100.0, 276.0);
    assert_eq!(uso.tarefas().get_aberta(), uso.id("Editar"));
    uso.clicar(200.0, 276.0);
    assert_eq!(uso.tarefas().get_aberta(), "");
}

#[test]
fn clicar_num_titulo_tira_o_teclado_da_outra_tarefa() {
    let uso = Uso::com_tarefas(&["Editar", "Exportar"]);
    uso.clicar(100.0, 276.0);
    uso.apertar(Key::DownArrow);
    assert_eq!(uso.escolhida(), "Exportar");
    uso.clicar(100.0, 276.0);
    uso.apertar(Key::Return);
    assert_eq!(uso.escolhida(), "");
    uso.apertar(Key::Space);
    assert_eq!(uso.pendentes(), ["Editar", "Exportar"]);

    // As setas continuam de onde se clicou.
    uso.apertar(Key::DownArrow);
    assert_eq!(uso.escolhida(), "Exportar");
}

#[test]
fn o_menu_da_tarefa_renomeia() {
    let uso = Uso::com_tarefas(&["Editar", "Exportar"]);
    let renomear_pelo_menu = |y: f32| {
        let janela = uso.app.principal.window();
        let (position, button) = (LogicalPosition::new(100.0, y), PointerEventButton::Right);
        janela.dispatch_event(WindowEvent::PointerPressed { position, button });
        janela.dispatch_event(WindowEvent::PointerReleased { position, button });
        uso.desenhar();
        uso.apertar(Key::DownArrow);
        uso.apertar(Key::Return);
    };
    renomear_pelo_menu(276.0);
    uso.digitar(" o álbum");
    // Pedir de novo não atrapalha. O menu do Windows, ao contrário do daqui, nem tira o foco do campo.
    uso.tarefas().invoke_renomear(uso.id("Editar"));
    uso.desenhar();
    uso.digitar(" da Ana");
    // Ir para a outra grava esta.
    renomear_pelo_menu(336.0);
    assert_eq!(uso.pendentes(), ["Editar o álbum da Ana", "Exportar"]);
    uso.digitar(" tudo");
    uso.apertar(Key::Return);
    assert_eq!(uso.pendentes(), ["Editar o álbum da Ana", "Exportar tudo"]);
    assert_eq!(uso.tarefas().get_aberta(), "");
}

#[test]
fn esc_e_titulo_em_branco_deixam_a_tarefa_como_estava() {
    let uso = Uso::com_tarefas(&["Editar"]);
    uso.apertar(Key::DownArrow);
    uso.apertar(Key::F2);
    uso.digitar(" o álbum");
    uso.apertar(Key::Escape);
    assert_eq!(uso.pendentes(), ["Editar"]);
    assert_eq!(uso.escolhida(), "Editar", "o Esc só sai do campo");

    uso.apertar(Key::F2);
    uso.ctrl("a");
    uso.apertar(Key::Delete);
    uso.apertar(Key::Return);
    assert_eq!(uso.pendentes(), ["Editar"]);
    assert!(!uso.app.principal.get_erro().is_empty());

    uso.apertar(Key::F2);
    uso.digitar(" tudo");
    uso.apertar(Key::Return);
    assert_eq!(uso.pendentes(), ["Editar tudo"]);
    assert!(uso.app.principal.get_erro().is_empty());
}

#[test]
fn sair_do_titulo_de_qualquer_jeito_grava_o_que_foi_escrito() {
    let saidas: [(&str, fn(&Uso)); 10] = [
        ("Tab", |uso| uso.apertar(Key::Tab)),
        ("um lugar vazio", |uso| uso.clicar(200.0, 700.0)),
        ("outra tela", |uso| uso.ctrl("2")),
        ("outra janela", |uso| {
            uso.app.principal.window().dispatch_event(WindowEvent::WindowActiveChanged(false));
        }),
        ("fechar a janela", |uso| uso.app.principal.window().dispatch_event(WindowEvent::CloseRequested)),
        ("outro campo", |uso| uso.clicar(160.0, 180.0)),
        ("a seta do cartão", |uso| uso.clicar(382.0, 336.0)),
        ("concluir", |uso| uso.clicar(58.0, 336.0)),
        ("outro projeto", |uso| uso.filtrar("Estúdio")),
        ("excluir a vizinha", |uso| {
            uso.fazer(Comando::ExcluirTarefa { id: uso.id("Exportar").into() });
        }),
    ];
    for aberto in [false, true] {
        for (saida, sair) in saidas {
            let uso = Uso::novo();
            uso.criar_projeto("Estúdio");
            for titulo in ["Exportar", "Editar"] {
                uso.criar(titulo, None);
            }
            uso.apertar(Key::DownArrow);
            uso.apertar(Key::DownArrow);
            if aberto {
                uso.apertar(Key::Return);
            }
            uso.apertar(Key::F2);
            uso.digitar(" o álbum");
            sair(&uso);
            uso.desenhar();
            uso.filtrar("");
            let titulos: Vec<_> = uso.todas().into_iter().map(|tarefa| tarefa.titulo).collect();
            assert!(titulos.iter().any(|t| t == "Editar o álbum"), "{saida}, aberto: {aberto}: {titulos:?}");
        }
    }
}

#[test]
fn o_titulo_novo_aparece_no_timer_das_duas_janelas() {
    let uso = Uso::com_tarefas(&["Editar"]);
    uso.apertar(Key::DownArrow);
    uso.ctrl(Key::Return);
    let timers = || {
        let principal = uso.app.principal.global::<Timer>().get_estado().tarefa;
        [principal, uso.app.flutuante.global::<Timer>().get_estado().tarefa]
    };
    uso.apertar(Key::F2);
    uso.digitar(" o álbum");
    uso.apertar(Key::Return);
    assert_eq!(timers(), ["Editar o álbum"; 2]);

    // Entrar no modo foco no meio da escrita também grava.
    uso.apertar(Key::F2);
    uso.digitar(" da Ana");
    uso.ctrl("m");
    assert!(uso.app.flutuante.window().is_visible());
    assert_eq!(timers(), ["Editar o álbum da Ana"; 2]);
}

#[test]
fn na_volta_de_outra_janela_o_titulo_continua_aberto() {
    let uso = Uso::com_tarefas(&["Editar"]);
    let janela = uso.app.principal.window();
    uso.apertar(Key::DownArrow);
    uso.apertar(Key::F2);
    uso.digitar(" o álbum");
    for ativa in [false, true] {
        janela.dispatch_event(WindowEvent::WindowActiveChanged(ativa));
        uso.desenhar();
    }
    uso.digitar(" da Ana");
    uso.apertar(Key::Return);
    assert_eq!(uso.pendentes(), ["Editar o álbum da Ana"]);
    assert_eq!(uso.escolhida(), "Editar o álbum da Ana");
}

#[test]
fn o_titulo_nao_vai_para_quem_tomou_o_lugar_da_linha() {
    let uso = Uso::com_tarefas(&["Casamento"]);
    for titulo in ["Separar", "Tratar", "Enviar"] {
        uso.criar_subtarefa("Casamento", titulo);
    }
    uso.clicar(100.0, 269.0);
    uso.clicar(200.0, 350.0);
    uso.digitar(" as fotos");
    // Conclui a de cima, e as de baixo sobem.
    uso.clicar(76.0, 318.0);
    uso.digitar(" x");
    uso.apertar(Key::Return);
    assert_eq!(uso.subtarefas("Casamento"), ["Tratar as fotos", "Enviar", "Separar"]);
}

#[test]
fn a_virada_do_dia_e_o_timer_gravam_o_titulo_aberto() {
    let uso = Uso::com_tarefas(&["Regar as plantas", "Editar"]);
    let regar = Comando::DefinirRepeticao {
        tarefa_id: uso.id("Regar as plantas").into(),
        repeticao: Some(Repeticao::DiasDaSemana((0..7).collect())),
    };
    uso.fazer(regar);
    uso.apertar(Key::DownArrow);
    uso.apertar(Key::Space);
    uso.apertar(Key::F2);
    uso.digitar(" o álbum");
    // A que se repete volta para cima da que está sendo escrita.
    uso.hora.set(uso.hora.get() + DIA);
    uso.app.virar_o_dia().unwrap();
    uso.desenhar();
    assert_eq!(uso.pendentes(), ["Regar as plantas", "Editar o álbum"]);
    uso.digitar("x");
    uso.apertar(Key::Return);
    assert_eq!(uso.pendentes(), ["Regar as plantas", "Editar o álbum"]);

    uso.fazer(Comando::IniciarCronometro { tarefa_id: uso.id("Regar as plantas").into() });
    uso.apertar(Key::DownArrow);
    uso.apertar(Key::UpArrow);
    uso.apertar(Key::F2);
    uso.digitar(" da sala");
    uso.app.principal.global::<Timer>().invoke_concluir_tarefa();
    uso.desenhar();
    assert_eq!(uso.pendentes(), ["Editar o álbum"]);
    assert_eq!(uso.concluidas(), ["Regar as plantas da sala"]);
}

#[test]
fn o_espaco_do_fim_continua_no_campo_na_volta_de_outra_janela() {
    let uso = Uso::com_tarefas(&["Editar"]);
    let janela = uso.app.principal.window();
    uso.apertar(Key::DownArrow);
    uso.apertar(Key::F2);
    uso.digitar(" o álbum ");
    for ativa in [false, true] {
        janela.dispatch_event(WindowEvent::WindowActiveChanged(ativa));
        uso.desenhar();
    }
    uso.digitar("da Ana");
    uso.apertar(Key::Return);
    assert_eq!(uso.pendentes(), ["Editar o álbum da Ana"]);
}

#[test]
fn f2_traz_para_a_tela_o_titulo_que_estava_fora_dela() {
    let titulos: Vec<_> = (1..=20).map(|numero| format!("Tarefa {numero}")).collect();
    let uso = Uso::com_tarefas(&titulos.iter().map(String::as_str).collect::<Vec<_>>());
    let janela = uso.app.principal.window();
    uso.clicar(100.0, 276.0);
    let (position, delta_x, delta_y) = (LogicalPosition::new(200.0, 400.0), 0.0, -2000.0);
    janela.dispatch_event(WindowEvent::PointerScrolled { position, delta_x, delta_y });
    uso.desenhar();
    uso.apertar(Key::F2);
    // A lista desliza até lá.
    std::thread::sleep(Duration::from_millis(400));
    uso.digitar("m");
    // O cabeçalho do cartão aparece inteiro, encostado no alto da lista.
    assert!(uso.mostra_o_cursor(210 + 26));
}

#[test]
fn os_atalhos_continuam_quando_o_cartao_com_o_foco_some() {
    let escolher = |uso: &Uso| uso.apertar(Key::DownArrow);
    let casos: [(&str, fn(&Uso)); 3] = [
        ("título", |uso| uso.apertar(Key::F2)),
        ("subtarefa nova", |uso| uso.com(&[Key::Control, Key::Shift], "N")),
        ("botão", |uso| {
            // Do campo da subtarefa nova ao botão de excluir.
            uso.com(&[Key::Control, Key::Shift], "N");
            uso.tab(1);
        }),
    ];
    // O das concluídas some quando a lista delas se fecha.
    let uso = Uso::com_tarefas(&["Mercado"]);
    escolher(&uso);
    uso.apertar(Key::Space);
    uso.clicar(60.0, 370.0);
    assert!(uso.tarefas().get_mostrar_concluidas());
    escolher(&uso);
    uso.apertar(Key::F2);
    uso.digitar(" amanhã");
    uso.clicar(60.0, 370.0);
    assert!(!uso.tarefas().get_mostrar_concluidas());
    assert_eq!(uso.concluidas(), ["Mercado amanhã"]);
    uso.ctrl("2");
    assert_eq!(uso.vista(), Vista::Registro);

    for (caso, entrar) in casos {
        let uso = Uso::com_tarefas(&["Mercado"]);
        uso.criar_projeto("Estúdio");
        escolher(&uso);
        entrar(&uso);
        uso.filtrar("Estúdio");
        uso.ctrl("2");
        assert_eq!(uso.vista(), Vista::Registro, "{caso}");
    }

    // O título novo pode não combinar com a busca.
    for saida in [Key::Return, Key::Tab] {
        let uso = Uso::com_tarefas(&["Editar o álbum", "Álbum da família"]);
        uso.ctrl("f");
        uso.digitar("album");
        escolher(&uso);
        uso.apertar(Key::F2);
        uso.ctrl("a");
        uso.digitar("Retocar");
        uso.apertar(saida);
        assert_eq!(uso.pendentes(), ["Álbum da família"]);
        uso.ctrl("2");
        assert_eq!(uso.vista(), Vista::Registro);
    }
}

#[test]
fn escolher_o_projeto_nao_tira_o_foco_da_tarefa_nova() {
    let uso = Uso::com_tarefas(&["Mercado"]);
    uso.criar_projeto("Estúdio");
    uso.ctrl("n");
    uso.digitar("Site");
    uso.filtrar("Estúdio");
    uso.apertar(Key::Return);
    assert_eq!(uso.pendentes(), ["Site"]);
}

#[test]
fn os_campos_acompanham_o_cursor_num_texto_comprido() {
    let uso = Uso::com_tarefas(&["Mercado"]);
    let campos: [(&str, usize, fn(&Uso)); 2] = [
        ("tarefa nova", 180, |uso| uso.ctrl("n")),
        ("título", 276, |uso| {
            uso.apertar(Key::DownArrow);
            uso.apertar(Key::F2);
        }),
    ];
    for (campo, meio, entrar) in campos {
        assert!(!uso.mostra_o_cursor(meio), "{campo}: isso não é o cursor");
        entrar(&uso);
        uso.digitar(&"palavra ".repeat(12));
        for letra in ["m", "i", "r", "a"] {
            uso.digitar(letra);
            assert!(uso.mostra_o_cursor(meio), "{campo}: o cursor não aparece depois de {letra}");
        }
    }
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

    uso.criar_habito("Alongar");
    uso.ir(Vista::Habitos);
    uso.clicar(200.0, 218.0);
    uso.digitar(" cedo");
    uso.apertar(Key::Return);
    assert_eq!(uso.habitos().get_lista().row_data(0).unwrap().nome, "Alongar cedo");
}

#[test]
fn a_pasta_do_diario_aparece_nos_ajustes_e_uma_invalida_avisa() {
    let uso = Uso::novo();
    uso.ir(Vista::Ajustes);
    let ajustes = uso.app.principal.global::<Ajustes>();
    assert_eq!(ajustes.get_pasta_do_diario(), "");

    let pasta = std::env::temp_dir();
    ajustes.invoke_pasta_escolhida(pasta.to_string_lossy().as_ref().into());
    assert_eq!(ajustes.get_pasta_do_diario(), pasta.to_string_lossy().as_ref());
    assert_eq!(uso.app.principal.get_erro(), "");

    ajustes.invoke_pasta_escolhida(pasta.join("não existe").to_string_lossy().as_ref().into());
    assert_eq!(ajustes.get_pasta_do_diario(), pasta.to_string_lossy().as_ref());
    assert!(uso.app.principal.get_erro().contains("não existe"));
}

impl Uso {
    fn em_depois(&self) -> Vec<String> {
        self.app.depois.iter().map(|tarefa| tarefa.titulo.into()).collect()
    }

    fn focar(&self, tarefa: &str) {
        self.tarefas().invoke_focar(self.id(tarefa));
        self.desenhar();
    }

    /// O relógio anda e a tela percebe.
    fn passar(&self, ms: i64) {
        self.hora.set(self.hora.get() + ms);
        self.app.atualizar().unwrap();
        self.desenhar();
    }

    fn escolher_a_pilula(&self, pilula: bool) {
        self.app.principal.global::<Ajustes>().invoke_escolher_timer(pilula);
        self.desenhar();
    }

    fn estado(&self) -> EstadoTimer {
        self.app.principal.global::<Timer>().get_estado()
    }

    fn com_aviso(&self) -> bool {
        self.app.aviso.window().is_visible()
    }
}

#[test]
fn a_exclusao_se_desfaz_pelo_botao_e_pelo_teclado() {
    let uso = Uso::com_tarefas(&["Editar", "Exportar"]);
    uso.criar_subtarefa("Editar", "Capa");
    uso.tarefas().invoke_excluir(uso.id("Editar"));
    uso.desenhar();
    assert_eq!((uso.pendentes(), uso.tarefas().get_excluida().as_str()), (vec!["Exportar".into()], "Editar"));
    // O botão do aviso, embaixo à direita.
    uso.clicar(360.0, 700.0);
    assert_eq!(uso.pendentes(), ["Editar", "Exportar"]);
    assert_eq!(uso.tarefas().get_excluida(), "");

    uso.tarefas().invoke_excluir(uso.id("Capa"));
    uso.desenhar();
    assert!(uso.subtarefas("Editar").is_empty());
    uso.ctrl("z");
    assert_eq!(uso.subtarefas("Editar"), ["Capa"]);
    uso.ctrl("z");
    assert_eq!(uso.app.principal.get_erro(), "", "sem nada para desfazer, não é um erro");
}

#[test]
fn a_barra_do_dia_conta_so_as_de_hoje() {
    let uso = Uso::com_tarefas(&["Editar", "Exportar", "Enviar"]);
    uso.apertar(Key::DownArrow);
    uso.ctrl("d");
    assert_eq!((uso.pendentes(), uso.em_depois()), (vec!["Exportar".into(), "Enviar".into()], vec!["Editar".into()]));
    assert_eq!(uso.escolhida(), "Exportar");
    assert_eq!(uso.projetos().get_pendentes(), 2);

    // Fechada, a parte de Depois fica fora do caminho das setas.
    uso.apertar(Key::DownArrow);
    uso.apertar(Key::DownArrow);
    assert_eq!(uso.escolhida(), "Enviar");
    uso.tarefas().set_mostrar_depois(true);
    uso.apertar(Key::DownArrow);
    assert_eq!(uso.escolhida(), "Editar");
    uso.ctrl("d");
    assert_eq!(uso.pendentes(), ["Exportar", "Enviar", "Editar"]);
}

#[test]
fn as_de_depois_mudam_de_lugar_entre_si() {
    let uso = Uso::com_tarefas(&["A", "B", "C", "D"]);
    for titulo in ["A", "C", "D"] {
        uso.tarefas().invoke_adiar(uso.id(titulo), true);
    }
    assert_eq!(uso.em_depois(), ["A", "C", "D"]);
    uso.tarefas().invoke_mover(uso.id("D"), 0);
    assert_eq!((uso.em_depois(), uso.pendentes()), (vec!["D".into(), "A".into(), "C".into()], vec!["B".into()]));
}

#[test]
fn a_previsao_aparece_ao_lado_do_tempo_real() {
    let uso = Uso::com_tarefas(&["Editar"]);
    let indice = |uso: &Uso| uso.tarefas().get_estimativas().iter().position(|opcao| opcao == "10min").unwrap() as i32;
    uso.tarefas().invoke_escolher_estimativa(uso.id("Editar"), indice(&uso));
    assert_eq!(uso.tarefa("Editar").tempo, "previsto 10min");
    uso.focar("Editar");
    uso.passar(12 * 60_000);
    uso.app.atualizar_tarefas().unwrap();
    let tarefa = uso.tarefa("Editar");
    assert_eq!((tarefa.tempo.as_str(), tarefa.passou_do_previsto), ("12min de 10min", true));
    uso.tarefas().invoke_escolher_estimativa(uso.id("Editar"), 0);
    assert_eq!(uso.tarefa("Editar").tempo, "");
}

#[test]
fn com_o_timer_rodando_habitos_e_projetos_somem() {
    let uso = Uso::com_tarefas(&["Editar"]);
    uso.criar_projeto("Casamentos");
    uso.criar_habito("Ler");
    // O hábito fica na primeira linha da lista.
    uso.clicar(40.0, 227.0);
    assert!(uso.habito("Ler").feito_hoje);
    uso.focar("Editar");
    for y in (150..740).step_by(10) {
        uso.clicar(40.0, y as f32);
    }
    assert!(uso.habito("Ler").feito_hoje, "nenhum clique devia achar o hábito");
}

#[test]
fn no_modo_foco_da_para_continuar_sem_sair_dele() {
    for pilula in [false, true] {
        let uso = Uso::com_tarefas(&["Editar", "Exportar"]);
        uso.escolher_a_pilula(pilula);
        uso.focar("Editar");
        let timer = uso.app.pilula.global::<Timer>();
        timer.invoke_entrar_no_modo_foco();
        let no_modo_foco = || {
            let visiveis = [uso.app.flutuante.window().is_visible(), uso.app.pilula.window().is_visible()];
            assert_eq!(visiveis, [!pilula, pilula]);
            assert!(!uso.app.principal.window().is_visible());
        };
        uso.passar(HORA);
        no_modo_foco();
        assert_eq!((uso.fase(), uso.estado().proxima.as_str()), (Fase::Completa, "Exportar"));

        timer.invoke_mais_cinco();
        no_modo_foco();
        assert_eq!((uso.fase(), uso.estado().minutos.as_str()), (Fase::Rodando, "05"));
        assert_eq!(uso.estado().tarefa, "Editar");
        uso.passar(HORA);

        timer.invoke_ir_para_a_proxima();
        no_modo_foco();
        assert_eq!((uso.fase(), uso.estado().tarefa.as_str()), (Fase::Rodando, "Exportar"));
        assert_eq!(uso.estado().tipo, Tipo::Pomodoro);

        timer.invoke_concluir_tarefa();
        no_modo_foco();
        let estado = uso.estado();
        assert_eq!((estado.fase, estado.concluida, estado.mais_cinco), (Fase::Completa, true, false));
        assert_eq!(estado.proxima, "Editar");

        timer.invoke_dispensar();
        assert!(uso.app.principal.window().is_visible());
        assert!(!uso.app.no_modo_foco());
    }
}

#[test]
fn mais_cinco_minutos_nao_mudam_o_focar_de_novo() {
    let uso = Uso::com_tarefas(&["Editar"]);
    uso.focar("Editar");
    uso.passar(HORA);
    uso.app.mais_cinco();
    uso.passar(HORA);
    assert_eq!(uso.app.principal.get_pomodoros_hoje(), 1);
    uso.app.principal.global::<Timer>().invoke_repetir();
    assert_eq!((uso.estado().tipo, uso.estado().minutos.as_str()), (Tipo::Pomodoro, "25"));
}

#[test]
fn o_aviso_aparece_com_o_foco_fechado_e_some_com_a_resposta() {
    let uso = Uso::com_tarefas(&["Editar"]);
    uso.focar("Editar");
    uso.app.principal.hide().unwrap();
    uso.passar(24 * 60_000);
    assert!(!uso.com_aviso());
    uso.passar(60_000);
    assert!(uso.com_aviso());
    uso.app.aviso.global::<Timer>().invoke_mais_cinco();
    uso.passar(1_000);
    assert!(!uso.com_aviso());
    uso.passar(HORA);
    assert!(uso.com_aviso());
    uso.app.aviso.invoke_fechar();
    uso.passar(1_000);
    assert!(!uso.com_aviso(), "fechado, o mesmo aviso não volta");
}

#[test]
fn concluir_a_tarefa_no_modo_foco_nao_avisa() {
    let uso = Uso::com_tarefas(&["Editar", "Exportar"]);
    uso.focar("Editar");
    uso.app.entrar_no_modo_foco().unwrap();
    uso.app.flutuante.global::<Timer>().invoke_concluir_tarefa();
    uso.passar(1_000);
    assert!(!uso.com_aviso());
}

#[test]
fn a_ausencia_pausa_e_diz_a_que_horas_foi() {
    let uso = Uso::com_tarefas(&["Editar"]);
    uso.focar("Editar");
    uso.passar(12 * 60_000);
    uso.app.pausar_por_ausencia(6 * 60_000).unwrap();
    uso.desenhar();
    assert_eq!((uso.fase(), uso.estado().minutos.as_str()), (Fase::Pausada, "19"));
    let saida = uso.hora.get() - 6 * 60_000 - uso.app.hoje.borrow().inicio;
    assert!(uso.com_aviso());
    assert_eq!(uso.app.aviso.get_saida(), horario(saida));
    uso.app.aviso.global::<Timer>().invoke_retomar();
    uso.passar(1_000);
    assert_eq!((uso.fase(), uso.com_aviso()), (Fase::Rodando, false));
}

#[test]
fn anotar_poe_a_tarefa_em_hoje_ou_em_depois() {
    let uso = Uso::novo();
    let janela = uso.app.anotar.window();
    for (modificadores, texto) in [(&[][..], "a"), (&[Key::Control], "b")] {
        uso.app.anotar.invoke_chamada();
        assert!(janela.is_visible());
        uso.desenhar();
        uso.apertar_em(janela, Key::Return);
        assert!(janela.is_visible(), "em branco, continua esperando");
        uso.apertar_em(janela, texto);
        uso.com_em(janela, modificadores, Key::Return);
        assert!(!janela.is_visible());
        assert_eq!(uso.app.anotar.get_texto(), "");
    }
    assert_eq!((uso.pendentes(), uso.em_depois()), (vec!["a".into()], vec!["b".into()]));

    uso.app.anotar.invoke_chamada();
    uso.desenhar();
    uso.apertar_em(janela, "c");
    uso.apertar_em(janela, Key::Escape);
    assert!(!janela.is_visible());
    assert_eq!(uso.app.anotar.get_texto(), "c", "o que foi escrito espera a próxima vez");
}

impl Uso {
    /// A janela inteira, com as tarefas à esquerda e o painel à direita.
    fn com_painel(titulos: &[&str]) -> Self {
        let uso = Self::com_tarefas(titulos);
        uso.app.mostrar_painel(true);
        uso.app.principal.window().set_size(PhysicalSize::new(1540, 984));
        uso.desenhar();
        uso
    }

    fn painel(&self) -> DadosDoPainel<'_> {
        self.app.principal.global::<DadosDoPainel>()
    }

    /// Foca na tarefa por alguns minutos e encerra.
    fn trabalhar(&self, tarefa: &str, minutos: i64) {
        self.focar(tarefa);
        self.passar(minutos * 60_000);
        self.fazer(Comando::EncerrarSessao);
    }

    fn usar(&self, programa: &str, minutos: i64) {
        // O que passa muito tempo sem leitura não conta: o Foco podia estar fechado.
        for _ in 0..minutos * 12 {
            let (programa, titulo) = (programa.into(), programa.into());
            self.app.foco.executar(Comando::RegistrarJanela { programa, titulo, parado_ms: 0 }).unwrap();
            self.hora.set(self.hora.get() + 5_000);
        }
        self.app.atualizar_tudo().unwrap();
        self.desenhar();
    }

    /// Espera a lista deslizar.
    fn esperar(&self, ms: u64) {
        for _ in 0..ms / 20 {
            std::thread::sleep(Duration::from_millis(20));
            self.desenhar();
        }
    }
}

#[test]
fn ctrl_3_mostra_e_recolhe_o_painel_na_mesma_janela() {
    let uso = Uso::com_tarefas(&["Editar"]);
    let janela = uso.app.principal.window();
    let largura = || janela.size().width;
    // Cabe em qualquer monitor: o de quem roda os testes também limita a janela.
    let estreita = PhysicalSize::new(420, 500);
    janela.set_size(estreita);
    uso.ctrl("3");
    assert!(uso.app.principal.get_painel());
    assert!(largura() > 900, "a janela cresce para os dois caberem");
    let aberta = largura();
    uso.ctrl("3");
    assert!(!uso.app.principal.get_painel());
    assert_eq!(janela.size(), estreita, "volta ao tamanho que o usuário tinha deixado");
    uso.ctrl("3");
    assert_eq!(largura(), aberta);

    let Resposta::Ajustes(ajustes) = uso.app.foco.executar(Comando::ConsultarAjustes).unwrap() else { panic!() };
    assert!(ajustes.painel_aberto);
}

#[test]
fn com_o_painel_as_tarefas_continuam_do_mesmo_tamanho() {
    let uso = Uso::com_painel(&["Editar"]);
    // O botão de abrir o cartão, na ponta direita da coluna de 420.
    uso.clicar(383.0, 276.0);
    assert_eq!(uso.tarefas().get_aberta(), uso.id("Editar"));
    uso.app.principal.window().set_size(PhysicalSize::new(900, 700));
    uso.desenhar();
    uso.clicar(383.0, 276.0);
    assert_eq!(uso.tarefas().get_aberta(), "");
}

#[test]
fn o_painel_acompanha_as_tarefas_na_hora() {
    let uso = Uso::com_painel(&["Editar"]);
    uso.trabalhar("Editar", 20);
    let linhas: Vec<_> = uso.painel().get_tarefas().iter().collect();
    assert_eq!(linhas.len(), 1);
    assert_eq!((linhas[0].id.clone(), linhas[0].tempo.as_str()), (uso.id("Editar"), "20min"));
    uso.tarefas().invoke_alternar(uso.id("Editar"), true);
    assert!(uso.painel().get_tarefas().row_data(0).unwrap().concluida);
    assert_eq!(uso.painel().get_hoje().tarefas_feitas, 1);
}

#[test]
fn escondido_o_painel_nao_consulta_e_volta_atualizado() {
    let uso = Uso::com_painel(&["Editar"]);
    uso.focar("Editar");
    uso.ctrl("m");
    uso.hora.set(uso.hora.get() + 10 * 60_000);
    uso.app.atualizar_quadro().unwrap();
    assert_eq!(uso.painel().get_tarefas().row_count(), 0);
    uso.app.abrir().unwrap();
    assert_eq!(uso.painel().get_tarefas().row_data(0).unwrap().tempo, "10min");
}

#[test]
fn a_tarefa_do_painel_se_abre_mesmo_escondida_na_lista() {
    let uso = Uso::com_painel(&["Editar", "Exportar", "Enviar"]);
    uso.criar_projeto("Casamentos");
    uso.criar("Álbum", Some("Casamentos"));
    uso.tarefas().invoke_adiar(uso.id("Exportar"), true);
    uso.tarefas().invoke_alternar(uso.id("Enviar"), true);
    let (editar, exportar, enviar) = (uso.id("Editar"), uso.id("Exportar"), uso.id("Enviar"));

    uso.filtrar("Casamentos");
    uso.ctrl("f");
    uso.digitar("alb");
    uso.ir(Vista::Registro);
    uso.tarefas().invoke_mostrar(editar.clone());
    uso.desenhar();
    assert_eq!((uso.vista(), uso.tarefas().get_aberta()), (Vista::Hoje, editar));
    assert_eq!((uso.tarefas().get_busca().as_str(), uso.tarefas().get_buscando()), ("", false));
    assert_eq!(uso.projetos().get_filtro(), "");
    assert_eq!(uso.pendentes(), ["Editar", "Álbum"]);

    uso.tarefas().invoke_mostrar(exportar.clone());
    assert!(uso.tarefas().get_mostrar_depois());
    assert_eq!(uso.tarefas().get_aberta(), exportar);
    uso.tarefas().invoke_mostrar(enviar.clone());
    assert!(uso.tarefas().get_mostrar_concluidas());
    assert_eq!(uso.tarefas().get_aberta(), enviar);

    uso.filtrar("Casamentos");
    uso.tarefas().invoke_mostrar(uso.id("Álbum"));
    assert_eq!(uso.projetos().get_filtro(), uso.projeto("Casamentos"), "à vista, o filtro fica");
}

#[test]
fn a_lista_rola_ate_a_tarefa_aberta_pelo_painel() {
    let titulos: Vec<_> = (1..=30).map(|numero| format!("Tarefa {numero}")).collect();
    let uso = Uso::com_painel(&titulos.iter().map(String::as_str).collect::<Vec<_>>());
    uso.criar_projeto("Casamentos");
    uso.criar("Álbum", Some("Casamentos"));
    // Fora a etiqueta do alto da lista, a bolinha do projeto só aparece no cartão dela, o último.
    let a_vista = || {
        let foto = uso.app.principal.window().take_snapshot().unwrap();
        let mut linhas = foto.as_slice().chunks(foto.width() as usize).skip(300);
        linhas.any(|linha| linha[..420].iter().any(|ponto| (ponto.r, ponto.g, ponto.b) == (0x98, 0x87, 0xef)))
    };
    assert!(!a_vista());
    uso.tarefas().invoke_mostrar(uso.id("Álbum"));
    uso.esperar(600);
    assert_eq!(uso.tarefas().get_procurada(), "");
    assert!(a_vista());
}

#[test]
fn o_app_do_painel_abre_no_registro_e_a_categoria_nova_corrige_o_grafico() {
    let uso = Uso::com_painel(&[]);
    uso.fazer(Comando::IniciarRastreio);
    uso.usar("Editor de Teste", 10);
    let barra = || uso.painel().get_usos().row_data(0).unwrap();
    assert_eq!((barra().nome.as_str(), barra().classe), ("Editor de Teste", Classe::Neutro));

    uso.app.principal.global::<Navegacao>().invoke_abrir_app(barra().nome, "10min em 7 dias".into(), barra().classe);
    uso.desenhar();
    let registro = uso.app.principal.global::<Registro>();
    assert_eq!((uso.vista(), registro.get_escolhido().as_str()), (Vista::Registro, "Editor de Teste"));
    assert!(registro.invoke_classificar("Editor de Teste".into(), Classe::Trabalho));
    assert_eq!(registro.get_classe_do_escolhido(), Classe::Trabalho);
    assert_eq!(barra().classe, Classe::Trabalho);

    // Dos dias anteriores vem a categoria antiga; a que aparece para mudar é a de agora.
    uso.app.principal.global::<Navegacao>().invoke_abrir_app(barra().nome, "".into(), Classe::Neutro);
    assert_eq!(registro.get_classe_do_escolhido(), Classe::Trabalho);
    uso.ctrl("1");
    assert_eq!(registro.get_escolhido(), "");
}

#[test]
fn sem_regra_o_app_do_painel_mostra_a_categoria_de_hoje() {
    let uso = Uso::com_painel(&[]);
    uso.fazer(Comando::IniciarRastreio);
    uso.usar("Editor de Teste", 10);
    let registro = uso.app.principal.global::<Registro>();
    let abrir = |nome: &str| {
        uso.app.principal.global::<Navegacao>().invoke_abrir_app(nome.into(), "".into(), Classe::Distracao);
        registro.get_classe_do_escolhido()
    };
    assert!(registro.invoke_classificar("Editor de Teste".into(), Classe::Distracao));
    assert_eq!(abrir("Editor de Teste"), Classe::Distracao);
    // Os dias anteriores continuam como distração, mas dali em diante ele é neutro.
    registro.invoke_remover("Editor de Teste".into());
    assert_eq!(registro.get_classe_do_escolhido(), Classe::Neutro);
    assert_eq!(abrir("Editor de Teste"), Classe::Neutro);
    assert_eq!(abrir("App de Ontem"), Classe::Neutro);
}

#[test]
fn iniciar_o_rastreio_pela_bandeja_nao_leva_os_atalhos_do_botao_do_painel() {
    let uso = Uso::com_painel(&[]);
    let teclado = uso.app.principal.global::<Teclado>();
    // Sem tarefas nem apps, só "30 dias" e "7 dias" vêm depois do botão de iniciar.
    for _ in 0..3 {
        uso.com(&[Key::Shift], Key::Backtab);
    }
    assert!(teclado.get_num_botao());
    uso.fazer(Comando::IniciarRastreio);
    uso.desenhar();
    assert!(teclado.get_na_janela());
    uso.ctrl("2");
    assert_eq!(uso.vista(), Vista::Registro);
}

#[test]
fn os_atalhos_continuam_quando_o_painel_some_com_o_foco() {
    let uso = Uso::com_painel(&[]);
    let teclado = uso.app.principal.global::<Teclado>();
    // Para trás, o primeiro botão é o último do painel.
    uso.com(&[Key::Shift], Key::Backtab);
    assert!(teclado.get_num_botao());
    uso.app.mostrar_painel(false);
    uso.desenhar();
    assert!(teclado.get_na_janela());
    uso.ctrl("2");
    assert_eq!(uso.vista(), Vista::Registro);
}

#[test]
fn quando_as_tarefas_do_painel_trocam_de_lugar_o_foco_nao_passa_para_outra() {
    let uso = Uso::com_painel(&["Editar", "Exportar"]);
    uso.trabalhar("Editar", 20);
    uso.trabalhar("Exportar", 10);
    let teclado = uso.app.principal.global::<Teclado>();
    let primeira = || uso.painel().get_tarefas().row_data(0).unwrap().id;
    uso.focar("Exportar");
    uso.com(&[Key::Shift], Key::Backtab);
    uso.passar(5 * 60_000);
    uso.app.atualizar_quadro().unwrap();
    assert_eq!(primeira(), uso.id("Editar"));
    assert!(teclado.get_num_botao(), "sem troca, o foco fica");
    uso.passar(8 * 60_000);
    uso.app.atualizar_quadro().unwrap();
    uso.desenhar();
    assert_eq!(primeira(), uso.id("Exportar"));
    assert!(teclado.get_na_janela());
}
