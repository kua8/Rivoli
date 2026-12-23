use windows::Win32::Security::Cryptography::{BCryptHash, BCRYPT_SHA256_ALG_HANDLE};
use windows::Win32::Storage::Compression::*;

// Length, SHA-256, then the compressed file.
const HEAD: usize = 8 + 32;
const MOST: u64 = 512 << 20;

fn sum(data: &[u8]) -> Option<[u8; 32]> {
    let mut out = [0; 32];
    unsafe { BCryptHash(BCRYPT_SHA256_ALG_HANDLE, None, data, &mut out) }.is_ok().then_some(out)
}

#[allow(dead_code)]
pub fn seal(data: &[u8]) -> Option<Vec<u8>> {
    let mut out = vec![0; HEAD + data.len() + (1 << 20)];
    out[..8].copy_from_slice(&(data.len() as u64).to_le_bytes());
    out[8..HEAD].copy_from_slice(&sum(data)?);
    let mut n = 0;
    unsafe {
        let mut c = COMPRESSOR_HANDLE::default();
        CreateCompressor(COMPRESS_ALGORITHM_LZMS, None, &mut c).ok()?;
        let room = out.len() - HEAD;
        let done = Compress(c, Some(data.as_ptr().cast()), data.len(), Some(out[HEAD..].as_mut_ptr().cast()), room, &mut n);
        let _ = CloseCompressor(c);
        done.ok()?;
    }
    out.truncate(HEAD + n);
    Some(out)
}

#[allow(dead_code)]
pub fn open(sealed: &[u8]) -> Option<Vec<u8>> {
    let len = u64::from_le_bytes(sealed.get(..8)?.try_into().ok()?);
    let (want, body) = (sealed.get(8..HEAD)?, &sealed[HEAD..]);
    if len > MOST {
        return None;
    }
    let mut out = vec![0; len as usize];
    let mut n = 0;
    unsafe {
        let mut d = DECOMPRESSOR_HANDLE::default();
        CreateDecompressor(COMPRESS_ALGORITHM_LZMS, None, &mut d).ok()?;
        let done = Decompress(d, Some(body.as_ptr().cast()), body.len(), Some(out.as_mut_ptr().cast()), out.len(), Some(&mut n));
        let _ = CloseDecompressor(d);
        done.ok()?;
    }
    (n == out.len() && sum(&out)? == *want).then_some(out)
}
