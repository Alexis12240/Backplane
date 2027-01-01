//! A library of the KiCad in use, loaded by its absolute path and never unloaded.
use std::{ffi::{c_void, CStr}, path::Path};

pub struct Lib(*mut c_void);
impl Lib {
    #[cfg(unix)]
    pub fn open(file: &Path) -> Option<Lib> {
        use std::os::unix::ffi::OsStrExt;
        let path = std::ffi::CString::new(file.as_os_str().as_bytes()).ok()?;
        let handle = unsafe { libc::dlopen(path.as_ptr(), libc::RTLD_NOW | libc::RTLD_LOCAL) };
        (!handle.is_null()).then_some(Lib(handle))
    }
    #[cfg(windows)]
    pub fn open(file: &Path) -> Option<Lib> {
        use std::os::windows::ffi::OsStrExt;
        use windows_sys::Win32::System::LibraryLoader::{LOAD_LIBRARY_SEARCH_DEFAULT_DIRS, LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR, LoadLibraryExW};
        // With a forward slash in it the folder it is in is not found, nor what it needs from there (`LoadLibraryEx`, "be sure to use backslashes").
        let path: Vec<u16> = file.as_os_str().encode_wide().map(|c| if c == u16::from(b'/') { u16::from(b'\\') } else { c }).chain([0]).collect();
        // Its own folder and the system's: never the working directory or PATH.
        let handle = unsafe { LoadLibraryExW(path.as_ptr(), std::ptr::null_mut(), LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR | LOAD_LIBRARY_SEARCH_DEFAULT_DIRS) };
        (!handle.is_null()).then_some(Lib(handle))
    }
    #[cfg(unix)]
    fn symbol(&self, name: &CStr) -> *mut c_void { unsafe { libc::dlsym(self.0, name.as_ptr()) } }
    #[cfg(windows)]
    fn symbol(&self, name: &CStr) -> *mut c_void {
        use windows_sys::Win32::System::LibraryLoader::GetProcAddress;
        unsafe { GetProcAddress(self.0, name.as_ptr().cast()) }.map_or(std::ptr::null_mut(), |f| f as *mut c_void)
    }
    /// A function of the library, None when it has none of that name.
    /// # Safety
    /// `T` is the function pointer type the library's header gives it.
    pub unsafe fn get<T: Copy>(&self, name: &CStr) -> Option<T> {
        const { assert!(size_of::<T>() == size_of::<*mut c_void>()) }
        let p = self.symbol(name);
        (!p.is_null()).then(|| unsafe { std::mem::transmute_copy(&p) })
    }
}
