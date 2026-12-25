use std::collections::BTreeMap;
use std::env;
use std::fs::{self, File, OpenOptions};
use std::io::{self, BufRead, BufReader, Write};
use std::path::{Path, PathBuf};

/// Encoding sederhana berbasis hex agar key/value aman dari newline atau tab.
fn to_hex(bytes: &[u8]) -> String {
    let mut s = String::with_capacity(bytes.len() * 2);
    for &b in bytes {
        s.push_str(&format!("{:02x}", b));
    }
    s
}

fn from_hex(s: &str) -> io::Result<String> {
    if s.len() % 2 != 0 {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "hex length odd"));
    }
    let mut out = Vec::with_capacity(s.len() / 2);
    let bytes = s.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        let pair = std::str::from_utf8(&bytes[i..i + 2])
            .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "invalid utf8 hex"))?;
        let val = u8::from_str_radix(pair, 16)
            .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "invalid hex digit"))?;
        out.push(val);
        i += 2;
    }
    String::from_utf8(out)
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "decoded value not utf8"))
}

pub struct MiniKV {
    path: PathBuf,
    map: BTreeMap<String, String>,
    log: File,
}

impl MiniKV {
    /// Membuka store dari file append-only log dan memulihkan state ke memori.
    pub fn open(path: &Path) -> io::Result<Self> {
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                fs::create_dir_all(parent)?;
            }
        }
        let mut map = BTreeMap::new();
        if path.exists() {
            let reader = BufReader::new(File::open(path)?);
            for line in reader.lines() {
                let line = line?;
                let parts: Vec<&str> = line.split(' ').collect();
                match parts.as_slice() {
                    ["SET", k_hex, v_hex] => {
                        if let (Ok(k), Ok(v)) = (from_hex(k_hex), from_hex(v_hex)) {
                            map.insert(k, v);
                        }
                    }
                    ["DEL", k_hex] => {
                        if let Ok(k) = from_hex(k_hex) {
                            map.remove(&k);
                        }
                    }
                    _ => {}
                }
            }
        }
        let log = OpenOptions::new().create(true).append(true).open(path)?;
        Ok(Self {
            path: path.to_path_buf(),
            map,
            log,
        })
    }

    pub fn set(&mut self, key: &str, value: &str) -> io::Result<()> {
        let entry = format!("SET {} {}\n", to_hex(key.as_bytes()), to_hex(value.as_bytes()));
        self.log.write_all(entry.as_bytes())?;
        self.log.flush()?;
        self.map.insert(key.to_string(), value.to_string());
        Ok(())
    }

    pub fn get(&self, key: &str) -> Option<&str> {
        self.map.get(key).map(|s| s.as_str())
    }

    pub fn delete(&mut self, key: &str) -> io::Result<bool> {
        let existed = self.map.remove(key).is_some();
        if existed {
            let entry = format!("DEL {}\n", to_hex(key.as_bytes()));
            self.log.write_all(entry.as_bytes())?;
            self.log.flush()?;
        }
        Ok(existed)
    }

    pub fn keys(&self) -> Vec<String> {
        self.map.keys().cloned().collect()
    }

    /// Memadatkan log agar hanya menyimpan state terakhir.
    pub fn compact(&mut self) -> io::Result<()> {
        let tmp_path = self.path.with_extension("kv.tmp");
        {
            let mut tmp = File::create(&tmp_path)?;
            for (k, v) in &self.map {
                let entry = format!("SET {} {}\n", to_hex(k.as_bytes()), to_hex(v.as_bytes()));
                tmp.write_all(entry.as_bytes())?;
            }
            tmp.flush()?;
        }
        fs::rename(&tmp_path, &self.path)?;
        self.log = OpenOptions::new().create(true).append(true).open(&self.path)?;
        Ok(())
    }
}

fn main() {
    let args: Vec<String> = env::args().skip(1).collect();
    if args.is_empty() {
        eprintln!("Penggunaan:");
        eprintln!("  minikv [--file data.kv] set <key> <value>");
        eprintln!("  minikv [--file data.kv] get <key>");
        eprintln!("  minikv [--file data.kv] del <key>");
        eprintln!("  minikv [--file data.kv] keys");
        eprintln!("  minikv [--file data.kv] compact");
        std::process::exit(1);
    }

    let mut file = PathBuf::from("data.kv");
    let mut rest: Vec<String> = Vec::new();
    let mut i = 0;
    while i < args.len() {
        if args[i] == "--file" && i + 1 < args.len() {
            file = PathBuf::from(&args[i + 1]);
            i += 2;
        } else {
            rest.push(args[i].clone());
            i += 1;
        }
    }

    let mut kv = MiniKV::open(&file).unwrap_or_else(|e| {
        eprintln!("Gagal membuka log '{}': {}", file.display(), e);
        std::process::exit(1);
    });

    match rest.iter().map(|s| s.as_str()).collect::<Vec<_>>().as_slice() {
        ["set", k, v] => {
            kv.set(k, v).unwrap();
            println!("OK");
        }
        ["get", k] => match kv.get(k) {
            Some(v) => println!("{}", v),
            None => {
                eprintln!("(tidak ditemukan)");
                std::process::exit(2);
            }
        },
        ["del", k] => {
            if kv.delete(k).unwrap() {
                println!("DIHAPUS");
            } else {
                println!("(tidak ada)");
            }
        }
        ["keys"] => {
            for k in kv.keys() {
                println!("{}", k);
            }
        }
        ["compact"] => {
            kv.compact().unwrap();
            println!("COMPACTED");
        }
        _ => {
            eprintln!("Perintah tidak valid.");
            std::process::exit(1);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_log(name: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        env::temp_dir().join(format!("minikv_{}_{}.kv", name, nanos))
    }

    #[test]
    fn set_get_delete_and_recover() {
        let path = temp_log("recover");
        {
            let mut kv = MiniKV::open(&path).unwrap();
            kv.set("nama", "Budi Santoso").unwrap();
            kv.set("kota", "Jakarta\nSelatan").unwrap();
            kv.set("hapus", "sementara").unwrap();
            assert_eq!(kv.get("nama"), Some("Budi Santoso"));
            assert!(kv.delete("hapus").unwrap());
            assert_eq!(kv.get("hapus"), None);
        }

        // Simulasi restart: buka ulang file log yang sama
        let kv2 = MiniKV::open(&path).unwrap();
        assert_eq!(kv2.get("nama"), Some("Budi Santoso"));
        assert_eq!(kv2.get("kota"), Some("Jakarta\nSelatan"));
        assert_eq!(kv2.get("hapus"), None);
        assert_eq!(kv2.keys(), vec!["kota", "nama"]);

        let _ = fs::remove_file(&path);
    }

    #[test]
    fn compact_preserves_state() {
        let path = temp_log("compact");
        let mut kv = MiniKV::open(&path).unwrap();
        for i in 0..10 {
            kv.set("counter", &i.to_string()).unwrap();
        }
        let before = fs::metadata(&path).unwrap().len();
        kv.compact().unwrap();
        let after = fs::metadata(&path).unwrap().len();
        assert!(after < before);
        assert_eq!(kv.get("counter"), Some("9"));

        let kv2 = MiniKV::open(&path).unwrap();
        assert_eq!(kv2.get("counter"), Some("9"));
        let _ = fs::remove_file(&path);
    }
}
