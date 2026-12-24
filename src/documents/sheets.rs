use crate::{
    error::{Code, FliqError, Result},
    formats::Format,
    output::write_atomic,
};
use calamine::{Data, ExcelDateTime, Range, Reader, Xlsx};
use rust_xlsxwriter::{Format as XlsxFormat, Workbook, Worksheet, XlsxError};
use serde::Serializer;
use serde_json::{Map, Number, Value};
use std::{
    collections::{HashMap, HashSet},
    fs::File,
    io::{BufReader, BufWriter, Read, Seek, SeekFrom, Write},
    path::{Path, PathBuf},
};

const MAX_EXACT_F64_INT: i64 = 1_i64 << 53;
const MAX_EXACT_F64_INT_F64: f64 = MAX_EXACT_F64_INT as f64;
const SAMPLE_BYTES: usize = 64 * 1024;
const SAMPLE_RECORDS: usize = 100;

pub(super) fn convert(input: &Path, source: Format, to: Format) -> Result<PathBuf> {
    match (source, to) {
        (Format::Csv, Format::Xlsx) => csv_to_xlsx(input),
        (Format::Xlsx, Format::Csv) => xlsx_to_csv(input),
        (Format::Xlsx, Format::Json) => xlsx_to_json(input),
        _ => Err(FliqError::UnsupportedFormat),
    }
}

fn csv_to_xlsx(input: &Path) -> Result<PathBuf> {
    csv_to_xlsx_with_code_page(input, system_code_page())
}

fn csv_to_xlsx_with_code_page(input: &Path, code_page: u32) -> Result<PathBuf> {
    let mut file = File::open(input)?;
    let (is_utf8, sample, truncated) = scan_utf8(&mut file)?;

    let mut workbook = Workbook::new();
    let worksheet = workbook.add_worksheet();
    let text_format = XlsxFormat::new().set_num_format("@");

    if is_utf8 {
        let (sep, offset) = strip_sep_line_bytes(&sample);
        let body_sample = &sample[offset..];
        let delimiter = sep.unwrap_or_else(|| delimiter_here(body_sample, truncated));
        let decimal_comma =
            delimiter == b';' || (delimiter == b'\t' && uses_decimal_comma(body_sample, truncated));
        file.seek(SeekFrom::Start(offset as u64))?;
        write_csv_records(
            BufReader::new(file),
            delimiter,
            decimal_comma,
            worksheet,
            &text_format,
        )?;
    } else {
        let utf16 = sample.starts_with(b"\xff\xfe") || sample.starts_with(b"\xfe\xff");
        // The rest of a file that no reader here understands need not be read.
        if !utf16 && (!cfg!(windows) || sample.contains(&0)) {
            return Err(FliqError::document(
                Code::CsvUnreadable,
                "failed to read CSV: unknown text encoding",
            ));
        }
        file.seek(SeekFrom::Start(0))?;
        let mut bytes = Vec::new();
        file.read_to_end(&mut bytes)?;
        let text = if utf16 {
            decode_utf16(&bytes)?
        } else {
            decode_code_page(&bytes, code_page)?
        };
        drop(bytes);
        let (sep, offset) = strip_sep_line_bytes(text.as_bytes());
        let body = &text.as_bytes()[offset..];
        let body_truncated = body.len() > SAMPLE_BYTES;
        let delimiter = sep.unwrap_or_else(|| delimiter_here(body, body_truncated));
        let decimal_comma =
            delimiter == b';' || (delimiter == b'\t' && uses_decimal_comma(body, body_truncated));
        write_csv_records(body, delimiter, decimal_comma, worksheet, &text_format)?;
    }

    write_atomic(input, Format::Xlsx, |file| {
        workbook.save_to_writer(file).map_err(xlsx_write_err)
    })
}

fn write_csv_records(
    reader: impl Read,
    delimiter: u8,
    decimal_comma: bool,
    worksheet: &mut Worksheet,
    text_format: &XlsxFormat,
) -> Result<()> {
    let mut reader = csv::ReaderBuilder::new()
        .delimiter(delimiter)
        .has_headers(false)
        .flexible(true)
        .from_reader(reader);

    for (row_idx, record) in reader.records().enumerate() {
        let record = record.map_err(csv_read_err)?;
        let row = u32::try_from(row_idx).map_err(|_| {
            FliqError::document(Code::SheetTooLarge, "CSV exceeds maximum XLSX row limit")
        })?;

        for (col_idx, field) in record.iter().enumerate() {
            let col = u16::try_from(col_idx).map_err(|_| {
                FliqError::document(Code::SheetTooLarge, "CSV exceeds maximum XLSX column limit")
            })?;
            write_csv_cell(worksheet, row, col, field, decimal_comma, text_format)?;
        }
    }
    Ok(())
}

/// Checks whether the whole file is valid UTF-8 without loading all of it into
/// memory, capturing only the first `SAMPLE_BYTES` for delimiter detection.
fn scan_utf8(file: &mut File) -> Result<(bool, Vec<u8>, bool)> {
    let mut buf = [0u8; 8192];
    let mut carry = [0u8; 3];
    let mut carry_len = 0usize;
    let mut sample = Vec::new();
    let mut overflow = false;
    let mut check = Vec::with_capacity(buf.len() + carry.len());

    loop {
        let read = file.read(&mut buf)?;
        if read == 0 {
            return Ok((carry_len == 0, sample, overflow));
        }
        if sample.len() < SAMPLE_BYTES {
            let take = read.min(SAMPLE_BYTES - sample.len());
            sample.extend_from_slice(&buf[..take]);
            if take < read {
                overflow = true;
            }
        } else {
            overflow = true;
        }
        check.clear();
        check.extend_from_slice(&carry[..carry_len]);
        check.extend_from_slice(&buf[..read]);
        match std::str::from_utf8(&check) {
            Ok(_) => carry_len = 0,
            Err(err) => {
                if err.error_len().is_some() {
                    return Ok((false, sample, overflow));
                }
                let tail = &check[err.valid_up_to()..];
                if tail.len() > carry.len() {
                    return Ok((false, sample, overflow));
                }
                carry_len = tail.len();
                carry[..carry_len].copy_from_slice(tail);
            }
        }
    }
}

/// "Unicode text" of Excel. The first two bytes tell the byte order.
fn decode_utf16(bytes: &[u8]) -> Result<String> {
    let little = bytes[0] == 0xff;
    let (pairs, rest) = bytes[2..].as_chunks::<2>();
    let units = pairs.iter().map(|pair| {
        if little {
            u16::from_le_bytes(*pair)
        } else {
            u16::from_be_bytes(*pair)
        }
    });
    if !rest.is_empty() {
        return Err(FliqError::document(
            Code::CsvUnreadable,
            "failed to read CSV: incomplete UTF-16",
        ));
    }
    char::decode_utf16(units)
        .collect::<std::result::Result<_, _>>()
        .map_err(|err| {
            FliqError::document(Code::CsvUnreadable, format!("failed to read CSV: {err}"))
        })
}

#[cfg(windows)]
fn system_code_page() -> u32 {
    windows::Win32::Globalization::CP_ACP
}

#[cfg(not(windows))]
fn system_code_page() -> u32 {
    0
}

