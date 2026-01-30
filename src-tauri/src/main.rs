mod telegram;

use telegram::{
    get_app_media_dir,
    send_to_bot,
    TelegramClient,
    UserInfo,
    ChatMessage,
    SpeakersParseResult,
    DataConfig,
    VoiceResult,
    SpeakerJsonInfo,
    VoiceRequestInfo,
    CachedAudioEntry,
    CleanupResult,
    ServerStatus,
    bot,
    get_app_data_dir,
};
use std::sync::Arc;
use tokio::sync::Mutex;

// Глобальный экземпляр клиента
static CLIENT: once_cell::sync::Lazy<Arc<Mutex<TelegramClient>>> =
    once_cell::sync::Lazy::new(|| Arc::new(Mutex::new(TelegramClient::new())));

#[tauri::command]
async fn init_client() -> Result<String, String> {
    CLIENT.lock().await.init().await?;
    Ok("Клиент инициализирован".to_string())
}

#[tauri::command]
async fn check_authorization() -> Result<bool, String> {
    CLIENT.lock().await.is_authorized().await
}

#[tauri::command]
async fn request_code() -> Result<String, String> {
    CLIENT.lock().await.request_code().await?;
    Ok("Код отправлен".to_string())
}

#[tauri::command]
async fn submit_code(code: String) -> Result<String, String> {
    CLIENT.lock().await.sign_in(&code).await?;
    Ok("Авторизация успешна".to_string())
}

#[tauri::command]
async fn get_username() -> Result<Option<String>, String> {
    let info = CLIENT.lock().await.get_user_info().await?;
    Ok(info.username)
}

#[tauri::command]
async fn get_user_info() -> Result<UserInfo, String> {
    CLIENT.lock().await.get_user_info().await
}

#[tauri::command]
async fn disconnect() -> Result<String, String> {
    CLIENT.lock().await.disconnect().await?;
    Ok("Клиент отключен".to_string())
}

#[tauri::command]
async fn send_message(text: String) -> Result<(), String> {
    let client = CLIENT.lock().await;
    send_to_bot(&client, text).await.map_err(|e| e.to_string())
}

#[tauri::command]
async fn get_chat_history() -> Result<Vec<ChatMessage>, String> {
    let client = CLIENT.lock().await;
    telegram::bot::get_chat_history(&client, 5).await.map_err(|e| e.to_string())
}

#[tauri::command]
async fn download_media(file_id: String) -> Result<String, String> {
    let client = CLIENT.lock().await;
    let media_dir = get_app_media_dir().map_err(|e| e.to_string())?;
    telegram::bot::download_media(&client, file_id, media_dir)
        .await
        .map_err(|e| e.to_string())
}

/// Получить следующее обновление от Telegram и вывести меню в консоль
/// Используется для отладки и изучения структуры меню от бота
#[tauri::command]
async fn receive_next_update() -> Result<String, String> {
    let client = CLIENT.lock().await;
    bot::receive_updates_with_menu(&client)
        .await
        .map_err(|e| e.to_string())?;
    Ok("Обновление обработано, смотрите консоль".to_string())
}

/// Запустить непрерывный цикл получения обновлений и вывода меню в консоль
/// Запускается в фоновом режиме, работает бесконечно
#[tauri::command]
async fn start_updates_loop() -> Result<String, String> {
    let client = CLIENT.clone();

    // Запускаем цикл в отдельной задаче
    tokio::spawn(async move {
        // Извлекаем клиента из Arc<Mutex<>> для передачи в функцию
        let client_ref = &*client.lock().await;
        if let Err(e) = bot::receive_updates_loop(client_ref).await {
            eprintln!("Updates loop error: {}", e);
        }
    });

    Ok("Цикл обновлений запущен в фоне, смотрите консоль".to_string())
}

/// Парсить все speakers из бота и сохранить в JSON файл
#[tauri::command]
async fn parse_speakers() -> Result<SpeakersParseResult, String> {
    let client = CLIENT.lock().await;

    // Путь к speakers.json в директории данных приложения
    let speakers_path = get_app_data_dir()
        .map_err(|e| e.to_string())?
        .join("speakers.json");

    println!("[MAIN] Parsing speakers to: {:?}", speakers_path);

    bot::parse_all_speakers(&client, speakers_path.to_str().unwrap_or("speakers.json"))
        .await
        .map_err(|e| e.to_string())
}

