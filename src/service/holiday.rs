//! 节假日：从 Excel 第一列读日期，存进 `holidays` 表。
//!
//! 单元格可能是真实日期（Excel 序列号 / 日期型）、也可能是文本 `2026-01-01`、
//! `2026/1/1`、`2026年1月1日`，一律尽力解析。

use crate::db::Db;
use crate::model::{Holiday, HolidayKind};
use crate::service::{audit, settings::now_ms};
use anyhow::{anyhow, bail, Context, Result};
use calamine::{open_workbook_auto, Data, Reader};
use chrono::{Datelike, Duration, NaiveDate, NaiveDateTime};
use rusqlite::params;
use std::collections::BTreeMap;
use std::path::Path;

/// Excel 的 1900 日期系统：序列号 1 = 1900-01-01，但有个 1900-02-29 的历史 bug，
/// 所以实际基准是 1899-12-30。
fn excel_serial_to_date(serial: f64) -> Option<NaiveDate> {
    if !(1.0..=80000.0).contains(&serial) {
        return None;
    }
    let base = NaiveDate::from_ymd_opt(1899, 12, 30)?;
    base.checked_add_signed(Duration::days(serial.floor() as i64))
}

/// 文本日期解析，容忍常见的几种写法。
pub fn parse_date_text(raw: &str) -> Option<NaiveDate> {
    let s = raw.trim();
    if s.is_empty() {
        return None;
    }
    // 先截掉时间部分：2026-01-01 00:00:00 / 2026-01-01T00:00:00
    let head: String = s
        .split([' ', 'T'])
        .next()
        .unwrap_or(s)
        .replace(['年', '月'], "-")
        .replace("日", "")
        .replace(['/', '.'], "-");
    let head = head.trim_matches('-');
    for fmt in ["%Y-%m-%d", "%Y-%m-%d-%H:%M:%S", "%Y%m%d"] {
        if let Ok(d) = NaiveDate::parse_from_str(head, fmt) {
            return Some(d);
        }
        if let Ok(dt) = NaiveDateTime::parse_from_str(head, fmt) {
            return Some(dt.date());
        }
    }
    None
}

