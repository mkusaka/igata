use std::{fs, process::Command};
#[test]
fn reflection_and_promises() {
    let root = std::env::temp_dir().join(format!("igata-reflect-{}", std::process::id()));
    fs::create_dir_all(&root).unwrap();
    let path = root.join("guest.wasm");
    let bytes = wat::parse_str(
        r#"(module
 (import "__proto__" "sleep" (func $sleep (param i32)(result i32)))
 (memory (export "mem") 1 4)
 (table (export "table") 1 funcref)
 (global (export "global") (mut i64) (i64.const 4))
 (func (export "twice") (param i32)(result i32) local.get 0 call $sleep call $sleep))"#,
    )
    .unwrap();
    fs::write(&path, bytes).unwrap();
    let j: serde_json::Value =
        serde_json::from_str(&igata::interface(&path, false).unwrap()).unwrap();
    assert_eq!(j["imports"][0]["type"]["parameters"][0], "i32");
    assert_eq!(j["exports"][0]["type"]["maximum"], 4);
    assert!(j["exports"][1]["type"].get("maximum").is_none());
    assert_eq!(j["exports"][2]["type"]["mutable"], true);
    fs::write(root.join("api.mjs"), igata::interface(&path, true).unwrap()).unwrap();
    fs::write(root.join("test.mjs"),r#"
import { bind } from "./api.mjs";
import { readFileSync } from "node:fs";
import assert from "node:assert/strict";
const m = new WebAssembly.Module(readFileSync("guest.wasm"));
const host = { ["__proto__"]: { sleep: x => x + 1 } };
assert.equal((await bind(m,host)).exports.twice(40),42);
await assert.rejects(bind(m,{}), /missing import/);
if (WebAssembly.Suspending && WebAssembly.promising) {
  let calls = 0;
  host.__proto__.sleep = async x => { await Promise.resolve(); calls++; if (x < 0) throw new Error("bad"); return x+1; };
  const {exports:e} = await bind(m,host,{suspend:[["__proto__","sleep"]],promising:["twice"]});
  assert.equal(await e.twice(40),42);
  await assert.rejects(e.twice(-1),/bad/);
  assert.equal(calls,3);
  console.log("JSPI resolved and rejected");
}
"#).unwrap();
    let status = Command::new("node")
        .current_dir(&root)
        .arg("test.mjs")
        .status()
        .unwrap();
    fs::remove_dir_all(&root).unwrap();
    assert!(status.success());
}
