use std::sync::Arc;

use chaptune_app::AppService;
use chaptune_core::RuntimeConfig;

use crate::resources::ResourceMonitor;

pub struct AppState {
    pub service: Arc<AppService>,
    pub runtime: RuntimeConfig,
    pub resources: ResourceMonitor,
}
