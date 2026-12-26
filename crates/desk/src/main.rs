//! The native window without a mod runtime.
fn main() {
    if let Err(e) = desk::launch(feed::icons::Icons, ()) {
        eprintln!("herdr-native: {e:#}");
        std::process::exit(1);
    }
}
