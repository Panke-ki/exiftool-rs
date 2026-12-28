//! `all` deleted in place (ExifTool's `-all=`): the file is written and the
//! deletion counted, whatever the format's metadata and whatever ExifTool
//! leaves; a second time there is nothing to change.

use exiftool_rs::ExifTool;

fn copy_of(name: &str) -> std::path::PathBuf {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("target/scratch/api_delete_all");
    std::fs::create_dir_all(&dir).unwrap();
    let copy = dir.join(name);
    std::fs::copy(format!("tests/images/{name}"), &copy).unwrap();
    copy
}

fn check(name: &str, gone: &str) {
    let file = copy_of(name);
    let has = |tag: &str| ExifTool::new().extract_info(&file).unwrap().iter().any(|t| t.name == tag);
    assert!(has(gone), "{name} has no {gone}");
    let mut et = ExifTool::new();
    et.set_new_value("all", None);
    assert_eq!(et.write_info(&file, &file).map_err(|e| e.to_string()), Ok(1), "{name}");
    assert!(!has(gone), "{name} still has {gone}");
    let cleaned = std::fs::read(&file).unwrap();
    assert_eq!(et.write_info(&file, &file).map_err(|e| e.to_string()), Ok(0), "{name} again");
    assert!(std::fs::read(&file).unwrap() == cleaned, "{name} written again");
}

#[test]
fn what_exiftool_writes() {
    for (name, gone) in [("Canon.jpg", "Model"), ("XMP.xmp", "Model"), ("PostScript.eps", "By-line"), ("GIF.gif", "Title"), ("PNG.png", "Creator")] {
        check(name, gone);
    }
}

#[cfg(feature = "extra-writers")]
#[test]
fn what_the_extra_writers_write() {
    for (name, gone) in [("MP3.mp3", "Artist"), ("FLAC.flac", "Copyright"), ("Vorbis.ogg", "Artist"), ("AIFF.aif", "Composer")] {
        check(name, gone);
    }
}
