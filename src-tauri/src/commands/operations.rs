use std::{
    collections::HashMap,
    future::Future,
    sync::{LazyLock, Mutex},
};

use tokio::sync::oneshot;

use crate::domain::error::{AppError, AppResult, ErrorCode};

#[derive(Clone, Copy, PartialEq, Eq, Hash, serde::Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub enum OperationKind {
    UploadRelease,
    TriggerDeploy,
}

type OperationKey = (String, OperationKind);
type ActiveOperations = HashMap<OperationKey, Option<oneshot::Sender<()>>>;
static OPERATIONS: LazyLock<Mutex<ActiveOperations>> = LazyLock::new(Mutex::default);

struct Running(OperationKey);

impl Drop for Running {
    fn drop(&mut self) {
        if let Ok(mut operations) = OPERATIONS.lock() {
            operations.remove(&self.0);
        }
    }
}

pub async fn run<T>(
    project_id: &str,
    kind: OperationKind,
    work: impl Future<Output = AppResult<T>>,
) -> AppResult<T> {
    let key = (project_id.to_owned(), kind);
    let (send, receive) = oneshot::channel();
    {
        let mut operations = OPERATIONS.lock().map_err(|_| registry_error())?;
        if operations.contains_key(&key) {
            return Err(AppError::new(
                ErrorCode::Config,
                "Ya hay una operación en curso para este proyecto.",
            ));
        }
        operations.insert(key.clone(), Some(send));
    }
    let _running = Running(key);

    tokio::select! {
        biased;
        _ = receive => Err(AppError::new(ErrorCode::OperationCanceled, "Operación detenida en MlaGIT.")),
        result = work => result,
    }
}

#[tauri::command]
#[specta::specta]
pub fn cancel_operation(project_id: String, kind: OperationKind) -> AppResult<bool> {
    let mut operations = OPERATIONS.lock().map_err(|_| registry_error())?;
    Ok(operations
        .get_mut(&(project_id, kind))
        .and_then(Option::take)
        .is_some_and(|sender| sender.send(()).is_ok()))
}

fn registry_error() -> AppError {
    AppError::new(
        ErrorCode::Internal,
        "No se pudo consultar la operación en curso.",
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn cancel_drops_pending_work_and_allows_retry() {
        let kind = OperationKind::UploadRelease;
        let (started, wait_for_start) = oneshot::channel();
        let task = tokio::spawn(run("cancel-test", kind, async {
            started.send(()).unwrap();
            std::future::pending::<AppResult<()>>().await
        }));
        wait_for_start.await.unwrap();
        assert!(!cancel_operation("other-project".into(), kind).unwrap());
        assert!(!cancel_operation("cancel-test".into(), OperationKind::TriggerDeploy).unwrap());
        assert!(cancel_operation("cancel-test".into(), kind).unwrap());
        assert_eq!(
            task.await.unwrap().unwrap_err().code,
            ErrorCode::OperationCanceled
        );
        assert!(!cancel_operation("cancel-test".into(), kind).unwrap());
        assert!(run("cancel-test", kind, async { Ok(()) }).await.is_ok());
    }
}
