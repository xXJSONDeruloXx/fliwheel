//! Load purchased (FairPlay-protected) executables with the user's own keys.
//!
//! A purchased title ships its executable encrypted with a per-title content key; the `.sinf`
//! beside it carries the account id (`user`), the account key index (`key`), the IV (`iviv`) and
//! the content key wrapped with that account key (`priv`). With the account key the chain is:
//!
//! ```text
//! content_key = AES-128-CBC-decrypt(account_key, iv = iviv, priv[..432]) at a fixed offset
//! eApp        = AES-128-CBC-decrypt(content_key, iv = iviv, exe), whole 16-byte blocks only
//! ```
//!
//! No key material ships with fliwheel. Keys come from a local file the user provides
//! (`FLIWHEEL_KEYS`, else `<data dir>/fliwheel/keys.txt`), one per line:
//!
//! ```text
//! account <user-hex> <key-index> <32 hex digits>
//! content <executable file name> <32 hex digits> [<32 hex digit IV>]
//! ```
//!
//! A `content` line may carry its own IV: an iPod nano 3G decrypts an executable with an IV
//! its firmware derives, not the `iviv` of the `.sinf` (`scripts/encrypted/n3g_keys.py`
//! writes such lines). Without one the `iviv` is used.
//!
//! A key is accepted only if the decrypted executable starts with the eApp magic.

use std::convert::TryInto;
use std::path::{Path, PathBuf};

use aes::cipher::{generic_array::GenericArray, BlockDecrypt, KeyInit};
use aes::Aes128;

pub struct Sinf {
    pub user: u32,
    pub key_index: u32,
    pub iv: [u8; 16],
    pub priv_: Vec<u8>,
}

fn be32(d: &[u8]) -> u32 {
    u32::from_be_bytes([d[0], d[1], d[2], d[3]])
}

impl Sinf {
    /// Walk the atom tree (`sinf` and `schi` are containers).
    pub fn parse(data: &[u8]) -> Option<Sinf> {
        fn walk(d: &[u8], out: &mut Vec<(String, Vec<u8>)>) {
            let mut p = 0;
            while p + 8 <= d.len() {
                let len = be32(&d[p..]) as usize;
                if len < 8 || p + len > d.len() {
                    break;
                }
                let tag = String::from_utf8_lossy(&d[p + 4..p + 8]).into_owned();
                let body = &d[p + 8..p + len];
                if tag == "sinf" || tag == "schi" {
                    walk(body, out);
                } else {
                    out.push((tag, body.to_vec()));
                }
                p += len;
            }
        }
        let mut atoms = Vec::new();
        walk(data, &mut atoms);
        let get = |t: &str| atoms.iter().find(|(n, _)| n == t).map(|(_, b)| b.clone());
        let user = get("user").filter(|b| b.len() >= 4).map(|b| be32(&b))?;
        let key_index = get("key ").filter(|b| b.len() >= 4).map(|b| be32(&b))?;
        let iv: [u8; 16] = get("iviv")?.get(..16)?.try_into().ok()?;
        let priv_ = get("priv")?;
        Some(Sinf { user, key_index, iv, priv_ })
    }
}

fn cbc_decrypt(key: &[u8; 16], iv: &[u8; 16], data: &mut [u8]) {
    let cipher = Aes128::new(GenericArray::from_slice(key));
    let mut prev = *iv;
    let whole = data.len() / 16 * 16;
    for chunk in data[..whole].chunks_exact_mut(16) {
        let ct: [u8; 16] = chunk.try_into().unwrap();
        let mut b = GenericArray::clone_from_slice(chunk);
        cipher.decrypt_block(&mut b);
        for i in 0..16 {
            chunk[i] = b[i] ^ prev[i];
        }
        prev = ct;
    }
}

fn first_block_is_eapp(key: &[u8; 16], iv: &[u8; 16], exe: &[u8]) -> bool {
    if exe.len() < 16 {
        return false;
    }
    let mut b = [0u8; 16];
    b.copy_from_slice(&exe[..16]);
    cbc_decrypt(key, iv, &mut b);
    // The whole 8-byte header (magic + version), not just the magic: a key search that
    // tries many candidates turns a 32-bit check into a source of false positives.
    b[..8] == [0x65, 0x61, 0x70, 0x70, 0x00, 0x10, 0x00, 0x10]
}

