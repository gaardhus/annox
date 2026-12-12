use std::path::Path;
use zed_extension_api::{self as zed, settings::LspSettings, Architecture, DownloadedFileType, Os, Result};

struct Annox {
    downloaded: Option<String>,
}

impl Annox {
    fn download(&mut self, id: &zed::LanguageServerId) -> Result<String> {
        if let Some(path) = &self.downloaded {
            return Ok(path.clone());
        }

        let target = match zed::current_platform() {
            (Os::Linux, Architecture::X8664) => "x86_64-unknown-linux-gnu",
            (Os::Linux, Architecture::Aarch64) => "aarch64-unknown-linux-gnu",
            (Os::Mac, Architecture::Aarch64) => "aarch64-apple-darwin",
            (Os::Windows, Architecture::X8664) => "x86_64-pc-windows-msvc",
            _ => return Err("No annox release for this platform. Install annox on PATH from source.".into()),
        };
        let (suffix, format, executable) = if target.ends_with("msvc") {
            ("zip", DownloadedFileType::Zip, "annox.exe")
        } else {
            ("tar.gz", DownloadedFileType::GzipTar, "annox")
        };

        zed::set_language_server_installation_status(id, &zed::LanguageServerInstallationStatus::CheckingForUpdate);
        let release = zed::latest_github_release(
            "gaardhus/annox",
            zed::GithubReleaseOptions { require_assets: true, pre_release: false },
        )?;
        let name = format!("annox-{}-{target}", release.version);
        let archive = format!("{name}.{suffix}");
        let asset = release.assets.iter().find(|a| a.name == archive).ok_or_else(|| format!("Missing {archive}"))?;
        // Release archives contain a top-level directory named after the archive.
        let path = format!("{name}/{name}/{executable}");
        if !Path::new(&path).is_file() {
            zed::set_language_server_installation_status(id, &zed::LanguageServerInstallationStatus::Downloading);
            zed::download_file(&asset.download_url, &name, format)?;
            zed::make_file_executable(&path)?;
        }
        self.downloaded = Some(path.clone());
        Ok(path)
    }
}

impl zed::Extension for Annox {
    fn new() -> Self {
        Self { downloaded: None }
    }

    fn language_server_command(
        &mut self,
        id: &zed::LanguageServerId,
        worktree: &zed::Worktree,
    ) -> Result<zed::Command> {
        let binary = LspSettings::for_worktree(id.as_ref(), worktree)?.binary;
        let (path, args, env) = binary.map(|b| (b.path, b.arguments, b.env)).unwrap_or_default();
        let command = match path.or_else(|| worktree.which("annox")) {
            Some(path) => path,
            None => self.download(id)?,
        };
        Ok(zed::Command {
            command,
            args: args.unwrap_or_else(|| vec!["lsp".into()]),
            env: env.unwrap_or_default().into_iter().collect(),
        })
    }

    fn language_server_initialization_options(
        &mut self,
        id: &zed::LanguageServerId,
        worktree: &zed::Worktree,
    ) -> Result<Option<zed::serde_json::Value>> {
        let mut options = LspSettings::for_worktree(id.as_ref(), worktree)?.initialization_options.unwrap_or_default();
        // Zed stacks the diagnostic under the Markdown hover, which already shows the diff.
        if (options.is_null() || options.is_object())
            && (options["annox"].is_null() || options["annox"].is_object())
            && options["annox"]["diagnostics"].is_null()
        {
            options["annox"]["diagnostics"] = zed::serde_json::json!("compact");
        }
        Ok(Some(options))
    }
}

zed::register_extension!(Annox);
