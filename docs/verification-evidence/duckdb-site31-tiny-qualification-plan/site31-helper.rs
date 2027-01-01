// IGATA_SITE31_RETURN_TEST_ONLY
mod igata_site31_return {
    use igata_guest::Trap;
    use std::io::Write;
    fn trap_name(trap: &Trap) -> &'static str {
        match trap {
            Trap::Unreachable => "Unreachable",
            Trap::NullReference => "NullReference",
            Trap::ArrayOutOfBounds => "ArrayOutOfBounds",
            Trap::InvalidReference => "InvalidReference",
            Trap::MemoryOutOfBounds => "MemoryOutOfBounds",
            Trap::UnalignedAtomic => "UnalignedAtomic",
            Trap::WaitOnUnsharedMemory => "WaitOnUnsharedMemory",
            Trap::TableOutOfBounds => "TableOutOfBounds",
            Trap::IntegerDivisionByZero => "IntegerDivisionByZero",
            Trap::IntegerOverflow => "IntegerOverflow",
            Trap::InvalidConversionToInteger => "InvalidConversionToInteger",
            Trap::IndirectCallTypeMismatch => "IndirectCallTypeMismatch",
            Trap::UninitializedElement => "UninitializedElement",
            Trap::StackOverflow => "StackOverflow",
            Trap::FuelExhausted => "FuelExhausted",
            Trap::DeadlineExceeded => "DeadlineExceeded",
            Trap::Cancelled => "Cancelled",
            Trap::ResourceLimitExceeded => "ResourceLimitExceeded",
            Trap::Exit(_) => "Exit",
            Trap::UnknownImport => "UnknownImport",
            Trap::InvalidArguments => "InvalidArguments",
            Trap::ComponentLocked => "ComponentLocked",
            Trap::UnknownExport => "UnknownExport",
            Trap::UncaughtException(_) => "UncaughtException",
            Trap::UnhandledSuspension(_) => "UnhandledSuspension",
            Trap::InvalidException => "InvalidException",
            Trap::HostException(_) => "HostException",
        }
    }
    fn write_marker(event: &str, count: Option<u64>, variant: Option<&str>) {
        // Fixed structural fields only. A missing/partial write is unqualified.
        let Some(path)=std::env::var_os("IGATA_DUCKDB_SITE31_FILE") else {return;};
        if let Ok(mut f)=std::fs::OpenOptions::new().append(true).open(path) {
            let count=count.map(|n|n.to_string()).unwrap_or_else(||"null".to_owned());
            let variant=variant.map(|v|format!("\"{}\"",v)).unwrap_or_else(||"null".to_owned());
            let _=writeln!(f,"{{\"event\":\"{}\",\"phase\":7,\"site\":31,\"occurrence\":1,\"count\":{},\"variant\":{}}}",event,count,variant);
        }
    }
    pub fn entered() { write_marker("entered",None,None); }
    pub fn returned(result: &Result<Vec<u64>,Trap>) {
        match result {
            Ok(values) => {
                if let Some(count)=u64::try_from(values.len()).ok().filter(|n|*n<=4294967296) {
                    write_marker("returned_ok",Some(count),None);
                }
            }
            Err(trap) => write_marker("returned_err",None,Some(trap_name(trap))),
        }
    }
}
macro_rules! igata_site31_observe {
    ($value:expr) => {{
        igata_site31_return::entered();
        let igata_site31_value = $value;
        igata_site31_return::returned(&igata_site31_value);
        igata_site31_value
    }};
}
