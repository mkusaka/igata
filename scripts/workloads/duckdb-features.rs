use igata_guest::{Host, Instance, Limits, Trap};

const FEATURE_IMPORT: (&str, &str) = ("env", "duckdb_web_test_platform_feature");

struct FeatureHost {
    response: u64,
    calls: usize,
}

fn binding(kind: &str, module: &str, name: &str) -> Result<u64, Trap> {
    for line in include_str!("loader.tsv").lines() {
        let mut fields = line.split('\t');
        if fields.next() == Some(kind)
            && fields.next() == Some(module)
            && fields.next() == Some(name)
        {
            return fields
                .next()
                .and_then(|value| value.parse().ok())
                .ok_or(Trap::InvalidArguments);
        }
    }
    Err(Trap::UnknownImport)
}

impl Host for FeatureHost {
    fn global(&mut self, module: &str, name: &str) -> Result<u64, Trap> {
        binding("global", module, name)
    }

    fn imported_table_size(&self, module: &str, name: &str) -> Result<Option<u64>, Trap> {
        binding("table", module, name).map(Some)
    }

    fn validate_import(
        &self,
        module: &str,
        name: &str,
        params: &[&str],
        results: &[&str],
    ) -> Result<(), Trap> {
        if (module, name) == FEATURE_IMPORT && (params != ["i32"] || results != ["i32"]) {
            return Err(Trap::InvalidArguments);
        }
        Ok(())
    }

    fn call(
        &mut self,
        module: &str,
        name: &str,
        args: &[u64],
        _: &mut [u8],
    ) -> Result<Vec<u64>, Trap> {
        if (module, name) != FEATURE_IMPORT {
            return Err(Trap::UnknownImport);
        }
        if args != [1] || self.calls != 0 {
            return Err(Trap::InvalidArguments);
        }
        self.calls += 1;
        Ok(vec![self.response])
    }
}

#[test]
fn mvp_feature_flags() {
    for (response, expected) in [(0, 0), (1, 16)] {
        let host = FeatureHost { response, calls: 0 };
        let mut vm = Instance::new(host, Limits::default()).unwrap();
        assert_eq!(vm.rt.size(), binding("memory", "env", "memory").unwrap());
        assert_eq!(vm.host.calls, 0);
        assert_eq!(
            vm.invoke("duckdb_web_get_feature_flags", &[]),
            Ok(vec![expected])
        );
        assert_eq!(vm.host.calls, 1);
    }
}
