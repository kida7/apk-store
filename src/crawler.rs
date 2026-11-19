//! HTML parser for APKVision: handles listing pages (games, ports, apps, top 100),
//! search result pages, detail pages with screenshots, and direct download links.
#![allow(dead_code, unused_imports, unused_variables)]

#[derive(Debug, Clone)]
pub struct AppItem {
    pub id: String,
    pub title: String,
    pub version: String,
    pub edition: String,
    pub url: String,
    pub icon_url: Option<String>,
}

#[derive(Debug, Clone)]
pub struct DownloadOption {
    pub title: String,
    pub kind: String,
    pub size: String,
    pub size_bytes: u64,
    pub page_url: String,
    pub direct_url: Option<String>,
    pub filename: Option<String>,
}

#[derive(Debug, Clone)]
pub struct AppDetail {
    pub title: String,
    pub version: String,
    pub developer: String,
    pub category: String,
    pub description: String,
    pub icon_url: Option<String>,
    pub screenshots: Vec<String>,
    pub options: Vec<DownloadOption>,
}

pub fn format_bytes(bytes: u64) -> String {
    if bytes >= 1_073_741_824 {
        format!("{:.2} GB", bytes as f64 / 1_073_741_824.0)
    } else if bytes >= 1_048_576 {
        format!("{:.1} MB", bytes as f64 / 1_048_576.0)
    } else if bytes >= 1024 {
        format!("{:.1} KB", bytes as f64 / 1024.0)
    } else {
        format!("{} B", bytes)
    }
}

pub fn parse_size_str(s: &str) -> Option<String> {
    let cleaned = s.replace(',', ".");
    let parts: Vec<&str> = cleaned.split_whitespace().collect();
    for (i, p) in parts.iter().enumerate() {
        let upper = p.to_uppercase();
        if upper == "GB" || upper == "MB" || upper == "KB" {
            if i > 0 {
                let val = parts[i - 1].trim_matches(|c: char| !c.is_ascii_digit() && c != '.');
                if !val.is_empty() {
                    return Some(format!("{} {}", val, upper));
                }
            }
        } else if upper.ends_with("GB") || upper.ends_with("MB") || upper.ends_with("KB") {
            let unit = if upper.ends_with("GB") { "GB" } else if upper.ends_with("MB") { "MB" } else { "KB" };
            let val = upper.trim_end_matches(unit).trim_matches(|c: char| !c.is_ascii_digit() && c != '.');
            if !val.is_empty() {
                return Some(format!("{} {}", val, unit));
            }
        }
    }
    None
}

pub fn parse_size_to_bytes(s: &str) -> u64 {
    if let Some(parsed) = parse_size_str(s) {
        let parts: Vec<&str> = parsed.split_whitespace().collect();
        if parts.len() == 2 {
            let val: f64 = parts[0].parse().unwrap_or(0.0);
            return match parts[1] {
                "GB" => (val * 1_073_741_824.0) as u64,
                "MB" => (val * 1_048_576.0) as u64,
                "KB" => (val * 1024.0) as u64,
                _ => val as u64,
            };
        }
    }
    0
}

/// Decode basic HTML entities into plain text
pub fn decode_html_entities(s: &str) -> String {
    let mut out = s.to_string();
    let replacements = [
        ("&amp;", "&"),
        ("&lt;", "<"),
        ("&gt;", ">"),
        ("&quot;", "\""),
        ("&#039;", "'"),
        ("&#39;", "'"),
        ("&apos;", "'"),
        ("&#8217;", "'"),
        ("&#8216;", "'"),
        ("&#8220;", "\""),
        ("&#8221;", "\""),
        ("&#8211;", "–"),
        ("&#8212;", "—"),
        ("&nbsp;", " "),
        ("&#160;", " "),
        ("&hellip;", "..."),
        ("&#8230;", "..."),
    ];
    for (k, v) in replacements {
        out = out.replace(k, v);
    }
    strip_tags(&out)
}

pub fn strip_tags(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut in_tag = false;
    for c in s.chars() {
        if c == '<' {
            in_tag = true;
        } else if c == '>' {
            in_tag = false;
        } else if !in_tag {
            out.push(c);
        }
    }
    out.trim().to_string()
}

fn extract_between<'a>(src: &'a str, start: &str, end: &str) -> Option<&'a str> {
    let s = src.find(start)? + start.len();
    let e = src[s..].find(end)? + s;
    Some(&src[s..e])
}

fn extract_attr<'a>(tag: &'a str, attr: &str) -> Option<&'a str> {
    let pattern = format!("{}=\"", attr);
    if let Some(pos) = tag.find(&pattern) {
        let s = pos + pattern.len();
        let e = tag[s..].find('"')? + s;
        return Some(&tag[s..e]);
    }
    let pattern_sq = format!("{}='", attr);
    if let Some(pos) = tag.find(&pattern_sq) {
        let s = pos + pattern_sq.len();
        let e = tag[s..].find('\'')? + s;
        return Some(&tag[s..e]);
    }
    None
}

