mod bilibili;

pub use bilibili::{
    is_valid_bvid, normalize_cover_url, AudioStreamDescriptor, BilibiliAdapter, QrLoginPollResult,
    SourceAdapter,
};
