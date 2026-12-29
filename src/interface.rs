use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::error::Error;
use std::rc::Rc;
use std::time::Duration;

use foco::comandos::{
    Categoria, Comando, Continuacao, Dia, Erro, EstiloDoTimer, Filtro, Foco, Painel, Resposta, Sessao,
    TipoSessao, Trecho,
};
use foco::icone;
use foco::janela::{self, Janela, Observador};
use foco::texto::{duracao_curta, horario, tempo_de_uso};
use slint::{
    CloseRequestResponse, ComponentHandle, Global, Image, LogicalSize, Model, PhysicalPosition, PlatformError,
    SharedPixelBuffer, SharedString, TimerMode, VecModel,
};
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::WindowsAndMessaging::{FLASHW_TIMERNOFG, FLASHW_TRAY, FLASHWINFO, FlashWindowEx};

use crate::atalho;
use crate::instancia::Instancia;
use crate::lista::Hoje;
use crate::lugar::{self, Ponto};
use crate::painel::Quadro;
use crate::pasta;
use crate::presenca::Presenca;

slint::include_modules!();

/// Liga um aviso da tela a uma ação do app: `ouvir!(self, |app, id| app.focar(id))`.
macro_rules! ouvir {
    ($app:expr, |$nome:ident $(, $dado:ident)*| $acao:expr) => {{
        let app = Rc::downgrade($app);
        move |$($dado),*| app.upgrade().map(|$nome| $acao).unwrap_or_default()
    }};
}

mod avisos;
mod organizacao;
mod tarefas;
#[cfg(test)]
mod telas;

const ATUALIZACAO: Duration = Duration::from_millis(250);
const ATUALIZACAO_DO_REGISTRO: Duration = Duration::from_secs(1);
const ATUALIZACAO_DO_QUADRO: Duration = Duration::from_secs(5);
/// Mais espaçada porque percorre o histórico inteiro.
const ATUALIZACAO_DA_SEQUENCIA: Duration = Duration::from_secs(60);
/// Para o resumo sair e a lista se renovar logo depois da meia-noite, com o app aberto.
const VIRADA_DO_DIA: Duration = Duration::from_secs(30);
const MINUTO_MS: i64 = 60_000;
const HORA_MS: i64 = 60 * MINUTO_MS;
const MAIS_MINUTOS: u32 = 5;
/// Um intervalo menor que isto não se vê numa linha de uma hora.
const EMENDA_MS: i64 = 30_000;
const SEGMENTOS_MAXIMO: i64 = 30;
const CANTOS: u32 = 4;
const LADO_DO_ICONE: u32 = 64;
/// Encolhida, em pixels lógicos.
const TAMANHO_DA_PILULA: [f32; 2] = [340.0, 44.0];
/// Em pixels lógicos. Com o painel, o bastante para ver tudo sem rolar.
const TAMANHO_COM_PAINEL: [f32; 2] = [1540.0, 984.0];
const TAMANHO_SEM_PAINEL: [f32; 2] = [420.0, 740.0];

struct App {
    foco: Foco,
    instancia: Instancia,
    observador: Observador,
    principal: JanelaPrincipal,
    /// No modo foco aparece uma destas duas, conforme o estilo.
    flutuante: JanelaFlutuante,
    pilula: JanelaPilula,
    estilo: Cell<EstiloDoTimer>,
    aviso: JanelaAviso,
    anotar: JanelaAnotar,
    /// O programa que estava na frente quando o atalho de anotar foi apertado.
    antes_de_anotar: Cell<HWND>,
    /// O painel com os números de hoje e dos últimos dias.
    quadro: Quadro,
    dias_do_quadro: Cell<u32>,
    /// O tamanho em que o usuário deixou a janela com o painel recolhido e com ele aberto.
    tamanhos: Cell<[Option<LogicalSize>; 2]>,
    bandeja: Bandeja,
    pendentes: Rc<VecModel<ItemTarefa>>,
    depois: Rc<VecModel<ItemTarefa>>,
    concluidas: Rc<VecModel<ItemTarefa>>,
    // Mantidos entre atualizações para a lista não ser recriada e o campo de subtarefa não perder o foco.
    subtarefas: RefCell<HashMap<String, Rc<VecModel<ItemSubtarefa>>>>,
    /// Todas as pendentes, na ordem da lista, inclusive as que o filtro esconde.
    todas: RefCell<Vec<SharedString>>,
    filtro: RefCell<Filtro>,
    repeticoes: Rc<VecModel<SharedString>>,
    projetos: Rc<VecModel<ItemProjeto>>,
    habitos: Rc<VecModel<ItemHabito>>,
    letras: Rc<VecModel<SharedString>>,
    /// Os dias que a tela de hábitos mostra, do mais antigo até hoje.
    dias_dos_habitos: RefCell<Vec<String>>,
    hoje: RefCell<Hoje>,
    /// O dia em que as tarefas e os hábitos foram lidos pela última vez.
    dia_da_lista: RefCell<String>,
    horas: Rc<VecModel<SharedString>>,
    partes: Rc<VecModel<ParteDoDia>>,
    usos: Rc<VecModel<ItemUso>>,
    /// Categoria aberta no editor e os nomes dela.
    categoria: Cell<Categoria>,
    nomes: Rc<VecModel<SharedString>>,
    /// Sessão vista em andamento; se ela terminar sozinha, a tela comemora.
    acompanhada: RefCell<Option<String>>,
    /// A acompanhada acabou porque a tarefa foi concluída no modo foco.
    concluida: Cell<bool>,
    /// As tarefas de "+5 min" e de "Próxima".
    continuacao: RefCell<Option<Continuacao>>,
    presenca: Presenca,
    /// Última sessão de foco iniciada, para o botão de repetir.
    repetir: RefCell<Option<Comando>>,
    posicao_flutuante: Cell<Option<PhysicalPosition>>,
    posicao_pilula: Cell<Option<PhysicalPosition>>,
    /// Cantos acesos no ícone que está na barra de tarefas.
    cantos_acesos: Cell<Option<u32>>,
    rastreando: Cell<Option<bool>>,
    /// O erro na tela é o do resumo, que some quando a gravação voltar a dar certo.
    resumo_falhou: Cell<bool>,
}