#[cfg(windows)]
fn decode_code_page(bytes: &[u8], code_page: u32) -> Result<String> {
    use windows::Win32::Globalization::{MultiByteToWideChar, MB_ERR_INVALID_CHARS};
    if bytes.is_empty() {
        return Ok(String::new());
    }
    if bytes.len() > i32::MAX as usize {
        return Err(FliqError::document(
            Code::CsvUnreadable,
            "failed to read CSV: file is too large to decode",
        ));
    }
    // SAFETY: `bytes` holds at most i32::MAX bytes; `None` queries the output length.
    let needed = unsafe { MultiByteToWideChar(code_page, MB_ERR_INVALID_CHARS, bytes, None) };
    if needed <= 0 {
        return Err(FliqError::document(
            Code::CsvUnreadable,
            "failed to read CSV: invalid text encoding",
        ));
    }
    let mut wide = vec![0u16; needed as usize];
    // SAFETY: `wide` is allocated with `needed` UTF-16 code units from the call above.
    let written =
        unsafe { MultiByteToWideChar(code_page, MB_ERR_INVALID_CHARS, bytes, Some(&mut wide)) };
    if written <= 0 {
        return Err(FliqError::document(
            Code::CsvUnreadable,
            "failed to read CSV: invalid text encoding",
        ));
    }
    wide.truncate(written as usize);
    String::from_utf16(&wide).map_err(|err| {
        FliqError::document(Code::CsvUnreadable, format!("failed to read CSV: {err}"))
    })
}

#[cfg(not(windows))]
fn decode_code_page(_bytes: &[u8], _code_page: u32) -> Result<String> {
    Err(FliqError::document(
        Code::CsvUnreadable,
        "failed to read CSV: invalid UTF-8",
    ))
}

/// Returns an explicit delimiter from a `sep=` first line and the byte offset
/// where CSV records start, skipping any UTF-8 BOM and `sep=` line.
fn strip_sep_line_bytes(bytes: &[u8]) -> (Option<u8>, usize) {
    let bom = if bytes.starts_with(b"\xef\xbb\xbf") {
        3
    } else {
        0
    };
    let after_bom = &bytes[bom..];
    let (first, after_line) = match after_bom.iter().position(|&b| b == b'\r' || b == b'\n') {
        Some(idx) => {
            let end = if after_bom[idx] == b'\r' && after_bom.get(idx + 1) == Some(&b'\n') {
                idx + 2
            } else {
                idx + 1
            };
            (&after_bom[..idx], bom + end)
        }
        None => (after_bom, bytes.len()),
    };
    let delim = first
        .get(..4)
        .filter(|prefix| prefix.eq_ignore_ascii_case(b"sep="))
        .and_then(|_| match &first[4..] {
            b"," => Some(b','),
            b";" => Some(b';'),
            b"\t" => Some(b'\t'),
            _ => None,
        });
    if delim.is_some() {
        (delim, after_line)
    } else {
        (None, bom)
    }
}

fn delimiter_here(bytes: &[u8], truncated: bool) -> u8 {
    if region_uses_semicolons() && is_decimal_column(bytes) {
        b';'
    } else {
        detect_delimiter(bytes, truncated)
    }
}

fn detect_delimiter(bytes: &[u8], truncated: bool) -> u8 {
    let sample = &bytes[..bytes.len().min(SAMPLE_BYTES)];
    // In rows such as "Apple;12,50" every comma belongs to a number. Commas
    // inside quotes separate nothing either way.
    let mut quoted = false;
    let decimal_commas = sample
        .iter()
        .enumerate()
        .filter(|(_, byte)| {
            quoted ^= **byte == b'"';
            **byte == b',' && !quoted
        })
        .all(|(at, _)| {
            let digit = |byte: Option<&u8>| byte.is_none_or(u8::is_ascii_digit);
            at > 0 && digit(sample.get(at - 1)) && digit(sample.get(at + 1))
        });
    let mut best = (0usize, 0usize);
    let mut winner = b',';
    for delim in *b",;\t" {
        let mut reader = csv::ReaderBuilder::new()
            .delimiter(delim)
            .has_headers(false)
            .flexible(true)
            .from_reader(sample);
        let mut lens = Vec::new();
        for record in reader.byte_records().take(SAMPLE_RECORDS) {
            let Ok(record) = record else {
                break;
            };
            lens.push(record.len());
        }
        if truncated && lens.len() < SAMPLE_RECORDS && lens.len() > 1 {
            lens.pop();
        }
        let mut counts = HashMap::new();
        for len in lens {
            if len > 1 {
                *counts.entry(len).or_insert(0usize) += 1;
            }
        }
        let candidate = counts
            .into_iter()
            .map(|(cols, freq)| (freq, cols))
            .max()
            .unwrap_or((0, 0));
        let past_decimals = winner == b',' && decimal_commas && candidate.0 >= best.0;
        if candidate > best || (past_decimals && candidate.0 > 0) {
            best = candidate;
            winner = delim;
        }
    }
    winner
}

/// One column of numbers such as `12,5`, which has no separator to find. Only
/// the region tells it apart from two columns of whole numbers.
fn is_decimal_column(bytes: &[u8]) -> bool {
    let sample = &bytes[..bytes.len().min(SAMPLE_BYTES)];
    let mut found = false;
    for line in sample.split(|&byte| byte == b'\n').take(SAMPLE_RECORDS) {
        if line.iter().any(|byte| matches!(byte, b';' | b'\t' | b'"')) {
            return false;
        }
        let mut parts = line.trim_ascii().split(|&byte| byte == b',');
        let (whole, fraction) = (parts.next().unwrap_or_default(), parts.next());
        if let Some(fraction) = fraction {
            let whole = whole.strip_prefix(b"-").unwrap_or(whole);
            let digits = |part: &[u8]| part.iter().all(u8::is_ascii_digit);
            if whole.is_empty() || !digits(whole) || !digits(fraction) || parts.next().is_some() {
                return false;
            }
            found = true;
        }
    }
    found
}

fn uses_decimal_comma(bytes: &[u8], truncated: bool) -> bool {
    let sample = &bytes[..bytes.len().min(SAMPLE_BYTES)];
    let mut reader = csv::ReaderBuilder::new()
        .delimiter(b'\t')
        .has_headers(false)
        .flexible(true)
        .from_reader(sample);
    let mut records: Vec<_> = reader
        .byte_records()
        .take(SAMPLE_RECORDS)
        .map_while(std::result::Result::ok)
        .collect();
    if truncated && records.len() < SAMPLE_RECORDS && records.len() > 1 {
        records.pop();
    }
    records.iter().flatten().any(|field| {
        std::str::from_utf8(field)
            .ok()
            .is_some_and(|text| text.contains(',') && parse_csv_number(text, true).is_some())
    })
}

/// Quote text with any separator that a reader may guess, not only the one in
/// use. Otherwise a column of names such as `Smith, John` becomes two columns.
fn csv_text(text: &str) -> std::borrow::Cow<'_, str> {
    if text.contains([',', ';', '\t', '"', '\r', '\n']) {
        format!("\"{}\"", text.replace('"', "\"\"")).into()
    } else {
        text.into()
    }
}

fn has_non_ascii(range: &Range<Data>) -> bool {
    range.rows().flatten().any(|cell| match cell {
        Data::String(text) | Data::DateTimeIso(text) | Data::DurationIso(text) => !text.is_ascii(),
        Data::Error(err) => !err.to_string().is_ascii(),
        _ => false,
    })
}

/// Whether spreadsheet programs here expect `12,5` and a semicolon between
/// cells. Excel splits a CSV by the region settings of Windows, so with others
/// it would show every row in one column.
#[cfg(windows)]
fn region_uses_semicolons() -> bool {
    use windows::{
        core::PCWSTR,
        Win32::Globalization::{GetLocaleInfoEx, LOCALE_SDECIMAL},
    };
    let mut text = [0u16; 8];
    // SAFETY: No name means the user's own settings. The buffer has a length.
    let len = unsafe { GetLocaleInfoEx(PCWSTR::null(), LOCALE_SDECIMAL as _, Some(&mut text)) };
    len > 0 && text[0] == u16::from(b',')
}

#[cfg(not(windows))]
fn region_uses_semicolons() -> bool {
    false
}

fn xlsx_to_csv(input: &Path) -> Result<PathBuf> {
    xlsx_to_csv_with(input, region_uses_semicolons())
}

