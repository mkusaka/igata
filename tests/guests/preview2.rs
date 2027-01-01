//! A native Rust WASI 0.2 command. The host must pass only the requested inputs.
fn main() {
    use std::io::{IsTerminal, Read};
    assert!(!std::io::stdin().is_terminal(), "unexpected terminal stdin");
    assert!(!std::io::stdout().is_terminal(), "unexpected terminal stdout");
    assert!(!std::io::stderr().is_terminal(), "unexpected terminal stderr");
    let mut input = String::new();
    std::io::stdin().read_to_string(&mut input).unwrap();
    assert_eq!(std::fs::read_to_string("/guest/note").unwrap(), "snapshot");
    assert!(std::fs::write("/guest/note", b"immutable").is_err());
    std::fs::write("/guest/temp", b"contents").unwrap();
    assert_eq!(std::fs::read("/guest/temp").unwrap(), b"contents");
    std::fs::remove_file("/guest/temp").unwrap();
    assert!(!std::path::Path::new("/guest/temp").exists());
    let name = std::env::args().nth(1).unwrap();
    let prefix = std::env::var("IGATA_GREETING").unwrap();
    assert!(std::env::var_os("HOME").is_none());
    println!("{prefix}, {name}! {input}");
    eprintln!("bytes={}", input.len());
}