pub fn rodar(foco: Foco, instancia: Instancia, na_bandeja: bool) -> Result<(), Box<dyn Error>> {
    let app = App::novo(foco, instancia)?;
    app.ouvir_o_atalho();
    app.gravar_resumos();

    let _relogios = [
        a_cada(&app, ATUALIZACAO, App::atualizar),
        a_cada(&app, ATUALIZACAO_DO_REGISTRO, |app| {
            let no_registro = app.principal.global::<Navegacao>().get_vista() == Vista::Registro;
            if no_registro && app.principal.window().is_visible() {
                app.atualizar_registro()?;
            }
            Ok(())
        }),
        a_cada(&app, ATUALIZACAO_DO_QUADRO, |app| Ok(app.atualizar_quadro()?)),
        a_cada(&app, ATUALIZACAO_DA_SEQUENCIA, |app| Ok(app.atualizar_sequencia()?)),
        a_cada(&app, VIRADA_DO_DIA, |app| {
            app.gravar_resumos();
            app.virar_o_dia()?;
            // O tempo real ao lado do previsto anda junto com a sessão.
            if app.focando() && app.principal.window().is_visible() {
                app.atualizar_tarefas()?;
            }
            Ok(())
        }),
    ];

    if app.principal.get_painel() {
        lugar::centralizar(app.principal.window(), TAMANHO_COM_PAINEL);
    }
    app.bandeja.show()?;
    if !na_bandeja {
        app.mostrar_principal()?;
    }
    slint::run_event_loop()?;
    app.bandeja.hide()?;

    // Com o app fechado ninguém está focando: o tempo só volta a contar quando o usuário continuar.
    match app.foco.executar(Comando::PausarSessao) {
        Ok(_) | Err(Erro::SemSessao) => Ok(()),
        Err(erro) => Err(erro.into()),
    }
}

impl App {
    fn novo(foco: Foco, instancia: Instancia) -> Result<Rc<Self>, Box<dyn Error>> {
        let principal = JanelaPrincipal::new()?;
        let app = Rc::new(App {
            foco,
            instancia,
            observador: Observador::novo(),
            quadro: Quadro::novo(&principal),
            principal,
            flutuante: JanelaFlutuante::new()?,
            pilula: JanelaPilula::new()?,
            estilo: Cell::default(),
            aviso: JanelaAviso::new()?,
            anotar: JanelaAnotar::new()?,
            antes_de_anotar: Cell::default(),
            dias_do_quadro: Cell::new(7),
            tamanhos: Cell::default(),
            bandeja: Bandeja::new()?,
            pendentes: Rc::default(),
            depois: Rc::default(),
            concluidas: Rc::default(),
            subtarefas: RefCell::default(),
            todas: RefCell::default(),
            filtro: RefCell::default(),
            repeticoes: Rc::default(),
            projetos: Rc::default(),
            habitos: Rc::default(),
            letras: Rc::default(),
            dias_dos_habitos: RefCell::default(),
            hoje: RefCell::default(),
            dia_da_lista: RefCell::default(),
            horas: Rc::default(),
            partes: Rc::default(),
            usos: Rc::default(),
            categoria: Cell::new(Categoria::Trabalho),
            nomes: Rc::default(),
            acompanhada: RefCell::default(),
            concluida: Cell::default(),
            continuacao: RefCell::default(),
            presenca: Presenca::nova(),
            repetir: RefCell::default(),
            posicao_flutuante: Cell::default(),
            posicao_pilula: Cell::default(),
            cantos_acesos: Cell::default(),
            rastreando: Cell::default(),
            resumo_falhou: Cell::default(),
        });
        app.ligar_tarefas();
        app.ligar_organizacao();
        app.ligar_registro();
        app.ligar_ajustes();
        app.ligar_quadro();
        app.ligar_janelas();
        app.ligar_avisos();
        ligar_timer(&app, &app.principal);
        ligar_timer(&app, &app.flutuante);
        ligar_timer(&app, &app.pilula);
        ligar_timer(&app, &app.aviso);
        app.atualizar_ajustes()?;
        app.virar_o_dia()?;
        app.atualizar_painel()?;
        Ok(app)
    }

    fn ligar_registro(self: &Rc<Self>) {
        let registro = self.principal.global::<Registro>();
        registro.set_horas(self.horas.clone().into());
        registro.set_partes(self.partes.clone().into());
        registro.set_usos(self.usos.clone().into());
        registro.set_categoria_aberta(self.nomes.clone().into());

        registro.on_abrir(ao_chamar(self, |app| {
            let resultado = app.atualizar_registro();
            app.mostrar_erro(resultado.err());
        }));
        registro.on_alternar_rastreio(ao_chamar(self, App::alternar_rastreio));
        registro.on_abrir_categoria(ouvir!(self, |app, classe| {
            app.categoria.set(categoria(classe));
            let resultado = app.atualizar_categorias();
            app.mostrar_erro(resultado.err());
        }));
        registro.on_classificar(ouvir!(self, |app, nome, classe| {
            app.fazer(Comando::DefinirCategoria { nome: nome.into(), categoria: categoria(classe) })
        }));
        registro.on_procurar_escolhido(ao_chamar(self, |app| {
            let resultado = app.atualizar_categorias();
            app.mostrar_erro(resultado.err());
        }));
        registro.on_remover(ouvir!(self, |app, nome| {
            app.fazer(Comando::RemoverCategoria { nome: nome.into() });
        }));
    }

