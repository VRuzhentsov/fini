use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Page {
    pub page_size: usize,
    pub page_token: Option<String>,
}
