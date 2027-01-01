// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Marreq

//! Rows of an uploaded `.xlsx` or CSV file, read within fixed limits.
//!
//! A few kilobytes can describe a huge sheet: two cells far apart, a text that
//! compresses very well, or one text used by every cell. So the limits apply to
//! what is read, not to what the file says about itself, and a sheet is never
//! turned into a full grid before it is known to be small enough.

use std::collections::BTreeMap;
use std::io::{self, Cursor, Read};

use anyhow::{Result, anyhow, bail};
use calamine::{Data, DataRef, Reader, Xlsx, open_workbook_from_rs};
use csv::{ReaderBuilder, StringRecord};
use zip::ZipArchive;

/// What one file may hold.
#[derive(Debug, Clone, Copy)]
struct Limits {
    /// Files inside the `.xlsx` archive.
    entries: usize,
    /// Size of the `.xlsx` contents once decompressed.
    unpacked_bytes: u64,
    /// Rows with content, the header included.
    rows: usize,
    columns: usize,
    /// Rows × columns; CSV records can differ in length.
    cells: usize,
    /// Text of all cells.
    text_bytes: usize,
}

const LIMITS: Limits = Limits {
    entries: 10_000,
    unpacked_bytes: 64 * 1024 * 1024,
    rows: 50_000,
    columns: 256,
    cells: 1_000_000,
    text_bytes: 64 * 1024 * 1024,
};

type Rows = std::vec::IntoIter<Vec<String>>;

/// The non-empty rows of the first sheet, all with the same number of cells.
pub(super) fn read_xlsx(bytes: &[u8]) -> Result<Rows> {
    read_xlsx_within(bytes, LIMITS)
}

/// The non-empty records of a CSV file.
pub(super) fn read_csv(bytes: &[u8]) -> Result<Rows> {
    read_csv_within(bytes, LIMITS)
}

/// Rows accepted so far, checked against the limits as they grow.
struct Budget {
    limits: Limits,
    text_bytes: usize,
}

impl Budget {
    fn new(limits: Limits) -> Self {
        Self {
            limits,
            text_bytes: 0,
        }
    }

    fn check_size(&self, rows: usize, columns: usize, cells: usize) -> Result<()> {
        if rows > self.limits.rows {
            bail!("the file has more than {} rows", self.limits.rows);
        }
        if columns > self.limits.columns {
            bail!("the file has more than {} columns", self.limits.columns);
        }
        if cells > self.limits.cells {
            bail!("the file has more than {} cells", self.limits.cells);
        }
        Ok(())
    }

    fn add_text(&mut self, bytes: usize) -> Result<()> {
        self.text_bytes = self.text_bytes.saturating_add(bytes);
        if self.text_bytes > self.limits.text_bytes {
            bail!(
                "the file has more than {} MiB of text",
                self.limits.text_bytes / (1024 * 1024)
            );
        }
        Ok(())
    }
}

/// Decompress every entry, without keeping it, to learn its real size. The sizes
/// in the archive's own headers may be false.
fn check_archive(bytes: &[u8], limits: Limits) -> Result<()> {
    let invalid = |e: &dyn std::fmt::Display| anyhow!("failed to read spreadsheet: {e}");
    let mut archive = ZipArchive::new(Cursor::new(bytes)).map_err(|e| invalid(&e))?;
    if archive.len() > limits.entries {
        bail!("the spreadsheet contains too many files");
    }
    let mut left = limits.unpacked_bytes;
    for index in 0..archive.len() {
        let entry = archive.by_index(index).map_err(|e| invalid(&e))?;
        let size = io::copy(&mut entry.take(left + 1), &mut io::sink()).map_err(|e| invalid(&e))?;
        left = left.checked_sub(size).ok_or_else(|| {
            anyhow!(
                "the spreadsheet expands to more than {} MiB",
                limits.unpacked_bytes / (1024 * 1024)
            )
        })?;
    }
    Ok(())
}

