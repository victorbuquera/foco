//! Ponto de entrada único do app: a interface e o futuro servidor MCP só falam com o banco
//! por [`Foco::executar`].

use std::fmt;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use rusqlite::Connection;
use serde::{Deserialize, Serialize};

use crate::db;
use crate::inicializacao::Inicializacao;
pub use crate::ajustes::{Ajustes, EstiloDoTimer};
pub use crate::categorias::{Categoria, Regra};
pub use crate::habitos::{DiaDoHabito, Habito};
pub use crate::projetos::Projeto;
pub use crate::rastreio::{Atividade, Dia, Trecho, Uso};
pub use crate::repeticao::Repeticao;
pub use crate::resumo::{
    Balanco, DiaDoResumo, Faixa, FocoDoDia, Resumo, Sequencia, TempoDaTarefa, horario_da_faixa,
};
pub use crate::sessoes::{Continuacao, Painel, Proxima, Sessao, TipoSessao};
pub use crate::tarefas::{Filtro, Tarefa};

/// Os comandos que recebem o id de uma tarefa também aceitam o de uma subtarefa.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(tag = "comando", rename_all = "snake_case")]
pub enum Comando {
    CriarTarefa {
        titulo: String,
        #[serde(default)]
        projeto_id: Option<String>,
        /// Fora da lista de hoje.
        #[serde(default)]
        depois: bool,
    },
    CriarSubtarefa { tarefa_id: String, titulo: String },
    /// Pendentes primeiro, na ordem escolhida; concluídas no fim.
    ListarTarefas(Filtro),
    /// Conclui também as subtarefas e encerra a sessão ligada a elas.
    ConcluirTarefa { id: String },
    ReabrirTarefa { id: String },
    RenomearTarefa { id: String, titulo: String },
    /// `posicao` começa em 0 e segue a ordem de `ListarTarefas`, entre tarefas do mesmo nível.
    MoverTarefa { id: String, posicao: usize },
    /// Dá para voltar atrás com `DesfazerExclusao` até o Foco fechar.
    ExcluirTarefa { id: String },
    /// Traz de volta a última tarefa ou subtarefa excluída. Repetido, vai trazendo as anteriores.
    DesfazerExclusao,
    /// Passa a tarefa de hoje para depois, ou o contrário. Começar uma sessão nela também a traz para hoje.
    DefinirDepois { tarefa_id: String, depois: bool },
    /// De 1 a 6000 minutos. Nula, tira a estimativa.
    DefinirEstimativa { tarefa_id: String, minutos: Option<u32> },
    /// Sem projeto quando `projeto_id` é nulo. As subtarefas acompanham.
    DefinirProjeto { tarefa_id: String, projeto_id: Option<String> },
    /// Depois de concluída, a tarefa volta para a lista, com as subtarefas, na virada para o próximo dia
    /// escolhido. Nula, deixa de se repetir.
    DefinirRepeticao { tarefa_id: String, repeticao: Option<Repeticao> },

    /// Nasce com uma cor que nenhum outro usa, enquanto houver.
    CriarProjeto { nome: String },
    /// Em ordem alfabética.
    ListarProjetos,
    RenomearProjeto { id: String, nome: String },
    /// `cor` é a posição na paleta, de 0 a 7.
    MudarCorDoProjeto { id: String, cor: u32 },
    /// As tarefas ficam, sem projeto.
    ExcluirProjeto { id: String },

    CriarHabito { nome: String },
    ListarHabitos,
    /// Sem `data`, vale para hoje. Com uma data passada, como em "2026-12-27", corrige o dia esquecido.
    MarcarHabito {
        id: String,
        feito: bool,
        #[serde(default)]
        data: Option<String>,
    },
    RenomearHabito { id: String, nome: String },
    ExcluirHabito { id: String },

