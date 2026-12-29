//! Adds a password to a PDF, or removes one that the user knows.
use super::pdf::with_pdfium;
use crate::{
    error::{Code, FliqError, Result},
    formats::Format,
    output::write_variant_with,
    resources::check_cancelled,
    secret::Secret,
};
use lopdf::{
    encryption::crypt_filters::{Aes256CryptFilter, CryptFilter},
    Document, EncryptionState, EncryptionVersion, LoadOptions, Object, Permissions,
};
use pdfium_render::prelude::{PdfPage, PdfRenderConfig};
use std::{
    collections::BTreeMap,
    fs::File,
    io::{Read, Seek, SeekFrom},
    path::{Path, PathBuf},
    sync::Arc,
};

pub(super) fn failed() -> FliqError {
    FliqError::document(Code::PdfFailed, "could not read or verify the PDF")
}

fn password_error() -> FliqError {
    FliqError::document(Code::PdfPassword, "a valid PDF password is required")
}

fn password_text(password: Option<&Secret>) -> Result<&str> {
    password
        .map(Secret::reveal)
        .filter(|s| !s.is_empty() && !s.contains('\0'))
        .ok_or_else(password_error)
}

fn signed(obj: &Object) -> bool {
    match obj {
        Object::Dictionary(d) => {
            d.has(b"ByteRange") || d.has(b"DocMDP") || d.iter().any(|(_, v)| signed(v))
        }
        Object::Array(a) => a.iter().any(signed),
        _ => false,
    }
}

fn load(input: &Path, password: Option<&str>, unlocking: bool) -> Result<Document> {
    check_cancelled()?;
    let mut file = File::open(input)?;
    let len = file.metadata()?.len();
    file.seek(SeekFrom::Start(len.saturating_sub(1024)))?;
    let mut tail = Vec::new();
    file.read_to_end(&mut tail)?;
    if !tail.trim_ascii_end().ends_with(b"%%EOF") {
        return Err(failed());
    }
    file.rewind()?;
    let mut doc = Document::load_from_with_options(
        &mut file,
        LoadOptions {
            strict: true,
            ..Default::default()
        },
    )
    .map_err(|_| failed())?;
    if doc.trailer.has(b"Encrypt") || doc.was_encrypted() {
        if !unlocking {
            return Err(FliqError::document(Code::PdfLocked, "the PDF is encrypted"));
        }
        let user = password.ok_or_else(password_error)?;
        if !doc.was_encrypted() {
            let options = LoadOptions {
                strict: true,
                ..LoadOptions::with_password(user)
            };
            file.rewind()?;
            // MuPDF writes a direct dictionary. lopdf needs an indirect one to authenticate.
            let result = if matches!(doc.trailer.get(b"Encrypt"), Ok(Object::Dictionary(_))) {
                let dict = doc.trailer.remove(b"Encrypt").ok_or_else(failed)?;
                let mut original = Vec::new();
                file.read_to_end(&mut original)?;
                let mut update = lopdf::IncrementalDocument::create_from(original, doc);
                let id = update
                    .new_document
                    .try_add_object(dict)
                    .map_err(|_| failed())?;
                update.new_document.trailer.set("Encrypt", id);
                let mut bytes = Vec::new();
                update.save_to(&mut bytes).map_err(|_| failed())?;
                drop(update);
                Document::load_mem_with_options(&bytes, options)
            } else {
                Document::load_from_with_options(file, options)
            };
            doc = result.map_err(|e| {
                if matches!(e, lopdf::Error::InvalidPassword) {
                    password_error()
                } else {
                    failed()
                }
            })?;
            if !doc.was_encrypted() || doc.trailer.has(b"Encrypt") {
                return Err(password_error());
            }
        }
        // lopdf tries an empty password first. Still require the supplied credential to match.
        let state = doc.encryption_state.as_ref().ok_or_else(failed)?;
        let mut auth = Document::new();
        auth.trailer = doc.trailer.clone();
        let id = auth
            .try_add_object(state.encode().map_err(|_| failed())?)
            .map_err(|_| failed())?;
        auth.trailer.set("Encrypt", id);
        auth.authenticate_password(user)
            .map_err(|_| password_error())?;
    }
    if doc.catalog().map_err(|_| failed())?.has(b"Perms") || doc.objects.values().any(signed) {
        return Err(FliqError::document(
            Code::PdfFailed,
            "the PDF is signed, and changing it would break the signature",
        ));
    }
    let count = doc
        .catalog()
        .and_then(|d| d.get_deref(b"Pages", &doc))
        .and_then(Object::as_dict)
        .and_then(|d| d.get_deref(b"Count", &doc))
        .and_then(Object::as_i64)
        .map_err(|_| failed())?;
    if count <= 0 || doc.page_iter().count() as i64 != count {
        return Err(failed());
    }
    Ok(doc)
}