/// Parses catalog listing pages (both apk-games-card and apk-browse-card)
pub fn parse_catalog(html: &str) -> Vec<AppItem> {
    let mut items = Vec::new();

    // 1. apk-games-card (Category pages: games, ports, apps, top 100)
    let card_marker = "class=\"apk-games-card\"";
    let mut cursor = 0;
    while let Some(rel_pos) = html[cursor..].find(card_marker) {
        let pos = cursor + rel_pos;
        let a_start = match html[..pos].rfind("<a ") {
            Some(p) => p,
            None => { cursor = pos + card_marker.len(); continue; }
        };
        let a_end = match html[pos..].find("</a>") {
            Some(p) => pos + p + 4,
            None => { cursor = pos + card_marker.len(); continue; }
        };

        let card_html = &html[a_start..a_end];
        cursor = a_end;

        let href = extract_attr(card_html, "href").unwrap_or("").to_string();
        if href.is_empty() { continue; }

        let id = extract_attr(card_html, "data-game-id").unwrap_or("").to_string();
        let title_raw = extract_between(card_html, "apk-games-card__title\">", "<").unwrap_or("");
        let ver_raw = extract_between(card_html, "apk-games-card__version\">", "<").unwrap_or("");
        let edition_raw = extract_between(card_html, "apk-games-card__edition\">", "<").unwrap_or("");

        // Icon img
        let icon_url = if let Some(img_tag) = extract_between(card_html, "<img", ">") {
            extract_attr(img_tag, "src").map(|s| s.to_string())
        } else {
            None
        };

        let title = decode_html_entities(title_raw);
        let version = decode_html_entities(ver_raw);
        let edition = decode_html_entities(edition_raw);

        if !title.is_empty() {
            items.push(AppItem {
                id: if id.is_empty() { href.clone() } else { id },
                title,
                version,
                edition,
                url: href,
                icon_url,
            });
        }
    }

    if !items.is_empty() {
        return items;
    }

    // 2. apk-browse-card (Search results page: /?s=...)
    let browse_marker = "class=\"apk-browse-card\"";
    cursor = 0;
    while let Some(rel_pos) = html[cursor..].find(browse_marker) {
        let pos = cursor + rel_pos;
        let a_start = match html[..pos].rfind("<a ") {
            Some(p) => p,
            None => { cursor = pos + browse_marker.len(); continue; }
        };
        let a_end = match html[pos..].find("</a>") {
            Some(p) => pos + p + 4,
            None => { cursor = pos + browse_marker.len(); continue; }
        };

        let card_html = &html[a_start..a_end];
        cursor = a_end;

        let href = extract_attr(card_html, "href").unwrap_or("").to_string();
        if href.is_empty() { continue; }

        let id = extract_attr(card_html, "data-search-id").unwrap_or("").to_string();
        let title_raw = extract_between(card_html, "apk-browse-card__title\">", "<").unwrap_or("");
        let ver_raw = extract_between(card_html, "apk-browse-card__version\">", "<").unwrap_or("");

        let icon_url = if let Some(img_tag) = extract_between(card_html, "<img", ">") {
            extract_attr(img_tag, "src").map(|s| s.to_string())
        } else {
            None
        };

        let title = decode_html_entities(title_raw);
        let version = decode_html_entities(ver_raw);

        if !title.is_empty() {
            items.push(AppItem {
                id: if id.is_empty() { href.clone() } else { id },
                title,
                version,
                edition: String::new(),
                url: href,
                icon_url,
            });
        }
    }

    items
}

