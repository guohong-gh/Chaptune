use super::*;

fn chapter(start_ms: i64, end_ms: i64, title: &str) -> ChapterSpan {
    ChapterSpan {
        start_ms,
        end_ms,
        title: title.to_string(),
    }
}

fn unit(
    page_no: u32,
    cid: i64,
    duration_ms: i64,
    title: &str,
    chapters: Option<Vec<ChapterSpan>>,
) -> PlaybackUnit {
    PlaybackUnit {
        page_no,
        cid,
        duration_ms,
        title: title.to_string(),
        chapters,
    }
}

fn input(units: Vec<PlaybackUnit>) -> TrackBuildInput {
    TrackBuildInput {
        source: "bilibili".to_string(),
        source_video_id: "BV1Xdnc6jEbL".to_string(),
        video_title: "测试视频".to_string(),
        video_duration_ms: 427_000,
        units,
    }
}

#[test]
fn builds_chapter_tracks_and_clamps_end() {
    let (video, tracks, warnings) = build_tracks(input(vec![unit(
        1,
        42895607731,
        427_000,
        "P1",
        Some(vec![
            chapter(0, 100_000, "开场"),
            chapter(100_000, 200_000, "中段"),
            chapter(200_000, 428_500, "结尾"),
        ]),
    )]))
    .unwrap();

    assert_eq!(video.page_count, 1);
    assert_eq!(tracks.len(), 3);
    assert!(warnings.is_empty());
    assert_eq!(tracks[0].strategy, TrackStrategy::Chapter);
    assert_eq!(tracks[2].end_ms, 427_000);
    assert_eq!(tracks[1].start_ms, 100_000);
    assert_eq!(tracks[0].order_index, 0);
    assert_eq!(tracks[2].order_index, 2);
}

#[test]
fn keeps_gaps_without_filler_tracks() {
    let (_, tracks, warnings) = build_tracks(input(vec![unit(
        1,
        1,
        200_000,
        "P1",
        Some(vec![chapter(0, 50_000, "A"), chapter(90_000, 150_000, "B")]),
    )]))
    .unwrap();
    assert_eq!(tracks.len(), 2);
    assert!(warnings.is_empty());
    assert_eq!(tracks[1].start_ms, 90_000);
}

#[test]
fn falls_back_to_single_track_for_invalid_chapters() {
    let (_, tracks, warnings) = build_tracks(input(vec![unit(
        1,
        1,
        200_000,
        "P1",
        Some(vec![
            chapter(0, 100_000, "A"),
            chapter(50_000, 150_000, "B"),
        ]),
    )]))
    .unwrap();
    assert_eq!(tracks.len(), 1);
    assert_eq!(tracks[0].strategy, TrackStrategy::Single);
    assert_eq!(tracks[0].title, "测试视频");
    assert_eq!(tracks[0].end_ms, 427_000);
    assert_eq!(warnings[0].code, WarningCode::ChaptersInvalidFallback);
}

#[test]
fn builds_page_tracks_for_multi_page_without_chapters() {
    let (video, tracks, warnings) = build_tracks(input(vec![
        unit(1, 11, 100_000, "第一集", None),
        unit(2, 22, 120_000, "第二集", None),
    ]))
    .unwrap();
    assert_eq!(video.page_count, 2);
    assert_eq!(tracks.len(), 2);
    assert!(warnings.is_empty());
    assert_eq!(tracks[0].strategy, TrackStrategy::Page);
    assert_eq!(tracks[1].strategy, TrackStrategy::Page);
    assert_eq!(tracks[0].title, "第一集");
    assert_eq!(tracks[1].end_ms, 120_000);
}

#[test]
fn builds_mixed_chapter_and_single_tracks() {
    let (_, tracks, _) = build_tracks(input(vec![
        unit(
            1,
            11,
            100_000,
            "第一集",
            Some(vec![chapter(0, 50_000, "A"), chapter(50_000, 100_000, "B")]),
        ),
        unit(2, 22, 120_000, "第二集", None),
    ]))
    .unwrap();
    assert_eq!(tracks.len(), 3);
    assert_eq!(tracks[0].strategy, TrackStrategy::Chapter);
    assert_eq!(tracks[1].strategy, TrackStrategy::Chapter);
    assert_eq!(tracks[2].strategy, TrackStrategy::Single);
    assert_eq!(tracks[2].title, "第二集");
    assert_eq!(tracks[2].end_ms, 120_000);
}

#[test]
fn fills_missing_page_title_and_warns() {
    let (_, tracks, warnings) = build_tracks(input(vec![
        unit(1, 11, 100_000, "第一集", None),
        unit(2, 22, 100_000, "", None),
    ]))
    .unwrap();
    assert_eq!(tracks[1].title, "P2");
    assert_eq!(warnings[0].code, WarningCode::PageTitleMissing);
}

#[test]
fn stable_ids_are_deterministic() {
    let make = || {
        input(vec![unit(
            1,
            1,
            100_000,
            "P1",
            Some(vec![chapter(0, 50_000, "A"), chapter(50_000, 100_000, "B")]),
        )])
    };
    let first = build_tracks(make()).unwrap().1;
    let second = build_tracks(make()).unwrap().1;
    assert_eq!(
        first.iter().map(|track| &track.id).collect::<Vec<_>>(),
        second.iter().map(|track| &track.id).collect::<Vec<_>>()
    );
    assert_ne!(first[0].id, first[1].id);
}

#[test]
fn rejects_invalid_input() {
    let mut invalid = input(vec![]);
    assert_eq!(
        build_tracks(invalid.clone()).unwrap_err().code,
        ErrorCode::ApiChanged
    );
    invalid.units = vec![unit(1, 1, 100_000, "P1", None)];
    invalid.video_duration_ms = 0;
    assert_eq!(
        build_tracks(invalid).unwrap_err().code,
        ErrorCode::ApiChanged
    );
}
