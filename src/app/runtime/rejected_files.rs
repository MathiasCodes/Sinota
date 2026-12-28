//! Files rejected because their page name or an alias is taken, so that each is
//! reported once (`spec/96-file-reload.md` §4.1).

use std::collections::HashMap;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use crate::core::document::PageKey;
use crate::core::persistence::file_signature_from_path;

/// What was said about a rejected file.
#[derive(PartialEq, Eq)]
struct Rejection {
    page_key: PageKey,
    /// Size and content hash, if the file could be read.
    content: Option<(u64, u64)>,
    cause: String,
}

/// The reported rejections, by file.
#[derive(Default)]
pub(crate) struct RejectedFiles(HashMap<PathBuf, Rejection>);

impl RejectedFiles {
    /// Remember the rejection. Returns whether there is something new to say.
    pub(crate) fn note(&mut self, path: &Path, page_key: &PageKey, cause: &str) -> bool {
        let rejection = Rejection {
            page_key: page_key.clone(),
            content: file_signature_from_path(path)
                .map(|file| (file.size_bytes, file.content_hash)),
            cause: cause.to_string(),
        };
        if self.0.get(path) == Some(&rejection) {
            return false;
        }
        self.0.insert(path.to_path_buf(), rejection);
        true
    }

    /// The file has been loaded.
    pub(crate) fn forget(&mut self, path: &Path) {
        self.0.remove(path);
    }

    /// A file of this page name was deleted. It may have been created again
    /// already, and the event does not say which file it was.
    pub(crate) fn forget_page(&mut self, page_key: &PageKey) {
        self.0
            .retain(|_, rejection| rejection.page_key != *page_key);
    }

    /// Forget the files which are gone, also those no event names.
    pub(crate) fn forget_gone(&mut self) {
        self.0.retain(|path, _| {
            !matches!(
                std::fs::metadata(path),
                Err(error) if matches!(
                    error.kind(),
                    ErrorKind::NotFound | ErrorKind::NotADirectory
                )
            )
        });
    }

    pub(crate) fn clear(&mut self) {
        self.0.clear();
    }

    #[cfg(test)]
    pub(crate) fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}