#[derive(Default)]
pub struct KeyStore {
    accounts: Vec<(u32, u32, [u8; 16])>,
    contents: Vec<(String, [u8; 16], Option<[u8; 16]>)>,
}

fn parse_key(s: &str) -> Option<[u8; 16]> {
    if s.len() != 32 {
        return None;
    }
    let mut k = [0u8; 16];
    for i in 0..16 {
        k[i] = u8::from_str_radix(&s[i * 2..i * 2 + 2], 16).ok()?;
    }
    Some(k)
}

impl KeyStore {
    pub fn default_path() -> Option<PathBuf> {
        if let Some(p) = std::env::var_os("FLIWHEEL_KEYS") {
            return Some(PathBuf::from(p));
        }
        let base = std::env::var_os("APPDATA")
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("XDG_DATA_HOME").map(PathBuf::from))
            .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share")))?;
        Some(base.join("fliwheel").join("keys.txt"))
    }

    pub fn load(path: &Path) -> KeyStore {
        let mut store = KeyStore::default();
        let Ok(text) = std::fs::read_to_string(path) else { return store };
        for line in text.lines() {
            let f: Vec<&str> = line.split_whitespace().collect();
            match f.as_slice() {
                ["account", user, index, key] => {
                    if let (Ok(u), Ok(i), Some(k)) =
                        (u32::from_str_radix(user, 16), index.parse::<u32>(), parse_key(key))
                    {
                        store.accounts.push((u, i, k));
                    }
                }
                ["content", name, key] => {
                    if let Some(k) = parse_key(key) {
                        store.contents.push((name.to_ascii_lowercase(), k, None));
                    }
                }
                ["content", name, key, iv] => {
                    if let (Some(k), Some(iv)) = (parse_key(key), parse_key(iv)) {
                        store.contents.push((name.to_ascii_lowercase(), k, Some(iv)));
                    }
                }
                _ => {}
            }
        }
        store
    }

    /// The content key and IV for `exe`, proven by the eApp magic.
    pub fn content_key(&self, exe_name: &str, sinf: &Sinf, exe: &[u8]) -> Option<([u8; 16], [u8; 16])> {
        let name = exe_name.to_ascii_lowercase();
        for (n, k, iv) in &self.contents {
            let iv = iv.unwrap_or(sinf.iv);
            if *n == name && first_block_is_eapp(k, &iv, exe) {
                return Some((*k, iv));
            }
        }
        let body = sinf.priv_.len() / 16 * 16;
        for (u, i, ak) in &self.accounts {
            if *u != sinf.user || *i != sinf.key_index {
                continue;
            }
            let mut pv = sinf.priv_[..body].to_vec();
            cbc_decrypt(ak, &sinf.iv, &mut pv);
            for off in (0..=pv.len().saturating_sub(16)).step_by(4) {
                let ck: [u8; 16] = pv[off..off + 16].try_into().unwrap();
                if first_block_is_eapp(&ck, &sinf.iv, exe) {
                    return Some((ck, sinf.iv));
                }
            }
        }
        None
    }
}

/// The well-formed key lines of `text`, normalised to single spaces.
pub fn valid_key_lines(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    for line in text.lines() {
        let f: Vec<&str> = line.split_whitespace().collect();
        let ok = match f.as_slice() {
            ["account", user, index, key] => {
                u32::from_str_radix(user, 16).is_ok() && index.parse::<u32>().is_ok() && parse_key(key).is_some()
            }
            ["content", _, key] => parse_key(key).is_some(),
            ["content", _, key, iv] => parse_key(key).is_some() && parse_key(iv).is_some(),
            _ => false,
        };
        if ok {
            out.push(f.join(" "));
        }
    }
    out
}

