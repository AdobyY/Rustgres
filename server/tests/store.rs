use rustgres::store::{EditorTab, SaveTab, SavedConnection, SslMode, Store, StoreError};
use std::path::Path;

const KEY: Option<[u8; 32]> = Some([7; 32]);
const PASSWORD: &str = "correct-horse-battery";

fn connection(id: &str) -> SavedConnection {
    SavedConnection {
        id: id.into(),
        name: format!("name {id}"),
        host: "db".into(),
        port: 5432,
        database: "shop".into(),
        user: "me".into(),
        ssl_mode: SslMode::VerifyFull,
        ca_cert: Some("PEM".into()),
        read_only: true,
        color: Some("green".into()),
        has_password: false,
    }
}

fn tab(id: &str, sql: &str, revision: i64) -> EditorTab {
    EditorTab {
        id: id.into(),
        connection_id: "a".into(),
        title: "query1".into(),
        sql: sql.into(),
        position: 0,
        revision,
    }
}

fn contains(dir: &Path, needle: &str) -> bool {
    std::fs::read_dir(dir).unwrap().any(|file| {
        let bytes = std::fs::read(file.unwrap().path()).unwrap();
        bytes.windows(needle.len()).any(|w| w == needle.as_bytes())
    })
}

#[test]
fn password_round_trips_and_is_not_on_disk_in_clear() {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(dir.path(), KEY).unwrap();
    store.save_connection(&connection("a"), Some(PASSWORD)).unwrap();
    assert_eq!(store.connection_password("a").unwrap().as_deref(), Some(PASSWORD));
    assert!(contains(dir.path(), "name a"), "the scan must see stored data");
    assert!(!contains(dir.path(), PASSWORD));
}

#[test]
fn connection_fields_round_trip_and_none_keeps_the_password() {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(dir.path(), KEY).unwrap();
    store.save_connection(&connection("a"), Some(PASSWORD)).unwrap();
    let mut changed = connection("a");
    changed.name = "new".into();
    store.save_connection(&changed, None).unwrap();
    changed.has_password = true;
    assert_eq!(store.list_connections().unwrap(), [changed]);
    assert_eq!(store.connection_password("a").unwrap().as_deref(), Some(PASSWORD));
    store.save_connection(&connection("a"), Some("")).unwrap();
    assert_eq!(store.connection_password("a").unwrap(), None);
    assert!(!store.list_connections().unwrap()[0].has_password);
}

#[test]
fn list_never_contains_password() {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(dir.path(), KEY).unwrap();
    store.save_connection(&connection("a"), Some(PASSWORD)).unwrap();
    let json = serde_json::to_string(&store.list_connections().unwrap()).unwrap();
    assert!(json.contains("\"hasPassword\":true"), "{json}");
    assert!(!json.contains(PASSWORD));
}

#[test]
fn generated_key_survives_a_restart() {
    let dir = tempfile::tempdir().unwrap();
    Store::open(dir.path(), None).unwrap().save_connection(&connection("a"), Some("p")).unwrap();
    let store = Store::open(dir.path(), None).unwrap();
    assert_eq!(store.connection_password("a").unwrap().as_deref(), Some("p"));
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(dir.path().join("key")).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
    }
}

#[test]
fn wrong_key_gives_clear_error() {
    let dir = tempfile::tempdir().unwrap();
    Store::open(dir.path(), KEY).unwrap().save_connection(&connection("a"), Some("p")).unwrap();
    let store = Store::open(dir.path(), Some([8; 32])).unwrap();
    assert!(matches!(store.connection_password("a"), Err(StoreError::WrongKey)));
    assert_eq!(store.list_connections().unwrap().len(), 1);
}

#[test]
fn ciphertext_is_bound_to_its_connection() {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(dir.path(), KEY).unwrap();
    store.save_connection(&connection("a"), Some("p")).unwrap();
    store.save_connection(&connection("b"), Some("q")).unwrap();
    drop(store);
    rusqlite::Connection::open(dir.path().join("rustgres.db"))
        .unwrap()
        .execute(
            "UPDATE connections SET password = (SELECT password FROM connections WHERE id = 'a')
             WHERE id = 'b'",
            [],
        )
        .unwrap();
    let store = Store::open(dir.path(), KEY).unwrap();
    assert_eq!(store.connection_password("a").unwrap().as_deref(), Some("p"));
    assert!(store.connection_password("b").is_err());
}

