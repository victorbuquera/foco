//! Onde uma janela abre na tela.

use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use slint::{ComponentHandle, PhysicalPosition, PhysicalSize, PlatformError, Window};
use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::Graphics::Gdi::{
    GetDC, GetDeviceCaps, GetMonitorInfoW, LOGPIXELSX, MONITOR_DEFAULTTOPRIMARY, MONITORINFO, MonitorFromWindow,
    ReleaseDC,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GWL_EXSTYLE, GetForegroundWindow, GetWindowLongPtrW, GetWindowPlacement, HWND_TOPMOST, SWP_NOACTIVATE,
    SWP_NOMOVE, SWP_NOSIZE, SetForegroundWindow, SetWindowLongPtrW, SetWindowPlacement, SetWindowPos,
    WINDOWPLACEMENT, WS_EX_APPWINDOW, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
};

/// Barra de título e bordas que o Windows põe em volta da janela, em pixels lógicos.
const MOLDURA: [f32; 2] = [16.0, 39.0];
/// Entre a borda da tela e as janelas sem moldura, em pixels lógicos.
const MARGEM: f32 = 12.0;
/// A parte da moldura que não se vê: encostada na borda da tela, a janela passa dela isto.
const SOBRA: f32 = 8.0;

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

/// Põe no meio do monitor principal uma janela que ainda não apareceu. `tamanho` em pixels lógicos.
pub fn centralizar(janela: &Window, tamanho: [f32; 2]) {
    let (posicao, tamanho) = no_meio(area_de_trabalho(None), escala_do_sistema(), tamanho);
    janela.set_position(posicao);
    janela.set_size(tamanho);
}

/// Muda o tamanho sem tirar a janela do lugar, a não ser que ela fosse sair do monitor.
pub fn redimensionar(janela: &Window, tamanho: PhysicalSize) {
    let area = area_de_trabalho(identificador(janela));
    let (posicao, tamanho) = sem_sair(area, janela.scale_factor(), janela.position(), tamanho);
    // Crescer antes de mudar de lugar poderia jogá-la no monitor ao lado, com a escala de lá.
    janela.set_position(posicao);
    janela.set_size(tamanho);
}

/// O tamanho que a janela maximizada terá ao sair da tela inteira.
pub fn tamanho_restaurado(janela: &Window) -> Option<PhysicalSize> {
    let lugar = lugar_da_janela(identificador(janela)?)?.rcNormalPosition;
    let [borda, titulo] = moldura(janela.scale_factor());
    let lado = |inicio: i32, fim: i32, moldura: i32| (fim - inicio - moldura).max(1) as u32;
    Some(PhysicalSize::new(lado(lugar.left, lugar.right, borda), lado(lugar.top, lugar.bottom, titulo)))
}

/// Muda esse tamanho sem tirar a janela da tela inteira.
pub fn redimensionar_restaurada(janela: &Window, tamanho: PhysicalSize) {
    let Some(identificador) = identificador(janela) else { return };
    let Some(mut lugar) = lugar_da_janela(identificador) else { return };
    let (area, tela) = area_e_tela(Some(identificador));
    // O Windows conta este lugar a partir da barra de tarefas, quando ela fica no alto ou à esquerda.
    let desvio = [area.left - tela.left, area.top - tela.top];
    let normal = &mut lugar.rcNormalPosition;
    let posicao = PhysicalPosition::new(normal.left + desvio[0], normal.top + desvio[1]);
    let escala = janela.scale_factor();
    let (posicao, tamanho) = sem_sair(area, escala, posicao, tamanho);
    let [borda, titulo] = moldura(escala);
    let (esquerda, alto) = (posicao.x - desvio[0], posicao.y - desvio[1]);
    *normal = RECT {
        left: esquerda,
        top: alto,
        right: esquerda + tamanho.width as i32 + borda,
        bottom: alto + tamanho.height as i32 + titulo,
    };
    let _ = unsafe { SetWindowPlacement(identificador, &lugar) };
}

fn lugar_da_janela(janela: HWND) -> Option<WINDOWPLACEMENT> {
    let mut lugar = WINDOWPLACEMENT { length: size_of::<WINDOWPLACEMENT>() as u32, ..Default::default() };
    unsafe { GetWindowPlacement(janela, &mut lugar) }.ok()?;
    Some(lugar)
}

fn moldura(escala: f32) -> [i32; 2] {
    MOLDURA.map(|lado| (lado * escala) as i32)
}

/// Antes de aparecer, a janela ainda não sabe a escala dela.
fn escala_do_sistema() -> f32 {
    unsafe {
        let tela = GetDC(None);
        let pontos = GetDeviceCaps(Some(tela), LOGPIXELSX);
        ReleaseDC(None, tela);
        if pontos > 0 { pontos as f32 / 96.0 } else { 1.0 }
    }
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
    area_e_tela(janela).0
}

/// O monitor sem a barra de tarefas e inteiro.
fn area_e_tela(janela: Option<HWND>) -> (RECT, RECT) {
    let mut monitor = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
    unsafe {
        let qual = MonitorFromWindow(janela.unwrap_or_default(), MONITOR_DEFAULTTOPRIMARY);
        let _ = GetMonitorInfoW(qual, &mut monitor);
    }
    (monitor.rcWork, monitor.rcMonitor)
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

fn sem_sair(
    area: RECT,
    escala: f32,
    posicao: PhysicalPosition,
    tamanho: PhysicalSize,
) -> (PhysicalPosition, PhysicalSize) {
    let encaixar = |inicio: i32, fim: i32, eixo: usize, posicao: i32, tamanho: u32, sobra: f32| {
        let moldura = moldura(escala)[eixo];
        let tamanho = (tamanho as i32).min(fim - inicio - moldura);
        let sobra = (sobra * escala) as i32;
        (posicao.min(fim - tamanho - moldura + sobra).max(inicio - sobra), tamanho as u32)
    };
    let (x, largura) = encaixar(area.left, area.right, 0, posicao.x, tamanho.width, SOBRA);
    let (y, altura) = encaixar(area.top, area.bottom, 1, posicao.y, tamanho.height, 0.0);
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
    fn muda_de_tamanho_sem_sair_do_monitor() {
        let area = RECT { left: 0, top: 0, right: 1920, bottom: 1032 };
        let mudar = |x, y, largura, altura| {
            sem_sair(area, 1.0, PhysicalPosition::new(x, y), PhysicalSize::new(largura, altura))
        };
        assert_eq!(mudar(100, 5, 1540, 984), lugar(100, 5, 1540, 984));
        assert_eq!(mudar(1400, 200, 1540, 984), lugar(372, 9, 1540, 984));
        assert_eq!(mudar(-8, 0, 420, 740), lugar(-8, 0, 420, 740), "encostada na borda, ela não se mexe");
        assert_eq!(mudar(-8, -8, 420, 740), lugar(-8, 0, 420, 740), "maximizada, o alto dela fica escondido");
        assert_eq!(mudar(50, 50, 2500, 1500), lugar(8, 0, 1904, 993), "o que não cabe encolhe");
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
