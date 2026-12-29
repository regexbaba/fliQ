#![cfg(windows)]
#![allow(non_snake_case)]

mod menu;
use menu::{common_for_session, default_config_dir, Verb};
use std::{
    ffi::{c_void, OsString},
    io::Write,
    os::windows::{
        ffi::{OsStrExt, OsStringExt},
        process::CommandExt,
    },
    path::PathBuf,
    process::{Command, Stdio},
    sync::{
        atomic::{AtomicUsize, Ordering},
        Mutex,
    },
};
use windows::{
    core::{
        implement, Error, IUnknown, Interface, Ref, Result, BOOL, GUID, HRESULT, HSTRING, PCWSTR,
        PWSTR,
    },
    Win32::{
        Foundation::{
            CLASS_E_CLASSNOTAVAILABLE, CLASS_E_NOAGGREGATION, E_FAIL, E_INVALIDARG, E_NOTIMPL,
            E_POINTER, HMODULE, S_FALSE, S_OK,
        },
        System::{
            Com::{CoTaskMemFree, IBindCtx, IClassFactory, IClassFactory_Impl},
            LibraryLoader::{
                GetModuleFileNameW, GetModuleHandleExW, GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS,
                GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT,
            },
            SystemServices::SFGAO_FOLDER,
        },
        UI::Shell::{
            IEnumExplorerCommand, IEnumExplorerCommand_Impl, IExplorerCommand,
            IExplorerCommand_Impl, IShellItemArray, SHStrDupW, ECF_HASSUBCOMMANDS, ECS_ENABLED,
            ECS_HIDDEN, SIGDN_FILESYSPATH,
        },
    },
};

const CLSID: GUID = GUID::from_u128(0x0fbe826d_4bdd_4b8e_b75d_a1dc65d5820f);
static OBJECTS: AtomicUsize = AtomicUsize::new(0);
static LOCKS: AtomicUsize = AtomicUsize::new(0);

struct Lifetime;
impl Lifetime {
    fn new() -> Self {
        OBJECTS.fetch_add(1, Ordering::SeqCst);
        Self
    }
}
impl Drop for Lifetime {
    fn drop(&mut self) {
        OBJECTS.fetch_sub(1, Ordering::SeqCst);
    }
}

#[no_mangle]
extern "system" fn DllCanUnloadNow() -> HRESULT {
    if OBJECTS.load(Ordering::SeqCst) == 0 && LOCKS.load(Ordering::SeqCst) == 0 {
        S_OK
    } else {
        S_FALSE
    }
}

#[no_mangle]
unsafe extern "system" fn DllGetClassObject(
    class: *const GUID,
    iid: *const GUID,
    out: *mut *mut c_void,
) -> HRESULT {
    if out.is_null() {
        return E_POINTER;
    }
    // SAFETY: COM provides writable output storage and borrowed CLSID/IID pointers.
    unsafe {
        out.write(std::ptr::null_mut());
        if class.is_null() || iid.is_null() {
            return E_POINTER;
        }
        if *class != CLSID {
            return CLASS_E_CLASSNOTAVAILABLE;
        }
        let factory: IClassFactory = Factory {
            _life: Lifetime::new(),
        }
        .into();
        factory.query(iid, out)
    }
}

#[implement(IClassFactory)]
struct Factory {
    _life: Lifetime,
}
impl IClassFactory_Impl for Factory_Impl {
    fn CreateInstance(
        &self,
        outer: Ref<IUnknown>,
        iid: *const GUID,
        out: *mut *mut c_void,
    ) -> Result<()> {
        if out.is_null() {
            return Err(E_POINTER.into());
        }
        // SAFETY: the factory ABI requires writable output and a live interface ID.
        unsafe {
            out.write(std::ptr::null_mut());
            if iid.is_null() {
                return Err(E_POINTER.into());
            }
            if !outer.is_null() {
                return Err(CLASS_E_NOAGGREGATION.into());
            }
            command(None, String::from("en")).query(iid, out).ok()
        }
    }
    fn LockServer(&self, lock: BOOL) -> Result<()> {
        if lock.as_bool() {
            LOCKS.fetch_add(1, Ordering::SeqCst);
        } else {
            LOCKS
                .try_update(Ordering::SeqCst, Ordering::SeqCst, |n| n.checked_sub(1))
                .map_err(|_| Error::from(E_FAIL))?;
        }
        Ok(())
    }
}

