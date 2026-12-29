//! Observa a janela da frente. Lê só o nome do programa, o título e há quanto tempo o mouse e o teclado
//! estão parados: nunca as teclas nem o conteúdo da tela.

use std::collections::HashMap;
use std::ffi::c_void;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread::{self, Thread};
use std::time::Duration;

use windows::Win32::Foundation::HWND;
use windows::Win32::Storage::FileSystem::{GetFileVersionInfoSizeW, GetFileVersionInfoW, VerQueryValueW};
use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx};
use windows::Win32::System::SystemInformation::GetTickCount;
use windows::Win32::System::Threading::{
    OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
};
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::UI::Accessibility::{AccessibleObjectFromWindow, IAccessible};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO};
use windows::Win32::UI::WindowsAndMessaging::{
    GetClassNameW, GetForegroundWindow, GetWindowTextW, GetWindowThreadProcessId, OBJID_CLIENT,
};
use windows::core::{HSTRING, Interface, Owned, PCWSTR, PWSTR};

const INTERVALO: Duration = Duration::from_secs(3);
/// Hospeda os apps da loja; quem diz qual é o app é o título.
const HOSPEDEIRO: &str = "ApplicationFrameHost";
const TELA_DE_BLOQUEIO: [&str; 2] = ["LockApp", "LogonUI"];

#[derive(Debug, Clone, PartialEq)]
pub struct Janela {
    pub programa: String,
    pub titulo: String,
    pub parado_ms: i64,
}

/// Lê em outra thread, para um programa travado não travar a tela do Foco.
pub struct Observador {
    ligado: Arc<AtomicBool>,
    leitura: Thread,
    janelas: Receiver<Janela>,
}

impl Observador {
    /// Começa desligado.
    pub fn novo() -> Self {
        let ligado = Arc::new(AtomicBool::new(false));
        let (envio, janelas) = channel();
        let sinal = ligado.clone();
        let leitura = thread::spawn(move || observar(&sinal, &envio)).thread().clone();
        Self { ligado, leitura, janelas }
    }

    /// Desligado, nenhuma janela é lida.
    pub fn ligar(&self, ligado: bool) {
        self.ligado.store(ligado, Ordering::Relaxed);
        self.leitura.unpark();
    }

    pub fn novas(&self) -> impl Iterator<Item = Janela> {
        self.janelas.try_iter()
    }
}

fn observar(ligado: &AtomicBool, envio: &Sender<Janela>) {
    let mut leitor = Leitor::novo();
    loop {
        if !ligado.load(Ordering::Relaxed) {
            thread::park();
            continue;
        }
        if let Some(janela) = leitor.ler(unsafe { GetForegroundWindow() })
            && envio.send(janela).is_err()
        {
            return;
        }
        thread::sleep(INTERVALO);
    }
}

struct Leitor {
    /// Última janela liberada. Enquanto ela não muda, não é preciso perguntar de novo se é anônima.
    liberada: Option<(HWND, String, String)>,
    nomes: HashMap<PathBuf, String>,
}

impl Leitor {
    fn novo() -> Self {
        // Falhar aqui só faz a consulta de acessibilidade falhar, e aí a janela conta como anônima.
        let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        Self { liberada: None, nomes: HashMap::new() }
    }

    fn ler(&mut self, janela: HWND) -> Option<Janela> {
        let mut processo = 0;
        unsafe { GetWindowThreadProcessId(janela, Some(&mut processo)) };
        if processo == 0 || processo == std::process::id() {
            return None;
        }
        let titulo = texto(|buffer| unsafe { GetWindowTextW(janela, buffer) });
        if let Some((liberada, mesmo_titulo, programa)) = &self.liberada
            && (*liberada, mesmo_titulo) == (janela, &titulo)
        {
            return Some(Janela { programa: programa.clone(), titulo, parado_ms: parado_ms() });
        }

        self.liberada = None;
        if de_navegador(janela) && anonima(&titulo, nome_acessivel(janela).as_deref()) {
            return None;
        }
        let executavel = executavel(processo)?;
        let arquivo = executavel.file_stem()?.to_string_lossy().into_owned();
        if TELA_DE_BLOQUEIO.contains(&arquivo.as_str()) {
            return None;
        }
        let programa = if arquivo == HOSPEDEIRO {
            titulo.rsplit(" - ").next().unwrap_or_default().to_owned()
        } else {
            let descrever = || descricao(&executavel).unwrap_or(arquivo);
            self.nomes.entry(executavel.clone()).or_insert_with(descrever).clone()
        };
        self.liberada = Some((janela, titulo.clone(), programa.clone()));
        Some(Janela { programa, titulo, parado_ms: parado_ms() })
    }
}

