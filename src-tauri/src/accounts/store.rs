//! On-disk account storage, inside the app's local data folder:
//!
//! - `accounts.json`: plain-text metadata, readable by the user, **no secret**;
//! - `vault.dat`: a single DPAPI blob (user scope) holding `id -> cookie`. Deleted when no
//!   cookie is left.
//!
//! Cookies do not stay in memory: the vault is decrypted whenever needed, then wiped. Writes are
//! atomic (temporary file then rename). When an existing file cannot be read, the store switches
//! to read-only so it never overwrites it.

use std::collections::HashSet;
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::secret::RobloxCookie;
use super::vault::{self, VaultFormatError};
use super::{
    Account, AccountView, AliasTooLong, normalize_alias, normalize_color, normalize_group,
    normalize_notes, normalize_tags,
};
use crate::win::dpapi;

pub const ACCOUNTS_FILE: &str = "accounts.json";
pub const VAULT_FILE: &str = "vault.dat";
/// Not a secret (see `dpapi::protect`).
const VAULT_ENTROPY: &[u8] = b"RoMulti vault v1";
const VAULT_DESCRIPTION: &str = "RoMulti vault";
const ACCOUNTS_VERSION: u32 = 1;

#[derive(Debug, thiserror::Error)]
pub enum StoreError {
    #[error("storage is read-only so that nothing gets overwritten: {0}")]
    ReadOnly(String),
    #[error("account not found")]
    NotFound,
    #[error("no cookie stored for this account")]
    MissingCookie,
    #[error(transparent)]
    Alias(#[from] AliasTooLong),
    #[error(
        "vault.dat cannot be decrypted by this Windows user (error {0:#010x}): it may have been copied from another account or another PC"
    )]
    Decrypt(i32),
    #[error("DPAPI encryption failed (error {0:#010x})")]
    Encrypt(i32),
    #[error("vault.dat: {0}")]
    VaultFormat(#[from] VaultFormatError),
    #[error("accounts.json: {0}")]
    AccountsFormat(String),
    #[error("{path}: {source}")]
    Io {
        path: String,
        #[source]
        source: io::Error,
    },
}

/// Storage state, safe to display (no secret).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StoreStatus {
    pub dir: String,
    pub accounts: usize,
    pub cookies: usize,
    pub read_only_reason: Option<String>,
}

#[derive(Serialize, Deserialize)]
struct AccountsFile {
    version: u32,
    accounts: Vec<Account>,
}

pub struct AccountStore {
    dir: PathBuf,
    /// Order = display order.
    accounts: Vec<Account>,
    /// Accounts that have a cookie in the vault (the ids are not secret).
    cookie_ids: HashSet<Uuid>,
    read_only_reason: Option<String>,
}

impl AccountStore {
    /// Loads the store. Never fails: an unreadable file puts the store in read-only mode.
    pub fn open(dir: &Path) -> Self {
        let mut read_only_reason = None;

        let accounts = read_accounts(dir).unwrap_or_else(|e| {
            read_only_reason = Some(e.to_string());
            Vec::new()
        });
        let cookie_ids = match read_vault(dir) {
            Ok(entries) => entries.into_iter().map(|(id, _)| id).collect(),
            Err(e) => {
                read_only_reason.get_or_insert(e.to_string());
                HashSet::new()
            }
        };

        Self {
            dir: dir.to_path_buf(),
            accounts,
            cookie_ids,
            read_only_reason,
        }
    }

    pub fn list(&self) -> Vec<AccountView> {
        self.accounts.iter().map(|a| self.view(a)).collect()
    }

    /// First account that owns a cookie (for API calls that need a session).
    pub fn first_account_with_cookie(&self) -> Option<Uuid> {
        self.accounts
            .iter()
            .map(|a| a.id)
            .find(|id| self.cookie_ids.contains(id))
    }

    pub fn status(&self) -> StoreStatus {
        StoreStatus {
            dir: self.dir.display().to_string(),
            accounts: self.accounts.len(),
            cookies: self.cookie_ids.len(),
            read_only_reason: self.read_only_reason.clone(),
        }
    }

