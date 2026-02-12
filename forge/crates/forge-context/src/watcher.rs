use std::path::PathBuf;
use tokio::sync::broadcast;
use tracing::info;

#[derive(Debug, Clone)]
pub struct ContextChanged {
    pub path: PathBuf,
}

pub struct ContextWatcher {
    tx: broadcast::Sender<ContextChanged>,
}

impl ContextWatcher {
    pub fn new(capacity: usize) -> (Self, broadcast::Receiver<ContextChanged>) {
        let (tx, rx) = broadcast::channel(capacity);
        (Self { tx }, rx)
    }

    pub fn subscribe(&self) -> broadcast::Receiver<ContextChanged> {
        self.tx.subscribe()
    }

    pub async fn watch(&self, path: PathBuf, debounce_ms: u64) -> Result<(), std::io::Error> {
        use notify::Watcher;
        let tx = self.tx.clone();
        let path_clone = path.clone();

        // Run blocking watcher in a dedicated thread
        tokio::task::spawn_blocking(move || {
            let (ntx, nrx) = std::sync::mpsc::channel();
            let mut watcher = notify::recommended_watcher(move |res: Result<notify::Event, notify::Error>| {
                if let Ok(event) = res {
                    if event.kind.is_modify() {
                        let _ = ntx.send(());
                    }
                }
            }).expect("Failed to create watcher");

            watcher.watch(&path_clone, notify::RecursiveMode::NonRecursive)
                .expect("Failed to watch path");

            info!(?path_clone, "Context watcher started");

            loop {
                if nrx.recv().is_ok() {
                    // Simple debounce: drain any pending events
                    std::thread::sleep(std::time::Duration::from_millis(debounce_ms));
                    while nrx.try_recv().is_ok() {}

                    let _ = tx.send(ContextChanged { path: path_clone.clone() });
                }
            }
        });

        Ok(())
    }
}