/// Todo navegador baseado no Chromium ou no Firefox, mesmo os que ainda não existem.
fn de_navegador(janela: HWND) -> bool {
    let classe = texto(|buffer| unsafe { GetClassNameW(janela, buffer) });
    classe.starts_with("Chrome_WidgetWin") || classe == "MozillaWindowClass"
}

/// O título de uma janela anônima do Brave ou do Chrome é igual ao de uma normal. O que muda é o nome que
/// ela dá aos leitores de tela: "Página - Brave (Privado)". Sem esse nome, na dúvida, conta como anônima.
fn anonima(titulo: &str, acessivel: Option<&str>) -> bool {
    let Some(acessivel) = acessivel.map(str::trim).filter(|nome| !nome.is_empty()) else { return true };
    let marca = acessivel.rfind('(').map(|inicio| &acessivel[inicio..]).filter(|marca| marca.ends_with(')'));
    marca.is_some_and(|marca| !titulo.trim_end().ends_with(marca))
}

fn nome_acessivel(janela: HWND) -> Option<String> {
    let mut objeto: *mut c_void = std::ptr::null_mut();
    unsafe {
        AccessibleObjectFromWindow(janela, OBJID_CLIENT.0 as u32, &IAccessible::IID, &mut objeto).ok()?;
        let objeto = IAccessible::from_raw(objeto);
        Some(objeto.get_accName(&VARIANT::from(0)).ok()?.to_string())
    }
}

/// Há quanto tempo o mouse e o teclado estão parados.
pub fn parado_ms() -> i64 {
    let mut ultima = LASTINPUTINFO { cbSize: size_of::<LASTINPUTINFO>() as u32, dwTime: 0 };
    if !unsafe { GetLastInputInfo(&mut ultima) }.as_bool() {
        return 0;
    }
    // O contador do Windows volta a zero a cada 49 dias.
    unsafe { GetTickCount() }.wrapping_sub(ultima.dwTime).into()
}

fn executavel(processo: u32) -> Option<PathBuf> {
    let mut buffer = [0; 1024];
    let mut tamanho = buffer.len() as u32;
    unsafe {
        let processo = Owned::new(OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, processo).ok()?);
        let caminho = PWSTR(buffer.as_mut_ptr());
        QueryFullProcessImageNameW(*processo, PROCESS_NAME_WIN32, caminho, &mut tamanho).ok()?;
    }
    Some(String::from_utf16_lossy(&buffer[..tamanho as usize]).into())
}

/// Nome do programa como o Gerenciador de Tarefas mostra: "Adobe Photoshop 2026" em vez de "Photoshop.exe".
fn descricao(executavel: &Path) -> Option<String> {
    let arquivo = HSTRING::from(executavel);
    let mut dados = vec![0u8; unsafe { GetFileVersionInfoSizeW(&arquivo, None) } as usize];
    unsafe { GetFileVersionInfoW(&arquivo, None, dados.len() as u32, dados.as_mut_ptr().cast()) }.ok()?;

    let consultar = |campo: &str| {
        let (mut inicio, mut tamanho) = (std::ptr::null_mut(), 0);
        let campo = HSTRING::from(campo);
        let achou = unsafe {
            VerQueryValueW(dados.as_ptr().cast(), PCWSTR(campo.as_ptr()), &mut inicio, &mut tamanho)
        };
        (achou.as_bool() && tamanho > 0).then_some((inicio.cast::<u16>(), tamanho as usize))
    };
    let (idioma, _) = consultar("\\VarFileInfo\\Translation")?;
    let (idioma, pagina) = unsafe { (*idioma, *idioma.add(1)) };
    let (texto, tamanho) = consultar(&format!("\\StringFileInfo\\{idioma:04x}{pagina:04x}\\FileDescription"))?;
    let texto = String::from_utf16_lossy(unsafe { std::slice::from_raw_parts(texto, tamanho) });
    let texto = texto.trim_end_matches('\0').trim();
    (!texto.is_empty()).then(|| texto.to_owned())
}