/// Is this executable plaintext already?
pub fn is_plaintext(exe: &[u8]) -> bool {
    exe.get(..4) == Some(b"eapp")
}

/// Decrypt `exe` (read from `exe_path`) with the user's keys. `Err` says why not.
pub fn decrypt_executable(exe_path: &Path, exe: &[u8]) -> Result<Vec<u8>, String> {
    let sinf_path = PathBuf::from(format!("{}.sinf", exe_path.display()));
    let sinf_bytes = std::fs::read(&sinf_path)
        .map_err(|_| format!("encrypted executable and no {}", sinf_path.display()))?;
    let sinf = Sinf::parse(&sinf_bytes).ok_or("unreadable .sinf")?;
    let store_path = KeyStore::default_path().ok_or("no key store location")?;
    let store = KeyStore::load(&store_path);
    let name = exe_path.file_name().and_then(|n| n.to_str()).unwrap_or_default();
    let (key, iv) = store.content_key(name, &sinf, exe).ok_or_else(|| {
        format!(
            "this title is FairPlay-protected (account {:08x}, key index {}) and {} has no key that decrypts it",
            sinf.user,
            sinf.key_index,
            store_path.display()
        )
    })?;
    let mut out = exe.to_vec();
    cbc_decrypt(&key, &iv, &mut out);
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use aes::cipher::BlockEncrypt;

    fn cbc_encrypt(key: &[u8; 16], iv: &[u8; 16], data: &mut [u8]) {
        let c = Aes128::new(GenericArray::from_slice(key));
        let mut prev = *iv;
        for chunk in data.chunks_exact_mut(16) {
            for i in 0..16 {
                chunk[i] ^= prev[i];
            }
            let mut b = GenericArray::clone_from_slice(chunk);
            c.encrypt_block(&mut b);
            chunk.copy_from_slice(&b);
            prev = chunk.try_into().unwrap();
        }
    }

    #[test]
    fn account_key_unwraps_priv_and_decrypts_whole_blocks() {
        let account = [7u8; 16];
        let content = [0x42u8; 16];
        let iv = [3u8; 16];
        let mut plain = b"eapp\x00\x10\x00\x10".to_vec();
        plain.resize(37, 0xab); // a trailing partial block stays clear
        let mut exe = plain.clone();
        cbc_encrypt(&content, &iv, &mut exe[..32]);
        let mut priv_ = vec![0x5au8; 432];
        priv_[64..80].copy_from_slice(&content);
        cbc_encrypt(&account, &iv, &mut priv_);
        priv_.extend_from_slice(&[0; 8]);
        let sinf = Sinf { user: 0x0772a7b0, key_index: 4, iv, priv_ };
        let store = KeyStore { accounts: vec![(0x0772a7b0, 4, account)], contents: vec![] };
        let (ck, civ) = store.content_key("x.bin", &sinf, &exe).expect("content key");
        assert_eq!((ck, civ), (content, iv));
        let mut out = exe.clone();
        cbc_decrypt(&ck, &iv, &mut out);
        assert_eq!(out, plain);
        let wrong = KeyStore { accounts: vec![(0x0772a7b0, 4, [8u8; 16])], contents: vec![] };
        assert!(wrong.content_key("x.bin", &sinf, &exe).is_none());
    }

    #[test]
    fn content_line_iv_overrides_the_sinf_iv() {
        let content = [0x42u8; 16];
        let iv = [9u8; 16];
        let mut exe = b"eapp\x00\x10\x00\x10".to_vec();
        exe.resize(32, 0xab);
        cbc_encrypt(&content, &iv, &mut exe);
        let sinf = Sinf { user: 1, key_index: 1, iv: [3u8; 16], priv_: vec![0; 440] };
        let with_iv = KeyStore { accounts: vec![], contents: vec![("x.bin".into(), content, Some(iv))] };
        assert_eq!(with_iv.content_key("X.bin", &sinf, &exe), Some((content, iv)));
        let without = KeyStore { accounts: vec![], contents: vec![("x.bin".into(), content, None)] };
        assert!(without.content_key("X.bin", &sinf, &exe).is_none());
    }
}
