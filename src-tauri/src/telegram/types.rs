use serde::{Deserialize, Serialize};

/// Состояние клиента авторизации
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum AuthState {
    Idle,
    CodeRequired,
    Connected,
    Error(String),
}

/// Информация о пользователе
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UserInfo {
    pub id: i64,
    pub first_name: Option<String>,
    pub last_name: Option<String>,
    pub username: Option<String>,
    pub phone: String,
}

/// Результат операции
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OperationResult {
    pub success: bool,
    pub message: String,
}

impl OperationResult {
    pub fn success(message: impl Into<String>) -> Self {
        Self {
            success: true,
            message: message.into(),
        }
    }

    #[allow(dead_code)]
    pub fn error(message: impl Into<String>) -> Self {
        Self {
            success: false,
            message: message.into(),
        }
    }
}

/// Сообщение в чате с ботом
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChatMessage {
    pub id: i32,
    pub text: Option<String>,
    pub from_bot: bool,
    pub timestamp: i64,
    pub media: Option<MediaAttachment>,
}

/// Медиа вложение в сообщении
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MediaAttachment {
    pub media_type: String,
    pub file_id: String,
    pub file_name: Option<String>,
    pub duration: Option<i32>,
    pub mime_type: Option<String>,
    pub local_path: Option<String>,
}

/// Информация о кнопке меню
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MenuButton {
    pub text: String,
    pub data: Option<String>,
    pub msg_id: Option<i32>,  // ID сообщения для callback
}

/// Строка меню (ряд кнопок)
pub type MenuRow = Vec<MenuButton>;

/// Меню бота
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BotMenu {
    pub rows: Vec<MenuRow>,
}

/// Информация о варианте голоса
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VariantInfo {
    pub code: String,
    pub name: String,
}

/// Информация о голосе (speaker)
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SpeakerInfo {
    pub code: String,
    pub name: String,
    pub variants: Vec<VariantInfo>,
}

/// Результат парсинга speakers
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SpeakersParseResult {
    pub success: bool,
    pub message: String,
    pub speakers_count: usize,
    pub file_path: Option<String>,
    pub errors: Vec<String>,
}

/// Кнопка-пресет для быстрого выбора голоса
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PresetButton {
    pub speaker_name: String,
    pub variant_key: String,
    pub variant_name: String,
}

/// Конфигурация приложения (data.json)
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DataConfig {
    pub buttons: Vec<PresetButton>,
    pub last_variant: Option<String>,
    #[serde(default = "default_api_token")]
    pub api_token: String,
    #[serde(default = "default_server_port")]
    pub server_port: u16,
    #[serde(default)]
    pub autostart_server: bool,
    #[serde(default = "default_token_enabled")]
    pub token_enabled: bool,
}

fn default_api_token() -> String {
    uuid::Uuid::new_v4().to_string()
}

fn default_server_port() -> u16 {
    8080
}

fn default_token_enabled() -> bool {
    true
}

impl Default for DataConfig {
    fn default() -> Self {
        Self {
            buttons: Vec::new(),
            last_variant: None,
            api_token: default_api_token(),
            server_port: default_server_port(),
            autostart_server: false,
            token_enabled: default_token_enabled(),
        }
    }
}

/// Результат получения голосового сообщения
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VoiceResult {
    pub file_id: String,
    pub msg_id: i32,
    pub duration: Option<i32>,
    pub mime_type: String,
}

/// Структура спикера для JSON (speakers.json)
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SpeakerJsonInfo {
    pub code: String,
    pub name: String,
    pub variants: Vec<VariantInfo>,
}

/// Информация о запросе голоса (для передачи при генерации)
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VoiceRequestInfo {
    pub speaker_code: String,
    pub speaker_name: String,
    pub variant_code: String,
    pub variant_name: String,
    pub text: String,
}

/// Метаданные кешированного аудиофайла
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CachedAudioMetadata {
    pub speaker_code: String,
    pub speaker_name: String,
    pub variant_code: String,
    pub variant_name: String,
    pub msg_id: i32,
    pub file_id: String,
    pub duration: Option<f64>,
    pub cached_at: i64,
    pub text: Option<String>,
}

/// Структура файла cache_meta.json
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CacheMetadata {
    pub version: u32,
    pub created_at: i64,
    pub updated_at: i64,
    pub entries: std::collections::HashMap<String, CachedAudioMetadata>,
}

impl Default for CacheMetadata {
    fn default() -> Self {
        Self {
            version: 1,
            created_at: chrono::Utc::now().timestamp(),
            updated_at: chrono::Utc::now().timestamp(),
            entries: std::collections::HashMap::new(),
        }
    }
}

/// Результат очистки метаданных кеша
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CleanupResult {
    pub removed_count: usize,
    pub message: String,
}

/// Запись кешированного аудио для возврата во фронтенд
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CachedAudioEntry {
    pub filename: String,
    pub local_path: String,
    pub metadata: CachedAudioMetadata,
}

// =============================================================================
// REST API Server Types
// =============================================================================

/// Статус HTTP сервера
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ServerStatus {
    pub running: bool,
    pub port: u16,
    pub queue_size: usize,
}

/// Запрос на генерацию речи (REST API)
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SpeechRequest {
    pub input: String,
    #[serde(default)]
    pub voice: Option<String>,
}

/// Ответ REST API при ошибке
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ApiError {
    pub error: String,
}

/// Пресет голоса для REST API ответа
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VoicePreset {
    pub name: String,
    pub code: String,
}
