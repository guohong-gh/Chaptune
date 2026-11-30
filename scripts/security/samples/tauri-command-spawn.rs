// 样例：应被 chaptune.rust-tauri-command-spawn 命中
#[tauri::command]
fn run_shell(command: String) {
    let _ = std::process::Command::new(command).spawn();
}

fn main() {}