pub(super) fn plain(input: &Path) -> Result<Document> {
    load(input, None, false)
}

fn preview(page: &PdfPage<'_>) -> Result<Vec<u8>> {
    let scale = 400.0 / page.width().value.max(page.height().value);
    let config = PdfRenderConfig::new().scale_page_by_factor(scale);
    Ok(page
        .render_with_config(&config)
        .map_err(|_| failed())?
        .as_rgba_bytes())
}

fn similar(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() || a.is_empty() {
        return false;
    }
    let mut diff = [0u64; 3];
    let mut ink = [false; 2];
    for (p, q) in a.as_chunks::<4>().0.iter().zip(b.as_chunks::<4>().0) {
        for i in 0..3 {
            diff[i] += p[i].abs_diff(q[i]) as u64;
            ink[0] |= p[i] < 255;
            ink[1] |= q[i] < 255;
        }
    }
    let pixels = (a.len() / 4) as u64;
    (!ink[0] || ink[1]) && diff.iter().all(|&v| v < 4 * pixels)
}

pub(super) fn verify(
    input: &Path,
    file: &File,
    before: Option<&str>,
    after: Option<&str>,
    windowed: bool,
    render: bool,
) -> Result<()> {
    with_pdfium(windowed, |engine| {
        let original = engine.load_pdf_from_file(input, before).map_err(|_| {
            if before.is_some() {
                password_error()
            } else {
                failed()
            }
        })?;
        let mut reader = file.try_clone()?;
        reader.rewind()?;
        let output = engine
            .load_pdf_from_reader(reader, after)
            .map_err(|_| failed())?;
        let count = original.pages().len();
        if count <= 0 || count != output.pages().len() {
            return Err(failed());
        }
        for i in 0..count {
            check_cancelled()?;
            let a = original.pages().get(i).map_err(|_| failed())?;
            let b = output.pages().get(i).map_err(|_| failed())?;
            for (x, y) in [
                (a.width().value, b.width().value),
                (a.height().value, b.height().value),
            ] {
                if !(x > 0. && y > 0. && (x - y).abs() < 0.01) {
                    return Err(failed());
                }
            }
            if render
                && (0..5).any(|j| i as i64 == (count - 1) as i64 * j / 4)
                && !similar(&preview(&a)?, &preview(&b)?)
            {
                return Err(failed());
            }
        }
        Ok(())
    })
}

fn encrypt(doc: &mut Document, user: &str) -> Result<()> {
    let mut key = [0; 32];
    let mut bytes = [0; 32];
    getrandom::fill(&mut key).map_err(|_| failed())?;
    getrandom::fill(&mut bytes).map_err(|_| failed())?;
    let alphabet = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let owner: String = bytes
        .iter()
        .map(|b| alphabet[(b & 63) as usize] as char)
        .collect();
    let filter: Arc<dyn CryptFilter> = Arc::new(Aes256CryptFilter);
    // A separate random owner password and all permission bits give the user full rights in standard readers.
    let state = EncryptionState::try_from(EncryptionVersion::V5 {
        encrypt_metadata: true,
        crypt_filters: BTreeMap::from([(b"StdCF".to_vec(), filter)]),
        file_encryption_key: &key,
        stream_filter: b"StdCF".to_vec(),
        string_filter: b"StdCF".to_vec(),
        owner_password: &owner,
        user_password: user,
        permissions: Permissions::all(),
    })
    .map_err(|_| failed())?;
    if !doc.trailer.has(b"ID") {
        let mut id = [0; 16];
        getrandom::fill(&mut id).map_err(|_| failed())?;
        doc.trailer
            .set("ID", vec![Object::string_literal(id.to_vec()); 2]);
    }
    doc.version = "2.0".into();
    doc.encrypt(&state).map_err(|_| failed())
}

fn prepared(password: Option<&Secret>) -> Result<String> {
    let text = password_text(password)?;
    if text.len() > 127 {
        return Err(password_error());
    }
    let normalized = stringprep::saslprep(text).map_err(|_| password_error())?;
    if normalized.is_empty() || normalized.len() > 127 {
        return Err(password_error());
    }
    Ok(normalized.into_owned())
}

pub(crate) fn lock(input: &Path, password: Option<&Secret>) -> Result<PathBuf> {
    let user = prepared(password)?;
    let mut doc = plain(input)?;
    encrypt(&mut doc, &user)?;
    write_variant_with(input, Format::Pdf, "-locked", |file| {
        doc.save_to(file).map_err(|_| failed())?;
        drop(doc);
        verify(input, file, None, Some(&user), false, false)
    })
}

