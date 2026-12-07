use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ApiTagItem {
    pub id: u32,
    pub parent_id: Option<u32>,
    pub name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ApiTagTreeResponse {
    pub success: bool,
    pub total_tags: usize,
    pub tags: Vec<ApiTagItem>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ApiMediaDetails {
    pub id: u64,
    pub folder_id: u64,
    pub folder_path: String,
    pub filename: String,
    pub full_path: String,
    pub file_size: u64,
    pub modification_time: i64,
    pub rating: u8,
    pub tags: Vec<u32>,
    pub file_hash: String,
    pub width: u32,
    pub height: u32,
    pub media_type: String,
    pub format: String,
    pub is_deleted: bool,
    pub is_corrupted: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ApiGetMediaResponse {
    pub success: bool,
    pub found: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub media: Option<ApiMediaDetails>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ApiSetMediaResponse {
    pub success: bool,
    pub action: String, // "created" or "updated"
    pub media_id: u64,
    pub folder_id: u64,
    pub filename: String,
    pub rating: u8,
    pub tags: Vec<u32>,
    pub file_hash: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ApiDeleteMediaResponse {
    pub success: bool,
    pub deleted: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub media_id: Option<u64>,
    pub path: String,
    pub message: String,
}

/// The answer of `move-media`: `action` is `moved`, `already_moved`, `unchanged` or `not_found`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ApiMoveMediaResponse {
    pub success: bool,
    pub action: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub media_id: Option<u64>,
    pub from: String,
    pub to: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub replaced_media_id: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rating: Option<u8>,
    pub tags: Vec<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub file_hash: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ApiHashCheckResponse {
    pub success: bool,
    pub known: bool,
    pub hash: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hash_id: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub date_time: Option<String>,
    pub associated_files: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ApiBatchHashCheckItem {
    pub hash: String,
    pub known: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hash_id: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub date_time: Option<String>,
    pub associated_files: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ApiBatchHashCheckResponse {
    pub success: bool,
    pub total_requested: usize,
    pub known_count: usize,
    pub unknown_count: usize,
    pub results: Vec<ApiBatchHashCheckItem>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ApiHashInsertResponse {
    pub success: bool,
    pub is_new: bool,
    pub hash: String,
    pub hash_id: u64,
    pub date_time: String,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ApiErrorResponse {
    pub success: bool,
    pub error: String,
}

/// The answer of `regenerate-thumbnail`.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ApiRegenerateThumbnailResponse {
    pub success: bool,
    /// A record for the file was found (by id or by path).
    pub found: bool,
    /// The file was read again and its thumbnail (and video preview frames) were made anew.
    pub regenerated: bool,
    /// The file was complete when it was looked at (exists, not empty, no process writing to it, a readable video header).
    pub ready: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub media_id: Option<u64>,
    /// How the record was found: `id` (the id named the record at the path, or the id alone was given) or `path`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub matched_by: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub full_path: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub media_type: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub width: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub height: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub duration_ms: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub file_hash: Option<String>,
    /// The number of video preview frames stored with the thumbnail.
    pub preview_frames: u32,
    /// A running `RustView` of this library was told (D-Bus signal sent; it may also run on no instance at all).
    pub notified: bool,
    pub message: String,
}
