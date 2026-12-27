use std::fs;
use std::io::Read;
use std::path::PathBuf;
use std::time::Duration;

use serde_json::Value;

use crate::models::{MEGIX_REPO_URL, PluginEntry, RepoFetchResult, RepositoryInfo};
use crate::storage::downloads_dir;

/// All 32 built-in CloudStream repositories mirrored from Android `RepositoryManager.kt`.
pub fn builtin_repositories() -> Vec<RepositoryInfo> {
    vec![
        RepositoryInfo {
            name: "Megix Repo(Hindi & English)".into(),
            url: MEGIX_REPO_URL.into(),
            description: "Hindi and English • Pre-installed catalog".into(),
            icon_url: Some("https://wsrv.nl/?url=https://avatars.githubusercontent.com/u/91174352&mask=circle".into()),
            builtin: true,
            preinstalled: true,
        },
        repo("Cloudstream providers repository", "https://raw.githubusercontent.com/recloudstream/extensions/master/repo.json", "Cloudstream extension Repository"),
        repo("Mega repository", "https://raw.githubusercontent.com/self-similarity/MegaRepo/builds/repo.json", "Add all repositories easily."),
        repo("Phisher Repo", "https://raw.githubusercontent.com/phisher98/cloudstream-extensions-phisher/refs/heads/builds/repo.json", "Phisher Repository"),
        repo("3rabi عربي", "https://raw.githubusercontent.com/Abodabodd/re-3arabi/refs/heads/main/repo", "مشاهدة الافلام والمسلسلات تجربة خالية من الاعلانات"),
        repo("Turkish Providers Repository | @KekikAkademi", "https://raw.githubusercontent.com/keyiflerolsun/Kekik-cloudstream/master/repo.json", "Türkçe içerikli eklenti havuzu"),
        repo("Indostream Repo", "https://raw.githubusercontent.com/TeKuma25/IndoStream/builds/repo.json", "Cloudstream Indonesia Repo"),
        repo("doGior's Had Enough", "https://raw.githubusercontent.com/doGior/doGiorsHadEnough/refs/heads/builds/repo.json", "Repository with mostly italian providers and some international one"),
        repo("CakesTwix Providers Repository Codeberg", "https://raw.githubusercontent.com/CakesTwix/cloudstream-extensions-uk/master/repo.json", "Cloudstream Ukraine Plugin Repository"),
        repo("Italian providers repository", "https://raw.githubusercontent.com/Gian-Fr/ItalianProvider/builds/repo.json", "Cloudstream Italian Plugin Repository"),
        repo("Redowan's BDIX repository", "https://raw.githubusercontent.com/redowan99/Redowan-CloudStream/master/repo.json", "Redowan's BDIX repository"),
        repo("Reflex Repo", "https://raw.githubusercontent.com/Reflex755/ReflexRepo/refs/heads/builds/repo.json", "Reflex Repository"),
        repo("Luna712's CloudStream extension repository", "https://raw.githubusercontent.com/Luna712/Luna712-CloudStream-Extensions/master/repo.json", "Luna712's CloudStream Extension Repository"),
        repo("German providers repository", "https://raw.githubusercontent.com/Bnyro/GermanProviders/refs/heads/master/repo.json", "German providers"),
        repo("saimuel repo", "https://raw.githubusercontent.com/saimuelbr/saimuelrepo/refs/heads/main/builds/repo.json", "saimuelbr repository"),
        repo("cs-karma", "https://raw.githubusercontent.com/Kraptor123/cs-Karma/refs/heads/master/repo.json", "Plugins Across All Categories and Languages."),
        repo("Storm-ext Fork by redblacker8", "https://raw.githubusercontent.com/redblacker8/storm-ext/refs/heads/builds/repo.json", "A Storm-ext fork with the redblacker8 changes."),
        repo("Cinephile", "https://raw.githubusercontent.com/rockhero1234/cinephile/refs/heads/builds/repo.json", "Your Cloudstream Repo"),
        repo("Cartoony Repo", "https://raw.githubusercontent.com/med1245/cartoonyrepo/builds/repo.json", "Arabic Cartoony provider"),
        repo("Vietnamese Extension", "https://gitlab.com/tearrs/cloudstream-vietnamese/-/raw/main/repo.json", "Vietnamese CloudStream extensions"),
        repo("Aniyomi Compat", "https://raw.githubusercontent.com/CranberrySoup/AniyomiCompatExtension/master/repo.json", "Use Aniyomi Extensions in CloudStream!"),
        repo("SkillShare-Repo", "https://raw.githubusercontent.com/techtanic/SkillShare-Repo/builds/repo.json", "Cloudstream SkillShare Plugin Repository"),
        repo("FStream", "https://git.disroot.org/ayza/FStream/raw/branch/main/repo.json", "Extension en français"),
        repo("NetMirror", "https://raw.githubusercontent.com/Sushan64/NetMirror-Extension/refs/heads/builds/Netflix.json", "Netflix, PrimeVideo, Disney+ Hotstar Contents"),
        repo("CNC Repo(All Language)", "https://raw.githubusercontent.com/NivinCNC/CNCVerse-Cloud-Stream-Extension/refs/heads/builds/CNC.json", "All Language Contents"),
        repo("CloudX", "https://raw.githubusercontent.com/Asm0d3usX/CloudX/builds/repo.json", "Indonesian Movie Repository for CloudStream"),
        repo("DieGon Repository", "https://raw.githubusercontent.com/DieGon7771/ItaliaInStreaming/builds/repo.json", "Repository con provider prevalentemente italiani e alcuni internazionali"),
        repo("French Repo", "https://raw.githubusercontent.com/zzikozz/frenchCS/refs/heads/main/repo.json", "zzikozz French Repository"),
        repo("GramFlix Extensions", "https://raw.githubusercontent.com/tOntOnbOuLii/GramFlix/main/repo.json", "Pack d'extensions GramFlix pour Cloudstream"),
        repo("King", "https://pastebin.com/raw/Cd2g2tfz", "KingLucius CS extensions repository."),
        repo("Arabico", "https://raw.githubusercontent.com/aymanbest/Arabico/main/repo.json", "Arabic CloudStream Provider repository."),
        repo("lietrepo", "https://raw.githubusercontent.com/lawlietbr/lietrepo/refs/heads/main/builds/repo.json", "Repositório Brasileiro para o Cloudstream"),
    ]
}

