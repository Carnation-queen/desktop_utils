//! 小说阅读器：编码识别、章节切分、分页、增删改查。
//!
//! 正文统一转成 UTF-8 存进 `novels.content`，原始编码名只作记录。
//! 阅读进度保存的是**字符偏移**（不是字节），换编码也不会错位。

use crate::db::Db;
use crate::model::{Chapter, Novel};
use crate::service::{audit, settings::now_ms};
use anyhow::{anyhow, Context, Result};
use rusqlite::{params, OptionalExtension};
use std::path::Path;

/// 按 BOM → 统计猜编码 → 回退链 的顺序解码。
pub fn decode_bytes(bytes: &[u8]) -> (String, &'static str) {
    if bytes.starts_with(&[0xEF, 0xBB, 0xBF]) {
        return decode_with(encoding_rs::UTF_8, &bytes[3..]);
    }
    if bytes.starts_with(&[0xFF, 0xFE]) {
        return decode_with(encoding_rs::UTF_16LE, &bytes[2..]);
    }
    if bytes.starts_with(&[0xFE, 0xFF]) {
        return decode_with(encoding_rs::UTF_16BE, &bytes[2..]);
    }

    let mut det = chardetng::EncodingDetector::new(chardetng::Iso2022JpDetection::Deny);
    det.feed(bytes, true);
    let guessed = det.guess(None, chardetng::Utf8Detection::Allow);
    let (text, label) = decode_with(guessed, bytes);
    if !text.contains('\u{FFFD}') {
        return (text, label);
    }

    // 猜错了：在几个常见中文编码里挑乱码最少的
    let candidates = [
        encoding_rs::GB18030,
        encoding_rs::GBK,
        encoding_rs::BIG5,
        encoding_rs::UTF_8,
    ];
    let mut best = (text, label);
    let mut best_bad = best.0.matches('\u{FFFD}').count();
    for enc in candidates {
        let (t, l) = decode_with(enc, bytes);
        let bad = t.matches('\u{FFFD}').count();
        if bad < best_bad {
            best = (t, l);
            best_bad = bad;
        }
        if bad == 0 {
            break;
        }
    }
    best
}

fn decode_with(enc: &'static encoding_rs::Encoding, bytes: &[u8]) -> (String, &'static str) {
    let (cow, _, _) = enc.decode(bytes);
    let mut text = cow.into_owned();
    // 统一换行，保证字符偏移稳定
    if text.contains('\r') {
        text = text.replace("\r\n", "\n").replace('\r', "\n");
    }
    (text, enc.name())
}

fn is_heading(t: &str) -> bool {
    let n = t.chars().count();
    if n == 0 || n > 40 {
        return false;
    }
    if t.ends_with('。') || t.ends_with('，') || t.ends_with('；') {
        return false;
    }
    const PREFIX: [&str; 11] = [
        "楔子", "序章", "序言", "引子", "尾声", "终章", "后记", "番外", "外传", "正文", "附录",
    ];
    if PREFIX.iter().any(|p| t.starts_with(p)) {
        return true;
    }
    if let Some(rest) = t.strip_prefix('第') {
        // 第X章 / 第十二回 / 第三节 / 卷一
        let head: String = rest.chars().take(12).collect();
        if head.chars().any(|c| matches!(c, '章' | '节' | '回' | '卷' | '篇')) {
            return true;
        }
    }
    let lower = t.to_lowercase();
    lower.starts_with("chapter ") || lower.starts_with("chapter") && lower.chars().any(|c| c.is_ascii_digit())
}

/// 扫描全文，找出章节标题及其字符偏移。
pub fn detect_chapters(text: &str) -> Vec<Chapter> {
    let mut out: Vec<Chapter> = Vec::new();
    let mut char_pos = 0usize;
    const MAX_CHAPTERS: usize = 5000;
    for line in text.split('\n') {
        let t = line.trim();
        if is_heading(t) && out.len() < MAX_CHAPTERS {
            out.push(Chapter {
                ordinal: out.len() as i64,
                title: t.to_string(),
                char_offset: char_pos as i64,
            });
        }
        char_pos += line.chars().count() + 1; // +1 = 换行
    }
    out
}

#[derive(Debug, Clone, PartialEq)]
pub struct Page {
    pub start_char: usize,
    pub end_char: usize,
    pub text: String,
    pub has_more: bool,
}

fn char_to_byte(text: &str, idx: usize) -> usize {
    text.char_indices()
        .nth(idx)
        .map(|(b, _)| b)
        .unwrap_or(text.len())
}

/// 取从 `start_char` 开始的 `page_chars` 个字符。不会切坏多字节字符。
pub fn page_slice(text: &str, start_char: usize, page_chars: usize) -> Page {
    let total = text.chars().count();
    let start = start_char.min(total);
    let end = (start + page_chars.max(1)).min(total);
    Page {
        start_char: start,
        end_char: end,
        text: text[char_to_byte(text, start)..char_to_byte(text, end)].to_string(),
        has_more: end < total,
    }
}

