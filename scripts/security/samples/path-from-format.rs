// 样例：应被 chaptune.rust-path-from-format 命中
use std::path::PathBuf;

pub fn cache_file(id: &str) -> PathBuf {
    PathBuf::from(format!("cache/{id}.bin"))
}
