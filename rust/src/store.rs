// Included in vault.rs to share the authenticated file and keyring helpers.
use rusqlite::{Connection, OpenFlags};
use std::path::PathBuf;
const MAGIC: &[u8] = b"ENCLYRS2";
const NAMES: [&str; 4] = ["primary", "decoy", "wipe", "recovery"];
fn valid(s: &str) -> Result<()> {
    if (12..=128).contains(&s.chars().count())
        && s.chars().collect::<std::collections::HashSet<_>>().len() >= 5
    {
        Ok(())
    } else {
        Err("Use 12–128 characters with at least five distinct characters.")
    }
}
fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}
fn wrap(salt: &[u8], role: usize, kek: &Key, key: &Key) -> Result<Value> {
    let mut aad = MAGIC.to_vec();
    aad.extend(salt);
    aad.push(role as u8);
    let n = random::<12>();
    let mut record = n.to_vec();
    record.extend(
        Aes256Gcm::new_from_slice(&kek[..])
            .unwrap()
            .encrypt(
                Nonce::from_slice(&n),
                Payload {
                    msg: &key[..],
                    aad: &aad,
                },
            )
            .map_err(|_| BAD)?,
    );
    Ok(json!(record))
}
fn unwrap_slot(slots: &Value, salt: &[u8], role: usize, kek: &Key) -> Result<Key> {
    let bytes: Vec<u8> = serde_json::from_value(slots[NAMES[role]].clone()).map_err(|_| BAD)?;
    if bytes.len() != 60 {
        return Err(BAD);
    }
    let mut aad = MAGIC.to_vec();
    aad.extend(salt);
    aad.push(role as u8);
    let k = Zeroizing::new(
        Aes256Gcm::new_from_slice(&kek[..])
            .unwrap()
            .decrypt(
                Nonce::from_slice(&bytes[..12]),
                Payload {
                    msg: &bytes[12..],
                    aad: &aad,
                },
            )
            .map_err(|_| BAD)?,
    );
    Ok(Zeroizing::new(k[..].try_into().map_err(|_| BAD)?))
}
fn metadata(path: &Path) -> Result<([u8; 32], Value)> {
    let b = read(path)?;
    if b.len() < 41 || !b.starts_with(MAGIC) {
        return Err(BAD);
    }
    let slots: Value = serde_json::from_slice(&b[40..]).map_err(|_| BAD)?;
    if !slots["primary"].is_array() {
        return Err(BAD);
    }
    Ok((b[8..40].try_into().unwrap(), slots))
}
fn commit(path: &Path, salt: &[u8], slots: &Value, replace: bool) -> Result<()> {
    let mut b = MAGIC.to_vec();
    b.extend(salt);
    b.extend(serde_json::to_vec(slots).map_err(|_| IO)?);
    write(path, &b, replace)
}
fn dbpath(path: &Path, key: &Key) -> PathBuf {
    path.with_extension(format!("{}.db", hex(&Sha256::digest(&key[..])[..16])))
}
fn connect(path: &Path, key: &Key, create: bool) -> Result<Connection> {
    let file = dbpath(path, key);
    if create {
        fs::OpenOptions::new()
            .create_new(true)
            .write(true)
            .open(&file)
            .map_err(|_| IO)?;
    }
    let db =
        Connection::open_with_flags(file, OpenFlags::SQLITE_OPEN_READ_WRITE).map_err(|_| IO)?;
    let sql = Zeroizing::new(format!("PRAGMA key=\"x'{}'\";", hex(&key[..])));
    db.execute_batch(&sql).map_err(|_| BAD)?;
    let version: String = db
        .query_row("PRAGMA cipher_version", [], |r| r.get(0))
        .map_err(|_| BAD)?;
    if version.is_empty() {
        return Err(BAD);
    }
    db.execute_batch("PRAGMA temp_store=MEMORY; PRAGMA secure_delete=ON; PRAGMA synchronous=FULL; PRAGMA journal_mode=DELETE;").map_err(|_|BAD)?;
    if create {
        db.execute_batch(
            "CREATE TABLE vault(id INTEGER PRIMARY KEY CHECK(id=1),payload BLOB NOT NULL)",
        )
        .map_err(|_| IO)?
    }
    Ok(db)
}
fn blank() -> Value {
    json!({"schema":6,"exportedAt":now(),"notes":[],"tasks":[],"tags":[],"settings":{}})
}
fn store(db: &Connection, data: &Value) -> Result<()> {
    let bytes = Zeroizing::new(serde_json::to_vec(data).map_err(|_| IO)?);
    if bytes.len() + 77 > LIMIT {
        return Err("Vault exceeds 64 MiB");
    }
    db.execute(
        "INSERT OR REPLACE INTO vault(id,payload) VALUES(1,?1)",
        [&bytes[..]],
    )
    .map_err(|_| IO)?;
    Ok(())
}
fn load(db: &Connection) -> Result<Value> {
    let raw: Vec<u8> = db
        .query_row("SELECT payload FROM vault WHERE id=1", [], |r| r.get(0))
        .map_err(|_| BAD)?;
    serde_json::from_slice(&Zeroizing::new(raw)).map_err(|_| BAD)
}
fn initialize(path: &Path, key: &Key, data: &Value) -> Result<()> {
    let db = connect(path, key, true)?;
    store(&db, data)?;
    drop(db);
    if load(&connect(path, key, false)?)? != *data {
        return Err(IO);
    }
    Ok(())
}
pub struct Vault {
    pub data: Value,
    key: Key,
    role: usize,
    db: Connection,
}
impl Vault {
    pub fn unlock(path: &Path, pass: &str, create: bool) -> Result<Self> {
        if create || read(path)?.starts_with(b"ENCLYRS1") {
            let data = if create {
                valid(pass)?;
                blank()
            } else {
                let b = read(path)?;
                if b.len() < 72 {
                    return Err(BAD);
                }
                let salt = &b[8..40];
                open(&derive(pass, salt, &device(salt, false)?)?, &b, 56)?
            };
            let salt = random::<32>();
            let dev = device(&salt, true)?;
            if dev != device(&salt, false)? {
                return Err("Cannot verify keyring");
            }
            let key = Zeroizing::new(random());
            let kek = derive(pass, &salt, &dev)?;
            let slots = json!({"primary":wrap(&salt,0,&kek,&key)?});
            initialize(path, &key, &data)?;
            commit(path, &salt, &slots, !create)?;
            return Ok(Self {
                data,
                db: connect(path, &key, false)?,
                key,
                role: 0,
            });
        }
        let (salt, slots) = metadata(path)?;
        let kek = derive(pass, &salt, &device(&salt, false)?)?;
        for role in 0..3 {
            if let Ok(key) = unwrap_slot(&slots, &salt, role, &kek) {
                if role == 2 {
                    // Only a credential explicitly enrolled for this vault authenticates this action.
                    let targets = fs::read_dir(path.parent().ok_or(IO)?).map_err(|_| IO)?;
                    for f in targets {
                        let p = f.map_err(|_| IO)?.path();
                        let name = p.file_name().and_then(|n| n.to_str()).unwrap_or("");
                        let base = path.file_stem().and_then(|n| n.to_str()).ok_or(IO)?;
                        if let Some(id) = name
                            .strip_prefix(&format!("{base}."))
                            .and_then(|s| s.strip_suffix(".db"))
                        {
                            if id.len() == 32 && id.bytes().all(|b| b.is_ascii_hexdigit()) {
                                fs::remove_file(p).map_err(|_| IO)?
                            }
                        }
                    }
                    fs::remove_file(path).map_err(|_| IO)?;
                    let _ = Command::new("/usr/bin/secret-tool")
                        .args(["clear", "application", "encly-rust", "vault", &hex(&salt)])
                        .status();
                    return Err("Local vault removed. External backups are unchanged.");
                }
                let db = connect(path, &key, false)?;
                return Ok(Self {
                    data: load(&db)?,
                    key,
                    role,
                    db,
                });
            }
        }
        Err(BAD)
    }
    pub fn save(&self, _: &Path, _: bool) -> Result<()> {
        store(&self.db, &self.data)
    }
    pub fn check(&self, path: &Path, pass: &str) -> Result<()> {
        let (salt, s) = metadata(path)?;
        let key = unwrap_slot(
            &s,
            &salt,
            self.role,
            &derive(pass, &salt, &device(&salt, false)?)?,
        )?;
        if *key != *self.key {
            return Err(BAD);
        }
        Ok(())
    }
    pub fn configure(&self, path: &Path, pass: &str, mode: usize, next: &str) -> Result<()> {
        self.check(path, pass)?;
        let (salt, mut s) = metadata(path)?;
        if self.role != 0 && mode != 0 {
            return Err("Unavailable in this vault");
        }
        let target = if mode == 0 { self.role } else { mode };
        if target > 3 {
            return Err(BAD);
        }
        if next.is_empty() && mode != 0 {
            s[NAMES[target]] = Value::Null;
            return commit(path, &salt, &s, true);
        }
        let kek = if target == 3 {
            backup_key(next, &salt)?
        } else {
            valid(next)?;
            let k = derive(next, &salt, &device(&salt, false)?)?;
            if (0..3).any(|r| unwrap_slot(&s, &salt, r, &k).is_ok()) {
                return Err("Choose a distinct passphrase");
            }
            k
        };
        let mut new = Zeroizing::new(random::<32>());
        if mode == 1 {
            if s["decoy"].is_array() {
                return Err("Change the decoy passphrase from inside the decoy vault.");
            }
            initialize(path, &new, &blank())?;
        } else if mode != 2 {
            new.copy_from_slice(&self.key[..])
        }
        s[NAMES[target]] = wrap(&salt, target, &kek, &new)?;
        commit(path, &salt, &s, true)
    }
    pub fn recover(path: &Path, words: &str, new: &str) -> Result<()> {
        valid(new)?;
        let (salt, s) = metadata(path)?;
        let key = unwrap_slot(&s, &salt, 3, &backup_key(words, &salt)?)?;
        load(&connect(path, &key, false)?)?;
        // Rebind to a fresh device secret. The recovery phrase never becomes a login password.
        let fresh = random::<32>();
        let dev = device(&fresh, true)?;
        if dev != device(&fresh, false)? {
            return Err(IO);
        }
        let slots = json!({"primary":wrap(&fresh,0,&derive(new,&fresh,&dev)?,&key)?,"recovery":wrap(&fresh,3,&backup_key(words,&fresh)?,&key)?});
        commit(path, &fresh, &slots, true)
    }
}
#[test]
fn sqlcipher_at_rest() {
    let d = tempfile::tempdir().unwrap();
    let p = d.path().join("vault.bin");
    let key = Zeroizing::new(random());
    let data = json!({"marker":"readable-marker-encly"});
    initialize(&p, &key, &data).unwrap();
    let raw = read(&dbpath(&p, &key)).unwrap();
    assert!(!raw.starts_with(b"SQLite format"));
    assert!(!String::from_utf8_lossy(&raw).contains("readable-marker-encly"));
    assert!(connect(&p, &Zeroizing::new([9; 32]), false)
        .and_then(|db| load(&db))
        .is_err());
}
