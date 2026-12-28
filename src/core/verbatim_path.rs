//! Windows returns canonical paths with a verbatim prefix, which typed paths
//! do not have.

/// `path` without the prefix `\\?\` or `\\?\UNC\`.
pub(crate) fn strip_verbatim_prefix(path: &str) -> String {
    path.strip_prefix(r"\\?\UNC\")
        .map(|rest| format!(r"\\{}", rest))
        .or_else(|| path.strip_prefix(r"\\?\").map(str::to_string))
        .unwrap_or_else(|| path.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn verbatim_prefixes_are_removed() {
        assert_eq!(strip_verbatim_prefix(r"\\?\E:\notes"), r"E:\notes");
        assert_eq!(
            strip_verbatim_prefix(r"\\?\UNC\server\share\notes"),
            r"\\server\share\notes"
        );
        assert_eq!(strip_verbatim_prefix(r"E:\notes"), r"E:\notes");
        assert_eq!(strip_verbatim_prefix(r"\\server\share"), r"\\server\share");
    }
}