    IniciarPomodoro { tarefa_id: String },
    IniciarBloco { tarefa_id: String, minutos: u32 },
    /// Conta para cima, sem limite, até `EncerrarSessao`.
    IniciarCronometro { tarefa_id: String },
    /// Descanso curto ou, a cada quatro pomodoros do dia, longo.
    IniciarDescanso,
    PausarSessao,
    RetomarSessao,
    EncerrarSessao,
    /// Sessão atual, última sessão encerrada e totais do dia.
    /// Pausa a sessão de foco no momento em que o usuário deixou o computador, se faz pelo menos 5 minutos.
    PausarPorAusencia { parado_ms: i64 },
    ConsultarPainel,

    /// Fica ligado, inclusive ao reabrir o app, até `PausarRastreio`.
    IniciarRastreio,
    PausarRastreio,
    /// Janela que está na frente agora. `parado_ms` é o tempo sem mouse nem teclado.
    RegistrarJanela { programa: String, titulo: String, parado_ms: i64 },
    /// Linha do tempo, nota e horas focadas de hoje.
    ConsultarDia,
    ListarCategorias,
    /// A categoria com que o app ou o site seria registrado agora.
    ConsultarCategoria { nome: String },
    /// Inclui o app ou site na lista, ou muda a categoria dele. Vale também para o que já foi registrado hoje;
    /// com `Ignorado`, apaga tudo o que já foi registrado dele.
    DefinirCategoria { nome: String, categoria: Categoria },
    RemoverCategoria { nome: String },

    /// Hoje e os últimos `dias`, contando com hoje: foco, apps, tarefas e horários.
    ConsultarResumo { dias: u32 },
    /// Dias seguidos de foco e o calendário. Percorre o histórico inteiro.
    ConsultarSequencia,

    ConsultarAjustes,
    /// Abre o Foco na bandeja quando o usuário entra no Windows. Nasce desligado.
    DefinirInicioComWindows { ligado: bool },
    /// Nasce ligado. Ao religar, os dias em que ficou desligado não ganham resumo.
    DefinirResumoNoObsidian { ligado: bool },
    /// A pasta em que ficam as notas de cada dia. Vale para os próximos resumos; os já gravados não mudam de lugar.
    DefinirPastaDoDiario { pasta: PathBuf },
    DefinirEstiloDoTimer { estilo: EstiloDoTimer },
    /// O painel ao lado das tarefas. Nasce aberto.
    DefinirPainelAberto { aberto: bool },
    /// Acrescenta à nota de cada dia já terminado, e ainda sem resumo, uma seção com os números dele.
    GravarResumos,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "tipo", content = "dados", rename_all = "snake_case")]
pub enum Resposta {
    TarefaCriada(Tarefa),
    TarefaAtualizada(Tarefa),
    TarefaExcluida { id: String },
    Tarefas(Vec<Tarefa>),
    Projeto(Projeto),
    ProjetoExcluido { id: String },
    Projetos(Vec<Projeto>),
    Habito(Habito),
    HabitoExcluido { id: String },
    Habitos(Vec<Habito>),
    Sessao(Sessao),
    /// Nula se não havia o que pausar.
    Ausencia(Option<Sessao>),
    Painel(Painel),
    Rastreio { ativo: bool },
    /// Nula quando a janela não deve ser registrada.
    Atividade(Option<Atividade>),
    Dia(Dia),
    Categorias(Vec<Regra>),
    Categoria(Categoria),
    Resumo(Resumo),
    Sequencia(Sequencia),
    Ajustes(Ajustes),
    /// Os dias que ganharam resumo agora, como em "2026-12-27".
    ResumosGravados { dias: Vec<String> },
}

#[derive(Debug)]
pub enum Erro {
    TituloVazio,
    TarefaNaoEncontrada,
    TarefaConcluida,
    SubtarefaAninhada,
    SubtarefaAcompanha,
    RepeticaoInvalida,
    EstimativaInvalida,
    NadaParaDesfazer,
    ProjetoNaoEncontrado,
    CorInvalida,
    HabitoNaoEncontrado,
    DataInvalida,
    SessaoEmAndamento,
    SemSessao,
    DuracaoInvalida,
    NomeVazio,
    NomeRepetido,
    CategoriaNaoEncontrada,
    PeriodoInvalido,
    PastaNaoEncontrada(PathBuf),
    Inicializacao(windows::core::Error),
    Arquivo(std::io::Error),
    Obsidian { nota: PathBuf, erro: std::io::Error },
    Banco(rusqlite::Error),
}

