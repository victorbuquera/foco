//! Com o rastreio ligado, o Foco continua na bandeja depois de fechar a janela. Abrir de novo mostra o que já
//! está rodando: dois ao mesmo tempo contariam cada minuto em dobro.

use std::path::Path;

use windows::Win32::Foundation::{ERROR_ALREADY_EXISTS, GetLastError, HANDLE, WAIT_OBJECT_0};
use windows::Win32::System::Threading::{CreateEventW, SetEvent, WaitForSingleObject};
use windows::Win32::UI::WindowsAndMessaging::{ASFW_ANY, AllowSetForegroundWindow};
use windows::core::{HSTRING, Owned};

pub struct Instancia {
    chamada: Owned<HANDLE>,
}

impl Instancia {
    /// Nula quando outro Foco já usa este banco. Nesse caso, `chamar` faz a janela dele aparecer.
    pub fn unica(banco: &Path, chamar: bool) -> windows::core::Result<Option<Self>> {
        // No nome de um evento, a barra invertida só pode separar o prefixo "Local".
        let nome = HSTRING::from(format!("Local\\Foco {}", banco.display().to_string().replace('\\', "/")));
        unsafe {
            let chamada = Owned::new(CreateEventW(None, false, false, &nome)?);
            if GetLastError() != ERROR_ALREADY_EXISTS {
                return Ok(Some(Self { chamada }));
            }
            if chamar {
                // O Windows só deixa vir para a frente quem o usuário acabou de abrir, então a vez é cedida.
                let _ = AllowSetForegroundWindow(ASFW_ANY);
                SetEvent(*chamada)?;
            }
            Ok(None)
        }
    }

    /// Verdadeiro uma vez a cada tentativa de abrir outro Foco.
    pub fn foi_chamada(&self) -> bool {
        unsafe { WaitForSingleObject(*self.chamada, 0) == WAIT_OBJECT_0 }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_segunda_chama_a_primeira_e_desiste() {
        let banco = std::env::temp_dir().join(format!("foco-{}.db", std::process::id()));
        let primeira = Instancia::unica(&banco, true).unwrap().unwrap();
        assert!(!primeira.foi_chamada());

        assert!(Instancia::unica(&banco, true).unwrap().is_none());
        assert!(primeira.foi_chamada());
        assert!(!primeira.foi_chamada());

        assert!(Instancia::unica(&banco.with_extension("outro"), true).unwrap().is_some());
        drop(primeira);
        assert!(Instancia::unica(&banco, true).unwrap().is_some());
    }

    #[test]
    fn a_que_o_windows_abre_desiste_sem_chamar_a_primeira() {
        let banco = std::env::temp_dir().join(format!("foco-bandeja-{}.db", std::process::id()));
        let primeira = Instancia::unica(&banco, false).unwrap().unwrap();
        assert!(Instancia::unica(&banco, false).unwrap().is_none());
        assert!(!primeira.foi_chamada());
    }
}