// =============================================================================
// NEW UI COMMANDS
// =============================================================================

/// Прочитать конфигурацию из data.json
#[tauri::command]
async fn read_data_config_cmd() -> Result<DataConfig, String> {
    bot::read_data_config().map_err(|e| e.to_string())
}

/// Добавить пресет в конфигурацию
#[tauri::command]
async fn save_preset(speaker_name: String, variant_key: String, variant_name: String) -> Result<(), String> {
    bot::add_preset(speaker_name, variant_key, variant_name).map_err(|e| e.to_string())
}

/// Удалить пресет по индексу
#[tauri::command]
async fn remove_preset(index: usize) -> Result<(), String> {
    bot::remove_preset(index).map_err(|e| e.to_string())
}

/// Обновить last_variant в конфигурации
#[tauri::command]
async fn update_last_variant(variant_key: String) -> Result<(), String> {
    bot::update_last_variant(variant_key).map_err(|e| e.to_string())
}

/// Скачать голосовое сообщение в cache/ с сохранением метаданных
#[tauri::command]
async fn download_voice_message(
    file_id: String,
    msg_id: i32,
    voice_info: Option<VoiceRequestInfo>,
    mime_type: Option<String>,  // MIME тип аудио (audio/mpeg, audio/ogg)
) -> Result<String, String> {
    let client = CLIENT.lock().await;
    let mime = mime_type.as_deref().unwrap_or("audio/mpeg");
    let (path, _metadata) = bot::download_voice_to_cache(&client, file_id, msg_id, voice_info.as_ref(), mime)
        .await
        .map_err(|e| e.to_string())?;
    Ok(path)
}

/// Ожидать голосовое сообщение от бота с таймаутом (120 сек)
#[tauri::command]
async fn wait_for_voice(timeout_secs: Option<u64>) -> Result<VoiceResult, String> {
    let client = CLIENT.lock().await;
    let timeout = timeout_secs.unwrap_or(120);
    bot::wait_for_voice_message(&client, timeout).await.map_err(|e| e.to_string())
}

/// Прочитать speakers.json
#[tauri::command]
async fn read_speakers() -> Result<Vec<SpeakerJsonInfo>, String> {
    bot::read_speakers_json().map_err(|e| e.to_string())
}

/// Отправить команду /speakers с указанным вариантом
#[tauri::command]
async fn send_speakers_cmd(variant_key: String) -> Result<(), String> {
    let client = CLIENT.lock().await;
    bot::send_speakers_command(&client, variant_key).await.map_err(|e| e.to_string())
}

/// Прочитать аудио файл как base64 для воспроизведения в UI
#[tauri::command]
async fn read_audio_as_base64(file_path: String) -> Result<String, String> {
    use std::fs;
    use base64::prelude::*;

    let bytes = fs::read(&file_path)
        .map_err(|e| format!("Failed to read file: {}", e))?;

    let base64_string = BASE64_STANDARD.encode(&bytes);
    Ok(base64_string)
}

/// Получить список всех кешированных аудио с метаданными
/// Автоматически очищает orphaned записи
#[tauri::command]
async fn get_cached_audios() -> Result<Vec<CachedAudioEntry>, String> {
    let cache_dir = telegram::get_cache_dir().map_err(|e| e.to_string())?;

    // Автоматическая очистка orphaned записей
    let entries = bot::get_cached_audios(&cache_dir).await
        .map_err(|e| e.to_string())?;

    let mut result = Vec::new();
    for (filename, metadata) in entries {
        let file_path = format!("{}/{}", cache_dir, filename);
        result.push(CachedAudioEntry {
            filename,
            local_path: file_path,
            metadata,
        });
    }

    Ok(result)
}

