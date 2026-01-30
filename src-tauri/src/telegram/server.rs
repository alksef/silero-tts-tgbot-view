//! HTTP REST API server for text-to-speech generation
//!
//! Provides endpoints:
//! - GET /voices - list of voice presets
//! - POST /speech - generate speech from text

use super::types::*;
use super::bot::{
    read_data_config, update_last_variant,
    send_to_bot, send_speakers_command, wait_for_voice_message_with_text,
};
use super::client::TelegramClient;
use tokio::io::AsyncWriteExt;
use std::sync::Arc;
use tokio::sync::Mutex;
use std::collections::VecDeque;
use tauri::Emitter;

/// AppHandle для отправки событий в UI (опциональный, для тестов)
pub type AppHandleOptional = Option<Arc<tauri::AppHandle>>;

/// Максимальный размер очереди запросов
const MAX_QUEUE_SIZE: usize = 3;

/// Событие для уведомления UI о смене голоса
pub type VoiceChangeEvent = (String, String); // (variant_key, variant_name)

/// Глобальный канал для событий смены голоса
static VOICE_CHANGE_CHANNEL: once_cell::sync::Lazy<Arc<Mutex<Option<tokio::sync::watch::Sender<Option<VoiceChangeEvent>>>>>> =
    once_cell::sync::Lazy::new(|| Arc::new(Mutex::new(None)));

/// HTTP сервер для REST API
pub struct SpeechServer {
    port: u16,
    token: String,
    queue: Arc<Mutex<VecDeque<QueuedRequest>>>,
    is_running: Arc<Mutex<bool>>,
    client: Arc<Mutex<TelegramClient>>,
    voice_change_tx: tokio::sync::watch::Sender<Option<VoiceChangeEvent>>,
    app_handle: AppHandleOptional,
}

/// Запрос в очереди
struct QueuedRequest {
    request: SpeechRequest,
    response_tx: tokio::sync::oneshot::Sender<Result<Vec<u8>, ApiError>>,
}

impl SpeechServer {
    /// Создать новый экземпляр сервера
    pub fn new(port: u16, token: String, client: Arc<Mutex<TelegramClient>>, app_handle: AppHandleOptional) -> Self {
        let (voice_change_tx, _) = tokio::sync::watch::channel(None);

        Self {
            port,
            token,
            queue: Arc::new(Mutex::new(VecDeque::with_capacity(MAX_QUEUE_SIZE))),
            is_running: Arc::new(Mutex::new(false)),
            client,
            voice_change_tx,
            app_handle,
        }
    }

    /// Запустить HTTP сервер
    pub async fn start(&self) -> Result<(), String> {
        let mut running = self.is_running.lock().await;
        if *running {
            return Err("Server is already running".to_string());
        }

        // Проверяем что порт свободен
        if !Self::is_port_available(self.port).await {
            return Err(format!("Port {} is already in use", self.port));
        }

        *running = true;
        drop(running);

        // Отправляем событие старта
        self.emit_status();

        let port = self.port;
        let queue = self.queue.clone();
        let token = self.token.clone();
        let is_running = self.is_running.clone();
        let client = self.client.clone();
        let voice_change_tx = self.voice_change_tx.clone();

        // Регистрируем канал событий смены голоса глобально
        {
            let mut global_channel = VOICE_CHANGE_CHANNEL.lock().await;
            *global_channel = Some(voice_change_tx.clone());
        }

        // Клонируем для второй задачи
        let queue2 = queue.clone();
        let is_running2 = is_running.clone();

        // Запускаем HTTP сервер в отдельной задаче
        tokio::spawn(async move {
            if let Err(e) = Self::run_server(port, token, queue, is_running).await {
                eprintln!("Server error: {}", e);
            }
        });

        // Запускаем процессор очереди в отдельной задаче
        tokio::spawn(async move {
            Self::run_queue_processor(queue2, is_running2, client, voice_change_tx).await;
        });

        Ok(())
    }

    /// Остановить сервер
    pub async fn stop(&self) -> Result<(), String> {
        let mut running = self.is_running.lock().await;
        if !*running {
            return Err("Server is not running".to_string());
        }
        *running = false;

        // Удаляем канал событий
        {
            let mut global_channel = VOICE_CHANGE_CHANNEL.lock().await;
            *global_channel = None;
        }

        // Отправляем событие остановки
        self.emit_status();

        Ok(())
    }