    fn ligar_ajustes(self: &Rc<Self>) {
        let ajustes = self.principal.global::<Ajustes>();
        ajustes.on_abrir(ao_chamar(self, |app| {
            let resultado = app.atualizar_ajustes();
            app.mostrar_erro(resultado.err());
        }));
        ajustes.on_alternar_inicio(ao_chamar(self, |app| {
            let ligado = !app.principal.global::<Ajustes>().get_iniciar_com_windows();
            app.fazer(Comando::DefinirInicioComWindows { ligado });
        }));
        ajustes.on_escolher_pasta(ao_chamar(self, |app| {
            let atual = app.principal.global::<Ajustes>().get_pasta_do_diario();
            let janela = app.principal.as_weak();
            pasta::escolher(lugar::identificador(app.principal.window()), atual.as_str().into(), move |escolhida| {
                // Só falha quando o app já está fechando.
                let _ = janela.upgrade_in_event_loop(move |janela| match escolhida {
                    Ok(Some(pasta)) => {
                        janela.global::<Ajustes>().invoke_pasta_escolhida(pasta.to_string_lossy().as_ref().into());
                    }
                    Ok(None) => {}
                    Err(erro) => {
                        janela.set_erro(format!("O Windows não abriu a escolha da pasta: {}", erro.message()).into());
                    }
                });
            });
        }));
        ajustes.on_pasta_escolhida(ouvir!(self, |app, pasta| {
            // O resumo que não coube na pasta antiga já sai na nova.
            if app.fazer(Comando::DefinirPastaDoDiario { pasta: pasta.as_str().into() }) {
                app.gravar_resumos();
            }
        }));
        ajustes.on_escolher_timer(ouvir!(self, |app, pilula| {
            let estilo = if pilula { EstiloDoTimer::Pilula } else { EstiloDoTimer::Barrinha };
            app.fazer(Comando::DefinirEstiloDoTimer { estilo });
        }));
        ajustes.on_alternar_resumo(ao_chamar(self, |app| {
            let ligado = !app.principal.global::<Ajustes>().get_resumo_no_obsidian();
            app.fazer(Comando::DefinirResumoNoObsidian { ligado });
        }));
    }

    fn ligar_quadro(self: &Rc<Self>) {
        let dados = self.principal.global::<DadosDoPainel>();
        dados.on_iniciar_rastreio(ao_chamar(self, |app| {
            app.fazer(Comando::IniciarRastreio);
        }));
        dados.on_escolher_periodo(ouvir!(self, |app, dias| {
            app.dias_do_quadro.set(dias.max(1) as u32);
            let resultado = app.atualizar_quadro();
            app.mostrar_erro(resultado.err());
        }));

        self.principal.on_alternar_painel(ao_chamar(self, |app| app.mostrar_painel(!app.principal.get_painel())));
        self.bandeja.on_abrir_painel(ao_chamar(self, |app| match app.abrir() {
            Ok(()) => app.mostrar_painel(true),
            Err(erro) => app.mostrar_erro(Some(erro)),
        }));
    }

    /// Sem nenhuma janela, o app continua na bandeja: o aviso, o rastreio e o atalho precisam dele aberto.
    fn ligar_janelas(self: &Rc<Self>) {
        let app = Rc::downgrade(self);
        self.principal.window().on_close_requested(move || {
            if let Some(app) = app.upgrade() {
                app.principal.global::<Edicao>().invoke_terminar();
            }
            CloseRequestResponse::HideWindow
        });
        for janela in [self.flutuante.window(), self.pilula.window()] {
            let app = Rc::downgrade(self);
            janela.on_close_requested(move || {
                if let Some(app) = app.upgrade() {
                    let resultado = app.sair_do_modo_foco();
                    app.mostrar_erro(resultado.err());
                }
                CloseRequestResponse::KeepWindowShown
            });
        }
        // Se o próprio .slint mudasse `minimized`, o pedido se perderia: com o botão ainda se animando, o Slint
        // vê no Windows que a janela não está minimizada e desfaz a mudança antes de aplicar.
        self.flutuante.on_minimizar(ao_chamar(self, |app| app.flutuante.window().set_minimized(true)));

        self.bandeja.on_abrir(ao_chamar(self, |app| {
            let resultado = app.abrir();
            app.mostrar_erro(resultado.err());
        }));
        self.bandeja.on_alternar_rastreio(ao_chamar(self, App::alternar_rastreio));
        self.bandeja.on_sair(sair);
    }

    fn atualizar(&self) -> Result<(), Box<dyn Error>> {
        if self.instancia.foi_chamada() {
            self.abrir()?;
        }
        for Janela { programa, titulo, parado_ms } in self.observador.novas() {
            self.foco.executar(Comando::RegistrarJanela { programa, titulo, parado_ms })?;
        }
        let janelas = [self.principal.window(), self.flutuante.window(), self.pilula.window()];
        // Com tudo fechado, ainda é preciso avisar que o tempo acabou.
        if self.fase() != Fase::Ociosa || janelas.iter().any(|janela| janela.is_visible()) {
            self.atualizar_painel()?;
        }
        self.cuidar_das_janelas_soltas()?;
        Ok(())
    }

    fn fase(&self) -> Fase {
        self.principal.global::<Timer>().get_estado().fase
    }

    /// O tempo está correndo numa sessão de foco.
    fn focando(&self) -> bool {
        self.fase() == Fase::Rodando && self.principal.global::<Timer>().get_estado().tipo != Tipo::Descanso
    }

    /// Executa o comando, atualiza a tela e mostra o erro, se houver. Devolve se deu certo.
    fn fazer(&self, comando: Comando) -> bool {
        let resultado = self.foco.executar(comando);
        let sucesso = resultado.is_ok();
        self.mostrar_erro(resultado.and_then(|_| self.atualizar_tudo()).err());
        sucesso
    }

    fn atualizar_tudo(&self) -> Result<(), Erro> {
        // As tarefas mostram o nome do projeto e contam os dias a partir de hoje.
        self.atualizar_registro()
            .and_then(|_| self.atualizar_projetos())
            .and_then(|_| self.atualizar_tarefas())
            .and_then(|_| self.atualizar_habitos())
            .and_then(|_| self.atualizar_painel())
            .and_then(|_| self.atualizar_categorias())
            .and_then(|_| self.atualizar_ajustes())
            .and_then(|_| self.atualizar_quadro())
            .and_then(|_| self.atualizar_sequencia())
    }

