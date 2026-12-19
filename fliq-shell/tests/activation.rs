//! Exercise the actual DLL and worker without registering COM on the test PC.
#![cfg(windows)]
use std::{
    env,
    ffi::c_void,
    fs,
    path::PathBuf,
    process::Command,
    thread,
    time::{Duration, Instant},
};
use windows::{
    core::{s, Interface, GUID, HRESULT, HSTRING},
    Win32::{
        Foundation::{FreeLibrary, S_OK},
        System::{
            Com::{
                CoInitializeEx, CoTaskMemFree, CoUninitialize, IClassFactory,
                COINIT_APARTMENTTHREADED,
            },
            LibraryLoader::{GetProcAddress, LoadLibraryW},
        },
        UI::Shell::{IExplorerCommand, SHCreateShellItemArrayFromIDLists, SHParseDisplayName},
    },
};

#[test]
#[ignore = "build the workspace first and set FLIQ_WINDOWS_BIN or use target/release"]
fn selection_to_worker() {
    if env::var_os("FLIQ_ACTIVATION_CHILD").is_none() {
        let temp = tempfile::tempdir().unwrap();
        let result = Command::new(env::current_exe().unwrap())
            .args(["--ignored", "--exact", "selection_to_worker", "--nocapture"])
            .env("FLIQ_ACTIVATION_CHILD", "1")
            .env("FLIQ_TEST_SESSION", format!("shell-{}", std::process::id()))
            .env("LOCALAPPDATA", temp.path())
            .env("APPDATA", temp.path())
            .status()
            .unwrap();
        assert!(result.success());
        return;
    }
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .to_owned();
    let dll = env::var_os("FLIQ_WINDOWS_BIN")
        .map(PathBuf::from)
        .unwrap_or_else(|| root.join("target").join("release"))
        .join("fliq_shell.dll");
    let dir = PathBuf::from(env::var_os("LOCALAPPDATA").unwrap());
    // SAFETY: the class factory signature is the COM ABI. Release all returned
    // objects before unloading the DLL, and free every PIDL with CoTaskMemFree.
    unsafe {
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok().unwrap();
        let module = LoadLibraryW(&HSTRING::from(dll.as_os_str())).unwrap();
        {
            type FactoryFn =
                unsafe extern "system" fn(*const GUID, *const GUID, *mut *mut c_void) -> HRESULT;
            let get: FactoryFn =
                std::mem::transmute(GetProcAddress(module, s!("DllGetClassObject")).unwrap());
            let mut raw = std::ptr::null_mut();
            let clsid = GUID::from_u128(0x0fbe826d_4bdd_4b8e_b75d_a1dc65d5820f);
            get(&clsid, &IClassFactory::IID, &mut raw).ok().unwrap();
            let factory = IClassFactory::from_raw(raw);
            let root_cmd: IExplorerCommand = factory.CreateInstance(None).unwrap();
            for count in [2, 240] {
                let mut files = vec![];
                let mut ids = vec![];
                for index in 0..count {
                    let file = dir.join(format!("Çeşme {count} {index} {}.webp", "x".repeat(90)));
                    fs::copy(root.join("tests/fixtures/sample.webp"), &file).unwrap();
                    let mut id = std::ptr::null_mut();
                    SHParseDisplayName(&HSTRING::from(file.as_os_str()), None, &mut id, 0, None)
                        .unwrap();
                    ids.push(id.cast_const());
                    files.push(file);
                }
                let selection = SHCreateShellItemArrayFromIDLists(&ids).unwrap();
                for id in ids {
                    CoTaskMemFree(Some(id.cast()));
                }
                assert_eq!(root_cmd.GetState(&selection, false).unwrap(), 0);
                let mut verbs = [None];
                assert_eq!(
                    root_cmd.EnumSubCommands().unwrap().Next(&mut verbs, None),
                    S_OK
                );
                verbs[0].as_ref().unwrap().Invoke(&selection, None).unwrap();
                let start = Instant::now();
                loop {
                    let log =
                        fs::read_to_string(dir.join("fliQ/logs/fliq.log")).unwrap_or_default();
                    if log
                        .lines()
                        .any(|line| line.ends_with(&format!("] {count} files converted to PNG")))
                    {
                        break;
                    }
                    assert!(start.elapsed() < Duration::from_secs(30), "{log}");
                    thread::sleep(Duration::from_millis(100));
                }
                if count == 2 {
                    let commands = root_cmd.EnumSubCommands().unwrap();
                    loop {
                        let mut item = [None];
                        assert_eq!(commands.Next(&mut item, None), S_OK, "missing Web profile");
                        let command = item[0].as_ref().unwrap();
                        let title = command.GetTitle(&selection).unwrap();
                        let label = title.to_string().unwrap();
                        CoTaskMemFree(Some(title.0.cast()));
                        if label == "Profile · Web" {
                            command.Invoke(&selection, None).unwrap();
                            break;
                        }
                    }
                    let start = Instant::now();
                    for file in &files {
                        let output = file.with_file_name(format!(
                            "{}-web.webp",
                            file.file_stem().unwrap().to_string_lossy()
                        ));
                        while !output.is_file() {
                            assert!(
                                start.elapsed() < Duration::from_secs(30),
                                "missing {}",
                                output.display()
                            );
                            thread::sleep(Duration::from_millis(100));
                        }
                        assert_eq!(&fs::read(output).unwrap()[8..12], b"WEBP");
                    }
                }
                for file in files {
                    assert!(file.with_extension("png").is_file());
                }
            }
        }
        FreeLibrary(module).unwrap();
        CoUninitialize();
    }
}
