use std::path::Path;

use notify::{RecommendedWatcher, RecursiveMode, Watcher};
use tokio::sync::mpsc;

pub struct RolloutWatcher {
    _watcher: RecommendedWatcher,
}

pub fn start(root: &Path) -> Result<Option<(RolloutWatcher, mpsc::Receiver<()>)>, notify::Error> {
    if !root.is_dir() {
        return Ok(None);
    }
    let (sender, receiver) = mpsc::channel(1);
    let mut watcher = notify::recommended_watcher(move |_event| {
        let _ = sender.try_send(());
    })?;
    watcher.watch(root, RecursiveMode::Recursive)?;
    Ok(Some((RolloutWatcher { _watcher: watcher }, receiver)))
}