// A surrogate's current executable is dllhost.exe. Locate the worker relative
// to this DLL, without relying on the current directory or the search path.
fn worker() -> Result<PathBuf> {
    let mut module = HMODULE::default();
    let mut buf = vec![0u16; 32768];
    // SAFETY: the address belongs to this module and this call keeps it loaded.
    let n = unsafe {
        GetModuleHandleExW(
            GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT,
            PCWSTR(DllGetClassObject as *const () as *const u16),
            &mut module,
        )?;
        GetModuleFileNameW(Some(module), &mut buf)
    } as usize;
    if n == 0 || n >= buf.len() {
        return Err(E_FAIL.into());
    }
    Ok(PathBuf::from(OsString::from_wide(&buf[..n])).with_file_name("fliqw.exe"))
}

fn paths(items: &IShellItemArray) -> Result<Vec<PathBuf>> {
    let mut result = Vec::new();
    // SAFETY: items and each shell item are held by COM references. Each
    // successful GetDisplayName transfers one task-allocated UTF-16 string.
    unsafe {
        for i in 0..items.GetCount()? {
            let item = items.GetItemAt(i)?;
            if item.GetAttributes(SFGAO_FOLDER)?.0 != 0 {
                return Err(E_INVALIDARG.into());
            }
            let name = item.GetDisplayName(SIGDN_FILESYSPATH)?;
            if name.is_null() {
                return Err(E_POINTER.into());
            }
            let path = PathBuf::from(OsString::from_wide(name.as_wide()));
            CoTaskMemFree(Some(name.0.cast()));
            if !path.is_absolute() {
                return Err(E_INVALIDARG.into());
            }
            result.push(path);
        }
    }
    Ok(result)
}

fn launch(verb: &Verb, files: &[PathBuf]) -> std::io::Result<()> {
    let exe = worker().map_err(std::io::Error::other)?;
    let args = verb.args(files);
    let mut child = Command::new(&exe);
    child.creation_flags(0x08000000);
    // Unlike the classic menu, this one sends the whole selection at once, so
    // the worker need not wait for more files.
    child.env("FLIQ_SELECTION_COMPLETE", "1");
    // Leave space for quoting and the executable. Large selections use one
    // bounded stdin message rather than splitting a batch into processes.
    let units = std::iter::once(exe.as_os_str())
        .chain(args.iter().map(OsString::as_os_str))
        .map(|s| s.encode_wide().count() + 3)
        .sum::<usize>();
    if units < 32767 {
        child.args(args).spawn()?;
    } else {
        let json = serde_json::to_vec(
            &args
                .iter()
                .map(|a| a.to_str().ok_or(std::io::ErrorKind::InvalidData))
                .collect::<std::result::Result<Vec<_>, _>>()
                .map_err(std::io::Error::from)?,
        )?;
        if json.len() > 1024 * 1024 {
            return Err(std::io::ErrorKind::InvalidInput.into());
        }
        let mut process = child.arg("shell-batch").stdin(Stdio::piped()).spawn()?;
        process
            .stdin
            .take()
            .ok_or(std::io::ErrorKind::BrokenPipe)?
            .write_all(&json)?;
    }
    Ok(())
}

#[implement(IExplorerCommand)]
struct Explorer {
    _life: Lifetime,
    verb: Option<Verb>,
    locale: String,
    selection: Mutex<(Vec<Verb>, String)>,
}
fn command(verb: Option<Verb>, locale: String) -> IExplorerCommand {
    Explorer {
        _life: Lifetime::new(),
        verb,
        locale,
        selection: Mutex::new((Vec::new(), String::from("en"))),
    }
    .into()
}

