use uuid::Uuid;

/// Stable namespace for video IDs. Never change without a CR.
pub const VIDEO_NS: Uuid = Uuid::from_u128(0x6f2f0f3a_2c61_4a9e_9f0e_3b2f8d4a6c11);
/// Stable namespace for track IDs. Never change without a CR.
pub const TRACK_NS: Uuid = Uuid::from_u128(0x9a4c7d1e_8b52_4c7d_a1f3_6e5d2c9b8a70);

pub fn video_id(source: &str, source_video_id: &str) -> String {
    Uuid::new_v5(&VIDEO_NS, format!("{source}:{source_video_id}").as_bytes()).to_string()
}

pub fn playlist_id() -> String {
    Uuid::new_v4().to_string()
}

pub fn track_id(
    source: &str,
    source_video_id: &str,
    cid: i64,
    strategy: &str,
    start_ms: i64,
    end_ms: i64,
) -> String {
    Uuid::new_v5(
        &TRACK_NS,
        format!("{source}:{source_video_id}:{cid}:{strategy}:{start_ms}:{end_ms}").as_bytes(),
    )
    .to_string()
}
