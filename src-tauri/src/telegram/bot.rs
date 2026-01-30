use grammers_client::{types::Message, Client};
use grammers_tl_types::enums::{ReplyMarkup, InputPeer};
use grammers_session::updates::UpdatesLike;

use super::types::{
    ChatMessage, MediaAttachment, MenuButton, BotMenu, VariantInfo, SpeakerInfo, SpeakersParseResult,
    PresetButton, DataConfig, VoiceResult, SpeakerJsonInfo,
    VoiceRequestInfo, CachedAudioMetadata, CacheMetadata,
};
use super::client::TelegramClient;

pub const BOT_USERNAME: &str = "silero_voice_bot";

/// Ошибка бота
#[derive(Debug)]
pub enum BotError {
    ClientNotInitialized,
    Telegram(String),
    Io(String),
}

impl std::fmt::Display for BotError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            BotError::ClientNotInitialized => write!(f, "Client not initialized"),
            BotError::Telegram(msg) => write!(f, "Telegram error: {}", msg),
            BotError::Io(msg) => write!(f, "IO error: {}", msg),
        }
    }
}

impl std::error::Error for BotError {}

/// Отправить сообщение боту
pub async fn send_to_bot(client: &TelegramClient, text: String) -> Result<(), BotError> {
    let client_inner = client.client.lock().await;
    let client_inner = client_inner.as_ref().ok_or(BotError::ClientNotInitialized)?;

    println!("[BOT] Resolving bot username: {}", BOT_USERNAME);
    let bot = client_inner.resolve_username(BOT_USERNAME).await
        .map_err(|e| BotError::Telegram(e.to_string()))?
        .ok_or_else(|| BotError::Telegram("Bot not found".to_string()))?;

    println!("[BOT] Bot resolved: {:?}", bot);
    println!("[BOT] Sending message: {}", text);

    let result = client_inner.send_message(&bot, text).await
        .map_err(|e| BotError::Telegram(e.to_string()))?;

    println!("[BOT] Message sent result: {:?}", result);
    Ok(())
}

/// Получить историю чата с ботом (последние N сообщений)
pub async fn get_chat_history(client: &TelegramClient, limit: usize) -> Result<Vec<ChatMessage>, BotError> {
    let client_inner = client.client.lock().await;
    let client_inner = client_inner.as_ref().ok_or(BotError::ClientNotInitialized)?;

    println!("[BOT] Fetching chat history, limit: {}", limit);
    let bot = client_inner.resolve_username(BOT_USERNAME).await
        .map_err(|e| BotError::Telegram(e.to_string()))?
        .ok_or_else(|| BotError::Telegram("Bot not found".to_string()))?;

    println!("[BOT] Bot info: {:?}", bot);
    let mut messages = Vec::new();
    let mut iter = client_inner.iter_messages(&bot);

    loop {
        match iter.next().await {
            Ok(Some(msg)) => {
                println!("[BOT] === Raw message ===");
                println!("[BOT] Message ID: {:?}", msg.id());
                println!("[BOT] Message date: {:?}", msg.date());
                println!("[BOT] Message text: {:?}", msg.text());
                println!("[BOT] Message outgoing: {:?}", msg.outgoing());
                println!("[BOT] Message media: {:?}", msg.media());
                println!("[BOT] =================");

                let chat_msg = convert_message(&msg);
                messages.push(chat_msg);

                if messages.len() >= limit {
                    break;
                }
            }
            Ok(None) => {
                println!("[BOT] No more messages");
                break;
            }
            Err(e) => {
                eprintln!("[BOT] Error fetching message: {}", e);
                break;
            }
        }
    }

    messages.reverse();
    println!("[BOT] Total messages fetched: {}", messages.len());
    Ok(messages)
}

/// Скачать медиа файл
pub async fn download_media(
    client: &TelegramClient,
    file_id: String,
    dest_dir: String,
) -> Result<String, BotError> {
    let client_inner = client.client.lock().await;
    let client_inner = client_inner.as_ref().ok_or(BotError::ClientNotInitialized)?;

    println!("[BOT] Downloading media file_id: {}, dest_dir: {}", file_id, dest_dir);

    let bot = client_inner.resolve_username(BOT_USERNAME).await
        .map_err(|e| BotError::Telegram(e.to_string()))?
        .ok_or_else(|| BotError::Telegram("Bot not found".to_string()))?;

    let mut iter = client_inner.iter_messages(&bot);
    let mut msg_count = 0;
    loop {
        match iter.next().await {
            Ok(Some(msg)) => {
                msg_count += 1;
                if let Some(media) = msg.media() {
                    if let Some(id) = get_file_id_from_media(&media) {
                        if id == file_id {
                            println!("[BOT] Found media in message {} after checking {} messages", msg.id(), msg_count);
                            println!("[BOT] Media info: {:?}", media);
                            return download_message_media(client_inner, &msg, &dest_dir).await;
                        }
                    }
                }
            }
            Ok(None) => {
                println!("[BOT] Media not found after checking {} messages", msg_count);
                break;
            }
            Err(e) => {
                eprintln!("[BOT] Error iterating messages: {}", e);
                continue;
            }
        }
    }

    Err(BotError::Telegram("Media not found".to_string()))
}

async fn download_message_media(
    client: &Client,
    msg: &Message,
    dest_dir: &str,
) -> Result<String, BotError> {
    let media = msg.media().ok_or_else(|| BotError::Telegram("No media in message".to_string()))?;

    println!("[BOT] Starting download to directory: {}", dest_dir);

    std::fs::create_dir_all(dest_dir)
        .map_err(|e| BotError::Io(e.to_string()))?;

    let file_name = determine_file_name(&media)?;
    let dest_path = std::path::PathBuf::from(dest_dir).join(&file_name);

    println!("[BOT] Downloading to: {}", dest_path.display());

    client.download_media(&media, &dest_path).await
        .map_err(|e| BotError::Telegram(format!("Download failed: {}", e)))?;

    println!("[BOT] Download completed: {}", dest_path.display());
    Ok(dest_path.to_string_lossy().to_string())
}

fn determine_file_name(media: &grammers_client::types::Media) -> Result<String, BotError> {
    use grammers_client::types::Media::*;

    match media {
        Photo(_) => Ok(format!("photo_{}.jpg", chrono::Utc::now().timestamp())),
        Document(doc) => {
            let name = doc.name();
            if !name.is_empty() {
                Ok(name.to_string())
            } else {
                let mime = doc.mime_type().unwrap_or("application/octet-stream");
                let ext = mime_to_ext(mime);
                Ok(format!("document_{}.{}", chrono::Utc::now().timestamp(), ext))
            }
        }
        _ => Ok(format!("file_{}.dat", chrono::Utc::now().timestamp())),
    }
}

fn mime_to_ext(mime: &str) -> &str {
    match mime {
        "audio/ogg" => "ogg",
        "audio/mpeg" => "mp3",
        "audio/wav" => "wav",
        "image/jpeg" => "jpg",
        "image/png" => "png",
        "image/gif" => "gif",
        "video/mp4" => "mp4",
        _ => "dat",
    }
}

fn get_file_id_from_media(media: &grammers_client::types::Media) -> Option<String> {
    use grammers_client::types::Media::*;

    match media {
        Document(doc) => Some(doc.id().to_string()),
        Photo(photo) => Some(photo.id().to_string()),
        _ => None,
    }
}

