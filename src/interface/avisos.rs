//! As janelas que aparecem por cima dos outros programas: o aviso e a de anotar uma tarefa.

use super::*;

const TAMANHO_DO_AVISO: [f32; 2] = [384.0, 140.0];
const TAMANHO_DE_ANOTAR: [f32; 2] = [520.0, 104.0];
const DIA_MS: i64 = 24 * HORA_MS;

impl App {
    pub(super) fn ligar_avisos(self: &Rc<Self>) {
        self.aviso.on_fechar(ao_chamar(self, |app| app.mostrar_erro(app.aviso.hide().err())));
        self.anotar.on_chamada(ao_chamar(self, |app| {
            let resultado = if app.anotar.window().is_visible() { app.fechar_anotar() } else { app.abrir_anotar() };
            app.mostrar_erro(resultado.err());
        }));
        self.anotar.on_fechar(ao_chamar(self, |app| app.mostrar_erro(app.fechar_anotar().err())));
        self.anotar.on_anotar(ouvir!(self, |app, titulo, depois| {
            if titulo.trim().is_empty() {
                return;
            }
            if app.fazer(Comando::CriarTarefa { titulo: titulo.into(), projeto_id: None, depois }) {
                app.anotar.set_texto(SharedString::new());
                app.mostrar_erro(app.fechar_anotar().err());
            }
        }));
    }

    pub(super) fn ouvir_o_atalho(&self) {
        let anotar = self.anotar.as_weak();
        let livre = atalho::ouvir(move || {
            // Só falha quando o app já está fechando.
            let _ = anotar.upgrade_in_event_loop(|anotar| anotar.invoke_chamada());
        });
        self.principal.global::<Ajustes>().set_atalho_ocupado(!livre);
    }

    fn abrir_anotar(&self) -> Result<(), PlatformError> {
        let frente = lugar::na_frente();
        self.antes_de_anotar.set(frente);
        lugar::colocar(self.anotar.window(), Some(frente), Ponto::Busca, TAMANHO_DE_ANOTAR);
        mostrar_na_frente(&self.anotar)?;
        self.anotar.invoke_preparar();
        Ok(())
    }

    /// Devolve o teclado ao programa em que o usuário estava.
    fn fechar_anotar(&self) -> Result<(), PlatformError> {
        self.anotar.hide()?;
        let antes = self.antes_de_anotar.take();
        if !antes.is_invalid() {
            lugar::trazer_para_a_frente(antes);
        }
        Ok(())
    }

    /// Com a janela principal na frente, ela mesma já mostra que o tempo acabou.
    pub(super) fn avisar_o_fim(&self) {
        if !self.principal_na_frente() {
            self.avisar(SharedString::new());
        }
    }

    pub(super) fn conferir_ausencia(&self) -> Result<(), Erro> {
        let ausente_ms = self.presenca.ausente_ms(janela::parado_ms());
        if self.focando() { self.pausar_por_ausencia(ausente_ms) } else { Ok(()) }
    }

    pub(super) fn pausar_por_ausencia(&self, parado_ms: i64) -> Result<(), Erro> {
        let comando = Comando::PausarPorAusencia { parado_ms };
        let Resposta::Ausencia(Some(sessao)) = self.foco.executar(comando)? else { return Ok(()) };
        self.atualizar_painel()?;
        self.atualizar_tarefas()?;
        let saida = sessao.pausada_em.unwrap_or(sessao.iniciada_em) - self.hoje.borrow().inicio;
        self.avisar(horario(saida.rem_euclid(DIA_MS)).into());
        Ok(())
    }

    /// `saida` vazia quando o aviso é o do fim do tempo.
    fn avisar(&self, saida: SharedString) {
        self.aviso.set_saida(saida);
        lugar::colocar(self.aviso.window(), Some(lugar::na_frente()), Ponto::Canto, TAMANHO_DO_AVISO);
        self.mostrar_erro(lugar::mostrar_sem_ativar(&self.aviso).err());
    }

    pub(super) fn cuidar_das_janelas_soltas(&self) -> Result<(), PlatformError> {
        let pilula = self.pilula.window();
        if pilula.is_visible() {
            lugar::manter_discreta(pilula);
        }
        if self.aviso.window().is_visible() {
            lugar::manter_discreta(self.aviso.window());
            let ausencia = !self.aviso.get_saida().is_empty();
            let respondido = if ausencia {
                self.fase() != Fase::Pausada
            } else {
                self.fase() != Fase::Completa || self.principal_na_frente()
            };
            if respondido {
                self.aviso.hide()?;
            }
        }
        // Clicar fora fecha; o que já foi escrito espera a próxima vez.
        let anotar = self.anotar.window();
        if anotar.is_visible() && lugar::identificador(anotar).is_some_and(|janela| janela != lugar::na_frente()) {
            self.anotar.hide()?;
        }
        Ok(())
    }

    fn principal_na_frente(&self) -> bool {
        lugar::identificador(self.principal.window()) == Some(lugar::na_frente())
    }
}
