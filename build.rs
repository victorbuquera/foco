use std::path::Path;

fn main() {
    slint_build::compile("ui/app.slint").expect("falha ao compilar a interface");

    println!("cargo::rerun-if-changed=ui/foco.ico");
    if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
        let ico = std::fs::read("ui/foco.ico").expect("falha ao ler o ícone");
        let destino = Path::new(&std::env::var("OUT_DIR").unwrap()).join("foco.res");
        std::fs::write(&destino, recursos(&ico)).expect("falha ao gravar o recurso do ícone");
        println!("cargo::rustc-link-arg-bins={}", destino.display());
    }
}

/// Converte o .ico no formato .res, que o linker da Microsoft embute no executável.
fn recursos(ico: &[u8]) -> Vec<u8> {
    const RT_ICON: u16 = 3;
    const RT_GROUP_ICON: u16 = 14;
    let numero = |inicio: usize| u32::from_le_bytes(ico[inicio..inicio + 4].try_into().unwrap()) as usize;

    let mut res = recurso(0, 0, &[]);
    let mut grupo = ico[..6].to_vec();
    let quantidade = u16::from_le_bytes([ico[4], ico[5]]);
    for id in 1..=quantidade {
        let entrada = 6 + 16 * (usize::from(id) - 1);
        let (tamanho, inicio) = (numero(entrada + 8), numero(entrada + 12));
        res.extend(recurso(RT_ICON, id, &ico[inicio..inicio + tamanho]));
        // No grupo, a posição no arquivo dá lugar ao id do recurso.
        grupo.extend(&ico[entrada..entrada + 12]);
        grupo.extend(id.to_le_bytes());
    }
    res.extend(recurso(RT_GROUP_ICON, 1, &grupo));
    res
}

fn recurso(tipo: u16, id: u16, dados: &[u8]) -> Vec<u8> {
    let mut saida = Vec::new();
    saida.extend((dados.len() as u32).to_le_bytes());
    saida.extend(32u32.to_le_bytes());
    for valor in [0xffff, tipo, 0xffff, id] {
        saida.extend(valor.to_le_bytes());
    }
    saida.extend([0; 16]);
    saida.extend(dados);
    saida.resize(saida.len().next_multiple_of(4), 0);
    saida
}