    fn mostrar_erro(&self, erro: Option<impl ToString>) {
        let erro = SharedString::from(erro.map(|erro| erro.to_string()).unwrap_or_default());
        self.principal.set_erro(erro);
    }

    /// Começar outra sessão encerra a que estiver aberta; o tempo já feito fica gravado.
    fn focar(&self, comando: Comando) {
        self.encerrar_aberta();
        if self.fazer(comando.clone()) {
            self.repetir.replace(Some(comando));
        }
    }

    /// Um bloco curto na mesma tarefa. Não muda o que "Focar de novo" faz.
    fn mais_cinco(&self) {
        let tarefa_id = self.continuacao.borrow().as_ref().and_then(|depois| depois.mesma_tarefa.clone());
        if let Some(tarefa_id) = tarefa_id {
            self.encerrar_aberta();
            self.fazer(Comando::IniciarBloco { tarefa_id, minutos: MAIS_MINUTOS });
        }
    }

    fn ir_para_a_proxima(&self) {
        let proxima = self.continuacao.borrow().as_ref().and_then(|depois| depois.proxima.clone());
        if let Some(proxima) = proxima {
            self.focar_na_tarefa(proxima.id.into());
        }
    }

    fn encerrar_aberta(&self) {
        self.acompanhada.take();
        match self.foco.executar(Comando::EncerrarSessao) {
            Ok(_) | Err(Erro::SemSessao) => {}
            Err(erro) => self.mostrar_erro(Some(erro)),
        }
    }

    fn atualizar_painel(&self) -> Result<(), Erro> {
        let Resposta::Painel(painel) = self.foco.executar(Comando::ConsultarPainel)? else {
            unreachable!("ConsultarPainel sempre devolve Painel");
        };
        let estado = self.estado_do_timer(&painel);
        self.continuacao.replace(painel.depois_da_sessao);
        self.principal.set_pomodoros_hoje(painel.pomodoros_hoje as i32);
        self.principal.set_concluidas_hoje(painel.concluidas_hoje as i32);
        self.principal.set_foco_hoje(duracao_curta(painel.foco_hoje_ms).into());
        self.principal.global::<Tarefas>().set_em_foco(estado.tarefa_id.clone());
        self.principal.global::<Timer>().set_estado(estado.clone());

        self.atualizar_icone(cantos_acesos(&estado));

        let ociosa = estado.fase == Fase::Ociosa;
        let acabou = estado.fase == Fase::Completa && !estado.concluida;
        let flutuante = self.flutuante.global::<Timer>();
        let ja_sabia = flutuante.get_estado().fase == Fase::Completa;
        flutuante.set_estado(estado.clone());
        self.pilula.global::<Timer>().set_estado(estado.clone());
        self.aviso.global::<Timer>().set_estado(estado);
        if acabou && !ja_sabia {
            self.avisar_quem_minimizou();
            self.avisar_o_fim();
        }
        if ociosa && self.no_modo_foco() {
            let resultado = self.sair_do_modo_foco();
            self.mostrar_erro(resultado.err());
        }
        Ok(())
    }

    /// Só troca o ícone quando muda, para ele não piscar na barra de tarefas.
    fn atualizar_icone(&self, acesos: u32) {
        if self.cantos_acesos.replace(Some(acesos)) == Some(acesos) {
            return;
        }
        let imagem = imagem_do_icone(acesos);
        self.principal.set_icone(imagem.clone());
        self.flutuante.set_icone(imagem);
    }

    /// Minimizado, o timer não mostra que o tempo acabou.
    fn avisar_quem_minimizou(&self) {
        for janela in [self.principal.window(), self.flutuante.window()] {
            if janela.is_visible() && janela.is_minimized() {
                piscar(janela);
            }
        }
    }

    fn atualizar_registro(&self) -> Result<(), Erro> {
        let Resposta::Dia(dia) = self.foco.executar(Comando::ConsultarDia)? else {
            unreachable!("ConsultarDia sempre devolve Dia");
        };
        self.mostrar_rastreio(dia.rastreando);
        self.hoje.replace(Hoje::from(&dia));

        let registro = self.principal.global::<Registro>();
        registro.set_nota(dia.nota.map(|nota| nota.to_string()).unwrap_or_default().into());
        registro.set_parte_de_foco(dia.nota.unwrap_or_default() as f32 / 100.0);
        registro.set_foco(tempo_de_uso(dia.foco_ms).into());
        registro.set_distracao(tempo_de_uso(dia.distracao_ms).into());
        registro.set_neutro(tempo_de_uso(dia.neutro_ms).into());

        let (horas, partes) = desenhar_dia(&dia);
        sincronizar(&self.horas, horas);
        sincronizar(&self.partes, partes);
        let usos = dia.usos.into_iter().map(|uso| ItemUso {
            nome: uso.nome.into(),
            tempo: tempo_de_uso(uso.total_ms).into(),
            classe: classe(uso.categoria),
        });
        sincronizar(&self.usos, usos.collect());
        Ok(())
    }

    fn atualizar_categorias(&self) -> Result<(), Erro> {
        let Resposta::Categorias(regras) = self.foco.executar(Comando::ListarCategorias)? else {
            unreachable!("ListarCategorias sempre devolve Categorias");
        };
        let registro = self.principal.global::<Registro>();
        let escolhido = registro.get_escolhido();
        if !escolhido.is_empty() {
            // O painel mostra a categoria que o app tinha nos outros dias; a que se muda é a de agora.
            let comando = Comando::ConsultarCategoria { nome: escolhido.into() };
            let Resposta::Categoria(atual) = self.foco.executar(comando)? else {
                unreachable!("ConsultarCategoria sempre devolve Categoria");
            };
            registro.set_classe_do_escolhido(classe(atual));
        }
        let nomes = regras.into_iter().filter(|r| r.categoria == self.categoria.get()).map(|r| r.nome.into());
        sincronizar(&self.nomes, nomes.collect());
        Ok(())
    }

