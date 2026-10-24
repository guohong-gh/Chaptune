use std::env;

const SERVICE: &str = "com.chaptune.probe";
const USER: &str = "bili-test-sessdata";
const UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 Chrome/124 Safari/537.36";
const BVID: &str = "BV1Xdnc6jEbL";
const CID: &str = "42895607731";

fn entry() -> keyring::Entry {
    keyring::Entry::new(SERVICE, USER).expect("entry")
}

fn sessdata() -> String {
    entry().get_password().unwrap_or_else(|e| {
        eprintln!("no test SESSDATA in Windows Credential Manager: {e}");
        eprintln!("run: auth-probe.exe write");
        std::process::exit(2);
    })
}

fn main() {
    let mode = env::args().nth(1).unwrap_or_else(|| "status".to_string());
    match mode.as_str() {
        "write" => {
            let value = rpassword::prompt_password("SESSDATA (input hidden): ").expect("read");
            let value = value.trim().to_string();
            if value.is_empty() {
                eprintln!("empty SESSDATA; not stored");
                std::process::exit(2);
            }
            entry().set_password(&value).expect("store");
            println!("stored test SESSDATA in Windows Credential Manager (value not printed)");
        }
        "status" => match entry().get_password() {
            Ok(_) => println!("present"),
            Err(_) => println!("absent"),
        },
        "delete" => match entry().delete_credential() {
            Ok(()) => println!("deleted"),
            Err(e) => println!("delete_error={e}"),
        },
        "probe" => {
            let cookie = format!("SESSDATA={}", sessdata());
            let agent = ureq::AgentBuilder::new()
                .user_agent(UA)
                .build();
            let get = |url: &str| {
                agent
                    .get(url)
                    .set("Referer", "https://www.bilibili.com/")
                    .set("Cookie", &cookie)
                    .call()
            };

            let nav = get("https://api.bilibili.com/x/web-interface/nav")
                .ok()
                .and_then(|r| r.into_json::<serde_json::Value>().ok())
                .unwrap_or_else(|| serde_json::json!({"error": "request_or_json_failed"}));
            let view = get(&format!(
                "https://api.bilibili.com/x/web-interface/view?bvid={BVID}"
            ))
            .ok()
            .and_then(|r| r.into_json::<serde_json::Value>().ok())
            .unwrap_or_else(|| serde_json::json!({"error": "request_or_json_failed"}));
            let player = get(&format!(
                "https://api.bilibili.com/x/player/v2?bvid={BVID}&cid={CID}"
            ))
            .ok()
            .and_then(|r| r.into_json::<serde_json::Value>().ok())
            .unwrap_or_else(|| serde_json::json!({"error": "request_or_json_failed"}));
            let playurl = get(&format!(
                "https://api.bilibili.com/x/player/playurl?bvid={BVID}&cid={CID}&fnval=16&fnver=0&fourk=1"
            ))
            .ok()
            .and_then(|r| r.into_json::<serde_json::Value>().ok())
            .unwrap_or_else(|| serde_json::json!({"error": "request_or_json_failed"}));

            let view_points = player
                .pointer("/data/view_points")
                .and_then(|v| v.as_array())
                .map(|a| a.len());
            let audio_tracks = playurl
                .pointer("/data/dash/audio")
                .and_then(|v| v.as_array())
                .map(|a| a.len());

            let out = serde_json::json!({
                "nav": {
                    "code": nav.get("code"),
                    "isLogin": nav.pointer("/data/isLogin"),
                    "message": nav.get("message")
                },
                "view": {
                    "code": view.get("code"),
                    "titlePresent": view.pointer("/data/title").is_some(),
                    "pages": view.pointer("/data/pages").and_then(|v| v.as_array()).map(|a| a.len())
                },
                "player": {
                    "code": player.get("code"),
                    "viewPoints": view_points
                },
                "playurl": {
                    "code": playurl.get("code"),
                    "audioTracks": audio_tracks
                },
                "sessdataLeakedInOutput": false
            });
            println!("{}", serde_json::to_string_pretty(&out).unwrap());
        }
        other => {
            eprintln!("usage: auth-probe.exe [write|status|probe|delete] (got {other})");
            std::process::exit(2);
        }
    }
}
