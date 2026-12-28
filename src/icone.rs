//! Ícone "colchete-timer": quatro cantos de foco de câmera em volta de um ponto.
//!
//! Todas as medidas são múltiplos de 1/8 do lado, para as bordas caírem em pixels inteiros
//! de 16 a 256 px, inclusive quando o Windows reduz o ícone.

pub const TAMANHOS: [u32; 7] = [16, 24, 32, 48, 64, 128, 256];

type Cor = [u8; 3];
const FUNDO: Cor = [0x0d, 0x0d, 0x0d];
const AZUL: Cor = [0x4a, 0x9e, 0xff];
const APAGADO: Cor = [0x5a, 0x5a, 0x5a];

const AMOSTRAS: u32 = 8;

/// Pixels RGBA, linha a linha. Os cantos acendem em sentido horário, a partir do superior esquerdo.
pub fn desenhar(lado: u32, acesos: u32) -> Vec<u8> {
    let mut pixels = Vec::with_capacity((lado * lado * 4) as usize);
    for y in 0..lado {
        for x in 0..lado {
            let mut soma = [0u32; 3];
            let mut cobertura = 0;
            for amostra in 0..AMOSTRAS * AMOSTRAS {
                let posicao = |pixel: u32, sub: u32| {
                    (pixel as f32 + (sub as f32 + 0.5) / AMOSTRAS as f32) / lado as f32
                };
                let (px, py) = (posicao(x, amostra % AMOSTRAS), posicao(y, amostra / AMOSTRAS));
                if let Some(cor) = cor_em(px, py, acesos) {
                    cobertura += 1;
                    for (total, canal) in soma.iter_mut().zip(cor) {
                        *total += u32::from(canal);
                    }
                }
            }
            pixels.extend(soma.map(|total| (total / cobertura.max(1)) as u8));
            pixels.push((cobertura * 255 / (AMOSTRAS * AMOSTRAS)) as u8);
        }
    }
    pixels
}

/// `x` e `y` vão de 0 a 1.
fn cor_em(x: f32, y: f32, acesos: u32) -> Option<Cor> {
    if !no_quadrado(x, y, 0.0, 0.1875) {
        return None;
    }
    if (x - 0.5).hypot(y - 0.5) <= 0.125 {
        return Some(AZUL);
    }
    // Distância até a borda mais próxima: os quatro cantos viram o mesmo desenho.
    let (dx, dy) = (x.min(1.0 - x), y.min(1.0 - y));
    let no_traco = no_quadrado(x, y, 0.125, 0.125) && (dx < 0.25 || dy < 0.25);
    if !no_traco || dx >= 0.375 || dy >= 0.375 {
        return Some(FUNDO);
    }
    let canto = match (x < 0.5, y < 0.5) {
        (true, true) => 0,
        (false, true) => 1,
        (false, false) => 2,
        (true, false) => 3,
    };
    Some(if canto < acesos { AZUL } else { APAGADO })
}

fn no_quadrado(x: f32, y: f32, margem: f32, raio: f32) -> bool {
    let (dx, dy) = (x.min(1.0 - x) - margem, y.min(1.0 - y) - margem);
    dx >= 0.0 && dy >= 0.0 && (dx >= raio || dy >= raio || (raio - dx).hypot(raio - dy) <= raio)
}

/// Arquivo .ico com todos os [`TAMANHOS`], sem compressão.
pub fn ico() -> Vec<u8> {
    let mut cabecalho = Vec::new();
    for valor in [0u16, 1, TAMANHOS.len() as u16] {
        cabecalho.extend(valor.to_le_bytes());
    }
    let mut imagens = Vec::new();
    let inicio = 6 + 16 * TAMANHOS.len();
    for lado in TAMANHOS {
        let imagem = bitmap(lado);
        // No formato, 0 quer dizer 256.
        cabecalho.extend([lado as u8, lado as u8, 0, 0, 1, 0, 32, 0]);
        cabecalho.extend((imagem.len() as u32).to_le_bytes());
        cabecalho.extend(((inicio + imagens.len()) as u32).to_le_bytes());
        imagens.extend(imagem);
    }
    cabecalho.extend(imagens);
    cabecalho
}

/// BITMAPINFOHEADER, pixels BGRA de baixo para cima e a máscara de 1 bit, vazia por causa do alfa.
fn bitmap(lado: u32) -> Vec<u8> {
    let mut dados = Vec::new();
    for valor in [40, lado, lado * 2, 1 | 32 << 16, 0, 0, 0, 0, 0, 0] {
        dados.extend(valor.to_le_bytes());
    }
    let pixels = desenhar(lado, 4);
    for linha in pixels.chunks_exact(lado as usize * 4).rev() {
        for pixel in linha.chunks_exact(4) {
            dados.extend([pixel[2], pixel[1], pixel[0], pixel[3]]);
        }
    }
    let bytes_da_mascara = lado.div_ceil(32) * 4 * lado;
    dados.resize(dados.len() + bytes_da_mascara as usize, 0);
    dados
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cor(pixels: &[u8], lado: u32, x: u32, y: u32) -> &[u8] {
        let inicio = ((y * lado + x) * 4) as usize;
        &pixels[inicio..inicio + 3]
    }

    #[test]
    fn cantos_acendem_em_sentido_horario() {
        for lado in TAMANHOS {
            let (perto, longe) = (lado * 5 / 16, lado - 1 - lado * 5 / 16);
            let (cima, baixo) = (lado * 3 / 16, lado - 1 - lado * 3 / 16);
            let cantos = [(perto, cima), (longe, cima), (longe, baixo), (perto, baixo)];
            for acesos in 0..=4 {
                let pixels = desenhar(lado, acesos);
                for (indice, (x, y)) in cantos.into_iter().enumerate() {
                    let esperada = if (indice as u32) < acesos { AZUL } else { APAGADO };
                    assert_eq!(cor(&pixels, lado, x, y), esperada, "{lado}px, {acesos} acesos, canto {indice}");
                }
                assert_eq!(cor(&pixels, lado, lado / 2, lado / 2), AZUL);
                assert!(pixels[3] < 32, "a quina deve ser transparente");
            }
        }
    }

    #[test]
    fn ico_do_projeto_esta_atualizado() {
        assert!(include_bytes!("../ui/foco.ico") == &ico()[..], "rode: cargo run --example gerar_icone");
    }
}
