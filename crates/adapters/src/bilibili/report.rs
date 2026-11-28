//! 把软件内的播放进度回写到 B 站历史，让网页端和客户端共用一份进度。
//!
//! 接口见 <https://sessionhu.github.io/bilibili-API-collect/docs/video/report.html>：
//! `POST /x/v2/history/report`，表单参数 `aid`、`cid`、`progress`（秒）、
//! `csrf`（取自 Cookie 的 `bili_jct`）。接口不认 bvid，所以这里先用
//! `/x/web-interface/view` 把 bvid 换成 aid；同一个视频只换一次，由服务层缓存。

use chaptune_core::{AppError, ErrorCode};

use super::api::BilibiliApi;

/// 上报某个分 P 的观看进度（秒）。失败时返回稳定错误码，由服务层决定是否静默。
pub async fn report_history_progress(
    api: &BilibiliApi,
    aid: i64,
    cid: i64,
    progress_secs: i64,
) -> Result<(), AppError> {
    if aid <= 0 || cid <= 0 {
        return Err(AppError::new(ErrorCode::InvalidInput));
    }
    let csrf = api
        .cookie_value("bili_jct")?
        .ok_or_else(|| AppError::new(ErrorCode::AuthRequired))?;
    api.post_form(
        "/x/v2/history/report",
        &[
            ("aid", aid.to_string()),
            ("cid", cid.to_string()),
            ("progress", progress_secs.max(0).to_string()),
            ("csrf", csrf),
        ],
    )
    .await?;
    Ok(())
}

/// bvid → aid。视频详情接口本来就在解析阶段调用过，这里按视频再取一次。
pub async fn video_aid(api: &BilibiliApi, bvid: &str) -> Result<i64, AppError> {
    if !bvid.starts_with("BV")
        || !(9..=16).contains(&bvid.len())
        || !bvid.chars().all(|ch| ch.is_ascii_alphanumeric())
    {
        return Err(AppError::new(ErrorCode::InvalidInput));
    }
    let data = api
        .get_json("/x/web-interface/view", &[("bvid", bvid.to_string())])
        .await?;
    data.get("aid")
        .and_then(|value| value.as_i64())
        .filter(|aid| *aid > 0)
        .ok_or_else(|| AppError::new(ErrorCode::ApiChanged))
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use chaptune_core::{AppError, CookieProvider, SecretCookie};

    use super::*;

    struct Cookie(Option<&'static str>);

    impl CookieProvider for Cookie {
        fn cookie(&self) -> Result<Option<SecretCookie>, AppError> {
            Ok(self.0.map(|value| SecretCookie::new(value.to_string())))
        }
    }

    #[tokio::test]
    async fn video_aid_rejects_input_that_is_not_a_bvid() {
        let api = BilibiliApi::for_test("http://127.0.0.1:9", Arc::new(Cookie(None)));
        for input in [
            "av170001",
            "BV",
            "https://www.bilibili.com/video/BV1Xdnc6jEbL",
        ] {
            assert_eq!(
                video_aid(&api, input).await.unwrap_err().code,
                ErrorCode::InvalidInput
            );
        }
    }
}