/// Parses an application detail page
pub fn parse_detail(html: &str, current_url: &str) -> AppDetail {
    // Title
    let title_raw = extract_between(html, "<h1", "</h1>")
        .and_then(|h| h.find('>').map(|idx| &h[idx + 1..]))
        .unwrap_or("");
    let title = decode_html_entities(title_raw);

    // Version & Developer
    let mut version = String::new();
    let mut developer = String::new();
    if let Some(v_block) = extract_between(html, "apk-post-details", "</div>") {
        if let Some(v) = extract_between(v_block, "Version", "</li>") {
            version = decode_html_entities(v);
        }
        if let Some(d) = extract_between(v_block, "Developer", "</li>") {
            developer = decode_html_entities(d);
        }
    }

    // Category
    let category = if current_url.contains("/ports/") {
        "Android Port".to_string()
    } else if current_url.contains("/app/") {
        "Android App".to_string()
    } else {
        "Game".to_string()
    };

    // Cover icon
    let mut icon_url = None;
    if let Some(sec) = extract_between(html, "apk-download-hero__art", "</div>") {
        if let Some(img_tag) = extract_between(sec, "<img", ">") {
            icon_url = extract_attr(img_tag, "src").map(|s| s.to_string());
        }
    }
    if icon_url.is_none() {
        if let Some(pos) = html.find("wp-post-image") {
            if let Some(start) = html[..pos].rfind("<img") {
                if let Some(end) = html[pos..].find('>') {
                    let tag = &html[start..pos + end];
                    icon_url = extract_attr(tag, "src").map(|s| s.to_string());
                }
            }
        }
    }

    // Screenshots
    let mut screenshots = Vec::new();
    let mut cursor = 0;
    while let Some(rel) = html[cursor..].find("https://img.apkvision.") {
        let pos = cursor + rel;
        let end = html[pos..].find(['"', '\'', ' ', '>']).unwrap_or(0);
        if end > 0 {
            let u = &html[pos..pos + end];
            if (u.ends_with(".webp") || u.ends_with(".jpg") || u.ends_with(".png")) && !screenshots.contains(&u.to_string()) {
                screenshots.push(u.to_string());
            }
        }
        cursor = pos + end.max(1);
    }

    // Description snippet
    let mut description = String::new();
    if let Some(desc_block) = extract_between(html, "id=\"apk-post-description\"", "</section>") {
        let clean = decode_html_entities(desc_block);
        let words: Vec<&str> = clean.split_whitespace().collect();
        description = words.iter().take(60).cloned().collect::<Vec<&str>>().join(" ");
        if words.len() > 60 { description.push_str("..."); }
    }

    // Download options
    let mut options = Vec::new();
    let mut cursor = 0;
    while let Some(rel_pos) = html[cursor..].find("/download/") {
        let pos = cursor + rel_pos;
        let a_start = match html[..pos].rfind("<a ") {
            Some(p) => p,
            None => { cursor = pos + 10; continue; }
        };
        let a_end = match html[pos..].find("</a>") {
            Some(p) => pos + p + 4,
            None => { cursor = pos + 10; continue; }
        };

        let link_html = &html[a_start..a_end];
        cursor = a_end;

        let href = extract_attr(link_html, "href").unwrap_or("").to_string();
        if !href.contains("/download/") { continue; }
        if options.iter().any(|o: &DownloadOption| o.page_url == href) { continue; }

        let clean_text = decode_html_entities(link_html);
        let text_lower = clean_text.to_lowercase();

        let kind = if text_lower.contains("mod") {
            "MOD APK".to_string()
        } else if text_lower.contains("obb") || text_lower.contains("rar") || text_lower.contains("data") {
            "DATA/OBB".to_string()
        } else if text_lower.contains("xapk") {
            "XAPK".to_string()
        } else {
            "APK".to_string()
        };

        let size = parse_size_str(&clean_text).unwrap_or_else(|| "N/A".to_string());
        let size_bytes = parse_size_to_bytes(&size);

        options.push(DownloadOption {
            title: clean_text,
            kind,
            size,
            size_bytes,
            page_url: href,
            direct_url: None,
            filename: None,
        });
    }

    AppDetail {
        title,
        version,
        developer,
        category,
        description,
        icon_url,
        screenshots,
        options,
    }
}

/// Parses the download resolution page to find direct link, filename, and exact size
pub fn parse_direct_download(html: &str) -> Option<(String, String, Option<String>)> {
    // 1. Filename: look for class="apk-download-filename"
    let mut filename = String::new();
    if let Some(block) = extract_between(html, "apk-download-filename", "</div>") {
        if let Some(p) = extract_between(block, "<p>", "</p>") {
            filename = decode_html_entities(p);
        }
    }

    // 2. Exact size string on download page if present
    let mut size_str = None;
    if let Some(meta) = extract_between(html, "apk-download-hero__meta", "</div>") {
        size_str = parse_size_str(meta);
    }
    if size_str.is_none() {
        if let Some(btn_title) = extract_between(html, "fdl-btn-title", "</a>") {
            size_str = parse_size_str(btn_title);
        }
    }

    // 3. Direct download link
    let mut direct_url = String::new();
    let mut cursor = 0;
    while let Some(rel_pos) = html[cursor..].find("<a ") {
        let pos = cursor + rel_pos;
        let a_end = match html[pos..].find("</a>") {
            Some(p) => pos + p + 4,
            None => break,
        };
        let tag = &html[pos..a_end];
        cursor = a_end;

        if let Some(href) = extract_attr(tag, "href") {
            if href.contains("dl.apkvision.") || href.contains("/download/") || tag.contains("fdl-btn") {
                if href.starts_with("http") && !href.ends_with("/download/") {
                    direct_url = href.to_string();
                    break;
                }
            }
        }
    }

    if direct_url.is_empty() {
        if let Some(pos) = html.find("https://dl.apkvision.") {
            let end = html[pos..].find(['"', '\'', ' ']).unwrap_or(0);
            if end > 0 {
                direct_url = html[pos..pos + end].to_string();
            }
        }
    }

    if direct_url.is_empty() {
        return None;
    }

    if filename.is_empty() {
        if let Some(idx) = direct_url.rfind('/') {
            filename = direct_url[idx + 1..].split('?').next().unwrap_or("game.apk").to_string();
        } else {
            filename = "game.apk".to_string();
        }
    }

    Some((direct_url, filename, size_str))
}