fn cell_to_date(cell: &Data) -> Option<NaiveDate> {
    match cell {
        Data::String(s) => parse_date_text(s),
        Data::Float(f) => excel_serial_to_date(*f),
        Data::Int(i) => excel_serial_to_date(*i as f64),
        Data::DateTime(dt) => dt
            .as_datetime()
            .map(|d: NaiveDateTime| d.date())
            .or_else(|| excel_serial_to_date(dt.as_f64())),
        Data::DateTimeIso(s) => parse_date_text(s),
        _ => None,
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ImportOutcome {
    pub imported: usize,
    pub skipped: usize,
    pub years: Vec<i32>,
}

/// 导入一个 xlsx/xls：只读第一个工作表的第一列。
pub fn import_xlsx(db: &Db, path: impl AsRef<Path>, kind: HolidayKind) -> Result<ImportOutcome> {
    let path = path.as_ref();
    let mut wb = open_workbook_auto(path)
        .with_context(|| format!("打不开工作簿 {}", path.display()))?;
    let range = wb
        .worksheet_range_at(0)
        .ok_or_else(|| anyhow!("工作簿里没有工作表"))??;

    let mut found: BTreeMap<NaiveDate, ()> = BTreeMap::new();
    let mut skipped = 0usize;
    for row in range.rows() {
        let Some(first) = row.first() else {
            skipped += 1;
            continue;
        };
        // 表头"日期"之类会被跳过
        match cell_to_date(first) {
            Some(d) => {
                found.insert(d, ());
            }
            None => skipped += 1,
        }
    }

    if found.is_empty() {
        bail!("第一列没有解析出任何日期，已中止导入");
    }

    let imported_at = now_ms();
    let mut years: Vec<i32> = Vec::new();
    db.with(|c| {
        let tx = c.unchecked_transaction()?;
        {
            let mut stmt = tx.prepare(
                "INSERT INTO holidays (date, year, kind, note, imported_at_ms)
                 VALUES (?1, ?2, ?3, ?4, ?5)
                 ON CONFLICT(date) DO UPDATE SET kind = excluded.kind,
                                                note = excluded.note,
                                                imported_at_ms = excluded.imported_at_ms",
            )?;
            for date in found.keys() {
                let year = date.year();
                if !years.contains(&year) {
                    years.push(year);
                }
                stmt.execute(params![
                    date.format("%Y-%m-%d").to_string(),
                    year,
                    kind.as_str(),
                    Option::<String>::None,
                    imported_at,
                ])?;
            }
        }
        tx.commit()?;
        Ok(())
    })?;

    years.sort_unstable();
    audit::info(
        db,
        audit::event::HOLIDAY_IMPORT,
        Some(format!(
            "{} 条 {} ← {}",
            found.len(),
            kind.as_str(),
            path.file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_default()
        )),
    )?;

    Ok(ImportOutcome {
        imported: found.len(),
        skipped,
        years,
    })
}

pub fn list(db: &Db) -> Result<Vec<Holiday>> {
    db.with(|c| {
        let mut stmt =
            c.prepare("SELECT date, kind FROM holidays ORDER BY date ASC")?;
        let rows = stmt.query_map([], |r| {
            let d: String = r.get(0)?;
            let k: String = r.get(1)?;
            Ok((d, k))
        })?;
        let mut out = Vec::new();
        for row in rows {
            let (d, k) = row?;
            if let Ok(date) = NaiveDate::parse_from_str(&d, "%Y-%m-%d") {
                out.push(Holiday {
                    date,
                    kind: HolidayKind::parse(&k),
                });
            }
        }
        Ok(out)
    })
}

pub fn kind_map(db: &Db) -> Result<std::collections::HashMap<NaiveDate, HolidayKind>> {
    Ok(list(db)?.into_iter().map(|h| (h.date, h.kind)).collect())
}

#[allow(dead_code)]
pub fn count(db: &Db) -> Result<i64> {
    db.with(|c| Ok(c.query_row("SELECT COUNT(*) FROM holidays", [], |r| r.get(0))?))
}

pub fn delete(db: &Db, date: NaiveDate) -> Result<()> {
    db.with(|c| {
        c.execute(
            "DELETE FROM holidays WHERE date = ?1",
            params![date.format("%Y-%m-%d").to_string()],
        )?;
        Ok(())
    })
}

pub fn years(db: &Db) -> Result<Vec<i32>> {
    db.with(|c| {
        let mut stmt = c.prepare("SELECT DISTINCT year FROM holidays ORDER BY year")?;
        let rows = stmt.query_map([], |r| r.get::<_, i64>(0))?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r? as i32);
        }
        Ok(out)
    })
}

/// 当年/次年节假日缺失时的提醒（每年只提醒一次，状态记在 `meta`）。
pub fn reminder_due(db: &Db, today: NaiveDate) -> Result<Option<i32>> {
    let year = today.year();
    let missing_this = !years(db)?.contains(&year);
    let missing_next = !years(db)?.contains(&(year + 1));
    let (target, key) = if missing_this {
        (year, format!("holiday_reminder.{year}"))
    } else if missing_next && today.month() == 12 && today.day() >= 25 {
        (year + 1, format!("holiday_reminder.{year_plus1}", year_plus1 = year + 1))
    } else {
        return Ok(None);
    };
    if db.get_meta(&key)?.is_some() {
        return Ok(None);
    }
    db.set_meta(&key, "shown")?;
    Ok(Some(target))
}

#[allow(dead_code)]
pub fn weekday_cn(d: NaiveDate) -> &'static str {
    match d.weekday() {
        chrono::Weekday::Mon => "周一",
        chrono::Weekday::Tue => "周二",
        chrono::Weekday::Wed => "周三",
        chrono::Weekday::Thu => "周四",
        chrono::Weekday::Fri => "周五",
        chrono::Weekday::Sat => "周六",
        chrono::Weekday::Sun => "周日",
    }
}

#[allow(dead_code)]
pub fn weekday_en(d: NaiveDate) -> &'static str {
    match d.weekday() {
        chrono::Weekday::Mon => "Mon",
        chrono::Weekday::Tue => "Tue",
        chrono::Weekday::Wed => "Wed",
        chrono::Weekday::Thu => "Thu",
        chrono::Weekday::Fri => "Fri",
        chrono::Weekday::Sat => "Sat",
        chrono::Weekday::Sun => "Sun",
    }
}