fn repo(name: &str, url: &str, description: &str) -> RepositoryInfo {
    RepositoryInfo {
        name: name.into(),
        url: url.into(),
        description: description.into(),
        icon_url: None,
        builtin: true,
        preinstalled: false,
    }
}

/// Offline catalog mirror of the 5 bundled Megix plugins from `app/src/main/assets/prebuilt_megix/manifest.json`.
pub fn megix_preinstalled_plugins() -> Vec<PluginEntry> {
    vec![
        pre("Bollyflix", "https://raw.githubusercontent.com/SaurabhKaperwan/CSX/builds/Bollyflix.cs3", 33, 38129),
        pre("CineStream", "https://raw.githubusercontent.com/SaurabhKaperwan/CSX/builds/CineStream.cs3", 487, 695013),
        pre("MoviesDrive", "https://raw.githubusercontent.com/SaurabhKaperwan/CSX/builds/MoviesDrive.cs3", 33, 47290),
        pre("Moviesmod", "https://raw.githubusercontent.com/SaurabhKaperwan/CSX/builds/Moviesmod.cs3", 33, 44518),
        pre("VegaMovies", "https://raw.githubusercontent.com/SaurabhKaperwan/CSX/builds/VegaMovies.cs3", 82, 41565),
    ]
}

fn pre(name: &str, url: &str, version: i64, file_size: u64) -> PluginEntry {
    PluginEntry {
        name: name.into(),
        internal_name: name.into(),
        url: url.into(),
        version: Some(version),
        description: Some("Pre-installed in Stream Any Android (.cs3 Android DEX package)".into()),
        authors: vec!["Megix".into()],
        language: Some("hi/en".into()),
        tv_types: vec!["Movie".into(), "TvSeries".into()],
        status: Some(1),
        file_size: Some(file_size),
        preinstalled: true,
    }
}

fn agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(12)))
        .user_agent("StreamAny-Desktop/0.1 (Rust)")
        .build()
        .into()
}

pub fn fetch_repository(repo_url: &str) -> Result<RepoFetchResult, String> {
    let client = agent();
    let body = client
        .get(repo_url)
        .call()
        .map_err(|e| format!("Network error fetching repo: {e}"))?
        .into_body()
        .read_to_string()
        .map_err(|e| format!("Failed reading repo JSON: {e}"))?;

    let root: Value = serde_json::from_str(&body)
        .map_err(|e| format!("Invalid repo JSON: {e}"))?;

    // Standard CloudStream repo.json can either list `pluginLists` or be a direct array of plugins.
    if let Some(arr) = root.as_array() {
        return Ok(RepoFetchResult {
            repo_url: repo_url.into(),
            display_name: None,
            description: None,
            plugins: parse_plugins_array(arr),
        });
    }

    let display_name = root.get("name").and_then(Value::as_str).map(String::from);
    let description = root
        .get("description")
        .and_then(Value::as_str)
        .map(String::from);

    let mut plugins = Vec::new();
    if let Some(plugin_lists) = root.get("pluginLists").and_then(Value::as_array) {
        for list_url in plugin_lists.iter().filter_map(Value::as_str).take(6) {
            if let Ok(resp) = client.get(list_url).call() {
                if let Ok(text) = resp.into_body().read_to_string() {
                    if let Ok(list_val) = serde_json::from_str::<Value>(&text) {
                        if let Some(arr) = list_val.as_array() {
                            plugins.extend(parse_plugins_array(arr));
                        }
                    }
                }
            }
        }
    }

    Ok(RepoFetchResult {
        repo_url: repo_url.into(),
        display_name,
        description,
        plugins,
    })
}

