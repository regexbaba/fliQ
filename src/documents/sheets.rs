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
    io::{BufReader, BufWriter, Write},
    path::{Path, PathBuf},
};

const MAX_EXACT_F64_INT: i64 = 1_i64 << 53;
const MAX_EXACT_F64_INT_F64: f64 = MAX_EXACT_F64_INT as f64;

pub(super) fn convert(input: &Path, source: Format, to: Format) -> Result<PathBuf> {
    match (source, to) {
        (Format::Csv, Format::Xlsx) => csv_to_xlsx(input),
        (Format::Xlsx, Format::Csv) => xlsx_to_csv(input),
        (Format::Xlsx, Format::Json) => xlsx_to_json(input),
        _ => Err(FliqError::UnsupportedFormat),
    }
}

fn csv_to_xlsx(input: &Path) -> Result<PathBuf> {
    let file = File::open(input)?;
    let mut reader = csv::ReaderBuilder::new()
        .has_headers(false)
        .flexible(true)
        .from_reader(file);

    let mut workbook = Workbook::new();
    let worksheet = workbook.add_worksheet();
    let text_format = XlsxFormat::new().set_num_format("@");

    for (row_idx, record) in reader.records().enumerate() {
        let record = record.map_err(csv_read_err)?;
        let row = u32::try_from(row_idx).map_err(|_| {
            FliqError::document(Code::SheetTooLarge, "CSV exceeds maximum XLSX row limit")
        })?;

        for (col_idx, raw_field) in record.iter().enumerate() {
            let col = u16::try_from(col_idx).map_err(|_| {
                FliqError::document(Code::SheetTooLarge, "CSV exceeds maximum XLSX column limit")
            })?;
            let field = if row_idx == 0 && col_idx == 0 {
                raw_field.strip_prefix('\u{feff}').unwrap_or(raw_field)
            } else {
                raw_field
            };
            write_csv_cell(worksheet, row, col, field, &text_format)?;
        }
    }

    write_atomic(input, Format::Xlsx, |file| {
        workbook.save_to_writer(file).map_err(xlsx_write_err)
    })
}

fn xlsx_to_csv(input: &Path) -> Result<PathBuf> {
    let range = read_first_sheet(input)?;
    write_atomic(input, Format::Csv, |file| {
        let mut writer = csv::Writer::from_writer(file);
        for row in range.rows() {
            writer
                .write_record(row.iter().map(|cell| match cell {
                    Data::String(text) => plain_text(text),
                    other => cell_to_csv_string(other),
                }))
                .map_err(csv_write_err)?;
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
    if let Some(number) = parse_csv_number(raw) {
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

fn parse_csv_number(raw: &str) -> Option<f64> {
    if raw.is_empty() || raw.starts_with('+') {
        return None;
    }
    let unsigned = raw.strip_prefix('-').unwrap_or(raw);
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
    // Preserve large integer identifiers that exceed exact IEEE-754 f64 precision.
    if unsigned.bytes().all(|byte| byte.is_ascii_digit()) {
        let int_val = raw.parse::<i64>().ok()?;
        if int_val.unsigned_abs() > MAX_EXACT_F64_INT as u64 {
            return None;
        }
        return Some(int_val as f64);
    }
    let value = raw.parse::<f64>().ok()?;
    if value.is_finite() {
        Some(value)
    } else {
        None
    }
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

fn csv_write_err(err: csv::Error) -> FliqError {
    csv_err(err, Code::SheetWrite, "write")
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
        let output = convert(&input, Format::Xlsx, Format::Csv).unwrap();
        let rows: Vec<_> = csv::ReaderBuilder::new()
            .has_headers(false)
            .from_path(output)
            .unwrap()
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

        let output = convert(&input, Format::Xlsx, Format::Csv).unwrap();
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
        let empty_csv_out = convert(&empty_xlsx, Format::Xlsx, Format::Csv).unwrap();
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

        // Invalid UTF-8 CSV.
        let bad_csv = dir.path().join("bad.csv");
        fs::write(&bad_csv, [0xff, 0xfe, 0x00, 0x80]).unwrap();
        assert!(matches!(
            convert(&bad_csv, Format::Csv, Format::Xlsx),
            Err(FliqError::Document(_))
        ));
        assert!(!dir.path().join("bad.xlsx").exists());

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
}
