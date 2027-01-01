//! The cache is separate from actual game folders. No file path comes from IPC.
use super::{archive, remote};
use crate::*;
use sha2::{Digest, Sha256};
use std::io::{self, Read, Seek};

pub fn digest(file: &mut fs::File) -> Result<String> {
    ensure!(file.metadata()?.len() <= remote::MAX, "@16");
    file.rewind()?;
    let mut h = Sha256::new();
    ensure!(
        io::copy(&mut file.take(remote::MAX + 1), &mut h)? <= remote::MAX,
        "@16"
    );
    file.rewind()?;
    Ok(hex::encode(h.finalize()))
}
pub fn wrap_dll(mut file: fs::File, name: &str) -> Result<fs::File> {
    ensure!(
        safe_name(name)
            && name.to_ascii_lowercase().ends_with(".dll")
            && file.metadata()?.len() <= remote::MAX,
        "@16"
    );
    file.rewind()?;
    let mut z = zip::ZipWriter::new(tempfile::tempfile()?);
    z.start_file(
        name,
        zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored),
    )?;
    ensure!(
        io::copy(&mut file.take(remote::MAX + 1), &mut z)? <= remote::MAX,
        "@16"
    );
    Ok(z.finish()?)
}
fn folder(home: &Path, id: &str) -> Result<PathBuf> {
    ensure!(app_id(id), "@23");
    let p = home.join("Packages").join(id);
    for dir in [&home.to_path_buf(), &home.join("Packages"), &p] {
        if dir.try_exists()? {
            ensure!(scan::ordinary(dir) && dir.is_dir(), "@24");
        } else {
            fs::create_dir(dir)?
        }
    }
    Ok(p)
}
fn path(home: &Path, id: &str, key: &str) -> Result<PathBuf> {
    ensure!(
        key.len() == 32 && key.bytes().all(|c| c.is_ascii_hexdigit()),
        "@24"
    );
    Ok(folder(home, id)?.join(format!("{key}.zip")))
}
pub fn load(home: &Path, row: &Value) -> Result<fs::File> {
    let p = path(home, s(row, "app"), s(row, "id"))?;
    ensure!(scan::ordinary(&p) && p.is_file(), "@24");
    let mut f = fs::File::open(&p)?;
    ensure!(digest(&mut f)? == s(row, "sha256"), "@24");
    Ok(f)
}
pub fn remove(st: &mut State, key: &str) -> Result<()> {
    let row = arr(&st.db["packages"])
        .iter()
        .find(|p| p["id"] == key)
        .ok_or_else(|| anyhow!("@24"))?;
    let p = path(&st.home, s(row, "app"), key)?;
    if p.try_exists()? {
        drop(load(&st.home, row)?);
        fs::remove_file(p)?;
    }
    list(&mut st.db["packages"]).retain(|r| r["id"] != key);
    st.save()
}
pub fn save(
    app: &App,
    id: &str,
    game: &str,
    source: fs::File,
    title: &str,
    deps: &[String],
) -> Result<Value> {
    let home = app.lock().home.clone();
    let dir = folder(&home, id)?;
    let mut temp = tempfile::NamedTempFile::new_in(&dir)?;
    let mut source = source;
    source.rewind()?;
    let size = io::copy(&mut source.take(remote::MAX + 1), &mut temp)?;
    ensure!(size <= remote::MAX, "@16");
    let sha = digest(temp.as_file_mut())?;
    archive::validate(temp.reopen()?).map_err(|_| anyhow!("@16"))?;
    let mut st = app.lock();
    ensure!(!st.reset, "@25");
    if let Some(r) = arr(&st.db["packages"])
        .iter()
        .find(|p| p["app"] == id && p["sha256"] == sha)
    {
        if load(&home, r).is_ok() {
            return Ok(r.clone());
        }
    }
    let key = unique();
    let p = path(&home, id, &key)?;
    let record = json!({"id":key,"app":id,"game":game.chars().take(150).collect::<String>(),"title":title.chars().take(240).collect::<String>(),"size":size,"deps":deps,"sha256":sha,"date":now()});
    temp.persist_noclobber(&p).map_err(|_| anyhow!("@24"))?;
    list(&mut st.db["packages"]).insert(0, record.clone());
    if let Err(e) = app.update(&st) {
        list(&mut st.db["packages"]).remove(0);
        let _ = fs::remove_file(p);
        return Err(e);
    }
    app.notice(&mut st, 104, title);
    Ok(record)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reject_bad_paths_and_changed_packages() {
        let tmp = tempfile::tempdir().unwrap();
        let home = tmp.path();
        assert!(path(home, "..", "../../test").is_err());
        let key = unique();
        assert!(path(home, "367520", "..").is_err());
        let p = path(home, "367520", &key).unwrap();
        fs::write(&p, b"real").unwrap();
        let sha = digest(&mut fs::File::open(&p).unwrap()).unwrap();
        let row = json!({"id":key,"app":"367520","sha256":sha});
        assert!(load(home, &row).is_ok());
        fs::write(p, b"changed").unwrap();
        assert!(load(home, &row).is_err());
    }
}