impl fmt::Display for Erro {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Erro::TituloVazio => write!(f, "O título da tarefa não pode ficar vazio."),
            Erro::TarefaNaoEncontrada => write!(f, "Essa tarefa não existe mais."),
            Erro::TarefaConcluida => write!(f, "Essa tarefa já foi concluída. Reabra para focar nela."),
            Erro::SubtarefaAninhada => write!(f, "Uma subtarefa não pode ter subtarefas."),
            Erro::SubtarefaAcompanha => write!(f, "A subtarefa acompanha a tarefa principal. Mude nela."),
            Erro::RepeticaoInvalida => {
                write!(f, "Escolha pelo menos um dia da semana ou um dia do mês, de 1 a 31.")
            }
            Erro::EstimativaInvalida => write!(f, "A estimativa deve ter entre 1 minuto e 100 horas."),
            Erro::NadaParaDesfazer => write!(f, "Não há nenhuma exclusão para desfazer."),
            Erro::ProjetoNaoEncontrado => write!(f, "Esse projeto não existe mais."),
            Erro::CorInvalida => write!(f, "A cor do projeto vai de 0 a 7."),
            Erro::HabitoNaoEncontrado => write!(f, "Esse hábito não existe mais."),
            Erro::DataInvalida => write!(f, "Escolha um dia até hoje, como em 2026-12-27."),
            Erro::SessaoEmAndamento => write!(f, "Já existe uma sessão em andamento. Encerre antes de começar outra."),
            Erro::SemSessao => write!(f, "Nenhuma sessão em andamento."),
            Erro::DuracaoInvalida => write!(f, "O bloco de foco deve ter entre 1 e 480 minutos."),
            Erro::NomeVazio => write!(f, "O nome não pode ficar vazio."),
            Erro::NomeRepetido => write!(f, "Esse nome já existe na lista."),
            Erro::CategoriaNaoEncontrada => write!(f, "Esse app ou site não está na lista."),
            Erro::PeriodoInvalido => write!(f, "O período deve ter entre 1 e 366 dias."),
            Erro::PastaNaoEncontrada(pasta) => write!(f, "Não encontrei a pasta {}.", pasta.display()),
            Erro::Inicializacao(erro) => {
                write!(f, "O Windows não deixou mudar a inicialização: {}", erro.message())
            }
            Erro::Arquivo(erro) => write!(f, "Erro ao acessar a pasta de dados: {erro}"),
            Erro::Obsidian { nota, erro } => {
                write!(f, "Não consegui gravar o resumo do dia em {}: {erro}", nota.display())
            }
            Erro::Banco(erro) => write!(f, "Erro no banco de dados: {erro}"),
        }
    }
}

impl std::error::Error for Erro {}

impl From<std::io::Error> for Erro {
    fn from(erro: std::io::Error) -> Self {
        Erro::Arquivo(erro)
    }
}

impl From<rusqlite::Error> for Erro {
    fn from(erro: rusqlite::Error) -> Self {
        Erro::Banco(erro)
    }
}

pub struct Foco {
    pub(crate) conn: Connection,
    /// Sem ela, a preferência só é guardada.
    pub(crate) inicializacao: Option<Inicializacao>,
    /// A pasta do Obsidian, que vale até o usuário escolher a do diário.
    pub(crate) cofre: Option<PathBuf>,
    relogio: Box<dyn Fn() -> i64>,
}

impl Foco {
    pub fn abrir(caminho: &Path) -> Result<Self, Erro> {
        if let Some(pasta) = caminho.parent() {
            std::fs::create_dir_all(pasta)?;
        }
        Ok(Self::novo(db::abrir(caminho)?, relogio_do_sistema))
    }

    pub fn em_memoria() -> Result<Self, Erro> {
        Self::em_memoria_com_relogio(relogio_do_sistema)
    }

