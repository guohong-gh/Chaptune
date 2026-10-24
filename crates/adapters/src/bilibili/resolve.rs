use chaptune_core::{
    track_builder::{build_tracks, ChapterSpan, PlaybackUnit, TrackBuildInput},
    AppError, ErrorCode, ResolutionWarning, ResolvedVideo, Track, WarningCode,
};
use futures_util::stream::{self, StreamExt};
use http::header::{HeaderMap, HeaderValue, REFERER, USER_AGENT};

use super::api::BilibiliApi;
use super::url::parse_bvid;
use super::AudioStreamDescriptor;

const UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 \
    (KHTML, like Gecko) Chrome/124.0.0.0 Safari/537.36 Chaptune/0.1.0";

type ChapterProbe = (usize, Result<Option<Vec<ChapterSpan>>, AppError>);

pub async fn resolve_video(api: &BilibiliApi, input: &str) -> Result<ResolvedVideo, AppError> {
    let bvid = parse_bvid(input)?;
    let view = api
        .get_json("/x/web-interface/view", &[("bvid", bvid.clone())])
        .await?;
    let data = &view;
    let title = data
        .get("title")
        .and_then(|value| value.as_str())
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .ok_or_else(|| AppError::new(ErrorCode::ApiChanged))?
        .to_string();
    let duration_ms = number_to_ms(data.get("duration"))
        .filter(|value| *value > 0)
        .ok_or_else(|| AppError::new(ErrorCode::ApiChanged))?;
    let pages = data
        .get("pages")
        .and_then(|value| value.as_array())
        .filter(|pages| !pages.is_empty())
        .ok_or_else(|| AppError::new(ErrorCode::ApiChanged))?;

    let mut units = Vec::with_capacity(pages.len());
    for (index, page) in pages.iter().enumerate() {
        let page_no = page
            .get("page")
            .and_then(|value| value.as_u64())
            .map(|value| value as u32)
            .unwrap_or(index as u32 + 1);
        let cid = page
            .get("cid")
            .and_then(|value| value.as_i64())
            .filter(|value| *value > 0)
            .ok_or_else(|| AppError::new(ErrorCode::ApiChanged))?;
        let page_duration_ms = number_to_ms(page.get("duration"))
            .filter(|value| *value > 0)
            .ok_or_else(|| AppError::new(ErrorCode::ApiChanged))?;
        let page_title = page
            .get("part")
            .and_then(|value| value.as_str())
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(str::to_string)
            .unwrap_or_else(|| format!("P{page_no}"));
        units.push(PlaybackUnit {
            page_no,
            cid,
            duration_ms: page_duration_ms,
            title: page_title,
            chapters: None,
        });
    }
    let page_count = units.len() as u32;

    let probe_units = units.clone();
    let probe_results: Vec<ChapterProbe> =
        stream::iter(probe_units.into_iter().enumerate().map(|(index, unit)| {
            let bvid = bvid.clone();
            let cid = unit.cid;
            async move {
                let result = probe_chapters(api, &bvid, cid).await;
                (index, result)
            }
        }))
        .buffer_unordered(2)
        .collect()
        .await;

    let mut warnings: Vec<ResolutionWarning> = Vec::new();
    for (index, result) in probe_results {
        match result {
            Ok(chapters) => units[index].chapters = chapters,
            Err(_) => {
                units[index].chapters = None;
                warnings.push(ResolutionWarning {
                    code: WarningCode::ChapterProbeFailed,
                    page_no: Some(units[index].page_no),
                });
            }
        }
    }

    let (mut video, tracks, mut build_warnings) = build_tracks(TrackBuildInput {
        source: "bilibili".to_string(),
        source_video_id: bvid,
        video_title: title,
        video_duration_ms: duration_ms,
        units,
    })?;
    video.page_count = page_count;
    warnings.append(&mut build_warnings);
    Ok(ResolvedVideo {
        video,
        tracks,
        warnings,
    })
}

async fn probe_chapters(
    api: &BilibiliApi,
    bvid: &str,
    cid: i64,
) -> Result<Option<Vec<ChapterSpan>>, AppError> {
    let value = api
        .get_json(
            "/x/player/v2",
            &[("bvid", bvid.to_string()), ("cid", cid.to_string())],
        )
        .await?;
    Ok(extract_chapters(&value))
}

