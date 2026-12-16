//! Print the built-in LibrarySpec for a backend prompt generator. No window needed.
fn main() -> Result<(), serde_json::Error> {
    let spec = openui_rune::Library::default().spec();
    serde_json::to_writer_pretty(std::io::stdout().lock(), &spec)
}
