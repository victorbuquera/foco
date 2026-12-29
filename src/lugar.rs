//! Onde uma janela abre na tela.

use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use slint::{ComponentHandle, PhysicalPosition, PhysicalSize, PlatformError, Window};
use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::Graphics::Gdi::{GetMonitorInfoW, MONITOR_DEFAULTTOPRIMARY, MONITORINFO, MonitorFromWindow};
use windows::Win32::UI::WindowsAndMessaging::{
    GWL_EXSTYLE, GetForegroundWindow, GetWindowLongPtrW, HWND_TOPMOST, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE,
    SetForegroundWindow, SetWindowLongPtrW, SetWindowPos, WS_EX_APPWINDOW, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
};

/// Barra de título e bordas que o Windows põe em volta da janela, em pixels lógicos.
const MOLDURA: [f32; 2] = [16.0, 39.0];
/// Entre a borda da tela e as janelas sem moldura, em pixels lógicos.
const MARGEM: f32 = 12.0;

/// Em que ponto do monitor fica uma janela sem moldura.
#[derive(Clone, Copy)]
pub enum Ponto {
    /// Encostada no alto, no meio.
    Alto,
    /// Onde os olhos procuram uma busca: no meio, a um quarto da altura.
    Busca,
    /// No canto de baixo, à direita, como as notificações do Windows.
    Canto,
}

/// Põe a janela no meio do monitor em que está a outra. `tamanho` em pixels lógicos.
pub fn centralizar(janela: &Window, perto_de: &Window, tamanho: [f32; 2]) {
    let (posicao, tamanho) = no_meio(area_de_trabalho(identificador(perto_de)), perto_de.scale_factor(), tamanho);
    janela.set_position(posicao);
    janela.set_size(tamanho);
}

/// Põe a janela num ponto do monitor em que `perto_de` está. `tamanho` em pixels lógicos.
pub fn colocar(janela: &Window, perto_de: Option<HWND>, ponto: Ponto, tamanho: [f32; 2]) {
    janela.set_position(no_ponto(area_de_trabalho(perto_de), janela.scale_factor(), ponto, tamanho));
}

pub fn na_frente() -> HWND {
    unsafe { GetForegroundWindow() }
}

pub fn trazer_para_a_frente(janela: HWND) {
    // Se o Windows negar, o botão da barra de tarefas pisca.
    let _ = unsafe { SetForegroundWindow(janela) };
}

/// Mostra sem tirar o teclado de quem está na frente.
pub fn mostrar_sem_ativar(janela: &impl ComponentHandle) -> Result<(), PlatformError> {
    let frente = na_frente();
    manter_discreta(janela.window());
    janela.show()?;
    manter_discreta(janela.window());
    if !frente.is_invalid() && na_frente() != frente {
        trazer_para_a_frente(frente);
    }
    Ok(())
}

/// Fora da barra de tarefas, por cima de todas, e um clique nela não tira o foco do outro programa.
/// O Slint refaz os estilos da janela quando muda alguma coisa nela, então isto se repete.
pub fn manter_discreta(janela: &Window) {
    let Some(janela) = identificador(janela) else { return };
    unsafe {
        let atual = GetWindowLongPtrW(janela, GWL_EXSTYLE);
        let certo = (atual | (WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW).0 as isize) & !(WS_EX_APPWINDOW.0 as isize);
        if certo != atual {
            SetWindowLongPtrW(janela, GWL_EXSTYLE, certo);
            let como = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE;
            let _ = SetWindowPos(janela, Some(HWND_TOPMOST), 0, 0, 0, 0, como);
        }
    }
}

/// Nulo enquanto o Windows não criou a janela.
pub fn identificador(janela: &Window) -> Option<HWND> {
    match janela.window_handle().window_handle().ok()?.as_raw() {
        RawWindowHandle::Win32(janela) => Some(HWND(janela.hwnd.get() as *mut _)),
        _ => None,
    }
}

/// O monitor sem a barra de tarefas.
fn area_de_trabalho(janela: Option<HWND>) -> RECT {
    let mut monitor = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
    unsafe {
        let qual = MonitorFromWindow(janela.unwrap_or_default(), MONITOR_DEFAULTTOPRIMARY);
        let _ = GetMonitorInfoW(qual, &mut monitor);
    }
    monitor.rcWork
}

/// Encolhe o que não couber.
fn no_meio(area: RECT, escala: f32, tamanho: [f32; 2]) -> (PhysicalPosition, PhysicalSize) {
    let encaixar = |inicio: i32, fim: i32, eixo: usize| {
        let disponivel = (fim - inicio) as f32 - MOLDURA[eixo] * escala;
        let tamanho = (tamanho[eixo] * escala).min(disponivel);
        (inicio + ((disponivel - tamanho) / 2.0) as i32, tamanho as u32)
    };
    let (x, largura) = encaixar(area.left, area.right, 0);
    let (y, altura) = encaixar(area.top, area.bottom, 1);
    (PhysicalPosition::new(x, y), PhysicalSize::new(largura, altura))
}

fn no_ponto(area: RECT, escala: f32, ponto: Ponto, tamanho: [f32; 2]) -> PhysicalPosition {
    let [largura, altura] = tamanho.map(|lado| (lado * escala) as i32);
    let margem = (MARGEM * escala) as i32;
    let meio = area.left + (area.right - area.left - largura) / 2;
    match ponto {
        Ponto::Alto => PhysicalPosition::new(meio, area.top + margem),
        Ponto::Busca => PhysicalPosition::new(meio, area.top + (area.bottom - area.top) / 4),
        Ponto::Canto => PhysicalPosition::new(area.right - largura - margem, area.bottom - altura - margem),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lugar(x: i32, y: i32, largura: u32, altura: u32) -> (PhysicalPosition, PhysicalSize) {
        (PhysicalPosition::new(x, y), PhysicalSize::new(largura, altura))
    }

    #[test]
    fn abre_no_meio_do_monitor() {
        let area = RECT { left: 0, top: 0, right: 1920, bottom: 1032 };
        assert_eq!(no_meio(area, 1.0, [1120.0, 950.0]), lugar(392, 21, 1120, 950));
        let a_esquerda = RECT { left: -1920, top: 0, right: 0, bottom: 1032 };
        assert_eq!(no_meio(a_esquerda, 1.0, [1120.0, 950.0]), lugar(-1528, 21, 1120, 950));
    }

    #[test]
    fn as_janelas_sem_moldura_ficam_no_monitor_certo() {
        let area = RECT { left: -1920, top: 0, right: 0, bottom: 1040 };
        let onde = |ponto, escala| no_ponto(area, escala, ponto, [400.0, 100.0]);
        assert_eq!(onde(Ponto::Alto, 1.0), PhysicalPosition::new(-1160, 12));
        assert_eq!(onde(Ponto::Busca, 1.0), PhysicalPosition::new(-1160, 260));
        assert_eq!(onde(Ponto::Canto, 1.5), PhysicalPosition::new(-618, 872));
    }

    #[test]
    fn encolhe_para_caber_com_a_moldura() {
        let area = RECT { left: 0, top: 0, right: 1920, bottom: 1032 };
        assert_eq!(no_meio(area, 1.5, [1120.0, 950.0]), lugar(108, 0, 1680, 973));
    }
}
