use std::{env, fs, path::PathBuf};

fn main() {
    let root = PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").expect("manifest dir"));
    let source = root.join("../../src/threads.rs");
    println!("cargo:rerun-if-changed={}", source.display());
    let text = fs::read_to_string(source).expect("actual threads source");
    let signature = "fn notify(&mut self, pos: usize, count: u64) -> u64";
    let matches: Vec<_> = text.match_indices(signature).collect();
    assert_eq!(matches.len(), 1, "unsupported emitted notify shape");
    let start = matches[0].0;
    let body_start = start + text[start..].find('{').expect("notify body");
    let mut depth = 0;
    let mut end = None;
    for (i, ch) in text[body_start..].char_indices() {
        match ch {
            '{' => depth += 1,
            '}' => {
                depth -= 1;
                if depth == 0 {
                    end = Some(body_start + i + 1);
                    break;
                }
            }
            _ => {}
        }
    }
    let actual = &text[start..end.expect("balanced notify")];
    let good = format!("impl Shared {{ {} }}\n", actual);
    // Only the negative model changes the source-derived count expression.
    let count = "queue.len().min(count as u32 as usize)";
    assert_eq!(actual.matches(count).count(), 1, "unknown negative-control target");
    let wrong = actual
        .replacen("fn notify(", "fn notify_wrong(", 1)
        .replacen(count, "queue.len().min(0)", 1);
    let models = format!("{good}impl Shared {{ #[allow(unused_variables)] {wrong} }}\n");
    let out = PathBuf::from(env::var_os("OUT_DIR").expect("OUT_DIR"));
    fs::write(out.join("actual_notify.rs"), models).expect("write proof-only source");
}
