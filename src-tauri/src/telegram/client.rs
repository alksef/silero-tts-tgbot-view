use super::types::{AuthState, OperationResult, UserInfo};
use grammers_client::{Client, SignInError};
use grammers_client::types::LoginToken;
use grammers_mtsender::SenderPool;
use grammers_session::updates::UpdatesLike;
use grammers_session::storages::SqliteSession;
use serde_json::Value;
use std::fs;
use std::sync::Arc;
use tokio::sync::Mutex;

pub struct TelegramClient {
    pub(crate) pool_task: Arc<Mutex<Option<tokio::task::JoinHandle<()>>>>,
    pub(crate) client: Arc<Mutex<Option<Client>>>,
    pub(crate) updates: Arc<Mutex<Option<tokio::sync::mpsc::UnboundedReceiver<UpdatesLike>>>>,
    login_token: Arc<Mutex<Option<LoginToken>>>,
    api_hash: Arc<Mutex<Option<String>>>,
    phone_number: Arc<Mutex<Option<String>>>,
}

impl TelegramClient {
    pub fn new() -> Self {
        Self {
            pool_task: Arc::new(Mutex::new(None)),
            client: Arc::new(Mutex::new(None)),
            updates: Arc::new(Mutex::new(None)),
            login_token: Arc::new(Mutex::new(None)),
            api_hash: Arc::new(Mutex::new(None)),
            phone_number: Arc::new(Mutex::new(None)),
        }
    }

    /// Инициализация клиента из config.json
    pub async fn init(&self) -> Result<OperationResult, String> {
        // Читаем config.json из директории данных приложения
        let config_path = crate::telegram::bot::get_app_data_dir()
            .map_err(|e| format!("Не удалось получить директорию данных: {}", e))?
            .join("config.json");

        let config_content = fs::read_to_string(&config_path)
            .map_err(|e| format!("Не удалось прочитать config.json из {:?}: {}", config_path, e))?;

        let config: Value = serde_json::from_str(&config_content)
            .map_err(|e| format!("Некорректный формат config.json: {}", e))?;

        let telegram_config = &config["telegram"];
        let api_id = telegram_config["api_id"].as_u64()
            .ok_or_else(|| "api_id не найден или некорректен".to_string())?;
        let api_hash = telegram_config["api_hash"].as_str()
            .ok_or_else(|| "api_hash не найден или некорректен".to_string())?
            .to_string();
        let phone_number = telegram_config["phone"].as_str()
            .ok_or_else(|| "phone не найден или некорректен".to_string())?
            .to_string();

        // Session path также в директории данных приложения
        let session_path = config_path.parent()
            .map(|p| p.join("session.session"))
            .unwrap_or_else(|| std::path::PathBuf::from("session.session"));

        // Сохраняем для последующего использования
        *self.api_hash.lock().await = Some(api_hash);
        *self.phone_number.lock().await = Some(phone_number.clone());

        // Создаем сессию
        let session = SqliteSession::open(&session_path)
            .map_err(|e| format!("Не удалось создать сессию: {}", e))?;
        let session = Arc::new(session);

        // Создаем SenderPool
        let pool = SenderPool::new(session, api_id as i32);

        // Создаем клиент
        let client = Client::new(&pool);

        // Запускаем runner и сохраняем updates канал
        let SenderPool { runner, handle: _, updates } = pool;
        let pool_task = tokio::spawn(async move {
            runner.run().await;
        });

        *self.pool_task.lock().await = Some(pool_task);
        *self.client.lock().await = Some(client);
        *self.updates.lock().await = Some(updates);

        Ok(OperationResult::success("Клиент инициализирован"))
    }

    /// Проверка авторизации
    pub async fn is_authorized(&self) -> Result<bool, String> {
        let client = self.client.lock().await;
        let client = client.as_ref()
            .ok_or_else(|| "Клиент не инициализирован".to_string())?;

        client.is_authorized().await
            .map_err(|e| format!("Ошибка проверки авторизации: {}", e))
    }