fn read_xlsx_within(bytes: &[u8], limits: Limits) -> Result<Rows> {
    check_archive(bytes, limits)?;
    let mut workbook: Xlsx<_> = open_workbook_from_rs(Cursor::new(bytes))
        .map_err(|e: calamine::XlsxError| anyhow!("failed to read spreadsheet: {e}"))?;
    let sheet = workbook
        .sheet_names()
        .first()
        .cloned()
        .ok_or_else(|| anyhow!("spreadsheet has no sheets"))?;
    let failed = |e: calamine::XlsxError| anyhow!("Failed to read sheet `{sheet}`: {e}");
    let mut cells = workbook.worksheet_cells_reader(&sheet).map_err(failed)?;

    // Only the cells with content, by row and column: a cell costs the same
    // wherever it is.
    let mut budget = Budget::new(limits);
    let mut rows: BTreeMap<u32, BTreeMap<u32, String>> = BTreeMap::new();
    let (mut first, mut last) = (u32::MAX, 0);
    while let Some(cell) = cells.next_cell().map_err(failed)? {
        let (row, column) = cell.get_position();
        // A shared text may be long and used by many cells: count before copying.
        let text = match cell.get_value() {
            DataRef::Empty => continue,
            DataRef::SharedString(text) => {
                budget.add_text(text.len())?;
                (*text).to_owned()
            }
            other => {
                let text = Data::from(other.clone()).to_string();
                budget.add_text(text.len())?;
                text
            }
        };
        (first, last) = (first.min(column), last.max(column));
        rows.entry(row).or_default().insert(column, text);
        let columns = (last - first) as usize + 1;
        budget.check_size(rows.len(), columns, rows.len() * columns)?;
    }

    let is_blank = |row: &BTreeMap<u32, String>| row.values().all(|text| text.trim().is_empty());
    let rows: Vec<Vec<String>> = rows
        .into_values()
        .enumerate()
        .filter(|(index, row)| *index == 0 || !is_blank(row))
        .map(|(_, mut row)| {
            (first..=last)
                .map(|column| row.remove(&column).unwrap_or_default())
                .collect()
        })
        .collect();
    Ok(rows.into_iter())
}

