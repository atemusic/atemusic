//! Almacén del Media-User-Token: Secret Service del escritorio (GNOME Keyring) vía `oo7`.

use std::collections::HashMap;
use std::future::Future;
use std::sync::Mutex;

use thiserror::Error;

#[derive(Debug, Error)]
pub enum StoreError {
    /// No hay Secret Service (sin sesión gráfica, servicio caído o bloqueado).
    #[error("keyring unavailable: {0}")]
    Unavailable(String),
    #[error("keyring error: {0}")]
    Other(String),
}

/// Almacén del token de usuario. Síncrono.
pub trait UserTokenStore: Send + Sync {
    fn load(&self) -> Result<Option<String>, StoreError>;
    fn save(&self, token: &str) -> Result<(), StoreError>;
    fn clear(&self) -> Result<(), StoreError>;
}

/// Almacén en memoria (tests y `--no-keyring`).
#[derive(Default)]
pub struct MemoryStore {
    value: Mutex<Option<String>>,
}

impl UserTokenStore for MemoryStore {
    fn load(&self) -> Result<Option<String>, StoreError> {
        Ok(self.value.lock().unwrap_or_else(|e| e.into_inner()).clone())
    }
    fn save(&self, token: &str) -> Result<(), StoreError> {
        *self.value.lock().unwrap_or_else(|e| e.into_inner()) = Some(token.to_owned());
        Ok(())
    }
    fn clear(&self) -> Result<(), StoreError> {
        *self.value.lock().unwrap_or_else(|e| e.into_inner()) = None;
        Ok(())
    }
}

const LABEL: &str = "atemusic: Apple Music";

/// Secret Service del escritorio. Atributos: `application=<app>`, `kind=media-user-token`.
pub struct KeyringStore {
    application: String,
}

impl Default for KeyringStore {
    fn default() -> Self {
        Self::new()
    }
}

impl KeyringStore {
    pub fn new() -> Self {
        Self {
            application: "atemusic".into(),
        }
    }

    /// Variante con otro valor de `application`, para tests que no deben tocar el token real.
    pub fn for_test(application: &str) -> Self {
        Self {
            application: application.into(),
        }
    }

    fn attrs(&self) -> HashMap<&str, &str> {
        HashMap::from([
            ("application", self.application.as_str()),
            ("kind", "media-user-token"),
        ])
    }
}

fn map_err(e: oo7::Error) -> StoreError {
    use oo7::dbus::Error as D;
    match e {
        oo7::Error::DBus(D::ZBus(_)) | oo7::Error::DBus(D::Dismissed) => {
            StoreError::Unavailable(e.to_string())
        }
        other => StoreError::Other(other.to_string()),
    }
}

/// Ejecuta un future en un runtime propio, en un hilo aparte: válido también
/// si el llamador ya está dentro de un runtime de tokio.
fn block<F, T>(fut: F) -> Result<T, StoreError>
where
    F: Future<Output = Result<T, StoreError>> + Send,
    T: Send,
{
    std::thread::scope(|s| {
        s.spawn(|| {
            tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .map_err(|e| StoreError::Other(e.to_string()))?
                .block_on(fut)
        })
        .join()
        .map_err(|_| StoreError::Other("keyring thread aborted".into()))?
    })
}

impl UserTokenStore for KeyringStore {
    fn load(&self) -> Result<Option<String>, StoreError> {
        let attrs = self.attrs();
        block(async {
            let kr = oo7::Keyring::new().await.map_err(map_err)?;
            let items = kr.search_items(&attrs).await.map_err(map_err)?;
            match items.first() {
                None => Ok(None),
                Some(item) => {
                    let secret = item.secret().await.map_err(map_err)?;
                    Ok(secret.as_str().map(str::to_owned))
                }
            }
        })
    }

    fn save(&self, token: &str) -> Result<(), StoreError> {
        let attrs = self.attrs();
        block(async {
            let kr = oo7::Keyring::new().await.map_err(map_err)?;
            kr.create_item(LABEL, &attrs, oo7::Secret::text(token), true)
                .await
                .map_err(map_err)
        })
    }

    fn clear(&self) -> Result<(), StoreError> {
        let attrs = self.attrs();
        block(async {
            let kr = oo7::Keyring::new().await.map_err(map_err)?;
            kr.delete(&attrs).await.map_err(map_err)
        })
    }
}