    /// Получить статус сервера
    pub async fn status(&self) -> ServerStatus {
        let running = *self.is_running.lock().await;
        let queue_size = self.queue.lock().await.len();
        ServerStatus {
            running,
            port: self.port,
            queue_size,
        }
    }

    /// Отправить статус сервера в UI через Tauri events
    fn emit_status(&self) {
        if let Some(app) = &self.app_handle {
            let port = self.port;
            let is_running = self.is_running.clone();
            let queue = self.queue.clone();
            let app = app.clone();

            // Запускаем в отдельной задаче, чтобы не блокировать
            tokio::spawn(async move {
                let running = *is_running.lock().await;
                let queue_size = queue.lock().await.len();
                let status = ServerStatus {
                    running,
                    port,
                    queue_size,
                };
                let _ = app.emit("server-status", status);
            });
        }
    }

    /// Проверить доступность порта
    async fn is_port_available(port: u16) -> bool {
        use tokio::net::TcpListener;
        match TcpListener::bind(format!("0.0.0.0:{}", port)).await {
            Ok(_) => true,
            Err(_) => false,
        }
    }

    /// Процессор очереди запросов
    async fn run_queue_processor(
        queue: Arc<Mutex<VecDeque<QueuedRequest>>>,
        is_running: Arc<Mutex<bool>>,
        client: Arc<Mutex<TelegramClient>>,
        voice_change_tx: tokio::sync::watch::Sender<Option<VoiceChangeEvent>>,
    ) {
        println!("[SERVER] Queue processor started");
        while *is_running.lock().await {
            // Получаем запрос из очереди
            let (request, response_tx) = {
                let mut q = queue.lock().await;
                if let Some(queued) = q.pop_front() {
                    println!("[SERVER] Dequeued request: input='{}', voice={:?}", queued.request.input, queued.request.voice);
                    (queued.request, queued.response_tx)
                } else {
                    // Очередь пуста - ждем
                    drop(q);
                    tokio::time::sleep(tokio::time::Duration::from_millis(100)).await;
                    continue;
                }
            };

            println!("[SERVER] Processing request...");
            // Обрабатываем запрос
            let result = Self::process_speech_request(&client, request, &voice_change_tx).await;

            println!("[SERVER] Request processed: {:?}", result.is_ok());
            // Отправляем результат
            let _ = response_tx.send(result);

            // Отправляем событие об изменении очереди (зап обработан)
            let server = SERVER.lock().await;
            if let Some(srv) = server.as_ref() {
                srv.emit_status();
            }
        }
        println!("[SERVER] Queue processor stopped");
    }

    /// Обработать один запрос на генерацию речи
    async fn process_speech_request(
        client: &Arc<Mutex<TelegramClient>>,
        request: SpeechRequest,
        voice_change_tx: &tokio::sync::watch::Sender<Option<VoiceChangeEvent>>,
    ) -> Result<Vec<u8>, ApiError> {
        println!("[SERVER] Acquiring client lock...");
        // Захватываем клиента на всё время обработки запроса
        let client_guard = client.lock().await;
        println!("[SERVER] Client lock acquired");

        // 1. Проверяем и меняем голос если нужно
        let voice_str = request.voice.as_deref().unwrap_or("");
        println!("[SERVER] Checking voice: '{}'", voice_str);
        if let Err(e) = Self::ensure_voice_inner(&client_guard, voice_str, voice_change_tx).await {
            println!("[SERVER] Voice change failed: {}", e);
            return Err(ApiError { error: format!("Voice change failed: {}", e) });
        }
        println!("[SERVER] Voice OK");

        // 2. Отправляем текст боту
        println!("[SERVER] Sending text to bot: '{}'", request.input);
        if let Err(e) = send_to_bot(&client_guard, request.input.clone()).await {
            println!("[SERVER] Failed to send message: {}", e);
            return Err(ApiError { error: format!("Failed to send message: {}", e) });
        }
        println!("[SERVER] Text sent, waiting for voice...");

        // 3. Ждем голосовое сообщение (удерживая блокировку клиента)
        // Если придет OGG, автоматически запросим MP3 через /mp3
        let voice_result = match wait_for_voice_message_with_text(&client_guard, 120, Some(&request.input)).await {
            Ok(v) => {
                println!("[SERVER] Voice received: msg_id={}, mime={}", v.msg_id, v.mime_type);
                v
            },
            Err(e) => {
                println!("[SERVER] Failed to get voice: {}", e);
                return Err(ApiError { error: format!("Failed to get voice: {}", e) });
            }
        };

        // 4. Скачиваем файл
        println!("[SERVER] Downloading audio...");
        let audio_bytes = match Self::download_audio_bytes_inner(&client_guard, &voice_result).await {
            Ok(bytes) => {
                println!("[SERVER] Audio downloaded: {} bytes", bytes.len());
                bytes
            },
            Err(e) => {
                println!("[SERVER] Failed to download audio: {}", e);
                return Err(ApiError { error: format!("Failed to download audio: {}", e) });
            }
        };

        println!("[SERVER] Request completed successfully");
        Ok(audio_bytes)
    }

