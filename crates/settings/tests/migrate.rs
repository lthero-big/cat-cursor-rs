use cat_settings::{
    migrate::{prepare, prepare_with, staging_dir, Migration},
    Plaything, Store,
};
use serde_json::json;
use std::{fs, io, path::Path};
use tempfile::TempDir;

fn populate_legacy(dir: &Path) -> (String, String) {
    let mut store = Store::open(dir).unwrap();
    store
        .update(|s| {
            s.selected = "fox".into();
            s.size = 110.;
            s.follow_cursor = false;
            s.pet_position = Some([320., 180.]);
            s.toy = Plaything::Fish;
            s.outfits
                .insert("fox".into(), json!({"schema_version": 1, "head": {"item": "beanie", "colors": ["2F8F83"]}}));
            s.presets.push(json!({"name": "秋日出游", "schema_version": 1}));
        })
        .unwrap();
    let img_src = dir.parent().unwrap().join("custom.png");
    fs::write(&img_src, b"\x89PNG\r\n\x1a\ncustom-pet").unwrap();
    let img_key = store.import_image(&img_src).unwrap();
    let char_id = store.add("小狐狸定制", json!({"kind": "picture", "image": img_key})).unwrap();
    store.flush().unwrap();
    (char_id, img_key)
}

#[test]
fn migrates_settings_outfits_presets_and_custom_characters() {
    let root = TempDir::new().unwrap();
    let old_dir = root.path().join("CatCursorRs");
    let new_dir = root.path().join("DeskPaw");
    let (char_id, img_key) = populate_legacy(&old_dir);
    let old_settings_bytes = fs::read(old_dir.join("settings.json")).unwrap();
    let old_chars_bytes = fs::read(old_dir.join("characters.json")).unwrap();

    let res = prepare(&old_dir, &new_dir);
    assert!(matches!(res, Migration::Migrated(ref p) if p == &new_dir));
    assert!(!staging_dir(&new_dir).exists());

    // Old directory stays intact.
    assert_eq!(fs::read(old_dir.join("settings.json")).unwrap(), old_settings_bytes);
    assert_eq!(fs::read(old_dir.join("characters.json")).unwrap(), old_chars_bytes);

    // New directory loads every setting, outfit, preset, custom character, and image.
    let store = Store::open(res.dir()).unwrap();
    assert_eq!(store.settings().selected, "fox");
    assert_eq!(store.settings().size, 110.);
    assert!(!store.settings().follow_cursor);
    assert_eq!(store.settings().pet_position, Some([320., 180.]));
    assert_eq!(store.settings().toy, Plaything::Fish);
    assert!(store.settings().outfits.contains_key("fox"));
    assert_eq!(store.settings().presets.len(), 1);
    assert_eq!(store.characters().len(), 1);
    assert_eq!(store.characters()[0].id, char_id);
    assert_eq!(store.characters()[0].name, "小狐狸定制");
    assert_eq!(store.image(&img_key).unwrap(), b"\x89PNG\r\n\x1a\ncustom-pet");
}

#[test]
fn does_not_overwrite_existing_new_settings() {
    let root = TempDir::new().unwrap();
    let old_dir = root.path().join("CatCursorRs");
    let new_dir = root.path().join("DeskPaw");
    populate_legacy(&old_dir);

    {
        let mut store = Store::open(&new_dir).unwrap();
        store
            .update(|s| {
                s.selected = "bunny".into();
                s.size = 90.;
            })
            .unwrap();
        store.flush().unwrap();
    }

    let res = prepare(&old_dir, &new_dir);
    assert!(matches!(res, Migration::NotNeeded(ref p) if p == &new_dir));
    let store = Store::open(res.dir()).unwrap();
    assert_eq!(store.settings().selected, "bunny");
    assert_eq!(store.settings().size, 90.);
    assert!(store.characters().is_empty());
}

