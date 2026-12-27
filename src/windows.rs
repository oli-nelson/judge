//! Windows-specific file and account checks.
use crate::Error;
use std::{
    fs::{File, Metadata},
    os::windows::{
        fs::MetadataExt,
        io::{AsRawHandle, FromRawHandle, OwnedHandle},
    },
};
use windows_sys::Win32::{
    Security::{GetLengthSid, GetTokenInformation, TOKEN_QUERY, TOKEN_USER, TokenUser},
    Storage::FileSystem::{
        BY_HANDLE_FILE_INFORMATION, FILE_ATTRIBUTE_REPARSE_POINT, GetFileInformationByHandle,
    },
    System::Threading::{GetCurrentProcess, OpenProcessToken},
};

pub fn account() -> Result<String, Error> {
    // Bind assignments to the process token's user SID, independent of environment or account name.
    let mut raw = std::ptr::null_mut();
    // SAFETY: OpenProcessToken initializes the owned handle on success. The
    // aligned buffer holds TOKEN_USER and the SID it points into until hashed.
    unsafe {
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut raw) == 0 {
            return Err(Error::Storage);
        }
        let token = OwnedHandle::from_raw_handle(raw);
        let mut buffer = [0usize; 128];
        let mut size = 0;
        if GetTokenInformation(
            token.as_raw_handle(),
            TokenUser,
            buffer.as_mut_ptr().cast(),
            std::mem::size_of_val(&buffer) as u32,
            &mut size,
        ) == 0
        {
            return Err(Error::Storage);
        }
        let sid = (*buffer.as_ptr().cast::<TOKEN_USER>()).User.Sid;
        Ok(crate::hash(std::slice::from_raw_parts(
            sid.cast(),
            GetLengthSid(sid) as usize,
        )))
    }
}

pub fn reparse_point(meta: &Metadata) -> bool {
    meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0
}

pub fn single_link(file: &File) -> bool {
    let mut info = BY_HANDLE_FILE_INFORMATION::default();
    // SAFETY: the borrowed file handle and output buffer live through the call.
    unsafe {
        GetFileInformationByHandle(file.as_raw_handle(), &mut info) != 0 && info.nNumberOfLinks == 1
    }
}