    /// Проверить и изменить голос если нужно (внутренняя версия с захваченным клиентом)
    async fn ensure_voice_inner(
        client: &TelegramClient,
        requested_voice: &str,
        voice_change_tx: &tokio::sync::watch::Sender<Option<VoiceChangeEvent>>,
    ) -> Result<(), String> {
        // Читаем текущий голос из конфига
        let config = read_data_config().map_err(|e| e.to_string())?;
        let current_voice = config.last_variant.unwrap_or_default();

        // Если голос отличается - меняем
        if current_voice != requested_voice {
            println!("[SERVER] Voice change: {} -> {}", current_voice, requested_voice);

            // Находим название голоса для уведомления
            let voice_name = config.buttons.iter()
                .find(|b| b.variant_key == requested_voice)
                .map(|b| b.variant_name.clone())
                .unwrap_or_else(|| requested_voice.to_string());

            // Отправляем команду смены голоса
            send_speakers_command(client, requested_voice.to_string()).await
                .map_err(|e| e.to_string())?;

            // Обновляем в конфиге
            update_last_variant(requested_voice.to_string()).map_err(|e| e.to_string())?;

            // Отправляем уведомление в UI
            let _ = voice_change_tx.send(Some((requested_voice.to_string(), voice_name)));
        }

        Ok(())
    }

    /// Проверить и изменить голос если нужно
    #[allow(dead_code)]
    async fn ensure_voice(
        client: &Arc<Mutex<TelegramClient>>,
        requested_voice: &str,
        voice_change_tx: &tokio::sync::watch::Sender<Option<VoiceChangeEvent>>,
    ) -> Result<(), String> {
        let client_guard = client.lock().await;
        Self::ensure_voice_inner(&client_guard, requested_voice, voice_change_tx).await
    }

    /// Скачать аудио как байты (внутренняя версия с захваченным клиентом)
    async fn download_audio_bytes_inner(
        client: &TelegramClient,
        voice_result: &VoiceResult,
    ) -> Result<Vec<u8>, String> {
        use tokio::fs;

        // Скачиваем во временный файл
        let temp_dir = std::env::temp_dir();
        let temp_path = temp_dir.join(format!("rest_audio_{}.ogg", voice_result.msg_id));

        {
            let client_inner = client.client.lock().await;
            let client_inner = client_inner.as_ref().ok_or("Client not initialized")?;

            use super::bot::BOT_USERNAME;
            let bot = client_inner.resolve_username(BOT_USERNAME).await
                .map_err(|e| format!("Failed to resolve bot: {}", e))?
                .ok_or("Bot not found")?;

            let mut iter = client_inner.iter_messages(&bot);
            let mut found = false;

            while let Ok(Some(msg)) = iter.next().await {
                if msg.id() == voice_result.msg_id {
                    if let Some(media) = msg.media() {
                        client_inner.download_media(&media, &temp_path).await
                            .map_err(|e| format!("Download failed: {}", e))?;
                        found = true;
                        break;
                    }
                }
            }

            if !found {
                return Err("Voice message not found".to_string());
            }
        }

        // Читаем файл в память
        let bytes = fs::read(&temp_path).await
            .map_err(|e| format!("Failed to read file: {}", e))?;

        // Удаляем временный файл
        let _ = fs::remove_file(temp_path).await;

        Ok(bytes)
    }