fn convert_message(msg: &Message) -> ChatMessage {
    use grammers_client::types::Media;

    let text = msg.text();
    let has_text = !text.is_empty();

    let media = msg.media().map(|m| match m {
        Media::Document(doc) => {
            let mime = doc.mime_type().unwrap_or("");
            let is_voice = mime.starts_with("audio/");

            MediaAttachment {
                media_type: if is_voice { "voice".to_string() } else { "document".to_string() },
                file_id: doc.id().to_string(),
                file_name: if doc.name().is_empty() { None } else { Some(doc.name().to_string()) },
                duration: doc.duration().map(|d| d as i32),
                mime_type: if mime.is_empty() { None } else { Some(mime.to_string()) },
                local_path: None,
            }
        }
        Media::Photo(photo) => MediaAttachment {
            media_type: "photo".to_string(),
            file_id: photo.id().to_string(),
            file_name: None,
            duration: None,
            mime_type: None,
            local_path: None,
        },
        _ => MediaAttachment {
            media_type: "unknown".to_string(),
            file_id: "".to_string(),
            file_name: None,
            duration: None,
            mime_type: None,
            local_path: None,
        },
    });

    ChatMessage {
        id: msg.id(),
        text: if has_text { Some(text.to_string()) } else { None },
        from_bot: !msg.outgoing(),
        timestamp: msg.date().timestamp(),
        media,
    }
}

pub fn get_app_media_dir() -> Result<String, BotError> {
    let mut path = std::env::current_dir().map_err(|e| BotError::Io(e.to_string()))?;
    path.push("media");
    Ok(path.to_string_lossy().to_string())
}

/// Запустить непрерывный цикл получения обновлений и вывода меню в консоль
/// Эта функция блокирует выполнение и будет работать бесконечно до остановки
pub async fn receive_updates_loop(client: &TelegramClient) -> Result<(), BotError> {
    use tokio::sync::mpsc::UnboundedReceiver;

    // Для цикла мы будем каждый раз заново получать блокировку
    loop {
        let updates = {
            let mut updates_opt = client.updates.lock().await;
            let updates: &mut UnboundedReceiver<UpdatesLike> = updates_opt.as_mut()
                .ok_or(BotError::ClientNotInitialized)?;

            // Получаем одно обновление с таймаутом
            match tokio::time::timeout(
                tokio::time::Duration::from_secs(5),
                updates.recv()
            ).await {
                Ok(Some(update)) => update,
                Ok(None) => {
                    println!("[MENU LOOP] Channel closed, stopping...");
                    break;
                }
                Err(_) => {
                    // Таймаут - продолжаем
                    continue;
                }
            }
        };

        // Обрабатываем обновление вне блокировки
        process_updates_like(updates);
    }

    Ok(())
}

/// Обработать UpdatesLike (вынесено для использования вне блокировки)
fn process_updates_like(update_like: UpdatesLike) {
    println!("[MENU LOOP] Received update: {:?}", update_like);

    // UpdatesLike может содержать разные типы обновлений
    match update_like {
        UpdatesLike::Updates(updates_enum) => {
            // Выводим структуру Updates для отладки
            println!("[MENU LOOP] Updates: {:?}", updates_enum);

            // Извлекаем обновления из Updates
            match updates_enum {
                grammers_tl_types::enums::Updates::Updates(u) => {
                    for update in u.updates.iter() {
                        process_update_tl(update);
                    }
                }
                _ => {
                    println!("[MENU LOOP] Other Updates variant: {:?}", std::mem::discriminant(&updates_enum));
                }
            }
        }
        UpdatesLike::ShortSentMessage { request, update } => {
            println!("[MENU LOOP] ShortSentMessage: request={:?}, update={:?}", request, update);
        }
        UpdatesLike::AffectedMessages(affected) => {
            println!("[MENU LOOP] AffectedMessages: {:?}", affected);
        }
        UpdatesLike::InvitedUsers(invited) => {
            println!("[MENU LOOP] InvitedUsers: {:?}", invited);
        }
    }
}

/// Получить следующее обновление от Telegram и вывести меню в консоль
pub async fn receive_updates_with_menu(client: &TelegramClient) -> Result<(), BotError> {
    use tokio::sync::mpsc::UnboundedReceiver;

    let mut updates_opt = client.updates.lock().await;
    let updates: &mut UnboundedReceiver<UpdatesLike> = updates_opt.as_mut()
        .ok_or(BotError::ClientNotInitialized)?;

    println!("[MENU] Waiting for updates...");

    // Получаем следующее обновление из канала (возвращает Option)
    if let Some(update_like) = updates.recv().await {
        println!("[MENU] Received update: {:?}", update_like);

        // UpdatesLike может содержать разные типы обновлений
        match update_like {
            UpdatesLike::Updates(updates_enum) => {
                // Выводим структуру Updates для отладки
                println!("[MENU] Updates: {:?}", updates_enum);

                // Извлекаем обновления из Updates
                match updates_enum {
                    grammers_tl_types::enums::Updates::Updates(u) => {
                        for update in u.updates.iter() {
                            process_update_tl(update);
                        }
                    }
                    _ => {
                        println!("[MENU] Other Updates variant: {:?}", std::mem::discriminant(&updates_enum));
                    }
                }
            }
            UpdatesLike::ShortSentMessage { request, update } => {
                println!("[MENU] ShortSentMessage: request={:?}, update={:?}", request, update);
            }
            UpdatesLike::AffectedMessages(affected) => {
                println!("[MENU] AffectedMessages: {:?}", affected);
            }
            UpdatesLike::InvitedUsers(invited) => {
                println!("[MENU] InvitedUsers: {:?}", invited);
            }
        }
    } else {
        println!("[MENU] No update available (channel closed)");
    }

    Ok(())
}

/// Обработать одно обновление (используя TL типы)
fn process_update_tl(update: &grammers_tl_types::enums::Update) {
    println!("[MENU] Processing TL update: {:?}", update);

    // Используем TL тип напрямую
    match update {
        grammers_tl_types::enums::Update::NewMessage(msg) => {
            println!("[MENU] === NEW MESSAGE (TL) ===");

            // Пытаемся извлечь reply_markup из сообщения
            // Message - это enum, нужно его развернуть
            match &msg.message {
                grammers_tl_types::enums::Message::Message(m) => {
                    println!("[MENU] Message data: {:?}", m);
                    if let Some(reply_markup) = &m.reply_markup {
                        print_menu_info(reply_markup);
                    } else {
                        println!("[MENU] No reply_markup in Message::Message");
                    }
                }
                _ => {
                    println!("[MENU] Other Message variant: {:?}", std::mem::discriminant(&msg.message));
                    println!("[MENU] Full message: {:?}", msg.message);
                }
            }

            println!("[MENU] ===================");
        }
        grammers_tl_types::enums::Update::NewChannelMessage(msg) => {
            println!("[MENU] === NEW CHANNEL MESSAGE ===");

            // Пытаемся извлечь reply_markup из сообщения
            match &msg.message {
                grammers_tl_types::enums::Message::Message(m) => {
                    println!("[MENU] Message data: {:?}", m);
                    if let Some(reply_markup) = &m.reply_markup {
                        print_menu_info(reply_markup);
                    } else {
                        println!("[MENU] No reply_markup in Message::Message");
                    }
                }
                _ => {
                    println!("[MENU] Other Message variant: {:?}", std::mem::discriminant(&msg.message));
                    println!("[MENU] Full message: {:?}", msg.message);
                }
            }

            println!("[MENU] ===================");
        }
        _ => {
            println!("[MENU] Other update type: {:?}", std::mem::discriminant(update));
        }
    }
}

/// Вывести информацию о меню в консоль
fn print_menu_info(reply_markup: &ReplyMarkup) {
    println!("[MENU] === REPLY MARKUP ===");
    println!("[MENU] Raw debug: {:?}", reply_markup);

    match reply_markup {
        ReplyMarkup::ReplyInlineMarkup(markup) => {
            println!("[MENU] Type: InlineKeyboard");
            println!("[MENU] Rows: {}", markup.rows.len());

            for (row_idx, row) in markup.rows.iter().enumerate() {
                println!("[MENU]   Row {}: {:?}", row_idx, row);
            }
        }
        ReplyMarkup::ReplyKeyboardMarkup(markup) => {
            println!("[MENU] Type: ReplyKeyboardMarkup");
            println!("[MENU] Resize: {:?}", markup.resize);
            println!("[MENU] SingleUse: {:?}", markup.single_use);
            println!("[MENU] Selective: {:?}", markup.selective);
            println!("[MENU] Rows: {}", markup.rows.len());

            for (row_idx, row) in markup.rows.iter().enumerate() {
                println!("[MENU]   Row {}: {:?}", row_idx, row);
            }
        }
        ReplyMarkup::ReplyKeyboardForceReply(force_reply) => {
            println!("[MENU] Type: ForceReply");
            println!("[MENU] SingleUse: {:?}", force_reply.single_use);
            println!("[MENU] Selective: {:?}", force_reply.selective);
        }
        ReplyMarkup::ReplyKeyboardHide(hide) => {
            println!("[MENU] Type: KeyboardHide");
            println!("[MENU] Selective: {:?}", hide.selective);
        }
    }

    println!("[MENU] ======================");
}

