//! The setup file is `splitpass.exe` with the other files of the app packed behind it.
//! `tools/package.ps1` puts it together:
//!
//! `splitpass.exe` | packed files | packed size | plain size | `SPLTPASS`
//!
//! Unpacked, each file is the length of its name, its name, its size and its bytes. All
//! numbers are 8 bytes, little endian.
use std::{
    fs::File,
    io::{Read, Seek, SeekFrom},
    path::Path,
};
use windows::Win32::Storage::Compression::*;

const END: &[u8; 8] = b"SPLTPASS";
const TAIL: usize = 24;

pub struct Pack {
    /// The program on its own.
    pub exe: Vec<u8>,
    /// Names use `/`, relative to the app folder.
    pub files: Vec<(String, Vec<u8>)>,
}

/// Is something packed behind this program?
pub fn present(exe: &Path) -> bool {
    let end = || -> std::io::Result<bool> {
        let (mut f, mut b) = (File::open(exe)?, [0; 8]);
        f.seek(SeekFrom::End(-8))?;
        f.read_exact(&mut b)?;
        Ok(&b == END)
    };
    end().unwrap_or(false)
}

pub fn read(exe: &Path) -> Result<Pack, String> {
    let mut all = std::fs::read(exe).map_err(|e| e.to_string())?;
    let broken = || "This setup file is incomplete or damaged. Download it again.".to_string();
    let at = all.len().checked_sub(TAIL).ok_or_else(broken)?;
    if &all[at + 16..] != END {
        return Err(broken());
    }
    let n = |i: usize| u64::from_le_bytes(all[i..i + 8].try_into().unwrap()) as usize;
    let (packed, plain) = (n(at), n(at + 8));
    let start = at.checked_sub(packed).ok_or_else(broken)?;
    // Far above what the app needs, so a damaged number can't ask for all the memory.
    if plain > 1 << 29 {
        return Err(broken());
    }
    let plain = unpack(&all[start..at], plain).ok_or_else(broken)?;
    let files = split(&plain).ok_or_else(broken)?;
    all.truncate(start);
    Ok(Pack { exe: all, files })
}

fn unpack(data: &[u8], size: usize) -> Option<Vec<u8>> {
    let mut out = vec![0u8; size];
    let (mut h, mut got) = (DECOMPRESSOR_HANDLE::default(), 0);
    unsafe {
        CreateDecompressor(COMPRESS_ALGORITHM_LZMS, None, &mut h).ok()?;
        let done = Decompress(
            h,
            Some(data.as_ptr() as _),
            data.len(),
            Some(out.as_mut_ptr() as _),
            size,
            Some(&mut got),
        );
        let _ = CloseDecompressor(h);
        done.ok()?;
    }
    (got == size).then_some(out)
}

fn split(mut b: &[u8]) -> Option<Vec<(String, Vec<u8>)>> {
    fn take<'a>(b: &mut &'a [u8], n: usize) -> Option<&'a [u8]> {
        let (a, rest) = b.split_at_checked(n)?;
        *b = rest;
        Some(a)
    }
    fn size(b: &mut &[u8]) -> Option<usize> {
        Some(u64::from_le_bytes(take(b, 8)?.try_into().ok()?) as usize)
    }
    let mut out = vec![];
    while !b.is_empty() {
        let n = size(&mut b)?;
        let name = String::from_utf8(take(&mut b, n)?.to_vec()).ok()?;
        let n = size(&mut b)?;
        out.push((name, take(&mut b, n)?.to_vec()));
    }
    Some(out)
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::testing::Dir;
    /// What `tools/package.ps1` does.
    pub fn make(exe: &[u8], files: &[(&str, &[u8])]) -> Vec<u8> {
        let mut plain = vec![];
        for (name, data) in files {
            for part in [name.as_bytes(), data] {
                plain.extend((part.len() as u64).to_le_bytes());
                plain.extend(part);
            }
        }
        let mut packed = vec![0u8; plain.len() + 4096];
        let (mut h, mut n) = (COMPRESSOR_HANDLE::default(), 0);
        unsafe {
            CreateCompressor(COMPRESS_ALGORITHM_LZMS, None, &mut h).unwrap();
            Compress(
                h,
                Some(plain.as_ptr() as _),
                plain.len(),
                Some(packed.as_mut_ptr() as _),
                packed.len(),
                &mut n,
            )
            .unwrap();
            let _ = CloseCompressor(h);
        }
        let mut out = [exe, &packed[..n]].concat();
        out.extend((n as u64).to_le_bytes());
        out.extend((plain.len() as u64).to_le_bytes());
        out.extend(END);
        out
    }
    #[test]
    fn unpacks_what_was_packed_and_notices_damage() {
        let d = Dir::new("pack");
        let p = d.0.join("setup.exe");
        let big = vec![7u8; 300_000];
        let whole = make(
            b"MZ program",
            &[("a/b.txt", b"hi"), ("empty", b""), ("c", &big)],
        );
        std::fs::write(&p, &whole).unwrap();
        assert!(present(&p));
        let got = read(&p).unwrap();
        assert_eq!(got.exe, b"MZ program");
        assert_eq!(got.files.len(), 3);
        assert_eq!(got.files[0], ("a/b.txt".into(), b"hi".to_vec()));
        assert!(got.files[1].1.is_empty() && got.files[2].1 == big);
        for bad in [&whole[..whole.len() - 1], &whole[..5], &whole[20..]] {
            std::fs::write(&p, bad).unwrap();
            assert!(read(&p).is_err());
        }
        std::fs::write(&p, "MZ program").unwrap();
        assert!(!present(&p) && !present(&d.0.join("none")));
    }
    /// Checks the setup file from `tools/package.ps1`, given in `SETUP`.
    #[test]
    #[ignore]
    fn setup_file() {
        let p = std::path::PathBuf::from(std::env::var_os("SETUP").unwrap());
        let got = read(&p).unwrap();
        let exe = std::fs::read("target/release/splitpass.exe").unwrap();
        assert!(
            got.exe == exe,
            "the program inside isn't the one that was built"
        );
        let d = Dir::new("setup-file");
        crate::setup::put_files(&d.0, &got).unwrap();
        for f in ["LICENSE", "NOTICE", "licenses/LICENSE-sing-box"] {
            assert!(d.0.join(f).exists(), "{f}");
        }
    }
}