    /// Скачать аудио как байты
    #[allow(dead_code)]
    async fn download_audio_bytes(
        client: &Arc<Mutex<TelegramClient>>,
        voice_result: &VoiceResult,
    ) -> Result<Vec<u8>, String> {
        let client_guard = client.lock().await;
        Self::download_audio_bytes_inner(&client_guard, voice_result).await
    }

    /// Основной цикл работы сервера
    async fn run_server(
        port: u16,
        token: String,
        queue: Arc<Mutex<VecDeque<QueuedRequest>>>,
        is_running: Arc<Mutex<bool>>,
    ) -> Result<(), Box<dyn std::error::Error>> {
        use tokio::net::TcpListener;
        use tokio::io::AsyncReadExt;

        let listener = TcpListener::bind(format!("0.0.0.0:{}", port)).await?;
        println!("[SERVER] Listening on 0.0.0.0:{}", port);

        while *is_running.lock().await {
            // Accept with timeout
            match tokio::time::timeout(
                tokio::time::Duration::from_secs(1),
                listener.accept()
            ).await {
                Ok(Ok((mut socket, addr))) => {
                    println!("[SERVER] Connection from: {}", addr);
                    let token_clone = token.clone();
                    let queue_clone = queue.clone();

                    tokio::spawn(async move {
                        let mut buffer = vec![0u8; 8192];
                        let mut request_data = Vec::new();

                        // Читаем запрос С телом
                        loop {
                            match socket.read(&mut buffer).await {
                                Ok(0) => {
                                    println!("[SERVER] Connection closed by peer");
                                    break;
                                }
                                Ok(n) => {
                                    request_data.extend_from_slice(&buffer[..n]);
                                    if request_data.len() > 10_000_000 {
                                        // 10MB limit
                                        println!("[SERVER] Request too large");
                                        Self::send_error(&mut socket, 413, "Request too large").await;
                                        return;
                                    }

                                    // Проверяем получили ли полный запрос
                                    match Self::is_request_complete(&request_data) {
                                        Ok(complete) => {
                                            if complete {
                                                println!("[SERVER] Request received: {} bytes", request_data.len());
                                                break;
                                            }
                                            // Продолжаем читать
                                        }
                                        Err(e) => {
                                            println!("[SERVER] Invalid request: {}", e);
                                            Self::send_error(&mut socket, 400, &e).await;
                                            return;
                                        }
                                    }
                                }
                                Err(e) => {
                                    println!("[SERVER] Read error: {}", e);
                                    return;
                                }
                            }
                        }

                        // Парсим и обрабатываем запрос
                        println!("[SERVER] Handling request...");
                        let response = Self::handle_request(request_data.as_slice(), &token_clone, &queue_clone).await;

                        // Отправляем ответ
                        println!("[SERVER] Sending response: {} bytes", response.len());
                        if let Err(e) = socket.write_all(&response).await {
                            eprintln!("[SERVER] Failed to send response: {}", e);
                        }
                        println!("[SERVER] Response sent");
                    });
                }
                Ok(Err(e)) => {
                    eprintln!("[SERVER] Accept error: {}", e);
                }
                Err(_) => {
                    // Timeout - continue loop
                }
            }
        }

        Ok(())
    }

    /// Обработать HTTP запрос
    async fn handle_request(
        request_data: &[u8],
        token: &str,
        queue: &Arc<Mutex<VecDeque<QueuedRequest>>>,
    ) -> Vec<u8> {
        // Парсим HTTP запрос
        let request_str = match std::str::from_utf8(request_data) {
            Ok(s) => s,
            Err(_) => {
                println!("[SERVER] Invalid UTF-8 in request");
                return Self::error_response(400, "Invalid UTF-8");
            }
        };

        println!("[SERVER] Request preview: {}", request_str.chars().take(200).collect::<String>());

        // Извлекаем метод, путь и заголовки
        let (method, path, headers, body) = match Self::parse_http_request(request_str) {
            Ok(r) => r,
            Err(e) => {
                println!("[SERVER] Parse error: {}", e);
                return Self::error_response(400, &e);
            }
        };

        println!("[SERVER] {} {}", method, path);

        // Проверяем авторизацию
        let auth_ok = Self::check_auth(&headers, token);
        println!("[SERVER] Auth: {}", if auth_ok { "OK" } else { "FAILED" });
        if !auth_ok {
            return Self::json_error_response(401, "Invalid authorization token");
        }

        // Роутинг
        match (method.as_str(), path.as_str()) {
            ("GET", "/voices") => {
                println!("[SERVER] Routing to GET /voices");
                Self::handle_get_voices().await
            }
            ("POST", "/speech") => {
                println!("[SERVER] Routing to POST /speech");
                Self::handle_post_speech(body, queue).await
            }
            _ => {
                println!("[SERVER] 404 Not found: {} {}", method, path);
                Self::error_response(404, "Not found")
            }
        }
    }