    fn atualizar_ajustes(&self) -> Result<(), Erro> {
        let Resposta::Ajustes(ajustes) = self.foco.executar(Comando::ConsultarAjustes)? else {
            unreachable!("ConsultarAjustes sempre devolve Ajustes");
        };
        let na_tela = self.principal.global::<Ajustes>();
        na_tela.set_iniciar_com_windows(ajustes.iniciar_com_windows);
        na_tela.set_resumo_no_obsidian(ajustes.resumo_no_obsidian);
        let pasta = ajustes.pasta_do_diario.unwrap_or_default();
        na_tela.set_pasta_do_diario(pasta.to_string_lossy().as_ref().into());
        na_tela.set_pilula(ajustes.estilo_do_timer == EstiloDoTimer::Pilula);
        self.estilo.set(ajustes.estilo_do_timer);
        self.principal.set_painel(ajustes.painel_aberto);
        Ok(())
    }

    fn gravar_resumos(&self) {
        let erro = self.foco.executar(Comando::GravarResumos).err();
        let falhou = erro.is_some();
        if self.resumo_falhou.replace(falhou) || falhou {
            self.mostrar_erro(erro);
        }
    }

    fn quadro_a_vista(&self) -> bool {
        let janela = self.principal.window();
        self.principal.get_painel() && janela.is_visible() && !janela.is_minimized()
    }

    fn atualizar_quadro(&self) -> Result<(), Erro> {
        if !self.quadro_a_vista() {
            return Ok(());
        }
        let comando = Comando::ConsultarResumo { dias: self.dias_do_quadro.get() };
        let Resposta::Resumo(resumo) = self.foco.executar(comando)? else {
            unreachable!("ConsultarResumo sempre devolve Resumo");
        };
        let botoes = self.quadro.botoes();
        self.quadro.mostrar(&resumo);
        // O botão que tinha o foco pode ter sumido, e os atalhos iriam junto.
        if self.quadro.botoes() != botoes && self.principal.global::<Teclado>().get_num_botao() {
            self.principal.invoke_recolher_foco();
        }
        Ok(())
    }

    fn atualizar_sequencia(&self) -> Result<(), Erro> {
        if !self.quadro_a_vista() {
            return Ok(());
        }
        let Resposta::Sequencia(sequencia) = self.foco.executar(Comando::ConsultarSequencia)? else {
            unreachable!("ConsultarSequencia sempre devolve Sequencia");
        };
        self.quadro.mostrar_sequencia(&sequencia);
        Ok(())
    }

    fn alternar_rastreio(&self) {
        let ligado = self.rastreando.get() == Some(true);
        self.fazer(if ligado { Comando::PausarRastreio } else { Comando::IniciarRastreio });
    }

    /// Na bandeja, o ícone aceso quer dizer que o Foco está olhando.
    fn mostrar_rastreio(&self, ativo: bool) {
        if self.rastreando.replace(Some(ativo)) == Some(ativo) {
            return;
        }
        self.observador.ligar(ativo);
        self.principal.global::<Registro>().set_rastreando(ativo);
        self.principal.global::<DadosDoPainel>().set_rastreando(ativo);
        // Os botões de iniciar somem, e o foco que estivesse num deles levaria os atalhos junto.
        if self.principal.global::<Teclado>().get_num_botao() {
            self.principal.invoke_recolher_foco();
        }
        self.bandeja.set_rastreando(ativo);
        self.bandeja.set_icone(imagem_do_icone(if ativo { CANTOS } else { 0 }));
    }

    fn estado_do_timer(&self, painel: &Painel) -> EstadoTimer {
        let mut acompanhada = self.acompanhada.borrow_mut();
        let (sessao, fase) = if let Some(atual) = &painel.atual {
            *acompanhada = Some(atual.id.clone());
            self.concluida.set(false);
            (atual, if atual.pausada { Fase::Pausada } else { Fase::Rodando })
        } else if let Some(ultima) = &painel.ultima
            && (ultima.completa || self.concluida.get())
            && acompanhada.as_ref() == Some(&ultima.id)
        {
            (ultima, Fase::Completa)
        } else {
            *acompanhada = None;
            self.concluida.set(false);
            return EstadoTimer::default();
        };

        let medida = medir(sessao);
        let em_foco = fase != Fase::Completa;
        let depois = painel.depois_da_sessao.as_ref();
        let mesma_tarefa = depois.is_some_and(|depois| depois.mesma_tarefa.is_some());
        EstadoTimer {
            fase,
            tipo: match sessao.tipo {
                TipoSessao::Pomodoro => Tipo::Pomodoro,
                TipoSessao::Bloco => Tipo::Bloco,
                TipoSessao::Cronometro => Tipo::Cronometro,
                TipoSessao::Descanso => Tipo::Descanso,
                TipoSessao::Automatica => unreachable!("o painel não traz sessões automáticas"),
            },
            tarefa_id: texto(sessao, |s| s.tarefa_id.as_ref().filter(|_| em_foco)),
            tarefa: texto(sessao, |s| s.tarefa_titulo.as_ref()),
            minutos: medida.minutos.into(),
            segundos: format!("{:02}", medida.segundos % 60).into(),
            segmentos: medida.segmentos as i32,
            preenchidos: medida.preenchidos,
            voltas: medida.voltas as i32,
            descanso_min: painel.descanso_sugerido_min as i32,
            pode_repetir: mesma_tarefa && self.repetir.borrow().is_some(),
            concluida: fase == Fase::Completa && self.concluida.get(),
            mais_cinco: mesma_tarefa,
            proxima: depois
                .and_then(|depois| depois.proxima.as_ref())
                .map(|proxima| proxima.titulo.as_str().into())
                .unwrap_or_default(),
        }
    }

