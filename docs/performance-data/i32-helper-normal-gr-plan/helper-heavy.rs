#![forbid(unsafe_code)]
use igata_guest::{Instance, Limits, Trap};
use std::{hint::black_box, time::Instant};

const N: u32 = 50000;
const SAMPLES: usize = 101;

fn reference(mut s: u32, n: u32) -> u32 {
    for i in (1..=n).rev() {
        s = s.wrapping_add(i).rotate_left(5);
    }
    s
}
fn cost(n:u32)->u64 { 4 + 11 * n as u64 }
fn timed(f: impl FnOnce()->u32)->(u32,u128) {
    let start=Instant::now();
    let result=black_box(f());
    (result,start.elapsed().as_nanos())
}
fn boundary() {
    for a in [0u64,1,0x8000_0000,u32::MAX as u64,1u64<<32,u64::MAX] {
        for n in [1u32,2,17] {
            let expect=reference(a as u32,n);
            let debit=cost(n);
            for fuel in [0,debit-1,debit,debit+1] {
                let mut raw=Instance::new((),Limits::default()).unwrap();
                raw.rt.limits.fuel=fuel;
                let result=raw.invoke("add_chain",&[a,(1u64<<32)|n as u64]);
                let mut typed=Instance::new((),Limits::default()).unwrap();
                typed.rt.limits.fuel=fuel;
                let typed_result=typed.export_add_chain(a as i32,n as i32);
                if fuel<debit {
                    assert_eq!(result,Err(Trap::FuelExhausted));
                    assert_eq!(typed_result,Err(Trap::FuelExhausted));
                } else {
                    assert_eq!(result,Ok(vec![expect as u64]));
                    assert_eq!(typed_result,Ok(expect as i32));
                    assert_eq!(raw.rt.limits.fuel,fuel-debit);
                }
                assert_eq!(raw.rt.limits.fuel,typed.rt.limits.fuel);
                let tag=if fuel<debit {0} else {1};
                println!("boundary {a} {n} {fuel} {tag} {} {expect}",raw.rt.limits.fuel);
            }
        }
    }
}
fn main() {
    if std::env::args().nth(1).as_deref()==Some("boundaries") {
        boundary();return;
    }
    let start=Instant::now();
    let mut vm=Instance::new((),Limits{fuel:u64::MAX,..Limits::default()}).unwrap();
    println!("init {}",start.elapsed().as_nanos());
    for i in 0..SAMPLES+3 {
        let seed=black_box((i as u32).wrapping_mul(2654435761));
        let n=black_box(N);
        let before=vm.rt.limits.fuel;
        let mut guest=|| vm.export_add_chain(seed as i32,n as i32).unwrap() as u32;
        let native=|| reference(seed,n);
        let (a,b)=if i%2==0 {(timed(native),timed(&mut guest))} else {let x=timed(&mut guest);(timed(native),x)};
        assert_eq!(a.0,b.0);
        let consumed=before.checked_sub(vm.rt.limits.fuel).unwrap();
        assert_eq!(consumed,cost(n));
        println!("add_chain {} {} {} {consumed}",a.1,b.1,a.0);
    }
}
