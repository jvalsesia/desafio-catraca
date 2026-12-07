use domain::shared::errors::AppError;

/// `sqlx` never crosses into `usecase` or `domain`: every database failure
/// leaves `infra` as an internal [`AppError`] that keeps the cause as `source()`.
pub fn db_error(err: sqlx::Error) -> AppError {
    AppError::internal(err)
}