fn _silence_unused() {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_various_text_dates() {
        let d = NaiveDate::from_ymd_opt(2026, 1, 1).unwrap();
        for s in [
            "2026-01-01",
            "2026/01/01",
            "2026/1/1",
            "2026.01.01",
            "2026年1月1日",
            "2026-01-01 00:00:00",
            "2026-01-01T08:30:00",
            " 2026-01-01 ",
        ] {
            assert_eq!(parse_date_text(s), Some(d), "解析失败: {s}");
        }
        assert_eq!(parse_date_text("日期"), None);
        assert_eq!(parse_date_text(""), None);
    }

    #[test]
    fn excel_serial_conversion() {
        // 2026-01-01 的 Excel 序列号
        let serial = 46023.0;
        assert_eq!(
            excel_serial_to_date(serial),
            Some(NaiveDate::from_ymd_opt(2026, 1, 1).unwrap())
        );
        assert_eq!(excel_serial_to_date(0.0), None);
        assert_eq!(excel_serial_to_date(99999.0), None);
        // 带小数的（带时间）也要能取到日期
        assert_eq!(
            excel_serial_to_date(46023.75),
            Some(NaiveDate::from_ymd_opt(2026, 1, 1).unwrap())
        );
    }

    #[test]
    fn import_csv_xlsx_roundtrip() {
        let db = Db::open_in_memory().unwrap();
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("holidays.xlsx");
        write_test_xlsx(&path);
        let out = import_xlsx(&db, &path, HolidayKind::Holiday).unwrap();
        assert_eq!(out.imported, 3, "表头应被跳过，只进 3 个日期");
        assert_eq!(out.years, vec![2026]);
        assert_eq!(count(&db).unwrap(), 3);
        let map = kind_map(&db).unwrap();
        assert_eq!(
            map.get(&NaiveDate::from_ymd_opt(2026, 1, 1).unwrap()),
            Some(&HolidayKind::Holiday)
        );
        // 审计里留了痕
        let logs = super::audit::list(&db, 5).unwrap();
        assert_eq!(logs[0].event, super::audit::event::HOLIDAY_IMPORT);
    }

    /// 手写一个最小 xlsx（zip + sheet xml），避免测试依赖外部文件。
    fn write_test_xlsx(path: &Path) {
        use std::io::Write;
        let file = std::fs::File::create(path).unwrap();
        let mut zip = zip::ZipWriter::new(file);
        let opts: zip::write::SimpleFileOptions =
            zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);

        zip.start_file("[Content_Types].xml", opts).unwrap();
        zip.write_all(
            br#"<?xml version="1.0" encoding="UTF-8"?>
<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">
<Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>
<Default Extension="xml" ContentType="application/xml"/>
<Override PartName="/xl/workbook.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml"/>
<Override PartName="/xl/worksheets/sheet1.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml"/>
</Types>"#,
        )
        .unwrap();

        zip.start_file("_rels/.rels", opts).unwrap();
        zip.write_all(
            br#"<?xml version="1.0" encoding="UTF-8"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
<Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="xl/workbook.xml"/>
</Relationships>"#,
        )
        .unwrap();

        zip.start_file("xl/workbook.xml", opts).unwrap();
        zip.write_all(
            br#"<?xml version="1.0" encoding="UTF-8"?>
<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">
<sheets><sheet name="Sheet1" sheetId="1" r:id="rId1"/></sheets>
</workbook>"#,
        )
        .unwrap();

        zip.start_file("xl/_rels/workbook.xml.rels", opts).unwrap();
        zip.write_all(
            br#"<?xml version="1.0" encoding="UTF-8"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
<Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="worksheets/sheet1.xml"/>
</Relationships>"#,
        )
        .unwrap();

        zip.start_file("xl/worksheets/sheet1.xml", opts).unwrap();
        let sheet = r#"<?xml version="1.0" encoding="UTF-8"?>
<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">
<sheetData>
<row r="1"><c r="A1" t="inlineStr"><is><t>日期</t></is></c></row>
<row r="2"><c r="A2"><v>46023</v></c></row>
<row r="3"><c r="A3" t="inlineStr"><is><t>2026-02-17</t></is></c></row>
<row r="4"><c r="A4" t="inlineStr"><is><t>2026年10月1日</t></is></c></row>
</sheetData>
</worksheet>"#;
        zip.write_all(sheet.as_bytes()).unwrap();

        zip.finish().unwrap();
    }
}
