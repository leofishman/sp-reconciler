use clap::Parser;
use notify::{RecommendedWatcher, RecursiveMode, Watcher};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use tracing::{info, warn, error};

mod config;
mod sp_types;
mod conflict;
mod llm;

use config::Config;
use sp_types::SpSnapshot;

#[derive(Parser, Debug)]
#[command(name = "sp-reconciler")]
struct Args {
    /// Path to the SP Local File sync folder (the one Syncthing is syncing)
    #[arg(long, short)]
    watch: PathBuf,

    /// llama.cpp compatible endpoint (e.g. http://minisforum:8080/v1)
    #[arg(long, default_value = "http://127.0.0.1:8080/v1")]
    llm: String,

    /// Minimum confidence (0.0-1.0) to accept LLM decision without asking user
    #[arg(long, default_value_t = 0.75)]
    llm_confidence: f32,
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt::init();

    let args = Args::parse();
    let cfg = Config::from_env_and_args(args.watch.clone());

    info!("sp-reconciler starting");
    info!("watch_dir={:?} main_file={} strategy={} llm_base={}", 
          cfg.watch_dir, cfg.main_data_file, cfg.strategy, cfg.llm_base_url);

    let main_path = cfg.watch_dir.join(&cfg.main_data_file);
    let authoritative_path = cfg.watch_dir.join("authoritative.json");

    let (tx, rx) = mpsc::channel();
    let mut watcher = RecommendedWatcher::new(
        move |res| { let _ = tx.send(res); },
        notify::Config::default(),
    )?;

    watcher.watch(&cfg.watch_dir, RecursiveMode::Recursive)?;

    info!("watching. Will merge on changes using '{}' strategy.", cfg.strategy);

    for res in rx {
        match res {
            Ok(event) => {
                let has_conflict = event.paths.iter().any(|p| p.to_string_lossy().contains(".sync-conflict"));
                let is_main = event.paths.iter().any(|p| p == &main_path);

                if has_conflict || is_main {
                    info!("change: {:?}", event);
                    if let Err(e) = handle_change(&cfg, &main_path, &authoritative_path).await {
                        error!("merge failed: {e}");
                    }
                }
            }
            Err(e) => warn!("watch err: {e}"),
        }
    }
    Ok(())
}

async fn handle_change(cfg: &Config, main_path: &Path, auth_path: &Path) -> anyhow::Result<()> {
    if !main_path.exists() {
        return Ok(());
    }

    let new_data: SpSnapshot = match fs::read_to_string(main_path) {
        Ok(s) => serde_json::from_str(&s)?,
        Err(_) => return Ok(()),
    };

    let auth_data: Option<SpSnapshot> = if auth_path.exists() {
        let s = fs::read_to_string(auth_path)?;
        Some(serde_json::from_str(&s)?)
    } else {
        None
    };

    let merged = if let Some(auth) = &auth_data {
        if cfg.strategy == "timestamp" {
            conflict::merge_snapshots(auth, &new_data)
        } else {
            // future: llm etc
            new_data.clone()
        }
    } else {
        new_data.clone()
    };

    // atomic write
    let tmp = auth_path.with_extension("tmp");
    fs::write(&tmp, serde_json::to_string_pretty(&merged)?)?;
    fs::rename(tmp, auth_path)?;

    info!("wrote authoritative snapshot (tasks: {})", 
          merged.data.task.as_ref().map(|t| t.ids.len()).unwrap_or(0));

    // also copy to main so devices see clean version (careful with loops - user can ignore or use separate)
    // for safety we only update authoritative for now

    Ok(())
}