    /// Mostra a janela, esteja ela fechada, minimizada, atrás de outra ou no modo foco.
    fn abrir(&self) -> Result<(), Box<dyn Error>> {
        if self.no_modo_foco() {
            self.sair_do_modo_foco()?;
        }
        // Minimizada, ela ainda não conta como à vista, e o painel voltaria com os números de antes.
        mostrar_na_frente(&self.principal)?;
        self.mostrar_principal()
    }

    /// Enquanto a janela está escondida, o painel não acompanha os números.
    fn mostrar_principal(&self) -> Result<(), Box<dyn Error>> {
        self.principal.show()?;
        self.atualizar_quadro()?;
        Ok(self.atualizar_sequencia()?)
    }

    /// As tarefas ficam onde estão, e a janela cresce ou encolhe do lado delas.
    fn mostrar_painel(&self, aberto: bool) {
        if self.principal.get_painel() == aberto {
            return;
        }
        // Um botão do painel some com o foco junto.
        if self.principal.global::<Teclado>().get_num_botao() {
            self.principal.invoke_recolher_foco();
        }
        let janela = self.principal.window();
        let escala = janela.scale_factor();
        let maximizada = janela.is_maximized();
        let restaurado = if maximizada { lugar::tamanho_restaurado(janela) } else { Some(janela.size()) };
        if !self.fazer(Comando::DefinirPainelAberto { aberto }) {
            return;
        }
        let mut tamanhos = self.tamanhos.get();
        if let Some(tamanho) = restaurado {
            tamanhos[usize::from(!aberto)] = Some(tamanho.to_logical(escala));
            self.tamanhos.set(tamanhos);
        }
        let novo = tamanhos[usize::from(aberto)].unwrap_or_else(|| {
            let [largura, altura] = if aberto { TAMANHO_COM_PAINEL } else { TAMANHO_SEM_PAINEL };
            LogicalSize::new(largura, altura)
        });
        let novo = novo.to_physical(escala);
        if maximizada && aberto {
            lugar::redimensionar_restaurada(janela, novo);
            return;
        }
        if maximizada {
            // Recolhido, o que está na tela inteira seria quase todo vazio.
            janela.set_maximized(false);
        }
        lugar::redimensionar(janela, novo);
    }

    fn no_modo_foco(&self) -> bool {
        self.flutuante.window().is_visible() || self.pilula.window().is_visible()
    }

    fn entrar_no_modo_foco(&self) -> Result<(), PlatformError> {
        self.principal.global::<Edicao>().invoke_terminar();
        if self.estilo.get() == EstiloDoTimer::Pilula {
            let pilula = self.pilula.window();
            match self.posicao_pilula.get() {
                Some(posicao) => pilula.set_position(posicao),
                None => {
                    let perto_de = lugar::identificador(self.principal.window());
                    lugar::colocar(pilula, perto_de, Ponto::Alto, TAMANHO_DA_PILULA);
                }
            }
            lugar::mostrar_sem_ativar(&self.pilula)?;
            return self.principal.hide();
        }
        let flutuante = self.flutuante.window();
        let posicao = self.posicao_flutuante.get().or_else(|| posicao_na_tela(&self.principal));
        // Escondida enquanto estava minimizada, ela volta sozinha para onde o usuário a deixou.
        if !flutuante.is_minimized()
            && let Some(posicao) = posicao
        {
            flutuante.set_position(posicao);
        }
        self.flutuante.show()?;
        flutuante.set_minimized(false);
        self.principal.hide()
    }

    fn sair_do_modo_foco(&self) -> Result<(), Box<dyn Error>> {
        if self.pilula.window().is_visible() {
            self.posicao_pilula.set(Some(self.pilula.window().position()));
        } else if let Some(posicao) = posicao_na_tela(&self.flutuante) {
            self.posicao_flutuante.set(Some(posicao));
        }
        self.mostrar_principal()?;
        self.pilula.hide()?;
        Ok(self.flutuante.hide()?)
    }
}

/// O botão da barra de tarefas pisca até o usuário abrir a janela.
fn piscar(janela: &slint::Window) {
    let Some(hwnd) = lugar::identificador(janela) else { return };
    let aviso = FLASHWINFO {
        cbSize: size_of::<FLASHWINFO>() as u32,
        hwnd,
        dwFlags: FLASHW_TRAY | FLASHW_TIMERNOFG,
        ..Default::default()
    };
    let _ = unsafe { FlashWindowEx(&aviso) };
}

/// O Windows leva as janelas minimizadas para fora da tela; essa posição não serve para reabrir.
fn posicao_na_tela(janela: &impl ComponentHandle) -> Option<PhysicalPosition> {
    let janela = janela.window();
    (!janela.is_minimized()).then(|| janela.position())
}

fn mostrar_na_frente(janela: &impl ComponentHandle) -> Result<(), PlatformError> {
    janela.show()?;
    let janela = janela.window();
    janela.set_minimized(false);
    if let Some(janela) = lugar::identificador(janela) {
        lugar::trazer_para_a_frente(janela);
    }
    Ok(())
}

fn sair() {
    // Só falha quando o laço de eventos já terminou.
    let _ = slint::quit_event_loop();
}

fn a_cada(app: &Rc<App>, intervalo: Duration, acao: fn(&App) -> Result<(), Box<dyn Error>>) -> slint::Timer {
    let relogio = slint::Timer::default();
    relogio.start(TimerMode::Repeated, intervalo, ao_chamar(app, move |app| {
        // Antes de tudo: quando o computador acorda, qualquer consulta daria por completa a sessão que venceu.
        if let Err(erro) = app.conferir_ausencia().map_err(Into::into).and_then(|_| acao(app)) {
            app.mostrar_erro(Some(erro));
        }
    }));
    relogio
}

