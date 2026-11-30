// 样例：应被 chaptune.rust-process-spawn 命中
use std::process::Command;

pub fn open(target: &str) {
    let _ = Command::new(target).spawn();
}
