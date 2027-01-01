#[cfg(test)]
mod tests;
use super::remote;
use crate::*;
use sha2::{Digest, Sha256};
use std::io::{self, Read, Seek, Write};
use zip::ZipArchive;

pub struct Plan {
    pub title: String,
    pub target: PathBuf,
    pub kind: &'static str,
    pub size: u64,
    pub paths: Vec<PathBuf>,
    pub deps: Vec<String>,
    pub code: bool,
    zip: ZipArchive<fs::File>,
    entries: Vec<usize>,
}
fn clean(name: &str) -> Result<PathBuf> {
    let stripped = name.strip_suffix('/').unwrap_or(name);
    ensure!(
        !stripped.is_empty()
            && stripped.len() <= 240
            && stripped.split('/').count() <= 18
            && stripped.split('/').all(|s| safe_name(s)
                && !s.starts_with(' ')
                && !s
                    .chars()
                    .any(|c| matches!(c,'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}'))),
        "@16"
    );
    Ok(stripped.split('/').collect())
}
fn ext(p: &Path) -> String {
    p.extension()
        .unwrap_or_default()
        .to_string_lossy()
        .to_ascii_lowercase()
}
fn file(p: &Path, rel: &str) -> bool {
    let x = p.join(rel);
    x.is_file() && scan::ordinary(&x)
}
fn folder(p: &Path, rel: &str) -> bool {
    let x = p.join(rel);
    x.is_dir() && scan::ordinary(&x)
}
fn lower(p: &Path) -> String {
    p.to_string_lossy().to_lowercase().replace('\\', "/")
}
fn from(p: &Path, name: &str) -> Option<PathBuf> {
    let mut parts = p.iter();
    parts.find(|c| c.eq_ignore_ascii_case(name))?;
    Some(parts.collect())
}
fn after_data(path: &Path) -> PathBuf {
    from(path, "Data").unwrap_or_else(|| path.to_owned())
}
fn has_code(p: &Path) -> bool {
    matches!(
        ext(p).as_str(),
        "dll" | "asi" | "lua" | "jar" | "js" | "py" | "pex" | "cs" | "pak" | "esp" | "esl" | "esm"
    )
}
fn inspect(path: &Path) -> Result<()> {
    ensure!(
        !matches!(
            ext(path).as_str(),
            "exe"
                | "msi"
                | "com"
                | "scr"
                | "lnk"
                | "bat"
                | "cmd"
                | "reg"
                | "ps1"
                | "psm1"
                | "hta"
                | "vbs"
                | "vbe"
                | "jse"
                | "wsf"
                | "wsh"
                | "url"
                | "sys"
                | "cpl"
                | "scf"
                | "inf"
                | "chm"
                | "iso"
                | "zip"
                | "7z"
                | "rar"
                | "sh"
        ),
        "@16"
    );
    Ok(())
}
type Layout = (&'static str, PathBuf, Vec<(usize, PathBuf)>);
fn layout(root: &Path, files: &[(usize, PathBuf)], manual: bool) -> Result<Layout> {
    let has = |name: &str| {
        files
            .iter()
            .any(|(_, p)| filename(p).eq_ignore_ascii_case(name))
    };
    let any = |suffix: &str| files.iter().any(|(_, p)| ext(p) == suffix);
    let game = |marker: &str| file(root, marker);
    let mut rows = Vec::new();
    if has("ModuleConfig.xml") || has("installer.xml") {
        bail!("@23")
    }
    // Original Hollow Knight mods run through the Hollow Knight Modding API, not BepInEx.
    for data in ["hollow_knight_Data", "Hollow Knight_Data"] {
        let managed = root.join(data).join("Managed");
        if !folder(root, &format!("{data}/Managed")) {
            continue;
        }
        ensure!(
            !has("winhttp.dll") && !has("Assembly-CSharp.dll") && any("dll"),
            "@23"
        );
        let first = files.iter().find(|(_, p)| ext(p) == "dll").unwrap();
        let name = first
            .1
            .file_stem()
            .unwrap_or_default()
            .to_string_lossy()
            .to_string();
        ensure!(safe_name(&name), "@16");
        // Preserve complete mod subdirectories when present, and wrap loose DLLs.
        let common = files
            .iter()
            .all(|(_, p)| p.components().count() > 1 && p.iter().next() == first.1.iter().next());
        for (i, p) in files {
            let rel = if let Some(inside) = from(p, "Mods") {
                if inside.components().count() > 1 {
                    inside
                } else {
                    Path::new(&name).join(inside)
                }
            } else if common {
                p.clone()
            } else {
                Path::new(&name).join(p)
            };
            rows.push((*i, rel))
        }
        return Ok(("Hollow Knight · Modding API", managed.join("Mods"), rows));
    }
    if has("winhttp.dll")
        && files
            .iter()
            .any(|(_, p)| lower(p).contains("bepinex/core/"))
    {
        ensure!(
            dirs(root).any(|p| lower(&p).ends_with("_data") && p.is_dir())
                && dirs(root).any(|p| ext(&p) == "exe"),
            "@23"
        );
        for (i, p) in files {
            let name = filename(p);
            if let Some(inside) = from(p, "BepInEx") {
                rows.push((*i, PathBuf::from("BepInEx").join(inside)));
            } else if matches!(
                name.to_ascii_lowercase().as_str(),
                "winhttp.dll" | "doorstop_config.ini" | ".doorstop_version"
            ) {
                rows.push((*i, PathBuf::from(name)));
            }
        }
        return Ok(("BepInExPack", root.to_owned(), rows));
    }
    if any("toc") {
        let game = if folder(root, "_retail_") {
            root.join("_retail_")
        } else {
            root.to_owned()
        };
        ensure!(
            file(&game, "Wow.exe")
                || file(&game, "WowClassic.exe")
                || folder(&game, "Interface/AddOns"),
            "@23"
        );
        let mut addons = Vec::new();
        for (_, p) in files.iter().filter(|(_, p)| ext(p) == "toc") {
            let dir = p.parent().unwrap();
            let name = filename(dir);
            let stem = p.file_stem().unwrap().to_string_lossy().to_lowercase();
            if !name.is_empty()
                && (stem == name.to_lowercase() || stem.starts_with(&(name.to_lowercase() + "_")))
            {
                addons.push((dir, name));
            }
        }
        addons.sort_by_key(|(dir, _)| dir.components().count());
        for (i, p) in files {
            if let Some((dir, name)) = addons.iter().find(|(d, _)| p.starts_with(d)) {
                ensure!(!matches!(ext(p).as_str(), "dll" | "asi"), "@23");
                rows.push((*i, Path::new(name).join(p.strip_prefix(dir)?)))
            }
        }
        ensure!(!rows.is_empty(), "@23");
        return Ok(("World of Warcraft", game.join("Interface/AddOns"), rows));
    }
    if [
        "SkyrimSE.exe",
        "TESV.exe",
        "Fallout4.exe",
        "Fallout3.exe",
        "FalloutNV.exe",
        "SkyrimVR.exe",
        "Fallout4VR.exe",
    ]
    .iter()
    .any(|f| game(f))
    {
        let common = files
            .iter()
            .find(|(_, p)| matches!(ext(p).as_str(), "esp" | "esm" | "esl" | "bsa" | "ba2"))
            .and_then(|(_, p)| p.parent());
        for (i, p) in files {
            let rel = if let Some(base) = common.filter(|base| p.starts_with(base)) {
                p.strip_prefix(base)?.to_path_buf()
            } else {
                after_data(p)
            };
            let first = lower(&rel).split('/').next().unwrap_or_default().to_owned();
            if matches!(
                first.as_str(),
                "textures"
                    | "meshes"
                    | "scripts"
                    | "interface"
                    | "sound"
                    | "skse"
                    | "f4se"
                    | "strings"
                    | "materials"
                    | "music"
                    | "video"
                    | "seq"
                    | "grass"
            ) || (rel.components().count() == 1
                && matches!(
                    ext(&rel).as_str(),
                    "esp" | "esm" | "esl" | "bsa" | "ba2" | "ini"
                ))
            {
                rows.push((*i, rel))
            } else if !matches!(ext(p).as_str(), "txt" | "md" | "png" | "jpg" | "pdf") {
                bail!("@23")
            }
        }
        return Ok(("Bethesda · Data", root.join("Data"), rows));
    }
    if any("pak") {
        let mut possible = vec![root.to_owned()];
        possible.extend(
            dirs(root).filter(|d| d.is_dir() && !filename(d).eq_ignore_ascii_case("Engine")),
        );
        possible.retain(|p| folder(p, "Content/Paks"));
        ensure!(possible.len() == 1, "@23");
        for (i, p) in files {
            if matches!(ext(p).as_str(), "pak" | "ucas" | "utoc" | "sig") {
                rows.push((*i, PathBuf::from(filename(p))))
            } else if !matches!(ext(p).as_str(), "txt" | "md" | "jpg" | "png") {
                bail!("@23")
            }
        }
        return Ok((
            "Unreal Engine",
            possible[0].join("Content/Paks/~mods"),
            rows,
        ));
    }
    if game("Stardew Valley.exe") && has("manifest.json") {
        ensure!(game("StardewModdingAPI.exe"), "@23");
        let mut manifests: Vec<_> = files
            .iter()
            .filter(|(_, p)| filename(p).eq_ignore_ascii_case("manifest.json"))
            .filter_map(|(_, p)| p.parent())
            .collect();
        manifests.sort_by_key(|d| d.components().count());
        for (i, p) in files {
            if let Some(base) = manifests.iter().find(|d| p.starts_with(d)) {
                ensure!(!filename(base).is_empty(), "@23");
                rows.push((
                    *i,
                    PathBuf::from(filename(base)).join(p.strip_prefix(base)?),
                ))
            }
        }
        return Ok(("SMAPI", root.join("Mods"), rows));
    }
    if folder(root, "BepInEx/core") || folder(root, "BepInEx/plugins") {
        let explicit = files.iter().any(|(_, p)| from(p, "plugins").is_some());
        for (i, p) in files {
            if let Some(rel) = from(p, "plugins") {
                rows.push((*i, rel))
            } else if from(p, "BepInEx").is_some() || from(p, "patchers").is_some() {
                bail!("@23")
            } else if !explicit
                && !matches!(
                    lower(p).as_str(),
                    "manifest.json"
                        | "readme.md"
                        | "changelog.md"
                        | "icon.png"
                        | "license"
                        | "license.md"
                        | "license.txt"
                )
            {
                rows.push((*i, p.to_owned()))
            }
        }
        let silk = [
            "Hollow Knight Silksong_Data",
            "Silksong_Data",
            "hollow_knight_silksong_Data",
        ]
        .iter()
        .any(|p| folder(root, p));
        let kind = if silk {
            "Silksong · BepInEx"
        } else {
            "BepInEx"
        };
        return Ok((kind, root.join("BepInEx/plugins"), rows));
    }
    if folder(root, "MelonLoader") && any("dll") {
        for (i, p) in files {
            if ext(p) == "dll" {
                rows.push((*i, PathBuf::from(filename(p))))
            } else if !matches!(ext(p).as_str(), "txt" | "md" | "png" | "jpg") {
                bail!("@23")
            }
        }
        return Ok(("MelonLoader", root.join("Mods"), rows));
    }
    // Never unpack unknown archives directly over a game installation.
    ensure!(
        manual
            && !dirs(root).any(|p| ext(&p) == "exe")
            && !folder(root, "BepInEx")
            && !folder(root, "Data"),
        "@23"
    );
    Ok(("ZIP", root.to_owned(), files.to_vec()))
}

const EXPANDED: u64 = 768 * 1024 * 1024;
fn destination(root: &Path, rel: &Path, home: &Path) -> Result<PathBuf> {
    let path = root.join(rel);
    let parent = path.parent().ok_or_else(|| anyhow!("@16"))?;
    valid_root(parent, home).map_err(|_| anyhow!("@16"))?;
    ensure!(
        path.as_os_str().len() < 248 && !path.try_exists()? && path.symlink_metadata().is_err(),
        "@17:{}",
        rel.display()
    );
    Ok(path)
}
type CheckedZip = (ZipArchive<fs::File>, Vec<(usize, PathBuf)>);
pub(super) fn validate(mut source: fs::File) -> Result<CheckedZip> {
    ensure!(source.metadata()?.len() <= remote::MAX, "@16");
    source.rewind()?;
    let mut zip = ZipArchive::new(source).map_err(|_| anyhow!("@16"))?;
    ensure!(zip.len() <= 6000, "@16");
    let mut files = Vec::new();
    let mut size = 0u64;
    let mut seen = HashSet::new();
    for i in 0..zip.len() {
        let f = zip.by_index(i).map_err(|_| anyhow!("@16"))?;
        ensure!(
            !f.encrypted()
                && !f.is_symlink()
                && f.enclosed_name().is_some()
                && f.name_raw().len() <= 360,
            "@16"
        );
        let path = clean(f.name())?;
        if f.is_dir() {
            continue;
        }
        ensure!(seen.insert(lower(&path)), "@16");
        size = size.saturating_add(f.size());
        ensure!(
            size <= EXPANDED
                && f.size() <= remote::MAX
                && f.size() <= f.compressed_size().saturating_mul(400) + 1024 * 1024,
            "@16"
        );
        if !lower(&path).starts_with("__macosx/") {
            files.push((i, path))
        }
    }
    ensure!(size > 0 && !files.is_empty(), "@16");
    Ok((zip, files))
}
pub fn plan(
    source: fs::File,
    root: &Path,
    home: &Path,
    title: String,
    deps: Vec<String>,
    manual: bool,
) -> Result<Plan> {
    ensure!(
        root.is_dir() && source.metadata()?.len() <= remote::MAX,
        "@16"
    );
    valid_root(root, home).map_err(|_| anyhow!("@16"))?;
    let (mut zip, files) = validate(source)?;
    let (kind, target, rows) = layout(root, &files, manual)?;
    let mut entries = Vec::new();
    let mut paths = Vec::new();
    let mut code = false;
    let mut unpacked = 0;
    let mut seen = HashSet::new();
    for (idx, rel) in rows {
        inspect(&rel)?;
        ensure!(
            !rel.as_os_str().is_empty() && seen.insert(lower(&rel)),
            "@16"
        );
        destination(&target, &rel, home)?;
        unpacked += zip.by_index(idx)?.size();
        code |= has_code(&rel);
        entries.push(idx);
        paths.push(rel);
    }
    ensure!(unpacked > 0, "@23");
    Ok(Plan {
        title,
        kind,
        target,
        size: unpacked,
        entries,
        paths,
        deps,
        code,
        zip,
    })
}

pub struct Receipt {
    pub title: String,
    pub root: PathBuf,
    files: Vec<(PathBuf, Vec<u8>)>,
    dirs: Vec<PathBuf>,
}
fn fingerprint(path: &Path) -> Result<Vec<u8>> {
    ensure!(
        scan::ordinary(path) && path.is_file() && path.metadata()?.len() <= remote::MAX,
        "@24"
    );
    let mut hash = Sha256::new();
    io::copy(&mut fs::File::open(path)?.take(remote::MAX + 1), &mut hash)?;
    Ok(hash.finalize().to_vec())
}
impl Receipt {
    pub fn undo(&mut self, home: &Path) -> Result<()> {
        // Receipts come from this process only. Refuse any replaced or edited files.
        for (p, digest) in &self.files {
            valid_root(p.parent().unwrap(), home).map_err(|_| anyhow!("@24"))?;
            ensure!(
                fingerprint(p).ok().as_ref() == Some(digest),
                "@24:{}",
                filename(p)
            );
        }
        while let Some((p, _)) = self.files.last() {
            fs::remove_file(p)?;
            self.files.pop();
        }
        for dir in self.dirs.iter().rev() {
            if valid_root(dir, home).is_ok() {
                let _ = fs::remove_dir(dir);
            }
        }
        Ok(())
    }
}
impl Plan {
    pub fn summary(&self) -> Value {
        json!({"title":self.title,"kind":self.kind,"target":self.target,"size":self.size,"paths":self.paths,"deps":self.deps,"code":self.code})
    }
    pub fn install(mut self, home: &Path) -> Result<Receipt> {
        for rel in &self.paths {
            destination(&self.target, rel, home)?;
        }
        let mut receipt = Receipt {
            title: self.title.clone(),
            root: self.target.clone(),
            files: vec![],
            dirs: vec![],
        };
        let result = (|| -> Result<()> {
            for (idx, rel) in self.entries.iter().zip(&self.paths) {
                let path = destination(&self.target, rel, home)?;
                let dir = path.parent().unwrap();
                let missing: Vec<_> = dir.ancestors().take_while(|p| !p.exists()).collect();
                for d in missing.into_iter().rev() {
                    fs::create_dir(d)?;
                    receipt.dirs.push(d.to_owned());
                }
                valid_root(dir, home)?;
                let mut temp = tempfile::NamedTempFile::new_in(dir)?;
                let mut item = self.zip.by_index(*idx)?;
                let expected = item.size();
                let mut hash = Sha256::new();
                let mut written = 0u64;
                let mut buf = [0u8; 65536];
                loop {
                    let n = item.read(&mut buf)?;
                    if n == 0 {
                        break;
                    }
                    written += n as u64;
                    ensure!(written <= expected, "@16");
                    temp.write_all(&buf[..n])?;
                    hash.update(&buf[..n]);
                }
                ensure!(written == expected, "@16");
                temp.flush()?;
                destination(&self.target, rel, home)?;
                temp.persist_noclobber(&path)
                    .map_err(|_| anyhow!("@17:{}", rel.display()))?;
                receipt.files.push((path, hash.finalize().to_vec()));
            }
            Ok(())
        })();
        if let Err(e) = result {
            receipt.undo(home).map_err(|_| anyhow!("@24"))?;
            return Err(e);
        }
        Ok(receipt)
    }
}