/// Преобразовать ReplyMarkup в BotMenu с указанием msg_id для кнопок
pub fn parse_reply_markup_to_menu_with_msg_id(reply_markup: &ReplyMarkup, msg_id: i32) -> Option<BotMenu> {
    println!("[PARSE MARKUP] Parsing with msg_id={}, markup type: {:?}", msg_id, std::mem::discriminant(reply_markup));

    match reply_markup {
        ReplyMarkup::ReplyInlineMarkup(markup) => {
            println!("[PARSE MARKUP] ReplyInlineMarkup with {} rows", markup.rows.len());
            let rows: Vec<Vec<MenuButton>> = markup.rows.iter().map(|row| {
                // KeyboardButtonRow::Row - единственный вариант
                let r = match row {
                    grammers_tl_types::enums::KeyboardButtonRow::Row(r) => r,
                };
                r.buttons.iter().map(|btn| {
                            match btn {
                                grammers_tl_types::enums::KeyboardButton::Url(b) => MenuButton {
                                    text: b.text.clone(),
                                    data: Some(b.url.clone()),
                                    msg_id: Some(msg_id),
                                },
                                grammers_tl_types::enums::KeyboardButton::Callback(b) => {
                                    let data_str = Some(String::from_utf8_lossy(&b.data).to_string());
                                    MenuButton {
                                        text: b.text.clone(),
                                        data: data_str,
                                        msg_id: Some(msg_id),
                                    }
                                },
                                grammers_tl_types::enums::KeyboardButton::RequestPhone(b) => MenuButton {
                                    text: b.text.clone(),
                                    data: None,
                                    msg_id: Some(msg_id),
                                },
                                grammers_tl_types::enums::KeyboardButton::RequestGeoLocation(b) => MenuButton {
                                    text: b.text.clone(),
                                    data: None,
                                    msg_id: Some(msg_id),
                                },
                                grammers_tl_types::enums::KeyboardButton::RequestPoll(b) => MenuButton {
                                    text: b.text.clone(),
                                    data: None,
                                    msg_id: Some(msg_id),
                                },
                                grammers_tl_types::enums::KeyboardButton::Button(b) => MenuButton {
                                    text: b.text.clone(),
                                    data: None,
                                    msg_id: Some(msg_id),
                                },
                                grammers_tl_types::enums::KeyboardButton::RequestPeer(b) => MenuButton {
                                    text: b.text.clone(),
                                    data: None,
                                    msg_id: Some(msg_id),
                                },
                                grammers_tl_types::enums::KeyboardButton::WebView(b) => MenuButton {
                                    text: b.text.clone(),
                                    data: None,
                                    msg_id: Some(msg_id),
                                },
                                grammers_tl_types::enums::KeyboardButton::SwitchInline(b) => MenuButton {
                                    text: b.text.clone(),
                                    data: None,
                                    msg_id: Some(msg_id),
                                },
                                _ => MenuButton {
                                    text: "".to_string(),
                                    data: None,
                                    msg_id: Some(msg_id),
                                },
                            }
                        }).collect()
            }).collect();

            Some(BotMenu { rows })
        }
        ReplyMarkup::ReplyKeyboardMarkup(markup) => {
            let rows: Vec<Vec<MenuButton>> = markup.rows.iter().map(|row| {
                let r = match row {
                    grammers_tl_types::enums::KeyboardButtonRow::Row(r) => r,
                };
                r.buttons.iter().map(|btn| {
                    match btn {
                        grammers_tl_types::enums::KeyboardButton::Url(b) => MenuButton {
                            text: b.text.clone(),
                            data: Some(b.url.clone()),
                            msg_id: Some(msg_id),
                        },
                        grammers_tl_types::enums::KeyboardButton::Button(b) => MenuButton {
                            text: b.text.clone(),
                            data: None,
                            msg_id: Some(msg_id),
                        },
                        _ => MenuButton {
                            text: "".to_string(),
                            data: None,
                            msg_id: Some(msg_id),
                        },
                    }
                }).collect()
            }).collect();

            println!("[PARSE MARKUP] Parsed {} rows successfully", rows.len());
            Some(BotMenu { rows })
        }
        other => {
            println!("[PARSE MARKUP] Unsupported markup type: {:?}", std::mem::discriminant(other));
            None
        }
    }
}

/// Проверить является ли строка разделителем (пустой)
pub fn is_separator_row(row: &[MenuButton]) -> bool {
    row.is_empty() || row.iter().all(|b| b.text.trim().is_empty())
}

/// Парсит главное меню /speaker и возвращает список кнопок до пустой строки
/// Пропускает первую кнопку (обычно это не голос, а какая-то другая команда)
pub fn parse_main_menu(menu: &BotMenu) -> Vec<MenuButton> {
    let mut buttons = Vec::new();

    println!("[PARSE MAIN MENU] Total rows: {}", menu.rows.len());

    for (row_idx, row) in menu.rows.iter().enumerate() {
        println!("[PARSE MAIN MENU] Row {}: {} buttons", row_idx, row.len());

        // Проверяем на разделитель
        if is_separator_row(row) {
            println!("[PARSE MAIN MENU] Found separator at row {}, stopping", row_idx);
            break;
        }

        // Добавляем все кнопки из строки
        for (btn_idx, btn) in row.iter().enumerate() {
            println!("[PARSE MAIN MENU]   Button {}: text='{}', data={:?}", btn_idx, btn.text, btn.data);
            if !btn.text.trim().is_empty() {
                buttons.push(btn.clone());
            }
        }
    }

    // Пропускаем первую кнопку (индекс 0)
    if buttons.len() > 1 {
        let first = buttons.remove(0);
        println!("[PARSE MAIN MENU] Skipping first button: '{}'", first.text);
    }

    println!("[PARSE MAIN MENU] Result: {} speaker buttons", buttons.len());
    buttons
}

/// Извлечь последнюю часть из кода кнопки (последний сегмент после "-")
/// Пример: "speaker_set-tts-miside-default-mita" -> "mita"
fn extract_code_from_callback(callback_data: &str) -> String {
    callback_data
        .rsplit('-')
        .next()
        .unwrap_or(callback_data)
        .to_string()
}

/// Парсит подменю голоса и извлекает варианты
/// Пропускает первую кнопку и 7 последних кнопок
/// Возвращает Vec<VariantInfo> с заполненным code (callback_data) и name
pub fn parse_speaker_variants_menu(menu: &BotMenu) -> Vec<VariantInfo> {
    let mut all_buttons: Vec<(String, Option<String>)> = Vec::new();
    println!("[PARSE VARIANTS] Total rows: {}", menu.rows.len());

    // Собираем все кнопки в один список (text, callback_data)
    for (row_idx, row) in menu.rows.iter().enumerate() {
        for (btn_idx, button) in row.iter().enumerate() {
            if !button.text.trim().is_empty() {
                println!("[PARSE VARIANTS] Row {} Button {}: text='{}', data={:?}",
                    row_idx, btn_idx, button.text, button.data);
                all_buttons.push((button.text.clone(), button.data.clone()));
            }
        }
    }

    println!("[PARSE VARIANTS] Total buttons before filtering: {}", all_buttons.len());

    // Пропускаем первую кнопку и 7 последних
    let total = all_buttons.len();
    if total <= 8 {
        println!("[PARSE VARIANTS] Not enough buttons to filter (need >8), using all");
    } else {
        let end = total.saturating_sub(7);
        all_buttons = all_buttons[1..end].to_vec();
        println!("[PARSE VARIANTS] After filtering (skip first, skip 7 last): {} buttons", all_buttons.len());
    }

    // Создаем Vec<VariantInfo> с code и name
    let variants: Vec<VariantInfo> = all_buttons
        .into_iter()
        .filter_map(|(text, data)| {
            let callback_data = data?;
            if callback_data.is_empty() {
                println!("[PARSE VARIANTS] Skipping button with empty code, text='{}'", text);
                return None;
            }
            let code = extract_code_from_callback(&callback_data);
            println!("[PARSE VARIANTS] Callback: '{}' -> Code: '{}', Name: '{}'", callback_data, code, text);
            Some(VariantInfo { code, name: text })
        })
        .collect();

    println!("[PARSE VARIANTS] Result: {} variants", variants.len());
    variants
}

