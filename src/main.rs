#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod instancia;
mod interface;
mod lugar;
mod painel;

use std::error::Error;
use std::path::PathBuf;

use foco::comandos::Foco;
use foco::inicializacao::{Inicializacao, NA_BANDEJA};
use instancia::Instancia;
use windows::Win32::System::Console::FreeConsole;

fn main() -> Result<(), Box<dyn Error>> {
    let na_bandeja = std::env::args_os().any(|argumento| argumento == NA_BANDEJA);
    if na_bandeja && cfg!(debug_assertions) {
        // O Windows abriria um terminal junto com esta versão, e fechar o terminal derrubaria o Foco.
        let _ = unsafe { FreeConsole() };
    }
    let banco = caminho_do_banco()?;
    let Some(instancia) = Instancia::unica(&banco, !na_bandeja)? else { return Ok(()) };
    let foco = Foco::abrir(&banco)?.com_inicializacao(Inicializacao::do_windows()?);
    interface::rodar(foco, instancia, na_bandeja)
}

fn caminho_do_banco() -> Result<PathBuf, Box<dyn Error>> {
    let pasta = std::env::var_os("LOCALAPPDATA").ok_or("LOCALAPPDATA não está definida")?;
    Ok(PathBuf::from(pasta).join("Foco").join("foco.db"))
}