    /// Проверить получен ли полный HTTP запрос (с телом)
    fn is_request_complete(data: &[u8]) -> Result<bool, String> {
        // Находим разделитель заголовков и тела
        let headers_end = if let Some(pos) = data.windows(4).position(|w| w == b"\r\n\r\n") {
            pos + 4
        } else if let Some(pos) = data.windows(2).position(|w| w == b"\n\n") {
            pos + 2
        } else {
            // Заголовки еще не полностью получены
            return Ok(false);
        };

        // Пробуем найти Content-Length в заголовках
        let header_str = std::str::from_utf8(&data[..headers_end])
            .map_err(|_| "Invalid UTF-8 in headers".to_string())?;

        let content_length = header_str
            .lines()
            .find(|l| l.to_lowercase().starts_with("content-length:"))
            .and_then(|l| l.split(':').nth(1))
            .and_then(|v| v.trim().parse::<usize>().ok());

        match content_length {
            Some(len) => {
                // Проверяем что все тело получено
                let expected_total = headers_end + len;
                if data.len() >= expected_total {
                    Ok(true)
                } else {
                    Ok(false)  // Тело еще не полностью получено
                }
            }
            None => {
                // Content-Length не указан - считаем запрос полным после \r\n\r\n
                Ok(data.len() >= headers_end)
            }
        }
    }

    /// Парсить HTTP запрос (на основе байтов для корректной обработки Content-Length)
    fn parse_http_request(request: &str) -> Result<(String, String, Vec<(String, String)>, String), String> {
        let request_bytes = request.as_bytes();

        // Находим конец заголовков (пустая строка с \r\n\r\n или \n\n)
        let headers_end = if let Some(pos) = request.find("\r\n\r\n") {
            pos + 4
        } else if let Some(pos) = request.find("\n\n") {
            pos + 2
        } else {
            return Err("No header/body separator found".to_string());
        };

        // Парсим строку запроса и заголовки из части до body
        let header_part = &request[..headers_end];
        let lines: Vec<&str> = header_part.lines().collect();

        if lines.is_empty() {
            return Err("Empty request".to_string());
        }

        // Парсим строку запроса
        let request_line: Vec<&str> = lines[0].split_whitespace().collect();
        if request_line.len() < 2 {
            return Err("Invalid request line".to_string());
        }

        let method = request_line[0].to_string();
        let path = request_line[1].to_string();

        // Парсим заголовки
        let mut headers = Vec::new();
        for (_i, line) in lines.iter().enumerate().skip(1) {
            if line.is_empty() {
                break;
            }
            if let Some((key, value)) = line.split_once(':') {
                headers.push((key.trim().to_string(), value.trim().to_string()));
            }
        }

        // Извлекаем тело на основе Content-Length (в байтах!)
        let content_length = headers.iter()
            .find(|(k, _)| k.eq_ignore_ascii_case("content-length"))
            .and_then(|(_, v)| v.parse::<usize>().ok());

        let body = if let Some(len) = content_length {
            let body_bytes = request_bytes.get(headers_end..headers_end + len)
                .ok_or_else(|| format!("Content-Length {} exceeds actual body size", len))?;
            String::from_utf8(body_bytes.to_vec())
                .map_err(|_| "Invalid UTF-8 in request body".to_string())?
        } else {
            String::new()
        };

        Ok((method, path, headers, body))
    }

    /// Проверить авторизацию
    fn check_auth(headers: &[(String, String)], token: &str) -> bool {
        // Читаем конфиг для проверки token_enabled
        let token_enabled = read_data_config()
            .map(|c| c.token_enabled)
            .unwrap_or(true);

        // Если токен отключен - пропускаем любые запросы
        if !token_enabled {
            return true;
        }

        headers.iter()
            .find(|(k, _)| k.eq_ignore_ascii_case("authorization"))
            .map(|(_, v)| {
                let v_lower = v.to_lowercase();
                if v_lower.starts_with("bearer ") {
                    &v[7..] == token
                } else {
                    false
                }
            })
            .unwrap_or(false)
    }

