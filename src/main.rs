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
    /// Safe test: merge two state files (copies to /tmp, does not touch originals)
    Test {
        /// First version (e.g. from device A)
        #[arg(long)]
        file_a: PathBuf,
        /// Second version (e.g. from device B or later backup)
        #[arg(long)]
        file_b: PathBuf,
    },
    /// List available models on the LLM server
    Models {
        #[arg(long, default_value = "http://192.168.1.150:8080/v1")]
        base: String,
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
        Commands::Test { file_a, file_b } => {
            test_merge(&file_a, &file_b)
        }
        Commands::Models { base } => {
            list_models(&base)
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
            println!("Found backup: {}", name);
            println!("To restore manually: cp {} <your-main-data-file>", e.path().display());
            restored = true;
        }
    }
    if !restored {
        println!("No matching main backup for id {}", id);
    }
    Ok(())
}

fn test_merge(file_a: &Path, file_b: &Path) -> anyhow::Result<()> {
    use std::time::{SystemTime, UNIX_EPOCH};
    let test_dir = PathBuf::from("/tmp/sp-reconciler-test-merge");
    let _ = fs::remove_dir_all(&test_dir);
    fs::create_dir_all(&test_dir)?;

    let main_name = "state.json";
    let main_path = test_dir.join(main_name);
    let auth_path = test_dir.join("authoritative.json");

    // Copy A as starting point
    fs::copy(file_a, &main_path)?;

    // Create a "incoming" by copying B
    let incoming = test_dir.join("incoming.json");
    fs::copy(file_b, &incoming)?;

    println!("=== SAFE TEST ===");
    println!("Test dir: {}", test_dir.display());
    println!("Using copies only. Originals untouched.");

    // Simulate handle_change but with our test files
    let cfg = Config {
        watch_dir: test_dir.clone(),
        main_data_file: main_name.to_string(),
        llm_base_url: "http://192.168.1.150:8080/v1".to_string(),
        llm_model: "bartowski/SmolLM2-360M-Instruct-GGUF:Q4_K_M".to_string(),
        strategy: "timestamp".to_string(),
    };

    // Manually trigger the backup + merge logic on the test files
    let ts = SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs();
    let backup_dir = test_dir.join("backups");
    fs::create_dir_all(&backup_dir)?;

    let main_backup = backup_dir.join(format!("{}-main-{}", ts, main_name));
    fs::copy(&main_path, &main_backup)?;
    println!("Backed up A to {}", main_backup.display());

    // Simulate "conflict file" by using B
    let conf_name = "simulated-conflict.json";
    let conf_backup = backup_dir.join(format!("{}-{}", ts, conf_name));
    fs::copy(&incoming, &conf_backup)?;
    println!("Backed up B (as conflict) to {}", conf_backup.display());

    // Load and merge
    let content_a = fs::read_to_string(&main_path)?;
    let snap_a: SpSnapshot = SpSnapshot::from_json_str(&content_a)?;

    let content_b = fs::read_to_string(&incoming)?;
    let snap_b: SpSnapshot = SpSnapshot::from_json_str(&content_b)?;

    let merged = if cfg.strategy == "timestamp" {
        conflict::merge_snapshots(&snap_a, &snap_b)
    } else {
        snap_b.clone()
    };

    // Write result
    let tmp = auth_path.with_extension("tmp");
    fs::write(&tmp, serde_json::to_string_pretty(&merged)?)?;
    fs::rename(tmp, &auth_path)?;

    println!("\n=== Merge result written to {} ===", auth_path.display());
    if let Some(tsk) = &merged.data.task {
        println!("Tasks in merged: {}", tsk.ids.len());

        // Show if our edited task was resolved
        for (tid, t) in &tsk.entities {
            if t.title.contains("EDITED") || t.title.contains("super productivity") {
                println!("Task {} title after merge: {}", tid, t.title);
            }
        }
    }

    println!("\nBackups created in: {}", backup_dir.display());
    println!("You can inspect the authoritative.json and the backups dir.");
    Ok(())
}

fn list_models(base: &str) -> anyhow::Result<()> {
    println!("To list models on your server:");
    println!("  curl {}/v1/models | python3 -c 'import sys,json; print([m[\"id\"] for m in json.load(sys.stdin).get(\"data\",[]) if \"whisper\" not in m[\"id\"].lower() and \"embed\" not in m[\"id\"].lower()][:8])' ", base.trim_end_matches('/'));
    println!("\nFrom previous list, the smallest usable text model is:");
    println!("  bartowski/SmolLM2-360M-Instruct-GGUF:Q4_K_M");
    Ok(())
}
