use crate::ffi;
use crate::WidevineError;
use libloading::Library;
use std::ffi::CStr;
use std::path::Path;

pub struct CdmLibrary {
    // Los punteros a función son válidos mientras `_lib` viva.
    _lib: Library,
    #[allow(dead_code)] // lo usa la Tarea 6
    pub(crate) create_instance: ffi::CreateCdmInstance,
    get_version: ffi::GetCdmVersion,
    deinitialize: ffi::DeinitializeCdmModule,
}

impl CdmLibrary {
    pub fn load(path: &Path) -> Result<CdmLibrary, WidevineError> {
        // SAFETY: cargar una .so ejecuta su inicializador; es el CDM oficial del sistema.
        let lib = unsafe { Library::new(path) }.map_err(|e| WidevineError::Load(e.to_string()))?;
        macro_rules! sym {
            ($name:literal, $ty:ty) => {{
                let s: libloading::Symbol<$ty> = unsafe { lib.get(concat!($name, "\0").as_bytes()) }
                    .map_err(|_| WidevineError::MissingSymbol($name.to_string()))?;
                *s
            }};
        }
        let init = sym!("InitializeCdmModule_4", ffi::InitializeCdmModule_4);
        let create_instance = sym!("CreateCdmInstance", ffi::CreateCdmInstance);
        let get_version = sym!("GetCdmVersion", ffi::GetCdmVersion);
        let deinitialize = sym!("DeinitializeCdmModule", ffi::DeinitializeCdmModule);
        unsafe { init() };
        Ok(CdmLibrary { _lib: lib, create_instance, get_version, deinitialize })
    }

    pub fn version(&self) -> String {
        let p = unsafe { (self.get_version)() };
        if p.is_null() {
            return String::new();
        }
        unsafe { CStr::from_ptr(p) }.to_string_lossy().into_owned()
    }
}

impl Drop for CdmLibrary {
    fn drop(&mut self) {
        unsafe { (self.deinitialize)() };
    }
}
