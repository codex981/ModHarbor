use super::{remote, vault};
use crate::*;
use reqwest::Url;
use serde::Deserialize;

const HK: &str = "https://raw.githubusercontent.com/hk-modding/modlinks/main/ModLinks.xml";
const SILK: &str = "https://thunderstore.io/c/hollow-knight-silksong/api/v1/package/";
fn endpoint(id: &str) -> Result<&'static str> {
    match id {
        "367520" => Ok(HK),
        "1030300" => Ok(SILK),
        _ => bail!("@23"),
    }
}
pub struct Item {
    pub name: String,
    pub label: String,
    pub description: String,
    pub version: String,
    pub dependencies: Vec<String>,
    pub url: String,
    pub sha: Option<String>,
}
impl Item {
    pub fn card(&self, index: usize) -> Value {
        json!({"index":index,"name":self.name,"label":self.label,"description":self.description.chars().take(360).collect::<String>(),"version":self.version,"deps":self.dependencies})
    }
    pub async fn download(&self, app: &App) -> Result<(fs::File, String, Vec<String>)> {
        let mut file = tempfile::tempfile()?;
        remote::receive(app, &self.url, &mut file, remote::MAX).await?;
        if let Some(hash) = self.sha.as_ref() {
            ensure!(vault::digest(&mut file)?.eq_ignore_ascii_case(hash), "@24")
        }
        if self.url.to_ascii_lowercase().ends_with(".dll") {
            let name = self.url.rsplit('/').next().unwrap().replace("%20", " ");
            file = vault::wrap_dll(file, &name)?;
        }
        Ok((
            file,
            format!("{} · {}", self.label, self.version),
            self.dependencies.clone(),
        ))
    }
}
#[derive(Deserialize)]
struct Feed {
    #[serde(rename = "Manifest", default)]
    items: Vec<Manifest>,
}
#[derive(Deserialize, Default)]
#[serde(rename_all = "PascalCase", default)]
struct Manifest {
    name: String,
    display_name: String,
    description: String,
    version: String,
    link: Link,
    dependencies: Dependencies,
}
#[derive(Deserialize, Default)]
struct Link {
    #[serde(rename = "@SHA256", default)]
    sha: String,
    #[serde(rename = "$text", default)]
    url: String,
}
#[derive(Deserialize, Default)]
struct Dependencies {
    #[serde(rename = "Dependency", default)]
    list: Vec<String>,
}
fn parse_hk(data: &[u8]) -> Result<Vec<Item>> {
    let feed: Feed = quick_xml::de::from_reader(data)?;
    Ok(feed
        .items
        .into_iter()
        .filter_map(|m| {
            let link = Url::parse(m.link.url.trim()).ok()?;
            let hash = m.link.sha.trim();
            let path = link.path().to_lowercase();
            if m.name.trim().is_empty()
                || hash.len() != 64
                || !hash.bytes().all(|b| b.is_ascii_hexdigit())
                || link.scheme() != "https"
                || link.host_str() != Some("github.com")
                || link.username() != ""
                || link.port().is_some()
                || link.password().is_some()
                || link.query().is_some()
                || link.fragment().is_some()
                || !path.contains("/releases/download/")
                || !(path.ends_with(".zip") || path.ends_with(".dll"))
            {
                return None;
            }
            let label = if m.display_name.is_empty() {
                m.name.clone()
            } else {
                m.display_name
            };
            Some(Item {
                name: m.name,
                label,
                description: m.description,
                version: m.version,
                dependencies: m.dependencies.list,
                url: link.to_string(),
                sha: Some(hash.into()),
            })
        })
        .collect())
}
fn parse_silk(data: &[u8]) -> Result<Vec<Item>> {
    let feed: Value = serde_json::from_slice(data)?;
    Ok(arr(&feed)
        .iter()
        .filter_map(|p| {
            let v = arr(&p["versions"]).first()?;
            if flag(p, "is_deprecated")
                || !flag(v, "is_active")
                || s(p, "owner") == "ebkr" && s(p, "name") == "r2modman"
            {
                return None;
            }
            let url = s(v, "download_url");
            if !remote::valid_package(url) {
                return None;
            }
            let label = s(p, "full_name").to_owned();
            Some(Item {
                name: label.clone(),
                label,
                description: s(v, "description").into(),
                version: s(v, "version_number").into(),
                dependencies: arr(&v["dependencies"])
                    .iter()
                    .filter_map(Value::as_str)
                    .take(100)
                    .map(String::from)
                    .collect(),
                url: url.into(),
                sha: None,
            })
        })
        .collect())
}
fn parse(id: &str, data: &[u8]) -> Result<Vec<Item>> {
    let mut items = if id == "367520" {
        parse_hk(data)?
    } else {
        parse_silk(data)?
    };
    ensure!(!items.is_empty() && items.len() <= 15000, "@21");
    items.sort_by_cached_key(|x| x.label.to_ascii_lowercase());
    Ok(items)
}
pub async fn load(app: &App, id: &str) -> Result<Vec<Item>> {
    let mut bytes = Vec::new();
    remote::receive(app, endpoint(id)?, &mut bytes, 12 * 1024 * 1024).await?;
    parse(id, &bytes)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reject_unverified_index_downloads() {
        let m = r#"<ModLinks><Manifest><Name>Fixture</Name><Link SHA256="aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"><![CDATA[https://github.com/a/b/releases/download/1/test.zip]]></Link><Dependencies><Dependency>Helper</Dependency></Dependencies></Manifest></ModLinks>"#;
        let feed = parse_hk(m.as_bytes()).unwrap();
        assert_eq!(feed[0].dependencies, vec!["Helper"]);
        for bad in [
            m.replace("github.com", "example.com"),
            m.replace("aaaaaaaa", ""),
            m.replace(".zip", ".exe"),
        ] {
            assert!(parse_hk(bad.as_bytes()).unwrap().is_empty())
        }
    }
    #[tokio::test]
    #[ignore = "Checks the public ModLinks and Silksong indexes without installing anything."]
    async fn live_indexes() -> Result<()> {
        for id in ["367520", "1030300"] {
            let mut r = remote::client()?
                .get(endpoint(id)?)
                .send()
                .await?
                .error_for_status()?;
            let mut buf = Vec::new();
            while let Some(chunk) = r.chunk().await? {
                ensure!(buf.len() + chunk.len() <= 12 * 1024 * 1024);
                buf.extend_from_slice(&chunk)
            }
            let rows = parse(id, &buf)?;
            println!("{} · {} supported records", id, rows.len());
            assert!(rows.len() > 100);
            if id == "1030300" {
                assert!(
                    rows.iter()
                        .any(|i| i.name == "silksong_modding-BepInExPack_Silksong")
                )
            }
        }
        Ok(())
    }
}
