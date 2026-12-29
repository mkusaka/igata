//! CPython Unicode database operations that need no interpreter startup.
use igata_guest::{Host, Instance, Limits, Trap};
struct StaticImage;
impl Host for StaticImage {
    fn global(&mut self, module: &str, name: &str) -> Result<u64, Trap> {
        match (module, name) {
            ("env", "__stack_pointer") => Ok(19 * 1024 * 1024),
            ("env", "__memory_base" | "__table_base") | ("GOT.mem" | "GOT.func", _) => Ok(0),
            _ => Err(Trap::UnknownImport),
        }
    }
    fn call(&mut self, _: &str, _: &str, _: &[u64], _: &mut [u8]) -> Result<Vec<u64>, Trap> {
        Err(Trap::UnknownImport)
    }
}
#[test]
fn unicode_database() {
    let mut py = Instance::new(StaticImage, Limits::default()).unwrap();
    for c in 0..128 {
        assert_eq!(
            py.export__PyUnicode_IsAlpha(c).unwrap() != 0,
            (c as u8).is_ascii_alphabetic()
        );
        assert_eq!(
            py.export__PyUnicode_ToUppercase(c).unwrap(),
            (c as u8).to_ascii_uppercase() as i32
        );
    }
    for (c, n) in [('８', 8), ('३', 3), ('٤', 4), ('四', -1), ('½', -1)] {
        assert_eq!(py.export__PyUnicode_ToDecimalDigit(c as i32).unwrap(), n);
    }
    for (c, n) in [('四', 4.0), ('½', 0.5), ('Ⅸ', 9.0), ('a', -1.0)] {
        assert_eq!(py.export__PyUnicode_ToNumeric(c as i32).unwrap(), n);
    }
    assert_eq!(py.export__PyUnicode_IsWhitespace(0x3000).unwrap(), 1);
    assert_eq!(py.export__PyUnicode_IsWhitespace(0x200b).unwrap(), 0);
    assert_eq!(py.export__PyUnicode_IsXidStart('鋳' as i32).unwrap(), 1);
    assert_eq!(py.export__PyUnicode_IsXidStart(0x301).unwrap(), 0);
    assert_eq!(py.export__PyUnicode_IsXidContinue(0x301).unwrap(), 1);
}
