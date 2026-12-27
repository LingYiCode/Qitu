// SPDX-License-Identifier: AGPL-3.0-only
use super::*;
use LibraryLocation::{Eagle, Other, Qitu};

#[test]
fn only_an_explicit_open_may_find_the_default_child() {
    let temp = Temp::new();
    let root = temp.library().root;
    let marker = root.join("qitu.json");
    let before = fs::read(&marker).unwrap();
    for path in [&root, &marker] {
        assert_eq!(Library::detect(path), Ok(Qitu(root.clone())));
        assert_eq!(Library::detect_drop(path), Ok(Qitu(root.clone())));
    }
    assert_eq!(Library::detect(&temp.0), Ok(Qitu(root.clone())));
    assert!(matches!(Library::detect_drop(&temp.0), Ok(Other(_))));
    assert!(Library::reopen(&temp.0).is_err());
    assert!(Library::reopen(&marker).is_err());
    assert_eq!(fs::read(marker).unwrap(), before);
    assert_eq!(fs::read_dir(&root).unwrap().count(), 2);
    assert_eq!(fs::read_dir(root.join("index")).unwrap().count(), 0);

    let alias = temp.0.join("旧电脑 资料");
    fs::rename(root, &alias).unwrap();
    assert_eq!(Library::detect(&alias), Ok(Qitu(alias.clone())));
    assert!(matches!(Library::detect(&temp.0), Ok(Other(_))));
    assert!(Library::reopen(&alias).is_ok());
}

#[test]
fn ordinary_pictures_and_unrelated_folders_still_import() {
    let temp = Temp::new();
    for name in ["index", "images", "originals", "thumbnails"] {
        let photo = temp.image(&format!("{name}/假期.png"), [1, 2, 3]);
        assert!(matches!(Library::detect_drop(&photo), Ok(Other(_))));
        assert!(matches!(
            Library::detect_drop(photo.parent().unwrap()),
            Ok(Other(_))
        ));
    }
    assert!(matches!(Library::detect(&temp.0), Ok(Other(_))));
    assert!(matches!(Library::detect_drop(&temp.0), Ok(Other(_))));
    assert!(!temp.0.join("Qitu.library").exists());
    let unclear = temp.0.join("备份.library");
    fs::create_dir(&unclear).unwrap();
    let reason = Library::detect(&unclear).unwrap_err();
    assert!(reason.contains("qitu.json") && reason.contains("metadata.json"));
    assert_eq!(fs::read_dir(unclear).unwrap().count(), 0);
    for name in [".library", "照片.LIBRARY"] {
        let file = temp.0.join(name);
        fs::write(&file, b"archive").unwrap();
        assert!(Library::detect(&file).unwrap_err().contains("解压"));
    }
    let missing = temp.0.join("不存在");
    assert!(Library::detect(&missing).unwrap_err().contains("找不到"));
    assert!(!missing.exists());
    assert!(Library::detect(Path::new("")).is_err());
}

#[test]
fn eagle_markers_identify_only_a_source_root_and_never_an_info_folder() {
    let temp = Temp::new();
    let root = temp.0.join("资料.library");
    let images = root.join("images");
    let info = images.join("a.info");
    let item = info.join("metadata.json");
    fs::create_dir_all(&info).unwrap();
    fs::write(&item, br#"{"name":"item"}"#).unwrap();
    let error = Library::detect(&root).unwrap_err();
    assert!(error.contains("metadata.json") && !error.contains("qitu.json"));
    assert!(
        Library::detect_drop(&images)
            .unwrap_err()
            .contains("metadata.json")
    );
    let marker = root.join("metadata.json");
    fs::write(&marker, br#"{"folders":[]}"#).unwrap();
    for path in [&root, &marker] {
        assert_eq!(Library::detect(path), Ok(Eagle(root.clone())));
        assert_eq!(Library::detect_drop(path), Ok(Eagle(root.clone())));
    }
    for path in [&images, &info, &item] {
        let error = Library::detect_drop(path).unwrap_err();
        assert!(error.contains("Eagle") && error.contains("内部"));
    }
    assert_eq!(fs::read(&marker).unwrap(), br#"{"folders":[]}"#);
    assert_eq!(fs::read_dir(&root).unwrap().count(), 2);
    fs::remove_dir_all(images).unwrap();
    for path in [&root, &marker] {
        assert!(Library::detect(path).unwrap_err().contains("images"));
    }
}

#[test]
fn damaged_or_partial_roots_never_fall_through_to_another_library() {
    let temp = Temp::new();
    let root = temp.library().root;
    let marker = temp.0.join("qitu.json");
    fs::copy(root.join("qitu.json"), &marker).unwrap();
    // An exported descriptor by itself must not redirect into Qitu.library.
    for path in [&temp.0, &marker] {
        assert!(Library::detect(path).unwrap_err().contains("index"));
    }
    assert!(!temp.0.join("index").exists());
    fs::write(&marker, b"{").unwrap();
    assert!(Library::detect(&temp.0).unwrap_err().contains("qitu.json"));
    fs::remove_file(marker).unwrap();

    let index = root.join("index");
    let record = index.join("delta-0000000001.json");
    fs::write(&record, b"invalid").unwrap();
    // Detection never replays the journal. Opening must still validate it.
    assert_eq!(Library::detect(&root), Ok(Qitu(root.clone())));
    assert!(Library::reopen(&root).is_err());
    for path in [&index, &record] {
        assert!(Library::detect_drop(path).unwrap_err().contains("内部"));
    }
    fs::remove_file(root.join("qitu.json")).unwrap();
    assert!(Library::detect_drop(&index).unwrap_err().contains("内部"));
    let renamed = temp.0.join("不完整的副本");
    fs::rename(root, &renamed).unwrap();
    assert!(
        Library::detect_drop(&renamed)
            .unwrap_err()
            .contains("qitu.json")
    );
    assert!(!renamed.join("qitu.json").exists());
}

#[cfg(unix)]
#[test]
fn detection_rejects_linked_components_markers_and_children() {
    use std::os::unix::fs::symlink;
    let temp = Temp::new();
    let root = temp.library().root;
    let link = temp.0.join("副本");
    symlink(&root, &link).unwrap();
    for path in [link.clone(), link.join(""), link.join("qitu.json")] {
        assert!(Library::detect(&path).is_err());
    }
    let parent = temp.0.join("别处");
    fs::create_dir(&parent).unwrap();
    symlink(&root, parent.join("Qitu.library")).unwrap();
    assert!(Library::detect(&parent).is_err());
    let marker = parent.join("qitu.json");
    symlink(root.join("qitu.json"), &marker).unwrap();
    assert!(Library::detect_drop(&marker).is_err());
    assert!(Library::detect_drop(&parent).is_err());
    assert_eq!(Library::detect(&root), Ok(Qitu(root.clone())));
    assert!(Library::detect(&root.join("..")).is_err());
}
