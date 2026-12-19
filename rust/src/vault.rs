use aes_gcm::{
    aead::{rand_core::RngCore, Aead, OsRng, Payload},
    Aes256Gcm, KeyInit, Nonce,
};
use argon2::{Algorithm, Argon2, Params, Version};
use hkdf::Hkdf;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::{Read, Write},
    path::Path,
    process::{Command, Stdio},
};
use tempfile::NamedTempFile;
use zeroize::Zeroizing;
pub type Result<T> = std::result::Result<T, &'static str>;
type Key = Zeroizing<[u8; 32]>;
pub struct Vault {
    pub data: Value,
    salt: [u8; 32],
    key: Key,
}
const LIMIT: usize = 64 * 1024 * 1024;
const IO: &str = "File operation failed. Check the path, permissions and available space.";
const BAD: &str = "Cannot unlock. Check the secret and file integrity.";
fn random<const N: usize>() -> [u8; N] {
    let mut b = [0; N];
    OsRng.fill_bytes(&mut b);
    b
}
pub fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}
fn device(salt: &[u8], create: bool) -> Result<Zeroizing<Vec<u8>>> {
    let id = salt.iter().map(|x| format!("{x:02x}")).collect::<String>();
    let err = "Unlock your Secret Service keyring and install libsecret (secret-tool).";
    let mut c = Command::new("/usr/bin/secret-tool");
    if create {
        let secret = Zeroizing::new(uuid::Uuid::new_v4().to_string());
        let mut p = c
            .args([
                "store",
                "--label=Encly Rust",
                "application",
                "encly-rust",
                "vault",
                &id,
            ])
            .stdin(Stdio::piped())
            .spawn()
            .map_err(|_| err)?;
        p.stdin
            .take()
            .ok_or(err)?
            .write_all(secret.as_bytes())
            .map_err(|_| err)?;
        if !p.wait().map_err(|_| err)?.success() {
            return Err(err);
        }
        return Ok(Zeroizing::new(secret.as_bytes().to_vec()));
    }
    let o = c
        .args(["lookup", "application", "encly-rust", "vault", &id])
        .output()
        .map_err(|_| err)?;
    if !o.status.success() || o.stdout.len() != 36 {
        return Err(err);
    }
    Ok(Zeroizing::new(o.stdout))
}
fn derive(pass: &str, salt: &[u8], device: &[u8]) -> Result<Key> {
    let mut key = Zeroizing::new([0; 32]);
    Argon2::new_with_secret(
        device,
        Algorithm::Argon2id,
        Version::V0x13,
        Params::new(65536, 3, 1, Some(32)).unwrap(),
    )
    .map_err(|_| BAD)?
    .hash_password_into(pass.as_bytes(), salt, &mut *key)
    .map_err(|_| BAD)?;
    Ok(key)
}
fn read(path: &Path) -> Result<Vec<u8>> {
    let mut v = vec![];
    fs::File::open(path)
        .map_err(|_| IO)?
        .take(LIMIT as u64 + 1)
        .read_to_end(&mut v)
        .map_err(|_| IO)?;
    if v.len() > LIMIT {
        return Err("File exceeds 64 MiB");
    }
    Ok(v)
}
fn write(path: &Path, bytes: &[u8], replace: bool) -> Result<()> {
    let dir = path.parent().ok_or(IO)?;
    let mut f = NamedTempFile::new_in(dir).map_err(|_| IO)?;
    f.write_all(bytes)
        .and_then(|_| f.as_file().sync_all())
        .map_err(|_| IO)?;
    if replace {
        f.persist(path)
    } else {
        f.persist_noclobber(path)
    }
    .map_err(|_| "Save failed. Check permissions or choose a new filename.")?;
    fs::File::open(dir)
        .and_then(|d| d.sync_all())
        .map_err(|_| IO)
}
fn seal(key: &Key, mut h: Vec<u8>, data: &Value) -> Result<Vec<u8>> {
    let plain = Zeroizing::new(serde_json::to_vec(data).map_err(|_| IO)?);
    if plain.len() + h.len() + 32 > LIMIT {
        return Err("Vault exceeds 64 MiB");
    }
    let nonce = random::<12>();
    h.extend(nonce);
    h.extend(((plain.len() + 16) as u32).to_be_bytes());
    let ct = Aes256Gcm::new_from_slice(&key[..])
        .unwrap()
        .encrypt(
            Nonce::from_slice(&nonce),
            Payload {
                msg: &plain,
                aad: &h,
            },
        )
        .map_err(|_| IO)?;
    h.extend(ct);
    Ok(h)
}
fn open(key: &Key, b: &[u8], n: usize) -> Result<Value> {
    if b.len() < n + 16 || b[n - 4..n] != ((b.len() - n) as u32).to_be_bytes() {
        return Err(BAD);
    }
    let plain = Zeroizing::new(
        Aes256Gcm::new_from_slice(&key[..])
            .unwrap()
            .decrypt(
                Nonce::from_slice(&b[n - 16..n - 4]),
                Payload {
                    msg: &b[n..],
                    aad: &b[..n],
                },
            )
            .map_err(|_| BAD)?,
    );
    let data: Value = serde_json::from_slice(&plain).map_err(|_| BAD)?;
    if data["schema"] != 6 || !data["tags"].is_array() {
        return Err("Expected an Encly schema 6 backup");
    }
    for (group, body) in [("notes", "value"), ("tasks", "description")] {
        for item in data[group].as_array().ok_or(BAD)? {
            if !item["title"].is_string()
                || !(item[body].is_string() || group == "tasks" && item[body].is_null())
            {
                return Err(BAD);
            }
        }
    }
    Ok(data)
}
impl Vault {
    pub fn unlock(path: &Path, pass: &str, create: bool) -> Result<Self> {
        if create {
            if !(12..=128).contains(&pass.chars().count())
                || pass.chars().collect::<std::collections::HashSet<_>>().len() < 5
            {
                return Err("Use 12–128 characters with at least five distinct characters.");
            }
            let salt = random();
            let secret = device(&salt, true)?;
            if secret != device(&salt, false)? {
                return Err("Keyring verification failed. Vault was not created.");
            }
            let key = derive(pass, &salt, &secret)?;
            let v = Self {
                salt,
                key,
                data: json!({"schema":6,"exportedAt":now(),"notes":[],"tasks":[],"tags":[],"settings":{}}),
            };
            v.save(path, false)?;
            Ok(v)
        } else {
            let bytes = read(path)?;
            if bytes.len() < 72 || !bytes.starts_with(b"ENCLYRS1") {
                return Err(BAD);
            }
            let salt: [u8; 32] = bytes[8..40].try_into().unwrap();
            let key = derive(pass, &salt, &device(&salt, false)?)?;
            Ok(Self {
                data: open(&key, &bytes, 56)?,
                key,
                salt,
            })
        }
    }
    pub fn save(&self, path: &Path, replace: bool) -> Result<()> {
        let mut h = b"ENCLYRS1".to_vec();
        h.extend(self.salt);
        write(path, &seal(&self.key, h, &self.data)?, replace)
    }
}
fn backup_key(words: &str, salt: &[u8]) -> Result<Key> {
    let phrase = Zeroizing::new(
        words
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
            .to_ascii_lowercase(),
    );
    if bip39::Mnemonic::parse(&*phrase)
        .map_err(|_| BAD)?
        .word_count()
        != 12
    {
        return Err(BAD);
    }
    let seed = Zeroizing::new(<[u8; 32]>::from(Sha256::digest(phrase.as_bytes())));
    let mut root = Zeroizing::new([0; 32]);
    let mut k = Zeroizing::new([0; 32]);
    Hkdf::<Sha256>::new(Some(b"encly/backup/salt/v1"), &seed[..])
        .expand(b"encly/backup/root/v1", &mut *root)
        .unwrap();
    Hkdf::<Sha256>::new(Some(salt), &root[..])
        .expand(b"encly/backup/file/v1", &mut *k)
        .unwrap();
    Ok(k)
}
const PREFIX: &[u8] = b"ENCLYBAK\x00\x01\x01\x20";
pub fn export(path: &Path, words: &str, data: &Value) -> Result<()> {
    let salt = random::<32>();
    let mut h = PREFIX.to_vec();
    h.extend(salt);
    h.push(12);
    write(path, &seal(&backup_key(words, &salt)?, h, data)?, false)
}
pub fn import(path: &Path, words: &str) -> Result<Value> {
    let b = read(path)?;
    if b.len() < 77 || !b.starts_with(PREFIX) || b[44] != 12 {
        return Err(BAD);
    }
    open(&backup_key(words, &b[12..44])?, &b, 61)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn roundtrip() {
        let p = tempfile::tempdir().unwrap();
        let f = p.path().join("test");
        let words = bip39::Mnemonic::generate(12).unwrap().to_string();
        let d =
            json!({"schema":6,"tags":[],"notes":[{"title":"private","value":"secret"}],"tasks":[]});
        export(&f, &words, &d).unwrap();
        assert_eq!(import(&f, &words).unwrap(), d);
        assert!(export(&f, &words, &d).is_err());
        assert!(import(&f, &bip39::Mnemonic::generate(12).unwrap().to_string()).is_err());
        let mut bytes = read(&f).unwrap();
        bytes[62] ^= 1;
        fs::write(&f, bytes).unwrap();
        assert!(import(&f, &words).is_err());
    }
    #[test]
    fn local() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("vault");
        let salt = random();
        let key = derive("sample passphrase", &salt, b"device").unwrap();
        let v = Vault {
            salt,
            key,
            data: json!({"schema":6,"tags":[],"notes":[],"tasks":[]}),
        };
        v.save(&path, false).unwrap();
        let b = read(&path).unwrap();
        assert_eq!(open(&v.key, &b, 56).unwrap(), v.data);
        assert!(open(&derive("wrong", &salt, b"device").unwrap(), &b, 56).is_err());
    }
    #[test]
    fn independent_fixture() {
        let h = include_str!("../fixture.txt").trim();
        let bytes: Vec<u8> = (0..h.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&h[i..i + 2], 16).unwrap())
            .collect();
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("fixture.enclybak");
        fs::write(&path, bytes).unwrap();
        let words = "abandon ".repeat(11) + "about";
        assert_eq!(import(&path, &words).unwrap()["notes"][0]["value"], "hello");
    }
    #[test]
    #[ignore = "requires an isolated disposable Secret Service"]
    fn keyring_session() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("vault.bin");
        let pass = "test four five six seven";
        let mut v = Vault::unlock(&path, pass, true).unwrap();
        let mut note = crate::entry(false, 0);
        note["title"] = json!("keyring round trip");
        v.data["notes"] = json!([note]);
        v.save(&path, true).unwrap();
        drop(v);
        assert!(Vault::unlock(&path, "bad password", false).is_err());
        assert_eq!(
            Vault::unlock(&path, pass, false).unwrap().data["notes"][0]["title"],
            "keyring round trip"
        );
    }
}

