//! HTML parser for APKVision: handles listing pages (games, ports, apps, top 100),
//! search result pages, detail pages, and direct download links.

#[derive(Debug, Clone)]
pub struct AppItem {
    pub id: String,
    pub title: String,
    pub version: String,
    pub edition: String,
    pub url: String,
}

#[derive(Debug, Clone)]
pub struct DownloadOption {
    pub title: String,
    pub kind: String,
    pub size: String,
    pub page_url: String,
    pub direct_url: Option<String>,
    pub filename: Option<String>,
}

#[derive(Debug, Clone)]
pub struct AppDetail {
    pub title: String,
    pub version: String,
    pub category: String,
    pub description: String,
    pub options: Vec<DownloadOption>,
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
    // Also strip any leftover HTML tags like <b>, <span>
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
        // Find preceding '<a '
        let a_start = match html[..pos].rfind("<a ") {
            Some(p) => p,
            None => { cursor = pos + card_marker.len(); continue; }
        };
        // Find closing '</a>'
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

        let title = decode_html_entities(title_raw);
        let version = decode_html_entities(ver_raw);

        if !title.is_empty() {
            items.push(AppItem {
                id: if id.is_empty() { href.clone() } else { id },
                title,
                version,
                edition: String::new(),
                url: href,
            });
        }
    }

    items
}

/// Parses an application detail page
pub fn parse_detail(html: &str, current_url: &str) -> AppDetail {
    // Title
    let title_raw = extract_between(html, "<h1", "</h1>")
        .and_then(|h| h.find('>').map(|idx| &h[idx+1..]))
        .unwrap_or("");
    let title = decode_html_entities(title_raw);

    // Version
    let mut version = String::new();
    if let Some(v_block) = extract_between(html, "apk-post-details", "</div>") {
        if let Some(v) = extract_between(v_block, "Version", "</li>") {
            version = decode_html_entities(v);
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
        // Deduplicate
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

        // Extract file size if present (e.g. 51.91 MB, 1.85 GB)
        let size = extract_size_str(&clean_text).unwrap_or_else(|| "N/A".to_string());

        options.push(DownloadOption {
            title: clean_text,
            kind,
            size,
            page_url: href,
            direct_url: None,
            filename: None,
        });
    }

    AppDetail {
        title,
        version,
        category,
        description,
        options,
    }
}

fn extract_size_str(s: &str) -> Option<String> {
    let parts: Vec<&str> = s.split_whitespace().collect();
    for i in 0..parts.len() {
        let unit = parts[i].to_uppercase();
        if (unit == "MB" || unit == "GB" || unit == "KB") && i > 0 {
            let val = parts[i-1].trim_matches(|c: char| !c.is_ascii_digit() && c != '.');
            if !val.is_empty() {
                return Some(format!("{} {}", val, unit));
            }
        }
    }
    None
}

/// Parses the download resolution page to find direct link and filename
pub fn parse_direct_download(html: &str) -> Option<(String, String)> {
    // 1. Filename: look for class="apk-download-filename"
    let mut filename = String::new();
    if let Some(block) = extract_between(html, "apk-download-filename", "</div>") {
        if let Some(p) = extract_between(block, "<p>", "</p>") {
            filename = decode_html_entities(p);
        }
    }

    // 2. Direct download link: look for href with dl.apkvision... or class="fdl-btn"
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
        // Fallback: search anywhere for https://dl.apkvision...
        if let Some(pos) = html.find("https://dl.apkvision.") {
            let end = html[pos..].find('"').or_else(|| html[pos..].find('\'')).unwrap_or(0);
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

    Some((direct_url, filename))
}


#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_decode_html_entities() {
        assert_eq!(decode_html_entities("GTA: San Andreas &#8211; Definitive"), "GTA: San Andreas – Definitive");
        assert_eq!(decode_html_entities("Fiddler&#8217;s Green"), "Fiddler's Green");
        assert_eq!(decode_html_entities("&lt;b&gt;Test&lt;/b&gt;"), "Test");
    }

    #[test]
    fn test_parse_games_card() {
        let sample_html = r#"
        <div class="apk-games-grid">
            <a data-game-id="135941" class="apk-games-card" href="https://apkvision.org/games/action/darkwatch-135941/">
                <span class="apk-games-card__art"><img src="test.jpg" /></span>
                <span class="apk-games-card__body">
                    <span class="apk-games-card__title">Darkwatch</span>
                    <span class="apk-games-card__edition">Full</span>
                    <span class="apk-games-card__version">v3.7</span>
                </span>
            </a>
        </div>
        "#;
        let items = parse_catalog(sample_html);
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].title, "Darkwatch");
        assert_eq!(items[0].edition, "Full");
        assert_eq!(items[0].version, "v3.7");
        assert_eq!(items[0].url, "https://apkvision.org/games/action/darkwatch-135941/");
    }

    #[test]
    fn test_parse_search_card() {
        let sample_html = r#"
        <div class="apk-find-grid">
            <a class="apk-browse-card" href="https://apkvision.org/games/action/gta-iii-definitive-115254/" data-search-id="115254">
                <span class="apk-browse-card__image"><img src="thumb.png" /></span>
                <span class="apk-browse-card__body">
                    <span class="apk-browse-card__title">GTA III &#8211; Definitive</span>
                    <span class="apk-browse-card__version">v1.84.3 + MOD 60 FPS</span>
                </span>
            </a>
        </div>
        "#;
        let items = parse_catalog(sample_html);
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].title, "GTA III – Definitive");
        assert_eq!(items[0].version, "v1.84.3 + MOD 60 FPS");
    }

    #[test]
    fn test_parse_detail_and_options() {
        let sample_html = r#"
        <h1>Darkwatch</h1>
        <div class="apk-post-details">
            <ul><li>Version: <span>v3.7</span></li></ul>
        </div>
        <a href="https://apkvision.org/games/action/darkwatch-135941/download/v3.7-apk/">Download APK v3.7 51.91 MB · Full APK</a>
        <a href="https://apkvision.org/games/action/darkwatch-135941/download/v3.7-obb/">Download RAR v3.7 4.65 GB RAR</a>
        "#;
        let detail = parse_detail(sample_html, "https://apkvision.org/games/action/darkwatch-135941/");
        assert_eq!(detail.title, "Darkwatch");
        assert_eq!(detail.options.len(), 2);
        assert_eq!(detail.options[0].kind, "APK");
        assert_eq!(detail.options[0].size, "51.91 MB");
        assert_eq!(detail.options[1].kind, "DATA/OBB");
        assert_eq!(detail.options[1].size, "4.65 GB");
    }

    #[test]
    fn test_parse_direct_download() {
        let sample_html = r#"
        <div class="apk-download-filename"><span>Filename</span><p>Darkwatch-Android-v3.7-full-apkvision.apk</p></div>
        <div class="fcol2-right fcol2-dl">
            <a class="fdl-btn downad" href="https://dl.apkvision.org/darkwatch/Darkwatch-Android-v3.7-full-apkvision.apk">Download APK</a>
        </div>
        "#;
        let res = parse_direct_download(sample_html);
        assert!(res.is_some());
        let (url, fname) = res.unwrap();
        assert_eq!(url, "https://dl.apkvision.org/darkwatch/Darkwatch-Android-v3.7-full-apkvision.apk");
        assert_eq!(fname, "Darkwatch-Android-v3.7-full-apkvision.apk");
    }
}
