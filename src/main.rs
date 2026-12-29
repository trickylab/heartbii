mod app;
mod config;
mod hold;
mod icon;
mod lid;
mod policy;
mod probe;
mod types;

use std::fs::File;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    match args.as_slice() {
        [] => {
            // Two apps would fight over the one lid flag. The lock lasts while `lock` stays open.
            let lock = lock_file();
            if lock.as_ref().is_ok_and(already_running) {
                eprintln!("heartbii: already running");
                std::process::exit(1);
            }
            // A crashed earlier run may have left the lid flag set.
            let _ = lid::release();
            let (cfg, err) = config::load();
            app::run(cfg, err)
        }
        ["status"] => status(),
        ["lid", "hold"] => lid::hold(),
        ["lid", "off"] => {
            // Clearing the flag under a running app would sleep a closed Mac at once.
            if lock_file().as_ref().is_ok_and(already_running) {
                println!("heartbii is running: untick \"Stay awake with lid closed\" in its menu.");
            } else if lid::external_display() {
                println!(
                    "External display connected: macOS keeps the lid flag itself. Nothing changed."
                );
            } else if let Err(e) = lid::set(false) {
                eprintln!("heartbii: {e}");
                std::process::exit(1);
            }
        }
        _ => {
            eprintln!("usage: heartbii [status | lid hold | lid off]");
            std::process::exit(2);
        }
    }
}

fn status() {
    let (cfg, err) = config::load();
    if let Some(e) = err {
        println!("config error: {e}");
    }
    // The app skips agents that cannot change its decision; this report looks at all of them.
    let mut all = cfg.clone();
    all.mode = types::Mode::Agents;
    all.agent.iter_mut().for_each(|agent| agent.enabled = true);
    let snap = probe::Prober::new().snapshot(&all);
    for (agent, state) in cfg.agent.iter().zip(&snap.agents) {
        println!(
            "{:<12} {:<3} idle={:?} why={} {}",
            agent.name,
            if agent.enabled { "on" } else { "off" },
            state.idle_secs,
            state.why,
            state.detail
        );
    }
    println!("battery={:?} thermal={:?}", snap.battery, snap.thermal);
    println!("{}", policy::decide(&cfg, &snap).status);
}

/// The file that marks the one running app.
fn lock_file() -> std::io::Result<File> {
    let home = std::env::var_os("HOME").ok_or(std::io::ErrorKind::NotFound)?;
    // Not in Library/Caches: the file was deleted there while held, and then it locks nothing.
    lock_file_in(&std::path::Path::new(&home).join("Library/Application Support/heartbii"))
}

fn lock_file_in(dir: &std::path::Path) -> std::io::Result<File> {
    std::fs::create_dir_all(dir)?;
    File::options()
        .write(true)
        .create(true)
        .truncate(false)
        .open(dir.join("heartbii.lock"))
}

/// Takes the lock on `file`. True when another process holds it already.
fn already_running(file: &File) -> bool {
    matches!(file.try_lock(), Err(std::fs::TryLockError::WouldBlock))
}

#[cfg(test)]
mod tests {
    use super::{already_running, lock_file_in};

    #[test]
    fn second_holder_of_the_lock_is_told_one_runs_already() {
        let root = std::env::temp_dir().join(format!("heartbii-lock-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        // The folder does not exist yet, as on a first start.
        let dir = root.join("heartbii");
        let (first, second) = (lock_file_in(&dir).unwrap(), lock_file_in(&dir).unwrap());
        assert!(!already_running(&first));
        assert!(already_running(&second));
        drop(first);
        assert!(!already_running(&second));
        let _ = std::fs::remove_dir_all(&root);
    }
}