fn extract_chapters(value: &serde_json::Value) -> Option<Vec<ChapterSpan>> {
    let points = value
        .get("view_points")
        .and_then(|value| value.as_array())?;
    let mut chapters = Vec::new();
    for point in points {
        if point.get("type").and_then(|value| value.as_i64()) != Some(2) {
            continue;
        }
        let Some(start_ms) = number_to_ms(point.get("from")) else {
            continue;
        };
        let Some(end_ms) = number_to_ms(point.get("to")) else {
            continue;
        };
        let title = point
            .get("content")
            .and_then(|value| value.as_str())
            .unwrap_or("")
            .trim()
            .to_string();
        chapters.push(ChapterSpan {
            start_ms,
            end_ms,
            title,
        });
    }
    if chapters.is_empty() {
        None
    } else {
        Some(chapters)
    }
}

pub async fn resolve_audio_stream(
    api: &BilibiliApi,
    track: &Track,
) -> Result<AudioStreamDescriptor, AppError> {
    let value = api
        .get_json(
            "/x/player/playurl",
            &[
                ("bvid", track.source_video_id.clone()),
                ("cid", track.cid.to_string()),
                ("fnval", "16".to_string()),
                ("fnver", "0".to_string()),
            ],
        )
        .await?;
    let upstream_url = select_audio_url(&value)?;
    let mut headers = HeaderMap::new();
    headers.insert(
        REFERER,
        HeaderValue::from_static("https://www.bilibili.com/"),
    );
    headers.insert(USER_AGENT, HeaderValue::from_static(UA));
    Ok(AudioStreamDescriptor {
        upstream_url,
        headers,
        mime_type: "audio/mp4".to_string(),
        expires_at_ms: None,
    })
}

fn select_audio_url(value: &serde_json::Value) -> Result<url::Url, AppError> {
    let audio_items = value
        .get("dash")
        .and_then(|dash| dash.get("audio"))
        .and_then(|value| value.as_array())
        .ok_or_else(|| AppError::new(ErrorCode::NoAudioTrack))?;

    let mut had_audio_candidate = false;
    let mut candidates: Vec<(i64, url::Url)> = Vec::new();
    for item in audio_items {
        let codecs = item
            .get("codecs")
            .and_then(|value| value.as_str())
            .unwrap_or("");
        let mime = item
            .get("mimeType")
            .or_else(|| item.get("mime_type"))
            .and_then(|value| value.as_str())
            .unwrap_or("");
        if !codecs.to_ascii_lowercase().starts_with("mp4a")
            || (!mime.is_empty() && mime != "audio/mp4")
        {
            continue;
        }
        had_audio_candidate = true;
        let Some(url) = item
            .get("baseUrl")
            .or_else(|| item.get("base_url"))
            .and_then(|value| value.as_str())
        else {
            continue;
        };
        let Ok(upstream_url) = url::Url::parse(url) else {
            continue;
        };
        if upstream_url.scheme() != "https"
            || upstream_url.host_str().is_none()
            || !upstream_url.username().is_empty()
            || upstream_url.password().is_some()
            || upstream_url.fragment().is_some()
        {
            continue;
        }
        let bandwidth = item
            .get("bandwidth")
            .and_then(|value| value.as_i64())
            .unwrap_or(0);
        candidates.push((bandwidth, upstream_url));
    }
    candidates.sort_by_key(|(bandwidth, _)| std::cmp::Reverse(*bandwidth));
    candidates
        .into_iter()
        .next()
        .map(|(_, url)| url)
        .ok_or_else(|| {
            AppError::new(if had_audio_candidate {
                ErrorCode::ApiChanged
            } else {
                ErrorCode::NoAudioTrack
            })
        })
}

fn number_to_ms(value: Option<&serde_json::Value>) -> Option<i64> {
    let value = value?;
    if let Some(number) = value.as_i64() {
        return Some(number.saturating_mul(1000));
    }
    value
        .as_f64()
        .map(|number| (number * 1000.0).round() as i64)
}

#[cfg(test)]
mod tests;
