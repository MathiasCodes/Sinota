pub const REPOSITORY_BLOB_BASE_URL: &str = "https://github.com/MathiasCodes/Sinota/blob/main";

pub fn repository_file_url(path: &str) -> String {
    format!("{REPOSITORY_BLOB_BASE_URL}/{path}")
}