fn xlsx_to_csv_with(input: &Path, semicolons: bool) -> Result<PathBuf> {
    let range = read_first_sheet(input)?;
    let needs_bom = has_non_ascii(&range);
    write_atomic(input, Format::Csv, |file| {
        if needs_bom {
            // Write before csv::Writer so the BOM precedes quotes on cell (0, 0).
            file.write_all(b"\xef\xbb\xbf")?;
        }
        let mut writer = std::io::BufWriter::new(file);
        for row in range.rows() {
            for (index, cell) in row.iter().enumerate() {
                if index > 0 {
                    writer.write_all(if semicolons { b";" } else { b"," })?;
                }
                match cell {
                    Data::String(text) => {
                        writer.write_all(csv_text(&plain_text(text)).as_bytes())?;
                    }
                    Data::Float(value) if semicolons => {
                        writer.write_all(format_float(*value).replace('.', ",").as_bytes())?;
                    }
                    other => writer.write_all(csv_text(&cell_to_csv_string(other)).as_bytes())?,
                }
            }
            // A lone empty cell would otherwise be a blank line, which readers skip.
            if matches!(row, [cell] if cell_to_csv_string(cell).is_empty()) {
                writer.write_all(b"\"\"")?;
            }
            writer.write_all(b"\n")?;
        }
        writer.flush()?;
        Ok(())
    })
}

fn xlsx_to_json(input: &Path) -> Result<PathBuf> {
    let range = read_first_sheet(input)?;
    let mut rows = range.rows();
    let headers = build_headers(rows.next().unwrap_or_default());
    // Keep just one JSON object in addition to calamine's sheet.
    let objects = rows.map(|row| {
        headers
            .iter()
            .zip(row)
            .map(|(name, cell)| (name.clone(), cell_to_json_value(cell)))
            .collect::<Map<_, _>>()
    });
    write_atomic(input, Format::Json, |file| {
        let mut writer = BufWriter::new(file);
        serde_json::Serializer::pretty(&mut writer)
            .collect_seq(objects)
            .map_err(|err| {
                if err.is_io() {
                    return FliqError::Io(err.into());
                }
                FliqError::document(Code::SheetWrite, format!("failed to write JSON: {err}"))
            })?;
        writer.write_all(b"\n")?;
        writer.flush()?;
        Ok(())
    })
}

fn read_first_sheet(input: &Path) -> Result<Range<Data>> {
    let file = File::open(input)?;
    let mut workbook: Xlsx<_> = Xlsx::new(BufReader::new(file)).map_err(|err| {
        FliqError::document(
            Code::WorkbookUnreadable,
            format!("failed to open XLSX workbook: {err}"),
        )
    })?;
    match workbook.worksheet_range_at(0) {
        Some(Ok(range)) => Ok(range),
        Some(Err(err)) => Err(FliqError::document(
            Code::WorkbookUnreadable,
            format!("failed to read first worksheet: {err}"),
        )),
        None => Err(FliqError::document(
            Code::WorkbookUnreadable,
            "XLSX workbook contains no worksheets",
        )),
    }
}

fn write_csv_cell(
    worksheet: &mut Worksheet,
    row: u32,
    col: u16,
    raw: &str,
    decimal_comma: bool,
    text_format: &XlsxFormat,
) -> Result<()> {
    if raw.is_empty() {
        return Ok(());
    }

    if raw.eq_ignore_ascii_case("true") {
        worksheet
            .write_boolean(row, col, true)
            .map_err(xlsx_write_err)?;
        return Ok(());
    }
    if raw.eq_ignore_ascii_case("false") {
        worksheet
            .write_boolean(row, col, false)
            .map_err(xlsx_write_err)?;
        return Ok(());
    }

    // Never emit formulas from untrusted CSV input; write non-numeric
    // formula-triggering cells and leading-zero codes as explicit text.
    if let Some(number) = parse_csv_number(raw, decimal_comma) {
        worksheet
            .write_number(row, col, number)
            .map_err(xlsx_write_err)?;
        return Ok(());
    }

    if needs_text_format(raw) {
        worksheet
            .write_string_with_format(row, col, raw, text_format)
            .map_err(xlsx_write_err)?;
    } else {
        worksheet
            .write_string(row, col, raw)
            .map_err(xlsx_write_err)?;
    }
    Ok(())
}

/// Matches `[1-9]\d{0,2}(\.\d{3})+`, which is valid European thousands grouping
/// before a comma decimal or ambiguous on its own without one.
fn is_ambiguous_grouped(unsigned: &str) -> bool {
    let mut parts = unsigned.split('.');
    let Some(first) = parts.next() else {
        return false;
    };
    if !(1..=3).contains(&first.len())
        || first.starts_with('0')
        || !first.bytes().all(|b| b.is_ascii_digit())
    {
        return false;
    }
    let mut count = 0usize;
    for part in parts {
        if part.len() != 3 || !part.bytes().all(|b| b.is_ascii_digit()) {
            return false;
        }
        count += 1;
    }
    count > 0
}

#[derive(PartialEq, Eq)]
enum Decimal {
    Zero,
    NonZero { digits: String, exp: i64 },
}

fn canonical_decimal(s: &str) -> Option<Decimal> {
    let unsigned = s.strip_prefix('-').unwrap_or(s);
    let (mantissa, exp_str) = match unsigned.split_once(['e', 'E']) {
        Some((m, e)) => (m, Some(e)),
        None => (unsigned, None),
    };
    let (int_part, frac_part) = match mantissa.split_once('.') {
        Some((i, f)) => (i, f),
        None => (mantissa, ""),
    };
    if int_part.is_empty() && frac_part.is_empty() {
        return None;
    }
    if !int_part.bytes().all(|b| b.is_ascii_digit())
        || !frac_part.bytes().all(|b| b.is_ascii_digit())
    {
        return None;
    }
    let explicit_exp = match exp_str {
        Some(e) => e.parse::<i64>().ok()?,
        None => 0,
    };
    let mut digits = String::with_capacity(int_part.len() + frac_part.len());
    digits.push_str(int_part);
    digits.push_str(frac_part);
    let Some(first_nz) = digits.bytes().position(|b| b != b'0') else {
        return Some(Decimal::Zero);
    };
    let last_nz = digits.bytes().rposition(|b| b != b'0').unwrap();
    let exp = explicit_exp.checked_add(int_part.len() as i64 - 1 - first_nz as i64)?;
    Some(Decimal::NonZero {
        digits: digits[first_nz..=last_nz].to_owned(),
        exp,
    })
}

/// Parses a dot-decimal string only when `f64`'s shortest round-trip decimal
/// representation matches the input digits, rejecting rounding and underflow.
fn parse_dot_number(raw: &str) -> Option<f64> {
    let value = raw.parse::<f64>().ok()?;
    if !value.is_finite() {
        return None;
    }
    let input = canonical_decimal(raw)?;
    let formatted = format!("{value:e}");
    (canonical_decimal(&formatted)? == input).then_some(value)
}

fn parse_csv_number(raw: &str, decimal_comma: bool) -> Option<f64> {
    if raw.is_empty() || raw.starts_with('+') {
        return None;
    }
    let (sign, unsigned) = match raw.strip_prefix('-') {
        Some(rest) => ("-", rest),
        None => ("", raw),
    };
    let [first, rest @ ..] = unsigned.as_bytes() else {
        return None;
    };
    if !first.is_ascii_digit() {
        return None;
    }
    // Preserve leading zeros such as "007", "01234", "-007", or "00.5".
    if *first == b'0' && rest.first().is_some_and(u8::is_ascii_digit) {
        return None;
    }
    if decimal_comma {
        if let Some((int_part, frac_part)) = unsigned.split_once(',') {
            if frac_part.is_empty()
                || !frac_part.as_bytes()[0].is_ascii_digit()
                || frac_part.contains([',', '.'])
            {
                return None;
            }
            let normalized_int = if int_part.contains('.') {
                if !is_ambiguous_grouped(int_part) {
                    return None;
                }
                int_part.replace('.', "")
            } else {
                if !int_part.bytes().all(|b| b.is_ascii_digit()) {
                    return None;
                }
                int_part.to_owned()
            };
            let normalized = format!("{sign}{normalized_int}.{frac_part}");
            return parse_dot_number(&normalized);
        }
        // Without a decimal comma, "1.250" could be 1250 or 1.25.
        if is_ambiguous_grouped(unsigned) {
            return None;
        }
    }
    // Preserve large integer identifiers that exceed exact IEEE-754 f64 precision.
    if unsigned.bytes().all(|byte| byte.is_ascii_digit()) {
        let int_val = raw.parse::<i64>().ok()?;
        if int_val.unsigned_abs() > MAX_EXACT_F64_INT as u64 {
            return None;
        }
        return Some(int_val as f64);
    }
    parse_dot_number(raw)
}

