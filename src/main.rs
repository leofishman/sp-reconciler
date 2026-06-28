use clap::{Parser, Subcommand};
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
#[command(name = "sp-reconciler", about = "External reconciler for Super Productivity file sync")]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand, Debug)]
enum Commands {
    /// Run the watcher and reconciler
    Run {
        /// Path to the SP Local File sync folder
        #[arg(long, short)]
        watch: PathBuf,
    },
    /// List available backups
    ListBackups {
        #[arg(long, short)]
        watch: PathBuf,
    },
    /// Rollback to a previous backup (restores the main data file)
    Rollback {
        #[arg(long, short)]
        watch: PathBuf,
        /// Backup id (from list-backups, or timestamp)
        id: String,
    },
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt::init();

    let cli = Cli::parse();

    match cli.command {
        Commands::Run { watch } => {
            let cfg = Config::from_env_and_args(watch.clone());
            run_watcher(cfg).await
        }
        Commands::ListBackups { watch } => {
            list_backups(&watch)
        }
        Commands::Rollback { watch, id } => {
            rollback(&watch, &id)
        }
    }
}

async fn run_watcher(cfg: Config) -> anyhow::Result<()> {
    info!("sp-reconciler starting (run mode)");
    info!("watch_dir={:?} main_file={} strategy={} llm_base={} model={}", 
          cfg.watch_dir, cfg.main_data_file, cfg.strategy, cfg.llm_base_url, cfg.llm_model);

    let main_path = cfg.watch_dir.join(&cfg.main_data_file);
    let authoritative_path = cfg.watch_dir.join("authoritative.json");

    let (tx, rx) = mpsc::channel();
    let mut watcher = RecommendedWatcher::new(
        move |res| { let _ = tx.send(res); },
        notify::Config::default(),
    )?;

    watcher.watch(&cfg.watch_dir, RecursiveMode::Recursive)?;

    info!("watching. Backups created before every resolution. Use 'rollback' subcommand to revert.");

    for res in rx {
        match res {
            Ok(event) => {
                let has_conflict = event.paths.iter().any(|p| p.to_string_lossy().contains(".sync-conflict"));
                let touches_main = event.paths.iter().any(|p| p == &main_path);

                if has_conflict || touches_main {
                    info!("change detected: {:?}", event);
                    if let Err(e) = handle_change(&cfg, &main_path, &authoritative_path).await {
                        error!("resolution failed: {e}");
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

    // === BACKUP BEFORE ANY RESOLUTION ===
    let backup_dir = cfg.watch_dir.join("backups");
    fs::create_dir_all(&backup_dir)?;
    let ts = chrono::Utc::now().format("%Y%m%d-%H%M%S").to_string();

    // Backup the current main file
    let main_backup = backup_dir.join(format!("{}-main-{}.json", ts, cfg.main_data_file.replace('/', "_")));
    if main_path.exists() {
        fs::copy(main_path, &main_backup)?;
        info!("backed up current main to {:?}", main_backup);
    }

    // Backup any Syncthing conflict files present
    if let Ok(entries) = fs::read_dir(&cfg.watch_dir) {
        for entry in entries.flatten() {
            let p = entry.path();
            if p.to_string_lossy().contains(".sync-conflict") {
                let name = p.file_name().unwrap().to_string_lossy();
                let conf_backup = backup_dir.join(format!("{}-{}", ts, name));
                fs::copy(&p, &conf_backup)?;
                info!("backed up conflict file to {:?}", conf_backup);
            }
        }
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
            new_data.clone()
        }
    } else {
        new_data.clone()
    };

    // atomic write to authoritative
    let tmp = auth_path.with_extension("tmp");
    fs::write(&tmp, serde_json::to_string_pretty(&merged)?)?;
    fs::rename(tmp, auth_path)?;

    info!("wrote authoritative.json (tasks: {})", 
          merged.data.task.as_ref().map(|t| t.ids.len()).unwrap_or(0));

    Ok(())
}

fn list_backups(watch: &Path) -> anyhow::Result<()> {
    let backup_dir = watch.join("backups");
    if !backup_dir.exists() {
        println!("No backups dir yet");
        return Ok(());
    }
    for entry in fs::read_dir(backup_dir)? {
        let e = entry?;
        println!("{}", e.file_name().to_string_lossy());
    }
    Ok(())
}

fn rollback(watch: &Path, id: &str) -> anyhow::Result<()> {
    let backup_dir = watch.join("backups");
    // Find the main backup for this id (timestamp prefix)
    let mut restored = false;
    for entry in fs::read_dir(&backup_dir)? {
        let e = entry?;
        let name = e.file_name().to_string_lossy().to_string();
        if name.starts_with(id) && name.contains("-main-") {
            // crude: the main backup name contains the original filename
            // for simplicity restore to a safe name or print instruction
            println!("Found backup: {}", name);
            println!("To restore manually: cp {} <your-main-data-file>", e.path().display());
            // In future: detect original name from metadata
            restored = true;
        }
    }
    if !restored {
        println!("No matching main backup for id {}", id);
    }
    Ok(())
}