#[test]
fn history_keeps_newest_1000_per_connection() {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(dir.path(), KEY).unwrap();
    store.add_history("other", "select 'other'", Some(1), None).unwrap();
    for i in 0..1005 {
        store.add_history("a", &format!("select {i}"), Some(i), None).unwrap();
    }
    let items = store.history("a", "", 5000).unwrap();
    assert_eq!(items.len(), 1000);
    assert_eq!((items[0].sql.as_str(), items[999].sql.as_str()), ("select 1004", "select 5"));
    store.clear_history("a").unwrap();
    assert!(store.history("a", "", 10).unwrap().is_empty());
    assert_eq!(store.history("other", "", 10).unwrap().len(), 1);
}

#[test]
fn history_search_treats_percent_literally() {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(dir.path(), KEY).unwrap();
    store.add_history("a", "SELECT 10 % 3", None, Some("boom")).unwrap();
    store.add_history("a", "select 1", Some(2), None).unwrap();
    let found = store.history("a", "%", 10).unwrap();
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].error.as_deref(), Some("boom"));
    assert_eq!(store.history("a", "select", 10).unwrap().len(), 2);
}

#[test]
fn stale_revision_is_a_conflict() {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(dir.path(), KEY).unwrap();
    assert_eq!(store.save_tab(&tab("t", "one", 0)).unwrap(), SaveTab::Saved { revision: 1 });
    let current = tab("t", "one", 1);
    assert_eq!(
        store.save_tab(&tab("t", "two", 0)).unwrap(),
        SaveTab::Conflict { current: current.clone() }
    );
    assert_eq!(store.list_tabs().unwrap(), [current]);
    assert_eq!(store.save_tab(&tab("t", "two", 1)).unwrap(), SaveTab::Saved { revision: 2 });
}

#[test]
fn deleting_a_connection_deletes_its_tabs_and_history() {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(dir.path(), KEY).unwrap();
    store.save_connection(&connection("a"), None).unwrap();
    store.save_tab(&tab("t", "one", 0)).unwrap();
    store.add_history("a", "x", None, None).unwrap();
    store.delete_connection("a").unwrap();
    assert!(store.list_connections().unwrap().is_empty());
    assert!(store.list_tabs().unwrap().is_empty());
    assert!(store.history("a", "", 10).unwrap().is_empty());
}

#[test]
fn settings_round_trip() {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(dir.path(), KEY).unwrap();
    assert_eq!(store.setting("theme").unwrap(), None);
    store.set_setting("theme", "dark").unwrap();
    store.set_setting("theme", "light").unwrap();
    assert_eq!(store.setting("theme").unwrap().as_deref(), Some("light"));
}

#[test]
fn unwritable_dir_names_path_and_fix() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("file");
    std::fs::write(&file, "").unwrap();
    let path = file.join("data");
    let message = Store::open(&path, None).err().unwrap().to_string();
    assert!(message.contains(path.to_str().unwrap()), "{message}");
    assert!(message.contains("10001"), "{message}");
}

#[cfg(unix)]
#[test]
fn only_the_owner_can_read_saved_data() {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir().unwrap();
    let check = || {
        for file in std::fs::read_dir(dir.path()).unwrap() {
            let file = file.unwrap();
            let mode = file.metadata().unwrap().permissions().mode() & 0o777;
            assert_eq!(mode, 0o600, "{:?}", file.file_name());
        }
    };
    let store = Store::open(dir.path(), None).unwrap();
    store.set_setting("theme", "dark").unwrap();
    assert!(dir.path().join("rustgres.db-wal").exists());
    check();
    drop(store);
    // Files made by an earlier version are corrected.
    let db = dir.path().join("rustgres.db");
    std::fs::set_permissions(&db, PermissionsExt::from_mode(0o644)).unwrap();
    let store = Store::open(dir.path(), None).unwrap();
    store.set_setting("theme", "light").unwrap();
    check();
}
