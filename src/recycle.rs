//! Send a file to the Recycle Bin, and never delete one that cannot go there.
use std::{
    io,
    path::{Path, PathBuf},
    sync::{Arc, Mutex, PoisonError},
};
use windows::{
    core::{Ref, Result as WinResult, HRESULT, HSTRING, PCWSTR},
    Win32::{
        Foundation::E_ABORT,
        System::Com::{
            CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, CLSCTX_ALL,
            COINIT_APARTMENTTHREADED,
        },
        UI::Shell::{
            FileOperation, IFileOperation, IFileOperationProgressSink,
            IFileOperationProgressSink_Impl, IShellItem, SHCreateItemFromParsingName,
            FOFX_ADDUNDORECORD, FOFX_EARLYFAILURE, FOFX_RECYCLEONDELETE, FOF_ALLOWUNDO,
            FOF_NOCONFIRMATION, FOF_NOERRORUI, FOF_NO_CONNECTED_ELEMENTS, FOF_SILENT,
            SIGDN_FILESYSPATH, TSF_DELETE_RECYCLE_IF_POSSIBLE,
        },
    },
};

#[windows_core::implement(IFileOperationProgressSink)]
struct Watch(Arc<Mutex<Option<PathBuf>>>);

impl IFileOperationProgressSink_Impl for Watch_Impl {
    // Windows leaves this flag out for a file it would delete for good, such as
    // one on a network drive. Stopping here keeps that file.
    fn PreDeleteItem(&self, flags: u32, _: Ref<IShellItem>) -> WinResult<()> {
        if flags & TSF_DELETE_RECYCLE_IF_POSSIBLE.0 as u32 == 0 {
            return Err(E_ABORT.into());
        }
        Ok(())
    }

    fn PostDeleteItem(
        &self,
        _: u32,
        _: Ref<IShellItem>,
        result: HRESULT,
        moved: Ref<IShellItem>,
    ) -> WinResult<()> {
        if let (true, Some(item)) = (result.is_ok(), moved.as_ref()) {
            // SAFETY: Windows allocates the name, which is freed exactly once.
            let path = unsafe {
                let name = item.GetDisplayName(SIGDN_FILESYSPATH)?;
                let path = name.to_hstring();
                CoTaskMemFree(Some(name.0.cast()));
                path
            };
            *self.0.lock().unwrap_or_else(PoisonError::into_inner) =
                Some(PathBuf::from(path.to_os_string()));
        }
        Ok(())
    }

    fn StartOperations(&self) -> WinResult<()> {
        Ok(())
    }
    fn FinishOperations(&self, _: HRESULT) -> WinResult<()> {
        Ok(())
    }
    fn PreRenameItem(&self, _: u32, _: Ref<IShellItem>, _: &PCWSTR) -> WinResult<()> {
        Ok(())
    }
    fn PostRenameItem(
        &self,
        _: u32,
        _: Ref<IShellItem>,
        _: &PCWSTR,
        _: HRESULT,
        _: Ref<IShellItem>,
    ) -> WinResult<()> {
        Ok(())
    }
    fn PreMoveItem(
        &self,
        _: u32,
        _: Ref<IShellItem>,
        _: Ref<IShellItem>,
        _: &PCWSTR,
    ) -> WinResult<()> {
        Ok(())
    }
    fn PostMoveItem(
        &self,
        _: u32,
        _: Ref<IShellItem>,
        _: Ref<IShellItem>,
        _: &PCWSTR,
        _: HRESULT,
        _: Ref<IShellItem>,
    ) -> WinResult<()> {
        Ok(())
    }
    fn PreCopyItem(
        &self,
        _: u32,
        _: Ref<IShellItem>,
        _: Ref<IShellItem>,
        _: &PCWSTR,
    ) -> WinResult<()> {
        Ok(())
    }
    fn PostCopyItem(
        &self,
        _: u32,
        _: Ref<IShellItem>,
        _: Ref<IShellItem>,
        _: &PCWSTR,
        _: HRESULT,
        _: Ref<IShellItem>,
    ) -> WinResult<()> {
        Ok(())
    }
    fn PreNewItem(&self, _: u32, _: Ref<IShellItem>, _: &PCWSTR) -> WinResult<()> {
        Ok(())
    }
    fn PostNewItem(
        &self,
        _: u32,
        _: Ref<IShellItem>,
        _: &PCWSTR,
        _: &PCWSTR,
        _: u32,
        _: HRESULT,
        _: Ref<IShellItem>,
    ) -> WinResult<()> {
        Ok(())
    }
    fn UpdateProgress(&self, _: u32, _: u32) -> WinResult<()> {
        Ok(())
    }
    fn ResetTimer(&self) -> WinResult<()> {
        Ok(())
    }
    fn PauseTimer(&self) -> WinResult<()> {
        Ok(())
    }
    fn ResumeTimer(&self) -> WinResult<()> {
        Ok(())
    }
}

fn delete(path: &Path, moved: &Arc<Mutex<Option<PathBuf>>>) -> WinResult<()> {
    let watch: IFileOperationProgressSink = Watch(moved.clone()).into();
    // SAFETY: COM is initialized on this thread, and every interface is
    // released before the caller ends it.
    unsafe {
        let item: IShellItem = SHCreateItemFromParsingName(&HSTRING::from(path), None)?;
        let operation: IFileOperation = CoCreateInstance(&FileOperation, None, CLSCTX_ALL)?;
        operation.SetOperationFlags(
            FOF_ALLOWUNDO
                | FOF_NOCONFIRMATION
                | FOF_NOERRORUI
                | FOF_SILENT
                | FOF_NO_CONNECTED_ELEMENTS
                | FOFX_ADDUNDORECORD
                | FOFX_EARLYFAILURE
                | FOFX_RECYCLEONDELETE,
        )?;
        operation.DeleteItem(&item, &watch)?;
        operation.PerformOperations()
    }
}

/// Move `path` to the Recycle Bin and return where it is now. An error means
/// that the file is still in its folder.
pub(crate) fn recycle(path: &Path) -> io::Result<PathBuf> {
    let path = path.to_owned();
    // Windows runs file operations only in a single-threaded apartment.
    let work = move || {
        // SAFETY: a new thread, whose successful initialization is undone below.
        unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }.ok()?;
        let moved = Arc::default();
        let result = delete(&path, &moved);
        // SAFETY: pairs with the initialization above.
        unsafe { CoUninitialize() };
        let place = moved.lock().unwrap_or_else(PoisonError::into_inner).take();
        place.ok_or_else(|| match result {
            Err(e) => io::Error::other(e),
            Ok(()) => io::Error::other("the file did not reach the Recycle Bin"),
        })
    };
    std::thread::Builder::new()
        .spawn(work)?
        .join()
        .map_err(|_| io::Error::other("Recycle Bin"))?
}

/// Remove what a test put into the real Recycle Bin, with its `$I` record.
#[cfg(test)]
pub(crate) fn forget(place: &Path) {
    let name = place.file_name().unwrap().to_str().unwrap();
    let id = name.strip_prefix("$R").expect("a Recycle Bin entry");
    std::fs::remove_file(place).unwrap();
    let _ = std::fs::remove_file(place.with_file_name(format!("$I{id}")));
}