/// Таймаут по умолчанию для ожидания ответа от бота
const DEFAULT_TIMEOUT_SECS: u64 = 10;

/// Отправить команду боту и дождаться ответа с меню
pub async fn send_command_and_wait_menu(
    client: &TelegramClient,
    command: &str,
) -> Result<(BotMenu, i32), BotError> {
    send_command_and_wait_menu_with_timeout(client, command, DEFAULT_TIMEOUT_SECS).await
}

/// Отправить команду боту и дождаться ответа с меню (с кастомным таймаутом)
pub async fn send_command_and_wait_menu_with_timeout(
    client: &TelegramClient,
    command: &str,
    timeout_secs: u64,
) -> Result<(BotMenu, i32), BotError> {
    use tokio::sync::mpsc::UnboundedReceiver;

    println!("[SEND CMD] Sending command: {}", command);

    // Отправляем команду
    send_to_bot(client, command.to_string()).await?;

    println!("[SEND CMD] Command sent, waiting for menu response...");

    // Получаем канал обновлений
    let mut updates_opt = client.updates.lock().await;
    let updates: &mut UnboundedReceiver<UpdatesLike> = updates_opt.as_mut()
        .ok_or(BotError::ClientNotInitialized)?;

    // Ждем ответ с таймаутом
    let timeout_duration = tokio::time::Duration::from_secs(timeout_secs);
    let start_time = std::time::Instant::now();

    loop {
        let elapsed = start_time.elapsed();
        if elapsed >= timeout_duration {
            return Err(BotError::Telegram(format!("Timeout waiting for menu response after {} seconds", timeout_secs)));
        }

        let remaining = timeout_duration.saturating_sub(elapsed);

        match tokio::time::timeout(remaining, updates.recv()).await {
            Ok(Some(update_like)) => {
                println!("[SEND CMD] Received update: {:?}", update_like);

                // Проверяем обновление на наличие inline меню
                if let Some((menu, msg_id)) = extract_menu_from_update(&update_like) {
                    println!("[SEND CMD] Found menu in update! msg_id={}, rows={}", msg_id, menu.rows.len());

                    // Проверяем - это inline меню или обычная клавиатура?
                    // ReplyKeyboardMarkup обычно имеет 1 строку с кнопками
                    // ReplyInlineMarkup со спикерами имеет много строк
                    if menu.rows.len() >= 2 {
                        println!("[SEND CMD] This looks like inline menu (>=2 rows), returning");
                        return Ok((menu, msg_id));
                    } else {
                        println!("[SEND CMD] This looks like reply keyboard (only {} row), waiting for inline menu...", menu.rows.len());
                        // Продолжаем ждать inline меню
                    }
                }
            }
            Ok(None) => {
                return Err(BotError::Telegram("Updates channel closed".to_string()));
            }
            Err(_) => {
                // Таймаут этого цикла - продолжаем
                continue;
            }
        }
    }
}

/// Извлечь меню из обновления
fn extract_menu_from_update(update_like: &UpdatesLike) -> Option<(BotMenu, i32)> {
    match update_like {
        UpdatesLike::Updates(updates_enum) => {
            match updates_enum {
                grammers_tl_types::enums::Updates::Updates(u) => {
                    for update in u.updates.iter() {
                        if let Some((menu, msg_id)) = extract_menu_from_update_tl(update) {
                            return Some((menu, msg_id));
                        }
                    }
                }
                grammers_tl_types::enums::Updates::UpdateShort(u) => {
                    if let Some((menu, msg_id)) = extract_menu_from_update_tl(&u.update) {
                        return Some((menu, msg_id));
                    }
                }
                _ => {}
            }
        }
        _ => {}
    }
    None
}

/// Извлечь меню из TL обновления
fn extract_menu_from_update_tl(update: &grammers_tl_types::enums::Update) -> Option<(BotMenu, i32)> {
    println!("[EXTRACT MENU] Processing update: {:?}", std::mem::discriminant(update));

    match update {
        grammers_tl_types::enums::Update::NewMessage(msg) => {
            match &msg.message {
                grammers_tl_types::enums::Message::Message(m) => {
                    println!("[EXTRACT MENU] Message::Message - id={}, has_reply_markup={}", m.id, m.reply_markup.is_some());
                    if let Some(reply_markup) = &m.reply_markup {
                        println!("[EXTRACT MENU] Found reply_markup: {:?}", std::mem::discriminant(reply_markup));
                        if let Some(menu) = parse_reply_markup_to_menu_with_msg_id(reply_markup, m.id) {
                            println!("[EXTRACT MENU] Successfully parsed menu!");
                            return Some((menu, m.id));
                        }
                    } else {
                        println!("[EXTRACT MENU] No reply_markup in message");
                    }
                }
                other => {
                    println!("[EXTRACT MENU] Other message variant: {:?}", std::mem::discriminant(other));
                }
            }
        }
        grammers_tl_types::enums::Update::NewChannelMessage(msg) => {
            match &msg.message {
                grammers_tl_types::enums::Message::Message(m) => {
                    println!("[EXTRACT MENU] Message::Message - id={}, has_reply_markup={}", m.id, m.reply_markup.is_some());
                    if let Some(reply_markup) = &m.reply_markup {
                        println!("[EXTRACT MENU] Found reply_markup: {:?}", std::mem::discriminant(reply_markup));
                        if let Some(menu) = parse_reply_markup_to_menu_with_msg_id(reply_markup, m.id) {
                            println!("[EXTRACT MENU] Successfully parsed menu!");
                            return Some((menu, m.id));
                        }
                    }
                }
                other => {
                    println!("[EXTRACT MENU] Other message variant: {:?}", std::mem::discriminant(other));
                }
            }
        }
        grammers_tl_types::enums::Update::EditMessage(msg) => {
            match &msg.message {
                grammers_tl_types::enums::Message::Message(m) => {
                    println!("[EXTRACT MENU] Message::Message - id={}, has_reply_markup={}", m.id, m.reply_markup.is_some());
                    if let Some(reply_markup) = &m.reply_markup {
                        println!("[EXTRACT MENU] Found reply_markup: {:?}", std::mem::discriminant(reply_markup));
                        if let Some(menu) = parse_reply_markup_to_menu_with_msg_id(reply_markup, m.id) {
                            println!("[EXTRACT MENU] Successfully parsed menu!");
                            return Some((menu, m.id));
                        }
                    }
                }
                other => {
                    println!("[EXTRACT MENU] Other message variant: {:?}", std::mem::discriminant(other));
                }
            }
        }
        other => {
            println!("[EXTRACT MENU] Other update type: {:?}", std::mem::discriminant(other));
        }
    }

    println!("[EXTRACT MENU] No menu found in this update");
    None
}

