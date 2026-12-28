//! Onde uma janela abre na tela.

use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use slint::{PhysicalPosition, PhysicalSize, Window};
use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::Graphics::Gdi::{GetMonitorInfoW, MONITOR_DEFAULTTOPRIMARY, MONITORINFO, MonitorFromWindow};

/// Barra de título e bordas que o Windows põe em volta da janela, em pixels lógicos.
const MOLDURA: [f32; 2] = [16.0, 39.0];

/// Põe a janela no meio do monitor em que está a outra. `tamanho` em pixels lógicos.
pub fn centralizar(janela: &Window, perto_de: &Window, tamanho: [f32; 2]) {
    let (posicao, tamanho) = no_meio(area_de_trabalho(perto_de), perto_de.scale_factor(), tamanho);
    janela.set_position(posicao);
    janela.set_size(tamanho);
}

/// Nulo enquanto o Windows não criou a janela.
pub fn identificador(janela: &Window) -> Option<HWND> {
    match janela.window_handle().window_handle().ok()?.as_raw() {
        RawWindowHandle::Win32(janela) => Some(HWND(janela.hwnd.get() as *mut _)),
        _ => None,
    }
}

/// O monitor sem a barra de tarefas.
fn area_de_trabalho(janela: &Window) -> RECT {
    let mut monitor = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
    unsafe {
        let qual = MonitorFromWindow(identificador(janela).unwrap_or_default(), MONITOR_DEFAULTTOPRIMARY);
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
    fn encolhe_para_caber_com_a_moldura() {
        let area = RECT { left: 0, top: 0, right: 1920, bottom: 1032 };
        assert_eq!(no_meio(area, 1.5, [1120.0, 950.0]), lugar(108, 0, 1680, 973));
    }
}
