//! Stream the catalog to a backend without requiring a Rune window.
fn main() -> Result<(), serde_json::Error> {
    serde_json::to_writer_pretty(std::io::stdout().lock(), &openui_rune::catalog::spec())
}
