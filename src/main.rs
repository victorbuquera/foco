#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod atalho;
mod instancia;
mod interface;
mod lista;
mod lugar;
mod painel;
mod pasta;
mod presenca;

use std::error::Error;
use std::path::PathBuf;

use foco::comandos::Foco;
use foco::inicializacao::{Inicializacao, NA_BANDEJA};
use instancia::Instancia;
use windows::Win32::System::Console::FreeConsole;

/// Onde fica a pasta "Diário", que recebe o resumo de cada dia até o usuário escolher outra.
const COFRE_DO_OBSIDIAN: &str = r"G:\Projetos\pessoal\Obsidian Vault";

fn main() -> Result<(), Box<dyn Error>> {
    let na_bandeja = std::env::args_os().any(|argumento| argumento == NA_BANDEJA);
    if na_bandeja && cfg!(debug_assertions) {
        // O Windows abriria um terminal junto com esta versão, e fechar o terminal derrubaria o Foco.
        let _ = unsafe { FreeConsole() };
    }
    let banco = caminho_do_banco()?;
    let Some(instancia) = Instancia::unica(&banco, !na_bandeja)? else { return Ok(()) };
    let foco =
        Foco::abrir(&banco)?.com_inicializacao(Inicializacao::do_windows()?).com_cofre(caminho_do_cofre());
    interface::rodar(foco, instancia, na_bandeja)
}

fn caminho_do_banco() -> Result<PathBuf, Box<dyn Error>> {
    let pasta = std::env::var_os("LOCALAPPDATA").ok_or("LOCALAPPDATA não está definida")?;
    Ok(PathBuf::from(pasta).join("Foco").join("foco.db"))
}

/// `FOCO_COFRE` aponta para outro cofre, para experimentar o app sem escrever no de verdade.
fn caminho_do_cofre() -> PathBuf {
    std::env::var_os("FOCO_COFRE").map_or_else(|| COFRE_DO_OBSIDIAN.into(), PathBuf::from)
}