pub fn markdown(path: &Path, data: &Value) -> Result<()> {
    if path.extension().and_then(|s| s.to_str()) != Some("md") {
        return Err("Choose a new filename ending in .md");
    }
    let mut out = Zeroizing::new(String::new());
    for note in data["notes"].as_array().ok_or(BAD)? {
        if note["isTrash"] == true {
            continue;
        }
        out.push_str(&format!(
            "# {}\n\n{}\n\n",
            note["title"].as_str().unwrap_or(""),
            note["value"].as_str().unwrap_or("")
        ));
    }
    out.push_str("# Tasks\n\n");
    for t in data["tasks"].as_array().ok_or(BAD)? {
        out.push_str(&format!(
            "- [{}] {}\n  {}\n",
            if t["isCompleted"] == true { "x" } else { " " },
            t["title"].as_str().unwrap_or(""),
            t["description"].as_str().unwrap_or("")
        ));
    }
    write(path, out.as_bytes(), false)
}
#[test]
fn markdown_omits_trash() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("test.md");
    let data = json!({"notes":[{"title":"keep","value":"text"},{"title":"deleted","isTrash":true}],"tasks":[]});
    markdown(&p, &data).unwrap();
    let s = fs::read_to_string(&p).unwrap();
    assert!(s.contains("keep") && !s.contains("deleted"));
    assert!(markdown(&p, &data).is_err());
}
