use std::sync::Arc;

use chaptune_app::AppService;
use chaptune_core::RuntimeConfig;

pub struct AppState {
    pub service: Arc<AppService>,
    pub runtime: RuntimeConfig,
}