/// 分页（估算）：按每页字符数切。
pub fn total_pages(total_chars: usize, page_chars: usize) -> usize {
    if page_chars == 0 {
        return 0;
    }
    total_chars.div_ceil(page_chars)
}

pub fn import_txt(db: &Db, path: impl AsRef<Path>) -> Result<i64> {
    let path = path.as_ref();
    let bytes = std::fs::read(path).with_context(|| format!("读不到 {}", path.display()))?;
    if bytes.is_empty() {
        return Err(anyhow!("文件是空的"));
    }
    let (text, encoding) = decode_bytes(&bytes);
    if text.trim().is_empty() {
        return Err(anyhow!("解码后没有正文，可能是不支持的编码"));
    }
    let fallback = path
        .file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| "未命名".to_string());
    let title = guess_title(&text).unwrap_or(fallback);
    let char_count = text.chars().count() as i64;
    let chapters = detect_chapters(&text);
    let now = now_ms();

    let id = db.with(|c| {
        let tx = c.unchecked_transaction()?;
        tx.execute(
            "INSERT INTO novels (title, content, encoding, char_count, imported_at_ms, char_offset)
             VALUES (?1, ?2, ?3, ?4, ?5, 0)",
            params![title, text, encoding, char_count, now],
        )?;
        let id = tx.last_insert_rowid();
        {
            let mut stmt = tx.prepare(
                "INSERT INTO novel_chapters (novel_id, ordinal, title, char_offset)
                 VALUES (?1, ?2, ?3, ?4)",
            )?;
            for ch in &chapters {
                stmt.execute(params![id, ch.ordinal, ch.title, ch.char_offset])?;
            }
        }
        tx.commit()?;
        Ok(id)
    })?;

    audit::info(
        db,
        audit::event::NOVEL_IMPORT,
        Some(format!(
            "{} ← {} ({encoding}, {char_count} 字, {} 章)",
            title,
            path.file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_default(),
            chapters.len()
        )),
    )?;
    Ok(id)
}

/// 文件名不像书名时，尝试用第一行非空文本当书名。
fn guess_title(text: &str) -> Option<String> {
    for line in text.lines().take(30) {
        let t = line.trim();
        if t.chars().count() >= 2 && t.chars().count() <= 30 && !is_heading(t) {
            return Some(t.to_string());
        }
    }
    None
}

pub fn list(db: &Db) -> Result<Vec<Novel>> {
    db.with(|c| {
        let mut stmt = c.prepare(
            "SELECT id, title, char_count, encoding, imported_at_ms, last_read_ms, char_offset
             FROM novels ORDER BY COALESCE(last_read_ms, imported_at_ms) DESC",
        )?;
        let rows = stmt.query_map([], |r| {
            Ok(Novel {
                id: r.get(0)?,
                title: r.get(1)?,
                char_count: r.get(2)?,
                encoding: r.get(3)?,
                imported_at_ms: r.get(4)?,
                last_read_ms: r.get(5)?,
                char_offset: r.get(6)?,
            })
        })?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row?);
        }
        Ok(out)
    })
}

pub fn get(db: &Db, id: i64) -> Result<Option<Novel>> {
    Ok(list(db)?.into_iter().find(|n| n.id == id))
}

pub fn content(db: &Db, id: i64) -> Result<String> {
    db.with(|c| {
        c.query_row("SELECT content FROM novels WHERE id = ?1", params![id], |r| {
            r.get::<_, String>(0)
        })
        .optional()?
        .ok_or_else(|| anyhow!("找不到 id={id} 的书"))
    })
}

pub fn chapters(db: &Db, id: i64) -> Result<Vec<Chapter>> {
    db.with(|c| {
        let mut stmt = c.prepare(
            "SELECT ordinal, title, char_offset FROM novel_chapters
             WHERE novel_id = ?1 ORDER BY ordinal ASC",
        )?;
        let rows = stmt.query_map(params![id], |r| {
            Ok(Chapter {
                ordinal: r.get(0)?,
                title: r.get(1)?,
                char_offset: r.get(2)?,
            })
        })?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row?);
        }
        Ok(out)
    })
}

pub fn save_progress(db: &Db, id: i64, char_offset: i64) -> Result<()> {
    db.with(|c| {
        c.execute(
            "UPDATE novels SET char_offset = ?2, last_read_ms = ?3 WHERE id = ?1",
            params![id, char_offset, now_ms()],
        )?;
        Ok(())
    })
}