impl Explorer {
    fn refresh(&self, items: Ref<IShellItemArray>) -> bool {
        let (verbs, locale) = items
            .as_ref()
            .and_then(|i| paths(i).ok())
            .map(|p| common_for_session(&p))
            .unwrap_or_else(|| (Vec::new(), String::from("en")));
        if let Some(verb) = &self.verb {
            return verbs.contains(verb);
        }
        let visible = !verbs.is_empty();
        if let Ok(mut current) = self.selection.lock() {
            *current = (verbs, locale);
        }
        visible
    }
}
impl IExplorerCommand_Impl for Explorer_Impl {
    fn GetTitle(&self, items: Ref<IShellItemArray>) -> Result<PWSTR> {
        if self.verb.is_none() && !items.is_null() {
            self.refresh(items);
        }
        let title = self.verb.as_ref().map_or_else(
            || "fliQ".to_owned(),
            |v| v.title_with(&self.locale, default_config_dir().as_deref()),
        );
        // SAFETY: SHStrDupW returns a task-allocated string to the caller.
        unsafe { SHStrDupW(&HSTRING::from(title)) }
    }
    fn GetIcon(&self, _: Ref<IShellItemArray>) -> Result<PWSTR> {
        if self.verb.is_some() {
            return Err(E_NOTIMPL.into());
        }
        let mut icon = worker()?.into_os_string();
        icon.push(",0");
        // SAFETY: the input lives through the call and the caller owns the copy.
        unsafe { SHStrDupW(&HSTRING::from(icon.as_os_str())) }
    }
    fn GetToolTip(&self, _: Ref<IShellItemArray>) -> Result<PWSTR> {
        Err(E_NOTIMPL.into())
    }
    fn GetCanonicalName(&self) -> Result<GUID> {
        Ok(if self.verb.is_none() {
            CLSID
        } else {
            GUID::zeroed()
        })
    }
    fn GetState(&self, items: Ref<IShellItemArray>, _: BOOL) -> Result<u32> {
        Ok(if self.refresh(items) {
            ECS_ENABLED
        } else {
            ECS_HIDDEN
        }
        .0 as u32)
    }
    fn Invoke(&self, items: Ref<IShellItemArray>, _: Ref<IBindCtx>) -> Result<()> {
        let files = paths(items.ok()?)?;
        let (verbs, _) = common_for_session(&files);
        let verb = self
            .verb
            .as_ref()
            .filter(|v| verbs.contains(v))
            .ok_or_else(|| Error::from(E_INVALIDARG))?;
        launch(verb, &files).map_err(|e| Error::new(E_FAIL, e.to_string()))
    }
    fn GetFlags(&self) -> Result<u32> {
        Ok(if self.verb.is_none() {
            ECF_HASSUBCOMMANDS.0 as u32
        } else {
            0
        })
    }
    fn EnumSubCommands(&self) -> Result<IEnumExplorerCommand> {
        if self.verb.is_some() {
            return Err(E_NOTIMPL.into());
        }
        let (verbs, locale) = self
            .selection
            .lock()
            .map_err(|_| Error::from(E_FAIL))?
            .clone();
        Ok(enumerator(verbs, locale, 0))
    }
}

