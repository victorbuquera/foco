//! O atalho que funciona em qualquer programa. O Windows só avisa quando esta combinação é apertada: as
//! outras teclas nunca passam por aqui.

use std::sync::mpsc::channel;
use std::thread;

use windows::Win32::UI::Input::KeyboardAndMouse::{MOD_ALT, MOD_NOREPEAT, MOD_WIN, RegisterHotKey};
use windows::Win32::UI::WindowsAndMessaging::{GetMessageW, MSG, WM_HOTKEY};

const TECLA: u32 = b'N' as u32;

/// Chama `ao_apertar`, em outra thread, a cada Win+Alt+N. Falso se outro programa já usa a combinação.
pub fn ouvir(ao_apertar: impl Fn() + Send + 'static) -> bool {
    let (envio, resposta) = channel();
    // O Windows entrega o aviso à thread que registrou, e a da tela descartaria a mensagem.
    thread::spawn(move || {
        let registrado = unsafe { RegisterHotKey(None, 1, MOD_WIN | MOD_ALT | MOD_NOREPEAT, TECLA) }.is_ok();
        let _ = envio.send(registrado);
        let mut mensagem = MSG::default();
        while registrado && unsafe { GetMessageW(&mut mensagem, None, 0, 0) }.0 > 0 {
            if mensagem.message == WM_HOTKEY {
                ao_apertar();
            }
        }
    });
    resposta.recv().unwrap_or(false)
}