#[test]
fn replaces_empty_new_directory() {
    let root = TempDir::new().unwrap();
    let old_dir = root.path().join("CatCursorRs");
    let new_dir = root.path().join("DeskPaw");
    populate_legacy(&old_dir);
    fs::create_dir(&new_dir).unwrap();

    let res = prepare(&old_dir, &new_dir);
    assert!(matches!(res, Migration::Migrated(ref p) if p == &new_dir));
    let store = Store::open(res.dir()).unwrap();
    assert_eq!(store.settings().selected, "fox");
}

#[test]
fn starts_normally_when_old_directory_is_absent() {
    let root = TempDir::new().unwrap();
    let old_dir = root.path().join("CatCursorRs");
    let new_dir = root.path().join("DeskPaw");

    let res = prepare(&old_dir, &new_dir);
    assert!(matches!(res, Migration::NotNeeded(ref p) if p == &new_dir));
    let store = Store::open(res.dir()).unwrap();
    assert_eq!(store.settings().selected, "midnight");
}

#[test]
fn recovers_from_interrupted_staging_directory() {
    let root = TempDir::new().unwrap();
    let old_dir = root.path().join("CatCursorRs");
    let new_dir = root.path().join("DeskPaw");
    let (_, img_key) = populate_legacy(&old_dir);

    // Simulate a previous crash that left partial/corrupt files in DeskPaw.migrating.
    let staging = staging_dir(&new_dir);
    fs::create_dir_all(&staging).unwrap();
    fs::write(staging.join("settings.json"), b"{partial").unwrap();
    fs::write(staging.join("stale.dat"), b"junk").unwrap();

    let res = prepare(&old_dir, &new_dir);
    assert!(matches!(res, Migration::Migrated(ref p) if p == &new_dir));
    assert!(!staging.exists());
    assert!(!new_dir.join("stale.dat").exists());

    let store = Store::open(res.dir()).unwrap();
    assert_eq!(store.settings().selected, "fox");
    assert_eq!(store.characters().len(), 1);
    assert_eq!(store.image(&img_key).unwrap(), b"\x89PNG\r\n\x1a\ncustom-pet");
}

#[test]
fn falls_back_to_old_dir_on_copy_failure_and_migrates_next_time() {
    let root = TempDir::new().unwrap();
    let old_dir = root.path().join("CatCursorRs");
    let new_dir = root.path().join("DeskPaw");
    let (_, img_key) = populate_legacy(&old_dir);

    let mut copied = 0usize;
    let first = prepare_with(&old_dir, &new_dir, |from, to| {
        copied += 1;
        if copied == 2 {
            return Err(io::Error::new(io::ErrorKind::Interrupted, "simulated disk failure"));
        }
        fs::copy(from, to)?;
        Ok(())
    });
    assert!(
        matches!(first, Migration::Fallback { ref dir, .. } if dir == &old_dir),
        "expected fallback to old_dir, got {first:?}"
    );
    // Must not create new_dir with defaults, and must clean up staging.
    assert!(!new_dir.exists());
    assert!(!staging_dir(&new_dir).exists());

    // Opening the returned fallback dir preserves old settings and allows edits.
    {
        let mut store = Store::open(first.dir()).unwrap();
        assert_eq!(store.settings().selected, "fox");
        store.update(|s| s.size = 128.).unwrap();
        store.flush().unwrap();
    }

    // Next startup retries migration and succeeds with the latest old_dir contents.
    let second = prepare(&old_dir, &new_dir);
    assert!(matches!(second, Migration::Migrated(ref p) if p == &new_dir));
    let store = Store::open(second.dir()).unwrap();
    assert_eq!(store.settings().selected, "fox");
    assert_eq!(store.settings().size, 128.);
    assert_eq!(store.characters().len(), 1);
    assert_eq!(store.image(&img_key).unwrap(), b"\x89PNG\r\n\x1a\ncustom-pet");
}
