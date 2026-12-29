//! Projetos e hábitos na tela, e o foco do teclado.

use super::*;
use crate::lista::vizinho;
use crate::painel::DIAS_CURTOS;

impl App {
    pub(super) fn ligar_organizacao(self: &Rc<Self>) {
        let projetos = self.principal.global::<Projetos>();
        projetos.set_lista(self.projetos.clone().into());
        projetos.on_criar(ouvir!(self, |app, nome| app.fazer(Comando::CriarProjeto { nome: nome.into() })));
        projetos.on_mudar_cor(ouvir!(self, |app, id, cor| {
            app.fazer(Comando::MudarCorDoProjeto { id: id.into(), cor: cor as u32 });
        }));
        projetos.on_excluir(ouvir!(self, |app, id| {
            app.fazer(Comando::ExcluirProjeto { id: id.into() });
        }));
        projetos.on_filtrar(ouvir!(self, |app, id| app.filtrar(id)));

        let habitos = self.principal.global::<Habitos>();
        habitos.set_lista(self.habitos.clone().into());
        habitos.set_letras(self.letras.clone().into());
        habitos.on_criar(ouvir!(self, |app, nome| app.fazer(Comando::CriarHabito { nome: nome.into() })));
        habitos.on_marcar(ouvir!(self, |app, id, feito| {
            app.fazer(Comando::MarcarHabito { id: id.into(), feito, data: None });
        }));
        habitos.on_marcar_dia(ouvir!(self, |app, id, dia, feito| {
            let data = app.dias_dos_habitos.borrow().get(dia as usize).cloned();
            app.fazer(Comando::MarcarHabito { id: id.into(), feito, data });
        }));
        habitos.on_excluir(ouvir!(self, |app, id| {
            app.fazer(Comando::ExcluirHabito { id: id.into() });
        }));

        self.principal.global::<Edicao>().on_gravar(ouvir!(self, |app, id, nome| app.renomear(id, nome)));

        self.principal.global::<Teclado>().on_recolher(ouvir!(self, |app| app.principal.invoke_recolher_foco()));
        self.flutuante.global::<Teclado>().on_recolher(ouvir!(self, |app| app.flutuante.invoke_recolher_foco()));
    }

    fn renomear(&self, id: SharedString, nome: SharedString) {
        let e_projeto = self.projetos.iter().any(|projeto| projeto.id == id);
        let e_habito = self.habitos.iter().any(|habito| habito.id == id);
        let (id, nome) = (id.into(), nome.into());
        self.fazer(if e_projeto {
            Comando::RenomearProjeto { id, nome }
        } else if e_habito {
            Comando::RenomearHabito { id, nome }
        } else {
            Comando::RenomearTarefa { id, titulo: nome }
        });
    }

    pub(super) fn filtrar(&self, projeto_id: SharedString) {
        self.filtro.borrow_mut().projeto_id = (!projeto_id.is_empty()).then(|| projeto_id.into());
        let resultado = self.atualizar_projetos().and_then(|_| self.atualizar_tarefas());
        self.mostrar_erro(resultado.err());
    }

    /// Passa para o projeto do lado; antes do primeiro ficam todas as tarefas.
    pub(super) fn trocar_de_projeto(&self, passo: isize) {
        let todas = std::iter::once(SharedString::new());
        let ids: Vec<_> = todas.chain(self.projetos.iter().map(|projeto| projeto.id)).collect();
        let atual = self.principal.global::<Projetos>().get_filtro();
        if let Some(id) = vizinho(&ids, &atual, passo) {
            self.filtrar(id.clone());
        }
    }

    pub(super) fn atualizar_projetos(&self) -> Result<(), Erro> {
        let Resposta::Projetos(projetos) = self.foco.executar(Comando::ListarProjetos)? else {
            unreachable!("ListarProjetos sempre devolve Projetos");
        };
        let mut filtro = self.filtro.borrow_mut();
        let filtrado = projetos.iter().find(|projeto| filtro.projeto_id.as_ref() == Some(&projeto.id));
        let nome = filtrado.map(|projeto| projeto.nome.clone());
        if nome.is_none() {
            // O projeto que filtrava a lista pode ter sido excluído.
            filtro.projeto_id = None;
        }
        let na_tela = self.principal.global::<Projetos>();
        na_tela.set_filtro(filtro.projeto_id.clone().unwrap_or_default().into());
        na_tela.set_nome_do_filtro(nome.unwrap_or_default().into());
        let itens = projetos.into_iter().map(|projeto| ItemProjeto {
            id: projeto.id.into(),
            nome: projeto.nome.into(),
            cor: projeto.cor as i32,
            pendentes: projeto.pendentes as i32,
        });
        sincronizar(&self.projetos, itens.collect());
        Ok(())
    }

    pub(super) fn atualizar_habitos(&self) -> Result<(), Erro> {
        let Resposta::Habitos(habitos) = self.foco.executar(Comando::ListarHabitos)? else {
            unreachable!("ListarHabitos sempre devolve Habitos");
        };
        if let Some(habito) = habitos.first() {
            let inicial = |dia: u32| DIAS_CURTOS[dia as usize].chars().next().map(|letra| letra.to_uppercase());
            let letras = habito.ultimos_dias.iter().filter_map(|dia| inicial(dia.dia_da_semana));
            sincronizar(&self.letras, letras.map(|letra| letra.to_string().into()).collect());
            self.dias_dos_habitos.replace(habito.ultimos_dias.iter().map(|dia| dia.data.clone()).collect());
        }
        let itens = habitos.into_iter().map(|habito| ItemHabito {
            id: habito.id.into(),
            nome: habito.nome.into(),
            feito_hoje: habito.feito_hoje,
            sequencia: habito.sequencia as i32,
            recorde: habito.recorde as i32,
            feitos: (0..).zip(&habito.ultimos_dias).map(|(indice, dia)| i32::from(dia.feito) << indice).sum(),
        });
        sincronizar(&self.habitos, itens.collect());
        Ok(())
    }

    /// Depois da meia-noite, as tarefas que se repetem voltam para a lista e os hábitos recomeçam.
    pub(super) fn virar_o_dia(&self) -> Result<(), Erro> {
        self.atualizar_registro()?;
        let hoje = self.hoje.borrow().data.clone();
        if *self.dia_da_lista.borrow() != hoje {
            self.atualizar_projetos()?;
            self.atualizar_tarefas()?;
            self.atualizar_habitos()?;
            self.dia_da_lista.replace(hoje);
        }
        Ok(())
    }
}
