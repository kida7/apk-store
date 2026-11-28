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
    pub note: Option<String>,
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
    pub specs: Vec<(String, String)>,
    pub description: String,
    pub note: Option<String>,
    pub icon_url: Option<String>,
    pub screenshots: Vec<String>,
    pub options: Vec<DownloadOption>,
}

/// Convert HTML description fragment into clean multi-paragraph plain text
pub fn html_to_paragraphs(html: &str) -> String {
    let mut s = html.to_string();
    for pat in ["<br>", "<br/>", "<br />", "</p>", "</div>", "</h2>", "</h3>", "</h4>"] {
        s = s.replace(pat, "\n");
    }
    for pat in ["<li>", "<li "] {
        s = s.replace(pat, "\n• <");
    }
    s = s.replace("</li>", "\n");
    let decoded = decode_html_entities(&s);
    let mut lines: Vec<String> = Vec::new();
    for raw_line in decoded.lines() {
        let cleaned = raw_line.split_whitespace().collect::<Vec<&str>>().join(" ");
        if cleaned.is_empty() {
            if lines.last().map(|l| !l.is_empty()).unwrap_or(false) {
                lines.push(String::new());
            }
        } else {
            lines.push(cleaned);
        }
    }
    while lines.last().map(|l| l.is_empty()).unwrap_or(false) {
        lines.pop();
    }
    lines.join("\n")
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
    let stripped = strip_tags(s);
    let cleaned = stripped.replace(',', ".");
    let parts: Vec<&str> = cleaned.split_whitespace().collect();
    for (i, p) in parts.iter().enumerate() {
        let upper = p.to_uppercase();
        let (unit, target_idx) = if upper == "GB" || upper == "MB" || upper == "KB" {
            (upper.clone(), i.checked_sub(1))
        } else if upper.ends_with("GB") || upper.ends_with("MB") || upper.ends_with("KB") {
            let u = upper[upper.len() - 2..].to_string();
            (u, Some(i))
        } else {
            continue;
        };

        if let Some(t_idx) = target_idx {
            if t_idx < parts.len() {
                let token = parts[t_idx];
                let raw_val = if t_idx == i {
                    &token[..token.len() - 2]
                } else {
                    token
                };
                let val_str = raw_val.trim_matches(|c: char| !c.is_ascii_digit() && c != '.').trim_end_matches('.');
                if let Ok(num) = val_str.parse::<f64>() {
                    if num > 0.0 && num < 100_000.0 {
                        return Some(format!("{} {}", val_str, unit));
                    }
                }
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

/// Decode HTML entities and cleanly strip HTML tags, separating tag words with spaces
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
    let mut out = String::with_capacity(s.len() + 32);
    let mut in_tag = false;
    for c in s.chars() {
        if c == '<' {
            in_tag = true;
            if !out.ends_with(' ') {
                out.push(' ');
            }
        } else if c == '>' {
            in_tag = false;
            if !out.ends_with(' ') {
                out.push(' ');
            }
        } else if !in_tag {
            out.push(c);
        }
    }
    // Remove any leftover tag text or escaped closures
    let cleaned = out
        .replace("</div>", " ")
        .replace("<div>", " ")
        .replace("</span>", " ")
        .replace("<span>", " ")
        .replace("</p>", " ")
        .replace("<p>", " ");

    let words: Vec<&str> = cleaned.split_whitespace().collect();
    words.join(" ")
}

pub fn extract_between<'a>(src: &'a str, start: &str, end: &str) -> Option<&'a str> {
    let s = src.find(start)? + start.len();
    let e = src[s..].find(end)? + s;
    Some(&src[s..e])
}

pub fn extract_attr<'a>(tag: &'a str, attr: &str) -> Option<&'a str> {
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
    // 1. Clean Title (strip any H1 tags)
    let title_raw = extract_between(html, "<h1", "</h1>")
        .and_then(|h| h.find('>').map(|idx| &h[idx + 1..]))
        .unwrap_or("");
    let title = decode_html_entities(title_raw);

    // 2. Developer & Version from table appinfo
    let mut developer = String::new();
    if let Some(pos) = html.find("appinfo-developer") {
        if let Some(td_block) = extract_between(&html[pos..], "<td>", "</td>") {
            developer = decode_html_entities(td_block);
        }
    }
    if developer.is_empty() {
        if let Some(pos) = html.find("Developer") {
            if let Some(td_block) = extract_between(&html[pos..], "<td>", "</td>") {
                developer = decode_html_entities(td_block);
            }
        }
    }

    let mut version = String::new();
    if let Some(pos) = html.find("Latest Version") {
        if let Some(td_block) = extract_between(&html[pos..], "<td>", "</td>") {
            version = decode_html_entities(td_block);
        }
    }

    // 3. Category
    let category = if current_url.contains("/ports/") {
        "Android Port".to_string()
    } else if current_url.contains("/app/") {
        "Android App".to_string()
    } else {
        "Game".to_string()
    };

    // 4. Cover icon
    let mut icon_url = None;
    if let Some(pos) = html.find("apk-download-hero__art") {
        if let Some(img_tag) = extract_between(&html[pos..], "<img", ">") {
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

    // 5. Screenshots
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

    // 6. Game Description & Specs table
    let mut description = String::new();
    if let Some(pos) = html.find("id=\"apk-post-description\"") {
        if let Some(desc_block) = extract_between(&html[pos..], ">", "</div>") {
            description = html_to_paragraphs(desc_block);
        }
    }

    let mut specs: Vec<(String, String)> = Vec::new();
    let mut t_pos = 0;
    while let Some(rel) = html[t_pos..].find("<tr") {
        let start = t_pos + rel;
        let end = match html[start..].find("</tr>") {
            Some(e) => start + e + 5,
            None => break,
        };
        let row = &html[start..end];
        t_pos = end;

        if let (Some(th), Some(td)) = (extract_between(row, "<th", "</th>"), extract_between(row, "<td", "</td>")) {
            let th_body = th.find('>').map(|i| &th[i + 1..]).unwrap_or(th);
            let td_body = td.find('>').map(|i| &td[i + 1..]).unwrap_or(td);
            let k = decode_html_entities(th_body).trim().to_string();
            let v = decode_html_entities(td_body).split_whitespace().collect::<Vec<&str>>().join(" ");
            if !k.is_empty() && !v.is_empty() && k.len() <= 32 && v.len() <= 80 && !specs.iter().any(|(ek, _)| ek == &k) {
                if k.eq_ignore_ascii_case("Developer") && developer == "APKVision" {
                    developer = v.clone();
                }
                specs.push((k, v));
            }
        }
    }

    // 7. General download note / installation guide
    let mut general_note = None;
    if let Some(pos) = html.find("apk-download-notes__content") {
        if let Some(note_block) = extract_between(&html[pos..], ">", "</div>") {
            let clean = decode_html_entities(note_block);
            if !clean.is_empty() {
                general_note = Some(clean);
            }
        }
    }
    if general_note.is_none() {
        if let Some(pos) = html.find("apk-download-note-content") {
            if let Some(note_block) = extract_between(&html[pos..], ">", "</div>") {
                let clean = decode_html_entities(note_block);
                if !clean.is_empty() {
                    general_note = Some(clean);
                }
            }
        }
    }

    // 8. Download options list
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

        // Clean Kind badge
        let kind = if let Some(type_span) = extract_between(link_html, "class=\"fdl-btn-type\">", "<") {
            let k = decode_html_entities(type_span);
            if k.eq_ignore_ascii_case("rar") || k.eq_ignore_ascii_case("zip") {
                "DATA/OBB".to_string()
            } else {
                k
            }
        } else {
            let text_lower = link_html.to_lowercase();
            if text_lower.contains("mod") {
                "MOD APK".to_string()
            } else if text_lower.contains("obb") || text_lower.contains("rar") || text_lower.contains("data") || text_lower.contains("zip") {
                "DATA/OBB".to_string()
            } else if text_lower.contains("xapk") {
                "XAPK".to_string()
            } else {
                "APK".to_string()
            }
        };

        // Clean Title: from the inner div of fdl-btn-title
        let mut opt_title = if let Some(btn_title) = extract_between(link_html, "class=\"fdl-btn-title\"", "</div>") {
            if let Some(inner) = extract_between(btn_title, "<div>", "</div>") {
                decode_html_entities(inner)
            } else {
                decode_html_entities(btn_title)
            }
        } else {
            decode_html_entities(link_html)
        };

        // Append Edition if available (e.g. Full, Unlocked)
        if let Some(ed) = extract_between(link_html, "class=\"fdl-btn-edition\">", "<") {
            let ed_clean = decode_html_entities(ed);
            if !ed_clean.is_empty() && !opt_title.contains(&ed_clean) {
                opt_title = format!("{} ({})", opt_title, ed_clean);
            }
        }

        // Accurate Size extraction from link_html
        let size = parse_size_str(link_html).unwrap_or_else(|| "N/A".to_string());
        let size_bytes = parse_size_to_bytes(&size);

        // Check for section note preceding this button
        let mut opt_note = general_note.clone();
        if let Some(block_start) = html[..a_start].rfind("b-dwn-spoiler") {
            if let Some(note_pos) = html[block_start..a_start].find("apk-download-notes__content") {
                let note_abs = block_start + note_pos;
                if let Some(nb) = extract_between(&html[note_abs..], ">", "</div>") {
                    let clean = decode_html_entities(nb);
                    if !clean.is_empty() {
                        opt_note = Some(clean);
                    }
                }
            }
        }

        options.push(DownloadOption {
            title: opt_title,
            kind,
            size,
            size_bytes,
            note: opt_note,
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
        specs,
        description,
        note: general_note,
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
        if let Some(facts) = extract_between(html, "class=\"apk-download-facts\"", "</dl>") {
            size_str = parse_size_str(facts);
        }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_decode_html_entities() {
        assert_eq!(decode_html_entities("GTA: San Andreas &#8211; Definitive"), "GTA: San Andreas – Definitive");
        assert_eq!(decode_html_entities("Fiddler&#8217;s Green"), "Fiddler's Green");
        assert_eq!(decode_html_entities("&lt;b&gt;Test&lt;/b&gt;"), "Test");
        assert_eq!(decode_html_entities("<div>Text</div>"), "Text");
    }

    #[test]
    fn test_parse_darkwatch() {
        if let Ok(html) = std::fs::read_to_string("/tmp/darkwatch.html") {
            let detail = parse_detail(&html, "https://apkvision.org/games/action/darkwatch-135941/");
            assert_eq!(detail.title, "Darkwatch APK");
            assert_eq!(detail.developer, "High Moon Studios");
            assert_eq!(detail.version, "v3.7");
            assert!(detail.options.len() >= 2);
            assert_eq!(detail.options[0].title, "Download APK v3.7 (Full)");
            assert_eq!(detail.options[0].kind, "APK");
            assert_eq!(detail.options[0].size, "51.91 MB");
            assert_eq!(detail.options[0].size_bytes, 54431580);

            assert_eq!(detail.options[1].title, "Download RAR v3.7");
            assert_eq!(detail.options[1].kind, "DATA/OBB");
            assert_eq!(detail.options[1].size, "4.65 GB");
            assert_eq!(detail.options[1].size_bytes, 4992899481);

            assert!(detail.note.is_some());
            let note = detail.note.as_ref().unwrap();
            assert!(note.contains("Installation Guide"));

            // Verify no leftover HTML tags in any field
            assert!(!detail.title.contains("</div>") && !detail.title.contains('<'));
            assert!(!detail.developer.contains("</div>") && !detail.developer.contains('<'));
            assert!(!detail.version.contains("</div>") && !detail.version.contains('<'));
            assert!(!detail.description.contains("</div>") && !detail.description.contains('<'));
            assert!(!note.contains("</div>") && !note.contains('<'));
            for opt in &detail.options {
                assert!(!opt.title.contains("</div>") && !opt.title.contains('<'));
                assert!(!opt.size.contains("</div>") && !opt.size.contains('<'));
                if let Some(n) = &opt.note {
                    assert!(!n.contains("</div>") && !n.contains('<'));
                }
            }
        }
    }

    #[test]
    fn test_parse_lotd() {
        if let Ok(html) = std::fs::read_to_string("/tmp/lotd.html") {
            let detail = parse_detail(&html, "https://apkvision.org/games/action/land-of-the-dead-road-to-fiddlers-green-135943/");
            assert_eq!(detail.title, "Land of the Dead Road to Fiddler's Green APK");
            assert_eq!(detail.developer, "BrainBox Games");
            assert_eq!(detail.version, "v1.0");
            assert!(detail.options.len() >= 2);
            assert_eq!(detail.options[0].title, "Download APK v1.0 (Full)");
            assert_eq!(detail.options[0].kind, "APK");
            assert_eq!(detail.options[0].size, "36.78 MB");
            assert_eq!(detail.options[0].size_bytes, 38566625);

            assert_eq!(detail.options[1].title, "Download ZIP v1.0");
            assert_eq!(detail.options[1].kind, "DATA/OBB");
            assert_eq!(detail.options[1].size, "807.03 MB");
            assert_eq!(detail.options[1].size_bytes, 846232289);

            assert!(!detail.title.contains("</div>") && !detail.title.contains('<'));
            assert!(!detail.developer.contains("</div>") && !detail.developer.contains('<'));
            assert!(!detail.version.contains("</div>") && !detail.version.contains('<'));
            assert!(!detail.description.contains("</div>") && !detail.description.contains('<'));
            if let Some(n) = &detail.note {
                assert!(!n.contains("</div>") && !n.contains('<'));
            }
            for opt in &detail.options {
                assert!(!opt.title.contains("</div>") && !opt.title.contains('<'));
                assert!(!opt.size.contains("</div>") && !opt.size.contains('<'));
                if let Some(n) = &opt.note {
                    assert!(!n.contains("</div>") && !n.contains('<'));
                }
            }
        }
    }
}