fn parse_plugins_array(arr: &[Value]) -> Vec<PluginEntry> {
    let mut out = Vec::new();
    for item in arr {
        let Some(url) = item.get("url").and_then(Value::as_str) else {
            continue;
        };
        let name = item
            .get("name")
            .and_then(Value::as_str)
            .or_else(|| item.get("internalName").and_then(Value::as_str))
            .unwrap_or("Unknown")
            .to_string();
        let internal_name = item
            .get("internalName")
            .and_then(Value::as_str)
            .unwrap_or(&name)
            .to_string();
        let authors = item
            .get("authors")
            .and_then(Value::as_array)
            .map(|a| a.iter().filter_map(Value::as_str).map(String::from).collect())
            .unwrap_or_default();
        let tv_types = item
            .get("tvTypes")
            .and_then(Value::as_array)
            .map(|a| a.iter().filter_map(Value::as_str).map(String::from).collect())
            .unwrap_or_default();

        out.push(PluginEntry {
            name,
            internal_name,
            url: url.into(),
            version: item.get("version").and_then(Value::as_i64),
            description: item
                .get("description")
                .and_then(Value::as_str)
                .map(String::from),
            authors,
            language: item
                .get("language")
                .and_then(Value::as_str)
                .map(String::from),
            tv_types,
            status: item.get("status").and_then(Value::as_i64),
            file_size: item.get("fileSize").and_then(Value::as_u64),
            preinstalled: false,
        });
    }
    out
}

pub fn download_plugin_file(plugin: &PluginEntry) -> Result<(String, u64), String> {
    let dir: PathBuf = downloads_dir().join("cs3-plugins");
    fs::create_dir_all(&dir).map_err(|e| format!("Could not create download folder: {e}"))?;

    let safe_name: String = plugin
        .internal_name
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
        .collect();
    let filename = if safe_name.is_empty() {
        "plugin.cs3".to_string()
    } else {
        format!("{safe_name}.cs3")
    };
    let dest = dir.join(filename);

    let mut reader = agent()
        .get(&plugin.url)
        .call()
        .map_err(|e| format!("Download failed: {e}"))?
        .into_body()
        .into_reader();

    let mut buf = Vec::new();
    const MAX_BYTES: u64 = 25 * 1024 * 1024;
    reader
        .by_ref()
        .take(MAX_BYTES)
        .read_to_end(&mut buf)
        .map_err(|e| format!("Failed reading plugin bytes: {e}"))?;

    let size = buf.len() as u64;
    fs::write(&dest, &buf).map_err(|e| format!("Failed writing plugin file: {e}"))?;
    Ok((dest.to_string_lossy().into_owned(), size))
}

/// Scans `~/Downloads/StreamAny/cs3-plugins` so previously downloaded `.cs3` files show up
/// immediately as Downloaded in the Extensions UI.
pub fn scan_downloaded_plugins() -> Vec<crate::models::InstalledPlugin> {
    let dir: PathBuf = downloads_dir().join("cs3-plugins");
    let Ok(rd) = fs::read_dir(&dir) else {
        return Vec::new();
    };
    let mut found = Vec::new();
    for entry in rd.flatten() {
        let path = entry.path();
        if path.extension().and_then(|s| s.to_str()).map(|s| s.eq_ignore_ascii_case("cs3")) != Some(true) {
            continue;
        }
        let Some(stem) = path.file_stem().and_then(|s| s.to_str()) else {
            continue;
        };
        let size = entry.metadata().map(|m| m.len()).unwrap_or(0);
        found.push(crate::models::InstalledPlugin {
            internal_name: stem.to_string(),
            name: stem.to_string(),
            repo_url: String::new(),
            url: String::new(),
            version: None,
            file_path: path.to_string_lossy().into_owned(),
            file_size: size,
            enabled: true,
        });
    }
    found.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    found
}

pub fn delete_plugin_file(path: &str) -> Result<(), String> {
    if path.is_empty() {
        return Ok(());
    }
    let p = std::path::Path::new(path);
    if p.exists() {
        fs::remove_file(p).map_err(|e| format!("Failed removing plugin file: {e}"))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn contains_all_32_builtin_repos() {
        let repos = builtin_repositories();
        assert_eq!(repos.len(), 32);
        assert_eq!(repos[0].url, MEGIX_REPO_URL);
        assert!(repos[0].preinstalled);
    }

    #[test]
    fn parses_plugin_array_json() {
        let raw = r#"[{"name":"Test","internalName":"TestExt","url":"https://example.com/test.cs3","version":4,"tvTypes":["Movie"],"authors":["Dev"]}]"#;
        let val: Value = serde_json::from_str(raw).unwrap();
        let parsed = parse_plugins_array(val.as_array().unwrap());
        assert_eq!(parsed.len(), 1);
        assert_eq!(parsed[0].internal_name, "TestExt");
        assert_eq!(parsed[0].version, Some(4));
    }
}