    /// Запрос кода подтверждения
    pub async fn request_code(&self) -> Result<AuthState, String> {
        let client = self.client.lock().await;
        let client = client.as_ref()
            .ok_or_else(|| "Клиент не инициализирован".to_string())?;

        let api_hash = self.api_hash.lock().await;
        let api_hash = api_hash.as_ref()
            .ok_or_else(|| "API hash не задан".to_string())?;

        let phone_number = self.phone_number.lock().await;
        let phone_number = phone_number.as_ref()
            .ok_or_else(|| "Номер телефона не задан".to_string())?;

        let token = client.request_login_code(phone_number, api_hash).await
            .map_err(|e| format!("Ошибка при запросе кода: {}", e))?;

        *self.login_token.lock().await = Some(token);

        Ok(AuthState::CodeRequired)
    }

    /// Ввод кода подтверждения
    pub async fn sign_in(&self, code: &str) -> Result<AuthState, String> {
        println!("[AUTH] Starting sign_in with code: {}", code);

        let client = self.client.lock().await;
        let client = client.as_ref()
            .ok_or_else(|| "Клиент не инициализирован".to_string())?;
        println!("[AUTH] Client acquired");

        // Забираем токен из Option (take() освобождает мьютекс, возвращая значение)
        let token = self.login_token.lock().await.take()
            .ok_or_else(|| "Токен авторизации не найден. Сначала запросите код.".to_string())?;
        println!("[AUTH] Token acquired and removed from mutex");

        // Добавляем таймаут на авторизацию (30 секунд)
        let sign_in_result = tokio::time::timeout(
            tokio::time::Duration::from_secs(30),
            client.sign_in(&token, code)
        ).await;

        let signed_in = match sign_in_result {
            Ok(result) => result,
            Err(_) => {
                println!("[AUTH] Sign in timed out after 30 seconds");
                return Err("Превышено время ожидания. Проверьте подключение к интернету.".to_string());
            }
        };

        println!("[AUTH] Sign in result: {:?}", signed_in.is_ok());
        println!("[AUTH] About to match on signed_in...");

        match signed_in {
            Ok(_) => {
                println!("[AUTH] Sign in successful (token already cleared)");
                // Небольшая пауза для завершения авторизации
                tokio::time::sleep(tokio::time::Duration::from_millis(500)).await;
                Ok(AuthState::Connected)
            }
            Err(SignInError::PasswordRequired(_)) => {
                // Возвращаем токен обратно если нужна 2FA
                *self.login_token.lock().await = Some(token);
                Err("Требуется двухфакторная аутентификация. Эта функция пока не реализована.".to_string())
            }
            Err(e) => {
                println!("[AUTH] Sign in error: {:?}", e);
                Err(format!("Ошибка авторизации: {}", e))
            }
        }
    }

    /// Получение информации о пользователе
    pub async fn get_user_info(&self) -> Result<UserInfo, String> {
        println!("[AUTH] Getting user info...");

        let client = self.client.lock().await;
        let client = client.as_ref()
            .ok_or_else(|| "Клиент не инициализирован".to_string())?;

        // Добавляем таймаут на получение информации (10 секунд)
        let me = tokio::time::timeout(
            tokio::time::Duration::from_secs(10),
            client.get_me()
        ).await
        .map_err(|_| "Превышено время ожидания при получении информации о пользователе".to_string())?
        .map_err(|e| format!("Ошибка при получении информации: {}", e))?;

        println!("[AUTH] User info received: {:?}", me.username());

        let phone_number = self.phone_number.lock().await;
        let phone_number = phone_number.as_ref()
            .unwrap_or(&"unknown".to_string())
            .clone();

        Ok(UserInfo {
            id: me.raw.id(),
            first_name: me.first_name().map(|s| s.to_string()),
            last_name: me.last_name().map(|s| s.to_string()),
            username: me.username().map(|s| s.to_string()),
            phone: phone_number,
        })
    }

    /// Отключение клиента
    pub async fn disconnect(&self) -> Result<OperationResult, String> {
        // Завершаем задачу пула
        let mut pool_task = self.pool_task.lock().await;
        if let Some(task) = pool_task.take() {
            task.abort();
        }

        // Сбрасываем состояние
        *self.client.lock().await = None;
        *self.updates.lock().await = None;
        *self.login_token.lock().await = None;
        *self.api_hash.lock().await = None;
        *self.phone_number.lock().await = None;

        Ok(OperationResult::success("Клиент отключен"))
    }
}

impl Default for TelegramClient {
    fn default() -> Self {
        Self::new()
    }
}
