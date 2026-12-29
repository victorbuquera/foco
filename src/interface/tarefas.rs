//! A lista de tarefas na tela: o que cada cartão mostra, os filtros e as teclas.

use foco::comandos::{Filtro, Repeticao, Tarefa};
use slint::{DataTransfer, ModelRc};

use super::*;
use crate::lista::{
    ESTIMATIVAS_MIN, alternar_dia, descrever_repeticao, descrever_tempo, descrever_volta, opcoes_de_estimativa,
    opcoes_de_repeticao, posicao_na_lista_toda, vizinho,
};

/// Uma linha que as setas podem escolher.
#[derive(Clone)]
struct Linha {
    id: SharedString,
    /// A tarefa principal: a própria ou aquela em que a subtarefa está.
    cartao: SharedString,
    concluida: bool,
    /// O lugar entre as irmãs, com as pendentes na frente.
    indice: usize,
    irmas_pendentes: usize,
}

impl App {
    pub(super) fn ligar_tarefas(self: &Rc<Self>) {
        let tarefas = self.principal.global::<Tarefas>();
        tarefas.set_pendentes(self.pendentes.clone().into());
        tarefas.set_depois(self.depois.clone().into());
        tarefas.set_concluidas(self.concluidas.clone().into());
        tarefas.set_estimativas(ModelRc::from(Rc::new(VecModel::from(opcoes_de_estimativa()))));
        tarefas.set_repeticoes(self.repeticoes.clone().into());
        self.principal.global::<Arrasto>().set_carga(DataTransfer::from(SharedString::from("tarefa")));

        tarefas.on_criar(ouvir!(self, |app, titulo| app.criar_tarefa(titulo)));
        tarefas.on_criar_subtarefa(ouvir!(self, |app, tarefa_id, titulo| {
            app.fazer(Comando::CriarSubtarefa { tarefa_id: tarefa_id.into(), titulo: titulo.into() })
        }));
        tarefas.on_alternar(ouvir!(self, |app, id, concluir| app.alternar(id, concluir)));
        tarefas.on_mover(ouvir!(self, |app, id, posicao| app.mover(id, posicao.max(0) as usize)));
        tarefas.on_excluir(ouvir!(self, |app, id| app.excluir(id)));
        tarefas.on_desfazer_exclusao(ao_chamar(self, App::desfazer_exclusao));
        tarefas.on_adiar(ouvir!(self, |app, id, depois| {
            app.fazer(Comando::DefinirDepois { tarefa_id: id.into(), depois });
        }));
        tarefas.on_escolher_estimativa(ouvir!(self, |app, id, indice| {
            // A primeira opção é ficar sem.
            let minutos = (indice as usize).checked_sub(1).map(|indice| ESTIMATIVAS_MIN[indice]);
            app.fazer(Comando::DefinirEstimativa { tarefa_id: id.into(), minutos });
        }));
        tarefas.on_focar(ouvir!(self, |app, id| app.focar_na_tarefa(id)));
        tarefas.on_mostrar(ouvir!(self, |app, id| app.mostrar_tarefa(id)));
        tarefas.on_definir_projeto(ouvir!(self, |app, id, projeto_id| {
            let projeto_id = (!projeto_id.is_empty()).then(|| projeto_id.into());
            app.fazer(Comando::DefinirProjeto { tarefa_id: id.into(), projeto_id });
        }));
        tarefas.on_escolher_repeticao(ouvir!(self, |app, id, indice| {
            let mut opcoes = opcoes_de_repeticao(&app.hoje.borrow());
            app.repetir_tarefa(id, opcoes.swap_remove(indice as usize).1);
        }));
        tarefas.on_alternar_dia(ouvir!(self, |app, id, dias, dia| {
            app.repetir_tarefa(id, alternar_dia(dias, dia));
        }));
        tarefas.on_mudar_dia_do_mes(ouvir!(self, |app, id, dia| {
            app.repetir_tarefa(id, Some(Repeticao::DiaDoMes(dia as u32)));
        }));
        tarefas.on_buscar(ouvir!(self, |app, texto| app.buscar(texto)));
        tarefas.on_teclar(ouvir!(self, |app, tecla| app.teclar(tecla)));
    }

