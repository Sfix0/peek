use std::mem::size_of;
use std::path::PathBuf;
use windows::core::{BOOL, PCWSTR, PWSTR};
use windows::Win32::Foundation::*;

#[repr(C)]
#[allow(non_snake_case)]
struct OPENFILENAMEW {
    lStructSize: u32,
    hwndOwner: HWND,
    hInstance: HINSTANCE,
    lpstrFilter: PCWSTR,
    lpstrCustomFilter: PWSTR,
    nMaxCustFilter: u32,
    nFilterIndex: u32,
    lpstrFile: PWSTR,
    nMaxFile: u32,
    lpstrFileTitle: PWSTR,
    nMaxFileTitle: u32,
    lpstrInitialDir: PCWSTR,
    lpstrTitle: PCWSTR,
    Flags: u32,
    nFileOffset: u16,
    nFileExtension: u16,
    lpstrDefExt: PCWSTR,
    lCustData: LPARAM,
    lpfnHook: Option<unsafe extern "system" fn(HWND, u32, WPARAM, LPARAM) -> usize>,
    lpTemplateName: PCWSTR,
    pvReserved: *mut std::ffi::c_void,
    dwReserved: u32,
    FlagsEx: u32,
}

#[link(name = "comdlg32")]
unsafe extern "system" {
    fn GetSaveFileNameW(lpofn: *mut OPENFILENAMEW) -> BOOL;
}

#[repr(C)]
#[allow(non_snake_case)]
struct BROWSEINFOW {
    hwndOwner: HWND,
    pidlRoot: *mut std::ffi::c_void,
    pszDisplayName: PWSTR,
    lpszTitle: PCWSTR,
    ulFlags: u32,
    lpfn: *mut std::ffi::c_void,
    lParam: LPARAM,
    iImage: i32,
}

#[link(name = "shell32")]
unsafe extern "system" {
    fn SHBrowseForFolderW(lpbi: *mut BROWSEINFOW) -> *mut std::ffi::c_void;
    fn SHGetPathFromIDListW(pidl: *mut std::ffi::c_void, pszPath: PWSTR) -> BOOL;
}

#[link(name = "ole32")]
unsafe extern "system" {
    fn CoTaskMemFree(pv: *const std::ffi::c_void);
}

/// Show standard Windows "Save As..." dialog.
pub fn prompt_save_file(
    default_filename: &str,
    format: &str,
    title: &str,
    all_files_label: &str,
) -> Option<PathBuf> {
    unsafe {
        let mut file_buf = [0u16; 1024];
        let default_name: Vec<u16> = default_filename.encode_utf16().collect();
        let copy_len = default_name.len().min(file_buf.len() - 1);
        file_buf[..copy_len].copy_from_slice(&default_name[..copy_len]);

        let filter = if format.eq_ignore_ascii_case("jpg") || format.eq_ignore_ascii_case("jpeg") {
            format!("JPEG Image (*.jpg;*.jpeg)\0*.jpg;*.jpeg\0{all_files_label} (*.*)\0*.*\0\0")
        } else {
            format!("PNG Image (*.png)\0*.png\0{all_files_label} (*.*)\0*.*\0\0")
        };
        let filter_w: Vec<u16> = filter.encode_utf16().collect();

        let title_w: Vec<u16> = format!("{title}\0").encode_utf16().collect();
        let def_ext_w: Vec<u16> = format!("{format}\0").encode_utf16().collect();

        let mut ofn = OPENFILENAMEW {
            lStructSize: size_of::<OPENFILENAMEW>() as u32,
            hwndOwner: HWND(std::ptr::null_mut()),
            hInstance: HINSTANCE(std::ptr::null_mut()),
            lpstrFilter: PCWSTR(filter_w.as_ptr()),
            lpstrCustomFilter: PWSTR::null(),
            nMaxCustFilter: 0,
            nFilterIndex: 1,
            lpstrFile: PWSTR(file_buf.as_mut_ptr()),
            nMaxFile: file_buf.len() as u32,
            lpstrFileTitle: PWSTR::null(),
            nMaxFileTitle: 0,
            lpstrInitialDir: PCWSTR::null(),
            lpstrTitle: PCWSTR(title_w.as_ptr()),
            Flags: 0x00000002 | 0x00000004 | 0x00000008 | 0x00080000, // OFN_OVERWRITEPROMPT | OFN_HIDEREADONLY | OFN_NOCHANGEDIR | OFN_EXPLORER
            nFileOffset: 0,
            nFileExtension: 0,
            lpstrDefExt: PCWSTR(def_ext_w.as_ptr()),
            lCustData: LPARAM(0),
            lpfnHook: None,
            lpTemplateName: PCWSTR::null(),
            pvReserved: std::ptr::null_mut(),
            dwReserved: 0,
            FlagsEx: 0,
        };

        if GetSaveFileNameW(&mut ofn).as_bool() {
            let len = file_buf.iter().position(|&c| c == 0).unwrap_or(file_buf.len());
            let path_str = String::from_utf16_lossy(&file_buf[..len]);
            Some(PathBuf::from(path_str))
        } else {
            None
        }
    }
}

/// Show standard Windows folder selection dialog.
pub fn prompt_select_folder(title_text: &str) -> Option<PathBuf> {
    unsafe {
        let mut display_name = [0u16; 260];
        let title: Vec<u16> = format!("{title_text}\0").encode_utf16().collect();

        let mut bi = BROWSEINFOW {
            hwndOwner: HWND(std::ptr::null_mut()),
            pidlRoot: std::ptr::null_mut(),
            pszDisplayName: PWSTR(display_name.as_mut_ptr()),
            lpszTitle: PCWSTR(title.as_ptr()),
            ulFlags: 0x00000040 | 0x00000001, // BIF_NEWDIALOGSTYLE | BIF_RETURNONLYFSDIRS
            lpfn: std::ptr::null_mut(),
            lParam: LPARAM(0),
            iImage: 0,
        };

        let pidl = SHBrowseForFolderW(&mut bi);
        if !pidl.is_null() {
            let mut path_buf = [0u16; 1024];
            let res = SHGetPathFromIDListW(pidl, PWSTR(path_buf.as_mut_ptr()));
            CoTaskMemFree(pidl);
            if res.as_bool() {
                let len = path_buf.iter().position(|&c| c == 0).unwrap_or(path_buf.len());
                let path_str = String::from_utf16_lossy(&path_buf[..len]);
                return Some(PathBuf::from(path_str));
            }
        }
        None
    }
}
