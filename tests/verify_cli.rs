use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
    process::{Command, Output},
    time::{SystemTime, UNIX_EPOCH},
};

use serde_json::json;
use toolseal::create_lock;

struct Fixture(PathBuf);

impl Fixture {
    fn new() -> Self {
        let time = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path = std::env::temp_dir().join(format!("toolseal-cli-{}-{time}", std::process::id()));
        fs::create_dir(&path).unwrap();
        Self(path)
    }

    fn padded(&self, name: &str, bytes: &[u8]) -> PathBuf {
        let path = self.0.join(name);
        let mut file = fs::File::create(&path).unwrap();
        file.write_all(bytes).unwrap();
        // Whitespace keeps the files valid and crosses the large-file gate.
        let chunk = [b' '; 16 * 1024];
        for _ in 0..512 {
            file.write_all(&chunk).unwrap();
        }
        path
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn verify(catalog: &Path, lock: &Path, serial: bool) -> Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_toolseal"));
    command
        .args(["verify"])
        .arg(catalog)
        .arg("--lock")
        .arg(lock);
    if serial {
        command.env("TOOLSEAL_VERIFY_SERIAL", "1");
    } else {
        command.env_remove("TOOLSEAL_VERIFY_SERIAL");
    }
    command.output().unwrap()
}

#[test]
fn large_file_verification_matches_serial_for_success_drift_and_invalid_inputs() {
    let fixture = Fixture::new();
    let tools = [json!({"name":"a","description":"before"})];
    let lock = create_lock(&tools).unwrap();
    let same = fixture.padded("same.json", &serde_json::to_vec(&tools).unwrap());
    let different = fixture.padded("changed.json", br#"[{"name":"a","description":"after"}]"#);
    let lock_path = fixture.padded("valid.lock", &serde_json::to_vec(&lock).unwrap());
    let bad_catalog = fixture.padded("invalid-catalog.json", b"[}");
    let bad_lock = fixture.padded("invalid.lock", b"{ invalid");
    let mut tampered = lock;
    tampered.fingerprint = format!("sha256:{}", "0".repeat(64));
    let tampered_path = fixture.padded("tampered.lock", &serde_json::to_vec(&tampered).unwrap());

    for (catalog, lock, code) in [
        (&same, &lock_path, 0),
        (&different, &lock_path, 2),
        (&bad_catalog, &bad_lock, 1),
        (&same, &bad_lock, 1),
        (&same, &tampered_path, 1),
    ] {
        let a = verify(catalog, lock, true);
        let b = verify(catalog, lock, false);
        assert_eq!(a.status.code(), Some(code));
        assert_eq!(b.status.code(), Some(code));
        assert_eq!(a.stdout, b.stdout);
        assert_eq!(a.stderr, b.stderr);
    }
}