pub fn rename(db: &Db, id: i64, title: &str) -> Result<()> {
    let t = title.trim();
    if t.is_empty() {
        return Err(anyhow!("书名不能为空"));
    }
    db.with(|c| {
        c.execute("UPDATE novels SET title = ?2 WHERE id = ?1", params![id, t])?;
        Ok(())
    })
}

pub fn delete(db: &Db, id: i64) -> Result<()> {
    db.with(|c| {
        c.execute("DELETE FROM novel_chapters WHERE novel_id = ?1", params![id])?;
        c.execute("DELETE FROM novels WHERE id = ?1", params![id])?;
        Ok(())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = "测试书名\n\n序章\n这是序章的内容。\n\n第一章 起点\n正文一。\n\n第二章 转折\n正文二。\n\n番外\n额外的内容。\n";

    #[test]
    fn detects_chapters_and_offsets() {
        let chs = detect_chapters(SAMPLE);
        let titles: Vec<&str> = chs.iter().map(|c| c.title.as_str()).collect();
        assert_eq!(titles, vec!["序章", "第一章 起点", "第二章 转折", "番外"]);
        // 偏移必须能定位回原文
        for ch in &chs {
            let idx = ch.char_offset as usize;
            let at: String = SAMPLE.chars().skip(idx).take(ch.title.chars().count()).collect();
            assert_eq!(at, ch.title, "偏移错位: {}", ch.title);
        }
    }

    #[test]
    fn ignores_prose_that_looks_like_heading() {
        let text = "他站在那里想，第一章怎么写。\n第一章的内容很长，还没有结束。\n第三章\n";
        let titles: Vec<String> = detect_chapters(text).into_iter().map(|c| c.title).collect();
        assert_eq!(titles, vec!["第三章"]);
    }

    #[test]
    fn pagination_respects_char_boundaries() {
        let text = "中文字符测试abcdefg😀😀end";
        let p1 = page_slice(text, 0, 7);
        assert_eq!(p1.text, "中文字符测试a");
        assert!(p1.has_more);
        let p2 = page_slice(text, 7, 7);
        assert_eq!(p2.text, "bcdefg😀");
        let p3 = page_slice(text, 14, 7);
        assert_eq!(p3.text, "😀end");
        assert!(!p3.has_more);
        // 越界不 panic
        let p4 = page_slice(text, 999, 5);
        assert_eq!(p4.text, "");
        assert!(!p4.has_more);
    }

    #[test]
    fn total_pages_rounds_up() {
        assert_eq!(total_pages(0, 10), 0);
        assert_eq!(total_pages(10, 10), 1);
        assert_eq!(total_pages(11, 10), 2);
    }

    #[test]
    fn decodes_bom_variants_and_gbk() {
        let (t, _) = decode_bytes("中文内容".as_bytes());
        assert_eq!(t, "中文内容");

        let mut utf16 = Vec::new();
        utf16.extend_from_slice(&[0xFF, 0xFE]);
        for u in "中文内容".encode_utf16() {
            utf16.extend_from_slice(&u.to_le_bytes());
        }
        let (t16, label) = decode_bytes(&utf16);
        assert_eq!(t16, "中文内容");
        assert!(label.contains("UTF-16"));

        let gbk_src = "第一章 少年\n他醒了过来，天还没亮。窗外的雨一直在下，屋檐下的水一滴一滴落进青石板上的水洼里。\
             他坐起身，摸了摸枕头边的剑，剑还在。这一夜他睡得很不安稳，梦里全是火光和喊杀声。"
            .repeat(3);
        let (gbk_bytes, _, _) = encoding_rs::GBK.encode(&gbk_src);
        let (tgbk, _) = decode_bytes(&gbk_bytes);
        assert!(tgbk.starts_with("第一章 少年"), "GBK 解码失败: {tgbk}");
    }

    #[test]
    fn import_and_progress_roundtrip() {
        let db = Db::open_in_memory().unwrap();
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("测试书.txt");
        std::fs::write(&path, SAMPLE.as_bytes()).unwrap();
        let id = import_txt(&db, &path).unwrap();
        let books = list(&db).unwrap();
        assert_eq!(books.len(), 1);
        assert_eq!(books[0].id, id);
        assert_eq!(books[0].char_count as usize, SAMPLE.chars().count());
        assert_eq!(chapters(&db, id).unwrap().len(), 4);
        assert_eq!(content(&db, id).unwrap(), SAMPLE);

        save_progress(&db, id, 42).unwrap();
        let n = get(&db, id).unwrap().unwrap();
        assert_eq!(n.char_offset, 42);
        assert!(n.last_read_ms.is_some());

        rename(&db, id, "新名字").unwrap();
        assert_eq!(get(&db, id).unwrap().unwrap().title, "新名字");

        delete(&db, id).unwrap();
        assert!(list(&db).unwrap().is_empty());
        assert!(chapters(&db, id).unwrap().is_empty());
    }
}