    pub fn add(&mut self, alias: &str, cookie: RobloxCookie) -> Result<AccountView, StoreError> {
        self.ensure_writable()?;
        let account = Account {
            id: Uuid::new_v4(),
            alias: normalize_alias(alias, self.accounts.len() + 1)?,
            user_id: None,
            username: None,
            display_name: None,
            notes: String::new(),
            color: None,
            tags: Vec::new(),
            group: String::new(),
            created_at: now(),
        };

        // Vault first: if writing accounts.json then fails, the worst case is an orphan encrypted
        // cookie, which is dropped on the next vault write.
        let mut entries = self.read_vault_entries()?;
        entries.push((account.id, cookie));
        self.write_vault_entries(entries)?;

        let mut accounts = self.accounts.clone();
        accounts.push(account.clone());
        write_accounts(&self.dir, &accounts)?;
        self.accounts = accounts;
        Ok(self.view(&account))
    }

    /// Fills in an account's Roblox identity (after the cookie has been validated).
    pub fn set_identity(
        &mut self,
        id: Uuid,
        user_id: u64,
        username: &str,
        display_name: &str,
    ) -> Result<AccountView, StoreError> {
        self.ensure_writable()?;
        let mut accounts = self.accounts.clone();
        let account = accounts
            .iter_mut()
            .find(|a| a.id == id)
            .ok_or(StoreError::NotFound)?;
        account.user_id = Some(user_id);
        account.username = Some(username.to_string());
        account.display_name = Some(display_name.to_string());
        let updated = account.clone();
        write_accounts(&self.dir, &accounts)?;
        self.accounts = accounts;
        Ok(self.view(&updated))
    }

    /// Updates an account's editable metadata (never the cookie nor the Roblox identity).
    pub fn update_meta(
        &mut self,
        id: Uuid,
        alias: &str,
        notes: &str,
        color: Option<&str>,
        tags: &[String],
        group: &str,
    ) -> Result<AccountView, StoreError> {
        self.ensure_writable()?;
        let position = self
            .accounts
            .iter()
            .position(|a| a.id == id)
            .ok_or(StoreError::NotFound)?;

        let mut accounts = self.accounts.clone();
        let account = &mut accounts[position];
        account.alias = normalize_alias(alias, position + 1)?;
        account.notes = normalize_notes(notes);
        account.color = normalize_color(color);
        account.tags = normalize_tags(tags);
        account.group = normalize_group(group);
        let updated = account.clone();

        write_accounts(&self.dir, &accounts)?;
        self.accounts = accounts;
        Ok(self.view(&updated))
    }

    /// Reorders the accounts according to `order`. Unknown ids are ignored and accounts that are
    /// not listed are kept at the end: the display order changes, but no account disappears.
    pub fn reorder(&mut self, order: &[Uuid]) -> Result<(), StoreError> {
        self.ensure_writable()?;
        let mut remaining = self.accounts.clone();
        let mut reordered: Vec<Account> = Vec::with_capacity(remaining.len());
        for id in order {
            if let Some(pos) = remaining.iter().position(|a| a.id == *id) {
                reordered.push(remaining.remove(pos));
            }
        }
        reordered.append(&mut remaining);

        write_accounts(&self.dir, &reordered)?;
        self.accounts = reordered;
        Ok(())
    }

    pub fn remove(&mut self, id: Uuid) -> Result<(), StoreError> {
        self.ensure_writable()?;
        let position = self
            .accounts
            .iter()
            .position(|a| a.id == id)
            .ok_or(StoreError::NotFound)?;

        let mut accounts = self.accounts.clone();
        accounts.remove(position);
        write_accounts(&self.dir, &accounts)?;
        self.accounts = accounts;

        let entries = self.read_vault_entries()?;
        self.write_vault_entries(entries)
    }

