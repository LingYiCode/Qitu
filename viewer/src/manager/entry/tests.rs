// SPDX-License-Identifier: AGPL-3.0-only
use super::*;
use std::fs;

// All fixtures live alongside an isolated, disposable sample library.
fn inspect(files: &[&Path], intent: Intent, target: &Path) -> Result<Route, String> {
    resolve(
        files.iter().map(|p| p.to_path_buf()).collect(),
        intent,
        Some(target),
        None,
        &AtomicBool::new(false),
    )
}

fn eagle(path: &Path) {
    fs::create_dir_all(path.join("images")).unwrap();
    fs::write(path.join("metadata.json"), br#"{"folders":[]}"#).unwrap();
}

#[test]
fn only_explicit_open_searches_the_parent_and_never_reopens_the_active_library() {
    let (lib, _dir) = demo::open(&AtomicBool::new(false)).unwrap();
    let parent = lib.root.parent().unwrap();
    let target = parent.join("selected.library");
    for chosen in [parent, lib.root.as_path(), &lib.root.join("qitu.json")] {
        assert_eq!(
            inspect(&[chosen], Intent::Open, &target),
            Ok(Route::Open(lib.root.clone()))
        );
        assert!(inspect(&[chosen], Intent::Open, &lib.root).is_err());
    }
    assert_eq!(
        inspect(&[parent], Intent::Drop, &target),
        Ok(Route::Import(vec![parent.to_owned()]))
    );
    assert_eq!(
        inspect(&[&lib.root], Intent::Drop, &target),
        Ok(Route::Open(lib.root.clone()))
    );
    assert!(inspect(&[&lib.root], Intent::Folder, &target).is_err());
    assert!(inspect(&[&lib.root.join("index")], Intent::Drop, &target).is_err());
    assert!(inspect(&[&lib.root], Intent::Eagle, &target).is_err());
    assert!(inspect(&[&lib.root, parent], Intent::Drop, &target).is_err());
    assert!(!target.exists());
}

#[test]
fn mixed_drops_require_confirmation_for_exactly_one_eagle_source() {
    let (lib, _dir) = demo::open(&AtomicBool::new(false)).unwrap();
    let parent = lib.root.parent().unwrap();
    let source = parent.join("海报.library");
    let disguised = parent.join("looks-like-an-image.png");
    let photo = parent.join("photo.png");
    let second = parent.join("second.JPG");
    eagle(&source);
    eagle(&disguised);
    fs::write(&photo, b"photo").unwrap();
    fs::write(&second, b"second").unwrap();
    let confirmed = |source: &Path, skipped| {
        Ok(Route::Confirm {
            source: source.to_owned(),
            destination: lib.root.clone(),
            skipped,
        })
    };
    let files = [&photo as &Path, &second];
    assert_eq!(
        inspect(&files, Intent::Drop, &lib.root),
        Ok(Route::Import(vec![photo.clone(), second]))
    );
    for intent in [Intent::Open, Intent::Drop, Intent::Folder] {
        assert_eq!(
            inspect(&[&source], intent, &lib.root),
            confirmed(&source, 0)
        );
    }
    assert_eq!(
        inspect(&[&source.join("metadata.json")], Intent::Drop, &lib.root),
        confirmed(&source, 0)
    );
    for paths in [[&photo as &Path, &source], [&source, &photo]] {
        assert_eq!(
            inspect(&paths, Intent::Drop, &lib.root),
            confirmed(&source, 1)
        );
    }
    assert_eq!(
        inspect(&[&photo, &disguised], Intent::Drop, &lib.root),
        confirmed(&disguised, 1)
    );
    assert_eq!(
        inspect(&[&source], Intent::Eagle, &lib.root),
        Ok(Route::Import(vec![source.clone()]))
    );
    assert!(inspect(&[&source, &disguised], Intent::Drop, &lib.root).is_err());
    assert!(inspect(&[&source, &lib.root], Intent::Drop, &lib.root).is_err());
    assert!(inspect(&[&source.join("images")], Intent::Drop, &lib.root).is_err());
    assert!(inspect(&[&source], Intent::Eagle, &source.join("Qitu.library")).is_err());
    assert!(inspect(&[&photo], Intent::Open, &lib.root).is_err());
    assert!(inspect(&[&photo], Intent::Eagle, &lib.root).is_err());
    assert_eq!(fs::read_dir(&source).unwrap().count(), 2);
}

#[test]
fn cancelled_or_invalid_selections_never_fall_back_to_an_ordinary_import() {
    let (lib, _dir) = demo::open(&AtomicBool::new(false)).unwrap();
    let parent = lib.root.parent().unwrap();
    let source = parent.join("Eagle.library");
    let remembered = parent.join("remembered.library");
    eagle(&source);
    let from_demo = |stopped| {
        resolve(
            vec![source.clone()],
            Intent::Drop,
            None,
            Some(&remembered),
            &AtomicBool::new(stopped),
        )
    };
    assert!(from_demo(true).is_err());
    assert_eq!(
        from_demo(false),
        Ok(Route::Confirm {
            source: source.clone(),
            destination: remembered.clone(),
            skipped: 0,
        })
    );
    fs::remove_file(source.join("metadata.json")).unwrap();
    assert!(from_demo(false).is_err());
    assert!(inspect(&[&source], Intent::Eagle, &lib.root).is_err());
    assert!(!remembered.exists());
}
