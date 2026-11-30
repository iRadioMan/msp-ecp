use serde::Serialize;

/// Domain error returned to the UI and serialized to JSON.
/// `code` is a stable machine-readable string; `message` is Russian user text;
/// `details` carries technical context for the log and for support.
#[derive(Debug, Clone, Serialize)]
pub struct AppError {
    pub code: String,
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub details: Option<String>,
}

impl AppError {
    pub fn new(code: impl Into<String>, message: impl Into<String>) -> Self {
        Self { code: code.into(), message: message.into(), details: None }
    }
    pub fn with_details(mut self, details: impl Into<String>) -> Self {
        self.details = Some(details.into());
        self
    }
    pub fn validation(message: impl Into<String>) -> Self {
        Self::new("E_VALIDATION", message)
    }
    pub fn not_found(what: &str) -> Self {
        Self::new("E_NOT_FOUND", format!("Не найдено: {what}"))
    }
    pub fn conflict(message: impl Into<String>) -> Self {
        Self::new("E_CONFLICT", message)
    }
    pub fn forbidden(message: impl Into<String>) -> Self {
        Self::new("E_FORBIDDEN", message)
    }
    pub fn internal(message: impl Into<String>) -> Self {
        Self::new("E_INTERNAL", message)
    }
}

impl std::fmt::Display for AppError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "[{}] {}", self.code, self.message)
    }
}
impl std::error::Error for AppError {}

impl From<rusqlite::Error> for AppError {
    fn from(e: rusqlite::Error) -> Self {
        AppError::new("E_DB", format!("Ошибка базы данных: {e}")).with_details(e.to_string())
    }
}
impl From<r2d2::Error> for AppError {
    fn from(e: r2d2::Error) -> Self {
        AppError::new("E_DB_POOL", format!("Ошибка пула соединений: {e}"))
    }
}
impl From<serde_json::Error> for AppError {
    fn from(e: serde_json::Error) -> Self {
        AppError::new("E_JSON", format!("Ошибка разбора JSON: {e}"))
    }
}
impl From<csv::Error> for AppError {
    fn from(e: csv::Error) -> Self {
        AppError::new("E_CSV", format!("Ошибка CSV: {e}"))
    }
}
impl From<std::io::Error> for AppError {
    fn from(e: std::io::Error) -> Self {
        AppError::new("E_IO", format!("Ошибка ввода-вывода: {e}"))
    }
}
impl From<uuid::Error> for AppError {
    fn from(e: uuid::Error) -> Self {
        AppError::new("E_UUID", format!("Некорректный идентификатор: {e}"))
    }
}
impl From<rust_decimal::Error> for AppError {
    fn from(e: rust_decimal::Error) -> Self {
        AppError::new("E_DECIMAL", format!("Некорректное число: {e}"))
    }
}
impl From<chrono::ParseError> for AppError {
    fn from(e: chrono::ParseError) -> Self {
        AppError::new("E_DATE", format!("Некорректная дата: {e}"))
    }
}

pub type AppResult<T> = Result<T, AppError>;