fn ao_chamar(app: &Rc<App>, acao: impl Fn(&App) + 'static) -> impl Fn() + 'static {
    let app = Rc::downgrade(app);
    move || {
        if let Some(app) = app.upgrade() {
            acao(&app);
        }
    }
}

fn ligar_timer<'a, J>(app: &Rc<App>, janela: &'a J)
where
    J: ComponentHandle,
    Timer<'a>: Global<'a, J>,
{
    let timer = janela.global::<Timer>();
    timer.on_pausar(ao_chamar(app, |app| {
        app.fazer(Comando::PausarSessao);
    }));
    timer.on_retomar(ao_chamar(app, |app| {
        app.fazer(Comando::RetomarSessao);
    }));
    timer.on_encerrar(ao_chamar(app, |app| {
        app.acompanhada.take();
        app.fazer(Comando::EncerrarSessao);
    }));
    timer.on_concluir_tarefa(ao_chamar(app, |app| {
        let id = app.principal.global::<Tarefas>().get_em_foco().into();
        // No modo foco, o timer fica na tela para oferecer a próxima.
        app.concluida.set(app.no_modo_foco());
        app.fazer(Comando::ConcluirTarefa { id });
    }));
    timer.on_mais_cinco(ao_chamar(app, App::mais_cinco));
    timer.on_ir_para_a_proxima(ao_chamar(app, App::ir_para_a_proxima));
    timer.on_descansar(ao_chamar(app, |app| {
        app.encerrar_aberta();
        app.fazer(Comando::IniciarDescanso);
    }));
    timer.on_repetir(ao_chamar(app, |app| {
        let comando = app.repetir.borrow().clone();
        if let Some(comando) = comando {
            app.focar(comando);
        }
    }));
    timer.on_dispensar(ao_chamar(app, |app| {
        app.acompanhada.take();
        let resultado = app.atualizar_painel();
        app.mostrar_erro(resultado.err());
    }));
    timer.on_entrar_no_modo_foco(ao_chamar(app, |app| {
        let resultado = app.entrar_no_modo_foco();
        app.mostrar_erro(resultado.err());
    }));
    timer.on_sair_do_modo_foco(ao_chamar(app, |app| {
        let resultado = app.sair_do_modo_foco();
        app.mostrar_erro(resultado.err());
    }));
}

/// Um canto a cada quarto da barra de energia; fora de uma sessão de foco, o ícone normal.
fn cantos_acesos(estado: &EstadoTimer) -> u32 {
    let em_foco = matches!(estado.fase, Fase::Rodando | Fase::Pausada) && estado.tipo != Tipo::Descanso;
    if !em_foco {
        return CANTOS;
    }
    // O último canto só acende quando a sessão termina.
    let quartos = estado.preenchidos / estado.segmentos as f32 * CANTOS as f32;
    (quartos as u32).min(CANTOS - 1)
}

struct Medida {
    minutos: String,
    segundos: i64,
    segmentos: i64,
    preenchidos: f32,
    voltas: i64,
}

fn medir(sessao: &Sessao) -> Medida {
    if let (Some(planejada_ms), Some(restante_ms)) = (sessao.planejada_ms, sessao.restante_ms) {
        let segundos = (restante_ms + 999) / 1000;
        let segmentos = (planejada_ms / MINUTO_MS).clamp(1, SEGMENTOS_MAXIMO);
        let progresso = (sessao.decorrido_ms as f64 / planejada_ms as f64).min(1.0);
        return Medida {
            minutos: format!("{:02}", segundos / 60),
            segundos,
            segmentos,
            preenchidos: progresso as f32 * segmentos as f32,
            voltas: 0,
        };
    }
    // Sem fim para medir: um segmento por minuto, e cada barra cheia vira o fundo da próxima.
    let volta_ms = SEGMENTOS_MAXIMO * MINUTO_MS;
    let segundos = sessao.decorrido_ms / 1000;
    let minutos = segundos / 60;
    Medida {
        minutos: if minutos < 60 {
            format!("{minutos:02}")
        } else {
            format!("{}:{:02}", minutos / 60, minutos % 60)
        },
        segundos,
        segmentos: SEGMENTOS_MAXIMO,
        preenchidos: (sessao.decorrido_ms % volta_ms) as f32 / MINUTO_MS as f32,
        voltas: sessao.decorrido_ms / volta_ms,
    }
}

fn texto(sessao: &Sessao, campo: impl Fn(&Sessao) -> Option<&String>) -> SharedString {
    campo(sessao).map(SharedString::from).unwrap_or_default()
}

pub(crate) fn classe(categoria: Categoria) -> Classe {
    match categoria {
        Categoria::Trabalho => Classe::Trabalho,
        Categoria::Distracao => Classe::Distracao,
        Categoria::Neutro => Classe::Neutro,
        Categoria::Ignorado => Classe::Ignorado,
    }
}

fn categoria(classe: Classe) -> Categoria {
    match classe {
        Classe::Trabalho => Categoria::Trabalho,
        Classe::Distracao => Categoria::Distracao,
        Classe::Neutro => Categoria::Neutro,
        Classe::Ignorado => Categoria::Ignorado,
    }
}

fn imagem_do_icone(acesos: u32) -> Image {
    let pixels = icone::desenhar(LADO_DO_ICONE, acesos);
    Image::from_rgba8(SharedPixelBuffer::clone_from_slice(&pixels, LADO_DO_ICONE, LADO_DO_ICONE))
}

