use std::net::TcpListener;

use crate::domain::error::{AppError, AppResult, ErrorCode};

/// Returns true when nothing is listening on `127.0.0.1:port`.
pub fn is_port_available(port: u16) -> bool {
    if port == 0 {
        return false;
    }
    TcpListener::bind(("127.0.0.1", port)).is_ok()
}

/// Picks a free local TCP port. Tries `preferred` first if given and free;
/// otherwise asks the OS for an ephemeral port.
pub fn pick_free_port(preferred: Option<u16>) -> AppResult<u16> {
    if let Some(port) = preferred {
        if is_port_available(port) {
            return Ok(port);
        }
    }

    let listener = TcpListener::bind(("127.0.0.1", 0)).map_err(|err| {
        AppError::new(ErrorCode::Io, "no se pudo asignar un puerto libre")
            .with_details(err.to_string())
    })?;
    let addr = listener.local_addr().map_err(|err| {
        AppError::new(ErrorCode::Io, "no se pudo leer el puerto asignado")
            .with_details(err.to_string())
    })?;
    Ok(addr.port())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_free_vs_occupied_port() {
        let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let occupied = listener.local_addr().unwrap().port();
        assert!(!is_port_available(occupied));

        let picked = pick_free_port(Some(occupied)).unwrap();
        assert_ne!(picked, occupied);
        assert!(picked > 0);

        drop(listener);
        let preferred = pick_free_port(Some(occupied)).unwrap();
        assert_eq!(preferred, occupied);
    }
}