    /// A tarefa nova tem de aparecer: entra no projeto que filtra a lista e desfaz a busca.
    fn criar_tarefa(&self, titulo: SharedString) -> bool {
        let projeto_id = self.filtro.borrow().projeto_id.clone();
        let criada = self.fazer(Comando::CriarTarefa { titulo: titulo.into(), projeto_id, depois: false });
        let tarefas = self.principal.global::<Tarefas>();
        if criada && tarefas.get_buscando() {
            tarefas.set_buscando(false);
            self.buscar(SharedString::new());
        }
        criada
    }

    fn alternar(&self, id: SharedString, concluir: bool) {
        let id = id.into();
        self.fazer(if concluir { Comando::ConcluirTarefa { id } } else { Comando::ReabrirTarefa { id } });
    }

    fn excluir(&self, id: SharedString) {
        let titulo = self.titulo(&id);
        if self.fazer(Comando::ExcluirTarefa { id: id.into() }) {
            let tarefas = self.principal.global::<Tarefas>();
            tarefas.set_excluida(titulo);
            tarefas.set_exclusoes(tarefas.get_exclusoes() + 1);
        }
    }

    fn titulo(&self, id: &str) -> SharedString {
        let tarefas = self.pendentes.iter().chain(self.depois.iter()).chain(self.concluidas.iter());
        for tarefa in tarefas {
            if tarefa.id == id {
                return tarefa.titulo;
            }
            if let Some(sub) = tarefa.subtarefas.iter().find(|sub| sub.id == id) {
                return sub.titulo;
            }
        }
        SharedString::new()
    }

    fn desfazer_exclusao(&self) {
        let volta = match self.foco.executar(Comando::DesfazerExclusao) {
            Ok(Resposta::TarefaAtualizada(tarefa)) => tarefa,
            Ok(_) | Err(Erro::NadaParaDesfazer) => return,
            Err(erro) => return self.mostrar_erro(Some(erro)),
        };
        let tarefas = self.principal.global::<Tarefas>();
        tarefas.set_excluida(SharedString::new());
        tarefas.set_escolhida(volta.id.into());
        if let Some(pai) = volta.pai_id {
            tarefas.set_aberta(pai.into());
        }
        self.mostrar_erro(self.atualizar_tudo().err());
    }

    fn mover(&self, id: SharedString, posicao: usize) {
        let ids = |lista: &VecModel<ItemTarefa>| lista.iter().map(|tarefa| tarefa.id).collect::<Vec<_>>();
        let (hoje, depois) = (ids(&self.pendentes), ids(&self.depois));
        let visiveis = if depois.contains(&id) { depois } else { hoje };
        // As subtarefas não passam pelo filtro.
        let posicao = if visiveis.contains(&id) {
            posicao_na_lista_toda(&self.todas.borrow(), &visiveis, posicao)
        } else {
            posicao
        };
        self.fazer(Comando::MoverTarefa { id: id.into(), posicao });
    }

    pub(super) fn focar_na_tarefa(&self, id: SharedString) {
        let escolha = self.principal.global::<Escolha>();
        let tarefa_id = id.into();
        self.focar(match escolha.get_tipo() {
            Tipo::Bloco => Comando::IniciarBloco { tarefa_id, minutos: escolha.get_minutos().max(0) as u32 },
            Tipo::Cronometro => Comando::IniciarCronometro { tarefa_id },
            _ => Comando::IniciarPomodoro { tarefa_id },
        });
    }

