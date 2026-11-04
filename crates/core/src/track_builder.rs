use crate::error::{AppError, ErrorCode};
use crate::ids::{track_id, video_id};
use crate::model::{
    ResolutionWarning, Track, TrackStrategy, Video, WarningCode, CHAPTER_END_TOLERANCE_MS,
};

#[derive(Clone, Debug)]
pub struct ChapterSpan {
    pub start_ms: i64,
    pub end_ms: i64,
    pub title: String,
}

#[derive(Clone, Debug)]
pub struct PlaybackUnit {
    pub page_no: u32,
    pub cid: i64,
    pub duration_ms: i64,
    pub title: String,
    pub chapters: Option<Vec<ChapterSpan>>,
}

#[derive(Clone, Debug)]
pub struct TrackBuildInput {
    pub source: String,
    pub source_video_id: String,
    pub video_title: String,
    pub video_duration_ms: i64,
    pub units: Vec<PlaybackUnit>,
}

struct UnitPlan {
    unit: PlaybackUnit,
    title: String,
    chapters: Option<Vec<ChapterSpan>>,
}

pub fn build_tracks(
    input: TrackBuildInput,
) -> Result<(Video, Vec<Track>, Vec<ResolutionWarning>), AppError> {
    if input.source.is_empty()
        || input.source_video_id.is_empty()
        || input.video_title.trim().is_empty()
        || input.video_duration_ms <= 0
        || input.units.is_empty()
    {
        return Err(AppError::new(ErrorCode::ApiChanged));
    }

    let mut warnings = Vec::new();
    let mut plans = Vec::with_capacity(input.units.len());

    for mut unit in input.units {
        if unit.cid <= 0 || unit.duration_ms <= 0 {
            return Err(AppError::new(ErrorCode::ApiChanged));
        }
        let mut title = unit.title.trim().to_string();
        if title.is_empty() {
            title = format!("P{}", unit.page_no);
            warnings.push(ResolutionWarning {
                code: WarningCode::PageTitleMissing,
                page_no: Some(unit.page_no),
            });
        }
        unit.title = title.clone();

        let chapters = match unit.chapters.take() {
            None => None,
            Some(raw) => match validate_chapters(raw, unit.duration_ms) {
                Some(valid) => Some(valid),
                None => {
                    warnings.push(ResolutionWarning {
                        code: WarningCode::ChaptersInvalidFallback,
                        page_no: Some(unit.page_no),
                    });
                    None
                }
            },
        };

        plans.push(UnitPlan {
            unit,
            title,
            chapters,
        });
    }

    let any_chapters = plans.iter().any(|plan| plan.chapters.is_some());
    let multi_page = plans.len() > 1;
    let video_id = video_id(&input.source, &input.source_video_id);
    let video_title = input.video_title.clone();
    let mut tracks = Vec::new();

    for plan in plans {
        let unit = &plan.unit;
        if let Some(chapters) = &plan.chapters {
            for chapter in chapters {
                let id = track_id(
                    &input.source,
                    &input.source_video_id,
                    unit.cid,
                    TrackStrategy::Chapter.as_str(),
                    chapter.start_ms,
                    chapter.end_ms,
                );
                tracks.push(Track {
                    id,
                    video_id: video_id.clone(),
                    source_video_id: input.source_video_id.clone(),
                    page_no: unit.page_no,
                    cid: unit.cid,
                    title: chapter.title.trim().to_string(),
                    custom_title: None,
                    start_ms: chapter.start_ms,
                    end_ms: chapter.end_ms,
                    order_index: tracks.len() as u32,
                    strategy: TrackStrategy::Chapter,
                });
            }
        } else {
            let strategy = if multi_page && any_chapters {
                TrackStrategy::Single
            } else if multi_page {
                TrackStrategy::Page
            } else {
                TrackStrategy::Single
            };
            let (title, end_ms) = if multi_page {
                (plan.title.clone(), unit.duration_ms)
            } else {
                (video_title.clone(), input.video_duration_ms)
            };
            let id = track_id(
                &input.source,
                &input.source_video_id,
                unit.cid,
                strategy.as_str(),
                0,
                end_ms,
            );
            tracks.push(Track {
                id,
                video_id: video_id.clone(),
                source_video_id: input.source_video_id.clone(),
                page_no: unit.page_no,
                cid: unit.cid,
                title,
                custom_title: None,
                start_ms: 0,
                end_ms,
                order_index: tracks.len() as u32,
                strategy,
            });
        }
    }

    let video = Video {
        id: video_id,
        source: input.source,
        source_video_id: input.source_video_id,
        title: input.video_title,
        duration_ms: input.video_duration_ms,
        page_count: tracks.iter().map(|track| track.page_no).max().unwrap_or(0),
        fetched_at_ms: now_ms(),
    };

    Ok((video, tracks, warnings))
}

fn validate_chapters(raw: Vec<ChapterSpan>, page_duration_ms: i64) -> Option<Vec<ChapterSpan>> {
    let mut valid: Vec<ChapterSpan> = raw
        .into_iter()
        .filter_map(|chapter| {
            let title = chapter.title.trim();
            if title.is_empty() || chapter.start_ms < 0 || chapter.end_ms <= chapter.start_ms {
                return None;
            }
            if chapter.start_ms >= page_duration_ms {
                return None;
            }
            if chapter.end_ms > page_duration_ms + CHAPTER_END_TOLERANCE_MS {
                return None;
            }
            let end_ms = chapter.end_ms.min(page_duration_ms);
            if end_ms <= chapter.start_ms {
                return None;
            }
            Some(ChapterSpan {
                start_ms: chapter.start_ms,
                end_ms,
                title: title.to_string(),
            })
        })
        .collect();

    valid.sort_by_key(|chapter| (chapter.start_ms, chapter.end_ms));
    if valid.len() < 2 {
        return None;
    }
    for pair in valid.windows(2) {
        if pair[1].start_ms < pair[0].end_ms {
            return None;
        }
    }
    Some(valid)
}

pub fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

#[cfg(test)]
mod tests;