fn is_formula_like(raw: &str) -> bool {
    let trimmed = raw.trim_start_matches([' ', '\t', '\r', '\n']);
    matches!(
        raw.as_bytes().first(),
        Some(b'=' | b'+' | b'-' | b'@' | b'\t' | b'\r')
    ) || matches!(trimmed.as_bytes().first(), Some(b'=' | b'+' | b'-' | b'@'))
}

/// A CSV cannot mark a cell as text, so a spreadsheet program would run one
/// that looks like a formula. An apostrophe prevents that. After + - and @ only
/// a function call or an external command (`+cmd|'/c calc'!A1`) counts, so that
/// phone numbers, lists and user names stay as they are.
fn plain_text(text: &str) -> String {
    let start = text.trim_start();
    let runs = match start.as_bytes().first() {
        Some(b'=') => true,
        Some(b'+' | b'-' | b'@') => {
            (start.contains('|') && start.contains('!'))
                || start.match_indices('(').any(|(end, _)| {
                    start[..end]
                        .chars()
                        .rev()
                        .take_while(|c| c.is_alphanumeric() || matches!(c, '.' | '_'))
                        .any(char::is_alphabetic)
                })
        }
        _ => false,
    };
    if runs {
        format!("'{text}")
    } else {
        text.to_owned()
    }
}

fn has_leading_zero_digits(raw: &str) -> bool {
    let unsigned = raw.strip_prefix('-').unwrap_or(raw);
    matches!(unsigned.as_bytes(), [b'0', second, ..] if second.is_ascii_digit())
}

fn is_digit_string(raw: &str) -> bool {
    let unsigned = raw.strip_prefix('-').unwrap_or(raw);
    !unsigned.is_empty() && unsigned.bytes().all(|byte| byte.is_ascii_digit())
}

fn needs_text_format(raw: &str) -> bool {
    is_formula_like(raw) || has_leading_zero_digits(raw) || is_digit_string(raw)
}

fn build_headers(header_row: &[Data]) -> Vec<String> {
    let mut used = HashSet::with_capacity(header_row.len());
    let mut next_suffix: HashMap<String, usize> = HashMap::new();
    let mut headers = Vec::with_capacity(header_row.len());

    for (col_idx, cell) in header_row.iter().enumerate() {
        let raw = cell_to_csv_string(cell);
        let trimmed = raw.trim();
        let base = if trimmed.is_empty() {
            format!("column_{}", col_idx + 1)
        } else {
            trimmed.to_owned()
        };

        let unique = if used.insert(base.clone()) {
            base
        } else {
            let suffix = next_suffix.entry(base.clone()).or_insert(2);
            loop {
                let candidate = format!("{base}_{suffix}");
                *suffix += 1;
                if used.insert(candidate.clone()) {
                    break candidate;
                }
            }
        };
        headers.push(unique);
    }

    headers
}

fn cell_to_csv_string(cell: &Data) -> String {
    match cell {
        Data::Empty => String::new(),
        Data::String(text) => text.clone(),
        Data::Int(value) => value.to_string(),
        Data::Float(value) => format_float(*value),
        Data::Bool(value) => value.to_string(),
        Data::DateTime(dt) => {
            if dt.is_datetime() {
                format_excel_datetime(dt)
            } else {
                format_float(dt.as_f64())
            }
        }
        Data::DateTimeIso(text) | Data::DurationIso(text) => text.clone(),
        Data::Error(err) => err.to_string(),
    }
}

fn cell_to_json_value(cell: &Data) -> Value {
    match cell {
        Data::Empty => Value::Null,
        Data::String(text) => Value::String(text.clone()),
        Data::Int(value) => Value::Number((*value).into()),
        Data::Float(value) => float_to_json_value(*value),
        Data::Bool(value) => Value::Bool(*value),
        Data::DateTime(dt) => {
            if dt.is_datetime() {
                Value::String(format_excel_datetime(dt))
            } else {
                float_to_json_value(dt.as_f64())
            }
        }
        Data::DateTimeIso(text) | Data::DurationIso(text) => Value::String(text.clone()),
        Data::Error(err) => Value::String(err.to_string()),
    }
}

fn exact_f64_to_i64(value: f64) -> Option<i64> {
    if value.is_finite() && value.fract() == 0.0 && value.abs() <= MAX_EXACT_F64_INT_F64 {
        Some(value as i64)
    } else {
        None
    }
}

fn format_float(value: f64) -> String {
    if value == 0.0 {
        return "0".to_owned();
    }
    if let Some(int_val) = exact_f64_to_i64(value) {
        return int_val.to_string();
    }
    value.to_string()
}

fn float_to_json_value(value: f64) -> Value {
    if !value.is_finite() {
        return Value::Null;
    }
    if let Some(int_val) = exact_f64_to_i64(value) {
        return Value::Number(int_val.into());
    }
    Number::from_f64(value).map_or(Value::Null, Value::Number)
}

fn format_excel_datetime(dt: &ExcelDateTime) -> String {
    let (year, month, day, hour, minute, second, milli) = dt.to_ymd_hms_milli();
    if hour == 0 && minute == 0 && second == 0 && milli == 0 {
        format!("{year:04}-{month:02}-{day:02}")
    } else if milli == 0 {
        format!("{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}")
    } else {
        format!("{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}.{milli:03}")
    }
}

fn csv_read_err(err: csv::Error) -> FliqError {
    csv_err(err, Code::CsvUnreadable, "read")
}

fn csv_err(err: csv::Error, code: Code, verb: &str) -> FliqError {
    let text = format!("failed to {verb} CSV: {err}");
    match err.into_kind() {
        csv::ErrorKind::Io(err) => err.into(),
        _ => FliqError::document(code, text),
    }
}