    /// Gives access to the cookie for the duration of `f`, then wipes it from memory.
    pub fn with_cookie<R>(
        &self,
        id: Uuid,
        f: impl FnOnce(&RobloxCookie) -> R,
    ) -> Result<R, StoreError> {
        if !self.accounts.iter().any(|a| a.id == id) {
            return Err(StoreError::NotFound);
        }
        let entries = read_vault(&self.dir)?;
        let (_, cookie) = entries
            .iter()
            .find(|(entry_id, _)| *entry_id == id)
            .ok_or(StoreError::MissingCookie)?;
        Ok(f(cookie))
    }

    fn view(&self, account: &Account) -> AccountView {
        AccountView {
            account: account.clone(),
            has_cookie: self.cookie_ids.contains(&account.id),
        }
    }

    fn ensure_writable(&self) -> Result<(), StoreError> {
        match &self.read_only_reason {
            Some(reason) => Err(StoreError::ReadOnly(reason.clone())),
            None => Ok(()),
        }
    }

    /// Vault entries, minus the orphan cookies (account deleted, or never recorded).
    fn read_vault_entries(&self) -> Result<Vec<(Uuid, RobloxCookie)>, StoreError> {
        let mut entries = read_vault(&self.dir)?;
        entries.retain(|(id, _)| self.accounts.iter().any(|a| a.id == *id));
        Ok(entries)
    }

    fn write_vault_entries(
        &mut self,
        entries: Vec<(Uuid, RobloxCookie)>,
    ) -> Result<(), StoreError> {
        write_vault(&self.dir, &entries)?;
        self.cookie_ids = entries.iter().map(|(id, _)| *id).collect();
        Ok(())
    }
}

fn read_accounts(dir: &Path) -> Result<Vec<Account>, StoreError> {
    let path = dir.join(ACCOUNTS_FILE);
    let bytes = match fs::read(&path) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(io_error(&path, e)),
    };
    let file: AccountsFile =
        serde_json::from_slice(&bytes).map_err(|e| StoreError::AccountsFormat(e.to_string()))?;
    if file.version != ACCOUNTS_VERSION {
        return Err(StoreError::AccountsFormat(format!(
            "unknown version {}",
            file.version
        )));
    }
    Ok(file.accounts)
}

fn write_accounts(dir: &Path, accounts: &[Account]) -> Result<(), StoreError> {
    let file = AccountsFile {
        version: ACCOUNTS_VERSION,
        accounts: accounts.to_vec(),
    };
    let bytes =
        serde_json::to_vec_pretty(&file).map_err(|e| StoreError::AccountsFormat(e.to_string()))?;
    write_atomic(&dir.join(ACCOUNTS_FILE), &bytes)
}

fn read_vault(dir: &Path) -> Result<Vec<(Uuid, RobloxCookie)>, StoreError> {
    let path = dir.join(VAULT_FILE);
    let encrypted = match fs::read(&path) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(io_error(&path, e)),
    };
    let plain =
        dpapi::unprotect(&encrypted, VAULT_ENTROPY).map_err(|e| StoreError::Decrypt(e.code().0))?;
    Ok(vault::decode(&plain)?)
}

fn write_vault(dir: &Path, entries: &[(Uuid, RobloxCookie)]) -> Result<(), StoreError> {
    let path = dir.join(VAULT_FILE);
    if entries.is_empty() {
        return match fs::remove_file(&path) {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(io_error(&path, e)),
        };
    }
    let plain = vault::encode(entries);
    let encrypted = dpapi::protect(&plain, VAULT_ENTROPY, VAULT_DESCRIPTION)
        .map_err(|e| StoreError::Encrypt(e.code().0))?;
    write_atomic(&path, &encrypted)
}

/// Writes to a temporary file then renames it: a file is never left half-written.
fn write_atomic(path: &Path, bytes: &[u8]) -> Result<(), StoreError> {
    let dir = path.parent().unwrap_or(Path::new("."));
    fs::create_dir_all(dir).map_err(|e| io_error(dir, e))?;
    let tmp = path.with_extension("tmp");
    let result = (|| {
        let mut file = fs::File::create(&tmp)?;
        file.write_all(bytes)?;
        file.sync_all()?;
        drop(file);
        // On Windows, `rename` replaces the existing file (MoveFileEx with REPLACE_EXISTING).
        fs::rename(&tmp, path)
    })();
    if result.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    result.map_err(|e| io_error(path, e))
}