/// Нажать на inline кнопку меню по callback_data
/// Возвращает новое меню после нажатия и новый msg_id
pub async fn press_menu_button(
    client: &TelegramClient,
    callback_data: &str,
    msg_id: i32,
) -> Result<(BotMenu, i32), BotError> {
    use tokio::sync::mpsc::UnboundedReceiver;
    use grammers_tl_types::functions::messages;
    use grammers_session::defs::PeerRef;

    println!("[PRESS BTN] Pressing button with callback_data: {}, msg_id: {}", callback_data, msg_id);

    let client_inner = client.client.lock().await;
    let client_inner = client_inner.as_ref().ok_or(BotError::ClientNotInitialized)?;

    // Разрешаем бота
    let bot = client_inner.resolve_username(BOT_USERNAME).await
        .map_err(|e| BotError::Telegram(e.to_string()))?
        .ok_or_else(|| BotError::Telegram("Bot not found".to_string()))?;

    // Создаем InputPeer через PeerRef
    let bot_peer_ref = PeerRef::from(&bot);
    let bot_peer: InputPeer = bot_peer_ref.into();

    println!("[PRESS BTN] Bot peer: {:?}", bot_peer);

    // Преобразуем callback_data в байты
    let data_bytes = callback_data.as_bytes().to_vec();

    // Отправляем запрос на нажатие кнопки
    let request = messages::GetBotCallbackAnswer {
        peer: bot_peer,
        msg_id,
        data: Some(data_bytes),
        game: false,
        password: None,
    };

    println!("[PRESS BTN] Sending GetBotCallbackAnswer request...");

    let _result = client_inner.invoke(&request).await
        .map_err(|e| BotError::Telegram(format!("Failed to press button: {}", e)))?;

    println!("[PRESS BTN] Button pressed, waiting for new menu...");

    // Отпускаем блокировку клиента перед ожиданием ответа
    let _ = client_inner;

    // Ждем нового меню
    let mut updates_opt = client.updates.lock().await;
    let updates: &mut UnboundedReceiver<UpdatesLike> = updates_opt.as_mut()
        .ok_or(BotError::ClientNotInitialized)?;

    // Ждем ответ с таймаутом (обычно меню приходит быстро)
    let timeout_duration = tokio::time::Duration::from_secs(5);
    let start_time = std::time::Instant::now();

    loop {
        let elapsed = start_time.elapsed();
        if elapsed >= timeout_duration {
            return Err(BotError::Telegram("Timeout waiting for menu after button press".to_string()));
        }

        let remaining = timeout_duration.saturating_sub(elapsed);

        match tokio::time::timeout(remaining, updates.recv()).await {
            Ok(Some(update_like)) => {
                println!("[PRESS BTN] Received update: {:?}", update_like);

                // Проверяем обновление на наличие меню
                if let Some((menu, new_msg_id)) = extract_menu_from_update(&update_like) {
                    println!("[PRESS BTN] Found new menu after button press! new_msg_id={}", new_msg_id);
                    return Ok((menu, new_msg_id));
                }
            }
            Ok(None) => {
                return Err(BotError::Telegram("Updates channel closed".to_string()));
            }
            Err(_) => {
                // Таймаут этого цикла - продолжаем
                continue;
            }
        }
    }
}

/// Сохранить текущий прогресс парсинга в JSON файл
fn save_speakers_progress(speakers: &[SpeakerInfo], output_path: &str) -> Result<(), BotError> {
    let json = serde_json::to_string_pretty(speakers)
        .map_err(|e| BotError::Io(format!("Failed to serialize JSON: {}", e)))?;

    println!("[PARSE ALL] Saving progress ({} speakers) to file: {}", speakers.len(), output_path);

    // Убедимся что директория существует
    if let Some(parent) = std::path::Path::new(output_path).parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| BotError::Io(format!("Failed to create directory: {}", e)))?;
    }

    std::fs::write(output_path, json)
        .map_err(|e| BotError::Io(format!("Failed to write file: {}", e)))?;

    println!("[PARSE ALL] Progress saved successfully!");
    Ok(())
}

/// Полностью распарсить все speakers и сохранить в файл
pub async fn parse_all_speakers(
    client: &TelegramClient,
    output_path: &str,
) -> Result<SpeakersParseResult, BotError> {
    println!("[PARSE ALL] Starting speakers parsing to: {}", output_path);

    let mut all_speakers: Vec<SpeakerInfo> = Vec::new();
    let mut errors: Vec<String> = Vec::new();

    // 1. Отправляем /speaker и получаем главное меню
    let (main_menu, _msg_id) = send_command_and_wait_menu(client, "/speaker").await
        .map_err(|e| {
            println!("[PARSE ALL] Failed to get main menu: {}", e);
            BotError::Telegram(format!("Failed to get /speaker menu: {}", e))
        })?;

    println!("[PARSE ALL] Got main menu");

    // 2. Парсим кнопки языков
    let speaker_buttons = parse_main_menu(&main_menu);
    println!("[PARSE ALL] Found {} speaker buttons to process", speaker_buttons.len());

    if speaker_buttons.is_empty() {
        println!("[PARSE ALL] No speaker buttons found!");
        return Ok(SpeakersParseResult {
            success: false,
            message: "No speakers found in menu".to_string(),
            speakers_count: 0,
            file_path: None,
            errors,
        });
    }

    // 3. Для каждой кнопки нажимаем и получаем варианты
    // После каждого возвращения в меню нужно заново получить кнопки с актуальным msg_id
    let mut current_menu = main_menu;

    for idx in 0..speaker_buttons.len() {
        // Заново парсим кнопки из актуального меню
        let current_speaker_buttons = parse_main_menu(&current_menu);

        let button = match current_speaker_buttons.get(idx) {
            Some(b) => b,
            None => {
                let err = format!("Button {} not found in current menu", idx);
                println!("[PARSE ALL] ERROR: {}", err);
                continue;
            }
        };

        let speaker_name = button.text.clone();
        println!("[PARSE ALL] Processing speaker {}/{}: '{}'", idx + 1, speaker_buttons.len(), speaker_name);

        // Нажимаем на кнопку
        let callback_data = button.data.as_ref().ok_or_else(|| {
            let err = format!("No callback_data for speaker: {}", speaker_name);
            println!("[PARSE ALL] ERROR: {}", err);
            BotError::Telegram(err.clone())
        })?;
        let msg_id = button.msg_id.ok_or_else(|| {
            let err = format!("No msg_id for speaker: {}", speaker_name);
            println!("[PARSE ALL] ERROR: {}", err);
            BotError::Telegram(err.clone())
        })?;

        match press_menu_button(client, callback_data, msg_id).await {
            Ok((variants_menu, _)) => {
                println!("[PARSE ALL] Got variants menu for '{}'", speaker_name);

                // Пауза 5 секунд после нажатия кнопки
                tokio::time::sleep(tokio::time::Duration::from_secs(5)).await;

                // Парсим варианты
                let variants = parse_speaker_variants_menu(&variants_menu);

                if variants.is_empty() {
                    let err = format!("No variants found for speaker: {}", speaker_name);
                    println!("[PARSE ALL] WARNING: {}", err);
                    errors.push(err);
                } else {
                    println!("[PARSE ALL] Found {} variants for '{}': {:?}", variants.len(), speaker_name, variants);

                    all_speakers.push(SpeakerInfo {
                        code: callback_data.to_string(),
                        name: speaker_name.clone(),
                        variants,
                    });

                    // Сохраняем после каждого спикера
                    save_speakers_progress(&all_speakers, output_path)?;
                }

                // Возвращаемся в главное меню и обновляем кнопки с новым msg_id
                match send_command_and_wait_menu(client, "/speaker").await {
                    Ok((new_menu, _new_msg_id)) => {
                        println!("[PARSE ALL] Returned to main menu");
                        current_menu = new_menu;
                    }
                    Err(BotError::Telegram(msg)) if msg.contains("Timeout") || msg.contains("Слишком много запросов") => {
                        println!("[PARSE ALL] Rate limit detected, sleeping 15 seconds...");
                        tokio::time::sleep(tokio::time::Duration::from_secs(15)).await;
                        // Повторяем попытку
                        match send_command_and_wait_menu(client, "/speaker").await {
                            Ok((new_menu, _new_msg_id)) => {
                                println!("[PARSE ALL] Returned to main menu after retry");
                                current_menu = new_menu;
                            }
                            Err(e) => {
                                let err = format!("Failed to return to main menu after '{}': {}", speaker_name, e);
                                println!("[PARSE ALL] ERROR: {}", err);
                                errors.push(err);
                                break;
                            }
                        }
                    }
                    Err(e) => {
                        let err = format!("Failed to return to main menu after '{}': {}", speaker_name, e);
                        println!("[PARSE ALL] ERROR: {}", err);
                        errors.push(err);
                        break;
                    }
                }
            }
            Err(BotError::Telegram(msg)) if msg.contains("Слишком много запросов") || msg.contains("DATA_INVALID") => {
                println!("[PARSE ALL] Rate limit detected, sleeping 15 seconds...");
                tokio::time::sleep(tokio::time::Duration::from_secs(15)).await;
                // Повторяем попытку для текущего спикера
                match press_menu_button(client, callback_data, msg_id).await {
                    Ok((variants_menu, _)) => {
                        println!("[PARSE ALL] Got variants menu for '{}' after retry", speaker_name);

                        tokio::time::sleep(tokio::time::Duration::from_secs(5)).await;

                        let variants = parse_speaker_variants_menu(&variants_menu);

                        if !variants.is_empty() {
                            println!("[PARSE ALL] Found {} variants for '{}': {:?}", variants.len(), speaker_name, variants);
                            all_speakers.push(SpeakerInfo {
                                code: callback_data.to_string(),
                                name: speaker_name.clone(),
                                variants,
                            });

                            // Сохраняем после каждого спикера
                            save_speakers_progress(&all_speakers, output_path)?;
                        }

                        match send_command_and_wait_menu(client, "/speaker").await {
                            Ok((new_menu, _new_msg_id)) => {
                                println!("[PARSE ALL] Returned to main menu");
                                current_menu = new_menu;
                            }
                            Err(e) => {
                                errors.push(format!("Failed to return to main menu after '{}': {}", speaker_name, e));
                                break;
                            }
                        }
                    }
                    Err(e) => {
                        errors.push(format!("Failed to get variants for '{}' after retry: {}", speaker_name, e));
                        continue;
                    }
                }
            }
            Err(e) => {
                let err = format!("Failed to get variants for '{}': {}", speaker_name, e);
                println!("[PARSE ALL] ERROR: {}", err);
                errors.push(err);
                continue;
            }
        }
    }

    println!("[PARSE ALL] Parsing complete. Total speakers parsed: {}", all_speakers.len());

    // 4. Сохраняем в JSON файл
    if all_speakers.is_empty() {
        println!("[PARSE ALL] No speakers to save!");
        return Ok(SpeakersParseResult {
            success: false,
            message: "No speakers were successfully parsed".to_string(),
            speakers_count: 0,
            file_path: None,
            errors,
        });
    }

    // Финальное сохранение
    save_speakers_progress(&all_speakers, output_path)?;

    let success = !all_speakers.is_empty();
    let message = if errors.is_empty() {
        format!("Successfully parsed {} speakers", all_speakers.len())
    } else {
        format!("Partial success: parsed {}/{} speakers with {} errors",
            all_speakers.len(),
            all_speakers.len() + errors.len(),
            errors.len())
    };

    Ok(SpeakersParseResult {
        success,
        message,
        speakers_count: all_speakers.len(),
        file_path: Some(output_path.to_string()),
        errors,
    })
}

