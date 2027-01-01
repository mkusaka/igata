//! Build-time source extraction for the separate worker-reply model only.
//! No production package depends on this crate. The result is an extracted
//! method running over model types, not a native worker/executor proof.
use std::{env, fs, path::PathBuf};

const RESPONSE: &str = r#"    type Response = Result<Vec<u64>, Trap>;
"#;
const LOCK: &str = r#"    fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
        m.lock().unwrap_or_else(|poison| poison.into_inner())
    }
"#;
const COMPLETE: &str = r#"    impl Reply {
        fn complete(&self, value: Response) {
            let wake = {
                let mut state = lock(&self.state);
                state.result = Some(value);
                state.waker.take()
            };
            self.ready.notify_one();
            if let Some(waker) = wake {
                waker.wake();
            }
        }
    }
"#;
const POLL: &str = r#"        fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Response> {
            // Clone and drop external wakers outside the critical section.
            let waker = cx.waker().clone();
            let mut state = lock(&self.0.state);
            if let Some(result) = state.result.take() {
                return Poll::Ready(result);
            }
            let previous = state.waker.replace(waker);
            drop(state);
            drop(previous);
            Poll::Pending
        }
"#;

// Fail closed on drift, missing lines, duplicate signatures or duplicate
// matching spans; return slices borrowed from the production input itself.
fn extract<'a>(source: &'a str, signature: &str, expected: &str) -> &'a str {
    assert_eq!(source.matches(signature).count(), 1, "unrecognized worker signature: {signature}");
    let mut spans = source.match_indices(expected);
    let (_, span) = spans.next().expect("production worker fragment changed");
    assert!(spans.next().is_none(), "ambiguous production worker fragment");
    span
}

fn replace_one(original: &str, old: &str, new: &str) -> String {
    assert_eq!(original.matches(old).count(), 1, "ambiguous mutant anchor: {old}");
    original.replacen(old, new, 1)
}

fn mutant(original: &str, old_name: &str, new_name: &str, old_expr: &str, new_expr: &str) -> String {
    replace_one(&replace_one(original, old_name, new_name), old_expr, new_expr)
}

fn main() {
    let root = PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").expect("manifest dir"));
    let worker = root.join("../../src/worker.in");
    println!("cargo:rerun-if-changed={}", worker.display());
    println!("cargo:rerun-if-changed=build.rs");
    let src = fs::read_to_string(&worker).expect("read production worker source");
    let response = extract(&src, "type Response = ", RESPONSE);
    let lock = extract(&src, "fn lock<T>(", LOCK);
    let complete = extract(&src, "fn complete(&self, value: Response)", COMPLETE);
    let poll = extract(&src, "fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>)", POLL);

    let no_wake = mutant(complete, "fn complete(", "fn complete_without_wake(", "waker.wake();", "drop(waker);");
    let wrong = mutant(poll, "fn poll(", "fn poll_wrong_value(", "return Poll::Ready(result);",
        "drop(result); return Poll::Ready(Ok(vec![999]));");
    let stale = mutant(poll, "fn poll(", "fn poll_keeps_first(", "state.waker.replace(waker)",
        "if state.waker.is_none() { state.waker.replace(waker) } else { Some(waker) }");
    let model = format!("{response}{lock}{complete}{no_wake}impl CallFuture {{\n{poll}{wrong}{stale}}}\n");
    let out = PathBuf::from(env::var_os("OUT_DIR").expect("OUT_DIR"));
    fs::write(out.join("actual_reply.rs"), model).expect("write extracted reply model");
}