    fn mostrar_tarefa(&self, id: SharedString) {
        self.principal.global::<Navegacao>().invoke_ir(Vista::Hoje);
        let esta_em = |lista: &VecModel<ItemTarefa>| lista.iter().any(|tarefa| tarefa.id == id);
        let tarefas = self.principal.global::<Tarefas>();
        if ![&self.pendentes, &self.depois, &self.concluidas].into_iter().any(|lista| esta_em(lista)) {
            tarefas.set_buscando(false);
            tarefas.set_busca(SharedString::new());
            self.filtro.borrow_mut().texto.clear();
            self.filtrar(SharedString::new());
        }
        if esta_em(&self.depois) {
            tarefas.set_mostrar_depois(true);
        } else if esta_em(&self.concluidas) {
            tarefas.set_mostrar_concluidas(true);
        }
        tarefas.set_escolhida(id.clone());
        tarefas.set_aberta(id.clone());
        tarefas.set_procurada(id);
    }

    fn repetir_tarefa(&self, id: SharedString, repeticao: Option<Repeticao>) {
        self.fazer(Comando::DefinirRepeticao { tarefa_id: id.into(), repeticao });
    }

    fn buscar(&self, texto: SharedString) {
        self.principal.global::<Tarefas>().set_busca(texto.clone());
        self.filtro.borrow_mut().texto = texto.into();
        let resultado = self.atualizar_tarefas();
        self.mostrar_erro(resultado.err());
    }

    fn teclar(&self, tecla: Tecla) {
        let tarefas = self.principal.global::<Tarefas>();
        let linhas = self.linhas();
        let lugar = linhas.iter().position(|linha| linha.id == tarefas.get_escolhida());
        let escolhida = lugar.map(|lugar| linhas[lugar].clone());
        match (tecla, escolhida) {
            (Tecla::Cima | Tecla::Baixo, _) => {
                let ids: Vec<_> = linhas.into_iter().map(|linha| linha.id).collect();
                let passo = if tecla == Tecla::Baixo { 1 } else { -1 };
                if let Some(id) = vizinho(&ids, &tarefas.get_escolhida(), passo) {
                    tarefas.set_escolhida(id.clone());
                }
            }
            (Tecla::Esquerda, _) => self.trocar_de_projeto(-1),
            (Tecla::Direita, _) => self.trocar_de_projeto(1),
            (Tecla::NovaSubtarefa | Tecla::Renomear, escolhida) => {
                let teclado = self.principal.global::<Teclado>();
                let a_vista = escolhida.filter(|_| teclado.get_na_janela() && teclado.get_em_uso());
                let aberta = || linhas.into_iter().find(|linha| linha.id == tarefas.get_aberta());
                match a_vista.or_else(aberta) {
                    Some(linha) if tecla == Tecla::Renomear => {
                        self.principal.global::<Edicao>().set_campo(linha.id);
                    }
                    Some(linha) => {
                        tarefas.set_aberta(linha.cartao);
                        teclado.set_destino(Destino::NovaSubtarefa);
                    }
                    None => {}
                }
            }
            (Tecla::Abrir, Some(linha)) => {
                let fechar = tarefas.get_aberta() == linha.cartao;
                tarefas.set_aberta(if fechar { SharedString::new() } else { linha.cartao.clone() });
                tarefas.set_escolhida(linha.cartao);
            }
            (Tecla::Concluir, Some(linha)) => {
                self.alternar(linha.id, !linha.concluida);
                self.escolher_no_lugar(lugar);
            }
            (Tecla::Excluir, Some(linha)) => {
                self.excluir(linha.id);
                self.escolher_no_lugar(lugar);
            }
            (Tecla::Adiar, Some(linha)) if !linha.concluida => {
                let depois = !self.depois.iter().any(|tarefa| tarefa.id == linha.cartao);
                self.fazer(Comando::DefinirDepois { tarefa_id: linha.cartao.into(), depois });
                self.escolher_no_lugar(lugar);
            }
            (Tecla::Focar, Some(linha)) => self.focar_na_tarefa(linha.id),
            (Tecla::Subir, Some(linha)) if !linha.concluida && linha.indice > 0 => {
                self.mover(linha.id, linha.indice - 1);
            }
            (Tecla::Descer, Some(linha)) if linha.indice + 1 < linha.irmas_pendentes => {
                self.mover(linha.id, linha.indice + 1);
            }
            _ => {}
        }
    }