// =============================================================================
// NEW UI: Data Persistence and Voice Handling
// =============================================================================

/// Получить путь к data.json рядом с исполняемым файлом
fn get_data_config_path() -> Result<std::path::PathBuf, BotError> {
    Ok(get_app_data_dir()?.join("data.json"))
}

/// Прочитать конфигурацию из data.json
pub fn read_data_config() -> Result<DataConfig, BotError> {
    let path = get_data_config_path()?;

    if !path.exists() {
        println!("[DATA] data.json not found, creating default");
        let default = DataConfig::default();
        save_data_config(&default)?;
        return Ok(default);
    }

    println!("[DATA] Reading config from: {:?}", path);
    let content = std::fs::read_to_string(&path)
        .map_err(|e| BotError::Io(format!("Failed to read data.json: {}", e)))?;

    let config: DataConfig = serde_json::from_str(&content)
        .map_err(|e| BotError::Io(format!("Failed to parse data.json: {}", e)))?;

    println!("[DATA] Loaded {} presets, last_variant: {:?}",
        config.buttons.len(), config.last_variant);
    Ok(config)
}

/// Сохранить конфигурацию в data.json
pub fn save_data_config(config: &DataConfig) -> Result<(), BotError> {
    let path = get_data_config_path()?;

    println!("[DATA] Saving config to: {:?}", path);
    let content = serde_json::to_string_pretty(config)
        .map_err(|e| BotError::Io(format!("Failed to serialize config: {}", e)))?;

    std::fs::write(&path, content)
        .map_err(|e| BotError::Io(format!("Failed to write data.json: {}", e)))?;

    println!("[DATA] Config saved successfully");
    Ok(())
}

/// Добавить пресет в конфигурацию
pub fn add_preset(speaker_name: String, variant_key: String, variant_name: String) -> Result<(), BotError> {
    let mut config = read_data_config()?;

    let preset = PresetButton {
        speaker_name,
        variant_key: variant_key.clone(),
        variant_name,
    };

    config.buttons.push(preset);
    config.last_variant = Some(variant_key);
    save_data_config(&config)?;

    println!("[DATA] Preset added, total presets: {}", config.buttons.len());
    Ok(())
}

/// Удалить пресет по индексу
pub fn remove_preset(index: usize) -> Result<(), BotError> {
    let mut config = read_data_config()?;

    if index >= config.buttons.len() {
        return Err(BotError::Io(format!("Preset index {} out of bounds", index)));
    }

    config.buttons.remove(index);
    save_data_config(&config)?;

    println!("[DATA] Preset removed at index {}, remaining: {}", index, config.buttons.len());
    Ok(())
}

/// Обновить last_variant в конфигурации
pub fn update_last_variant(variant_key: String) -> Result<(), BotError> {
    let mut config = read_data_config()?;
    config.last_variant = Some(variant_key);
    save_data_config(&config)?;

    println!("[DATA] Last variant updated to: {:?}", config.last_variant);
    Ok(())
}

/// Получить путь к директории данных приложения
/// Windows: %APPDATA%\silero-tts-tgbot-view
/// Linux/macOS: ~/.local/share/silero-tts-tgbot-view
pub fn get_app_data_dir() -> Result<std::path::PathBuf, BotError> {
    let path = if cfg!(target_os = "windows") {
        // Windows: %APPDATA%\silero-tts-tgbot-view
        let appdata = std::env::var("APPDATA")
            .map_err(|e| BotError::Io(format!("Failed to get APPDATA: {}", e)))?;
        std::path::PathBuf::from(appdata).join("silero-tts-tgbot-view")
    } else if cfg!(target_os = "macos") {
        // macOS: ~/Library/Application Support/silero-tts-tgbot-view
        let home = std::env::var("HOME")
            .map_err(|e| BotError::Io(format!("Failed to get HOME: {}", e)))?;
        std::path::PathBuf::from(home).join("Library/Application Support/silero-tts-tgbot-view")
    } else {
        // Linux: ~/.local/share/silero-tts-tgbot-view (XDG Data Home)
        let home = std::env::var("HOME")
            .map_err(|e| BotError::Io(format!("Failed to get HOME: {}", e)))?;
        // Проверяем XDG_DATA_HOME, иначе используем ~/.local/share
        if let Ok(xdg_data) = std::env::var("XDG_DATA_HOME") {
            std::path::PathBuf::from(xdg_data).join("silero-tts-tgbot-view")
        } else {
            std::path::PathBuf::from(home).join(".local/share/silero-tts-tgbot-view")
        }
    };

    // Создаём директорию если не существует
    std::fs::create_dir_all(&path)
        .map_err(|e| BotError::Io(format!("Failed to create app data dir: {}", e)))?;

    Ok(path)
}

