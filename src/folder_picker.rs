//! Нативный диалог выбора папки Windows (IFileOpenDialog через COM).
//! Без внешних процессов и сторонних обёрток.

use std::path::PathBuf;

/// Открывает системный диалог выбора папки. Возвращает `None` при отмене.
#[cfg(windows)]
pub fn pick_folder(title: &str, start_dir: Option<PathBuf>) -> Option<PathBuf> {
    let title = title.to_string();
    std::thread::spawn(move || pick_folder_blocking(&title, start_dir))
        .join()
        .ok()
        .flatten()
}

#[cfg(windows)]
fn pick_folder_blocking(title: &str, start_dir: Option<PathBuf>) -> Option<PathBuf> {
    use windows::core::HSTRING;
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED,
    };
    use windows::Win32::UI::Shell::{
        FileOpenDialog, IFileOpenDialog, IShellItem, SHCreateItemFromParsingName, FOS_FORCEFILESYSTEM, FOS_PATHMUSTEXIST,
        FOS_PICKFOLDERS, SIGDN_FILESYSPATH,
    };
    use windows::Win32::UI::WindowsAndMessaging::GetForegroundWindow;

    unsafe {
        let init = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let result = (|| -> Option<PathBuf> {
            let dialog: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER).ok()?;
            let options = dialog.GetOptions().ok()?;
            dialog
                .SetOptions(options | FOS_PICKFOLDERS | FOS_FORCEFILESYSTEM | FOS_PATHMUSTEXIST)
                .ok()?;
            let _ = dialog.SetTitle(&HSTRING::from(title));
            if let Some(start) = start_dir {
                let hstart = HSTRING::from(start.display().to_string());
                if let Ok(item) = SHCreateItemFromParsingName::<_, _, IShellItem>(&hstart, None) {
                    let _ = dialog.SetFolder(&item);
                }
            }
            let hwnd = GetForegroundWindow();
            // Отмена пользователем — не ошибка, просто возвращаем None.
            if dialog.Show(Some(hwnd)).is_err() {
                return None;
            }
            let item = dialog.GetResult().ok()?;
            let pw = item.GetDisplayName(SIGDN_FILESYSPATH).ok()?;
            let path_res = pw.to_string();
            CoTaskMemFree(Some(pw.0 as *const core::ffi::c_void));
            Some(PathBuf::from(path_res.ok()?))
        })();
        if init.is_ok() {
            CoUninitialize();
        }
        result
    }
}

#[cfg(not(windows))]
pub fn pick_folder(_title: &str, _start_dir: Option<PathBuf>) -> Option<PathBuf> {
    None
}