    /// O relógio devolve milissegundos desde a época Unix; serve para testar a passagem do tempo.
    pub fn em_memoria_com_relogio(relogio: impl Fn() -> i64 + 'static) -> Result<Self, Erro> {
        Ok(Self::novo(db::em_memoria()?, relogio))
    }

    fn novo(conn: Connection, relogio: impl Fn() -> i64 + 'static) -> Self {
        Self { conn, inicializacao: None, cofre: None, relogio: Box::new(relogio) }
    }

    pub fn com_inicializacao(self, inicializacao: Inicializacao) -> Self {
        Self { inicializacao: Some(inicializacao), ..self }
    }

    pub fn com_cofre(self, cofre: impl Into<PathBuf>) -> Self {
        Self { cofre: Some(cofre.into()), ..self }
    }

    /// Cada comando é uma transação: ou acontece inteiro, ou não muda nada.
    pub fn executar(&self, comando: Comando) -> Result<Resposta, Erro> {
        let transacao = self.conn.unchecked_transaction()?;
        // A sessão que venceu com o usuário longe não acabou: parou quando ele saiu.
        if !matches!(comando, Comando::PausarPorAusencia { .. }) {
            self.encerrar_sessao_vencida()?;
        }
        self.trazer_tarefas_de_volta()?;
        let resposta = match comando {
            Comando::CriarTarefa { titulo, projeto_id, depois } => {
                Resposta::TarefaCriada(self.criar_tarefa(&titulo, projeto_id.as_deref(), depois)?)
            }
            Comando::CriarSubtarefa { tarefa_id, titulo } => {
                Resposta::TarefaCriada(self.criar_subtarefa(&tarefa_id, &titulo)?)
            }
            Comando::ListarTarefas(filtro) => Resposta::Tarefas(self.listar_tarefas(&filtro)?),
            Comando::ConcluirTarefa { id } => Resposta::TarefaAtualizada(self.concluir_tarefa(&id)?),
            Comando::ReabrirTarefa { id } => Resposta::TarefaAtualizada(self.reabrir_tarefa(&id)?),
            Comando::RenomearTarefa { id, titulo } => {
                Resposta::TarefaAtualizada(self.renomear_tarefa(&id, &titulo)?)
            }
            Comando::MoverTarefa { id, posicao } => {
                Resposta::TarefaAtualizada(self.mover_tarefa(&id, posicao)?)
            }
            Comando::ExcluirTarefa { id } => {
                self.excluir_tarefa(&id)?;
                Resposta::TarefaExcluida { id }
            }
            Comando::DesfazerExclusao => Resposta::TarefaAtualizada(self.desfazer_exclusao()?),
            Comando::DefinirDepois { tarefa_id, depois } => {
                Resposta::TarefaAtualizada(self.definir_depois(&tarefa_id, depois)?)
            }
            Comando::DefinirEstimativa { tarefa_id, minutos } => {
                Resposta::TarefaAtualizada(self.definir_estimativa(&tarefa_id, minutos)?)
            }
            Comando::DefinirProjeto { tarefa_id, projeto_id } => {
                Resposta::TarefaAtualizada(self.definir_projeto(&tarefa_id, projeto_id.as_deref())?)
            }
            Comando::DefinirRepeticao { tarefa_id, repeticao } => {
                Resposta::TarefaAtualizada(self.definir_repeticao(&tarefa_id, repeticao.as_ref())?)
            }
            Comando::CriarProjeto { nome } => Resposta::Projeto(self.criar_projeto(&nome)?),
            Comando::ListarProjetos => Resposta::Projetos(self.listar_projetos()?),
            Comando::RenomearProjeto { id, nome } => Resposta::Projeto(self.renomear_projeto(&id, &nome)?),
            Comando::MudarCorDoProjeto { id, cor } => Resposta::Projeto(self.mudar_cor_do_projeto(&id, cor)?),
            Comando::ExcluirProjeto { id } => {
                self.excluir_projeto(&id)?;
                Resposta::ProjetoExcluido { id }
            }
            Comando::CriarHabito { nome } => Resposta::Habito(self.criar_habito(&nome)?),
            Comando::ListarHabitos => Resposta::Habitos(self.listar_habitos()?),
            Comando::MarcarHabito { id, feito, data } => {
                Resposta::Habito(self.marcar_habito(&id, feito, data.as_deref())?)
            }
            Comando::RenomearHabito { id, nome } => Resposta::Habito(self.renomear_habito(&id, &nome)?),
            Comando::ExcluirHabito { id } => {
                self.excluir_habito(&id)?;
                Resposta::HabitoExcluido { id }
            }
            Comando::IniciarPomodoro { tarefa_id } => Resposta::Sessao(self.iniciar_pomodoro(&tarefa_id)?),
            Comando::IniciarBloco { tarefa_id, minutos } => {
                Resposta::Sessao(self.iniciar_bloco(&tarefa_id, minutos)?)
            }
            Comando::IniciarCronometro { tarefa_id } => {
                Resposta::Sessao(self.iniciar_cronometro(&tarefa_id)?)
            }
            Comando::IniciarDescanso => Resposta::Sessao(self.iniciar_descanso()?),
            Comando::PausarSessao => Resposta::Sessao(self.pausar_sessao()?),
            Comando::PausarPorAusencia { parado_ms } => {
                Resposta::Ausencia(self.pausar_por_ausencia(parado_ms)?)
            }
            Comando::RetomarSessao => Resposta::Sessao(self.retomar_sessao()?),
            Comando::EncerrarSessao => Resposta::Sessao(self.encerrar_sessao()?),
            Comando::ConsultarPainel => Resposta::Painel(self.consultar_painel()?),
            Comando::IniciarRastreio => Resposta::Rastreio { ativo: self.ligar_rastreio(true)? },
            Comando::PausarRastreio => Resposta::Rastreio { ativo: self.ligar_rastreio(false)? },
            Comando::RegistrarJanela { programa, titulo, parado_ms } => {
                Resposta::Atividade(self.registrar_janela(&programa, &titulo, parado_ms)?)
            }
            Comando::ConsultarDia => Resposta::Dia(self.consultar_dia()?),
            Comando::ListarCategorias => Resposta::Categorias(self.listar_categorias()?),
            Comando::ConsultarCategoria { nome } => Resposta::Categoria(self.categoria_atual(&nome)?),
            Comando::DefinirCategoria { nome, categoria } => {
                Resposta::Categorias(self.definir_categoria(&nome, categoria)?)
            }
            Comando::RemoverCategoria { nome } => Resposta::Categorias(self.remover_categoria(&nome)?),
            Comando::ConsultarResumo { dias } => Resposta::Resumo(self.consultar_resumo(dias)?),
            Comando::ConsultarSequencia => Resposta::Sequencia(self.consultar_sequencia()?),
            Comando::ConsultarAjustes => Resposta::Ajustes(self.consultar_ajustes()?),
            Comando::DefinirInicioComWindows { ligado } => {
                Resposta::Ajustes(self.definir_inicio_com_windows(ligado)?)
            }
            Comando::DefinirResumoNoObsidian { ligado } => {
                Resposta::Ajustes(self.definir_resumo_no_obsidian(ligado)?)
            }
            Comando::DefinirPastaDoDiario { pasta } => {
                Resposta::Ajustes(self.definir_pasta_do_diario(&pasta)?)
            }
            Comando::DefinirEstiloDoTimer { estilo } => {
                Resposta::Ajustes(self.definir_estilo_do_timer(estilo)?)
            }
            Comando::DefinirPainelAberto { aberto } => Resposta::Ajustes(self.definir_painel_aberto(aberto)?),
            Comando::GravarResumos => Resposta::ResumosGravados { dias: self.gravar_resumos()? },
        };
        transacao.commit()?;
        Ok(resposta)
    }

    pub(crate) fn agora(&self) -> i64 {
        (self.relogio)()
    }
}

fn relogio_do_sistema() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("relógio do sistema anterior a 1970")
        .as_millis() as i64
}