    /// Обработать GET /voices
    async fn handle_get_voices() -> Vec<u8> {
        match read_data_config() {
            Ok(config) => {
                let voices: Vec<VoicePreset> = config.buttons.into_iter()
                    .map(|b| VoicePreset {
                        name: format!("{} {}", b.speaker_name, b.variant_name),
                        code: b.variant_key.clone(),
                    })
                    .collect();

                let json = match serde_json::to_string(&voices) {
                    Ok(j) => j,
                    Err(e) => return Self::json_error_response(500, &format!("Failed to serialize: {}", e)),
                };

                Self::json_response(200, &json)
            }
            Err(e) => Self::json_error_response(500, &format!("Failed to read config: {}", e)),
        }
    }

    /// Обработать POST /speech
    async fn handle_post_speech(body: String, queue: &Arc<Mutex<VecDeque<QueuedRequest>>>) -> Vec<u8> {
        println!("[SERVER] POST /speech received, body_len={}", body.len());

        // Валидация длины
        if body.len() > 10_000 {
            println!("[SERVER] Request too large");
            return Self::json_error_response(413, "Request body too large");
        }

        // Парсим JSON
        let request: SpeechRequest = match serde_json::from_str(&body) {
            Ok(r) => r,
            Err(e) => {
                println!("[SERVER] Invalid JSON: {}", e);
                return Self::json_error_response(400, "Invalid JSON");
            }
        };

        println!("[SERVER] Parsed request: input='{}', voice={:?}", request.input, request.voice);

        // Валидация полей
        if request.input.is_empty() {
            return Self::json_error_response(400, "Input text is empty");
        }

        if request.input.len() > 1000 {
            return Self::json_error_response(413, "Text exceeds maximum length of 1000 characters");
        }

        // Определяем голос для использования
        let voice_to_use = match &request.voice {
            Some(v) => {
                println!("[SERVER] Voice from request: '{}'", v);
                v.clone()
            }
            None => {
                // Используем текущий голос из конфига
                match read_data_config() {
                    Ok(config) => {
                        match config.last_variant {
                            Some(v) => {
                                println!("[SERVER] Voice from config: '{}'", v);
                                v
                            }
                            None => {
                                // Используем первый доступный пресет как дефолтный
                                if let Some(first_preset) = config.buttons.first() {
                                    println!("[SERVER] No voice set, using first preset: '{}'", first_preset.variant_key);
                                    first_preset.variant_key.clone()
                                } else {
                                    println!("[SERVER] No presets available");
                                    return Self::json_error_response(400, "No voice specified and no presets available");
                                }
                            }
                        }
                    }
                    Err(e) => {
                        println!("[SERVER] Failed to read config: {}", e);
                        return Self::json_error_response(500, "Failed to read config");
                    }
                }
            }
        };

        println!("[SERVER] Using voice: '{}'", voice_to_use);

        // Проверяем что голос существует
        let voice_exists = match read_data_config() {
            Ok(config) => config.buttons.iter().any(|b| b.variant_key == voice_to_use),
            Err(_) => false,
        };

        if !voice_exists {
            println!("[SERVER] Voice not found: '{}'", voice_to_use);
            return Self::json_error_response(400, &format!("Voice '{}' not found", voice_to_use));
        }

        // Создаем канал для ответа
        let (tx, rx) = tokio::sync::oneshot::channel();
        // Обновляем запрос с определенным голосом
        let mut request_with_voice = request.clone();
        request_with_voice.voice = Some(voice_to_use);
        let queued = QueuedRequest {
            request: request_with_voice,
            response_tx: tx,
        };

        // Добавляем в очередь
        {
            let mut q = queue.lock().await;
            let queue_len = q.len();
            if queue_len >= MAX_QUEUE_SIZE {
                println!("[SERVER] Queue full ({}/{})", queue_len, MAX_QUEUE_SIZE);
                return Self::json_error_response(409, "Request queue is full (3/3). Try again later.");
            }
            q.push_back(queued);
            println!("[SERVER] Request queued (position {})", queue_len);
        }

        // Отправляем событие об изменении очереди
        // (нужен доступ к серверу для вызова emit_status, используем глобальный SERVER)
        let server = SERVER.lock().await;
        if let Some(srv) = server.as_ref() {
            srv.emit_status();
        }

        println!("[SERVER] Waiting for response...");
        // Ждем результат с таймаутом 5 минут
        match tokio::time::timeout(tokio::time::Duration::from_secs(300), rx).await {
            Ok(Ok(Ok(bytes))) => {
                println!("[SERVER] Response ready: {} bytes", bytes.len());
                // Возвращаем MP3 файл
                Self::mp3_response(&bytes)
            }
            Ok(Ok(Err(e))) => {
                println!("[SERVER] Response error: {}", e.error);
                Self::json_error_response(500, &e.error)
            }
            Ok(Err(_)) => {
                println!("[SERVER] Response channel closed");
                Self::json_error_response(500, "Request processing failed")
            }
            Err(_) => {
                println!("[SERVER] Response timeout after 300s");
                Self::json_error_response(504, "Request timeout")
            }
        }
    }

