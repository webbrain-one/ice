mod modrinth;
mod server;

use clap::{Parser, Subcommand};
use ice::config::LocalModsConfig;
use ice_core::ServerLoader;
use std::{
    env,
    path::{Path, PathBuf},
};
use tracing::info;

#[derive(Parser)]
#[command(author, version, about, long_about = None)]
pub(crate) struct Cli {
    #[command(subcommand)]
    command: Commands,

    #[arg(short, long)]
    working_dir: Option<PathBuf>,
}

#[derive(Subcommand)]
enum Commands {
    /// Mod related commands
    #[command(subcommand)]
    Mod(ModCommands),
    /// Server related commands
    #[command(subcommand)]
    Server(ServerCommands),
    /// Update ice to the latest version
    Update,
}

#[derive(Subcommand)]
pub enum ModCommands {
    Check {
        #[arg(short, long)]
        version: Option<String>,
    },
    /// Initialize a mods.toml
    Init {
        #[arg(short, long)]
        version: Option<String>,
        #[arg(short, long, default_value_t = ServerLoader::Quilt, value_enum)]
        loader: ServerLoader,
    },
    /// Sync mods
    Sync,
    /// Update mods
    Update,
    /// Add mod
    Add { slugs: Vec<String> },
}

impl ModCommands {
    pub async fn exec<P1: AsRef<Path>, P2: AsRef<Path>>(self, current_dir: P1, config_path: P2) {
        let current_dir = current_dir.as_ref();
        let config_path = config_path.as_ref();

        if let ModCommands::Init { version, loader } = self {
            modrinth::init(version, loader, current_dir).await;
            return;
        }

        info!("loading mods.toml...");
        let mut config = LocalModsConfig::load(config_path).unwrap();

        match self {
            ModCommands::Sync => {
                modrinth::sync(current_dir, &config).await;
            }
            ModCommands::Update => {
                modrinth::update(current_dir, &mut config).await;
            }
            ModCommands::Add { slugs } => {
                modrinth::add(slugs, current_dir, &mut config).await;
            }
            ModCommands::Check { version } => {
                modrinth::check(version, current_dir, &config).await;
            }
            ModCommands::Init { .. } => (),
        }
    }
}

#[derive(Subcommand)]
pub enum ServerCommands {
    /// Install a server with loader
    New {
        name: String,
    },
    /// Init a Ice.toml
    Init,
    /// Install a server with loader
    Install {
        #[arg(short, long)]
        version: Option<String>,

        #[arg(short, long, default_value_t = ServerLoader::Quilt, value_enum)]
        loader: ServerLoader,
    },
    Run,
}

impl ServerCommands {
    pub async fn exec<P: AsRef<Path>>(self, current_dir: P) {
        let current_dir = current_dir.as_ref();
        match self {
            ServerCommands::New { name } => {
                server::new(name, current_dir).await;
            }
            ServerCommands::Init => {
                server::init(current_dir).await;
            }
            ServerCommands::Install { version, loader } => {
                server::install(current_dir, version, loader);
            }
            ServerCommands::Run => {
                server::run(current_dir).await;
            }
        }
    }
}

impl Cli {
    pub async fn exec(self) {
        let current_dir = self
            .working_dir
            .unwrap_or(env::current_dir().expect("failed to get current_dir"));

        match self.command {
            Commands::Mod(command) => {
                let config_path = current_dir.join("mods.toml");
                command.exec(current_dir, config_path).await;
            }
            Commands::Server(command) => command.exec(current_dir).await,
            Commands::Update => update_ice().await,
        }
    }
}

async fn update_ice() {
    use reqwest::Client;
    use serde::Deserialize;
    use std::env;
    use std::fs;
    use std::io::Write;

    #[derive(Deserialize)]
    struct Asset { name: String, browser_download_url: String }
    #[derive(Deserialize)]
    struct Release { assets: Vec<Asset> }

    let repo = env::var("ICE_GITHUB_REPO").unwrap_or_else(|_| "owner/repo".to_string());
    let url = format!("https://api.github.com/repos/{}/releases/latest", repo);
    let client = Client::new();
    let release: Release = client.get(&url)
        .header("User-Agent", "ice")
        .send().await.expect("request failed")
        .json().await.expect("parse failed");

    let platform = if cfg!(target_os = "linux") { "x86_64-linux" }
                 else if cfg!(target_os = "windows") { "x86_64-windows" }
                 else if cfg!(target_os = "macos") { "aarch64-macos" }
                 else { panic!("unsupported platform") };

    let asset = release.assets.iter()
        .find(|a| a.name.contains(platform))
        .expect("no matching asset found");

    let bytes = client.get(&asset.browser_download_url)
        .send().await.expect("download failed")
        .bytes().await.expect("read failed");

    let temp = env::temp_dir().join(&asset.name);
    let mut f = fs::File::create(&temp).expect("create temp");
    f.write_all(&bytes).expect("write temp");

    info!("Updating ice...");
    self_replace::replace(&temp).expect("failed to replace executable");
}