fn xlsx_write_err(err: XlsxError) -> FliqError {
    let code = match err {
        XlsxError::IoError(err) => return err.into(),
        XlsxError::RowColumnLimitError | XlsxError::MaxStringLengthExceeded => Code::SheetTooLarge,
        _ => Code::SheetWrite,
    };
    FliqError::document(code, format!("failed to write XLSX: {err}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn write_sample_workbook(path: &Path) {
        let mut workbook = Workbook::new();

        let first = workbook.add_worksheet();
        first.write_string(0, 0, "name").unwrap();
        // Leave (0, 1) unwritten to exercise blank header generation.
        first.write_string(0, 2, "name").unwrap();
        first.write_string(0, 3, "name_2").unwrap();
        first.write_string(0, 4, "column_2").unwrap();
        first.write_string(0, 5, "score").unwrap();
        first.write_string(0, 6, "active").unwrap();
        first.write_string(0, 7, "zip").unwrap();
        first.write_string(0, 8, "notes").unwrap();

        first.write_string(1, 0, "Alice").unwrap();
        first.write_number(1, 1, 10.0).unwrap();
        first.write_string(1, 2, "A-alt").unwrap();
        first.write_string(1, 3, "A-extra").unwrap();
        first.write_string(1, 4, "col2-val").unwrap();
        first.write_number(1, 5, 98.5).unwrap();
        first.write_boolean(1, 6, true).unwrap();
        first.write_string(1, 7, "00701").unwrap();
        // Leave (1, 8) empty to test null/empty serialization.

        first.write_string(2, 0, "Bob, Jr.").unwrap();
        first.write_number(2, 1, -5.0).unwrap();
        first.write_string(2, 2, "B-alt").unwrap();
        first.write_string(2, 3, "B-extra").unwrap();
        first.write_string(2, 4, "other").unwrap();
        first.write_number(2, 5, 42.0).unwrap();
        first.write_boolean(2, 6, false).unwrap();
        first.write_string(2, 7, "01234").unwrap();
        first.write_string(2, 8, "quoted \"text\"").unwrap();

        let second = workbook.add_worksheet();
        second.write_string(0, 0, "ignored_header").unwrap();
        second.write_string(1, 0, "second_sheet_only").unwrap();

        workbook.save(path).unwrap();
    }

    fn assert_number(cell: &Data, expected: f64) {
        match cell {
            Data::Float(value) => assert_eq!(*value, expected),
            Data::Int(value) => assert_eq!(*value as f64, expected),
            other => panic!("expected numeric cell {expected}, got {other:?}"),
        }
    }

    #[test]
    fn exported_text_cannot_run_as_a_formula() {
        let dir = tempfile::tempdir().unwrap();
        let input = dir.path().join("cells.xlsx");
        let runs = [
            "=1+1",
            " =HYPERLINK(\"http://example.com\")",
            "+cmd|'/c calc'!A1",
            "@SUM(A1:A9)",
            "-LOG10(5)",
        ];
        let harmless = [
            "+90 (532) 000 00 00",
            "+90(532)0000000",
            "-5 (yaklaşık)",
            "- madde",
            "@fliq",
            "a=b",
        ];
        let mut workbook = Workbook::new();
        let sheet = workbook.add_worksheet();
        for (row, text) in runs.iter().chain(&harmless).enumerate() {
            sheet.write_string(row as u32, 0, *text).unwrap();
            sheet.write_number(row as u32, 1, -5.0).unwrap();
        }
        workbook.save(&input).unwrap();
        let output = xlsx_to_csv_with(&input, false).unwrap();
        let bytes = fs::read(output).unwrap();
        assert!(bytes.starts_with(b"\xef\xbb\xbf"));
        let rows: Vec<_> = csv::ReaderBuilder::new()
            .has_headers(false)
            .from_reader(&bytes[3..])
            .into_records()
            .map(|row| row.unwrap())
            .collect();
        for (row, text) in rows.iter().zip(runs) {
            assert_eq!(row[0], format!("'{text}"));
            assert_eq!(&row[1], "-5");
        }
        for (row, text) in rows[runs.len()..].iter().zip(harmless) {
            assert_eq!(&row[0], text);
        }
    }

    #[test]
    fn csv_to_xlsx_preserves_types_and_leading_zeros() {
        let dir = tempfile::tempdir().unwrap();
        let input = dir.path().join("records.csv");
        fs::write(
            &input,
            "\u{feff}code,count,ratio,flag,neg,big_id,phone,nan_text,empty\n\
             007,42,3.5,true,-12,123456789012345678,+15550199,NaN,\n\
             -007,0,0.5,FALSE,00.5,01234,,inf,ragged,extra\n",
        )
        .unwrap();

        let output = convert(&input, Format::Csv, Format::Xlsx).unwrap();
        assert_eq!(output, dir.path().join("records.xlsx"));

        let range = read_first_sheet(&output).unwrap();
        assert_eq!(range.height(), 3);
        assert_eq!(range.width(), 10);

        let header: Vec<String> = range
            .rows()
            .next()
            .unwrap()
            .iter()
            .map(cell_to_csv_string)
            .collect();
        assert_eq!(header[0], "code");

        let row1 = range.rows().nth(1).unwrap();
        assert_eq!(row1[0], Data::String("007".into()));
        assert_number(&row1[1], 42.0);
        assert_number(&row1[2], 3.5);
        assert_eq!(row1[3], Data::Bool(true));
        assert_number(&row1[4], -12.0);
        assert_eq!(row1[5], Data::String("123456789012345678".into()));
        assert_eq!(row1[6], Data::String("+15550199".into()));
        assert_eq!(row1[7], Data::String("NaN".into()));
        assert_eq!(row1[8], Data::Empty);

        let row2 = range.rows().nth(2).unwrap();
        assert_eq!(row2[0], Data::String("-007".into()));
        assert_number(&row2[1], 0.0);
        assert_number(&row2[2], 0.5);
        assert_eq!(row2[3], Data::Bool(false));
        assert_eq!(row2[4], Data::String("00.5".into()));
        assert_eq!(row2[5], Data::String("01234".into()));
        assert_eq!(row2[6], Data::Empty);
        assert_eq!(row2[7], Data::String("inf".into()));
        assert_eq!(row2[8], Data::String("ragged".into()));
        assert_eq!(row2[9], Data::String("extra".into()));
    }

    #[test]
    fn csv_to_xlsx_avoids_formula_injection() {
        let dir = tempfile::tempdir().unwrap();
        let input = dir.path().join("formulas.csv");
        fs::write(
            &input,
            "a,b,c,d,e\n\"=SUM(A1:A2)\",\"+1+1\",\"-1+1\",\"@SUM(1,2)\",\"\t=CMD|' /C calc'!A0\"\n",
        )
        .unwrap();

        let output = convert(&input, Format::Csv, Format::Xlsx).unwrap();
        let mut workbook: Xlsx<_> =
            Xlsx::new(BufReader::new(File::open(&output).unwrap())).unwrap();
        let sheet_name = workbook.sheet_names()[0].clone();

        let formulas = workbook.worksheet_formula(&sheet_name).unwrap();
        assert!(formulas.rows().flatten().all(String::is_empty));

        let range = workbook.worksheet_range(&sheet_name).unwrap();
        let row = range.rows().nth(1).unwrap();
        assert_eq!(row[0], Data::String("=SUM(A1:A2)".into()));
        assert_eq!(row[1], Data::String("+1+1".into()));
        assert_eq!(row[2], Data::String("-1+1".into()));
        assert_eq!(row[3], Data::String("@SUM(1,2)".into()));
        assert_eq!(row[4], Data::String("\t=CMD|' /C calc'!A0".into()));
    }

    #[test]
    fn xlsx_to_csv_reads_first_sheet_only() {
        let dir = tempfile::tempdir().unwrap();
        let input = dir.path().join("book.xlsx");
        write_sample_workbook(&input);

        let output = xlsx_to_csv_with(&input, false).unwrap();
        assert_eq!(output, dir.path().join("book.csv"));

        let csv_text = fs::read_to_string(&output).unwrap();
        assert!(!csv_text.contains("second_sheet_only"));

        let mut reader = csv::ReaderBuilder::new()
            .has_headers(false)
            .from_reader(csv_text.as_bytes());
        let rows: Vec<Vec<String>> = reader
            .records()
            .map(|rec| rec.unwrap().iter().map(str::to_owned).collect())
            .collect();

        assert_eq!(rows.len(), 3);
        assert_eq!(
            rows[1],
            vec!["Alice", "10", "A-alt", "A-extra", "col2-val", "98.5", "true", "00701", ""]
        );
        assert_eq!(
            rows[2],
            vec![
                "Bob, Jr.",
                "-5",
                "B-alt",
                "B-extra",
                "other",
                "42",
                "false",
                "01234",
                "quoted \"text\""
            ]
        );
    }

    #[test]
    fn xlsx_to_json_outputs_typed_objects_with_unique_headers() {
        let dir = tempfile::tempdir().unwrap();
        let input = dir.path().join("book.xlsx");
        write_sample_workbook(&input);

        let output = convert(&input, Format::Xlsx, Format::Json).unwrap();
        assert_eq!(output, dir.path().join("book.json"));

        let json_text = fs::read_to_string(&output).unwrap();
        assert!(!json_text.contains("second_sheet_only"));

        let parsed: Value = serde_json::from_str(&json_text).unwrap();
        let rows = parsed.as_array().unwrap();
        assert_eq!(rows.len(), 2);

        let first = rows[0].as_object().unwrap();
        assert_eq!(first.len(), 9);
        assert_eq!(first.get("name"), Some(&Value::String("Alice".into())));
        assert_eq!(first.get("column_2"), Some(&Value::Number(10.into())));
        assert_eq!(first.get("name_2"), Some(&Value::String("A-alt".into())));
        assert_eq!(
            first.get("name_2_2"),
            Some(&Value::String("A-extra".into()))
        );
        assert_eq!(
            first.get("column_2_2"),
            Some(&Value::String("col2-val".into()))
        );
        assert_eq!(first.get("score").and_then(Value::as_f64), Some(98.5));
        assert_eq!(first.get("active"), Some(&Value::Bool(true)));
        assert_eq!(first.get("zip"), Some(&Value::String("00701".into())));
        assert_eq!(first.get("notes"), Some(&Value::Null));

        let second = rows[1].as_object().unwrap();
        assert_eq!(second.get("score"), Some(&Value::Number(42.into())));
        assert_eq!(second.get("column_2"), Some(&Value::Number((-5).into())));
        assert_eq!(second.get("active"), Some(&Value::Bool(false)));
        assert_eq!(second.get("zip"), Some(&Value::String("01234".into())));
        assert_eq!(
            second.get("notes"),
            Some(&Value::String("quoted \"text\"".into()))
        );
    }

    #[test]
    fn empty_and_header_only_sheets_succeed() {
        let dir = tempfile::tempdir().unwrap();

        let empty_csv = dir.path().join("empty.csv");
        fs::write(&empty_csv, b"").unwrap();
        let empty_xlsx = convert(&empty_csv, Format::Csv, Format::Xlsx).unwrap();
        let empty_json = convert(&empty_xlsx, Format::Xlsx, Format::Json).unwrap();
        assert_eq!(
            serde_json::from_str::<Value>(&fs::read_to_string(&empty_json).unwrap()).unwrap(),
            Value::Array(Vec::new())
        );
        let empty_csv_out = xlsx_to_csv_with(&empty_xlsx, false).unwrap();
        assert_eq!(fs::read_to_string(&empty_csv_out).unwrap(), "");

        let header_only_xlsx = dir.path().join("header_only.xlsx");
        let mut workbook = Workbook::new();
        let sheet = workbook.add_worksheet();
        sheet.write_string(0, 0, "only_col").unwrap();
        workbook.save(&header_only_xlsx).unwrap();

        let header_json = convert(&header_only_xlsx, Format::Xlsx, Format::Json).unwrap();
        assert_eq!(
            serde_json::from_str::<Value>(&fs::read_to_string(&header_json).unwrap()).unwrap(),
            Value::Array(Vec::new())
        );
    }

    #[test]
    fn roundtrip_csv_to_xlsx_to_json_preserves_values() {
        let dir = tempfile::tempdir().unwrap();
        let csv_path = dir.path().join("roundtrip.csv");
        fs::write(
            &csv_path,
            "id,zip,amount,ok,formula\n1,00420,19.75,true,\"=1+1\"\n",
        )
        .unwrap();

        let xlsx_path = convert(&csv_path, Format::Csv, Format::Xlsx).unwrap();
        let json_path = convert(&xlsx_path, Format::Xlsx, Format::Json).unwrap();

        let parsed: Value = serde_json::from_str(&fs::read_to_string(&json_path).unwrap()).unwrap();
        let row = parsed.as_array().unwrap()[0].as_object().unwrap();
        assert_eq!(row.get("id"), Some(&Value::Number(1.into())));
        assert_eq!(row.get("zip"), Some(&Value::String("00420".into())));
        assert_eq!(row.get("amount").and_then(Value::as_f64), Some(19.75));
        assert_eq!(row.get("ok"), Some(&Value::Bool(true)));
        assert_eq!(row.get("formula"), Some(&Value::String("=1+1".into())));
    }

    #[test]
    fn build_headers_deduplicates_blank_whitespace_and_collisions() {
        let headers = build_headers(&[
            Data::Empty,
            Data::String("   ".into()),
            Data::String("column_1".into()),
            Data::String("x".into()),
            Data::String("x_2".into()),
            Data::String("x".into()),
        ]);
        assert_eq!(
            headers,
            vec!["column_1", "column_2", "column_1_2", "x", "x_2", "x_3"]
        );
    }

    #[test]
    fn malformed_missing_and_unsupported_inputs_do_not_panic() {
        let dir = tempfile::tempdir().unwrap();

        // Half a UTF-16 character, and binary data. No system reads these as text.
        for bytes in [&b"\xff\xfea\0b"[..], b"a,\xff\0"] {
            let bad_csv = dir.path().join("bad.csv");
            fs::write(&bad_csv, bytes).unwrap();
            assert!(matches!(
                convert(&bad_csv, Format::Csv, Format::Xlsx),
                Err(FliqError::Document(_))
            ));
            assert!(!dir.path().join("bad.xlsx").exists());
        }

        // Garbage bytes as XLSX.
        let garbage_xlsx = dir.path().join("garbage.xlsx");
        fs::write(&garbage_xlsx, b"not a valid zip or xlsx file").unwrap();
        assert!(matches!(
            convert(&garbage_xlsx, Format::Xlsx, Format::Csv),
            Err(FliqError::Document(_))
        ));
        assert!(matches!(
            convert(&garbage_xlsx, Format::Xlsx, Format::Json),
            Err(FliqError::Document(_))
        ));
        assert!(!dir.path().join("garbage.csv").exists());
        assert!(!dir.path().join("garbage.json").exists());

        // Empty 0-byte XLSX.
        let zero_xlsx = dir.path().join("zero.xlsx");
        fs::write(&zero_xlsx, b"").unwrap();
        assert!(matches!(
            convert(&zero_xlsx, Format::Xlsx, Format::Csv),
            Err(FliqError::Document(_))
        ));

        // Truncated XLSX.
        let valid_xlsx = dir.path().join("valid.xlsx");
        write_sample_workbook(&valid_xlsx);
        let full_bytes = fs::read(&valid_xlsx).unwrap();
        let truncated_xlsx = dir.path().join("truncated.xlsx");
        fs::write(&truncated_xlsx, &full_bytes[..full_bytes.len() / 2]).unwrap();
        assert!(matches!(
            convert(&truncated_xlsx, Format::Xlsx, Format::Json),
            Err(FliqError::Document(_))
        ));

        // Missing file returns IO error.
        let missing = dir.path().join("missing.xlsx");
        assert!(matches!(
            convert(&missing, Format::Xlsx, Format::Csv),
            Err(FliqError::Io(_))
        ));

        // Unsupported format pairs.
        assert!(matches!(
            convert(&valid_xlsx, Format::Csv, Format::Json),
            Err(FliqError::UnsupportedFormat)
        ));
        assert!(matches!(
            convert(&valid_xlsx, Format::Csv, Format::Csv),
            Err(FliqError::UnsupportedFormat)
        ));
        assert!(matches!(
            convert(&valid_xlsx, Format::Xlsx, Format::Xlsx),
            Err(FliqError::UnsupportedFormat)
        ));
        assert!(matches!(
            convert(&valid_xlsx, Format::Json, Format::Csv),
            Err(FliqError::UnsupportedFormat)
        ));
    }

    #[test]
    fn detects_semicolon_tab_sep_directive_and_keeps_comma_with_semicolons() {
        let dir = tempfile::tempdir().unwrap();

        // Turkish semicolon CSV with decimal comma.
        let semi = dir.path().join("tr.csv");
        fs::write(&semi, "Ayşe;İzmir;12,50\n").unwrap();
        let xlsx = convert(&semi, Format::Csv, Format::Xlsx).unwrap();
        let range = read_first_sheet(&xlsx).unwrap();
        let row = range.rows().next().unwrap();
        assert_eq!(row.len(), 3);
        assert_eq!(row[0], Data::String("Ayşe".into()));
        assert_eq!(row[1], Data::String("İzmir".into()));
        assert_number(&row[2], 12.5);

        // Comma CSV whose text contains semicolons stays comma-delimited.
        let comma = dir.path().join("comma_semi.csv");
        fs::write(&comma, "name,note\nAlice,\"a;b;c\"\nBob,\"d;e;f\"\n").unwrap();
        let range = read_first_sheet(&convert(&comma, Format::Csv, Format::Xlsx).unwrap()).unwrap();
        assert_eq!(range.width(), 2);
        assert_eq!(
            range.rows().nth(1).unwrap()[1],
            Data::String("a;b;c".into())
        );

        // Explicit sep= directive overrides detection and is omitted from the sheet.
        for (name, content, expected_a, expected_b) in [
            ("sep_semi.csv", "sep=;\n1;2,50\n", 1.0, 2.5),
            ("sep_bom.csv", "\u{feff}sep=;\r\n1;2,50\r\n", 1.0, 2.5),
            ("sep_comma.csv", "sep=,\n\"a;b\",3.5\n", 0.0, 3.5),
            ("sep_tab.csv", "sep=\t\n1\t4,25\n", 1.0, 4.25),
        ] {
            let path = dir.path().join(name);
            fs::write(&path, content).unwrap();
            let range =
                read_first_sheet(&convert(&path, Format::Csv, Format::Xlsx).unwrap()).unwrap();
            assert_eq!(range.height(), 1, "{name}");
            let row = range.rows().next().unwrap();
            if name == "sep_comma.csv" {
                assert_eq!(row[0], Data::String("a;b".into()));
            } else {
                assert_number(&row[0], expected_a);
            }
            assert_number(&row[1], expected_b);
        }

        // Single-line sep= directive leaves an empty workbook.
        let only_sep = dir.path().join("only_sep.csv");
        fs::write(&only_sep, "sep=;").unwrap();
        let range =
            read_first_sheet(&convert(&only_sep, Format::Csv, Format::Xlsx).unwrap()).unwrap();
        assert_eq!(range.height(), 0);

        // Single-column file stays single-column.
        let one_col = dir.path().join("one.csv");
        fs::write(&one_col, "item\napple\nbanana\n").unwrap();
        let range =
            read_first_sheet(&convert(&one_col, Format::Csv, Format::Xlsx).unwrap()).unwrap();
        assert_eq!(range.width(), 1);
        assert_eq!(range.height(), 3);

        // Tab file with decimal commas.
        let tsv = dir.path().join("data.csv");
        fs::write(&tsv, "ad\ttutar\tbelirsiz\nAyşe\t-7,25\t1.250\n").unwrap();
        let range = read_first_sheet(&convert(&tsv, Format::Csv, Format::Xlsx).unwrap()).unwrap();
        let row = range.rows().nth(1).unwrap();
        assert_number(&row[1], -7.25);
        assert_eq!(row[2], Data::String("1.250".into()));

        // Tab file without decimal commas keeps dot decimal.
        let tsv_dot = dir.path().join("dot.csv");
        fs::write(&tsv_dot, "name\tval\nA\t1.250\nB\t2.5\n").unwrap();
        let range =
            read_first_sheet(&convert(&tsv_dot, Format::Csv, Format::Xlsx).unwrap()).unwrap();
        assert_number(&range.rows().nth(1).unwrap()[1], 1.25);
        assert_number(&range.rows().nth(2).unwrap()[1], 2.5);
    }

    #[test]
    fn decimal_commas_do_not_hide_the_separator() {
        for (csv, expected) in [
            ("Elma;12,50\nArmut;8,25\n", b';'),
            ("1,5;2,5\n3,5;4,5\n", b';'),
            ("1,5\t2,5\n", b'\t'),
            ("1,2,3\n4,5,6\n", b','),
            ("a;b,1\nc;d,2\n", b','),
        ] {
            assert_eq!(detect_delimiter(csv.as_bytes(), false), expected, "{csv}");
        }
    }

    #[test]
    fn reads_the_unicode_text_of_excel_and_rejects_binary_data() {
        let dir = tempfile::tempdir().unwrap();
        let input = dir.path().join("unicode.csv");
        let text = "Şehir\tFiyat\r\nİzmir\t12,50\r\n";
        for little in [true, false] {
            let bytes: Vec<u8> = std::iter::once(0xfeffu16)
                .chain(text.encode_utf16())
                .flat_map(|unit| {
                    if little {
                        unit.to_le_bytes()
                    } else {
                        unit.to_be_bytes()
                    }
                })
                .collect();
            std::fs::write(&input, &bytes).unwrap();
            let sheet = read_first_sheet(&csv_to_xlsx(&input).unwrap()).unwrap();
            assert_eq!(sheet.get_value((1, 0)), Some(&Data::String("İzmir".into())));
            assert_eq!(sheet.get_value((1, 1)), Some(&Data::Float(12.5)));
            std::fs::write(&input, &bytes[..bytes.len() - 1]).unwrap();
            assert!(csv_to_xlsx(&input).is_err());
        }
        std::fs::write(&input, b"\x89PNG\0\0;1\n").unwrap();
        assert!(csv_to_xlsx(&input).is_err());
    }

    #[test]
    fn delimiter_sampling_ignores_truncated_final_record() {
        let mut bytes = Vec::new();
        for _ in 0..5000 {
            bytes.extend_from_slice(b"alpha;beta;gamma\n");
        }
        assert_eq!(detect_delimiter(&bytes, true), b';');
        assert_eq!(detect_delimiter(b"a;b;c\n1;2;3\n4,5;6;7", false), b';');
        assert_eq!(detect_delimiter(b"a,b;c\nd,e;f\n", false), b',');
    }

    #[test]
    fn semicolon_and_comma_number_rules() {
        // Semicolon (decimal comma) rules.
        assert_eq!(parse_csv_number("12,50", true), Some(12.5));
        assert_eq!(parse_csv_number("-7,25", true), Some(-7.25));
        assert_eq!(parse_csv_number("1.250,75", true), Some(1250.75));
        assert_eq!(parse_csv_number("1.234.567,89", true), Some(1_234_567.89));
        assert_eq!(parse_csv_number("0,5", true), Some(0.5));
        assert_eq!(parse_csv_number("1.250", true), None);
        assert_eq!(parse_csv_number("-1.250", true), None);
        assert_eq!(parse_csv_number("1.234.567", true), None);
        assert_eq!(parse_csv_number("00,5", true), None);
        assert_eq!(parse_csv_number("+12,50", true), None);
        assert_eq!(parse_csv_number("123456789012345678", true), None);
        assert_eq!(parse_csv_number("0.250,5", true), None);
        assert_eq!(parse_csv_number("1.25,50", true), None);
        assert_eq!(parse_csv_number("12,", true), None);
        assert_eq!(parse_csv_number(",5", true), None);

        // Comma (dot decimal only) rules.
        assert_eq!(parse_csv_number("1.250", false), Some(1.25));
        assert_eq!(parse_csv_number("12,50", false), None);
        assert_eq!(parse_csv_number("1.250,75", false), None);
        assert_eq!(parse_csv_number("00.5", false), None);
        assert_eq!(parse_csv_number("+12.50", false), None);
    }

    #[test]
    fn preserves_precision_and_rejects_underflow() {
        assert_eq!(parse_csv_number("12.50", false), Some(12.5));
        assert_eq!(parse_csv_number("0.1", false), Some(0.1));
        assert_eq!(parse_csv_number("1e3", false), Some(1000.0));
        assert_eq!(
            parse_csv_number("9007199254740992.0", false),
            Some(9_007_199_254_740_992.0)
        );
        assert_eq!(parse_csv_number("9007199254740993.0", false), None);
        assert_eq!(parse_csv_number("1e-400", false), None);
        assert_eq!(parse_csv_number("1e-324", false), None);
        assert_eq!(parse_csv_number("9.007.199.254.740.993,0", true), None);

        let dir = tempfile::tempdir().unwrap();
        let input = dir.path().join("precision.csv");
        fs::write(&input, "9007199254740993.0,1e-400,12.50,0.1,1e3\n").unwrap();
        let range = read_first_sheet(&convert(&input, Format::Csv, Format::Xlsx).unwrap()).unwrap();
        let row = range.rows().next().unwrap();
        assert_eq!(row[0], Data::String("9007199254740993.0".into()));
        assert_eq!(row[1], Data::String("1e-400".into()));
        assert_number(&row[2], 12.5);
        assert_number(&row[3], 0.1);
        assert_number(&row[4], 1000.0);
    }

    #[test]
    fn one_column_of_decimals_is_not_two_columns() {
        for text in ["Price\n12,5\n-3,25\n7\n", "12,5\r\n3,25\r\n"] {
            assert!(is_decimal_column(text.as_bytes()), "{text}");
        }
        for text in [
            "a,b\n1,2\n",
            "1,2,3\n",
            "a;b\n1,5;2\n",
            "Price\n12\n",
            "x,5\n",
        ] {
            assert!(!is_decimal_column(text.as_bytes()), "{text}");
        }
    }

    #[test]
    fn csv_follows_the_region_and_reads_back_the_same() {
        let dir = tempfile::tempdir().unwrap();
        let input = dir.path().join("prices.xlsx");
        let mut workbook = Workbook::new();
        let sheet = workbook.add_worksheet();
        for (col, text) in ["Item", "a;b", "a,b"].into_iter().enumerate() {
            sheet.write_string(0, col as u16, text).unwrap();
        }
        for (col, number) in [-12.5, 1.125, 1250.0].into_iter().enumerate() {
            sheet.write_number(1, col as u16, number).unwrap();
        }
        workbook.save(&input).unwrap();
        for (semicolons, expected) in [
            (true, "Item;\"a;b\";\"a,b\"\n-12,5;1,125;1250\n"),
            (false, "Item,\"a;b\",\"a,b\"\n-12.5,1.125,1250\n"),
        ] {
            let csv = xlsx_to_csv_with(&input, semicolons).unwrap();
            assert_eq!(fs::read_to_string(&csv).unwrap(), expected);
            let back = read_first_sheet(&csv_to_xlsx(&csv).unwrap()).unwrap();
            assert_eq!(back, read_first_sheet(&input).unwrap());
        }
    }

    #[test]
    fn punctuation_in_text_does_not_add_columns() {
        let dir = tempfile::tempdir().unwrap();
        let input = dir.path().join("people.xlsx");
        for columns in [1, 2] {
            let mut workbook = Workbook::new();
            let sheet = workbook.add_worksheet();
            for (row, text) in ["Smith, John", "Jones; Mary", "Tab\there", "He said \"no\""]
                .into_iter()
                .chain(["Smith, John"; 5])
                .enumerate()
            {
                sheet.write_string(row as u32, 0, text).unwrap();
                if columns == 2 {
                    sheet.write_number(row as u32, 1, 12.5).unwrap();
                }
            }
            workbook.save(&input).unwrap();
            for semicolons in [true, false] {
                let csv = xlsx_to_csv_with(&input, semicolons).unwrap();
                let back = read_first_sheet(&csv_to_xlsx(&csv).unwrap()).unwrap();
                assert_eq!(back, read_first_sheet(&input).unwrap());
            }
        }
    }

    #[test]
    fn xlsx_to_csv_adds_bom_only_for_non_ascii_and_roundtrips() {
        let dir = tempfile::tempdir().unwrap();

        // ASCII-only output has no BOM.
        let ascii_xlsx = dir.path().join("ascii.xlsx");
        let mut wb = Workbook::new();
        let ws = wb.add_worksheet();
        ws.write_string(0, 0, "hello, world").unwrap();
        ws.write_number(0, 1, 12.5).unwrap();
        wb.save(&ascii_xlsx).unwrap();
        let ascii_csv = xlsx_to_csv_with(&ascii_xlsx, false).unwrap();
        let ascii_bytes = fs::read(&ascii_csv).unwrap();
        assert!(!ascii_bytes.starts_with(b"\xef\xbb\xbf"));
        assert_eq!(ascii_bytes, b"\"hello, world\",12.5\n");

        // Non-ASCII output starts with BOM even when cell (0, 0) is quoted,
        // and CSV -> XLSX reads it back cleanly.
        let tr_xlsx = dir.path().join("turkish.xlsx");
        let mut wb = Workbook::new();
        let ws = wb.add_worksheet();
        ws.write_string(0, 0, "Ayşe, Jr.").unwrap();
        ws.write_string(0, 1, "İzmir").unwrap();
        ws.write_number(0, 2, 12.5).unwrap();
        wb.save(&tr_xlsx).unwrap();
        let tr_csv = xlsx_to_csv_with(&tr_xlsx, false).unwrap();
        let tr_bytes = fs::read(&tr_csv).unwrap();
        assert!(tr_bytes.starts_with(b"\xef\xbb\xbf\"Ay"));

        let back = convert(&tr_csv, Format::Csv, Format::Xlsx).unwrap();
        let range = read_first_sheet(&back).unwrap();
        let row = range.rows().next().unwrap();
        assert_eq!(row[0], Data::String("Ayşe, Jr.".into()));
        assert_eq!(row[1], Data::String("İzmir".into()));
        assert_number(&row[2], 12.5);
    }

    #[cfg(windows)]
    #[test]
    fn windows_1254_csv_decodes_and_rejects_invalid_bytes() {
        let dir = tempfile::tempdir().unwrap();
        let input = dir.path().join("win1254.csv");
        // "Ayşe;İzmir;12,50\n" in Windows-1254 (ş=0xFE, İ=0xDD).
        fs::write(&input, b"Ay\xfee;\xddzmir;12,50\n").unwrap();
        let output = csv_to_xlsx_with_code_page(&input, 1254).unwrap();
        let range = read_first_sheet(&output).unwrap();
        let row = range.rows().next().unwrap();
        assert_eq!(row[0], Data::String("Ayşe".into()));
        assert_eq!(row[1], Data::String("İzmir".into()));
        assert_number(&row[2], 12.5);

        // Japanese text cannot end after the first byte of a pair.
        let invalid = dir.path().join("invalid932.csv");
        fs::write(&invalid, [0x81]).unwrap();
        assert!(matches!(
            csv_to_xlsx_with_code_page(&invalid, 932),
            Err(FliqError::Document(_))
        ));
    }

    #[test]
    fn scan_utf8_handles_multibyte_chars_across_chunks() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("chunk.csv");
        let mut data = vec![b'a'; 8191];
        data.extend_from_slice("ş".as_bytes());
        data.extend_from_slice(b"\n");
        fs::write(&path, &data).unwrap();
        let (is_utf8, _, _) = scan_utf8(&mut File::open(&path).unwrap()).unwrap();
        assert!(is_utf8);

        let invalid = dir.path().join("bad_chunk.csv");
        let mut bad = vec![b'a'; 8191];
        bad.push(0xfe);
        fs::write(&invalid, &bad).unwrap();
        let (is_utf8, _, _) = scan_utf8(&mut File::open(&invalid).unwrap()).unwrap();
        assert!(!is_utf8);
    }
}
