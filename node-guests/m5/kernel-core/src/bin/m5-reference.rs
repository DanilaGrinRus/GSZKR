//! Offline, individual verification using the original k256 equation.
//! For window tests only the local excess sum is used if a frontier is supplied.
use grin_kernel_core::{verified_excess, Kernels, KERNEL};
use std::{env, fs, thread, time::Instant};

fn main() {
    let args: Vec<_> = env::args().collect();
    let raw = fs::read(&args[1]).unwrap();
    let started = Instant::now();
    assert_eq!(raw.len() % KERNEL, 0);
    let n = raw.len() / KERNEL;
    if args.len() == 2 {
        let jobs = thread::available_parallelism().unwrap().get().min(6);
        thread::scope(|scope| {
            for (i, chunk) in raw.chunks(n.div_ceil(jobs) * KERNEL).enumerate() {
                scope.spawn(move || {
                    for (j, k) in chunk.chunks_exact(KERNEL).enumerate() {
                        assert!(verified_excess(k).is_some(), "invalid at {}", i*n.div_ceil(jobs)+j);
                    }
                });
            }
        });
        println!("individual_ok={n} jobs={jobs} seconds={:.3}", started.elapsed().as_secs_f64());
    } else {
        let b = fs::read(&args[2]).unwrap();
        assert_eq!(b.len(), 44+32*b[10] as usize+n*KERNEL);
        assert_eq!(u16::from_be_bytes(b[0..2].try_into().unwrap()) as usize, n);
        let p = 11+32*b[10] as usize;
        assert_eq!(&b[p+33..], raw);
        let mut s=Kernels::new(u64::from_be_bytes(b[2..10].try_into().unwrap()),
            b[11..p].chunks_exact(32).map(|x| x.try_into().unwrap()).collect(),&b[p..p+33]).unwrap();
        let mut journal=b"GRINK01\0".to_vec();
        journal.extend(s.state());
        for k in raw.chunks_exact(KERNEL) {assert!(s.push(k));}
        journal.extend(s.state());
        assert_eq!(journal,fs::read(&args[3]).unwrap());
        println!("individual_journal_ok={n} seconds={:.3}", started.elapsed().as_secs_f64());
    }
}
