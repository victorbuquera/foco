//! Regrava ui/foco.ico depois de mudar o desenho em src/icone.rs.

fn main() -> std::io::Result<()> {
    std::fs::write(concat!(env!("CARGO_MANIFEST_DIR"), "/ui/foco.ico"), foco::icone::ico())
}
