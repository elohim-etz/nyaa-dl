use tui_downloader::config::{Config, GeneralConfig};

#[test]
fn example_config_is_valid() {
    let cfg: Config = toml::from_str(Config::example()).unwrap();
    cfg.validate().unwrap();
}

#[test]
fn missing_explicit_file_is_error() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("does-not-exist.toml");
    assert!(Config::load(Some(&path)).is_err());
    // The default-path flow never fails on a missing file; defaults validate.
    Config::default().validate().unwrap();
}

#[tokio::test]
async fn save_preserves_unknown_fields() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("config.toml");
    let original =
        "[general]\nfuture_option = \"keep-me\"\n\n[providers.future_backend]\nenabled = true\n";
    tokio::fs::write(&path, original).await.unwrap();
    let (mut cfg, _, raw) = Config::load(Some(&path)).unwrap();
    cfg.general.max_concurrent_downloads = 5;
    let merged = cfg.save(&path, raw.as_ref()).await.unwrap();
    assert_eq!(merged["general"]["future_option"].as_str(), Some("keep-me"));
    assert_eq!(merged["providers"]["future_backend"]["enabled"].as_bool(), Some(true));
    assert_eq!(merged["general"]["max_concurrent_downloads"].as_integer(), Some(5));
    let text = tokio::fs::read_to_string(&path).await.unwrap();
    let reloaded: Config = toml::from_str(&text).unwrap();
    assert_eq!(reloaded.general.max_concurrent_downloads, 5);
}

#[test]
fn out_of_range_override_rejected() {
    let cfg = Config {
        general: GeneralConfig { max_concurrent_downloads: 99, ..Default::default() },
        ..Default::default()
    };
    assert!(cfg.validate().is_err());
}