    /// O que está à vista na lista, de cima para baixo.
    fn linhas(&self) -> Vec<Linha> {
        let tarefas = self.principal.global::<Tarefas>();
        let buscando = !tarefas.get_busca().is_empty();
        let listas = [
            (&self.pendentes, true),
            (&self.depois, tarefas.get_mostrar_depois() || buscando),
            (&self.concluidas, tarefas.get_mostrar_concluidas() || buscando),
        ];
        let a_vista = listas.into_iter().filter(|(_, a_vista)| *a_vista);
        let com_o_total = a_vista.flat_map(|(lista, _)| {
            let total = lista.row_count();
            lista.iter().enumerate().map(move |(indice, tarefa)| (indice, total, tarefa))
        });
        let mut linhas = vec![];
        for (indice, total, tarefa) in com_o_total {
            let cartao = tarefa.id.clone();
            linhas.push(Linha {
                id: tarefa.id,
                cartao: cartao.clone(),
                concluida: tarefa.concluida,
                indice,
                irmas_pendentes: if tarefa.concluida { 0 } else { total },
            });
            if tarefas.get_aberta() == cartao {
                let pendentes = tarefa.subtarefas.iter().filter(|sub| !sub.concluida).count();
                linhas.extend(tarefa.subtarefas.iter().enumerate().map(|(indice, sub)| Linha {
                    id: sub.id,
                    cartao: cartao.clone(),
                    concluida: sub.concluida,
                    indice,
                    irmas_pendentes: pendentes,
                }));
            }
        }
        linhas
    }

    /// Quem tomou o lugar da que saiu fica escolhida, para o teclado continuar de onde estava.
    fn escolher_no_lugar(&self, lugar: Option<usize>) {
        let linhas = self.linhas();
        let linha = lugar.and_then(|lugar| linhas.get(lugar)).or(linhas.last());
        let id = linha.map(|linha| linha.id.clone()).unwrap_or_default();
        self.principal.global::<Tarefas>().set_escolhida(id);
    }

    fn listar_tarefas(&self, filtro: Filtro) -> Result<Vec<Tarefa>, Erro> {
        let Resposta::Tarefas(tarefas) = self.foco.executar(Comando::ListarTarefas(filtro))? else {
            unreachable!("ListarTarefas sempre devolve Tarefas");
        };
        Ok(tarefas)
    }

    /// A linha que tem um campo aberto e o lugar dela. Com o foco num botão são todas, porque ele pode
    /// ser de qualquer uma.
    fn linhas_com_o_foco(&self) -> Vec<(usize, usize, usize, SharedString)> {
        let teclado = self.principal.global::<Teclado>();
        let num_botao = teclado.get_num_botao();
        let mut dona = self.principal.global::<Edicao>().get_campo();
        if dona.is_empty() && teclado.get_campo() == Destino::NovaSubtarefa {
            dona = self.principal.global::<Tarefas>().get_aberta();
        }
        let mut linhas = vec![];
        if dona.is_empty() && !num_botao {
            return linhas;
        }
        for (lista, modelo) in [&self.pendentes, &self.depois, &self.concluidas].into_iter().enumerate() {
            for (linha, tarefa) in modelo.iter().enumerate() {
                linhas.push((lista, linha, 0, tarefa.id));
                let subtarefas = tarefa.subtarefas.iter().enumerate();
                linhas.extend(subtarefas.map(|(indice, sub)| (lista, linha, indice + 1, sub.id)));
            }
        }
        linhas.retain(|(.., id)| num_botao || *id == dona);
        linhas
    }

