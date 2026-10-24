use std::env;

fn entry() -> keyring::Entry {
    keyring::Entry::new("com.chaptune.probe", "sessdata-sentinel").expect("entry")
}

fn main() {
    let mode = env::args().nth(1).unwrap_or_else(|| "roundtrip".to_string());
    match mode.as_str() {
        "write" => {
            entry().set_password("SENTINEL_V1_NOT_A_SECRET").expect("set");
            println!("write_ok");
        }
        "read" => match entry().get_password() {
            Ok(got) => println!("read_ok prefix={}", &got[..got.len().min(12)]),
            Err(err) => println!("read_error={err}"),
        },
        "update" => {
            entry().set_password("SENTINEL_V2_NOT_A_SECRET").expect("update");
            println!("update_ok");
        }
        "delete" => match entry().delete_credential() {
            Ok(()) => println!("delete_ok"),
            Err(err) => println!("delete_error={err}"),
        },
        "roundtrip" => {
            let e = entry();
            e.set_password("SENTINEL_NOT_A_SECRET_20261022").expect("set_password");
            let got = e.get_password().expect("get_password");
            assert_eq!(got, "SENTINEL_NOT_A_SECRET_20261022");
            println!("write_read_ok target=com.chaptune.probe/sessdata-sentinel");
            e.delete_credential().expect("delete_credential");
            match e.get_password() {
                Ok(_) => println!("delete_failed"),
                Err(err) => println!("deleted_read_error={err}"),
            }
        }
        other => {
            eprintln!("unknown mode: {other}");
            std::process::exit(2);
        }
    }
}