/// Uma linha por hora, da primeira à última com algum uso, e as partes coloridas de cada uma.
fn desenhar_dia(dia: &Dia) -> (Vec<SharedString>, Vec<ParteDoDia>) {
    let (Some(primeiro), Some(ultimo)) = (dia.trechos.first(), dia.trechos.last()) else {
        return Default::default();
    };
    let primeira = (primeiro.iniciado_em - dia.inicio) / HORA_MS;
    // O que termina às 10:00 em ponto não chega a ocupar a linha das 10h.
    let ultima = (ultimo.encerrado_em - dia.inicio - 1) / HORA_MS;
    let horas = (primeira..=ultima).map(|hora| format!("{hora}h").into()).collect();

    let juntos = |a: &Trecho, b: &Trecho| {
        a.categoria == b.categoria && b.iniciado_em - a.encerrado_em <= EMENDA_MS
    };
    let mut partes = vec![];
    for grupo in dia.trechos.chunk_by(juntos) {
        let inicio = grupo[0].iniciado_em - dia.inicio;
        let fim = grupo[grupo.len() - 1].encerrado_em - dia.inicio;
        let detalhe = format!("{} a {}, {}", horario(inicio), horario(fim), resumir(grupo));
        for hora in inicio / HORA_MS..=(fim - 1) / HORA_MS {
            let na_hora = |instante: i64| (instante - hora * HORA_MS).clamp(0, HORA_MS);
            let (de, ate) = (na_hora(inicio), na_hora(fim));
            partes.push(ParteDoDia {
                linha: (hora - primeira) as i32,
                inicio: de as f32 / HORA_MS as f32,
                largura: (ate - de) as f32 / HORA_MS as f32,
                classe: classe(grupo[0].categoria),
                detalhe: detalhe.as_str().into(),
            });
        }
    }
    (horas, partes)
}

/// O nome que mais tempo ficou na frente e quantos outros apareceram junto.
fn resumir(trechos: &[Trecho]) -> String {
    let mut totais: HashMap<&str, i64> = HashMap::new();
    for trecho in trechos {
        *totais.entry(&trecho.nome).or_default() += trecho.encerrado_em - trecho.iniciado_em;
    }
    let maior = totais.iter().max_by_key(|(nome, total)| (**total, **nome)).map_or("", |(nome, _)| nome);
    match totais.len() - 1 {
        0 => maior.into(),
        outros => format!("{maior} e mais {outros}"),
    }
}

/// Muda só as linhas diferentes, para o Slint reaproveitar os elementos da tela.
pub(crate) fn sincronizar<T: Clone + PartialEq + 'static>(modelo: &VecModel<T>, novos: Vec<T>) {
    while modelo.row_count() > novos.len() {
        modelo.remove(modelo.row_count() - 1);
    }
    for (indice, novo) in novos.into_iter().enumerate() {
        match modelo.row_data(indice) {
            Some(atual) if atual == novo => {}
            Some(_) => modelo.set_row_data(indice, novo),
            None => modelo.push(novo),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cantos(fase: Fase, tipo: Tipo, preenchidos: f32) -> u32 {
        cantos_acesos(&EstadoTimer { fase, tipo, preenchidos, segmentos: 20, ..Default::default() })
    }

    #[test]
    fn um_canto_acende_a_cada_quarto_da_sessao() {
        for (preenchidos, esperado) in [(0.0, 0), (4.9, 0), (5.0, 1), (10.0, 2), (15.0, 3), (20.0, 3)] {
            assert_eq!(cantos(Fase::Rodando, Tipo::Pomodoro, preenchidos), esperado);
            assert_eq!(cantos(Fase::Pausada, Tipo::Cronometro, preenchidos), esperado);
        }
        assert_eq!(cantos(Fase::Completa, Tipo::Bloco, 20.0), 4);
    }

    #[test]
    fn fora_do_foco_o_icone_fica_aceso() {
        assert_eq!(cantos_acesos(&EstadoTimer::default()), 4);
        assert_eq!(cantos(Fase::Rodando, Tipo::Descanso, 1.0), 4);
    }

    /// Trechos em minutos desde a meia-noite.
    fn dia(trechos: &[(&str, Categoria, i64, i64)]) -> Dia {
        let inicio = 1_781_492_400_000;
        let trecho = |&(nome, categoria, de, ate): &(&str, _, i64, i64)| Trecho {
            nome: nome.into(),
            categoria,
            iniciado_em: inicio + de * MINUTO_MS,
            encerrado_em: inicio + ate * MINUTO_MS,
        };
        Dia {
            inicio,
            data: "2026-06-15".into(),
            dia_da_semana: 1,
            rastreando: true,
            nota: None,
            foco_ms: 0,
            distracao_ms: 0,
            neutro_ms: 0,
            trechos: trechos.iter().map(trecho).collect(),
            usos: vec![],
        }
    }

    fn parte(linha: i32, de: f32, minutos: f32, classe: Classe, detalhe: &str) -> ParteDoDia {
        ParteDoDia { linha, inicio: de / 60.0, largura: minutos / 60.0, classe, detalhe: detalhe.into() }
    }

    #[test]
    fn dia_tem_uma_linha_por_hora_inclusive_as_vazias() {
        let (horas, partes) = desenhar_dia(&dia(&[
            ("Photoshop", Categoria::Trabalho, 9 * 60 + 50, 10 * 60 + 10),
            ("YouTube", Categoria::Distracao, 12 * 60, 12 * 60 + 6),
        ]));
        assert_eq!(horas, ["9h", "10h", "11h", "12h"]);
        assert_eq!(
            partes,
            [
                parte(0, 50.0, 10.0, Classe::Trabalho, "9:50 a 10:10, Photoshop"),
                parte(1, 0.0, 10.0, Classe::Trabalho, "9:50 a 10:10, Photoshop"),
                parte(3, 0.0, 6.0, Classe::Distracao, "12:00 a 12:06, YouTube"),
            ]
        );
    }

    #[test]
    fn apps_seguidos_da_mesma_categoria_viram_uma_parte_so() {
        let (_, partes) = desenhar_dia(&dia(&[
            ("Photoshop", Categoria::Trabalho, 540, 550),
            ("Lightroom", Categoria::Trabalho, 550, 575),
            ("Photoshop", Categoria::Trabalho, 575, 580),
            ("Bridge", Categoria::Trabalho, 590, 595),
        ]));
        assert_eq!(
            partes,
            [
                parte(0, 0.0, 40.0, Classe::Trabalho, "9:00 a 9:40, Lightroom e mais 1"),
                parte(0, 50.0, 5.0, Classe::Trabalho, "9:50 a 9:55, Bridge"),
            ]
        );
    }

    #[test]
    fn dia_sem_registro_nao_desenha_nada() {
        assert_eq!(desenhar_dia(&dia(&[])), (vec![], vec![]));
    }
}
