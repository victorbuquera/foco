//! A janela do Windows que escolhe uma pasta.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;

use windows::Win32::Foundation::{ERROR_CANCELLED, HWND};
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree,
};
use windows::Win32::UI::Shell::{
    FOS_FORCEFILESYSTEM, FOS_PICKFOLDERS, FileOpenDialog, IFileOpenDialog, IShellItem,
    SHCreateItemFromParsingName, SIGDN_FILESYSPATH,
};
use windows::core::{HRESULT, HSTRING, Result, w};

static ABERTA: AtomicBool = AtomicBool::new(false);

/// Abre em outra thread, para o timer e o rastreio não pararem enquanto o usuário escolhe. `ao_escolher` roda
/// nela, com nulo se ele desistiu. Com uma janela destas já aberta, não faz nada.
pub fn escolher(dona: Option<HWND>, atual: PathBuf, ao_escolher: impl FnOnce(Result<Option<PathBuf>>) + Send + 'static) {
    if ABERTA.swap(true, Ordering::Relaxed) {
        return;
    }
    let dona = dona.map(|dona| dona.0 as usize);
    thread::spawn(move || {
        let escolhida = perguntar(dona.map(|dona| HWND(dona as *mut _)), &atual);
        ABERTA.store(false, Ordering::Relaxed);
        ao_escolher(escolhida);
    });
}

fn perguntar(dona: Option<HWND>, atual: &Path) -> Result<Option<PathBuf>> {
    unsafe {
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
        let janela: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER)?;
        janela.SetOptions(janela.GetOptions()? | FOS_PICKFOLDERS | FOS_FORCEFILESYSTEM)?;
        janela.SetTitle(w!("Pasta do diário"))?;
        // Se a pasta não existe mais, a janela abre onde o Windows preferir.
        if let Ok(pasta) = SHCreateItemFromParsingName::<_, _, IShellItem>(&HSTRING::from(atual), None) {
            janela.SetFolder(&pasta)?;
        }
        match janela.Show(dona) {
            Err(erro) if erro.code() == HRESULT::from_win32(ERROR_CANCELLED.0) => return Ok(None),
            resultado => resultado?,
        }
        let caminho = janela.GetResult()?.GetDisplayName(SIGDN_FILESYSPATH)?;
        let pasta = caminho.to_hstring().to_os_string().into();
        CoTaskMemFree(Some(caminho.0.cast()));
        Ok(Some(pasta))
    }
}
