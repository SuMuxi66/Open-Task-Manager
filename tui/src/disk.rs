//! `otm disk [PATH]`: the Disk usage scan without the full-screen UI. Prints the total and
//! the biggest items, then exits, so it works in scripts and over plain SSH.

use crate::format;
use otm_core::{scan_disk_usage, DiskScan, NodeKind, ScanProgress};
use std::io::{IsTerminal, Write};
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};
use unicode_width::UnicodeWidthStr;

pub const USAGE: &str = "\
用法: otm disk [PATH]

扫描 PATH（默认：当前文件夹）以及同一文件系统下它包含的所有内容，
然后打印总大小和最大的项目。只读操作。

退出状态：扫描完成时为 0（无法读取的文件夹会计入汇总），
PATH 无法扫描时为 1。";

/// How many items and extensions the report lists.
const TOP_ITEMS: usize = 15;
const TOP_EXTENSIONS: usize = 5;

/// Runs the scan and prints the report. Returns the process exit code.
pub fn run(path: &Path) -> i32 {
    let progress = Arc::new(ScanProgress::new());
    let started = Instant::now();
    let worker = {
        let (path, progress) = (path.to_path_buf(), Arc::clone(&progress));
        std::thread::spawn(move || scan_disk_usage(&path, &progress))
    };

    // A live file count on stderr, only when someone is watching it.
    let live = std::io::stderr().is_terminal();
    while !worker.is_finished() {
        if live {
            eprint!("\r扫描中… {} 个文件", thousands(progress.files()));
            let _ = std::io::stderr().flush();
        }
        std::thread::sleep(Duration::from_millis(200));
    }
    if live {
        eprint!("\r\x1b[2K");
    }

    match worker.join() {
        Ok(Ok(scan)) => {
            print!("{}", report(&scan, started.elapsed()));
            0
        }
        Ok(Err(msg)) => {
            eprintln!("otm disk: {msg}");
            1
        }
        Err(_) => {
            eprintln!("otm disk: 扫描崩溃了");
            1
        }
    }
}

/// The printed report, kept separate from `run` so tests can check it without a terminal.
pub fn report(scan: &DiskScan, elapsed: Duration) -> String {
    let root = &scan.root;
    let mut out = format!(
        "{}   {}   {} 个文件   {:.1} s\n",
        scan.path,
        format::size(root.size),
        thousands(root.files),
        elapsed.as_secs_f64()
    );

    let rows: Vec<(String, u64)> = root
        .children
        .iter()
        .take(TOP_ITEMS)
        .map(|c| {
            let label = match c.kind {
                NodeKind::Dir => format!("{}/", c.name),
                NodeKind::File => c.name.clone(),
                NodeKind::Other => {
                    let count = c.name.split(' ').next().unwrap_or("");
                    format!("({count} 个较小项目)")
                }
            };
            (label, c.size)
        })
        .collect();
    push_table(&mut out, &rows, root.size);
    if root.children.len() > TOP_ITEMS {
        out.push_str(&format!("  … 还有 {} 项\n", root.children.len() - TOP_ITEMS));
    }

    if !scan.extensions.is_empty() {
        out.push_str("\n按类型\n");
        let rows: Vec<(String, u64)> = scan
            .extensions
            .iter()
            .take(TOP_EXTENSIONS)
            .map(|e| (if e.ext.is_empty() { "(无扩展名)".into() } else { format!(".{}", e.ext) }, e.size))
            .collect();
        push_table(&mut out, &rows, root.size);
    }

    if scan.errors > 0 {
        out.push_str(&format!("\n{} 个文件夹无法读取（权限不足？）\n", thousands(scan.errors)));
    }
    out
}

fn push_table(out: &mut String, rows: &[(String, u64)], total: u64) {
    // Pad by display width so Chinese labels (two cells per character) stay aligned.
    let width = rows.iter().map(|(label, _)| label.width()).max().unwrap_or(0).min(48);
    for (label, size) in rows {
        let percent = if total == 0 { 0.0 } else { *size as f64 * 100.0 / total as f64 };
        let pad = " ".repeat(width.saturating_sub(label.width()));
        out.push_str(&format!("  {label}{pad}  {:>10}  {percent:>5.1}%\n", format::size(*size)));
    }
}

fn thousands(n: u64) -> String {
    let digits = n.to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn groups_thousands() {
        assert_eq!(thousands(0), "0");
        assert_eq!(thousands(999), "999");
        assert_eq!(thousands(1_000), "1,000");
        assert_eq!(thousands(312_904), "312,904");
        assert_eq!(thousands(1_234_567), "1,234,567");
    }

    #[test]
    fn reports_a_real_scan() {
        let dir = std::env::temp_dir().join(format!("otm-disk-cli-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("videos")).unwrap();
        std::fs::write(dir.join("videos/movie.mkv"), vec![1u8; 300_000]).unwrap();
        std::fs::write(dir.join("notes.txt"), vec![1u8; 10_000]).unwrap();

        let scan = scan_disk_usage(&dir, &ScanProgress::new()).unwrap();
        let text = report(&scan, Duration::from_millis(1200));
        if std::env::var_os("OTM_PRINT").is_some() {
            println!("{text}");
        }
        let lines: Vec<&str> = text.lines().collect();
        assert!(lines[0].contains("2 个文件") && lines[0].ends_with("1.2 s"), "{text}");
        assert!(lines[1].trim_start().starts_with("videos/"), "biggest first:\n{text}");
        assert!(lines[2].trim_start().starts_with("notes.txt"), "{text}");
        assert!(text.contains("按类型") && text.contains(".mkv"), "{text}");
        assert!(!text.contains("无法读取"), "{text}");

        assert_eq!(run(&dir.join("missing")), 1);
        assert_eq!(run(&dir.join("notes.txt")), 1, "a file is not a folder");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