fn io_error(path: &Path, source: io::Error) -> StoreError {
    StoreError::Io {
        path: path.display().to_string(),
        source,
    }
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Temporary directory, removed when the test ends.
    struct TempDir(PathBuf);

    impl TempDir {
        fn new() -> Self {
            let nanos = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos();
            let path = std::env::temp_dir().join(format!(
                "romulti-test-{}-{nanos}-{}",
                std::process::id(),
                Uuid::new_v4().simple()
            ));
            fs::create_dir_all(&path).unwrap();
            Self(path)
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    const MARKER: &str = "TEST-COOKIE-MARKER";

    fn cookie(n: u32) -> RobloxCookie {
        RobloxCookie::parse(&format!("_|{MARKER}-{n}|_0123456789abcdef0123456789")).unwrap()
    }

    fn contains(haystack: &[u8], needle: &str) -> bool {
        haystack
            .windows(needle.len())
            .any(|w| w == needle.as_bytes())
    }

    #[test]
    fn add_then_reopen_keeps_accounts_and_cookies() {
        let dir = TempDir::new();
        let mut store = AccountStore::open(&dir.0);
        let a = store.add("Tester", cookie(1)).unwrap();
        let b = store.add("", cookie(2)).unwrap();
        assert_eq!(b.account.alias, "Account 2");

        let reopened = AccountStore::open(&dir.0);
        let list = reopened.list();
        assert_eq!(list.len(), 2);
        assert_eq!(list[0].account, a.account);
        assert!(list.iter().all(|v| v.has_cookie));
        assert_eq!(
            reopened
                .with_cookie(a.account.id, |c| c.expose().to_string())
                .unwrap(),
            cookie(1).expose()
        );
        assert_eq!(
            reopened
                .with_cookie(b.account.id, |c| c.expose().to_string())
                .unwrap(),
            cookie(2).expose()
        );
    }

    #[test]
    fn files_on_disk_never_contain_the_cookie() {
        let dir = TempDir::new();
        let mut store = AccountStore::open(&dir.0);
        store.add("A", cookie(1)).unwrap();

        let accounts = fs::read(dir.0.join(ACCOUNTS_FILE)).unwrap();
        let vault = fs::read(dir.0.join(VAULT_FILE)).unwrap();
        assert!(!contains(&accounts, MARKER));
        assert!(!contains(&vault, MARKER));
        // No leftover temporary file.
        let names: Vec<String> = fs::read_dir(&dir.0)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        assert_eq!(names.len(), 2, "files: {names:?}");
    }

    #[test]
    fn remove_deletes_from_both_files() {
        let dir = TempDir::new();
        let mut store = AccountStore::open(&dir.0);
        let a = store.add("A", cookie(1)).unwrap();
        let b = store.add("B", cookie(2)).unwrap();

        store.remove(a.account.id).unwrap();
        let reopened = AccountStore::open(&dir.0);
        assert_eq!(reopened.status().accounts, 1);
        assert_eq!(reopened.status().cookies, 1);
        assert!(matches!(
            reopened.with_cookie(a.account.id, |_| ()),
            Err(StoreError::NotFound)
        ));

        store.remove(b.account.id).unwrap();
        assert!(!dir.0.join(VAULT_FILE).exists());
        assert!(matches!(
            store.remove(b.account.id),
            Err(StoreError::NotFound)
        ));
    }

    #[test]
    fn unreadable_vault_makes_the_store_read_only_and_is_not_overwritten() {
        let dir = TempDir::new();
        fs::write(dir.0.join(VAULT_FILE), b"not a DPAPI blob").unwrap();

        let mut store = AccountStore::open(&dir.0);
        let reason = store.status().read_only_reason.unwrap();
        assert!(reason.contains("decrypted"));
        assert!(matches!(
            store.add("A", cookie(1)),
            Err(StoreError::ReadOnly(_))
        ));
        assert_eq!(
            fs::read(dir.0.join(VAULT_FILE)).unwrap(),
            b"not a DPAPI blob"
        );
    }

    #[test]
    fn unreadable_accounts_file_makes_the_store_read_only() {
        let dir = TempDir::new();
        fs::write(dir.0.join(ACCOUNTS_FILE), b"{ not json").unwrap();
        let mut store = AccountStore::open(&dir.0);
        assert!(store.status().read_only_reason.is_some());
        assert!(matches!(
            store.add("A", cookie(1)),
            Err(StoreError::ReadOnly(_))
        ));
    }

    #[test]
    fn orphan_cookies_are_dropped_on_next_write() {
        let dir = TempDir::new();
        // A cookie with no account, as after an interrupted accounts.json write.
        write_vault(&dir.0, &[(Uuid::new_v4(), cookie(9))]).unwrap();

        let mut store = AccountStore::open(&dir.0);
        assert_eq!(store.status().cookies, 1);
        store.add("A", cookie(1)).unwrap();

        let entries = read_vault(&dir.0).unwrap();
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].1.expose(), cookie(1).expose());
    }

    #[test]
    fn account_without_cookie_is_reported() {
        let dir = TempDir::new();
        let mut store = AccountStore::open(&dir.0);
        let a = store.add("A", cookie(1)).unwrap();
        fs::remove_file(dir.0.join(VAULT_FILE)).unwrap();

        let reopened = AccountStore::open(&dir.0);
        assert!(!reopened.list()[0].has_cookie);
        assert!(matches!(
            reopened.with_cookie(a.account.id, |_| ()),
            Err(StoreError::MissingCookie)
        ));
    }

    #[test]
    fn update_meta_changes_metadata_but_not_identity_or_cookie() {
        let dir = TempDir::new();
        let mut store = AccountStore::open(&dir.0);
        let a = store.add("A", cookie(1)).unwrap();

        let updated = store
            .update_meta(
                a.account.id,
                "My alt",
                "private note",
                Some("blue"),
                &["pvp".into(), "pvp".into(), "".into()],
                "Alts",
            )
            .unwrap();
        assert_eq!(updated.account.alias, "My alt");
        assert_eq!(updated.account.notes, "private note");
        assert_eq!(updated.account.color.as_deref(), Some("blue"));
        assert_eq!(updated.account.tags, vec!["pvp".to_string()]);
        assert_eq!(updated.account.group, "Alts");

        let reopened = AccountStore::open(&dir.0);
        assert_eq!(reopened.list()[0].account.alias, "My alt");
        assert_eq!(
            reopened
                .with_cookie(a.account.id, |c| c.expose().to_string())
                .unwrap(),
            cookie(1).expose()
        );
    }

    #[test]
    fn reorder_changes_order_without_losing_accounts() {
        let dir = TempDir::new();
        let mut store = AccountStore::open(&dir.0);
        let a = store.add("A", cookie(1)).unwrap();
        let b = store.add("B", cookie(2)).unwrap();
        let c = store.add("C", cookie(3)).unwrap();

        // Only C then A are listed: B (not listed) must remain, at the end.
        store.reorder(&[c.account.id, a.account.id]).unwrap();

        let ids: Vec<_> = AccountStore::open(&dir.0)
            .list()
            .into_iter()
            .map(|v| v.account.id)
            .collect();
        assert_eq!(ids, vec![c.account.id, a.account.id, b.account.id]);
    }

    #[test]
    fn accounts_json_is_readable_and_versioned() {
        let dir = TempDir::new();
        let mut store = AccountStore::open(&dir.0);
        store.add("Tester", cookie(1)).unwrap();
        let json: serde_json::Value =
            serde_json::from_slice(&fs::read(dir.0.join(ACCOUNTS_FILE)).unwrap()).unwrap();
        assert_eq!(json["version"], 1);
        assert_eq!(json["accounts"][0]["alias"], "Tester");
    }
}