    /// Сформировать MP3 ответ
    fn mp3_response(body: &[u8]) -> Vec<u8> {
        format!(
            "HTTP/1.1 200 OK\r\nContent-Type: audio/mpeg\r\nContent-Length: {}\r\n\r\n",
            body.len()
        ).into_bytes()
        .into_iter()
        .chain(body.iter().copied())
        .collect()
    }

    /// Сформировать JSON ответ
    fn json_response(status: u16, body: &str) -> Vec<u8> {
        format!(
            "HTTP/1.1 {} OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{}",
            status,
            body.len(),
            body
        ).into_bytes()
    }

    /// Сформировать JSON ошибку
    fn json_error_response(status: u16, message: &str) -> Vec<u8> {
        let error_json = serde_json::to_string(&ApiError {
            error: message.to_string(),
        }).unwrap_or_default();

        format!(
            "HTTP/1.1 {} Error\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{}",
            status,
            error_json.len(),
            error_json
        ).into_bytes()
    }

    /// Сформировать текстовую ошибку
    fn error_response(status: u16, message: &str) -> Vec<u8> {
        format!(
            "HTTP/1.1 {} Error\r\nContent-Type: text/plain\r\nContent-Length: {}\r\n\r\n{}",
            status,
            message.len(),
            message
        ).into_bytes()
    }

    /// Отправить ошибку в сокет
    async fn send_error(socket: &mut tokio::net::TcpStream, status: u16, message: &str) {
        let response = Self::error_response(status, message);
        let _ = socket.write_all(&response).await;
    }
}

/// Глобальный экземпляр сервера
static SERVER: once_cell::sync::Lazy<Arc<Mutex<Option<SpeechServer>>>> =
    once_cell::sync::Lazy::new(|| Arc::new(Mutex::new(None)));

/// Инициализировать сервер
pub async fn init_server(port: u16, token: String, client: Arc<Mutex<TelegramClient>>, app_handle: AppHandleOptional) -> Result<(), String> {
    let server = SpeechServer::new(port, token, client, app_handle);
    server.start().await?;

    let mut global = SERVER.lock().await;
    *global = Some(server);
    Ok(())
}

/// Остановить сервер
pub async fn stop_server() -> Result<(), String> {
    let mut global = SERVER.lock().await;
    if let Some(server) = global.as_ref() {
        server.stop().await?;
    }
    *global = None;
    Ok(())
}

/// Получить статус сервера
pub async fn get_server_status() -> ServerStatus {
    let global = SERVER.lock().await;
    if let Some(server) = global.as_ref() {
        server.status().await
    } else {
        ServerStatus {
            running: false,
            port: 0,
            queue_size: 0,
        }
    }
}

/// Регенерировать токен (возвращает новый, нужно сохранить в конфиг)
pub fn regenerate_token() -> String {
    uuid::Uuid::new_v4().to_string()
}

/// Получить текущий токен из конфига
pub fn get_current_token() -> Result<String, String> {
    let config = read_data_config().map_err(|e| e.to_string())?;
    Ok(config.api_token)
}

/// Подписаться на события смены голоса
#[allow(dead_code)]
pub async fn subscribe_voice_changes() -> Option<tokio::sync::watch::Receiver<Option<VoiceChangeEvent>>> {
    let channel = VOICE_CHANGE_CHANNEL.lock().await;
    channel.as_ref().map(|tx| tx.subscribe())
}
