use forge_native::{
    catalog::Catalog,
    printing::{ArtView, Preference, PrintDb},
};
use std::{
    fs,
    time::{SystemTime, UNIX_EPOCH},
};

#[test]
fn installed_art_in_the_requested_edition_wins_and_an_absent_printing_still_resolves() {
    let dir = std::env::temp_dir().join(format!(
        "forge-print-images-{}-{}",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let set = dir.join("FE");
    fs::create_dir_all(&set).unwrap();
    fs::write(set.join("Hymn to Tourach2.fullborder.jpg"), []).unwrap();
    fs::write(set.join("Hymn to Tourach1.full.webp"), []).unwrap();
    let db_cards = Catalog::installed().unwrap();
    let mut db = PrintDb::installed(&db_cards).unwrap();
    db.set_card_picture_directory(&dir);
    let name = "Hymn to Tourach";
    let default_edition = db
        .select(name, Default::default())
        .unwrap()
        .edition
        .code
        .clone();
    let present = db.from_set(name, "FEM", None, None, false).unwrap();
    assert_eq!(present.print.art, 2);
    assert_eq!(db.front_image_stem(present), "Hymn to Tourach2");
    assert!(present.has_image(&db) && db.image_available(present));
    assert!(db.from_set(name, "FE", None, None, true).unwrap().foil);
    let missing = db.from_set(name, "FEM", Some(1), None, false).unwrap();
    assert_eq!(missing.print.art, 1);
    assert!(!missing.has_image(&db));
    assert_eq!(
        ArtView::new(&db, Preference::Latest)
            .get_card(Some(name))
            .unwrap()
            .edition
            .code,
        default_edition
    );
    assert_eq!(
        db.from_set(name, "FEM", None, Some("38c"), false)
            .unwrap()
            .print
            .art,
        3
    );
    // Both the paper and the folder keep their earlier lookup until a new index is installed.
    fs::write(set.join("Hymn to Tourach1.full.png"), []).unwrap();
    assert!(!missing.has_image(&db) && !db.image_available(missing));
    db.set_card_picture_directory(&dir);
    let loaded = db.from_set(name, "FEM", None, None, false).unwrap();
    assert_eq!(loaded.print.art, 1);
    assert!(loaded.has_image(&db));
    fs::remove_dir_all(dir).unwrap();
}
