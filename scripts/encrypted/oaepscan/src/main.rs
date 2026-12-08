//! oaepscan DUMP [--modlen 256] [--stride 1]
//!
//! Find RSA-OAEP *encoded messages* (the plaintext input to an RSA public-key encryption) in a
//! memory dump, without knowing the modulus. An OAEP block is self-validating: unmasking it with
//! MGF1 must give `lHash || 00..00 || 01 || M`. A random window passes the padding check with
//! probability ~2^-8*zeros, so a hit is the encoded session key iTunes RSA-wrapped into `sess`.
//!
//! Every window is tried big-endian and byte-reversed (little-endian bignum limbs), with SHA-1
//! and SHA-256 as the OAEP hash.
use memmap2::Mmap;
use rayon::prelude::*;
use sha1::Sha1;
use sha2::{Digest, Sha256};
use std::fs::File;

fn mgf1<D: Digest + Clone>(seed: &[u8], len: usize) -> Vec<u8> {
    let mut out = Vec::with_capacity(len + 64);
    let mut c: u32 = 0;
    while out.len() < len {
        let mut h = D::new();
        h.update(seed);
        h.update(c.to_be_bytes());
        out.extend_from_slice(&h.finalize());
        c += 1;
    }
    out.truncate(len);
    out
}

/// Returns (message, label_hash_ok) when `em` is a valid OAEP encoding under hash D.
fn unpad<D: Digest + Clone>(em: &[u8], hlen: usize) -> Option<(Vec<u8>, bool)> {
    if em[0] != 0 {
        return None;
    }
    let (ms, mdb) = (&em[1..1 + hlen], &em[1 + hlen..]);
    let sm = mgf1::<D>(mdb, hlen);
    let seed: Vec<u8> = ms.iter().zip(&sm).map(|(a, b)| a ^ b).collect();
    let dm = mgf1::<D>(&seed, mdb.len());
    let db: Vec<u8> = mdb.iter().zip(&dm).map(|(a, b)| a ^ b).collect();
    // lHash || PS (zeros) || 0x01 || M ; require >= 64 zero bytes of padding.
    let rest = &db[hlen..];
    let mut i = 0;
    while i < rest.len() && rest[i] == 0 {
        i += 1;
    }
    if i < 64 || i >= rest.len() || rest[i] != 1 {
        return None;
    }
    let lhash_empty = D::new().finalize();
    Some((rest[i + 1..].to_vec(), db[..hlen] == lhash_empty[..]))
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let path = &args[1];
    let opt = |k: &str, d: usize| {
        args.iter()
            .position(|a| a == k)
            .and_then(|i| args.get(i + 1))
            .and_then(|v| v.parse().ok())
            .unwrap_or(d)
    };
    let modlen = opt("--modlen", 256);
    let stride = opt("--stride", 1);
    let f = File::open(path).expect("open");
    let m = unsafe { Mmap::map(&f).expect("mmap") };
    let n = m.len();
    eprintln!("{path}: {n} bytes, modlen {modlen}, stride {stride}");
    const CHUNK: usize = 1 << 22;
    let chunks = (n + CHUNK - 1) / CHUNK;
    let hits: usize = (0..chunks)
        .into_par_iter()
        .map(|c| {
            let start = c * CHUNK;
            let end = ((c + 1) * CHUNK).min(n.saturating_sub(modlen));
            let mut found = 0;
            let mut p = start - start % stride;
            let mut rev = vec![0u8; modlen];
            while p < end {
                let w = &m[p..p + modlen];
                // cheap entropy gate: an encoded block is almost all high-entropy bytes
                let zeros = w.iter().filter(|&&b| b == 0).count();
                if zeros <= 8 {
                    for orient in 0..2 {
                        let em: &[u8] = if orient == 0 {
                            w
                        } else {
                            for (i, b) in w.iter().enumerate() {
                                rev[modlen - 1 - i] = *b;
                            }
                            &rev
                        };
                        if em[0] != 0 {
                            continue;
                        }
                        // PKCS#1 v1.5 type 2: 00 02 PS(non-zero, >= 8) 00 M  (M of 16..48 bytes)
                        if em[1] == 2 {
                            if let Some(z) = em[2..].iter().position(|&b| b == 0) {
                                let mlen = modlen - 3 - z;
                                if z >= 8 && (16..=48).contains(&mlen) {
                                    found += 1;
                                    println!(
                                        "P15 off={p:#x} {} msglen={mlen} msg={}",
                                        if orient == 0 { "BE" } else { "LE" },
                                        em[3 + z..].iter().map(|b| format!("{b:02x}")).collect::<String>()
                                    );
                                }
                            }
                        }
                        for (name, r) in [
                            ("sha1", unpad::<Sha1>(em, 20)),
                            ("sha256", unpad::<Sha256>(em, 32)),
                        ] {
                            if let Some((msg, lh)) = r {
                                found += 1;
                                println!(
                                    "HIT off={p:#x} {} {name} label_ok={lh} msglen={} msg={}",
                                    if orient == 0 { "BE" } else { "LE" },
                                    msg.len(),
                                    msg.iter().map(|b| format!("{b:02x}")).collect::<String>()
                                );
                            }
                        }
                    }
                }
                p += stride;
            }
            found
        })
        .sum();
    eprintln!("done: {hits} hits");
}
