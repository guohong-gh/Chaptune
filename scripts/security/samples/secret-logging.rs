// 样例：应被 chaptune.rust-secret-logging 命中
pub fn log_cookie(cookie: &str) {
    tracing::info!("cookie={}", cookie);
}
