pub mod bot;
pub mod client;
pub mod types;
pub mod server;

// Эти импорты используются в main.rs, но cargo check это не видит
#[allow(unused_imports)]
pub use bot::{
    get_app_media_dir, get_cache_dir, get_app_data_dir, send_to_bot, parse_all_speakers,
    read_data_config, save_data_config, add_preset, remove_preset, update_last_variant,
    download_voice_to_cache, wait_for_voice_message, wait_for_voice_message_with_text,
    read_speakers_json, send_speakers_command,
    get_cached_audios, cleanup_orphaned_metadata,
};
#[allow(unused_imports)]
pub use client::TelegramClient;
#[allow(unused_imports)]
pub use types::{
    ChatMessage, UserInfo, MenuButton, MenuRow, BotMenu, SpeakerInfo, SpeakersParseResult,
    PresetButton, DataConfig, VoiceResult, SpeakerJsonInfo, VariantInfo, MediaAttachment,
    VoiceRequestInfo, CachedAudioMetadata, CacheMetadata, CleanupResult, CachedAudioEntry,
    ServerStatus, SpeechRequest, ApiError, VoicePreset,
};
pub use server::{init_server, stop_server, get_server_status, regenerate_token, get_current_token};