fn read_csv_within(bytes: &[u8], limits: Limits) -> Result<Rows> {
    let mut reader = ReaderBuilder::new()
        .flexible(true)
        .has_headers(false)
        .from_reader(bytes);
    let mut budget = Budget::new(limits);
    let mut rows = Vec::new();
    let mut cells = 0;
    let mut record = StringRecord::new();
    while reader.read_record(&mut record)? {
        if !rows.is_empty() && record.iter().all(|cell| cell.trim().is_empty()) {
            continue;
        }
        cells += record.len();
        budget.check_size(rows.len() + 1, record.len(), cells)?;
        budget.add_text(record.as_slice().len())?;
        rows.push(record.iter().map(str::to_owned).collect());
    }
    Ok(rows.into_iter())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use zip::write::{SimpleFileOptions, ZipWriter};

    const SMALL: Limits = Limits {
        entries: 20,
        unpacked_bytes: 100_000,
        rows: 10,
        columns: 5,
        cells: 20,
        text_bytes: 1_000,
    };

    /// A workbook with the given `<row>` elements and shared strings.
    fn workbook(rows: &str, shared: &[&str]) -> Vec<u8> {
        let strings: String = shared
            .iter()
            .map(|text| format!("<si><t>{text}</t></si>"))
            .collect();
        let main = "http://schemas.openxmlformats.org/spreadsheetml/2006/main";
        let office = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
        let package = "http://schemas.openxmlformats.org/package/2006/relationships";
        let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
        for (name, content) in [
            (
                "_rels/.rels",
                format!(
                    r#"<Relationships xmlns="{package}"><Relationship Id="r1" Type="{office}/officeDocument" Target="xl/workbook.xml"/></Relationships>"#
                ),
            ),
            (
                "xl/workbook.xml",
                format!(
                    r#"<workbook xmlns="{main}" xmlns:r="{office}"><sheets><sheet name="S" sheetId="1" r:id="r1"/></sheets></workbook>"#
                ),
            ),
            (
                "xl/_rels/workbook.xml.rels",
                format!(
                    r#"<Relationships xmlns="{package}"><Relationship Id="r1" Type="{office}/worksheet" Target="worksheets/sheet1.xml"/></Relationships>"#
                ),
            ),
            (
                "xl/sharedStrings.xml",
                format!(r#"<sst xmlns="{main}">{strings}</sst>"#),
            ),
            (
                "xl/worksheets/sheet1.xml",
                format!(r#"<worksheet xmlns="{main}"><sheetData>{rows}</sheetData></worksheet>"#),
            ),
        ] {
            zip.start_file(name, SimpleFileOptions::default()).unwrap();
            zip.write_all(content.as_bytes()).unwrap();
        }
        zip.finish().unwrap().into_inner()
    }

    fn error(result: Result<Rows>) -> String {
        result.unwrap_err().to_string()
    }

    #[test]
    fn reads_rows_from_the_first_used_cell_and_skips_blank_ones() {
        let file = workbook(
            r#"<row r="3"><c r="B3" t="s"><v>0</v></c><c r="C3" t="s"><v>1</v></c></row>
               <row r="4"><c r="B4" t="s"><v>2</v></c></row>
               <row r="900000"><c r="C900000"><v>7</v></c></row>"#,
            &["Title", "Code", " "],
        );
        let rows: Vec<_> = read_xlsx(&file).unwrap().collect();
        assert_eq!(rows, [["Title", "Code"], ["", "7"]]);
    }

    #[test]
    fn cells_far_apart_do_not_make_a_big_sheet() {
        let file = workbook(
            r#"<row r="1"><c r="A1"><v>1</v></c></row><row r="2"><c r="XFD2"><v>1</v></c></row>"#,
            &[],
        );
        assert!(file.len() < 2_000);
        assert_eq!(
            error(read_xlsx(&file)),
            "the file has more than 256 columns"
        );
    }

    #[test]
    fn rows_cells_and_repeated_text_are_limited() {
        let sheet = |rows: u32, columns: &[char], cell: &str| {
            let rows: String = (1..=rows)
                .map(|r| {
                    let cells: String = columns
                        .iter()
                        .map(|c| format!(r#"<c r="{c}{r}" t="s"><v>{cell}</v></c>"#))
                        .collect();
                    format!(r#"<row r="{r}">{cells}</row>"#)
                })
                .collect();
            workbook(&rows, &["x", &"y".repeat(300)])
        };
        let read = |file: Vec<u8>| read_xlsx_within(&file, SMALL);
        assert_eq!(read(sheet(10, &['A', 'B'], "0")).unwrap().len(), 10);
        assert!(error(read(sheet(11, &['A'], "0"))).contains("10 rows"));
        assert!(error(read(sheet(7, &['A', 'B', 'C'], "0"))).contains("20 cells"));
        // 4 × 300 bytes, from a text that is in the file once.
        assert!(error(read(sheet(4, &['A'], "1"))).contains("of text"));
    }

    #[test]
    fn the_decompressed_size_is_measured() {
        let big = "z".repeat(200_000);
        let mut file = workbook("", &[&big]);
        assert!(file.len() < 3_000);
        assert!(error(read_xlsx_within(&file, SMALL)).contains("expands to more than"));

        // The same with headers that claim a small size.
        let size = {
            let mut zip = ZipArchive::new(Cursor::new(&file)).unwrap();
            zip.by_name("xl/sharedStrings.xml").unwrap().size() as u32
        }
        .to_le_bytes();
        let places: Vec<usize> = (0..file.len() - 4)
            .filter(|&at| file[at..at + 4] == size)
            .collect();
        assert!(!places.is_empty());
        for at in places {
            file[at..at + 4].copy_from_slice(&10u32.to_le_bytes());
        }
        assert!(read_xlsx_within(&file, SMALL).is_err());
    }

    #[test]
    fn csv_is_limited_too() {
        let read = |text: String| read_csv_within(text.as_bytes(), SMALL);
        let rows: Vec<_> = read("a,b\n\n , \n1\n".into()).unwrap().collect();
        assert_eq!(rows, [vec!["a", "b"], vec!["1"]]);
        assert!(error(read("a\n".repeat(11))).contains("10 rows"));
        assert!(error(read(",".repeat(5))).contains("5 columns"));
        assert!(error(read("a,b,c\n".repeat(7))).contains("20 cells"));
        assert!(error(read("a".repeat(1_001))).contains("of text"));
    }
}