/// Получить путь к директории cache/
pub fn get_cache_dir() -> Result<String, BotError> {
    let cache_dir = get_app_data_dir()?
        .join("cache");

    // Создаём директорию если не существует
    std::fs::create_dir_all(&cache_dir)
        .map_err(|e| BotError::Io(format!("Failed to create cache dir: {}", e)))?;

    Ok(cache_dir.to_string_lossy().replace('\\', "/"))
}

/// Скачать голосовое сообщение в cache/ с сохранением метаданных
pub async fn download_voice_to_cache(
    client: &TelegramClient,
    file_id: String,
    msg_id: i32,
    voice_info: Option<&VoiceRequestInfo>,
    mime_type: &str,
) -> Result<(String, Option<CachedAudioMetadata>), BotError> {
    let cache_dir = get_cache_dir()?;

    println!("[VOICE] Downloading voice file_id={}, msg_id={}, mime={} to cache/{}", file_id, msg_id, mime_type, cache_dir);

    std::fs::create_dir_all(&cache_dir)
        .map_err(|e| BotError::Io(format!("Failed to create cache dir: {}", e)))?;

    // Определяем расширение по mime_type
    let extension = match mime_type {
        "audio/mpeg" => "mp3",
        "audio/ogg" => "ogg",
        _ => "ogg", // дефолт
    };

    // Имя файла: {timestamp}_{msg_id}.{ext}
    let timestamp = chrono::Utc::now().timestamp();
    let file_name = format!("{}_{}.{}", timestamp, msg_id, extension);

    // Используем формат пути с прямыми слешами для совместимости с convertFileSrc
    let dest_path_str = format!("{}/{}", cache_dir, file_name);

    // Для создания файла используем PathBuf
    let dest_path = std::path::PathBuf::from(&dest_path_str);

    // Находим сообщение с нужным file_id
    let client_inner = client.client.lock().await;
    let client_inner = client_inner.as_ref().ok_or(BotError::ClientNotInitialized)?;

    let bot = client_inner.resolve_username(BOT_USERNAME).await
        .map_err(|e| BotError::Telegram(e.to_string()))?
        .ok_or_else(|| BotError::Telegram("Bot not found".to_string()))?;

    let mut iter = client_inner.iter_messages(&bot);
    let mut msg_count = 0;
    loop {
        match iter.next().await {
            Ok(Some(msg)) => {
                msg_count += 1;
                if msg.id() == msg_id {
                    println!("[VOICE] Found message {} after checking {} messages", msg_id, msg_count);
                    if let Some(media) = msg.media() {
                        println!("[VOICE] Downloading to: {}", dest_path_str);
                        client_inner.download_media(&media, &dest_path).await
                            .map_err(|e| BotError::Telegram(format!("Download failed: {}", e)))?;
                        println!("[VOICE] Download completed: {}", dest_path_str);

                        // Сохранить метаданные если передана информация о голосе
                        let metadata = if let Some(voice) = voice_info {
                            let meta = CachedAudioMetadata {
                                speaker_code: voice.speaker_code.clone(),
                                speaker_name: voice.speaker_name.clone(),
                                variant_code: voice.variant_code.clone(),
                                variant_name: voice.variant_name.clone(),
                                msg_id,
                                file_id: file_id.clone(),
                                duration: None,  // TODO: можно получить из медиа
                                cached_at: timestamp,
                                text: Some(voice.text.clone()),
                            };

                            // Сохранить метаданные
                            if let Err(e) = save_cache_metadata(&cache_dir, &file_name, &meta).await {
                                eprintln!("[VOICE] Failed to save metadata: {}", e);
                            }

                            Some(meta)
                        } else {
                            None
                        };

                        return Ok((dest_path_str, metadata));
                    }
                }
            }
            Ok(None) => {
                println!("[VOICE] Message {} not found after checking {} messages", msg_id, msg_count);
                break;
            }
            Err(e) => {
                eprintln!("[VOICE] Error iterating messages: {}", e);
                continue;
            }
        }
    }

    Err(BotError::Telegram(format!("Message {} not found", msg_id)))
}

/// Ожидать голосовое сообщение от бота с таймаутом
pub async fn wait_for_voice_message(
    client: &TelegramClient,
    timeout_secs: u64,
) -> Result<VoiceResult, BotError> {
    wait_for_voice_message_with_text(client, timeout_secs, None).await
}

/// Ожидать голосовое сообщение от бота с таймаутом, с возможностью повторной отправки текста
/// Если text_to_retry указан и пришёл OGG, отправит /mp3 и повторит текст
pub async fn wait_for_voice_message_with_text(
    client: &TelegramClient,
    timeout_secs: u64,
    text_to_retry: Option<&str>,
) -> Result<VoiceResult, BotError> {
    use tokio::sync::mpsc::UnboundedReceiver;

    let mut text_to_retry = text_to_retry;
    let mut expecting_mp3 = false;
    let start_time = std::time::Instant::now();
    let total_timeout = std::time::Duration::from_secs(timeout_secs);

    loop {
        let mut updates_opt = client.updates.lock().await;
        let updates: &mut UnboundedReceiver<UpdatesLike> = updates_opt.as_mut()
            .ok_or(BotError::ClientNotInitialized)?;

        println!("[VOICE] Waiting for voice message (expecting_mp3: {})...", expecting_mp3);

        // Проверяем общий таймаут
        let elapsed = start_time.elapsed();
        if elapsed >= total_timeout {
            println!("[VOICE] Total timeout waiting for voice message");
            return Err(BotError::Telegram("Timeout waiting for voice message".to_string()));
        }

        let remaining = total_timeout.saturating_sub(elapsed);
        match tokio::time::timeout(remaining, updates.recv()).await {
            Ok(Some(update_like)) => {
                if let Some(result) = extract_voice_from_update(&update_like) {
                    println!("[VOICE] Voice message found: file_id={}, msg_id={}, mime={}",
                        result.file_id, result.msg_id, result.mime_type);

                    // Если ожидаем MP3 но пришёл OGG - пропускаем, ждем дальше
                    if expecting_mp3 && result.mime_type == "audio/ogg" {
                        println!("[VOICE] Expected MP3 but got OGG again, waiting...");
                        continue;
                    }

                    // Если пришёл OGG и есть текст для повтора - запрашиваем MP3
                    if result.mime_type == "audio/ogg" {
                        if let Some(text) = text_to_retry {
                            println!("[VOICE] Got OGG, requesting MP3...");

                            // Отправляем команду /mp3
                            drop(updates_opt); // Release lock before sending
                            send_to_bot(client, "/mp3".to_string()).await
                                .map_err(|e| BotError::Telegram(format!("Failed to send /mp3: {}", e)))?;
                            println!("[VOICE] Sent /mp3 command");

                            // Повторяем исходный текст
                            send_to_bot(client, text.to_string()).await
                                .map_err(|e| BotError::Telegram(format!("Failed to retry text: {}", e)))?;
                            println!("[VOICE] Resent text: '{}'", text);

                            // Переходим к ожиданию MP3
                            text_to_retry = None;
                            expecting_mp3 = true;
                            continue; // Продолжаем ждать MP3
                        } else {
                            println!("[VOICE] Got OGG but no text to retry, returning as-is");
                            return Ok(result);
                        }
                    }

                    // Пришёл MP3 или что-то другое - возвращаем результат
                    return Ok(result);
                }
            }
            Ok(None) => {
                println!("[VOICE] Updates channel closed");
                return Err(BotError::Telegram("Updates channel closed".to_string()));
            }
            Err(_) => {
                // Таймаут одной итерации - продолжаем ждать
                continue;
            }
        }
    }
}

