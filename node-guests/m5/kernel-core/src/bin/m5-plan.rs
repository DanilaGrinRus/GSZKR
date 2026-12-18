//! Validate every signature individually before starting an expensive run.
//! stdin: sorted exclusive kernel boundaries, one per line. stdout: states.
use grin_kernel_core::{Kernels, KERNEL};
use std::{env,fs::File,io::{self,BufRead,BufReader,BufWriter,Read,Write}};
fn main() -> io::Result<()> {
    let mut stream=BufReader::new(File::open(env::args().nth(1).expect("dump"))?);
    let mut header=[0u8;88];
    stream.read_exact(&mut header)?;
    assert_eq!(&header[..8],b"GRINKD01");
    let mut s=Kernels::new(0,vec![],&[0;33]).unwrap();
    let mut out=BufWriter::new(io::stdout().lock());
    let mut n=0u64;
    let mut k=[0u8;KERNEL];
    for line in io::stdin().lock().lines() {
        let end:u64=line?.parse().unwrap();
        assert!(end>=n && end-n<=65535);
        while n<end {
            stream.read_exact(&mut k)?;
            assert!(s.push(&k), "kernel {n} invalid");
            n+=1;
        }
        out.write_all(&s.state())?;
        for peak in s.frontier() {out.write_all(peak)?;}
    }
    assert!(stream.fill_buf()?.is_empty(),"trailing dump data");
    assert_eq!(2*n-u64::from(n.count_ones()),u64::from_be_bytes(header[48..56].try_into().unwrap()));
    assert_eq!(s.root(),header[56..88],"kernel_root mismatch");
    out.flush()
}
