use std::path::Path;
use std::sync::Arc;

use parking_lot::RwLock;

#[derive(Clone, Default)]
pub struct Revocations {
    inner: Arc<RwLock<hum_paths::Revocations>>,
}

impl Revocations {
    pub fn load(path: &Path) -> Self {
        Self {
            inner: Arc::new(RwLock::new(hum_paths::Revocations::read_from(path))),
        }
    }

    pub fn is_revoked(&self, hid_hex: &str) -> bool {
        self.inner.read().contains(hid_hex)
    }

    pub fn len(&self) -> usize {
        self.inner.read().revoked.len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    #[cfg(test)]
    pub(crate) fn set_for_test(&self, list: Vec<String>) {
        let mut guard = self.inner.write();
        *guard = hum_paths::Revocations {
            version: 1,
            revoked: list,
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_loaded_hid_is_revoked() {
        let tmp = tempfile::TempDir::new().unwrap();
        let path = tmp.path().join("revoked.json");
        hum_paths::Revocations {
            version: 1,
            revoked: vec!["bee_dead".into()],
        }
        .write_to(&path)
        .unwrap();
        let rev = Revocations::load(&path);
        assert!(rev.is_revoked("bee_dead"));
        assert!(!rev.is_revoked("bee_other"));
    }

    #[test]
    fn an_absent_file_revokes_nothing() {
        let tmp = tempfile::TempDir::new().unwrap();
        assert!(Revocations::load(&tmp.path().join("nope.json")).is_empty());
    }
}
