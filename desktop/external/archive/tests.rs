use super::*;
use zip::{ZipWriter, write::SimpleFileOptions};
fn sample(files: &[&str]) -> fs::File {
    let mut writer = ZipWriter::new(tempfile::tempfile().unwrap());
    for name in files {
        writer
            .start_file(
                *name,
                SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored),
            )
            .unwrap();
        writer.write_all(b"test").unwrap();
    }
    writer.finish().unwrap()
}
fn prepare(root: &Path, files: &[&str]) -> Result<Plan> {
    plan(
        sample(files),
        root,
        &root.join("profile"),
        "Test".into(),
        vec![],
        true,
    )
}
#[test]
fn destination_boundaries() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    for name in [
        "../escape.txt",
        "x/../e",
        "/abs",
        "C:/abs.txt",
        r"foo\evil",
        "x/aux.ini",
        "A.dll:alt",
        "trailing. ",
        "../",
        "COM1.txt",
        "bad.cmd",
        "start.lnk",
        "autorun.exe",
        "a//b",
    ] {
        assert!(
            clean(name).is_err() || inspect(Path::new(name)).is_err(),
            "{name}"
        );
    }
    assert!(prepare(root, &["a.TXT", "A.txt"]).is_err());
    assert!(prepare(root, &["a.txt", "installer.exe"]).is_err());
    assert!(prepare(root, &["fomod/ModuleConfig.xml", "Data/x.esm"]).is_err());
    assert!(prepare(root, &["mods/good.txt"]).is_ok());
    assert!(!root.join("mods").exists());
}
#[test]
fn install_guard_undo_and_changed_file() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let home = root.join("profile");
    let paths = ["Folder/x.txt", "Folder/another.bin"];
    let a = prepare(root, &paths).unwrap();
    let b = prepare(root, &paths).unwrap();
    let mut receipt = a.install(&home).unwrap();
    assert!(b.install(&home).is_err());
    assert!(prepare(root, &paths).is_err());
    fs::write(root.join(paths[1]), b"edited").unwrap();
    assert!(receipt.undo(&home).is_err());
    assert!(root.join(paths[0]).exists());
    assert_eq!(fs::read(root.join(paths[1])).unwrap(), b"edited");
    fs::write(root.join(paths[1]), b"test").unwrap();
    receipt.undo(&home).unwrap();
    assert!(!root.join("Folder").exists());
}
#[test]
fn failed_install_reverts_only_new_files() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    fs::write(root.join("original"), b"stay").unwrap();
    let p = prepare(root, &["good/a", "collision", "collision/b.txt"]).unwrap();
    assert!(p.install(&root.join("profile")).is_err());
    assert!(!root.join("good").exists() && !root.join("collision").exists());
    assert_eq!(fs::read(root.join("original")).unwrap(), b"stay");
}
#[test]
fn select_known_paths() {
    for (marker, archive, expected) in [
        ("SkyrimSE.exe", "Data/test.esp", "Data/test.esp"),
        ("Fallout4.exe", "textures/one.dds", "Data/textures/one.dds"),
        (
            "_retail_/Wow.exe",
            "bundle/Helper/Helper.toc",
            "_retail_/Interface/AddOns/Helper/Helper.toc",
        ),
        (
            "BepInEx/core/core.dll",
            "BepInEx/plugins/Tool/plugin.dll",
            "BepInEx/plugins/Tool/plugin.dll",
        ),
        (
            "Game/Content/Paks/game.pak",
            "bundle/mod.pak",
            "Game/Content/Paks/~mods/mod.pak",
        ),
        ("MelonLoader/test.dll", "Mods/Add.dll", "Mods/Add.dll"),
        (
            "Stardew Valley.exe",
            "Mod/manifest.json",
            "Mods/Mod/manifest.json",
        ),
    ] {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        let path = root.join(marker);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, []).unwrap();
        if marker == "Stardew Valley.exe" {
            fs::write(root.join("StardewModdingAPI.exe"), []).unwrap();
        }
        let p = prepare(root, &[archive]).unwrap();
        assert_eq!(p.target.join(&p.paths[0]), root.join(expected));
    }
}
#[test]
fn loader_keeps_only_windows_files() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    fs::write(root.join("game.exe"), []).unwrap();
    fs::create_dir(root.join("game_Data")).unwrap();
    let p = prepare(
        root,
        &[
            "BepInExPack/winhttp.dll",
            "BepInExPack/BepInEx/core/Core.dll",
            "BepInExPack/start.sh",
            "manifest.json",
        ],
    )
    .unwrap();
    assert_eq!(
        p.paths,
        vec![
            PathBuf::from("winhttp.dll"),
            PathBuf::from("BepInEx/core/Core.dll")
        ]
    );
    assert!(p.code);
}
#[test]
fn separate_unity_games() {
    let d = tempfile::tempdir().unwrap();
    let root = d.path();
    fs::create_dir_all(root.join("hollow_knight_Data/Managed")).unwrap();
    let p = prepare(root, &["QuickMap.dll", "assets/icon.png"]).unwrap();
    assert_eq!(p.target, root.join("hollow_knight_Data/Managed/Mods"));
    assert_eq!(p.paths[0], PathBuf::from("QuickMap/QuickMap.dll"));
    assert!(prepare(root, &["Assembly-CSharp.dll"]).is_err());
    let d = tempfile::tempdir().unwrap();
    let root = d.path();
    fs::create_dir(root.join("Hollow Knight Silksong_Data")).unwrap();
    fs::write(root.join("Hollow Knight Silksong.exe"), []).unwrap();
    assert!(prepare(root, &["Tool.dll"]).is_err());
    fs::create_dir_all(root.join("BepInEx/core")).unwrap();
    let p = prepare(root, &["plugins/Tool.dll"]).unwrap();
    assert_eq!(p.kind, "Silksong · BepInEx");
    assert_eq!(p.target, root.join("BepInEx/plugins"));
    assert_eq!(p.paths[0], PathBuf::from("Tool.dll"));
}
