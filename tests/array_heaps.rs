use std::{fs, path::PathBuf, process::Command};
struct Temp(PathBuf);
impl Temp {
    fn new(label: &str) -> Self {
        let p = std::env::temp_dir().join(format!("igata-{label}-{}", std::process::id()));
        fs::create_dir(&p).unwrap();
        Self(p)
    }
}
impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn constructors_copy_across_heaps_without_aliasing() {
    let root = Temp::new("array-heaps");
    let path = root.0.join("cross.wat");
    let dir = root.0.join("guest");
    let source = r#"(module
        (type $p (array (mut i16)))
        (type $s (shared (array (mut i16))))
        (global $buffer (shared (ref $s)) i32.const 3 array.new_default $s)
        (func (export "roundtrip") (param i32 i32 i32) (result i32)
            (local $private (ref $p))
            i32.const 7 i32.const 42 i32.const 51 array.new_fixed $p 3 local.set $private
            global.get $buffer local.get 0 local.get $private local.get 1 local.get 2 array.copy $s $p
            local.get $private i32.const 0 global.get $buffer i32.const 0 i32.const 3 array.copy $p $s
            local.get $private i32.const 0 array.get_u $p)
        (func (export "inspect") (result i32)
            global.get $buffer i32.const 0 array.get_u $s)
        (func (export "within") (result i32)
            global.get $buffer i32.const 1 global.get $buffer i32.const 0 i32.const 2 array.copy $s $s
            global.get $buffer i32.const 1 array.get_u $s)
        (func (export "copy") (param i32 i32) (result i32)
            (local $private (ref $p)) (local $shared (ref $s)) (local $back (ref $p))
            i32.const 7 i32.const 42 i32.const 51 array.new_fixed $p 3 local.tee $private
            local.get 0 i32.const 2 array.new_array $s $p local.set $shared
            local.get $private i32.const 1 i32.const 99 array.set $p
            local.get $shared local.get 1 i32.const 1 array.new_array $p $s local.set $back
            local.get $shared i32.const 0 i32.const 11 array.set $s
            local.get $back i32.const 0 array.get_u $p))"#;
    fs::write(&path, source).unwrap();
    igata::compile(&path, &dir).unwrap();
    fs::write(
        dir.join("src/main.rs"),
        r#"use igata_guest::{Instance,Limits,Trap};
fn main(){
 let mut vm=Instance::new((),Limits::default()).unwrap();
 for (p,s) in [(2,0),(0,2),(-1,0),(1,-1)] {
     assert_eq!(vm.export_copy(p,s),Err(Trap::ArrayOutOfBounds));
 }
 assert_eq!(vm.export_roundtrip(0,1,2),Ok(42));
 assert_eq!(vm.fork().export_inspect(),Ok(42));
 assert_eq!(vm.export_within(),Ok(42));
 for (dst,src,len) in [(2,0,2),(0,2,2),(0,0,-1),(-1,0,0),(0,-1,0)]{
     assert_eq!(vm.export_roundtrip(dst,src,len),Err(Trap::ArrayOutOfBounds));
     assert_eq!(vm.export_inspect(),Ok(42));
 }
 assert_eq!(vm.export_roundtrip(3,3,0),Ok(42));
 assert_eq!(vm.export_copy(1,0),Ok(42));
 assert_eq!(vm.export_copy(1,1),Ok(51));
}"#,
    )
    .unwrap();
    assert!(
        Command::new(env!("CARGO"))
            .args(["run", "--quiet", "--offline", "-j1"])
            .current_dir(&dir)
            .status()
            .unwrap()
            .success()
    );
    fs::write(
        &path,
        source.replace("(shared (array (mut i16)))", "(shared (array (mut i8)))"),
    )
    .unwrap();
    assert!(igata::compile(&path, &dir).is_err());
}