pub(crate) fn unlock(input: &Path, password: Option<&Secret>) -> Result<PathBuf> {
    let user = password_text(password).ok();
    let mut doc = load(input, user, true)?;
    let Some(state) = doc.encryption_state.take() else {
        return Ok(input.to_owned());
    };
    let user = user.ok_or_else(password_error)?;
    let normalized;
    let user = if state.revision() == 6 {
        normalized = prepared(password)?;
        &normalized
    } else {
        user
    };
    write_variant_with(input, Format::Pdf, "-unlocked", |file| {
        doc.save_to(file).map_err(|_| failed())?;
        drop(doc);
        verify(input, file, Some(user), None, false, false)
    })
}
#[cfg(test)]
mod tests {
    use super::*;
    use lopdf::dictionary;

    #[test]
    fn preview_rejects_blank_and_single_channel_shift() {
        let white = [255; 400];
        let mut marked = white;
        marked[0] = 0;
        assert!(!similar(&marked, &white));
        assert!(similar(&marked, &marked));
        assert!(!similar(&white, &[251, 255, 255, 255].repeat(100)));
    }

    #[test]
    fn validates_utf8_after_preparation() {
        for s in ["", "\0", "\u{ad}", &"ğ".repeat(64)] {
            assert_eq!(
                prepared(Some(&Secret::new(s))).unwrap_err().code(),
                Code::PdfPassword
            );
        }
        assert_eq!(prepared(None).unwrap_err().code(), Code::PdfPassword);
        assert_eq!(prepared(Some(&Secret::new("ğüşİ"))).unwrap(), "ğüşİ");
        assert_eq!(
            prepared(Some(&Secret::new("a".repeat(127)))).unwrap().len(),
            127
        );
    }

    #[test]
    fn signed_and_truncated_inputs_fail() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("bad.pdf");
        std::fs::write(&path, b"%PDF-1.7\n1 0 obj\n<<").unwrap();
        assert!(unlock(&path, None).is_err());
        let mut doc = Document::new();
        let root=doc.add_object(dictionary!{"Type"=>"Catalog","Fields"=>vec![Object::Dictionary(dictionary!{"FT"=>"Sig","V"=>dictionary!{"ByteRange"=>vec![0.into(),12.into()]}})]});
        doc.trailer.set("Root", root);
        doc.save(&path).unwrap();
        let err = unlock(&path, None).unwrap_err();
        assert_eq!(err.code(), Code::PdfFailed);
        assert!(err.to_string().contains("break the signature"));
    }

    #[test]
    #[ignore = "requires the installed PDFium runtime"]
    fn unicode_round_trip() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("test.pdf");
        super::super::pdf::write(
            &[PathBuf::from("tests/fixtures/sample.jpg")],
            &mut File::create(&path).unwrap(),
        )
        .unwrap();
        let user = Secret::new("ğüşİ");
        assert_eq!(unlock(&path, None).unwrap(), path);
        let locked = lock(&path, Some(&user)).unwrap();
        assert_eq!(
            lock(&locked, Some(&user)).unwrap_err().code(),
            Code::PdfLocked
        );
        let doc = Document::load(&locked).unwrap();
        let dict = doc.get_encrypted().unwrap();
        assert_eq!(dict.get(b"R").unwrap().as_i64().unwrap(), 6);
        assert_eq!(dict.get(b"V").unwrap().as_i64().unwrap(), 5);
        assert!(doc.authenticate_user_password(user.reveal()).is_ok());
        assert!(doc.authenticate_owner_password(user.reveal()).is_err());
        for p in [None, Some(&Secret::new("wrong"))] {
            assert_eq!(unlock(&locked, p).unwrap_err().code(), Code::PdfPassword);
        }
        let out = unlock(&locked, Some(&user)).unwrap();
        assert!(!Document::load(out).unwrap().trailer.has(b"Encrypt"));

        // Optional cross-reader fixtures generated outside the repository.
        let Some(dir) = std::env::var_os("FLIQ_TEST_PDF_DIR").map(PathBuf::from) else {
            return;
        };
        let input = dir.join("album.pdf");
        let user = Secret::new("ğüşİ");
        let locked = lock(&input, Some(&user)).unwrap();
        unlock(&locked, Some(&user)).unwrap();
        for name in ["rc40", "rc128", "aes128", "aes256"] {
            let path = dir.join(format!("{name}.pdf"));
            assert_eq!(plain(&path).unwrap_err().code(), Code::PdfLocked);
            assert_eq!(
                unlock(&path, Some(&Secret::new("wrong")))
                    .unwrap_err()
                    .code(),
                Code::PdfPassword
            );
            unlock(&path, Some(&Secret::new("reader"))).unwrap_or_else(|e| panic!("{name}: {e}"));
        }
        let empty = dir.join("empty.pdf");
        assert_eq!(
            unlock(&empty, Some(&Secret::new("wrong")))
                .unwrap_err()
                .code(),
            Code::PdfPassword
        );
        unlock(&empty, Some(&Secret::new("editor"))).unwrap();
        assert_ne!(super::super::shrink::shrink(&input, false).unwrap(), input);
    }
}