#[implement(IEnumExplorerCommand)]
struct Commands {
    _life: Lifetime,
    verbs: Vec<Verb>,
    locale: String,
    position: Mutex<usize>,
}
fn enumerator(verbs: Vec<Verb>, locale: String, start: usize) -> IEnumExplorerCommand {
    Commands {
        _life: Lifetime::new(),
        verbs,
        locale,
        position: Mutex::new(start),
    }
    .into()
}
impl IEnumExplorerCommand_Impl for Commands_Impl {
    fn Next(&self, count: u32, out: *mut Option<IExplorerCommand>, fetched: *mut u32) -> HRESULT {
        if !fetched.is_null() {
            unsafe { fetched.write(0) }
        }
        if count == 0 {
            return S_OK;
        }
        if out.is_null() || (count != 1 && fetched.is_null()) {
            return E_POINTER;
        }
        let Ok(mut pos) = self.position.lock() else {
            return E_FAIL;
        };
        let n = (self.verbs.len() - *pos).min(count as usize);
        // SAFETY: Next receives storage for count COM pointers. Transfer
        // ownership of one freshly constructed reference per fetched verb.
        unsafe {
            for (i, v) in self.verbs[*pos..*pos + n].iter().enumerate() {
                out.add(i)
                    .write(Some(command(Some(v.clone()), self.locale.clone())));
            }
            if !fetched.is_null() {
                fetched.write(n as u32);
            }
        }
        *pos += n;
        if n == count as usize {
            S_OK
        } else {
            S_FALSE
        }
    }
    fn Skip(&self, count: u32) -> Result<()> {
        let mut pos = self.position.lock().map_err(|_| Error::from(E_FAIL))?;
        let next = *pos + count as usize;
        *pos = next.min(self.verbs.len());
        if next > self.verbs.len() {
            return Err(Error::from_hresult(S_FALSE));
        }
        Ok(())
    }
    fn Reset(&self) -> Result<()> {
        *self.position.lock().map_err(|_| Error::from(E_FAIL))? = 0;
        Ok(())
    }
    fn Clone(&self) -> Result<IEnumExplorerCommand> {
        let pos = *self.position.lock().map_err(|_| Error::from(E_FAIL))?;
        Ok(enumerator(self.verbs.clone(), self.locale.clone(), pos))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::{
        System::Com::{CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED},
        UI::Shell::{IShellItem, SHCreateItemFromParsingName, SHCreateShellItemArrayFromShellItem},
    };

    #[test]
    fn factory_state_and_enumerator() -> Result<()> {
        // SAFETY: this thread owns a COM apartment, valid pointers and all returned references.
        unsafe {
            CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
            {
                let mut ptr = std::ptr::null_mut();
                assert_eq!(
                    DllGetClassObject(&GUID::zeroed(), &IClassFactory::IID, &mut ptr),
                    CLASS_E_CLASSNOTAVAILABLE
                );
                DllGetClassObject(&CLSID, &IClassFactory::IID, &mut ptr).ok()?;
                let factory = IClassFactory::from_raw(ptr);
                factory.LockServer(true)?;
                let root: IExplorerCommand = factory.CreateInstance(None)?;
                assert_eq!(DllCanUnloadNow(), S_FALSE);
                factory.LockServer(false)?;
                assert_eq!(root.GetFlags()?, 1);
                assert_eq!(root.GetState(None, false)?, ECS_HIDDEN.0 as u32);
                let file = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                    .parent()
                    .unwrap()
                    .join("tests")
                    .join("fixtures")
                    .join("sample.webp");
                let item: IShellItem =
                    SHCreateItemFromParsingName(&HSTRING::from(file.as_os_str()), None)?;
                let items: IShellItemArray = SHCreateShellItemArrayFromShellItem(&item)?;
                assert_eq!(root.GetState(&items, false)?, 0);
                let title = root.GetTitle(&items)?;
                assert_eq!(title.to_string()?, "fliQ");
                CoTaskMemFree(Some(title.0.cast()));
                let icon = root.GetIcon(&items)?;
                assert!(icon.to_string()?.ends_with("fliqw.exe,0"));
                CoTaskMemFree(Some(icon.0.cast()));
                let commands = root.EnumSubCommands()?;
                let mut first = [None];
                assert_eq!(commands.Next(&mut first, None), S_OK);
                let title = first[0].as_ref().unwrap().GetTitle(&items)?;
                assert_eq!(title.to_string()?, "Convert to PNG");
                CoTaskMemFree(Some(title.0.cast()));
                let copy = commands.Clone()?;
                commands.Reset()?;
                commands.Skip(6)?;
                for expected in [
                    "Resize",
                    "Resize…",
                    "Fit file size",
                    "Remove location & metadata",
                    "Extract text",
                    "Custom…",
                    "Profile · Web",
                    "Profile · Email",
                ] {
                    let mut item = [None];
                    assert_eq!(commands.Next(&mut item, None), S_OK);
                    let title = item[0].as_ref().unwrap().GetTitle(&items)?;
                    // The saved limit follows in parentheses.
                    let title_text = title.to_string()?;
                    assert_eq!(title_text.split(" (").next(), Some(expected));
                    CoTaskMemFree(Some(title.0.cast()));
                }
                let mut buffer = [None, None];
                let mut n = 0;
                assert_eq!(commands.Next(&mut buffer, Some(&mut n)), S_FALSE);
                assert_eq!(n, 1);
                assert_eq!(copy.Next(&mut [None, None], Some(&mut n)), S_OK);
                assert_eq!(n, 2);
                assert_eq!((copy.vtable().Skip)(copy.as_raw(), 100), S_FALSE);
            }
            assert_eq!(DllCanUnloadNow(), S_OK);
            CoUninitialize();
        }
        Ok(())
    }
}