fn texto(ler: impl FnOnce(&mut [u16]) -> i32) -> String {
    let mut buffer = [0; 512];
    let tamanho = ler(&mut buffer).max(0) as usize;
    String::from_utf16_lossy(&buffer[..tamanho])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn janela_normal_nao_e_anonima() {
        assert!(!anonima("Página - Brave", Some("Página - Brave")));
        assert!(!anonima("Página - Brave", Some("Página - Áudio em reprodução - Brave")));
        assert!(!anonima("Página - Brave", Some("Página - Brave - Victor")));
        assert!(!anonima("Álbum (2)", Some("Álbum (2)")));
    }

    #[test]
    fn janela_anonima_se_revela_pelo_nome_acessivel() {
        assert!(anonima("Página - Brave", Some("Página - Brave (Privado)")));
        assert!(anonima("Página - Brave", Some("Página - Erro de rede - Brave (Privado)")));
        assert!(anonima("Página - Brave", Some("Página - Brave (visitante)")));
        assert!(anonima("Página - Google Chrome", Some("Página - Google Chrome (Modo anônimo)")));
        assert!(anonima("App (2)", Some("App (2) (Privado)")));
        assert!(anonima(
            "Página — [InPrivate] — Microsoft\u{200b} Edge",
            Some("Página — Microsoft Edge (InPrivate)")
        ));
    }

    #[test]
    fn na_duvida_a_janela_conta_como_anonima() {
        assert!(anonima("Página - Brave", None));
        assert!(anonima("Página - Brave", Some("")));
    }

    /// Abre os navegadores instalados, minimizados e com um perfil vazio, para conferir se eles ainda marcam a
    /// janela anônima do jeito que `anonima` espera: `cargo test --lib -- --ignored`.
    #[test]
    #[ignore = "abre os navegadores instalados"]
    fn navegadores_instalados_ainda_marcam_a_janela_anonima() {
        let mut leitor = Leitor::novo();
        let mut testados = 0;
        for (navegador, anonimo) in [
            ("BraveSoftware/Brave-Browser/Application/brave.exe", "--incognito"),
            ("Google/Chrome/Application/chrome.exe", "--incognito"),
            ("Microsoft/Edge/Application/msedge.exe", "--inprivate"),
        ] {
            let pastas = ["C:/Program Files", "C:/Program Files (x86)"];
            let Some(executavel) = pastas.map(|p| Path::new(p).join(navegador)).into_iter().find(|p| p.exists())
            else {
                continue;
            };
            for (modo, esperada) in [("--new-window", true), (anonimo, false)] {
                let aberto = navegador::Aberto::novo(&executavel, modo);
                let lida = leitor.ler(aberto.janela).is_some();
                assert_eq!(lida, esperada, "{navegador} {modo}");
                testados += 1;
            }
        }
        assert!(testados > 0, "nenhum navegador encontrado");
    }

    mod navegador {
        use super::*;
        use std::process::Command;
        use windows::Win32::Foundation::LPARAM;
        use windows::Win32::UI::WindowsAndMessaging::EnumWindows;
        use windows::core::BOOL;

        pub struct Aberto {
            pub janela: HWND,
            perfil: PathBuf,
        }

        impl Aberto {
            pub fn novo(executavel: &Path, modo: &str) -> Self {
                let marca = format!("foco{}{}", std::process::id(), modo.replace('-', ""));
                let perfil = std::env::temp_dir().join(&marca);
                Command::new("cmd")
                    .args(["/C", "start", "", "/MIN"])
                    .arg(executavel)
                    .arg(format!("--user-data-dir={}", perfil.display()))
                    .args(["--no-first-run", "--no-default-browser-check", "--disable-background-mode", modo])
                    .arg(format!("data:text/html,<title>{marca}</title>").replace('<', "%3C").replace('>', "%3E"))
                    .status()
                    .unwrap();
                for _ in 0..60 {
                    thread::sleep(Duration::from_millis(250));
                    if let Some(janela) = procurar(&marca) {
                        return Self { janela, perfil };
                    }
                }
                panic!("a janela {marca} não abriu");
            }
        }

        impl Drop for Aberto {
            fn drop(&mut self) {
                let mut processo = 0;
                unsafe { GetWindowThreadProcessId(self.janela, Some(&mut processo)) };
                let _ = Command::new("taskkill").args(["/T", "/F", "/PID", &processo.to_string()]).output();
                thread::sleep(Duration::from_millis(500));
                let _ = std::fs::remove_dir_all(&self.perfil);
            }
        }

        fn procurar(marca: &str) -> Option<HWND> {
            unsafe extern "system" fn visitar(janela: HWND, dados: LPARAM) -> BOOL {
                let (marca, achada) = unsafe { &mut *(dados.0 as *mut (&str, Option<HWND>)) };
                let titulo = texto(|buffer| unsafe { GetWindowTextW(janela, buffer) });
                // Enquanto a página carrega, o título ainda é o endereço.
                if titulo.starts_with(*marca) && de_navegador(janela) {
                    *achada = Some(janela);
                }
                (achada.is_none()).into()
            }
            let mut dados = (marca, None);
            let _ = unsafe { EnumWindows(Some(visitar), LPARAM(&raw mut dados as isize)) };
            dados.1
        }
    }
}
