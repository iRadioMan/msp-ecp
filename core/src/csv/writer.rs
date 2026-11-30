use std::collections::BTreeMap;
use std::fs::File;
use std::io::Write;
use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};

use crate::error::{AppError, AppResult};

#[derive(Debug, Clone)]
pub struct ExportFile {
    pub path: String,
    pub file_name: String,
    pub sha256: String,
    pub row_count: usize,
}

const BOM: [u8; 3] = [0xEF, 0xBB, 0xBF];

/// Write a CSV package atomically: UTF-8 BOM, header, rows, CRLF, given
/// separator. After writing, the file is read back and verified; on any
/// mismatch it is deleted and `E_CSV_SELFCHECK` returned.
pub fn write_package(
    dir: &Path,
    file_name: &str,
    separator: u8,
    header: &[&str],
    rows: &[BTreeMap<String, String>],
) -> AppResult<ExportFile> {
    std::fs::create_dir_all(dir)?;
    let path = dir.join(file_name);
    let tmp: PathBuf = dir.join(format!("{file_name}.tmp"));

    {
        let mut file = File::create(&tmp)?;
        file.write_all(&BOM)?;
        let mut wtr = csv::WriterBuilder::new()
            .delimiter(separator)
            .terminator(csv::Terminator::CRLF)
            .quote_style(csv::QuoteStyle::Necessary)
            .from_writer(file);
        wtr.write_record(header)?;
        for row in rows {
            let record: Vec<&str> = header
                .iter()
                .map(|col| row.get(*col).map(|s| s.as_str()).unwrap_or(""))
                .collect();
            wtr.write_record(record)?;
        }
        wtr.flush()?;
        let file = wtr
            .into_inner()
            .map_err(|e| AppError::new("E_CSV", format!("Ошибка записи CSV: {}", e)))?;
        file.sync_all()?;
    }

    // Self-check: read back and verify header + row count.
    let (read_header, read_rows) = super::reader::read_with_separator(&tmp, separator)?;
    let ok_header = read_header.len() == header.len()
        && read_header.iter().zip(header.iter()).all(|(a, b)| a == b);
    if !ok_header || read_rows.len() != rows.len() {
        let _ = std::fs::remove_file(&tmp);
        return Err(AppError::new(
            "E_CSV_SELFCHECK",
            "Самопроверка CSV не пройдена (заголовок или число строк не совпало)",
        )
        .with_details(format!(
            "header {} vs {}, rows {} vs {}",
            read_header.len(),
            header.len(),
            read_rows.len(),
            rows.len()
        )));
    }

    std::fs::rename(&tmp, &path)?;
    let bytes = std::fs::read(&path)?;
    let sha256 = hex_sha256(&bytes);
    Ok(ExportFile {
        path: path.to_string_lossy().to_string(),
        file_name: file_name.to_string(),
        sha256,
        row_count: rows.len(),
    })
}

pub fn hex_sha256(bytes: &[u8]) -> String {
    let mut h = Sha256::new();
    h.update(bytes);
    h.finalize().iter().map(|b| format!("{b:02x}")).collect()
}