    pub(super) fn atualizar_tarefas(&self) -> Result<(), Erro> {
        let todas = self.listar_tarefas(Filtro::default())?;
        self.subtarefas.borrow_mut().retain(|id, _| todas.iter().any(|tarefa| tarefa.id == *id));
        let pendentes = todas.iter().filter(|tarefa| tarefa.concluida_em.is_none());
        self.principal.global::<Projetos>().set_pendentes(pendentes.clone().filter(|t| !t.depois).count() as i32);
        self.todas.replace(pendentes.map(|tarefa| tarefa.id.as_str().into()).collect());

        let filtro = self.filtro.borrow().clone();
        let visiveis = if filtro == Filtro::default() { todas } else { self.listar_tarefas(filtro)? };
        let (concluidas, pendentes): (Vec<_>, Vec<_>) =
            visiveis.into_iter().partition(|tarefa| tarefa.concluida_em.is_some());
        let (depois, pendentes): (Vec<_>, Vec<_>) = pendentes.into_iter().partition(|tarefa| tarefa.depois);
        let com_o_foco = self.linhas_com_o_foco();
        sincronizar(&self.pendentes, pendentes.into_iter().map(|t| self.item(t)).collect());
        sincronizar(&self.depois, depois.into_iter().map(|t| self.item(t)).collect());
        sincronizar(&self.concluidas, concluidas.into_iter().map(|t| self.item(t)).collect());

        let repeticoes = opcoes_de_repeticao(&self.hoje.borrow());
        sincronizar(&self.repeticoes, repeticoes.into_iter().map(|(titulo, _)| titulo.into()).collect());

        // Os elementos da tela são reaproveitados pela posição: se a tarefa mudou de lugar, o campo dela
        // já é de outra, ou sumiu e levou o foco.
        if self.linhas_com_o_foco() != com_o_foco {
            self.principal.invoke_recolher_foco();
        }
        Ok(())
    }

    fn item(&self, tarefa: Tarefa) -> ItemTarefa {
        let itens: Vec<_> = tarefa
            .subtarefas
            .into_iter()
            .map(|sub| ItemSubtarefa {
                id: sub.id.into(),
                titulo: sub.titulo.into(),
                concluida: sub.concluida_em.is_some(),
            })
            .collect();
        let feitas = itens.iter().filter(|sub| sub.concluida).count() as i32;
        let modelo = self.subtarefas.borrow_mut().entry(tarefa.id.clone()).or_default().clone();
        sincronizar(&modelo, itens);

        let projeto_id = SharedString::from(tarefa.projeto_id.unwrap_or_default());
        let projeto = self.projetos.iter().find(|projeto| projeto.id == projeto_id).unwrap_or_default();
        let (dias_da_semana, dia_do_mes) = match &tarefa.repeticao {
            Some(Repeticao::DiasDaSemana(dias)) => (dias.iter().fold(0, |bits, dia| bits | 1 << dia), 0),
            Some(Repeticao::DiaDoMes(dia)) => (0, *dia as i32),
            None => (0, 0),
        };
        let volta = tarefa.volta_em.map(|volta_em| descrever_volta(volta_em, &self.hoje.borrow()));
        let estimado_ms = tarefa.estimado_min.map(|minutos| i64::from(minutos) * MINUTO_MS);
        ItemTarefa {
            depois: tarefa.depois,
            estimado: estimado_ms.map(duracao_curta).unwrap_or_default().into(),
            tempo: estimado_ms.map(|ms| descrever_tempo(tarefa.foco_ms, ms)).unwrap_or_default().into(),
            passou_do_previsto: estimado_ms.is_some_and(|ms| tarefa.foco_ms >= ms + MINUTO_MS),
            id: tarefa.id.into(),
            titulo: tarefa.titulo.into(),
            concluida: tarefa.concluida_em.is_some(),
            projeto_id,
            projeto: projeto.nome,
            cor: projeto.cor,
            repete: tarefa.repeticao.as_ref().map(descrever_repeticao).unwrap_or_default().into(),
            dias_da_semana,
            dia_do_mes,
            volta: volta.unwrap_or_default().into(),
            feitas,
            subtarefas: ModelRc::from(modelo),
        }
    }
}
