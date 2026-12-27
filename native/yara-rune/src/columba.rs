//! Reads what Columba (torlando-tech/columba) exports: its `.columba` backup (`MigrationCrypto`,
//! `MigrationData`), for the contacts in it, and its password-protected identity (`IdentityKeyEncryptor`).

use ring::{aead, pbkdf2};
use serde_json::Value as Json;

const ITERATIONS: std::num::NonZeroU32 = std::num::NonZeroU32::new(600_000).unwrap();
const TAG: usize = 16;
/// A protected identity: 32-byte salt, 12-byte IV, the 64-byte key and its tag.
pub const LOCKED_IDENTITY: usize = 32 + 12 + 64 + TAG;

const WRONG: &str = "The password is wrong, or the file is damaged.";
const DAMAGED: &str = "This Columba backup is damaged.";

fn cipher(password: &str, salt: &[u8]) -> aead::LessSafeKey {
    let mut k = [0u8; 32];
    pbkdf2::derive(pbkdf2::PBKDF2_HMAC_SHA256, ITERATIONS, salt, password.as_bytes(), &mut k);
    aead::LessSafeKey::new(aead::UnboundKey::new(&aead::AES_256_GCM, &k).expect("an AES-256 key is 32 bytes"))
}

fn decrypt(k: &aead::LessSafeKey, iv: [u8; 12], aad: &[u8], sealed: &[u8]) -> Result<Vec<u8>, String> {
    let mut buf = sealed.to_vec();
    let n = k.open_in_place(aead::Nonce::assume_unique_for_key(iv), aead::Aad::from(aad), &mut buf).map_err(|_| WRONG.to_owned())?.len();
    buf.truncate(n);
    Ok(buf)
}

/// The 64-byte key inside a password-protected identity.
pub fn unlock_identity(blob: &[u8], password: &str) -> Result<Vec<u8>, String> {
    let (salt, rest) = blob.split_at_checked(32).ok_or(WRONG)?;
    let (iv, sealed) = rest.split_first_chunk::<12>().ok_or(WRONG)?;
    decrypt(&cipher(password, salt), *iv, &[], sealed)
}

/// Whether `file` is an encrypted Columba backup (an unencrypted one is a plain ZIP).
pub fn is_locked(file: &[u8]) -> bool {
    matches!(file.first(), Some(2 | 3))
}

/// The ZIP inside an encrypted backup: version 2 is one sealed block; version 3 is numbered chunks,
/// each bound to the header and its number.
pub fn unlock(file: &[u8], password: &str) -> Result<Vec<u8>, String> {
    let (head, body) = file.split_at_checked(29).ok_or(DAMAGED)?;
    let iv: [u8; 12] = head[17..].try_into().map_err(|_| DAMAGED)?;
    if head[0] == 2 {
        return decrypt(&cipher(password, &head[1..17]), iv, &[], body);
    }
    let (sizes, mut rest) = body.split_at_checked(16).ok_or(DAMAGED)?;
    let size = |b: &[u8]| b.try_into().ok().map(u64::from_be_bytes).and_then(|n| usize::try_from(n).ok()).ok_or(DAMAGED);
    let (chunk, total) = (size(&sizes[..8])?, size(&sizes[8..])?);
    // Never more plaintext than the file holds, so a damaged header cannot ask for the memory.
    if chunk == 0 || total > file.len() {
        return Err(DAMAGED.into());
    }
    let key = cipher(password, &head[1..17]);
    let mut out = Vec::with_capacity(total);
    for i in 0..total.div_ceil(chunk) {
        let n = (i as u64).to_be_bytes();
        let (record, after) = rest.split_at_checked(8 + chunk.min(total - out.len()) + TAG).ok_or(DAMAGED)?;
        let mut iv = iv;
        iv[4..].iter_mut().zip(n).for_each(|(b, c)| *b ^= c);
        out.extend(decrypt(&key, iv, &[&file[..45], &n].concat(), &record[8..])?);
        rest = after;
    }
    if rest.is_empty() { Ok(out) } else { Err(DAMAGED.into()) }
}

/// The contacts in a backup's ZIP, of all its identities, as (address, name): the nickname, else
/// the name its conversation or announce gives.
pub fn contacts(zip: &[u8]) -> Result<Vec<(String, String)>, String> {
    let bad = |e: String| format!("Not a Columba backup: {e}");
    let mut z = zip::ZipArchive::new(std::io::Cursor::new(zip)).map_err(|e| bad(e.to_string()))?;
    let manifest = z.by_name("manifest.json").map_err(|e| bad(e.to_string()))?;
    let j: Json = serde_json::from_reader(manifest).map_err(|e| bad(e.to_string()))?;
    let list = |k: &str| j[k].as_array().map_or(&[][..], Vec::as_slice);
    let hash = |r: &Json, k: &str| r[k].as_str().unwrap_or_default().to_lowercase();
    let name = |r: &Json, k: &str| r[k].as_str().filter(|n| !n.trim().is_empty()).map(str::to_owned);
    let known: std::collections::HashMap<String, String> = list("announces")
        .iter()
        .map(|r| (hash(r, "destinationHash"), name(r, "peerName")))
        .chain(list("conversations").iter().map(|r| (hash(r, "peerHash"), name(r, "peerName"))))
        .filter_map(|(h, n)| Some((h, n?)))
        .collect();
    Ok(list("contacts")
        .iter()
        .map(|c| {
            let h = hash(c, "destinationHash");
            let n = name(c, "customNickname").or_else(|| known.get(&h).cloned()).unwrap_or_default();
            (h, n)
        })
        .collect())
}

/// `testdata/` was made with Python's `cryptography` from Columba's documented layout, not by this code.
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encrypted_backups_open_with_their_password_and_give_named_contacts() {
        for file in [&include_bytes!("testdata/contacts-v3.columba")[..], include_bytes!("testdata/contacts-v2.columba")] {
            assert!(is_locked(file));
            assert_eq!(unlock(file, "wrong").unwrap_err(), WRONG);
            let c = contacts(&unlock(file, "correct horse").unwrap()).unwrap();
            let want = [("aa", "Alice"), ("bb", "From chat"), ("cc", "From announce")].map(|(h, n)| (h.repeat(16), n.to_owned()));
            assert_eq!(c, want);
            for cut in [0, 1, 20, 40, file.len() - 1] {
                assert!(unlock(&file[..cut], "correct horse").is_err(), "cut at {cut}");
            }
        }
    }

    #[test]
    fn a_protected_identity_opens_with_its_password() {
        let blob = include_bytes!("testdata/identity-locked");
        assert_eq!(blob.len(), LOCKED_IDENTITY);
        assert_eq!(unlock_identity(blob, "correct horse").unwrap(), (0u8..64).collect::<Vec<_>>());
        assert!(unlock_identity(blob, "wrong").is_err());
    }
}