/// Очистить метаданные от записей о несуществующих файлах
/// Возвращает количество удаленных записей
#[tauri::command]
async fn cleanup_cache_metadata() -> Result<CleanupResult, String> {
    let cache_dir = telegram::get_cache_dir().map_err(|e| e.to_string())?;
    let cleaned = bot::cleanup_orphaned_metadata(&cache_dir).await
        .map_err(|e| e.to_string())?;

    Ok(CleanupResult {
        removed_count: cleaned,
        message: if cleaned > 0 {
            format!("Очищено {} записей", cleaned)
        } else {
            "Нет устаревших записей".to_string()
        }
    })
}

// =============================================================================
// REST API Server Commands
// =============================================================================

/// Запустить HTTP сервер
#[tauri::command]
async fn start_server(app: tauri::AppHandle) -> Result<ServerStatus, String> {
    // Читаем конфиг для получения порта и токена
    let mut config = telegram::bot::read_data_config().map_err(|e| e.to_string())?;

    // Сохраняем состояние автозапуска
    config.autostart_server = true;
    telegram::bot::save_data_config(&config).map_err(|e| e.to_string())?;

    // Запускаем сервер с клиентом и app_handle
    telegram::init_server(config.server_port, config.api_token, CLIENT.clone(), Some(Arc::new(app))).await?;

    // Возвращаем статус
    Ok(telegram::get_server_status().await)
}

/// Остановить HTTP сервер
#[tauri::command]
async fn stop_server() -> Result<(), String> {
    // Сохраняем состояние автозапуска
    let mut config = telegram::bot::read_data_config().map_err(|e| e.to_string())?;
    config.autostart_server = false;
    telegram::bot::save_data_config(&config).map_err(|e| e.to_string())?;

    telegram::stop_server().await
}

/// Получить статус сервера
#[tauri::command]
async fn get_server_status_cmd() -> Result<ServerStatus, String> {
    Ok(telegram::get_server_status().await)
}

/// Регенерировать токен и сохранить в конфиг
#[tauri::command]
async fn regenerate_token_cmd() -> Result<String, String> {
    let new_token = telegram::regenerate_token();

    // Обновляем конфиг
    let mut config = telegram::bot::read_data_config().map_err(|e| e.to_string())?;
    config.api_token = new_token.clone();
    telegram::bot::save_data_config(&config).map_err(|e| e.to_string())?;

    // Если сервер запущен, нужно перезапустить (это сделает пользователь вручную)
    Ok(new_token)
}

/// Получить текущий токен
#[tauri::command]
async fn get_token_cmd() -> Result<String, String> {
    telegram::get_current_token()
}

/// Сохранить порт сервера
#[tauri::command]
async fn save_server_port(port: u16) -> Result<(), String> {
    let mut config = telegram::bot::read_data_config().map_err(|e| e.to_string())?;
    config.server_port = port;
    telegram::bot::save_data_config(&config).map_err(|e| e.to_string())?;
    Ok(())
}

/// Сохранить состояние токена (включен/отключен)
#[tauri::command]
async fn save_token_enabled(enabled: bool) -> Result<(), String> {
    let mut config = telegram::bot::read_data_config().map_err(|e| e.to_string())?;
    config.token_enabled = enabled;
    telegram::bot::save_data_config(&config).map_err(|e| e.to_string())?;
    Ok(())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_shell::init())
        .invoke_handler(tauri::generate_handler![
            init_client,
            check_authorization,
            request_code,
            submit_code,
            get_username,
            get_user_info,
            disconnect,
            send_message,
            get_chat_history,
            download_media,
            receive_next_update,
            start_updates_loop,
            parse_speakers,
            // New UI commands
            read_data_config_cmd,
            save_preset,
            remove_preset,
            update_last_variant,
            download_voice_message,
            wait_for_voice,
            read_speakers,
            send_speakers_cmd,
            read_audio_as_base64,
            // Cache metadata commands
            get_cached_audios,
            cleanup_cache_metadata,
            // REST API server commands
            start_server,
            stop_server,
            get_server_status_cmd,
            regenerate_token_cmd,
            get_token_cmd,
            save_server_port,
            save_token_enabled,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}

#[tokio::main]
async fn main() {
    run();
}
