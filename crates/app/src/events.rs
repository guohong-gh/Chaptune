use std::sync::Arc;

use chaptune_core::ErrorCode;
use chaptune_stream_proxy::{UpstreamStatusEvent, UpstreamStatusKind, UpstreamStatusSink};

pub trait PlaybackEventSink: Send + Sync {
    fn stream_error(&self, token: &str, code: ErrorCode, upstream_status: Option<u16>);
}

pub struct ProxyEventSink {
    sink: Arc<dyn PlaybackEventSink>,
}

impl ProxyEventSink {
    pub fn new(sink: Arc<dyn PlaybackEventSink>) -> Self {
        Self { sink }
    }
}

impl UpstreamStatusSink for ProxyEventSink {
    fn on_status(&self, event: UpstreamStatusEvent) {
        let code = match event.kind {
            UpstreamStatusKind::ExpiredOrForbidden | UpstreamStatusKind::NotFound => {
                ErrorCode::StreamExpired
            }
            UpstreamStatusKind::RangeNotSatisfiable => ErrorCode::RangeNotSatisfiable,
            UpstreamStatusKind::RateLimited => ErrorCode::RateLimited,
            UpstreamStatusKind::UpstreamServerError => ErrorCode::NetworkError,
        };
        self.sink
            .stream_error(&event.token, code, Some(event.status));
    }
}