/// Извлечь информацию о голосовом сообщении из обновления
fn extract_voice_from_update(update_like: &UpdatesLike) -> Option<VoiceResult> {
    match update_like {
        UpdatesLike::Updates(updates_enum) => {
            if let grammers_tl_types::enums::Updates::Updates(u) = updates_enum {
                for update in &u.updates {
                    if let grammers_tl_types::enums::Update::NewMessage(msg) = update {
                        if let grammers_tl_types::enums::Message::Message(m) = &msg.message {
                            // Проверяем, что это сообщение от бота и содержит голосовое
                            if let Some(media) = &m.media {
                                if let grammers_tl_types::enums::MessageMedia::Document(doc_media) = media {
                                    // doc_media.document это Option<Document>
                                    if let Some(grammers_tl_types::enums::Document::Document(doc)) = &doc_media.document {
                                        // mime_type это String, а не Option
                                        let mime = &doc.mime_type;
                                        // Принимаем и OGG (для конвертации в MP3) и MP3 (финальный формат)
                                        if mime == "audio/ogg" || mime == "audio/mpeg" {
                                            return Some(VoiceResult {
                                                file_id: doc.id.to_string(),
                                                msg_id: m.id,
                                                // В TL типе Document нет duration, берем None
                                                duration: None,
                                                mime_type: mime.clone(),
                                            });
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
        _ => {}
    }
    None
}

/// Прочитать speakers.json
pub fn read_speakers_json() -> Result<Vec<SpeakerJsonInfo>, BotError> {
    let speakers_path = get_app_data_dir()?
        .join("speakers.json");

    if !speakers_path.exists() {
        return Err(BotError::Io("speakers.json not found. Please parse speakers first.".to_string()));
    }

    println!("[SPEAKERS] Reading from: {:?}", speakers_path);
    let content = std::fs::read_to_string(&speakers_path)
        .map_err(|e| BotError::Io(format!("Failed to read speakers.json: {}", e)))?;

    let speakers: Vec<SpeakerJsonInfo> = serde_json::from_str(&content)
        .map_err(|e| BotError::Io(format!("Failed to parse speakers.json: {}", e)))?;

    println!("[SPEAKERS] Loaded {} speakers", speakers.len());
    Ok(speakers)
}

/// Отправить команду /speaker с указанным вариантом
pub async fn send_speakers_command(client: &TelegramClient, variant_key: String) -> Result<(), BotError> {
    let command = format!("/speaker {}", variant_key);
    println!("[SPEAKERS] Sending command: {}", command);
    send_to_bot(client, command).await
}

// ============================================================================
// Cache Metadata Functions
// ============================================================================

/// Загрузить метаданные из cache_meta.json
pub fn load_cache_metadata(cache_dir: &str) -> Result<CacheMetadata, BotError> {
    let meta_path = std::path::PathBuf::from(cache_dir).join("cache_meta.json");

    if !meta_path.exists() {
        println!("[CACHE] cache_meta.json not found, returning empty metadata");
        return Ok(CacheMetadata::default());
    }

    let content = std::fs::read_to_string(&meta_path)
        .map_err(|e| BotError::Io(format!("Failed to read cache_meta.json: {}", e)))?;

    let meta: CacheMetadata = serde_json::from_str(&content)
        .map_err(|e| BotError::Io(format!("Failed to parse cache_meta.json: {}", e)))?;

    println!("[CACHE] Loaded {} metadata entries", meta.entries.len());
    Ok(meta)
}

/// Сохранить метаданные в cache_meta.json (атомарная запись)
pub async fn save_cache_metadata(
    cache_dir: &str,
    filename: &str,
    metadata: &CachedAudioMetadata,
) -> Result<(), BotError> {
    let meta_path = std::path::PathBuf::from(cache_dir).join("cache_meta.json");
    let temp_path = std::path::PathBuf::from(cache_dir).join("cache_meta.json.tmp");

    // Загрузить существующие или создать новые
    let mut cache_meta = if meta_path.exists() {
        let content = std::fs::read_to_string(&meta_path)
            .map_err(|e| BotError::Io(format!("Failed to read cache_meta.json: {}", e)))?;
        serde_json::from_str(&content)
            .map_err(|e| BotError::Io(format!("Failed to parse cache_meta.json: {}", e)))?
    } else {
        CacheMetadata::default()
    };

    // Добавить/обновить запись
    cache_meta.entries.insert(filename.to_string(), metadata.clone());
    cache_meta.updated_at = chrono::Utc::now().timestamp();

    // Записать во временный файл
    let json = serde_json::to_string_pretty(&cache_meta)
        .map_err(|e| BotError::Io(format!("Failed to serialize metadata: {}", e)))?;
    std::fs::write(&temp_path, json)
        .map_err(|e| BotError::Io(format!("Failed to write temp metadata file: {}", e)))?;

    // Атомарно переименовать
    std::fs::rename(&temp_path, &meta_path)
        .map_err(|e| BotError::Io(format!("Failed to rename metadata file: {}", e)))?;

    println!("[CACHE] Saved metadata for: {}", filename);
    Ok(())
}

/// Удалить метаданные из cache_meta.json
#[allow(dead_code)]
pub async fn remove_cache_metadata(cache_dir: &str, filename: &str) -> Result<(), BotError> {
    let meta_path = std::path::PathBuf::from(cache_dir).join("cache_meta.json");

    if !meta_path.exists() {
        return Ok(());
    }

    let mut cache_meta = load_cache_metadata(cache_dir)?;

    if cache_meta.entries.remove(filename).is_none() {
        println!("[CACHE] Metadata for {} not found (already removed?)", filename);
        return Ok(());
    }

    cache_meta.updated_at = chrono::Utc::now().timestamp();

    // Перезаписать файл
    let json = serde_json::to_string_pretty(&cache_meta)
        .map_err(|e| BotError::Io(format!("Failed to serialize metadata: {}", e)))?;

    std::fs::write(&meta_path, json)
        .map_err(|e| BotError::Io(format!("Failed to write metadata file: {}", e)))?;

    println!("[CACHE] Removed metadata for: {}", filename);
    Ok(())
}

/// Очистить метаданные от записей о несуществующих файлах (garbage collection)
pub async fn cleanup_orphaned_metadata(cache_dir: &str) -> Result<usize, BotError> {
    let meta_path = std::path::PathBuf::from(cache_dir).join("cache_meta.json");

    if !meta_path.exists() {
        return Ok(0);
    }

    let mut cache_meta = load_cache_metadata(cache_dir)?;
    let mut orphaned = Vec::new();

    // Найти записи без файлов
    for (filename, _) in &cache_meta.entries {
        let file_path = std::path::PathBuf::from(cache_dir).join(filename);
        if !file_path.exists() {
            orphaned.push(filename.clone());
        }
    }

    if orphaned.is_empty() {
        return Ok(0);
    }

    // Удалить orphaned записи
    for filename in &orphaned {
        cache_meta.entries.remove(filename);
    }
    cache_meta.updated_at = chrono::Utc::now().timestamp();

    // Сохранить обновленный файл
    let json = serde_json::to_string_pretty(&cache_meta)
        .map_err(|e| BotError::Io(format!("Failed to serialize metadata: {}", e)))?;

    let temp_path = std::path::PathBuf::from(cache_dir).join("cache_meta.json.tmp");
    std::fs::write(&temp_path, json)
        .map_err(|e| BotError::Io(format!("Failed to write temp metadata file: {}", e)))?;
    std::fs::rename(&temp_path, &meta_path)
        .map_err(|e| BotError::Io(format!("Failed to rename metadata file: {}", e)))?;

    println!("[CACHE] Cleaned {} orphaned metadata entries", orphaned.len());
    Ok(orphaned.len())
}

/// Получить список кешированных аудио с метаданными
/// Автоматически очищает метаданные для несуществующих файлов
pub async fn get_cached_audios(cache_dir: &str) -> Result<Vec<(String, CachedAudioMetadata)>, BotError> {
    // Сначала очистить orphaned записи
    let cleaned = cleanup_orphaned_metadata(cache_dir).await?;
    if cleaned > 0 {
        println!("[CACHE] Auto-cleaned {} orphaned metadata entries", cleaned);
    }

    let cache_meta = load_cache_metadata(cache_dir)?;

    let mut result = Vec::new();
    for (filename, metadata) in cache_meta.entries {
        result.push((filename, metadata));
    }

    Ok(result)
}
