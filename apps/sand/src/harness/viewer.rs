//! The strip viewer: one self-contained page of every strip in a folder, newest first, to step
//! through with the arrow keys. The strips are embedded, so the page is a single file to open or
//! publish as it is.

use std::path::{Path, PathBuf};
use std::time::SystemTime;

const TEMPLATE: &str = include_str!("viewer.html");

/// Writes `viewer.html` into `dir` from the strips there, and returns its path.
pub fn write(dir: &Path) -> Result<PathBuf, String> {
    let mut strips: Vec<(SystemTime, PathBuf)> = std::fs::read_dir(dir)
        .map_err(|e| e.to_string())?
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "png"))
        .filter_map(|p| Some((std::fs::metadata(&p).ok()?.modified().ok()?, p)))
        .collect();
    strips.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));

    let mut json = String::from("[\n");
    for (_, png) in &strips {
        let name = png.file_stem().unwrap_or_default().to_string_lossy().into_owned();
        let id: String = name.chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '-' }).collect();
        let log = std::fs::read_to_string(png.with_extension("txt")).unwrap_or_default();
        // Each frame with its label; a strip from before frames were kept is one frame, the strip.
        let dir = png.with_extension("frames");
        let labels = std::fs::read_to_string(dir.join("labels.txt")).unwrap_or_default();
        let labels: Vec<&str> = labels.lines().collect();
        let mut frames: Vec<(PathBuf, String)> = (0..labels.len())
            .map(|i| (dir.join(format!("{i:02}.png")), labels[i].trim().to_string()))
            .take_while(|(p, _)| p.exists())
            .collect();
        let head_lines = log.lines().count().saturating_sub(frames.len());
        let head: Vec<&str> = log.lines().take(if frames.is_empty() { usize::MAX } else { head_lines }).collect();
        if frames.is_empty() {
            frames.push((png.clone(), String::new()));
        }
        let mut list = String::new();
        for (path, label) in &frames {
            let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
            let src = format!("data:image/png;base64,{}", base64(&bytes));
            list += &format!("{{\"label\":{},\"png\":{}}},", quote(label), quote(&src));
        }
        json += &format!(
            "{{\"name\":{},\"id\":{},\"head\":{},\"frames\":[{list}]}},\n",
            quote(&name),
            quote(&id),
            quote(&head.join("\n"))
        );
    }
    json += "]";

    let page = dir.join("viewer.html");
    std::fs::write(&page, TEMPLATE.replace("/*STRIPS*/[]", &json)).map_err(|e| e.to_string())?;
    Ok(page)
}

/// A JSON string literal, also safe inside a `<script>`.
fn quote(s: &str) -> String {
    let mut out = String::from("\"");
    for c in s.chars() {
        match c {
            '"' => out += "\\\"",
            '\\' => out += "\\\\",
            '\n' => out += "\\n",
            '<' => out += "\\u003c",
            c if (c as u32) < 0x20 => out += &format!("\\u{:04x}", c as u32),
            c => out.push(c),
        }
    }
    out + "\""
}

fn base64(bytes: &[u8]) -> String {
    const ABC: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let n = chunk.iter().enumerate().fold(0u32, |n, (i, &b)| n | (b as u32) << (16 - 8 * i));
        for i in 0..4 {
            out.push(if i <= chunk.len() { ABC[(n >> (18 - 6 * i) & 63) as usize] as char } else { '=' });
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64_pads() {
        assert_eq!(base64(b""), "");
        assert_eq!(base64(b"f"), "Zg==");
        assert_eq!(base64(b"fo"), "Zm8=");
        assert_eq!(base64(b"foo"), "Zm9v");
        assert_eq!(base64(b"foobar"), "Zm9vYmFy");
    }

    #[test]
    fn quote_escapes() {
        assert_eq!(quote("a\"b\\c\n</script>"), "\"a\\\"b\\\\c\\n\\u003c/script>\"");
    }
}
