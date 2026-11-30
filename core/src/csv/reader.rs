use std::path::Path;

use crate::error::AppResult;

/// Read a CSV file with an explicit separator. Returns (header, rows).
pub fn read_with_separator(path: &Path, separator: u8) -> AppResult<(Vec<String>, Vec<Vec<String>>)> {
    let mut rdr = csv::ReaderBuilder::new()
        .delimiter(separator)
        .has_headers(true)
        .flexible(true)
        .from_path(path)?;
    let header: Vec<String> = rdr.headers()?.iter().map(|s| s.to_string()).collect();
    let mut rows = Vec::new();
    for rec in rdr.records() {
        let rec = rec?;
        rows.push(rec.iter().map(|s| s.to_string()).collect());
    }
    Ok((header, rows))
}

/// Detect the delimiter from the header line (`;` vs `,`) and read.
pub fn read_auto(path: &Path) -> AppResult<(Vec<String>, Vec<Vec<String>>)> {
    let sep = detect_separator(path)?;
    read_with_separator(path, sep)
}

pub fn detect_separator(path: &Path) -> AppResult<u8> {
    let bytes = std::fs::read(path)?;
    // Skip UTF-8 BOM for inspection.
    let text = String::from_utf8_lossy(&bytes);
    let first_line = text.lines().next().unwrap_or("");
    let semi = first_line.matches(';').count();
    let comma = first_line.matches(',').count();
    Ok(if semi > comma { b';' } else { b',' })
}
