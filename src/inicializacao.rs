//! Abre o Foco quando o usuário entra no Windows, pela mesma lista que o Gerenciador de Tarefas mostra em
//! "Aplicativos de inicialização".

use std::path::Path;

use windows::Win32::Foundation::ERROR_FILE_NOT_FOUND;
use windows::Win32::System::Registry::{
    HKEY_CURRENT_USER, REG_ROUTINE_FLAGS, REG_SZ, RRF_RT_REG_BINARY, RRF_RT_REG_SZ, RegDeleteKeyValueW,
    RegGetValueW, RegSetKeyValueW,
};
use windows::core::{HSTRING, PCWSTR, Result, w};

/// Com este argumento o Foco abre só na bandeja, sem mostrar a janela.
pub const NA_BANDEJA: &str = "--bandeja";

const NOME: PCWSTR = w!("Foco");

pub struct Inicializacao {
    entradas: HSTRING,
    /// Onde o Gerenciador de Tarefas anota o que o usuário desativou por lá.
    aprovacoes: HSTRING,
    comando: HSTRING,
}

impl Inicializacao {
    pub fn do_windows() -> std::io::Result<Self> {
        Ok(Self::em(r"Software\Microsoft\Windows\CurrentVersion", &std::env::current_exe()?))
    }

    pub(crate) fn em(raiz: &str, executavel: &Path) -> Self {
        Self {
            entradas: format!(r"{raiz}\Run").into(),
            aprovacoes: format!(r"{raiz}\Explorer\StartupApproved\Run").into(),
            comando: format!("\"{}\" {NA_BANDEJA}", executavel.display()).into(),
        }
    }

    /// Verdadeiro só quando o Windows vai mesmo abrir o Foco.
    pub(crate) fn ligada(&self) -> bool {
        let Some(comando) = ler(&self.entradas, RRF_RT_REG_SZ) else { return false };
        let comando = String::from_utf16_lossy(&comando);
        let programa = comando.split('"').nth(1).unwrap_or_default();
        // O primeiro byte fica ímpar quando o usuário desativa a entrada.
        let desativada = ler(&self.aprovacoes, RRF_RT_REG_BINARY)
            .and_then(|estado| estado.first().copied())
            .is_some_and(|estado| estado & 1 == 1);
        !desativada && Path::new(programa).exists()
    }

    pub(crate) fn definir(&self, ligada: bool) -> Result<()> {
        if ligada {
            gravar(&self.entradas, &self.comando)?;
        } else {
            apagar(&self.entradas)?;
        }
        // Quem liga aqui quer que abra, mesmo que antes tenha desativado no Gerenciador de Tarefas.
        apagar(&self.aprovacoes)
    }
}

fn gravar(chave: &HSTRING, texto: &HSTRING) -> Result<()> {
    // O zero do fim também é gravado.
    let bytes = (texto.len() as u32 + 1) * 2;
    let texto = Some(texto.as_ptr().cast());
    unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, chave, NOME, REG_SZ.0, texto, bytes) }.ok()
}

fn apagar(chave: &HSTRING) -> Result<()> {
    match unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, chave, NOME) } {
        ERROR_FILE_NOT_FOUND => Ok(()),
        resultado => resultado.ok(),
    }
}

/// Em palavras de 16 bits, como o Windows guarda os textos.
fn ler(chave: &HSTRING, tipo: REG_ROUTINE_FLAGS) -> Option<Vec<u16>> {
    let mut bytes = 0;
    let pedir = |destino, bytes: &mut u32| {
        unsafe { RegGetValueW(HKEY_CURRENT_USER, chave, NOME, tipo, None, destino, Some(bytes)) }.ok()
    };
    pedir(None, &mut bytes).ok()?;
    let mut valor = vec![0u16; bytes.div_ceil(2) as usize];
    pedir(Some(valor.as_mut_ptr().cast()), &mut bytes).ok()?;
    valor.truncate(bytes.div_ceil(2) as usize);
    Some(valor)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use uuid::Uuid;
    use windows::Win32::System::Registry::{REG_BINARY, RegDeleteTreeW};

    /// Uma cópia das chaves do Windows só para o teste, apagada no fim.
    pub(crate) struct Raiz(pub String);

    impl Raiz {
        pub(crate) fn nova() -> Self {
            Self(format!(r"Software\Foco teste {}", Uuid::now_v7()))
        }

        pub(crate) fn com_este_programa(&self) -> Inicializacao {
            Inicializacao::em(&self.0, &std::env::current_exe().unwrap())
        }
    }

    impl Drop for Raiz {
        fn drop(&mut self) {
            let _ = unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, &HSTRING::from(&self.0)) };
        }
    }

    fn desativar_no_gerenciador_de_tarefas(inicializacao: &Inicializacao) {
        let estado = [3u8, 0, 0, 0, 1, 2, 3, 4, 5, 6, 7, 8];
        let gravou = unsafe {
            RegSetKeyValueW(
                HKEY_CURRENT_USER,
                &inicializacao.aprovacoes,
                NOME,
                REG_BINARY.0,
                Some(estado.as_ptr().cast()),
                estado.len() as u32,
            )
        };
        gravou.ok().unwrap();
    }

    #[test]
    fn liga_com_o_caminho_do_programa_e_desliga_sem_deixar_rastro() {
        let raiz = Raiz::nova();
        let inicializacao = raiz.com_este_programa();
        assert!(!inicializacao.ligada());

        inicializacao.definir(true).unwrap();
        assert!(inicializacao.ligada());
        let programa = std::env::current_exe().unwrap();
        let comando = String::from_utf16(&ler(&inicializacao.entradas, RRF_RT_REG_SZ).unwrap()).unwrap();
        assert_eq!(comando, format!("\"{}\" --bandeja\0", programa.display()));

        inicializacao.definir(false).unwrap();
        assert!(!inicializacao.ligada());
        assert_eq!(ler(&inicializacao.entradas, RRF_RT_REG_SZ), None);
        inicializacao.definir(false).unwrap();
    }

    #[test]
    fn desativada_no_gerenciador_de_tarefas_conta_como_desligada_ate_ligar_de_novo() {
        let raiz = Raiz::nova();
        let inicializacao = raiz.com_este_programa();
        inicializacao.definir(true).unwrap();
        desativar_no_gerenciador_de_tarefas(&inicializacao);
        assert!(!inicializacao.ligada());

        inicializacao.definir(true).unwrap();
        assert!(inicializacao.ligada());
    }

    #[test]
    fn programa_que_saiu_do_lugar_conta_como_desligado() {
        let raiz = Raiz::nova();
        let inicializacao = Inicializacao::em(&raiz.0, Path::new(r"C:\pasta que não existe\foco.exe"));
        inicializacao.definir(true).unwrap();
        assert!(!inicializacao.ligada());
    }
}
