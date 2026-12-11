use std::fs::OpenOptions;
use std::io::Write;
use std::sync::mpsc::{self, Sender};
use std::thread::{self, JoinHandle};

pub(crate) struct KeyDebugWriter {
    sender: Sender<String>,
    handle: Option<JoinHandle<()>>,
}

impl KeyDebugWriter {
    pub(crate) fn new(path: String) -> Self {
        let (sender, receiver) = mpsc::channel::<String>();
        let handle = thread::spawn(move || {
            if let Ok(mut file) = OpenOptions::new().create(true).append(true).open(path) {
                while let Ok(line) = receiver.recv() {
                    let _ = file.write_all(line.as_bytes());
                }
                let _ = file.flush();
            }
        });

        Self {
            sender,
            handle: Some(handle),
        }
    }

    pub(crate) fn enqueue(&self, line: String) {
        let _ = self.sender.send(line);
    }

    pub(crate) fn shutdown(mut self) {
        drop(self.sender);
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn key_debug_writer_persists_enqueued_lines() {
        let temp_dir = tempfile::tempdir().expect("tempdir");
        let log_path = temp_dir.path().join("key-debug.log");
        let writer = KeyDebugWriter::new(log_path.to_string_lossy().to_string());

        writer.enqueue("line-1\n".to_string());
        writer.enqueue("line-2\n".to_string());
        writer.shutdown();

        let written = std::fs::read_to_string(log_path).expect("log file must exist");
        assert_eq!(written, "line-1\nline-2\n");
    }
}
